//! Port of `api/services/mediaGroupBySql.ts` + `api/db/mediaGroupByFunctions.ts`:
//! SQL group keys / ordering / summaries for grouped media lists.

use std::collections::HashMap;

use rusqlite::functions::FunctionFlags;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::services::items_group_by as igb;
use crate::services::media_filter_sql as mfs;
use crate::services::media_items_loader as mil;

const SQL_MEDIA_GROUP_BY: &[&str] = &[
    "rating", "favorite", "ext", "filesize", "duration", "views", "codec", "fps", "bitrate", "resolution",
    "dateDay", "dateMonth", "dateYear", "path", "diskRoot", "firstLetter",
];

const DURATION_ORDER: &[&str] = &["lt1m", "1_10m", "10_30m", "30_60m", "1_2h", "2_3h", "3_5h", "5_10h", "gte10h"];
const RESOLUTION_ORDER: &[&str] = &["sd", "720p", "1080p", "1440p", "2160p"];

pub struct GroupPlan {
    pub group_key_expr: String,
    pub join_sql: String,
    pub replacements: Map<String, Value>,
    pub label_expr: Option<String>,
    pub meta_id: Option<f64>,
    pub meta_type: Option<String>,
}

fn is_tag_meta_type(t: Option<&str>) -> bool {
    let t = t.unwrap_or("");
    t.is_empty() || t == "array" || t == "select"
}

fn is_numeric_meta_type(t: Option<&str>) -> bool {
    matches!(t, Some("number") | Some("rating"))
}

fn media_type_present(v: &Value) -> bool {
    !(v.is_null() || v.as_str() == Some(""))
}

/// `registerMediaGroupByFunctions(sqlite)`.
pub fn register_media_group_by_functions(conn: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    let text_arg = |ctx: &rusqlite::functions::Context| -> rusqlite::Result<String> {
        Ok(match ctx.get_raw(0) {
            rusqlite::types::ValueRef::Null => String::new(),
            rusqlite::types::ValueRef::Integer(i) => i.to_string(),
            rusqlite::types::ValueRef::Real(f) => igb::js_num_str(f),
            rusqlite::types::ValueRef::Text(t) | rusqlite::types::ValueRef::Blob(t) => String::from_utf8_lossy(t).into_owned(),
        })
    };
    conn.create_scalar_function("mc_group_parent_path", 1, flags, move |ctx| {
        Ok(igb::parent_path_key(Some(&Value::String(text_arg(ctx)?))))
    })?;
    conn.create_scalar_function("mc_group_disk_root", 1, flags, move |ctx| {
        Ok(igb::disk_root_key(Some(&Value::String(text_arg(ctx)?))))
    })?;
    conn.create_scalar_function("mc_group_first_letter", 1, flags, move |ctx| {
        Ok(igb::first_letter_key(Some(&Value::String(text_arg(ctx)?))))
    })?;
    Ok(())
}

fn date_group_key_sql_expr(group_by: &str, sort_by: &str) -> String {
    let column = format!("media.{}", igb::resolve_date_group_field(sort_by));
    let format = match group_by {
        "dateYear" => "%Y",
        "dateMonth" => "%Y-%m",
        _ => "%Y-%m-%d",
    };
    format!(
        "CASE\n    WHEN {column} IS NULL OR TRIM({column}) = '' THEN '#'\n    WHEN julianday({column}) IS NULL THEN '#'\n    ELSE strftime('{format}', {column}, 'localtime')\n  END"
    )
}

fn threshold_bucket_case(column: &str, buckets: &[(&str, Option<f64>, &str)], unknown_when: &str) -> String {
    let mut branches = vec![format!("WHEN {unknown_when} THEN '#'")];
    for (key, max, _) in buckets {
        match max {
            None => branches.push(format!("ELSE '{key}'")),
            Some(m) => branches.push(format!("WHEN {column} < {} THEN '{key}'", igb::js_num_str(*m))),
        }
    }
    format!("CASE {} END", branches.join(" "))
}

fn fixed_order_case(expr: &str, order: &[&str]) -> String {
    let branches: Vec<String> = order.iter().enumerate().map(|(i, k)| format!("WHEN {expr} = '{k}' THEN {i}")).collect();
    format!("CASE {} ELSE {} END", branches.join(" "), order.len())
}

/// `supportsSqlMediaGroupBy(groupBy, options)`.
pub fn supports_sql_media_group_by(group_by: &str, meta_id: Option<f64>, meta_type: Option<&str>, media_type_id: &Value) -> bool {
    if SQL_MEDIA_GROUP_BY.contains(&group_by) {
        return true;
    }
    if group_by == "pinnedMeta" {
        if !meta_id.is_some_and(f64::is_finite) {
            return false;
        }
        if is_tag_meta_type(meta_type) {
            return media_type_present(media_type_id);
        }
        return true;
    }
    false
}

/// `buildMediaGroupBySqlPlan(groupBy, sortBy, options)`.
pub fn build_media_group_by_sql_plan(
    group_by: &str,
    sort_by: &str,
    meta_id: Option<f64>,
    meta_type: Option<&str>,
    media_type_id: &Value,
) -> Option<GroupPlan> {
    if group_by == "pinnedMeta" {
        let id = meta_id.filter(|v| v.is_finite())?;
        let mut replacements = Map::new();
        replacements.insert("groupMetaId".to_string(), mil::js_number_from_f64(id));
        if is_tag_meta_type(meta_type) {
            if !media_type_present(media_type_id) {
                return None;
            }
            replacements.insert("mediaTypeId".to_string(), media_type_id.clone());
            let pairs = mfs::effective_media_tag_pairs_sql(":groupMetaId", "");
            let join_sql = format!(
                "LEFT JOIN (\n    SELECT mediaId,\n      CAST(tagId AS TEXT) AS groupKey,\n      name AS groupLabel\n    FROM (\n      SELECT pairs.mediaId AS mediaId,\n        pairs.tagId AS tagId,\n        t.name AS name,\n        ROW_NUMBER() OVER (\n          PARTITION BY pairs.mediaId\n          ORDER BY t.name COLLATE NOCASE ASC, pairs.tagId ASC\n        ) AS rn\n      FROM {pairs} pairs\n      INNER JOIN tags t ON t.id = pairs.tagId\n    ) ranked\n    WHERE rn = 1\n  ) AS pinnedGroup ON pinnedGroup.mediaId = media.id"
            );
            return Some(GroupPlan {
                group_key_expr: "COALESCE(pinnedGroup.groupKey, '#')".to_string(),
                join_sql,
                replacements,
                label_expr: Some(
                    "CASE\n      WHEN pinnedGroup.groupKey IS NULL THEN '#'\n      ELSE COALESCE(pinnedGroup.groupLabel, '#' || pinnedGroup.groupKey)\n    END"
                        .to_string(),
                ),
                meta_id: Some(id),
                meta_type: Some(meta_type.filter(|t| !t.is_empty()).unwrap_or("array").to_string()),
            });
        }
        let join_sql = "LEFT JOIN (\n    SELECT mediaId, CAST(value AS TEXT) AS groupKey\n    FROM (\n      SELECT mediaId,\n        value,\n        ROW_NUMBER() OVER (PARTITION BY mediaId ORDER BY rowid ASC) AS rn\n      FROM valuesInMedia\n      WHERE metaId = :groupMetaId\n        AND value IS NOT NULL\n        AND TRIM(CAST(value AS TEXT)) != ''\n    ) ranked\n    WHERE rn = 1\n  ) AS pinnedGroup ON pinnedGroup.mediaId = media.id".to_string();
        return Some(GroupPlan {
            group_key_expr: "COALESCE(pinnedGroup.groupKey, '#')".to_string(),
            join_sql,
            replacements,
            label_expr: Some("COALESCE(pinnedGroup.groupKey, '#')".to_string()),
            meta_id: Some(id),
            meta_type: Some(meta_type.filter(|t| !t.is_empty()).unwrap_or("string").to_string()),
        });
    }
    let expr = build_media_group_key_sql_expr(group_by, sort_by)?;
    Some(GroupPlan {
        group_key_expr: expr,
        join_sql: String::new(),
        replacements: Map::new(),
        label_expr: None,
        meta_id: None,
        meta_type: None,
    })
}

/// `buildMediaGroupKeySqlExpr(groupBy, sortBy)`.
pub fn build_media_group_key_sql_expr(group_by: &str, sort_by: &str) -> Option<String> {
    Some(match group_by {
        "dateDay" | "dateMonth" | "dateYear" => date_group_key_sql_expr(group_by, sort_by),
        "path" => "mc_group_parent_path(media.path)".to_string(),
        "diskRoot" => "mc_group_disk_root(media.path)".to_string(),
        "firstLetter" => "mc_group_first_letter(media.name)".to_string(),
        "rating" => "CASE WHEN media.rating IS NULL OR media.rating <= 0 THEN '0' ELSE CAST(media.rating AS TEXT) END".to_string(),
        "favorite" => "CASE WHEN media.favorite = 1 THEN '1' ELSE '0' END".to_string(),
        "ext" => "CASE\n        WHEN media.ext IS NULL OR TRIM(media.ext) = '' THEN '#'\n        ELSE LOWER(LTRIM(TRIM(media.ext), '.'))\n      END".to_string(),
        "filesize" => threshold_bucket_case("media.filesize", igb::FILESIZE_BUCKETS, "media.filesize IS NULL OR media.filesize < 0"),
        "duration" => "CASE\n        WHEN videoMetadata.duration IS NULL OR videoMetadata.duration < 0 THEN '#'\n        WHEN videoMetadata.duration < 60 THEN 'lt1m'\n        WHEN videoMetadata.duration < 600 THEN '1_10m'\n        WHEN videoMetadata.duration < 1800 THEN '10_30m'\n        WHEN videoMetadata.duration < 3600 THEN '30_60m'\n        WHEN videoMetadata.duration < 7200 THEN '1_2h'\n        WHEN videoMetadata.duration < 10800 THEN '2_3h'\n        WHEN videoMetadata.duration < 18000 THEN '3_5h'\n        WHEN videoMetadata.duration < 36000 THEN '5_10h'\n        ELSE 'gte10h'\n      END".to_string(),
        "views" => threshold_bucket_case("media.views", igb::VIEWS_BUCKETS, "media.views IS NULL OR media.views < 0"),
        "codec" => "CASE\n        WHEN videoMetadata.codec IS NULL OR TRIM(videoMetadata.codec) = '' THEN '#'\n        ELSE LOWER(TRIM(videoMetadata.codec))\n      END".to_string(),
        "fps" => "CASE\n        WHEN videoMetadata.fps IS NULL OR CAST(videoMetadata.fps AS REAL) <= 0 THEN '#'\n        ELSE RTRIM(RTRIM(printf('%.2f', ROUND(CAST(videoMetadata.fps AS REAL) * 100) / 100.0), '0'), '.')\n      END".to_string(),
        "bitrate" => threshold_bucket_case("videoMetadata.bitrate", igb::BITRATE_BUCKETS, "videoMetadata.bitrate IS NULL OR videoMetadata.bitrate <= 0"),
        "resolution" => {
            // Same as getEffectiveVideoHeight (shared/itemsGroupBy), RESOLUTION_WIDTH_SLACK = 16.
            let short = "CASE\n        WHEN COALESCE(videoMetadata.width, imageMetadata.width) IS NULL\n          OR COALESCE(videoMetadata.height, imageMetadata.height) IS NULL\n          OR COALESCE(videoMetadata.width, imageMetadata.width) <= 0\n          OR COALESCE(videoMetadata.height, imageMetadata.height) <= 0\n        THEN NULL\n        ELSE MAX(\n          MIN(\n            COALESCE(videoMetadata.width, imageMetadata.width),\n            COALESCE(videoMetadata.height, imageMetadata.height)\n          ),\n          MAX(\n            COALESCE(videoMetadata.width, imageMetadata.width),\n            COALESCE(videoMetadata.height, imageMetadata.height)\n          ) * 9.0 / 16 + 16\n        )\n      END";
            format!(
                "CASE\n        WHEN ({short}) IS NULL THEN '#'\n        WHEN ({short}) < 720 THEN 'sd'\n        WHEN ({short}) < 1080 THEN '720p'\n        WHEN ({short}) < 1440 THEN '1080p'\n        WHEN ({short}) < 2160 THEN '1440p'\n        ELSE '2160p'\n      END"
            )
        }
        _ => return None,
    })
}

/// `buildMediaGroupOrderSqlExpr(groupKeyExpr, groupBy, direction, options)`.
pub fn build_media_group_order_sql_expr(
    expr: &str,
    group_by: &str,
    direction: &str,
    label_expr: Option<&str>,
    meta_type: Option<&str>,
) -> String {
    let desc = direction.to_lowercase() == "desc";
    let dir = if desc { "DESC" } else { "ASC" };
    let hash_last = format!("CASE WHEN {expr} = '#' THEN 1 ELSE 0 END ASC");
    let fixed = |order: Vec<&str>| format!("{hash_last}, {} {dir}", fixed_order_case(expr, &order));
    match group_by {
        "favorite" => format!("{expr} {}", if desc { "ASC" } else { "DESC" }),
        "filesize" => fixed(igb::FILESIZE_BUCKETS.iter().map(|b| b.0).collect()),
        "duration" => fixed(DURATION_ORDER.to_vec()),
        "views" => fixed(igb::VIEWS_BUCKETS.iter().map(|b| b.0).collect()),
        "bitrate" => fixed(igb::BITRATE_BUCKETS.iter().map(|b| b.0).collect()),
        "resolution" => fixed(RESOLUTION_ORDER.to_vec()),
        "rating" | "fps" => format!("{hash_last}, CAST({expr} AS REAL) {dir}"),
        "dateDay" | "dateMonth" | "dateYear" => format!("{hash_last}, {expr} {dir}"),
        "pinnedMeta" if is_numeric_meta_type(meta_type) => format!("{hash_last}, CAST({expr} AS REAL) {dir}"),
        "pinnedMeta" if is_tag_meta_type(meta_type) && label_expr.is_some() => {
            format!("{hash_last}, {} COLLATE NOCASE {dir}", label_expr.unwrap_or_default())
        }
        _ => format!("{hash_last}, {expr} COLLATE NOCASE {dir}"),
    }
}

fn bucket_sample(buckets: &[(&str, Option<f64>, &str)], key: &str, unknown: f64, top: f64, min: f64) -> f64 {
    match buckets.iter().find(|b| b.0 == key) {
        None => unknown,
        Some((_, None, _)) => top,
        Some((_, Some(m), _)) => (m - 1.0).max(min),
    }
}

fn obj(pairs: Vec<(&str, Value)>) -> Value {
    Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn num_val(f: f64) -> Value {
    mil::js_number_from_f64(f)
}

/// `stubItemForGroupKey(groupBy, key, options)`.
fn stub_item_for_group_key(group_by: &str, key: &str, meta_id: Option<f64>, meta_type: Option<&str>) -> Value {
    let hash = key == "#";
    let key_num = || mil::js_number_of(&Value::String(key.to_string())).unwrap_or(f64::NAN);
    let nan_or = |f: f64| if f.is_finite() { num_val(f) } else { Value::Null };
    match group_by {
        "rating" => obj(vec![("rating", if key == "0" { Value::from(0) } else { nan_or(key_num()) })]),
        "favorite" => obj(vec![("favorite", Value::from(if key == "1" { 1 } else { 0 }))]),
        "ext" | "codec" => obj(vec![(group_by, Value::String(if hash { String::new() } else { key.to_string() }))]),
        "path" => obj(vec![("path", Value::String(if hash { String::new() } else { format!("{key}/file.mp4") }))]),
        "diskRoot" => {
            let p = if hash {
                String::new()
            } else if key.ends_with('\\') || key.ends_with('/') {
                format!("{key}a.mp4")
            } else {
                format!("{key}/a.mp4")
            };
            obj(vec![("path", Value::String(p))])
        }
        "firstLetter" => obj(vec![("name", Value::String(if hash { "1abc".to_string() } else { format!("{key}ame") }))]),
        "filesize" => obj(vec![("filesize", num_val(bucket_sample(igb::FILESIZE_BUCKETS, key, -1.0, 50.0 * 1024.0 * 1024.0 * 1024.0, 0.0)))]),
        "duration" => {
            let samples = [30.0, 120.0, 900.0, 2400.0, 5400.0, 9000.0, 14400.0, 21600.0, 40000.0];
            let d = DURATION_ORDER.iter().position(|k| *k == key).map_or(-1.0, |i| samples[i]);
            obj(vec![("duration", num_val(d))])
        }
        "views" => obj(vec![("views", num_val(bucket_sample(igb::VIEWS_BUCKETS, key, -1.0, 1001.0, 0.0)))]),
        "fps" => obj(vec![("fps", if hash { Value::from(0) } else { nan_or(key_num()) })]),
        "bitrate" => obj(vec![("bitrate", num_val(bucket_sample(igb::BITRATE_BUCKETS, key, 0.0, 50_000_000.0, 1.0)))]),
        "resolution" => {
            let dims = [(640, 480), (1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];
            let (w, h) = RESOLUTION_ORDER.iter().position(|k| *k == key).map_or((0, 0), |i| dims[i]);
            obj(vec![("width", Value::from(w)), ("height", Value::from(h))])
        }
        "dateYear" | "dateMonth" | "dateDay" => {
            if hash {
                return obj(vec![("createdAt", Value::Null)]);
            }
            let s = match group_by {
                "dateYear" => format!("{key}-06-15T12:00:00.000Z"),
                "dateMonth" => format!("{key}-15T12:00:00.000Z"),
                _ => format!("{key}T12:00:00.000Z"),
            };
            obj(vec![("createdAt", Value::String(s))])
        }
        "pinnedMeta" => {
            let Some(id) = meta_id.filter(|v| v.is_finite()).filter(|_| !hash) else {
                return obj(vec![("tags", Value::Array(vec![])), ("values", Value::Array(vec![]))]);
            };
            if is_tag_meta_type(meta_type) {
                let t = key_num();
                let tags = if t.is_finite() { vec![obj(vec![("tagId", num_val(t)), ("metaId", num_val(id))])] } else { vec![] };
                return obj(vec![("tags", Value::Array(tags)), ("values", Value::Array(vec![]))]);
            }
            obj(vec![
                ("tags", Value::Array(vec![])),
                ("values", Value::Array(vec![obj(vec![("metaId", num_val(id)), ("value", Value::String(key.to_string()))])])),
            ])
        }
        _ => Value::Object(Map::new()),
    }
}

fn group_options(meta_id: Option<f64>, meta_type: Option<&str>, tag_names: Option<HashMap<i64, String>>, direction: &str) -> igb::GroupOptions {
    igb::GroupOptions {
        meta_id,
        meta_type: meta_type.map(str::to_string),
        tag_names,
        direction: direction.to_string(),
    }
}

/// `buildMediaGroupSummariesFromRows(rows, groupBy, sortBy, direction, options)`.
pub fn build_media_group_summaries_from_rows(
    rows: &[Value],
    group_by: &str,
    sort_by: &str,
    direction: &str,
    meta_id: Option<f64>,
    meta_type: Option<&str>,
) -> Vec<Value> {
    let mut summaries: Vec<Value> = rows
        .iter()
        .map(|row| {
            let key = match row.get("groupKey") {
                None | Some(Value::Null) => "#".to_string(),
                Some(v) => igb::js_string_nullish(Some(v)),
            };
            let group_label = match row.get("groupLabel") {
                None | Some(Value::Null) => None,
                Some(v) => Some(igb::js_string_nullish(Some(v))),
            };
            let stub = stub_item_for_group_key(group_by, &key, meta_id, meta_type);
            let label = match &group_label {
                Some(gl) if !gl.is_empty() && group_by == "pinnedMeta" && key != "#" => gl.clone(),
                _ => {
                    let opts = if group_by == "pinnedMeta" {
                        group_options(meta_id, meta_type, None, direction)
                    } else {
                        igb::GroupOptions::default()
                    };
                    igb::group_key_and_label(&stub, group_by, sort_by, &opts).1
                }
            };
            let count = row.get("count").and_then(mil::js_number_of).filter(|f| f.is_finite()).unwrap_or(0.0);
            let mut m = Map::new();
            m.insert("key".to_string(), Value::String(key.clone()));
            m.insert("label".to_string(), Value::String(label));
            m.insert("count".to_string(), num_val(count));
            if group_by == "pinnedMeta" && meta_id.is_some_and(f64::is_finite) {
                let names = match (&group_label, key != "#") {
                    (Some(gl), true) if !gl.is_empty() => {
                        let k = mil::js_number_of(&Value::String(key.clone())).unwrap_or(f64::NAN);
                        let mut map = HashMap::new();
                        if k.is_finite() {
                            map.insert(k as i64, gl.clone());
                        }
                        Some(map)
                    }
                    _ => None,
                };
                let opts = group_options(meta_id, meta_type, names, direction);
                let (_, _, filter) = igb::group_key_and_label(&stub, "pinnedMeta", sort_by, &opts);
                m.insert("filter".to_string(), filter);
            }
            Value::Object(m)
        })
        .collect();
    let opts = group_options(meta_id, meta_type, None, direction);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    summaries.sort_by(|a, b| igb::compare_group_keys(group_by, &s(a, "key"), &s(b, "key"), &s(a, "label"), &s(b, "label"), &opts));
    summaries
}

/// `buildMediaGroupSummarySql`.
pub fn build_media_group_summary_sql(expr: &str, from: &str, where_clause: &str, label_expr: Option<&str>) -> String {
    let label = label_expr.map(|l| format!(", MAX({l}) AS groupLabel")).unwrap_or_default();
    format!("SELECT {expr} AS groupKey, COUNT(DISTINCT media.id) AS count{label}\n    {from}\n    {where_clause}\n    GROUP BY groupKey")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_and_order() {
        let e = build_media_group_key_sql_expr("filesize", "id").unwrap();
        assert!(e.starts_with("CASE WHEN media.filesize IS NULL OR media.filesize < 0 THEN '#' WHEN media.filesize < 1048576 THEN 'lt1mb'"));
        assert!(e.ends_with("ELSE 'gte50gb' END"));
        assert_eq!(build_media_group_order_sql_expr("k", "favorite", "asc", None, None), "k DESC");
        assert!(build_media_group_key_sql_expr("pinnedMeta", "id").is_none());
        assert!(!supports_sql_media_group_by("pinnedMeta", Some(3.0), Some("array"), &Value::Null));
        assert!(supports_sql_media_group_by("pinnedMeta", Some(3.0), Some("string"), &Value::Null));
    }

    #[test]
    fn summaries_labels_and_sort() {
        let rows = vec![
            serde_json::json!({"groupKey": "#", "count": 2}),
            serde_json::json!({"groupKey": "1080p", "count": 1}),
            serde_json::json!({"groupKey": "sd", "count": 3}),
        ];
        let out = build_media_group_summaries_from_rows(&rows, "resolution", "id", "asc", None, None);
        let keys: Vec<&str> = out.iter().map(|g| g["key"].as_str().unwrap()).collect();
        assert_eq!(keys, vec!["sd", "1080p", "#"]);
        assert_eq!(out[2]["label"], "Unknown resolution");
        let tag_rows = vec![serde_json::json!({"groupKey": "7", "count": 1, "groupLabel": "Zed"})];
        let out = build_media_group_summaries_from_rows(&tag_rows, "pinnedMeta", "id", "asc", Some(2.0), Some("array"));
        assert_eq!(out[0]["label"], "Zed");
        assert_eq!(out[0]["filter"], serde_json::json!({"metaId": 2, "type": "array", "tagIds": [7]}));
    }
}
