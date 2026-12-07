//! Setting controller — a faithful port of `api/controllers/Setting.controller.ts`
//! and its routes:
//!
//!   GET /api/Setting            findAll -> sanitized settings rows
//!   GET /api/Setting/:option    findOne -> sanitized row | null
//!   PUT /api/Setting/:option    update  (validated body) -> [1]
//!
//! Reads apply the auth service's phrase sanitization: when password protection
//! is on and the request is not authenticated, the `phrase` row's value is
//! blanked. Authentication is read from `Authorization: Bearer <token>` or the
//! `?token=` query value (see `services::auth`).
//!
//! `update` ports the ordinary key path (`upsertByOption(option, req.body.value)`)
//! and the portable parts of the global-app-config-key branch:
//!   - `String(value) === ''` -> upsert `''` into the per-library settings DB,
//!     no config-file write (both ordinary and global keys).
//!   - any other global key (except `allowLanAccess`) -> load the server's global
//!     `config.json`, set `config[option] = String(value)`, save it, then upsert
//!     `''` into the per-library settings DB.
//!   - `allowLanAccess` (non-empty value) -> `applyLanAccessChange(enabled)`:
//!     env-locked (`MEDIA_CHIPS_ALLOW_LAN` set) throws 409; otherwise the
//!     standalone backend has no registered `serverDeps`, so the change writes
//!     no config file and never rebinds the HTTP listener — it only toggles the
//!     module-level `lanEnabled`, which the running server does not re-read. The
//!     branch then falls through to the shared `upsert('')` + `[1]` tail (note:
//!     unlike other global keys, it does NOT persist to `config.json`).

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::http::HeaderMap;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::db;
use crate::http;
use crate::repositories::settings as repo;
use crate::services::auth;
use crate::services::config_file;
use crate::validation::type_name;

#[derive(Deserialize)]
pub struct ReadQuery {
    pub path: String,
    pub token: Option<String>,
}

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

type Issues = Vec<(String, String)>;

/// `GLOBAL_APP_CONFIG_KEYS` from `shared/appGlobalConfig.ts`.
const GLOBAL_APP_CONFIG_KEYS: &[&str] = &[
    "allowLanAccess",
    "checkForUpdatesAtStartup",
    "selectedDisk",
    "tpdbApiKey",
    "transcodeUnsupportedFormats",
    "transcodeMaxHeight",
    "transcodeCacheMaxGb",
    "nativePlayer",
    "conversionCodec",
    "conversionResolution",
    "conversionQuality",
    "conversionDestination",
    "conversionDeleteOriginal",
    "conversionCompatibilityTest",
    "zoom",
];

fn is_global_app_config_key(key: &str) -> bool {
    GLOBAL_APP_CONFIG_KEYS.contains(&key)
}

/// `isLanAccessEnvLocked()` (`app/server/lanAccess.ts`): the standalone server's
/// `initLanAccess` sets `envLocked = readEnvLanAccess() !== null` at boot, i.e.
/// true iff `MEDIA_CHIPS_ALLOW_LAN` is set and non-empty. Read here per-request
/// (the env is fixed for the process lifetime, so this is equivalent).
fn is_lan_access_env_locked() -> bool {
    crate::services::lan_access::is_env_locked()
}

/// `SettingUpdateRequestSchema = z.object({ value: z.union([string, number,
/// boolean, null]) }).passthrough()`. `value` is required; an out-of-union value
/// (array/object) or a missing one is an invalid_union issue ("Invalid input").
/// A non-object root is `Expected object, received <type>`.
fn validate(body: Value) -> Result<Map<String, Value>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("value") {
        Some(v) if v.is_string() || v.is_number() || v.is_boolean() || v.is_null() => {}
        _ => return Err(vec![("value".into(), "Invalid input".into())]),
    }
    // .passthrough(): the parsed data is the object as-is (known + unknown keys).
    Ok(obj)
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// JS `String(value)` for the scalar union members reaching `upsertByOption`.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

/// Blank the `value` of a `phrase` row (object spread `{ ...row, value: '' }`
/// keeps the original key order).
fn blank_phrase(row: &Value) -> Value {
    match row {
        Value::Object(m) => {
            let mut out = m.clone();
            out.insert("value".into(), Value::String(String::new()));
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn is_phrase(row: &Value) -> bool {
    row.get("option").and_then(|v| v.as_str()) == Some("phrase")
}

/// GET /api/Setting
pub async fn find_all(Query(q): Query<ReadQuery>, headers: HeaderMap) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let rows = match repo::find_all(&conn) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let settings = match auth::load_security_settings(&conn) {
        Ok(s) => s,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let authenticated = auth::is_request_authenticated(&headers, q.token.as_deref());
    // sanitizeSettingRows: untouched when protection is off or the caller is
    // authenticated; else blank each `phrase` row's value.
    let sanitized: Vec<Value> = if !settings.password_protection || authenticated {
        rows
    } else {
        rows.into_iter()
            .map(|r| if is_phrase(&r) { blank_phrase(&r) } else { r })
            .collect()
    };
    http::send_ok(&Value::Array(sanitized))
}

/// GET /api/Setting/:option
pub async fn find_one(AxPath(option): AxPath<String>, Query(q): Query<ReadQuery>, headers: HeaderMap) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let row = match repo::find_by_option(&conn, &option) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let settings = match auth::load_security_settings(&conn) {
        Ok(s) => s,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let authenticated = auth::is_request_authenticated(&headers, q.token.as_deref());
    // sanitizeSettingRow: null passes through; otherwise same rule as rows.
    let sanitized = if row.is_null() || !settings.password_protection || authenticated {
        row
    } else if is_phrase(&row) {
        blank_phrase(&row)
    } else {
        row
    };
    http::send_ok(&sanitized)
}

/// PUT /api/Setting/:option
pub async fn update(AxPath(option): AxPath<String>, Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a setting");
    }
    let data = match validate(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    // Global-app-config keys: `String(req.body.value)` drives the branch.
    if is_global_app_config_key(&option) {
        let value = js_string(&data.get("value").cloned().unwrap_or(Value::Null));

        // `value === ''`: clear the per-library mirror row, no config-file write.
        if value.is_empty() {
            let conn = match db::open_rw(&q.path) {
                Ok(c) => c,
                Err(e) => return http::send_server_error(e.to_string()),
            };
            if let Err(e) = repo::upsert_by_option(&conn, &option, Some("")) {
                return http::send_server_error(e.to_string());
            }
            return http::send_ok(&json!([1]));
        }

        if option == "allowLanAccess" {
            // `applyLanAccessChange(enabled)`: env-locked rejects with 409.
            if is_lan_access_env_locked() {
                return http::send_json(
                    axum::http::StatusCode::CONFLICT,
                    &json!({
                        "message":
                            "LAN access is controlled by MEDIA_CHIPS_ALLOW_LAN environment variable"
                    }),
                );
            }
            // `enabled = value === '1' || req.body.value === 1 || req.body.value === true`.
            let raw = data.get("value");
            let enabled = value == "1"
                || raw.and_then(|v| v.as_f64()) == Some(1.0)
                || raw == Some(&Value::Bool(true));
            if crate::services::server_host::is_host_mode() {
                // serverDeps registered: persist + rebind (server_host).
                if let Err(e) = crate::services::server_host::apply_lan_access_change(enabled) {
                    return http::send_server_error(e);
                }
            } else {
                // No serverDeps: only the module-level `lanEnabled` flips (it
                // still drives the origin gate).
                crate::services::lan_access::set_enabled(enabled);
            }
        } else {
            // Other global keys: load -> set config[option] = value -> save the
            // global server config.json.
            let config_path = config_file::get_app_config_path();
            let mut config = match config_file::load_config_file(&config_path) {
                Some(c) => c,
                None => return http::send_server_error("Failed to load application config"),
            };
            if let Value::Object(ref mut m) = config {
                m.insert(option.clone(), Value::String(value));
            }
            if let Err(e) = config_file::save_config_file(&config_path, &config) {
                return http::send_server_error(e);
            }
            // `global.serverConfig[option] = value`: no-op in the standalone backend.
        }

        // Shared tail: clear the per-library mirror row, return [1].
        let conn = match db::open_rw(&q.path) {
            Ok(c) => c,
            Err(e) => return http::send_server_error(e.to_string()),
        };
        if let Err(e) = repo::upsert_by_option(&conn, &option, Some("")) {
            return http::send_server_error(e.to_string());
        }
        return http::send_ok(&json!([1]));
    }

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // upsertByOption(option, req.body.value): null -> NULL, else String(value).
    let value = data.get("value").cloned().unwrap_or(Value::Null);
    let serialized = if value.is_null() {
        None
    } else {
        Some(js_string(&value))
    };
    if let Err(e) = repo::upsert_by_option(&conn, &option, serialized.as_deref()) {
        return http::send_server_error(e.to_string());
    }
    // option === 'phrase' || 'passwordProtection' -> invalidateSettingsCache():
    // a no-op here (load_security_settings is always fresh).
    http::send_ok(&json!([1]))
}
