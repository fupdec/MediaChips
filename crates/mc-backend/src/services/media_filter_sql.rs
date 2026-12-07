//! Faithful Rust port of the Node media filter-SQL core.
//!
//! Mirrors (byte-for-byte on `whereSql` / `joinSql` / `replacements` and their
//! key-insertion order) the compiled Node services:
//!   - `api/services/mediaFilterSql.js`        (buildMediaFilterQuery, buildDuplicatesFilterQuery,
//!                                              resolveMediaFilterQuery, getSortExpression, …)
//!   - `api/services/filterSqlCompare.js`      (compareNumberSql, buildDateComparison, buildStringComparison)
//!   - `api/services/filterTypedColumnSql.js`  (typed meta/entity clause builders)
//!   - `api/services/tagArrayFilterSql.js`     (normalizeTagIds, canUseTagArrayJoin, applyTagArrayJoinResult)
//!   - `api/services/mediaTagFilterSql.js`     (media tag joins incl. folder-inherited tags)
//!   - `api/services/countryFilterSql.js`      (buildMediaCountryArrayClause, buildTagCountryMatchSql)
//!   - `api/services/extFilterSql.js`          (buildExtArrayClause)
//!   - `api/services/mediaDuplicatesFilterSql.js`
//!   - `api/utils/{metaId,metaValueSort,filtersJoinMode,ext,watcherFolderPaths,normalizeUserPath,country}.js`
//!   - `shared/{mediaTrash,entityTrash,country}.js`
//!
//! This is the shared foundation for the forthcoming `/api/Media/items` and
//! `/api/Media/ids` endpoints (and the equivalent Tag/Mark/SavedFilter loaders).
//! It is verified against the Node oracle by `media_filter_sql_parity.json` in the
//! `#[cfg(test)]` block below. Public helpers not yet wired to a route are kept so
//! the loader port can build on them; `#![allow(dead_code)]` covers that until then.
#![allow(dead_code)]

use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// `shared/entityTrash.js` notInTrashSql('media').
const MEDIA_NOT_IN_TRASH: &str = "(media.deletedAt IS NULL OR media.deletedAt = '')";

/// `shared/country.js` COUNTRY_DELIMITER = '\x1E' → SQL `char(30)`.
#[allow(dead_code)]
const COUNTRY_DELIMITER_SQL: &str = "char(30)";

const MEDIA_COLUMNS: &[&str] = &[
    "rating",
    "favorite",
    "bookmark",
    "views",
    "viewedAt",
    "createdAt",
    "updatedAt",
    "name",
    "path",
    "filesize",
    "basename",
    "ext",
    "contentHash",
    "oshash",
    "visualHash",
    "mediaCreatedAt",
];
const VIDEO_COLUMNS: &[&str] = &["duration", "bitrate", "codec", "fps", "time"];
const DIMENSION_COLUMNS: &[&str] = &["width", "height"];
const IMAGE_ONLY_COLUMNS: &[&str] = &["orientation"];

// ---------------------------------------------------------------------------
// Small JS-compatibility helpers
// ---------------------------------------------------------------------------

fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map_or(false, |f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JS `String(number)` for finite numbers (integers without a trailing ".0").
pub(crate) fn js_num_to_string(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{}", f)
    }
}

fn js_num_to_value(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
        Value::from(f as i64)
    } else {
        Value::from(f)
    }
}

/// JS `String(scalar)` for the scalar kinds the filter code touches.
pub(crate) fn js_string_scalar(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Value::Number(n) => js_num_to_string(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// `String(filter.X)` used only inside the unsupported-filter reason string.
fn js_str_or_undef(v: Option<&Value>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(x) => js_string_scalar(x),
    }
}

fn is_falsy(v: &Value) -> bool {
    !is_truthy(v)
}

// ---------------------------------------------------------------------------
// metaId.js
// ---------------------------------------------------------------------------

fn resolve_meta_id(param: &Value) -> Option<f64> {
    match param {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return None;
            }
            if trimmed.bytes().all(|b| b.is_ascii_digit()) {
                return trimmed.parse::<f64>().ok();
            }
            match trimmed.parse::<f64>() {
                Ok(num) if num.is_finite() && num.fract() == 0.0 => Some(num),
                _ => None,
            }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// filtersJoinMode.js
// ---------------------------------------------------------------------------

pub(crate) fn normalize_filters_join_mode(value: Option<&str>) -> &'static str {
    if value == Some("or") {
        "or"
    } else {
        "and"
    }
}

pub(crate) fn join_filter_clauses(clauses: &[String], mode: &str) -> String {
    if clauses.is_empty() {
        return String::new();
    }
    if clauses.len() == 1 {
        return clauses[0].clone();
    }
    let joiner = if mode == "or" { " OR " } else { " AND " };
    format!("({})", clauses.join(joiner))
}

// ---------------------------------------------------------------------------
// Parameter generator (mediaFilterSql.js nextParam)
// ---------------------------------------------------------------------------

pub(crate) struct ParamGen {
    reps: Map<String, Value>,
    idx: usize,
}

impl ParamGen {
    fn new(media_type_id: Value) -> Self {
        let mut reps = Map::new();
        reps.insert("mediaTypeId".to_string(), media_type_id);
        ParamGen { reps, idx: 0 }
    }

    /// Tag-side constructor: seed `replacements` with `{ metaId }` (mirrors
    /// `buildTagFilterQuery`, whose `replacements` starts `{ metaId }`).
    pub(crate) fn new_with_meta_id(meta_id: Value) -> Self {
        let mut reps = Map::new();
        reps.insert("metaId".to_string(), meta_id);
        ParamGen { reps, idx: 0 }
    }

    pub(crate) fn next(&mut self, value: Value) -> String {
        let key = format!("f{}", self.idx);
        self.idx += 1;
        self.reps.insert(key.clone(), value);
        format!(":{}", key)
    }

    /// Insert a named replacement (e.g. `ids`) preserving insertion order.
    pub(crate) fn insert_rep(&mut self, key: &str, value: Value) {
        self.reps.insert(key.to_string(), value);
    }

    /// Consume the generator, yielding the ordered `replacements` map.
    pub(crate) fn into_reps(self) -> Map<String, Value> {
        self.reps
    }
}

// ---------------------------------------------------------------------------
// tagArrayFilterSql.js
// ---------------------------------------------------------------------------

pub(crate) fn normalize_tag_ids(val: &Value) -> Vec<Value> {
    match val {
        Value::Array(a) => a
            .iter()
            .filter(|id| !matches!(id, Value::Null) && **id != Value::String(String::new()))
            .cloned()
            .collect(),
        _ => vec![],
    }
}

pub(crate) fn can_use_tag_array_join(cond: &str, has_tag_ids: bool) -> bool {
    if cond == "is null" || cond == "not null" {
        return true;
    }
    (cond == "in"
        || cond == "in all"
        || cond == "in only"
        || cond == "not in"
        || cond == "not in all")
        && has_tag_ids
}

pub(crate) enum JoinResult {
    Str(String),
    Obj { join: String, where_: String },
}

pub(crate) fn apply_tag_array_join_result(
    result: JoinResult,
    joins: &mut Vec<String>,
    clauses: &mut Vec<String>,
) {
    match result {
        JoinResult::Str(s) => joins.push(s),
        JoinResult::Obj { join, where_ } => {
            joins.push(join);
            clauses.push(format!("({})", where_));
        }
    }
}

// ---------------------------------------------------------------------------
// mediaTagFilterSql.js
// ---------------------------------------------------------------------------

fn under_folder_sql() -> String {
    // Literal, case-insensitive prefix compare: with LIKE, "_" or "%" in a folder
    // name were wildcards and folder tags leaked to look-alike folders.
    let prefix = "RTRIM(REPLACE(fp.path, '\\', '/'), '/')";
    format!(
        "(length({prefix}) > 0 AND substr(LOWER(REPLACE(media.path, '\\', '/')), 1, length({prefix}) + 1) = LOWER({prefix}) || '/')"
    )
}

fn folder_inherited_media_select_sql(
    meta_key: &str,
    distinct: bool,
    tag_predicate: &str,
    select_tag_id: bool,
) -> String {
    let select_list = if select_tag_id {
        "media.id AS mediaId, tif.tagId AS tagId"
    } else {
        "media.id AS mediaId"
    };
    let distinct_kw = if distinct { "DISTINCT " } else { "" };
    format!(
        "\n    SELECT {distinct_kw}{select_list}\n    FROM tagsInFolders tif\n    INNER JOIN folderPaths fp ON fp.id = tif.folderId\n    INNER JOIN media\n      ON media.mediaTypeId = :mediaTypeId\n      AND {under}\n    WHERE tif.metaId = {meta_key}{tag_predicate}",
        distinct_kw = distinct_kw,
        select_list = select_list,
        under = under_folder_sql(),
        meta_key = meta_key,
        tag_predicate = tag_predicate,
    )
}

pub(crate) fn effective_media_tag_pairs_sql(meta_key: &str, tag_predicate: &str) -> String {
    let media_pred = tag_predicate;
    let folder_pred = tag_predicate.replace("tagId", "tif.tagId");
    format!(
        "(\n    SELECT mediaId, tagId FROM tagsInMedia\n    WHERE metaId = {meta_key}{media_pred}\n    UNION\n    {folder}\n  )",
        meta_key = meta_key,
        media_pred = media_pred,
        folder = folder_inherited_media_select_sql(meta_key, false, &folder_pred, true),
    )
}

fn media_ids_with_any_meta_tag_sql(meta_key: &str) -> String {
    format!(
        "(\n    SELECT DISTINCT mediaId FROM tagsInMedia WHERE metaId = {meta_key}\n    UNION\n    {folder}\n  )",
        meta_key = meta_key,
        folder = folder_inherited_media_select_sql(meta_key, true, "", false),
    )
}

fn media_ids_with_tag_ids_sql(meta_key: &str, tags_key: &str) -> String {
    let pred = format!(" AND tif.tagId IN ({})", tags_key);
    format!(
        "(\n    SELECT DISTINCT mediaId FROM tagsInMedia\n    WHERE metaId = {meta_key} AND tagId IN ({tags_key})\n    UNION\n    {folder}\n  )",
        meta_key = meta_key,
        tags_key = tags_key,
        folder = folder_inherited_media_select_sql(meta_key, true, &pred, false),
    )
}

fn build_media_tag_array_join_result(
    filter: &Value,
    alias: &str,
    meta_key: &str,
    pg: &mut ParamGen,
) -> Option<JoinResult> {
    let null = Value::Null;
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);
    let tag_ids = normalize_tag_ids(val);

    if cond == "is null" {
        return Some(JoinResult::Obj {
            join: format!(
                "LEFT JOIN {any} {alias} ON {alias}.mediaId = media.id",
                any = media_ids_with_any_meta_tag_sql(meta_key),
                alias = alias,
            ),
            where_: format!("{}.mediaId IS NULL", alias),
        });
    }
    if cond == "not null" {
        return Some(JoinResult::Str(format!(
            "INNER JOIN {any} {alias} ON {alias}.mediaId = media.id",
            any = media_ids_with_any_meta_tag_sql(meta_key),
            alias = alias,
        )));
    }
    if tag_ids.is_empty() {
        return None;
    }
    if cond == "not in" {
        let tags_key = pg.next(Value::Array(tag_ids.clone()));
        return Some(JoinResult::Obj {
            join: format!(
                "LEFT JOIN {w} {alias} ON {alias}.mediaId = media.id",
                w = media_ids_with_tag_ids_sql(meta_key, &tags_key),
                alias = alias,
            ),
            where_: format!("{}.mediaId IS NULL", alias),
        });
    }
    if cond == "not in all" {
        let tags_key = pg.next(Value::Array(tag_ids.clone()));
        let count_key = pg.next(Value::from(tag_ids.len() as u64));
        let pairs = effective_media_tag_pairs_sql(meta_key, &format!(" AND tagId IN ({})", tags_key));
        return Some(JoinResult::Obj {
            join: format!(
                "LEFT JOIN (\n        SELECT mediaId FROM {pairs} pairs\n        GROUP BY mediaId\n        HAVING COUNT(DISTINCT tagId) = {count_key}\n      ) {alias} ON {alias}.mediaId = media.id",
                pairs = pairs,
                count_key = count_key,
                alias = alias,
            ),
            where_: format!("{}.mediaId IS NULL", alias),
        });
    }
    if cond == "in all" && tag_ids.len() > 1 {
        let tags_key = pg.next(Value::Array(tag_ids.clone()));
        let count_key = pg.next(Value::from(tag_ids.len() as u64));
        let pairs = effective_media_tag_pairs_sql(meta_key, &format!(" AND tagId IN ({})", tags_key));
        return Some(JoinResult::Str(format!(
            "INNER JOIN (\n      SELECT mediaId FROM {pairs} pairs\n      GROUP BY mediaId\n      HAVING COUNT(DISTINCT tagId) = {count_key}\n    ) {alias} ON {alias}.mediaId = media.id",
            pairs = pairs,
            count_key = count_key,
            alias = alias,
        )));
    }
    if cond == "in only" {
        let tags_key = pg.next(Value::Array(tag_ids.clone()));
        let count_key = pg.next(Value::from(tag_ids.len() as u64));
        let pairs = effective_media_tag_pairs_sql(meta_key, "");
        return Some(JoinResult::Str(format!(
            "INNER JOIN (\n      SELECT mediaId FROM {pairs} pairs\n      GROUP BY mediaId\n      HAVING COUNT(DISTINCT tagId) = {count_key}\n        AND COUNT(DISTINCT CASE WHEN tagId IN ({tags_key}) THEN tagId END) = {count_key}\n    ) {alias} ON {alias}.mediaId = media.id",
            pairs = pairs,
            count_key = count_key,
            tags_key = tags_key,
            alias = alias,
        )));
    }
    let tags_key = pg.next(if tag_ids.len() == 1 {
        tag_ids[0].clone()
    } else {
        Value::Array(tag_ids.clone())
    });
    if cond == "in" || cond == "in all" {
        return Some(JoinResult::Str(format!(
            "INNER JOIN {w} {alias} ON {alias}.mediaId = media.id",
            w = media_ids_with_tag_ids_sql(meta_key, &tags_key),
            alias = alias,
        )));
    }
    None
}

fn build_media_tag_array_filter_clause(
    meta_key: &str,
    filter: &Value,
    pg: &mut ParamGen,
) -> Option<String> {
    let null = Value::Null;
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);
    let tag_ids = normalize_tag_ids(val);

    if cond == "is null" {
        return Some(format!(
            "media.id NOT IN {}",
            media_ids_with_any_meta_tag_sql(meta_key)
        ));
    }
    if cond == "not null" {
        return Some(format!(
            "media.id IN {}",
            media_ids_with_any_meta_tag_sql(meta_key)
        ));
    }
    if tag_ids.is_empty() {
        if cond == "not in" {
            return Some("1 = 1".to_string());
        }
        if cond == "not in all" {
            return Some(format!(
                "media.id IN {}",
                media_ids_with_any_meta_tag_sql(meta_key)
            ));
        }
        return Some("0 = 1".to_string());
    }
    let tags_key = pg.next(Value::Array(tag_ids.clone()));
    if cond == "in" {
        return Some(format!(
            "media.id IN {}",
            media_ids_with_tag_ids_sql(meta_key, &tags_key)
        ));
    }
    if cond == "not in" {
        return Some(format!(
            "media.id NOT IN {}",
            media_ids_with_tag_ids_sql(meta_key, &tags_key)
        ));
    }
    if cond == "in all" {
        let count_key = pg.next(Value::from(tag_ids.len() as u64));
        let pairs = effective_media_tag_pairs_sql(meta_key, &format!(" AND tagId IN ({})", tags_key));
        return Some(format!(
            "media.id IN (\n      SELECT mediaId FROM {pairs} pairs\n      GROUP BY mediaId\n      HAVING COUNT(DISTINCT tagId) = {count_key}\n    )",
            pairs = pairs,
            count_key = count_key,
        ));
    }
    if cond == "in only" {
        let count_key = pg.next(Value::from(tag_ids.len() as u64));
        let pairs = effective_media_tag_pairs_sql(meta_key, "");
        return Some(format!(
            "media.id IN (\n      SELECT mediaId FROM {pairs} pairs\n      GROUP BY mediaId\n      HAVING COUNT(DISTINCT tagId) = {count_key}\n        AND COUNT(DISTINCT CASE WHEN tagId IN ({tags_key}) THEN tagId END) = {count_key}\n    )",
            pairs = pairs,
            count_key = count_key,
            tags_key = tags_key,
        ));
    }
    if cond == "not in all" {
        let count_key = pg.next(Value::from(tag_ids.len() as u64));
        let pairs = effective_media_tag_pairs_sql(meta_key, &format!(" AND tagId IN ({})", tags_key));
        return Some(format!(
            "media.id NOT IN (\n      SELECT mediaId FROM {pairs} pairs\n      GROUP BY mediaId\n      HAVING COUNT(DISTINCT tagId) = {count_key}\n    )",
            pairs = pairs,
            count_key = count_key,
        ));
    }
    None
}

// ---------------------------------------------------------------------------
// countryFilterSql.js
// ---------------------------------------------------------------------------

pub(crate) fn normalize_country_values(val: &Value) -> Vec<Value> {
    match val {
        Value::Array(a) => a
            .iter()
            .filter(|e| !matches!(e, Value::Null) && **e != Value::String(String::new()))
            .cloned()
            .collect(),
        _ => vec![],
    }
}

/// The tag's country list contains the country. `mc_country_has` parses the list like
/// the JS filter (names with commas stay whole); `instr` is an exact, cheap pre-check.
pub(crate) fn build_tag_country_match_sql(tag_alias: &str, country_key: &str) -> String {
    let c = format!("{}.country", tag_alias);
    format!("(instr({c}, {k}) > 0 AND mc_country_has({c}, {k}) = 1)", c = c, k = country_key)
}

/// Number of countries in a stored list (0 for empty).
pub(crate) fn build_country_token_count_sql(country_column: &str) -> String {
    format!("mc_country_count({})", country_column)
}

/// Evaluate country predicates once per tag while preserving per-media early exit.
fn build_media_country_exists_sql(tag_predicate: &str) -> String {
    // DISTINCT prevents flattening; CROSS JOIN keeps each media's short link list first.
    format!(
        "EXISTS (\n    SELECT 1 FROM tagsInMedia tim\n    CROSS JOIN (\n      SELECT DISTINCT t.id FROM tags t WHERE {tag_predicate}\n    ) countryTags\n    WHERE tim.mediaId = media.id AND countryTags.id = tim.tagId\n  )"
    )
}

fn build_media_country_array_clause(filter: &Value, pg: &mut ParamGen) -> Option<String> {
    let null = Value::Null;
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);
    let countries = normalize_country_values(val);

    let country_exists_sql = "EXISTS (\n    SELECT 1 FROM tagsInMedia tim\n    INNER JOIN tags t ON t.id = tim.tagId\n    WHERE tim.mediaId = media.id\n      AND t.country IS NOT NULL\n      AND t.country != ''\n  )";

    if cond == "is null" {
        return Some(format!("NOT {}", country_exists_sql));
    }
    if cond == "not null" {
        return Some(country_exists_sql.to_string());
    }
    if countries.is_empty() {
        if cond == "not in" {
            return Some("1 = 1".to_string());
        }
        if cond == "not in all" {
            return Some(country_exists_sql.to_string());
        }
        return Some("0 = 1".to_string());
    }
    let country_match_clauses: Vec<String> = countries
        .iter()
        .map(|country| {
            let country_key = pg.next(Value::String(js_string_scalar(country)));
            build_tag_country_match_sql("t", &country_key)
        })
        .collect();
    let country_match_any_sql =
        build_media_country_exists_sql(&format!("({})", country_match_clauses.join(" OR ")));
    let country_match_all_sql = country_match_clauses
        .iter()
        .map(|clause| build_media_country_exists_sql(clause))
        .collect::<Vec<_>>()
        .join(" AND ");

    if cond == "in" {
        return Some(country_match_any_sql);
    }
    if cond == "not in" {
        return Some(format!("NOT {}", country_match_any_sql));
    }
    if cond == "in all" {
        return Some(country_match_all_sql);
    }
    if cond == "not in all" {
        return Some(format!("NOT ({})", country_match_all_sql));
    }
    if cond == "in only" {
        let match_count_sql = country_match_clauses
            .iter()
            .map(|clause| format!("CASE WHEN ({}) THEN 1 ELSE 0 END", clause))
            .collect::<Vec<_>>()
            .join(" + ");
        let token_count_sql = build_country_token_count_sql("t.country");
        let no_extra_countries_sql = format!(
            "NOT {}",
            build_media_country_exists_sql(&format!(
                "t.country IS NOT NULL\n        AND t.country != '' AND ({match_count_sql}) < ({token_count_sql})"
            ))
        );
        return Some(format!(
            "({}) AND ({})",
            country_match_all_sql, no_extra_countries_sql
        ));
    }
    None
}

// ---------------------------------------------------------------------------
// ext.js + extFilterSql.js
// ---------------------------------------------------------------------------

pub(crate) fn normalize_ext(v: &Value) -> Option<String> {
    let raw = if is_falsy(v) {
        String::new()
    } else {
        js_string_scalar(v)
    };
    let raw = raw.trim().to_lowercase();
    if raw.is_empty() {
        return None;
    }
    Some(if raw.starts_with('.') {
        raw
    } else {
        format!(".{}", raw)
    })
}

pub(crate) fn parse_ext_list(value: &Value) -> Vec<String> {
    match value {
        Value::Array(a) => a.iter().filter_map(normalize_ext).collect(),
        Value::Null => vec![],
        Value::String(s) if s.is_empty() => vec![],
        other => {
            let s = js_string_scalar(other);
            s.split(',')
                .filter_map(|part| normalize_ext(&Value::String(part.to_string())))
                .collect()
        }
    }
}

fn build_ext_array_clause(filter: &Value, pg: &mut ParamGen) -> Option<String> {
    let null = Value::Null;
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);
    let exts = parse_ext_list(val);

    if cond == "is null" {
        return Some("(media.ext IS NULL OR media.ext = '')".to_string());
    }
    if cond == "not null" {
        return Some("(media.ext IS NOT NULL AND media.ext != '')".to_string());
    }
    if exts.is_empty() {
        if cond == "in" || cond == "in all" || cond == "in only" {
            return Some("0 = 1".to_string());
        }
        if cond == "not in" {
            return Some("1 = 1".to_string());
        }
        if cond == "not in all" {
            return Some("(media.ext IS NOT NULL AND media.ext != '')".to_string());
        }
        return None;
    }
    let ext_keys: Vec<String> = exts
        .iter()
        .map(|ext| pg.next(Value::String(ext.clone())))
        .collect();
    let list_expr = ext_keys.join(", ");
    let column_expr = "LOWER(media.ext)";
    match cond {
        "in" => Some(format!("{} IN ({})", column_expr, list_expr)),
        "not in" => Some(format!(
            "({} NOT IN ({}) OR media.ext IS NULL OR media.ext = '')",
            column_expr, list_expr
        )),
        "in all" | "in only" => {
            if exts.len() == 1 {
                Some(format!("{} IN ({})", column_expr, list_expr))
            } else {
                Some("0 = 1".to_string())
            }
        }
        "not in all" => {
            if exts.len() == 1 {
                Some(format!(
                    "({} != {} OR media.ext IS NULL OR media.ext = '')",
                    column_expr, ext_keys[0]
                ))
            } else {
                Some(format!(
                    "({} NOT IN ({}) OR media.ext IS NULL OR media.ext = '')",
                    column_expr, list_expr
                ))
            }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// watcherFolderPaths.js + normalizeUserPath.js (under-folder patterns)
// ---------------------------------------------------------------------------

fn nfc(s: &str) -> String {
    s.nfc().collect()
}

fn normalize_user_path(value: &str) -> String {
    let result = value.trim();
    let chars: Vec<char> = result.chars().collect();
    if chars.len() < 2 {
        return result.to_string();
    }
    let first = chars[0];
    let last = chars[chars.len() - 1];
    let quoted = (first == '\'' && last == '\'')
        || (first == '"' && last == '"')
        || (first == '\u{2018}' && last == '\u{2019}')
        || (first == '\u{201C}' && last == '\u{201D}')
        || (first == '`' && last == '`');
    if quoted {
        let inner: String = chars[1..chars.len() - 1].iter().collect();
        return inner.trim().to_string();
    }
    result.to_string()
}

/// Simplified Node `path.win32.normalize`: separator unification, duplicate
/// collapse, `.`/`..` resolution, absoluteness preserved. Sufficient for the
/// clean absolute library folder paths the UI sends.
fn win32_normalize(input: &str) -> String {
    // Host `path` semantics: `path.posix` outside Windows.
    #[cfg(not(windows))]
    return crate::paths::posix::normalize(input);
    #[allow(unreachable_code)]
    if input.is_empty() {
        return ".".to_string();
    }
    let s = input.replace('/', "\\");
    let bytes = s.as_bytes();
    let mut drive = String::new();
    let mut body = s.as_str();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        drive = s[..2].to_string();
        body = &s[2..];
    }
    let is_abs = body.starts_with('\\');
    let mut out: Vec<&str> = Vec::new();
    for seg in body.split('\\').filter(|x| !x.is_empty()) {
        if seg == "." {
            continue;
        }
        if seg == ".." {
            if let Some(&last) = out.last() {
                if last != ".." {
                    out.pop();
                    continue;
                }
            }
            if !is_abs {
                out.push("..");
            }
            continue;
        }
        out.push(seg);
    }
    let joined = out.join("\\");
    let mut result = String::new();
    result.push_str(&drive);
    if is_abs {
        result.push('\\');
    }
    result.push_str(&joined);
    if result.is_empty() {
        return ".".to_string();
    }
    result
}

fn path_is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return b.len() >= 3 && (b[2] == b'\\' || b[2] == b'/');
    }
    p.starts_with('\\') || p.starts_with('/')
}

fn path_resolve(normalized: &str) -> String {
    // Absolute library paths (the only case exercised) resolve to themselves.
    if path_is_absolute(normalized) {
        return win32_normalize(normalized);
    }
    match std::env::current_dir() {
        Ok(cwd) => win32_normalize(&format!("{}{}{}", cwd.to_string_lossy(), std::path::MAIN_SEPARATOR, normalized)),
        Err(_) => win32_normalize(normalized),
    }
}

fn normalize_media_path(value: &str) -> String {
    let user_path = normalize_user_path(value);
    const ZIP_SEP: &str = "!/";
    if let Some(idx) = user_path.find(ZIP_SEP) {
        if idx > 0 {
            let zip_part = nfc(&win32_normalize(&user_path[..idx]));
            let entry_part = nfc(&user_path[idx + ZIP_SEP.len()..].replace('\\', "/"));
            return format!("{}{}{}", zip_part, ZIP_SEP, entry_part);
        }
    }
    nfc(&win32_normalize(&user_path))
}

fn push_unique(target: &mut Vec<String>, value: String) {
    if !target.contains(&value) {
        target.push(value);
    }
}

fn strip_trailing_separators(s: &str) -> String {
    s.trim_end_matches(['\\', '/']).to_string()
}

pub(crate) fn escape_like_pattern(v: &str) -> String {
    v.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

fn build_folder_path_like_patterns(folder_path: &str) -> Vec<String> {
    let normalized = strip_trailing_separators(&normalize_media_path(folder_path));
    if normalized.is_empty() {
        return vec![];
    }
    // `buildFolderPathLikePatterns` (3.3.0): the folder as given and its resolved form, no slash variants.
    let mut prefixes: Vec<String> = vec![normalized.clone()];
    let resolved = strip_trailing_separators(&path_resolve(&normalized));
    if resolved != normalized {
        prefixes.push(resolved);
    }
    let mut patterns: Vec<String> = Vec::new();
    for prefix in &prefixes {
        for sep in ["/", "\\"] {
            push_unique(&mut patterns, format!("{}%", escape_like_pattern(&format!("{}{}", prefix, sep))));
        }
    }
    patterns
}

// ---------------------------------------------------------------------------
// filterSqlCompare.js
// ---------------------------------------------------------------------------

fn compare_number_sql(column_expr: &str, cond: &str, value_key: &str) -> Option<String> {
    let value_expr = format!("CAST({} AS REAL)", column_expr);
    let op = match cond {
        "equal" | "=" => "=",
        "not equal" | "!==" => "!=",
        "greater than" | ">" => ">",
        "less than" | "<" => "<",
        "greater than or equal" | ">=" => ">=",
        "less than or equal" | "<=" => "<=",
        _ => return None,
    };
    Some(format!("{} {} CAST({} AS REAL)", value_expr, op, value_key))
}

fn build_date_comparison(
    column_expr: &str,
    cond: &str,
    value: &Value,
    pg: &mut ParamGen,
) -> Option<String> {
    let value_key = pg.next(value.clone());
    // The date picker supplies a calendar day: compare whole days. Timestamps are
    // stored in UTC, so their day is taken in local time; plain YYYY-MM-DD values
    // (date fields) are already calendar days.
    let day_only = value.as_str().is_some_and(is_ymd);
    let (column_time, filter_time) = if day_only {
        (
            format!("date({c}, CASE WHEN length({c}) > 10 THEN 'localtime' ELSE '+0 days' END)", c = column_expr),
            format!("date({})", value_key),
        )
    } else {
        (
            format!("CAST(strftime('%s', {}) AS INTEGER)", column_expr),
            format!("CAST(strftime('%s', {}) AS INTEGER)", value_key),
        )
    };
    let op = match cond {
        "equal" | "=" => "=",
        "not equal" | "!==" => "!=",
        "greater than" | ">" => ">",
        "less than" | "<" => "<",
        "greater than or equal" | ">=" => ">=",
        "less than or equal" | "<=" => "<=",
        _ => return None,
    };
    Some(format!("{} {} {}", column_time, op, filter_time))
}

/// `/^\d{4}-\d{2}-\d{2}$/`
pub(crate) fn is_ymd(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

fn string_filter_value(val: &Value) -> String {
    match val {
        Value::Array(a) => match a.first() {
            None | Some(Value::Null) => String::new(),
            Some(v) => js_string_scalar(v),
        },
        Value::Null => String::new(),
        v => js_string_scalar(v),
    }
}

/// `single_read` is for scalar metadata lookups; entity-column predicates keep
/// index-friendly shapes.
fn build_string_comparison(
    column_expr: &str,
    cond: &str,
    val: &Value,
    pg: &mut ParamGen,
    single_read: bool,
) -> Option<String> {
    if cond == "is null" {
        if single_read {
            return Some(format!("COALESCE({c}, '') = ''", c = column_expr));
        }
        return Some(format!("({c} IS NULL OR {c} = '')", c = column_expr));
    }
    if cond == "not null" {
        if single_read {
            return Some(format!("COALESCE({c}, '') != ''", c = column_expr));
        }
        return Some(format!("({c} IS NOT NULL AND {c} != '')", c = column_expr));
    }
    if cond == "regex" {
        let pattern_key = pg.next(Value::String(string_filter_value(val)));
        return Some(format!("regexp({}, {})", pattern_key, column_expr));
    }
    if cond == "equal" || cond == "=" {
        let value_key = pg.next(Value::String(string_filter_value(val)));
        return Some(format!("mc_lower({}) = mc_lower({})", column_expr, value_key));
    }
    if cond == "not equal" || cond == "!==" {
        let value_key = pg.next(Value::String(string_filter_value(val)));
        if single_read {
            return Some(format!(
                "COALESCE(mc_lower({c}) != mc_lower({k}), 1)",
                c = column_expr,
                k = value_key
            ));
        }
        return Some(format!(
            "({c} IS NULL OR mc_lower({c}) != mc_lower({k}))",
            c = column_expr,
            k = value_key
        ));
    }
    if cond == "under folder" {
        let patterns = build_folder_path_like_patterns(&string_filter_value(val));
        if patterns.is_empty() {
            return Some("0 = 1".to_string());
        }
        let clauses: Vec<String> = patterns
            .into_iter()
            .map(|pattern| format!("{} LIKE {} ESCAPE '\\'", column_expr, pg.next(Value::String(pattern))))
            .collect();
        return Some(format!("({})", clauses.join(" OR ")));
    }
    if cond == "starts with" {
        let prefix = string_filter_value(val).to_lowercase();
        let prefix = prefix.trim();
        if prefix.is_empty() {
            return Some("0 = 1".to_string());
        }
        let pattern_key = pg.next(Value::String(format!("{}%", escape_like_pattern(prefix))));
        return Some(format!("mc_lower({}) LIKE {} ESCAPE '\\'", column_expr, pattern_key));
    }
    let normalized = string_filter_value(val).to_lowercase();
    let normalized = normalized.trim();
    // mc_lower: SQLite LOWER/LIKE fold only ASCII; escape so "50%" or "a_b" match literally.
    let pattern_key = pg.next(Value::String(format!("%{}%", escape_like_pattern(normalized))));
    // LIKE stops at NUL, so such patterns still need the explicit emptiness guards.
    let single_read_like = single_read && !normalized.contains('\0');
    // An empty value contains nothing (same as the "empty" condition), even for an empty search text.
    if cond == "includes" || cond == "like" {
        if single_read_like {
            return Some(if normalized.is_empty() {
                format!("{c} != ''", c = column_expr)
            } else {
                format!("mc_lower({c}) LIKE {k} ESCAPE '\\'", c = column_expr, k = pattern_key)
            });
        }
        return Some(format!("({c} != '' AND mc_lower({c}) LIKE {k} ESCAPE '\\')", c = column_expr, k = pattern_key));
    }
    if cond == "excludes" || cond == "not like" {
        if single_read_like {
            return Some(if normalized.is_empty() {
                format!("COALESCE({c}, '') = ''", c = column_expr)
            } else {
                format!(
                    "COALESCE(mc_lower({c}) NOT LIKE {k} ESCAPE '\\', 1)",
                    c = column_expr,
                    k = pattern_key
                )
            });
        }
        return Some(format!(
            "({c} IS NULL OR {c} = '' OR mc_lower({c}) NOT LIKE {k} ESCAPE '\\')",
            c = column_expr,
            k = pattern_key
        ));
    }
    None
}

// ---------------------------------------------------------------------------
// filterTypedColumnSql.js
// ---------------------------------------------------------------------------

fn is_empty_val(val: &Value) -> bool {
    matches!(val, Value::Null) || *val == Value::String(String::new())
}

fn build_boolean_meta_value_clause(value_column: &str, cond: &str) -> String {
    if cond == "!=" {
        format!(
            "NOT (COALESCE({}, '') IN ('1', 1, 'true', 'TRUE'))",
            value_column
        )
    } else {
        format!("COALESCE({}, '') IN ('1', 1, 'true', 'TRUE')", value_column)
    }
}

fn build_boolean_entity_column_clause(column_expr: &str, cond: &str) -> String {
    if cond == "!=" {
        format!(
            "NOT (COALESCE({}, 0) IN (1, '1', 'true', 'TRUE'))",
            column_expr
        )
    } else {
        format!("COALESCE({}, 0) IN (1, '1', 'true', 'TRUE')", column_expr)
    }
}

pub(crate) fn build_typed_meta_value_clause(
    value_column: &str,
    filter: &Value,
    pg: &mut ParamGen,
) -> Option<String> {
    let null = Value::Null;
    let typ = filter.get("type").and_then(|v| v.as_str());
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);

    if typ == Some("boolean") {
        return Some(build_boolean_meta_value_clause(value_column, cond));
    }
    if typ == Some("date") {
        let clause = build_date_comparison(value_column, cond, val, pg);
        return clause.map(|c| format!("({})", c));
    }
    if typ == Some("number") || typ == Some("rating") {
        if is_empty_val(val) {
            return Some("0 = 1".to_string());
        }
        let value_key = pg.next(val.clone());
        let clause = compare_number_sql(&format!("NULLIF({}, '')", value_column), cond, &value_key);
        // Read scalar meta subqueries once; missing/empty values must remain false.
        return clause.map(|c| format!("COALESCE(({}), 0)", c));
    }
    // string + unknown/legacy types: string semantics (single-read for scalar meta)
    let clause = build_string_comparison(value_column, cond, val, pg, true);
    clause.map(|c| format!("({})", c))
}

pub(crate) fn build_typed_entity_column_clause(
    column_expr: &str,
    filter: &Value,
    pg: &mut ParamGen,
) -> Option<String> {
    let null = Value::Null;
    let typ = filter.get("type").and_then(|v| v.as_str());
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);

    if typ == Some("boolean") {
        return Some(build_boolean_entity_column_clause(column_expr, cond));
    }
    if typ == Some("date") {
        return build_date_comparison(column_expr, cond, val, pg);
    }
    if typ == Some("number") || typ == Some("rating") {
        if is_empty_val(val) {
            return Some("0 = 1".to_string());
        }
        let value_key = pg.next(val.clone());
        let clause = compare_number_sql(column_expr, cond, &value_key);
        return clause.map(|c| {
            format!(
                "({col} IS NOT NULL AND {col} != '' AND {clause})",
                col = column_expr,
                clause = c
            )
        });
    }
    // string + unknown column types: string semantics (unwrapped; entity columns)
    build_string_comparison(column_expr, cond, val, pg, false)
}

// ---------------------------------------------------------------------------
// mediaFilterSql.js clause dispatch
// ---------------------------------------------------------------------------

fn sql_column(param: &Value) -> Option<String> {
    let key = js_string_scalar(param);
    let k = key.as_str();
    if MEDIA_COLUMNS.contains(&k) {
        return Some(format!("media.{}", key));
    }
    if VIDEO_COLUMNS.contains(&k) {
        return Some(format!("videoMetadata.{}", key));
    }
    if DIMENSION_COLUMNS.contains(&k) {
        return Some(format!(
            "COALESCE(videoMetadata.{k}, imageMetadata.{k})",
            k = key
        ));
    }
    if IMAGE_ONLY_COLUMNS.contains(&k) {
        return Some(format!("imageMetadata.{}", key));
    }
    None
}

fn build_meta_value_clause(meta_id: f64, filter: &Value, pg: &mut ParamGen) -> Option<String> {
    let meta_key = pg.next(js_num_to_value(meta_id));
    let from = format!(
        "FROM valuesInMedia vim WHERE vim.mediaId = media.id AND vim.metaId = {} LIMIT 1",
        meta_key
    );
    if filter.get("type").and_then(|v| v.as_str()) == Some("date") {
        // Day comparisons read the date and its length; fetch the metadata row once.
        let clause = build_typed_meta_value_clause("vim.value", filter, pg)?;
        return Some(format!("(SELECT {} {})", clause, from));
    }
    let value_column = format!("(SELECT vim.value {})", from);
    build_typed_meta_value_clause(&value_column, filter, pg)
}

fn build_tag_array_clause(meta_id: f64, filter: &Value, pg: &mut ParamGen) -> Option<String> {
    let meta_key = pg.next(js_num_to_value(meta_id));
    build_media_tag_array_filter_clause(&meta_key, filter, pg)
}

fn build_tag_array_join(filter: &Value, alias: &str, pg: &mut ParamGen) -> Option<JoinResult> {
    let meta_id = filter.get("param").and_then(|p| resolve_meta_id(p))?;
    let meta_key = pg.next(js_num_to_value(meta_id));
    build_media_tag_array_join_result(filter, alias, &meta_key, pg)
}

fn build_filter_clause(filter: &Value, pg: &mut ParamGen) -> Option<String> {
    let param = filter.get("param");
    let typ = filter.get("type").and_then(|v| v.as_str());
    let meta_id = param.and_then(|p| resolve_meta_id(p));

    if typ == Some("array") || typ == Some("select") {
        let ps = param.and_then(|v| v.as_str());
        if ps == Some("source") || ps == Some("availability") {
            return crate::services::media_catalog_sources::build_catalog_source_clause(filter, pg);
        }
        if ps == Some("country") {
            return build_media_country_array_clause(filter, pg);
        }
        if ps == Some("ext") {
            return build_ext_array_clause(filter, pg);
        }
        return match meta_id {
            None => None,
            Some(m) => build_tag_array_clause(m, filter, pg),
        };
    }
    if let Some(m) = meta_id {
        return build_meta_value_clause(m, filter, pg);
    }
    match param {
        None | Some(Value::Null) => None,
        Some(p) => match sql_column(p) {
            None => None,
            Some(col) => build_typed_entity_column_clause(&col, filter, pg),
        },
    }
}

// ---------------------------------------------------------------------------
// mediaFilterSql.js active-filter + query assembly
// ---------------------------------------------------------------------------

fn is_active_filter(filter: &Value) -> bool {
    let active = matches!(filter.get("active"), Some(Value::Bool(true)))
        || filter.get("active") == Some(&Value::from(1))
        || filter.get("active") == Some(&Value::String("1".to_string()));
    active && filter.get("cond").map_or(false, is_truthy)
}

fn is_tag_array_filter(filter: &Value) -> bool {
    let typ = filter.get("type").and_then(|v| v.as_str());
    let ps = filter.get("param").and_then(|v| v.as_str());
    (typ == Some("array") || typ == Some("select"))
        && ps != Some("country")
        && ps != Some("ext")
        && filter.get("param").and_then(|p| resolve_meta_id(p)).is_some()
}

fn missing_media_type_result() -> Value {
    let mut out = Map::new();
    out.insert("ok".to_string(), Value::Bool(false));
    out.insert(
        "reason".to_string(),
        Value::String("Missing mediaTypeId".to_string()),
    );
    Value::Object(out)
}

fn unsupported_filter_result(filter: &Value, index: usize) -> Value {
    let reason = format!(
        "Unsupported SQL filter for param={} type={} cond={}",
        js_str_or_undef(filter.get("param")),
        js_str_or_undef(filter.get("type")),
        js_str_or_undef(filter.get("cond")),
    );
    let mut fo = Map::new();
    fo.insert("index".to_string(), Value::from(index as i64));
    if let Some(p) = filter.get("param") {
        fo.insert("param".to_string(), p.clone());
    }
    if let Some(t) = filter.get("type") {
        fo.insert("type".to_string(), t.clone());
    }
    if let Some(c) = filter.get("cond") {
        fo.insert("cond".to_string(), c.clone());
    }
    let mut out = Map::new();
    out.insert("ok".to_string(), Value::Bool(false));
    out.insert("reason".to_string(), Value::String(reason));
    out.insert("filter".to_string(), Value::Object(fo));
    Value::Object(out)
}

pub(crate) fn build_media_filter_query(
    filters: &[Value],
    media_type_id: Option<&Value>,
    ids: &[Value],
    filters_join_raw: Option<&str>,
) -> Value {
    let filters_join = normalize_filters_join_mode(filters_join_raw);

    let missing = match media_type_id {
        None => true,
        Some(Value::Null) => true,
        Some(Value::String(s)) if s.is_empty() => true,
        _ => false,
    };
    if missing {
        return missing_media_type_result();
    }

    let mut pg = ParamGen::new(media_type_id.unwrap().clone());
    let mut base_clauses = vec![
        "media.mediaTypeId = :mediaTypeId".to_string(),
        MEDIA_NOT_IN_TRASH.to_string(),
    ];
    let mut filter_clauses: Vec<String> = Vec::new();
    let mut joins: Vec<String> = Vec::new();
    let mut join_index = 0usize;

    if !ids.is_empty() {
        pg.reps
            .insert("ids".to_string(), Value::Array(ids.to_vec()));
        base_clauses.push("media.id IN (:ids)".to_string());
    }

    let active: Vec<&Value> = filters.iter().filter(|f| is_active_filter(f)).collect();
    for (idx, filter) in active.iter().enumerate() {
        if filters_join != "or" && is_tag_array_filter(filter) {
            let null = Value::Null;
            let val = filter.get("val").unwrap_or(&null);
            let tag_ids = normalize_tag_ids(val);
            let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
            if can_use_tag_array_join(cond, !tag_ids.is_empty()) {
                let alias = format!("tf{}", join_index);
                if let Some(join) = build_tag_array_join(filter, &alias, &mut pg) {
                    apply_tag_array_join_result(join, &mut joins, &mut filter_clauses);
                    join_index += 1;
                    continue;
                }
            }
        }
        match build_filter_clause(filter, &mut pg) {
            Some(clause) => filter_clauses.push(format!("({})", clause)),
            None => return unsupported_filter_result(filter, idx),
        }
    }

    let joined = join_filter_clauses(&filter_clauses, filters_join);
    let mut clauses = base_clauses;
    if !joined.is_empty() {
        clauses.push(joined);
    }

    let mut out = Map::new();
    out.insert("ok".to_string(), Value::Bool(true));
    out.insert("whereSql".to_string(), Value::String(clauses.join(" AND ")));
    out.insert("joinSql".to_string(), Value::String(joins.join("\n")));
    out.insert("needsDistinct".to_string(), Value::Bool(false));
    out.insert("replacements".to_string(), Value::Object(pg.reps));
    Value::Object(out)
}

// ---------------------------------------------------------------------------
// mediaDuplicatesFilterSql.js
// ---------------------------------------------------------------------------

fn resolve_duplicate_column(duplicates_by: &str) -> &'static str {
    match duplicates_by {
        "path" => "path",
        "fingerprint" | "oshash" => "oshash",
        "visualHash" | "visual" => "visualHash",
        "contentHash" => "contentHash",
        _ => "filesize",
    }
}

fn build_duplicate_values_subquery(duplicates_by: &str, join_sql: &str, where_sql: &str) -> String {
    let column = resolve_duplicate_column(duplicates_by);
    let from_sql = if join_sql.is_empty() {
        "media".to_string()
    } else {
        format!("media\n{}", join_sql)
    };
    let value_not_empty = if column == "filesize" {
        "media.filesize > 0".to_string()
    } else {
        format!("media.{c} IS NOT NULL AND media.{c} != ''", c = column)
    };
    format!(
        "SELECT dupVal\n    FROM (\n      SELECT DISTINCT media.id AS id, media.{column} AS dupVal\n      FROM {from}\n      WHERE {where}\n        AND {vne}\n    ) AS scoped_candidates\n    GROUP BY dupVal\n    HAVING COUNT(*) > 1",
        column = column,
        from = from_sql,
        where = where_sql,
        vne = value_not_empty,
    )
}

fn build_duplicate_match_clauses(duplicates_by: &str, subquery: &str) -> Vec<String> {
    let column = resolve_duplicate_column(duplicates_by);
    if column == "filesize" {
        vec![
            "media.filesize > 0".to_string(),
            format!("media.filesize IN ({})", subquery),
        ]
    } else {
        vec![
            format!("media.{c} IS NOT NULL AND media.{c} != ''", c = column),
            format!("media.{c} IN ({sub})", c = column, sub = subquery),
        ]
    }
}

fn get_array(options: &Value, key: &str) -> Vec<Value> {
    match options.get(key) {
        Some(Value::Array(a)) => a.clone(),
        _ => vec![],
    }
}

fn build_duplicates_filter_query(options: &Value) -> Value {
    let ids = get_array(options, "ids");
    let duplicates_by_raw = options
        .get("duplicates_by")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let duplicates_by = if duplicates_by_raw.is_empty() {
        "filesize"
    } else {
        duplicates_by_raw
    };
    let filters = get_array(options, "filters");
    let filters_join = options.get("filtersJoin").and_then(|v| v.as_str());
    let media_type_id = options.get("mediaTypeId");

    let scope = build_media_filter_query(&filters, media_type_id, &[], filters_join);
    if scope.get("ok") != Some(&Value::Bool(true)) {
        return scope;
    }
    let mut reps = scope
        .get("replacements")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let scope_where = scope
        .get("whereSql")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let scope_join = scope
        .get("joinSql")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut clauses = vec![scope_where.clone()];
    let subquery = build_duplicate_values_subquery(duplicates_by, &scope_join, &scope_where);
    clauses.extend(build_duplicate_match_clauses(duplicates_by, &subquery));
    if !ids.is_empty() {
        reps.insert("ids".to_string(), Value::Array(ids.clone()));
        clauses.push("media.id IN (:ids)".to_string());
    }

    let mut out = Map::new();
    out.insert("ok".to_string(), Value::Bool(true));
    out.insert("whereSql".to_string(), Value::String(clauses.join(" AND ")));
    out.insert("joinSql".to_string(), Value::String(scope_join));
    out.insert("needsDistinct".to_string(), Value::Bool(false));
    out.insert("replacements".to_string(), Value::Object(reps));
    Value::Object(out)
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

pub fn resolve_media_filter_query(options: &Value) -> Value {
    if is_truthy(options.get("find_duplicates").unwrap_or(&Value::Null)) {
        return build_duplicates_filter_query(options);
    }
    let filters = get_array(options, "filters");
    let ids = get_array(options, "ids");
    let filters_join = options.get("filtersJoin").and_then(|v| v.as_str());
    let media_type_id = options.get("mediaTypeId");
    build_media_filter_query(&filters, media_type_id, &ids, filters_join)
}

pub fn get_media_filter_sql_fallback_reason(options: &Value) -> Option<String> {
    let result = resolve_media_filter_query(options);
    if result.get("ok") == Some(&Value::Bool(true)) {
        None
    } else {
        result
            .get("reason")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    }
}

pub fn can_use_sql_media_loader(options: &Value) -> bool {
    resolve_media_filter_query(options).get("ok") == Some(&Value::Bool(true))
}

// ---------------------------------------------------------------------------
// FROM / metadata-join / navigation helpers (mediaFilterSql.js)
// ---------------------------------------------------------------------------

/// `NAVIGATION_SELECT` — the light projection used for list navigation strips
/// and the id-only loader's `includeNavigation` path.
const NAVIGATION_SELECT: &str = "SELECT\n  EXISTS (SELECT 1 FROM verifiedMediaCopies mc WHERE mc.mediaId = media.id) AS hasCopies,\n  media.id,\n  media.path,\n  media.name,\n  media.basename,\n  media.ext,\n  media.mediaTypeId,\n  media.filesize,\n  COALESCE(videoMetadata.width, imageMetadata.width) AS width,\n  COALESCE(videoMetadata.height, imageMetadata.height) AS height,\n  videoMetadata.duration,\n  media.rating,\n  media.favorite,\n  media.views,\n  media.viewedAt,\n  videoMetadata.time";

pub fn get_navigation_select() -> &'static str {
    NAVIGATION_SELECT
}

/// `normalizeActiveFilters(filters)` — keep only `active && cond` filters.
pub fn normalize_active_filters(filters: &[Value]) -> Vec<Value> {
    filters
        .iter()
        .filter(|f| is_active_filter(f))
        .cloned()
        .collect()
}

/// `filterRequiresMetadataJoin(filter)` — a non-tag, non-meta scalar filter on a
/// video/dimension/image-only column forces the metadata joins.
fn filter_requires_metadata_join(filter: &Value) -> bool {
    let param = filter.get("param");
    if param.and_then(resolve_meta_id).is_some() {
        return false;
    }
    let typ = filter.get("type").and_then(|v| v.as_str());
    if typ == Some("array") || typ == Some("select") {
        return false;
    }
    match param {
        None | Some(Value::Null) => false,
        Some(p) => {
            let key = js_string_scalar(p);
            let k = key.as_str();
            VIDEO_COLUMNS.contains(&k)
                || DIMENSION_COLUMNS.contains(&k)
                || IMAGE_ONLY_COLUMNS.contains(&k)
        }
    }
}

/// `requiresMetadataJoinForFilters(filters)`.
pub fn requires_metadata_join_for_filters(filters: &[Value]) -> bool {
    normalize_active_filters(filters)
        .iter()
        .any(filter_requires_metadata_join)
}

/// `requiresMetadataJoinForSort(sortBy)`.
pub fn requires_metadata_join_for_sort(sort_by: &str) -> bool {
    VIDEO_COLUMNS.contains(&sort_by)
        || DIMENSION_COLUMNS.contains(&sort_by)
        || IMAGE_ONLY_COLUMNS.contains(&sort_by)
}

/// `getMediaFromClause(needsMetadataJoin, joinSql)`.
pub fn get_media_from_clause(needs_metadata_join: bool, join_sql: &str) -> String {
    let tag_joins = if join_sql.is_empty() {
        String::new()
    } else {
        format!("\n{join_sql}")
    };
    if needs_metadata_join {
        format!(
            "FROM media{tag_joins}\nLEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\nLEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId"
        )
    } else if !tag_joins.is_empty() {
        format!("FROM media{tag_joins}")
    } else {
        "FROM media".to_string()
    }
}

// ---------------------------------------------------------------------------
// metaValueSort.js + getSortExpression
// ---------------------------------------------------------------------------

pub(crate) fn build_meta_value_sort_sql(value_column: &str, meta_type: &str) -> String {
    if meta_type == "number" || meta_type == "rating" {
        format!("CAST(COALESCE({}, '0') AS REAL)", value_column)
    } else if meta_type == "boolean" {
        format!(
            "CASE WHEN COALESCE({}, '') IN ('1', 1, 'true', 'TRUE') THEN 1 ELSE 0 END",
            value_column
        )
    } else {
        format!("COALESCE({}, '')", value_column)
    }
}

fn build_media_meta_sort_expression(meta_id: f64, meta_type: &str) -> String {
    let value_column = format!(
        "(SELECT vim.value FROM valuesInMedia vim WHERE vim.mediaId = media.id AND vim.metaId = {} LIMIT 1)",
        js_num_to_string(meta_id)
    );
    build_meta_value_sort_sql(&value_column, meta_type)
}

fn sort_column(sort_by: &str) -> Option<&'static str> {
    Some(match sort_by {
        "id" => "media.id",
        "rating" => "media.rating",
        "favorite" => "media.favorite",
        "bookmark" => "media.bookmark",
        "views" => "media.views",
        "viewedAt" => "media.viewedAt",
        "createdAt" => "media.createdAt",
        "updatedAt" => "media.updatedAt",
        "mediaCreatedAt" => "media.mediaCreatedAt",
        "name" => "media.name",
        "path" => "media.path",
        "filesize" => "media.filesize",
        "basename" => "media.basename",
        "ext" => "media.ext",
        "duration" => "videoMetadata.duration",
        "bitrate" => "videoMetadata.bitrate",
        "codec" => "videoMetadata.codec",
        "fps" => "videoMetadata.fps",
        "time" => "videoMetadata.time",
        "width" => "COALESCE(videoMetadata.width, imageMetadata.width)",
        "height" => "COALESCE(videoMetadata.height, imageMetadata.height)",
        "orientation" => "imageMetadata.orientation",
        _ => return None,
    })
}

pub fn get_sort_expression(sort_by: &str, sort_meta_type: Option<&str>) -> String {
    if sort_by == "shuffle" {
        return "RANDOM()".to_string();
    }
    if sort_by == "tagCount" || sort_by == "numberOfTags" || sort_by == "assignedTagCount" {
        return "(SELECT COUNT(*) FROM tagsInMedia WHERE tagsInMedia.mediaId = media.id)".to_string();
    }
    let meta_id = resolve_meta_id(&Value::String(sort_by.to_string()));
    let meta_type_truthy = matches!(sort_meta_type, Some(t) if !t.is_empty());
    if let (Some(m), true) = (meta_id, meta_type_truthy) {
        return build_media_meta_sort_expression(m, sort_meta_type.unwrap());
    }
    sort_column(sort_by)
        .unwrap_or("media.id")
        .to_string()
}

/// `metaId.resolveMetaId(param)` — exposed for the items loader's
/// `resolveSortMetaType` (a `sortBy` that names a meta id resolves its type).
pub fn resolve_meta_id_param(param: &Value) -> Option<f64> {
    resolve_meta_id(param)
}

// ---------------------------------------------------------------------------
// Parity test against the Node oracle
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // oracle captured from the Node backend on Windows.
    #[cfg(windows)]
    #[test]
    fn parity_against_node_oracle() {
        let raw = include_str!("media_filter_sql_parity.json");
        let fixture: Value = serde_json::from_str(raw).expect("fixture parses");
        let mut failures: Vec<String> = Vec::new();

        for (i, case) in fixture["filterQuery"]
            .as_array()
            .expect("filterQuery array")
            .iter()
            .enumerate()
        {
            let input = &case["input"];
            let expected = case["expected"].as_str().expect("expected string");
            let got = serde_json::to_string(&resolve_media_filter_query(input)).unwrap();
            if got != expected {
                failures.push(format!(
                    "filterQuery[{}] name={}\n  expected: {}\n  got:      {}",
                    i, case["name"], expected, got
                ));
            }
        }

        for (i, case) in fixture["sort"]
            .as_array()
            .expect("sort array")
            .iter()
            .enumerate()
        {
            let sort_by = case["sortBy"].as_str().expect("sortBy string");
            let smt = case["sortMetaType"].as_str();
            let expected = case["expected"].as_str().expect("expected string");
            let got = get_sort_expression(sort_by, smt);
            if got != expected {
                failures.push(format!(
                    "sort[{}] sortBy={} sortMetaType={:?}\n  expected: {}\n  got:      {}",
                    i, sort_by, smt, expected, got
                ));
            }
        }

        assert!(
            failures.is_empty(),
            "{} parity mismatch(es):\n{}",
            failures.len(),
            failures.join("\n\n")
        );
    }
}
