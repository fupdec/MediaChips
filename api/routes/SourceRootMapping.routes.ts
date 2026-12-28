import express, {type Express, type Request, type Response} from 'express'
import {z} from 'zod'
import type {ApiDb} from '../types/db'
import type {StorageAliasKind} from '../../shared/sourceRootMapping'
import {DEFAULT_DRIVE_CONNECTION_ID} from '../../shared/mediaSources'
import {canUseProFeature} from '../services/proAccess'
import {listSourceProfiles} from '../services/sourceProfiles'
import {listLocalVolumes} from '../services/mediaSources/localVolumeIdentity'
import {
  confirmStorageRootLink, listStorageSources, previewStorageRootLink, setPreferredStorageAlias,
} from '../services/mediaSources/sourceRootMapping'
import {previewSourceRootReplace, replaceSourceRoot} from '../services/mediaSources/sourceRootReplace'
import {
  acceptSourceRootSuggestion, dismissSourceRootSuggestion, listSourceRootSuggestions, refreshSourceRootSuggestions,
} from '../services/mediaSources/sourceRootSuggest'

const AliasSchema = z.object({
  kind: z.enum(['local', 'nas', 'gdrive', 'onedrive', 'dropbox']),
  connectionId: z.string().min(1).nullable().optional(),
  rootKey: z.string().max(4096),
}).strict()

const MapSchema = z.object({
  left: AliasSchema,
  right: AliasSchema,
  name: z.string().trim().max(200).optional(),
  sample: z.boolean().optional(),
  direction: z.enum(['forward', 'auto']).optional(),
  loose: z.boolean().optional(),
  suggestionId: z.string().uuid().optional(),
}).strict()

const ReplaceSchema = z.object({left: AliasSchema, right: AliasSchema}).strict()

export default function registerSourceRootMapping(app: Express, db: ApiDb) {
  const router = express.Router()
  router.use((_req, res, next) => { res.setHeader('Cache-Control', 'no-store'); next() })
  const handle = (action: (req: Request, res: Response) => unknown) => async (req: Request, res: Response) => {
    try { await action(req, res) } catch (err) {
      if (res.headersSent || res.writableEnded) return
      const error = err as {status?: number; code?: string}
      res.status(err instanceof z.ZodError ? 400 : error.status || 500).json({code: error.code || 'source_mapping_failed'})
    }
  }
  const withAbort = (timeoutMs: number, action: (req: Request, res: Response, signal: AbortSignal) => unknown) =>
    handle(async (req, res) => {
      const controller = new AbortController()
      const abort = () => controller.abort()
      res.once('close', abort)
      try {
        await action(req, res, AbortSignal.any([controller.signal, AbortSignal.timeout(timeoutMs)]))
      } finally { res.removeListener('close', abort) }
    })
  const requireRemote = (input: {left: {kind: string}; right: {kind: string}}) => {
    if (input.left.kind === 'local' && input.right.kind === 'local') return
    if (!canUseProFeature('nas_sources') && !canUseProFeature('cloud_sources')) {
      throw Object.assign(new Error('pro_required'), {status: 402, code: 'pro_required'})
    }
  }
  router.get('/', handle((_req, res) => res.json({sources: listStorageSources(db)})))
  router.get('/matches', handle((_req, res) => res.json({suggestions: listSourceRootSuggestions(db)})))
  router.post('/matches/refresh', withAbort(120_000, async (_req, res, signal) => {
    res.json({suggestions: await refreshSourceRootSuggestions(db, signal)})
  }))
  router.post('/matches/:id/dismiss', handle((req, res) => {
    res.json({suggestions: dismissSourceRootSuggestion(db, z.string().uuid().parse(req.params.id))})
  }))
  router.get('/suggestions', handle(async (_req, res) => {
    const volumes = await listLocalVolumes()
    const connections = listSourceProfiles(db.sqlite).map(connection => ({
      kind: connection.provider, connectionId: connection.id, rootKey: '', label: connection.id,
    }))
    // Removed connections can still be referenced by library cards and used as a previous location.
    const known = new Set(connections.map(connection => connection.connectionId))
    const previousConnections: Array<{kind: StorageAliasKind; connectionId: string; label: string}> = []
    const addPrevious = (kind: StorageAliasKind, connectionId: string) => {
      if (known.has(connectionId)) return
      known.add(connectionId)
      let label = connectionId === DEFAULT_DRIVE_CONNECTION_ID ? 'Google Drive' : connectionId
      const row = db.sqlite.prepare('SELECT config FROM sourceConnections WHERE id = ?').get(connectionId) as {config: string} | undefined
      if (row) {
        try {
          const config = JSON.parse(row.config) as {name?: unknown}
          if (typeof config.name === 'string' && config.name.trim()) label = config.name.trim()
        } catch { /* Use the connection identifier when its saved configuration is unavailable. */ }
      }
      previousConnections.push({kind, connectionId, label})
    }
    const rows = db.sqlite.prepare(`SELECT DISTINCT
        CASE WHEN instr(rest, '/') > 0 THEN scheme || substr(rest, 1, instr(rest, '/') - 1)
          ELSE scheme || 'legacy' END AS prefix
      FROM (
        SELECT substr(path, 1, instr(path, '://') + 2) AS scheme,
          substr(path, instr(path, '://') + 3) AS rest
        FROM (SELECT path FROM media WHERE deletedAt IS NULL UNION SELECT path FROM verifiedMediaCopies)
        WHERE path LIKE 'nas://%' OR path LIKE 'gdrive://%' OR path LIKE 'onedrive://%' OR path LIKE 'dropbox://%'
      )`).all() as Array<{prefix: string}>
    for (const row of rows) {
      const match = /^(nas|gdrive|onedrive|dropbox):\/\/([^/]+)/i.exec(row.prefix || '')
      if (!match) continue
      const kind = match[1].toLowerCase() as StorageAliasKind
      if (kind === 'gdrive' && !/^[0-9a-f-]{36}$/i.test(match[2])) addPrevious('gdrive', DEFAULT_DRIVE_CONNECTION_ID)
      else addPrevious(kind, match[2])
    }
    res.json({
      volumes: volumes.map(volume => ({kind: 'local', rootKey: volume.mountPath, label: volume.label || volume.mountPath})),
      connections,
      previousConnections,
    })
  }))
  // Cloud sources and non-strict matching may have to list the whole new location.
  router.post('/preview', express.json(), withAbort(300_000, async (req, res, signal) => {
    const input = MapSchema.parse(req.body)
    requireRemote(input)
    res.json(await previewStorageRootLink(db, input, signal))
  }))
  router.post('/confirm', express.json(), withAbort(600_000, async (req, res, signal) => {
    const input = MapSchema.parse(req.body)
    requireRemote(input)
    const result = await confirmStorageRootLink(db, input, signal)
    if (input.suggestionId) acceptSourceRootSuggestion(db, input.suggestionId)
    res.json(result)
  }))
  // Only a few files are looked up, so these do not depend on the library size.
  router.post('/replace/preview', express.json(), withAbort(120_000, async (req, res, signal) => {
    const input = ReplaceSchema.parse(req.body)
    requireRemote(input)
    res.json(await previewSourceRootReplace(db, input, signal))
  }))
  router.post('/replace', express.json(), withAbort(120_000, async (req, res, signal) => {
    const input = ReplaceSchema.parse(req.body)
    requireRemote(input)
    res.json(await replaceSourceRoot(db, input, signal))
  }))
  router.post('/:id/preference', express.json(), handle((req, res) => {
    const aliasId = z.object({aliasId: z.string().uuid().nullable()}).strict().parse(req.body).aliasId
    res.json(setPreferredStorageAlias(db, z.string().uuid().parse(req.params.id), aliasId))
  }))
  app.use('/api/source-mapping', router)
}
