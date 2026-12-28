import {runLibraryBackgroundTask, runLibraryOperation} from '../libraryMaintenance'
import {updateVerifiedCopyPath} from '../mediaSources/copyPathUpdates'
import fs from 'fs'
import path from 'path'
import {createHash, randomUUID} from 'crypto'
import {Readable, Transform} from 'stream'
import {pipeline} from 'stream/promises'
import {and, eq, sql} from 'drizzle-orm'
import type {ApiDb} from '../../types/db'
import {originalOperationJobs, mediaLocations, offlineCopies, sourceConnections} from '../../db/schema/mediaSources'
import {media} from '../../db/schema/media'
import {createMediaRepository} from '../../db/repositories/media'
import {OriginalBatchSchema, type OriginalJob, type OriginalItem, type OriginalTarget} from '../../../shared/originalOperations'
import {nasMediaPath, isRemoteMediaPath} from '../../../shared/remoteMedia'
import {canonicalPath} from '../mediaSources/copies'
import {resolveMediaLocation, nasVersionMatches, ensureDriveConnection} from '../mediaSources/locations'
import {openSource, pinSourceDb, sourceError} from '../mediaSources/context'
import {offlineDirectory} from '../mediaSources/offline'
import {createLocalOriginalAdapter, localOriginalKey} from '../mediaSources/localAdapter'
import {createLocalOriginalPathCheck} from './localPathAccess'
import {normalizeNasRelativePath} from '../nas/transport'
import type {SourceWriteAdapter, SourceObject} from '../mediaSources/adapter'
import {clearResolvedPathCache} from '../../../app/server/resolvePathCache'
import {sourceOperationLocks} from '../mediaSources/operationLocks'
import {invalidateMediaDerivedCaches} from '../mediaCacheInvalidation'
import {sourceFailure} from '../../../shared/sourceErrors'
import {DriveFileIdSchema} from '../../../shared/cloudDrive'
import {runDriveOriginal} from './driveOperation'
import {runOriginalTransfer} from './transfer'
import {resolveCopySource} from './copySource'
import {resumableCopy} from './resumableCopy'
import {loadInheritedFolderTagsForMediaRows} from '../mediaInheritedFolderTags'
import {tagsInMedia} from '../../db/schema/tagsInMedia'
import {verifiedMediaCopies} from '../../db/schema/mediaCopies'

function directoryIdentity(file: string) {
  const dir = path.dirname(file)
  const info = fs.lstatSync(dir, {bigint: true})
  if (!info.isDirectory()) throw sourceError('invalid_path')
  return [info.dev, info.ino, fs.realpathSync(dir)].join(':')
}

function fileIdentity(file: string, includeChangeTime = true) {
  const info = fs.lstatSync(file, {bigint: true})
  if (!info.isFile()) throw sourceError('invalid_file')
  // Hard-link creation and removal change ctime even when the contents stay identical.
  return [info.dev, info.ino, info.size, info.mtimeNs, ...(includeChangeTime ? [info.ctimeNs] : [])].join(':')
}

/**
 * Receipts outlive a reboot or a reconnected drive, which can give the same volume another device number.
 * Inode, size, times and the real path still have to match.
 */
const sameReceipt = (current: string, stored: string) => {
  const withoutDevice = (value: string) => value.slice(value.indexOf(':') + 1)
  return withoutDevice(current) === withoutDevice(stored)
}

const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value))
// Session URLs authorize an upload and belong only in the private recovery journal.
const publicJob = (job: OriginalJob): OriginalJob => {
  const result = clone(job)
  const redact = (item: OriginalItem) => {
    if (item.drive) delete item.drive.uploadSession
    // Block lists grow with large files; polling needs only the visible byte progress.
    delete item.resume
    if (item.transfer) redact(item.transfer.upload)
  }
  result.items.forEach(redact)
  return result
}
const terminal = (item: OriginalItem) => item.state === 'completed' || item.state === 'skipped'
const absent = (err: unknown) => {
  const error = err as {code?: string | number; status?: number}
  return error.code === 'ENOENT' || error.code === 2 || error.code === 'not_found' || error.status === 404
}
/** Problems of the destination, connection or library: the next file would fail the same way. */
const BATCH_ERRORS = new Set(['no_space', 'auth_required', 'drive_write_authorization', 'network_error', 'library_changed', 'cancelled'])
const errorCode = (err: unknown) => {
  if (sourceFailure(err)) return sourceFailure(err)!
  const code = (err as {code?: string}).code || ''
  if (['EEXIST', 'EXISTS', 'conflict'].includes(code)) return 'conflict'
  if (code === 'file_changed') return 'source_changed'
  if (code === 'source_version_changed') return 'source_changed'
  if (['ENOSPC', 'EDQUOT'].includes(code)) return 'no_space'
  if (['EACCES', 'EPERM', 'permission_denied'].includes(code)) return 'permission_denied'
  if (absent(err)) return 'not_found'
  return ['invalid_path', 'invalid_file', 'source_changed', 'card_changed', 'size_mismatch', 'read_only', 'library_changed',
    'same_volume_required', 'cross_connection_move', 'ambiguous_result', 'upload_required', 'copy_not_verified', 'no_space', 'cancelled', 'auth_required', 'drive_write_authorization'].includes(code) ? code : 'operation_failed'
}

export function createOriginalOperationsService(publicDb: ApiDb, options: {
  open?: typeof openSource
  directory?: string
  checkpoint?: (item: OriginalItem) => void
} = {}) {
  let busy = false
  let disposed = false
  let controller: AbortController | undefined
  let runningJob: {id: string; sqlite: ApiDb['sqlite']} | undefined
  let initializedFor: unknown
  /** Library known to have nothing queued; the once-a-second tick then skips reading the whole job history. */
  let idleFor: unknown
  const uploads = new Set<string>()
  const directoryFor = (db: ApiDb) => options.directory || offlineDirectory(db) + '-uploads'
  const connectionVersion = (db: ApiDb, id: string) => {
    const row = db.drizzle.select().from(sourceConnections).where(eq(sourceConnections.id, id)).get()
    if (!row) throw sourceError('not_found', 404)
    return createHash('sha256').update(row.config + '\n' + row.credentialRef).digest('hex')
  }
  const persist = (db: ApiDb, job: OriginalJob) => {
    if (job.state === 'queued') idleFor = undefined
    const payload = JSON.stringify(job)
    db.drizzle.insert(originalOperationJobs).values({id: job.id, payload})
      .onConflictDoUpdate({target: originalOperationJobs.id, set: {payload}}).run()
  }
  const readJobs = (db: ApiDb) => db.drizzle.select().from(originalOperationJobs).orderBy(sql`rowid`).all().map(row => JSON.parse(row.payload) as OriginalJob)
  const load = (db: ApiDb, id: string) => {
    const row = db.drizzle.select().from(originalOperationJobs).where(eq(originalOperationJobs.id, id)).get()
    if (!row) throw sourceError('not_found', 404)
    return JSON.parse(row.payload) as OriginalJob
  }
  function initialize(db: ApiDb) {
    if (initializedFor === db.sqlite) return
    initializedFor = db.sqlite
    for (const job of readJobs(db)) {
      let changed = false
      if (job.state === 'running' && !(runningJob?.id === job.id && runningJob.sqlite === db.sqlite)) {
        job.state = 'interrupted'; changed = true
        for (const item of job.items) if (item.state === 'running') item.state = 'failed'
      }
      for (const item of job.items.filter(item => item.kind === 'upload')) {
        if (terminal(item)) fs.rmSync(spool(db, item), {force: true})
        else if (job.state === 'awaiting_upload' && !item.readyUpload && fs.existsSync(spool(db, item)) && fs.statSync(spool(db, item)).size === item.uploadSize) {
          item.readyUpload = true; changed = true
        }
      }
      for (const item of job.items.filter(item => item.kind === 'transfer' && terminal(item) && item.transfer)) {
        fs.rmSync(spool(db, item.transfer!.upload), {force: true})
      }
      if (job.state === 'awaiting_upload' && job.items.every(item => item.kind !== 'upload' || item.readyUpload)) { job.state = 'queued'; changed = true }
      if (changed) persist(db, job)
    }
  }
  const open = async (db: ApiDb, ref: OriginalTarget, signal: AbortSignal) => ref.connectionId
    ? (options.open || openSource)(db, ref.connectionId, signal) : createLocalOriginalAdapter()
  async function using<T>(db: ApiDb, ref: OriginalTarget, signal: AbortSignal, action: (adapter: SourceWriteAdapter) => Promise<T>) {
    signal.throwIfAborted()
    const adapter = await open(db, ref, signal)
    try { return await action(adapter) } finally { adapter.close() }
  }
  const stat = (db: ApiDb, ref: OriginalTarget, signal: AbortSignal) => using(db, ref, signal, a => a.stat(ref.key, signal))
  const maybeStat = async (db: ApiDb, ref: OriginalTarget, signal: AbortSignal) => {
    try { return await stat(db, ref, signal) } catch (err) { if (absent(err)) return undefined; throw err }
  }
  const cleanTarget = (ref: OriginalTarget): OriginalTarget => {
    if (ref.connectionId === 'google-drive') return {...ref, key: DriveFileIdSchema.parse(ref.key)}
    if (ref.connectionId) return {...ref, key: normalizeNasRelativePath(ref.key)}
    const key = localOriginalKey(ref.key)
    if (!createLocalOriginalPathCheck(publicDb)(key)) throw sourceError('invalid_path', 400)
    return {...ref, key}
  }
  const staged = (item: OriginalItem): OriginalTarget => {
    const target = item.target!
    const paths = target.connectionId ? path.posix : path
    return {...target, key: paths.join(paths.dirname(target.key), `.mediachips-${item.id}.part`)}
  }
  const spool = (db: ApiDb, item: OriginalItem) => path.join(directoryFor(db), `${item.id}.upload`)
  function snapshot(db: ApiDb, item: OriginalItem) {
    if (item.copyId) {
      const chosen = resolveCopySource(db, item.mediaId!, item.copyId)
      // Transferring registers the content as verified, so it must have been compared with the card before.
      if (item.kind === 'transfer' && !chosen.primary && (!chosen.copy.verified || chosen.unread)) throw sourceError('copy_not_verified')
      return {ref: chosen.ref, path: chosen.path, version: chosen.version}
    }
    const resolved = resolveMediaLocation(db, item.mediaId!)
    if (resolved.provider === 'local') {
      if (isRemoteMediaPath(resolved.path)) throw sourceError('read_only')
      return {ref: cleanTarget({key: resolved.path}), path: resolved.path, version: ''}
    }
    return {ref: {connectionId: resolved.location.connectionId, key: resolved.location.resourceKey}, path: resolved.card.path, version: resolved.location.version}
  }
  async function hash(db: ApiDb, ref: OriginalTarget, signal: AbortSignal, progress?: (bytes: number) => void) {
    return using(db, ref, signal, async adapter => {
      const result = await adapter.read(ref.key, undefined, signal)
      if (result.status !== 200) { if (!Buffer.isBuffer(result.body)) result.body.destroy(); throw sourceError('size_mismatch') }
      const digest = createHash('sha256')
      let bytes = 0
      for await (const chunk of Buffer.isBuffer(result.body) ? Readable.from([result.body]) : result.body) { signal.throwIfAborted(); digest.update(chunk); bytes += chunk.length; progress?.(bytes) }
      return digest.digest('hex')
    })
  }
  /** An alternate file must stay the same non-primary copy of this card; the card's own path is not involved. */
  function assertCopy(db: ApiDb, item: OriginalItem, paths: string[]) {
    let chosen: ReturnType<typeof resolveCopySource>
    try { chosen = resolveCopySource(db, item.mediaId!, item.copyId!) } catch { throw sourceError('card_changed') }
    if (chosen.primary || !paths.some(value => canonicalPath(value) === canonicalPath(chosen.path))) throw sourceError('card_changed')
  }
  function assertCard(db: ApiDb, item: OriginalItem, allowTarget = false) {
    if (!item.mediaId) return
    if (item.copyId) {
      const next = item.target && (item.target.connectionId ? nasMediaPath(item.target.connectionId, item.target.key) : item.target.key)
      return assertCopy(db, item, allowTarget && next ? [item.sourcePath!, next] : [item.sourcePath!])
    }
    const card = createMediaRepository(db.drizzle).findById(item.mediaId)
    const next = item.target && (item.target.connectionId ? nasMediaPath(item.target.connectionId, item.target.key) : item.target.key)
    if (!card || card.deletedAt || (card.path !== item.sourcePath && !(allowTarget && card.path === next))) throw sourceError('card_changed')
  }
  function assertLinkedCard(db: ApiDb, item: OriginalItem) {
    const card = createMediaRepository(db.drizzle).findById(item.mediaId!)
    const next = item.target!.connectionId ? nasMediaPath(item.target!.connectionId, item.target!.key) : item.target!.key
    if (item.copyId) return assertCopy(db, item, [next])
    if (!card || card.deletedAt || card.path !== next) throw sourceError('card_changed')
  }
  async function linkCard(db: ApiDb, item: OriginalItem, object: SourceObject, guard: () => void) {
    if (!item.mediaId) return
    assertCard(db, item, true)
    const target = item.target!
    const nextPath = target.connectionId ? nasMediaPath(target.connectionId, target.key) : target.key
    const basename = target.connectionId ? path.posix.basename(target.key) : path.basename(target.key)
    // Folder chips are inherited through the card's own path only.
    const inherited = item.copyId ? [] : await loadInheritedFolderTagsForMediaRows(db, [{id: item.mediaId!, path: item.sourcePath!}])
    guard(); assertCard(db, item, true)
    // Update every card referring to this physical original; titles and all relations stay intact.
    db.sqlite.transaction(() => {
      const linkedCards = db.drizzle.select({id: media.id}).from(media).where(eq(media.path, item.sourcePath!)).all()
      for (const cardId of new Set([item.mediaId!, ...linkedCards.map(card => card.id)])) updateVerifiedCopyPath(db, cardId, item.sourcePath!, nextPath)
      // The moved bytes were compared in full, so a chosen copy keeps its verification under the new version.
      if (item.copyId && item.digest) db.drizzle.update(verifiedMediaCopies).set({version: object.version, availability: 'available'})
        .where(and(eq(verifiedMediaCopies.mediaId, item.mediaId!), eq(verifiedMediaCopies.id, item.copyId))).run()
      db.drizzle.update(media).set({path: nextPath, basename, ext: target.connectionId ? path.extname(basename).slice(1).toLowerCase() : path.extname(basename)})
        .where(eq(media.path, item.sourcePath!)).run()
      for (const tag of inherited) db.drizzle.insert(tagsInMedia).values(tag).onConflictDoNothing().run()
      if (item.source?.connectionId) {
        const locations = db.drizzle.select().from(mediaLocations).where(eq(mediaLocations.connectionId, item.source.connectionId)).all()
          .filter(row => row.resourceKey === item.source!.key && row.mediaId === item.mediaId)
        for (const row of locations) {
          db.drizzle.update(mediaLocations).set({resourceKey: target.key, version: object.version, availability: 'available', lastVerifiedAt: new Date().toISOString()})
            .where(eq(mediaLocations.id, row.id)).run()
          // Same bytes remain valid after a rename, including existing offline copies.
          db.drizzle.update(offlineCopies).set({version: object.version}).where(eq(offlineCopies.locationId, row.id)).run()
        }
        // Inventory rows are advisory; clear old keys so a later reconcile cannot report the old path as a second original.
        db.sqlite.prepare('DELETE FROM sourceCatalogEntries WHERE resourceKey = ? AND rootId IN (SELECT id FROM sourceCatalogRoots WHERE connectionId = ?)').run(item.source.key, item.source.connectionId)
      }
    })()
    clearResolvedPathCache()
    invalidateMediaDerivedCaches()
  }
  async function runItem(db: ApiDb, job: OriginalJob, item: OriginalItem, signal: AbortSignal, assertCurrent: () => void) {
    const save = () => { assertCurrent(); persist(db, job); options.checkpoint?.(clone(item)) }
    const progress = (bytes: number) => { signal.throwIfAborted(); assertCurrent(); item.bytes = bytes; if (Date.now() - lastProgress > 250) { lastProgress = Date.now(); persist(db, job) } }
    let lastProgress = 0
    const linkOnly = item.organize || item.undoMove
    let undoReceipt: OriginalItem['moveReceipt']
    if (item.undoMove) {
      const prior = load(db, item.undoMove.jobId).items.find(row => row.id === item.undoMove!.itemId)
      if (!prior?.organize || prior.state !== 'completed' || !prior.moveReceipt || prior.mediaId !== item.mediaId
        || item.source?.connectionId || prior.target?.key !== item.source?.key || prior.source?.key !== item.target?.key
        || item.conflict !== 'fail') throw sourceError('card_changed')
      const receipt = prior.moveReceipt
      undoReceipt = receipt
      if (!sameReceipt(directoryIdentity(item.target!.key), receipt.from) || !sameReceipt(directoryIdentity(item.source!.key), receipt.to)) {
        throw sourceError('invalid_path')
      }
      if (['pending', 'prepared'].includes(item.phase) && !sameReceipt(fileIdentity(item.source!.key), receipt.file)) {
        throw sourceError('source_changed')
      }
    }
    if (item.organize && (item.source?.connectionId || item.sourcePath !== item.organize.source)) {
      throw sourceError('card_changed')
    }
    if (item.kind === 'transfer') {
      if (item.target) item.target = cleanTarget(item.target)
      await runOriginalTransfer({db, item, signal, save, commit: () => { assertCurrent(); persist(db, job) }, guard: assertCurrent, spool: child => spool(db, child), progress,
        open: ref => open(db, ref, signal), upload: child => runItem(db, job, child, signal, assertCurrent)})
      invalidateMediaDerivedCaches()
      return
    }
    if ((item.source?.connectionId === 'google-drive' && item.kind !== 'download') || item.target?.connectionId === 'google-drive') {
      if (item.source && item.target && ['rename', 'move'].includes(item.kind) && item.source.connectionId !== item.target.connectionId) throw sourceError('cross_connection_move')
      assertCard(db, item)
      if (item.target) item.target = cleanTarget(item.target)
      const previous = job.items.slice(0, job.items.indexOf(item)).some(row => row.mediaId === item.mediaId && row.copyId === item.copyId && row.state === 'completed' && ['rename', 'move'].includes(row.kind))
      if (item.mediaId && previous && item.phase === 'pending') item.version = snapshot(db, item).version
      await using(db, item.source || item.target!, signal, async adapter => {
        if (!adapter.drive) throw sourceError('read_only')
        await runDriveOriginal({db, item, transport: adapter.drive, signal, save, spool: spool(db, item), progress,
          guard: () => { signal.throwIfAborted(); assertCurrent(); assertCard(db, item) }})
      })
      invalidateMediaDerivedCaches()
      return
    }
    if (item.phase === 'pending') {
      if (item.target) item.target = cleanTarget(item.target)
      if (item.mediaId) {
        const source = snapshot(db, item)
        const precedingMove = job.items.slice(0, job.items.indexOf(item)).reverse().find(previous => previous.mediaId === item.mediaId && previous.copyId === item.copyId
          && previous.state === 'completed' && ['rename', 'move'].includes(previous.kind))
        const precedingPath = precedingMove?.target && (precedingMove.target.connectionId ? nasMediaPath(precedingMove.target.connectionId, precedingMove.target.key) : precedingMove.target.key)
        if (precedingPath === source.path) item.sourcePath = precedingPath
        if (item.sourcePath && item.sourcePath !== source.path) throw sourceError('card_changed')
        item.source = source.ref; item.sourcePath = source.path
        const info = await stat(db, source.ref, signal)
        if (info.isDirectory) throw sourceError('invalid_file')
        if (source.version && !nasVersionMatches(source.version, info.version)) throw sourceError('source_changed')
        if (item.resume && (item.resume.sourceVersion !== info.version || item.resume.sourceSize !== info.size)) throw sourceError('source_changed')
        item.version = info.version; item.total = info.size
        if (item.kind === 'rename' || item.kind === 'move') {
          if (item.target?.connectionId !== source.ref.connectionId) throw sourceError('cross_connection_move')
          if (item.kind === 'rename') {
            const p = source.ref.connectionId ? path.posix : path
            if (p.dirname(source.ref.key) !== p.dirname(item.target!.key)) throw sourceError('invalid_path')
          }
          if (source.ref.key === item.target!.key) { item.state = 'skipped'; save(); return }
        }
      }
      if (item.kind === 'upload') {
        if (!item.readyUpload) throw sourceError('upload_required')
        item.total = item.uploadSize!
        item.digest = await hash(db, {key: spool(db, item)}, signal)
      }
      if (item.target) {
        const target = item.target
        const exists = await maybeStat(db, target, signal)
        if (exists) {
          if (item.conflict === 'skip') {
            if (['download', 'upload'].includes(item.kind) || (item.source && !item.source.connectionId && item.localLink === false)) {
              const partial = staged(item)
              if (await maybeStat(db, partial, signal)) await using(db, partial, signal, async a => a.remove!(partial.key, signal))
            }
            item.state = 'skipped'; save(); return
          }
          if (item.conflict !== 'keep-both') throw sourceError('conflict')
          const p = target.connectionId ? path.posix : path
          const ext = item.kind === 'mkdir' ? '' : p.extname(target.key)
          const stem = target.key.slice(0, target.key.length - ext.length)
          let found = false
          for (let n = 1; n <= 10000; n++) {
            const key = `${stem} (${n})${ext}`
            if (!await maybeStat(db, {...target, key}, signal)) { target.key = key; found = true; break }
          }
          if (!found) throw sourceError('conflict')
        }
        // Do not publish into another card's location, even when its original is missing.
        if (['rename', 'move'].includes(item.kind)) {
          const next = target.connectionId ? nasMediaPath(target.connectionId, target.key) : target.key
          if (createMediaRepository(db.drizzle).findByPaths([next]).length) throw sourceError('conflict')
          if (item.copyId && db.drizzle.select({id: verifiedMediaCopies.id}).from(verifiedMediaCopies)
            .where(and(eq(verifiedMediaCopies.mediaId, item.mediaId!), eq(verifiedMediaCopies.path, next))).get()) throw sourceError('conflict')
        }
      }
      item.phase = 'prepared'; save()
    }
    assertCard(db, item, ['published', 'linked', 'removed'].includes(item.phase) && ['rename', 'move'].includes(item.kind))
    const checkVersion = async () => {
      const current = await stat(db, item.source!, signal)
      if (current.version !== item.version || current.isDirectory || current.size !== item.total) throw sourceError('source_changed')
    }
    if (item.organize && ['prepared', 'mutating'].includes(item.phase)) {
      directoryIdentity(item.source!.key)
      const root = localOriginalKey(item.organize.root)
      const relative = path.relative(root, path.dirname(item.target!.key))
      if (!relative || path.isAbsolute(relative) || relative.split(path.sep).includes('..')) throw sourceError('invalid_path')
      // Never follow an existing tag directory through a symlink or junction.
      let current = root
      const device = fs.lstatSync(item.source!.key, {bigint: true}).dev
      const checkFolder = () => {
        const info = fs.lstatSync(current, {bigint: true})
        if (!info.isDirectory()) throw sourceError('invalid_path')
        if (info.dev !== device) throw sourceError('same_volume_required')
      }
      checkFolder()
      for (const segment of relative.split(path.sep)) {
        current = path.join(current, segment)
        try {
          fs.mkdirSync(current)
        } catch (error) {
          if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error
        }
        checkFolder()
      }
    }
    if (['rename', 'move'].includes(item.kind) && !item.source!.connectionId && item.localLink === undefined) {
      item.localLink = fs.statSync(item.source!.key).dev === fs.statSync(path.dirname(item.target!.key)).dev
      save()
    }
    if (linkOnly && !item.localLink) throw sourceError('same_volume_required')
    if (item.kind === 'delete') {
      if (item.phase === 'prepared') { await checkVersion(); item.phase = 'mutating'; save() }
      const exists = await maybeStat(db, item.source!, signal)
      if (exists) {
        await checkVersion()
        assertCurrent(); assertCard(db, item)
        await using(db, item.source!, signal, async a => {
          if (!a.remove) throw sourceError('read_only')
          if ((await a.stat(item.source!.key, signal)).version !== item.version) throw sourceError('source_changed')
          await a.remove(item.source!.key, signal)
        })
      }
      // Deleting bytes never trashes/purges the card.
      const removedPath = item.copyId ? canonicalPath(item.sourcePath!) : item.source!.connectionId ? nasMediaPath(item.source!.connectionId, item.source!.key) : item.source!.key
      db.drizzle.update(verifiedMediaCopies).set({availability: 'unavailable'}).where(eq(verifiedMediaCopies.path, removedPath)).run()
      if (item.source!.connectionId) {
        const rows = db.drizzle.select().from(mediaLocations).where(eq(mediaLocations.connectionId, item.source!.connectionId)).all()
        for (const row of rows.filter(row => row.resourceKey === item.source!.key)) db.drizzle.update(mediaLocations).set({availability: 'unavailable'}).where(eq(mediaLocations.id, row.id)).run()
      }
      item.phase = 'removed'; save()
    } else if (item.kind === 'mkdir') {
      if (item.phase === 'prepared') { item.phase = 'mutating'; save(); await using(db, item.target!, signal, async a => { if (!a.mkdir) throw sourceError('read_only'); await a.mkdir(item.target!.key, signal) }) }
      if (!(await stat(db, item.target!, signal)).isDirectory) throw sourceError('conflict')
      item.phase = 'published'; save()
    } else if (['rename', 'move'].includes(item.kind) && item.source!.connectionId) {
      if (item.phase === 'prepared' || item.phase === 'mutating') {
        const from = await maybeStat(db, item.source!, signal)
        const to = await maybeStat(db, item.target!, signal)
        if (from) {
          await checkVersion()
          if (to) throw sourceError('conflict')
          if (!item.digest) { item.digest = await hash(db, item.source!, signal, progress); await checkVersion(); save() }
          item.phase = 'mutating'; save()
          assertCurrent(); assertCard(db, item)
          await using(db, item.source!, signal, async a => {
            if (!a.move) throw sourceError('read_only')
            if ((await a.stat(item.source!.key, signal)).version !== item.version) throw sourceError('source_changed')
            await a.move(item.source!.key, item.target!.key, signal)
          })
        } else if (!to || !item.digest || to.size !== item.total || await hash(db, item.target!, signal) !== item.digest) throw sourceError('ambiguous_result')
        item.phase = 'published'; save()
      }
      const target = await stat(db, item.target!, signal)
      if (!item.digest || target.size !== item.total || await hash(db, item.target!, signal) !== item.digest) throw sourceError('source_changed')
      assertCurrent(); await linkCard(db, item, target, assertCurrent); item.phase = 'linked'; save()
    } else if (['rename', 'move'].includes(item.kind) && !item.source!.connectionId && item.localLink) {
      // Same-volume moves publish a hard link to the complete original. This
      // refuses a racing destination and needs no second full-sized copy.
      item.localLink = true
      let source = await maybeStat(db, item.source!, signal)
      let target = await maybeStat(db, item.target!, signal)
      const identity = (version: string) => version.split(':').slice(0, 4).join(':')
      const expected = identity(item.version!)
      if (source && identity(source.version) !== expected) throw sourceError('source_changed')
      if (target && item.phase === 'prepared') throw sourceError('conflict')
      if (target && identity(target.version) !== expected) throw sourceError(['published', 'linked', 'removed'].includes(item.phase) ? 'source_changed' : 'conflict')
      if (!target) {
        if (linkOnly && item.phase !== 'prepared' && item.phase !== 'mutating') throw sourceError('source_changed')
        await checkVersion(); item.phase = 'mutating'; save()
        assertCurrent(); assertCard(db, item)
        if (undoReceipt) {
          if (!sameReceipt(fileIdentity(item.source!.key), undoReceipt.file)) throw sourceError('source_changed')
          if (!sameReceipt(directoryIdentity(item.target!.key), undoReceipt.from) || !sameReceipt(directoryIdentity(item.source!.key), undoReceipt.to)) {
            throw sourceError('invalid_path')
          }
        }
        try { await fs.promises.link(item.source!.key, item.target!.key) }
        catch (err) {
          if (['EXDEV', 'ENOTSUP', 'EOPNOTSUPP', 'EPERM'].includes((err as NodeJS.ErrnoException).code || '')) {
            if (linkOnly) throw sourceError('same_volume_required')
            item.localLink = false; item.phase = 'prepared'; save()
            return runItem(db, job, item, signal, assertCurrent)
          }
          throw err
        }
        target = await stat(db, item.target!, signal)
      }
      if (identity(target.version) !== expected) throw sourceError('source_changed')
      source = await maybeStat(db, item.source!, signal)
      if (source) {
        if (identity(source.version) !== expected) throw sourceError('source_changed')
        // Creating a hard link changes ctime, but not the inode or its content.
        item.version = source.version
      }
      if (item.phase !== 'linked' && item.phase !== 'removed') {
        item.phase = 'published'; save()
        await linkCard(db, item, target, assertCurrent); item.phase = 'linked'; save()
      }
      if (source) {
        if (identity((await stat(db, item.target!, signal)).version) !== expected) throw sourceError('source_changed')
        await checkVersion(); assertCurrent(); assertLinkedCard(db, item); signal.throwIfAborted()
        if (linkOnly) {
          const from = directoryIdentity(item.source!.key)
          const to = directoryIdentity(item.target!.key)
          if (undoReceipt && (!sameReceipt(from, undoReceipt.to) || !sameReceipt(to, undoReceipt.from))) throw sourceError('invalid_path')
          const identityBefore = fileIdentity(item.source!.key, false)
          if (identityBefore !== fileIdentity(item.target!.key, false)) throw sourceError('source_changed')
          await fs.promises.unlink(item.source!.key)
          if (item.organize) {
            const file = fileIdentity(item.target!.key)
            if (file.startsWith(identityBefore + ':')) item.moveReceipt = {from, to, file}
          }
        } else await fs.promises.unlink(item.source!.key)
      }
      item.phase = 'removed'; save()
    } else {
      // Copies publish only from a verified, uniquely owned staging file.
      const stage = staged(item)
      if (item.phase === 'prepared') {
        await using(db, stage, signal, async adapter => { if (!adapter.write || !adapter.move) throw sourceError('read_only') })
        if (item.source) await checkVersion()
        const source = item.source || {key: spool(db, item)}
        item.digest = await resumableCopy({item, source, destination: stage, signal,
          open: ref => open(db, ref, signal), guard: () => { assertCurrent(); assertCard(db, item) }, save, progress,
          expectedVersion: item.source ? item.version : undefined})
        if (item.source) await checkVersion()
        if (item.digest !== await hash(db, stage, signal)) throw sourceError('size_mismatch')
        delete item.resume
        item.phase = 'mutating'; save()
      }
      if (item.phase === 'mutating') {
        const target = await maybeStat(db, item.target!, signal)
        if (target) {
          const leftStage = await maybeStat(db, stage, signal)
          if (leftStage) {
            if (stage.connectionId) throw sourceError('conflict')
            const a = fs.lstatSync(stage.key), b = fs.lstatSync(item.target!.key)
            if (a.ino !== b.ino || a.dev !== b.dev) throw sourceError('conflict')
          }
          if (target.isDirectory || target.size !== item.total || await hash(db, item.target!, signal) !== item.digest) throw sourceError('conflict')
        } else {
          if ((await stat(db, stage, signal)).size !== item.total || await hash(db, stage, signal) !== item.digest) throw sourceError('size_mismatch')
          assertCurrent(); assertCard(db, item)
          await using(db, stage, signal, async a => { if (!a.move) throw sourceError('read_only'); await a.move(stage.key, item.target!.key, signal) })
        }
        item.phase = 'published'; save()
      }
      if (['rename', 'move'].includes(item.kind)) {
        const published = await stat(db, item.target!, signal)
        if (published.isDirectory || published.size !== item.total || await hash(db, item.target!, signal) !== item.digest) throw sourceError('source_changed')
        if (item.phase === 'published') {
          assertCurrent(); await linkCard(db, item, await stat(db, item.target!, signal), assertCurrent); item.phase = 'linked'; save()
        }
        // The card already points to a complete target. A failed unlink is retryable.
        const source = await maybeStat(db, item.source!, signal)
        if (source) {
          const before = await stat(db, item.target!, signal)
          if (before.size !== item.total || await hash(db, item.target!, signal) !== item.digest
            || (await stat(db, item.target!, signal)).version !== before.version) throw sourceError('source_changed')
          await checkVersion(); assertCurrent(); assertLinkedCard(db, item)
          await using(db, item.source!, signal, async a => a.remove!(item.source!.key, signal))
        }
        item.phase = 'removed'; save()
      }
      // A crash between hard-link publication and unlink may leave a complete stage.
      if (await maybeStat(db, stage, signal)) await using(db, stage, signal, async a => a.remove!(stage.key, signal))
    }
    item.state = 'completed'; item.bytes = item.total; delete item.error; save()
    invalidateMediaDerivedCaches()
    if (item.kind === 'upload') fs.rmSync(spool(db, item), {force: true})
  }
  async function tickWork() {
    if (busy || disposed) return
    const pinned = pinSourceDb(publicDb)
    initialize(pinned.db)
    if (idleFor === pinned.db.sqlite) return
    const job = readJobs(pinned.db).find(job => job.state === 'queued')
    if (!job) { idleFor = pinned.db.sqlite; return }
    const locks = [...new Set(job.items.flatMap(item => [item.source, item.target].filter((ref): ref is OriginalTarget => !!ref).map(ref => `${pinned.db.sqlite.name}:${ref.connectionId || 'local'}`)))]
    if (locks.some(lock => sourceOperationLocks.has(lock))) return
    locks.forEach(lock => sourceOperationLocks.add(lock))
    busy = true; controller = new AbortController(); runningJob = {id: job.id, sqlite: pinned.db.sqlite}
    const signal = controller.signal
    const assertCurrent = () => {
      pinned.assertCurrent()
      for (const [id, version] of Object.entries(job.connectionVersions || {})) if (connectionVersion(pinned.db, id) !== version) throw sourceError('source_changed')
    }
    try {
      job.state = 'running'; persist(pinned.db, job)
      for (const item of job.items) {
        if (terminal(item)) continue
        item.state = 'running'; persist(pinned.db, job)
        try {
          await runItem(pinned.db, job, item, signal, assertCurrent)
          if (item.kind === 'upload' && terminal(item)) fs.rmSync(spool(pinned.db, item), {force: true})
        } catch (err) { item.state = 'failed'; item.error = signal.aborted ? 'cancelled' : errorCode(err); persist(pinned.db, job)
          if (!job.continueOnError || BATCH_ERRORS.has(item.error)) break
        }
        if (signal.aborted) break
        try { pinned.assertCurrent() } catch { break }
      }
      job.state = job.items.every(terminal) ? 'completed' : 'failed'; persist(pinned.db, job)
    } finally { busy = false; controller = undefined; runningJob = undefined; locks.forEach(lock => sourceOperationLocks.delete(lock)) }
  }
  const tick = () => runLibraryBackgroundTask(tickWork)
  const wake = () => { void Promise.resolve().then(tick).catch(() => {}) }
  return {
    jobs() { const {db} = pinSourceDb(publicDb); initialize(db); return readJobs(db).map(publicJob) },
    job(id: string) { const {db} = pinSourceDb(publicDb); initialize(db); return publicJob(load(db, id)) },
    create(input: unknown) {
      const parsed = OriginalBatchSchema.parse(input)
      const {db} = pinSourceDb(publicDb); initialize(db)
      const job: OriginalJob = {id: randomUUID(), createdAt: new Date().toISOString(), state: parsed.items.some(item => item.kind === 'upload') ? 'awaiting_upload' : 'queued',
        ...(parsed.continueOnError ? {continueOnError: true} : {}),
        items: parsed.items.map(item => ({...item, id: randomUUID(), state: 'pending', phase: 'pending', bytes: 0, total: item.uploadSize || 0}))}
      // Capture identity at submission; queued operations cannot silently act on a relinked card.
      if (job.items.some(item => item.target?.connectionId === 'google-drive')) ensureDriveConnection(db)
      // The card's own file keeps the ordinary path, which also updates the card.
      for (const item of job.items) if (item.copyId && resolveCopySource(db, item.mediaId!, item.copyId).primary) delete item.copyId
      for (const item of job.items) if (item.target) item.target = cleanTarget(item.target)
      for (const item of job.items) if (item.mediaId) { const initial = snapshot(db, item); item.sourcePath = initial.path; item.source = initial.ref; item.version = initial.version }
      job.connectionVersions = Object.fromEntries([...new Set(job.items.flatMap(item => [item.source?.connectionId, item.target?.connectionId]).filter((id): id is string => !!id))]
        .map(id => [id, connectionVersion(db, id)]))
      persist(db, job); wake(); return publicJob(job)
    },
    retry(id: string, conflict?: OriginalItem['conflict']) {
      const {db} = pinSourceDb(publicDb); initialize(db)
      const job = load(db, id)
      if (!['failed', 'interrupted'].includes(job.state)) throw sourceError('conflict')
      for (const item of job.items) if (!terminal(item)) {
        // A refused publication has not changed the original. Re-plan only
        // those destinations; an ambiguous or already published move keeps its checkpoint.
        if (item.error === 'conflict' && conflict && item.transfer) {
          const child = item.transfer.upload
          if (!child.drive && ['prepared', 'mutating'].includes(child.phase)) child.phase = 'pending'
        } else if (item.error === 'conflict' && conflict && !item.drive && ['prepared', 'mutating'].includes(item.phase)) item.phase = 'pending'
        item.state = 'pending'; delete item.error
        if (conflict && !item.undoMove) item.conflict = conflict
      }
      job.state = job.items.some(item => item.kind === 'upload' && !item.readyUpload) ? 'awaiting_upload' : 'queued'
      persist(db, job); wake(); return publicJob(job)
    },
    upload(id: string, itemId: string, input: Readable) {
      return runLibraryOperation(async () => {
        const pinned = pinSourceDb(publicDb); initialize(pinned.db)
        const job = load(pinned.db, id)
        const item = job.items.find(item => item.id === itemId && item.kind === 'upload')
        if (!item || job.state !== 'awaiting_upload' || item.readyUpload || uploads.size) throw sourceError('conflict')
        uploads.add(itemId)
        const dir = directoryFor(pinned.db)
        fs.mkdirSync(dir, {recursive: true, mode: 0o700})
        const filename = spool(pinned.db, item)
        const temporary = filename + '.part'
        let bytes = 0, last = 0
        try {
          fs.rmSync(temporary, {force: true})
          fs.rmSync(filename, {force: true})
          if (fs.statfsSync(dir).bavail * fs.statfsSync(dir).bsize < item.uploadSize!) throw sourceError('no_space')
          await pipeline(input, new Transform({transform(chunk: Buffer, _encoding, callback) {
            try {
              pinned.assertCurrent(); bytes += chunk.length
              if (bytes > item.uploadSize!) throw sourceError('size_mismatch')
              item.bytes = bytes
              if (Date.now() - last > 250) { last = Date.now(); persist(pinned.db, job) }
              callback(null, chunk)
            } catch (err) { callback(err as Error) }
          }}), fs.createWriteStream(temporary, {flags: 'w', mode: 0o600}))
          pinned.assertCurrent()
          if (bytes !== item.uploadSize) throw sourceError('size_mismatch')
          fs.renameSync(temporary, filename); item.readyUpload = true; item.bytes = 0; delete item.error
          if (job.items.every(row => row.kind !== 'upload' || row.readyUpload)) job.state = 'queued'
          persist(pinned.db, job); wake(); return publicJob(job)
        } catch (err) { item.error = errorCode(err); persist(pinned.db, job); throw err }
        finally { uploads.delete(itemId); fs.rmSync(temporary, {force: true}) }
      })
    },
    cancel(id: string) {
      const {db} = pinSourceDb(publicDb)
      const job = load(db, id)
      if (job.state === 'running' && runningJob?.id === id && runningJob.sqlite === db.sqlite) { controller?.abort(); return }
      if (job.state === 'queued') { job.state = 'interrupted'; persist(db, job) }
    },
    tick,
    dispose() { disposed = true; controller?.abort() },
  }
}
