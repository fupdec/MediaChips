# Experimental Rust backend (Tauri + mc-backend)

Branch: `experimental/rust-backend`.

Official MediaChips keeps **Electron + Node** as the default runtime. This branch
vendors the Rust surface from `yosoytresce/mediaChipsRust` so both can run side
by side while Node performance work is ported into `mc-backend`.

## Run

Prerequisites: Node 22 (`.nvmrc`), Rust stable (`rustup`), Xcode CLT on macOS.

```bash
# Default — unchanged
npm run electron
npm run server:dev

# Opt-in Rust desktop shell (builds mc-backend, Vite, Tauri window)
export PATH="$HOME/.cargo/bin:$PATH"
# If Node already owns :12321 / :3000, use free ports and point the SPA at Rust:
MC_API_TARGET=http://localhost:12323 VITE_DEV_SERVER_PORT=3001 \
  npx tauri dev --config src-tauri/tauri.macos.conf.json \
  --config '{"build":{"devUrl":"http://localhost:3001"}}'
```

Tauri host mode uses `~/Library/Application Support/MediaChipsRust` (Windows:
`%APPDATA%\MediaChipsRust`), separate from Electron's `MediaChips` profile.

Backend-only smoke (no UI):

```bash
cargo build --release -p mc-backend
MEDIA_CHIPS_DATA_DIR="$HOME/Library/Application Support/MediaChipsRust" \
  MEDIA_CHIPS_DESKTOP=1 \
  ./target/release/mc-backend
# listens on the port in that profile's config.json (often 12323)
curl -s http://127.0.0.1:12323/api/ping
```

Packaged app: `npm run build && npm run tauri:prep && npm run tauri:build`
(requires release `mc-backend` sidecar + staged resources). Artifacts land in
the same `release/` folder as Electron, under Rust-specific names so the two
do not overwrite each other — e.g. `release/mac-arm64-rust/MediaChips Rust.app`
next to `release/mac-arm64/MediaChips.app`.

## Layout

| Path | Role |
|------|------|
| `crates/mc-backend/` | Rust HTTP API (Axum + rusqlite) |
| `src-tauri/` | Tauri 2 shell; spawns `mc-backend` |
| `scripts/tauri-dev.mjs` | `beforeDevCommand`: build backend + Vite |
| `scripts/tauri-bundle-prep.mjs` | Stage sidecar + resources for `tauri build` |
| `scripts/tauri-build.mjs` | `npm run tauri:build`: package + copy into `release/` |
| `Cargo.toml` | Workspace: `src-tauri` + `crates/*` |

Frontend bridges (`src/services/tauriShell.ts`, `tauriFileDrop.ts`, and small
hooks in Electron UI helpers) are no-ops outside Tauri; Electron paths stay
default.

## Sync model

1. Keep `master` / this branch current for Node + Vue.
2. Pull Rust-only updates from `mediaChipsRust` into `crates/` + `src-tauri/`
   (copy or cherry-pick — avoid merging the whole fork tree).
3. Every Node change under `api/` that Tauri must honour is **ported by hand**
   into `crates/mc-backend` (same process as the fork's `PENDIENTES-ENDPOINTS`).

## Post-3.3.0 Node opts (`origin/master..master`)

Classification of the 37 local commits on official `master` relative to
`Release 3.3.0`. **UI** rows already apply when Tauri loads this branch's SPA.
**Backend** rows need a Rust port (or are partially present from the 3.3.0 sync).

### Already in SPA (UI / Electron shell) — no Rust port required for the gain

| Commit | Summary |
|--------|---------|
| `a2035ad5` | Open search results without waiting for the dialog to close |
| `261bb2ab` | Open a tag page without serial header checks |
| `f5f26bb8` | Paint card thumbnails without a second fetch / black flash |
| `7ab87929` | Cache tag chip titles while a card renders |
| `f08e720f` | Share one selection lookup across rendered cards |
| `4e5b979a` | Refresh edited cards through an id index |
| `7df11a04` | Load the items page and startup catalog in parallel |
| `245413a0` | Remember storyboard grids already found on disk |
| `6c7cfe42` | Skip thumbnail prefetch when the visible window is unchanged |
| `9840c3f5` | Release distant card components while keeping layout |
| `ec6119fc` | Virtualize fixed-height grids; paint viewport first |
| `af5f9b6c` | Drop the gradient under a tag page banner |
| `ae359e02` | Load the changelog lazily *(UI half)* |
| `51e31de2` | Quit for a macOS update with tray hide |
| `47f7c30d` | macOS tray menu over a fullscreen Space |

### Needs Rust port (api / app) — priority order

| Priority | Commit(s) | Topic | Status on this branch |
|----------|-----------|-------|------------------------|
| 1 | `f348607c` | JPEG header short-circuit + resized thumb cache | **Ported** (`jpeg_dimensions`, `resized_image_cache`, `get_file`) |
| 1 | `ae359e02` | SQLite `PRAGMA optimize` + desktop `mmap_size` | **Ported** (`db.rs` on fresh pool connections) |
| 1 | `338eedaa` | Faster preview-health / media count-by-ids SQL | Pending (Node SQL; Rust home health partially older) |
| 2 | `4bf345b9` `a3ad56d0` `d146a999` | Faster custom-field / country / tag-list / date filters | Pending (parity fixtures exist; catch up SQL) |
| 2 | `495093ad` | Rank global search before loading extra fields | Pending |
| 2 | `0652dec2` | Index markers by video and tag | Pending (schema migration already in drizzle; wire Rust loaders) |
| 3 | `34c0529f` `b04c8a17` | File-exist checks vs thumbnail I/O; skip dead drives on backfill | Pending |
| 3 | `00f6a11d` `df7b0ce9` | WebDAV reuse + NAS failure cool-down; SFTP pool for background | **Ported** (`nas_pool`, `nas_unreachable`; browse/playable/stream + `remote_source` wired). Range handoff on same session further polishable (1.4). |
| 3 | `e34c5d6b` | Cache library folder sizes / limit concurrent walks | Pending |
| 4 | `2ad86128` `08d5b124` `e986a7fe` | CLIP resident index, in-place vector cache, auto image tagging | Pending |
| 4 | `7d8b9182` | Hamming-band visual-duplicate candidate index | Pending |
| 4 | `fc0871c9` | Cap change-history journal | Pending |
| 5 | `23a5f6a7` | Cold start: ping before Pro / machine-id | Check parity (`/api/ping` already light in Rust) |
| — | `4acd64f7` `1a2380a7` | Tag media counts / sidebar order in one request | Pending endpoints |
| — | `282be20e` | Exact playback source label | Pending |
| — | `bee4261d` | Scale measurements for bulk meta editing | Pending (bench/fixture) |

Mixed UI+API commits appear in both tables as needed.

## Perf parity work (NAS pool first)

After each backend port, re-run the same isolated harness (clean DB under `/tmp` +
WebDAV connect/browse/import/reimport/playable/range + RSS). Do not use the Girls
library for write benches.

| Item | Topic | Status |
|------|-------|--------|
| 1.1 | Shared SFTP/WebDAV connection pool (idle ~60s, maxIdle 4) | **Done** — `services/nas_pool.rs`, wired in `controllers/nas.rs` |
| 1.2 | Unreachable cool-down (2 fail → 30s fail-fast) | **Done** — `services/nas_unreachable.rs`, used by pooled `openSource` (`remote_source`) and cleared on invalidate |
| 1.3 | Browse/list/stat through pool | **Done** — `pooled_list` / `pooled_stat` |
| 1.4 | Playable → Range/stream on the same session | Partial — stream takes/releases pool; full handoff polish next |
| 1.5 | SFTP/WebDAV pool for background probe/thumbs/hash | **Done** — `remote_source` uses `remember: true` |

Unit tests: `cargo test -p mc-backend nas_pool` / `nas_unreachable`.

## Compare Node vs Rust fairly

- Same library copy (or same file count), not two different profiles.
- Measure **release** `mc-backend`, not `target/debug`.
- Backend-only: RSS of the server process + `/api/ping` and list latency.
- Full app: private working set of the shell + backend + UI process tree.
- NAS/WebDAV: clean `/tmp` profile + the same WebDAV fixture for Node and Rust.
