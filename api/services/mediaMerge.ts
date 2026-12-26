import {copyAutomaticTagEvidence} from '../db/repositories/automaticTags'
import {parseCloudMediaPath} from '../../shared/cloudAccounts'
import {parseNasMediaPath} from '../../shared/remoteMedia'
import {parseDriveMediaPath} from '../../shared/cloudDrive'
import {sourceOperationLocks} from './mediaSources/operationLocks'
import {loadSimilarityItems, readDuplicatePolicy} from './duplicateSimilarity'
import {compareSimilarity} from '../../shared/duplicateSimilarity'
import {openCopySource, fingerprintCopy, canonicalPath, TRUSTED_COPY_VERSION} from './mediaSources/copies'
import type {SourceWriteAdapter} from './mediaSources/adapter'
import {verifyCopiesForMerge, remapVerifiedCopies} from './mediaSources/copies'
import {pinSourceDb} from './mediaSources/context'
import {verifiedMediaCopies, mediaCopyPreferences} from '../db/schema/mediaCopies'
import {eq, inArray} from 'drizzle-orm'
import type {ApiDb} from '../types/db'
import {media} from '../db/schema/media'
import {mediaLocations} from '../db/schema/mediaSources'
import {tagsInMedia} from '../db/schema/tagsInMedia'
import {valuesInMedia} from '../db/schema/valuesInMedia'
import {mediaInPlaylists} from '../db/schema/mediaInPlaylists'
import {marks} from '../db/schema/marks'
import {faces} from '../db/schema/faces'
import {videoMetadata} from '../db/schema/videoMetadata'
import {imageMetadata} from '../db/schema/imageMetadata'
import {textContent} from '../db/schema/textContent'
import {comicMetadata} from '../db/schema/comicMetadata'
import {nowIso} from '../db/utils/timestamps'
import {uniquePositiveIds} from '../utils/uniqueIds'
import {createMediaTypesRepository} from '../db/repositories/mediaTypes'
import type {MediaRow} from '../db/repositories/media'
import {isVirtualZipPath} from '../../shared/zipPath'
import {isRemoteMediaPath} from '../../shared/remoteMedia'
import {apiErrorMessage} from '../types/errors'
import {deleteMediaGeneratedAssets, unlinkResolvedPath} from './localAssetCleanup'
import {invalidateMediaDerivedCaches} from './mediaCacheInvalidation'
import {
  foldMediaPresetFields,
  planMediaValuesToInsert,
  planNearDuplicateMarkIdsToDelete,
  remapMediaTagLinksToSurvivor,
  remapPlaylistLinksToSurvivor,
} from './mediaMergeRemap'

export class MediaMergeError extends Error {
  status: number

  constructor(message: string, status = 400) {
    super(message)
    this.name = 'MediaMergeError'
    this.status = status
  }
}

export interface MergeMediaInput {
  survivorId: number
  sourceIds: number[]
  withFile?: boolean
  similarity?: boolean
  confirmFileDeletion?: boolean
  deleteSourceIds?: number[]
  /** Keep any unreadable file (including the survivor's) as a backup copy, even without a catalog fingerprint. */
  trustUnavailable?: boolean
  signal?: AbortSignal
}

/** Real disk paths for losers; skip empty and virtual ZIP entry paths. */
export function loserPathsToUnlink(
  losers: Array<{path?: string | null}>,
): string[] {
  const paths: string[] = []
  for (const row of losers) {
    const filePath = String(row.path || '')
    if (!filePath || isVirtualZipPath(filePath) || isRemoteMediaPath(filePath)) continue
    paths.push(filePath)
  }
  return paths
}

export async function maybeUnlinkMergedLoserFiles(
  withFile: boolean,
  losers: Array<{path?: string | null}>,
  unlink: (filePath: string) => Promise<boolean> = unlinkResolvedPath,
): Promise<void> {
  if (!withFile) return

  for (const filePath of loserPathsToUnlink(losers)) {
    try {
      const deleted = await unlink(filePath)
      if (!deleted) {
        console.log(`${filePath} is unavailable.`)
      }
    } catch (error) {
      console.error(`Failed to delete media file ${filePath}:`, apiErrorMessage(error))
    }
  }
}

export interface MergeMediaResult {
  survivor: MediaRow
  deletedIds: number[]
  fileWarnings?: string[]
  /** Source files that could not be read; kept as unavailable backup copies, re-checked when they return. */
  unavailableCopyPaths?: string[]
  migrated: {
    tagLinks: number
    values: number
    marks: number
    playlists: number
  }
}

type MergeTx = Parameters<Parameters<ApiDb['drizzle']['transaction']>[0]>[0]

/** Two copies of one comic were read as separate cards: keep the furthest place, then drop the merged rows. */
function foldComicProgress(tx: MergeTx, survivorId: number, sourceIds: number[]) {
  const survivor = tx.select().from(comicMetadata).where(eq(comicMetadata.mediaId, survivorId)).get()
  const sources = tx.select().from(comicMetadata).where(inArray(comicMetadata.mediaId, sourceIds)).all()
  if (!sources.length) return
  if (survivor) {
    const same = [survivor, ...sources.filter((row) => row.pageCount === survivor.pageCount)]
    tx.update(comicMetadata).set({
      currentPage: Math.max(...same.map((row) => row.currentPage ?? 0)),
      finished: same.some((row) => row.finished) ? 1 : 0,
      readAt: same.map((row) => row.readAt).filter((at): at is string => Boolean(at)).sort().pop() ?? null,
    }).where(eq(comicMetadata.mediaId, survivorId)).run()
  }
  tx.delete(comicMetadata).where(inArray(comicMetadata.mediaId, sourceIds)).run()
}

export function mergeMediaItemsTx(
  tx: MergeTx,
  input: MergeMediaInput,
): MergeMediaResult {
  const survivorId = Number(input.survivorId)
  const sourceIds = uniquePositiveIds(input.sourceIds).filter((id) => id !== survivorId)

  if (!Number.isFinite(survivorId) || survivorId <= 0) {
    throw new MediaMergeError('survivorId is required')
  }
  if (!sourceIds.length) {
    throw new MediaMergeError('At least one source media item is required')
  }

  const allIds = [survivorId, ...sourceIds]
  const mediaRows = tx.select().from(media).where(inArray(media.id, allIds)).all()
  if (mediaRows.length !== allIds.length) {
    throw new MediaMergeError('One or more media items were not found', 404)
  }

  const mediaTypeId = Number(mediaRows[0]?.mediaTypeId)
  if (!Number.isFinite(mediaTypeId) || mediaTypeId <= 0) {
    throw new MediaMergeError('Media type is required')
  }
  for (const row of mediaRows) {
    if (Number(row.mediaTypeId) !== mediaTypeId) {
      throw new MediaMergeError('All media items must belong to the same media type')
    }
  }

  const survivor = mediaRows.find((row) => row.id === survivorId)!
  const sources = mediaRows.filter((row) => row.id !== survivorId)
  const migrated = {
    tagLinks: 0,
    values: 0,
    marks: 0,
    playlists: 0,
  }

  copyAutomaticTagEvidence(tx, 'mediaId', sourceIds, survivorId)

  // tagsInMedia: union onto survivor
  const tagLinks = tx.select()
    .from(tagsInMedia)
    .where(inArray(tagsInMedia.mediaId, sourceIds))
    .all()

  if (tagLinks.length) {
    const rows = remapMediaTagLinksToSurvivor(tagLinks, survivorId)
    const inserted = tx.insert(tagsInMedia)
      .values(rows)
      .onConflictDoNothing()
      .returning()
      .all()
    migrated.tagLinks = inserted.length || rows.length
    tx.delete(tagsInMedia).where(inArray(tagsInMedia.mediaId, sourceIds)).run()
  }

  // valuesInMedia: survivor wins; copy missing metaIds only
  const survivorValues = tx.select()
    .from(valuesInMedia)
    .where(eq(valuesInMedia.mediaId, survivorId))
    .all()
  const survivorMetaIds = new Set(survivorValues.map((row) => row.metaId))

  const sourceValues = tx.select()
    .from(valuesInMedia)
    .where(inArray(valuesInMedia.mediaId, sourceIds))
    .all()

  const valuesToInsert = planMediaValuesToInsert(sourceValues, survivorId, survivorMetaIds)
  if (valuesToInsert.length) {
    const inserted = tx.insert(valuesInMedia)
      .values(valuesToInsert)
      .onConflictDoNothing()
      .returning()
      .all()
    migrated.values = inserted.length
  }
  tx.delete(valuesInMedia).where(inArray(valuesInMedia.mediaId, sourceIds)).run()

  // mediaInPlaylists
  const playlistLinks = tx.select()
    .from(mediaInPlaylists)
    .where(inArray(mediaInPlaylists.mediaId, sourceIds))
    .all()

  if (playlistLinks.length) {
    const rows = remapPlaylistLinksToSurvivor(playlistLinks, survivorId)
    const inserted = tx.insert(mediaInPlaylists)
      .values(rows)
      .onConflictDoNothing()
      .returning()
      .all()
    migrated.playlists = inserted.length || rows.length
    tx.delete(mediaInPlaylists).where(inArray(mediaInPlaylists.mediaId, sourceIds)).run()
  }

  // marks: move to survivor (thumbs keyed by mark id), then collapse near-duplicates
  const markUpdate = tx.update(marks)
    .set({mediaId: survivorId})
    .where(inArray(marks.mediaId, sourceIds))
    .run()
  migrated.marks = Number(markUpdate.changes ?? 0)

  const survivorMarks = tx.select().from(marks).where(eq(marks.mediaId, survivorId)).all()
  const duplicateMarkIds = planNearDuplicateMarkIdsToDelete(survivorMarks)
  if (duplicateMarkIds.length) {
    tx.delete(marks).where(inArray(marks.id, duplicateMarkIds)).run()
  }

  // Remap loser faces onto the survivor instead of discarding them
  tx.update(faces)
    .set({mediaId: survivorId})
    .where(inArray(faces.mediaId, sourceIds))
    .run()

  remapVerifiedCopies(tx, survivorId, sourceIds)

  // Retain remote copies when their library cards are explicitly merged.
  tx.update(mediaLocations).set({mediaId: survivorId}).where(inArray(mediaLocations.mediaId, sourceIds)).run()

  // Drop loser-only rows that are not remapped
  tx.delete(videoMetadata).where(inArray(videoMetadata.mediaId, sourceIds)).run()
  tx.delete(imageMetadata).where(inArray(imageMetadata.mediaId, sourceIds)).run()
  tx.delete(textContent).where(inArray(textContent.mediaId, sourceIds)).run()
  foldComicProgress(tx, survivorId, sourceIds)

  const folded = foldMediaPresetFields(survivor, sources)
  tx.update(media)
    .set({
      favorite: folded.favorite,
      rating: folded.rating,
      views: folded.views,
      viewedAt: folded.viewedAt,
      bookmark: folded.bookmark,
      createdAt: folded.createdAt,
      updatedAt: nowIso(),
    })
    .where(eq(media.id, survivorId))
    .run()

  tx.delete(media).where(inArray(media.id, sourceIds)).run()

  const updatedSurvivor = tx.select().from(media).where(eq(media.id, survivorId)).get()!
  return {
    survivor: updatedSurvivor,
    deletedIds: sourceIds,
    migrated,
  }
}

/** Logs where a merge spent its time, so a slow batch can be traced to a phase. */
export async function mergeMediaItems(
  db: ApiDb,
  input: MergeMediaInput,
): Promise<MergeMediaResult> {
  const startedAt = performance.now()
  const laps: string[] = []
  let last = startedAt
  const note = (text: string) => { laps.push(text) }
  const lap = (name: string) => {
    const now = performance.now()
    laps.push(`${name}=${Math.round(now - last)}ms`)
    last = now
  }
  try {
    return await mergeMediaItemsTimed(db, input, lap, note)
  } finally {
    console.log(`[mediaMerge] ${Math.round(performance.now() - startedAt)}ms survivor=${input.survivorId} sources=${input.sourceIds?.length ?? 0} ${laps.join(' ')}`)
  }
}

async function mergeMediaItemsTimed(
  db: ApiDb,
  input: MergeMediaInput,
  lap: (name: string) => void,
  note: (text: string) => void,
): Promise<MergeMediaResult> {
  const survivorId = Number(input.survivorId)
  const sourceIds = uniquePositiveIds(input.sourceIds).filter((id) => id !== survivorId)

  if (!Number.isFinite(survivorId) || survivorId <= 0) {
    throw new MediaMergeError('survivorId is required')
  }
  if (!sourceIds.length) {
    throw new MediaMergeError('At least one source media item is required')
  }

  if (input.withFile && !input.confirmFileDeletion) throw new MediaMergeError('Copy merging preserves all files. Disable file deletion.', 400)
  const deleteIds = uniquePositiveIds(input.deleteSourceIds || (input.withFile ? sourceIds : []))
  if (deleteIds.some(id => !sourceIds.includes(id))) throw new MediaMergeError('Only source files can be deleted')
  if (deleteIds.length && !input.confirmFileDeletion) throw new MediaMergeError('File deletion requires confirmation')
  const pinned = pinSourceDb(db)
  db = pinned.db
  const signal = input.signal || AbortSignal.timeout(30 * 60_000)
  lap('setup')
  const verification = await verifyCopiesForMerge(db, [survivorId, ...sourceIds], signal, undefined, undefined, input.similarity === true,
    input.trustUnavailable ? [survivorId, ...sourceIds] : sourceIds, input.trustUnavailable === true)
  lap('verify')
  note(`trust=${input.trustUnavailable === true} method=${verification.method} localMissing=${verification.localMissing} reused=${verification.reused}`)
  if (input.similarity) {
    const policy = readDuplicatePolicy(db)
    // Exact copies are decided by oshash, so every readable copy needs a fresh one.
    for (const copy of verification.copies) {
      if (copy.oshash || copy.size <= 8) continue
      const sampled = await fingerprintCopy(db, copy.path, 'oshash', signal, verification.assertUnchanged, openCopySource)
      if (sampled.file.version !== copy.version || sampled.file.size !== copy.size) throw new MediaMergeError('source_version_changed')
      copy.oshash = sampled.oshash
    }
    const rows = loadSimilarityItems(db, null, [survivorId, ...sourceIds])
    // Use freshly read file evidence, not possibly stale database fingerprints.
    for (const row of rows) {
      const copy = verification.copies.find(copy => copy.path === canonicalPath(row.path))
      if (!copy) throw new MediaMergeError('copy_not_found')
      row.filesize = copy.size
      row.oshash = copy.oshash
    }
    const original = rows.find(row => row.id === survivorId)
    if (!original || rows.length !== sourceIds.length + 1 || rows.some(row =>
      row.id !== survivorId && !compareSimilarity(original, row, policy).eligible)) {
      throw new MediaMergeError('similarity_threshold_not_met')
    }
  }
  lap('similarity')
  const primary = db.drizzle.select().from(media).where(eq(media.id, survivorId)).get()
  const primaryCopy = verification.copies.find(copy => copy.path === (primary && canonicalPath(primary.path)))
  if (!primaryCopy) throw new MediaMergeError('copy_not_found')
  const sameContent = (copy: typeof primaryCopy) => copy.size === primaryCopy.size && (
    copy.sha256 && primaryCopy.sha256 ? copy.sha256 === primaryCopy.sha256 : Boolean(copy.oshash && copy.oshash === primaryCopy.oshash))
  // Copies kept without a fingerprint cannot be compared; the user declared them the same file.
  const unfingerprinted = (copy: typeof primaryCopy) => copy.version === TRUSTED_COPY_VERSION
  for (const copy of verification.copies) {
    copy.relationship = unfingerprinted(copy) || unfingerprinted(primaryCopy) ? 'copy' : sameContent(copy) ? 'copy' : 'version'
  }
  pinned.assertCurrent()
  const losers = db.drizzle.select().from(media).where(inArray(media.id, sourceIds)).all()
  const mediaTypesRepo = createMediaTypesRepository(db.drizzle)

  const result = db.drizzle.transaction((tx) => {
    verification.assertUnchanged()
    const merged = mergeMediaItemsTx(tx, {survivorId, sourceIds})
    for (const copy of verification.copies) tx.insert(verifiedMediaCopies).values({...copy, mediaId: survivorId})
      .onConflictDoUpdate({target: [verifiedMediaCopies.mediaId, verifiedMediaCopies.path], set: {
        version: copy.version, sha256: copy.sha256, oshash: copy.oshash, relationship: copy.relationship, verificationMethod: copy.verificationMethod, size: copy.size, contentType: copy.contentType,
        availability: copy.availability, verifiedAt: copy.verifiedAt,
      }}).run()
    if (input.similarity) tx.insert(mediaCopyPreferences).values({mediaId: survivorId, copyId: primaryCopy.id})
      .onConflictDoUpdate({target: mediaCopyPreferences.mediaId, set: {copyId: primaryCopy.id}}).run()
    // A previous implicit original ID becomes a durable copy ID after verification.
    const preferred = tx.select().from(mediaCopyPreferences).where(eq(mediaCopyPreferences.mediaId, survivorId)).get()
    if (preferred && !verification.copies.some(copy => copy.id === preferred.copyId)) {
      tx.delete(mediaCopyPreferences).where(eq(mediaCopyPreferences.mediaId, survivorId)).run()
    }
    return merged
  })

  lap('transaction')
  if (db.path) {
    await Promise.all(losers.map(async (row) => {
      const mediaType = row.mediaTypeId
        ? mediaTypesRepo.findById(Number(row.mediaTypeId))
        : undefined
      await deleteMediaGeneratedAssets(db, db.path!, row, mediaType?.type || '')
    }))
  }

  lap('assets')
  // Retain every file first. A failed deletion leaves a usable, linked copy.
  const fileWarnings: string[] = []
  // A copy is deleted only after its whole content matches the primary file: oshash samples the
  // beginning and end, and a partially downloaded file can share both with the complete one.
  let primarySha256: Promise<string> | undefined
  const fullSha256 = async (path: string) => (await fingerprintCopy(db, path, 'sha256', signal, pinned.assertCurrent, openCopySource)).sha256
  for (const row of losers.filter(row => deleteIds.includes(row.id))) {
    const copy = verification.copies.find(copy => copy.path === canonicalPath(row.path))
    if (!copy || copy.path === primaryCopy.path || copy.availability === 'unavailable') continue
    if (copy.relationship === 'copy') {
      try {
        primarySha256 ??= primaryCopy.sha256 ? Promise.resolve(primaryCopy.sha256) : fullSha256(primaryCopy.path)
        const expected = await primarySha256
        const actual = copy.sha256 || await fullSha256(copy.path)
        if (!expected || actual !== expected) { fileWarnings.push(`${copy.path}: sha256_mismatch`); continue }
      } catch (err) {
        primarySha256 = undefined
        fileWarnings.push(`${copy.path}: ${apiErrorMessage(err)}`); continue
      }
    }
    let adapter: SourceWriteAdapter | undefined
    const sourceId = parseCloudMediaPath(copy.path)?.connectionId || parseNasMediaPath(copy.path)?.connectionId || (parseDriveMediaPath(copy.path) ? 'google-drive' : 'local')
    const lock = `${db.sqlite.name}:${sourceId}`
    if (sourceOperationLocks.has(lock)) { fileWarnings.push(`${copy.path}: source_busy`); continue }
    sourceOperationLocks.add(lock)
    try {
      pinned.assertCurrent(); signal.throwIfAborted()
      const opened = await openCopySource(db, copy.path, signal)
      adapter = opened.adapter as SourceWriteAdapter
      if (!adapter.capabilities.delete || !adapter.remove) throw new Error('source_read_only')
      const file = await adapter.stat(opened.key, signal)
      pinned.assertCurrent(); signal.throwIfAborted()
      if (file.version !== copy.version || file.size !== copy.size) throw new Error('source_version_changed')
      await adapter.remove(opened.key, signal)
      pinned.assertCurrent()
      db.drizzle.delete(verifiedMediaCopies).where(eq(verifiedMediaCopies.id, copy.id)).run()
    } catch (err) { fileWarnings.push(`${copy.path}: ${apiErrorMessage(err)}`) }
    finally { adapter?.close(); sourceOperationLocks.delete(lock) }
  }
  if (fileWarnings.length) result.fileWarnings = fileWarnings
  if (verification.unavailablePaths.length) result.unavailableCopyPaths = verification.unavailablePaths

  lap('files')
  invalidateMediaDerivedCaches()
  lap('caches')
  return result
}
