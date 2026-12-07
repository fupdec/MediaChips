//! Pure visual-hash similarity math — a faithful port of the subset of
//! `api/services/visualHashSimilarity.ts` that `findVisualSimilarIds` depends on:
//! grid Hamming distance, tile matching, `areVisuallySimilar`, and the near-dup
//! candidate radius.
//!
//! No I/O, no model inference, no filesystem: everything here operates only on
//! the `visualHash` / `visualHashTiles` strings already stored in the `media`
//! table. `similarByVisual` therefore ports as pure DB + arithmetic.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::services::visual_hamming_index::{hash_words_from_u64, HashWords, VisualHammingIndex};

const HASH_BITS: u32 = 64;
const HEX_LEN: usize = (HASH_BITS / 4) as usize; // 16

/// `DEFAULT_VISUAL_SIMILARITY`. The `similarByVisual` controller passes only a
/// `limit`, never similarity overrides, so these defaults are fixed.
pub const MAX_GRID_DISTANCE: u32 = 10;
pub const MAX_TILE_DISTANCE: u32 = 8;
pub const MIN_TILE_MATCHES: usize = 6;

/// `hexToHashBigInt`: trim + lowercase; require non-empty, all hex, and
/// `length <= HEX_LEN`. Node pads to HEX_LEN then `BigInt('0x'+..)`; padding is a
/// no-op for the numeric value, so a direct `u64` parse of the ≤16-char hex is
/// identical. Returns `None` for invalid / over-long input (the BigInt-null path).
fn hex_to_hash_u64(hex: &str) -> Option<u64> {
    let normalized = hex.trim().to_ascii_lowercase();
    if normalized.is_empty() || !normalized.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if normalized.len() > HEX_LEN {
        return None;
    }
    u64::from_str_radix(&normalized, 16).ok()
}

/// `bitsToHex`: each 4-char chunk (right-padded with `0`) parsed base-2 to one
/// hex digit; the result left-padded with `0` to 16 chars and cut to 16.
/// Non-`0`/`1` chunks never occur (callers pass aHash bitstrings).
pub fn bits_to_hex(bits: &str) -> String {
    let b = bits.as_bytes();
    let mut hex = String::new();
    let mut i = 0;
    while i < b.len() {
        let mut n = 0u32;
        for k in 0..4 {
            n = n * 2 + u32::from(b.get(i + k) == Some(&b'1'));
        }
        hex.push(char::from_digit(n, 16).unwrap());
        i += 4;
    }
    let mut out = String::new();
    for _ in hex.len()..HEX_LEN {
        out.push('0');
    }
    out.push_str(&hex);
    out.truncate(HEX_LEN);
    out
}

/// `encodeVisualHashTiles`.
pub fn encode_tiles(tiles: &[String]) -> String {
    tiles.join(":")
}

/// `hexToBits`: trim + lowercase; `''` (falsy) for invalid input, else each hex
/// digit expanded to 4 bits, most-significant first.
fn hex_to_bits(hex: &str) -> Vec<u8> {
    let normalized = hex.trim().to_ascii_lowercase();
    if normalized.is_empty() || !normalized.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Vec::new();
    }
    let mut bits = Vec::with_capacity(normalized.len() * 4);
    for ch in normalized.chars() {
        let v = ch.to_digit(16).unwrap() as u8;
        for shift in (0..4).rev() {
            bits.push((v >> shift) & 1);
        }
    }
    bits
}

/// `hammingDistanceHex`: popcount of the XOR when both parse as ≤16-char hex;
/// otherwise a per-bit compare with a length-difference penalty, and `HASH_BITS`
/// when either side is unparseable to bits.
pub fn hamming_distance_hex(a: &str, b: &str) -> u32 {
    match (hex_to_hash_u64(a), hex_to_hash_u64(b)) {
        (Some(ia), Some(ib)) => (ia ^ ib).count_ones(),
        _ => {
            let bits_a = hex_to_bits(a);
            let bits_b = hex_to_bits(b);
            if bits_a.is_empty() || bits_b.is_empty() {
                return HASH_BITS;
            }
            let n = bits_a.len().min(bits_b.len());
            let mut d: u32 = 0;
            for i in 0..n {
                if bits_a[i] != bits_b[i] {
                    d += 1;
                }
            }
            d + (bits_a.len() as i64 - bits_b.len() as i64).unsigned_abs() as u32
        }
    }
}

/// `countMatchingTiles`: over `min(len)` tiles, how many have tile Hamming
/// distance `<= max_tile_distance`.
pub fn count_matching_tiles(a: &[String], b: &[String], max_tile_distance: u32) -> usize {
    let n = a.len().min(b.len());
    let mut matches = 0usize;
    for i in 0..n {
        if hamming_distance_hex(&a[i], &b[i]) <= max_tile_distance {
            matches += 1;
        }
    }
    matches
}

/// `decodeVisualHashTiles`: trim; empty → `[]`; else split on `':'`, trim +
/// lowercase each part, drop empties.
pub fn decode_tiles(value: &str) -> Vec<String> {
    let raw = value.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    raw.split(':')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// `areVisuallySimilar` with the default thresholds: grid Hamming `<= 10`, or
/// (when both have tiles) at least `MIN_TILE_MATCHES` tiles within
/// `MAX_TILE_DISTANCE`.
pub fn are_visually_similar(
    a_hash: &str,
    a_tiles: &[String],
    b_hash: &str,
    b_tiles: &[String],
) -> bool {
    if hamming_distance_hex(a_hash, b_hash) <= MAX_GRID_DISTANCE {
        return true;
    }
    if a_tiles.is_empty() || b_tiles.is_empty() {
        return false;
    }
    count_matching_tiles(a_tiles, b_tiles, MAX_TILE_DISTANCE) >= MIN_TILE_MATCHES
}

/// `visualSimilarBkRadius` with the default thresholds:
/// `max(maxGridDistance, min(20, maxGridDistance + 8))` = 18.
///
/// `collectVisualNearNeighborIds` builds a BK-tree over the lean grid hashes and
/// returns every id within this radius of the seed. A BK-tree radius query is an
/// exact metric search, so the result set equals a linear scan keeping rows whose
/// grid Hamming distance to the seed is `<= radius` — which is how the repository
/// collects candidates.
pub fn bk_radius() -> u32 {
    MAX_GRID_DISTANCE.max(20u32.min(MAX_GRID_DISTANCE + 8))
}

// ---------------------------------------------------------------------------
// `clusterVisualNearDuplicates` — union-find clustering of near-duplicate media
// over grid aHash + tile bands. A faithful port of
// `api/services/visualHashSimilarity.ts::clusterVisualNearDuplicates`, used by
// `duplicateGroups` (visual mode) via `findVisualNearDuplicateClusters`.
//
// The controller never passes similarity overrides, so the defaults above are
// fixed. The algorithm (BK-tree radius query + 16×nibble tile bands + union-find)
// is replicated exactly, including the `tile.len() < HEX_LEN` band skip, so the
// output edge set — and therefore the clusters — are byte-identical to Node's,
// regardless of whether that candidate generation is theoretically exhaustive.

/// One near-duplicate cluster: member ids ascending, `hash` = the smallest-id
/// member's grid hash (`''` when missing).
pub struct VisualCluster {
    pub ids: Vec<i64>,
    pub hash: String,
}

struct ClItem {
    id: i64,
    hash: String,
    tiles: Vec<String>,
    hash_int: Option<u64>,
}

/// `gridDistance(items, i, j)`: popcount of the XOR when both grid hashes parse
/// as ≤16-char hex, else the `hammingDistanceHex` bit/length fallback.
fn cl_grid_distance(items: &[ClItem], i: usize, j: usize) -> u32 {
    match (items[i].hash_int, items[j].hash_int) {
        (Some(a), Some(b)) => (a ^ b).count_ones(),
        _ => hamming_distance_hex(&items[i].hash, &items[j].hash),
    }
}

/// BK-tree node arena entry. Children are keyed by edge distance; Node uses a
/// `Map` (insertion order) — a `Vec` of `(edge, node)` is equivalent since the
/// resulting union-find connectivity is independent of child iteration order.
struct BkNode {
    item: usize,
    children: Vec<(u32, usize)>,
}

/// `bkInsert`: walk from the root following the existing edge equal to the grid
/// distance; attach a new leaf at the first missing edge. Returns the (stable)
/// root arena index.
fn bk_insert(arena: &mut Vec<BkNode>, root: Option<usize>, index: usize, items: &[ClItem]) -> usize {
    let root = match root {
        None => {
            arena.push(BkNode { item: index, children: Vec::new() });
            return arena.len() - 1;
        }
        Some(r) => r,
    };
    let mut node = root;
    loop {
        let dist = cl_grid_distance(items, arena[node].item, index);
        let child = arena[node]
            .children
            .iter()
            .find(|(e, _)| *e == dist)
            .map(|(_, c)| *c);
        match child {
            Some(c) => node = c,
            None => {
                arena.push(BkNode { item: index, children: Vec::new() });
                let child_idx = arena.len() - 1;
                arena[node].children.push((dist, child_idx));
                return root;
            }
        }
    }
}

/// `bkQuery`: collect every tree item within `max_distance` of `target`
/// (triangle-inequality edge pruning). Iterative (explicit stack) rather than
/// recursive; order of `out` is irrelevant for the caller's set membership.
fn bk_query(
    arena: &[BkNode],
    root: Option<usize>,
    target: usize,
    max_distance: u32,
    items: &[ClItem],
    out: &mut Vec<usize>,
) {
    let mut stack: Vec<usize> = Vec::new();
    if let Some(r) = root {
        stack.push(r);
    }
    while let Some(node_idx) = stack.pop() {
        let distance = cl_grid_distance(items, arena[node_idx].item, target);
        if distance <= max_distance {
            out.push(arena[node_idx].item);
        }
        // Node: `edge >= distance - maxDistance && edge <= distance + maxDistance`.
        // `distance - maxDistance` may be negative in JS; `edge >= 0` always holds,
        // so a saturating lower bound of 0 is equivalent.
        let lo = distance.saturating_sub(max_distance);
        let hi = distance + max_distance;
        for &(edge, child) in arena[node_idx].children.iter() {
            if edge >= lo && edge <= hi {
                stack.push(child);
            }
        }
    }
}

/// `indexTileBands`: for every item's tiles (length ≥ HEX_LEN only), bucket the
/// item index under `(tileIndex, band, nibbleChar)` for each of the 16 bands.
fn index_tile_bands(items: &[ClItem]) -> HashMap<(usize, usize, u8), Vec<usize>> {
    let mut buckets: HashMap<(usize, usize, u8), Vec<usize>> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        for (tile_index, tile) in item.tiles.iter().enumerate() {
            let bytes = tile.as_bytes();
            if bytes.len() < HEX_LEN {
                continue;
            }
            for band in 0..HEX_LEN {
                buckets
                    .entry((tile_index, band, bytes[band]))
                    .or_default()
                    .push(index);
            }
        }
    }
    buckets
}

/// `collectTileBandCandidates`: earlier items (`other < index`) sharing a tile
/// band with `index`, deduped via `seen` and appended to `out`.
fn collect_tile_band_candidates(
    items: &[ClItem],
    index: usize,
    buckets: &HashMap<(usize, usize, u8), Vec<usize>>,
    seen: &mut [bool],
    out: &mut Vec<usize>,
) {
    for (tile_index, tile) in items[index].tiles.iter().enumerate() {
        let bytes = tile.as_bytes();
        if bytes.len() < HEX_LEN {
            continue;
        }
        for band in 0..HEX_LEN {
            if let Some(bucket) = buckets.get(&(tile_index, band, bytes[band])) {
                for &other in bucket {
                    if other >= index || seen[other] {
                        continue;
                    }
                    seen[other] = true;
                    out.push(other);
                }
            }
        }
    }
}

fn uf_find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// Exact band indexes for normal 16-char hex hashes (Node `createStrongCandidateIndex`).
struct StrongCandidateIndex {
    grids: VisualHammingIndex,
    tiles: Vec<Option<VisualHammingIndex>>,
    tile_words: Vec<Vec<HashWords>>,
    max_tile_distance: u32,
    min_tile_matches: usize,
}

impl StrongCandidateIndex {
    fn new(items: &[ClItem], max_grid: u32, max_tile: u32, min_tile: usize) -> Self {
        let tile_words = items
            .iter()
            .map(|item| {
                item.tiles
                    .iter()
                    .map(|tile| hash_words_from_u64(hex_to_hash_u64(tile).unwrap_or(0)))
                    .collect()
            })
            .collect();
        Self {
            grids: VisualHammingIndex::new(max_grid),
            tiles: Vec::new(),
            tile_words,
            max_tile_distance: max_tile,
            min_tile_matches: min_tile,
        }
    }

    /// Candidates among earlier items; then records `i` into the indexes.
    fn take(&mut self, i: usize, items: &[ClItem]) -> HashSet<usize> {
        let words = hash_words_from_u64(items[i].hash_int.unwrap_or(0));
        let mut candidates: HashSet<usize> = self.grids.search(words).into_iter().collect();
        let mut matching_tiles: HashMap<usize, usize> = HashMap::new();
        for (position, tw) in self.tile_words[i].iter().enumerate() {
            while self.tiles.len() <= position {
                self.tiles.push(None);
            }
            let index = self.tiles[position]
                .get_or_insert_with(|| VisualHammingIndex::new(self.max_tile_distance));
            for j in index.search(*tw) {
                let count = matching_tiles.entry(j).or_insert(0);
                *count += 1;
                if *count >= self.min_tile_matches {
                    candidates.insert(j);
                }
            }
            index.add(i, *tw);
        }
        self.grids.add(i, words);
        candidates
    }
}

fn can_use_hamming_index(items: &[ClItem]) -> bool {
    let ids: HashSet<i64> = items.iter().map(|i| i.id).collect();
    ids.len() == items.len()
        && items.iter().all(|item| {
            item.id > 0
                && valid_hash16(Some(&item.hash))
                && item.tiles.iter().all(|tile| valid_hash16(Some(tile)))
                && item.hash_int.is_some()
        })
}

/// `clusterVisualNearDuplicates(rows)` with default thresholds. `rows` are
/// `(id, visualHash, visualHashTiles)` straight from the `media` query.
pub fn cluster_visual_near_duplicates(rows: &[(i64, String, String)]) -> Vec<VisualCluster> {
    // `items` after `filter(Boolean(fp.hash) && id > 0)`, preserving row order.
    let mut items: Vec<ClItem> = Vec::new();
    for (id, vhash, vtiles) in rows {
        let hash = vhash.trim().to_ascii_lowercase();
        if hash.is_empty() || *id <= 0 {
            continue;
        }
        let hash_int = hex_to_hash_u64(&hash);
        items.push(ClItem {
            id: *id,
            hash,
            tiles: decode_tiles(vtiles),
            hash_int,
        });
    }
    let n = items.len();

    let mut parent: Vec<usize> = (0..n).collect();
    let mut indexed = if can_use_hamming_index(&items) {
        Some(StrongCandidateIndex::new(
            &items,
            MAX_GRID_DISTANCE,
            MAX_TILE_DISTANCE,
            MIN_TILE_MATCHES,
        ))
    } else {
        None
    };
    let tile_buckets = if indexed.is_none() {
        Some(index_tile_bands(&items))
    } else {
        None
    };
    let mut arena: Vec<BkNode> = Vec::new();
    let mut bk_root: Option<usize> = None;
    let radius = bk_radius();

    for i in 0..n {
        if let Some(index) = indexed.as_mut() {
            // Indexed path: Hamming bands already encode areVisuallySimilar.
            for j in index.take(i, &items) {
                let ra = uf_find(&mut parent, i);
                let rb = uf_find(&mut parent, j);
                if ra != rb {
                    parent[ra] = rb;
                }
            }
            continue;
        }
        let mut candidates: Vec<usize> = Vec::new();
        let mut seen = vec![false; n];
        let mut bk_hits: Vec<usize> = Vec::new();
        bk_query(&arena, bk_root, i, radius, &items, &mut bk_hits);
        for j in bk_hits {
            if !seen[j] {
                seen[j] = true;
                candidates.push(j);
            }
        }
        collect_tile_band_candidates(&items, i, tile_buckets.as_ref().unwrap(), &mut seen, &mut candidates);
        for &j in &candidates {
            if are_visually_similar(
                &items[i].hash,
                &items[i].tiles,
                &items[j].hash,
                &items[j].tiles,
            ) {
                let ra = uf_find(&mut parent, i);
                let rb = uf_find(&mut parent, j);
                if ra != rb {
                    parent[ra] = rb;
                }
            }
        }
        bk_root = Some(bk_insert(&mut arena, bk_root, i, &items));
    }

    // Group member ids by component root, in row order.
    let mut groups: HashMap<usize, Vec<i64>> = HashMap::new();
    for i in 0..n {
        let root = uf_find(&mut parent, i);
        groups.entry(root).or_default().push(items[i].id);
    }
    let mut by_id: HashMap<i64, &str> = HashMap::new();
    for it in &items {
        by_id.insert(it.id, it.hash.as_str());
    }

    let mut clusters: Vec<VisualCluster> = Vec::new();
    for ids in groups.values() {
        if ids.len() < 2 {
            continue;
        }
        let mut ids = ids.clone();
        ids.sort_unstable();
        let hash = by_id.get(&ids[0]).copied().unwrap_or("").to_string();
        clusters.push(VisualCluster { ids, hash });
    }
    clusters.sort_by_key(|c| c.ids[0]);
    clusters
}

// ---------------------------------------------------------------------------
// `clusterVisualMatches` — strong near-duplicate clusters (above) plus weak
// "possible" pairs from thumbnail/frame evidence. Port of
// `api/services/visualHashSimilarity.ts::clusterVisualMatches` with the default
// thresholds (the controller never passes overrides).

/// A `media` row for visual matching: grid hash, tile hashes and the
/// standalone thumbnail hash.
pub struct VisualRow {
    pub id: i64,
    pub hash: String,
    pub tiles: String,
    pub thumbnail: Option<String>,
}

/// A strong cluster (`confidence: confident`) or one weak pair (`possible`).
pub struct VisualMatchCluster {
    pub ids: Vec<i64>,
    pub hash: String,
    pub confidence: &'static str,
    pub matches: Vec<Value>,
}

struct VisualFp {
    hash: String,
    tiles: Vec<String>,
    thumbnail: Option<String>,
}

fn fp_from_row(row: &VisualRow) -> VisualFp {
    VisualFp { hash: row.hash.trim().to_ascii_lowercase(), tiles: decode_tiles(&row.tiles), thumbnail: row.thumbnail.clone() }
}

/// `/^[0-9a-f]{16}$/i`.
fn valid_hash16(hash: Option<&str>) -> bool {
    hash.is_some_and(|h| h.len() == HEX_LEN && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn close_hashes(x: Option<&str>, y: Option<&str>, distance: u32) -> bool {
    valid_hash16(x) && valid_hash16(y) && hamming_distance_hex(x.unwrap_or(""), y.unwrap_or("")) <= distance
}

struct FpMatch {
    confident: bool,
    reason: &'static str,
    matching_tiles: Option<usize>,
    /// `thumbnailSide`: true = `a`.
    thumbnail_side_a: Option<bool>,
    frame_index: Option<usize>,
}

/// `compareVisualFingerprints(a, b)`.
fn compare_visual_fingerprints(a: &VisualFp, b: &VisualFp) -> Option<FpMatch> {
    let plain = |confident, reason| FpMatch { confident, reason, matching_tiles: None, thumbnail_side_a: None, frame_index: None };
    if close_hashes(Some(&a.hash), Some(&b.hash), MAX_GRID_DISTANCE) {
        return Some(plain(true, "grid"));
    }
    let matching = a
        .tiles
        .iter()
        .enumerate()
        .filter(|(i, tile)| close_hashes(Some(tile), b.tiles.get(*i).map(String::as_str), MAX_TILE_DISTANCE))
        .count();
    if matching >= MIN_TILE_MATCHES {
        return Some(FpMatch { matching_tiles: Some(matching), ..plain(true, "tiles") });
    }
    if close_hashes(a.thumbnail.as_deref(), b.thumbnail.as_deref(), MAX_TILE_DISTANCE) {
        return Some(plain(false, "thumbnails"));
    }
    for (thumbnail, tiles, side_a) in [(&a.thumbnail, &b.tiles, true), (&b.thumbnail, &a.tiles, false)] {
        if let Some(frame) = tiles.iter().position(|tile| close_hashes(thumbnail.as_deref(), Some(tile), MAX_TILE_DISTANCE)) {
            return Some(FpMatch { thumbnail_side_a: Some(side_a), frame_index: Some(frame + 1), ..plain(false, "thumbnailFrame") });
        }
    }
    None
}

/// BK tree over sample hashes; children keep insertion order and the query is
/// a recursive pre-order walk, so hits come back in Node's order.
/// Optional insertion paths reproduce that DFS order when querying via Hamming bands.
struct SampleBk {
    nodes: Vec<(usize, Vec<(u32, usize)>)>,
    root: Option<usize>,
    paths: HashMap<usize, Vec<usize>>,
    track_paths: bool,
}

impl SampleBk {
    fn new(track_paths: bool) -> Self {
        SampleBk {
            nodes: Vec::new(),
            root: None,
            paths: HashMap::new(),
            track_paths,
        }
    }
    fn insert(&mut self, index: usize, samples: &[u64]) {
        let Some(mut node) = self.root else {
            self.nodes.push((index, Vec::new()));
            self.root = Some(self.nodes.len() - 1);
            if self.track_paths {
                self.paths.insert(index, Vec::new());
            }
            return;
        };
        loop {
            let distance = (samples[self.nodes[node].0] ^ samples[index]).count_ones();
            match self.nodes[node].1.iter().find(|(e, _)| *e == distance) {
                Some(&(_, child)) => node = child,
                None => {
                    if self.track_paths {
                        let mut path = self.paths.get(&self.nodes[node].0).cloned().unwrap_or_default();
                        path.push(self.nodes[node].1.len());
                        self.paths.insert(index, path);
                    }
                    self.nodes.push((index, Vec::new()));
                    let child = self.nodes.len() - 1;
                    self.nodes[node].1.push((distance, child));
                    return;
                }
            }
        }
    }
    fn query(&self, target: usize, max: u32, samples: &[u64], out: &mut Vec<usize>) {
        if let Some(root) = self.root {
            self.walk(root, target, max, samples, out);
        }
    }
    fn walk(&self, node: usize, target: usize, max: u32, samples: &[u64], out: &mut Vec<usize>) {
        let (item, children) = &self.nodes[node];
        let distance = (samples[*item] ^ samples[target]).count_ones();
        if distance <= max {
            out.push(*item);
        }
        for &(edge, child) in children {
            if edge >= distance.saturating_sub(max) && edge <= distance + max {
                self.walk(child, target, max, samples, out);
            }
        }
    }
    fn sort_by_paths(&self, hits: &mut [usize]) {
        hits.sort_by(|&a, &b| {
            let pa = self.paths.get(&a).map(Vec::as_slice).unwrap_or(&[]);
            let pb = self.paths.get(&b).map(Vec::as_slice).unwrap_or(&[]);
            pa.cmp(pb)
        });
    }
}

/// Insertion-ordered set of row indexes.
#[derive(Default)]
struct OrderedSet {
    seen: std::collections::HashSet<usize>,
    order: Vec<usize>,
}

impl OrderedSet {
    fn insert(&mut self, v: usize) {
        if self.seen.insert(v) {
            self.order.push(v);
        }
    }
}

/// `clusterVisualMatches(rows)`: strong groups stay separate from weak pairs —
/// a shared cover cannot bridge groups.
pub fn cluster_visual_matches(rows: &[VisualRow]) -> Vec<VisualMatchCluster> {
    let tuples: Vec<(i64, String, String)> = rows.iter().map(|r| (r.id, r.hash.clone(), r.tiles.clone())).collect();
    let mut strong: Vec<VisualMatchCluster> = cluster_visual_near_duplicates(&tuples)
        .into_iter()
        .map(|c| VisualMatchCluster { ids: c.ids, hash: c.hash, confidence: "confident", matches: Vec::new() })
        .collect();
    let mut membership: HashMap<i64, usize> = HashMap::new();
    for (g, group) in strong.iter().enumerate() {
        for id in &group.ids {
            membership.insert(*id, g);
        }
    }
    let fingerprints: Vec<VisualFp> = rows.iter().map(fp_from_row).collect();
    let mut possible: Vec<VisualMatchCluster> = Vec::new();
    let mut samples: Vec<u64> = Vec::new();
    let mut sample_words: Vec<HashWords> = Vec::new();
    let mut sample_index: HashMap<String, usize> = HashMap::new();
    let mut all_owners: HashMap<usize, OrderedSet> = HashMap::new();
    let mut thumbnail_owners: HashMap<usize, OrderedSet> = HashMap::new();
    let use_bands = MAX_TILE_DISTANCE < 16;
    let mut all_tree = SampleBk::new(use_bands);
    let mut thumbnail_tree = SampleBk::new(use_bands);
    let mut all_bands = use_bands.then(|| VisualHammingIndex::new(MAX_TILE_DISTANCE));
    let mut thumbnail_bands = use_bands.then(|| VisualHammingIndex::new(MAX_TILE_DISTANCE));
    for (i, fp) in fingerprints.iter().enumerate() {
        let mut candidates = OrderedSet::default();
        let mut pending: Vec<(usize, bool)> = Vec::new();
        // `Map<hash, thumbnail>`: insertion order, a repeated set keeps its slot.
        let mut hashes: Vec<(String, bool)> = Vec::new();
        let mut put = |hash: String, thumbnail: bool| match hashes.iter_mut().find(|(h, _)| *h == hash) {
            Some(entry) => entry.1 = thumbnail,
            None => hashes.push((hash, thumbnail)),
        };
        for hash in &fp.tiles {
            if valid_hash16(Some(hash)) {
                put(hash.to_ascii_lowercase(), false);
            }
        }
        if valid_hash16(fp.thumbnail.as_deref()) {
            put(fp.thumbnail.as_deref().unwrap_or("").to_ascii_lowercase(), true);
        }
        for (hash, thumbnail) in hashes {
            let index = match sample_index.get(&hash) {
                Some(&index) => index,
                None => {
                    let value = u64::from_str_radix(&hash, 16).unwrap_or(0);
                    samples.push(value);
                    sample_words.push(hash_words_from_u64(value));
                    sample_index.insert(hash, samples.len() - 1);
                    samples.len() - 1
                }
            };
            let mut hits = Vec::new();
            if thumbnail {
                if let Some(bands) = all_bands.as_ref() {
                    hits = bands.search(sample_words[index]);
                    all_tree.sort_by_paths(&mut hits);
                } else {
                    all_tree.query(index, MAX_TILE_DISTANCE, &samples, &mut hits);
                }
                for hit in hits {
                    if let Some(set) = all_owners.get(&hit) {
                        for &owner in &set.order {
                            candidates.insert(owner);
                        }
                    }
                }
            } else if let Some(bands) = thumbnail_bands.as_ref() {
                hits = bands.search(sample_words[index]);
                thumbnail_tree.sort_by_paths(&mut hits);
                for hit in hits {
                    if let Some(set) = thumbnail_owners.get(&hit) {
                        for &owner in &set.order {
                            candidates.insert(owner);
                        }
                    }
                }
            } else {
                thumbnail_tree.query(index, MAX_TILE_DISTANCE, &samples, &mut hits);
                for hit in hits {
                    if let Some(set) = thumbnail_owners.get(&hit) {
                        for &owner in &set.order {
                            candidates.insert(owner);
                        }
                    }
                }
            }
            pending.push((index, thumbnail));
        }
        let group = membership.get(&rows[i].id).copied();
        for &j in &candidates.order {
            let Some(m) = compare_visual_fingerprints(fp, &fingerprints[j]) else { continue };
            if m.confident {
                continue;
            }
            let (a, b) = (rows[i].id, rows[j].id);
            if group.is_none() || membership.get(&b).copied() != group {
                let mut evidence = serde_json::Map::new();
                evidence.insert("confidence".into(), json!("possible"));
                evidence.insert("reason".into(), json!(m.reason));
                if let Some(frame) = m.frame_index {
                    evidence.insert("frameIndex".into(), json!(frame));
                }
                evidence.insert("ids".into(), json!([a, b]));
                if let Some(side_a) = m.thumbnail_side_a {
                    evidence.insert("thumbnailId".into(), json!(if side_a { a } else { b }));
                }
                possible.push(VisualMatchCluster {
                    ids: vec![a, b],
                    hash: format!("possible-{a}-{b}"),
                    confidence: "possible",
                    matches: vec![Value::Object(evidence)],
                });
            }
        }
        for (index, thumbnail) in pending {
            all_owners.entry(index).or_insert_with(|| {
                all_tree.insert(index, &samples);
                if let Some(bands) = all_bands.as_mut() {
                    bands.add(index, sample_words[index]);
                }
                OrderedSet::default()
            });
            all_owners.get_mut(&index).map(|s| s.insert(i));
            if thumbnail {
                thumbnail_owners.entry(index).or_insert_with(|| {
                    thumbnail_tree.insert(index, &samples);
                    if let Some(bands) = thumbnail_bands.as_mut() {
                        bands.add(index, sample_words[index]);
                    }
                    OrderedSet::default()
                });
                thumbnail_owners.get_mut(&index).map(|s| s.insert(i));
            }
        }
    }
    let by_id: HashMap<i64, &VisualFp> = rows.iter().zip(&fingerprints).map(|(r, f)| (r.id, f)).collect();
    for group in &mut strong {
        for i in 0..group.ids.len() {
            for j in 0..i {
                let (a, b) = (group.ids[i], group.ids[j]);
                let (Some(fa), Some(fb)) = (by_id.get(&a), by_id.get(&b)) else { continue };
                if let Some(m) = compare_visual_fingerprints(fa, fb).filter(|m| m.confident) {
                    let mut evidence = serde_json::Map::new();
                    evidence.insert("ids".into(), json!([a, b]));
                    evidence.insert("confidence".into(), json!("confident"));
                    evidence.insert("reason".into(), json!(m.reason));
                    if let Some(tiles) = m.matching_tiles {
                        evidence.insert("matchingTiles".into(), json!(tiles));
                    }
                    group.matches.push(Value::Object(evidence));
                }
            }
        }
    }
    strong.extend(possible);
    strong
}

#[cfg(test)]
mod visual_match_tests {
    use super::*;

    fn row(id: i64, hash: &str, tiles: &str, thumbnail: Option<&str>) -> VisualRow {
        VisualRow { id, hash: hash.into(), tiles: tiles.into(), thumbnail: thumbnail.map(str::to_string) }
    }

    #[test]
    fn strong_groups_carry_evidence_and_covers_make_possible_pairs() {
        let rows = vec![
            row(1, "ffffffff00000000", "", None),
            row(2, "ffffffff00000001", "", None),
            row(3, "0f0f0f0f0f0f0f0f", "", Some("123456789abcdef0")),
            row(4, "", "", Some("123456789abcdef1")),
            row(5, "aaaaaaaaaaaaaaaa", "1111111111111111:123456789abcdef0", None),
        ];
        let clusters = cluster_visual_matches(&rows);
        assert_eq!(clusters[0].ids, vec![1, 2]);
        assert_eq!(clusters[0].confidence, "confident");
        assert_eq!(clusters[0].matches, vec![json!({"ids": [2, 1], "confidence": "confident", "reason": "grid"})]);
        let pairs: Vec<(Vec<i64>, Value)> = clusters[1..].iter().map(|c| (c.ids.clone(), c.matches[0].clone())).collect();
        assert_eq!(pairs[0], (vec![4, 3], json!({"confidence": "possible", "reason": "thumbnails", "ids": [4, 3]})));
        assert_eq!(
            pairs[1],
            (vec![5, 3], json!({"confidence": "possible", "reason": "thumbnailFrame", "frameIndex": 2, "ids": [5, 3], "thumbnailId": 3}))
        );
        assert_eq!(clusters[2].hash, "possible-5-3");
    }
}
