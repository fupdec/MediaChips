import type {ApiDb} from '../../types/db'
import {createMediaRepository} from '../../db/repositories/media'
import {attachMappedCopy, mappedImportConflict} from './sourceRootMapping'
import {classifyFoundFile, attachFoundCopy, type FoundFingerprint} from './foundLocation'
import {recordMergeProposal} from '../mediaMergeProposal'
import {openCopySource, type OpenCopySource} from './copies'

export type ImportLocationDecision =
  | {action: 'create'}
  | {action: 'known'; mediaId: number}
  | {action: 'copy'; mediaId: number}
  | {action: 'moved'; mediaId: number; oldPath: string; newPath: string}
  | {action: 'duplicate-cards'; mediaIds: number[]}
  | {action: 'ambiguous'; mediaIds: number[]}
  | {action: 'mapped-mismatch'}
  | {action: 'occupied'}

export async function decideImportLocation(db: ApiDb, input: {
  path: string
  size: number
  mapped?: Parameters<typeof mappedImportConflict>[1]
  fingerprint?: FoundFingerprint
  open?: OpenCopySource
  signal?: AbortSignal
}): Promise<ImportLocationDecision> {
  if (input.mapped) {
    const mapped = mappedImportConflict(db, input.mapped)
    if (mapped?.status === 'size_mismatch') return {action: 'mapped-mismatch'}
    if (mapped?.status === 'occupied') return {action: 'occupied'}
    if (mapped?.status === 'linked') return {action: 'copy', mediaId: mapped.mediaId}
  }
  const classified = await classifyFoundFile(db, input)
  if (classified.outcome === 'known' && classified.mediaId) return {action: 'known', mediaId: classified.mediaId}
  if (classified.outcome === 'copy' && classified.mediaId) return {action: 'copy', mediaId: classified.mediaId}
  if (classified.outcome === 'moved' && classified.mediaId && classified.oldPath) {
    return {action: 'moved', mediaId: classified.mediaId, oldPath: classified.oldPath, newPath: input.path}
  }
  if (classified.outcome === 'duplicate-cards') {
    recordMergeProposal(db, classified.matchingCardIds)
    return {action: 'duplicate-cards', mediaIds: classified.matchingCardIds}
  }
  if (classified.outcome === 'ambiguous') {
    // Local imports can offer deletion of duplicates. Size alone cannot identify a target.
    if (input.mapped?.kind === 'local' && !classified.matchingCardIds.length) return {action: 'create'}
    return {action: 'ambiguous', mediaIds: [...classified.matchingCardIds, ...classified.unavailableCandidateIds]}
  }
  return {action: 'create'}
}

export async function applyImportCopy(db: ApiDb, mediaId: number, copyPath: string, file: {
  size: number; version: string; name: string; contentType?: string
}, mapped = false, open: OpenCopySource = openCopySource) {
  if (mapped) {
    attachMappedCopy(db, mediaId, copyPath, file)
    return
  }
  await attachFoundCopy(db, mediaId, copyPath, AbortSignal.timeout(30_000), open)
}

export function existingImportCard(db: ApiDb, mediaId: number) {
  const card = createMediaRepository(db.drizzle).findById(mediaId)
  return card && !card.deletedAt ? card : null
}
