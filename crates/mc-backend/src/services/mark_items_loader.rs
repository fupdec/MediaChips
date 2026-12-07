//! Port of `api/services/markItemsLoader.js` + `markItemsSql.js` (the SQL fast
//! path behind `POST /api/Mark/items`) and the `markItemsFilter.normalizeMark`
//! helper, plus `getMarkFilterMetas` (`GET /api/Mark/filter-metas`).
//!
//! `loadMarkItems` counts all non-deleted marks (`total`), counts the filtered
//! set (`totalFiltered`), pulls the page ids with the type/search/clips filters
//! and the sort, hydrates them through the marks repo, and normalizes each mark
//! (adding `medium` aliased to `media`). `getMarkFilterMetas` is the distinct
//! `array`-meta set referenced by `meta` marks, ordered by `order`, `name`.
//!
//! SQL text is not reproduced byte-for-byte (whitespace is irrelevant to
//! SQLite); only the query *semantics* — predicates, bind values, ordering,
//! limit/offset — match the Node builders, which is what the row results depend
//! on.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{json, Map, Number, Value};

use crate::repositories::{marks, meta};
use crate::services::media_items_loader::{
    js_number_from_f64, js_number_of, js_value_to_string, query_all,
};

const MARKS_FROM: &str = "FROM marks \
     LEFT JOIN tags ON tags.id = marks.tagId \
     LEFT JOIN media ON media.id = marks.mediaId";

/// `notInTrashSql('marks')`.
const MARKS_NOT_IN_TRASH: &str = "(marks.deletedAt IS NULL OR marks.deletedAt = '')";
/// `MEDIA_NOT_IN_TRASH_SQL` = `notInTrashSql('media')`.
const MEDIA_NOT_IN_TRASH: &str = "(media.deletedAt IS NULL OR media.deletedAt = '')";

/// A stored SQLite cell as the JSON `Number(...)` can then coerce (integer /
/// real / text / null), for the `findMarkFilters` metaId column.
fn sql_cell_to_json(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Blob(_) => Value::Null,
    }
}

/// JS truthiness (`Boolean(v)`).
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `escapeLikePattern(v)` (globalSearchMerge.js): escape `\`, `%`, `_`.
fn escape_like_pattern(v: &str) -> String {
    v.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// `CHAPTER_MARK_ICON` from `shared/markIcons.ts`.
const CHAPTER_MARK_ICON: &str = "movie-open-outline";

/// `CHAPTER_MARK_SQL`: same rule as isChapterMark — a bookmark with the chapter
/// icon (optional `mdi-` prefix, trimmed) or a legacy scene, without a tag.
fn chapter_mark_sql() -> String {
    let icon = "(CASE \
  WHEN lower(substr(trim(COALESCE(marks.icon, '')), 1, 4)) = 'mdi-' THEN substr(trim(marks.icon), 5) \
  ELSE trim(COALESCE(marks.icon, '')) \
END)";
    format!(
        "(marks.tagId IS NULL AND ((marks.type = 'bookmark' AND {icon} = '{CHAPTER_MARK_ICON}') \
         OR lower(COALESCE(marks.type, '')) = 'scene'))"
    )
}

/// `buildMarkTypeSql(types, replacements)` — sets `markMetaIds` when numeric meta
/// ids are present.
fn build_mark_type_sql(types: &[Value], replacements: &mut Map<String, Value>) -> String {
    if types.is_empty() {
        return "0 = 1".to_string();
    }
    let mut clauses: Vec<String> = Vec::new();

    let includes = |needle: &str| types.iter().any(|v| v == &Value::String(needle.to_string()));

    if includes("favorite") {
        clauses.push("marks.type = 'favorite'".to_string());
    }
    if includes("bookmark") {
        clauses.push(format!("(marks.type = 'bookmark' AND NOT {})", chapter_mark_sql()));
    }
    if includes("chapter") || includes("scene") {
        clauses.push(chapter_mark_sql());
    }

    // metaIds = [...new Set(types.map(Number).filter(id => isFinite(id) && id > 0))]
    let mut seen = std::collections::HashSet::new();
    let mut meta_ids: Vec<Value> = Vec::new();
    for t in types {
        if let Some(f) = js_number_of(t) {
            if f.is_finite() && f > 0.0 {
                // Dedup by the numeric value (Set semantics).
                let key = f.to_bits();
                if seen.insert(key) {
                    meta_ids.push(js_number_from_f64(f));
                }
            }
        }
    }
    if !meta_ids.is_empty() {
        replacements.insert("markMetaIds".into(), Value::Array(meta_ids));
        clauses.push("(marks.type = 'meta' AND tags.metaId IN (:markMetaIds))".to_string());
    }

    if clauses.is_empty() {
        "0 = 1".to_string()
    } else {
        format!("({})", clauses.join(" OR "))
    }
}

/// `buildMarkSearchSql(search, replacements)` — sets `markSearch`; returns None
/// for an empty (trimmed) search.
fn build_mark_search_sql(search: &str, replacements: &mut Map<String, Value>) -> Option<String> {
    let trimmed = search.trim();
    if trimmed.is_empty() {
        return None;
    }
    let pattern = format!("%{}%", escape_like_pattern(&trimmed.to_lowercase()));
    replacements.insert("markSearch".into(), Value::String(pattern));
    Some(
        "(mc_lower(COALESCE(marks.text, '')) LIKE :markSearch ESCAPE '\\' \
         OR mc_lower(COALESCE(media.name, '')) LIKE :markSearch ESCAPE '\\' \
         OR mc_lower(COALESCE(media.basename, '')) LIKE :markSearch ESCAPE '\\' \
         OR mc_lower(COALESCE(tags.name, '')) LIKE :markSearch ESCAPE '\\')"
            .to_string(),
    )
}

/// `buildMarkOrderSql(sortBy, sortDir)`.
fn build_mark_order_sql(sort_by: &str, sort_dir: &str) -> String {
    let dir = if sort_dir == "asc" { "ASC" } else { "DESC" };
    if sort_by == "shuffle" {
        return "RANDOM()".to_string();
    }
    let expr = match sort_by {
        "id" => "marks.id",
        "type" => "LOWER(COALESCE(marks.type, ''))",
        "videoName" => "LOWER(COALESCE(media.name, media.basename, ''))",
        "tagName" => "LOWER(COALESCE(tags.name, ''))",
        // "time" and default
        _ => "COALESCE(marks.time, 0)",
    };
    format!("{expr} {dir}, marks.id ASC")
}

/// Resolved list options (the `listOptions` object in `loadMarkItems`).
struct ListOptions {
    types: Vec<Value>,
    search: String,
    sort_by: String,
    sort_dir: String,
    limit: f64,
    offset: f64,
    clips_only: bool,
}

/// `buildMarkFilterWhere(options, replacements)`.
fn build_mark_filter_where(opts: &ListOptions, replacements: &mut Map<String, Value>) -> String {
    let mut clauses: Vec<String> = vec![
        MARKS_NOT_IN_TRASH.to_string(),
        MEDIA_NOT_IN_TRASH.to_string(),
        build_mark_type_sql(&opts.types, replacements),
    ];
    if let Some(search_sql) = build_mark_search_sql(&opts.search, replacements) {
        clauses.push(search_sql);
    }
    if opts.clips_only {
        clauses.push("marks.end IS NOT NULL".to_string());
    }
    clauses.join(" AND ")
}

/// `countMarksFiltered(db, options)` -> `Number(row?.count ?? 0)`.
fn count_marks_filtered(conn: &Connection, opts: &ListOptions) -> rusqlite::Result<i64> {
    let mut replacements = Map::new();
    let where_sql = build_mark_filter_where(opts, &mut replacements);
    let sql = format!("SELECT COUNT(*) AS count {MARKS_FROM} WHERE {where_sql}");
    let rows = query_all(conn, &sql, &replacements)?;
    let count = rows
        .first()
        .and_then(|r| r.get("count"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    Ok(count)
}

/// `countMarksFiltered(db, {types})` for callers outside the marks list
/// (Home nav counts).
pub(crate) fn count_marks_by_types(conn: &Connection, types: &[&str]) -> rusqlite::Result<i64> {
    let opts = ListOptions {
        types: types.iter().map(|t| Value::String((*t).to_string())).collect(),
        search: String::new(),
        sort_by: String::new(),
        sort_dir: String::new(),
        limit: 0.0,
        offset: 0.0,
        clips_only: false,
    };
    count_marks_filtered(conn, &opts)
}

/// `queryMarkPageIds(db, options)` -> finite page ids in order.
fn query_mark_page_ids(conn: &Connection, opts: &ListOptions) -> rusqlite::Result<Vec<i64>> {
    // replacements.limit = max(1, min(Number(options.limit) || 24, 100))
    let limit = {
        let l = if opts.limit == 0.0 || opts.limit.is_nan() {
            24.0
        } else {
            opts.limit
        };
        l.min(100.0).max(1.0)
    };
    // replacements.offset = max(0, Number(options.offset) || 0)
    let offset = {
        let o = if opts.offset.is_nan() { 0.0 } else { opts.offset };
        o.max(0.0)
    };
    let mut replacements = Map::new();
    replacements.insert("limit".into(), js_number_from_f64(limit));
    replacements.insert("offset".into(), js_number_from_f64(offset));

    let where_sql = build_mark_filter_where(opts, &mut replacements);
    let order_sql = build_mark_order_sql(&opts.sort_by, &opts.sort_dir);
    let sql = format!(
        "SELECT marks.id AS id {MARKS_FROM} WHERE {where_sql} ORDER BY {order_sql} \
         LIMIT :limit OFFSET :offset"
    );
    let rows = query_all(conn, &sql, &replacements)?;
    let ids: Vec<i64> = rows
        .iter()
        .filter_map(|r| r.get("id").and_then(js_number_of))
        .filter(|f| f.is_finite())
        .map(|f| f as i64)
        .collect();
    Ok(ids)
}

/// `normalizeMark(mark)`: `{...mark}` and, when `media` is truthy and `medium`
/// is not already set, append `medium = media`.
fn normalize_mark(mark: Value) -> Value {
    let mut obj = match mark {
        Value::Object(m) => m,
        other => return other,
    };
    let media_truthy = obj.get("media").map(js_truthy).unwrap_or(false);
    let medium_truthy = obj.get("medium").map(js_truthy).unwrap_or(false);
    if media_truthy && !medium_truthy {
        if let Some(media) = obj.get("media").cloned() {
            obj.insert("medium".into(), media);
        }
    }
    Value::Object(obj)
}

/// `loadMarkItems(db, body)` — the `POST /api/Mark/items` payload.
pub fn load_mark_items(conn: &Connection, body: &Value) -> rusqlite::Result<Value> {
    // Destructuring defaults apply only when the key is undefined (absent).
    // types = [] (null/other handled by `options.types || []` downstream).
    let types: Vec<Value> = match body.get("types") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };

    // sortBy = 'time'; downstream String(options.sortBy || 'time').
    let sort_by_raw = match body.get("sortBy") {
        None => Value::String("time".into()),
        Some(v) => v.clone(),
    };
    let sort_by = if js_truthy(&sort_by_raw) {
        js_value_to_string(&sort_by_raw)
    } else {
        "time".to_string()
    };

    // sortDir = 'desc'; downstream String(options.sortDir || 'desc').
    let sort_dir_raw = match body.get("sortDir") {
        None => Value::String("desc".into()),
        Some(v) => v.clone(),
    };
    let sort_dir = if js_truthy(&sort_dir_raw) {
        js_value_to_string(&sort_dir_raw)
    } else {
        "desc".to_string()
    };

    // page = 1; safePage = max(1, Number(page) || 1).
    let page_number = match body.get("page") {
        None => 1.0,
        Some(v) => js_number_of(v).unwrap_or(f64::NAN),
    };
    let page_or = if page_number == 0.0 || page_number.is_nan() {
        1.0
    } else {
        page_number
    };
    let safe_page = page_or.max(1.0);

    // limit = 24; safeLimit = max(1, min(Number(limit) || 24, 100)).
    let limit_number = match body.get("limit") {
        None => 24.0,
        Some(v) => js_number_of(v).unwrap_or(f64::NAN),
    };
    let limit_or = if limit_number == 0.0 || limit_number.is_nan() {
        24.0
    } else {
        limit_number
    };
    let safe_limit = limit_or.min(100.0).max(1.0);

    let offset = (safe_page - 1.0) * safe_limit;

    // search = ''; downstream String(search || '').trim().
    let search_raw = match body.get("search") {
        None => Value::String(String::new()),
        Some(v) => v.clone(),
    };
    let search = if js_truthy(&search_raw) {
        js_value_to_string(&search_raw)
    } else {
        String::new()
    };

    // clipsOnly = false; listOptions.clipsOnly = Boolean(clipsOnly).
    let clips_only = body.get("clipsOnly").map(js_truthy).unwrap_or(false);

    let list_options = ListOptions {
        types,
        search,
        sort_by,
        sort_dir,
        limit: safe_limit,
        offset,
        clips_only,
    };

    let total = marks::count_all(conn)?;
    let total_filtered = count_marks_filtered(conn, &list_options)?;
    let page_ids = if total_filtered > 0 {
        query_mark_page_ids(conn, &list_options)?
    } else {
        Vec::new()
    };
    let page_items: Vec<Value> = marks::find_by_ids_with_relations(conn, &page_ids)?
        .into_iter()
        .map(normalize_mark)
        .collect();

    Ok(json!({
        "items": page_items,
        "total": total,
        "totalFiltered": total_filtered,
        "page": js_number_from_f64(safe_page),
        "limit": js_number_from_f64(safe_limit),
    }))
}

/// `getMarkFilterMetas(db)` = `createMetaRepository(db.drizzle).findMarkFilters()`:
/// the distinct `array`-type metas referenced by `meta` marks (via `tags.metaId`),
/// ordered by `order` ASC then `name` ASC. Empty when nothing qualifies.
pub fn get_mark_filter_metas(conn: &Connection) -> rusqlite::Result<Value> {
    // selectDistinct({ metaId }).from(marks).innerJoin(tags, marks.tagId = tags.id)
    //   .where(isNotNull(tags.metaId));  then Number/filter(finite && > 0).
    // `metaId` is an integer column; `Number(row.metaId)` over a stored cell is
    // reproduced by reading it as the value SQLite holds and coercing like JS.
    let distinct_sql = "SELECT DISTINCT tags.metaId AS metaId FROM marks \
         INNER JOIN tags ON marks.tagId = tags.id WHERE tags.metaId IS NOT NULL";
    let mut stmt = conn.prepare(distinct_sql)?;
    let used: Vec<i64> = stmt
        .query_map([], |row| Ok(sql_cell_to_json(row.get::<_, SqlValue>(0)?)))?
        .collect::<rusqlite::Result<Vec<Value>>>()?
        .iter()
        .filter_map(js_number_of)
        .filter(|f| f.is_finite() && *f > 0.0)
        .map(|f| f as i64)
        .collect::<Vec<_>>();

    // SELECT DISTINCT already dedups by metaId.
    if used.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }

    let placeholders: Vec<String> = (1..=used.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "SELECT {} FROM meta WHERE type = 'array' AND id IN ({}) ORDER BY \"order\" ASC, name ASC",
        meta::select_list(),
        placeholders.join(", ")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(used.iter()), meta::row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}
