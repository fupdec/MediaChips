import {bindSourceProfile, isSourceProfileRemoved, listSourceProfiles, removeSourceProfile} from '../sourceProfiles'
import {requestAutomaticCopyDiscovery, notifyCopySourceConnected} from '../mediaSources/copyDiscoveryTriggers'
import {offlinePlayback, sendOfflineFile} from '../mediaSources/offline'
import {connectionDisplayName} from '../mediaSources/playbackSourceInfo'
import {randomUUID, createHash} from 'crypto'
import path from 'path'
import {Readable} from 'stream'
import {pipeline} from 'stream/promises'
import type {Request, Response} from 'express'
import {eq, and, inArray} from 'drizzle-orm'
import type {ApiDb} from '../../types/db'
import {sourceConnections, mediaLocations} from '../../db/schema/mediaSources'
import {createMediaRepository} from '../../db/repositories/media'
import {createMediaTypesRepository} from '../../db/repositories/mediaTypes'
import {createVideoMetadataRepository} from '../../db/repositories/videoMetadata'
import {NasConnectionSchema, type NasConnectionInput, type NasConnection, type NasImportResult} from '../../../shared/nas'
import {nasMediaPath, parseNasMediaPath} from '../../../shared/remoteMedia'
import {NAS_SOURCE_CAPABILITIES} from '../../../shared/mediaSources'
import {createNasSourceAdapter} from '../mediaSources/nasAdapter'
import {nasFileVersion, type SourceReadAdapter} from '../mediaSources/adapter'
import {resolveMediaLocation, nasVersionMatches} from '../mediaSources/locations'
import {computeSourceOshash} from '../mediaSources/oshash'
import {parseSourceRange} from '../mediaSources/range'
import {createNasCredentialStore, type NasCredentialStore, type NasCredentials} from './credentials'
import {connectNas, normalizeNasRelativePath, type NasTransport, type NasFile} from './transport'
import {NasError, normalizeNasError} from './errors'
import {mediaFileKind, mediaFileContentType, remoteImportKind} from '../../../shared/mediaFormats'
import {invalidateMediaDerivedCaches} from '../mediaCacheInvalidation'
import {markCatalogSourceDisconnected} from '../mediaCatalogSources'
import {attachMappedCopy, mappedImportConflict} from '../mediaSources/sourceRootMapping'
import {applyImportCopy, decideImportLocation, existingImportCard} from '../mediaSources/importLocation'
import {openCopySource, retainSourceAdapter, type OpenCopySource} from '../mediaSources/copies'
import {beginNasForegroundWork} from './foregroundActivity'
import {sharedUnreachableConnections} from './unreachableConnections'
import {createNasConnectionPool, isPooledNasProtocol, nasPoolFingerprint, sharedNasConnectionPool, type NasConnectionPool} from './connectionPool'

type Connector = typeof connectNas
type PlaybackSession = {library: string; mediaId: number | null; mediaPath: string | null; locationId: string | null; connectionId: string; path: string; size: number; version: string; expires: number}
export const parseNasRange = parseSourceRange
const fileVersion = nasFileVersion

/** One service per API process; every operation also checks the active library. */
export function createNasService(options: {connect?: Connector; credentials?: NasCredentialStore; pool?: NasConnectionPool} = {}) {
  const connect = options.connect || connectNas
  const secrets = options.credentials || createNasCredentialStore()
  const sessions = new Map<string, PlaybackSession>()
  const activeRequests = new Map<string, Set<AbortController>>()
  const track = (id: string, controller: AbortController) => {
    const requests = activeRequests.get(id) || new Set<AbortController>()
    requests.add(controller); activeRequests.set(id, requests)
    return () => { requests.delete(controller); if (!requests.size) activeRequests.delete(id) }
  }
  // An SFTP handshake costs seconds, and a player issues several Range requests per seek/open.
  // Idle SFTP connections are kept briefly and reused by the next request of the same NAS; the pool is shared
  // with background processing (`openSource`) unless a test injects its own connector.
  const pool = options.pool || (options.connect ? createNasConnectionPool() : sharedNasConnectionPool)
  const poolKey = (row: typeof sourceConnections.$inferSelect) => nasPoolFingerprint(row.config, row.credentialRef)
  const openPooled = (row: typeof sourceConnections.$inferSelect, config: NasConnectionInput, requestSignal?: AbortSignal) =>
    pool.open(row.id, poolKey(row), life => connect(config, secrets.get(row.credentialRef), life), requestSignal)
  const closePooled = (transport: NasTransport) => pool.close(transport)
  const takeIdle = (row: typeof sourceConnections.$inferSelect) => pool.take(row.id, poolKey(row))
  const invalidateConnection = (id: string) => {
    pool.invalidate(id)
    sharedUnreachableConnections.forget(id)
    for (const [key, session] of sessions) if (session.connectionId === id) sessions.delete(key)
    for (const controller of activeRequests.get(id) || []) controller.abort()
  }
  const libraryKey = (db: ApiDb) => String(db.path || db.config?.id || '')
  const playbackPlan = (db: ApiDb, session: Omit<PlaybackSession, 'library' | 'expires'>, title: string) => {
    for (const [key, value] of sessions) if (value.expires < Date.now()) sessions.delete(key)
    while (sessions.size >= 100) sessions.delete(sessions.keys().next().value!)
    const id = randomUUID()
    sessions.set(id, {...session, library: libraryKey(db), expires: Date.now() + 6 * 60 * 60_000})
    const route = session.mediaId == null ? `/connections/${session.connectionId}` : `/media/${session.mediaId}`
    return {url: `/api/nas${route}/stream?session=${id}`, kind: 'mp4' as const,
      title, qualities: [], quality: null, adaptive: false,
      source: {provider: 'nas' as const, name: connectionDisplayName(db, session.connectionId), offline: false}}
  }
  const connectionRow = (db: ApiDb, id: string) => {
    bindSourceProfile(db.sqlite, id, ['nas'])
    const row = db.drizzle.select().from(sourceConnections).where(eq(sourceConnections.id, id)).get()
    if (!row || row.provider !== 'nas' || isSourceProfileRemoved(db.sqlite, id)) throw new NasError('connection_not_found', 'NAS connection is unavailable in this library.', 404)
    return row
  }
  const publicConnection = (row: typeof sourceConnections.$inferSelect): NasConnection => {
    const config = NasConnectionSchema.parse(JSON.parse(row.config))
    let credentials: NasCredentials = {}
    if (secrets.has(row.credentialRef)) {
      try { credentials = secrets.get(row.credentialRef) } catch { /* Allow re-entry if the local vault is unavailable. */ }
    }
    const hasPassword = Boolean(credentials.password)
    const hasPrivateKey = Boolean(credentials.privateKey)
    return {...config, id: row.id, hasCredentials: hasPassword || hasPrivateKey, hasPassword, hasPrivateKey, capabilities: NAS_SOURCE_CAPABILITIES}
  }
  const withTransport = async <T>(db: ApiDb, id: string, action: (transport: SourceReadAdapter, assertCurrent: () => void, signal: AbortSignal) => Promise<T>, signal?: AbortSignal, options: {pool?: boolean} = {}) => {
    const library = libraryKey(db)
    const sqlite = db.sqlite
    const row = connectionRow(db, id)
    const controller = new AbortController()
    const abort = () => controller.abort()
    signal?.addEventListener('abort', abort, {once: true})
    if (signal?.aborted) abort()
    const assertCurrent = () => {
      if (libraryKey(db) !== library || db.sqlite !== sqlite) throw new NasError('library_changed', 'The active library changed. Try again.', 409)
      if (controller.signal.aborted) throw new NasError('cancelled', 'NAS request cancelled.', 499)
      clearTimeout(timer); timer = setTimeout(() => controller.abort(), 30_000)
    }
    const untrack = track(id, controller)
    let timer = setTimeout(() => controller.abort(), 30_000)
    let transport: NasTransport | undefined
    let done = false
    try {
      const config = NasConnectionSchema.parse(JSON.parse(row.config))
      // Playback preparation hands its SFTP connection to the stream requests that follow at once.
      const pooled = Boolean(options.pool) && isPooledNasProtocol(config.protocol)
      let reused = pooled ? takeIdle(row) : undefined
      transport = reused ?? (pooled ? await openPooled(row, config, controller.signal) : await connect(config, secrets.get(row.credentialRef), controller.signal))
      assertCurrent()
      let result: T
      try { result = await action(createNasSourceAdapter(transport), assertCurrent, controller.signal) }
      catch (err) {
        // An idle connection may have been dropped by the NAS: retry once on a fresh one.
        if (!reused || controller.signal.aborted) throw err
        closePooled(transport); reused = undefined
        transport = await openPooled(row, config, controller.signal)
        assertCurrent()
        result = await action(createNasSourceAdapter(transport), assertCurrent, controller.signal)
      }
      assertCurrent()
      done = true
      return result
    } finally {
      clearTimeout(timer); signal?.removeEventListener('abort', abort); untrack()
      if (transport) { if (pool.owns(transport)) pool.release(transport, done); else transport.close() }
    }
  }

  const importPath = (input: string) => {
    const resourceKey = normalizeNasRelativePath(input)
    const ext = path.posix.extname(resourceKey).slice(1).toLowerCase()
    const kind = remoteImportKind(resourceKey)
    if (!kind) throw new NasError('unsupported_format', 'Select a supported video, audio, image or comic file.', 415)
    return {resourceKey, ext, kind}
  }
  const storeFile = async (db: ApiDb, connectionId: string, input: string, file: NasFile,
    assertCurrent: () => void, signal: AbortSignal, session?: SourceReadAdapter) => {
    const {resourceKey, ext, kind} = importPath(input)
    if (file.isDirectory || !Number.isSafeInteger(file.size) || file.size <= 0) throw new NasError('invalid_file', 'Select a non-empty media file.')
    const repo = createMediaRepository(db.drizzle)
    const version = fileVersion(file)
    const locationsAtPath = db.drizzle.select().from(mediaLocations).where(and(eq(mediaLocations.connectionId, connectionId), eq(mediaLocations.resourceKey, resourceKey))).all()
    const existingLocation = locationsAtPath.find(location => nasVersionMatches(location.version, version))
    if (existingLocation) {
      const existing = repo.findById(existingLocation.mediaId)
      if (existing?.deletedAt) throw new NasError('in_trash', 'Restore this file from Trash before importing it again.', 409)
      if (existing) {
        db.drizzle.update(mediaLocations).set({version, availability: 'available', lastVerifiedAt: new Date().toISOString()})
          .where(eq(mediaLocations.id, existingLocation.id)).run()
        requestAutomaticCopyDiscovery(db, [{connectionId, key: resourceKey}], 'import')
        return {id: existing.id, title: existing.name || path.posix.basename(resourceKey), created: false}
      }
    }
    const mapped = mappedImportConflict(db, {kind: 'nas', connectionId, resourceKey, size: file.size})
    if (mapped?.status === 'size_mismatch') throw new NasError('mapped_size_mismatch', 'The mapped file has a different size. The library card was left unchanged.', 409)
    if (mapped?.status === 'occupied') throw new NasError('copy_already_cataloged', 'This path already belongs to another card.', 409)
    if (mapped?.status === 'linked') {
      const existing = repo.findById(mapped.mediaId)
      if (existing?.deletedAt) throw new NasError('in_trash', 'Restore this file from Trash before importing it again.', 409)
      if (existing) {
        attachMappedCopy(db, existing.id, nasMediaPath(connectionId, resourceKey), {
          size: file.size, version, name: path.posix.basename(resourceKey),
        })
        requestAutomaticCopyDiscovery(db, [{connectionId, key: resourceKey}], 'import')
        return {id: existing.id, title: existing.name || path.posix.basename(resourceKey), created: false}
      }
    }
    const row = connectionRow(db, connectionId)
    const config = NasConnectionSchema.parse(JSON.parse(row.config))
    const credentials = secrets.get(row.credentialRef)
    const liveAdapter = session && config.protocol !== 'ftp' && config.protocol !== 'ftps'
      ? retainSourceAdapter(session)
      : null
    const openFound: OpenCopySource = async (current, filePath, openSignal) => {
      const parsed = parseNasMediaPath(filePath)
      if (parsed?.connectionId === connectionId) {
        if (liveAdapter) return {adapter: liveAdapter, key: parsed.relativePath}
        return {adapter: createNasSourceAdapter(await connect(config, credentials, openSignal)), key: parsed.relativePath}
      }
      return openCopySource(current, filePath, openSignal)
    }
    const importDecision = await decideImportLocation(db, {
      path: nasMediaPath(connectionId, resourceKey), size: file.size,
      mapped: {kind: 'nas', connectionId, resourceKey, size: file.size},
      signal, open: openFound,
    })
    if (importDecision.action === 'mapped-mismatch') throw new NasError('mapped_size_mismatch', 'The mapped file has a different size. The library card was left unchanged.', 409)
    if (importDecision.action === 'occupied') throw new NasError('copy_already_cataloged', 'This path already belongs to another card.', 409)
    if (importDecision.action === 'known' || importDecision.action === 'copy') {
      const existing = existingImportCard(db, importDecision.mediaId)
      if (existing?.deletedAt) throw new NasError('in_trash', 'Restore this file from Trash before importing it again.', 409)
      if (existing) {
        if (importDecision.action === 'copy') {
          await applyImportCopy(db, existing.id, nasMediaPath(connectionId, resourceKey), {
            size: file.size, version, name: path.posix.basename(resourceKey),
          }, false, openFound)
        }
        requestAutomaticCopyDiscovery(db, [{connectionId, key: resourceKey}], 'import')
        return {id: existing.id, title: existing.name || path.posix.basename(resourceKey), created: false}
      }
    }
    if (importDecision.action === 'moved') throw new NasError('relink_required', 'This file matches a card whose locations are unavailable. Confirm relink instead of importing a second card.', 409)
    if (importDecision.action === 'duplicate-cards' || importDecision.action === 'ambiguous') {
      throw new NasError('duplicate_cards', 'This file matches existing cards. Review the merge proposal instead of creating another card.', 409)
    }
    const type = createMediaTypesRepository(db.drizzle).findByType(kind)
    if (!type) throw new NasError('media_type', 'This media type is not configured.')
    let oshash: string | undefined
    if (file.size > 8) {
      // An SFTP session serves several bounded reads. Opening a fresh SSH login per sample costs a full
      // handshake each (seconds over WAN) and trips connection throttling on routers. FTP ends its
      // session after a bounded read, so it keeps fresh sessions.
      const reusable = liveAdapter
      const sampled = await computeSourceOshash(async sampleSignal => {
        return reusable ?? createNasSourceAdapter(await connect(config, credentials, sampleSignal))
      }, resourceKey, {
        signal, assertCurrent,
        validate(current) {
          if (current.version !== version) throw new NasError('file_changed', 'NAS file changed during import.', 409)
        },
      })
      oshash = sampled.value
    }

    assertCurrent()
    const result = db.drizzle.transaction(tx => {
      const txRepo = createMediaRepository(tx)
      const item = txRepo.findOrCreateByPath(nasMediaPath(connectionId, resourceKey, createHash('sha256').update(version).digest('hex')), {
        name: path.posix.basename(resourceKey, `.${ext}`), basename: path.posix.basename(resourceKey), ext,
        filesize: file.size, mediaTypeId: type.id,
      })
      if (item.row.deletedAt) throw new NasError('in_trash', 'Restore this file from Trash before importing it again.', 409)
      tx.insert(mediaLocations).values({id: randomUUID(), mediaId: item.row.id, connectionId, resourceKey, version: fileVersion(file), availability: 'available', lastVerifiedAt: new Date().toISOString()}).onConflictDoNothing().run()
      if (item.created && oshash) txRepo.updateById(item.row.id, {oshash})
      if (item.created && kind !== 'image' && kind !== 'comic') createVideoMetadataRepository(tx).create({mediaId: item.row.id, duration: 0})
      return {id: item.row.id, title: item.row.name || path.posix.basename(resourceKey), created: item.created}
    })
    requestAutomaticCopyDiscovery(db, [{connectionId, key: resourceKey}], 'import')
    return result
  }

  return {
    connections(db: ApiDb): NasConnection[] { return listSourceProfiles(db.sqlite, 'nas').map(publicConnection) },
    async saveConnection(db: ApiDb, raw: NasConnectionInput, id: string = randomUUID()) {
      const input = NasConnectionSchema.parse(raw)
      if (isSourceProfileRemoved(db.sqlite, id)) throw new NasError('connection_not_found', 'NAS connection was removed.', 404)
      const library = libraryKey(db)
      const old = bindSourceProfile(db.sqlite, id, ['nas']) || db.drizzle.select().from(sourceConnections).where(eq(sourceConnections.id, id)).get()
      if (old && old.provider !== 'nas') throw new NasError('connection_identity', 'This connection belongs to another provider.', 409)
      const sqlite = db.sqlite
      const credentials: NasCredentials = {password: input.password, privateKey: input.privateKey, passphrase: input.passphrase}
      // An empty editor field means keep the saved credentials, also for API clients.
      const hasNewSecret = Boolean(input.password || input.privateKey)
      const secret = hasNewSecret ? credentials : old ? secrets.get(old.credentialRef) : {}
      if (!secret.password && !secret.privateKey) throw new NasError('credentials_required', 'Enter a password or SSH private key.', 400)
      const controller = new AbortController()
      const timer = setTimeout(() => controller.abort(), 30_000)
      let transport: NasTransport | undefined
      try {
        transport = await connect(input, secret, controller.signal)
        await transport.list('')
        if (libraryKey(db) !== library || db.sqlite !== sqlite) throw new NasError('library_changed', 'The active library changed. Try again.', 409)
        if (isSourceProfileRemoved(sqlite, id)) throw new NasError('connection_not_found', 'NAS connection was removed.', 404)
        if (old) {
          const previous = NasConnectionSchema.parse(JSON.parse(old.config))
          if (['protocol', 'host', 'port', 'username', 'root'].some(k => previous[k as keyof NasConnectionInput] !== input[k as keyof NasConnectionInput])) {
            throw new NasError('connection_identity', 'Create a new connection to change the server, account or root folder.', 409)
          }
        }
        const {password: _password, privateKey: _key, passphrase: _passphrase, ...config} = input
        const ref = old?.credentialRef || randomUUID()
        if (hasNewSecret) secrets.set(ref, secret)
        try {
          db.drizzle.insert(sourceConnections).values({id, provider: 'nas', config: JSON.stringify(config), credentialRef: ref, createdAt: new Date().toISOString()})
            .onConflictDoUpdate({target: sourceConnections.id, set: {config: JSON.stringify(config)}}).run()
        } catch (err) { if (!old) secrets.delete(ref); throw err }
        invalidateConnection(id)
        notifyCopySourceConnected(db, id)
        return publicConnection(connectionRow(db, id))
      } finally { clearTimeout(timer); transport?.close() }
    },
    disconnect(db: ApiDb, id: string) {
      const row = connectionRow(db, id)
      secrets.delete(row.credentialRef)
      invalidateConnection(id)
      markCatalogSourceDisconnected(db, id)
      // Keep connection metadata and media locations so re-authentication preserves identity.
    },
    removeConnection(db: ApiDb, id: string) {
      if (isSourceProfileRemoved(db.sqlite, id)) return
      this.disconnect(db, id)
      removeSourceProfile(db.sqlite, id)
    },
    async list(db: ApiDb, id: string, relative: string, pageToken?: string) {
      const normalized = normalizeNasRelativePath(relative)
      // Browsing opens many folders in a row; a fresh SSH handshake per folder costs seconds on a slow link,
      // so SFTP listings reuse the idle pool like playback does.
      const page = await withTransport(db, id, transport => transport.list(normalized, pageToken), undefined, {pool: true})
      const visible = page.entries.map(entry => ({...entry, path: entry.resourceKey}))
      const filePaths = visible.filter(entry => !entry.isDirectory).map(entry => entry.path)
      const locations = filePaths.length ? db.drizzle.select().from(mediaLocations).where(and(
        eq(mediaLocations.connectionId, id), inArray(mediaLocations.resourceKey, filePaths),
      )).all() : []
      const imported = new Map(locations.map(location => [JSON.stringify([location.resourceKey, location.version]), location.mediaId]))
      // Browsing a folder is not a folder update; copy discovery runs only after reconciliation or watched-folder changes.
      return {path: normalized, entries: visible.map(entry => ({...entry,
        mediaId: entry.isDirectory ? null : imported.get(JSON.stringify([entry.path, fileVersion(entry)])) ?? null,
      })),
        truncated: Boolean(page.nextPageToken), nextPageToken: page.nextPageToken}
    },
    async importFile(db: ApiDb, connectionId: string, input: string) {
      const {resourceKey} = importPath(input)
      const result = await withTransport(db, connectionId, async (transport, assertCurrent, signal) => {
        const file = await transport.stat(resourceKey, signal)
        assertCurrent()
        return storeFile(db, connectionId, resourceKey, file, assertCurrent, signal, transport)
      })
      invalidateMediaDerivedCaches()
      return result
    },
    async importFiles(db: ApiDb, connectionId: string, inputs: string[], signal?: AbortSignal): Promise<{results: NasImportResult[]}> {
      if (!inputs.length || inputs.length > 20) throw new NasError('invalid_request', 'Select between 1 and 20 files per request.', 400)
      try {
        return await withTransport(db, connectionId, async (transport, assertCurrent, importSignal) => {
          const results: NasImportResult[] = []
          for (const input of new Set(inputs)) {
            assertCurrent()
            try {
              const {resourceKey} = importPath(input)
              const file = await transport.stat(resourceKey, importSignal)
              assertCurrent()
              results.push({path: input, ok: true, ...await storeFile(db, connectionId, resourceKey, file, assertCurrent, importSignal, transport)})
            } catch (err) {
              assertCurrent()
              const error = normalizeNasError(err)
              results.push({path: input, ok: false, code: error.code, message: error.message})
            }
          }
          return {results}
        }, signal)
      } finally { invalidateMediaDerivedCaches() }
    },
    async preparePreview(db: ApiDb, connectionId: string, input: string, signal?: AbortSignal) {
      const {resourceKey, kind} = importPath(input)
      if (kind === 'comic') throw new NasError('unsupported_format', 'Comics are opened from the library, not as a video preview.', 415)
      const file = await withTransport(db, connectionId, transport => transport.stat(resourceKey), signal, {pool: true})
      if (file.isDirectory || !Number.isSafeInteger(file.size) || file.size <= 0) throw new NasError('invalid_file', 'Select a non-empty media file.')
      return playbackPlan(db, {mediaId: null, mediaPath: null, locationId: null, connectionId,
        path: resourceKey, size: file.size, version: fileVersion(file)}, path.posix.basename(resourceKey))
    },
    async prepare(db: ApiDb, mediaId: number, signal?: AbortSignal) {
      const media = createMediaRepository(db.drizzle).findById(mediaId)
      if (!media || media.deletedAt || !parseNasMediaPath(media.path)) throw new NasError('not_found', 'NAS file is unavailable.', 404)
      const offline = offlinePlayback(db, mediaId)
      if (offline) return offline
      let resolved: ReturnType<typeof resolveMediaLocation>
      try { resolved = resolveMediaLocation(db, mediaId) }
      catch { throw new NasError('location_not_found', 'NAS location is missing. Reconnect and import the file again.', 409) }
      if (resolved.provider !== 'nas') throw new NasError('not_found', 'NAS file is unavailable.', 404)
      const location = resolved.location
      const originalPath = media.path
      const file = await withTransport(db, location.connectionId, transport => transport.stat(location.resourceKey), signal, {pool: true})
      if (file.isDirectory || !Number.isSafeInteger(file.size) || file.size <= 0) throw new NasError('not_found', 'NAS file is unavailable.', 404)
      const current = createMediaRepository(db.drizzle).findById(mediaId)
      if (!current || current.deletedAt || current.path !== originalPath) throw new NasError('media_changed', 'The file changed. Open it again.', 409)
      if (!nasVersionMatches(location.version, fileVersion(file))) throw new NasError('file_changed', 'The NAS file changed since import. Re-import it as a new version before using saved markers.', 409)
      db.drizzle.update(mediaLocations).set({version: fileVersion(file), availability: 'available', lastVerifiedAt: new Date().toISOString()}).where(eq(mediaLocations.id, location.id)).run()
      if (location.availability !== 'available') invalidateMediaDerivedCaches()
      return playbackPlan(db, {mediaId, mediaPath: originalPath, locationId: location.id, connectionId: location.connectionId,
        path: location.resourceKey, size: file.size, version: fileVersion(file)}, media.name || '')
    },
    async streamImage(db: ApiDb, req: Request, res: Response, mediaPath: string): Promise<void> {
      const parsed = parseNasMediaPath(mediaPath)
      if (!parsed || mediaFileKind(parsed.relativePath) !== 'image') throw new NasError('unsupported_format', 'Select a supported image file.', 415)
      const controller = new AbortController()
      const abort = () => controller.abort()
      res.once('close', abort)
      try {
        const row = createMediaRepository(db.drizzle).findByPathVariants([mediaPath])
        if (mediaPath.includes('?v=') && !row) throw new NasError('not_found', 'NAS image is unavailable.', 404)
        if (row && offlinePlayback(db, row.id)) { sendOfflineFile(db, row.id, res); return }
        const plan = row ? await this.prepare(db, row.id, controller.signal)
          : await this.preparePreview(db, parsed.connectionId, parsed.relativePath, controller.signal)
        const sessionId = new URL(plan.url, 'http://localhost').searchParams.get('session')!
        try { await this.stream(db, req, res, row?.id ?? null, parsed.connectionId, sessionId) }
        finally { sessions.delete(sessionId) }
      } finally { res.removeListener('close', abort) }
    },
    async stream(db: ApiDb, req: Request, res: Response, mediaId: number | null, connectionId?: string, sessionId?: string) {
      const id = sessionId || (typeof req.query.session === 'string' ? req.query.session : '')
      const session = sessions.get(id)
      const media = mediaId == null ? null : createMediaRepository(db.drizzle).findById(mediaId)
      const location = session?.locationId ? db.drizzle.select().from(mediaLocations).where(eq(mediaLocations.id, session.locationId)).get() : null
      if (!session || session.mediaId !== mediaId || session.library !== libraryKey(db) || session.expires < Date.now()
        || (mediaId == null ? session.connectionId !== connectionId
          : !media || media.deletedAt || media.path !== session.mediaPath || !location || location.mediaId !== mediaId
            || location.connectionId !== session.connectionId || location.resourceKey !== session.path || location.version !== session.version)) {
        throw new NasError('expired_session', 'Playback session expired. Reconnect and retry.', 410)
      }
      const row = connectionRow(db, session.connectionId)
      const etag = `"${createHash('sha256').update(session.version).digest('hex')}"`
      // A stale If-Range validator requests the complete current representation.
      const range = parseNasRange(req.headers['if-range'] && req.headers['if-range'] !== etag ? undefined : req.headers.range, session.size)
      if (!range) { res.status(416).setHeader('Content-Range', `bytes */${session.size}`); res.end(); return }
      const controller = new AbortController()
      const untrack = track(session.connectionId, controller)
      // Background NAS workers hold off while a player is reading.
      const endForeground = beginNasForegroundWork()
      const onClose = () => controller.abort()
      res.once('close', onClose)
      // Diagnostics for slow/odd NAS playback: one line per stream request with timings and outcome.
      const startedAt = Date.now()
      const trace: {statAt?: number; firstByteAt?: number; sent: number; error?: string} = {sent: 0}
      const rangeText = typeof req.headers.range === 'string' ? req.headers.range : '-'
      let transport: NasTransport | undefined
      let body: Awaited<ReturnType<NasTransport['read']>> | undefined
      let clientClosed = false
      let failed = true
      res.once('close', () => { clientClosed = true })
      let stalled = false
      const stall = () => { stalled = true; controller.abort() }
      // Connect + stat + open can take a while on a slow link, so the first byte gets a longer budget than a pause mid-stream.
      let timer = setTimeout(stall, 60_000)
      const touch = () => {
        if (session.library !== libraryKey(db)) controller.abort()
        clearTimeout(timer); timer = setTimeout(stall, 30_000)
      }
      try {
        const config = NasConnectionSchema.parse(JSON.parse(row.config))
        const pooled = isPooledNasProtocol(config.protocol)
        const open = () => pooled ? openPooled(row, config, controller.signal) : connect(config, secrets.get(row.credentialRef), controller.signal)
        let reused = pooled ? takeIdle(row) : undefined
        transport = reused ?? await open()
        let file
        try { file = await createNasSourceAdapter(transport).stat(session.path, controller.signal) }
        catch (err) {
          // An idle connection may have been dropped by the NAS: reconnect once.
          if (!reused || controller.signal.aborted) throw err
          closePooled(transport); reused = undefined
          transport = await open()
          file = await createNasSourceAdapter(transport).stat(session.path, controller.signal)
        }
        trace.statAt = Date.now() - startedAt
        if (fileVersion(file) !== session.version) throw new NasError('file_changed', 'The NAS file changed. Open the new version.', 409)
        if (session.library !== libraryKey(db) || !sessions.has(id)) throw new NasError('expired_session', 'Playback session expired.', 410)
        if (mediaId != null) {
          const active = createMediaRepository(db.drizzle).findById(mediaId)
          if (!active || active.deletedAt || active.path !== session.mediaPath) throw new NasError('not_found', 'NAS file was removed or changed.', 404)
        }
        res.status(range.partial ? 206 : 200)
        res.setHeader('Content-Type', mediaFileContentType(session.path) || 'application/octet-stream')
        res.setHeader('X-Content-Type-Options', 'nosniff')
        res.setHeader('Accept-Ranges', 'bytes')
        res.setHeader('ETag', etag)
        res.setHeader('Cache-Control', 'no-store')
        if (req.query.download === '1') {
          res.setHeader('Content-Disposition', `attachment; filename*=UTF-8''${encodeURIComponent(path.posix.basename(session.path))}`)
        }
        res.setHeader('Content-Length', range.end - range.start + 1)
        if (range.partial) res.setHeader('Content-Range', `bytes ${range.start}-${range.end}/${session.size}`)
        if (req.method === 'HEAD') { failed = false; res.end(); return }
        const downloaded = await createNasSourceAdapter(transport).read(session.path, range.partial ? `bytes=${range.start}-${range.end}` : undefined, controller.signal)
        body = Buffer.isBuffer(downloaded.body) ? Readable.from([downloaded.body]) : downloaded.body
        const cancelBody = () => body?.destroy(new NasError('cancelled', 'Playback request cancelled.', 499))
        controller.signal.addEventListener('abort', cancelBody, {once: true})
        if (controller.signal.aborted) cancelBody()
        body.on('data', (chunk: Buffer) => {
          trace.firstByteAt ??= Date.now() - startedAt
          trace.sent += chunk.length
          touch()
        })
        await pipeline(body, res)
        failed = false
      } catch (err) {
        trace.error = `${(err as {code?: string})?.code || ''} ${(err as Error)?.message || err}`.trim()
        throw err
      } finally {
        console.warn(`[nas-stream] ${req.method} ${row.id.slice(0, 8)} ${path.posix.basename(session.path)} range=${rangeText} -> ${res.statusCode}`
          + ` size=${session.size} sent=${trace.sent} stat=${trace.statAt ?? '-'}ms firstByte=${trace.firstByteAt ?? '-'}ms`
          + ` total=${Date.now() - startedAt}ms clientClosed=${clientClosed} stalled=${stalled}${trace.error ? ` error="${trace.error}"` : ''}`)
        // A seek makes the player drop the previous response mid-body; that is not a connection fault.
        const reusable = Boolean(transport && pool.owns(transport) && (!failed || (clientClosed && !stalled)))
        clearTimeout(timer); untrack(); endForeground(); res.removeListener('close', onClose); controller.abort(); body?.destroy()
        if (transport) { if (pool.owns(transport)) pool.release(transport, reusable); else transport.close() }
      }
    },
  }
}
export type NasService = ReturnType<typeof createNasService>
