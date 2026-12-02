import type {NextFunction, Request, RequestHandler, Response} from 'express'
import {
  HEAVY_TASK_BUSY_CODE,
  HEAVY_TASK_CLIENT_HEADER,
  type HeavyTaskBusyResponse,
  type HeavyTaskKind,
} from '../../shared/heavyTaskConflict'
import {acquireHeavyLease, releaseHeavyLease} from '../services/heavyTaskLeases'

const MAX_CLIENT_ID_LENGTH = 128

/** The calling tab's id from the request header, or null when it is missing or malformed. */
export function heavyTaskClientId(req: Request): string | null {
  const raw = req.get(HEAVY_TASK_CLIENT_HEADER)
  if (!raw) return null
  const value = raw.trim()
  return value && value.length <= MAX_CLIENT_ID_LENGTH ? value : null
}

export function sendHeavyTaskBusy(res: Response, kind: HeavyTaskKind, blockedBy: HeavyTaskKind) {
  const body: HeavyTaskBusyResponse = {
    code: HEAVY_TASK_BUSY_CODE,
    message: `Another heavy task is already running (${blockedBy}). Wait for it to finish and try again.`,
    kind,
    blockedBy,
  }
  res.status(409).json(body)
}

/** Ids from a request body list; used to let single-item runs through. */
function bodyListLength(value: unknown): number {
  return Array.isArray(value) ? value.length : 0
}

/** A run over exactly one media item or path is quick and does not take a slot (as in the UI). */
export function isSingleItemRequest(req: Request): boolean {
  const body = (req.body ?? {}) as {mediaIds?: unknown; paths?: unknown}
  return bodyListLength(body.mediaIds) === 1 || bodyListLength(body.paths) === 1
}

/**
 * Holds a heavy-task slot for as long as the request runs (streams included) and answers 409
 * when another client runs a conflicting task. `kind` may inspect the (validated) request and
 * return null to let it through without a slot. Put it after body validation.
 */
export function requireHeavyTaskSlot(kind: HeavyTaskKind | ((req: Request) => HeavyTaskKind | null)): RequestHandler {
  return (req: Request, res: Response, next: NextFunction) => {
    const resolved = typeof kind === 'function' ? kind(req) : kind
    if (!resolved) {
      next()
      return
    }
    const result = acquireHeavyLease({kind: resolved, clientId: heavyTaskClientId(req)})
    if (!result.ok) {
      sendHeavyTaskBusy(res, resolved, result.blockedBy)
      return
    }
    // 'close' fires both when a response finishes and when the client goes away mid-stream.
    res.once('close', () => releaseHeavyLease(result.token))
    next()
  }
}
