# Benchmarks — methodology & results

## Goals

1. Same SQLite bytes for Node and Rust.
2. Release `mc-backend`, compiled Node backend.
3. Backend-only (no Electron/Tauri UI).
4. Record raw JSON for reproduction.

## Fixture generation

```bash
cd mediaChips   # master checkout, Node 22
npx tsx scripts/seed-media-fixture.ts --count 10000 --db /tmp/mc-audit/media-10000.sqlite
npx tsx scripts/seed-media-fixture.ts --count 100000 --db /tmp/mc-audit/media-100000.sqlite
```

Thin rows: image media type, optional synthetic paths, migrated schema, list page uses index `media_media_type_id_idx` (see fixture JSON `explainPage1`).

**Not run:** 1_000_000 rows (time/disk); 1_000 row HTTP summary optional (SQL seed ~10 ms).

## Orchestrated HTTP benchmark

```bash
# Build Rust once
cd mediaChips-audit-rust && cargo build --release -p mc-backend

# Ensure Node native sqlite matches runtime
cd mediaChips && node scripts/ensure-sqlite-tests.mjs && node scripts/compile.mjs backend

node docs/performance-audit/scripts/run-backend-bench.mjs /tmp/mc-audit/media-10000.sqlite
node docs/performance-audit/scripts/run-backend-bench.mjs /tmp/mc-audit/media-100000.sqlite
```

Harness behavior (`scripts/run-backend-bench.mjs`):

- Creates `/tmp/mc-audit-node-<N>` and `/tmp/mc-audit-rust-<N>` profiles (`setup-audit-profile.mjs`).
- Node: `MEDIA_CHIPS_DATA_DIR` → `.backend-build/app/server.js` on config port **12521**.
- Rust: `MEDIA_CHIPS_DATA_DIR` + `MC_BACKEND_PORT=12522`, host mode (`server_host.rs`).
- Waits for `/api/health` + `/api/ping`.
- `bench-api.mjs`: warmup 20, reps 120, concurrency **1, 4, 16** per scenario.
- Samples RSS via `ps` on macOS (`bench-process.mjs`).

### Scenarios

| ID | Method | Path | Workload |
|----|--------|------|----------|
| `ping` | GET | `/api/ping` | Minimal JSON |
| `media-stats` | GET | `/api/Media/get-stats` | Aggregates over library |
| `media-items-page1` | POST | `/api/Media/items` | Page 1, limit 60, sort `createdAt` desc |
| `tag-count` | GET | `/api/Tag/count` | Global tag count |

**Not measured:** import, thumbnails, FFmpeg, WebSocket watcher, background tasks contending, `/api/get-file` resize, video range requests, desktop cold start.

## Results (p50 latency, concurrency=1, ms)

| Library | Endpoint | Node p50 | Rust p50 | Ratio (Node/Rust) |
|---------|----------|----------|----------|-------------------|
| 10k | ping | 0.49 | 0.23 | 2.1× slower |
| 10k | media-stats | 1.46 | 1.03 | 1.4× |
| 10k | media-items-page1 | 2.25 | 1.00 | 2.2× |
| 10k | tag-count | 0.80 | 0.28 | 2.9× |
| 100k | ping | 0.46 | 0.20 | 2.4× |
| 100k | media-stats | **7.45** | **8.76** | **0.85× (Node faster)** |
| 100k | media-items-page1 | 2.72 | 1.18 | 2.3× |
| 100k | tag-count | 0.81 | 0.25 | 3.2× |

Full distributions: `raw/summary-10000.json`, `raw/summary-100000.json`.

### Concurrency (selected)

**POST /api/Media/items` @ 10k rows (p50 ms):

| c | Node | Rust |
|---|------|------|
| 1 | 2.25 | 1.00 |
| 4 | 6.65 | (see raw) |
| 16 | 25.97 | (see raw) |

Node degrades under parallel list requests — consistent with single event loop + shared SQLite connection.

## Memory (RSS, warm, backend only)

| Library rows | Node RSS (MB) | Rust RSS (MB) |
|--------------|---------------|---------------|
| 10k | 148.3 | 29.6 |
| 100k | 221.6 | 106.3 |

Private / shared breakdown not collected (macOS `ps` RSS only). Electron/Chromium not included.

## SQL micro-benchmark (Node only, fixture tool)

From `seed-media-fixture` built-in timings (list page 60 rows):

| Rows | seedMs | listPage1Ms | listDeepPageMs |
|------|--------|-------------|----------------|
| 1k | 10 | ~0 | ~0 |
| 10k | 137 | ~0 | 2 |
| 100k | 1163 | ~0 | 5 |

`bareMediaScan: false` — list page uses index.

## Event loop (Node)

During warm-up, server log recorded:

```text
[event-loop] blocked for up to 487 ms in the last 10 s
```

(`/tmp/mc-bench-node-10000.log` after first heavy `POST /api/Media/items`.)

Rust has **no** equivalent probe (`slow_request_log.rs`).

## Desktop / shell benchmarks

**Planned** (existing scripts, not executed in this audit):

- `scripts/bench-cold-start.mjs` — Electron → API → renderer phases.
- Tauri: manual `npx tauri dev` + same `/api/ping` timeline.

Treat shell comparison as **open** until both are run on the same machine with packaged builds.

## Repro checklist

- [ ] Same commits as [MANIFEST.md](./MANIFEST.md)
- [ ] `ensure-sqlite-tests` for Node ABI
- [ ] Release Rust binary
- [ ] Ports 12521/12522 free
- [ ] Archive `raw/summary-*.json` + server logs from `/tmp/mc-bench-*.log`