# Optimization roadmap (master / Node + Electron)

Prioritized for **maximum user impact without switching to Rust**. Estimates: **S** < 1 week, **M** 1–3 weeks, **L** > 3 weeks.

## Phase 0 — Measurement (S)

1. Run `docs/performance-audit/scripts/run-backend-bench.mjs` on CI nightly with 10k/100k fixtures; fail on >25% regression vs stored `raw/summary-*.json`.
2. Enable `MEDIA_CHIPS_SLOW_REQUEST_MS=150` in staging; collect `[event-loop]` lines from production logs (PERF-004).
3. Reuse existing benches: `scripts/bench-cold-start.mjs`, `scripts/bench-visual-duplicates.mjs`, `scripts/bench-clip-search.mjs` on reference library copies.

## Phase 1 — Quick wins (S–M)

| # | Item | Finding | Action |
|---|------|---------|--------|
| 1 | Confirm filter worker on | PERF-004, PERF-005 | Ensure `MEDIA_CHIPS_FILTER_WORKER` not disabled; tune threshold via env |
| 2 | Ship / keep post-3.3.0 SQL | PERF-007 | Master already has date/custom-field SQL (`d146a999`); add EXPLAIN tests when touching filters |
| 3 | Visual Hamming index | PERF-006 | Keep `VisualHammingIndex` enabled; document rebuild after bulk import |
| 4 | JPEG + thumb cache | — | Already on master (`jpegDimensions`, `resizedImageCache`); verify cache caps under memory pressure |

## Phase 2 — Memory & startup (M)

| # | Item | Finding | Action |
|---|------|---------|--------|
| 5 | Lazy API modules | PERF-001 | Split `registerApiRoutes` groups (face, CLIP, transcode) behind dynamic import after ping |
| 6 | Renderer parallel boot | — | SPA already parallelizes items + catalog (`7df11a04` per rust-backend.md); keep regression tests |
| 7 | Electron server env | PERF-001 | Review `UV_THREADPOOL_SIZE` (`electron/serverProcess.ts`); avoid duplicate native module loads |

## Phase 3 — Throughput under load (M–L)

| # | Item | Finding | Action |
|---|------|---------|--------|
| 8 | List endpoint profiling | PERF-011 | Flamegraph `Media.getAll`; reduce middleware on `POST /api/Media/items` only |
| 9 | SQL push-down | PERF-004 | Move sort/filter to SQL where possible (`mediaFilterSql.ts`) instead of in-memory filter |
| 10 | Read-heavy concurrency | PERF-011 | Evaluate readonly SQLite connection for pure GET aggregations (careful with WAL) |

## Phase 4 — Ecosystem (L)

| # | Item | Action |
|---|------|--------|
| 11 | NAS/WebDAV pools | Port patterns from master commits `00f6a11d`, `df7b0ce9` when touching remote I/O |
| 12 | CLIP resident index | Maintain `2ad86128` path on Node; benchmark with `bench-clip-search.mjs` |
| 13 | Change-history cap | `fc0871c9` — journal size governance |

## Explicitly deprioritized on master

- Rewriting API in Rust — see [MIGRATION_ASSESSMENT.md](./MIGRATION_ASSESSMENT.md).
- Narrowing cache invalidation to match Rust (PERF-008) — correctness risk.

## Rust branch responsibilities (for fair parity)

Items marked **Pending** in [rust-backend.md](../../mediaChips-audit-rust/docs/rust-backend.md) should land in `mc-backend` **before** marketing Rust as faster:

- `338eedaa`, `4bf345b9`, `a3ad56d0`, `d146a999`, `495093ad`, `7d8b9182`, `2ad86128`, filter worker equivalent.

## Success metrics

| Metric | Target (master) |
|--------|-----------------|
| Backend RSS @ 100k thin fixture | < 180 MB (from 222 MB measured) |
| `POST /api/Media/items` p95 @ c4 | < 8 ms @ 10k thin rows |
| Event-loop block warnings | < 50 ms p99 during steady-state browsing |
| Cold start to `/api/ping` | Track via `bench-cold-start.mjs`, no regression vs baseline |