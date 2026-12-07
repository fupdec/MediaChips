//! Port of `api/services/tagFilterSql.js` and the tag-side helpers it reaches:
//!
//!   * `tagArrayFilterSql.js` (the generic ctx builders, specialised here to
//!     `TAG_RELATION_LINK` = `{ tagsInTags, parentTagId, tags.id }`)
//!   * `tagDescendantSql.js`  — descendantMediaCountJoinSql
//!   * `filteredListSql.js`   — buildTagIdSelect / buildFilteredCountSql (tags.id)
//!   * `countryFilterSql.buildTagCountryArrayClause`
//!   * `utils/metaValueSort.buildTagMetaSortExpression`
//!
//! The media-side primitives (ParamGen, typed meta/column clauses, country match
//! SQL, meta value sort SQL, metaId resolution, join-mode helpers,
//! normalizeActiveFilters) are reused from `media_filter_sql` unchanged.
//!
//! Pure SQL/string builders only — no DB access (the DB-backed
//! `getTagMediaTypeCounts` lives in `tag_items_loader`). Output parity is about
//! the resulting rows, not the whitespace of the (never-serialised) join SQL, but
//! the templates are transcribed byte-for-byte from the Node source anyway.

#![allow(dead_code)]

use serde_json::{Map, Value};

use crate::services::media_filter_sql as mfs;
use crate::services::media_items_loader as mil;

// `TAG_RELATION_LINK` (tagArrayFilterSql.js).
const LINK_TABLE: &str = "tagsInTags";
const LINK_ID_COLUMN: &str = "parentTagId";
const LINK_ENTITY_REF: &str = "tags.id";

// ---------------------------------------------------------------------------
// tagArrayFilterSql.js — generic ctx builders specialised to TAG_RELATION_LINK
// ---------------------------------------------------------------------------

fn get_tag_array_filter_tag_ids(filter: &Value) -> Vec<Value> {
    mfs::normalize_tag_ids(filter.get("val").unwrap_or(&Value::Null))
}

/// `buildTagArrayJoinResult(TAG_RELATION_LINK, filter, alias, metaKey, nextParam)`.
fn build_tag_array_join_result(
    filter: &Value,
    alias: &str,
    meta_key: &str,
    pg: &mut mfs::ParamGen,
) -> Option<mfs::JoinResult> {
    let null = Value::Null;
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);
    let tag_ids = mfs::normalize_tag_ids(val);
    let (t, idc, eref) = (LINK_TABLE, LINK_ID_COLUMN, LINK_ENTITY_REF);

    if cond == "is null" {
        return Some(mfs::JoinResult::Obj {
            join: format!(
                "LEFT JOIN (\n        SELECT DISTINCT {idc} AS {idc}\n        FROM {t}\n        WHERE metaId = {mk}\n      ) {a} ON {a}.{idc} = {eref}",
                idc = idc, t = t, mk = meta_key, a = alias, eref = eref
            ),
            where_: format!("{a}.{idc} IS NULL", a = alias, idc = idc),
        });
    }
    if cond == "not null" {
        return Some(mfs::JoinResult::Str(format!(
            "INNER JOIN (\n      SELECT DISTINCT {idc}\n      FROM {t}\n      WHERE metaId = {mk}\n    ) {a} ON {a}.{idc} = {eref}",
            idc = idc, t = t, mk = meta_key, a = alias, eref = eref
        )));
    }
    if tag_ids.is_empty() {
        return None;
    }
    if cond == "not in" {
        let tags_key = pg.next(Value::Array(tag_ids.clone()));
        return Some(mfs::JoinResult::Obj {
            join: format!(
                "LEFT JOIN (\n        SELECT DISTINCT {idc} AS {idc}\n        FROM {t}\n        WHERE metaId = {mk} AND tagId IN ({tk})\n      ) {a} ON {a}.{idc} = {eref}",
                idc = idc, t = t, mk = meta_key, tk = tags_key, a = alias, eref = eref
            ),
            where_: format!("{a}.{idc} IS NULL", a = alias, idc = idc),
        });
    }
    if cond == "not in all" {
        let tags_key = pg.next(Value::Array(tag_ids.clone()));
        let count_key = pg.next(Value::from(tag_ids.len() as i64));
        return Some(mfs::JoinResult::Obj {
            join: format!(
                "LEFT JOIN (\n        SELECT {idc}\n        FROM {t}\n        WHERE metaId = {mk} AND tagId IN ({tk})\n        GROUP BY {idc}\n        HAVING COUNT(DISTINCT tagId) = {ck}\n      ) {a} ON {a}.{idc} = {eref}",
                idc = idc, t = t, mk = meta_key, tk = tags_key, ck = count_key, a = alias, eref = eref
            ),
            where_: format!("{a}.{idc} IS NULL", a = alias, idc = idc),
        });
    }
    if cond == "in all" && tag_ids.len() > 1 {
        let tags_key = pg.next(Value::Array(tag_ids.clone()));
        let count_key = pg.next(Value::from(tag_ids.len() as i64));
        return Some(mfs::JoinResult::Str(format!(
            "INNER JOIN (\n      SELECT {idc}\n      FROM {t}\n      WHERE metaId = {mk} AND tagId IN ({tk})\n      GROUP BY {idc}\n      HAVING COUNT(DISTINCT tagId) = {ck}\n    ) {a} ON {a}.{idc} = {eref}",
            idc = idc, t = t, mk = meta_key, tk = tags_key, ck = count_key, a = alias, eref = eref
        )));
    }
    if cond == "in only" {
        let tags_key = pg.next(Value::Array(tag_ids.clone()));
        let count_key = pg.next(Value::from(tag_ids.len() as i64));
        return Some(mfs::JoinResult::Str(format!(
            "INNER JOIN (\n      SELECT {idc}\n      FROM {t}\n      WHERE metaId = {mk}\n      GROUP BY {idc}\n      HAVING COUNT(DISTINCT tagId) = {ck}\n        AND COUNT(DISTINCT CASE WHEN tagId IN ({tk}) THEN tagId END) = {ck}\n    ) {a} ON {a}.{idc} = {eref}",
            idc = idc, t = t, mk = meta_key, tk = tags_key, ck = count_key, a = alias, eref = eref
        )));
    }
    // `tagsKey = nextParam(tagIds.length === 1 ? tagIds[0] : tagIds)` — consumed
    // unconditionally here, before the single-tag / `in` branches.
    let tags_key = if tag_ids.len() == 1 {
        pg.next(tag_ids[0].clone())
    } else {
        pg.next(Value::Array(tag_ids.clone()))
    };
    if tag_ids.len() == 1 {
        return Some(mfs::JoinResult::Str(format!(
            "INNER JOIN {t} {a} ON {a}.{idc} = {eref} AND {a}.metaId = {mk} AND {a}.tagId = {tk}",
            t = t, a = alias, idc = idc, eref = eref, mk = meta_key, tk = tags_key
        )));
    }
    if cond == "in" {
        return Some(mfs::JoinResult::Str(format!(
            "INNER JOIN (\n      SELECT DISTINCT {idc}\n      FROM {t}\n      WHERE metaId = {mk} AND tagId IN ({tk})\n    ) {a} ON {a}.{idc} = {eref}",
            idc = idc, t = t, mk = meta_key, tk = tags_key, a = alias, eref = eref
        )));
    }
    None
}

/// `buildTagArrayFilterClause(TAG_RELATION_LINK, metaKey, filter, nextParam)`.
fn build_tag_array_filter_clause(meta_key: &str, filter: &Value, pg: &mut mfs::ParamGen) -> Option<String> {
    let null = Value::Null;
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);
    let tag_ids = mfs::normalize_tag_ids(val);
    let (t, idc, eref) = (LINK_TABLE, LINK_ID_COLUMN, LINK_ENTITY_REF);

    if cond == "is null" {
        return Some(format!(
            "{eref} NOT IN (\n      SELECT DISTINCT {idc}\n      FROM {t}\n      WHERE metaId = {mk}\n    )",
            eref = eref, idc = idc, t = t, mk = meta_key
        ));
    }
    if cond == "not null" {
        return Some(format!(
            "{eref} IN (\n      SELECT DISTINCT {idc}\n      FROM {t}\n      WHERE metaId = {mk}\n    )",
            eref = eref, idc = idc, t = t, mk = meta_key
        ));
    }
    if tag_ids.is_empty() {
        if cond == "not in" {
            return Some("1 = 1".to_string());
        }
        if cond == "not in all" {
            return Some(format!(
                "{eref} IN (\n        SELECT DISTINCT {idc}\n        FROM {t}\n        WHERE metaId = {mk}\n      )",
                eref = eref, idc = idc, t = t, mk = meta_key
            ));
        }
        return Some("0 = 1".to_string());
    }
    let tags_key = pg.next(Value::Array(tag_ids.clone()));
    if cond == "in" {
        return Some(format!(
            "{eref} IN (\n      SELECT DISTINCT {idc}\n      FROM {t}\n      WHERE metaId = {mk} AND tagId IN ({tk})\n    )",
            eref = eref, idc = idc, t = t, mk = meta_key, tk = tags_key
        ));
    }
    if cond == "not in" {
        return Some(format!(
            "{eref} NOT IN (\n      SELECT DISTINCT {idc}\n      FROM {t}\n      WHERE metaId = {mk} AND tagId IN ({tk})\n    )",
            eref = eref, idc = idc, t = t, mk = meta_key, tk = tags_key
        ));
    }
    if cond == "in all" {
        let count_key = pg.next(Value::from(tag_ids.len() as i64));
        return Some(format!(
            "{eref} IN (\n      SELECT {idc}\n      FROM {t}\n      WHERE metaId = {mk} AND tagId IN ({tk})\n      GROUP BY {idc}\n      HAVING COUNT(DISTINCT tagId) = {ck}\n    )",
            eref = eref, idc = idc, t = t, mk = meta_key, tk = tags_key, ck = count_key
        ));
    }
    if cond == "in only" {
        let count_key = pg.next(Value::from(tag_ids.len() as i64));
        return Some(format!(
            "{eref} IN (\n      SELECT {idc}\n      FROM {t}\n      WHERE metaId = {mk}\n      GROUP BY {idc}\n      HAVING COUNT(DISTINCT tagId) = {ck}\n        AND COUNT(DISTINCT CASE WHEN tagId IN ({tk}) THEN tagId END) = {ck}\n    )",
            eref = eref, idc = idc, t = t, mk = meta_key, tk = tags_key, ck = count_key
        ));
    }
    if cond == "not in all" {
        let count_key = pg.next(Value::from(tag_ids.len() as i64));
        return Some(format!(
            "{eref} NOT IN (\n      SELECT {idc}\n      FROM {t}\n      WHERE metaId = {mk} AND tagId IN ({tk})\n      GROUP BY {idc}\n      HAVING COUNT(DISTINCT tagId) = {ck}\n    )",
            eref = eref, idc = idc, t = t, mk = meta_key, tk = tags_key, ck = count_key
        ));
    }
    None
}

// ---------------------------------------------------------------------------
// tagFilterSql.js
// ---------------------------------------------------------------------------

/// `TAG_COLUMNS` / `sqlColumn(param)`.
fn sql_column(param: &Value) -> Option<String> {
    let key = mfs::js_string_scalar(param);
    match key.as_str() {
        "rating" | "favorite" | "bookmark" | "views" | "viewedAt" | "createdAt" | "updatedAt"
        | "name" | "synonyms" | "country" | "color" => Some(format!("tags.{}", key)),
        _ => None,
    }
}

/// `isTagRelationArrayFilter(filter)`.
fn is_tag_relation_array_filter(filter: &Value) -> bool {
    let typ = filter.get("type").and_then(|v| v.as_str());
    let is_array = typ == Some("array") || typ == Some("select");
    let not_country = filter.get("param").and_then(|v| v.as_str()) != Some("country");
    let has_meta = mfs::resolve_meta_id_param(filter.get("param").unwrap_or(&Value::Null)).is_some();
    is_array && not_country && has_meta
}

/// `buildTagRelationJoin(filter, alias, nextParam)`.
fn build_tag_relation_join(filter: &Value, alias: &str, pg: &mut mfs::ParamGen) -> Option<mfs::JoinResult> {
    let meta_id = mfs::resolve_meta_id_param(filter.get("param").unwrap_or(&Value::Null))?;
    let meta_key = pg.next(mil::js_number_from_f64(meta_id));
    build_tag_array_join_result(filter, alias, &meta_key, pg)
}

/// `buildTagRelationArrayClause(metaId, filter, nextParam)`.
fn build_tag_relation_array_clause(meta_id: f64, filter: &Value, pg: &mut mfs::ParamGen) -> Option<String> {
    let meta_key = pg.next(mil::js_number_from_f64(meta_id));
    build_tag_array_filter_clause(&meta_key, filter, pg)
}

/// `buildMetaValueClause(metaId, filter, nextParam)`.
fn build_meta_value_clause(meta_id: f64, filter: &Value, pg: &mut mfs::ParamGen) -> Option<String> {
    let meta_key = pg.next(mil::js_number_from_f64(meta_id));
    let from = format!(
        "FROM valuesInTags vit WHERE vit.tagId = tags.id AND vit.metaId = {} LIMIT 1",
        meta_key
    );
    if filter.get("type").and_then(|v| v.as_str()) == Some("date") {
        let clause = mfs::build_typed_meta_value_clause("vit.value", filter, pg)?;
        return Some(format!("(SELECT {} {})", clause, from));
    }
    let value_column = format!("(SELECT vit.value {})", from);
    mfs::build_typed_meta_value_clause(&value_column, filter, pg)
}

/// `buildFirstLetterArrayClause(filter, nextParam)`.
fn build_first_letter_array_clause(filter: &Value, pg: &mut mfs::ParamGen) -> Option<String> {
    let letters: Vec<Value> = match filter.get("val") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|e| matches!(e, Value::String(s) if !s.is_empty()))
            .cloned()
            .collect(),
        _ => vec![],
    };
    if letters.is_empty() {
        return None;
    }
    let letters_key = pg.next(Value::Array(letters));
    Some(format!("mc_group_first_letter(tags.name) IN ({})", letters_key))
}

/// `buildTagCountryArrayClause(filter, nextParam)` (countryFilterSql.js).
fn build_tag_country_array_clause(filter: &Value, pg: &mut mfs::ParamGen) -> Option<String> {
    let null = Value::Null;
    let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
    let val = filter.get("val").unwrap_or(&null);
    let countries = mfs::normalize_country_values(val);
    let country_exists_sql = "(tags.country IS NOT NULL AND tags.country != '')";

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
            let country_key = pg.next(Value::String(mfs::js_string_scalar(country)));
            mfs::build_tag_country_match_sql("tags", &country_key)
        })
        .collect();
    let match_all_sql = country_match_clauses
        .iter()
        .map(|c| format!("({})", c))
        .collect::<Vec<_>>()
        .join(" AND ");
    if cond == "in" {
        return Some(format!("({})", country_match_clauses.join(" OR ")));
    }
    if cond == "not in" {
        return Some(format!("NOT ({})", country_match_clauses.join(" OR ")));
    }
    if cond == "in all" {
        return Some(match_all_sql);
    }
    if cond == "not in all" {
        return Some(format!("NOT ({})", match_all_sql));
    }
    if cond == "in only" {
        let token_count_sql = mfs::build_country_token_count_sql("tags.country");
        return Some(format!(
            "({}) AND ({}) = {}",
            match_all_sql,
            token_count_sql,
            countries.len()
        ));
    }
    None
}

/// `buildFilterClause(filter, nextParam)`.
fn build_filter_clause(filter: &Value, pg: &mut mfs::ParamGen) -> Option<String> {
    let null = Value::Null;
    let param = filter.get("param");
    let typ = filter.get("type").and_then(|v| v.as_str());
    let meta_id = mfs::resolve_meta_id_param(param.unwrap_or(&null));

    if typ == Some("array") || typ == Some("select") {
        if param.and_then(|v| v.as_str()) == Some("country") {
            return build_tag_country_array_clause(filter, pg);
        }
        if param.and_then(|v| v.as_str()) == Some("firstLetter") {
            return build_first_letter_array_clause(filter, pg);
        }
        return match meta_id {
            None => None,
            Some(m) => build_tag_relation_array_clause(m, filter, pg),
        };
    }
    if let Some(m) = meta_id {
        return build_meta_value_clause(m, filter, pg);
    }
    match param {
        None | Some(Value::Null) => return None,
        _ => {}
    }
    let column_expr = sql_column(param.unwrap())?;
    mfs::build_typed_entity_column_clause(&column_expr, filter, pg)
}

fn js_string_or_undefined(v: Option<&Value>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(x) => mfs::js_string_scalar(x),
    }
}

/// `buildTagFilterQuery(filters, { metaId, ids, filtersJoin })`. Returns the same
/// shape `resolve_media_filter_query` does: `{ ok, whereSql, joinSql,
/// needsDistinct, replacements }` on success, or `{ ok: false, reason, .. }`.
pub fn build_tag_filter_query(
    filters: &[Value],
    meta_id: &Value,
    ids: &[Value],
    filters_join_raw: Option<&str>,
) -> Value {
    let filters_join = mfs::normalize_filters_join_mode(filters_join_raw);

    // `metaId == null || metaId === ''` → missingMetaIdResult.
    if matches!(meta_id, Value::Null) || meta_id == &Value::String(String::new()) {
        let mut m = Map::new();
        m.insert("ok".to_string(), Value::Bool(false));
        m.insert("reason".to_string(), Value::String("Missing metaId".to_string()));
        return Value::Object(m);
    }

    let mut pg = mfs::ParamGen::new_with_meta_id(meta_id.clone());

    let mut base_clauses: Vec<String> = vec![
        "tags.metaId = :metaId".to_string(),
        "(tags.deletedAt IS NULL OR tags.deletedAt = '')".to_string(),
    ];
    // `if (ids.length) { replacements.ids = ids; baseClauses.push('tags.id IN (:ids)') }`
    // (inserted into replacements before the filter loop allocates :fN keys).
    if !ids.is_empty() {
        pg.insert_rep("ids", Value::Array(ids.to_vec()));
        base_clauses.push("tags.id IN (:ids)".to_string());
    }

    let mut filter_clauses: Vec<String> = Vec::new();
    let mut joins: Vec<String> = Vec::new();
    let mut join_index = 0;

    let active_filters = mfs::normalize_active_filters(filters);
    for filter in &active_filters {
        if filters_join != "or" && is_tag_relation_array_filter(filter) {
            let tag_ids = get_tag_array_filter_tag_ids(filter);
            let cond = filter.get("cond").and_then(|v| v.as_str()).unwrap_or("");
            if mfs::can_use_tag_array_join(cond, !tag_ids.is_empty()) {
                let alias = format!("tf{}", join_index);
                if let Some(join) = build_tag_relation_join(filter, &alias, &mut pg) {
                    mfs::apply_tag_array_join_result(join, &mut joins, &mut filter_clauses);
                    join_index += 1;
                    continue;
                }
            }
        }
        match build_filter_clause(filter, &mut pg) {
            Some(clause) => filter_clauses.push(format!("({})", clause)),
            None => {
                let reason = format!(
                    "Unsupported tag filter: param={} type={} cond={}",
                    js_string_or_undefined(filter.get("param")),
                    js_string_or_undefined(filter.get("type")),
                    js_string_or_undefined(filter.get("cond"))
                );
                let mut m = Map::new();
                m.insert("ok".to_string(), Value::Bool(false));
                m.insert("reason".to_string(), Value::String(reason));
                return Value::Object(m);
            }
        }
    }

    let joined_filters = mfs::join_filter_clauses(&filter_clauses, filters_join);
    let mut clauses = base_clauses;
    if !joined_filters.is_empty() {
        clauses.push(joined_filters);
    }

    let mut m = Map::new();
    m.insert("ok".to_string(), Value::Bool(true));
    m.insert("whereSql".to_string(), Value::String(clauses.join(" AND ")));
    m.insert("joinSql".to_string(), Value::String(joins.join("\n")));
    m.insert("needsDistinct".to_string(), Value::Bool(false));
    m.insert("replacements".to_string(), Value::Object(pg.into_reps()));
    Value::Object(m)
}

/// `resolveTagFilterQuery(options)` — strips `find_duplicates`, forwards the rest.
pub fn resolve_tag_filter_query(options: &Value) -> Value {
    let filters = mil::opt_array(options, "filters");
    let meta_id = options.get("metaId").cloned().unwrap_or(Value::Null);
    let ids = mil::opt_array(options, "ids");
    let filters_join = options.get("filtersJoin").and_then(|v| v.as_str());
    build_tag_filter_query(&filters, &meta_id, &ids, filters_join)
}

/// `getTagFilterSqlFallbackReason(options)`.
pub fn get_tag_filter_sql_fallback_reason(options: &Value) -> Option<String> {
    let result = resolve_tag_filter_query(options);
    if result.get("ok") == Some(&Value::Bool(true)) {
        None
    } else {
        result
            .get("reason")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    }
}

/// `getTagFromClause(joinSql)`.
pub fn get_tag_from_clause(join_sql: &str) -> String {
    if join_sql.is_empty() {
        "FROM tags".to_string()
    } else {
        format!("FROM tags\n{}", join_sql)
    }
}

// ---------------------------------------------------------------------------
// tagDescendantSql.js
// ---------------------------------------------------------------------------

fn descendant_media_count_join_sql(
    link_table: &str,
    alias: &str,
    extra_joins: Option<&str>,
    extra_where: Option<&str>,
) -> String {
    let extra_joins = extra_joins
        .map(|e| format!("\n  {}", e))
        .unwrap_or_default();
    let extra_where = extra_where
        .map(|e| format!("\n    AND {}", e))
        .unwrap_or_default();
    format!(
        "LEFT JOIN (\n  SELECT {lt}.tagId AS id, COUNT(*) AS cnt\n  FROM {lt}{ej}\n  INNER JOIN tags scoped ON scoped.id = {lt}.tagId AND scoped.metaId = :metaId\n  WHERE 1 = 1{ew}\n  GROUP BY {lt}.tagId\n) AS {a} ON {a}.id = tags.id",
        lt = link_table, ej = extra_joins, ew = extra_where, a = alias
    )
}

// ---------------------------------------------------------------------------
// tag sort plan (tagFilterSql.js getTagSortPlan)
// ---------------------------------------------------------------------------

pub struct TagSortPlan {
    pub expression: String,
    pub join_sql: String,
}

fn sort_columns(sort_by: &str) -> &'static str {
    match sort_by {
        "id" => "tags.id",
        "rating" => "tags.rating",
        "favorite" => "tags.favorite",
        "bookmark" => "tags.bookmark",
        "views" => "tags.views",
        "viewedAt" => "tags.viewedAt",
        "createdAt" => "tags.createdAt",
        "updatedAt" => "tags.updatedAt",
        "name" => "tags.name",
        "synonyms" => "tags.synonyms",
        "country" => "tags.country",
        "color" => "tags.color",
        _ => "tags.id",
    }
}

pub fn get_tag_sort_plan(sort_by: &str, sort_meta_type: Option<&str>) -> TagSortPlan {
    if sort_by == "shuffle" {
        return TagSortPlan {
            expression: "RANDOM()".to_string(),
            join_sql: String::new(),
        };
    }
    if sort_by == "mediaCount" || sort_by == "numberOfMedia" || sort_by == "assignmentCount" {
        let media_assign = descendant_media_count_join_sql("tagsInMedia", "tag_sort_media_assign", None, None);
        let join_sql = format!(
            "{}\nLEFT JOIN (\n  SELECT tit.tagId AS id, COUNT(*) AS cnt\n  FROM tagsInTags tit\n  INNER JOIN tags scoped ON scoped.id = tit.tagId AND scoped.metaId = :metaId\n  GROUP BY tit.tagId\n) AS tag_sort_tag_assign ON tag_sort_tag_assign.id = tags.id",
            media_assign
        );
        return TagSortPlan {
            expression: "(COALESCE(tag_sort_media_assign.cnt, 0) + COALESCE(tag_sort_tag_assign.cnt, 0))".to_string(),
            join_sql,
        };
    }
    if sort_by == "videoCount" || sort_by == "numberOfVideos" {
        return TagSortPlan {
            expression: "COALESCE(tag_sort_type_count.cnt, 0)".to_string(),
            join_sql: descendant_media_count_join_sql(
                "tagsInMedia",
                "tag_sort_type_count",
                Some("INNER JOIN media ON media.id = tagsInMedia.mediaId\n  INNER JOIN mediaTypes ON mediaTypes.id = media.mediaTypeId"),
                Some("mediaTypes.type = 'video'"),
            ),
        };
    }
    if sort_by == "imageCount" || sort_by == "numberOfImages" {
        return TagSortPlan {
            expression: "COALESCE(tag_sort_type_count.cnt, 0)".to_string(),
            join_sql: descendant_media_count_join_sql(
                "tagsInMedia",
                "tag_sort_type_count",
                Some("INNER JOIN media ON media.id = tagsInMedia.mediaId\n  INNER JOIN mediaTypes ON mediaTypes.id = media.mediaTypeId"),
                Some("mediaTypes.type = 'image'"),
            ),
        };
    }
    if sort_by == "tagCount" || sort_by == "numberOfTags" || sort_by == "assignedTagCount" {
        return TagSortPlan {
            expression: "COALESCE(tag_sort_nested_count.cnt, 0)".to_string(),
            join_sql: "LEFT JOIN (\n  SELECT tit.parentTagId AS id, COUNT(*) AS cnt\n  FROM tagsInTags tit\n  INNER JOIN tags scoped ON scoped.id = tit.parentTagId AND scoped.metaId = :metaId\n  GROUP BY tit.parentTagId\n) AS tag_sort_nested_count ON tag_sort_nested_count.id = tags.id".to_string(),
        };
    }
    let meta_id = mfs::resolve_meta_id_param(&Value::String(sort_by.to_string()));
    if let (Some(m), Some(meta_type)) = (meta_id, sort_meta_type) {
        // (tagId, metaId) is unique, so the join preserves missing values and row counts.
        return TagSortPlan {
            expression: mfs::build_meta_value_sort_sql("tag_sort_meta.value", meta_type),
            join_sql: format!(
                "LEFT JOIN valuesInTags tag_sort_meta\n  ON tag_sort_meta.tagId = tags.id AND tag_sort_meta.metaId = {}",
                mfs::js_num_to_string(m)
            ),
        };
    }
    TagSortPlan {
        expression: sort_columns(sort_by).to_string(),
        join_sql: String::new(),
    }
}

pub fn get_tag_sort_expression(sort_by: &str, sort_meta_type: Option<&str>) -> String {
    get_tag_sort_plan(sort_by, sort_meta_type).expression
}

// ---------------------------------------------------------------------------
// filteredListSql.js (tag variant)
// ---------------------------------------------------------------------------

pub fn build_tag_id_select(needs_distinct: bool) -> String {
    if needs_distinct {
        "SELECT DISTINCT tags.id".to_string()
    } else {
        "SELECT tags.id".to_string()
    }
}

/// `buildFilteredCountSql(fromClause, whereClause, needsDistinct, idColumn)`.
pub fn build_filtered_count_sql(
    from_clause: &str,
    where_clause: &str,
    needs_distinct: bool,
    id_column: &str,
) -> String {
    if !needs_distinct {
        format!(
            "SELECT COUNT(*) AS totalFiltered\n      {from_clause}\n      {where_clause}"
        )
    } else {
        format!(
            "SELECT COUNT(*) AS totalFiltered\n    FROM (\n      SELECT DISTINCT {id_column}\n      {from_clause}\n      {where_clause}\n    )"
        )
    }
}
