//! Auth service — a faithful port of `app/server/auth.js` (`createAuthService`),
//! plus the helpers the `Setting` controller and the `/api/auth/*` routes need.
//!
//! Node binds one `createAuthService(db)` instance (with its own in-memory
//! `sessions` Map) to a single library for the process lifetime. The Rust
//! backend is likewise single-library per process, so the session store is a
//! process-global `OnceLock<Mutex<HashMap>>`. Every security read
//! (`load_security_settings`) hits the database passed per request, so the 10 s
//! `settingsCache` is intentionally skipped: it is an optimisation whose
//! invalidation hook is a no-op here, and always-fresh reads stay faithful to
//! the observable output.
//!
//! Tokens match Node's `crypto.randomBytes(32).toString('hex')` (64 lowercase
//! hex chars) via SQLite `lower(hex(randomblob(32)))`, so no `rand` crate is
//! needed. Session TTL is 7 days; expiry is evaluated lazily on `validate_token`
//! (the periodic sweep Node runs is an implementation detail with no bearing on
//! output).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::{header, HeaderMap};
use rusqlite::Connection;

const SESSION_TTL_MS: u128 = 7 * 24 * 60 * 60 * 1000;

struct Session {
    expires_at: u128,
}

fn store() -> &'static Mutex<HashMap<String, Session>> {
    static S: OnceLock<Mutex<HashMap<String, Session>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Port of `app/server/passwordReset.ts`: the owner proves access to the machine
/// (or the Docker volume) by creating an empty `RESET_PASSWORD` (or
/// `RESET_PASSWORD.txt`) next to `app_storage`; the active library's password is
/// cleared, the lock turned off and the file deleted. Not reachable over HTTP.
const RESET_PASSWORD_FLAG_NAMES: [&str; 2] = ["RESET_PASSWORD", "RESET_PASSWORD.txt"];
const RESET_CHECK_INTERVAL_MS: u128 = 1000;

#[derive(Default)]
struct ResetState {
    last_check_at: u128,
    // A flag that cannot be deleted (read-only mount) is not applied again,
    // otherwise the lock would turn itself off after every new password.
    handled_key: Option<String>,
}

fn reset_state() -> &'static Mutex<ResetState> {
    static S: OnceLock<Mutex<ResetState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(ResetState::default()))
}

/// The data folder (`path.dirname(databasesPath)`); host mode only.
fn reset_data_dir() -> Option<std::path::PathBuf> {
    crate::services::server_host::is_host_mode().then(crate::services::config_file::app_folder_base)
}

/// `applyPendingPasswordReset(force)`: true when a reset was applied.
pub fn apply_pending_password_reset(conn: &Connection, force: bool) -> bool {
    match reset_data_dir() {
        Some(dir) => apply_pending_password_reset_in(conn, &dir, force),
        None => false,
    }
}

fn apply_pending_password_reset_in(conn: &Connection, dir: &std::path::Path, force: bool) -> bool {
    let Ok(mut st) = reset_state().lock() else { return false };
    let current = now_ms();
    if !force && current.saturating_sub(st.last_check_at) < RESET_CHECK_INTERVAL_MS {
        return false;
    }
    st.last_check_at = current;

    let found: Vec<(std::path::PathBuf, u128)> = RESET_PASSWORD_FLAG_NAMES
        .iter()
        .map(|name| dir.join(name))
        .filter_map(|file| {
            let meta = std::fs::metadata(&file).ok()?;
            let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
            Some((file, mtime))
        })
        .collect();
    if found.is_empty() {
        st.handled_key = None;
        return false;
    }
    let key = found.iter().map(|(f, m)| format!("{}:{m}", f.display())).collect::<Vec<_>>().join("|");
    if st.handled_key.as_deref() == Some(key.as_str()) {
        return false;
    }
    let reset = crate::repositories::settings::upsert_by_option(conn, "phrase", Some(""))
        .and_then(|_| crate::repositories::settings::upsert_by_option(conn, "passwordProtection", Some("0")));
    if let Err(e) = reset {
        tracing::error!("Password reset failed, flag file kept: {e}");
        return false;
    }
    st.handled_key = Some(key);
    let mut all_removed = true;
    for (file, _) in &found {
        if let Err(e) = std::fs::remove_file(file) {
            all_removed = false;
            tracing::error!("Password was reset, but {} could not be deleted — remove it manually: {e}", file.display());
        }
    }
    if all_removed {
        st.handled_key = None;
    }
    if let Ok(mut sessions) = store().lock() {
        sessions.clear();
    }
    tracing::warn!("[security] Password of the active library was reset via RESET_PASSWORD");
    true
}

/// The security settings `loadSecuritySettings()` derives from the `settings`
/// table: `passwordProtection = map.passwordProtection === '1'` and
/// `phrase = map.phrase || ''`.
pub struct SecuritySettings {
    pub password_protection: bool,
    pub phrase: String,
}

/// `loadSecuritySettings()` — read every settings row, fold into the two
/// security fields. Reads `option`/`value` directly (equivalent to the repo's
/// `findAll()` + `Object.fromEntries`); `option` is unique so there are no
/// duplicate-key collisions to resolve.
pub fn load_security_settings(conn: &Connection) -> rusqlite::Result<SecuritySettings> {
    apply_pending_password_reset(conn, false);
    let mut stmt = conn.prepare("SELECT option, value FROM settings")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, Option<String>>(0)?,
            r.get::<_, Option<String>>(1)?,
        ))
    })?;
    let mut password_protection = false;
    let mut phrase = String::new();
    for row in rows {
        let (opt, val) = row?;
        match opt.as_deref() {
            // `map.passwordProtection === '1'`
            Some("passwordProtection") => password_protection = val.as_deref() == Some("1"),
            // `map.phrase || ''` — null/undefined/'' all fall back to ''.
            Some("phrase") => phrase = val.unwrap_or_default(),
            _ => {}
        }
    }
    Ok(SecuritySettings {
        password_protection,
        phrase,
    })
}

/// `isAuthRequired()` = `loadSecuritySettings().passwordProtection`.
pub fn is_auth_required(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(load_security_settings(conn)?.password_protection)
}

/// `verifyPassword(password)`: when protection is off, always true; otherwise
/// a strict string equality against the stored phrase.
pub fn verify_password(conn: &Connection, password: &str) -> rusqlite::Result<bool> {
    let s = load_security_settings(conn)?;
    if !s.password_protection {
        return Ok(true);
    }
    Ok(password == s.phrase)
}

/// `createSession()`: mint a 64-hex token and record its TTL.
pub fn create_session(conn: &Connection) -> rusqlite::Result<String> {
    let token: String =
        conn.query_row("SELECT lower(hex(randomblob(32)))", [], |r| r.get(0))?;
    let expires_at = now_ms() + SESSION_TTL_MS;
    store()
        .lock()
        .unwrap()
        .insert(token.clone(), Session { expires_at });
    Ok(token)
}

/// `validateToken(token)`: false for an empty token or an unknown/expired
/// session; expired sessions are dropped on access.
pub fn validate_token(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let mut map = store().lock().unwrap();
    match map.get(token) {
        None => false,
        Some(s) => {
            if now_ms() > s.expires_at {
                map.remove(token);
                false
            } else {
                true
            }
        }
    }
}

/// `revokeToken(token)`.
pub fn revoke_token(token: &str) {
    store().lock().unwrap().remove(token);
}

/// `extractToken(req)`: `Authorization: Bearer <x>` (trimmed, even if empty)
/// takes precedence; otherwise the trimmed, non-empty `?token=` query value.
/// A bare `Bearer` (no trailing space) does not match and falls through.
pub fn extract_token(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(rest) = auth.strip_prefix("Bearer ") {
            return Some(rest.trim().to_string());
        }
    }
    if let Some(t) = query_token {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// `isRequestAuthenticated(req) = validateToken(extractToken(req))`.
pub fn is_request_authenticated(headers: &HeaderMap, query_token: Option<&str>) -> bool {
    match extract_token(headers, query_token) {
        Some(t) => validate_token(&t),
        None => false,
    }
}

#[cfg(test)]
mod password_reset_tests {
    use super::*;

    #[test]
    fn flag_file_clears_the_password_once() {
        let dir = std::env::temp_dir().join(format!("mc-reset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE settings (id INTEGER PRIMARY KEY AUTOINCREMENT, option TEXT UNIQUE, value TEXT, createdAt TEXT, updatedAt TEXT);
             INSERT INTO settings (option, value) VALUES ('phrase', 'secret'), ('passwordProtection', '1');",
        )
        .unwrap();
        assert!(!apply_pending_password_reset_in(&conn, &dir, true));
        std::fs::write(dir.join("RESET_PASSWORD.txt"), "").unwrap();
        std::fs::write(dir.join("RESET_PASSWORD.ts"), "").unwrap();
        assert!(apply_pending_password_reset_in(&conn, &dir, true));
        let s = load_security_settings(&conn).unwrap();
        assert!(!s.password_protection);
        assert_eq!(s.phrase, "");
        assert!(!dir.join("RESET_PASSWORD.txt").exists());
        assert!(dir.join("RESET_PASSWORD.ts").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
