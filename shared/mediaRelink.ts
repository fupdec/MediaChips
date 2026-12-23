export type RelinkStatus = 'same' | 'unknown' | 'different' | 'missing' | 'conflict'

export interface MediaRelinkInput {
  id: number
  oldPath: string
  newPath: string
  confirmedOriginal?: boolean
}

export interface MediaRelinkCandidate extends MediaRelinkInput {
  status: RelinkStatus
}

/** Replace a directory prefix, never a substring or a sibling's prefix. */
export function remapMediaRoot(filePath: string, oldRoot: string, newRoot: string): string | null {
  const normalize = (value: string) => value.replace(/\\/g, '/').replace(/\/+$/, '')
  const source = normalize(filePath)
  const root = normalize(oldRoot)
  const destination = normalize(newRoot)
  const windowsPath = /^[a-z]:\//i.test(root) || root.startsWith('//')
  const comparableSource = windowsPath ? source.toLowerCase() : source
  const comparableRoot = windowsPath ? root.toLowerCase() : root
  if (!oldRoot.trim() || !newRoot.trim() || !comparableSource.startsWith(comparableRoot + '/')) return null
  const remapped = destination + source.slice(root.length)
  return newRoot.includes('\\') ? remapped.replace(/\//g, '\\') : remapped
}

export type MediaRelinkEvent =
  | {type: 'progress'; processed: number; total: number; path: string}
  | {type: 'done'; updated: number}
  | {type: 'error'; message: string}

export function selectableRelinkIds(candidates: MediaRelinkCandidate[], confirmed: Record<number, boolean>): number[] {
  return candidates.filter((item) => item.status === 'same' || (item.status === 'unknown' && confirmed[item.id])).map((item) => item.id)
}

/** Keep unresolved choices at the top without moving rows when a checkbox changes. */
export function prioritizeUnresolvedMatches<T extends {ambiguous?: boolean; newPath?: string}>(matches: T[]): T[] {
  return [...matches].sort((a, b) => Number(Boolean(b.ambiguous && !b.newPath)) - Number(Boolean(a.ambiguous && !a.newPath)))
}
