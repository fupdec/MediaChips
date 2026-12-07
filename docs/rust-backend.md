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
npm run tauri:dev
# `scripts/tauri-dev.mjs` points Vite's `/api` proxy at the port in the MediaChipsRust
# profile (`~/Library/Application Support/MediaChipsRust/config.json`). If the UI spins
# forever, check that log line matches the mc-backend listen port (e.g. 12324).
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

### Phase 5 — Native mpv (dev vs package)

| Mode | libmpv |
|------|--------|
| Dev (`npm run tauri:dev`) | No packing. Resolve Homebrew (`brew install mpv`) or set `MPV_LIB` / place a Windows DLL under `native/mpv-view/lib/`. |
| Packaged macOS | `tauri:prep` runs `scripts/bundle-libmpv.mjs --no-addon` (same closure as Electron) and stages `.mpv-build/<arch>/` → `<resources>/mpv`. |
| Packaged Windows | Staging lands when a DLL tree exists under `.mpv-build/<arch>/`; until then use `MPV_LIB` for unpackaged runs. |

**GPL note:** libmpv and the libraries it pulls in (FFmpeg, libass, libplacebo, …) are
GPL/LGPL. MediaChips is GPL-3.0 and ships its source; corresponding sources for the
bundled libs: https://github.com/mpv-player/mpv and https://ffmpeg.org. Same note as
[`native/mpv-view/README.md`](../native/mpv-view/README.md) (Licenses) and
[`crates/mc-mpv/README.md`](../crates/mc-mpv/README.md).

## Layout

| Path | Role |
|------|------|
| `crates/mc-backend/` | Rust HTTP API (Axum + rusqlite) |
| `crates/mc-mpv/` | libmpv host (dynamic load; OpenGL render API on macOS, `wid` on Windows); wired into Tauri via `mpv_*` commands + `window.mpvAPI` shim; `npm run spike:mpv-rust` for host-only demo |
| `src-tauri/` | Tauri 2 shell; spawns `mc-backend` |
| `scripts/tauri-dev.mjs` | `beforeDevCommand`: build backend + Vite |
| `scripts/tauri-bundle-prep.mjs` | Stage sidecar + `bundle-resources` (`backend/`) + macOS `bundle-mpv` (`mpv/`) for `tauri build` |
| `scripts/bundle-libmpv.mjs` | Build Homebrew libmpv closure into `.mpv-build/<arch>` (Electron + Tauri) |
| `scripts/tauri-build.mjs` | `npm run tauri:build`: package + copy into `release/` |
| `scripts/rust-api-parity.mjs` | Inventory: Node `api/routes` paths vs Axum `/api` routes (`npm run rust:api-parity`) |
| `Cargo.toml` | Workspace: `src-tauri` + `crates/*` |

Frontend bridges (`src/services/tauriShell.ts`, `tauriMpv.ts`, `tauriFileDrop.ts`, and small
hooks in Electron UI helpers) are no-ops outside Tauri; Electron paths stay
default.

## Sync model

1. Keep `master` / this branch current for Node + Vue.
2. Pull Rust-only updates from `mediaChipsRust` into `crates/` + `src-tauri/`
   (copy or cherry-pick — avoid merging the whole fork tree).
3. Every Node change under `api/` that Tauri must honour is **ported by hand**
   into `crates/mc-backend` (same process as the fork's `PENDIENTES-ENDPOINTS`).
4. Update the **Feature parity matrix** below when a surface lands, regresses, or
   is consciously deferred; Node `api/` + `electron/` stay the source of truth.

## Feature parity matrix

Living tracker for **daily desktop use** (library, copies, NAS/cloud, search, meta,
background work, tray/chrome) — not only performance. Perf-specific follow-ups stay
in [Post-3.3.0 Node opts](#post-330-node-opts-originmastermaster) and
[Perf parity work](#perf-parity-work-nas-pool-first).

Status: **Done** · **Partial** · **Missing** · **Deferred** · **SPA** (UI already on
this branch; no Rust port) · **N/A** (Electron-only by design until that phase).

Phases (desktop daily-use track):

| Phase | Scope |
|-------|--------|
| 0 | This matrix + route inventory vs Node (`npm run rust:api-parity`) |
| 1 | Daily-use API blockers (esp. MediaCopies, playable→Range session) |
| 2 | Post-3.3.0 backend perf ports |
| 3 | Deferred behaviour waves (trash FS, zip, importers, AI quality, edge) |
| 4 | Tauri shell parity (menu, updater, navigation guard, openPath; first-run port prompt done) |
| 5 | Native mpv — separate window + Rust host; Electron N-API stays; SPA contract unchanged (**Partial** after spike, **Done** when settings toggle works end-to-end; optional for daily, required for full desktop parity) |
| 6 | Sync process / DoD (every Node `api/` change → matrix row) |

| Area | Node surface | Rust status | Blocker | Phase |
|------|--------------|-------------|---------|-------|
| Core HTTP / health | `/api/ping`, `/api/health`, config, machine-id, db bootstrap | **Done** | — | 1 |
| Media list / filters / thumbs | `api/routes/Media.routes.ts`, filter SQL, thumbs | **Partial** | Post-3.3.0 filter/search/preview-health SQL ported; remaining list edge cases | 2 |
| Media tag counts | `POST /api/Media/numberOfMediaWithTags` | **Missing** | SPA sidebar/tag counts call this; Rust has no batch route (`GET numberOfMediaWithTag` now returns `{count, byMediaType}`) | 2 |
| Media copies (per-item) | `MediaCopies.routes.ts` → `/api/Media/:id/copies`, `/preferred`, `/local`, `/playable`, `/stream`, `/:copyId` (detach) | **Done** | `controllers/media_copies.rs` (nested under `copy_discovery` for fingerprints); remote via `remote_source` / NAS pool / Drive | 1 |
| Media copies (bulk) | `/api/Media/copies-bulk/detach/*` | **Done** | — | 1 |
| Tags / meta / marks / playlists | Tag, Meta, Mark, Playlist, SavedFilter routers | **Partial** | `POST /api/Tag/categoryOrders` missing; trash purge FS side-effects incomplete | 2 / 3A |
| Home / stats | `Home.routes.ts` | **Partial** | Preview-health count-by-ids SQL ported; remaining home caches / widgets | 2 |
| Watched folders / import | `WatchedFolder.routes.ts`, watcher WS | **Partial** | Folder-size cache; darwin `diskutil` risk probe not ported | 2 / 3E |
| NAS / WebDAV / SFTP | `Nas.routes.ts`, remote browse/playable/stream | **Done** | Pool + cool-down; playable→Range same-session handoff (docs 1.4) for NAS routes and MediaCopies stream | 1 |
| Cloud / Drive | `CloudAccounts` / `CloudDrive` / OAuth | **Partial** | Drive destinations in original-ops deferred; OAuth/stream mostly present | 3E |
| Source catalog / copy discovery / originals | `SourceCatalog`, `CopyDiscovery`, `OriginalOperations` | **Partial** | Tied to copies/stream; Drive destination gaps | 1 / 3E |
| Metadata transfer | `MetadataTransfer.routes.ts` | **Done** | — | 1 |
| Background tasks / bulk meta | `BackgroundTasks`, `BulkMeta`, duplicates-on-add | **Partial** | Behavioural edge cases; scale measurements for bulk meta | 2 / 3 |
| Change history | `ChangeHistory.routes.ts` (list / details / restore) | **Partial** | Journal cap (`fc0871c9`) not ported; `GET /storage` + `POST /clear` missing | 2 |
| Gallery / zip get-file | Gallery + `get-file` zip entries | **Partial** | Per-entry zip readers deferred | 3B |
| Scrapers / TMDB / adult plugin APIs | Scraper, TMDB, plugin routes | **Partial** | Network ports best-effort; SFW build flags must stay aligned | 3 |
| Jellyfin / Plex / Emby / Stash import | Matching route modules + import pipelines | **Partial** | DB-mutating import pipelines deferred vs Node | 3C |
| AI / CLIP / faces / visual dup | Task AI, semantic search, face detect, visual hash | **Partial** | Resident CLIP index + backfill counts + Hamming-band candidates + auto image tags ported; faces / suggest float scores remain | 2 / 3D |
| Library reset / backup / compact | LibraryReset, Task backups, compaction | **Partial** | Asset purge on reset; legacy LowDB backup migrate; `compactOnOpen` | 3A / 3E |
| WebSockets | `/watcher`, `/moving` | **Done** | — | 1 |
| File server / thumbs | `get_file`, JPEG short-circuit, resize cache | **Done** | — | 2 |
| Vue SPA (grids, chrome spacing, etc.) | `src/` | **SPA** | Same build in Tauri; Electron-only IPC stays no-op | — |
| Tauri shell chrome | Tray, notifications, progress/badge, drag, mac traffic lights / vibrancy, port prompt | **Partial** | Alternate-port prompt done (main window shows `loading.html` until SPA); remaining: app menu delivery, real updater (tray `checkUpdates` is SPA action only), navigation guard, openPath/reveal parity | 4 |
| Native player | `electron/mpvNative.ts` + N-API addon | **Partial** — approach: separate window + Rust host (`crates/mc-mpv`, `player`/`player-frame`, `mpv_*` + `window.mpvAPI` via `tauriMpv.ts`); Electron N-API stays; SPA contract unchanged. Opt-in `nativePlayer` / `MC_NATIVE_PLAYER=1`; macOS packaging stages libmpv → `<resources>/mpv` (dev: Homebrew / `MPV_LIB`). Mark **Done** when settings toggle works end-to-end (incl. packaged) | Windows DLL packaging; packaged end-to-end settings toggle | 5 |

**Daily-ready bar:** phase 1 closed, no **Missing** rows for Media/Tag/NAS/Cloud/Home/Search, and phase 4 menu/updater/openPath not blocking. **Full desktop parity:** + phases 2–3 (waves A–D) + phase 5.

### Route inventory

```bash
npm run rust:api-parity          # print missing / extra path templates
npm run rust:api-parity -- --json
npm run rust:api-parity -- --fail-on-missing   # exit 1 if Node has unmatched /api paths
```

Compares normalized path templates from `api/routes/**/*.routes.ts` (including nested
mounts like `MediaCopies` under `/api/Media/:id/copies`) to `.route("/api/...")` in
`crates/mc-backend/src/main.rs`. Param names need not match (`:id` vs `{mediaId}` →
`{}`). Catch-all Rust stubs (`{*rest}`) are ignored. **Extra** often includes builtins
registered outside `api/routes` (ping, db bootstrap, get-file, …). Phase 0 goal: empty
missing list, or every missing path consciously listed in the matrix above.

**Current missing ↔ matrix** (`npm run rust:api-parity`, 4 paths — all accounted for):

| Missing path | Matrix area | Status |
|--------------|-------------|--------|
| `/api/Media/numberOfMediaWithTags` | Media tag counts | **Missing** (phase 2) |
| `/api/Tag/categoryOrders` | Tags / meta / marks / playlists | **Missing** endpoint under **Partial** area (phase 2) |
| `/api/change-history/clear` | Change history | **Ported** (`POST /api/change-history/clear`) |
| `/api/change-history/storage` | Change history | **Ported** (`GET /api/change-history/storage`) |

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
| 1 | `338eedaa` | Faster preview-health / media count-by-ids SQL | **Ported** (`count_by_ids_and_media_type` Set-scan; `counts_with_tag` SQL fast path; `numberOfMediaWithTag` returns `{count, byMediaType}`) |
| 2 | `4bf345b9` `a3ad56d0` `d146a999` | Faster custom-field / country / tag-list / date filters | **Ported** (country CROSS JOIN exists; meta single-read / date one-shot; tag meta sort JOIN; filter short-circuit + parse index) |
| 2 | `495093ad` | Rank global search before loading extra fields | **Ported** (`WITH matches AS MATERIALIZED` + `create_global_search_matcher`) |
| 2 | `0652dec2` | Index markers by video and tag | **Ported** (`schema_repair` creates `marks_media_id_time_idx` / `marks_tag_id_idx`; drizzle migration already present) |
| 3 | `34c0529f` `b04c8a17` | File-exist checks vs thumbnail I/O; skip dead drives on backfill | **Ported** (`volume_root`, volume-root TTL cache in `check_files_exist`, `is_media_volume_responsive`; `ensureMediaMetadataBulk` skips unresponsive drives) |
| 3 | `00f6a11d` `df7b0ce9` | WebDAV reuse + NAS failure cool-down; SFTP pool for background | **Ported** (`nas_pool`, `nas_unreachable`; browse/playable/stream + `remote_source`; MediaCopies Range holds the pooled session — 1.4). |
| 3 | `e34c5d6b` | Cache library folder sizes / limit concurrent walks | **Ported** (`directory_size_cache`; `getDatabaseSizes` walks through TTL + concurrency-2 cache; invalidate on delete/compact/clear/import) |
| 4 | `2ad86128` `08d5b124` `e986a7fe` | CLIP resident index, in-place vector cache, auto image tagging | **Ported** (`clip_search_runner` / `clip_search_index` / `clip_backfill_counts`; `automatic_image_tags` + background worker + schema_repair 0054) |
| 4 | `7d8b9182` | Hamming-band visual-duplicate candidate index | **Ported** (`visual_hamming_index`; strong + weak paths in `visual_hash`) |
| 4 | `fc0871c9` | Cap change-history journal | **Ported** (`change_history_retention`; `GET /storage` + `POST /clear`; background prune) |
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
| 1.4 | Playable → Range/stream on the same session | **Done** — NAS stream + MediaCopies stream take the idle pooled session, re-stat, `read_kept`, release when the body ends |
| 1.5 | SFTP/WebDAV pool for background probe/thumbs/hash | **Done** — `remote_source` uses `remember: true` |

Unit tests: `cargo test -p mc-backend nas_pool` / `nas_unreachable` / `playable_range_handoff`.

## Compare Node vs Rust fairly

- Same library copy (or same file count), not two different profiles.
- Measure **release** `mc-backend`, not `target/debug`.
- Backend-only: RSS of the server process + `/api/ping` and list latency.
- Full app: private working set of the shell + backend + UI process tree.
- NAS/WebDAV: clean `/tmp` profile + the same WebDAV fixture for Node and Rust.
