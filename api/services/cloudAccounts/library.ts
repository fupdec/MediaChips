import path from 'path'
import {randomUUID} from 'crypto'
import {eq, and} from 'drizzle-orm'
import type {ApiDb} from '../../types/db'
import {media, mediaLocations, sourceConnections} from '../../db/schema'
import {createMediaRepository} from '../../db/repositories/media'
import {createMediaTypesRepository} from '../../db/repositories/mediaTypes'
import {fillCloudMediaMetadata} from './libraryMetadata'
import {cloudMediaPath, parseCloudMediaPath, type CloudProvider} from '../../../shared/cloudAccounts'
import {remoteImportKind} from '../../../shared/mediaFormats'
import {pinSourceDb, sourceError} from '../mediaSources/context'
import type {SourceReadAdapter} from '../mediaSources/adapter'
import {openCopySource, retainSourceAdapter, type OpenCopySource} from '../mediaSources/copies'
import {invalidateMediaDerivedCaches} from '../mediaCacheInvalidation'
import {attachMappedCopy, mappedImportConflict} from '../mediaSources/sourceRootMapping'
import {applyImportCopy, decideImportLocation, existingImportCard} from '../mediaSources/importLocation'

export async function importCloudFile(db: ApiDb, connectionId: string, key: string, adapter: SourceReadAdapter, signal?: AbortSignal) {
  const pinned = pinSourceDb(db)
  const connection = pinned.db.drizzle.select().from(sourceConnections).where(eq(sourceConnections.id, connectionId)).get()
  if (!connection || connection.provider !== adapter.provider) throw sourceError('account_not_found', 404)
  const file = await adapter.stat(key, signal)
  signal?.throwIfAborted(); pinned.assertCurrent()
  const kind = remoteImportKind(file.name)
  const playable = kind && kind !== 'comic' && file.contentType.startsWith(`${kind}/`)
  if (file.isDirectory || !kind || (kind !== 'comic' && !playable) || !Number.isSafeInteger(file.size) || file.size <= 0) throw sourceError('unsupported_media', 415)
  const type = createMediaTypesRepository(pinned.db.drizzle).findByType(kind)
  if (!type) throw sourceError('media_type_unavailable', 400)
  const mediaPath = cloudMediaPath(connection.provider as CloudProvider, connectionId, file.resourceKey)
  const repo = createMediaRepository(pinned.db.drizzle)
  const previous = repo.findByPathVariants([mediaPath])
  if (previous?.deletedAt || pinned.db.drizzle.select().from(media).where(eq(media.trashOriginalPath, mediaPath)).get()) throw sourceError('media_in_trash')
  if (previous && !previous.deletedAt) {
    fillCloudMediaMetadata(pinned.db, previous.id, kind, file)
    const location = pinned.db.drizzle.select().from(mediaLocations).where(and(eq(mediaLocations.connectionId, connectionId), eq(mediaLocations.resourceKey, file.resourceKey))).get()
    const values = {version: file.version, availability: 'available' as const, lastVerifiedAt: new Date().toISOString()}
    if (location) pinned.db.drizzle.update(mediaLocations).set(values).where(eq(mediaLocations.id, location.id)).run()
    else pinned.db.drizzle.insert(mediaLocations).values({id: randomUUID(), mediaId: previous.id, connectionId, resourceKey: file.resourceKey, ...values}).run()
    invalidateMediaDerivedCaches()
    return {id: previous.id, title: previous.name || file.name, created: false}
  }
  const mapped = mappedImportConflict(pinned.db, {kind: connection.provider as 'gdrive' | 'onedrive' | 'dropbox', connectionId, resourceKey: file.resourceKey, size: file.size})
  if (mapped?.status === 'size_mismatch' || mapped?.status === 'occupied') throw sourceError(mapped.status === 'occupied' ? 'copy_already_cataloged' : 'mapped_size_mismatch')
  if (mapped?.status === 'linked') {
    const existing = repo.findById(mapped.mediaId)
    if (existing?.deletedAt) throw sourceError('media_in_trash')
    if (existing) {
      attachMappedCopy(pinned.db, existing.id, mediaPath, file)
      invalidateMediaDerivedCaches()
      return {id: existing.id, title: existing.name || file.name, created: false}
    }
  }
  const liveAdapter = retainSourceAdapter(adapter)
  const openFound: OpenCopySource = async (current, filePath, openSignal) => {
    const parsed = parseCloudMediaPath(filePath)
    if (parsed?.connectionId === connectionId) return {adapter: liveAdapter, key: parsed.resourceKey}
    return openCopySource(current, filePath, openSignal)
  }
  const decision = await decideImportLocation(pinned.db, {
    path: mediaPath, size: file.size,
    mapped: {kind: connection.provider as 'gdrive' | 'onedrive' | 'dropbox', connectionId, resourceKey: file.resourceKey, size: file.size},
    signal, open: openFound,
  })
  if (decision.action === 'mapped-mismatch') throw sourceError('mapped_size_mismatch')
  if (decision.action === 'occupied') throw sourceError('copy_already_cataloged')
  if (decision.action === 'known' || decision.action === 'copy') {
    const existing = existingImportCard(pinned.db, decision.mediaId)
    if (existing?.deletedAt) throw sourceError('media_in_trash')
    if (existing) {
      if (decision.action === 'copy') await applyImportCopy(pinned.db, existing.id, mediaPath, file, false, openFound)
      invalidateMediaDerivedCaches()
      return {id: existing.id, title: existing.name || file.name, created: false}
    }
  }
  if (decision.action === 'moved') throw sourceError('relink_required', 409)
  if (decision.action === 'duplicate-cards' || decision.action === 'ambiguous') throw sourceError('duplicate_cards', 409)
  const result = pinned.db.drizzle.transaction(() => {
    const result = repo.findOrCreateByPath(mediaPath, {name: file.name, basename: file.name, ext: path.posix.extname(file.name).slice(1).toLowerCase(), filesize: file.size, mediaTypeId: type.id})
    fillCloudMediaMetadata(pinned.db, result.row.id, kind, file)
    const location = pinned.db.drizzle.select().from(mediaLocations).where(and(eq(mediaLocations.connectionId, connectionId), eq(mediaLocations.resourceKey, file.resourceKey))).get()
    const values = {version: file.version, availability: 'available' as const, lastVerifiedAt: new Date().toISOString()}
    if (location) pinned.db.drizzle.update(mediaLocations).set(values).where(eq(mediaLocations.id, location.id)).run()
    else pinned.db.drizzle.insert(mediaLocations).values({id: randomUUID(), mediaId: result.row.id, connectionId, resourceKey: file.resourceKey, ...values}).run()
    return {id: result.row.id, title: result.row.name || file.name, created: result.created}
  })
  invalidateMediaDerivedCaches()
  return result
}
