# Findings register

Classification codes: **(1)** algorithm · **(2)** SQL · **(3)** architecture · **(4)** Node/V8 · **(5)** Electron · **(6)** feature parity · **(7)** measurement.

---

## PERF-001 — Backend RSS overhead (Node)

| Field | Value |
|-------|--------|
| Priority | P1 |
| Confidence | High |
| Classes | (4), (3) |

**Description:** Warm Node backend RSS **148–222 MB** vs Rust **30–106 MB** on identical thin fixtures.

| Stack | Location |
|-------|----------|
| Node | V8 heap + loaded `api/*` graph after `registerApiRoutes` (`app/server.ts` ~228) |
| Rust | `mc-backend` release binary (`crates/mc-backend/src/main.rs`) |

**Evidence:** `raw/summary-10000.json`, `raw/summary-100000.json` memory blocks.

**User impact:** Higher RAM on NAS/low-memory hosts; more pressure when Electron renderer is co-located.

**Portable to Node?** Partially — lazy route registration, split heavy ML/transcode into separate processes, audit globals.

**Proposed fix:** Defer `require` of face/CLIP/transcode until first use; measure with `NODE_OPTIONS=--expose-gc` in staging.

**Expected effect:** −20–40% RSS (estimate; needs profiling).

**Effort:** M · **Regression risk:** Medium (route init order).

---

## PERF-002 — Trivial handler latency (ping, tag count)

| Field | Value |
|-------|--------|
| Priority | P2 |
| Confidence | High |
| Classes | (4), (3) |

**Description:** Node p50 **~2–3×** slower than Rust on `/api/ping` and `/api/Tag/count` at c=1.

**Evidence:** Benchmark table in [BENCHMARKS.md](./BENCHMARKS.md).

**Root cause:** Express middleware stack + JSON serialization on every request; V8 vs native Axum path (`main.rs` middleware ~1489–1514 vs `app/server.ts` ~70–77).

**Portable to Node?** Limited — micro-optimizations (fewer middleware on hot routes) possible.

**Proposed fix:** Fast-path router for `/api/ping` before heavy middleware (already partially phased at startup).

**Effort:** S · **Risk:** Low.

---

## PERF-003 — `get-stats` slower on Rust @ 100k

| Field | Value |
|-------|--------|
| Priority | P1 |
| Confidence | High |
| Classes | **(6)**, (2) |

**Description:** At 100k thin rows, Rust p50 **8.76 ms** vs Node **7.45 ms** on `GET /api/Media/get-stats`.

**Node:** `api/routes/Media.routes.ts` → `Media.getStats` controller/service.

**Rust:** `controllers/media.rs` `get_stats` (ported logic).

**Root cause:** Documented **Pending** SQL port `338eedaa` on Rust branch ([rust-backend.md](../../mediaChips-audit-rust/docs/rust-backend.md) line 101).

**Portable to Node?** N/A — Node already has newer SQL; **Rust should port from Node**, not vice versa.

**Effort (Rust):** M.

---

## PERF-004 — Event-loop blocking under list load (Node)

| Field | Value |
|-------|--------|
| Priority | P1 |
| Confidence | Medium |
| Classes | (4), (3) |

**Description:** `[event-loop] blocked for up to 487 ms` during media list warm-up.

**Node:** `app/server/slowRequestLog.ts` `startEventLoopLagMonitor` (lines 75–99); wired in `app/server.ts` 74–77.

**Rust:** Explicitly no equivalent (`slow_request_log.rs` 11–13).

**Evidence:** `/tmp/mc-bench-node-10000.log`.

**User impact:** UI jank when renderer shares machine; LAN API stalls.

**Portable to Node?** Yes — identify sync section in `Media.getAll` / filter pipeline; extend worker threshold or push sort to SQL.

**Proposed fix:** Profile flamegraph during `POST /api/Media/items`; ensure filter worker used when item count > 500 (`filterItemsWorkerRunner.ts` 29–40).

**Effort:** M · **Risk:** Low.

---

## PERF-005 — Filter worker vs in-process filter (Rust gap)

| Field | Value |
|-------|--------|
| Priority | P2 |
| Confidence | High |
| Classes | **(6)**, (3) |

| | |
|--|--|
| Node | `api/services/filterItemsWorkerRunner.ts` — worker if ≥ **500** items |
| Rust | `services/filter_items.rs` — synchronous on runtime thread |

**User impact:** Large in-memory filter sets can stall Rust HTTP; Node isolates in worker.

**Portable to Node?** N/A (Node already better). **Rust** should adopt worker pool or `spawn_blocking` with cap.

---

## PERF-006 — Visual duplicate Hamming index missing on Rust

| Field | Value |
|-------|--------|
| Priority | P2 |
| Confidence | High |
| Classes | **(6)**, (1) |

**Node:** `api/services/visualHammingIndex.ts` (`VisualHammingIndex`).

**Rust:** Brute-force Hamming in `services/visual_hash.rs`; commit `7d8b9182` **Pending** ([rust-backend.md](../../mediaChips-audit-rust/docs/rust-backend.md) 109).

**User impact:** Visual duplicate review slower on Rust for large libraries.

**Portable to Node?** Already on master — keep enabled.

---

## PERF-007 — Post-3.3.0 filter SQL not on Rust

| Field | Value |
|-------|--------|
| Priority | P1 |
| Confidence | High |
| Classes | **(6)**, (2) |

Commits `4bf345b9`, `a3ad56d0`, `d146a999` — custom field / country / date filters — **Pending** on Rust (table line 102).

**Node:** `api/services/mediaFilterSql.ts` and related integration tests (`d146a999` on master).

**Rust:** `services/media_filter_sql.rs` (older parity).

**Portable to Node?** Already shipped on master.

---

## PERF-008 — Narrower cache invalidation on Rust

| Field | Value |
|-------|--------|
| Priority | P3 |
| Confidence | Medium |
| Classes | (3) |

**Node:** `api/services/mediaCacheInvalidation.ts` — clears multiple derived caches + terminates filter worker.

**Rust:** `services/media_cache_invalidation.rs` — smaller set.

**Risk:** Stale derived data on Rust until TTL/recompute; possible **illusory** speed if caches hit more often.

**Portable to Node?** Do not narrow Node invalidation without correctness review.

---

## PERF-009 — SQLite connection model

| Field | Value |
|-------|--------|
| Priority | P3 |
| Confidence | High |
| Classes | (3) |

**Node:** Single `better-sqlite3` connection (`api/db/client.ts` 22–50).

**Rust:** Pool up to 8 idle (`db.rs` 112–182).

**Impact:** Rust avoids accidental per-request open; Node must not add per-request `createDrizzleClient` on hot paths.

**Portable to Node?** Node pattern is correct for SQLite single-writer — **do not** pool writers without WAL discipline.

---

## PERF-010 — Plugin Node runtime not on Rust

| Field | Value |
|-------|--------|
| Priority | P2 (functional) |
| Confidence | High |
| Classes | **(6)**, (3) |

**Node:** `bindPluginMainRuntime` / `remountPluginMainsAfterInstall` (`registerRoutes.ts` 224–233).

**Rust:** `controllers/plugin.rs` — install only, no remount.

**User impact:** Third-party Node plugins won’t run on Tauri build.

**Portable to Node?** N/A.

---

## PERF-011 — Parallel API contention (Node)

| Field | Value |
|-------|--------|
| Priority | P2 |
| Confidence | Medium |
| Classes | (4), (3) |

**Evidence:** `media-items-page1` p50 **25.97 ms @ c16** vs **2.25 ms @ c1** (10k) in `raw/summary-10000.json`.

**Cause:** Single event loop + shared DB connection serialize some work.

**Proposed fix:** Read-only routing for list handlers, batch responses, consider `worker_threads` for JSON stringify of large pages (speculative).

**Effort:** L.

---

## PERF-012 — Benchmark coverage gap (measurement)

| Field | Value |
|-------|--------|
| Priority | — |
| Confidence | High |
| Classes | **(7)** |

Thin fixtures lack tags, meta values, FTS, CLIP vectors, NAS latency, FFmpeg. **1M** rows not run. Desktop shell not timed.

**Risk:** Overfitting optimizations to `POST /api/Media/items` on empty chips.

---

## Summary table

| ID | Title | P | Node action |
|----|-------|---|-------------|
| PERF-001 | RSS | P1 | Lazy load, cache audit |
| PERF-002 | Trivial handler latency | P2 | Fast-path routes |
| PERF-003 | get-stats @ 100k | P1 | Keep SQL; Rust catch-up |
| PERF-004 | Event-loop block | P1 | Profile list + workers |
| PERF-005 | Filter worker | P2 | Maintain Node worker |
| PERF-006 | Hamming index | P2 | Keep Node index |
| PERF-007 | Filter SQL | P1 | Already on master |
| PERF-008 | Cache invalidation | P3 | No naive port from Rust |
| PERF-009 | DB connection | P3 | Avoid per-request open |
| PERF-010 | Plugins | P2 | Document limitation |
| PERF-011 | Parallel contention | P2 | Capacity planning |
| PERF-012 | Measurement gaps | — | Extend bench suite |