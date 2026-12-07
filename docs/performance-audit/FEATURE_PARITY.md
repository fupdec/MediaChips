# Feature parity matrix

Legend: **Full** = implemented for typical desktop use · **Partial** = gaps or older SQL/behavior · **Node-only** / **Rust-only** · **N/A** = not applicable to backend shell.

Sources: route files (`api/routes/**`), `crates/mc-backend/src/main.rs`, `docs/rust-backend.md` (post-3.3.0 port table), controller grep for stubs (no `unimplemented!` in Rust controllers).

## Core library API

| Area | Node `master` | Rust `experimental/rust-backend` | Notes |
|------|---------------|-----------------------------------|-------|
| Media CRUD & lists | Full | Full | Rust pending newer filter SQL (see below) |
| Tags / chips / meta | Full | Full | Bulk meta scale bench pending on Rust (`bee4261d`) |
| Filters / saved views | Full | Partial | Master commits `4bf345b9`, `a3ad56d0`, `d146a999` **Pending** on Rust |
| Search / FTS | Full | Partial | Search rank `495093ad` **Pending** on Rust |
| Pagination / sort | Full | Full | Thin fixture uses index `media_media_type_id_idx` |
| Counters / aggregates | Full | Partial | `get-stats` / home health SQL `338eedaa` **Pending**; measured regression @ 100k |
| Trash / soft delete | Full | Full | |
| Change history | Full | Partial | Journal cap `fc0871c9` **Pending** on Rust |

## Media processing

| Area | Node | Rust | Notes |
|------|------|------|-------|
| Thumbnails / storyboard | Full | Full | Not benchmarked here |
| Visual hash / duplicates | Full | Partial | Hamming index `7d8b9182` **Pending** on Rust; Node uses `VisualHammingIndex` |
| CLIP / semantic search | Full | Partial | Resident index `2ad86128` etc. **Pending** on Rust; no clip worker |
| FFmpeg / transcode | Full | Full | Parity-oriented port; integration tests differ |
| File watcher | Full | Full | `notify` crate vs chokidar |

## Sources & network

| Area | Node | Rust | Notes |
|------|------|------|-------|
| NAS / WebDAV / SFTP | Full | Partial | Pool / cool-down `00f6a11d`, `df7b0ce9` **Pending** |
| Cloud drives / accounts | Full | Full | Large surface in `main.rs` |
| Source catalog / offline | Full | Full | |
| Copy discovery / originals | Full | Full | |
| Jellyfin / Plex / Emby / Stash | Full (plugin + API) | Full (native Rust) | Rust does not run Node plugin `mainEntry` |
| Remote processing | Full | Full | |

## Desktop integration

| Area | Node Electron | Rust Tauri |
|------|---------------|------------|
| Video player (native mpv) | Full | Partial / HTTP-focused |
| File drop | Full | Full (`tauriFileDrop.ts`) |
| Tray / auto-update | Full | Partial (Tauri updater path) |
| Multiple windows / shell | Full | Partial |

## Plugins

| Capability | Node | Rust |
|------------|------|------|
| List / install / uninstall zips | Full | Full |
| Run plugin Node `mainEntry` | Full | **Node-only** |
| Official importers as Rust services | N/A | Full |

## DB & ops

| Area | Node | Rust |
|------|------|------|
| Drizzle migrations | Full | Full (bundled SQL) |
| Schema repair / FTS ensure | Full | Full (routes `/api/db/*`) |
| Backups (zip) | Full | Full (`zip` crate) |
| Library reset | Full | Full |

## Auth & security

| Area | Node | Rust |
|------|------|------|
| LAN password | Full | Full |
| OAuth (drive) | Full | Full |
| Pro / trial gating | Full | Full (`services/pro_access.rs`) |

## Route surface oddities

- **RelatedMedia**: referenced in Rust `main.rs`; no dedicated `api/routes/RelatedMedia.routes.ts` on master (related media may be exposed via other controllers).
- **Case sensitivity**: Rust wraps routes with canonical case middleware (`main.rs` ~1518).

## Fair comparison warning

Do **not** treat Rust as faster for workloads where Rust is **Partial** above — especially visual duplicate candidate search, CLIP index rebuilds, custom-field filters, and NAS connection pooling. The HTTP benchmarks in this audit use **thin** media rows (minimal joins/tags).