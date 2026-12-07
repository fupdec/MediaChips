import {assertLibraryOperationCurrent} from '../libraryMaintenance'
import {getCloudAccounts} from '../cloudAccounts/accounts'
import {eq} from 'drizzle-orm'
import type {ApiDb} from '../../types/db'
import {getActiveConnection, getSqliteProxy} from '../../db/connectionHolder'
import {sourceConnections} from '../../db/schema/mediaSources'
import {NasConnectionSchema} from '../../../shared/nas'
import {getCloudDriveService} from '../cloudDrive'
import {createNasCredentialStore} from '../nas/credentials'
import {connectNas} from '../nas/transport'
import {isPooledNasProtocol, nasPoolFingerprint, sharedNasConnectionPool} from '../nas/connectionPool'
import {sharedUnreachableConnections} from '../nas/unreachableConnections'
import {createNasSourceAdapter, createPooledNasSourceAdapter} from './nasAdapter'
import {createDriveSourceAdapter} from './driveAdapter'
import type {SourceWriteAdapter} from './adapter'

export const sourceError = (code: string, status = 409) => Object.assign(new Error(code), {code, status})

/** The public DB uses stable proxies. Pin the actual connection across every await. */
export function pinSourceDb(db: ApiDb) {
  assertLibraryOperationCurrent()
  const active = db.sqlite === getSqliteProxy() ? getActiveConnection() : null
  const pinned: ApiDb = active ? {...db, ...active} : {...db}
  const library = db.path
  return {db: pinned, assertCurrent() {
    assertLibraryOperationCurrent()
    if (db.path !== library || (active && getActiveConnection() !== active)) throw sourceError('library_changed')
  }}
}

export async function openSource(db: ApiDb, connectionId: string, signal: AbortSignal): Promise<SourceWriteAdapter> {
  const row = db.drizzle.select().from(sourceConnections).where(eq(sourceConnections.id, connectionId)).get()
  if (!row) throw sourceError('connection_not_found', 404)
  signal.throwIfAborted()
  if (row.provider !== 'nas' && row.credentialRef === row.id) return getCloudAccounts().adapter(db, connectionId)
  if (row.provider === 'gdrive') {
    const service = getCloudDriveService()
    if (!service.status().authenticated) throw sourceError('auth_required')
    return createDriveSourceAdapter(service.transport, service.status().capabilities.move)
  }
  const credentials = createNasCredentialStore().get(row.credentialRef)
  const config = NasConnectionSchema.parse(JSON.parse(row.config))
  const pool = sharedNasConnectionPool, fingerprint = nasPoolFingerprint(row.config, row.credentialRef)
  // Background work (probe, posters, hashes, copy checks) and copy playback open the source for every step and every
  // Range request; reuse idle SSH sessions and WebDAV clients shared with playback instead of a handshake each time.
  const pooled = isPooledNasProtocol(config.protocol)
  const idle = pooled ? pool.take(row.id, fingerprint) : undefined
  if (idle) return createPooledNasSourceAdapter(idle, pool.release)
  const transport = await connectRemembered(row.id, fingerprint, signal, () => pooled
    ? pool.open(row.id, fingerprint, life => connectNas(config, credentials, life), signal)
    : connectNas(config, credentials, signal))
  return pooled ? createPooledNasSourceAdapter(transport, pool.release) : createNasSourceAdapter(transport)
}

/** An offline NAS answers every connect only after a network timeout; fail at once while it is known to be down. */
async function connectRemembered<T>(id: string, fingerprint: string, signal: AbortSignal, connect: () => Promise<T>): Promise<T> {
  const unreachable = sharedUnreachableConnections
  unreachable.assertReachable(id, fingerprint)
  try {
    const transport = await connect()
    unreachable.noteSuccess(id)
    return transport
  } catch (err) {
    unreachable.noteFailure(id, fingerprint, err, signal)
    throw err
  }
}
