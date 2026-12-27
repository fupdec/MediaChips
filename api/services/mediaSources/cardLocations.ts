import type {ApiDb} from '../../types/db'
import {isRemoteMediaPath} from '../../../shared/remoteMedia'
import {fileExists} from '../contentHash'
import {canonicalPath, openCopySource, type OpenCopySource} from './copies'

export type CardLocation = {mediaId: number; path: string}

/** Primary path plus every retained copy of an active card. */
export function cardLocationPaths(db: ApiDb, mediaId: number): string[] {
  const card = db.sqlite.prepare('SELECT path FROM media WHERE id = ? AND deletedAt IS NULL').get(mediaId) as {path: string} | undefined
  if (!card) return []
  const copies = db.sqlite.prepare('SELECT path FROM verifiedMediaCopies WHERE mediaId = ?').all(mediaId) as {path: string}[]
  const seen = new Set<string>()
  const paths: string[] = []
  for (const value of [card.path, ...copies.map(row => row.path)]) {
    const key = canonicalPath(value)
    if (!key || seen.has(key)) continue
    seen.add(key)
    paths.push(value)
  }
  return paths
}

export function pathOwnerId(db: ApiDb, filePath: string): number | null {
  const row = db.sqlite.prepare(`
    SELECT id FROM media WHERE path = ? AND deletedAt IS NULL
    UNION ALL SELECT id FROM media WHERE trashOriginalPath = ?
    UNION ALL SELECT mediaId FROM verifiedMediaCopies WHERE path = ?
    LIMIT 1
  `).get(filePath, filePath, filePath) as {id?: number; mediaId?: number} | undefined
  const id = Number(row?.id ?? row?.mediaId)
  return Number.isFinite(id) && id > 0 ? id : null
}

/** Local missing-file scans treat remote URIs as present, matching the previous path-only check. */
export async function localLocationExists(filePath: string, pathExists: (value: string) => Promise<boolean> = fileExists): Promise<boolean> {
  if (!filePath) return false
  if (isRemoteMediaPath(filePath)) return true
  return pathExists(filePath)
}

export async function cardHasLiveLocalLocation(
  db: ApiDb, mediaId: number, pathExists: (value: string) => Promise<boolean> = fileExists,
): Promise<boolean> {
  for (const filePath of cardLocationPaths(db, mediaId)) {
    if (await localLocationExists(filePath, pathExists)) return true
  }
  return false
}

export async function locationIsReadable(
  db: ApiDb, filePath: string, signal: AbortSignal, open: OpenCopySource = openCopySource,
): Promise<boolean> {
  try {
    const opened = await open(db, filePath, signal)
    try {
      const file = await opened.adapter.stat(opened.key, signal)
      return !file.isDirectory && Boolean(file.version)
    } finally { opened.adapter.close() }
  } catch {
    return false
  }
}

export async function cardHasReadableLocation(
  db: ApiDb, mediaId: number, signal: AbortSignal, open: OpenCopySource = openCopySource,
): Promise<boolean> {
  for (const filePath of cardLocationPaths(db, mediaId)) {
    if (await locationIsReadable(db, filePath, signal, open)) return true
  }
  return false
}

export function storedFingerprints(db: ApiDb, mediaId: number): {oshash: string[]; sha256: string[]} {
  const card = db.sqlite.prepare('SELECT oshash, contentHash FROM media WHERE id = ?').get(mediaId) as
    {oshash: string | null; contentHash: string | null} | undefined
  const copies = db.sqlite.prepare('SELECT oshash, sha256 FROM verifiedMediaCopies WHERE mediaId = ?').all(mediaId) as
    {oshash: string | null; sha256: string | null}[]
  const oshash = new Set<string>()
  const sha256 = new Set<string>()
  const add = (value: string | null | undefined, into: Set<string>) => {
    const text = String(value || '').trim().toLowerCase()
    if (text) into.add(text)
  }
  add(card?.oshash, oshash)
  add(card?.contentHash && /^[a-f0-9]{64}$/i.test(card.contentHash) ? card.contentHash : null, sha256)
  for (const copy of copies) {
    add(copy.oshash, oshash)
    add(copy.sha256, sha256)
  }
  return {oshash: [...oshash], sha256: [...sha256]}
}

export function fingerprintMatchesStored(
  stored: {oshash: string[]; sha256: string[]},
  found: {oshash?: string | null; sha256?: string | null},
  method: 'oshash' | 'sha256',
): boolean | null {
  if (method === 'sha256' || (found.sha256 && stored.sha256.length)) {
    if (!found.sha256 || !stored.sha256.length) return stored.sha256.length ? false : null
    return stored.sha256.includes(found.sha256.toLowerCase())
  }
  if (!found.oshash || !stored.oshash.length) return stored.oshash.length ? false : null
  return stored.oshash.includes(found.oshash.toLowerCase())
}
