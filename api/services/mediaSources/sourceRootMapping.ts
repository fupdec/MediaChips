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
  SourceRootLinkItem, SourceRootLinkReport, SourceRootLinkStatus, SourceRootMapInput, SourceRootPreview,
  StorageAliasInput, StorageSource, StorageSourceAlias,
} from '../../../shared/sourceRootMapping'
import {isLocalFsPath} from './localVolumeIdentity'
import {canonicalPath, fingerprintCopy, isUnreachableCopyError, openCopySource, TRUSTED_COPY_VERSION, type OpenCopySource} from './copies'
import type {CopyFingerprintMethod} from '../../../shared/copyVerification'
import {copyVerificationMethod} from './copyVerification'
import {openSource, pinSourceDb, sourceError} from './context'
import {invalidateMediaDerivedCaches} from '../mediaCacheInvalidation'
import type {SourceObject, SourceReadAdapter} from './adapter'
import {
  aliasIdentity, joinRemoteRoot, normalizeAlias, pathForAlias, relativeUnderAlias,
} from './sourceRootPaths'
import {cloudKeyForAlias, createDestinationIndex, isCloudAlias, storedCloudResources, type IndexedFile} from './sourceRootCloud'
import {createLooseMatcher} from './sourceRootLoose'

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

export async function openAliasSource(db: ApiDb, alias: StorageAliasInput, signal: AbortSignal) {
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
  if (item.status === 'linked') {
    report.linked++
    if (item.difference) report.inexact = (report.inexact || 0) + 1
  }
  else if (item.status === 'already_linked') report.alreadyLinked++
  else if (item.status === 'missing') report.missing++
  else if (item.status === 'size_mismatch') report.sizeMismatch++
  else if (item.status === 'occupied') report.occupied++
  else if (item.status === 'ambiguous') report.ambiguous = (report.ambiguous || 0) + 1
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

function mappingResources(db: ApiDb, alias: StorageAliasInput, directional: boolean) {
  if (directional && isCloudAlias(alias)) return storedCloudResources(db, alias, libraryResources(db))
  return counterpartResources(db, alias)
}

function hasMappingResources(db: ApiDb, alias: StorageAliasInput) {
  try { return mappingResources(db, alias, true).length > 0 }
  catch { return false }
}

export function shouldReverseSourceMapping(db: ApiDb, left: StorageAliasInput, right: StorageAliasInput) {
  return !hasMappingResources(db, left) && hasMappingResources(db, right)
}

function destinationPath(alias: StorageAliasInput, relativePath: string, file?: SourceObject) {
  if (isCloudAlias(alias) && file) return pathForAlias({...alias, rootKey: ''}, file.resourceKey)
  return pathForAlias(alias, relativePath)
}

async function statMappedDestination(db: ApiDb, alias: StorageAliasInput, item: SourceRootLinkItem, signal: AbortSignal,
  open: MappingOpen, directional: boolean) {
  if (!directional || !isCloudAlias(alias)) return statAliasFile(db, alias, item.relativePath, signal, open)
  const key = cloudKeyForAlias(item.toPath, alias)
  if (key == null) throw sourceError('invalid_path', 400)
  const opened = await open(db, alias, signal)
  try { return await opened.adapter.stat(key, signal) }
  finally { opened.close() }
}

async function inspectPair(db: ApiDb, left: StorageAliasInput, right: StorageAliasInput, signal: AbortSignal, open: MappingOpen,
  directional = false) {
  const items: SourceRootLinkItem[] = []
  const seen = new Set<string>()
  const claimed = new Map<string, number>()
  const consider = async (from: StorageAliasInput, to: StorageAliasInput) => {
    const resources = mappingResources(db, from, directional)
    const cloudFrom = directional && isCloudAlias(from)
    const cloudTo = directional && isCloudAlias(to)
    const index = cloudFrom || cloudTo ? createDestinationIndex(db, to, signal, open) : null
    let byName: Map<string, Array<{relativePath: string; file: SourceObject}>> | undefined
    for (const resource of resources) {
      signal.throwIfAborted()
      const key = `${resource.mediaId}:${resource.relativePath}`
      if (seen.has(key)) continue
      seen.add(key)
      const fromPath = directional ? resource.path : pathForAlias(from, resource.relativePath)
      let relativePath = resource.relativePath
      let toPath = ''
      let file: SourceObject | undefined
      const base = () => ({mediaId: resource.mediaId, relativePath, fromPath, toPath, size: resource.size})

      if (cloudFrom && index) {
        const name = relativePath.split('/').pop()!
        if (!byName) {
          byName = new Map()
          try {
            for (const entry of await index.inventory()) {
              const entries = byName.get(entry.file.name) || []
              entries.push(entry)
              byName.set(entry.file.name, entries)
            }
          } catch (err) {
            signal.throwIfAborted()
            throw Object.assign(sourceError('destination_unavailable', 409), {cause: err})
          }
        }
        const named = byName.get(name) || []
        const exact = named.filter(entry => entry.relativePath === relativePath)
        const sized = named.filter(entry => entry.file.size === resource.size)
        const candidates = exact.length === 1 ? exact : sized.length ? sized : named
        if (candidates.length > 1) {
          items.push({...base(), status: 'ambiguous'})
          continue
        }
        if (!candidates.length) {
          items.push({...base(), status: 'missing'})
          continue
        }
        relativePath = candidates[0].relativePath
        file = candidates[0].file
        toPath = destinationPath(to, relativePath, file)
      } else if (cloudTo && index) {
        try {
          file = await index.resolveCloud(relativePath)
          toPath = destinationPath(to, relativePath, file)
        } catch (err) {
          signal.throwIfAborted()
          items.push({...base(), status: (err as {code?: string}).code === 'ambiguous_mapping' ? 'ambiguous' : 'missing'})
          continue
        }
      } else {
        toPath = pathForAlias(to, relativePath)
      }

      const owner = ownerOfPath(db, toPath)
      if (owner?.mediaId === resource.mediaId) {
        items.push({...base(), status: 'already_linked'})
        continue
      }
      const claimedBy = claimed.get(canonicalPath(toPath))
      if ((owner && owner.mediaId !== resource.mediaId) || (claimedBy != null && claimedBy !== resource.mediaId)) {
        items.push({...base(), status: 'occupied'})
        continue
      }
      if (!file) {
        try {
          file = await statAliasFile(db, to, relativePath, signal, open)
        } catch {
          signal.throwIfAborted()
          items.push({...base(), status: 'missing'})
          continue
        }
      }
      if (file.isDirectory || file.size !== resource.size) {
        items.push({...base(), status: file.isDirectory ? 'missing' : 'size_mismatch', otherSize: file.size})
        continue
      }
      if (directional) claimed.set(canonicalPath(toPath), resource.mediaId)
      items.push({...base(), status: 'linked'})
    }
  }
  await consider(left, right)
  if (!directional) await consider(right, left)
  return items
}

/**
 * Non-strict matching. Exact relative paths are paired first so a namesake never takes a file that belongs to another
 * card; only then is the whole new location listed to find moved files.
 */
async function inspectLoosePair(db: ApiDb, from: StorageAliasInput, to: StorageAliasInput, signal: AbortSignal, open: MappingOpen) {
  type Resource = LibraryResource & {relativePath: string}
  const index = createDestinationIndex(db, to, signal, open)
  const claimed = new Map<string, number>()
  const inexact: SourceRootLinkItem[] = []
  const problems: SourceRootLinkItem[] = []
  const exact: SourceRootLinkItem[] = []
  const holder = (toPath: string) => ownerOfPath(db, toPath)?.mediaId ?? claimed.get(canonicalPath(toPath))
  const fail = (resource: Resource, status: SourceRootLinkStatus, otherSize?: number) => {
    problems.push({mediaId: resource.mediaId, relativePath: resource.relativePath, fromPath: resource.path, toPath: '',
      size: resource.size, ...(otherSize == null ? {} : {otherSize}), status})
  }
  const accept = (resource: Resource, relativePath: string, file: SourceObject) => {
    const toPath = destinationPath(to, relativePath, file)
    const item = {mediaId: resource.mediaId, relativePath, fromPath: resource.path, toPath, size: resource.size}
    const heldBy = holder(toPath)
    if (heldBy != null) {
      if (heldBy === resource.mediaId) exact.push({...item, status: 'already_linked'})
      else problems.push({...item, status: 'occupied'})
      return
    }
    claimed.set(canonicalPath(toPath), resource.mediaId)
    if (file.size !== resource.size) inexact.push({...item, status: 'linked', difference: 'size', otherSize: file.size})
    else if (relativePath !== resource.relativePath) inexact.push({...item, status: 'linked', difference: 'path'})
    else exact.push({...item, status: 'linked'})
  }

  const seen = new Set<string>()
  let pending: Resource[] = []
  for (const resource of mappingResources(db, from, true)) {
    signal.throwIfAborted()
    const key = `${resource.mediaId}:${resource.relativePath}`
    if (seen.has(key)) continue
    seen.add(key)
    // Saved cloud locations often keep only a file name, so their exact paths are resolved from the listing below.
    if (isCloudAlias(from)) { pending.push(resource); continue }
    let file: SourceObject | undefined
    try {
      file = isCloudAlias(to) ? await index.resolveCloud(resource.relativePath)
        : await statAliasFile(db, to, resource.relativePath, signal, open)
    } catch { signal.throwIfAborted() }
    if (file && !file.isDirectory && (file.size > 0 || file.size === resource.size)) accept(resource, resource.relativePath, file)
    else pending.push(resource)
  }

  if (pending.length) {
    let entries: IndexedFile[]
    try { entries = await index.inventory(true) }
    catch (err) {
      signal.throwIfAborted()
      throw Object.assign(sourceError('destination_unavailable', 409), {cause: err})
    }
    const matcher = createLooseMatcher(entries)
    const usableFor = (resource: Resource) => (entry: IndexedFile) => {
      const heldBy = holder(destinationPath(to, entry.relativePath, entry.file))
      return heldBy == null || heldBy === resource.mediaId
    }
    const moved: Resource[] = []
    for (const resource of pending) {
      signal.throwIfAborted()
      const match = matcher.byPath(resource.relativePath, resource.size, usableFor(resource))
      if (match.status === 'matched') accept(resource, match.entry.relativePath, match.entry.file)
      else if (match.status === 'ambiguous') fail(resource, 'ambiguous')
      else moved.push(resource)
    }
    pending = moved
    for (const resource of pending) {
      signal.throwIfAborted()
      const match = matcher.byName(resource.relativePath, resource.size, usableFor(resource))
      if (match.status === 'matched') accept(resource, match.entry.relativePath, match.entry.file)
      else fail(resource, match.status, match.status === 'size_mismatch' ? match.entry.file.size : undefined)
    }
  }
  // The report is limited, so entries that need a look come first.
  return [...inexact, ...problems, ...exact]
}

function summarize(items: SourceRootLinkItem[]): SourceRootLinkReport {
  const report = emptyReport()
  for (const item of items) pushItem(report, item)
  return report
}

function seedOriginalCopy(db: ApiDb, mediaId: number, checkOriginal = true) {
  const stored = db.drizzle.select().from(verifiedMediaCopies).where(eq(verifiedMediaCopies.mediaId, mediaId)).all()
  if (stored.length) return stored
  const card = db.drizzle.select().from(media).where(eq(media.id, mediaId)).get()
  if (!card) throw sourceError('media_not_found', 404)
  let size = Number(card.filesize) || 0
  let version = TRUSTED_COPY_VERSION
  let availability: 'available' | 'unavailable' | 'unknown' = 'unknown'
  if (checkOriginal && isLocalFsPath(card.path)) {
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

export function attachMappedCopy(db: ApiDb, mediaId: number, copyPath: string, file: {size: number; version: string; name: string; contentType?: string},
  checkOriginal = true, relationship: 'copy' | 'version' = 'copy') {
  const canonical = canonicalPath(copyPath)
  const owner = ownerOfPath(db, canonical)
  if (owner && owner.mediaId !== mediaId) throw sourceError('copy_already_cataloged')
  seedOriginalCopy(db, mediaId, checkOriginal)
  const existing = db.drizzle.select().from(verifiedMediaCopies).where(eq(verifiedMediaCopies.mediaId, mediaId)).all()
    .find(row => canonicalPath(row.path) === canonical)
  if (!existing) {
    db.drizzle.insert(verifiedMediaCopies).values({
      id: randomUUID(), mediaId, path: canonical, relationship, version: file.version || TRUSTED_COPY_VERSION,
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

async function inspectMapping(db: ApiDb, input: SourceRootMapInput, left: StorageAliasInput, right: StorageAliasInput,
  signal: AbortSignal, open: MappingOpen) {
  if (!input.direction && !input.loose) return {inspected: await inspectPair(db, left, right, signal, open), destination: null}
  if (aliasIdentity(left) === aliasIdentity(right)) throw sourceError('invalid_path', 400)
  const reverse = input.direction === 'auto' && shouldReverseSourceMapping(db, left, right)
  const from = reverse ? right : left
  const destination = reverse ? left : right
  signal.throwIfAborted()
  try {
    const opened = await open(db, destination, signal)
    try {
      const key = isCloudAlias(destination) ? destination.rootKey || 'root' : destination.rootKey
      try {
        const root = await opened.adapter.stat(key, signal)
        if (!root.isDirectory) throw sourceError('destination_unavailable', 409)
      } catch (err) {
        signal.throwIfAborted()
        // A local root may itself be a symbolic link to a directory.
        if (destination.kind !== 'local' || !fs.statSync(destination.rootKey).isDirectory()) throw err
      }
    } finally { opened.close() }
  } catch (err) {
    signal.throwIfAborted()
    throw Object.assign(sourceError('destination_unavailable', 409), {cause: err})
  }
  const inspected = input.loose ? await inspectLoosePair(db, from, destination, signal, open)
    : await inspectPair(db, from, destination, signal, open, true)
  return {inspected, destination}
}

/** Compare the new file with fingerprints saved in the library, without opening the previous location. */
async function matchesStoredFingerprint(db: ApiDb, item: SourceRootLinkItem, method: CopyFingerprintMethod,
  signal: AbortSignal, assertCurrent: () => void, openCopy: OpenCopySource) {
  const card = db.drizzle.select().from(media).where(eq(media.id, item.mediaId)).get()
  if (!card || card.deletedAt) throw sourceError('media_not_found', 404)
  const copies = db.drizzle.select().from(verifiedMediaCopies).where(eq(verifiedMediaCopies.mediaId, item.mediaId)).all()
  const original = copies.find(copy => canonicalPath(copy.path) === canonicalPath(item.fromPath))
  const siblings = copies.filter(copy => copy.relationship === 'copy' && copy.size === item.size)
  const sameCardSize = Number(card.filesize) === item.size
  const sha256 = original?.sha256
    || (sameCardSize && card.contentHash && /^[a-f0-9]{64}$/i.test(card.contentHash) ? card.contentHash : '')
    || siblings.find(copy => copy.sha256)?.sha256 || ''
  const oshash = original?.oshash || (sameCardSize ? card.oshash : null) || siblings.find(copy => copy.oshash)?.oshash || ''

  if (sha256 && (method === 'sha256' || !oshash && Number(item.size) <= 8)) {
    const checked = await fingerprintCopy(db, item.toPath, 'sha256', signal, assertCurrent, openCopy)
    return checked.file.size === item.size && checked.sha256.toLowerCase() === sha256.toLowerCase()
  }
  if (oshash && Number(item.size) > 8) {
    const checked = await fingerprintCopy(db, item.toPath, 'oshash', signal, assertCurrent, openCopy)
    return checked.file.size === item.size && checked.oshash?.toLowerCase() === oshash.toLowerCase()
  }
  // Without a saved fingerprint, the destination's relative path and size remain the matching criteria.
  return true
}

export async function previewStorageRootLink(db: ApiDb, input: SourceRootMapInput, signal: AbortSignal, open: MappingOpen = openAliasSource): Promise<SourceRootPreview> {
  const left = normalizeAlias(input.left)
  const right = normalizeAlias(input.right)
  const {inspected} = await inspectMapping(db, input, left, right, signal, open)
  return {...summarize(inspected), left, right}
}

export async function confirmStorageRootLink(db: ApiDb, input: SourceRootMapInput & {sample?: boolean}, signal: AbortSignal,
  open: MappingOpen = openAliasSource, openCopy: OpenCopySource = openCopySource) {
  const pinned = pinSourceDb(db)
  db = pinned.db
  const left = normalizeAlias(input.left)
  const right = normalizeAlias(input.right)
  const {inspected, destination} = await inspectMapping(db, input, left, right, signal, open)
  signal.throwIfAborted()
  const source = mapStorageRoots(db, input)
  const done: SourceRootLinkItem[] = []
  const method = copyVerificationMethod(db)
  let sampled = 0
  const unavailableSources = new Set<string>()
  for (const item of inspected) {
    signal.throwIfAborted(); pinned.assertCurrent()
    if (item.status !== 'linked') { done.push(item); continue }
    let file: SourceObject
    try {
      const toAlias = destination || (relativeUnderAlias(item.toPath, left) != null ? left : right)
      file = await statMappedDestination(db, toAlias, item, signal, open, Boolean(destination))
    } catch {
      signal.throwIfAborted()
      done.push({...item, status: 'missing'})
      continue
    }
    const differentSize = item.difference === 'size'
    if (file.size !== (differentSize ? item.otherSize : item.size) || (destination && file.isDirectory)) {
      done.push({...item, status: file.isDirectory ? 'missing' : 'size_mismatch', otherSize: file.size})
      continue
    }
    // Fingerprints of files with different sizes never match, so there is nothing to compare.
    if (input.sample && !differentSize && sampled < SAMPLE_LIMIT) {
      sampled++
      try {
        let same: boolean
        if (destination) {
          same = await matchesStoredFingerprint(db, item, method, signal, pinned.assertCurrent, openCopy)
        } else {
          const fromAlias = relativeUnderAlias(item.fromPath, left) != null ? left : right
          const sourceKey = aliasIdentity(fromAlias)
          let leftPrint: Awaited<ReturnType<typeof fingerprintCopy>> | undefined
          if (!unavailableSources.has(sourceKey)) {
            try {
              leftPrint = await fingerprintCopy(db, item.fromPath, method, signal, pinned.assertCurrent, openCopy)
            } catch (err) {
              signal.throwIfAborted()
              pinned.assertCurrent()
              if (!isUnreachableCopyError(err, signal)) throw err
              if (fromAlias.kind !== 'local') unavailableSources.add(sourceKey)
            }
          }
          if (leftPrint) {
            const rightPrint = await fingerprintCopy(db, item.toPath, method, signal, pinned.assertCurrent, openCopy)
            same = leftPrint.file.size === rightPrint.file.size && (method === 'sha256'
              ? leftPrint.sha256 === rightPrint.sha256 : leftPrint.oshash === rightPrint.oshash)
          } else {
            same = await matchesStoredFingerprint(db, item, method, signal, pinned.assertCurrent, openCopy)
          }
        }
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
    pinned.assertCurrent()
    attachMappedCopy(db, item.mediaId, item.toPath, file, !destination, differentSize ? 'version' : 'copy')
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
  const incomingPath = input.kind === 'local' ? input.resourceKey : pathForAlias({
    kind: input.kind, connectionId: input.connectionId, rootKey: '',
  }, input.resourceKey)
  if (target.status === 'size_mismatch') {
    // Non-strict matching already attached this path to the card as a version with another size.
    const version = db.sqlite.prepare("SELECT 1 FROM verifiedMediaCopies WHERE mediaId = ? AND path = ? AND relationship = 'version'")
      .get(target.mediaId, canonicalPath(incomingPath))
    return version ? {...target, status: 'linked' as const} : target
  }
  const owner = ownerOfPath(db, incomingPath)
  if (owner && owner.mediaId !== target.mediaId) return {mediaId: owner.mediaId, status: 'occupied' as const, path: ''}
  return target
}
