import {parseCloudMediaPath, cloudMediaPath} from '../../../shared/cloudAccounts'
import type {CopyFingerprintMethod} from '../../../shared/copyVerification'
import {copyVerificationMethod} from './copyVerification'
import {computeSourceOshash} from './oshash'
import {createHash, randomUUID} from 'crypto'
import {Readable} from 'stream'
import {pipeline} from 'stream/promises'
import {and, eq, inArray} from 'drizzle-orm'
import type {Request, Response} from 'express'
import type {ApiDb} from '../../types/db'
import {media} from '../../db/schema/media'
import {mediaLocations, sourceConnections} from '../../db/schema/mediaSources'
import {verifiedMediaCopies, mediaCopyPreferences} from '../../db/schema/mediaCopies'
import {isRemoteMediaPath, nasMediaPath, parseNasMediaPath} from '../../../shared/remoteMedia'
import {driveMediaPath, parseDriveMediaPath} from '../../../shared/cloudDrive'
import {DEFAULT_DRIVE_CONNECTION_ID} from '../../../shared/mediaSources'
import {mediaFileContentType} from '../../../shared/mediaFormats'
import type {MediaCopy, MediaCopies} from '../../../shared/mediaCopies'
import {createLocalOriginalAdapter, localOriginalKey} from './localAdapter'
import {resolveLocalPath} from './localVolumeRemap'
import {openSource, pinSourceDb, sourceError} from './context'
import {nasVersionMatches} from './locations'
import type {SourceReadAdapter, SourceObject, SourceRead} from './adapter'
import {offlinePlayback, getOfflineFile, sendOfflineFile} from './offline'
import {invalidateMediaDerivedCaches} from '../mediaCacheInvalidation'
import {playbackSourceInfo} from './playbackSourceInfo'
import {preferredAliasForCopy} from './storagePreference'

type VerifiedCopy = typeof verifiedMediaCopies.$inferSelect
export type CopyCandidate = MediaCopy & {version: string; stored?: VerifiedCopy}
export type OpenCopySource = (db: ApiDb, path: string, signal: AbortSignal) => Promise<{adapter: SourceReadAdapter; key: string}>
export const openCopySource: OpenCopySource = async (db, path, signal) => {
  const cloud = parseCloudMediaPath(path)
  if (cloud) return {adapter: await openSource(db, cloud.connectionId, signal), key: cloud.resourceKey}
  const nas = parseNasMediaPath(path)
  const drive = parseDriveMediaPath(path)
  if (nas || drive) return {adapter: await openSource(db, nas?.connectionId || DEFAULT_DRIVE_CONNECTION_ID, signal), key: nas?.relativePath || drive!}
  const local = await resolveLocalPath(db, path)
  return {adapter: createLocalOriginalAdapter(), key: localOriginalKey(local)}
}
/** Fingerprint reads must not close a session owned by the caller. */
export function retainSourceAdapter(adapter: SourceReadAdapter): SourceReadAdapter {
  return {
    get provider() { return adapter.provider },
    get capabilities() { return adapter.capabilities },
    list: (resourceKey, pageToken, signal) => adapter.list(resourceKey, pageToken, signal),
    stat: (resourceKey, signal) => adapter.stat(resourceKey, signal),
    read: (resourceKey, rangeHeader, signal) => adapter.read(resourceKey, rangeHeader, signal),
    thumbnail: adapter.thumbnail ? (resourceKey, signal) => adapter.thumbnail!(resourceKey, signal) : undefined,
    close() {},
  }
}
const provider = (path: string): MediaCopy['provider'] => parseCloudMediaPath(path)?.provider || (parseNasMediaPath(path) ? 'nas' : parseDriveMediaPath(path) ? 'gdrive' : 'local')
/** NAS card paths carry a `?v=` revision; copies are keyed without it. */
export const canonicalPath = (path: string) => {
  const nas = parseNasMediaPath(path)
  return nas ? nasMediaPath(nas.connectionId, nas.relativePath) : path
}

export function copyCandidates(db: ApiDb, mediaId: number): CopyCandidate[] {
  const card = db.drizzle.select().from(media).where(eq(media.id, mediaId)).get()
  if (!card || card.deletedAt) throw sourceError('media_not_found', 404)
  const stored = db.drizzle.select().from(verifiedMediaCopies).where(eq(verifiedMediaCopies.mediaId, mediaId)).all()
  const copies: CopyCandidate[] = stored.map(row => ({id: row.id, path: row.path, provider: provider(row.path),
    relationship: row.relationship, availability: row.availability, verifiedAt: row.verifiedAt, verificationMethod: row.verificationMethod, verified: true, version: row.version, stored: row,
    ...(row.size > 0 ? {size: row.size} : {})}))
  if (stored.length) return copies
  const cardSize = Number(card.filesize) > 0 ? {size: Number(card.filesize)} : {}
  const add = (copy: CopyCandidate) => {
    if (!copies.some(row => canonicalPath(row.path) === canonicalPath(copy.path))) copies.push(copy)
  }
  const locations = db.drizzle.select({location: mediaLocations, connection: sourceConnections}).from(mediaLocations)
    .innerJoin(sourceConnections, eq(sourceConnections.id, mediaLocations.connectionId)).where(eq(mediaLocations.mediaId, mediaId)).all()
  for (const {location, connection} of locations) add({id: `location:${location.id}`, provider: connection.provider,
    path: connection.provider === 'nas' ? nasMediaPath(connection.id, location.resourceKey) : connection.id !== DEFAULT_DRIVE_CONNECTION_ID ? cloudMediaPath(connection.provider as import('../../../shared/cloudAccounts').CloudProvider, connection.id, location.resourceKey) : driveMediaPath(location.resourceKey),
    availability: location.availability, verifiedAt: location.lastVerifiedAt, verified: false, version: location.version, ...cardSize})
  // A retained location replaces its legacy compatibility URI. Local originals remain candidates.
  if (!locations.length || provider(card.path) === 'local') add({id: 'original', path: card.path,
    provider: provider(card.path), availability: 'unknown', verifiedAt: null, verified: false, version: '', ...cardSize})
  return copies
}

export function listMediaCopies(db: ApiDb, mediaId: number): MediaCopies {
  const copies = copyCandidates(db, mediaId)
  const card = db.drizzle.select({path: media.path}).from(media).where(eq(media.id, mediaId)).get()
  const cardPath = card && canonicalPath(card.path)
  return {copies: copies.map(({stored: _stored, version: _version, ...copy}) => ({...copy, primary: canonicalPath(copy.path) === cardPath})),
    preferredId: db.drizzle.select().from(mediaCopyPreferences).where(eq(mediaCopyPreferences.mediaId, mediaId)).get()?.copyId || null}
}
export function setPreferredCopy(db: ApiDb, mediaId: number, copyId: string | null) {
  const copies = copyCandidates(db, mediaId)
  if (copyId !== null && !copies.some(copy => copy.id === copyId && copy.verified)) throw sourceError('copy_not_verified', 409)
  if (copyId === null) db.drizzle.delete(mediaCopyPreferences).where(eq(mediaCopyPreferences.mediaId, mediaId)).run()
  else db.drizzle.insert(mediaCopyPreferences).values({mediaId, copyId}).onConflictDoUpdate({target: mediaCopyPreferences.mediaId, set: {copyId}}).run()
  return listMediaCopies(db, mediaId)
}
const validFile = (file: SourceObject) => {
  if (file.isDirectory || !Number.isSafeInteger(file.size) || file.size < 0 || !file.version) throw sourceError('invalid_file', 400)
}
const matchesVersion = (copy: CopyCandidate, file: SourceObject) => !copy.version || (copy.provider === 'nas'
  ? nasVersionMatches(copy.version, file.version) : copy.version === file.version)

/** Stream every byte; a provider revision, oshash or visual similarity cannot prove identity. */
export async function hashCopy(adapter: SourceReadAdapter, key: string, signal: AbortSignal, assertCurrent: () => void,
  options: {maxSize?: number; statAfter?: () => Promise<SourceObject>} = {}) {
  signal.throwIfAborted()
  const before = await adapter.stat(key, signal)
  validFile(before); assertCurrent(); signal.throwIfAborted()
  if (options.maxSize !== undefined && before.size > options.maxSize) throw sourceError('source_version_changed')
  const download = await adapter.read(key, undefined, signal)
  if (download.status !== 200) {
    if (!Buffer.isBuffer(download.body)) download.body.destroy()
    throw sourceError('copy_read_failed')
  }
  const hash = createHash('sha256')
  let size = 0
  const body = Buffer.isBuffer(download.body) ? Readable.from([download.body]) : download.body
  try {
    for await (const chunk of body) {
      assertCurrent(); signal.throwIfAborted()
      const bytes = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk)
      size += bytes.length
      if (size > before.size) throw sourceError('source_version_changed')
      hash.update(bytes)
    }
  } finally { body.destroy() }
  const after = await (options.statAfter ? options.statAfter() : adapter.stat(key, signal))
  assertCurrent(); signal.throwIfAborted()
  if (size !== before.size || after.size !== before.size || after.version !== before.version) throw sourceError('source_version_changed')
  return {sha256: hash.digest('hex'), file: after}
}

type CopyFingerprint = {
  file: SourceObject
  sha256: string
  oshash: string | null
  verificationMethod: CopyFingerprintMethod
}

/** The fast mode owns fresh range sessions and never requests a complete large file. */
export async function fingerprintCopy(db: ApiDb, path: string, method: CopyFingerprintMethod, signal: AbortSignal,
  assertCurrent: () => void, open: OpenCopySource): Promise<CopyFingerprint> {
  const first = await open(db, path, signal)
  let transferred = false
  try {
    const before = await first.adapter.stat(first.key, signal)
    validFile(before); assertCurrent(); signal.throwIfAborted()
    // Oshash is undefined for <= 8 bytes. Reading these tiny files completely is bounded too.
    if (method === 'sha256' || before.size <= 8) {
      const checked = await hashCopy(first.adapter, first.key, signal, assertCurrent, {
        maxSize: method === 'oshash' ? 8 : undefined,
        async statAfter() {
          const next = await open(db, path, signal)
          try {
            if (next.key !== first.key) throw sourceError('media_changed')
            return await next.adapter.stat(next.key, signal)
          } finally { next.adapter.close() }
        },
      })
      return {...checked, oshash: null, verificationMethod: 'sha256'}
    }
    const sampled = await computeSourceOshash(async attemptSignal => {
      if (!transferred) { transferred = true; return first.adapter }
      const next = await open(db, path, attemptSignal)
      if (next.key !== first.key) { next.adapter.close(); throw sourceError('media_changed') }
      return next.adapter
    }, first.key, {signal, assertCurrent, validate(file) {
      if (file.version !== before.version || file.size !== before.size) throw sourceError('source_version_changed')
    }})
    return {file: sampled.file, sha256: '', oshash: sampled.value, verificationMethod: 'oshash'}
  } finally { if (!transferred) first.adapter.close() }
}

const comparisonKey = (checked: CopyFingerprint) => `${checked.verificationMethod}:${checked.file.size}:${checked.oshash || checked.sha256}`

/** True when some local copy in the group cannot be opened right now (disk unplugged, file moved). One cheap `stat` each. */
async function anyLocalCopyMissing(db: ApiDb, ids: number[], signal: AbortSignal, open: OpenCopySource): Promise<boolean> {
  for (const id of ids) {
    for (const copy of copyCandidates(db, id)) {
      if (copy.provider !== 'local') continue
      try {
        const opened = await open(db, copy.path, signal)
        try { await opened.adapter.stat(opened.key, signal) } finally { opened.adapter.close() }
      } catch (err) {
        if (isUnavailableLocalFile(copy.path, err)) return true
      }
    }
  }
  return false
}

/**
 * Re-uses a fingerprint taken earlier for a remote copy instead of reading the file again: the stored one when the
 * copy has it, else the catalog's oshash of its card. One metadata request still confirms the file exists, has the
 * recorded size and an unchanged provider version (the validator playback relies on). Returns null (read the file
 * as usual) when no fingerprint is known or anything differs.
 */
async function knownFingerprintIfCurrent(db: ApiDb, mediaId: number, copy: CopyCandidate, signal: AbortSignal,
  assertCurrent: () => void, open: OpenCopySource): Promise<CopyFingerprint | null> {
  if (copy.provider === 'local') return null
  const stored = copy.stored
  const card = stored ? null : db.drizzle.select({oshash: media.oshash, filesize: media.filesize}).from(media).where(eq(media.id, mediaId)).get()
  const oshash = stored ? stored.oshash : card?.oshash
  const size = Number(stored ? stored.size : card?.filesize || 0)
  if (!oshash || !(size > 0)) return null
  const opened = await open(db, copy.path, signal)
  let file: SourceObject
  try { file = await opened.adapter.stat(opened.key, signal) } finally { opened.adapter.close() }
  validFile(file); assertCurrent(); signal.throwIfAborted()
  if (!matchesVersion(copy, file) || file.size !== size) return null
  return {file, sha256: '', oshash, verificationMethod: 'oshash'}
}

/** No writes until all selected cards and retained copies pass the configured comparison. */
/** Version marker for a copy recorded while its file was unreachable: never matches, so playback re-checks the fingerprint first. */
export const UNVERIFIED_COPY_VERSION = 'unverified:unavailable'
/** Same, but recorded without any fingerprint on the user's explicit choice: the first readable file at this path is adopted. */
export const TRUSTED_COPY_VERSION = 'unverified:trusted'

const CONTENT_ERRORS = new Set(['copy_content_mismatch', 'source_version_changed', 'media_changed', 'media_not_found'])

/** Any failure to reach a file that is not a content verdict or a cancellation. */
export function isUnreachableCopyError(err: unknown, signal: AbortSignal): boolean {
  if (signal.aborted) return false
  const code = (err as {code?: unknown} | null)?.code
  return !(typeof code === 'string' && CONTENT_ERRORS.has(code))
}

/** A local file that cannot be opened right now (deleted, moved, or its disk unplugged). */
export function isUnavailableLocalFile(path: string, err: unknown): boolean {
  if (provider(path) !== 'local') return false
  const code = (err as {code?: unknown} | null)?.code ?? (err as {cause?: {code?: unknown}} | null)?.cause?.code
  return code === 'ENOENT' || code === 'ENOTDIR'
}

export async function verifyCopiesForMerge(db: ApiDb, ids: number[], signal: AbortSignal, open = openCopySource,
  method = copyVerificationMethod(db), allowDifferentContent = false,
  /** Merge sources whose unreachable local files are kept as unavailable backup copies, checked by their catalog fingerprint. */
  backupUnavailableFor: number[] = [],
  /** User accepted unreadable files without fingerprint checks (any source, any read failure). */
  trustUnavailable = false) {
  const pinned = pinSourceDb(db)
  db = pinned.db
  const snapshot = () => JSON.stringify(ids.map(id => ({
    card: db.drizzle.select().from(media).where(eq(media.id, id)).get(), copies: copyCandidates(db, id),
  })))
  const initial = snapshot()
  const result: Array<Omit<VerifiedCopy, 'mediaId'>> = []
  const unavailable: Array<{id: number, copy: CopyCandidate}> = []
  let expected: string | undefined
  // The cheap local source answers first. With "trust unavailable" and a local file confirmed missing, a remote copy
  // whose fingerprint is already known (stored, or in the catalog) needs one metadata request, not three sessions of range reads.
  const localMissing = trustUnavailable && method === 'oshash' && await anyLocalCopyMissing(db, ids, signal, open)
  let reused = 0
  for (const id of ids) {
    for (const copy of copyCandidates(db, id)) {
      let checked: CopyFingerprint
      try {
        if (method === 'sha256' && copy.stored?.oshash && !copy.stored.sha256) {
          const baseline = await fingerprintCopy(db, copy.path, 'oshash', signal, pinned.assertCurrent, open)
          if (baseline.oshash !== copy.stored.oshash || baseline.file.size !== copy.stored.size) throw sourceError('copy_content_mismatch')
        }
        const reusedFingerprint = localMissing ? await knownFingerprintIfCurrent(db, id, copy, signal, pinned.assertCurrent, open) : null
        if (reusedFingerprint) reused += 1
        checked = reusedFingerprint || await fingerprintCopy(db, copy.path, method, signal, pinned.assertCurrent, open)
      } catch (err) {
        if (backupUnavailableFor.includes(id) && (trustUnavailable ? isUnreachableCopyError(err, signal) : isUnavailableLocalFile(copy.path, err))) {
          unavailable.push({id, copy}); continue
        }
        throw err
      }
      const {file, sha256, oshash, verificationMethod} = checked
      if (!matchesVersion(copy, file) && !copy.stored) throw sourceError('source_version_changed')
      const storedMismatch = copy.stored && (copy.stored.size !== file.size
        || (verificationMethod === 'sha256' && copy.stored.sha256 && copy.stored.sha256 !== sha256)
        || (verificationMethod === 'oshash' && copy.stored.oshash && copy.stored.oshash !== oshash))
      if (storedMismatch || (!allowDifferentContent && copy.stored?.relationship !== 'version' && expected && comparisonKey(checked) !== expected)) throw sourceError('copy_content_mismatch')
      if (copy.stored?.relationship !== 'version') expected = comparisonKey(checked)
      const path = canonicalPath(copy.path)
      const retainedSha256 = sha256 || (copy.stored?.version === file.version ? copy.stored.sha256 : '')
      if (!result.some(row => row.path === path)) result.push({id: copy.stored?.id || randomUUID(), path,
        version: file.version, sha256: retainedSha256, oshash, relationship: copy.stored?.relationship || 'copy',
        verificationMethod: retainedSha256 ? 'sha256' : verificationMethod, size: file.size,
        contentType: mediaFileContentType(file.name) || file.contentType,
        availability: 'available', verifiedAt: !sha256 && retainedSha256 && copy.stored ? copy.stored.verifiedAt : new Date().toISOString(),
        volumeId: copy.stored?.volumeId || null, relativePath: copy.stored?.relativePath || null})
    }
  }
  if (!result.length && !(trustUnavailable && unavailable.length)) throw sourceError('copy_not_found', 404)
  const unavailablePaths: string[] = []
  for (const {id, copy} of unavailable) {
    const path = canonicalPath(copy.path)
    if (result.some(row => row.path === path)) continue
    // A file we cannot read is trusted only through a fingerprint taken when it was readable.
    const card = db.drizzle.select().from(media).where(eq(media.id, id)).get()
    const oshash = copy.stored?.oshash || card?.oshash || null
    const size = Number(copy.stored?.size || card?.filesize || 0)
    const fingerprinted = Boolean(oshash && size > 0)
    if (!fingerprinted && !trustUnavailable) throw sourceError('copy_unavailable_unverified')
    const matchesReadable = result.some(row => row.size === size && row.oshash === oshash)
      || ids.some(otherId => otherId !== id && !unavailable.some(row => row.id === otherId) && (() => {
        const other = db.drizzle.select({oshash: media.oshash, filesize: media.filesize}).from(media).where(eq(media.id, otherId)).get()
        return other?.oshash === oshash && Number(other.filesize) === size
      })())
    if (fingerprinted && !allowDifferentContent && copy.stored?.relationship !== 'version' && !matchesReadable) throw sourceError('copy_content_mismatch')
    unavailablePaths.push(path)
    result.push({id: copy.stored?.id || randomUUID(), path,
      version: copy.stored?.version || (fingerprinted ? UNVERIFIED_COPY_VERSION : TRUSTED_COPY_VERSION),
      sha256: copy.stored?.sha256 || '', oshash, relationship: copy.stored?.relationship || 'copy',
      verificationMethod: copy.stored?.verificationMethod || 'oshash', size,
      contentType: copy.stored?.contentType || mediaFileContentType(copy.path) || 'application/octet-stream',
      availability: 'unavailable', verifiedAt: copy.stored?.verifiedAt || new Date().toISOString(),
      volumeId: copy.stored?.volumeId || null, relativePath: copy.stored?.relativePath || null})
  }
  return {copies: result, unavailablePaths, method, localMissing, reused, assertUnchanged() {
    pinned.assertCurrent(); signal.throwIfAborted()
    if (snapshot() !== initial) throw sourceError('media_changed')
  }}
}

function observe(db: ApiDb, mediaId: number, copy: CopyCandidate, availability: 'available' | 'unavailable') {
  if (copy.stored) db.drizzle.update(verifiedMediaCopies).set({availability}).where(and(eq(verifiedMediaCopies.id, copy.id), eq(verifiedMediaCopies.mediaId, mediaId))).run()
  if (copy.id.startsWith('location:')) db.drizzle.update(mediaLocations).set({availability}).where(eq(mediaLocations.id, copy.id.slice(9))).run()
  invalidateMediaDerivedCaches()
}

/** Stat permissions can differ from read permissions. Probe one byte before choosing a source. */
async function probeReadable(adapter: SourceReadAdapter, key: string, size: number, signal: AbortSignal) {
  const read = await adapter.read(key, size ? 'bytes=0-0' : undefined, signal)
  const body = Buffer.isBuffer(read.body) ? Readable.from([read.body]) : read.body
  try {
    if (read.status !== 200 && read.status !== 206) throw sourceError('copy_read_failed')
    if (size) {
      const first = await body[Symbol.asyncIterator]().next()
      if (first.done || !first.value.length) throw sourceError('copy_read_failed')
    }
  } finally { body.destroy() }
}

/** Pin a concrete copy in the URL. A range request must never silently switch representations. */
export async function selectPlayableCopy(db: ApiDb, mediaId: number, signal: AbortSignal, open = openCopySource, localOnly = false) {
  const pinned = pinSourceDb(db)
  db = pinned.db
  const copies = copyCandidates(db, mediaId)
  const preferred = listMediaCopies(db, mediaId).preferredId
  const verified = copies.some(copy => copy.verified)
  const cardPath = db.drizzle.select({path: media.path}).from(media).where(eq(media.id, mediaId)).get()!.path
  const ordered = copies.filter(copy => verified ? copy.verified : canonicalPath(copy.path) === canonicalPath(cardPath) || copies.length === 1).sort((a, b) =>
    Number(b.id === preferred) - Number(a.id === preferred)
    || Number(Boolean(preferredAliasForCopy(db, b.path))) - Number(Boolean(preferredAliasForCopy(db, a.path)))
    || Number(b.provider === 'local') - Number(a.provider === 'local'))
  for (const copy of ordered) {
    if (localOnly && (copy.provider !== 'local' || isRemoteMediaPath(copy.path))) continue
    let adapter: SourceReadAdapter | undefined
    try {
      const attempt = new AbortController()
      const attemptSignal = AbortSignal.any([signal, attempt.signal])
      const timer = setTimeout(() => attempt.abort(), 30_000)
      let opened: Awaited<ReturnType<OpenCopySource>>
      let file: SourceObject
      try {
        opened = await open(db, copy.path, attemptSignal)
        adapter = opened.adapter
        file = await adapter.stat(opened.key, attemptSignal)
        validFile(file)
        await probeReadable(adapter, opened.key, file.size, attemptSignal)
      } finally { clearTimeout(timer) }
      validFile(file); pinned.assertCurrent(); signal.throwIfAborted()
      if (!matchesVersion(copy, file)) {
        if (!copy.stored) throw sourceError('source_version_changed')
        const method = copyVerificationMethod(db)
        const useFull = method === 'sha256' && Boolean(copy.stored.sha256)
        // A copy kept without a fingerprint is adopted on return: same size, and a sibling's oshash when one exists.
        const trusted = copy.version === TRUSTED_COPY_VERSION || copy.stored.verificationMethod === 'mapped'
        if (trusted && copy.stored.size > 0 && file.size !== copy.stored.size) throw sourceError('copy_content_mismatch')
        const expectedSize = copy.stored.size || file.size
        const expectedOshash = copy.stored.oshash || copies.find(row => row.id !== copy.id && row.stored?.oshash && row.stored.size === expectedSize)?.stored?.oshash
        if (!useFull && !expectedOshash && file.size > 8 && !trusted) throw sourceError('copy_not_verified')
        // The probe session may be closed by FTP. Verification opens its own bounded sessions.
        adapter.close(); adapter = undefined
        const checked = await fingerprintCopy(db, copy.path, useFull ? 'sha256' : 'oshash', signal, pinned.assertCurrent, open)
        if (checked.file.size !== expectedSize || (checked.verificationMethod === 'sha256'
          ? checked.sha256 !== copy.stored.sha256 : Boolean(expectedOshash) && checked.oshash !== expectedOshash)) throw sourceError('copy_content_mismatch')
        const beforeWrite = copyCandidates(db, mediaId).find(row => row.id === copy.id)
        if (!beforeWrite || beforeWrite.path !== copy.path || beforeWrite.version !== copy.version
          || beforeWrite.stored?.sha256 !== copy.stored.sha256 || beforeWrite.stored?.oshash !== copy.stored.oshash) throw sourceError('media_changed')
        db.drizzle.update(verifiedMediaCopies).set({version: checked.file.version, verifiedAt: new Date().toISOString(), size: checked.file.size,
          sha256: checked.sha256, oshash: checked.oshash, verificationMethod: checked.verificationMethod}).where(eq(verifiedMediaCopies.id, copy.id)).run()
        copy.version = checked.file.version
        copy.stored = {...copy.stored, version: checked.file.version, size: checked.file.size, sha256: checked.sha256, oshash: checked.oshash, verificationMethod: checked.verificationMethod}
        file = checked.file
      } else if (copy.stored && copy.stored.verificationMethod !== 'mapped' && !copy.stored.oshash && file.size > 8 && copyVerificationMethod(db) === 'oshash') {
        // Seed a cheap baseline for legacy SHA-verified rows while their original version still matches.
        adapter.close(); adapter = undefined
        const checked = await fingerprintCopy(db, copy.path, 'oshash', signal, pinned.assertCurrent, open)
        if (checked.file.version !== file.version) throw sourceError('source_version_changed')
        const beforeWrite = copyCandidates(db, mediaId).find(row => row.id === copy.id)
        if (!beforeWrite || beforeWrite.path !== copy.path || beforeWrite.version !== copy.version) throw sourceError('media_changed')
        db.drizzle.update(verifiedMediaCopies).set({oshash: checked.oshash}).where(eq(verifiedMediaCopies.id, copy.id)).run()
        copy.stored = {...copy.stored, oshash: checked.oshash}
      }
      const current = copyCandidates(db, mediaId).find(row => row.id === copy.id)
      if (!current || current.path !== copy.path || current.version !== copy.version || current.stored?.sha256 !== copy.stored?.sha256 || current.stored?.oshash !== copy.stored?.oshash) throw sourceError('media_changed')
      observe(db, mediaId, copy, 'available')
      return {url: `/api/Media/${mediaId}/copies/stream?copyId=${encodeURIComponent(copy.id)}&version=${encodeURIComponent(file.version)}`,
        kind: 'mp4' as const, title: '', qualities: [], quality: null, adaptive: false, source: playbackSourceInfo(db, copy.path)}
    } catch {
      pinned.assertCurrent(); signal.throwIfAborted()
      observe(db, mediaId, copy, 'unavailable')
    } finally { adapter?.close() }
  }
  if (localOnly) throw sourceError('no_available_copy')
  // Preserve the existing verified offline cache when the original connection is down.
  try {
    const cached = getOfflineFile(db, mediaId)
    const location = cached.resolved.location
    const cachedPath = cached.resolved.provider === 'nas' ? nasMediaPath(location.connectionId, location.resourceKey) : location.connectionId !== DEFAULT_DRIVE_CONNECTION_ID ? cloudMediaPath(cached.resolved.provider as import('../../../shared/cloudAccounts').CloudProvider, location.connectionId, location.resourceKey) : driveMediaPath(location.resourceKey)
    if (cached.ready && copies.some(copy => copy.path === cachedPath && copy.version === location.version)) {
      const offline = offlinePlayback(db, mediaId)
      if (offline) return offline
    }
  } catch { /* No compatible cache. */ }
  throw sourceError('no_available_copy')
}

export async function streamMediaCopy(db: ApiDb, mediaId: number, req: Request, res: Response, signal: AbortSignal, open = openCopySource) {
  const pinned = pinSourceDb(db)
  db = pinned.db
  let copyId = typeof req.query.copyId === 'string' ? req.query.copyId : undefined
  let version = typeof req.query.version === 'string' ? req.query.version : undefined
  if (!copyId) {
    const plan = await selectPlayableCopy(db, mediaId, signal, open)
    if (plan.url.includes('/offline/stream')) { sendOfflineFile(db, mediaId, res); return }
    const params = new URL(plan.url, 'http://localhost').searchParams
    copyId = params.get('copyId')!; version = params.get('version')!
  }
  const copy = copyCandidates(db, mediaId).find(row => row.id === copyId)
  if (!copy) throw sourceError('copy_not_found', 404)
  // Never allow unverified alternatives to bypass the selection policy.
  const candidates = copyCandidates(db, mediaId)
  const cardPath = db.drizzle.select({path: media.path}).from(media).where(eq(media.id, mediaId)).get()!.path
  if (!copy.verified && (candidates.some(row => row.verified) || (candidates.length > 1 && canonicalPath(copy.path) !== canonicalPath(cardPath)))) throw sourceError('copy_not_verified')
  const {adapter, key} = await open(db, copy.path, signal)
  let body: Readable | Buffer | undefined
  try {
    const file = await adapter.stat(key, signal)
    validFile(file); pinned.assertCurrent(); signal.throwIfAborted()
    if (!version || file.version !== version || !matchesVersion(copy, file)) throw sourceError('source_version_changed')
    const {etag, range} = conditionalRange(req, version)
    const read = await adapter.read(key, range, signal)
    body = read.body
    const after = await adapter.stat(key, signal)
    pinned.assertCurrent(); signal.throwIfAborted()
    if (after.version !== version || after.size !== file.size) throw sourceError('source_version_changed')
    await sendCopy(res, read, copy.stored?.contentType || mediaFileContentType(file.name) || file.contentType, etag, signal)
  } finally { if (body && !Buffer.isBuffer(body)) body.destroy(); adapter.close() }
}

/** A resumed request gets the whole file again when the version it started from is gone. */
function conditionalRange(req: Request, version: string) {
  const etag = `"${createHash('sha256').update(version).digest('hex')}"`
  return {etag, range: req.headers['if-range'] && req.headers['if-range'] !== etag ? undefined : req.headers.range}
}

async function sendCopy(res: Response, read: SourceRead, contentType: string, etag: string, signal: AbortSignal) {
  res.status(read.status)
  for (const name of ['content-length', 'content-range', 'accept-ranges']) if (read.headers[name]) res.setHeader(name, read.headers[name]!)
  res.setHeader('Content-Type', contentType)
  res.setHeader('ETag', etag)
  res.setHeader('Cache-Control', 'no-store')
  res.setHeader('X-Content-Type-Options', 'nosniff')
  if (Buffer.isBuffer(read.body)) res.end(read.body)
  else await pipeline(read.body, res, {signal})
}

/** Opens exactly the file the user picked; unlike playback there is no fallback to another copy. */
async function openDownload(db: ApiDb, mediaId: number, copyId: string, signal: AbortSignal, open: OpenCopySource) {
  const copy = copyCandidates(db, mediaId).find(row => row.id === copyId)
  if (!copy) throw sourceError('copy_not_found', 404)
  const {adapter, key} = await open(db, copy.path, signal)
  try {
    const file = await adapter.stat(key, signal)
    validFile(file)
    return {copy, adapter, key, file}
  } catch (err) { adapter.close(); throw err }
}

/** Checked before the browser starts a download: a failed browser download cannot explain itself. */
export async function mediaCopyDownloadInfo(db: ApiDb, mediaId: number, copyId: string, signal: AbortSignal, open = openCopySource) {
  const {adapter, file} = await openDownload(pinSourceDb(db).db, mediaId, copyId, signal, open)
  adapter.close()
  return {name: file.name, size: file.size}
}

export async function downloadMediaCopy(db: ApiDb, mediaId: number, copyId: string, req: Request, res: Response, signal: AbortSignal, open = openCopySource) {
  const pinned = pinSourceDb(db)
  const {copy, adapter, key, file} = await openDownload(pinned.db, mediaId, copyId, signal, open)
  let body: Readable | Buffer | undefined
  try {
    pinned.assertCurrent(); signal.throwIfAborted()
    const {etag, range} = conditionalRange(req, file.version)
    const read = await adapter.read(key, range, signal)
    body = read.body
    pinned.assertCurrent(); signal.throwIfAborted()
    res.setHeader('Content-Disposition', `attachment; filename*=UTF-8''${encodeURIComponent(file.name).replace(/['()*]/g, char => '%' + char.charCodeAt(0).toString(16).toUpperCase())}`)
    await sendCopy(res, read, copy.stored?.contentType || mediaFileContentType(file.name) || file.contentType, etag, signal)
  } finally { if (body && !Buffer.isBuffer(body)) body.destroy(); adapter.close() }
}

/** Keep already verified copies when the generic metadata merger removes source cards. */
export function remapVerifiedCopies(tx: Parameters<Parameters<ApiDb['drizzle']['transaction']>[0]>[0], survivorId: number, sourceIds: number[]) {
  const rows = tx.select().from(verifiedMediaCopies).where(inArray(verifiedMediaCopies.mediaId, sourceIds)).all()
  for (const row of rows) {
    const existing = tx.select().from(verifiedMediaCopies).where(and(eq(verifiedMediaCopies.mediaId, survivorId), eq(verifiedMediaCopies.path, row.path))).get()
    if (existing) tx.delete(verifiedMediaCopies).where(eq(verifiedMediaCopies.id, row.id)).run()
    else tx.update(verifiedMediaCopies).set({mediaId: survivorId}).where(eq(verifiedMediaCopies.id, row.id)).run()
  }
}


export async function attachLocalMediaCopy(db: ApiDb, mediaId: number, path: string, signal: AbortSignal, open = openCopySource) {
  path = localOriginalKey(path)
  const pinned = pinSourceDb(db)
  db = pinned.db
  const owner = () => db.sqlite.prepare('SELECT id FROM media WHERE path = ? AND id != ? UNION SELECT mediaId FROM verifiedMediaCopies WHERE path = ? AND mediaId != ? LIMIT 1').get(path, mediaId, path, mediaId)
  if (owner()) throw sourceError('copy_already_cataloged')
  const verification = await verifyCopiesForMerge(db, [mediaId], signal, open)
  if (verification.copies.some(copy => copy.path === path)) return listMediaCopies(db, mediaId)
  const checked = await fingerprintCopy(db, path, verification.method, signal, pinned.assertCurrent, open)
  const reference = verification.copies.find(copy => checked.file.size === copy.size && (checked.verificationMethod === 'sha256'
    ? checked.sha256 === copy.sha256 : checked.oshash === copy.oshash))
  if (!reference) throw sourceError('copy_content_mismatch')
  db.drizzle.transaction(tx => {
    verification.assertUnchanged()
    if (owner()) throw sourceError('copy_already_cataloged')
    const copies = [...verification.copies, {id: randomUUID(), path, relationship: reference.relationship, sha256: checked.sha256, oshash: checked.oshash,
      verificationMethod: checked.verificationMethod, version: checked.file.version, size: checked.file.size,
      contentType: mediaFileContentType(checked.file.name) || checked.file.contentType,
      availability: 'available' as const, verifiedAt: new Date().toISOString(),
      volumeId: null, relativePath: null}]
    for (const copy of copies) tx.insert(verifiedMediaCopies).values({...copy, mediaId})
      .onConflictDoUpdate({target: [verifiedMediaCopies.mediaId, verifiedMediaCopies.path], set: {
        sha256: copy.sha256, oshash: copy.oshash, verificationMethod: copy.verificationMethod,
        version: copy.version, size: copy.size, verifiedAt: copy.verifiedAt, availability: copy.availability,
      }}).run()
  })
  invalidateMediaDerivedCaches()
  return listMediaCopies(db, mediaId)
}

export function detachMediaCopy(db: ApiDb, mediaId: number, copyId: string) {
  const copies = copyCandidates(db, mediaId)
  if (!copies.some(copy => copy.id === copyId && copy.verified)) throw sourceError('copy_not_found', 404)
  if (copies.length <= 1) throw sourceError('last_copy', 409)
  db.drizzle.transaction(tx => {
    tx.delete(mediaCopyPreferences).where(and(eq(mediaCopyPreferences.mediaId, mediaId), eq(mediaCopyPreferences.copyId, copyId))).run()
    const detached = copies.find(copy => copy.id === copyId)!
    const card = tx.select().from(media).where(eq(media.id, mediaId)).get()!
    if (canonicalPath(card.path) === detached.path) {
      tx.update(media).set({path: copies.find(copy => copy.id !== copyId)!.path}).where(eq(media.id, mediaId)).run()
    }
    const cloud = parseCloudMediaPath(detached.path)
    const nas = parseNasMediaPath(detached.path)
    const drive = parseDriveMediaPath(detached.path)
    if (nas || drive || cloud) tx.delete(mediaLocations).where(and(eq(mediaLocations.mediaId, mediaId),
      eq(mediaLocations.connectionId, cloud?.connectionId || nas?.connectionId || DEFAULT_DRIVE_CONNECTION_ID), eq(mediaLocations.resourceKey, cloud?.resourceKey || nas?.relativePath || drive!))).run()
    tx.delete(verifiedMediaCopies).where(and(eq(verifiedMediaCopies.mediaId, mediaId), eq(verifiedMediaCopies.id, copyId))).run()
  })
  invalidateMediaDerivedCaches()
  return listMediaCopies(db, mediaId)
}
