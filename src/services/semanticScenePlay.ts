/** Pick the first playlist item in the top N with a usable scene seek time. */
export function hasUsableSceneSeek(time: unknown): boolean {
  const value = Number(time)
  return Number.isFinite(value) && value > 0
}

export function hasSemanticSceneTarget(item: {
  segmentStart?: number | null
  semanticTileIndex?: number | null
} | null | undefined): boolean {
  if (!item) return false
  if (hasUsableSceneSeek(item.segmentStart)) return true
  const tile = Number(item.semanticTileIndex)
  return Number.isFinite(tile) && tile >= 0
}

export function pickFirstSeekableInTopN<T extends {
  segmentStart?: number | null
  semanticTileIndex?: number | null
}>(
  playlist: T[],
  topN = 5,
): {startIndex: number; item: T | null} {
  if (!playlist.length) return {startIndex: 0, item: null}
  const limit = Math.min(Math.max(1, Math.floor(topN)), playlist.length)
  for (let i = 0; i < limit; i += 1) {
    if (hasSemanticSceneTarget(playlist[i])) {
      return {startIndex: i, item: playlist[i]}
    }
  }
  return {startIndex: 0, item: playlist[0]}
}

export function countSeekableHits(
  hits: Array<{time?: number | null}>,
): number {
  return hits.filter((hit) => hasUsableSceneSeek(hit?.time)).length
}

export type SemanticHits = {
  /** Matches in rank order. */
  ids: number[]
  /** Second of the matching scene per media id. */
  times: Map<number, number>
  /** Storyboard tile of the matching scene per media id. */
  tiles: Map<number, number>
  /** Matches that can jump to their scene; the server's count when it sends one. */
  seekableCount: number
}

const positiveId = (value: unknown) => {
  const id = Number(value)
  return Number.isFinite(id) && id > 0 ? id : null
}

/** Reads a semantic search response defensively: bad ids, times and tile indexes are dropped. */
export function parseSemanticHits(data: {
  ids?: unknown
  hits?: unknown
  seekableCount?: number | null
} | null | undefined): SemanticHits {
  const ids = Array.isArray(data?.ids)
    ? data.ids.map(positiveId).filter((id): id is number => id != null)
    : []
  const times = new Map<number, number>()
  const tiles = new Map<number, number>()
  for (const hit of Array.isArray(data?.hits) ? data.hits as Array<{id?: unknown; time?: unknown; tileIndex?: unknown}> : []) {
    const id = positiveId(hit?.id)
    if (id == null) continue
    const time = Number(hit?.time)
    if (Number.isFinite(time) && time >= 0) times.set(id, time)
    const tile = Number(hit?.tileIndex)
    if (Number.isFinite(tile) && tile >= 0) tiles.set(id, tile)
  }
  const seekableCount = Number(data?.seekableCount ?? [...times.values()].filter(hasUsableSceneSeek).length)
  return {ids, times, tiles, seekableCount}
}

/**
 * The videos to play for semantic matches, in rank order, each carrying the scene to start at. Items without a
 * path or that are not videos (by `isVideo`) are left out.
 */
export function buildSemanticPlaylist<T extends {id: number | string; path?: string | null}>(
  hits: SemanticHits,
  itemsById: Map<number, T>,
  isVideo: (item: T) => boolean,
): Array<T & {segmentStart?: number; semanticTileIndex?: number}> {
  return hits.ids.flatMap((id) => {
    const item = itemsById.get(id)
    if (!item || !isVideo(item) || !item.path) return []
    const time = hits.times.get(id)
    const tile = hits.tiles.get(id)
    return [{
      ...item,
      ...(time != null ? {segmentStart: time} : {}),
      ...(tile != null ? {semanticTileIndex: tile} : {}),
    }]
  })
}
