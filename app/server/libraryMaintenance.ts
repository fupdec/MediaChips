import type {RequestHandler} from 'express'
import {beginLibraryOperation, isLibraryRestoring} from '../../api/services/libraryMaintenance'
import {getLibraryBlock, isAllowedWhileLibraryBlocked} from '../../api/services/libraryCompatibility'

/**
 * Requests that take the library exclusively (restore, import of another library, compaction)
 * must not hold a shared lease: the exclusive operation waits for shared leases to drain, so it
 * would wait for itself until it times out.
 */
const EXCLUSIVE_REQUESTS = new Set(['/api/tasksbackups/restorebackup', '/api/task/streammergelibrary', '/api/task/compactdatabase'])


export const libraryMaintenanceMiddleware: RequestHandler = (req, res, next) => {
  const path = req.path.replace(/\/+$/, '').toLowerCase()
  if (!path.startsWith('/api/') || ['/api/ping', '/api/config', '/api/health'].includes(path)) return next()
  const block = getLibraryBlock()
  if (block && !isAllowedWhileLibraryBlocked(path)) {
    res.status(503).json({code: block.code, message: block.message})
    return
  }
  if (isLibraryRestoring()) {
    res.status(409).set('Retry-After', '1').json({code: 'library_restoring', message: 'Library restoration is in progress. Try again after it finishes.'})
    return
  }
  if (req.method === 'POST' && EXCLUSIVE_REQUESTS.has(path)) return next()
  const lease = beginLibraryOperation()
  res.once('finish', lease.release)
  res.once('close', lease.release)
  lease.run(next)
}
