//! Port of `api/services/mediaCatalogSources.ts` (SQL side) and
//! `api/utils/catalogSourceFilterValues.ts`.
//!
//! Catalog observations only. None of these expressions opens a source or its vault.

use serde_json::Value;

use crate::services::media_filter_sql::ParamGen;

const FALLBACK_KIND: &str = "CASE
  WHEN media.path LIKE 'nas://%' THEN 'nas'
  WHEN media.path LIKE 'onedrive://%' THEN 'onedrive'
  WHEN media.path LIKE 'dropbox://%' THEN 'dropbox'
  WHEN media.path LIKE 'gdrive://%' THEN 'gdrive'
  WHEN media.path LIKE 'https://%' OR media.path LIKE 'http://%' THEN 'web'
  ELSE 'local' END";
const FALLBACK_CONNECTION: &str = "CASE
  WHEN media.path LIKE 'nas://%' THEN 'connection:' || substr(media.path, 7, 36)
  WHEN media.path LIKE 'onedrive://%' THEN 'connection:' || substr(media.path, 12, 36)
  WHEN media.path LIKE 'dropbox://%' THEN 'connection:' || substr(media.path, 11, 36)
  WHEN media.path LIKE 'gdrive://%/%' THEN 'connection:' || substr(media.path, 10, 36)
  WHEN media.path LIKE 'gdrive://%' THEN 'connection:google-drive'
  ELSE NULL END";
const STORED_TOKENS: &str = "SELECT sc.provider AS value FROM mediaLocations ml
  JOIN sourceConnections sc ON sc.id = ml.connectionId WHERE ml.mediaId = media.id
  UNION SELECT 'connection:' || ml.connectionId FROM mediaLocations ml WHERE ml.mediaId = media.id";
const NO_VERIFIED_COPIES: &str = "NOT EXISTS (SELECT 1 FROM verifiedMediaCopies mc WHERE mc.mediaId = media.id)";
const COPY_TOKENS: &str = "SELECT CASE WHEN mc.path LIKE 'nas://%' THEN 'nas' WHEN mc.path LIKE 'gdrive://%' THEN 'gdrive' WHEN mc.path LIKE 'onedrive://%' THEN 'onedrive' WHEN mc.path LIKE 'dropbox://%' THEN 'dropbox' ELSE 'local' END AS value
  FROM verifiedMediaCopies mc WHERE mc.mediaId = media.id
  UNION SELECT CASE WHEN mc.path LIKE 'nas://%' THEN 'connection:' || substr(mc.path, 7, 36) WHEN mc.path LIKE 'onedrive://%' THEN 'connection:' || substr(mc.path, 12, 36) WHEN mc.path LIKE 'dropbox://%' THEN 'connection:' || substr(mc.path, 11, 36) WHEN mc.path LIKE 'gdrive://%/%' THEN 'connection:' || substr(mc.path, 10, 36) ELSE 'connection:google-drive' END
  FROM verifiedMediaCopies mc WHERE mc.mediaId = media.id AND (mc.path LIKE 'nas://%' OR mc.path LIKE 'gdrive://%' OR mc.path LIKE 'onedrive://%' OR mc.path LIKE 'dropbox://%')";
const NO_LOCATIONS: &str = "NOT EXISTS (SELECT 1 FROM mediaLocations ml WHERE ml.mediaId = media.id)";

/// `CATALOG_SOURCE_TOKENS_SQL` — a JSON array of the card's kinds and `connection:` tokens.
///
/// Same value as Node's expression, with a shortcut for the common card that
/// has no verified copies and no locations: its tokens come from the path
/// alone, so it skips the four-way UNION (a temp b-tree per row). A local path
/// never has a fallback connection, so it is just `["local"]`-style
/// `json_array(kind)`; the rest still go through a UNION so the order matches.
pub(crate) fn catalog_source_tokens_sql() -> String {
    format!(
        "CASE WHEN {NO_VERIFIED_COPIES} AND {NO_LOCATIONS} THEN CASE
  WHEN ({FALLBACK_CONNECTION}) IS NULL THEN json_array({FALLBACK_KIND})
  ELSE (SELECT json_group_array(value) FROM (SELECT {FALLBACK_KIND} AS value UNION SELECT {FALLBACK_CONNECTION})) END
ELSE {} END",
        full_catalog_source_tokens_sql()
    )
}

/// Node's `CATALOG_SOURCE_TOKENS_SQL`, verbatim.
fn full_catalog_source_tokens_sql() -> String {
    format!(
        "(SELECT json_group_array(value) FROM (
  {COPY_TOKENS}
  UNION SELECT value FROM ({STORED_TOKENS}) WHERE {NO_VERIFIED_COPIES}
  UNION SELECT {FALLBACK_KIND} WHERE {NO_VERIFIED_COPIES} AND ({NO_LOCATIONS} OR {FALLBACK_KIND} = 'local')
  UNION SELECT {FALLBACK_CONNECTION} WHERE {NO_VERIFIED_COPIES} AND {NO_LOCATIONS} AND {FALLBACK_CONNECTION} IS NOT NULL
))"
    )
}

/// `CATALOG_AVAILABILITY_SQL` — a card is usable if any original was available;
/// unverified alternatives remain unknown.
pub(crate) fn catalog_availability_sql() -> String {
    format!(
        "CASE
  WHEN NOT ({NO_VERIFIED_COPIES}) THEN CASE
    WHEN EXISTS (SELECT 1 FROM verifiedMediaCopies mc WHERE mc.mediaId = media.id AND mc.availability = 'available') THEN 'available'
    WHEN EXISTS (SELECT 1 FROM verifiedMediaCopies mc WHERE mc.mediaId = media.id AND mc.availability = 'unknown') THEN 'unknown'
    ELSE 'unavailable' END
  WHEN EXISTS (SELECT 1 FROM mediaLocations ml WHERE ml.mediaId = media.id AND ml.availability = 'available') THEN 'available'
  WHEN {NO_LOCATIONS} OR {FALLBACK_KIND} = 'local' OR EXISTS (SELECT 1 FROM mediaLocations ml WHERE ml.mediaId = media.id AND ml.availability = 'unknown') THEN 'unknown'
  ELSE 'unavailable' END"
    )
}

/// `parseCatalogSourceFilterValues(value)` — unique non-empty strings, in order.
pub(crate) fn parse_catalog_source_filter_values(value: Option<&Value>) -> Vec<String> {
    let parsed;
    let value = match value {
        Some(Value::String(s)) => match serde_json::from_str::<Value>(s) {
            Ok(v) => {
                parsed = v;
                &parsed
            }
            Err(_) => return Vec::new(),
        },
        Some(v) => v,
        None => return Vec::new(),
    };
    let mut out: Vec<String> = Vec::new();
    if let Value::Array(items) = value {
        for item in items {
            if let Value::String(s) = item {
                if !s.is_empty() && !out.contains(s) {
                    out.push(s.clone());
                }
            }
        }
    }
    out
}

const CONNECTION_PREFIX: &str = "connection:";

/// `splitCatalogSourceValues(values)` — kinds first, then `connection:` tokens;
/// empty groups are dropped. `(connections, values)` per group.
pub(crate) fn split_catalog_source_values(values: &[String]) -> Vec<(bool, Vec<String>)> {
    let kinds: Vec<String> = values.iter().filter(|v| !v.starts_with(CONNECTION_PREFIX)).cloned().collect();
    let connections: Vec<String> = values.iter().filter(|v| v.starts_with(CONNECTION_PREFIX)).cloned().collect();
    let mut out = Vec::new();
    if !kinds.is_empty() {
        out.push((false, kinds));
    }
    if !connections.is_empty() {
        out.push((true, connections));
    }
    out
}

/// `buildCatalogSourceClause(filter, nextParam)` for the `source` and `availability` filters.
pub(crate) fn build_catalog_source_clause(filter: &Value, pg: &mut ParamGen) -> Option<String> {
    let param = filter.get("param").and_then(Value::as_str);
    let cond = filter.get("cond").and_then(Value::as_str).unwrap_or("");
    let values = parse_catalog_source_filter_values(filter.get("val"));
    let tokens = if param == Some("source") {
        catalog_source_tokens_sql()
    } else {
        format!("json_array({})", catalog_availability_sql())
    };
    if cond == "is null" {
        return Some(format!("json_array_length({tokens}) = 0"));
    }
    if cond == "not null" {
        return Some(format!("json_array_length({tokens}) > 0"));
    }
    if values.is_empty() {
        return match cond {
            "in" | "in all" | "in only" => Some("0 = 1".into()),
            "not in" | "not in all" => Some("1 = 1".into()),
            _ => None,
        };
    }
    if cond == "in only" && param == Some("source") {
        // Kinds and connections are matched separately: a Drive card has both `gdrive` and `connection:google-drive`.
        let groups: Vec<String> = split_catalog_source_values(&values)
            .into_iter()
            .map(|(connections, group)| {
                let keys: Vec<String> = group.into_iter().map(|v| pg.next(Value::String(v))).collect();
                let same_group = format!("value {} 'connection:%'", if connections { "LIKE" } else { "NOT LIKE" });
                let all = keys
                    .iter()
                    .map(|key| format!("EXISTS (SELECT 1 FROM json_each({tokens}) WHERE value = {key})"))
                    .collect::<Vec<_>>()
                    .join(" AND ");
                format!(
                    "(SELECT count(*) FROM json_each({tokens}) WHERE {same_group}) = {} AND {all}",
                    keys.len()
                )
            })
            .collect();
        return Some(format!("({})", groups.join(" AND ")));
    }
    let keys: Vec<String> = values.into_iter().map(|v| pg.next(Value::String(v))).collect();
    let any = format!("EXISTS (SELECT 1 FROM json_each({tokens}) WHERE value IN ({}))", keys.join(", "));
    let all = keys
        .iter()
        .map(|key| format!("EXISTS (SELECT 1 FROM json_each({tokens}) WHERE value = {key})"))
        .collect::<Vec<_>>()
        .join(" AND ");
    match cond {
        "in" => Some(any),
        "not in" => Some(format!("NOT {any}")),
        "in all" => Some(format!("({all})")),
        "not in all" => Some(format!("NOT ({all})")),
        "in only" => Some(format!("(json_array_length({tokens}) = {} AND {all})", keys.len())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use serde_json::json;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT);
             CREATE TABLE sourceConnections (id TEXT PRIMARY KEY, provider TEXT, config TEXT);
             CREATE TABLE mediaLocations (mediaId INTEGER, connectionId TEXT, availability TEXT);
             CREATE TABLE verifiedMediaCopies (mediaId INTEGER, path TEXT, availability TEXT);
             INSERT INTO media VALUES (1, 'C:\\a.mp4'), (2, 'gdrive://file1'), (3, 'nas://11111111-1111-1111-1111-111111111111/x.mp4');
             INSERT INTO verifiedMediaCopies VALUES (3, 'nas://11111111-1111-1111-1111-111111111111/x.mp4', 'available'), (3, 'D:\\x.mp4', 'available');",
        )
        .unwrap();
        conn
    }

    fn matching(conn: &Connection, filter: Value) -> Vec<i64> {
        let mut pg = ParamGen::new_with_meta_id(Value::Null);
        let clause = build_catalog_source_clause(&filter, &mut pg).unwrap();
        let mut sql = format!("SELECT id FROM media WHERE {clause} ORDER BY id");
        let reps = pg.into_reps();
        // Inline the string params; the tests only bind plain tokens.
        for (k, v) in reps.iter().rev() {
            if let Value::String(s) = v {
                sql = sql.replace(&format!(":{k}"), &format!("'{s}'"));
            }
        }
        let mut stmt = conn.prepare(&sql).unwrap();
        stmt.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn source_tokens_shortcut_matches_the_full_expression() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT);
             CREATE TABLE sourceConnections (id TEXT PRIMARY KEY, provider TEXT, config TEXT);
             CREATE TABLE mediaLocations (mediaId INTEGER, connectionId TEXT, availability TEXT);
             CREATE TABLE verifiedMediaCopies (mediaId INTEGER, path TEXT, availability TEXT);
             INSERT INTO sourceConnections VALUES ('c1', 'webdav', '{}'), ('c2', 'nas', '{}');",
        )
        .unwrap();
        let uuid = "11111111-1111-1111-1111-111111111111";
        let paths = [
            r"C:\a.mp4".to_string(),
            "/home/a.mp4".to_string(),
            format!("nas://{uuid}/x.mp4"),
            format!("onedrive://{uuid}/x"),
            format!("dropbox://{uuid}/x"),
            format!("gdrive://{uuid}/file"),
            "gdrive://file1".to_string(),
            "https://example.test/a.mp4".to_string(),
            "http://example.test/a.mp4".to_string(),
        ];
        let mut id = 0;
        for path in &paths {
            // Plain, with a verified copy, with a location, with both.
            for (copy, loc) in [(false, false), (true, false), (false, true), (true, true)] {
                id += 1;
                conn.execute("INSERT INTO media VALUES (?1, ?2)", rusqlite::params![id, path]).unwrap();
                if copy {
                    conn.execute(
                        "INSERT INTO verifiedMediaCopies VALUES (?1, ?2, 'available')",
                        rusqlite::params![id, format!("dropbox://{uuid}/copy")],
                    )
                    .unwrap();
                }
                if loc {
                    conn.execute("INSERT INTO mediaLocations VALUES (?1, 'c1', 'unknown'), (?1, 'c2', 'available')", [id])
                        .unwrap();
                }
            }
        }
        let read = |expr: String| -> Vec<String> {
            let mut stmt = conn.prepare(&format!("SELECT {expr} FROM media ORDER BY id")).unwrap();
            stmt.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        let fast = read(catalog_source_tokens_sql());
        assert_eq!(fast, read(full_catalog_source_tokens_sql()));
        assert_eq!(fast[0], "[\"local\"]");
        assert_eq!(fast[8], format!("[\"connection:{uuid}\",\"nas\"]"));
    }

    #[test]
    fn split_keeps_kinds_before_connections() {
        let v = vec!["connection:a".to_string(), "gdrive".to_string()];
        assert_eq!(
            split_catalog_source_values(&v),
            vec![(false, vec!["gdrive".to_string()]), (true, vec!["connection:a".to_string()])]
        );
        assert!(split_catalog_source_values(&[]).is_empty());
    }

    #[test]
    fn parse_values_dedupes_and_accepts_json_strings() {
        assert_eq!(parse_catalog_source_filter_values(Some(&json!("[\"a\",\"a\",\"\",1,\"b\"]"))), vec!["a", "b"]);
        assert!(parse_catalog_source_filter_values(Some(&json!("nope"))).is_empty());
        assert!(parse_catalog_source_filter_values(None).is_empty());
    }

    #[test]
    fn only_matches_kinds_and_connections_separately() {
        let conn = db();
        // A Drive card carries `gdrive` and `connection:google-drive`; "only Google Drive" still matches it.
        assert_eq!(matching(&conn, json!({"param": "source", "cond": "in only", "val": ["gdrive"]})), vec![2]);
        assert_eq!(matching(&conn, json!({"param": "source", "cond": "in only", "val": ["local"]})), vec![1]);
        // Card 3 has a NAS and a local copy: neither kind alone is "only".
        assert_eq!(matching(&conn, json!({"param": "source", "cond": "in only", "val": ["nas"]})), Vec::<i64>::new());
        assert_eq!(matching(&conn, json!({"param": "source", "cond": "in only", "val": ["nas", "local"]})), vec![3]);
        assert_eq!(
            matching(&conn, json!({"param": "source", "cond": "in only", "val": ["connection:11111111-1111-1111-1111-111111111111"]})),
            vec![3]
        );
        assert_eq!(matching(&conn, json!({"param": "source", "cond": "in", "val": ["nas"]})), vec![3]);
        assert_eq!(matching(&conn, json!({"param": "source", "cond": "in", "val": []})), Vec::<i64>::new());
    }

    #[test]
    fn availability_uses_copies_then_locations() {
        let conn = db();
        assert_eq!(matching(&conn, json!({"param": "availability", "cond": "in", "val": ["available"]})), vec![3]);
        assert_eq!(matching(&conn, json!({"param": "availability", "cond": "in", "val": ["unknown"]})), vec![1, 2]);
    }
}
