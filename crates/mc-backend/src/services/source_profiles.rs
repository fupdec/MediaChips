//! Port of `api/services/sourceProfiles.ts`: remote-source profiles live in
//! `<databases>/.source-profiles.sqlite`, attached as `source_profiles` to the
//! library connection, so a profile outlives a replaced library file. Node
//! attaches it once per long-lived connection; Rust opens a connection per
//! request, so [`open_library`] repeats the (idempotent) install every time.
//!
//! Gap: Node's one-off `migrateJellyfinProfile` (legacy `jellyfinBaseUrl` /
//! `jellyfinApiKey` settings → media-server profile) is not ported.

use std::path::{Path, PathBuf};

use rusqlite::{functions::FunctionFlags, params, Connection, OptionalExtension};

#[derive(Debug, Clone)]
pub(crate) struct SourceProfile {
    pub id: String,
    pub provider: String,
    pub config: String,
    pub credential_ref: String,
    pub created_at: String,
}

fn row_profile(r: &rusqlite::Row) -> rusqlite::Result<SourceProfile> {
    Ok(SourceProfile {
        id: r.get("id")?,
        provider: r.get("provider")?,
        config: r.get("config")?,
        credential_ref: r.get("credentialRef")?,
        created_at: r.get("createdAt")?,
    })
}

/// `<databases>` (`db.path_databases`) and the library id for a `…/<id>/db.sqlite` path.
pub(crate) fn library_context(db_path: &str) -> Option<(PathBuf, String)> {
    let folder = Path::new(db_path).parent()?;
    let id = folder.file_name()?.to_string_lossy().to_string();
    Some((folder.parent()?.to_path_buf(), id))
}

/// Open the library read-write with `source_profiles` attached.
pub(crate) fn open_library(db_path: &str) -> rusqlite::Result<crate::db::DbConn> {
    let mut conn = crate::db::open_rw(db_path)?;
    // ATTACH and the profile TEMP triggers stay on the connection: never pool it.
    conn.no_reuse();
    if let Some((root, library_id)) = library_context(db_path) {
        install(&conn, &root, &library_id)?;
    }
    Ok(conn)
}

pub(crate) fn has_source_profiles(conn: &Connection) -> bool {
    conn.prepare("PRAGMA database_list")
        .and_then(|mut s| {
            let names: Vec<String> = s.query_map([], |r| r.get::<_, String>(1))?.flatten().collect();
            Ok(names.iter().any(|n| n == "source_profiles"))
        })
        .unwrap_or(false)
}

pub(crate) fn install(conn: &Connection, databases: &Path, library_id: &str) -> rusqlite::Result<()> {
    if has_source_profiles(conn) {
        return Ok(());
    }
    let mut columns: Vec<String> = Vec::new();
    {
        let mut s = conn.prepare("PRAGMA main.table_info(sourceConnections)")?;
        for name in s.query_map([], |r| r.get::<_, String>(1))?.flatten() {
            columns.push(name);
        }
    }
    let has_provider = columns.iter().any(|c| c == "provider");
    let registry = databases.join(".source-profiles.sqlite");
    let _ = std::fs::create_dir_all(databases);
    let _ = std::fs::OpenOptions::new().append(true).create(true).open(&registry);
    conn.execute("ATTACH DATABASE ?1 AS source_profiles", [registry.to_string_lossy().to_string()])?;
    let result = (|| -> rusqlite::Result<()> {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS source_profiles.remoteProfiles (
               id TEXT PRIMARY KEY, provider TEXT NOT NULL, config TEXT NOT NULL,
               credentialRef TEXT NOT NULL, createdAt TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS source_profiles.removedRemoteProfiles (id TEXT PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS source_profiles.libraryProfiles (
               libraryId TEXT NOT NULL, profileId TEXT NOT NULL,
               PRIMARY KEY (libraryId, profileId)
             );
             CREATE TABLE IF NOT EXISTS source_profiles.mediaServerProfiles (
               id TEXT PRIMARY KEY, provider TEXT NOT NULL, baseUrl TEXT NOT NULL,
               UNIQUE (provider, baseUrl)
             );
             CREATE TABLE IF NOT EXISTS source_profiles.mediaServerBindings (
               libraryId TEXT NOT NULL, provider TEXT NOT NULL, profileId TEXT NOT NULL,
               PRIMARY KEY (libraryId, provider)
             );",
        )?;
        if !columns.is_empty() {
            tx.execute_batch(&format!(
                "INSERT OR IGNORE INTO source_profiles.remoteProfiles
                   SELECT id, {}, config, credentialRef, createdAt
                   FROM main.sourceConnections
                   WHERE id NOT IN (SELECT id FROM source_profiles.removedRemoteProfiles);",
                if has_provider { "provider" } else { "'nas'" }
            ))?;
            tx.execute(
                "INSERT OR IGNORE INTO source_profiles.libraryProfiles SELECT ?1, id FROM main.sourceConnections",
                [library_id],
            )?;
            if has_provider {
                tx.execute(
                    "INSERT INTO main.sourceConnections (id, provider, config, credentialRef, createdAt)
                       SELECT p.id, p.provider, p.config, p.credentialRef, p.createdAt
                       FROM source_profiles.remoteProfiles p
                       JOIN source_profiles.libraryProfiles b ON b.profileId = p.id
                       WHERE b.libraryId = ?1
                     ON CONFLICT(id) DO UPDATE SET config = excluded.config, credentialRef = excluded.credentialRef
                       WHERE sourceConnections.provider = excluded.provider
                         AND (sourceConnections.config <> excluded.config OR sourceConnections.credentialRef <> excluded.credentialRef)",
                    [library_id],
                )?;
            }
        }
        tx.commit()?;
        if columns.is_empty() || !has_provider {
            return Ok(());
        }
        let lib = library_id.to_string();
        conn.create_scalar_function("source_profile_library", 0, FunctionFlags::SQLITE_UTF8, move |_| Ok(lib.clone()))?;
        conn.execute_batch(
            "CREATE TEMP TRIGGER save_remote_profile AFTER INSERT ON main.sourceConnections BEGIN
               INSERT INTO remoteProfiles VALUES (NEW.id, NEW.provider, NEW.config, NEW.credentialRef, NEW.createdAt)
                 ON CONFLICT(id) DO UPDATE SET config = NEW.config, credentialRef = NEW.credentialRef
                 WHERE provider = NEW.provider;
               INSERT OR IGNORE INTO libraryProfiles VALUES (source_profile_library(), NEW.id);
             END;
             CREATE TEMP TRIGGER update_remote_profile AFTER UPDATE OF config, credentialRef ON main.sourceConnections BEGIN
               UPDATE remoteProfiles SET config = NEW.config, credentialRef = NEW.credentialRef
                 WHERE id = NEW.id AND provider = NEW.provider;
             END;",
        )
    })();
    if result.is_err() {
        let _ = conn.execute_batch("DETACH DATABASE source_profiles");
    }
    result
}

fn removed_profiles_exist(conn: &Connection, registry: &str) -> bool {
    conn.query_row(
        &format!("SELECT 1 FROM {registry}.sqlite_master WHERE type = 'table' AND name = 'removedRemoteProfiles'"),
        [],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

pub(crate) fn list(conn: &Connection, provider: Option<&str>) -> rusqlite::Result<Vec<SourceProfile>> {
    let attached = has_source_profiles(conn);
    let from = if attached {
        "source_profiles.remoteProfiles p LEFT JOIN main.sourceConnections b ON b.id = p.id"
    } else {
        "main.sourceConnections p"
    };
    let order = if attached { "b.id IS NULL, p.createdAt, p.id" } else { "p.createdAt, p.id" };
    let registry = if attached { "source_profiles" } else { "main" };
    let mut conditions: Vec<String> = Vec::new();
    if provider.is_some() {
        conditions.push("p.provider = ?1".into());
    }
    if removed_profiles_exist(conn, registry) {
        conditions.push(format!("p.id NOT IN (SELECT id FROM {registry}.removedRemoteProfiles)"));
    }
    let where_ = if conditions.is_empty() { String::new() } else { format!("WHERE {}", conditions.join(" AND ")) };
    let sql = format!("SELECT p.* FROM {from} {where_} ORDER BY {order}");
    let mut stmt = conn.prepare(&sql)?;
    let rows = match provider {
        Some(p) => stmt.query_map([p], row_profile)?.collect::<rusqlite::Result<Vec<_>>>()?,
        None => stmt.query_map([], row_profile)?.collect::<rusqlite::Result<Vec<_>>>()?,
    };
    Ok(rows)
}

/// Using a saved profile in a library creates its local binding.
pub(crate) fn bind(conn: &Connection, id: &str, providers: &[&str]) -> rusqlite::Result<Option<SourceProfile>> {
    if !has_source_profiles(conn) {
        return Ok(None);
    }
    let profile = conn
        .query_row("SELECT * FROM source_profiles.remoteProfiles WHERE id = ?1", [id], row_profile)
        .optional()?;
    let Some(profile) = profile else { return Ok(None) };
    if !providers.contains(&profile.provider.as_str()) {
        return Ok(None);
    }
    conn.execute(
        "INSERT INTO main.sourceConnections (id, provider, config, credentialRef, createdAt)
           VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET config = excluded.config, credentialRef = excluded.credentialRef
           WHERE sourceConnections.provider = excluded.provider
             AND (sourceConnections.config <> excluded.config OR sourceConnections.credentialRef <> excluded.credentialRef)",
        params![profile.id, profile.provider, profile.config, profile.credential_ref, profile.created_at],
    )?;
    Ok(Some(profile))
}

pub(crate) fn is_removed(conn: &Connection, id: &str) -> bool {
    let registry = if has_source_profiles(conn) { "source_profiles" } else { "main" };
    removed_profiles_exist(conn, registry)
        && conn
            .query_row(&format!("SELECT 1 FROM {registry}.removedRemoteProfiles WHERE id = ?1"), [id], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some()
}

/// Retain local foreign-key targets for imported media and offline copies.
pub(crate) fn remove(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    let attached = has_source_profiles(conn);
    let registry = if attached { "source_profiles" } else { "main" };
    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(&format!("CREATE TABLE IF NOT EXISTS {registry}.removedRemoteProfiles (id TEXT PRIMARY KEY)"))?;
    tx.execute(&format!("INSERT OR IGNORE INTO {registry}.removedRemoteProfiles VALUES (?1)"), [id])?;
    if attached {
        tx.execute("DELETE FROM source_profiles.libraryProfiles WHERE profileId = ?1", [id])?;
        tx.execute("DELETE FROM source_profiles.remoteProfiles WHERE id = ?1", [id])?;
    }
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_syncs_and_triggers_save_profiles() {
        let root = std::env::temp_dir().join(format!("mc-sp-{}", crate::services::secret_vault::secure_uuid()));
        std::fs::create_dir_all(root.join("lib1")).unwrap();
        let db = root.join("lib1").join("db.sqlite");
        {
            let c = Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE sourceConnections (id TEXT PRIMARY KEY, provider TEXT NOT NULL DEFAULT 'nas', config TEXT NOT NULL, credentialRef TEXT NOT NULL, createdAt TEXT NOT NULL);
                 INSERT INTO sourceConnections VALUES ('a','nas','{}','a','2020');",
            )
            .unwrap();
        }
        let conn = open_library(db.to_str().unwrap()).unwrap();
        assert!(has_source_profiles(&conn));
        conn.execute("INSERT INTO sourceConnections VALUES ('b','dropbox','{\"name\":\"D\"}','b','2021')", []).unwrap();
        let ids: Vec<String> = list(&conn, None).unwrap().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["a", "b"]);
        remove(&conn, "b").unwrap();
        assert!(is_removed(&conn, "b"));
        assert_eq!(list(&conn, None).unwrap().len(), 1);
        drop(conn);
        // A second library sees the global profile and binds it on use.
        std::fs::create_dir_all(root.join("lib2")).unwrap();
        let db2 = root.join("lib2").join("db.sqlite");
        Connection::open(&db2)
            .unwrap()
            .execute_batch("CREATE TABLE sourceConnections (id TEXT PRIMARY KEY, provider TEXT NOT NULL DEFAULT 'nas', config TEXT NOT NULL, credentialRef TEXT NOT NULL, createdAt TEXT NOT NULL);")
            .unwrap();
        let c2 = open_library(db2.to_str().unwrap()).unwrap();
        assert_eq!(list(&c2, None).unwrap().len(), 1);
        assert!(bind(&c2, "a", &["nas"]).unwrap().is_some());
        let n: i64 = c2.query_row("SELECT COUNT(*) FROM main.sourceConnections", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        drop(c2);
        let _ = std::fs::remove_dir_all(root);
    }
}
