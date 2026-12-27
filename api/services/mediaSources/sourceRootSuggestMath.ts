export const SOURCE_SUGGEST_MIN_MATCHES = 8
export const SOURCE_SUGGEST_MIN_OVERLAP = 0.5

export type SizedPath = {relativePath: string; size: number}

export type RootOverlapScore = {
  matchCount: number
  localCount: number
  remoteCount: number
  overlap: number
  suggest: boolean
}

/** Pair files by relative path and exact size. Names alone never create a suggestion. */
export function scoreRootOverlap(local: SizedPath[], remote: SizedPath[]): RootOverlapScore {
  const remoteByPath = new Map(remote.map(file => [file.relativePath, file.size]))
  let matchCount = 0
  for (const file of local) {
    if (remoteByPath.get(file.relativePath) === file.size) matchCount++
  }
  const localCount = local.length
  const remoteCount = remote.length
  const denom = Math.min(localCount, remoteCount)
  const overlap = denom ? matchCount / denom : 0
  return {
    matchCount, localCount, remoteCount, overlap,
    suggest: matchCount >= SOURCE_SUGGEST_MIN_MATCHES && overlap >= SOURCE_SUGGEST_MIN_OVERLAP,
  }
}
