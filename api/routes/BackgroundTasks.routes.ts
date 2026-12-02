import express, {type Express} from 'express'
import type {ApiDb} from '../types/db'
import {listBackgroundTasks} from '../services/backgroundTasks'
import {
  acquireHeavyLease,
  listOtherClientsHeavyKinds,
  releaseHeavyLease,
  renewHeavyLease,
} from '../services/heavyTaskLeases'
import {heavyTaskClientId, sendHeavyTaskBusy} from '../middleware/heavyTaskSlot'
import {
  HEAVY_TASK_LEASE_TTL_MS,
  isHeavyTaskKind,
  type HeavyTaskLeaseResponse,
} from '../../shared/heavyTaskConflict'
import type {BackgroundTasksResponse} from '../../shared/backgroundTasks'

/**
 * Snapshot of server-owned background work; the UI polls it and mirrors running items into Tasks.
 * It also carries the heavy tasks other clients run, and hands out the leases a client holds
 * while it runs a heavy task made of many requests.
 */
export default function registerBackgroundTasks(app: Express, _db: ApiDb) {
  const router = express.Router()
  router.use((_req, res, next) => { res.setHeader('Cache-Control', 'no-store'); next() })

  router.get('/', (req, res) => {
    const body: BackgroundTasksResponse = {
      tasks: listBackgroundTasks(),
      heavy: listOtherClientsHeavyKinds(heavyTaskClientId(req)),
    }
    res.json(body)
  })

  router.post('/heavy-leases', (req, res) => {
    const kind = (req.body as {kind?: unknown} | undefined)?.kind
    if (!isHeavyTaskKind(kind)) {
      res.status(400).json({code: 'invalid_kind', message: 'Unknown heavy task kind.'})
      return
    }
    const result = acquireHeavyLease({kind, clientId: heavyTaskClientId(req), ttlMs: HEAVY_TASK_LEASE_TTL_MS})
    if (!result.ok) {
      sendHeavyTaskBusy(res, kind, result.blockedBy)
      return
    }
    const body: HeavyTaskLeaseResponse = {token: result.token, ttlMs: HEAVY_TASK_LEASE_TTL_MS}
    res.status(201).json(body)
  })

  router.post('/heavy-leases/:token/renew', (req, res) => {
    res.sendStatus(renewHeavyLease(String(req.params.token), heavyTaskClientId(req)) ? 204 : 404)
  })

  router.delete('/heavy-leases/:token', (req, res) => {
    releaseHeavyLease(String(req.params.token), heavyTaskClientId(req))
    res.sendStatus(204)
  })

  app.use('/api/background-tasks', router)
}
