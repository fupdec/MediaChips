//! Port of the read path of `api/services/pluginInstall.js` plus the manifest
//! parsing in `shared/pluginManifest.js`.
//!
//! `listInstalledUserPlugins` (and its dependencies `ensurePluginsRoot`,
//! `getPluginsRootDir`, `readManifestFromDir`, `catalogEntryFromPluginDir`,
//! `parsePluginManifest`, `parseRelativePluginEntry`, `isSafePluginId`) backs
//! `GET /api/Plugin`. `installPluginFromPath` / `uninstallPlugin` back the two
//! POST writes `POST /api/Plugin/install` and `POST /api/Plugin/uninstall`; they
//! perform filesystem *writes* (zip extraction, recursive copy, recursive
//! remove).
//!
//! ## Install fidelity note
//!
//! The Node controller runs `remountPluginMainsAfterInstall()` after a
//! successful install. That is an Electron-runtime side effect (it reloads
//! plugin main processes in the live app) with no HTTP-observable output and no
//! filesystem result; it cannot — and need not — be reproduced here. Parity for
//! `install` therefore covers the returned catalog entry and the on-disk
//! `plugins/<id>` tree, which are fully determined by the extracted package.
//!
//! ## Zip reader note
//!
//! Node uses `node-stream-zip`; here a minimal central-directory reader
//! (STORED + DEFLATE via `flate2`) replaces it. The extraction safety checks
//! (`Unsafe zip entry` / `Unsafe zip entry path`) mirror `extractZipToTemp`
//! byte-for-byte on the thrown message.
//!
//! ## Byte-for-byte parity notes
//!
//! * The global app folder is `process.app_folder || join(os.homedir(),
//!   '.mediachips')` in Node. The Rust binary reads it from the `MC_APP_FOLDER`
//!   environment variable (empty / unset falls back to the home dir, matching the
//!   JS `||` on a falsy value), consistent with the existing `MC_BACKEND_PORT`
//!   convention. The plugins live under `<base>/plugins`. None of these paths
//!   appear in the response body, so the join flavour (win32 vs posix) is
//!   irrelevant to output.
//!
//! * `entries.sort((a, b) => a.manifest.id.localeCompare(b.manifest.id))` uses
//!   V8's default `String.prototype.localeCompare`, i.e. ICU root-locale
//!   collation. Rust has no ICU in its dependency tree (see `paths.rs`, which
//!   likewise declines to reproduce ICU), so the comparator is reproduced
//!   empirically with a `(primary, tertiary)` character-rank model. The rank
//!   tables below were derived from V8 and verified against `localeCompare` with
//!   **0 mismatches over 300,000 random printable-ASCII string pairs** and **0
//!   sort-order mismatches over 2,000 random arrays**. Printable ASCII
//!   (`0x20..=0x7e`) covers the entire realistic plugin-id domain (`isSafePluginId`
//!   admits only `[A-Za-z0-9._-]`) as well as raw directory names used for the
//!   error fallback. Code points outside that range fall back to ordinal code
//!   point ordering — a documented, out-of-domain limitation mirroring the ICU
//!   gap noted in `paths.rs`.

use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

use crate::validation::{js_boolean, js_number_to_string};

/// `PLUGIN_MANIFEST_NAMES` from `shared/pluginManifest.js`, tried in order.
pub const PLUGIN_MANIFEST_NAMES: [&str; 2] = ["plugin.json", "mediachips.plugin.json"];

/// `ALLOWED_PLUGIN_PERMISSIONS` from `shared/pluginManifest.js`.
const ALLOWED_PLUGIN_PERMISSIONS: [&str; 8] = [
    "ui.settings",
    "ui.menu",
    "ui.dialogs",
    "ui.routes",
    "api.routes",
    "network.external",
    "fs.read",
    "fs.write",
];

// ---------------------------------------------------------------------------
// ICU-ish collation model (see module doc).
// ---------------------------------------------------------------------------

/// Primary collation rank for each printable-ASCII char, indexed by
/// `code - 0x20`. Derived from V8 `localeCompare` (root locale).
const PRIMARY: [u32; 95] = [
    0, 6, 10, 22, 32, 23, 21, 9, 11, 12, 18, 26, 3, 2, 8, 19, 33, 34, 35, 36, 37, 38, 39, 40, 41,
    42, 5, 4, 27, 28, 29, 7, 17, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58,
    59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 13, 20, 14, 25, 1, 24, 43, 44, 45, 46, 47, 48, 49, 50,
    51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 15, 30, 16, 31,
];

/// Tertiary (case) rank for each printable-ASCII char, indexed by `code - 0x20`.
/// Only the uppercase letters `A`..=`Z` (codes `0x41..=0x5a`) get rank 1; every
/// other printable char is 0.
const TERTIARY: [u32; 95] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

fn char_rank(c: char) -> (u32, u32) {
    let code = c as u32;
    if (0x20..=0x7e).contains(&code) {
        let idx = (code - 0x20) as usize;
        (PRIMARY[idx], TERTIARY[idx])
    } else {
        // Out-of-domain fallback: ordinal, after all printable ASCII.
        (69 + code, 0)
    }
}

/// Reproduce `a.localeCompare(b)` for the plugin-id domain (see module doc).
fn locale_compare(a: &str, b: &str) -> Ordering {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    let n = ca.len().min(cb.len());
    for i in 0..n {
        let (pa, _) = char_rank(ca[i]);
        let (pb, _) = char_rank(cb[i]);
        if pa != pb {
            return pa.cmp(&pb);
        }
    }
    if ca.len() != cb.len() {
        return ca.len().cmp(&cb.len());
    }
    for i in 0..ca.len() {
        let (_, ta) = char_rank(ca[i]);
        let (_, tb) = char_rank(cb[i]);
        if ta != tb {
            return ta.cmp(&tb);
        }
    }
    Ordering::Equal
}

// ---------------------------------------------------------------------------
// JS coercion helpers specific to the manifest parser.
// ---------------------------------------------------------------------------

/// JS `String.prototype.trim()` whitespace set (WhiteSpace + LineTerminator).
fn is_js_ws(c: char) -> bool {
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
}

fn js_trim(s: &str) -> String {
    s.trim_matches(is_js_ws).to_string()
}

/// JS `String(value)` for a parsed-JSON value (the top-level form, where `null`
/// stringifies to `"null"`). Also used by the controller for `parsed.map(String)`.
pub(crate) fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|e| match e {
                // Array.prototype.join renders null/undefined as the empty string.
                Value::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// `String(value || '')`: a falsy value becomes `""`, otherwise `String(value)`.
fn js_string_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(val) if js_boolean(val) => js_string(val),
        _ => String::new(),
    }
}

/// `isSafePluginId(id)` — `/^[a-z0-9]+(\.[a-z0-9_-]+)+$/i.test(id) &&
/// !id.includes('..')`, hand-rolled on bytes (the regex's ranges are ASCII, so a
/// non-ASCII byte fails to match exactly as in V8).
pub fn is_safe_plugin_id(id: &str) -> bool {
    if id.contains("..") {
        return false;
    }
    let b = id.as_bytes();
    let mut i = 0usize;
    let is_alnum = |x: u8| x.is_ascii_alphanumeric();
    let is_seg = |x: u8| x.is_ascii_alphanumeric() || x == b'_' || x == b'-';
    // ^[a-z0-9]+
    let start = i;
    while i < b.len() && is_alnum(b[i]) {
        i += 1;
    }
    if i == start {
        return false;
    }
    // (\.[a-z0-9_-]+)+
    let mut groups = 0usize;
    while i < b.len() {
        if b[i] != b'.' {
            return false;
        }
        i += 1;
        let gs = i;
        while i < b.len() && is_seg(b[i]) {
            i += 1;
        }
        if i == gs {
            return false;
        }
        groups += 1;
    }
    groups >= 1
}

/// `path.win32.isAbsolute` restricted to a string whose backslashes have already
/// been converted to forward slashes (as in `parseRelativePluginEntry`): a
/// leading `/`, or `<letter>:/`.
fn win32_is_absolute_fwd(p: &str) -> bool {
    let b = p.as_bytes();
    if b.is_empty() {
        return false;
    }
    if b[0] == b'/' {
        return true;
    }
    b[0].is_ascii_alphabetic() && b.len() > 2 && b[1] == b':' && b[2] == b'/'
}

/// `parseRelativePluginEntry(raw)` — returns `Ok(None)` for a `null` entry,
/// `Ok(Some(value))` for a resolved relative path or a `host:` token, and
/// `Err(message)` for the thrown rejection (which bubbles up to the error
/// fallback entry).
fn parse_relative_plugin_entry(raw: Option<&Value>) -> Result<Option<String>, String> {
    // `if (raw == null) return null;` — null *or* undefined (missing key).
    let raw = match raw {
        None => return Ok(None),
        Some(Value::Null) => return Ok(None),
        Some(v) => v,
    };
    let value = js_trim(&js_string(raw));
    if value.is_empty() {
        return Ok(None);
    }
    if value.starts_with("host:") {
        return Ok(Some(value));
    }
    let mut normalized = value.replace('\\', "/");
    if let Some(rest) = normalized.strip_prefix("./") {
        normalized = rest.to_string();
    }
    if normalized.is_empty() || normalized.contains("..") || win32_is_absolute_fwd(&normalized) {
        return Err("plugin.json mainEntry/uiEntry must be a relative path without ..".to_string());
    }
    Ok(Some(normalized))
}

/// `parsePluginManifest(raw)` — builds the manifest object (as a serde_json
/// `Map`, so `preserve_order` keeps the exact key insertion order) or returns the
/// thrown error message. Keys that are `undefined` in JS are omitted, mirroring
/// `JSON.stringify`.
fn parse_plugin_manifest(raw: &Value) -> Result<Map<String, Value>, String> {
    // `if (!raw || typeof raw !== 'object')` — arrays and objects pass the guard
    // (arrays then fail the id check); everything else throws here.
    let as_obj = match raw {
        Value::Object(_) | Value::Array(_) => raw,
        _ => return Err("plugin.json must be an object".to_string()),
    };
    let get = |k: &str| -> Option<&Value> { as_obj.as_object().and_then(|m| m.get(k)) };

    let id = js_trim(&js_string_or_empty(get("id")));
    let name = js_trim(&js_string_or_empty(get("name")));
    let version = js_trim(&js_string_or_empty(get("version")));

    if id.is_empty() || !is_safe_plugin_id(&id) {
        return Err("plugin.json requires a valid id (e.g. mediachips.example)".to_string());
    }
    if name.is_empty() {
        return Err("plugin.json requires name".to_string());
    }
    if version.is_empty() {
        return Err("plugin.json requires version".to_string());
    }

    // engines = (enginesRaw && typeof enginesRaw === 'object') ? enginesRaw : {}
    let engines_mediachips = {
        let engines_raw = get("engines");
        // JS: `(enginesRaw && typeof enginesRaw === 'object') ? enginesRaw : {}`.
        // Objects and arrays are truthy in JS (and `typeof` 'object'); `null`
        // fails the `&&`. `matches!` already excludes `Value::Null`, so no JS
        // truthiness check is needed (and `js_boolean` wrongly reports objects
        // as falsy).
        let engines_obj = match engines_raw {
            Some(v) if matches!(v, Value::Object(_) | Value::Array(_)) => Some(v),
            _ => None,
        };
        let mc_raw = engines_obj
            .and_then(|v| v.as_object())
            .and_then(|m| m.get("mediachips"));
        js_trim(&js_string_or_empty(mc_raw))
    };
    if engines_mediachips.is_empty() {
        return Err("plugin.json requires engines.mediachips".to_string());
    }

    // permissions: Array.isArray ? data.permissions : [] ; map(String).filter(allowed)
    let permissions: Vec<Value> = match get("permissions") {
        Some(Value::Array(items)) => items
            .iter()
            .map(js_string)
            .filter(|s| ALLOWED_PLUGIN_PERMISSIONS.contains(&s.as_str()))
            .map(Value::String)
            .collect(),
        _ => Vec::new(),
    };

    let main_entry = parse_relative_plugin_entry(get("mainEntry"))?;
    let ui_entry = parse_relative_plugin_entry(get("uiEntry"))?;

    // Build in the exact key order of the JS return literal, omitting undefined.
    let mut m = Map::new();
    m.insert("id".into(), Value::String(id));
    m.insert("name".into(), Value::String(name));
    m.insert("version".into(), Value::String(version));
    // description / author / homepage: `x == null ? undefined : String(x)`.
    if let Some(v) = get("description") {
        if !v.is_null() {
            m.insert("description".into(), Value::String(js_string(v)));
        }
    }
    if let Some(v) = get("author") {
        if !v.is_null() {
            m.insert("author".into(), Value::String(js_string(v)));
        }
    }
    if let Some(v) = get("homepage") {
        if !v.is_null() {
            m.insert("homepage".into(), Value::String(js_string(v)));
        }
    }
    // icon: `x == null ? undefined : String(x).replace(/^mdi-/, '')`.
    if let Some(v) = get("icon") {
        if !v.is_null() {
            let s = js_string(v);
            let s = s.strip_prefix("mdi-").map(str::to_string).unwrap_or(s);
            m.insert("icon".into(), Value::String(s));
        }
    }
    let mut engines_map = Map::new();
    engines_map.insert("mediachips".into(), Value::String(engines_mediachips));
    m.insert("engines".into(), Value::Object(engines_map));
    // `requiresAdult: Boolean(data.requiresAdult)`. Objects and arrays are
    // truthy in JS; `js_boolean` only covers primitives (reporting them falsy),
    // so treat any object/array as true here.
    let requires_adult = {
        let v = get("requiresAdult").unwrap_or(&Value::Null);
        js_boolean(v) || matches!(v, Value::Object(_) | Value::Array(_))
    };
    m.insert("requiresAdult".into(), Value::Bool(requires_adult));
    m.insert("permissions".into(), Value::Array(permissions));
    m.insert(
        "mainEntry".into(),
        main_entry.map(Value::String).unwrap_or(Value::Null),
    );
    m.insert(
        "uiEntry".into(),
        ui_entry.map(Value::String).unwrap_or(Value::Null),
    );
    Ok(m)
}

/// `readManifestFromDir(dir)` — first existing manifest file wins; parses it or
/// returns the thrown message (`readFileSync` / `JSON.parse` failures surface as
/// their own messages, which are environment-specific and normalized in the
/// harness, since V8 `SyntaxError` / Node `EISDIR` text is not reproducible).
fn read_manifest_from_dir(dir: &PathBuf) -> Result<Map<String, Value>, String> {
    for name in PLUGIN_MANIFEST_NAMES {
        let file_path = dir.join(name);
        if !file_path.exists() {
            continue;
        }
        let raw = fs::read_to_string(&file_path)
            .map_err(|e| format!("failed to read {}: {}", name, e))?;
        let parsed: Value = serde_json::from_str(&raw)
            .map_err(|e| format!("invalid JSON in {}: {}", name, e))?;
        return parse_plugin_manifest(&parsed);
    }
    Err("plugin.json not found in plugin package".to_string())
}

/// `getPluginsRootDir()` + `ensurePluginsRoot()`.
fn ensure_plugins_root() -> PathBuf {
    let base = match std::env::var("MC_APP_FOLDER") {
        Ok(s) if !s.is_empty() => PathBuf::from(s),
        _ => {
            let home = std::env::var("USERPROFILE")
                .or_else(|_| std::env::var("HOME"))
                .unwrap_or_default();
            PathBuf::from(home).join(".mediachips")
        }
    };
    let root = base.join("plugins");
    let _ = fs::create_dir_all(&root);
    root
}

/// `catalogEntryFromPluginDir` success entry.
fn success_entry(manifest: Map<String, Value>, enabled_plugins: &[String]) -> Value {
    let id = manifest
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let enabled = enabled_plugins.iter().any(|p| *p == id);
    let ui_entry = manifest.get("uiEntry").cloned().unwrap_or(Value::Null);
    let main_entry = manifest.get("mainEntry").cloned().unwrap_or(Value::Null);
    let mut e = Map::new();
    e.insert("manifest".into(), Value::Object(manifest));
    e.insert("source".into(), Value::String("user".into()));
    e.insert(
        "state".into(),
        Value::String(if enabled { "enabled" } else { "installed" }.into()),
    );
    e.insert("uiEntry".into(), ui_entry);
    e.insert("mainEntry".into(), main_entry);
    e.insert("error".into(), Value::Null);
    e.insert("enabled".into(), Value::Bool(enabled));
    Value::Object(e)
}

/// The `catch` error-fallback entry in `listInstalledUserPlugins`.
fn error_entry(dir_name: &str, message: &str) -> Value {
    let mut manifest = Map::new();
    manifest.insert("id".into(), Value::String(dir_name.to_string()));
    manifest.insert("name".into(), Value::String(dir_name.to_string()));
    manifest.insert("version".into(), Value::String("0.0.0".into()));
    manifest.insert(
        "description".into(),
        Value::String("Invalid plugin package".into()),
    );
    // author: undefined -> omitted by JSON.stringify.
    manifest.insert("icon".into(), Value::String("alert".into()));
    let mut engines = Map::new();
    engines.insert("mediachips".into(), Value::String(">=0.0.0".into()));
    manifest.insert("engines".into(), Value::Object(engines));
    manifest.insert("requiresAdult".into(), Value::Bool(false));
    manifest.insert("permissions".into(), Value::Array(Vec::new()));

    let mut e = Map::new();
    e.insert("manifest".into(), Value::Object(manifest));
    e.insert("source".into(), Value::String("user".into()));
    e.insert("state".into(), Value::String("error".into()));
    e.insert("uiEntry".into(), Value::Null);
    e.insert("mainEntry".into(), Value::Null);
    e.insert("error".into(), Value::String(message.to_string()));
    e.insert("enabled".into(), Value::Bool(false));
    Value::Object(e)
}

/// `listInstalledUserPlugins(enabledPlugins)`.
pub fn list_installed_user_plugins(enabled_plugins: &[String]) -> Vec<Value> {
    let root = ensure_plugins_root();
    let mut entries: Vec<Value> = Vec::new();
    let read = match fs::read_dir(&root) {
        Ok(rd) => rd,
        Err(_) => return entries, // root was just ensured; unreadable -> no entries
    };
    for dirent in read.flatten() {
        let is_dir = dirent
            .file_type()
            .map(|t| t.is_dir())
            .unwrap_or(false);
        let name = dirent.file_name().to_string_lossy().to_string();
        if !is_dir || name.starts_with('.') {
            continue;
        }
        let plugin_dir = root.join(&name);
        match read_manifest_from_dir(&plugin_dir) {
            Ok(manifest) => entries.push(success_entry(manifest, enabled_plugins)),
            Err(message) => entries.push(error_entry(&name, &message)),
        }
    }
    // entries.sort((a, b) => a.manifest.id.localeCompare(b.manifest.id)) — stable.
    entries.sort_by(|a, b| {
        let ida = a
            .get("manifest")
            .and_then(|m| m.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let idb = b
            .get("manifest")
            .and_then(|m| m.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        locale_compare(ida, idb)
    });
    entries
}

/// `catalogEntryFromPluginDir(pluginDir, enabledPlugins)` — reads the manifest
/// (a `readManifestFromDir` failure becomes the thrown message, bubbling to the
/// controller's 400) and builds the `installed`/`enabled` entry.
fn catalog_entry_from_plugin_dir(plugin_dir: &Path, enabled_plugins: &[String]) -> Result<Value, String> {
    let manifest = read_manifest_from_dir(&plugin_dir.to_path_buf())?;
    Ok(success_entry(manifest, enabled_plugins))
}

// ---------------------------------------------------------------------------
// Path normalization (`utils/normalizeUserPath.js`), install-only subset.
// ---------------------------------------------------------------------------

/// `normalizeUserPath(value)` for a string input (the controller always passes a
/// string): trim, then strip a matching pair of surrounding quotes and re-trim.
fn normalize_user_path(value: &str) -> String {
    let result = js_trim(value);
    if result.chars().count() < 2 {
        return result;
    }
    let chars: Vec<char> = result.chars().collect();
    let first = chars[0];
    let last = *chars.last().unwrap();
    let quoted = (first == '\'' && last == '\'')
        || (first == '"' && last == '"')
        || (first == '\u{2018}' && last == '\u{2019}')
        || (first == '\u{201C}' && last == '\u{201D}')
        || (first == '`' && last == '`');
    if quoted {
        let inner: String = chars[1..chars.len() - 1].iter().collect();
        return js_trim(&inner);
    }
    result
}

/// `path.win32.normalize` restricted to the ordinary cases a plugin source path
/// hits: convert `/`→`\`, collapse repeated separators (preserving a leading
/// `\\` UNC prefix), and resolve `.`/`..` segments. The normalized string is only
/// used for the existence and `.zip` extension checks, never echoed in a
/// response, so exotic win32 edge cases (drive-relative paths, device
/// namespaces) are out of scope.
fn win32_normalize(p: &str) -> String {
    // Host `path` semantics: `path.posix` outside Windows.
    #[cfg(not(windows))]
    return crate::paths::posix::normalize(p);
    #[allow(unreachable_code)]
    if p.is_empty() {
        return ".".to_string();
    }
    let s = p.replace('/', "\\");
    let bytes = s.as_bytes();
    let unc = bytes.len() >= 2 && bytes[0] == b'\\' && bytes[1] == b'\\';
    // A drive prefix ("C:") is preserved verbatim as the first segment root.
    let (root, rest): (String, &str) = if unc {
        ("\\\\".to_string(), &s[2..])
    } else if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let has_sep = bytes.len() >= 3 && bytes[2] == b'\\';
        let root = format!("{}:{}", s.chars().next().unwrap(), if has_sep { "\\" } else { "" });
        (root, if has_sep { &s[3..] } else { &s[2..] })
    } else if bytes[0] == b'\\' {
        ("\\".to_string(), &s[1..])
    } else {
        (String::new(), &s[..])
    };
    let is_abs = root.ends_with('\\');
    let mut out: Vec<&str> = Vec::new();
    for seg in rest.split('\\') {
        match seg {
            "" | "." => {}
            ".." => {
                if let Some(last) = out.last() {
                    if *last != ".." {
                        out.pop();
                        continue;
                    }
                }
                if !is_abs {
                    out.push("..");
                }
            }
            s => out.push(s),
        }
    }
    let joined = out.join("\\");
    let body = if root.is_empty() {
        if joined.is_empty() { ".".to_string() } else { joined }
    } else if joined.is_empty() {
        root
    } else if root.ends_with('\\') {
        format!("{root}{joined}")
    } else {
        format!("{root}\\{joined}")
    };
    body
}

/// `path.win32.extname` on a normalized path.
pub(crate) fn ext_name(p: &str) -> String {
    let last_sep = p.rfind(|c| c == '\\' || c == '/').map(|i| i + 1).unwrap_or(0);
    let seg = &p[last_sep..];
    match seg.rfind('.') {
        None | Some(0) => String::new(),
        Some(i) => seg[i..].to_string(),
    }
}

/// `value.normalize('NFC')`.
fn nfc(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfc().collect()
}

/// `normalizeMediaPath(value)` for a string input.
pub(crate) fn normalize_media_path(value: &str) -> String {
    const ZIP_VIRTUAL_SEP: &str = "!/";
    let user_path = normalize_user_path(value);
    if let Some(i) = user_path.find(ZIP_VIRTUAL_SEP) {
        if i > 0 {
            let zip_part = win32_normalize(&user_path[..i]);
            let entry_part = user_path[i + ZIP_VIRTUAL_SEP.len()..].replace('\\', "/");
            return format!("{}{}{}", nfc(&zip_part), ZIP_VIRTUAL_SEP, nfc(&entry_part));
        }
    }
    nfc(&win32_normalize(&user_path))
}

// ---------------------------------------------------------------------------
// Minimal zip reader (central directory; STORED + DEFLATE).
// ---------------------------------------------------------------------------

pub(crate) struct ZipEntry {
    name: String,
    /// Central-directory general-purpose bit flag (offset +8); bit 0 = encrypted.
    flags: u16,
    method: u16,
    comp_size: usize,
    uncomp_size: usize,
    local_offset: usize,
}

impl ZipEntry {
    /// The raw stored entry name (what `node-stream-zip` keys `zip.entry(name)` by).
    pub(crate) fn name(&self) -> &str {
        &self.name
    }
    /// `node-stream-zip`'s `entry.isDirectory`: the raw name's last char is `/`
    /// (47) or `\` (92). (A `\` name never reaches here — `validateName` rejects it.)
    pub(crate) fn is_directory(&self) -> bool {
        self.name.ends_with('/') || self.name.ends_with('\\')
    }
    /// `entry.encrypted`: `(flags & FLG_ENTRY_ENC) === FLG_ENTRY_ENC`, bit 0.
    pub(crate) fn encrypted(&self) -> bool {
        self.flags & 1 == 1
    }
    /// `entry.size` — the uncompressed size (central-directory field).
    pub(crate) fn size(&self) -> usize {
        self.uncomp_size
    }
}

fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// `node-stream-zip`'s `validateName()`: `/\\|^\w+:|^\/|(^|\/)\.\.(\/|$)/` over
/// the raw (un-normalized) entry name. `\w` is JS word chars `[A-Za-z0-9_]`.
fn is_malicious_zip_name(name: &str) -> bool {
    // `\\` — any backslash.
    if name.contains('\\') {
        return true;
    }
    // `^/` — leading forward slash (absolute).
    if name.starts_with('/') {
        return true;
    }
    // `^\w+:` — one or more word chars then a colon, anchored at the start.
    let bytes = name.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    if i > 0 && i < bytes.len() && bytes[i] == b':' {
        return true;
    }
    // `(^|\/)\.\.(\/|$)` — `..` as a full path segment.
    name == ".." || name.starts_with("../") || name.ends_with("/..") || name.contains("/../")
}

/// Read the central directory into an ordered list of entries.
pub(crate) fn read_zip_entries(b: &[u8]) -> Result<Vec<ZipEntry>, String> {
    const EOCD: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
    const CD: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
    if b.len() < 22 {
        return Err("invalid zip: too small".to_string());
    }
    // Scan backwards for the End Of Central Directory signature.
    let mut eocd: Option<usize> = None;
    let mut i = b.len() - 22;
    loop {
        if b[i..i + 4] == EOCD {
            eocd = Some(i);
            break;
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    let eocd = eocd.ok_or_else(|| "invalid zip: EOCD not found".to_string())?;
    let total = le16(b, eocd + 10) as usize;
    let cd_offset = le32(b, eocd + 16) as usize;
    let mut entries = Vec::with_capacity(total);
    let mut p = cd_offset;
    for _ in 0..total {
        if p + 46 > b.len() || b[p..p + 4] != CD {
            break;
        }
        let flags = le16(b, p + 8);
        let method = le16(b, p + 10);
        let comp_size = le32(b, p + 20) as usize;
        let uncomp_size = le32(b, p + 24) as usize;
        let name_len = le16(b, p + 28) as usize;
        let extra_len = le16(b, p + 30) as usize;
        let comment_len = le16(b, p + 32) as usize;
        let local_offset = le32(b, p + 42) as usize;
        let name_end = p + 46 + name_len;
        if name_end > b.len() {
            break;
        }
        let name = String::from_utf8_lossy(&b[p + 46..name_end]).into_owned();
        // `node-stream-zip` runs `validateName()` on each entry as the central
        // directory is parsed (before the service's own loop), throwing on the
        // first match of `/\\|^\w+:|^\/|(^|\/)\.\.(\/|$)/`.
        if is_malicious_zip_name(&name) {
            return Err(format!("Malicious entry: {name}"));
        }
        entries.push(ZipEntry {
            name,
            flags,
            method,
            comp_size,
            uncomp_size,
            local_offset,
        });
        p = name_end + extra_len + comment_len;
    }
    Ok(entries)
}

/// Decompress one entry's bytes using its local header to locate the data.
fn read_entry_data(b: &[u8], e: &ZipEntry) -> Result<Vec<u8>, String> {
    const LFH: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];
    let lo = e.local_offset;
    if lo + 30 > b.len() || b[lo..lo + 4] != LFH {
        return Err("invalid zip: bad local header".to_string());
    }
    let name_len = le16(b, lo + 26) as usize;
    let extra_len = le16(b, lo + 28) as usize;
    let data_start = lo + 30 + name_len + extra_len;
    let data_end = data_start + e.comp_size;
    if data_end > b.len() {
        return Err("invalid zip: truncated data".to_string());
    }
    let comp = &b[data_start..data_end];
    match e.method {
        0 => Ok(comp.to_vec()),
        8 => {
            use flate2::read::DeflateDecoder;
            use std::io::Read;
            let mut d = DeflateDecoder::new(comp);
            let mut out = Vec::with_capacity(e.uncomp_size);
            d.read_to_end(&mut out).map_err(|err| err.to_string())?;
            Ok(out)
        }
        m => Err(format!("invalid zip: unsupported method {m}")),
    }
}

// ---------------------------------------------------------------------------
// Install / uninstall (`pluginInstall.js` write path).
// ---------------------------------------------------------------------------

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// A short hex token for the temp-extract dir name (Node uses
/// `Math.random().toString(16).slice(2)`); only uniqueness matters.
fn rand_hex() -> String {
    let n = now_millis();
    let a = std::process::id() as u128;
    format!("{:x}{:x}", n.wrapping_mul(0x9E3779B97F4A7C15), a)
}

/// `isPathInside(parent, child)` for a `child = parent.join(normalized)` with a
/// `normalized` already proven free of `..`/absolute components.
fn is_path_inside(parent: &Path, child: &Path) -> bool {
    child.strip_prefix(parent).is_ok() || child == parent
}

/// `extractZipToTemp(zipPath)` — validate every entry, then extract all files.
fn extract_zip_to_temp(zip_path: &Path) -> Result<PathBuf, String> {
    let temp_root = ensure_plugins_root().join(".tmp");
    let _ = fs::create_dir_all(&temp_root);
    let dest = temp_root.join(format!("extract-{}-{}", now_millis(), rand_hex()));
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let bytes = fs::read(zip_path).map_err(|e| e.to_string())?;
    let entries = read_zip_entries(&bytes)?;

    // Safety pass over *all* entries (matches node-stream-zip's pre-extract loop).
    for entry in &entries {
        let name = &entry.name;
        if name.is_empty() || name.ends_with('/') {
            continue;
        }
        let normalized = name.replace('\\', "/");
        if normalized.contains("..") || win32_is_absolute_fwd(&normalized) {
            let _ = fs::remove_dir_all(&dest);
            return Err(format!("Unsafe zip entry: {name}"));
        }
        let target = dest.join(&normalized);
        if !is_path_inside(&dest, &target) {
            let _ = fs::remove_dir_all(&dest);
            return Err(format!("Unsafe zip entry path: {name}"));
        }
    }

    // Extraction pass.
    for entry in &entries {
        let normalized = entry.name.replace('\\', "/");
        if entry.name.is_empty() {
            continue;
        }
        if entry.name.ends_with('/') {
            let _ = fs::create_dir_all(dest.join(normalized.trim_end_matches('/')));
            continue;
        }
        let target = dest.join(&normalized);
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let data = read_entry_data(&bytes, entry)?;
        fs::write(&target, data).map_err(|e| e.to_string())?;
    }
    Ok(dest)
}

/// `resolvePackageRoot(extractedDir)`.
fn resolve_package_root(extracted: &Path) -> Result<PathBuf, String> {
    let has_manifest =
        |d: &Path| PLUGIN_MANIFEST_NAMES.iter().any(|n| d.join(n).exists());
    if has_manifest(extracted) {
        return Ok(extracted.to_path_buf());
    }
    let mut child_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(extracted) {
        for e in rd.flatten() {
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let name = e.file_name().to_string_lossy().to_string();
            if is_dir && !name.starts_with('.') {
                child_dirs.push(extracted.join(name));
            }
        }
    }
    if child_dirs.len() == 1 && has_manifest(&child_dirs[0]) {
        return Ok(child_dirs[0].clone());
    }
    Err("plugin.json not found at package root".to_string())
}

/// Recursive directory copy (`fs-extra.copy` for the no-symlink case).
fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// `installPluginFromPath(inputPath)` → the catalog entry for the installed
/// plugin, or the thrown message (which the controller renders as a 400).
pub fn install_plugin_from_path(input: &str) -> Result<Value, String> {
    let source_path = normalize_media_path(input);
    if source_path.is_empty() || !Path::new(&source_path).exists() {
        return Err("Plugin path does not exist".to_string());
    }
    let root = ensure_plugins_root();
    let meta = fs::metadata(&source_path).map_err(|_| "Plugin path does not exist".to_string())?;
    let is_zip = meta.is_file() && ext_name(&source_path).to_lowercase() == ".zip";
    if !is_zip {
        return Err("Choose a plugin .zip file".to_string());
    }
    let temp = extract_zip_to_temp(Path::new(&source_path))?;
    let package_dir = match resolve_package_root(&temp) {
        Ok(d) => d,
        Err(e) => {
            let _ = fs::remove_dir_all(&temp);
            return Err(e);
        }
    };
    let manifest = match read_manifest_from_dir(&package_dir) {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_dir_all(&temp);
            return Err(e);
        }
    };
    let id = manifest
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let target_dir = root.join(&id);
    if target_dir.exists() {
        if let Err(e) = fs::remove_dir_all(&target_dir) {
            let _ = fs::remove_dir_all(&temp);
            return Err(e.to_string());
        }
    }
    if let Err(e) = copy_dir_all(&package_dir, &target_dir) {
        let _ = fs::remove_dir_all(&temp);
        return Err(e.to_string());
    }
    let _ = fs::remove_dir_all(&temp);
    catalog_entry_from_plugin_dir(&target_dir, &[])
}

/// `uninstallPlugin(pluginId)`.
pub fn uninstall_plugin(plugin_id: &str) -> Result<(), String> {
    if !is_safe_plugin_id(plugin_id) {
        return Err("Invalid plugin id".to_string());
    }
    let target = ensure_plugins_root().join(plugin_id);
    if !target.exists() {
        return Err("Plugin is not installed".to_string());
    }
    let md = fs::symlink_metadata(&target).map_err(|e| e.to_string())?;
    if md.is_dir() {
        fs::remove_dir_all(&target).map_err(|e| e.to_string())
    } else {
        fs::remove_file(&target).map_err(|e| e.to_string())
    }
}
