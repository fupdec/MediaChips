import fs from 'fs'
import {randomUUID} from 'crypto'
import {eq} from 'drizzle-orm'
import type {ApiDb} from '../../types/db'
import {media} from '../../db/schema/media'
import {verifiedMediaCopies} from '../../db/schema/mediaCopies'
import {mediaLocations} from '../../db/schema/mediaSources'
import {storageSourceAliases, storageSources} from '../../db/schema/storageSources'
import {parseNasMediaPath} from '../../../shared/remoteMedia'
import {mediaFileContentType} from '../../../shared/mediaFormats'
import type {
  SourceRootLinkItem, SourceRootLinkReport, SourceRootMapInput, SourceRootPreview,
  StorageAliasInput, StorageSource, StorageSourceAlias,
} from '../../../shared/sourceRootMapping'
import {isLocalFsPath} from './localVolumeIdentity'
import {canonicalPath, fingerprintCopy, openCopySource, TRUSTED_COPY_VERSION, type OpenCopySource} from './copies'
import {copyVerificationMethod} from './copyVerification'
import {openSource, pinSourceDb, sourceError} from './context'
import {invalidateMediaDerivedCaches} from '../mediaCacheInvalidation'
import type {SourceObject, SourceReadAdapter} from './adapter'
import {
  aliasIdentity, joinRemoteRoot, normalizeAlias, pathForAlias, relativeUnderAlias,
} from './sourceRootPaths'

const REPORT_LIMIT = 200
const SAMPLE_LIMIT = 8

export type MappingOpen = (db: ApiDb, alias: StorageAliasInput, signal: AbortSignal) => Promise<{adapter: SourceReadAdapter; close: () => void}>

type LibraryResource = {mediaId: number; path: string; size: number}

export {aliasIdentity, copyMatchesAlias, normalizeAlias, pathForAlias, relativeUnderAlias} from './sourceRootPaths'
export {preferredAliasForCopy} from './storagePreference'

function aliasFromRow(row: typeof storageSourceAliases.$inferSelect): StorageSourceAlias {
  return {
    id: row.id, sourceId: row.sourceId, kind: row.kind,
    connectionId: row.connectionId || null, rootKey: row.rootKey,
  }
}

export function listStorageSources(db: ApiDb): StorageSource[] {
  if (!tableExists(db, 'storageSources')) return []
  const sources = db.drizzle.select().from(storageSources).all()
  const aliases = db.drizzle.select().from(storageSourceAliases).all()
  return sources.map(source => ({
    id: source.id, name: source.name, preferredAliasId: source.preferredAliasId,
    aliases: aliases.filter(alias => alias.sourceId === source.id).map(aliasFromRow),
  }))
}

export function findAlias(db: ApiDb, input: StorageAliasInput) {
  if (!tableExists(db, 'storageSourceAliases')) return null
  const alias = normalizeAlias(input)
  return db.drizzle.select().from(storageSourceAliases).where(eq(storageSourceAliases.kind, alias.kind)).all()
    .find(row => (row.connectionId || '') === (alias.connectionId || '') && row.rootKey === alias.rootKey) || null
}

function tableExists(db: ApiDb, table: string) {
  try {
    return !!db.sqlite.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?").get(table)
  } catch {
    return false
  }
}

function libraryResources(db: ApiDb): LibraryResource[] {
  const rows = db.sqlite.prepare(`SELECT m.id AS mediaId, m.path AS path, m.filesize AS size FROM media m
    WHERE m.deletedAt IS NULL
    UNION ALL SELECT m.id, c.path, c.size FROM verifiedMediaCopies c JOIN media m ON m.id = c.mediaId
    WHERE m.deletedAt IS NULL`).all() as LibraryResource[]
  const seen = new Set<string>()
  return rows.filter(row => {
    const key = `${row.mediaId}:${canonicalPath(row.path)}`
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

function ownerOfPath(db: ApiDb, filePath: string) {
  const canonical = canonicalPath(filePath)
  return db.sqlite.prepare(`SELECT id AS mediaId FROM media WHERE path = ? OR path LIKE ?
    UNION SELECT mediaId FROM verifiedMediaCopies WHERE path = ? LIMIT 1`)
    .get(canonical, `${canonical}?v=%`, canonical) as {mediaId: number} | undefined
}

async function defaultOpen(db: ApiDb, alias: StorageAliasInput, signal: AbortSignal) {
  const normalized = normalizeAlias(alias)
  if (normalized.kind === 'local') {
    const {createLocalOriginalAdapter} = await import('./localAdapter')
    return {adapter: createLocalOriginalAdapter(), close() { /* local adapter has no session */ }}
  }
  const adapter = await openSource(db, normalized.connectionId!, signal)
  return {adapter, close: () => adapter.close()}
}

async function statAliasFile(db: ApiDb, alias: StorageAliasInput, relativePath: string, signal: AbortSignal, open: MappingOpen) {
  const normalized = normalizeAlias(alias)
  const opened = await open(db, normalized, signal)
  try {
    const key = normalized.kind === 'local' ? pathForAlias(normalized, relativePath) : joinRemoteRoot(normalized.rootKey, relativePath)
    return await opened.adapter.stat(key, signal)
  } finally { opened.close() }
}

function emptyReport(): SourceRootLinkReport {
  return {linked: 0, alreadyLinked: 0, missing: 0, sizeMismatch: 0, occupied: 0, sampleMismatch: 0, items: [], truncated: false}
}

function pushItem(report: SourceRootLinkReport, item: SourceRootLinkItem) {
  if (item.status === 'linked') report.linked++
  else if (item.status === 'already_linked') report.alreadyLinked++
  else if (item.status === 'missing') report.missing++
  else if (item.status === 'size_mismatch') report.sizeMismatch++
  else if (item.status === 'occupied') report.occupied++
  else report.sampleMismatch++
  if (report.items.length < REPORT_LIMIT) report.items.push(item)
  else report.truncated = true
}

function counterpartResources(db: ApiDb, alias: StorageAliasInput) {
  return libraryResources(db).flatMap(resource => {
    const relativePath = relativeUnderAlias(resource.path, alias)
    return relativePath == null || relativePath === '' ? [] : [{...resource, relativePath}]
  })
}

async function inspectPair(db: ApiDb, left: StorageAliasInput, right: StorageAliasInput, signal: AbortSignal, open: MappingOpen) {
  const items: SourceRootLinkItem[] = []
  const seen = new Set<string>()
  const consider = async (from: StorageAliasInput, to: StorageAliasInput) => {
    for (const resource of counterpartResources(db, from)) {
      signal.throwIfAborted()
      const key = `${resource.mediaId}:${resource.relativePath}`
      if (seen.has(key)) continue
      seen.add(key)
      const toPath = pathForAlias(to, resource.relativePath)
      const fromPath = pathForAlias(from, resource.relativePath)
      const owner = ownerOfPath(db, toPath)
      if (owner?.mediaId === resource.mediaId) {
        items.push({mediaId: resource.mediaId, relativePath: resource.relativePath, fromPath, toPath, status: 'already_linked', size: resource.size})
        continue
      }
      if (owner && owner.mediaId !== resource.mediaId) {
        items.push({mediaId: resource.mediaId, relativePath: resource.relativePath, fromPath, toPath, status: 'occupied', size: resource.size})
        continue
      }
      let file: SourceObject
      try {
        file = await statAliasFile(db, to, resource.relativePath, signal, open)
      } catch {
        signal.throwIfAborted()
        items.push({mediaId: resource.mediaId, relativePath: resource.relativePath, fromPath, toPath, status: 'missing', size: resource.size})
        continue
      }
      if (file.isDirectory || file.size !== resource.size) {
        items.push({
          mediaId: resource.mediaId, relativePath: resource.relativePath, fromPath, toPath,
          status: file.isDirectory ? 'missing' : 'size_mismatch', size: resource.size, otherSize: file.size,
        })
        continue
      }
      items.push({mediaId: resource.mediaId, relativePath: resource.relativePath, fromPath, toPath, status: 'linked', size: resource.size})
    }
  }
  await consider(left, right)
  await consider(right, left)
  return items
}

function summarize(items: SourceRootLinkItem[]): SourceRootLinkReport {
  const report = emptyReport()
  for (const item of items) pushItem(report, item)
  return report
}

function seedOriginalCopy(db: ApiDb, mediaId: number) {
  const stored = db.drizzle.select().from(verifiedMediaCopies).where(eq(verifiedMediaCopies.mediaId, mediaId)).all()
  if (stored.length) return stored
  const card = db.drizzle.select().from(media).where(eq(media.id, mediaId)).get()
  if (!card) throw sourceError('media_not_found', 404)
  let size = Number(card.filesize) || 0
  let version = TRUSTED_COPY_VERSION
  let availability: 'available' | 'unavailable' | 'unknown' = 'unknown'
  if (isLocalFsPath(card.path)) {
    try {
      const stat = fs.statSync(card.path)
      size = stat.size
      version = `${stat.dev}:${stat.ino}:${stat.size}:${stat.mtimeMs}:${stat.ctimeMs}`
      availability = 'available'
    } catch { availability = 'unavailable' }
  }
  const row = {
    id: randomUUID(), mediaId, path: canonicalPath(card.path), relationship: 'copy' as const, version,
    sha256: '', oshash: card.oshash, verificationMethod: 'mapped' as const, size,
    contentType: mediaFileContentType(card.path) || 'application/octet-stream',
    availability, verifiedAt: new Date().toISOString(), volumeId: card.volumeId, relativePath: card.relativePath,
  }
  db.drizzle.insert(verifiedMediaCopies).values(row).run()
  return [row]
}

export function attachMappedCopy(db: ApiDb, mediaId: number, copyPath: string, file: {size: number; version: string; name: string; contentType?: string}) {
  const canonical = canonicalPath(copyPath)
  const owner = ownerOfPath(db, canonical)
  if (owner && owner.mediaId !== mediaId) throw sourceError('copy_already_cataloged')
  seedOriginalCopy(db, mediaId)
  const existing = db.drizzle.select().from(verifiedMediaCopies).where(eq(verifiedMediaCopies.mediaId, mediaId)).all()
    .find(row => canonicalPath(row.path) === canonical)
  if (!existing) {
    db.drizzle.insert(verifiedMediaCopies).values({
      id: randomUUID(), mediaId, path: canonical, relationship: 'copy', version: file.version || TRUSTED_COPY_VERSION,
      sha256: '', oshash: null, verificationMethod: 'mapped', size: file.size,
      contentType: file.contentType || mediaFileContentType(file.name) || 'application/octet-stream',
      availability: 'available', verifiedAt: new Date().toISOString(), volumeId: null, relativePath: null,
    }).run()
  }
  const nas = parseNasMediaPath(canonical)
  if (nas) {
    const location = db.drizzle.select().from(mediaLocations).where(eq(mediaLocations.mediaId, mediaId)).all()
      .find(row => row.connectionId === nas.connectionId && row.resourceKey === nas.relativePath)
    const values = {version: file.version, availability: 'available' as const, lastVerifiedAt: new Date().toISOString()}
    if (location) db.drizzle.update(mediaLocations).set(values).where(eq(mediaLocations.id, location.id)).run()
    else db.drizzle.insert(mediaLocations).values({
      id: randomUUID(), mediaId, connectionId: nas.connectionId, resourceKey: nas.relativePath, ...values,
    }).run()
  }
}

export function mapStorageRoots(db: ApiDb, input: SourceRootMapInput) {
  const left = normalizeAlias(input.left)
  const right = normalizeAlias(input.right)
  if (aliasIdentity(left) === aliasIdentity(right)) throw sourceError('invalid_path', 400)
  const leftRow = findAlias(db, left)
  const rightRow = findAlias(db, right)
  if (leftRow && rightRow && leftRow.sourceId !== rightRow.sourceId) throw sourceError('source_alias_conflict', 409)
  const now = new Date().toISOString()
  const sourceId = leftRow?.sourceId || rightRow?.sourceId || randomUUID()
  if (!leftRow && !rightRow) {
    db.drizzle.insert(storageSources).values({
      id: sourceId, name: input.name?.trim() || left.rootKey || right.rootKey, preferredAliasId: null, createdAt: now,
    }).run()
  }
  const ensure = (alias: StorageAliasInput, existing: typeof leftRow) => {
    if (existing) return existing.id
    const id = randomUUID()
    db.drizzle.insert(storageSourceAliases).values({
      id, sourceId, kind: alias.kind, connectionId: alias.connectionId || '', rootKey: alias.rootKey, createdAt: now,
    }).run()
    return id
  }
  ensure(left, leftRow)
  ensure(right, rightRow)
  return listStorageSources(db).find(source => source.id === sourceId)!
}

export function setPreferredStorageAlias(db: ApiDb, sourceId: string, aliasId: string | null) {
  const source = db.drizzle.select().from(storageSources).where(eq(storageSources.id, sourceId)).get()
  if (!source) throw sourceError('source_not_found', 404)
  if (aliasId) {
    const alias = db.drizzle.select().from(storageSourceAliases).where(eq(storageSourceAliases.id, aliasId)).get()
    if (!alias || alias.sourceId !== sourceId) throw sourceError('alias_not_found', 404)
  }
  db.drizzle.update(storageSources).set({preferredAliasId: aliasId}).where(eq(storageSources.id, sourceId)).run()
  return listStorageSources(db).find(row => row.id === sourceId)!
}

export async function previewStorageRootLink(db: ApiDb, input: SourceRootMapInput, signal: AbortSignal, open: MappingOpen = defaultOpen): Promise<SourceRootPreview> {
  const left = normalizeAlias(input.left)
  const right = normalizeAlias(input.right)
  const report = summarize(await inspectPair(db, left, right, signal, open))
  return {...report, left, right}
}

export async function confirmStorageRootLink(db: ApiDb, input: SourceRootMapInput & {sample?: boolean}, signal: AbortSignal,
  open: MappingOpen = defaultOpen, openCopy: OpenCopySource = openCopySource) {
  const pinned = pinSourceDb(db)
  db = pinned.db
  const left = normalizeAlias(input.left)
  const right = normalizeAlias(input.right)
  const inspected = await inspectPair(db, left, right, signal, open)
  signal.throwIfAborted()
  const source = mapStorageRoots(db, input)
  const done: SourceRootLinkItem[] = []
  const method = copyVerificationMethod(db)
  let sampled = 0
  for (const item of inspected) {
    signal.throwIfAborted(); pinned.assertCurrent()
    if (item.status !== 'linked') { done.push(item); continue }
    let file: SourceObject
    try {
      const toAlias = relativeUnderAlias(item.toPath, left) != null ? left : right
      file = await statAliasFile(db, toAlias, item.relativePath, signal, open)
    } catch {
      signal.throwIfAborted()
      done.push({...item, status: 'missing'})
      continue
    }
    if (file.size !== item.size) {
      done.push({...item, status: 'size_mismatch', otherSize: file.size})
      continue
    }
    if (input.sample && sampled < SAMPLE_LIMIT) {
      sampled++
      try {
        const leftPrint = await fingerprintCopy(db, item.fromPath, method, signal, pinned.assertCurrent, openCopy)
        const rightPrint = await fingerprintCopy(db, item.toPath, method, signal, pinned.assertCurrent, openCopy)
        const same = leftPrint.file.size === rightPrint.file.size && (method === 'sha256'
          ? leftPrint.sha256 === rightPrint.sha256 : leftPrint.oshash === rightPrint.oshash)
        if (!same) {
          done.push({...item, status: 'sample_mismatch'})
          continue
        }
      } catch {
        signal.throwIfAborted()
        done.push({...item, status: 'sample_mismatch'})
        continue
      }
    }
    attachMappedCopy(db, item.mediaId, item.toPath, file)
    done.push(item)
  }
  invalidateMediaDerivedCaches()
  return {source, report: summarize(done)}
}

export function findMappedImportTarget(db: ApiDb, input: {
  kind: StorageAliasInput['kind']
  connectionId?: string | null
  resourceKey: string
  size: number
}) {
  if (!tableExists(db, 'storageSourceAliases')) return null
  const aliases = db.drizzle.select().from(storageSourceAliases).all().map(aliasFromRow)
  const incomingPath = input.kind === 'local' ? input.resourceKey : pathForAlias({
    kind: input.kind, connectionId: input.connectionId, rootKey: '',
  }, input.resourceKey)
  for (const alias of aliases) {
    const relative = relativeUnderAlias(incomingPath, alias)
    if (relative == null || relative === '') continue
    const sourceAliases = aliases.filter(row => row.sourceId === alias.sourceId && row.id !== alias.id)
    for (const other of sourceAliases) {
      for (const resource of counterpartResources(db, other)) {
        if (resource.relativePath !== relative) continue
        if (resource.size !== input.size) return {mediaId: resource.mediaId, status: 'size_mismatch' as const, path: resource.path}
        return {mediaId: resource.mediaId, status: 'linked' as const, path: resource.path, alias, relativePath: relative}
      }
    }
  }
  return null
}

export async function attachMappedImport(db: ApiDb, mediaId: number, copyPath: string, file: SourceObject) {
  attachMappedCopy(db, mediaId, copyPath, file)
  invalidateMediaDerivedCaches()
}

export function mappedImportConflict(db: ApiDb, input: Parameters<typeof findMappedImportTarget>[1]) {
  const target = findMappedImportTarget(db, input)
  if (!target) return null
  if (target.status === 'size_mismatch') return target
  const owner = ownerOfPath(db, input.kind === 'local' ? input.resourceKey : pathForAlias({
    kind: input.kind, connectionId: input.connectionId, rootKey: '',
  }, input.resourceKey))
  if (owner && owner.mediaId !== target.mediaId) return {mediaId: owner.mediaId, status: 'occupied' as const, path: ''}
  return target
}
