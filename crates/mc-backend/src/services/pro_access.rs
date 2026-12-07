//! Pro features and the 30-day trial. Port of `shared/proAccess.ts`,
//! `app/server/proEntitlement.ts` (the `pro-access.json` sidecar),
//! `app/server/proAccess.ts` (`initializeProAccess`, licence check),
//! `api/services/proAccess.ts` (`canUseProFeature`) and
//! `app/server/proFeatureMiddleware.ts` (403 `pro_required`).
//!
//! Node keeps `config` in memory; here `config.json` on disk is that state (as
//! in `server_host`), reconciled with the sidecar on every read. The sidecar
//! is the source of truth: once settled, who is grandfathered and when the
//! trial started never change, and the last-seen clock only moves forward, so
//! setting the system clock back cannot extend the trial.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use axum::body::{Body, Bytes};
use axum::extract::{Query, Request};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::services::config_file;

pub const PRO_TRIAL_DAYS: i64 = 30;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// The last-seen clock only advances this often, so ordinary requests do not rewrite the file.
pub const LAST_SEEN_STEP_MS: i64 = 60 * 60 * 1000;

pub const PRO_ENTITLEMENT_KEYS: [&str; 5] = [
    "proAccessSettled",
    "proFeaturesGrandfathered",
    "proTrialStartedAt",
    "proTrialLastSeenAt",
    "proTrialEndNoticeShown",
];

static INITIALIZED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}

/// `new Date(ms).toISOString()`.
pub fn iso_from_ms(ms: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    )
}

/// `Date.parse` for the ISO forms these values take (`toISOString`, a date, an
/// offset). A date-time without an offset is read as UTC (JS uses local time).
pub fn parse_iso_ms(s: &str) -> Option<i64> {
    let re = {
        static RE: OnceLock<Regex> = OnceLock::new();
        RE.get_or_init(|| {
            Regex::new(
                r"^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,9}))?)?(Z|[+-]\d{2}:\d{2})?)?$",
            )
            .unwrap()
        })
    };
    let c = re.captures(s.trim())?;
    let num = |i: usize| c.get(i).map_or(Ok(0), |m| m.as_str().parse::<i64>()).ok();
    let month = time::Month::try_from(num(2)? as u8).ok()?;
    let date = time::Date::from_calendar_date(num(1)? as i32, month, num(3)? as u8).ok()?;
    let ms = c.get(7).map_or(0, |m| {
        let digits: String = m.as_str().chars().chain("000".chars()).take(3).collect();
        digits.parse::<u16>().unwrap_or(0)
    });
    let t = time::Time::from_hms_milli(num(4)? as u8, num(5)? as u8, num(6)? as u8, ms).ok()?;
    let offset_min = match c.get(8).map(|m| m.as_str()) {
        None | Some("Z") => 0,
        Some(o) => {
            let sign = if o.starts_with('-') { -1 } else { 1 };
            sign * (o[1..3].parse::<i64>().ok()? * 60 + o[4..6].parse::<i64>().ok()?)
        }
    };
    let utc = time::PrimitiveDateTime::new(date, t).assume_utc();
    Some((utc.unix_timestamp_nanos() / 1_000_000) as i64 - offset_min * 60_000)
}

/// `parseProTrialStart(value)`: null when missing, empty or invalid.
pub fn parse_trial_time(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::String(s)) if !s.is_empty() => parse_iso_ms(s),
        _ => None,
    }
}

/// `trialClockNow(lastSeenAt, now)`: never earlier than the last time the app was seen running.
pub fn trial_clock_now(last_seen_at: Option<&Value>, now: i64) -> i64 {
    parse_trial_time(last_seen_at).map_or(now, |seen| now.max(seen))
}

/// `proTrialDaysLeft`: whole days left, 0 when over, None without a trial.
pub fn trial_days_left(trial_started_at: Option<&Value>, now: i64) -> Option<i64> {
    let start = parse_trial_time(trial_started_at)?;
    // A start in the future (clock changed) counts as "just started", never as extra time.
    let elapsed = (now - start).max(0);
    Some((PRO_TRIAL_DAYS - elapsed.div_euclid(DAY_MS)).max(0))
}

#[derive(Debug, Default, Clone)]
pub struct ProAccessState {
    pub registered: bool,
    pub settled: bool,
    pub grandfathered: bool,
    pub trial_started_at: Option<Value>,
    pub trial_last_seen_at: Option<Value>,
}

/// `hasProAccess(state)`.
pub fn has_pro_access(s: &ProAccessState, now: i64) -> bool {
    if s.registered || s.grandfathered {
        return true;
    }
    let clock = trial_clock_now(s.trial_last_seen_at.as_ref(), now);
    trial_days_left(s.trial_started_at.as_ref(), clock).is_some_and(|d| d > 0)
}

/// `canUseProFeature` over a state: an unsettled server never grants paid work.
pub fn allowed(s: &ProAccessState, now: i64) -> bool {
    s.registered || s.settled && has_pro_access(s, now)
}

/// `decideProAccessMigration`: `Some((grandfathered, trialStartedAt))` when it must run.
/// An existing install (cap migration ran, or it holds media) keeps every
/// feature; a brand-new empty one starts the trial. Never re-run once settled.
pub fn decide_migration(settled: bool, cap_was_settled: bool, library_count: i64, now: i64) -> Option<(bool, String)> {
    if settled {
        return None;
    }
    let existing = cap_was_settled || library_count > 0;
    Some((existing, if existing { String::new() } else { iso_from_ms(now) }))
}

// ------------------------------------------------------------ entitlement

/// `pick(source)`: the string-valued entitlement keys, in key order.
fn pick(source: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    for key in PRO_ENTITLEMENT_KEYS {
        if let Some(Value::String(s)) = source.get(key) {
            out.insert(key.into(), Value::String(s.clone()));
        }
    }
    out
}

fn str_of<'a>(m: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    m.get(key).and_then(Value::as_str)
}

pub fn entitlement_path(config_path: &Path) -> PathBuf {
    config_path.parent().map(Path::to_path_buf).unwrap_or_default().join("pro-access.json")
}

/// `readProEntitlement`: None when missing, unreadable or not an object.
pub fn read_entitlement(file: &Path) -> Option<Map<String, Value>> {
    let text = std::fs::read_to_string(file).ok()?;
    let parsed: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    parsed.is_object().then(|| pick(&parsed))
}

/// `mergeProEntitlement(stored, incoming, now)`.
pub fn merge_entitlement(stored: Option<&Map<String, Value>>, incoming: &Map<String, Value>, now: i64) -> Map<String, Value> {
    let empty = Map::new();
    let base = stored.unwrap_or(&empty);
    let locked = str_of(base, "proAccessSettled") == Some("1");
    let settled = if locked { base } else { incoming };
    let mut merged = Map::new();
    if let Some(v) = str_of(settled, "proAccessSettled").filter(|v| !v.is_empty()) {
        merged.insert("proAccessSettled".into(), json!(v));
    }
    for key in ["proFeaturesGrandfathered", "proTrialStartedAt"] {
        if let Some(v) = settled.get(key) {
            merged.insert(key.into(), v.clone());
        }
    }
    // Only meaningful while a trial exists.
    if str_of(&merged, "proTrialStartedAt").is_some_and(|v| !v.is_empty()) {
        let known = parse_trial_time(base.get("proTrialLastSeenAt"))
            .unwrap_or(0)
            .max(parse_trial_time(incoming.get("proTrialLastSeenAt")).unwrap_or(0));
        let next = known.max(now);
        let at = if next - known >= LAST_SEEN_STEP_MS || known == 0 { next } else { known };
        merged.insert("proTrialLastSeenAt".into(), json!(iso_from_ms(at)));
    }
    if str_of(base, "proTrialEndNoticeShown") == Some("1") || str_of(incoming, "proTrialEndNoticeShown") == Some("1") {
        merged.insert("proTrialEndNoticeShown".into(), json!("1"));
    } else if str_of(settled, "proAccessSettled").is_some_and(|v| !v.is_empty()) {
        merged.insert("proTrialEndNoticeShown".into(), json!("0"));
    }
    merged
}

/// `writeFileDurably(file, JSON.stringify(value, null, 2))` with the in-place fallback.
fn write_entitlement(file: &Path, value: &Map<String, Value>) -> std::io::Result<()> {
    let payload = serde_json::to_string_pretty(&Value::Object(value.clone()))?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, &payload)?;
    if std::fs::rename(&tmp, file).is_err() {
        // Bind-mounted files (Docker/Synology) can reject rename.
        let _ = std::fs::remove_file(&tmp);
        std::fs::write(file, &payload)?;
    }
    Ok(())
}

/// `syncProEntitlement(config, file, now)`: merge into `config`, persist any
/// change. Nothing is written until some Pro state exists. Never fails.
pub fn sync_entitlement(config: &mut Value, file: &Path, now: i64) {
    let stored = read_entitlement(file);
    let incoming = pick(config);
    if stored.is_none() && str_of(&incoming, "proAccessSettled").is_none_or(str::is_empty) {
        return;
    }
    let merged = merge_entitlement(stored.as_ref(), &incoming, now);
    if let Some(obj) = config.as_object_mut() {
        for (k, v) in &merged {
            obj.insert(k.clone(), v.clone());
        }
    }
    if stored.as_ref() != Some(&merged) {
        if let Err(e) = write_entitlement(file, &merged) {
            tracing::warn!("Pro access state sync failed: {e}");
        }
    }
}

// ------------------------------------------------------------ licence

/// `isRegisteredLicense(registration, fingerprint, now)`: an unexpired licence
/// issued for this device.
pub fn is_registered_license(registration: Option<&Value>, fingerprint: &str, now: i64) -> bool {
    let Some(Value::String(text)) = registration else { return false };
    let Ok(info) = serde_json::from_str::<Value>(text) else { return false };
    let Some(expiry) = info.get("license_expiry").and_then(Value::as_str) else { return false };
    let today = &iso_from_ms(now)[..10];
    !fingerprint.is_empty()
        && expiry >= today
        && ["fingerprint_1", "fingerprint_2", "fingerprint_3"]
            .iter()
            .any(|k| info.get(*k).and_then(Value::as_str) == Some(fingerprint))
}

/// `machineIdSync()` (node-machine-id): sha256 hex of the lower-cased machine
/// GUID; empty when the device cannot be identified (the trial still works).
fn fingerprint() -> &'static str {
    static FP: OnceLock<String> = OnceLock::new();
    FP.get_or_init(|| {
        use sha2::{Digest, Sha256};
        let Some(raw) = machine_guid() else { return String::new() };
        let id: String = raw.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
        if id.is_empty() {
            return String::new();
        }
        Sha256::digest(id.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
    })
}

#[cfg(windows)]
fn machine_guid() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid", "/reg:64"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.split("REG_SZ").nth(1).map(str::to_string)
}

#[cfg(target_os = "macos")]
fn machine_guid() -> Option<String> {
    let out = std::process::Command::new("ioreg").args(["-rd1", "-c", "IOPlatformExpertDevice"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let line = text.split("IOPlatformUUID").nth(1)?.lines().next()?.to_string();
    Some(line.replace(['=', '"'], ""))
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn machine_guid() -> Option<String> {
    ["/var/lib/dbus/machine-id", "/etc/machine-id"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok().and_then(|s| s.lines().next().map(str::to_string)))
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().and_then(|s| s.lines().next().map(str::to_string)))
}

/// `isMsStoreBuild()`: Store builds include every feature.
fn is_ms_store_build() -> bool {
    option_env!("MEDIA_CHIPS_MSSTORE") == Some("1")
}

// ------------------------------------------------------------ state

fn config_path() -> PathBuf {
    config_file::get_app_config_path()
}

fn load_config() -> Value {
    config_file::load_config_file(&config_path()).unwrap_or_else(|| json!({}))
}

/// The server-owned reader (`configureProAccess`): request payloads never
/// supply entitlement decisions.
pub fn current_state() -> ProAccessState {
    let cfg_path = config_path();
    let mut config = load_config();
    sync_entitlement(&mut config, &entitlement_path(&cfg_path), now_ms());
    let flag = |k: &str| config.get(k).and_then(Value::as_str) == Some("1");
    ProAccessState {
        registered: is_ms_store_build() || is_registered_license(config.get("registration"), fingerprint(), now_ms()),
        settled: flag("proAccessSettled"),
        grandfathered: flag("proFeaturesGrandfathered"),
        trial_started_at: config.get("proTrialStartedAt").cloned(),
        trial_last_seen_at: config.get("proTrialLastSeenAt").cloned(),
    }
}

/// `canUseProFeature(feature)`.
pub fn can_use_pro_feature(_feature: &str) -> bool {
    INITIALIZED.load(Ordering::Relaxed) && allowed(&current_state(), now_ms())
}

/// `initializeProAccess(config, configPath, libraryCount)` at boot.
pub fn initialize(library_count: i64) {
    let cfg_path = config_path();
    let file = entitlement_path(&cfg_path);
    let existing = config_file::load_config_file(&cfg_path);
    let mut config = existing.clone().unwrap_or_else(|| json!({}));
    // Restore Pro access state if config.json was lost or rebuilt.
    sync_entitlement(&mut config, &file, now_ms());
    let flag = |c: &Value, k: &str| c.get(k).and_then(Value::as_str) == Some("1");
    if let Some((grandfathered, trial)) =
        decide_migration(flag(&config, "proAccessSettled"), flag(&config, "freeLibraryCapSettled"), library_count, now_ms())
    {
        if let Some(obj) = config.as_object_mut() {
            obj.insert("proAccessSettled".into(), json!("1"));
            obj.insert("proFeaturesGrandfathered".into(), json!(if grandfathered { "1" } else { "0" }));
            obj.insert("proTrialStartedAt".into(), json!(trial));
        }
        sync_entitlement(&mut config, &file, now_ms());
    }
    if existing.is_some() && existing.as_ref() != Some(&config) {
        if let Err(e) = config_file::save_config_file(&cfg_path, &config) {
            tracing::error!("Failed to save config: {e}");
        }
    }
    INITIALIZED.store(true, Ordering::Relaxed);
}

/// Count of media rows in the active library (`SELECT COUNT(*) FROM media`), 0 when none is open.
pub fn active_library_count() -> i64 {
    let Some(db) = crate::runtime::active_db() else { return 0 };
    rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|c| c.query_row("SELECT COUNT(*) FROM media", [], |r| r.get::<_, i64>(0)))
        .unwrap_or(0)
}

/// Adds the entitlement keys to a `/api/config` payload (and advances the last-seen clock).
pub fn sync_into(config: &mut Value) {
    sync_entitlement(config, &entitlement_path(&config_path()), now_ms());
}

// ------------------------------------------------------------ middleware

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/// `proFeatureForRequest(method, path, body, databaseIds)`: gate new work while
/// keeping existing results, cancellation and cleanup reachable.
pub fn feature_for_request(method: &Method, path: &str, body: &Value, database_ids: impl Fn() -> Vec<String>) -> Option<&'static str> {
    static END: OnceLock<Regex> = OnceLock::new();
    static FACES: OnceLock<Regex> = OnceLock::new();
    static AI: OnceLock<Regex> = OnceLock::new();
    static ASSIST: OnceLock<Regex> = OnceLock::new();
    static LIB: OnceLock<Regex> = OnceLock::new();
    static SEM: OnceLock<Regex> = OnceLock::new();
    static SERVERS: OnceLock<Regex> = OnceLock::new();
    static NAS: OnceLock<Regex> = OnceLock::new();
    static CLOUD: OnceLock<Regex> = OnceLock::new();
    static CLOUD_FREE: OnceLock<Regex> = OnceLock::new();
    static STREAM: OnceLock<Regex> = OnceLock::new();
    static CLOUD_CFG: OnceLock<Regex> = OnceLock::new();
    static CATALOG: OnceLock<Regex> = OnceLock::new();

    let route = path.to_lowercase();
    let route = route.trim_end_matches('/');
    if method == Method::DELETE || re(&END, r"/(?:cancel|logout|disconnect)$").is_match(route) {
        return None;
    }
    if let Some(task) = route.strip_prefix("/api/task/") {
        if re(&FACES, r"^(detectfacesformedia|matchfacesformedia|enrolltagfaces|streamfacedetection|streamfaceenrollment|streamfacematching|streamenrollmentqualityreport|downloadfacemodel|downloadfaceembedmodel)$").is_match(task) {
            return Some("faces");
        }
        if re(&AI, r"^(downloadclipmodel|streamclipembeddingbackfill|visualsearchquicksample)$").is_match(task) {
            return Some("ai_search");
        }
        if re(&ASSIST, r"^(localaichat|localaitools|downloadlocalai)$").is_match(task)
            || task == "setlocalaienabled" && body.get("enabled") != Some(&Value::Bool(false))
        {
            return Some("ai_assistant");
        }
        if task == "importmodel" {
            return None; // Query-dependent model selection is handled by the middleware.
        }
        if re(&LIB, r"^(duplicatedb|streammergelibrary)$").is_match(task) {
            return Some("multi_library");
        }
    }
    if re(&SEM, r"^/api/media/(semanticsearch|similarbyclip)$").is_match(route) {
        return Some("ai_search");
    }
    if route == "/api/media/suggesttagsfromsimilar" && body.get("method").and_then(Value::as_str) == Some("clip") {
        return Some("ai_search");
    }
    if re(&SERVERS, r"^/api/(jellyfin|plex|emby)/").is_match(route) {
        return Some("media_servers");
    }
    if method == Method::POST && route == "/api/update-config" {
        if let Some(entries) = body.get("databases").and_then(Value::as_array) {
            if entries.len() > 1 {
                let ids = database_ids();
                let new_entry = entries.iter().any(|e| {
                    let id = e.get("id").and_then(Value::as_str).unwrap_or("");
                    !ids.iter().any(|known| known == id)
                });
                if new_entry {
                    return Some("multi_library");
                }
            }
        }
    }
    if method == Method::PUT
        && route == "/api/setting/duplicatesimilaritypolicy"
        && crate::services::duplicate_similarity::parse_duplicate_policy(body.get("value").unwrap_or(&Value::Null)).auto_merge
    {
        return Some("duplicate_automerge");
    }
    // Existing cards remain playable after the trial; new connections, browsing and imports require Pro.
    if re(&NAS, r"^/api/nas(?:/|$)").is_match(route) && !route.contains("/media/") && !route.ends_with("/image") {
        return Some("nas_sources");
    }
    if re(&CLOUD, r"^/api/(drive|cloud-accounts)(?:/|$)").is_match(route)
        && !route.contains("/media/")
        && !re(&CLOUD_FREE, r"/(status|configuration|oauth/callback|oauth/complete|oauth/health|oauth/cancel)$").is_match(route)
        && !re(&STREAM, r"/files/[^/]+/stream$").is_match(route)
    {
        return Some("cloud_sources");
    }
    if method == Method::PUT
        && (route == "/api/drive/configuration" || re(&CLOUD_CFG, r"^/api/cloud-accounts/[^/]+/configuration$").is_match(route))
    {
        return Some("cloud_sources");
    }
    if method == Method::POST
        && re(&CATALOG, r"^/api/source-catalog/(roots(?:/[^/]+/refresh)?|media/[^/]+/offline)$").is_match(route)
    {
        return Some("nas_sources");
    }
    None
}

/// Routes whose gate decision reads the JSON body.
fn needs_body(route: &str) -> bool {
    matches!(
        route,
        "/api/update-config"
            | "/api/setting/duplicatesimilaritypolicy"
            | "/api/task/setlocalaienabled"
            | "/api/media/suggesttagsfromsimilar"
    )
}

pub fn pro_required(feature: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({ "code": "pro_required", "feature": feature, "message": "This feature requires Pro access." })),
    )
        .into_response()
}

/// `createProFeatureMiddleware()`.
pub async fn pro_gate(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let route = path.to_lowercase().trim_end_matches('/').to_string();
    let method = req.method().clone();
    let (req, body) = if needs_body(&route) {
        let (parts, body) = req.into_parts();
        let bytes: Bytes = axum::body::to_bytes(body, 64 * 1024 * 1024).await.unwrap_or_default();
        let parsed = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
        (Request::from_parts(parts, Body::from(bytes)), parsed)
    } else {
        (req, Value::Null)
    };
    let database_ids = || {
        load_config()
            .get("databases")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|e| e.get("id").and_then(Value::as_str).unwrap_or("").to_string()).collect())
            .unwrap_or_default()
    };
    let mut feature = feature_for_request(&method, &path, &body, database_ids);
    if path.to_lowercase() == "/api/task/importmodel" {
        let kind = Query::<HashMap<String, String>>::try_from_uri(req.uri())
            .ok()
            .and_then(|q| q.0.get("kind").cloned());
        feature = Some(match kind.as_deref() {
            Some("clip") => "ai_search",
            Some("localAi") => "ai_assistant",
            _ => "faces",
        });
    }
    match feature {
        Some(f) if !can_use_pro_feature(f) => pro_required(f),
        _ => next.run(req).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_767_225_600_000; // 2026-01-01T00:00:00.000Z

    #[test]
    fn iso_round_trip() {
        assert_eq!(iso_from_ms(T0), "2026-01-01T00:00:00.000Z");
        assert_eq!(parse_iso_ms("2026-01-01T00:00:00.000Z"), Some(T0));
        assert_eq!(parse_iso_ms("2026-01-01"), Some(T0));
        assert_eq!(parse_iso_ms("2026-01-01T02:00:00+02:00"), Some(T0));
        assert_eq!(parse_iso_ms("nope"), None);
    }

    #[test]
    fn trial_counts_down_and_resists_clock_rollback() {
        let start = json!(iso_from_ms(T0));
        assert_eq!(trial_days_left(Some(&start), T0), Some(30));
        assert_eq!(trial_days_left(Some(&start), T0 + 29 * DAY_MS + 1), Some(1));
        assert_eq!(trial_days_left(Some(&start), T0 + 30 * DAY_MS), Some(0));
        assert_eq!(trial_days_left(Some(&start), T0 - DAY_MS), Some(30));
        assert_eq!(trial_days_left(None, T0), None);
        let s = ProAccessState {
            settled: true,
            trial_started_at: Some(start.clone()),
            trial_last_seen_at: Some(json!(iso_from_ms(T0 + 31 * DAY_MS))),
            ..Default::default()
        };
        // The clock set back to day 1 still sees the trial as over.
        assert!(!allowed(&s, T0 + DAY_MS));
        let unsettled = ProAccessState { trial_started_at: Some(start), ..Default::default() };
        assert!(!allowed(&unsettled, T0));
        assert!(allowed(&ProAccessState { registered: true, ..Default::default() }, T0));
        assert!(allowed(&ProAccessState { settled: true, grandfathered: true, ..Default::default() }, T0));
    }

    #[test]
    fn migration_decision() {
        assert_eq!(decide_migration(true, false, 0, T0), None);
        assert_eq!(decide_migration(false, true, 0, T0), Some((true, String::new())));
        assert_eq!(decide_migration(false, false, 3, T0), Some((true, String::new())));
        assert_eq!(decide_migration(false, false, 0, T0), Some((false, iso_from_ms(T0))));
    }

    #[test]
    fn settled_entitlement_cannot_be_rewritten_by_a_client() {
        let stored = pick(&json!({
            "proAccessSettled": "1", "proFeaturesGrandfathered": "0",
            "proTrialStartedAt": iso_from_ms(T0), "proTrialLastSeenAt": iso_from_ms(T0 + 10 * DAY_MS),
        }));
        let incoming = pick(&json!({
            "proAccessSettled": "1", "proFeaturesGrandfathered": "1",
            "proTrialStartedAt": iso_from_ms(T0 + 20 * DAY_MS), "proTrialLastSeenAt": iso_from_ms(T0),
        }));
        // An earlier clock keeps the known last-seen time.
        let m = merge_entitlement(Some(&stored), &incoming, T0 + DAY_MS);
        assert_eq!(m["proFeaturesGrandfathered"], "0");
        assert_eq!(m["proTrialStartedAt"], json!(iso_from_ms(T0)));
        assert_eq!(m["proTrialLastSeenAt"], json!(iso_from_ms(T0 + 10 * DAY_MS)));
        assert_eq!(m["proTrialEndNoticeShown"], "0");
        // Less than an hour later: unchanged; an hour or more: advances.
        let m2 = merge_entitlement(Some(&m), &Map::new(), T0 + 10 * DAY_MS + 1000);
        assert_eq!(m2["proTrialLastSeenAt"], m["proTrialLastSeenAt"]);
        let m3 = merge_entitlement(Some(&m), &Map::new(), T0 + 10 * DAY_MS + LAST_SEEN_STEP_MS);
        assert_eq!(m3["proTrialLastSeenAt"], json!(iso_from_ms(T0 + 10 * DAY_MS + LAST_SEEN_STEP_MS)));
        // The notice only moves forward.
        let m4 = merge_entitlement(Some(&m), &pick(&json!({"proTrialEndNoticeShown": "1"})), T0);
        assert_eq!(m4["proTrialEndNoticeShown"], "1");
    }

    #[test]
    fn sync_writes_only_once_settled() {
        let dir = std::env::temp_dir().join(format!("mc-pro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("pro-access.json");
        let mut fresh = json!({"port": 1});
        sync_entitlement(&mut fresh, &file, T0);
        assert!(!file.exists());
        let mut cfg = json!({"proAccessSettled": "1", "proFeaturesGrandfathered": "1", "proTrialStartedAt": ""});
        sync_entitlement(&mut cfg, &file, T0);
        assert_eq!(
            read_entitlement(&file).unwrap(),
            pick(&json!({"proAccessSettled": "1", "proFeaturesGrandfathered": "1", "proTrialStartedAt": "", "proTrialEndNoticeShown": "0"}))
        );
        // A rebuilt config.json gets the settled state back.
        let mut rebuilt = json!({"port": 1});
        sync_entitlement(&mut rebuilt, &file, T0);
        assert_eq!(rebuilt["proFeaturesGrandfathered"], "1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn license_check() {
        let reg = json!(r#"{"license_expiry":"2026-02-01","fingerprint_2":"abc"}"#);
        assert!(is_registered_license(Some(&reg), "abc", T0));
        assert!(!is_registered_license(Some(&reg), "xyz", T0));
        assert!(!is_registered_license(Some(&reg), "", T0));
        assert!(!is_registered_license(Some(&reg), "abc", T0 + 40 * DAY_MS));
        assert!(!is_registered_license(Some(&json!("not json")), "abc", T0));
    }

    #[test]
    fn gated_routes() {
        let none = || Vec::<String>::new();
        let post = Method::POST;
        let f = |m: &Method, p: &str, b: Value| feature_for_request(m, p, &b, || vec!["a".to_string(), "b".to_string()]);
        assert_eq!(feature_for_request(&post, "/api/Task/streamFaceDetection", &Value::Null, none), Some("faces"));
        assert_eq!(feature_for_request(&post, "/api/Media/semanticSearch/", &Value::Null, none), Some("ai_search"));
        assert_eq!(f(&post, "/api/Task/setLocalAiEnabled", json!({"enabled": false})), None);
        assert_eq!(f(&post, "/api/Task/setLocalAiEnabled", json!({"enabled": true})), Some("ai_assistant"));
        assert_eq!(f(&post, "/api/Task/streamMergeLibrary", Value::Null), Some("multi_library"));
        assert_eq!(f(&Method::GET, "/api/jellyfin/libraries", Value::Null), Some("media_servers"));
        assert_eq!(f(&Method::DELETE, "/api/jellyfin/x", Value::Null), None);
        assert_eq!(f(&post, "/api/nas/x/cancel", Value::Null), None);
        assert_eq!(f(&Method::GET, "/api/nas/connections", Value::Null), Some("nas_sources"));
        assert_eq!(f(&Method::GET, "/api/nas/c/media/1/stream", Value::Null), None);
        assert_eq!(f(&Method::GET, "/api/drive/status", Value::Null), None);
        assert_eq!(f(&Method::PUT, "/api/drive/configuration", Value::Null), Some("cloud_sources"));
        assert_eq!(f(&Method::GET, "/api/cloud-accounts/k/files/1/stream", Value::Null), None);
        assert_eq!(f(&Method::GET, "/api/cloud-accounts/k/files", Value::Null), Some("cloud_sources"));
        assert_eq!(f(&post, "/api/source-catalog/roots/r1/refresh", Value::Null), Some("nas_sources"));
        assert_eq!(f(&post, "/api/update-config", json!({"databases": [{"id": "a"}, {"id": "b"}]})), None);
        assert_eq!(f(&post, "/api/update-config", json!({"databases": [{"id": "a"}, {"id": "c"}]})), Some("multi_library"));
        assert_eq!(
            f(&Method::PUT, "/api/Setting/duplicateSimilarityPolicy", json!({"value": {"autoMerge": true}})),
            Some("duplicate_automerge")
        );
        assert_eq!(f(&Method::GET, "/api/Media/items", Value::Null), None);
        assert_eq!(f(&post, "/api/Media/suggestTagsFromSimilar", json!({"method": "clip"})), Some("ai_search"));
        assert_eq!(f(&post, "/api/Media/suggestTagsFromSimilar", json!({"method": "visual"})), None);
        assert_eq!(f(&post, "/api/Media/suggestTagsFromSimilar", Value::Null), None);
    }
}
