//! MediaChips Rust backend — migration foundation (Part 2).
//!
//! HTTP server that will progressively take over the endpoints currently served
//! by the Node/Express backend under `api/`. It listens on port 12322 by
//! default (the Node backend uses 12321) so both can run side by side during
//! the migration. Override with the `MC_BACKEND_PORT` environment variable.
//!
//! Current surface:
//!   GET /                    — banner
//!   GET /api/health          — liveness probe
//!   GET /api/db/discover?dir=<app_storage>  — list library databases
//!   GET /api/db/info?path=<db.sqlite>        — read-only shape of one database

mod bootstrap;
mod controllers;
mod db;
mod http;
mod legacy_upgrades;
mod migrations;
mod paths;
mod repositories;
mod runtime;
mod schema_repair;
mod search_fts;
mod seed;
mod services;
mod timestamps;
mod validation;

use std::net::SocketAddr;
use std::path::Path;

use axum::{
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

const DEFAULT_PORT: u16 = 12322;

#[tokio::main]
async fn main() {
    {
        use tracing_subscriber::layer::SubscriberExt;
        use tracing_subscriber::util::SubscriberInitExt;
        tracing_subscriber::registry()
            .with(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| "mc_backend=info,tower_http=info".into()),
            )
            .with(tracing_subscriber::fmt::layer())
            // `initAppLog('server')`: mirror into `<dataDir>/logs/server.log`.
            .with(services::app_log::FileLogLayer)
            .init();
    }
    services::app_log::attach_from_env();

    // Bind the single active library for the live app ("cableado"), if
    // MC_DB_PATH is set. Side-by-side migration mode is unaffected when unset.
    runtime::init_active_db_from_env();
    // Host mode (MEDIA_CHIPS_DATA_DIR without MC_DB_PATH): Node's
    // initializeServerConfig + active-library bootstrap.
    let host_port = services::server_host::init_from_env();
    if !services::server_host::is_host_mode() {
        services::lan_access::init_standalone();
    }
    // initializeProAccess(config, configPath, media count of the active library).
    services::pro_access::initialize(services::pro_access::active_library_count());
    // `authService.applyPendingPasswordReset(true)` on the active library.
    if let Some(db_path) = runtime::active_db().filter(|_| services::server_host::is_host_mode()) {
        if let Ok(conn) = db::open_rw(&db_path) {
            services::auth::apply_pending_password_reset(&conn, true);
        }
    }
    // `startCopyDiscoveryAutomation()`: durable automatic requests → jobs.
    controllers::copy_discovery::start_automation();

    let port: u16 = std::env::var("MC_BACKEND_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(host_port)
        .unwrap_or(DEFAULT_PORT);

    let app = Router::new()
        .route("/watcher", get(controllers::websockets::ws_watcher))
        .route("/moving", get(controllers::websockets::ws_moving))
        .route("/api/health", get(health))
        .route("/api/ping", get(api_ping))
        .route("/api/config", get(api_config))
        .route("/api/Task/getConfig", get(api_config))
        .route("/api/getMachineId", get(get_machine_id))
        .route("/api/update-config", post(api_update_config))
        .route("/api/switch-database", post(api_switch_database))
        .route("/api/Task/getMachineId", get(get_machine_id))
        .route("/api/clear-cache", get(clear_cache))
        .route("/api/logs", get(services::app_log::get_logs))
        .route("/api/logs/download", get(services::app_log::download_logs))
        .route("/api/remote-playback-speed/{id}", get(services::remote_playback_speed::get_speed))
        .route("/api/db/discover", get(db_discover))
        .route("/api/db/info", get(db_info))
        .route("/api/db/migration-hashes", get(migration_hashes))
        .route("/api/db/migration-status", get(migration_status))
        .route("/api/db/migrate", post(db_migrate))
        .route("/api/db/schema-repair", post(db_schema_repair))
        .route("/api/db/ensure-fts", post(db_ensure_fts))
        .route("/api/db/seed-defaults", post(db_seed_defaults))
        .route("/api/db/legacy-upgrades", post(db_legacy_upgrades))
        .route("/api/db/bootstrap", post(db_bootstrap))
        // --- data API (migration part 3) ---
        .route(
            "/api/MediaType",
            post(controllers::media_type::create).get(controllers::media_type::find_all),
        )
        .route(
            "/api/MediaType/{id}",
            get(controllers::media_type::find_one)
                .put(controllers::media_type::update)
                .delete(controllers::media_type::delete_one),
        )
        .route(
            "/api/PageSetting",
            get(controllers::page_setting::find_one)
                .post(controllers::page_setting::create)
                .put(controllers::page_setting::update),
        )
        .route(
            "/api/PageSetting/find",
            post(controllers::page_setting::find),
        )
        .route(
            "/api/Tab",
            post(controllers::tab::create).get(controllers::tab::find_all),
        )
        .route(
            "/api/Tab/{id}",
            put(controllers::tab::update).delete(controllers::tab::delete_one),
        )
        .route(
            "/api/MetaSetting/{id}",
            get(controllers::meta_setting::find_one).put(controllers::meta_setting::update),
        )
        .route(
            "/api/PinnedMeta",
            post(controllers::pinned_meta::create)
                .get(controllers::pinned_meta::find_all)
                .put(controllers::pinned_meta::update),
        )
        .route(
            "/api/PinnedMeta/{id}",
            axum::routing::delete(controllers::pinned_meta::delete_one),
        )
        .route(
            "/api/MetaInMediaType",
            post(controllers::meta_in_media_type::create)
                .get(controllers::meta_in_media_type::find_all)
                .put(controllers::meta_in_media_type::update)
                .delete(controllers::meta_in_media_type::delete_one),
        )
        .route(
            "/api/VideoMetadata/{id}",
            get(controllers::video_metadata::find_one).put(controllers::video_metadata::update),
        )
        .route(
            "/api/RelatedMedia",
            post(controllers::related_media::create)
                .delete(controllers::related_media::delete_one),
        )
        .route(
            "/api/RelatedMedia/{id}",
            get(controllers::related_media::find_all),
        )
        .route(
            "/api/RelatedTags",
            post(controllers::related_tags::create)
                .delete(controllers::related_tags::delete_one),
        )
        .route(
            "/api/RelatedTags/{id}",
            get(controllers::related_tags::find_all),
        )
        .route(
            "/api/MediaInPlaylists",
            post(controllers::media_in_playlists::create)
                .delete(controllers::media_in_playlists::delete_one),
        )
        .route(
            "/api/MediaInPlaylists/update",
            post(controllers::media_in_playlists::update),
        )
        .route(
            "/api/MediaInPlaylists/{id}",
            get(controllers::media_in_playlists::find_all),
        )
        .route(
            "/api/ValuesInMedia",
            post(controllers::values_in_media::create)
                .get(controllers::values_in_media::find_all),
        )
        .route(
            "/api/ValuesInMedia/delete",
            post(controllers::values_in_media::delete_one),
        )
        .route(
            "/api/ValuesInMedia/{id}",
            axum::routing::delete(controllers::values_in_media::delete_all_by_media_id),
        )
        .route(
            "/api/ValuesInTag",
            post(controllers::values_in_tag::create)
                .get(controllers::values_in_tag::find_all),
        )
        .route(
            "/api/ValuesInTag/delete",
            post(controllers::values_in_tag::delete_one),
        )
        .route(
            "/api/ValuesInTag/{id}",
            axum::routing::delete(controllers::values_in_tag::delete_all_by_tag_id),
        )
        .route(
            "/api/TagsInTag",
            post(controllers::tags_in_tag::bulk_create)
                .get(controllers::tags_in_tag::find_all),
        )
        .route(
            "/api/TagsInTag/createOne",
            post(controllers::tags_in_tag::create),
        )
        .route(
            "/api/TagsInTag/deleteAllTagsByMetaId",
            post(controllers::tags_in_tag::delete_all_tags_by_meta_id),
        )
        .route(
            "/api/TagsInTag/deleteFromTag",
            post(controllers::tags_in_tag::delete_from_tag),
        )
        .route(
            "/api/TagsInTag/{id}",
            axum::routing::delete(controllers::tags_in_tag::delete_one),
        )
        .route(
            "/api/TagsInMedia",
            post(controllers::tags_in_media::bulk_create)
                .get(controllers::tags_in_media::find_all),
        )
        .route(
            "/api/TagsInMedia/createOne",
            post(controllers::tags_in_media::create),
        )
        .route(
            "/api/TagsInMedia/deleteFromMedia",
            post(controllers::tags_in_media::delete_from_media),
        )
        .route(
            "/api/TagsInMedia/deleteAllTagsByMetaId",
            post(controllers::tags_in_media::delete_all_tags_by_meta_id),
        )
        .route(
            "/api/TagsInMedia/{id}",
            axum::routing::delete(controllers::tags_in_media::delete_one),
        )
        .route(
            "/api/TagsInFolder",
            post(controllers::tags_in_folder::bulk_create)
                .get(controllers::tags_in_folder::find_all),
        )
        .route(
            "/api/TagsInFolder/createOne",
            post(controllers::tags_in_folder::create),
        )
        .route(
            "/api/TagsInFolder/list",
            get(controllers::tags_in_folder::list_all),
        )
        .route(
            "/api/TagsInFolder/byPaths",
            post(controllers::tags_in_folder::find_by_paths),
        )
        .route(
            "/api/TagsInFolder/clearAll",
            post(controllers::tags_in_folder::clear_all),
        )
        .route(
            "/api/TagsInFolder/deleteFromFolder",
            post(controllers::tags_in_folder::delete_from_folder),
        )
        .route(
            "/api/TagsInFolder/deleteAllTagsByMetaId",
            post(controllers::tags_in_folder::delete_all_tags_by_meta_id),
        )
        .route(
            "/api/TagsInFolder/replaceForMeta",
            post(controllers::tags_in_folder::replace_for_meta),
        )
        .route(
            "/api/TagsInFolder/remapPaths",
            post(controllers::tags_in_folder::remap_paths),
        )
        .route(
            "/api/TagsInFilterRow",
            get(controllers::tags_in_filter_row::find_all),
        )
        .route(
            "/api/FilterRowsInSavedFilter",
            get(controllers::filter_rows_in_saved_filter::find_all),
        )
        .route(
            "/api/FilterRow",
            post(controllers::filter_row::create),
        )
        .route(
            "/api/FilterRow/{id}",
            get(controllers::filter_row::find_one)
                .put(controllers::filter_row::update)
                .delete(controllers::filter_row::delete_one),
        )
        .route(
            "/api/SavedFilter",
            post(controllers::saved_filter::create),
        )
        .route(
            "/api/SavedFilter/findAll",
            post(controllers::saved_filter::find_all),
        )
        .route(
            "/api/SavedFilter/trash",
            get(controllers::saved_filter::list_trash),
        )
        .route(
            "/api/SavedFilter/trash/restore",
            post(controllers::saved_filter::restore_trash),
        )
        .route(
            "/api/SavedFilter/trash/purge",
            post(controllers::saved_filter::purge_trash),
        )
        .route(
            "/api/SavedFilter/trash/purgeExpired",
            post(controllers::saved_filter::purge_expired_trash),
        )
        .route(
            "/api/SavedFilter/findAllHydrated",
            post(controllers::saved_filter::find_all_hydrated),
        )
        .route(
            "/api/SavedFilter/findOrCreateHydrated",
            post(controllers::saved_filter::find_or_create_hydrated),
        )
        .route(
            "/api/SavedFilter/dynamicPlaylists/basic",
            get(controllers::saved_filter::dynamic_playlists_basic),
        )
        .route(
            "/api/SavedFilter/dynamicPlaylists",
            get(controllers::saved_filter::dynamic_playlists_summary),
        )
        .route(
            "/api/SavedFilter/{id}/summary",
            get(controllers::saved_filter::get_playlist_summary),
        )
        .route(
            "/api/SavedFilter/{id}/media",
            get(controllers::saved_filter::get_playlist_media),
        )
        .route(
            "/api/SavedFilter/{id}",
            get(controllers::saved_filter::find_one)
                .put(controllers::saved_filter::update)
                .delete(controllers::saved_filter::delete_one),
        )
        .route(
            "/api/Playlist",
            post(controllers::playlist::create).get(controllers::playlist::find_all),
        )
        .route(
            "/api/Playlist/summary",
            get(controllers::playlist::find_summary),
        )
        .route(
            "/api/Playlist/trash",
            get(controllers::playlist::list_trash),
        )
        .route(
            "/api/Playlist/trash/restore",
            post(controllers::playlist::restore_trash),
        )
        .route(
            "/api/Playlist/trash/purge",
            post(controllers::playlist::purge_trash),
        )
        .route(
            "/api/Playlist/trash/purgeExpired",
            post(controllers::playlist::purge_expired_trash),
        )
        .route(
            "/api/Playlist/{id}",
            put(controllers::playlist::update).delete(controllers::playlist::delete_one),
        )
        .route(
            "/api/MediaTypesInWatchedFolders",
            get(controllers::media_types_in_watched_folders::find_all),
        )
        .route(
            "/api/Tag",
            get(controllers::tag::get_all).post(controllers::tag::create),
        )
        .route("/api/Tag/count", get(controllers::tag::get_count))
        .route("/api/Tag/items", post(controllers::tag::get_all_for_items))
        .route("/api/Tag/thumbs", post(controllers::tag::get_thumbs))
        .route("/api/Tag/duplicate", post(controllers::tag::duplicate))
        .route("/api/Tag/merge", post(controllers::tag::merge))
        .route(
            "/api/Tag/moveToCategory",
            post(controllers::tag::move_to_category),
        )
        .route("/api/Tag/deleteOne", post(controllers::tag::delete_one))
        .route("/api/Tag/trash", get(controllers::tag::list_trash))
        .route(
            "/api/Tag/trash/restore",
            post(controllers::tag::restore_trash),
        )
        .route("/api/Tag/trash/purge", post(controllers::tag::purge_trash))
        .route(
            "/api/Tag/trash/purgeExpired",
            post(controllers::tag::purge_expired_trash),
        )
        .route("/api/Tag/sortedIds", post(controllers::tag_covers::sorted_ids))
        .route(
            "/api/Tag/openverse/search",
            get(controllers::tag_covers::openverse_search),
        )
        .route("/api/Tag/{id}/images", get(controllers::tag_covers::list_slots))
        .route(
            "/api/Tag/{id}/images/{slot}",
            put(controllers::tag_covers::set_slot).delete(controllers::tag_covers::clear_slot),
        )
        .route(
            "/api/Tag/{id}/photos/openverse",
            post(controllers::tag_covers::openverse_import),
        )
        .route(
            "/api/Tag/{id}/cooccurring",
            get(controllers::tag::get_cooccurring),
        )
        .route(
            "/api/Tag/{id}/photos",
            get(controllers::tag_photos::list).post(controllers::tag_photos::add),
        )
        .route(
            "/api/Tag/{id}/photos/from-library",
            post(controllers::tag_photos::from_library),
        )
        .route(
            "/api/Tag/{id}/photos/reorder",
            post(controllers::tag_photos::reorder),
        )
        .route(
            "/api/Tag/{id}/photos/{photoId}",
            put(controllers::tag_photos::update).delete(controllers::tag_photos::delete),
        )
        .route(
            "/api/Tag/{id}/assignmentCounts",
            get(controllers::tag::get_assignment_counts),
        )
        .route(
            "/api/Tag/{id}",
            get(controllers::tag::find_one).put(controllers::tag::update),
        )
        .route(
            "/api/Meta",
            get(controllers::meta::find_all).post(controllers::meta::create),
        )
        .route(
            "/api/Meta/mergeCategories",
            post(controllers::meta::merge_categories),
        )
        .route(
            "/api/Meta/duplicate",
            post(controllers::meta::duplicate),
        )
        .route("/api/Meta/latest", post(controllers::meta::find_latest))
        .route(
            "/api/Meta/exportChipRecipe",
            post(controllers::meta::export_recipe),
        )
        .route(
            "/api/Meta/previewChipRecipe",
            post(controllers::meta::preview_recipe),
        )
        .route(
            "/api/Meta/importChipRecipe",
            post(controllers::meta::import_recipe),
        )
        .route(
            "/api/Meta/chipRecipeCatalog",
            get(controllers::meta::chip_recipe_catalog),
        )
        .route(
            "/api/Meta/chipRecipeCatalogFile",
            get(controllers::meta::chip_recipe_catalog_file),
        )
        .route(
            "/api/Meta/{id}",
            get(controllers::meta::find_one)
                .put(controllers::meta::update)
                .delete(controllers::meta::delete_one),
        )
        .route(
            "/api/bulk-meta/apply",
            post(controllers::bulk_meta::apply),
        )
        .route(
            "/api/Mark",
            post(controllers::mark::create).get(controllers::mark::find_all),
        )
        .route(
            "/api/Mark/video/{id}",
            get(controllers::mark::find_all_for_video),
        )
        .route("/api/Mark/clips", post(controllers::mark::get_clips))
        .route("/api/Mark/items", post(controllers::mark::get_items))
        .route(
            "/api/Mark/filter-metas",
            get(controllers::mark::get_filter_metas),
        )
        .route(
            "/api/Mark/by-path",
            post(controllers::mark::find_chapters_by_path),
        )
        .route("/api/Mark/trash", get(controllers::mark::list_trash))
        .route(
            "/api/Mark/trash/restore",
            post(controllers::mark::restore_trash),
        )
        .route(
            "/api/Mark/trash/purge",
            post(controllers::mark::purge_trash),
        )
        .route(
            "/api/Mark/trash/purgeExpired",
            post(controllers::mark::purge_expired_trash),
        )
        .route(
            "/api/Mark/{id}",
            put(controllers::mark::update_one).delete(controllers::mark::delete_one),
        )
        .route("/api/Media/get-stats", get(controllers::media::get_stats))
        .route(
            "/api/Media/basics",
            post(controllers::media::get_basics_by_ids),
        )
        .route(
            "/api/Media/similarByVisual",
            post(controllers::media::similar_by_visual),
        )
        .route(
            "/api/Media/suggestTagsFromSimilar",
            post(controllers::media::suggest_tags_from_similar),
        )
        .route(
            "/api/Media/similarByClip",
            post(controllers::media::similar_by_clip),
        )
        .route(
            "/api/Media/similarHybrid",
            post(controllers::media::similar_hybrid),
        )
        .route(
            "/api/Media/semanticSearch",
            post(controllers::media::semantic_search),
        )
        .route(
            "/api/Media/folderBrowse",
            post(controllers::media::folder_browse),
        )
        .route(
            "/api/Media/duplicateGroups",
            post(controllers::media::duplicate_groups),
        )
        .route("/api/Media/thumbs", post(controllers::media::get_thumbs))
        .route("/api/Media/items", post(controllers::media::get_all))
        .route("/api/Media/ids", post(controllers::media::get_filtered_ids))
        .route(
            "/api/Media/numberOfMediaWithTag",
            get(controllers::media::number_of_media_with_tag),
        )
        .route(
            "/api/Media/updatePath",
            post(controllers::media::update_path),
        )
        .route("/api/background-tasks", get(controllers::background_tasks::list))
        .route("/api/background-tasks/", get(controllers::background_tasks::list))
        .route(
            "/api/background-tasks/heavy-leases",
            post(controllers::background_tasks::acquire_lease),
        )
        .route(
            "/api/background-tasks/heavy-leases/{token}/renew",
            post(controllers::background_tasks::renew_lease),
        )
        .route(
            "/api/background-tasks/heavy-leases/{token}",
            delete(controllers::background_tasks::release_lease),
        )
        .route("/api/duplicates-on-add/events", get(controllers::duplicates_on_add::events))
        .route("/api/duplicates-on-add/pause", post(controllers::duplicates_on_add::pause))
        .route("/api/duplicates-on-add/resume", post(controllers::duplicates_on_add::resume))
        .route("/api/duplicates-on-add/skip", post(controllers::duplicates_on_add::skip))
        .route("/api/Media/trash", get(controllers::media::list_trash))
        .route(
            "/api/Media/trash/restore",
            post(controllers::media::restore_trash),
        )
        .route(
            "/api/Media/trash/purge",
            post(controllers::media::purge_trash),
        )
        .route(
            "/api/Media/trash/purgeExpired",
            post(controllers::media::purge_expired_trash),
        )
        .route(
            "/api/Media/deleteOne",
            post(controllers::media::delete_one),
        )
        .route("/api/Media/merge", post(controllers::media::merge))
        .route("/api/Media/similarMarkerMoments", post(controllers::media_marker_moments::similar_marker_moments))
        .route("/api/Media/{id}/copies", get(controllers::copy_discovery::media_copies::list))
        .route("/api/Media/{id}/copies/preferred", put(controllers::copy_discovery::media_copies::prefer))
        .route("/api/Media/{id}/copies/local", post(controllers::copy_discovery::media_copies::attach_local))
        .route("/api/Media/{id}/copies/playable", get(controllers::copy_discovery::media_copies::playable))
        .route("/api/Media/{id}/copies/stream", get(controllers::copy_discovery::media_copies::stream))
        .route("/api/Media/{id}/copies/{copyId}", delete(controllers::copy_discovery::media_copies::detach_copy))
        .route("/api/Media/copies-bulk/detach/preview", post(controllers::media_copies_bulk::preview))
        .route("/api/Media/copies-bulk/detach/apply", post(controllers::media_copies_bulk::apply))
        .route("/api/source-catalog/roots", get(controllers::source_catalog::roots).post(controllers::source_catalog::save_root_handler).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog/roots/{id}", delete(controllers::source_catalog::delete_root).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog/roots/{id}/refresh", post(controllers::source_catalog::refresh).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog/jobs", get(controllers::source_catalog::jobs).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog/jobs/{id}", get(controllers::source_catalog::job).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog/jobs/{id}/cancel", post(controllers::source_catalog::cancel).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog/cache", get(controllers::source_catalog::get_cache).put(controllers::source_catalog::put_cache).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog/media/{id}/offline", get(controllers::source_catalog::offline_status_handler).post(controllers::source_catalog::save_offline).delete(controllers::source_catalog::remove_offline).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog/media/{id}/offline/stream", get(controllers::source_catalog::stream_offline).fallback(controllers::source_catalog::not_found))
        .route("/api/source-catalog", axum::routing::any(controllers::source_catalog::not_found))
        .route("/api/source-catalog/{*rest}", axum::routing::any(controllers::source_catalog::not_found))
        .route("/api/copy-discovery/jobs", get(controllers::copy_discovery::list_jobs).post(controllers::copy_discovery::create_job).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/jobs/history", delete(controllers::copy_discovery::clear_jobs_history).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/activity", get(controllers::copy_discovery::get_activity).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/jobs/{id}", get(controllers::copy_discovery::get_job).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/jobs/{id}/pause", post(controllers::copy_discovery::pause_job).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/jobs/{id}/resume", post(controllers::copy_discovery::resume_job).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/jobs/{id}/cancel", post(controllers::copy_discovery::cancel_job).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/jobs/{id}/retry", post(controllers::copy_discovery::retry_job).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/jobs/{id}/items/{item_id}/choose", post(controllers::copy_discovery::choose_item).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/jobs/{id}/items/{item_id}/undo", post(controllers::copy_discovery::undo_item).fallback(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery", axum::routing::any(controllers::copy_discovery::not_found))
        .route("/api/copy-discovery/{*rest}", axum::routing::any(controllers::copy_discovery::not_found))
        .route("/api/original-operations/destinations", get(controllers::original_operations::get_destinations).fallback(controllers::original_operations::not_found))
        .route("/api/original-operations/media/{id}", get(controllers::original_operations::get_media).fallback(controllers::original_operations::not_found))
        .route("/api/original-operations/jobs", get(controllers::original_operations::list_jobs).post(controllers::original_operations::create_job).fallback(controllers::original_operations::not_found))
        .route("/api/original-operations/jobs/{id}", get(controllers::original_operations::get_job).fallback(controllers::original_operations::not_found))
        .route("/api/original-operations/jobs/{id}/retry", post(controllers::original_operations::retry_job).fallback(controllers::original_operations::not_found))
        .route("/api/original-operations/jobs/{id}/cancel", post(controllers::original_operations::cancel_job).fallback(controllers::original_operations::not_found))
        .route("/api/original-operations/jobs/{id}/uploads/{item_id}", axum::routing::put(controllers::original_operations::upload_item).fallback(controllers::original_operations::not_found))
        .route("/api/original-operations", axum::routing::any(controllers::original_operations::not_found))
        .route("/api/original-operations/{*rest}", axum::routing::any(controllers::original_operations::not_found))
        .route("/api/metadata-transfer/export", post(controllers::metadata_transfer::export).layer(axum::extract::DefaultBodyLimit::max(100 * 1024 * 1024)).fallback(controllers::metadata_transfer::not_found))
        .route("/api/metadata-transfer/preview", post(controllers::metadata_transfer::preview).layer(axum::extract::DefaultBodyLimit::max(100 * 1024 * 1024)).fallback(controllers::metadata_transfer::not_found))
        .route("/api/metadata-transfer/preview-file", post(controllers::metadata_transfer::preview_file).layer(axum::extract::DefaultBodyLimit::max(100 * 1024 * 1024)).fallback(controllers::metadata_transfer::not_found))
        .route("/api/metadata-transfer/import", post(controllers::metadata_transfer::import).layer(axum::extract::DefaultBodyLimit::max(100 * 1024 * 1024)).fallback(controllers::metadata_transfer::not_found))
        .route("/api/metadata-transfer/sidecars", post(controllers::metadata_transfer::sidecars_handler).layer(axum::extract::DefaultBodyLimit::max(100 * 1024 * 1024)).fallback(controllers::metadata_transfer::not_found))
        .route("/api/metadata-transfer", axum::routing::any(controllers::metadata_transfer::not_found))
        .route("/api/metadata-transfer/{*rest}", axum::routing::any(controllers::metadata_transfer::not_found))
        .route("/api/Task/importModel", post(controllers::model_import::import_model).layer(axum::extract::DefaultBodyLimit::disable()))
        .route("/api/cloud-accounts/media/{mediaId}/frame", post(controllers::cloud_accounts::media_frame))
        .route("/api/cloud-accounts/{id}/files", get(controllers::cloud_accounts::list_files))
        .route("/api/cloud-accounts/{id}/metadata", get(controllers::cloud_accounts::file_metadata))
        .route("/api/cloud-accounts/{id}/stream", get(controllers::cloud_accounts::stream_file))
        .route("/api/cloud-accounts/media/{mediaId}/playable", get(controllers::cloud_accounts::media_playable))
        .route("/api/cloud-accounts/media/{mediaId}/stream", get(controllers::cloud_accounts::media_stream))
        .route("/api/cloud-accounts/{id}/import", post(controllers::cloud_accounts::import_file))
        .route("/api/drive/status", get(controllers::cloud_drive::status))
        .route("/api/drive/configuration", axum::routing::delete(controllers::cloud_drive::remove_configuration).put(controllers::cloud_drive::configure))
        .route("/api/drive/oauth/cancel", post(controllers::cloud_drive::oauth_cancel))
        .route("/api/drive/oauth/logout", post(controllers::cloud_drive::logout))
        .route("/api/drive/media/{id}/frame", post(controllers::cloud_drive::frame))
        .route("/api/drive/oauth/health", get(controllers::cloud_drive::oauth_health))
        .route("/api/drive/oauth/start", get(controllers::cloud_drive::oauth_start))
        .route("/api/drive/oauth/callback", get(controllers::cloud_accounts::oauth_callback))
        .route("/api/drive/oauth/complete", post(controllers::cloud_accounts::oauth_complete))
        .route("/api/drive/import", post(controllers::cloud_drive::import_file))
        .route("/api/drive/folders/{folderId}", get(controllers::cloud_drive::list_folder))
        .route("/api/drive/media/{id}/playable", get(controllers::cloud_drive::playable))
        .route("/api/drive/files/{fileId}/stream", get(controllers::cloud_drive::stream_file))
        .route("/api/nas/image", get(controllers::nas::image))
        .route("/api/nas/connections", get(controllers::nas::connections).post(controllers::nas::create_connection))
        .route("/api/nas/connections/{id}", put(controllers::nas::update_connection).delete(controllers::nas::delete_connection))
        .route("/api/nas/connections/{id}/disconnect", post(controllers::nas::disconnect))
        .route("/api/nas/connections/{id}/files", get(controllers::nas::files))
        .route("/api/nas/connections/{id}/playable", get(controllers::nas::preview_playable))
        .route("/api/nas/connections/{id}/stream", get(controllers::nas::connection_stream).head(controllers::nas::connection_stream))
        .route("/api/nas/import", post(controllers::nas::import))
        .route("/api/nas/import-batch", post(controllers::nas::import_batch))
        .route("/api/nas/media/{id}/playable", get(controllers::nas::media_playable))
        .route("/api/nas/media/{id}/stream", get(controllers::nas::media_stream).head(controllers::nas::media_stream))
        .route("/api/nas/media/{id}/frame", post(controllers::nas::frame))
        .route("/api/remote-processing/limits", get(controllers::remote_processing::limits))
        .route("/api/remote-processing/jobs", get(controllers::remote_processing::jobs).post(controllers::remote_processing::create_job))
        .route("/api/remote-processing/jobs/{id}", get(controllers::remote_processing::get_job).delete(controllers::remote_processing::delete_job))
        .route("/api/remote-processing/jobs/{id}/cancel", post(controllers::remote_processing::cancel_job))
        .route("/api/remote-processing/jobs/{id}/result", get(controllers::remote_processing::job_result))
        .route("/api/cloud-accounts/metadata/hold", post(controllers::cloud_accounts::metadata_hold))
        .route("/api/cloud-accounts/metadata/snapshot", post(controllers::cloud_accounts::metadata_snapshot))
        .route("/api/cloud-accounts/configuration", get(controllers::cloud_accounts::configuration))
        .route("/api/cloud-accounts/managed", post(controllers::cloud_accounts::managed))
        .route("/api/cloud-accounts", get(controllers::cloud_accounts::list_accounts).post(controllers::cloud_accounts::create_account))
        .route("/api/cloud-accounts/{id}/configuration", put(controllers::cloud_accounts::configure_account))
        .route("/api/cloud-accounts/{id}/oauth/start", post(controllers::cloud_accounts::oauth_start))
        .route("/api/cloud-accounts/{id}/oauth/status", get(controllers::cloud_accounts::oauth_status))
        .route("/api/cloud-accounts/{id}/oauth/cancel", post(controllers::cloud_accounts::oauth_cancel))
        .route("/api/cloud-accounts/oauth/callback", get(controllers::cloud_accounts::oauth_callback))
        .route("/api/cloud-accounts/oauth/complete", post(controllers::cloud_accounts::oauth_complete))
        .route("/api/cloud-accounts/{id}", delete(controllers::cloud_accounts::delete_account))
        .route("/api/cloud-accounts/{id}/logout", post(controllers::cloud_accounts::logout_account))
        .route("/api/emby/profiles", get(controllers::media_server_profiles::emby_profiles))
        .route("/api/jellyfin/profiles", get(controllers::media_server_profiles::jellyfin_profiles))
        .route("/api/plex/profiles", get(controllers::media_server_profiles::plex_profiles))
        .route("/api/Media/relink/preview", post(controllers::media_relink::preview))
        .route("/api/Media/relink/apply", post(controllers::media_relink::apply))
        .route("/api/Media/copy-paths", post(controllers::media_ops::copy_paths))
        .route("/api/Media/catalogSources", get(controllers::media_ops::catalog_sources))
        .route("/api/Media/{id}/subtitles", get(controllers::media_ops::subtitles_list))
        .route("/api/Media/{id}/subtitles/{name}", get(controllers::media_ops::subtitles_read))
        .route(
            "/api/Media/duplicateGroupsProgress",
            get(controllers::media_ops::duplicate_groups_progress),
        )
        .route("/api/Media/selection-stats", post(controllers::media_ops::selection_stats))
        .route("/api/Media/deleteMany", post(controllers::media_ops::delete_many))
        .route("/api/Media/deleteJob/start", post(controllers::media_ops::delete_job_start))
        .route("/api/Media/deleteJob/status", post(controllers::media_ops::delete_job_status))
        .route("/api/Media/deleteJob/stop", post(controllers::media_ops::delete_job_stop))
        .route("/api/Media/deleteJob/resume", post(controllers::media_ops::delete_job_resume))
        .route(
            "/api/Media/{id}",
            get(controllers::media::get_one_by_id).put(controllers::media::update),
        )
        .route(
            "/api/LibraryReset/counts",
            get(controllers::library_reset::get_counts),
        )
        .route(
            "/api/LibraryReset/media",
            post(controllers::library_reset::reset_media),
        )
        .route(
            "/api/LibraryReset/tags",
            post(controllers::library_reset::reset_tags),
        )
        .route(
            "/api/WatchedFolder",
            post(controllers::watched_folder::create),
        )
        .route(
            "/api/WatchedFolder/assess",
            post(controllers::watched_folder::assess),
        )
        .route(
            "/api/WatchedFolder/{id}",
            put(controllers::watched_folder::update)
                .delete(controllers::watched_folder::delete_one),
        )
        .route(
            "/api/home/extended-stats",
            get(controllers::home::extended_stats),
        )
        .route(
            "/api/home/health-lite",
            get(controllers::home::health_lite),
        )
        .route("/api/home/health", get(controllers::home::health))
        .route("/api/home/year-recap", get(controllers::home::year_recap))
        .route("/api/home/rediscover", get(controllers::home::rediscover))
        .route("/api/home/nav-counts", get(controllers::home::nav_counts))
        .route("/api/change-history", get(controllers::change_history::list))
        .route("/api/change-history/storage", get(controllers::change_history::storage))
        .route("/api/change-history/clear", post(controllers::change_history::clear))
        .route("/api/change-history/{operation_id}", get(controllers::change_history::details))
        .route("/api/change-history/{operation_id}/restore", post(controllers::change_history::restore))
        .route("/api/Gallery", get(controllers::gallery::list).post(controllers::gallery::create))
        .route("/api/Gallery/sync", post(controllers::gallery::sync))
        .route("/api/Gallery/from-tag", post(controllers::gallery::from_tag))
        .route("/api/Gallery/candidates", get(controllers::gallery::candidates))
        .route("/api/Gallery/{id}", get(controllers::gallery::get_one).put(controllers::gallery::update).delete(controllers::gallery::delete))
        .route("/api/Gallery/{id}/images", get(controllers::gallery::images).post(controllers::gallery::add_images))
        .route("/api/Gallery/{id}/images/remove", post(controllers::gallery::remove_images))
        .route("/api/Gallery/{id}/images/reorder", post(controllers::gallery::reorder_images))
        .route("/api/Gallery/{id}/apply-tags", post(controllers::gallery::apply_tags))
        .route("/api/Gallery/{id}/tags", put(controllers::gallery::set_tags))
        .route(
            "/api/home/chart-stats",
            get(controllers::home::chart_stats),
        )
        .route(
            "/api/home/created-calendar",
            get(controllers::home::created_calendar),
        )
        .route(
            "/api/home/similar",
            get(controllers::home::similar),
        )
        .route(
            "/api/home/markers",
            get(controllers::home::markers),
        )
        .route(
            "/api/home/media",
            get(controllers::home::media),
        )
        .route(
            "/api/home/tag-spotlight",
            get(controllers::home::tag_spotlight),
        )
        .route(
            "/api/home/search",
            post(controllers::home::search_global),
        )
        .route(
            "/api/home/search/media",
            post(controllers::home::search_media),
        )
        .route(
            "/api/home/search/tags",
            post(controllers::home::search_tags),
        )
        .route(
            "/api/Setting",
            get(controllers::setting::find_all),
        )
        .route(
            "/api/Setting/{option}",
            get(controllers::setting::find_one).put(controllers::setting::update),
        )
        .route(
            "/api/Plugin",
            get(controllers::plugin::list),
        )
        .route(
            "/api/Plugin/install",
            post(controllers::plugin::install),
        )
        .route(
            "/api/Plugin/uninstall",
            post(controllers::plugin::uninstall),
        )
        .route(
            "/api/Task/checkFileExists",
            post(controllers::task::check_file_exists),
        )
        .route(
            "/api/Task/checkFilesExists",
            post(controllers::task::check_files_exists),
        )
        .route(
            "/api/Task/deleteFile",
            post(controllers::task::delete_file),
        )
        .route(
            "/api/Task/ensureImageDimensions",
            post(controllers::tasks_media::ensure_image_dimensions),
        )
        .route(
            "/api/Task/updateMediaInfo",
            post(controllers::tasks_media::update_media_info),
        )
        .route(
            "/api/Task/ensureMediaMetadataBulk",
            post(controllers::tasks_media::ensure_media_metadata_bulk),
        )
        .route(
            "/api/Task/addMedia",
            post(controllers::tasks_media::add_media),
        )
        .route(
            "/api/Task/addMediaVideo",
            post(controllers::tasks_media::add_media),
        )
        .route(
            "/api/Task/addMediaImage",
            post(controllers::tasks_media::add_media),
        )
        .route(
            "/api/Task/addMediaAudio",
            post(controllers::tasks_media::add_media),
        )
        .route(
            "/api/Task/addMediaText",
            post(controllers::tasks_media::add_media),
        )
        .route(
            "/api/Task/addMediaBulk",
            post(controllers::tasks_media::add_media_bulk),
        )
        .route(
            "/api/Task/createThumbForVideo",
            post(controllers::tasks_video_preview::create_thumb_for_video),
        )
        .route(
            "/api/Task/createThumb",
            post(controllers::tasks_video_preview::create_thumb),
        )
        .route(
            "/api/Task/createMarkThumbForMark",
            post(controllers::tasks_video_preview::create_mark_thumb_for_mark),
        )
        .route(
            "/api/Task/createGrid",
            post(controllers::tasks_video_preview::create_grid),
        )
        .route(
            "/api/Task/createTimeline",
            post(controllers::tasks_video_preview::create_timeline),
        )
        .route(
            "/api/Task/createImage",
            post(controllers::tasks_video_preview::create_image),
        )
        .route(
            "/api/Task/createTestVideoSegment",
            post(controllers::tasks_video_preview::create_test_video_segment),
        )
        .route(
            "/api/Task/trimVideo",
            post(controllers::tasks_video_preview::trim_video),
        )
        .route(
            "/api/Task/trimDeleteOriginal",
            post(controllers::tasks_video_preview::trim_delete_original),
        )
        .route(
            "/api/Task/trim/{jobId}",
            get(controllers::tasks_video_preview::trim_status),
        )
        .route(
            "/api/Task/trim/{jobId}/cancel",
            post(controllers::tasks_video_preview::cancel_trim),
        )
        .route(
            "/api/Task/convertVideos",
            post(controllers::tasks_video_preview::convert_videos),
        )
        .route(
            "/api/Task/conversion/cancel-all",
            post(controllers::tasks_video_preview::cancel_all_conversions),
        )
        .route(
            "/api/Task/conversion/{jobId}",
            get(controllers::tasks_video_preview::conversion_status),
        )
        .route(
            "/api/Task/conversion/{jobId}/cancel",
            post(controllers::tasks_video_preview::cancel_conversion),
        )
        .route(
            "/api/Task/renameFile",
            post(controllers::task::rename_file),
        )
        .route(
            "/api/Task/openInExternalPlayer",
            post(controllers::task::open_in_external_player),
        )
        .route(
            "/api/Task/searchMediaByPath",
            post(controllers::task::search_media_by_path),
        )
        .route(
            "/api/Task/updateMediaMultiple",
            post(controllers::task::update_media_multiple),
        )
        .route(
            "/api/Task/getMostPopularWordsFromMedia",
            post(controllers::task::get_most_popular_words_from_media),
        )
        .route(
            "/api/Task/getFolderSize",
            post(controllers::tasks_fs::get_folder_size),
        )
        .route(
            "/api/Task/getDatabaseSizes",
            post(controllers::tasks_fs::get_database_sizes),
        )
        .route(
            "/api/Task/compactDatabase",
            post(controllers::tasks_fs::compact_database),
        )
        .route(
            "/api/Task/deleteDb",
            post(controllers::tasks_fs::delete_db),
        )
        .route(
            "/api/Task/duplicateDb",
            post(controllers::tasks_fs::duplicate_db),
        )
        .route(
            "/api/Task/clearData",
            post(controllers::tasks_fs::clear_data),
        )
        .route(
            "/api/Task/streamMergeLibrary",
            post(controllers::tasks_fs::stream_merge_library),
        )
        .route(
            "/api/Task/getFileList",
            post(controllers::tasks_fs::get_file_list),
        )
        .route(
            "/api/Task/openPath",
            post(controllers::tasks_fs::open_path),
        )
        .route(
            "/api/Task/checkDataForMigrateFromLowDb",
            post(controllers::tasks_lowdb::check_data_for_migrate_from_lowdb),
        )
        .route(
            "/api/Task/cleanLowDb",
            post(controllers::tasks_lowdb::clean_data_lowdb),
        )
        .route(
            "/api/Task/createBackupLowDb",
            post(controllers::tasks_lowdb::create_backup_lowdb),
        )
        .route(
            "/api/Task/migrateFromLowDb",
            post(controllers::tasks_lowdb::migrate_from_lowdb_route),
        )
        .route(
            "/api/Task/contentHashBackfillStatus",
            get(controllers::tasks_maintenance::content_hash_backfill_status),
        )
        .route(
            "/api/Task/oshashBackfillStatus",
            get(controllers::tasks_maintenance::oshash_backfill_status),
        )
        .route(
            "/api/Task/clipEmbeddingBackfillStatus",
            get(controllers::tasks_maintenance::clip_embedding_backfill_status),
        )
        .route(
            "/api/Task/visualSearchQuickSample",
            get(controllers::tasks_maintenance::visual_search_quick_sample),
        )
        .route(
            "/api/Task/streamClipEmbeddingBackfill",
            post(controllers::tasks_maintenance::stream_clip_embedding_backfill),
        )
        .route(
            "/api/Task/faceModelStatus",
            get(controllers::tasks_faces::face_model_status),
        )
        .route(
            "/api/Task/downloadFaceModel",
            post(controllers::tasks_faces::download_face_model),
        )
        .route(
            "/api/Task/faceEmbedModelStatus",
            get(controllers::tasks_faces::face_embed_model_status),
        )
        .route(
            "/api/Task/downloadFaceEmbedModel",
            post(controllers::tasks_faces::download_face_embed_model),
        )
        .route(
            "/api/Task/localAiStatus",
            get(controllers::tasks_local_ai::local_ai_status),
        )
        .route(
            "/api/Task/setLocalAiEnabled",
            post(controllers::tasks_local_ai::set_local_ai_enabled),
        )
        .route(
            "/api/Task/downloadLocalAi",
            post(controllers::tasks_local_ai::download_local_ai),
        )
        .route(
            "/api/Task/deleteLocalAi",
            post(controllers::tasks_local_ai::delete_local_ai),
        )
        .route(
            "/api/Task/localAiChat",
            post(controllers::tasks_local_ai::local_ai_chat),
        )
        .route(
            "/api/Task/suggestTagsFromPaths",
            get(controllers::tasks_tagging::suggest_tags_from_paths_get).post(controllers::tasks_tagging::suggest_tags_from_paths_post),
        )
        .route(
            "/api/Task/parsePathTags",
            post(controllers::tasks_tagging::parse_path_tags),
        )
        .route(
            "/api/Task/parseLibraryTagsStatus",
            get(controllers::tasks_tagging::parse_library_tags_status),
        )
        .route(
            "/api/Task/streamParseLibraryTagsPreview",
            post(controllers::tasks_tagging::stream_parse_library_tags_preview),
        )
        .route(
            "/api/Task/applyParseLibraryTags",
            post(controllers::tasks_tagging::apply_parse_library_tags),
        )
        .route("/api/Task/parserStatus", get(controllers::tasks_tagging::parser_status))
        .route("/api/Task/downloadParserModel", post(controllers::tasks_tagging::download_parser_model))
        .route("/api/Task/clipModelStatus", get(controllers::tasks_tagging::clip_model_status))
        .route("/api/Task/downloadClipModel", post(controllers::tasks_tagging::download_clip_model))
        .route(
            "/api/Task/tagImageAiUpscaleStatus",
            get(controllers::tasks_tag_upscale::tag_image_ai_upscale_status),
        )
        .route(
            "/api/Task/streamTagImageAiUpscale",
            post(controllers::tasks_tag_upscale::stream_tag_image_ai_upscale),
        )
        .route(
            "/api/Task/autoChapterGenerationStatus",
            get(controllers::tasks_auto_chapters::auto_chapter_generation_status),
        )
        .route(
            "/api/Task/generateAutoChapters",
            post(controllers::tasks_auto_chapters::generate_auto_chapters),
        )
        .route(
            "/api/Task/streamAutoChapterGeneration",
            post(controllers::tasks_auto_chapters::stream_auto_chapter_generation),
        )
        .route(
            "/api/Task/localAiTools",
            get(controllers::tasks_local_ai::local_ai_tools),
        )
        .route(
            "/api/Task/faceDetectionStatus",
            get(controllers::tasks_faces::face_detection_status),
        )
        .route(
            "/api/Task/faceMatchStatus",
            get(controllers::tasks_faces::face_match_status),
        )
        .route(
            "/api/Task/facesForMedia",
            get(controllers::tasks_faces::faces_for_media),
        )
        .route(
            "/api/Task/matchFacesForMedia",
            post(controllers::tasks_faces::match_faces_for_media),
        )
        .route(
            "/api/Task/assignFacePerformer",
            post(controllers::tasks_faces::assign_face_performer),
        )
        .route(
            "/api/Task/clearFacePerformer",
            post(controllers::tasks_faces::clear_face_performer),
        )
        .route(
            "/api/Task/streamFaceMatching",
            post(controllers::tasks_faces::stream_face_matching),
        )
        .route(
            "/api/Task/detectFacesForMedia",
            post(controllers::tasks_faces::detect_faces_for_media),
        )
        .route(
            "/api/Task/enrollmentQualityForTag",
            get(controllers::tasks_faces::enrollment_quality_for_tag),
        )
        .route(
            "/api/Task/enrollTagFaces",
            post(controllers::tasks_faces::enroll_tag_faces_for_tag),
        )
        .route(
            "/api/Task/streamEnrollmentQualityReport",
            post(controllers::tasks_faces::stream_enrollment_quality_report),
        )
        .route(
            "/api/Task/streamFaceDetection",
            post(controllers::tasks_faces::stream_face_detection),
        )
        .route(
            "/api/Task/streamFaceEnrollment",
            post(controllers::tasks_faces::stream_face_enrollment),
        )
        .route(
            "/api/Task/visualHashBackfillStatus",
            get(controllers::tasks_maintenance::visual_hash_backfill_status),
        )
        .route(
            "/api/Task/streamVisualHashBackfill",
            post(controllers::tasks_maintenance::stream_visual_hash_backfill),
        )
        .route(
            "/api/Task/fingerprintBackfillStatus",
            get(controllers::tasks_maintenance::fingerprint_backfill_status),
        )
        .route(
            "/api/Task/videoCodecBackfillStatus",
            get(controllers::tasks_maintenance::video_codec_backfill_status),
        )
        .route(
            "/api/Task/mediaCreatedBackfillStatus",
            get(controllers::tasks_maintenance::media_created_backfill_status),
        )
        .route(
            "/api/Task/streamContentHashBackfill",
            post(controllers::tasks_maintenance::stream_content_hash_backfill),
        )
        .route(
            "/api/Task/streamOshashBackfill",
            post(controllers::tasks_maintenance::stream_oshash_backfill),
        )
        .route(
            "/api/Task/streamFingerprintBackfill",
            post(controllers::tasks_maintenance::stream_fingerprint_backfill),
        )
        .route(
            "/api/Task/streamVideoCodecBackfill",
            post(controllers::tasks_maintenance::stream_video_codec_backfill),
        )
        .route(
            "/api/Task/streamMediaCreatedBackfill",
            post(controllers::tasks_maintenance::stream_media_created_backfill),
        )
        .route(
            "/api/Task/videoImagesGenerationStatus",
            get(controllers::tasks_maintenance::video_images_generation_status),
        )
        .route(
            "/api/Task/streamVideoImagesGeneration",
            post(controllers::tasks_maintenance::stream_video_images_generation),
        )
        .route(
            "/api/Task/imageThumbsGenerationStatus",
            get(controllers::tasks_maintenance::image_thumbs_generation_status),
        )
        .route(
            "/api/Task/streamImageThumbsGeneration",
            post(controllers::tasks_maintenance::stream_image_thumbs_generation),
        )
        .route(
            "/api/Task/exportMarkClips",
            post(controllers::tasks_maintenance::export_mark_clips),
        )
        .route(
            "/api/Task/missingMediaStatus",
            get(controllers::tasks_maintenance::missing_media_status),
        )
        .route(
            "/api/Task/streamFindMissingMedia",
            post(controllers::tasks_maintenance::stream_find_missing_media),
        )
        .route(
            "/api/Task/relinkMissingMedia",
            post(controllers::tasks_maintenance::relink_missing_media),
        )
        .route(
            "/api/Task/streamScanFolderDuplicates",
            post(controllers::tasks_maintenance::stream_scan_folder_duplicates),
        )
        .route(
            "/api/TasksBackups/createBackup",
            get(controllers::tasks_backups::create_backup),
        )
        .route(
            "/api/TasksBackups/restoreBackup",
            post(controllers::tasks_backups::restore_backup),
        )
        .route(
            "/api/TasksBackups/getBackups",
            get(controllers::tasks_backups::get_backups),
        )
        .route(
            "/api/TasksBackups/deleteBackup",
            post(controllers::tasks_backups::delete_backup),
        )
        .route(
            "/api/TasksBackups/importBackup",
            post(controllers::tasks_backups::import_backup),
        )
        .route(
            "/api/TasksBackups/exportBackup",
            post(controllers::tasks_backups::export_backup),
        )
        .route(
            "/api/tmdb/status",
            get(controllers::tmdb::status),
        )
        .route(
            "/api/tmdb/search",
            post(controllers::tmdb::search),
        )
        .route(
            "/api/tmdb/movie/{id}",
            get(controllers::tmdb::movie),
        )
        .route(
            "/api/tmdb/title/{mediaType}/{id}",
            get(controllers::tmdb::title),
        )
        .route(
            "/api/tmdb/find/imdb/{imdbId}",
            get(controllers::tmdb::find_imdb),
        )
        .route(
            "/api/tmdb/person/search",
            post(controllers::tmdb::search_people),
        )
        .route(
            "/api/tmdb/person/{id}",
            get(controllers::tmdb::person),
        )
        .route(
            "/api/emby/listLibraries",
            post(controllers::emby::list_libraries),
        )
        .route(
            "/api/emby/streamImport",
            post(controllers::emby::stream_import),
        )
        .route(
            "/api/jellyfin/listLibraries",
            post(controllers::jellyfin::list_libraries),
        )
        .route(
            "/api/jellyfin/streamImport",
            post(controllers::jellyfin::stream_import),
        )
        .route(
            "/api/jellyfin/streamPush",
            post(controllers::jellyfin::stream_push),
        )
        .route(
            "/api/plex/listLibraries",
            post(controllers::plex::list_libraries),
        )
        .route(
            "/api/plex/streamImport",
            post(controllers::plex::stream_import),
        )
        .route(
            "/api/stash/streamImport",
            post(controllers::stash::stream_import),
        )
        .route(
            "/api/stash/streamPush",
            post(controllers::stash::stream_push),
        )
        .route(
            "/api/scraper/performers",
            get(controllers::scraper::search_performers),
        )
        .route(
            "/api/scraper/scenes/status",
            get(controllers::scraper::status),
        )
        .route(
            "/api/scraper/scenes/search",
            post(controllers::scraper::search_scenes),
        )
        .route(
            "/api/scraper/scenes/match",
            post(controllers::scraper::match_scenes),
        )
        .route(
            "/api/scraper/scenes/match-batch",
            post(controllers::scraper::match_scenes_batch),
        )
        .route(
            "/api/scraper/scenes/identifications",
            post(controllers::scraper::record_identifications),
        )
        .route(
            "/api/scraper/scenes/unidentified",
            get(controllers::scraper::get_unidentified),
        )
        .route(
            "/api/scraper/scenes/identification-stats",
            get(controllers::scraper::get_identification_stats),
        )
        .route(
            "/api/scraper/scenes/markers",
            post(controllers::scraper::get_scene_markers),
        )
        .route(
            "/api/scraper/scenes/markers/apply",
            post(controllers::scraper::apply_scene_markers),
        )
        .route(
            "/api/scraper/camgirlfinder/search",
            post(controllers::scraper::search_cam_girl_finder),
        )
        .route("/api/web-video/import", post(controllers::web_video::import))
        .route(
            "/api/web-video/{id}/frame",
            post(controllers::web_video::frame).layer(axum::extract::DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
        .route("/api/web-video/{id}/playable", get(controllers::web_video::playable))
        .route("/api/web-video/{id}/stream", get(controllers::web_video::stream))
        .route(
            "/api/browse/listDirectory",
            post(controllers::browse::list_directory),
        )
        .route("/api/browse/places", get(controllers::browse::places))
        .route("/api/media-roots", get(controllers::browse::media_roots))
        .route(
            "/api/browse/deleteEntries",
            post(controllers::browse::delete_entries),
        )
        .route(
            "/api/browse/copyEntries",
            post(controllers::browse::copy_entries),
        )
        .route(
            "/api/browse/moveEntries",
            post(controllers::browse::move_entries),
        )
        .route(
            "/api/browse/createFolder",
            post(controllers::browse::create_folder),
        )
        .route(
            "/api/browse/createFile",
            post(controllers::browse::create_file),
        )
        .route(
            "/api/browse/renameEntry",
            post(controllers::browse::rename_entry),
        )
        .route(
            "/api/auth/status",
            get(controllers::auth::status),
        )
        .route(
            "/api/auth/login",
            post(controllers::auth::login),
        )
        .route(
            "/api/auth/logout",
            post(controllers::auth::logout),
        )
        // --- video streaming + transcode (migration part 4) ---
        // Direct byte-range streaming is ported in full; the ffmpeg transcode
        // layer is deferred, so the transcode routes answer exactly as the Node
        // builtin routes do when no transcodeManager is present.
        .route(
            "/api/video/{id}/playable",
            get(controllers::video::playable),
        )
        .route(
            "/api/transcode/streams",
            delete(controllers::video::stop_all_streams),
        )
        .route(
            "/api/video/{id}/transcode/stream",
            get(controllers::video::transcode_stream).delete(controllers::video::stop_stream),
        )
        .route(
            "/api/video/{id}/transcode/status",
            get(controllers::video::transcode_status),
        )
        .route(
            "/api/transcode/cache",
            get(controllers::video::cache_stats).delete(controllers::video::clear_cache),
        )
        .route("/api/video/{id}", get(controllers::video::stream))
        // --- built-in filesystem resolution endpoints (migration part 4) ---
        // Resolve a stored media path against the active library on disk; these
        // read only runtime state (no DB connection), so they sit outside the
        // auth gate like the video routes.
        .route("/api/check-file", post(controllers::files::check_file))
        .route("/api/check-files", post(controllers::files::check_files))
        .route("/api/resolve-path", post(controllers::files::resolve_path))
        // Image/thumb serving (+ viewer resize + virtual-zip entries). Like the
        // routes above it resolves against the active library with no DB
        // connection, so it also sits outside the auth gate.
        .route(
            "/api/get-file",
            get(controllers::get_file::get)
                .head(controllers::get_file::head)
                .post(controllers::get_file::post),
        )
        // Port of setupStaticApp: built SPA (dist/) + history fallback for
        // every unmatched route (`/` included).
        .fallback(services::static_app::fallback)
        // registerRemotePlaybackSpeed: byte counter for `?playbackTransfer=` streams.
        .layer(axum::middleware::from_fn(services::remote_playback_speed::track))
        // invalidateMediaDerivedCaches after every successful API write.
        .layer(axum::middleware::from_fn(services::media_cache_invalidation::after_write))
        // Global auth gate (port of app.use(createAuthMiddleware)); CORS stays
        // outermost so preflight is handled before the gate.
        // Port of the block half of libraryMaintenanceMiddleware: a library
        // written by a newer build answers 503 (runs after the auth gate).
        // Lease + 409 `library_restoring` half of libraryMaintenanceMiddleware
        // (runs after the 503 block check).
        .layer(axum::middleware::from_fn(services::library_maintenance::maintenance_gate))
        .layer(axum::middleware::from_fn(services::library_compat::block_gate))
        // createProFeatureMiddleware: 403 `pro_required` (runs right after the auth gate).
        .layer(axum::middleware::from_fn(services::pro_access::pro_gate))
        .layer(axum::middleware::from_fn(controllers::auth::auth_gate))
        // Live-app library injector: rewrites /api/* to carry the bound
        // library path + write-gate token. Layered AFTER the auth gate so it
        // runs BEFORE it (the gate also reads ?path=). No-op unless a library
        // is bound via MC_DB_PATH (side-by-side migration mode).
        .layer(axum::middleware::from_fn(runtime::inject_library))
        // Port of createCorsMiddleware (origin gate driven by allowLanAccess).
        .layer(axum::middleware::from_fn(services::lan_access::cors_gate))
        // Port of createSlowRequestLogger: first app.use in Node, so outermost
        // here (still inside routing, so MatchedPath is available).
        .layer(axum::middleware::from_fn(services::slow_request_log::track));
    // Express routes case-insensitively (`/api/media/items` hits the
    // `/api/Media/items` handler). `Router::layer` runs after routing, so the
    // rewrite wraps the whole router as an outer fallback service.
    let app = Router::new()
        .fallback_service(app)
        .layer(axum::middleware::from_fn(runtime::canonical_route_case));

    services::duplicates_on_add::spawn_worker();
    services::remote_fingerprint_background::spawn_worker();
    services::cloud_metadata_backfill::spawn_worker();
    services::nas_media_assets::spawn_worker();
    services::video_dimensions_reprobe::spawn_worker();
    services::automatic_image_tags_background::spawn_worker();
    controllers::source_catalog::spawn_worker();
    serve_with_rebind(app, port).await;
}

/// Bind `addr`, retrying briefly while a just-closed listener releases it.
async fn bind_with_retry(addr: SocketAddr, attempts: u32) -> std::io::Result<tokio::net::TcpListener> {
    let mut last = None;
    for i in 0..attempts.max(1) {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => return Ok(l),
            Err(e) => {
                last = Some(e);
                if i + 1 < attempts {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }
    }
    Err(last.unwrap())
}

/// `startServer` + `restartNetworkListener`: serve on `getBindHost()` (host
/// mode; loopback otherwise) and, when `applyLanAccessChange` asks for it,
/// close the listener (no new connections; open ones — WebSockets included —
/// keep running) and bind again on the configured host/port.
async fn serve_with_rebind(app: Router, initial_port: u16) {
    use std::net::{IpAddr, Ipv4Addr};
    let host_mode = services::server_host::is_host_mode();
    let bind_host = || if host_mode { services::lan_access::bind_host() } else { IpAddr::V4(Ipv4Addr::LOCALHOST) };

    let addr = SocketAddr::new(bind_host(), initial_port);
    let mut listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            // Desktop shell detects the early exit + still-busy port and re-opens
            // the alternate-port prompt (Electron askForAlternatePort after EADDRINUSE).
            tracing::error!("mc-backend could not bind {addr}: address already in use");
            std::process::exit(98);
        }
        Err(e) => panic!("mc-backend could not bind {addr}: {e}"),
    };
    let mut current = addr;
    let shutdown = tokio_util::sync::CancellationToken::new();

    loop {
        let actual = listener.local_addr().map(|a| a.port()).unwrap_or(current.port());
        services::lan_access::set_listen_port(actual);
        tracing::info!("mc-backend listening on http://{}:{actual}", current.ip());

        let stop = shutdown.child_token();
        let stop_serve = stop.clone();
        // Node's http server sets TCP_NODELAY on every socket; without it a
        // response split across writes waits on Nagle + delayed ACK, which
        // adds ~10 ms to short-lived (Connection: close) requests.
        let tcp = axum::serve::ListenerExt::tap_io(listener, |stream: &mut tokio::net::TcpStream| {
            let _ = stream.set_nodelay(true);
        });
        let serve = axum::serve(tcp, app.clone().into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(async move { stop_serve.cancelled().await });
        let server = tokio::spawn(async move { serve.await });

        tokio::select! {
            _ = shutdown_signal() => {
                shutdown.cancel();
                let _ = server.await;
                return;
            }
            _ = services::lan_access::rebind_requested() => {}
        }

        // restartNetworkListener: close (stop accepting), then attach anew.
        stop.cancel();
        let port = if host_mode { services::server_host::configured_listen_port() } else { current.port() };
        let next = SocketAddr::new(bind_host(), port);
        listener = match bind_with_retry(next, 100).await {
            Ok(l) => {
                current = next;
                l
            }
            Err(e) => {
                tracing::error!("mc-backend could not rebind {next}: {e}; restoring {current}");
                match bind_with_retry(current, 100).await {
                    Ok(l) => l,
                    Err(e) => panic!("mc-backend lost its listener ({current}): {e}"),
                }
            }
        };
        if host_mode {
            let actual = listener.local_addr().map(|a| a.port()).unwrap_or(current.port());
            services::server_host::write_runtime_config(actual);
        }
        // The closed server keeps draining its open connections in the background.
        drop(server);
    }
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "engine": "rust",
        "crate": "mc-backend",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

/// App version reported to the SPA: the root package.json version, like Node.
const APP_VERSION: &str = env!("MC_APP_VERSION");

fn current_port() -> u16 {
    if let Some(p) = services::lan_access::listen_port() {
        return p;
    }
    std::env::var("MC_BACKEND_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

/// Port of `/api/ping` (`app/server/pingRoute.ts`): a liveness beacon the SPA
/// polls. Shape `{ pong, ip, port, message }`.
async fn api_ping() -> Response {
    Json(json!({
        "pong": runtime::now_ms(),
        "ip": "localhost",
        "port": current_port(),
        "message": "Server is online",
    }))
    .into_response()
}

/// Port of `/api/config` (`app/server/configRoute.ts`) — the SPA boot payload.
/// Derives the active database identity from the bound library (`MC_DB_PATH`);
/// serves a minimal, migration-faithful shape (all fields optional per
/// `ServerConfigSchema`). Also wired to `/api/Task/getConfig` (the SPA fallback).
async fn api_config(headers: axum::http::HeaderMap) -> Response {
    if services::server_host::is_host_mode() {
        return Json(services::server_host::config_payload(&headers, APP_VERSION)).into_response();
    }
    let port = current_port();
    let (active_id, db_folder) = runtime::active_db_identity()
        .map(|(id, folder)| (Some(id), folder))
        .unwrap_or((None, String::new()));

    let databases = match &active_id {
        Some(id) => json!([{
            "id": id,
            "name": "Default",
            "active": true,
        }]),
        None => json!([]),
    };
    let active_database = match &active_id {
        Some(id) => json!({ "id": id, "name": "Default", "active": true }),
        None => Value::Null,
    };

    Json(json!({
        "ip": "localhost",
        "ips": [],
        "hostname": "localhost",
        "port": port,
        "appVersion": APP_VERSION,
        "path": db_folder,
        "databases": databases,
        "activeDatabase": active_database,
        "libraryBlock": services::library_compat::library_block_json(),
        "serverInfo": {
            "webUrl": format!("http://localhost:{port}"),
            "apiUrl": format!("http://localhost:{port}/api"),
            "wsUrl": format!("ws://localhost:{port}"),
        },
        "allowLanAccess": false,
        "allowLanAccessEnvLocked": false,
        "registration": "",
        "onboardingCompleted": "1",
        "onboardingPaused": "0",
    }))
    .into_response()
}

/// `POST /api/update-config` (`builtinRoutes.ts`). A non-JSON body is `{}`
/// (express.json leaves `req.body` empty).
async fn api_update_config(body: axum::body::Bytes) -> Response {
    let v: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
    // The library list may change (a library removed or replaced): drop pooled
    // handles so none keeps an old file open.
    db::close_idle_connections();
    services::server_host::update_config(v)
}

/// `POST /api/switch-database` (`builtinRoutes.ts` + `databaseManager.ts`).
async fn api_switch_database(body: axum::body::Bytes) -> Response {
    let v: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
    tokio::task::spawn_blocking(move || {
        let res = services::server_host::switch_database(v);
        // Release the previous library's pooled handles.
        db::close_idle_connections();
        res
    })
    .await
        .unwrap_or_else(|e| {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "Failed to switch database", "details": e.to_string() })))
                .into_response()
        })
}

/// `GET /api/getMachineId` — stable per-machine id (SHA-256 hex of the platform
/// GUID), matching `node-machine-id`. Plain-text body on success; Node's
/// `500 { message }` on failure.
async fn get_machine_id() -> Response {
    match runtime::machine_id() {
        Some(id) => (StatusCode::OK, id).into_response(),
        None => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "message": "Failed to get machine id" })),
        )
            .into_response(),
    }
}

/// `GET /api/clear-cache` — PWA escape hatch for phones stuck on a cached shell.
/// Served under `/api/` (past the service-worker navigate fallback) with
/// no-store headers; the inline script unregisters SWs, clears caches, and
/// reopens the app. Byte-for-byte the Node page.
async fn clear_cache() -> Response {
    const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8"/>
  <meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"/>
  <meta name="theme-color" content="#9875c6"/>
  <title>MediaChips — clear cache</title>
  <style>
    body{font-family:system-ui,sans-serif;margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px;background:#f5f3fa;color:#2c2940;text-align:center}
    .card{max-width:26rem;padding:1.5rem;border-radius:16px;background:#fff;box-shadow:0 8px 28px rgba(80,70,140,.12)}
    h1{font-size:1.15rem;margin:0 0 .5rem}
    p{margin:0 0 1rem;color:#5c5870;font-size:.92rem;line-height:1.4}
    button{appearance:none;border:0;border-radius:999px;padding:.7rem 1.2rem;background:#9875c6;color:#fff;font:inherit;font-weight:600}
    .ok{color:#2f6b3a}
  </style>
</head>
<body>
  <div class="card">
    <h1>Refresh MediaChips</h1>
    <p id="status">Clearing offline cache…</p>
    <button id="go" type="button" hidden>Open app</button>
  </div>
  <script>
    (async function () {
      var status = document.getElementById('status')
      var go = document.getElementById('go')
      try {
        if ('serviceWorker' in navigator) {
          var regs = await navigator.serviceWorker.getRegistrations()
          await Promise.all(regs.map(function (r) { return r.unregister() }))
        }
        if ('caches' in window) {
          var keys = await caches.keys()
          await Promise.all(keys.map(function (k) { return caches.delete(k) }))
        }
        status.textContent = 'Cache cleared. Opening app…'
        status.className = 'ok'
      } catch (e) {
        status.textContent = 'Could not clear everything. Tap below to open the app anyway.'
      }
      var target = '/?_nocache=' + Date.now()
      go.hidden = false
      go.onclick = function () { location.replace(target) }
      setTimeout(function () { location.replace(target) }, 400)
    })()
  </script>
</body>
</html>"##;
    (
        [
            (
                axum::http::header::CACHE_CONTROL,
                "no-store, no-cache, must-revalidate",
            ),
            (axum::http::header::PRAGMA, "no-cache"),
        ],
        axum::response::Html(PAGE),
    )
        .into_response()
}

#[derive(Deserialize)]
struct DiscoverQuery {
    dir: String,
}

async fn db_discover(Query(q): Query<DiscoverQuery>) -> Response {
    let entries = db::discover(Path::new(&q.dir));
    Json(json!({ "dir": q.dir, "databases": entries })).into_response()
}

#[derive(Deserialize)]
struct PathQuery {
    path: String,
}

async fn db_info(Query(q): Query<PathQuery>) -> Response {
    match db::inspect(&q.path) {
        Ok(info) => Json(info).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string(), "path": q.path })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct MigrationsQuery {
    migrations: String,
}

async fn migration_hashes(Query(q): Query<MigrationsQuery>) -> Response {
    match migrations::compute_hashes(Path::new(&q.migrations)) {
        Ok(entries) => Json(json!({ "migrations_dir": q.migrations, "entries": entries }))
            .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string(), "migrations_dir": q.migrations })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct MigrationStatusQuery {
    path: String,
    migrations: String,
}

async fn migration_status(Query(q): Query<MigrationStatusQuery>) -> Response {
    match migrations::status(Path::new(&q.path), Path::new(&q.migrations)) {
        Ok(status) => Json(status).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e, "path": q.path })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct MigrateQuery {
    path: String,
    migrations: String,
    /// Must be "1". Guards this write endpoint against accidental calls.
    confirm: Option<String>,
}

/// WRITE endpoint: apply pending Drizzle migrations to a database. POST-only and
/// gated behind `confirm=1` so it is never triggered by a stray GET or browser.
async fn db_migrate(Query(q): Query<MigrateQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "refusing to write: pass confirm=1 to apply migrations",
                "path": q.path,
            })),
        )
            .into_response();
    }
    match migrations::apply(Path::new(&q.path), Path::new(&q.migrations)) {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e, "path": q.path })),
        )
            .into_response(),
    }
}

/// WRITE endpoint: run schemaRepair (idempotent) against a database. POST-only
/// and gated behind confirm=1.
#[derive(Deserialize)]
struct RepairQuery {
    path: String,
    confirm: Option<String>,
}

async fn db_schema_repair(Query(q): Query<RepairQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "refusing to write: pass confirm=1 to run schema repair",
                "path": q.path,
            })),
        )
            .into_response();
    }
    match schema_repair::open_and_repair(Path::new(&q.path)) {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e, "path": q.path })),
        )
            .into_response(),
    }
}

/// WRITE endpoint: ensure the FTS5 search index. POST-only, gated by confirm=1.
async fn db_ensure_fts(Query(q): Query<RepairQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "refusing to write: pass confirm=1 to install the FTS index",
                "path": q.path,
            })),
        )
            .into_response();
    }
    match search_fts::open_and_ensure(Path::new(&q.path)) {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e, "path": q.path })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct SeedQuery {
    path: String,
    settings: String,
    confirm: Option<String>,
}

/// WRITE endpoint: seed default media types and settings. POST-only, confirm=1.
async fn db_seed_defaults(Query(q): Query<SeedQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "refusing to write: pass confirm=1 to seed defaults",
                "path": q.path,
            })),
        )
            .into_response();
    }
    match seed::open_and_seed_defaults(Path::new(&q.path), Path::new(&q.settings)) {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e, "path": q.path })),
        )
            .into_response(),
    }
}

/// WRITE endpoint: run the legacy data upgrades. POST-only, confirm=1.
async fn db_legacy_upgrades(Query(q): Query<RepairQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "refusing to write: pass confirm=1 to run legacy upgrades",
                "path": q.path,
            })),
        )
            .into_response();
    }
    match legacy_upgrades::open_and_run(Path::new(&q.path)) {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e, "path": q.path })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct BootstrapQuery {
    path: String,
    migrations: String,
    settings: String,
    confirm: Option<String>,
    /// Defaults to true (Node's seedDemo default); pass seed_demo=0 to skip the
    /// starter meta / saved-filter demo seeds.
    seed_demo: Option<String>,
}

/// WRITE endpoint: full bootstrap (migrate + post-migration steps, no demo
/// seeds). POST-only, confirm=1.
async fn db_bootstrap(Query(q): Query<BootstrapQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "refusing to write: pass confirm=1 to bootstrap the database",
                "path": q.path,
            })),
        )
            .into_response();
    }
    let seed_demo = q.seed_demo.as_deref() != Some("0");
    match bootstrap::bootstrap(
        Path::new(&q.path),
        Path::new(&q.migrations),
        Path::new(&q.settings),
        seed_demo,
    ) {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e, "path": q.path })),
        )
            .into_response(),
    }
}

/// Resolve when the process receives Ctrl+C so axum can drain in-flight
/// requests and exit cleanly.
async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("mc-backend shutting down");
}
