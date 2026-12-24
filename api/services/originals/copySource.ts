import path from 'path'
import type {ApiDb} from '../../types/db'
import {parseCloudMediaPath} from '../../../shared/cloudAccounts'
import {parseDriveMediaPath} from '../../../shared/cloudDrive'
import {DEFAULT_DRIVE_CONNECTION_ID} from '../../../shared/mediaSources'
import {isRemoteMediaPath, parseNasMediaPath} from '../../../shared/remoteMedia'
import type {OriginalCopy, OriginalTarget} from '../../../shared/originalOperations'
import {createMediaRepository} from '../../db/repositories/media'
import {canonicalPath, copyCandidates, listMediaCopies, TRUSTED_COPY_VERSION, UNVERIFIED_COPY_VERSION} from '../mediaSources/copies'
import {localOriginalKey} from '../mediaSources/localAdapter'
import {sourceError} from '../mediaSources/context'

function copyRef(copyPath: string): OriginalTarget {
  const cloud = parseCloudMediaPath(copyPath)
  if (cloud) return {connectionId: cloud.connectionId, key: cloud.resourceKey}
  const nas = parseNasMediaPath(copyPath)
  if (nas) return {connectionId: nas.connectionId, key: nas.relativePath}
  const drive = parseDriveMediaPath(copyPath)
  if (drive) return {connectionId: DEFAULT_DRIVE_CONNECTION_ID, key: drive}
  if (isRemoteMediaPath(copyPath)) throw sourceError('read_only')
  return {key: localOriginalKey(copyPath)}
}

const cardPath = (db: ApiDb, mediaId: number) => {
  const card = createMediaRepository(db.drizzle).findById(mediaId)
  if (!card || card.deletedAt) throw sourceError('media_not_found', 404)
  return canonicalPath(card.path)
}

/** One file of a card, chosen by the user. `primary` is the file the card itself points to. */
export function resolveCopySource(db: ApiDb, mediaId: number, copyId: string) {
  const copy = copyCandidates(db, mediaId).find(row => row.id === copyId)
  if (!copy) throw sourceError('copy_not_found', 404)
  const ref = copyRef(copy.path)
  // Local identity is checked with a fresh stat; markers mean the stored content was never read.
  const unread = [UNVERIFIED_COPY_VERSION, TRUSTED_COPY_VERSION].includes(copy.version)
  return {copy, ref, path: copy.path, version: unread || !ref.connectionId ? '' : copy.version, unread,
    primary: canonicalPath(copy.path) === cardPath(db, mediaId)}
}

/** All files of a card, without contacting their sources. */
export function listOriginalCopies(db: ApiDb, mediaId: number): OriginalCopy[] {
  const primary = cardPath(db, mediaId)
  const sizes = new Map(copyCandidates(db, mediaId).map(copy => [copy.id, copy.stored?.size]))
  return listMediaCopies(db, mediaId).copies.map(copy => ({...copy, primary: canonicalPath(copy.path) === primary,
    name: copyName(copy.path), size: sizes.get(copy.id) || undefined}))
}

/** Cloud addresses hold an opaque file ID, so they have no name of their own. */
export function copyName(copyPath: string): string | undefined {
  if (parseCloudMediaPath(copyPath) || (parseDriveMediaPath(copyPath) && !parseNasMediaPath(copyPath))) return undefined
  const nas = parseNasMediaPath(copyPath)
  return nas ? path.posix.basename(nas.relativePath) : path.basename(copyPath)
}
