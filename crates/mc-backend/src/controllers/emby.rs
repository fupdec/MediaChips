//! Emby controller — a faithful port of `api/routes/Emby.routes.ts` +
//! `packages/plugin-emby/src/server/ImportFromEmby.controller.ts`, which reuses
//! the Jellyfin controller (`ImportFromJellyfin.controller.ts`) with an
//! `emby:` oldId prefix. Emby speaks the Jellyfin-compatible MediaBrowser API.
//!
//!   POST /api/emby/listLibraries (validated) -> { ok, libraries } | 400 { ok, error }
//!   POST /api/emby/streamImport (validated)  -> NDJSON import stream
//!
//! `Emby.routes.js` wires ONLY `listLibraries` + `streamImport` (there is NO
//! `/api/emby/streamPush` route in Node, even though the reused controller
//! exposes `streamPushToJellyfin`), so we mirror that exactly.
//!
//! `listLibraries` ignores `oldIdPrefix`, so it is byte-for-byte identical to the
//! Jellyfin base controller (same `ListEmbyLibrariesRequestSchema =
//! ListJellyfinLibrariesRequestSchema`, same `'Failed to list Jellyfin
//! libraries'` default). `streamImport` is likewise identical except the engine
//! writes `emby:` oldId prefixes (`ImportFromEmbyRequestSchema =
//! ImportFromJellyfinRequestSchema`; every literal message stays `Jellyfin ...`).
//! We therefore delegate to `controllers::jellyfin` rather than duplicate either.

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;

use crate::controllers::media::PathQuery;

/// POST /api/emby/listLibraries — delegates to the Jellyfin base controller.
pub async fn list_libraries(body: Bytes) -> Response {
    crate::controllers::jellyfin::list_libraries(body).await
}

/// POST /api/emby/streamImport — Jellyfin import engine with the `emby:` prefix.
pub async fn stream_import(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    crate::controllers::jellyfin::stream_import_prefixed(q, body, "emby").await
}
