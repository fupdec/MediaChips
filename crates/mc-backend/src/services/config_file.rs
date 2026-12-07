//! Global server config-file helpers — port of the pieces of
//! `app/server/configFile.ts` that the Setting global-app-config-key branch
//! needs: `getAppConfigPath`, `loadConfigFile`, `saveConfigFile`,
//! `normalizeServerConfig`, `normalizeDatabaseEntry`.
//!
//! This is the SERVER PROCESS's global `config.json` (the `databases`/`port`/`ips`
//! document the Tauri launcher manages), NOT the per-library `?path=` SQLite. Only
//! the config read / normalize / write path is ported here. The Electron-only
//! `global.serverConfig` mutation and the `allowLanAccess` HTTP-listener restart
//! are not portable to the standalone backend and stay in the controller (the
//! former a documented no-op, the latter a deferred 500).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

/// `ports.FIXED_PORT` — the default listen port / `normalizeServerConfig` fallback.
const FIXED_PORT: i64 = 12321;

/// App-folder base: `MC_APP_FOLDER` env, else `<home>/.mediachips` (the same
/// convention `services::plugin_install` uses). Node's Electron `getAppConfigPath`
/// joins `config.json` onto `process.app_folder` directly; the parity harness
/// points both runtimes at the same directory via this env var.
pub(crate) fn app_folder_base() -> PathBuf {
    // `MEDIA_CHIPS_DATA_DIR` is Node's own app-folder env (`resolveServerAppFolder`,
    // `path.resolve(dataDir)`), so host mode and Node share one config.json.
    if let Ok(dir) = std::env::var("MEDIA_CHIPS_DATA_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            let p = PathBuf::from(dir);
            return std::path::absolute(&p).unwrap_or(p);
        }
    }
    match std::env::var("MC_APP_FOLDER") {
        Ok(s) if !s.is_empty() => PathBuf::from(s),
        _ => {
            let home = std::env::var("USERPROFILE")
                .or_else(|_| std::env::var("HOME"))
                .unwrap_or_default();
            PathBuf::from(home).join(".mediachips")
        }
    }
}

/// `getAppConfigPath()` -> `<app folder>/config.json`.
pub fn get_app_config_path() -> PathBuf {
    app_folder_base().join("config.json")
}

/// `${configPath}.bak`.
fn backup_path(config_path: &Path) -> PathBuf {
    let mut s = config_path.as_os_str().to_os_string();
    s.push(".bak");
    PathBuf::from(s)
}

/// `${configPath}.tmp`.
fn temp_path(config_path: &Path) -> PathBuf {
    let mut s = config_path.as_os_str().to_os_string();
    s.push(".tmp");
    PathBuf::from(s)
}

/// `${configPath}.corrupted-${stamp}`. Node uses `new Date().toISOString()` with
/// `[:.]` replaced by `-`; the exact stamp is non-deterministic and never compared
/// in parity, so a unique suffix is enough here.
fn corrupted_path(config_path: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut s = config_path.as_os_str().to_os_string();
    s.push(format!(".corrupted-{nanos}"));
    PathBuf::from(s)
}

/// `isRecord`: a non-null, non-array object.
fn is_record(v: &Value) -> bool {
    v.is_object()
}

/// `normalizeDatabaseEntry(entry, index)` — rebuilds a FRESH object
/// `{ id, name, active, createdAt, [icon] }` in that fixed order, dropping any
/// extra keys. Returns `None` (JS `null`) when the entry is not a record; such
/// entries are filtered out by `normalizeServerConfig`.
fn normalize_database_entry(entry: &Value, index: usize) -> Option<Value> {
    if !is_record(entry) {
        return None;
    }
    let m = entry.as_object().unwrap();

    let id = match m.get("id").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        // `Date.now().toString(16) + index.toString(16)` — non-deterministic, only
        // reached when `id` is missing/blank; parity seeds always supply a valid id.
        _ => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            format!("{now:x}{index:x}")
        }
    };
    let name = match m.get("name").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => "Default".to_string(),
    };
    let icon = match m.get("icon").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    };
    let active = m.get("active") == Some(&Value::Bool(true));
    // `typeof createdAt === 'number' && Number.isFinite(...)` — JSON numbers are
    // always finite, so any number value is kept verbatim; otherwise `Date.now()`.
    let created_at = match m.get("createdAt") {
        Some(Value::Number(n)) => Value::Number(n.clone()),
        _ => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            Value::from(now)
        }
    };

    let mut out = Map::new();
    out.insert("id".into(), Value::String(id));
    out.insert("name".into(), Value::String(name));
    out.insert("active".into(), Value::Bool(active));
    out.insert("createdAt".into(), created_at);
    if let Some(ic) = icon {
        out.insert("icon".into(), Value::String(ic));
    }
    Some(Value::Object(out))
}

/// `normalizeServerConfig(data)` -> `{ ...data, port, ips, databases }` with the
/// database list rebuilt and the single-active-database invariant enforced.
/// Returns `None` (JS `null`) when `data` is not a record or has no valid
/// database entries. Key order mirrors the JS object spread: `data`'s own keys in
/// order (with `port`/`ips`/`databases` kept in place if present), then any of
/// `port`, `ips`, `databases` not already in `data`, appended in that order.
/// `ips` is omitted entirely when `data.ips` is not an array (JS `undefined` ->
/// dropped by `JSON.stringify`).
pub fn normalize_server_config(data: &Value) -> Option<Value> {
    let obj = match data {
        Value::Object(m) => m,
        _ => return None,
    };

    let databases_raw: &[Value] = match obj.get("databases") {
        Some(Value::Array(a)) => a.as_slice(),
        _ => &[],
    };
    let mut databases: Vec<Value> = databases_raw
        .iter()
        .enumerate()
        .filter_map(|(i, e)| normalize_database_entry(e, i))
        .collect();
    if databases.is_empty() {
        return None;
    }

    // Enforce exactly one active database (first wins).
    let active_count = databases
        .iter()
        .filter(|d| d.get("active") == Some(&Value::Bool(true)))
        .count();
    if active_count == 0 {
        if let Some(obj) = databases[0].as_object_mut() {
            obj.insert("active".into(), Value::Bool(true));
        }
    } else if active_count > 1 {
        let mut kept_active = false;
        for d in databases.iter_mut() {
            if d.get("active") != Some(&Value::Bool(true)) {
                continue;
            }
            if kept_active {
                if let Some(obj) = d.as_object_mut() {
                    obj.insert("active".into(), Value::Bool(false));
                }
            } else {
                kept_active = true;
            }
        }
    }

    let port = match obj.get("port") {
        Some(Value::Number(n)) => Value::Number(n.clone()),
        _ => Value::from(FIXED_PORT),
    };
    let ips: Option<Value> = match obj.get("ips") {
        Some(Value::Array(a)) => {
            let strings: Vec<Value> = a.iter().filter(|v| v.is_string()).cloned().collect();
            Some(Value::Array(strings))
        }
        _ => None,
    };
    let databases_val = Value::Array(databases);

    let mut result = Map::new();
    for (k, v) in obj.iter() {
        match k.as_str() {
            "port" => {
                result.insert("port".into(), port.clone());
            }
            "ips" => {
                if let Some(arr) = &ips {
                    result.insert("ips".into(), arr.clone());
                }
            }
            "databases" => {
                result.insert("databases".into(), databases_val.clone());
            }
            _ => {
                result.insert(k.clone(), v.clone());
            }
        }
    }
    if !obj.contains_key("port") {
        result.insert("port".into(), port);
    }
    if !obj.contains_key("ips") {
        if let Some(arr) = ips {
            result.insert("ips".into(), arr);
        }
    }
    if !obj.contains_key("databases") {
        result.insert("databases".into(), databases_val);
    }
    Some(Value::Object(result))
}

/// `readAndNormalize(path)`: read, `parseJson` (empty -> "Config file is empty"),
/// then `normalizeServerConfig` (null -> "Config structure is invalid").
fn read_and_normalize(path: &Path) -> Result<Value, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Config file is empty".into());
    }
    let parsed: Value = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;
    normalize_server_config(&parsed).ok_or_else(|| "Config structure is invalid".into())
}

/// Best-effort copy of a corrupted config aside (`preserveCorruptedFile`). Failure
/// is swallowed, matching the Node implementation.
fn preserve_corrupted_file(config_path: &Path) {
    if !config_path.exists() {
        return;
    }
    let _ = fs::copy(config_path, corrupted_path(config_path));
}

/// `loadConfigFile(configPath)` reduced to its `.config` result: main file ->
/// `.bak` backup -> `None`. A readable main file wins; otherwise a readable backup
/// is used (and the corrupted main is preserved aside); if neither loads, the
/// corrupted main (if any) is preserved and `None` is returned.
pub fn load_config_file(config_path: &Path) -> Option<Value> {
    let backup = backup_path(config_path);

    if config_path.exists() {
        if let Ok(config) = read_and_normalize(config_path) {
            return Some(config);
        }
    }

    if backup.exists() {
        if let Ok(config) = read_and_normalize(&backup) {
            if config_path.exists() {
                preserve_corrupted_file(config_path);
            }
            return Some(config);
        }
    }

    if config_path.exists() {
        preserve_corrupted_file(config_path);
    }
    None
}

/// `saveConfigFile(configPath, config)`: re-normalize (null -> "Refusing to save
/// invalid config"), ensure the directory, back up the existing file to `.bak`,
/// then write via a `.tmp` + rename (falling back to a direct write if the rename
/// fails, as Node does for EBUSY/EXDEV on bind-mounted files). Payload is
/// `JSON.stringify(normalized, null, 2)` — 2-space pretty, no trailing newline.
pub fn save_config_file(config_path: &Path, config: &Value) -> Result<(), String> {
    let normalized =
        normalize_server_config(config).ok_or_else(|| "Refusing to save invalid config".to_string())?;

    if let Some(dir) = config_path.parent() {
        if !dir.as_os_str().is_empty() && !dir.exists() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }

    let backup = backup_path(config_path);
    if config_path.exists() {
        fs::copy(config_path, &backup).map_err(|e| e.to_string())?;
    }

    let payload = serde_json::to_string_pretty(&normalized).map_err(|e| e.to_string())?;
    let temp = temp_path(config_path);
    fs::write(&temp, &payload).map_err(|e| e.to_string())?;
    if fs::rename(&temp, config_path).is_err() {
        fs::write(config_path, &payload).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&temp);
    }
    Ok(())
}
