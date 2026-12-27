import type {ApiDb} from '../../types/db'
import {storageSourceAliases, storageSources} from '../../db/schema/storageSources'
import {nasMediaPath, parseNasMediaPath} from '../../../shared/remoteMedia'
import {copyMatchesAlias} from './sourceRootPaths'
import type {StorageSourceAlias} from '../../../shared/sourceRootMapping'

function tableExists(db: ApiDb, table: string) {
  try {
    return !!db.sqlite.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?").get(table)
  } catch {
    return false
  }
}

export function preferredAliasForCopy(db: ApiDb, filePath: string): StorageSourceAlias | null {
  if (!tableExists(db, 'storageSources') || !tableExists(db, 'storageSourceAliases')) return null
  const sources = db.drizzle.select().from(storageSources).all()
  const aliases = db.drizzle.select().from(storageSourceAliases).all()
  for (const source of sources) {
    if (!source.preferredAliasId) continue
    const preferred = aliases.find(alias => alias.id === source.preferredAliasId)
    if (!preferred) continue
    const alias: StorageSourceAlias = {
      id: preferred.id, sourceId: preferred.sourceId, kind: preferred.kind,
      connectionId: preferred.connectionId || null, rootKey: preferred.rootKey,
    }
    const nas = parseNasMediaPath(filePath)
    const canonical = nas ? nasMediaPath(nas.connectionId, nas.relativePath) : filePath
    if (copyMatchesAlias(canonical, alias)) return alias
  }
  return null
}
