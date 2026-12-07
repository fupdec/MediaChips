# Performance audit manifest

Generated: 2026-12-07 (audit session). No production code or user libraries were modified.

## Git worktrees

| Branch | Commit | Worktree path |
|--------|--------|----------------|
| `master` | `d146a999d9e7c78e22adcc0fc49f1c4fc07853db` | `/Users/vit/Desktop/work/mediachips-legacy/mediaChips-audit-master` |
| `experimental/rust-backend` | `f93051bcd13636f44fc028433ccc586f3579037e` | `/Users/vit/Desktop/work/mediachips-legacy/mediaChips-audit-rust` |

Upstream: `https://github.com/fupdec/MediaChips` (`git fetch origin master experimental/rust-backend` at audit start).

Primary analysis + deliverables live in the main checkout (`…/mediaChips`) under `docs/performance-audit/` only.

## Application versions

| | master | experimental/rust-backend |
|--|--------|---------------------------|
| `package.json` version | 3.3.0 | 3.3.0 |
| Node (`.nvmrc`) | 22 | 22 |
| `mc-backend` crate | N/A (not shipped on master desktop) | 0.1.0 (`crates/mc-backend/Cargo.toml`) |

### Key backend dependencies (pinned in tree)

**Node (master)** — from `package.json` / lockfile used at audit:

- `better-sqlite3` — native SQLite (Drizzle driver)
- `drizzle-orm` — schema + queries
- `express` 5.x — HTTP
- `sharp` — image resize / visual hash decode path

**Rust (`mc-backend`)** — `crates/mc-backend/Cargo.toml`:

- `axum` 0.8.4, `tokio` 1.47.1, `rusqlite` 0.42.0 (bundled)
- `serde_json` 1.0.145 (`preserve_order`, `raw_value`)
- `image` 0.25.5 (resize), `mozjpeg` (visual-hash parity)

## Benchmark environment

- OS: macOS darwin 27.2.0 (aarch64)
- Hardware: session host (MacBook Pro, local LAN IP observed in server logs)
- `mc-backend`: **release** build (`cargo build --release -p mc-backend` in rust worktree)
- Node server: compiled backend `.backend-build/app/server.js` after `node scripts/ensure-sqlite-tests.mjs`
- FFmpeg/ffprobe: **not** exercised in automated API benchmarks (thin DB fixtures only)
- Fixture tool: `scripts/seed-media-fixture.ts` → `/tmp/mc-audit/media-{1000,10000,100000}.sqlite`

## Raw artifacts

| Path | Description |
|------|-------------|
| `raw/summary-10000.json` | Node vs Rust HTTP + RSS @ 10k media rows |
| `raw/summary-100000.json` | Node vs Rust HTTP + RSS @ 100k media rows |
| `raw/node-10000.json`, `raw/rust-10000.json` | Per-scenario latency (from harness) |
| `/tmp/mc-audit/media-*.sqlite` | Generated fixture DBs (ephemeral) |
| `/tmp/mc-audit-node-*`, `/tmp/mc-audit-rust-*` | Isolated `MEDIA_CHIPS_DATA_DIR` profiles |

## Scripts

| Script | Purpose |
|--------|---------|
| `scripts/setup-audit-profile.mjs` | Copy fixture → isolated profile + `config.json` |
| `scripts/bench-api.mjs` | Latency p50/p95/p99, concurrency 1/4/16 |
| `scripts/run-backend-bench.mjs` | Orchestrate both backends + memory sample |
| `scripts/bench-process.mjs` | RSS via `ps` (macOS) |
| `scripts/compare-routes.mjs` | Rough route surface diff |

Existing project benches (not re-run in full): `scripts/bench-cold-start.mjs`, `scripts/bench-clip-search.mjs`, `scripts/bench-visual-duplicates.mjs`, `api/db/testUtils/seedMediaFixture.ts`, etc.