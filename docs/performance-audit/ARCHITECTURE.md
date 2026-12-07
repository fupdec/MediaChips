# Architecture comparison

## End-to-end desktop stack

```text
Electron (master)                         Tauri (experimental/rust-backend)
─────────────────                         ─────────────────────────────────
electron/runMain.ts                       src-tauri/src/main.rs → lib.rs
    └─ spawn Node (ELECTRON_RUN_AS_NODE)      └─ spawn mc-backend sidecar
         app/server.js                           MEDIA_CHIPS_DATA_DIR / port
              Express 5 + api/*                    Axum + crates/mc-backend/*
    └─ Chromium renderer (Vue 3)            └─ WebView (same Vue 3 build)
    └─ native mpv addon (player)            └─ player parity via HTTP/transcode (no mpv addon in tree)
```

| Layer | Node / Electron | Rust / Tauri |
|-------|-----------------|--------------|
| UI | `src/` Vue 3 + Vite | Same SPA; `tauriShell.ts` / `tauriFileDrop.ts` bridge |
| API process | Child Node running `app/server.js` | `mc-backend` binary (`crates/mc-backend/src/main.rs`) |
| Default API port | 12321 (`app/server/ports.ts`) | 12322 default; host mode reads `config.json` |
| Data dir | `~/Library/Application Support/MediaChips` | `MediaChipsRust` (separate profile) |
| IPC | `electron/preload.ts`, bridge to server URL | Tauri commands + localhost HTTP |

References:

- Node phased boot: `app/server.ts` (ping/config before `registerApiRoutes`, ~lines 67–230).
- Rust boot: `crates/mc-backend/src/main.rs` lines 45–86 (`server_host::init_from_env`, `runtime::init_active_db_from_env`).
- Tauri sidecar: `src-tauri/src/backend.rs` (spawn, `MEDIA_CHIPS_DATA_DIR`, wait for `/api/ping`).

## HTTP routing

**Node:** modular registrars — `app/server/registerRoutes.ts` → `api/routes/*.routes.ts`, each mounts e.g. `app.use('/api/Media', router)` (`api/routes/Media.routes.ts` line 124).

**Rust:** monolithic Axum router in `crates/mc-backend/src/main.rs` (~479 explicit routes, lines 88–1480+).

Surface-area check: **≥51** `app.use('/api/…')` groups under `api/routes/**` on master; Rust registers the same product areas (Media, Task, nas, stash, copy-discovery, etc.). Builtin routes on Node (`app/server/builtinRoutes.ts`, `getFileRoutes.ts`) have Rust counterparts (`controllers/get_file.rs`, `controllers/video.rs`).

## Database access

| Concern | Node | Rust |
|---------|------|------|
| Driver | `better-sqlite3` + Drizzle (`api/db/client.ts`) | `rusqlite` (`crates/mc-backend/src/db.rs`) |
| Connections | One long-lived RW connection per process | Pool (reuse on `DbConn` drop), same pragmas on checkout |
| Migrations | Drizzle SQL in `api/db/migrations-drizzle/` | Bundled SQL + bootstrap routes (`migrations.rs`, `/api/db/migrate`) |
| Custom SQL functions | `registerTextFunctions`, `registerMediaGroupByFunctions` | `services/text_functions.rs`, group-by SQL builders |
| Change history | Global middleware `withChangeOperation` (`registerRoutes.ts` ~199–202) | Per-mutation `with_change_operation` |

Pragmas (WAL, mmap, cache): `api/db/pragmas.ts` vs `db.rs` `open_rw` (lines 106–177).

## Concurrency model

**Node**

- Main thread: Express handlers, much of Drizzle, sync `fs` / SQLite unless worker offloaded.
- `worker_threads`: filter items (`api/services/filterItemsWorkerRunner.ts`, threshold **500**), visual duplicates, clip search (`api/workers/clipSearchWorker.ts`).
- libuv pool: `UV_THREADPOOL_SIZE=16` in Electron server child (`electron/serverProcess.ts`).
- Observability: `startEventLoopLagMonitor` in `app/server/slowRequestLog.ts` lines 75–99.

**Rust**

- Tokio multi-thread runtime (`#[tokio::main]` in `main.rs`).
- `filter_items` runs synchronously on worker threads / blocking pool (`services/filter_items.rs`) — **no** 500-item worker threshold.
- CPU-heavy transcode planning: `spawn_blocking` in `controllers/video.rs` (~line 195).
- No global event-loop lag metric (`slow_request_log.rs` lines 11–13).

## Caching & invalidation

| Cache | Node | Rust |
|-------|------|------|
| Resized `/api/get-file` | `api/services/resizedImageCache.ts` | `services/resized_image_cache.rs` |
| JPEG dimensions fast path | `api/services/jpegDimensions` | `services/jpeg_dimensions.rs` |
| Media-derived invalidation | Broad (`api/services/mediaCacheInvalidation.ts`) | Narrower (`services/media_cache_invalidation.rs`) |

## File / media pipeline

- Thumbnails & storyboards: background tasks (`api/services/backgroundTasks.ts`) on Node; Rust controllers under `controllers/tasks_*` + services (`image_thumbs_generation.rs`, etc.).
- FFmpeg/ffprobe: `api/utils/ffmpeg.ts` (Node); Rust invokes processes via `tokio::process` in transcode/preview services.
- Video streaming: Node `builtinRoutes` + transcode manager; Rust `controllers/video.rs` + `services/transcode.rs` (stream chunks via `tokio-util`).

## Security & auth

Both implement LAN password, OAuth drive routes, auth middleware. Node: `app/server/auth.ts`. Rust: `controllers/auth.rs`, `services/lan_access.rs`.

## Plugins

- Node: zip install + **Node `mainEntry` child** (`api/services/pluginMainRuntime.ts`, SFW adult plugin).
- Rust: install/uninstall on disk only; integrations compiled in (`services/stash.rs`, `jellyfin.rs`, …); **no** dynamic Node plugin process (`controllers/plugin.rs` documents omitted remount).

Official stance: [docs/rust-backend.md](../../mediaChips-audit-rust/docs/rust-backend.md) — Electron+Node remains default; Rust is side-by-side migration.