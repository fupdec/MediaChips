//! `GET /api/{emby,jellyfin,plex}/profiles` — saved media-server profiles
//! (port of `api/services/mediaServerProfiles.ts` `list()`).
//!
//! Node attaches `<databases>/.source-profiles.sqlite` as `source_profiles`
//! when a library opens; Rust opens that registry read-only on demand. A
//! profile is listed only when its secret exists in the
//! `<databases>/.media-server-secrets` vault (`<id>.enc`).

use std::path::{Path, PathBuf};

use axum::{
    http::header,
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

use crate::runtime;

fn respond(list: Vec<Value>) -> Response {
    ([(header::CACHE_CONTROL, "private, no-store")], Json(Value::Array(list))).into_response()
}

fn is_credential_ref(id: &str) -> bool {
    id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn vault_has(dir: &Path, id: &str) -> bool {
    is_credential_ref(id) && dir.join(format!("{id}.enc")).is_file()
}

pub(crate) fn list_profiles(databases_root: &Path, library_id: &str, provider: &str) -> Vec<Value> {
    let registry = databases_root.join(".source-profiles.sqlite");
    if !registry.is_file() {
        return Vec::new();
    }
    let Ok(conn) = Connection::open_with_flags(&registry, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return Vec::new();
    };
    let sql = "SELECT p.id, p.baseUrl, b.profileId IS NOT NULL AS selected \
               FROM mediaServerProfiles p \
               LEFT JOIN mediaServerBindings b ON b.profileId = p.id AND b.libraryId = ?1 \
               WHERE p.provider = ?2 ORDER BY selected DESC, p.baseUrl";
    let Ok(mut stmt) = conn.prepare(sql) else { return Vec::new() };
    let rows = stmt.query_map(rusqlite::params![library_id, provider], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
    });
    let Ok(rows) = rows else { return Vec::new() };
    let vault = databases_root.join(".media-server-secrets");
    rows.flatten()
        .filter(|(id, _, _)| vault_has(&vault, id))
        .map(|(id, base_url, selected)| json!({ "id": id, "baseUrl": base_url, "selected": selected }))
        .collect()
}

fn handle(provider: &str) -> Response {
    let Some(db) = runtime::active_db() else { return respond(Vec::new()) };
    let Some((library_id, _)) = runtime::active_db_identity() else { return respond(Vec::new()) };
    let Some(root): Option<PathBuf> = Path::new(&db).parent().and_then(Path::parent).map(Path::to_path_buf)
    else {
        return respond(Vec::new());
    };
    respond(list_profiles(&root, &library_id, provider))
}

pub async fn emby_profiles() -> Response {
    handle("emby")
}
pub async fn jellyfin_profiles() -> Response {
    handle("jellyfin")
}
pub async fn plex_profiles() -> Response {
    handle("plex")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_profiles_with_secrets_selected_first() {
        let dir = std::env::temp_dir().join(format!("mc-msp-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join(".media-server-secrets"));
        let conn = Connection::open(dir.join(".source-profiles.sqlite")).unwrap();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS mediaServerProfiles (id TEXT PRIMARY KEY, provider TEXT NOT NULL, baseUrl TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS mediaServerBindings (libraryId TEXT NOT NULL, provider TEXT NOT NULL, profileId TEXT NOT NULL);
             DELETE FROM mediaServerProfiles; DELETE FROM mediaServerBindings;
             INSERT INTO mediaServerProfiles VALUES
               ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa','emby','http://b'),
               ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb','emby','http://a'),
               ('cccccccc-cccc-cccc-cccc-cccccccccccc','emby','http://c'),
               ('dddddddd-dddd-dddd-dddd-dddddddddddd','plex','http://d');
             INSERT INTO mediaServerBindings VALUES ('lib1','emby','aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa');",
        )
        .unwrap();
        drop(conn);
        for id in ["aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"] {
            std::fs::write(dir.join(".media-server-secrets").join(format!("{id}.enc")), b"x").unwrap();
        }
        let list = list_profiles(&dir, "lib1", "emby");
        assert_eq!(
            Value::Array(list),
            json!([
                {"id":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","baseUrl":"http://b","selected":1},
                {"id":"bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb","baseUrl":"http://a","selected":0}
            ])
        );
        assert!(list_profiles(&dir, "lib1", "plex").is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
