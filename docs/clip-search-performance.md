# CLIP: exact top-K and resident search worker

## Behaviour

Top-K selects the K highest-scoring candidates instead of sorting every scored item. This is exact selection, not approximate nearest-neighbour search: every candidate is still scored with the same dot-product accumulation order. A bounded worst-first heap retains K hits, followed by sorting only those hits. Sorting remains descending by score and ascending by media ID; completely equal score/ID ties preserve input order. Winning-tile selection and pairwise seed/tile tie rules are unchanged. Text, pairwise and cooperative pairwise math helpers use the same selection logic.

The text semantic-search and similar-media endpoints rank in one persistent worker. The worker owns the unpacked Float32 matrix and reads packed embeddings itself, through short-lived read-only SQLite connections. It closes each connection after synchronizing the index and keeps only vectors between requests, avoiding idle database handles that could block restore/rename on Windows. Query messages contain the query vector(s), filters, limits and changed IDs; no complete matrix is copied from the server on warm searches. Results return winning tile counts so the server can build the same seek metadata without holding a second matrix.

The specialized marker-moment search, including negative feedback and marked-range exclusion, retains its separate existing algorithm. Model inference and query translation are unchanged. Preview-file inventory and missing-embedding counts were subsequently optimized separately; see `clip-status-performance.md`. Their time is not included in the ranking benchmark below.

## Synchronization and lifecycle

- TEMP triggers maintain a connection-local journal for changes to embedding bytes/dimensions/model/media ID and media membership/type/ID. This requires no migration or persistent schema changes. Ordinary annotation/settings edits and imports of media without embeddings leave vectors warm. Unique-path/oldId conflicts that implicitly delete media through REPLACE are journaled before the conflicting write. A regular upsert of one embedding results in a one-row worker reload rather than a full matrix reload.
- The index is identified by the actual SQLite connection and model, resolving the application's stable proxy. External `data_version` changes and main-schema changes force a full reload. Missing TEMP triggers are reattached after schema rebuilds. More than 4096 pending changed IDs also uses a full reload. Delta reads remove deleted/model-mismatched rows and refresh media-type counts.
- Revision and connection checks before/after worker work reject obsolete results with `409 library_changed`. The worker reads committed snapshots; a search invoked inside an active SQLite transaction is rejected rather than reading an inconsistent second-connection view.
- One job runs at a time, with at most eight queued jobs and a five-minute active timeout. Overflow returns 503. Errors, unexpected exits, timeouts and active cancellation discard the worker index and allow a lazy rebuild; there is no synchronous ranking fallback.
- HTTP disconnect signals reach both endpoints. Library-operation leases remain held until active worker termination has finished. Restore hooks cancel queued/active work. Worker vectors and TEMP tracking are released after five minutes idle, retaining the existing `MEDIA_CHIPS_CLIP_CACHE_IDLE_MS` override.
- The old main-thread embedding-matrix cache is removed. Backfill counts now have independent incremental tracking described in `clip-status-performance.md`. Index diagnostics used by tests/benchmarks remain internal and are not exposed in the user-facing search response.

## Reproduce

```sh
node scripts/compile.mjs backend
node scripts/bench-clip-search.mjs --runs 3
```

The baseline math source is loaded from immutable git commit `bee4261d407a1dda098c844f4e4d896deb8a4de6`. Synthetic normalized Float32 embeddings are written to temporary SQLite libraries and removed after the run. No user library or model is opened. IDs, scores, tile indices/counts and post-delta results are checked against the old full-sort implementation. Unit tests separately cover duplicate-ID stable ties, fractional/unbounded limits, invalid vectors, seeded pairwise equivalence and cooperative ranking.

## Recorded comparison: 6 December 2026

Node v22.22.0, seed 123456789, 512 dimensions, top 100, medians of 3 runs (delta: one run). Full samples are in `docs/clip-search-benchmark.json`.

### text: 50000 media × 1 tile(s)

- before: warm main-thread full sort: **32.73 ms**, maximum measured timer lag **28.38 ms**.
- after: main-thread top-K only: **20.58 ms**, maximum measured timer lag **15.94 ms**.
- before: cold main-thread load/unpack/full sort: **204.89 ms**, maximum measured timer lag **200.69 ms**.
- after: cold worker load/unpack/top-K: **230.47 ms**, maximum measured timer lag **0.96 ms**.
- after: warm resident worker top-K: **22.77 ms**, maximum measured timer lag **0.87 ms**.
- after: one-row delta plus ranking: **22.06 ms**, maximum measured timer lag **0.91 ms**.

Warm diagnostics: 1 full load, 50000 rows read total. After one-row delta: 1 full load, 1 delta load, 50001 rows read total.

### text: 10000 media × 9 tile(s)

- before: warm main-thread full sort: **34.25 ms**, maximum measured timer lag **43.27 ms**.
- after: main-thread top-K only: **34.57 ms**, maximum measured timer lag **30.66 ms**.
- before: cold main-thread load/unpack/full sort: **192.95 ms**, maximum measured timer lag **197.52 ms**.
- after: cold worker load/unpack/top-K: **199.31 ms**, maximum measured timer lag **1.09 ms**.
- after: warm resident worker top-K: **34.26 ms**, maximum measured timer lag **1.00 ms**.
- after: one-row delta plus ranking: **34.79 ms**, maximum measured timer lag **0.69 ms**.

Warm diagnostics: 1 full load, 10000 rows read total. After one-row delta: 1 full load, 1 delta load, 10001 rows read total.

### pairwise: 2000 media × 9 tile(s)

- before: warm main-thread full sort: **55.65 ms**, maximum measured timer lag **51.37 ms**.
- after: main-thread top-K only: **55.23 ms**, maximum measured timer lag **50.30 ms**.
- before: cold main-thread load/unpack/full sort: **82.86 ms**, maximum measured timer lag **79.79 ms**.
- after: cold worker load/unpack/top-K: **106.36 ms**, maximum measured timer lag **0.97 ms**.
- after: warm resident worker top-K: **56.03 ms**, maximum measured timer lag **0.73 ms**.
- after: one-row delta plus ranking: **58.55 ms**, maximum measured timer lag **0.73 ms**.

Warm diagnostics: 1 full load, 2000 rows read total. After one-row delta: 1 full load, 1 delta load, 2001 rows read total.

## Interpretation and limits

Top-K helps most when sorting is a substantial part of the work (50k single-vector text candidates). With nine tiles or pairwise seeds, dot products dominate and total ranking time is essentially unchanged. Warm worker requests add small IPC/synchronization overhead while avoiding main-thread CPU stalls. Cold workers may be slower than the old cold path because startup, native-module loading and index construction are included. The 5 ms timer heartbeat measures event-loop lag with a short post-work drain, not HTTP latency or browser frame time.

Cold here means an empty application vector index, not an empty OS file cache. Benchmark fixture matrices also remain in the parent process for reference checks; this benchmark does not measure production RSS savings. Input generation/DB seeding, model inference, translations and UI work are excluded. Real user-library, UI and playback performance were not verified.
