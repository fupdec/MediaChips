# Comparative audit — executive summary

**Question:** Where is Node/Electron weak, why does Rust sometimes win, and what can be ported to `master` without a stack change?

**Short answer:** On a **fair, thin-library HTTP benchmark** (same SQLite file, same endpoints, release `mc-backend`), Rust shows **~2× lower latency** on lightweight reads (`/api/ping`, `/api/Tag/count`, `POST /api/Media/items` page 1) and **~3–5× lower RSS** after warm startup. Node is **not universally slower**: at **100k** thin rows, `GET /api/Media/get-stats` is **slightly faster on Node** (p50 ≈ 7.5 ms vs 8.8 ms Rust), which matches the branch’s own parity doc listing **pending SQL ports** on Rust. Many Rust wins on small libraries are **real but amplified** by Node’s **V8/module footprint** and **Express middleware chain**; large parity gaps for **CLIP index, visual Hamming index, post-3.3.0 filter SQL, plugin child processes** mean **you cannot conclude “Rust is faster” for the full product** from backend-only thin fixtures alone.

## Worktrees & commits

See [MANIFEST.md](./MANIFEST.md). Audited `master` @ `d146a999` vs `experimental/rust-backend` @ `f93051bc`.

## Quick wins (master, no Rust)

1. **Port missing SQL from recent master commits into production hot paths** — Rust branch explicitly marks `4bf345b9`, `a3ad56d0`, `d146a999`, `338eedaa` as *Pending* ([rust-backend.md](../../mediaChips-audit-rust/docs/rust-backend.md)); Node already benefits.
2. **Keep filter worker enabled** (`filterItemsWorkerRunner.ts`, threshold 500) — Rust runs `filter_items` in-process on the async runtime; Node offloads large in-memory filter passes.
3. **Use existing event-loop lag signal** — only Node exposes `startEventLoopLagMonitor` (`app/server/slowRequestLog.ts`); treat `[event-loop] blocked` lines as prod telemetry (seen at 487 ms during `POST /api/Media/items` warm-up).
4. **Lean cold API path** — Node already phases startup (`app/server.ts`: ping before heavy `registerApiRoutes`); ensure slow work stays in background tasks.

## High-impact optimizations (master)

| Area | Evidence | Direction |
|------|----------|-----------|
| Memory | RSS 148–222 MB (Node) vs 30–106 MB (Rust) @ same fixture | Reduce loaded route surface at startup, lazy `require` of heavy services, audit global caches |
| Parallel API | Node p50 `media-items` @ c16: **~26 ms (10k)** / **~20 ms (100k)** vs Rust **lower** on c1 but comparable under load | Profile Express middleware + JSON stringify on large list payloads |
| Visual duplicates / CLIP | Rust: no `VisualHammingIndex`, no clip worker | Node already has workers — **keep** and document tuning (`MEDIA_CHIPS_FILTER_WORKER_THRESHOLD`) |
| SQLite | Single long-lived connection + pragmas (`api/db/client.ts`) | Already aligned with Rust pool pragmas; verify `PRAGMA optimize` on close/open in long sessions |

## Transferable patterns from Rust (without migrating stack)

- **Connection reuse semantics** documented in `crates/mc-backend/src/db.rs` (pool vs per-request open) — Node already uses one connection; avoid opening readonly connections per request in new code.
- **Response timing definition** — Rust `slow_request_log.rs` measures until headers (excludes streaming body); Node mirrors this — use for fair SLAs.
- **Streaming file bodies** — Rust `tokio::fs` + range requests in `controllers/video.rs`; Node has `streamVideoFile` — compare buffer sizes in transcode path when touching player perf.
- **`ryu-js` / float JSON parity** — only needed for byte-identical CLIP scores; not a user-facing perf win on master.

## Fundamental limits of Node/Electron

- **Single event loop** for most API logic; synchronous SQLite or `fs.*Sync` blocks all clients (mitigated by worker threads for *some* paths only).
- **Electron** = Chromium + Node server child + optional native mpv; **minimum private WS** will exceed Rust/Tauri sidecar for equivalent UI.
- **Native addon matrix** (`better-sqlite3`, `sharp`, `onnxruntime-node`) — compile/rebuild cost and memory, not fixable by SQL alone.

## Rust / Tauri branch — strengths & weaknesses

| Strengths | Weaknesses |
|-----------|------------|
| Smaller backend RSS, fast trivial handlers | Post-3.3.0 master SQL/perf commits still **pending** in Rust |
| No V8; predictable threading for CPU work | Filter/visual duplicate clustering **blocks** Tokio workers (no Node-style filter worker) |
| Side-by-side migration, same Vue SPA | **Plugins**: no `remountPluginMainsAfterInstall` — Node child plugins not executed |
| Release binary + bundled SQLite | Operational maturity: separate profile dir, port defaults, packaging path |

## Unverified / out of scope this session

- **1M** row fixture (resource/time; extrapolate from 100k + `seed-media-fixture` EXPLAIN).
- **Import**, thumbnail generation, **FFmpeg/ffprobe** hot paths, NAS/WebDAV pools.
- **Desktop shell** cold start (Electron vs Tauri) — see methodology in [BENCHMARKS.md](./BENCHMARKS.md); not executed end-to-end here.
- **Concurrent load @ 64** clients, soak / leak tests.
- **Feature-complete** libraries (tags, meta, FTS, CLIP embeddings populated).

## Where to read next

- [ARCHITECTURE.md](./ARCHITECTURE.md) — process model, DB, IPC
- [FEATURE_PARITY.md](./FEATURE_PARITY.md) — endpoints & product surface
- [FINDINGS.md](./FINDINGS.md) — numbered issues + evidence
- [BENCHMARKS.md](./BENCHMARKS.md) — reproducible numbers
- [OPTIMIZATION_ROADMAP.md](./OPTIMIZATION_ROADMAP.md) — prioritized master work
- [MIGRATION_ASSESSMENT.md](./MIGRATION_ASSESSMENT.md) — Rust/Tauri decision guide