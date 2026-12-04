/** Items removed by one action (a bulk delete runs in chunks) land in Trash within this gap. */
export const TRASH_BATCH_GAP_MS = 5_000

type TrashBatchItem = {id: number; deletedAt: string}

/**
 * Returns the ids deleted together with `targetId`: items whose deletion times form an unbroken
 * chain (no gap above `gapMs`) through the target. Lets the user undo one accidental bulk delete
 * without touching what was trashed on purpose earlier or later.
 */
export function findTrashBatchIds(
  items: readonly TrashBatchItem[],
  targetId: number,
  gapMs: number = TRASH_BATCH_GAP_MS,
): number[] {
  const timed = items
    .map((item) => ({id: item.id, at: Date.parse(item.deletedAt)}))
    .filter((item) => Number.isFinite(item.at))
    .sort((a, b) => a.at - b.at || a.id - b.id)
  const index = timed.findIndex((item) => item.id === targetId)
  if (index < 0) return []

  let start = index
  while (start > 0 && timed[start].at - timed[start - 1].at <= gapMs) start--
  let end = index
  while (end < timed.length - 1 && timed[end + 1].at - timed[end].at <= gapMs) end++
  return timed.slice(start, end + 1).map((item) => item.id)
}

/** Splits ids into request-sized chunks so huge restores and purges stay within body limits. */
export function chunkIds(ids: readonly number[], size = 500): number[][] {
  const chunks: number[][] = []
  for (let index = 0; index < ids.length; index += size) chunks.push(ids.slice(index, index + size))
  return chunks
}

/**
 * Loads every page of a Trash list. The server caps one page at 500 rows, so a large Trash
 * (an accidental bulk delete) used to show only its newest 500 items.
 */
export async function loadAllTrashPages<T>(
  fetchPage: (offset: number, limit: number) => Promise<{items: T[]; count: number}>,
  pageSize = 500,
): Promise<{items: T[]; count: number}> {
  const items: T[] = []
  let count = 0
  for (;;) {
    const page = await fetchPage(items.length, pageSize)
    count = Number(page.count) || 0
    items.push(...page.items)
    if (!page.items.length || items.length >= count) break
  }
  return {items, count}
}

export type TrashBatch = {
  /** Stable key: deletion time of the batch's oldest item. */
  key: string
  startedAt: string
  ids: number[]
}

/** Groups items into deletion batches (see `findTrashBatchIds`), newest batch first. */
export function groupTrashBatches(
  items: readonly TrashBatchItem[],
  gapMs: number = TRASH_BATCH_GAP_MS,
): TrashBatch[] {
  const timed = items
    .map((item) => ({id: item.id, deletedAt: item.deletedAt, at: Date.parse(item.deletedAt)}))
    .filter((item) => Number.isFinite(item.at))
    .sort((a, b) => a.at - b.at || a.id - b.id)
  const batches: TrashBatch[] = []
  let previousAt = Number.NEGATIVE_INFINITY
  for (const item of timed) {
    const current = batches[batches.length - 1]
    if (current && item.at - previousAt <= gapMs) current.ids.push(item.id)
    else batches.push({key: item.deletedAt, startedAt: item.deletedAt, ids: [item.id]})
    previousAt = item.at
  }
  return batches.reverse()
}

/** Keys from `anchor` to `target` inclusive, in list order (Shift+click range selection). */
export function rangeBetween<K>(ordered: readonly K[], anchor: K, target: K): K[] {
  const from = ordered.indexOf(anchor)
  const to = ordered.indexOf(target)
  if (from < 0 || to < 0) return to < 0 ? [] : [target]
  return ordered.slice(Math.min(from, to), Math.max(from, to) + 1)
}

/** Case-insensitive match on name and paths; every word of the query must be found. */
export function matchesTrashSearch(
  item: {name?: string | null; basename?: string | null; path?: string | null; originalPath?: string | null},
  query: string,
): boolean {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return true
  const haystack = [item.name, item.basename, item.originalPath, item.path, trashDisplayPath(item.originalPath), trashDisplayPath(item.path)]
    .filter(Boolean).join('\n').toLowerCase()
  return words.every((word) => haystack.includes(word))
}

export type TrashPathSource = 'local' | 'nas' | 'gdrive' | 'onedrive' | 'dropbox' | 'sftp' | 'ftp' | 'webdav' | 'web' | 'other'

export type TrashPathParts = {
  source: TrashPathSource
  /** Readable path without the connection id, query string or URL escapes. */
  path: string
}

const SOURCE_BY_SCHEME: Record<string, TrashPathSource> = {
  nas: 'nas', smb: 'nas', gdrive: 'gdrive', onedrive: 'onedrive', dropbox: 'dropbox',
  sftp: 'sftp', ftp: 'ftp', ftps: 'ftp', webdav: 'webdav', webdavs: 'webdav', http: 'web', https: 'web',
}

function decodeSegment(segment: string): string {
  try { return decodeURIComponent(segment) } catch { return segment }
}

/**
 * Splits a stored media path for display. Remote paths are stored as
 * `nas://<connection id>/pron/%23best/a%2C%20b.mp4?v=<hash>`: the row shows the source as an icon
 * and `/pron/#best/a, b.mp4`. Local paths are returned unchanged.
 */
export function trashPathParts(value: string | null | undefined): TrashPathParts {
  const raw = String(value || '')
  const match = /^([a-z][a-z0-9+.-]*):\/\/([^/?#]*)([^?#]*)/i.exec(raw)
  if (!match) return {source: 'local', path: raw}
  const source = SOURCE_BY_SCHEME[match[1].toLowerCase()] ?? 'other'
  const rest = match[3].split('/').map(decodeSegment).join('/')
  if (source === 'web') return {source, path: `${match[2]}${rest}`}
  return {source, path: rest || decodeSegment(match[2])}
}

/** Readable path as one string (used for search and tooltips). */
export function trashDisplayPath(value: string | null | undefined): string {
  return trashPathParts(value).path
}
