//! Port of `api/routes/BackgroundTasks.routes.ts` + `api/services/heavyTaskLeases.ts`.
//!
//! `GET /api/background-tasks` is polled by the Tasks panel. `tasks` lists the
//! worker runs counted by `track_background_work` (`trackBackgroundWork`),
//! then the jobs of the registered providers (source-catalog refreshes and
//! offline copies, copy discovery, library backups). `heavy` carries the
//! heavy-task kinds other clients hold leases for.
//!
//! Leases are a server-wide registry shared by every client (window, tabs,
//! LAN phones). A lease blocks only leases of *other* clients; a client lease
//! expires `HEAVY_TASK_LEASE_TTL_MS` after its last renewal.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::Path;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

/// `HEAVY_TASK_LEASE_TTL_MS`: 3 minutes.
pub const HEAVY_TASK_LEASE_TTL_MS: i64 = 3 * 60_000;
const MAX_CLIENT_ID_LENGTH: usize = 128;
const HEAVY_TASK_CLIENT_HEADER: &str = "x-mediachips-client";

/// `HEAVY_TASK_GROUPS` (shared/heavyTaskConflict.ts), in declaration order.
const HEAVY_TASK_GROUPS: &[(&str, &[&str])] = &[
    ("libraryReset", &["exclusive"]),
    ("libraryHealthFix", &["processing", "ml"]),
    ("mediaAdding", &["files", "processing"]),
    ("remoteImport", &["files", "processing"]),
    ("findMissing", &["files"]),
    ("moving", &["files", "processing"]),
    ("videoImages", &["processing"]),
    ("smartLibraryWizard", &["processing", "ml"]),
    ("autoChapters", &["processing", "ml"]),
    ("backfill:contentHash", &["processing"]),
    ("backfill:oshash", &["processing"]),
    ("backfill:fingerprint", &["processing"]),
    ("backfill:visualHash", &["processing"]),
    ("backfill:videoCodec", &["processing"]),
    ("backfill:clipEmbedding", &["ml"]),
    ("backfill:mediaCreated", &[]),
    ("faceDetection", &["ml"]),
    ("tagImageUpscale", &["ml"]),
    ("parseLibraryTags", &["metadata"]),
    ("scraperBatch", &["metadata"]),
    ("sceneScraperBatch", &["metadata"]),
    ("tmdbPersonBatch", &["metadata"]),
    ("markClipsExport", &[]),
    ("libraryBackup", &[]),
];

fn groups(kind: &str) -> Option<&'static [&'static str]> {
    HEAVY_TASK_GROUPS.iter().find(|(k, _)| *k == kind).map(|(_, g)| *g)
}

/// `heavyTasksConflict(a, b)`.
pub fn heavy_tasks_conflict(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (Some(ga), Some(gb)) = (groups(a), groups(b)) else {
        return false;
    };
    if ga.contains(&"exclusive") || gb.contains(&"exclusive") {
        return true;
    }
    ga.iter().any(|g| gb.contains(g))
}

#[derive(Clone, Debug)]
struct Lease {
    kind: String,
    client_id: Option<String>,
    expires_at: Option<i64>,
}

/// Insertion-ordered like the Node `Map`.
#[derive(Default)]
struct Leases {
    order: Vec<String>,
    map: HashMap<String, Lease>,
}

static LEASES: Mutex<Option<Leases>> = Mutex::new(None);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn with_leases<T>(f: impl FnOnce(&mut Leases) -> T) -> T {
    let mut guard = LEASES.lock().unwrap_or_else(|e| e.into_inner());
    let leases = guard.get_or_insert_with(Leases::default);
    f(leases)
}

fn prune(l: &mut Leases, now: i64) {
    let expired: Vec<String> = l
        .order
        .iter()
        .filter(|t| matches!(l.map.get(*t), Some(Lease { expires_at: Some(e), .. }) if *e <= now))
        .cloned()
        .collect();
    for t in expired {
        l.map.remove(&t);
        l.order.retain(|x| x != &t);
    }
}

fn same_client(lease: &Lease, client_id: Option<&str>) -> bool {
    client_id.is_some() && lease.client_id.as_deref() == client_id
}

fn find_conflict(l: &mut Leases, kind: &str, client_id: Option<&str>, now: i64) -> Option<String> {
    prune(l, now);
    l.order.iter().filter_map(|t| l.map.get(t)).find_map(|lease| {
        (!same_client(lease, client_id) && heavy_tasks_conflict(&lease.kind, kind)).then(|| lease.kind.clone())
    })
}

/// `acquireHeavyLease` → `Ok(token)` or `Err(blockedBy)`.
fn acquire(kind: &str, client_id: Option<&str>, ttl_ms: Option<i64>, now: i64) -> Result<String, String> {
    with_leases(|l| {
        if let Some(blocked) = find_conflict(l, kind, client_id, now) {
            return Err(blocked);
        }
        let token = crate::services::video_conversion::random_uuid();
        l.order.push(token.clone());
        l.map.insert(
            token.clone(),
            Lease {
                kind: kind.to_string(),
                client_id: client_id.map(str::to_string),
                expires_at: ttl_ms.filter(|t| *t != 0).map(|t| now + t),
            },
        );
        Ok(token)
    })
}

fn renew(token: &str, client_id: Option<&str>, now: i64) -> bool {
    with_leases(|l| {
        prune(l, now);
        match l.map.get_mut(token) {
            Some(lease) if lease.expires_at.is_some() && lease.client_id.as_deref() == client_id => {
                lease.expires_at = Some(now + HEAVY_TASK_LEASE_TTL_MS);
                true
            }
            _ => false,
        }
    })
}

fn release(token: &str, client_id: Option<&str>) {
    with_leases(|l| {
        let Some(lease) = l.map.get(token) else { return };
        if lease.client_id.as_deref() != client_id {
            return;
        }
        l.map.remove(token);
        l.order.retain(|x| x != token);
    })
}

/// `listOtherClientsHeavyKinds`: unique kinds in first-seen order.
fn other_clients_kinds(client_id: Option<&str>, now: i64) -> Vec<String> {
    with_leases(|l| {
        prune(l, now);
        let mut out: Vec<String> = Vec::new();
        for lease in l.order.iter().filter_map(|t| l.map.get(t)) {
            if !same_client(lease, client_id) && !out.contains(&lease.kind) {
                out.push(lease.kind.clone());
            }
        }
        out
    })
}

/// `listOtherClientsHeavyKinds(clientId)` for in-process callers: heavy task
/// kinds leased by other clients (every client when `client_id` is `None`).
pub fn list_other_clients_heavy_kinds(client_id: Option<&str>) -> Vec<String> {
    other_clients_kinds(client_id, now_ms())
}

/// `heavyTaskClientId(req)`.
fn client_id(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(HEAVY_TASK_CLIENT_HEADER)?.to_str().ok()?;
    let value = raw.trim();
    (!value.is_empty() && value.chars().count() <= MAX_CLIENT_ID_LENGTH).then(|| value.to_string())
}

fn no_store(mut res: Response) -> Response {
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// `BACKGROUND_RUN_LINGER_MS`: a worker run stays "running" this long after its
/// last unit, so ticks seconds apart read as one run.
pub const BACKGROUND_RUN_LINGER_MS: i64 = 15_000;

#[derive(Clone, Debug)]
struct Run {
    serial: u64,
    active: i64,
    processed: i64,
    started_at: i64,
    last_activity_at: i64,
}

/// Insertion-ordered like the Node `Map<kind, Run>`.
#[derive(Default)]
struct Runs {
    next_serial: u64,
    list: Vec<(String, Run)>,
}

/// One unit in flight, as `trackBackgroundWork` keeps it across the `await`.
struct Ticket {
    kind: String,
    serial: u64,
    created: bool,
    previous_activity_at: i64,
}

fn lingered(run: &Run, now: i64) -> bool {
    run.active == 0 && now - run.last_activity_at > BACKGROUND_RUN_LINGER_MS
}

fn begin_unit(runs: &mut Runs, kind: &str, now: i64) -> Ticket {
    let index = runs.list.iter().position(|(k, _)| k == kind);
    let created = index.map_or(true, |i| lingered(&runs.list[i].1, now));
    if created {
        runs.next_serial += 1;
        let run = Run { serial: runs.next_serial, active: 0, processed: 0, started_at: now, last_activity_at: now };
        // `Map.set` on an existing key keeps its position.
        match index {
            Some(i) => runs.list[i].1 = run,
            None => runs.list.push((kind.to_string(), run)),
        }
    }
    let run = &mut runs.list.iter_mut().find(|(k, _)| k == kind).expect("run just ensured").1;
    let previous_activity_at = run.last_activity_at;
    run.active += 1;
    run.last_activity_at = now;
    Ticket { kind: kind.to_string(), serial: run.serial, created, previous_activity_at }
}

fn finish_unit(runs: &mut Runs, ticket: &Ticket, counted: bool, now: i64) {
    let Some(index) = runs.list.iter().position(|(k, r)| k == &ticket.kind && r.serial == ticket.serial) else { return };
    let run = &mut runs.list[index].1;
    run.active -= 1;
    if counted {
        run.processed += 1;
        run.last_activity_at = now;
    } else if ticket.created && run.active == 0 && run.processed == 0 {
        runs.list.remove(index);
    } else if !ticket.created {
        run.last_activity_at = ticket.previous_activity_at;
    }
}

fn list_runs(runs: &Runs, now: i64) -> Vec<Value> {
    runs.list
        .iter()
        .filter(|(_, run)| !lingered(run, now))
        .map(|(kind, run)| {
            json!({
                "id": kind, "kind": kind, "processed": run.processed, "total": null,
                "unit": "items", "runningMs": now - run.started_at,
            })
        })
        .collect()
}

static RUNS: Mutex<Option<Runs>> = Mutex::new(None);

fn with_runs<T>(f: impl FnOnce(&mut Runs) -> T) -> T {
    let mut guard = RUNS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Runs::default))
}

/// Counts the unit on drop, so a unit that panics still counts like a throw.
struct UnitGuard {
    ticket: Ticket,
    counted: bool,
}

impl Drop for UnitGuard {
    fn drop(&mut self) {
        with_runs(|runs| finish_unit(runs, &self.ticket, self.counted, now_ms()));
    }
}

/// `trackBackgroundWork(kind, work, counts)`: runs one unit of background work
/// and counts it, whether it succeeds or fails. `counts` can say a finished
/// unit did nothing real (a missing file); such a unit leaves no trace, so an
/// idle retry does not keep the Tasks panel and its fast polling alive.
pub fn track_background_work<T>(kind: &str, work: impl FnOnce() -> T, counts: impl FnOnce(&T) -> bool) -> T {
    let ticket = with_runs(|runs| begin_unit(runs, kind, now_ms()));
    let mut guard = UnitGuard { ticket, counted: true };
    let result = work();
    guard.counted = counts(&result);
    result
}

/// The provider items of `listBackgroundTasks()`, in registration order.
fn provider_items() -> Vec<Value> {
    let Some(db_file) = crate::runtime::active_db() else { return Vec::new() };
    let mut items = crate::controllers::source_catalog::background_tasks(&db_file);
    // A library that is closing or switching reports again on the next poll.
    if let Ok(conn) = crate::db::open_readonly(&db_file) {
        items.extend(crate::controllers::copy_discovery::background_tasks(&conn).unwrap_or_default());
    }
    items.extend(crate::controllers::tasks_backups::background_tasks());
    items
}

/// Adds `runningMs`, counted from the first poll that saw each item, and
/// forgets items that are gone (`providerFirstSeen`).
fn with_running_ms(items: Vec<Value>, first_seen: &mut HashMap<String, i64>, now: i64) -> Vec<Value> {
    let ids: Vec<String> = items.iter().map(|i| i["id"].as_str().unwrap_or_default().to_string()).collect();
    let tasks = items
        .into_iter()
        .zip(&ids)
        .map(|(mut item, id)| {
            let since = *first_seen.entry(id.clone()).or_insert(now);
            item["runningMs"] = json!(now - since);
            item
        })
        .collect();
    first_seen.retain(|id, _| ids.contains(id));
    tasks
}

/// `GET /api/background-tasks`.
pub async fn list(headers: HeaderMap) -> Response {
    let now = now_ms();
    let heavy = other_clients_kinds(client_id(&headers).as_deref(), now);
    let items = tokio::task::spawn_blocking(provider_items).await.unwrap_or_default();
    static FIRST_SEEN: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
    let mut tasks = with_runs(|runs| list_runs(runs, now));
    {
        let mut seen = FIRST_SEEN.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        tasks.extend(with_running_ms(items, &mut seen, now));
    }
    no_store(Json(json!({ "tasks": tasks, "heavy": heavy })).into_response())
}

/// `POST /api/background-tasks/heavy-leases`.
pub async fn acquire_lease(headers: HeaderMap, body: Bytes) -> Response {
    let parsed: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let kind = parsed.get("kind").and_then(Value::as_str).filter(|k| groups(k).is_some());
    let Some(kind) = kind else {
        return no_store(
            (StatusCode::BAD_REQUEST, Json(json!({ "code": "invalid_kind", "message": "Unknown heavy task kind." })))
                .into_response(),
        );
    };
    match acquire(kind, client_id(&headers).as_deref(), Some(HEAVY_TASK_LEASE_TTL_MS), now_ms()) {
        Ok(token) => no_store(
            (StatusCode::CREATED, Json(json!({ "token": token, "ttlMs": HEAVY_TASK_LEASE_TTL_MS }))).into_response(),
        ),
        Err(blocked_by) => no_store(
            (
                StatusCode::CONFLICT,
                Json(json!({
                    "code": "heavy_task_busy",
                    "message": format!("Another heavy task is already running ({blocked_by}). Wait for it to finish and try again."),
                    "kind": kind,
                    "blockedBy": blocked_by,
                })),
            )
                .into_response(),
        ),
    }
}

/// Express `res.sendStatus(code)`: the status text as a plain-text body.
fn send_status(code: StatusCode) -> Response {
    let body = if code == StatusCode::NO_CONTENT { String::new() } else { code.canonical_reason().unwrap_or("").to_string() };
    no_store((code, [(header::CONTENT_TYPE, "text/plain; charset=utf-8")], body).into_response())
}

/// `POST /api/background-tasks/heavy-leases/:token/renew`.
pub async fn renew_lease(headers: HeaderMap, Path(token): Path<String>) -> Response {
    let ok = renew(&token, client_id(&headers).as_deref(), now_ms());
    send_status(if ok { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND })
}

/// `DELETE /api/background-tasks/heavy-leases/:token`.
pub async fn release_lease(headers: HeaderMap, Path(token): Path<String>) -> Response {
    release(&token, client_id(&headers).as_deref());
    send_status(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_linger_count_and_drop_idle_units() {
        let mut runs = Runs::default();
        // Two overlapping units read as one run.
        let a = begin_unit(&mut runs, "cloudMetadata", 1000);
        let b = begin_unit(&mut runs, "cloudMetadata", 2000);
        assert!(a.created && !b.created);
        finish_unit(&mut runs, &a, true, 3000);
        finish_unit(&mut runs, &b, true, 4000);
        let listed = list_runs(&runs, 5000);
        assert_eq!(listed, vec![json!({"id": "cloudMetadata", "kind": "cloudMetadata", "processed": 2, "total": null, "unit": "items", "runningMs": 4000})]);
        // Within the linger window a new unit continues the run; one that did
        // nothing real restores the previous activity time.
        let late = 4000 + BACKGROUND_RUN_LINGER_MS;
        let c = begin_unit(&mut runs, "cloudMetadata", late);
        assert!(!c.created);
        finish_unit(&mut runs, &c, false, late + 10);
        assert_eq!(list_runs(&runs, late).len(), 1);
        assert!(list_runs(&runs, late + 1).is_empty());
        // After the linger a fresh run starts; an uncounted first unit leaves no trace.
        let d = begin_unit(&mut runs, "cloudMetadata", 100_000);
        assert!(d.created);
        finish_unit(&mut runs, &d, false, 100_001);
        assert!(runs.list.is_empty());
        // Kinds keep first-insertion order.
        let e = begin_unit(&mut runs, "nasAssets", 200_000);
        let f = begin_unit(&mut runs, "remoteFingerprint", 200_000);
        finish_unit(&mut runs, &f, true, 200_001);
        finish_unit(&mut runs, &e, true, 200_002);
        let kinds: Vec<_> = list_runs(&runs, 200_003).iter().map(|t| t["kind"].clone()).collect();
        assert_eq!(kinds, vec![json!("nasAssets"), json!("remoteFingerprint")]);
    }

    #[test]
    fn running_ms_counts_from_the_first_poll() {
        let mut seen = HashMap::new();
        let item = |id: &str| json!({ "id": id, "kind": "sourceCatalog", "processed": 0, "total": null, "unit": "items" });
        let first = with_running_ms(vec![item("a")], &mut seen, 1000);
        assert_eq!(first[0]["runningMs"], json!(0));
        let second = with_running_ms(vec![item("a"), item("b")], &mut seen, 4000);
        assert_eq!((second[0]["runningMs"].clone(), second[1]["runningMs"].clone()), (json!(3000), json!(0)));
        with_running_ms(vec![item("b")], &mut seen, 5000);
        assert!(!seen.contains_key("a"));
    }

    #[test]
    fn conflict_rules_match_shared() {
        assert!(heavy_tasks_conflict("libraryReset", "markClipsExport"));
        assert!(heavy_tasks_conflict("mediaAdding", "videoImages"));
        assert!(!heavy_tasks_conflict("faceDetection", "videoImages"));
        assert!(!heavy_tasks_conflict("markClipsExport", "libraryBackup"));
        assert!(heavy_tasks_conflict("libraryBackup", "libraryBackup"));
    }

    #[test]
    fn leases_block_other_clients_only_and_expire() {
        let t0 = 1_000_000;
        let a = acquire("videoImages", Some("tab-a-test"), Some(HEAVY_TASK_LEASE_TTL_MS), t0).unwrap();
        // Same client never trips over its own lease.
        let a2 = acquire("mediaAdding", Some("tab-a-test"), Some(HEAVY_TASK_LEASE_TTL_MS), t0).unwrap();
        assert_eq!(acquire("moving", Some("tab-b-test"), Some(HEAVY_TASK_LEASE_TTL_MS), t0), Err("videoImages".into()));
        // Anonymous callers always conflict.
        assert!(acquire("videoImages", None, Some(1), t0).is_err());
        assert_eq!(other_clients_kinds(Some("tab-b-test"), t0), vec!["videoImages", "mediaAdding"]);
        assert!(other_clients_kinds(Some("tab-a-test"), t0).is_empty());
        assert!(!renew(&a, Some("tab-b-test"), t0));
        assert!(renew(&a, Some("tab-a-test"), t0 + 1000));
        release(&a2, Some("tab-b-test"));
        assert_eq!(other_clients_kinds(Some("tab-b-test"), t0), vec!["videoImages", "mediaAdding"]);
        release(&a2, Some("tab-a-test"));
        // Expired after TTL from last renewal.
        assert!(other_clients_kinds(Some("tab-b-test"), t0 + 1000 + HEAVY_TASK_LEASE_TTL_MS).is_empty());
        assert!(!renew(&a, Some("tab-a-test"), t0 + 1000 + HEAVY_TASK_LEASE_TTL_MS));
    }
}
