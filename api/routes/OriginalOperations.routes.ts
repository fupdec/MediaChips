import express, {type Express, type Request, type Response} from 'express'
import {z} from 'zod'
import type {ApiDb} from '../types/db'
import {createOriginalOperationsService} from '../services/originals/service'
import {copyName, listOriginalCopies, resolveCopySource} from '../services/originals/copySource'
import {withLocalAvailability} from '../services/mediaSources/localCopyAvailability'
import {openSource} from '../services/mediaSources/context'
import {DEFAULT_DRIVE_CONNECTION_ID} from '../../shared/mediaSources'
import {resolveMediaLocation} from '../services/mediaSources/locations'
import {getCloudDriveService} from '../services/cloudDrive'
import path from 'path'
import {ORIGINAL_BATCH_MAX_ITEMS, OriginalBatchSchema, type OriginalCopy} from '../../shared/originalOperations'
import {createMediaRepository} from '../db/repositories/media'
import {sourceConnections} from '../db/schema/mediaSources'

export default function registerOriginalOperations(app: Express, db: ApiDb, service = createOriginalOperationsService(db)) {
  const router = express.Router()
  router.use((_req, res, next) => { res.setHeader('Cache-Control', 'no-store'); next() })
  const handle = (action: (req: Request, res: Response) => unknown) => async (req: Request, res: Response) => {
    try { await action(req, res) } catch (err) {
      if (res.headersSent || res.destroyed) return
      const error = err as {status?: number; code?: string}
      res.status(err instanceof z.ZodError ? 400 : error.status || 500).json({code: err instanceof z.ZodError ? 'invalid_request' : error.code || 'operation_failed'})
    }
  }
  const id = (value: unknown) => z.string().uuid().parse(value)
  router.get('/destinations', handle((_req, res) => {
    const destinations = [{id: 'local', provider: 'local', name: '', writable: true},
      ...db.drizzle.select().from(sourceConnections).all().filter(row => row.provider === 'nas').map(row => ({
        id: row.id, provider: 'nas', name: String(JSON.parse(row.config).name || ''), writable: true,
      }))]
    const drive = getCloudDriveService().status()
    if (drive.authenticated) destinations.push({id: 'google-drive', provider: 'gdrive', name: '', writable: drive.capabilities.move})
    res.json(destinations)
  }))
  /** The chosen file instead of the card's own one. Cloud names are known only to the provider. */
  const copyInfo = async (mediaId: number, chosen: ReturnType<typeof resolveCopySource>) => {
    const {copy, ref} = chosen
    let name = copyName(copy.path), parentKey: string | undefined
    let writable = copy.provider === 'nas' || copy.provider === 'local'
    if (ref.connectionId === DEFAULT_DRIVE_CONNECTION_ID) {
      const drive = getCloudDriveService()
      try {
        const file = await drive.transport.getFileMeta(ref.key)
        parentKey = file.parents?.[0] || 'root'; name = file.name; writable = drive.status().capabilities.move
      } catch { writable = false }
    } else if (!name) {
      const signal = AbortSignal.timeout(30_000)
      const adapter = await openSource(db, ref.connectionId!, signal)
      try { name = (await adapter.stat(ref.key, signal)).name } finally { adapter.close() }
    }
    name ||= resolveCardName(mediaId)
    return {provider: copy.provider, path: copy.path, name, ext: path.extname(name).slice(1).toLowerCase(), parentKey, source: ref, writable, copyId: copy.id}
  }
  const resolveCardName = (mediaId: number) => {
    const card = createMediaRepository(db.drizzle).findById(mediaId)
    return card?.basename || card?.name || ''
  }
  const sourceInfo = async (mediaId: number, copyId?: string) => {
    if (copyId) {
      const chosen = resolveCopySource(db, mediaId, copyId)
      if (!chosen.primary) return copyInfo(mediaId, chosen)
    }
    const resolved = resolveMediaLocation(db, mediaId)
    let parentKey: string | undefined
    let name = resolved.provider === 'local' ? path.basename(resolved.card.path) : resolved.provider === 'nas' ? path.posix.basename(resolved.location.resourceKey) : resolved.card.basename || resolved.card.name || ''
    let writable = resolved.provider === 'nas' || (resolved.provider === 'local' && !resolved.card.path.includes('://') && !resolved.card.path.includes('!/'))
    if (resolved.provider === 'gdrive') {
      const drive = getCloudDriveService()
      writable = drive.status().capabilities.move
      try { const file = await drive.transport.getFileMeta(resolved.location.resourceKey); parentKey = file.parents?.[0] || 'root'; name = file.name } catch { writable = false }
    }
    return {provider: resolved.provider, path: resolved.card.path, name, ext: resolved.card.ext, parentKey,
      source: resolved.provider === 'local' ? {key: resolved.card.path} : {connectionId: resolved.location.connectionId, key: resolved.location.resourceKey},
      writable}
  }
  router.get('/media/:id', handle(async (req, res) => {
    res.json(await sourceInfo(z.coerce.number().int().positive().parse(req.params.id)))
  }))
  // One request for a whole selection; an unavailable card is reported on its own and does not fail the rest.
  router.post('/media/sources', express.json(), handle(async (req, res) => {
    const {ids, copies: chosen = {}} = z.object({ids: z.array(z.number().int().positive()).min(1).max(ORIGINAL_BATCH_MAX_ITEMS),
      copies: z.record(z.string().regex(/^\d+$/), z.string().min(1).max(200)).optional()}).strict().parse(req.body)
    const items: unknown[] = new Array(ids.length)
    let next = 0
    // Google Drive cards need a network request each, so a few run side by side.
    await Promise.all(Array.from({length: Math.min(5, ids.length)}, async () => {
      while (next < ids.length) {
        const index = next++
        const mediaId = ids[index]
        // Listed separately: when the main file is out of reach, another copy can still be chosen.
        let copies: OriginalCopy[] = []
        try { copies = await withLocalAvailability(listOriginalCopies(db, mediaId)) } catch { /* The lookup below reports the reason. */ }
        try { items[index] = {mediaId, copies, info: await sourceInfo(mediaId, chosen[mediaId])} } catch (err) {
          items[index] = {mediaId, copies, error: (err as {code?: string}).code || 'operation_failed'}
        }
      }
    }))
    res.json({items})
  }))
  router.get('/jobs', handle((_req, res) => res.json(service.jobs())))
  router.get('/jobs/:id', handle((req, res) => res.json(service.job(id(req.params.id)))))
  router.post('/jobs', express.json(), handle(async (req, res) => {
    const input = OriginalBatchSchema.parse(req.body)
    if (input.items.some(item => item.target?.connectionId === 'google-drive' && item.target.key === 'root')) {
      // Pin the current account's root ID before queueing. A later account
      // switch cannot redirect an already authorized upload to another My Drive.
      const root = await getCloudDriveService().transport.getFileMeta('root')
      for (const item of input.items) if (item.target?.connectionId === 'google-drive' && item.target.key === 'root') item.target.key = root.id
    }
    res.status(202).json(service.create(input))
  }))
  router.post('/jobs/:id/retry', handle((req, res) => res.status(202).json(service.retry(id(req.params.id), z.enum(['fail', 'skip', 'keep-both']).optional().parse(req.body?.conflict)))))
  router.post('/jobs/:id/cancel', handle((req, res) => { service.cancel(id(req.params.id)); res.json({ok: true}) }))
  // Raw request streams go straight to disk; never buffer originals in express.json/raw.
  router.put('/jobs/:id/uploads/:itemId', handle(async (req, res) => res.status(202).json(await service.upload(id(req.params.id), id(req.params.itemId), req))))
  app.use('/api/original-operations', router)
  const timer = setInterval(() => { void service.tick().catch(() => {}) }, 1000)
  timer.unref()
  app.once('original-operations:dispose', () => { clearInterval(timer); service.dispose() })
}
