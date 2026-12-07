/** Pure visual-hash encode/compare/cluster helpers (no Jimp). */
import {hammingDistanceWords, VisualHammingIndex, type HashWords} from './visualHammingIndex'

export type VisualHashHex = string

export interface VisualFingerprint {
  /** aHash of the full 3×3 grid image. */
  hash: VisualHashHex
  /** aHash of the standalone thumbnail. */
  thumbnail?: VisualHashHex | null
  /** Per-tile aHashes in row-major order (9 entries for a standard grid). */
  tiles: VisualHashHex[]
}

export interface VisualSimilarityOptions {
  /** Max Hamming distance on the full-grid hash to treat as similar. */
  maxGridDistance?: number
  /** Max Hamming distance for a single tile to count as a match. */
  maxTileDistance?: number
  /** Minimum matching tiles (of 9) to treat as similar when grid hash diverges. */
  minTileMatches?: number
}

export interface VisualHashRow {
  id: number
  visualHash: string
  visualHashThumbnail?: string | null
  visualHashTiles?: string | null
}

export interface VisualDuplicateCluster {
  ids: number[]
  hash: string
  matches?: VisualMatchEvidence[]
  confidence?: 'confident' | 'possible'
}

export const DEFAULT_VISUAL_SIMILARITY: Required<VisualSimilarityOptions> = {
  maxGridDistance: 10,
  maxTileDistance: 8,
  minTileMatches: 6,
}

const HASH_BITS = 64
const HEX_LEN = HASH_BITS / 4

export function bitsToHex(bits: string): VisualHashHex {
  let hex = ''
  for (let i = 0; i < bits.length; i += 4) {
    hex += Number.parseInt(bits.slice(i, i + 4).padEnd(4, '0'), 2).toString(16)
  }
  return hex.padStart(HEX_LEN, '0').slice(0, HEX_LEN)
}

/** Average-hash bits from RGBA bitmap data (uses R channel). */
export function averageHashFromBitmap(
  data: Buffer | Uint8Array | number[],
  width: number,
  height: number,
): string {
  const values: number[] = []
  let sum = 0
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const v = data[(y * width + x) * 4]
      values.push(v)
      sum += v
    }
  }
  const avg = sum / Math.max(values.length, 1)
  return values.map((v) => (v >= avg ? '1' : '0')).join('')
}

export function hexToBits(hex: string): string {
  const normalized = String(hex || '').trim().toLowerCase()
  if (!/^[0-9a-f]+$/.test(normalized)) return ''
  return normalized
    .split('')
    .map((ch) => Number.parseInt(ch, 16).toString(2).padStart(4, '0'))
    .join('')
}

export function encodeVisualHashTiles(tiles: VisualHashHex[]): string {
  return tiles.join(':')
}

export function decodeVisualHashTiles(value: string | null | undefined): VisualHashHex[] {
  const raw = String(value || '').trim()
  if (!raw) return []
  return raw.split(':').map((part) => part.trim().toLowerCase()).filter(Boolean)
}

function popcountBigInt(value: bigint): number {
  let x = value
  let count = 0
  while (x > 0n) {
    x &= x - 1n
    count += 1
  }
  return count
}

/** Parse a ≤16-char hex aHash to bigint; invalid input → null. */
export function hexToHashBigInt(hex: string): bigint | null {
  const normalized = String(hex || '').trim().toLowerCase()
  if (!normalized || !/^[0-9a-f]+$/.test(normalized)) return null
  if (normalized.length > HEX_LEN) return null
  return BigInt(`0x${normalized.padStart(HEX_LEN, '0')}`)
}

export function hammingDistanceHex(a: string, b: string): number {
  const ia = hexToHashBigInt(a)
  const ib = hexToHashBigInt(b)
  if (ia == null || ib == null) {
    const bitsA = hexToBits(a)
    const bitsB = hexToBits(b)
    if (!bitsA || !bitsB) return HASH_BITS
    const n = Math.min(bitsA.length, bitsB.length)
    let d = 0
    for (let i = 0; i < n; i++) {
      if (bitsA[i] !== bitsB[i]) d += 1
    }
    return d + Math.abs(bitsA.length - bitsB.length)
  }
  return popcountBigInt(ia ^ ib)
}

export function countMatchingTiles(
  tilesA: VisualHashHex[],
  tilesB: VisualHashHex[],
  maxTileDistance: number,
): number {
  const n = Math.min(tilesA.length, tilesB.length)
  let matches = 0
  for (let i = 0; i < n; i++) {
    if (hammingDistanceHex(tilesA[i], tilesB[i]) <= maxTileDistance) {
      matches += 1
    }
  }
  return matches
}

export function areVisuallySimilar(
  a: Pick<VisualFingerprint, 'hash' | 'tiles'>,
  b: Pick<VisualFingerprint, 'hash' | 'tiles'>,
  options: VisualSimilarityOptions = {},
): boolean {
  const opts = {...DEFAULT_VISUAL_SIMILARITY, ...options}
  if (hammingDistanceHex(a.hash, b.hash) <= opts.maxGridDistance) return true
  if (!a.tiles.length || !b.tiles.length) return false
  return countMatchingTiles(a.tiles, b.tiles, opts.maxTileDistance) >= opts.minTileMatches
}

export interface VisualMatchEvidence {
  ids: [number, number]
  confidence: 'confident' | 'possible'
  reason: 'grid' | 'tiles' | 'thumbnails' | 'thumbnailFrame'
  matchingTiles?: number
  /** Media whose thumbnail matched, and the 1-based frame of the other media. */
  thumbnailId?: number
  frameIndex?: number
}

export function compareVisualFingerprints(
  a: VisualFingerprint,
  b: VisualFingerprint,
  options: VisualSimilarityOptions = {},
): Omit<VisualMatchEvidence, 'ids' | 'thumbnailId'> & {thumbnailSide?: 'a' | 'b'} | null {
  const opts = {...DEFAULT_VISUAL_SIMILARITY, ...options}
  const valid = (hash: string | null | undefined): hash is string =>
    typeof hash === 'string' && /^[0-9a-f]{16}$/i.test(hash)
  const close = (x: string | null | undefined, y: string | null | undefined, distance: number) =>
    valid(x) && valid(y) && hammingDistanceHex(x, y) <= distance
  if (close(a.hash, b.hash, opts.maxGridDistance)) {
    return {confidence: 'confident', reason: 'grid'}
  }
  const matchingTiles = a.tiles.reduce((count, tile, index) => count + (close(tile, b.tiles[index], opts.maxTileDistance) ? 1 : 0), 0)
  if (matchingTiles >= opts.minTileMatches) {
    return {confidence: 'confident', reason: 'tiles', matchingTiles}
  }
  if (close(a.thumbnail, b.thumbnail, opts.maxTileDistance)) {
    return {confidence: 'possible', reason: 'thumbnails'}
  }
  for (const [thumbnail, tiles, thumbnailSide] of [
    [a.thumbnail, b.tiles, 'a'], [b.thumbnail, a.tiles, 'b'],
  ] as const) {
    const frameIndex = tiles.findIndex(tile => close(thumbnail, tile, opts.maxTileDistance))
    if (frameIndex >= 0) return {confidence: 'possible', reason: 'thumbnailFrame', thumbnailSide, frameIndex: frameIndex + 1}
  }
  return null
}

/** Strong groups stay separate from weak pairs: a shared cover cannot bridge groups. */
export function clusterVisualMatches(
  rows: VisualHashRow[],
  options: VisualSimilarityOptions = {},
): VisualDuplicateCluster[] {
  const strong = clusterVisualNearDuplicates(rows, options)
  const membership = new Map<number, VisualDuplicateCluster>()
  for (const group of strong) {
    group.confidence = 'confident'
    group.matches = []
    for (const id of group.ids) membership.set(id, group)
  }
  const possible: VisualDuplicateCluster[] = []
  // Separate BK trees keep thumbnail/frame lookup independent of grid distance.
  // Weak edges never enter union-find, so a shared cover cannot bridge groups.
  const samples: ClusterItem[] = []
  const sampleIndex = new Map<string, number>()
  const allOwners = new Map<number, Set<number>>()
  const thumbnailOwners = new Map<number, Set<number>>()
  let allRoot: BKNode | null = null
  let thumbnailRoot: BKNode | null = null
  const fingerprints = rows.map(fingerprintFromRow)
  const radius = {...DEFAULT_VISUAL_SIMILARITY, ...options}.maxTileDistance
  const indexedRadius = typeof radius === 'number' && Number.isFinite(radius) && radius >= 0 && radius < 16
    ? Math.floor(radius) : null
  const allBands = indexedRadius == null ? null : new VisualHammingIndex(indexedRadius)
  const thumbnailBands = indexedRadius == null ? null : new VisualHammingIndex(indexedRadius)
  const allPaths = new Map<number, number[]>()
  const thumbnailPaths = new Map<number, number[]>()
  const valid = (hash: string | null | undefined): hash is string =>
    typeof hash === 'string' && /^[0-9a-f]{16}$/i.test(hash)
  for (let i = 0; i < rows.length; i++) {
    const fp = fingerprints[i]
    const candidates = new Set<number>()
    const pending: Array<{index: number, thumbnail: boolean}> = []
    const hashes = new Map<string, boolean>()
    for (const hash of fp.tiles) if (valid(hash)) hashes.set(hash.toLowerCase(), false)
    if (valid(fp.thumbnail)) hashes.set(fp.thumbnail.toLowerCase(), true)
    for (const [hash, thumbnail] of hashes) {
      let index = sampleIndex.get(hash)
      if (index == null) {
        index = samples.length
        samples.push(createClusterItem(index, {hash, tiles: []}))
        sampleIndex.set(hash, index)
      }
      const bands = thumbnail ? allBands : thumbnailBands
      const paths = thumbnail ? allPaths : thumbnailPaths
      const hits: number[] = bands ? bands.search(samples[index].words!) : []
      if (bands) hits.sort((a, b) => compareTreePaths(paths.get(a)!, paths.get(b)!))
      else bkQuery(thumbnail ? allRoot : thumbnailRoot, index, radius, samples, hits)
      const owners = thumbnail ? allOwners : thumbnailOwners
      for (const hit of hits) for (const owner of owners.get(hit) ?? []) candidates.add(owner)
      pending.push({index, thumbnail})
    }
    const group = membership.get(rows[i].id)
    for (const j of candidates) {
      const result = compareVisualFingerprints(fp, fingerprints[j], options)
      if (!result || result.confidence === 'confident') continue
      const {thumbnailSide, ...match} = result
      const evidence: VisualMatchEvidence = {
        ...match, ids: [rows[i].id, rows[j].id],
        ...(thumbnailSide ? {thumbnailId: thumbnailSide === 'a' ? rows[i].id : rows[j].id} : {}),
      }
      if (!group || membership.get(rows[j].id) !== group) {
        possible.push({ids: evidence.ids, hash: `possible-${rows[i].id}-${rows[j].id}`, confidence: 'possible', matches: [evidence]})
      }
    }
    for (const entry of pending) {
      if (!allOwners.has(entry.index)) {
        allRoot = bkInsert(allRoot, entry.index, samples, allBands ? allPaths : undefined)
        allBands?.add(entry.index, samples[entry.index].words!)
        allOwners.set(entry.index, new Set())
      }
      allOwners.get(entry.index)!.add(i)
      if (entry.thumbnail) {
        if (!thumbnailOwners.has(entry.index)) {
          thumbnailRoot = bkInsert(thumbnailRoot, entry.index, samples, thumbnailBands ? thumbnailPaths : undefined)
          thumbnailBands?.add(entry.index, samples[entry.index].words!)
          thumbnailOwners.set(entry.index, new Set())
        }
        thumbnailOwners.get(entry.index)!.add(i)
      }
    }
  }
  const byId = new Map(rows.map((row, index) => [row.id, fingerprints[index]]))
  for (const group of strong) {
    for (let i = 0; i < group.ids.length; i++) for (let j = 0; j < i; j++) {
      const a = group.ids[i], b = group.ids[j]
      const match = compareVisualFingerprints(byId.get(a)!, byId.get(b)!, options)
      if (match?.confidence === 'confident') group.matches!.push({
        ids: [a, b], confidence: match.confidence, reason: match.reason, matchingTiles: match.matchingTiles,
      })
    }
  }
  return [...strong, ...possible]
}


/** Lexicographic insertion paths reproduce BK query DFS order without walking unrelated nodes. */
function compareTreePaths(a: number[], b: number[]): number {
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    if (a[i] !== b[i]) return a[i] - b[i]
  }
  return a.length - b.length
}

function createStrongCandidateIndex(items: ClusterItem[], opts: Required<VisualSimilarityOptions>) {
  const grids = new VisualHammingIndex(Math.floor(opts.maxGridDistance))
  const tiles: VisualHammingIndex[] = []
  const tileWords = items.map(item => item.fp.tiles.map(tile => createClusterItem(0, {hash: tile, tiles: []}).words!))
  return (i: number): Set<number> => {
    const candidates = new Set(grids.search(items[i].words!))
    const matchingTiles = new Map<number, number>()
    for (let position = 0; position < tileWords[i].length; position++) {
      const index = tiles[position] ??= new VisualHammingIndex(Math.floor(opts.maxTileDistance))
      for (const j of index.search(tileWords[i][position])) {
        const count = (matchingTiles.get(j) ?? 0) + 1
        matchingTiles.set(j, count)
        if (count >= opts.minTileMatches) candidates.add(j)
      }
      index.add(i, tileWords[i][position])
    }
    grids.add(i, items[i].words!)
    return candidates
  }
}

function fingerprintFromRow(row: VisualHashRow): VisualFingerprint {
  return {
    hash: String(row.visualHash || '').trim().toLowerCase(),
    tiles: decodeVisualHashTiles(row.visualHashTiles),
    thumbnail: row.visualHashThumbnail,
  }
}

export type RankVisualSimilarOptions = VisualSimilarityOptions & {
  /** Max neighbors to return (seed is always prepended and not counted). */
  limit?: number
}

/**
 * Rank rows visually similar to seed by grid Hamming distance.
 * Returns [seedId, ...neighborIds] (seed first). Empty when seed has no hash.
 */
export function rankVisualSimilarIds(
  seed: VisualHashRow,
  rows: VisualHashRow[],
  options: RankVisualSimilarOptions = {},
): number[] {
  const {limit = 50, ...similarity} = options
  const seedId = Number(seed.id)
  if (!Number.isFinite(seedId) || seedId <= 0) return []

  const seedFp = fingerprintFromRow(seed)
  if (!seedFp.hash) return []

  const scored: Array<{id: number, distance: number}> = []
  for (const row of rows) {
    const id = Number(row.id)
    if (!Number.isFinite(id) || id <= 0 || id === seedId) continue
    const fp = fingerprintFromRow(row)
    if (!fp.hash) continue
    if (!areVisuallySimilar(seedFp, fp, similarity)) continue
    scored.push({id, distance: hammingDistanceHex(seedFp.hash, fp.hash)})
  }

  scored.sort((a, b) => a.distance - b.distance || a.id - b.id)
  const neighborLimit = Math.max(0, Number(limit) || 0)
  return [seedId, ...scored.slice(0, neighborLimit).map((entry) => entry.id)]
}

/** BK search radius used for near-dup candidates (grid + near-grid tile path). */
export function visualSimilarBkRadius(options: VisualSimilarityOptions = {}): number {
  const opts = {...DEFAULT_VISUAL_SIMILARITY, ...options}
  return Math.max(opts.maxGridDistance, Math.min(20, opts.maxGridDistance + 8))
}

/**
 * Collect media ids whose grid aHash is within the BK near-dup radius of seed.
 * Operates on lean rows (hash only) so callers can avoid loading tiles for the
 * full media type, then hydrate tiles only for these candidates.
 */
export function collectVisualNearNeighborIds(
  seed: Pick<VisualHashRow, 'id' | 'visualHash'>,
  leanRows: Array<Pick<VisualHashRow, 'id' | 'visualHash'>>,
  options: VisualSimilarityOptions = {},
): number[] {
  const seedId = Number(seed.id)
  const seedHash = String(seed.visualHash || '').trim().toLowerCase()
  if (!Number.isFinite(seedId) || seedId <= 0 || !seedHash) return []

  const items: ClusterItem[] = []
  let seedIndex = -1

  const pushItem = (id: number, hash: string) => {
    const fp = {hash, tiles: [] as VisualHashHex[]}
    const index = items.length
    items.push(createClusterItem(id, fp))
    if (id === seedId) seedIndex = index
  }

  pushItem(seedId, seedHash)
  for (const row of leanRows) {
    const id = Number(row.id)
    if (!Number.isFinite(id) || id <= 0 || id === seedId) continue
    const hash = String(row.visualHash || '').trim().toLowerCase()
    if (!hash) continue
    pushItem(id, hash)
  }

  if (items.length <= 1) return []

  const radius = visualSimilarBkRadius(options)
  let bkRoot: BKNode | null = null
  for (let i = 0; i < items.length; i += 1) {
    if (i === seedIndex) continue
    bkRoot = bkInsert(bkRoot, i, items)
  }

  const hitIndexes: number[] = []
  bkQuery(bkRoot, seedIndex, radius, items, hitIndexes)
  return hitIndexes.map((index) => items[index].id)
}

type ClusterItem = {
  id: number
  fp: VisualFingerprint
  hashInt: bigint | null
  words: HashWords | null
}

function createClusterItem(id: number, fp: VisualFingerprint): ClusterItem {
  const hashInt = hexToHashBigInt(fp.hash)
  return {id, fp, hashInt, words: hashInt == null ? null : [Number(hashInt & 0xffffffffn), Number(hashInt >> 32n)]}
}

type BKNode = {
  index: number
  children: Map<number, BKNode>
}

function gridDistance(items: ClusterItem[], i: number, j: number): number {
  const a = items[i].hashInt
  const b = items[j].hashInt
  if (a == null || b == null) {
    return hammingDistanceHex(items[i].fp.hash, items[j].fp.hash)
  }
  return hammingDistanceWords(items[i].words!, items[j].words!)
}

function bkInsert(
  root: BKNode | null,
  index: number,
  items: ClusterItem[],
  paths?: Map<number, number[]>,
): BKNode {
  if (!root) {
    paths?.set(index, [])
    return {index, children: new Map()}
  }
  let node = root
  while (true) {
    const distance = gridDistance(items, node.index, index)
    const child = node.children.get(distance)
    if (!child) {
      if (paths) paths.set(index, [...paths.get(node.index)!, node.children.size])
      node.children.set(distance, {index, children: new Map()})
      return root
    }
    node = child
  }
}

function bkQuery(
  root: BKNode | null,
  target: number,
  maxDistance: number,
  items: ClusterItem[],
  out: number[],
): void {
  if (!root) return
  const distance = gridDistance(items, root.index, target)
  if (distance <= maxDistance) out.push(root.index)

  for (const [edge, child] of root.children) {
    if (edge >= distance - maxDistance && edge <= distance + maxDistance) {
      bkQuery(child, target, maxDistance, items, out)
    }
  }
}

/**
 * Tile-band candidates: 16×4-bit nibbles per tile.
 * For tile Hamming ≤ maxTileDistance (default 8), at least one nibble matches
 * when there are 16 bands (pigeonhole), so recall stays high without n².
 */
function collectTileBandCandidates(
  items: ClusterItem[],
  index: number,
  buckets: Map<string, number[]>,
): number[] {
  const tiles = items[index].fp.tiles
  if (!tiles.length) return []

  const seen = new Set<number>()
  const out: number[] = []
  for (let tileIndex = 0; tileIndex < tiles.length; tileIndex++) {
    const tile = tiles[tileIndex]
    if (tile.length < HEX_LEN) continue
    for (let band = 0; band < HEX_LEN; band++) {
      const key = `${tileIndex}:${band}:${tile[band]}`
      const bucket = buckets.get(key)
      if (!bucket) continue
      for (const other of bucket) {
        if (other >= index || seen.has(other)) continue
        seen.add(other)
        out.push(other)
      }
    }
  }
  return out
}

function indexTileBands(items: ClusterItem[]): Map<string, number[]> {
  const buckets = new Map<string, number[]>()
  for (let index = 0; index < items.length; index++) {
    const tiles = items[index].fp.tiles
    for (let tileIndex = 0; tileIndex < tiles.length; tileIndex++) {
      const tile = tiles[tileIndex]
      if (tile.length < HEX_LEN) continue
      for (let band = 0; band < HEX_LEN; band++) {
        const key = `${tileIndex}:${band}:${tile[band]}`
        const list = buckets.get(key)
        if (list) list.push(index)
        else buckets.set(key, [index])
      }
    }
  }
  return buckets
}

/**
 * Union-find clustering of media rows that look similar by grid aHash / tiles.
 * Uses exact band indexes for normal hashes, with the historical BK/nibble path
 * retained for irregular data and wider thresholds.
 * Returns only clusters with 2+ members.
 */
export function clusterVisualNearDuplicates(
  rows: VisualHashRow[],
  options: VisualSimilarityOptions = {},
): VisualDuplicateCluster[] {
  const opts = {...DEFAULT_VISUAL_SIMILARITY, ...options}
  const items: ClusterItem[] = rows
    .map((row) => {
      const fp = fingerprintFromRow(row)
      return createClusterItem(Number(row.id), fp)
    })
    .filter((row) => Boolean(row.fp.hash) && row.id > 0)

  // Below 16 changed bits, a matching tile necessarily shared a nibble in the old
  // candidate path too. Keep that path for unusual thresholds or malformed data
  // rather than changing its historical results while accelerating normal hashes.
  const canIndex = [opts.maxGridDistance, opts.maxTileDistance, opts.minTileMatches]
    .every(value => typeof value === 'number' && Number.isFinite(value))
    && opts.maxGridDistance >= 0 && opts.maxGridDistance < 16
    && opts.maxTileDistance >= 0 && opts.maxTileDistance < 16 && opts.minTileMatches > 0
    && new Set(items.map(item => item.id)).size === items.length
    && items.every(item => Number.isFinite(item.id) && /^[0-9a-f]{16}$/.test(item.fp.hash)
      && item.fp.tiles.every(tile => /^[0-9a-f]{16}$/.test(tile)))
  const indexedCandidates = canIndex ? createStrongCandidateIndex(items, opts) : null

  const parent = new Map<number, number>()
  const find = (id: number): number => {
    let root = id
    while (parent.get(root) !== root) {
      root = parent.get(root) ?? root
    }
    let cur = id
    while (cur !== root) {
      const next = parent.get(cur) ?? cur
      parent.set(cur, root)
      cur = next
    }
    return root
  }
  const union = (a: number, b: number) => {
    const ra = find(a)
    const rb = find(b)
    if (ra !== rb) parent.set(ra, rb)
  }

  for (const item of items) parent.set(item.id, item.id)

  // Slightly wider than grid threshold so moderately drifted hashes still become
  // candidates for the tile-overlap path inside areVisuallySimilar.
  const bkRadius = Math.max(opts.maxGridDistance, Math.min(20, opts.maxGridDistance + 8))
  let bkRoot: BKNode | null = null
  const tileBuckets = indexedCandidates ? null : indexTileBands(items)

  for (let i = 0; i < items.length; i++) {
    if (indexedCandidates) {
      for (const j of indexedCandidates(i)) union(items[i].id, items[j].id)
    } else {
      const candidates = new Set<number>()
      const bkHits: number[] = []
      bkQuery(bkRoot, i, bkRadius, items, bkHits)
      for (const j of bkHits) candidates.add(j)
      for (const j of collectTileBandCandidates(items, i, tileBuckets!)) candidates.add(j)
      for (const j of candidates) {
        if (areVisuallySimilar(items[i].fp, items[j].fp, opts)) union(items[i].id, items[j].id)
      }
      bkRoot = bkInsert(bkRoot, i, items)
    }
  }

  const groups = new Map<number, number[]>()
  for (const item of items) {
    const root = find(item.id)
    const list = groups.get(root) || []
    list.push(item.id)
    groups.set(root, list)
  }

  const byId = new Map(items.map((item) => [item.id, item]))
  const clusters: VisualDuplicateCluster[] = []
  for (const ids of groups.values()) {
    if (ids.length < 2) continue
    ids.sort((a, b) => a - b)
    const lead = byId.get(ids[0])
    clusters.push({ids, hash: lead?.fp.hash || ''})
  }

  clusters.sort((a, b) => a.ids[0] - b.ids[0])
  return clusters
}

/** Flat list of media IDs that belong to any near-duplicate cluster. */
export function flattenVisualDuplicateIds(clusters: VisualDuplicateCluster[]): number[] {
  const ids = new Set<number>()
  for (const cluster of clusters) {
    for (const id of cluster.ids) ids.add(id)
  }
  return [...ids].sort((a, b) => a - b)
}
