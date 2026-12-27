import {randomUUID} from 'crypto'
import type {ApiDb} from '../../types/db'
import {verifiedMediaCopies} from '../../db/schema/mediaCopies'
import {and, eq} from 'drizzle-orm'
import {mediaFileContentType} from '../../../shared/mediaFormats'
import {copyVerificationMethod} from './copyVerification'
import {fingerprintCopy, openCopySource, canonicalPath, type OpenCopySource} from './copies'
import {classifyFoundLocation, type LocationOutcome} from './locationOutcome'
import {
  cardHasReadableLocation, cardLocationPaths, fingerprintMatchesStored, locationIsReadable, pathOwnerId, storedFingerprints,
} from './cardLocations'
import {invalidateMediaDerivedCaches} from '../mediaCacheInvalidation'

export type FoundFingerprint = {oshash?: string | null; sha256?: string | null; size: number}

export type FoundLocationMatch = {
  outcome: LocationOutcome
  pathOwnerId: number | null
  matchingCardIds: number[]
  liveReferenceIds: number[]
  unavailableCandidateIds: number[]
  mediaId: number | null
  oldPath: string | null
}

const emptyMatch = (outcome: LocationOutcome, pathOwner: number | null = null): FoundLocationMatch => ({
  outcome, pathOwnerId: pathOwner, matchingCardIds: [], liveReferenceIds: [], unavailableCandidateIds: [],
  mediaId: pathOwner, oldPath: null,
})

async function readFingerprint(
  db: ApiDb, filePath: string, method: 'oshash' | 'sha256', signal: AbortSignal, open: OpenCopySource,
) {
  return fingerprintCopy(db, filePath, method, signal, () => {}, open)
}

/**
 * Classify a found file against the library without creating cards, attaching copies or rewriting paths.
 * Size is indexed first; stored fingerprints are reused; only remaining candidates are read.
 */
export async function classifyFoundFile(db: ApiDb, input: {
  path: string
  size: number
  fingerprint?: FoundFingerprint
  method?: 'oshash' | 'sha256'
  open?: OpenCopySource
  signal?: AbortSignal
}): Promise<FoundLocationMatch> {
  const owner = pathOwnerId(db, input.path)
  if (owner != null) return emptyMatch('known', owner)
  if (!Number.isSafeInteger(input.size) || input.size < 0) return emptyMatch('new')

  const method = input.method || copyVerificationMethod(db)
  const open = input.open || openCopySource
  const signal = input.signal || AbortSignal.timeout(30_000)
  const resources = (db.sqlite.prepare(`SELECT m.id, m.path, m.filesize AS size FROM media m
    WHERE m.deletedAt IS NULL AND m.filesize = ?
    UNION ALL SELECT m.id, c.path, c.size FROM verifiedMediaCopies c JOIN media m ON m.id = c.mediaId
    WHERE m.deletedAt IS NULL AND c.size = ?`).all(input.size, input.size) as Array<{id: number; path: string; size: number}>)
    .filter(row => canonicalPath(row.path) !== canonicalPath(input.path))
  const candidateIds = [...new Set(resources.map(row => row.id))]
  if (!candidateIds.length) return emptyMatch('new')

  let found = input.fingerprint
  if (!found?.oshash && !found?.sha256) {
    try {
      const checked = await readFingerprint(db, input.path, method, signal, open)
      found = {oshash: checked.oshash, sha256: checked.sha256, size: checked.file.size}
    } catch {
      return {
        outcome: 'ambiguous', pathOwnerId: null, matchingCardIds: [], liveReferenceIds: [],
        unavailableCandidateIds: candidateIds, mediaId: null, oldPath: null,
      }
    }
  }

  const matchingCardIds: number[] = []
  const unavailableCandidateIds: number[] = []
  for (const id of candidateIds) {
    const stored = storedFingerprints(db, id)
    const storedHit = fingerprintMatchesStored(stored, found, method)
    if (storedHit === true) { matchingCardIds.push(id); continue }
    if (storedHit === false) continue
    let read = false
    let matched = false
    for (const resource of resources.filter(row => row.id === id)) {
      try {
        const reference = await readFingerprint(db, resource.path, method, signal, open)
        read = true
        const same = method === 'sha256' || reference.verificationMethod === 'sha256'
          ? Boolean(found.sha256 && reference.sha256 && found.sha256 === reference.sha256)
          : Boolean(found.oshash && reference.oshash && found.oshash === reference.oshash)
        if (same && reference.file.size === input.size) { matched = true; break }
      } catch { /* Try the next location of this card. */ }
    }
    if (matched) matchingCardIds.push(id)
    else if (!read) unavailableCandidateIds.push(id)
  }

  const liveReferenceIds: number[] = []
  for (const id of matchingCardIds) {
    if (await cardHasReadableLocation(db, id, signal, open)) liveReferenceIds.push(id)
  }
  const outcome = classifyFoundLocation({
    pathOwnerId: null, matchingCardIds, liveReferenceIds, unavailableCandidateIds,
  })
  const mediaId = matchingCardIds.length === 1 ? matchingCardIds[0] : null
  const oldPath = mediaId
    ? (db.sqlite.prepare('SELECT path FROM media WHERE id = ?').get(mediaId) as {path: string} | undefined)?.path || null
    : null
  return {outcome, pathOwnerId: null, matchingCardIds, liveReferenceIds, unavailableCandidateIds, mediaId, oldPath}
}

/** Attach a confirmed same-content path as a copy. Does not rewrite media.path or move files. */
export async function attachFoundCopy(db: ApiDb, mediaId: number, copyPath: string, signal: AbortSignal = AbortSignal.timeout(30_000), open: OpenCopySource = openCopySource) {
  const owner = pathOwnerId(db, copyPath)
  if (owner && owner !== mediaId) throw Object.assign(new Error('copy_already_cataloged'), {status: 409, code: 'copy_already_cataloged'})
  const method = copyVerificationMethod(db)
  const card = db.sqlite.prepare('SELECT path, filesize FROM media WHERE id = ? AND deletedAt IS NULL').get(mediaId) as
    {path: string; filesize: number} | undefined
  if (!card) throw Object.assign(new Error('media_not_found'), {status: 404, code: 'media_not_found'})
  const checked = await fingerprintCopy(db, copyPath, method, signal, () => {}, open)
  const referencePath = (await cardHasReadableLocation(db, mediaId, signal, open))
    ? (await firstReadablePath(db, mediaId, signal, open)) || card.path
    : card.path
  let reference: Awaited<ReturnType<typeof fingerprintCopy>> | null = null
  try { reference = await fingerprintCopy(db, referencePath, method, signal, () => {}, open) } catch { /* Dead primary: stored evidence is enough. */ }
  if (reference && (reference.file.size !== checked.file.size
    || (checked.verificationMethod === 'sha256'
      ? reference.sha256 !== checked.sha256
      : reference.oshash !== checked.oshash))) {
    throw Object.assign(new Error('copy_content_mismatch'), {status: 409, code: 'copy_content_mismatch'})
  }
  if (!reference) {
    const stored = storedFingerprints(db, mediaId)
    const hit = fingerprintMatchesStored(stored, {oshash: checked.oshash, sha256: checked.sha256}, method)
    if (hit !== true) throw Object.assign(new Error('copy_content_mismatch'), {status: 409, code: 'copy_content_mismatch'})
  }
  const now = new Date().toISOString()
  db.drizzle.transaction(tx => {
    for (const [value, evidence] of [[referencePath, reference || checked], [copyPath, checked]] as const) {
      const previous = tx.select().from(verifiedMediaCopies).where(and(eq(verifiedMediaCopies.mediaId, mediaId), eq(verifiedMediaCopies.path, value))).get()
      const sha256 = evidence.sha256 || (previous?.version === evidence.file.version ? previous.sha256 : '')
      const values = {
        mediaId, relationship: 'copy' as const, path: value, version: evidence.file.version,
        size: evidence.file.size, sha256, oshash: evidence.oshash || (previous?.version === evidence.file.version ? previous.oshash : null),
        verificationMethod: sha256 ? 'sha256' as const : evidence.verificationMethod,
        contentType: mediaFileContentType(evidence.file.name) || evidence.file.contentType,
        availability: 'available' as const, verifiedAt: now, volumeId: previous?.volumeId || null, relativePath: previous?.relativePath || null,
      }
      tx.insert(verifiedMediaCopies).values({id: previous?.id || randomUUID(), ...values})
        .onConflictDoUpdate({target: [verifiedMediaCopies.mediaId, verifiedMediaCopies.path], set: values}).run()
    }
  })
  invalidateMediaDerivedCaches()
}

async function firstReadablePath(db: ApiDb, mediaId: number, signal: AbortSignal, open: OpenCopySource): Promise<string | null> {
  for (const filePath of cardLocationPaths(db, mediaId)) {
    if (await locationIsReadable(db, filePath, signal, open)) return filePath
  }
  return null
}
