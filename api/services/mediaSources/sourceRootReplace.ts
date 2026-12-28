import fs from 'fs'
import path from 'path'
import {randomUUID} from 'crypto'
import type {ApiDb} from '../../types/db'
import {parseNasMediaPath} from '../../../shared/remoteMedia'
import type {SourceRootReplaceMissing, SourceRootReplacePreview, SourceRootReplaceResult, StorageAliasInput} from '../../../shared/sourceRootMapping'
import {clearResolvedPathCache} from '../../../app/server/resolvePathCache'
import {loadInheritedFolderTagsForMediaRows} from '../mediaInheritedFolderTags'
import {invalidateMediaDerivedCaches} from '../mediaCacheInvalidation'
import {canonicalPath, TRUSTED_COPY_VERSION} from './copies'
import {pinSourceDb, sourceError} from './context'
import {sourceOperationLocks} from './operationLocks'
import {openAliasSource, type MappingOpen} from './sourceRootMapping'
import {joinRemoteRoot, normalizeAlias, pathForAlias, relativeUnderAlias} from './sourceRootPaths'

type UnicodeForm = 'same' | 'NFC' | 'NFD'
type CardRow = {id: number; path: string; trashOriginalPath: string | null; deletedAt: string | null; size: number | null}
type CopyRow = {id: string; mediaId: number; path: string; size: number; relationship: string; verificationMethod: string}
type LocationRow = {id: string; mediaId: number; connectionId: string; resourceKey: string}
type CardMove = {id: number; from: string; to: string; relativePath: string; size: number; trashed: boolean}
type CopyMove = {row: CopyRow; to: string}
type Roots = {from: StorageAliasInput; to: StorageAliasInput}

const SAMPLE_LIMIT = 12
const FORMS: UnicodeForm[] = ['same', 'NFC', 'NFD']
/** Failures of the connection itself. Anything else says something about one file only. */
const CONNECTION_FAILURES = new Set(['auth_required', 'network_error', 'credentials_required', 'connection_not_found', 'cancelled'])

const inForm = (value: string, form: UnicodeForm) => form === 'same' ? value : value.normalize(form)

function normalizeRoots(input: {left: StorageAliasInput; right: StorageAliasInput}): Roots {
  const from = normalizeAlias(input.left)
  const to = normalizeAlias(input.right)
  // Cloud providers address files by opaque IDs, so a new path cannot be derived from the old one.
  if ([from, to].some(alias => alias.kind !== 'local' && alias.kind !== 'nas')) throw sourceError('replace_unsupported', 400)
  if (from.kind === to.kind && (from.connectionId || '') === (to.connectionId || '')) {
    const inside = (child: string, parent: string) => {
      const relative = from.kind === 'local' ? path.relative(parent, child) : path.posix.relative(`/${parent}`, `/${child}`)
      return relative === '' || (relative !== '..' && !/^\.\.[\\/]/.test(relative) && !path.isAbsolute(relative))
    }
    if (inside(from.rootKey, to.rootKey) || inside(to.rootKey, from.rootKey)) throw sourceError('overlapping_roots', 400)
  }
  return {from, to}
}

/** Works out every new path from the database alone. */
function planReplacement(db: ApiDb, {from, to}: Roots, form: UnicodeForm) {
  const cards = db.sqlite.prepare('SELECT id, path, trashOriginalPath, deletedAt, filesize AS size FROM media').all() as CardRow[]
  const copies = db.sqlite.prepare('SELECT id, mediaId, path, size, relationship, verificationMethod FROM verifiedMediaCopies').all() as CopyRow[]
  const locations = db.sqlite.prepare(`SELECT l.id, l.mediaId, l.connectionId, l.resourceKey FROM mediaLocations l
    WHERE l.connectionId IN (?, ?)`).all(from.connectionId || '', to.connectionId || '') as LocationRow[]

  const owners = new Map<string, Set<number>>()
  const own = (filePath: string, mediaId: number) => {
    const key = canonicalPath(filePath)
    const ids = owners.get(key)
    if (ids) ids.add(mediaId)
    else owners.set(key, new Set([mediaId]))
  }
  const originalPath = (card: CardRow) => card.deletedAt && card.trashOriginalPath ? card.trashOriginalPath : card.path
  for (const card of cards) own(originalPath(card), card.id)
  for (const copy of copies) own(copy.path, copy.mediaId)
  for (const location of locations) {
    own(pathForAlias({kind: 'nas', connectionId: location.connectionId, rootKey: ''}, location.resourceKey), location.mediaId)
  }
  const takenByOther = (filePath: string, mediaId: number) => [...owners.get(filePath) || []].some(id => id !== mediaId)

  const nextPath = (filePath: string) => {
    const stored = relativeUnderAlias(filePath, from)
    if (!stored) return null
    const relativePath = inForm(stored, form)
    const next = pathForAlias(to, relativePath)
    // Names a remote path cannot represent (such as a backslash) stay where they are.
    return to.kind === 'nas' && !parseNasMediaPath(next) ? null : {relativePath, next}
  }

  const moves: CardMove[] = []
  const copyMoves: CopyMove[] = []
  let occupied = 0
  for (const card of cards) {
    const filePath = originalPath(card)
    const target = nextPath(filePath)
    if (!target) continue
    if (takenByOther(target.next, card.id)) { occupied++; continue }
    own(target.next, card.id)
    moves.push({id: card.id, from: filePath, to: target.next, relativePath: target.relativePath,
      size: Number(card.size) || 0, trashed: filePath !== card.path})
  }
  for (const row of copies) {
    const target = nextPath(row.path)
    if (!target || takenByOther(target.next, row.mediaId)) continue
    own(target.next, row.mediaId)
    copyMoves.push({row, to: target.next})
  }
  return {moves, copyMoves, copies, locations, occupied}
}

/** A few files spread over the whole folder. Names that depend on the Unicode form come first: only they can tell forms apart. */
export function pickReplaceSample<T extends {relativePath: string}>(items: T[], limit = SAMPLE_LIMIT): T[] {
  const spread = (list: T[], count: number) => list.length <= count ? list
    : Array.from({length: count}, (_, index) => list[Math.floor(index * list.length / count)])
  const formed = spread(items.filter(item => item.relativePath.normalize('NFC') !== item.relativePath.normalize('NFD')), Math.ceil(limit / 2))
  const picked = new Set(formed)
  return [...formed, ...spread(items.filter(item => !picked.has(item)), limit - formed.length)]
}

async function inspectReplacement(db: ApiDb, roots: Roots, signal: AbortSignal, open: MappingOpen) {
  const {to} = roots
  const base = planReplacement(db, roots, 'same')
  const active = base.moves.filter(move => !move.trashed)
  const sample = pickReplaceSample(active)
  const found: Record<UnicodeForm, number> = {same: 0, NFC: 0, NFD: 0}
  const missing: Record<UnicodeForm, SourceRootReplaceMissing[]> = {same: [], NFC: [], NFD: []}
  try {
    const opened = await open(db, to, signal)
    try {
      const root = to.kind === 'local' ? fs.statSync(to.rootKey).isDirectory() : (await opened.adapter.stat(to.rootKey, signal)).isDirectory
      if (!root) throw sourceError('destination_unavailable', 409)
      for (const item of sample) {
        const checked = new Map<string, SourceRootReplaceMissing | null>()
        for (const form of FORMS) {
          signal.throwIfAborted()
          const relativePath = inForm(item.relativePath, form)
          let problem = checked.get(relativePath)
          if (problem === undefined) {
            problem = null
            try {
              const file = await opened.adapter.stat(to.kind === 'local' ? pathForAlias(to, relativePath) : joinRemoteRoot(to.rootKey, relativePath), signal)
              if (file.isDirectory) problem = {path: relativePath, reason: 'missing'}
              else if (item.size && file.size !== item.size) problem = {path: relativePath, reason: 'size', savedSize: item.size, foundSize: file.size}
            } catch (err) {
              signal.throwIfAborted()
              const code = String((err as {code?: string}).code)
              if (CONNECTION_FAILURES.has(code)) throw err
              problem = {path: relativePath, reason: ['not_found', 'ENOENT', 'ENOTDIR'].includes(code) ? 'missing' : 'unreadable'}
            }
            checked.set(relativePath, problem)
          }
          if (problem) missing[form].push(problem)
          else found[form]++
        }
      }
    } finally { opened.close() }
  } catch (err) {
    signal.throwIfAborted()
    throw Object.assign(sourceError('destination_unavailable', 409), {cause: err})
  }
  const form = FORMS.reduce((best, next) => found[next] > found[best] ? next : best)
  const plan = form === 'same' ? base : planReplacement(db, roots, form)
  const example = plan.moves.find(move => !move.trashed)
  const preview: SourceRootReplacePreview = {
    total: plan.moves.filter(move => !move.trashed).length,
    occupied: plan.occupied,
    checked: sample.length,
    found: found[form],
    missing: missing[form],
    ...(example ? {example: {from: example.from, to: example.to}} : {}),
  }
  return {preview, form}
}

export async function previewSourceRootReplace(db: ApiDb, input: {left: StorageAliasInput; right: StorageAliasInput},
  signal: AbortSignal, open: MappingOpen = openAliasSource) {
  return (await inspectReplacement(db, normalizeRoots(input), signal, open)).preview
}

/**
 * Points library records from one root to another. Files are neither moved nor listed: a few samples confirm the new
 * root, and the version of every other remote file is learned when it is first opened (an empty version matches any).
 */
export async function replaceSourceRoot(db: ApiDb, input: {left: StorageAliasInput; right: StorageAliasInput},
  signal: AbortSignal, open: MappingOpen = openAliasSource): Promise<SourceRootReplaceResult> {
  const roots = normalizeRoots(input)
  const pinned = pinSourceDb(db)
  db = pinned.db
  const locks = [...new Set([roots.from, roots.to].map(alias => `${db.sqlite.name}:${alias.connectionId || 'local'}`))]
  if (locks.some(lock => sourceOperationLocks.has(lock))) throw sourceError('source_busy', 409)
  locks.forEach(lock => sourceOperationLocks.add(lock))
  try {
    const {preview, form} = await inspectReplacement(db, roots, signal, open)
    if (preview.checked && !preview.found) throw sourceError('replace_not_confirmed', 409)
    // Folder chips are inherited through the old path, so they are stored on the cards before it changes.
    const inherited = await loadInheritedFolderTagsForMediaRows(db,
      planReplacement(db, roots, form).moves.map(move => ({id: move.id, path: move.from})))
    signal.throwIfAborted(); pinned.assertCurrent()
    const updated = db.sqlite.transaction(() => commitReplacement(db, roots, form, inherited))()
    clearResolvedPathCache()
    invalidateMediaDerivedCaches()
    return {updated, occupied: preview.occupied, checked: preview.checked, found: preview.found}
  } finally { locks.forEach(lock => sourceOperationLocks.delete(lock)) }
}

function commitReplacement(db: ApiDb, {from, to}: Roots, form: UnicodeForm,
  inherited: Array<{mediaId: number; tagId: number; metaId: number}>) {
  // Planned again without awaiting anything, so changes made during the sample check are respected.
  const plan = planReplacement(db, {from, to}, form)
  const sql = db.sqlite
  const setPath = sql.prepare('UPDATE media SET path = ?, basename = ?, ext = ?, volumeId = NULL, relativePath = NULL WHERE id = ?')
  const setTrashPath = sql.prepare('UPDATE media SET trashOriginalPath = ?, volumeId = NULL, relativePath = NULL WHERE id = ?')
  for (const move of plan.moves) {
    if (move.trashed) { setTrashPath.run(move.to, move.id); continue }
    const basename = path.posix.basename(move.relativePath)
    const ext = path.posix.extname(basename)
    setPath.run(move.to, basename, to.kind === 'nas' ? ext.slice(1).toLowerCase() : ext, move.id)
  }

  const copyKey = (mediaId: number, filePath: string) => `${mediaId}:${canonicalPath(filePath)}`
  const copiesByPath = new Map(plan.copies.map(row => [copyKey(row.mediaId, row.path), row]))
  const dropCopy = sql.prepare('DELETE FROM verifiedMediaCopies WHERE id = ?')
  const prefer = sql.prepare('UPDATE mediaCopyPreferences SET copyId = ? WHERE mediaId = ? AND copyId = ?')
  // The bytes at the new path were not read; the first use compares them with the kept fingerprint.
  const moveCopy = sql.prepare(`UPDATE verifiedMediaCopies SET path = ?, version = ?, availability = 'unknown',
    volumeId = NULL, relativePath = NULL WHERE id = ?`)
  for (const {row, to: target} of plan.copyMoves) {
    const existing = copiesByPath.get(copyKey(row.mediaId, target))
    if (existing) {
      // Matched earlier as a second path. One row stays: the one with a real fingerprint, if the sizes agree.
      const keepMoved = existing.verificationMethod === 'mapped' && row.verificationMethod !== 'mapped'
        && existing.size === row.size && existing.relationship === row.relationship
      const [kept, dropped] = keepMoved ? [row, existing] : [existing, row]
      dropCopy.run(dropped.id)
      prefer.run(kept.id, row.mediaId, dropped.id)
      if (!keepMoved) continue
    }
    moveCopy.run(target, TRUSTED_COPY_VERSION, row.id)
  }

  const locationKey = (mediaId: number, connectionId: string, resourceKey: string) => `${mediaId}:${connectionId}:${resourceKey}`
  const locations = new Map<string, LocationRow[]>()
  for (const row of plan.locations) {
    const key = locationKey(row.mediaId, row.connectionId, row.resourceKey)
    locations.set(key, [...locations.get(key) || [], row])
  }
  const dropLocation = sql.prepare('DELETE FROM mediaLocations WHERE id = ?')
  const addLocation = sql.prepare(`INSERT INTO mediaLocations (id, mediaId, connectionId, resourceKey, version, availability)
    VALUES (?, ?, ?, ?, '', 'unknown')`)
  const handled = new Set<string>()
  for (const item of [...plan.moves.map(move => ({mediaId: move.id, from: move.from, to: move.to})),
    ...plan.copyMoves.map(move => ({mediaId: move.row.mediaId, from: move.row.path, to: move.to}))]) {
    const key = copyKey(item.mediaId, item.to)
    if (handled.has(key)) continue
    handled.add(key)
    const previous = parseNasMediaPath(item.from)
    if (previous) for (const row of locations.get(locationKey(item.mediaId, previous.connectionId, previous.relativePath)) || []) dropLocation.run(row.id)
    const next = parseNasMediaPath(item.to)
    if (next && !locations.has(locationKey(item.mediaId, next.connectionId, next.relativePath))) {
      addLocation.run(randomUUID(), item.mediaId, next.connectionId, next.relativePath)
    }
  }

  const moved = new Set(plan.moves.map(move => move.id))
  const addTag = sql.prepare('INSERT OR IGNORE INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?, ?, ?)')
  for (const tag of inherited) if (moved.has(tag.mediaId)) addTag.run(tag.mediaId, tag.tagId, tag.metaId)

  // Folder galleries are recognized by path; without this the next scan would replace them and lose their details.
  const galleries = sql.prepare("SELECT id, path FROM galleries WHERE kind = 'folder' AND path IS NOT NULL").all() as Array<{id: number; path: string}>
  const setGallery = sql.prepare('UPDATE OR IGNORE galleries SET path = ? WHERE id = ?')
  const folderAlias = from.kind === 'nas' ? `${pathForAlias(from, '').replace(/\/+$/, '')}` : ''
  for (const gallery of galleries) {
    const relative = gallery.path === folderAlias ? '' : relativeUnderAlias(gallery.path, from)
    if (relative == null) continue
    setGallery.run(pathForAlias(to, inForm(relative, form)).replace(/\\/g, '/').replace(/\/+$/, ''), gallery.id)
  }
  return plan.moves.filter(move => !move.trashed).length
}
