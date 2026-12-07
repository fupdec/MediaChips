//! Server host layer — port of the Node process-host pieces the live SPA needs:
//! `app/server/serverConfig.ts` (`initializeServerConfig`,
//! `createStorageDirectories`), `databaseDiscovery.ts`, `databaseManager.ts`
//! (`switchToDatabase` / `applyConnection`), `configRoute.ts` (`GET /api/config`),
//! `publicHost.ts` / `network.ts` (IP selection) and the `update-config` /
//! `switch-database` builtin routes (`builtinRoutes.ts`).
//!
//! **Host mode** turns on when `MEDIA_CHIPS_DATA_DIR` (Node's own app-folder env,
//! used by the Electron child / Docker) is set AND `MC_DB_PATH` is not: the boot
//! then runs the `initializeServerConfig` port (config.json in the app folder,
//! databases under `<app>/app_storage/<id>/db.sqlite`), bootstraps the active
//! library and binds it as the runtime's active DB. Without host mode the
//! side-by-side harness behaviour (`MC_DB_PATH` / explicit `?path=`) is unchanged.
//!
//! Node keeps `config` in memory and persists it with `saveConfigFile`; the
//! Setting controller here writes `config.json` directly, so every request in
//! this module reloads it from disk (the normalized file IS the persisted state).
//! The LAN state lives in `services::lan_access` (Node's module-level
//! `lanEnabled`); `applyLanAccessChange` here persists the flag and asks the
//! serve loop in `main` to rebind the listener (`restartListener`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use crate::services::config_file;

const FIXED_PORT: i64 = 12321;

static HOST_MODE: AtomicBool = AtomicBool::new(false);

/// `GLOBAL_APP_CONFIG_KEYS` + `DEFAULT_GLOBAL_APP_CONFIG` (`shared/appGlobalConfig.ts`).
const GLOBAL_APP_CONFIG_DEFAULTS: &[(&str, &str)] = &[
    ("allowLanAccess", "1"),
    ("checkForUpdatesAtStartup", "1"),
    ("selectedDisk", ""),
    ("tpdbApiKey", ""),
    ("transcodeUnsupportedFormats", "1"),
    ("transcodeMaxHeight", "1080"),
    ("transcodeCacheMaxGb", "5"),
    ("nativePlayer", "0"),
    ("conversionCodec", "auto"),
    ("conversionResolution", "1080"),
    ("conversionQuality", "balanced"),
    ("conversionDestination", ""),
    ("conversionDeleteOriginal", "0"),
    ("conversionCompatibilityTest", ""),
    ("zoom", "1"),
];

/// Optional string passthrough keys of the `/api/config` payload, in Node order.
const OPTIONAL_STRING_KEYS: &[&str] = &[
    "onboardingCompleted",
    "onboardingStep",
    "onboardingPaused",
    "lastSeenVersion",
    "skippedUpdateVersions",
    "seenFeatureHints",
    "freeLibraryCapSettled",
    "freeLibraryGrandfathered",
];

pub fn is_host_mode() -> bool {
    HOST_MODE.load(Ordering::Relaxed)
}

/// `<app folder>`: `MEDIA_CHIPS_DATA_DIR` (resolved) else the config-file base.
fn app_folder() -> PathBuf {
    config_file::app_folder_base()
}

fn config_path() -> PathBuf {
    app_folder().join("config.json")
}

fn databases_path() -> PathBuf {
    app_folder().join("app_storage")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------- network

struct IpInfo {
    address: String,
    iface: String,
}

fn is_loopback_host(h: &str) -> bool {
    matches!(h, "localhost" | "127.0.0.1" | "::1")
}

/// `DOCKER_IFACE = /^(docker\d*|br-|veth|cni|flannel|tunl|cbr|lxc|podman)/i`.
fn is_docker_like_interface(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["docker", "br-", "veth", "cni", "flannel", "tunl", "cbr", "lxc", "podman"]
        .iter()
        .any(|p| n.starts_with(p))
}

fn is_likely_container_bridge_ip(address: &str) -> bool {
    let Some(rest) = address.strip_prefix("172.") else { return false };
    let second: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if second.is_empty() || !rest[second.len()..].starts_with('.') {
        return false;
    }
    matches!(second.parse::<u32>(), Ok(n) if (16..=31).contains(&n))
}

fn is_usable_lan_address(address: &str, iface: &str) -> bool {
    if address.is_empty() || is_loopback_host(address) {
        return false;
    }
    if !iface.is_empty() && is_docker_like_interface(iface) {
        return false;
    }
    !address.starts_with("169.254.")
}

/// `getAllIps()`: non-internal IPv4 addresses, docker-like interfaces skipped.
fn get_all_ips() -> Vec<IpInfo> {
    let Ok(addrs) = if_addrs::get_if_addrs() else { return Vec::new() };
    addrs
        .into_iter()
        .filter(|a| !a.is_loopback() && !is_docker_like_interface(&a.name))
        .filter_map(|a| match a.addr {
            if_addrs::IfAddr::V4(v4) => Some(IpInfo { address: v4.ip.to_string(), iface: a.name }),
            _ => None,
        })
        .collect()
}

/// `getBestLocalIp()`.
fn get_best_local_ip(all: &[IpInfo]) -> String {
    const PREFERRED: &[&str] = &["en0", "eth0", "wlan0", "en1", "en2", "en3", "bridge100", "bridge0"];
    for name in PREFERRED {
        if let Some(ip) = all.iter().find(|ip| {
            ip.iface == *name
                && !ip.address.starts_with("169.254.")
                && !is_likely_container_bridge_ip(&ip.address)
        }) {
            return ip.address.clone();
        }
    }
    let lan: Vec<&IpInfo> = all
        .iter()
        .filter(|ip| is_usable_lan_address(&ip.address, &ip.iface) && !is_likely_container_bridge_ip(&ip.address))
        .collect();
    for prefix in ["192.168.", "10.", "172.16.", "169.254."] {
        if let Some(ip) = lan.iter().find(|ip| ip.address.starts_with(prefix)) {
            return ip.address.clone();
        }
    }
    if let Some(ip) = lan.first() {
        return ip.address.clone();
    }
    if let Some(ip) = all.iter().find(|ip| is_usable_lan_address(&ip.address, &ip.iface)) {
        return ip.address.clone();
    }
    if let Some(ip) = all.first() {
        return ip.address.clone();
    }
    "127.0.0.1".to_string()
}

fn score_lan_ip(address: &str) -> i32 {
    if address.starts_with("192.168.") {
        0
    } else if address.starts_with("10.") {
        1
    } else if is_likely_container_bridge_ip(address) {
        50
    } else {
        10
    }
}

/// `pickPublicHost({getBestLocalIp, getAllIps}, {requestHostname})`.
fn pick_public_host(request_hostname: Option<&str>) -> String {
    let from_env = std::env::var("MEDIA_CHIPS_PUBLIC_HOST").unwrap_or_default();
    let from_env = from_env.trim();
    if !from_env.is_empty() && !is_loopback_host(from_env) {
        let mut s = from_env.to_string();
        let lower = s.to_ascii_lowercase();
        if lower.starts_with("http://") {
            s = s[7..].to_string();
        } else if lower.starts_with("https://") {
            s = s[8..].to_string();
        }
        if let Some(i) = s.find('/') {
            s.truncate(i);
        }
        if let Some(i) = s.rfind(':') {
            if i + 1 < s.len() && s[i + 1..].chars().all(|c| c.is_ascii_digit()) {
                s.truncate(i);
            }
        }
        return s;
    }

    let request_host = request_hostname.unwrap_or("").trim().to_string();
    if !request_host.is_empty() && !is_loopback_host(&request_host) && !is_likely_container_bridge_ip(&request_host) {
        return request_host;
    }

    let all = get_all_ips();
    let mut ranked: Vec<&IpInfo> = all.iter().filter(|e| is_usable_lan_address(&e.address, &e.iface)).collect();
    ranked.sort_by_key(|e| score_lan_ip(&e.address)); // stable, like Array#sort
    if let Some(p) = ranked.iter().find(|e| !is_likely_container_bridge_ip(&e.address)) {
        return p.address.clone();
    }
    if let Some(p) = ranked.first() {
        return p.address.clone();
    }
    let fallback = get_best_local_ip(&all);
    if !fallback.is_empty() && !is_loopback_host(&fallback) && !is_likely_container_bridge_ip(&fallback) {
        return fallback;
    }
    if !request_host.is_empty() {
        request_host
    } else if !fallback.is_empty() {
        fallback
    } else {
        "localhost".to_string()
    }
}

/// `os.hostname()` (gethostname): `hostname` keeps the real case, unlike
/// `%COMPUTERNAME%` which Windows upper-cases.
fn os_hostname() -> String {
    let out = std::process::Command::new("hostname").output();
    if let Ok(o) = out {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "localhost".into())
}

/// `req.hostname`: the Host header without the port (IPv6 brackets kept).
fn request_hostname(headers: &HeaderMap) -> Option<String> {
    let host = headers.get("host")?.to_str().ok()?.trim();
    if host.is_empty() {
        return None;
    }
    if host.starts_with('[') {
        return host.find(']').map(|i| host[..=i].to_string());
    }
    Some(host.split(':').next().unwrap_or(host).to_string())
}

// ---------------------------------------------------------------- lan access

/// `parseBooleanSetting(value, fallback)` (`shared/parseBooleanSetting.ts`).
fn parse_boolean_setting(value: Option<&Value>, fallback: bool) -> bool {
    match value {
        None | Some(Value::Null) => fallback,
        Some(Value::String(s)) if s.is_empty() => fallback,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) if n.as_f64() == Some(1.0) => true,
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => false,
        Some(v) => {
            let s = js_string(v).to_lowercase();
            if ["1", "true", "yes", "on"].contains(&s.as_str()) {
                true
            } else if ["0", "false", "no", "off"].contains(&s.as_str()) {
                false
            } else {
                fallback
            }
        }
    }
}

fn env_lan_access() -> Option<bool> {
    crate::services::lan_access::env_lan_access()
}

/// JS `String(value)` for JSON values.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e21 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        Value::Array(a) => a
            .iter()
            .map(|x| if x.is_null() { String::new() } else { js_string(x) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

// ---------------------------------------------------------------- config

/// `createDefaultConfig()`.
fn create_default_config() -> Value {
    let now = now_ms();
    json!({
        "port": FIXED_PORT,
        "databases": [{ "id": format!("{now:x}"), "name": "Default", "active": true, "createdAt": now }],
    })
}

/// `resolveListenPort(port)`.
fn resolve_listen_port(port: Option<&Value>) -> Value {
    match port.and_then(|p| p.as_f64()) {
        Some(f) if f.fract() == 0.0 && (1.0..=65535.0).contains(&f) => port.cloned().unwrap(),
        _ => Value::from(FIXED_PORT),
    }
}

fn databases_of(config: &Value) -> Vec<Value> {
    config.get("databases").and_then(|d| d.as_array()).cloned().unwrap_or_default()
}

fn active_entry(config: &Value) -> Option<Value> {
    databases_of(config)
        .into_iter()
        .find(|d| d.get("active").map(truthy).unwrap_or(false))
}

/// JS truthiness (for `db.active` checks).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn entry_id(entry: &Value) -> String {
    entry.get("id").map(js_string).unwrap_or_default()
}

/// `createStorageDirectories(config, databasesPath)`.
pub fn create_storage_directories(config: &Value, dbs_path: &Path) {
    let mut dirs: Vec<PathBuf> = vec![dbs_path.to_path_buf()];
    for db in databases_of(config) {
        let db_path = dbs_path.join(entry_id(&db));
        let media = db_path.join("media");
        let videos = media.join("videos");
        dirs.extend([
            db_path.clone(),
            media.clone(),
            db_path.join("meta"),
            db_path.join("backups"),
            videos.clone(),
            media.join("images"),
            media.join("audios"),
            media.join("texts"),
            videos.join("thumbs"),
            videos.join("marks"),
            videos.join("grids"),
        ]);
    }
    for d in dirs {
        if !d.exists() {
            if let Err(e) = fs::create_dir_all(&d) {
                tracing::warn!("Error creating directory {}: {e}", d.display());
            }
        }
    }
}

/// `discoverDatabaseEntries(databasesPath, configured)`.
fn discover_database_entries(dbs_path: &Path, configured: &[Value]) -> Vec<Value> {
    let Ok(rd) = fs::read_dir(dbs_path) else { return Vec::new() };
    let mut ids: std::collections::HashSet<String> = configured.iter().map(entry_id).collect();
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name()); // readdir order on NTFS is name order
    let mut out = Vec::new();
    for e in entries {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let id = e.file_name().to_string_lossy().to_string();
        if id.is_empty() || ids.contains(&id) {
            continue;
        }
        let sqlite = e.path().join("db.sqlite");
        let Ok(meta) = fs::metadata(&sqlite) else { continue };
        if !meta.is_file() {
            continue;
        }
        let created = meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(now_ms() as f64);
        let created_val = serde_json::Number::from_f64(created).map(Value::Number).unwrap_or(Value::from(now_ms()));
        out.push(json!({ "id": id, "name": id, "active": false, "createdAt": created_val }));
        ids.insert(id);
    }
    out
}

fn migrations_dir() -> PathBuf {
    std::env::var("MC_MIGRATIONS_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            crate::services::chip_recipe_catalog::project_root()
                .map(|r| r.join("api/db/migrations-drizzle"))
                .filter(|p| p.exists())
        })
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api/db/migrations-drizzle"))
}

fn settings_path() -> PathBuf {
    std::env::var("MC_SETTINGS_PATH")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            crate::services::chip_recipe_catalog::project_root()
                .map(|r| r.join("app/configs/default-settings.ts"))
                .filter(|p| p.exists())
        })
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/configs/default-settings.ts"))
}

/// `applyConnection(dbConfig)`: storage dirs, stop live transcodes, bootstrap
/// the library sqlite, bind it as the active DB, clear the transcode cache.
fn apply_connection(config: &Value, entry: &Value) -> Result<(), String> {
    let dbs = databases_path();
    create_storage_directories(config, &dbs);
    let folder = dbs.join(entry_id(entry));
    let db_file = folder.join("db.sqlite");
    crate::services::transcode::stop_all_live_streams();
    // bootstrapDatabase(dbPath) → runPostMigrations(dbPath) with the default seedDemo=true.
    let db_str = db_file.to_string_lossy().to_string();
    if let Err(e) = crate::bootstrap::bootstrap(&db_file, &migrations_dir(), &settings_path(), true) {
        // The connection already points at this library: keep the API off it, not just the switch.
        if crate::services::library_compat::record_library_bootstrap_failure(&e, Some(entry_id(entry))) {
            crate::runtime::set_active_db(db_str);
            tracing::error!("Library blocked: the API will not read or change it until a compatible library is opened.");
        }
        return Err(e);
    }
    crate::services::library_compat::clear_library_block();
    crate::runtime::set_active_db(db_str.clone());
    let _ = crate::services::transcode::clear_cache(Some(&db_str));
    Ok(())
}

/// `migrateLegacyDatabasesFolder(appFolder)`.
fn migrate_legacy_databases_folder(app: &Path) {
    let old = app.join("databases");
    if old.exists() {
        if let Err(e) = fs::rename(&old, app.join("app_storage")) {
            tracing::warn!("Error while preserving data: {e}");
        }
    }
}

/// Boot: `initializeServerConfig` + the initial `applyConnection`. Runs only in
/// host mode (`MEDIA_CHIPS_DATA_DIR` set, `MC_DB_PATH` unset). Returns the
/// config port so `main` can listen on it when `MC_BACKEND_PORT` is unset.
pub fn init_from_env() -> Option<u16> {
    let data_dir = std::env::var("MEDIA_CHIPS_DATA_DIR").unwrap_or_default();
    let db_env = std::env::var("MC_DB_PATH").unwrap_or_default();
    if data_dir.trim().is_empty() || !db_env.trim().is_empty() {
        return None;
    }
    HOST_MODE.store(true, Ordering::Relaxed);

    let app = app_folder();
    let _ = fs::create_dir_all(&app);
    migrate_legacy_databases_folder(&app);

    let cfg_path = config_path();
    // A loaded config went through normalizeServerConfig (`{...data, port, ips,
    // databases}`), which reserves an `ips` slot right after the file's keys;
    // createDefaultConfig() does not.
    let (mut config, normalized) = match config_file::load_config_file(&cfg_path) {
        Some(c) => (c, true),
        None => (create_default_config(), false),
    };

    let all = get_all_ips();
    let best = pick_public_host(None);
    let obj = config.as_object_mut().expect("normalized config is an object");
    if normalized && !obj.contains_key("ips") {
        obj.insert("ips".into(), Value::Array(Vec::new()));
    }
    obj.insert("ip".into(), Value::String(best.clone()));
    obj.insert("ips".into(), Value::Array(all.iter().map(|i| Value::String(i.address.clone())).collect()));
    obj.insert("hostname".into(), Value::String(os_hostname()));
    // The desktop shell's alternate-port prompt (`askForAlternatePort` sets
    // `config.port` in memory in Node) hands the chosen port over the env.
    let override_port = std::env::var("MEDIA_CHIPS_PORT_OVERRIDE")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|p| (1..=65535).contains(p))
        .map(Value::from);
    let port = override_port.unwrap_or_else(|| resolve_listen_port(obj.get("port")));
    obj.insert("port".into(), port.clone());

    let dbs = databases_path();
    let mut databases = databases_of(&config);
    let discovered = discover_database_entries(&dbs, &databases);
    if !discovered.is_empty() {
        tracing::info!("Discovered {} database(s) on disk", discovered.len());
        databases.extend(discovered);
    }
    if !databases.is_empty() && !databases.iter().any(|d| d.get("active").map(truthy).unwrap_or(false)) {
        if let Some(o) = databases[0].as_object_mut() {
            o.insert("active".into(), Value::Bool(true));
        }
    }
    config.as_object_mut().unwrap().insert("databases".into(), Value::Array(databases.clone()));
    let active = active_entry(&config);
    let cfg_db_path = match &active {
        Some(a) => dbs.join(entry_id(a)),
        None => dbs.join(databases.first().map(entry_id).unwrap_or_else(|| "default".into())),
    };
    set_path(&mut config, &cfg_db_path);

    if let Err(e) = config_file::save_config_file(&cfg_path, &config) {
        tracing::error!("Failed to save config: {e}");
    }
    tracing::info!("Config saved. Primary IP: {best}, Port: {port}");
    create_storage_directories(&config, &dbs);

    if let Some(a) = &active {
        match apply_connection(&config, a) {
            Ok(()) => tracing::info!("Active database: {} ({})", a.get("name").map(js_string).unwrap_or_default(), entry_id(a)),
            Err(e) => tracing::error!("Failed to open active database: {e}"),
        }
    } else {
        tracing::error!("Failed to determine active database");
    }

    // initLanAccess(db, helpers, config): env wins; a non-empty config string
    // wins next; otherwise the library setting (findOrCreate '1') is mirrored
    // into config.allowLanAccess.
    let enabled = match env_lan_access() {
        Some(v) => v,
        None => match config.get("allowLanAccess") {
            Some(Value::String(s)) if !s.is_empty() => parse_boolean_setting(Some(&Value::String(s.clone())), true),
            _ => {
                let v = read_lan_setting();
                config
                    .as_object_mut()
                    .unwrap()
                    .insert("allowLanAccess".into(), Value::String(if v { "1" } else { "0" }.into()));
                v
            }
        },
    };
    crate::services::lan_access::init(enabled, env_lan_access().is_some());
    // bootstrapServer → syncNetworkConfig; startServer → writeRuntimeConfig
    // (sync again, port, path, save).
    sync_network_config(&mut config, enabled);
    if let Some(a) = active_entry(&config) {
        set_path(&mut config, &dbs.join(entry_id(&a)));
    }
    if let Err(e) = config_file::save_config_file(&cfg_path, &config) {
        tracing::error!("Failed to save config: {e}");
    }
    port.as_u64().map(|p| p as u16)
}

fn set_path(config: &mut Value, p: &Path) {
    if let Some(obj) = config.as_object_mut() {
        obj.insert("path".into(), Value::String(p.to_string_lossy().to_string()));
    }
}

/// `syncNetworkConfig(config, enabled, helpers)`.
fn sync_network_config(config: &mut Value, enabled: bool) {
    let Some(obj) = config.as_object_mut() else { return };
    if enabled {
        let best = pick_public_host(None);
        let ips: Vec<Value> = get_all_ips().into_iter().map(|i| Value::String(i.address)).collect();
        obj.insert("ip".into(), Value::String(best));
        obj.insert("ips".into(), Value::Array(ips));
        obj.insert("hostname".into(), Value::String(os_hostname()));
    } else {
        obj.insert("ip".into(), Value::String("localhost".into()));
        obj.insert("ips".into(), Value::Array(Vec::new()));
        obj.insert("hostname".into(), Value::String("localhost".into()));
    }
}

/// `settingsRepo.findOrCreateByOption('allowLanAccess', '1')` on the active
/// library, parsed with `parseBooleanSetting(value, true)`.
fn read_lan_setting() -> bool {
    let Some(db) = crate::runtime::active_db() else { return true };
    let Ok(conn) = crate::db::open_rw(&db) else { return true };
    let row = crate::repositories::settings::find_by_option(&conn, "allowLanAccess").unwrap_or(Value::Null);
    if row.is_null() {
        let _ = crate::repositories::settings::upsert_by_option(&conn, "allowLanAccess", Some("1"));
        return true;
    }
    parse_boolean_setting(row.get("value"), true)
}

/// The process config as Node holds it after boot: the persisted file plus
/// `config.appVersion` (set in memory by writeRuntimeConfig after its save, so
/// every later saveConfigFile persists it too).
fn load_config() -> Value {
    let mut c = config_file::load_config_file(&config_path()).unwrap_or_else(|| json!({ "databases": [] }));
    if let Some(obj) = c.as_object_mut() {
        if !obj.contains_key("appVersion") {
            obj.insert("appVersion".into(), Value::String(crate::APP_VERSION.to_string()));
        }
    }
    c
}

/// `applyLanAccessChange(enabled)` with `serverDeps` registered, on the
/// process config. Env-locked → error (the Setting controller maps it to 409
/// before calling). Unchanged → persist the flag only (never rebind);
/// changed → flip the in-memory flag, sync the network fields, save, rebind.
fn apply_lan_access_change_on(config: &mut Value, enabled: bool) -> Result<(), String> {
    use crate::services::lan_access;
    if lan_access::is_env_locked() {
        return Err("LAN access is controlled by MEDIA_CHIPS_ALLOW_LAN environment variable".into());
    }
    let flag = Value::String(if enabled { "1" } else { "0" }.into());
    if lan_access::is_enabled() == enabled {
        if let Some(obj) = config.as_object_mut() {
            obj.insert("allowLanAccess".into(), flag);
        }
        return config_file::save_config_file(&config_path(), config);
    }
    lan_access::set_enabled(enabled);
    if let Some(obj) = config.as_object_mut() {
        obj.insert("allowLanAccess".into(), flag);
    }
    sync_network_config(config, enabled);
    config_file::save_config_file(&config_path(), config)?;
    lan_access::request_rebind();
    Ok(())
}

/// `applyLanAccessChange(enabled)` from the Setting controller (host mode).
pub fn apply_lan_access_change(enabled: bool) -> Result<(), String> {
    let mut config = load_config();
    apply_lan_access_change_on(&mut config, enabled)
}

/// `resolveListenPort(config.port)` for a listener (re)bind.
pub fn configured_listen_port() -> u16 {
    let config = load_config();
    resolve_listen_port(config.get("port")).as_u64().unwrap_or(FIXED_PORT as u64) as u16
}

/// `writeRuntimeConfig(actualPort)` after a listener (re)bind.
pub fn write_runtime_config(actual_port: u16) {
    let mut config = load_config();
    sync_network_config(&mut config, crate::services::lan_access::is_enabled());
    if let Some(obj) = config.as_object_mut() {
        obj.insert("port".into(), Value::from(actual_port));
    }
    if let Some(a) = active_entry(&config) {
        set_path(&mut config, &databases_path().join(entry_id(&a)));
    }
    if let Err(e) = config_file::save_config_file(&config_path(), &config) {
        tracing::error!("Failed to save config: {e}");
    }
}

// ---------------------------------------------------------------- routes

/// `GET /api/config` in host mode (`configRoute.ts`).
pub fn config_payload(headers: &HeaderMap, app_version: &str) -> Value {
    let mut config = load_config();
    // Also advances the trial's last-seen clock, so a clock set back later cannot extend the trial.
    crate::services::pro_access::sync_into(&mut config);
    let active = active_entry(&config);
    let dbs = databases_path();
    let host = request_hostname(headers);
    let ip = pick_public_host(host.as_deref());
    let port = config.get("port").cloned().unwrap_or(Value::Null);
    let port_s = js_string(&port);

    let mut out = Map::new();
    out.insert("ip".into(), Value::String(ip.clone()));
    // `undefined` fields are dropped by JSON.stringify.
    for key in ["ips", "hostname", "port"] {
        if let Some(v) = config.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    out.insert("appVersion".into(), Value::String(app_version.to_string()));
    out.insert(
        "path".into(),
        Value::String(active.as_ref().map(|a| dbs.join(entry_id(a)).to_string_lossy().to_string()).unwrap_or_default()),
    );
    out.insert("databases".into(), config.get("databases").cloned().unwrap_or_else(|| json!([])));
    if let Some(a) = &active {
        out.insert("activeDatabase".into(), a.clone());
    }
    // Set when the active library cannot be served (e.g. written by a newer build).
    out.insert("libraryBlock".into(), crate::services::library_compat::library_block_json());
    let now = time::OffsetDateTime::now_utc();
    let detected_at = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        now.millisecond()
    );
    out.insert(
        "serverInfo".into(),
        json!({
            "webUrl": format!("http://{ip}:{port_s}"),
            "apiUrl": format!("http://{ip}:{port_s}/api"),
            "wsUrl": format!("ws://{ip}:{port_s}"),
            "detectedAt": detected_at,
        }),
    );
    out.insert("allowLanAccess".into(), Value::Bool(crate::services::lan_access::is_enabled()));
    out.insert("allowLanAccessEnvLocked".into(), Value::Bool(crate::services::lan_access::is_env_locked()));
    out.insert(
        "registration".into(),
        Value::String(config.get("registration").and_then(|v| v.as_str()).unwrap_or("").to_string()),
    );
    let tray = matches!(config.get("minimizeToTray"), Some(Value::String(s)) if s == "1");
    out.insert("minimizeToTray".into(), Value::String(if tray { "1" } else { "0" }.into()));
    for (key, default) in GLOBAL_APP_CONFIG_DEFAULTS {
        let v = match config.get(*key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Bool(b)) if *key == "allowLanAccess" => if *b { "1" } else { "0" }.to_string(),
            _ => default.to_string(),
        };
        out.insert((*key).into(), Value::String(v));
    }
    for key in OPTIONAL_STRING_KEYS.iter().chain(crate::services::pro_access::PRO_ENTITLEMENT_KEYS.iter()) {
        if let Some(Value::String(s)) = config.get(*key) {
            out.insert((*key).into(), Value::String(s.clone()));
        }
    }
    Value::Object(out)
}

/// `POST /api/update-config`.
pub fn update_config(body: Value) -> Response {
    let mut config = load_config();
    let env_locked = crate::services::lan_access::is_env_locked();
    let previous_lan = config.get("allowLanAccess").cloned();

    // `Object.assign(config, req.body)` (arrays assign their indices).
    let assigned: Vec<(String, Value)> = match &body {
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        _ => Vec::new(),
    };
    let lan_in_payload = assigned.iter().any(|(k, _)| k == "allowLanAccess") && !env_locked;
    let body_lan = assigned.iter().find(|(k, _)| k == "allowLanAccess").map(|(_, v)| v.clone());
    let databases_is_array = assigned.iter().any(|(k, v)| k == "databases" && v.is_array());
    if let Some(obj) = config.as_object_mut() {
        for (k, v) in assigned {
            obj.insert(k, v);
        }
    }
    // A client may only advance Pro access state; settled decisions stay as stored.
    crate::services::pro_access::sync_into(&mut config);

    let dbs = databases_path();
    if databases_is_array {
        create_storage_directories(&config, &dbs);
    }
    let active = active_entry(&config);
    if let Some(a) = &active {
        if let Some(obj) = config.as_object_mut() {
            obj.insert("path".into(), Value::String(dbs.join(entry_id(a)).to_string_lossy().to_string()));
        }
    }

    if lan_in_payload {
        // Both the "changed" (applyLanAccessChange) and "unchanged" branches end
        // with `config.allowLanAccess = enabled ? '1' : '0'` + saveConfigFile.
        let changed = parse_boolean_setting(previous_lan.as_ref(), true)
            != parse_boolean_setting(body_lan.as_ref(), true);
        let enabled = parse_boolean_setting(body_lan.as_ref(), true);
        if let Some(obj) = config.as_object_mut() {
            obj.insert("allowLanAccess".into(), Value::String(if enabled { "1" } else { "0" }.into()));
        }
        if changed {
            let res = apply_lan_access_change_on(&mut config, enabled);
            return match res {
                Ok(()) => Json(json!({ "success": true, "message": "Configuration updated" })).into_response(),
                Err(message) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "success": false, "message": message })),
                )
                    .into_response(),
            };
        }
    }

    match config_file::save_config_file(&config_path(), &config) {
        Ok(()) => Json(json!({ "success": true, "message": "Configuration updated" })).into_response(),
        Err(message) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": message })),
        )
            .into_response(),
    }
}

/// `POST /api/switch-database`.
pub fn switch_database(body: Value) -> Response {
    let database_id = body.get("databaseId").cloned().unwrap_or(Value::Null);
    let falsy = match &database_id {
        Value::Number(n) => n.as_f64().map(|f| f == 0.0 || f.is_nan()).unwrap_or(false),
        other => !truthy(other),
    };
    if falsy {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Database ID required" }))).into_response();
    }
    let id = js_string(&database_id);
    let fail = |details: String| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed to switch database", "details": details })),
        )
            .into_response()
    };

    let mut config = load_config();
    let mut databases = databases_of(&config);
    let Some(idx) = databases.iter().position(|d| d.get("id").and_then(|v| v.as_str()) == Some(id.as_str())) else {
        return fail("Database not found".into());
    };
    for d in databases.iter_mut() {
        if let Some(o) = d.as_object_mut() {
            o.insert("active".into(), Value::Bool(false));
        }
    }
    if let Some(o) = databases[idx].as_object_mut() {
        o.insert("active".into(), Value::Bool(true));
    }
    let entry = databases[idx].clone();
    let dbs = databases_path();
    if let Some(obj) = config.as_object_mut() {
        obj.insert("databases".into(), Value::Array(databases));
        obj.insert("path".into(), Value::String(dbs.join(&id).to_string_lossy().to_string()));
    }
    if let Err(e) = config_file::save_config_file(&config_path(), &config) {
        return fail(e);
    }
    if let Err(e) = apply_connection(&config, &entry) {
        return fail(e);
    }
    let name = entry.get("name").cloned().unwrap_or(Value::Null);
    Json(json!({
        "success": true,
        "message": format!("Database switched to {}", js_string(&name)),
        "databaseId": entry.get("id").cloned().unwrap_or(Value::Null),
        "databaseName": name,
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_ip() {
        assert!(is_likely_container_bridge_ip("172.17.0.1"));
        assert!(!is_likely_container_bridge_ip("172.32.0.1"));
        assert!(!is_likely_container_bridge_ip("192.168.1.2"));
    }

    #[test]
    fn js_string_numbers() {
        assert_eq!(js_string(&json!(5)), "5");
        assert_eq!(js_string(&json!(1.5)), "1.5");
        assert_eq!(js_string(&json!([1, null, "a"])), "1,,a");
    }
}
