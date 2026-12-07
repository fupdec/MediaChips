//! Port of `api/db/seedDefaults.ts` (seedDefaults).
//!
//! Seeds a database's default media types and default settings. Idempotent:
//! media types are only seeded when no non-custom rows exist; settings use
//! INSERT ... ON CONFLICT(option) DO NOTHING.
//!
//! The default settings list is read from the SAME source the Node side uses
//! (`app/configs/default-settings.ts`) instead of being duplicated here, so the
//! two stay in lock-step. MIGRATION_SETTINGS and the default media types live in
//! seedDefaults.ts itself, so those are mirrored here.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

/// (type, name, icon, extensions, custom, hidden, order) — DEFAULT_MEDIA_TYPES.
const DEFAULT_MEDIA_TYPES: &[(&str, &str, &str, &str, i64, i64, i64)] = &[
    ("video", "Videos", "video-outline",
     "avi,3gp,f4v,flv,m4v,mkv,mod,mov,mp4,mpeg,mpg,mts,rm,rmvb,swf,ts,vob,webm,wmv,yuv", 0, 0, 1),
    ("image", "Images", "image-outline",
     "jpg,jpeg,bmp,png,webp,gif,tiff,tif,heic,avif,svg", 0, 0, 2),
    ("audio", "Audios", "music", "mp3,m4a,wav,flac,ogg,aac,opus,wma", 0, 1, 3),
    ("text", "Texts", "sticker-text-outline", "txt,doc,pdf,html", 0, 1, 4),
];

/// MIGRATION_SETTINGS (seedDefaults.ts). The home_widgets_config value is the
/// exact JSON.stringify output (insertion order, compact) so it matches Node.
const MIGRATION_SETTINGS: &[(&str, &str)] = &[
    ("ratingAndFavoriteInCard", "1"),
    ("group_chips_in_card_description", "1"),
    ("show_preset_metadata_in_card", "1"),
    ("count_number_of_views", "1"),
    ("system_dark_mode", "1"),
    ("open_player_in_separate_window", "0"),
    ("show_quick_action_button", "0"),
    ("showPlaylistsInNavigation", "1"),
    ("showMarkersInNavigation", "1"),
    ("library_nav_config", ""),
    ("play_sound_on_video_preview", "0"),
    ("big_video_preview", "1"),
    ("big_video_preview_delay", "2000"),
    ("big_video_preview_size", "full_height"),
    ("card_hover_meta_plate", "0"),
    ("show_salutation", "1"),
    ("show_ip_at_home_screen", "1"),
    ("show_alert_new_tool_words", "1"),
    ("startupHealthNotifications", "1"),
    ("show_default_meta_outlined", "1"),
    ("show_default_meta_label", "1"),
    ("show_default_meta_filesize", "0"),
    ("show_default_meta_duration", "0"),
    ("show_default_meta_resolution", "0"),
    ("show_default_meta_ext", "0"),
    ("show_default_meta_codec", "0"),
    ("show_default_meta_bitrate", "0"),
    ("show_default_meta_fps", "0"),
    ("show_default_meta_number_media", "0"),
    ("show_default_meta_number_views", "0"),
    ("default_meta_chip_variant", "flat"),
    ("pathParser.useML", "true"),
    ("pathParser.similarityThreshold", "0.75"),
    ("pathParser.folderWeight", "1.5"),
    ("pathParser.clusterThreshold", "0.88"),
    ("pathParser.preferLongestMatch", "true"),
    ("pathParser.matchPrecision", "0.5"),
    ("defaultTagCategoryId", ""),
    ("enabledPluginsSchemaVersion", "0"),
    ("faceMatch.performerMetaId", ""),
    ("faceMatch.minConfidence", "0.55"),
    ("faceMatch.candidateLimit", "10"),
    ("faceMatch.mode", "suggest"),
    ("faceMatch.matchAfterDetect", "1"),
    ("faceMatch.autoBlindTags", "0"),
    ("faceMatch.embedModelId", "insightface-r50-scrfd-kps-v1"),
    ("faceDetect.minScore", "0.5"),
    ("faceDetect.framesPerVideo", "6"),
    ("faceDetect.genderFilter", "both"),
    ("meta_sort_mode", "menu"),
    ("meta_group_by", "none"),
    ("home_widgets_config", "{\"order\":[\"stats\",\"extendedStats\",\"quickActions\",\"continue\",\"favorites\",\"topViews\",\"markers\",\"health\",\"topTags\"],\"enabled\":{\"stats\":true,\"extendedStats\":true,\"quickActions\":true,\"continue\":true,\"favorites\":true,\"topViews\":true,\"markers\":true,\"health\":true,\"topTags\":true},\"limits\":{\"continue\":12,\"favorites\":12,\"topViews\":12,\"markers\":8,\"topTags\":10}}"),
];

#[derive(Debug, Serialize)]
pub struct SeedReport {
    pub media_types_seeded: usize,
    pub settings_inserted: usize,
}

#[derive(serde::Deserialize)]
struct SettingEntry {
    option: String,
    value: serde_json::Value,
}

fn now_iso(conn: &Connection) -> rusqlite::Result<String> {
    conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| r.get(0))
}

/// Read the default settings list from app/configs/default-settings.ts by
/// extracting its JSON array (`const Settings = [ ... ]`).
pub fn load_default_settings(settings_path: &Path) -> Result<Vec<(String, String)>, String> {
    let raw = std::fs::read_to_string(settings_path).map_err(|e| e.to_string())?;
    let start = raw.find('[').ok_or("no '[' in default-settings")?;
    let end = raw.rfind(']').ok_or("no ']' in default-settings")?;
    if end < start {
        return Err("malformed default-settings array".into());
    }
    let json = &raw[start..=end];
    let entries: Vec<SettingEntry> =
        serde_json::from_str(json).map_err(|e| format!("parse default-settings: {e}"))?;
    Ok(entries.into_iter().map(|e| (e.option, value_to_string(&e.value))).collect())
}

/// Mirror JS `String(value ?? '')`.
fn value_to_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn seed_media_types(conn: &Connection) -> rusqlite::Result<usize> {
    let count: i64 =
        conn.query_row("SELECT COUNT(*) FROM mediaTypes WHERE custom = 0", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(0);
    }
    let ts = now_iso(conn)?;
    let mut inserted = 0;
    for (type_, name, icon, extensions, custom, hidden, order) in DEFAULT_MEDIA_TYPES {
        conn.execute(
            "INSERT INTO mediaTypes (type, name, icon, extensions, custom, hidden, \"order\", createdAt, updatedAt) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![type_, name, icon, extensions, custom, hidden, order, ts],
        )?;
        inserted += 1;
    }
    Ok(inserted)
}

fn seed_settings(conn: &Connection, settings_path: &Path) -> Result<usize, String> {
    let ts = now_iso(conn).map_err(|e| e.to_string())?;
    let mut rows: Vec<(String, String)> = load_default_settings(settings_path)?;
    for (option, value) in MIGRATION_SETTINGS {
        rows.push((option.to_string(), value.to_string()));
    }

    let mut seen = std::collections::HashSet::new();
    let mut inserted = 0;
    let mut stmt = conn
        .prepare(
            "INSERT INTO settings (option, value, createdAt, updatedAt) \
             VALUES (?1, ?2, ?3, ?3) ON CONFLICT(option) DO NOTHING",
        )
        .map_err(|e| e.to_string())?;
    for (option, value) in rows {
        if !seen.insert(option.clone()) {
            continue;
        }
        let changed = stmt
            .execute(params![option, value, ts])
            .map_err(|e| e.to_string())?;
        inserted += changed;
    }
    Ok(inserted)
}

/// seedDefaults: media types + settings.
pub fn seed_defaults(conn: &Connection, settings_path: &Path) -> Result<SeedReport, String> {
    let media_types_seeded = seed_media_types(conn).map_err(|e| e.to_string())?;
    let settings_inserted = seed_settings(conn, settings_path)?;
    Ok(SeedReport {
        media_types_seeded,
        settings_inserted,
    })
}

/// Open a database read-write, apply pragmas, and seed defaults.
pub fn open_and_seed_defaults(db_path: &Path, settings_path: &Path) -> Result<SeedReport, String> {
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA foreign_keys=ON;\nPRAGMA journal_mode=WAL;\nPRAGMA synchronous=NORMAL;\nPRAGMA temp_store=MEMORY;\nPRAGMA cache_size=-64000;",
    )
    .map_err(|e| e.to_string())?;
    seed_defaults(&conn, settings_path)
}

// ---------------------------------------------------------------------------
// seedStarterMeta / seedStarterSavedFilters (port of api/db/seedStarterMeta.ts).
//
// Seeds starter meta fields (media-level + performer children) and category
// tags when the `meta` table is empty. seedStarterSavedFilters adds "Top Rated"
// views, but only when a Tags category meta exists — which the current starter
// set does not create, so it is a no-op here (ported for faithfulness).
// ---------------------------------------------------------------------------

struct MetaField {
    type_: &'static str,
    name: &'static str,
    icon: &'static str,
    hint: &'static str,
    order: i64,
    /// Media types to pin to; empty means the default [video, image].
    pin_to: &'static [&'static str],
    synonyms: i64,
    parser: i64,
    country: i64,
    scraper: i64,
    rating: i64,
    favorite: i64,
    color: i64,
    measurement_unit: Option<&'static str>,
    rating_max: i64,
}

/// Defaults mirror insertStarterMeta: favorite=1, rating_max=5, the rest 0/None.
const fn field(
    type_: &'static str,
    name: &'static str,
    icon: &'static str,
    hint: &'static str,
    order: i64,
    pin_to: &'static [&'static str],
    synonyms: i64,
    scraper: i64,
    country: i64,
    rating: i64,
    color: i64,
    measurement_unit: Option<&'static str>,
) -> MetaField {
    MetaField {
        type_,
        name,
        icon,
        hint,
        order,
        pin_to,
        synonyms,
        parser: 0,
        country,
        scraper,
        rating,
        favorite: 1,
        color,
        measurement_unit,
        rating_max: 5,
    }
}

const VI: &[&str] = &["video", "image"];

const STARTER_META: &[MetaField] = &[
    field("date", "Release date", "calendar-outline", "Release or premiere date from scrapers", 1, VI, 0, 0, 0, 0, 0, None),
    field("array", "Studio", "domain", "Studio or production company", 2, VI, 0, 0, 0, 0, 1, None),
    field("array", "Performers", "account-group", "Cast and performers — used by TMDB and TPDB scrapers", 3, VI, 1, 1, 1, 1, 1, None),
    field("array", "Genres", "tag-multiple-outline", "Genres from TMDB and similar scrapers", 4, VI, 0, 0, 0, 0, 1, None),
];

const PERFORMER_CHILD_META: &[MetaField] = &[
    field("date", "Birthday", "cake-variant", "Date of birth", 1, &[], 0, 0, 0, 0, 0, None),
    field("date", "Deathday", "calendar-remove", "Date of death", 2, &[], 0, 0, 0, 0, 0, None),
    field("array", "Gender", "gender-male-female", "Gender", 3, &[], 0, 0, 0, 0, 1, None),
    field("string", "Place of birth", "map-marker-outline", "Place of birth", 4, &[], 0, 0, 0, 0, 0, None),
    field("string", "Known for", "briefcase-outline", "Known for department or role", 5, &[], 0, 0, 0, 0, 0, None),
    field("number", "Height", "human-male-height", "Height", 6, &[], 0, 0, 0, 0, 0, Some("cm")),
    field("number", "Weight", "weight", "Weight", 7, &[], 0, 0, 0, 0, 0, Some("kg")),
    field("array", "Eye color", "eye-outline", "Eye color", 8, &[], 0, 0, 0, 0, 1, None),
    field("array", "Hair colors", "palette-outline", "Hair color", 9, &[], 0, 0, 0, 0, 1, None),
    field("string", "Tattoos", "brush", "Tattoos", 10, &[], 0, 0, 0, 0, 0, None),
];

struct TagSeed {
    name: &'static str,
    synonyms: Option<&'static str>,
    rating: i64,
    favorite: i64,
    bookmark: Option<&'static str>,
    color: &'static str,
}

const fn ctag(name: &'static str, synonyms: Option<&'static str>, color: &'static str) -> TagSeed {
    TagSeed { name, synonyms, rating: 0, favorite: 0, bookmark: None, color }
}

/// STARTER_CATEGORY_TAGS: (category name, tags).
const STARTER_CATEGORY_TAGS: &[(&str, &[TagSeed])] = &[
    ("Gender", &[ctag("Female", None, "#e91e63"), ctag("Male", None, "#2196f3")]),
    ("Eye color", &[
        ctag("Blue", None, "#1e88e5"),
        ctag("Green", None, "#43a047"),
        ctag("Hazel", None, "#8d6e63"),
        ctag("Amber", None, "#ffb300"),
        ctag("Brown", None, "#6d4c41"),
        ctag("Gray", Some("Grey"), "#90a4ae"),
    ]),
    ("Hair colors", &[
        ctag("Blonde", Some("Blond, Golden"), "#fbc02d"),
        ctag("Brunette", None, "#5d4037"),
        ctag("Brown hair", Some("Brown"), "#6d4c41"),
        ctag("Black", None, "#212121"),
        ctag("Redhead", Some("Red, Ginger"), "#e53935"),
        ctag("Auburn", None, "#a1887f"),
        ctag("Gray hair", Some("Grey, Gray, Silver"), "#b0bec5"),
        ctag("White", Some("Platinum"), "#eceff1"),
        ctag("Bald", Some("Shaved"), "#78909c"),
    ]),
];

/// STARTER_TAGS (only used if a Tags category meta exists; none is seeded).
const STARTER_TAGS: &[TagSeed] = &[
    TagSeed { name: "Watch later", synonyms: Some("Later, Queue, To watch"), rating: 0, favorite: 0, bookmark: None, color: "#2196f3" },
    TagSeed { name: "Favorites", synonyms: Some("Favorite, Favourite, Fav, Best"), rating: 5, favorite: 1, bookmark: Some("favorite"), color: "#e91e63" },
    TagSeed { name: "Rewatch", synonyms: Some("Watch again, Replay"), rating: 4, favorite: 0, bookmark: None, color: "#ff9800" },
];

fn find_media_type_id(conn: &Connection, type_: &str) -> Option<i64> {
    conn.query_row(
        "SELECT id FROM mediaTypes WHERE type = ?1 ORDER BY id LIMIT 1",
        [type_],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn find_tags_meta_id(conn: &Connection) -> Option<i64> {
    conn.query_row(
        "SELECT id FROM meta WHERE type = 'array' AND lower(name) = 'tags' ORDER BY id LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn insert_starter_meta(conn: &Connection, f: &MetaField, ts: &str) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO meta (\
            type, name, icon, hint, \"order\", synonyms, hidden, nested, marks, bookmark, \
            parser, country, career, scraper, rating, favorite, chipVariant, chipLabel, color, \
            imageAspectRatio, measurementUnit, isLink, ratingIcon, ratingIconEmpty, ratingIconHalf, ratingMax, \
            ratingColor, ratingHalf, sortBy, sortDir, createdAt, updatedAt\
         ) VALUES (\
            ?1, ?2, ?3, ?4, ?5, ?6, 0, 0, 0, 0, \
            ?7, ?8, 0, ?9, ?10, ?11, 'flat', 0, ?12, \
            1, ?13, 0, 'star', 'star-outline', 'star-half-full', ?14, \
            '#ffab00', 0, 'createdAt', 'asc', ?15, ?15\
         )",
        params![
            f.type_, f.name, f.icon, f.hint, f.order, f.synonyms, f.parser, f.country, f.scraper,
            f.rating, f.favorite, f.color, f.measurement_unit, f.rating_max, ts
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

fn link_meta_to_media_type(conn: &Connection, meta_id: i64, media_type_id: i64, order: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO metaInMediaTypes (metaId, mediaTypeId, \"order\", scraper, show) \
         SELECT ?1, ?2, ?3, NULL, 1 \
         WHERE NOT EXISTS (SELECT 1 FROM metaInMediaTypes WHERE metaId = ?1 AND mediaTypeId = ?2)",
        params![meta_id, media_type_id, order],
    )?;
    Ok(())
}

fn pin_child_meta(conn: &Connection, parent: i64, child: i64, order: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO pinnedMetas (metaId, pinnedMetaId, scraper, show, \"order\") \
         SELECT ?1, ?2, NULL, 1, ?3 \
         WHERE NOT EXISTS (SELECT 1 FROM pinnedMetas WHERE metaId = ?1 AND pinnedMetaId = ?2)",
        params![parent, child, order],
    )?;
    Ok(())
}

fn insert_starter_tags(conn: &Connection, meta_id: i64, ts: &str, tags: &[TagSeed]) -> rusqlite::Result<()> {
    for tag in tags {
        conn.execute(
            "INSERT INTO tags (name, synonyms, rating, favorite, bookmark, color, views, metaId, createdAt, updatedAt) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?8)",
            params![tag.name, tag.synonyms, tag.rating, tag.favorite, tag.bookmark, tag.color, meta_id, ts],
        )?;
    }
    Ok(())
}

fn insert_category_starter_tags(conn: &Connection, meta_id: i64, category: &str, ts: &str) -> rusqlite::Result<()> {
    if let Some((_, tags)) = STARTER_CATEGORY_TAGS.iter().find(|(name, _)| *name == category) {
        insert_starter_tags(conn, meta_id, ts, tags)?;
    }
    Ok(())
}

/// seedStarterMeta: returns true when it seeded (meta table was empty).
pub fn seed_starter_meta(conn: &Connection) -> Result<bool, String> {
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM meta", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if count > 0 {
        return Ok(false);
    }

    let ts = now_iso(conn).map_err(|e| e.to_string())?;
    let video_id = find_media_type_id(conn, "video");
    let image_id = find_media_type_id(conn, "image");

    let mut tags_meta_id: Option<i64> = None;
    let mut performers_meta_id: Option<i64> = None;

    for f in STARTER_META {
        let meta_id = insert_starter_meta(conn, f, &ts).map_err(|e| e.to_string())?;
        if f.name == "Tags" {
            tags_meta_id = Some(meta_id);
        }
        if f.name == "Performers" {
            performers_meta_id = Some(meta_id);
        }
        let targets: &[&str] = if f.pin_to.is_empty() { VI } else { f.pin_to };
        for target in targets {
            let mt = match *target {
                "video" => video_id,
                "image" => image_id,
                _ => None,
            };
            if let Some(media_type_id) = mt {
                link_meta_to_media_type(conn, meta_id, media_type_id, f.order).map_err(|e| e.to_string())?;
            }
        }
    }

    if let Some(performers) = performers_meta_id {
        for child in PERFORMER_CHILD_META {
            let child_id = insert_starter_meta(conn, child, &ts).map_err(|e| e.to_string())?;
            pin_child_meta(conn, performers, child_id, child.order).map_err(|e| e.to_string())?;
            if child.type_ == "array" {
                insert_category_starter_tags(conn, child_id, child.name, &ts).map_err(|e| e.to_string())?;
            }
        }
    }

    if let Some(tags_meta) = tags_meta_id {
        insert_starter_tags(conn, tags_meta, &ts, STARTER_TAGS).map_err(|e| e.to_string())?;
    }

    Ok(true)
}

fn saved_filter_has_sort_by(conn: &Connection) -> bool {
    let Ok(mut stmt) = conn.prepare("PRAGMA table_info('savedFilters')") else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return false;
    };
    let found = rows.flatten().any(|name| name == "sortBy");
    found
}

/// seedStarterSavedFilters: "Top Rated" views for Tags / Video / Image scopes.
/// No-op unless a Tags category meta exists (findTagsMetaId), as in Node.
pub fn seed_starter_saved_filters(conn: &Connection) -> Result<(), String> {
    if !saved_filter_has_sort_by(conn) {
        return Ok(());
    }
    let (Some(tags_meta_id), Some(video_id), Some(image_id)) = (
        find_tags_meta_id(conn),
        find_media_type_id(conn, "video"),
        find_media_type_id(conn, "image"),
    ) else {
        return Ok(());
    };

    let ts = now_iso(conn).map_err(|e| e.to_string())?;
    let name = "Top Rated";

    let create_one = |meta_id: Option<i64>, media_type_id: Option<i64>, tag_id: Option<i64>| -> Result<(), String> {
        let existing: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM savedFilters WHERE name = ?1 AND metaId IS ?2 AND mediaTypeId IS ?3 AND tagId IS ?4",
                params![name, meta_id, media_type_id, tag_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if existing > 0 {
            return Ok(());
        }
        conn.execute(
            "INSERT INTO filterRows (param, type, cond, val, active, note, lock, \"order\", createdAt, updatedAt) \
             VALUES ('rating', 'rating', '>', '4', 1, NULL, 0, 0, ?1, ?1)",
            params![ts],
        )
        .map_err(|e| e.to_string())?;
        let rating_row_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO filterRows (param, type, cond, val, active, note, lock, \"order\", createdAt, updatedAt) \
             VALUES ('favorite', 'boolean', '=', 'true', 1, NULL, 0, 1, ?1, ?1)",
            params![ts],
        )
        .map_err(|e| e.to_string())?;
        let favorite_row_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO savedFilters (name, metaId, mediaTypeId, tagId, tabId, sortBy, sortDir, filtersJoin, icon, createdAt, updatedAt) \
             VALUES (?1, ?2, ?3, ?4, NULL, 'rating', 'desc', 'or', 'star', ?5, ?5)",
            params![name, meta_id, media_type_id, tag_id, ts],
        )
        .map_err(|e| e.to_string())?;
        let filter_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO filterRowsInSavedFilters (filterId, rowId) VALUES (?1, ?2)",
            params![filter_id, rating_row_id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO filterRowsInSavedFilters (filterId, rowId) VALUES (?1, ?2)",
            params![filter_id, favorite_row_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    };

    create_one(Some(tags_meta_id), None, None)?;
    create_one(None, Some(video_id), None)?;
    create_one(None, Some(image_id), None)?;
    Ok(())
}
