import {eq} from 'drizzle-orm'
import type {ApiDb} from '../../types/db'
import {sourceConnections} from '../../db/schema/mediaSources'
import {parseCloudMediaPath} from '../../../shared/cloudAccounts'
import {parseDriveMediaPath} from '../../../shared/cloudDrive'
import {parseNasMediaPath} from '../../../shared/remoteMedia'
import {DEFAULT_DRIVE_CONNECTION_ID} from '../../../shared/mediaSources'
import type {PlaybackSourceInfo} from '../../../shared/webVideo'

/** The user-facing name of one connection; null when it has none (the UI then names the provider). */
export function connectionDisplayName(db: ApiDb, connectionId: string): string | null {
  const row = db.drizzle.select({config: sourceConnections.config}).from(sourceConnections)
    .where(eq(sourceConnections.id, connectionId)).get()
  if (!row) return null
  try {
    const name = (JSON.parse(row.config) as {name?: unknown})?.name
    return typeof name === 'string' && name.trim() ? name.trim() : null
  } catch { return null }
}

/** Names the exact connection a played path is read from, not every location the card has. */
export function playbackSourceInfo(db: ApiDb, path: string, offline = false): PlaybackSourceInfo {
  const cloud = parseCloudMediaPath(path)
  const nas = parseNasMediaPath(path)
  const drive = parseDriveMediaPath(path)
  const provider = cloud?.provider || (nas ? 'nas' : drive ? 'gdrive' : 'local')
  const connectionId = cloud?.connectionId || nas?.connectionId || (drive ? DEFAULT_DRIVE_CONNECTION_ID : null)
  return {provider, name: connectionId ? connectionDisplayName(db, connectionId) : null, offline}
}
