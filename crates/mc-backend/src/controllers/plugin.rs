//! Port of `api/controllers/Plugin.controller.js`:
//!
//!   GET  /api/Plugin            list      -> [catalog entry, …]
//!   POST /api/Plugin/install    install   -> 201 catalog entry
//!   POST /api/Plugin/uninstall  uninstall -> 200 { ok: true }
//!
//! The two writes add the migration `confirm=1` gate. `install` drops the
//! Electron-runtime `remountPluginMainsAfterInstall()` step (no HTTP/FS output;
//! see `services/plugin_install.rs`).

use axum::body::Bytes;
use axum::extract::{Query, RawQuery};
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::controllers::media::WriteQuery;
use crate::http;
use crate::services::plugin_install::{
    install_plugin_from_path, js_string, list_installed_user_plugins, uninstall_plugin,
};
use crate::validation::type_name;

/// `GET /api/Plugin` → `sendOk(listInstalledUserPlugins(enabledPlugins))`.
pub async fn list(RawQuery(query): RawQuery) -> Response {
    let enabled_plugins = parse_enabled_plugins(query.as_deref());
    let list = list_installed_user_plugins(&enabled_plugins);
    http::send_ok(&Value::Array(list))
}

/// `req.body` as a JSON object (Express `express.json()` yields `{}` for an empty
/// body; a non-object body stays as-is for the schema's root check).
fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `PathPayloadSchema = z.object({ path: z.string().min(1) })` (no `.trim()`, no
/// passthrough). Returns the raw (untrimmed) path on success.
fn validate_path_payload(body: Value) -> Result<String, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("path") {
        None => Err(vec![("path".into(), "Required".into())]),
        Some(Value::String(s)) if s.is_empty() => Err(vec![(
            "path".into(),
            "String must contain at least 1 character(s)".into(),
        )]),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) => Err(vec![(
            "path".into(),
            format!("Expected string, received {}", type_name(other)),
        )]),
    }
}

/// `PluginUninstallRequestSchema = z.object({ id: z.string().trim().min(1) })
/// .passthrough()`. `.trim()` runs before `.min(1)`; returns the trimmed id.
fn validate_plugin_uninstall(body: Value) -> Result<String, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("id") {
        None => Err(vec![("id".into(), "Required".into())]),
        Some(Value::String(s)) => {
            let trimmed = js_trim(s);
            if trimmed.is_empty() {
                Err(vec![(
                    "id".into(),
                    "String must contain at least 1 character(s)".into(),
                )])
            } else {
                Ok(trimmed)
            }
        }
        Some(other) => Err(vec![(
            "id".into(),
            format!("Expected string, received {}", type_name(other)),
        )]),
    }
}

/// `POST /api/Plugin/install` (gated by `confirm=1`). Controller:
/// `installPluginFromPath(String(req.body.path || '').trim())` →
/// `sendCreated(entry)`, catch → `sendAsClientError(err, 'Failed to install
/// plugin')`. The Electron `remountPluginMainsAfterInstall()` call is omitted.
pub async fn install(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("install a plugin");
    }
    let path = match validate_path_payload(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    // `String(req.body.path || '').trim()` — path is a non-empty string here.
    let source = js_trim(&path);
    match install_plugin_from_path(&source) {
        Ok(entry) => http::send_created(&entry),
        Err(msg) => http::send_bad_request(client_error(msg, "Failed to install plugin")),
    }
}

/// `POST /api/Plugin/uninstall` (gated by `confirm=1`). Controller:
/// `uninstallPlugin(String(req.body.id || req.params.id || '').trim())` →
/// `sendOk({ ok: true })`, catch → `sendAsClientError(err, 'Failed to uninstall
/// plugin')`.
pub async fn uninstall(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("uninstall a plugin");
    }
    let id = match validate_plugin_uninstall(parse_body(&body)) {
        Ok(id) => id,
        Err(issues) => return http::send_validation_error(issues),
    };
    // `String(req.body.id || ... || '').trim()` — id is already trimmed.
    let plugin_id = js_trim(&id);
    match uninstall_plugin(&plugin_id) {
        Ok(()) => http::send_ok(&json!({ "ok": true })),
        Err(msg) => http::send_bad_request(client_error(msg, "Failed to uninstall plugin")),
    }
}

/// `sendAsClientError(res, err, fallback)` → `err.message || fallback`.
fn client_error(message: String, fallback: &str) -> String {
    if message.is_empty() {
        fallback.to_string()
    } else {
        message
    }
}

/// Reproduce the controller's `enabledPlugins` derivation:
///
/// ```js
/// const enabledRaw = _req.query.enabledPlugins;
/// const enabledPlugins = typeof enabledRaw === 'string' && enabledRaw.trim()
///   ? (() => { try {
///         const parsed = JSON.parse(enabledRaw);
///         return Array.isArray(parsed) ? parsed.map(String) : [];
///       } catch {
///         return enabledRaw.split(',').map(i => i.trim()).filter(Boolean);
///       } })()
///   : [];
/// ```
///
/// Express/`qs` yields a *string* for a single `enabledPlugins=…` occurrence;
/// zero occurrences → `undefined`, and repeated or bracketed keys → an array /
/// object (`typeof !== 'string'`). All non-string cases map to `[]`.
fn parse_enabled_plugins(raw_query: Option<&str>) -> Vec<String> {
    let raw = match single_string_param(raw_query, "enabledPlugins") {
        Some(s) => s,
        None => return Vec::new(),
    };
    // `&& enabledRaw.trim()` — empty after trim is falsy -> [].
    if js_trim(&raw).is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Array(items)) => items.iter().map(js_string).collect(),
        Ok(_) => Vec::new(),
        Err(_) => raw
            .split(',')
            .map(js_trim)
            .filter(|s| !s.is_empty())
            .collect(),
    }
}

/// The value of `key` when it appears exactly once as a plain (non-bracketed)
/// query parameter; `None` for zero or multiple occurrences (matching how `qs`
/// produces a string vs. an array/object for `req.query[key]`).
fn single_string_param(raw_query: Option<&str>, key: &str) -> Option<String> {
    let q = raw_query?;
    let mut found: Option<String> = None;
    let mut count = 0usize;
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k_raw, v_raw) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        if percent_decode(k_raw) == key {
            count += 1;
            found = Some(percent_decode(v_raw));
        }
    }
    if count == 1 {
        found
    } else {
        None
    }
}

/// Decode a URL query component: `+` -> space, then `%XX` byte escapes, then
/// UTF-8 (lossy for invalid sequences, which never occur for valid input).
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                match (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    (Some(h), Some(l)) => {
                        out.push((h << 4) | l);
                        i += 3;
                    }
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// JS `String.prototype.trim()` for the controller's own `.trim()` calls.
fn js_trim(s: &str) -> String {
    s.trim_matches(|c: char| {
        matches!(
            c,
            '\u{0009}'
                | '\u{000A}'
                | '\u{000B}'
                | '\u{000C}'
                | '\u{000D}'
                | '\u{0020}'
                | '\u{00A0}'
                | '\u{1680}'
                | '\u{2000}'..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
        )
    })
    .to_string()
}
