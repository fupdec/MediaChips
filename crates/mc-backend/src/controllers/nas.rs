//! `/api/nas/*` — saved NAS connections (WebDAV / FTP), browsing, import and
//! ranged playback (port of `api/routes/Nas.routes.ts` + `api/services/nas/service.ts`).
//!
//! SFTP runs over russh (host key pinned by its SHA256 fingerprint).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::{
    body::Bytes,
    extract::{Path as AxPath, RawQuery},
    http::{header, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::controllers::cloud_accounts::now_ms;
use crate::controllers::media_copies_bulk::js_len;
use crate::controllers::media_relink::parse_nas_media_path;
use crate::services::nas_pool::{self, PooledTransport};
use crate::services::nas_transport::{self as nt, NasConfig, NasError, NasSecret, Transport};
use crate::services::secret_vault::{self, Vault};
use crate::services::source_profiles;
use crate::validation::type_name;

type Issues = Vec<(String, String)>;

const SESSION_TTL_MS: f64 = 6.0 * 60.0 * 60_000.0;
const OPERATION_TIMEOUT: Duration = Duration::from_secs(30);
const FIRST_BYTE_TIMEOUT: Duration = Duration::from_secs(60);
const OSHASH_CHUNK: u64 = 64 * 1024;

// ---------------------------------------------------------------- errors

fn error_response(e: &NasError) -> Response {
    let mut body = Map::new();
    body.insert("code".into(), json!(e.code));
    body.insert("message".into(), json!(e.message));
    if let Some(f) = &e.fingerprint {
        body.insert("fingerprint".into(), json!(f));
    }
    let status = StatusCode::from_u16(e.status).unwrap_or(StatusCode::BAD_GATEWAY);
    (status, Json(Value::Object(body))).into_response()
}

/// A `ZodError` inside a handler.
fn invalid_request() -> NasError {
    NasError::new("invalid_request", "Invalid NAS request.", 400)
}

fn db_fail<E>(_: E) -> NasError {
    NasError::connection_failed()
}

fn vault_fail(e: secret_vault::VaultError) -> NasError {
    NasError::new(e.code, e.message, e.status)
}

fn cancelled() -> NasError {
    NasError::new("cancelled", "NAS request cancelled.", 499)
}

fn library_changed() -> NasError {
    NasError::new("library_changed", "The active library changed. Try again.", 409)
}

fn not_found() -> NasError {
    NasError::new("not_found", "NAS file is unavailable.", 404)
}

fn reply(result: Result<Value, NasError>) -> Response {
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => error_response(&e),
    }
}

fn ok_body() -> Value {
    json!({ "ok": true })
}

// ---------------------------------------------------------------- library + vault

fn vault() -> Vault {
    Vault::new(secret_vault::data_root().join("nas-secrets"))
}

/// The active library path (`libraryKey(db)`) and a connection with the profile registry attached.
fn nas_db() -> Result<(String, crate::db::DbConn), NasError> {
    let db = crate::runtime::active_db().ok_or_else(NasError::connection_failed)?;
    let conn = source_profiles::open_library(&db).map_err(db_fail)?;
    Ok((db, conn))
}

fn assert_library(db: &str) -> Result<(), NasError> {
    if crate::runtime::active_db().as_deref() != Some(db) {
        return Err(library_changed());
    }
    Ok(())
}

async fn timed<T>(future: impl std::future::Future<Output = Result<T, NasError>>) -> Result<T, NasError> {
    tokio::time::timeout(OPERATION_TIMEOUT, future).await.unwrap_or_else(|_| Err(cancelled()))
}

// ---------------------------------------------------------------- validation (zod)

fn has_control(s: &str) -> bool {
    s.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f)
}

fn too_short(min: usize) -> String {
    format!("String must contain at least {min} character(s)")
}

fn too_long(max: usize) -> String {
    format!("String must contain at most {max} character(s)")
}

/// A string field: `Err(())` when parsing aborted (missing or wrong type), `Ok(None)` when optional and absent.
fn string_field<'a>(o: &'a Map<String, Value>, key: &str, path: &str, required: bool, issues: &mut Issues) -> Result<Option<&'a str>, ()> {
    match o.get(key) {
        None if required => {
            issues.push((path.into(), "Required".into()));
            Err(())
        }
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(other) => {
            issues.push((path.into(), format!("Expected string, received {}", type_name(other))));
            Err(())
        }
    }
}

/// `safeText(min, max)` checks on a present string.
fn safe_text_checks(s: &str, path: &str, min: usize, max: usize, issues: &mut Issues) {
    let len = js_len(s);
    if len < min {
        issues.push((path.into(), too_short(min)));
    }
    if len > max {
        issues.push((path.into(), too_long(max)));
    }
    if has_control(s) {
        issues.push((path.into(), "Control characters are not allowed".into()));
    }
}

fn uuid_valid(s: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$").expect("regex")
    })
    .is_match(s)
}

fn unrecognized(o: &Map<String, Value>, allowed: &[&str], issues: &mut Issues) {
    let extra: Vec<String> = o.keys().filter(|k| !allowed.contains(&k.as_str())).map(|k| format!("'{k}'")).collect();
    if !extra.is_empty() {
        issues.push(("(root)".into(), format!("Unrecognized key(s) in object: {}", extra.join(", "))));
    }
}

fn root_object(body: &Value) -> Result<&Map<String, Value>, Issues> {
    body.as_object().ok_or_else(|| vec![("(root)".to_string(), format!("Expected object, received {}", type_name(body)))])
}

/// `req.body ?? {}` after `express.json()`.
fn body_json(body: &Bytes) -> Value {
    if body.iter().all(u8::is_ascii_whitespace) {
        return json!({});
    }
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

/// `NasConnectionSchema.parse(raw)`.
#[derive(Clone, Debug)]
struct ConnInput {
    /// Output object in schema key order, with every present field.
    object: Map<String, Value>,
    config: NasConfig,
    secret: NasSecret,
}

impl ConnInput {
    /// The stored config: the input without credentials.
    fn stored(&self) -> Map<String, Value> {
        let mut o = self.object.clone();
        for k in ["password", "privateKey", "passphrase"] {
            o.shift_remove(k);
        }
        o
    }
}

const CONNECTION_KEYS: [&str; 10] =
    ["name", "protocol", "host", "port", "username", "root", "password", "privateKey", "passphrase", "hostFingerprint"];

fn validate_connection(body: &Value) -> Result<ConnInput, Issues> {
    let o = root_object(body)?;
    let mut issues: Issues = Vec::new();
    let mut aborted = false;

    let name = string_field(o, "name", "name", true, &mut issues);
    if let Ok(Some(s)) = name {
        safe_text_checks(s, "name", 1, 100, &mut issues);
    }
    aborted |= name.is_err();

    let protocol = match o.get("protocol") {
        None => {
            issues.push(("protocol".into(), "Required".into()));
            None
        }
        Some(Value::String(s)) if ["sftp", "ftp", "ftps", "webdav"].contains(&s.as_str()) => Some(s.as_str()),
        Some(Value::String(s)) => {
            issues.push((
                "protocol".into(),
                format!("Invalid enum value. Expected 'sftp' | 'ftp' | 'ftps' | 'webdav', received '{s}'"),
            ));
            None
        }
        Some(other) => {
            issues.push((
                "protocol".into(),
                format!("Expected 'sftp' | 'ftp' | 'ftps' | 'webdav', received {}", type_name(other)),
            ));
            None
        }
    };
    aborted |= protocol.is_none();

    let host = string_field(o, "host", "host", true, &mut issues);
    if let Ok(Some(s)) = host {
        let len = js_len(s);
        if len < 1 {
            issues.push(("host".into(), too_short(1)));
        }
        if len > 253 {
            issues.push(("host".into(), too_long(253)));
        }
        let ok = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || ".:[]_-".contains(c));
        if !ok {
            issues.push(("host".into(), "Enter a host name or IP, without a URL".into()));
        }
    }
    aborted |= host.is_err();

    let port = match o.get("port") {
        None => {
            issues.push(("port".into(), "Required".into()));
            None
        }
        Some(Value::Number(n)) => {
            let n = n.as_f64().unwrap_or(f64::NAN);
            if n.fract() != 0.0 {
                issues.push(("port".into(), "Expected integer, received float".into()));
            }
            if n < 1.0 {
                issues.push(("port".into(), "Number must be greater than or equal to 1".into()));
            }
            if n > 65535.0 {
                issues.push(("port".into(), "Number must be less than or equal to 65535".into()));
            }
            Some(n)
        }
        Some(other) => {
            issues.push(("port".into(), format!("Expected number, received {}", type_name(other))));
            None
        }
    };
    aborted |= port.is_none();

    let username = string_field(o, "username", "username", true, &mut issues);
    if let Ok(Some(s)) = username {
        safe_text_checks(s, "username", 1, 256, &mut issues);
    }
    aborted |= username.is_err();

    let root = string_field(o, "root", "root", true, &mut issues);
    if let Ok(Some(s)) = root {
        safe_text_checks(s, "root", 1, 2048, &mut issues);
        if !(s.starts_with('/') && !s.contains('\\') && !s.split('/').any(|p| p == "..")) {
            issues.push(("root".into(), "Use an absolute remote folder".into()));
        }
    }
    aborted |= root.is_err();

    let optional = |key: &str, max: usize, issues: &mut Issues| -> Result<Option<String>, ()> {
        let v = string_field(o, key, key, false, issues)?;
        if let Some(s) = v {
            if js_len(s) > max {
                issues.push((key.into(), too_long(max)));
            }
        }
        Ok(v.map(str::to_string))
    };
    let password = optional("password", 4096, &mut issues);
    let private_key = optional("privateKey", 65536, &mut issues);
    let passphrase = optional("passphrase", 4096, &mut issues);
    aborted |= password.is_err() || private_key.is_err() || passphrase.is_err();

    let fingerprint = string_field(o, "hostFingerprint", "hostFingerprint", false, &mut issues);
    if let Ok(Some(s)) = fingerprint {
        static FP: OnceLock<regex::Regex> = OnceLock::new();
        if !FP.get_or_init(|| regex::Regex::new(r"^SHA256:[A-Za-z0-9+/]{43}$").expect("regex")).is_match(s) {
            issues.push(("hostFingerprint".into(), "Invalid".into()));
        }
    }
    aborted |= fingerprint.is_err();

    unrecognized(o, &CONNECTION_KEYS, &mut issues);

    if aborted {
        return Err(issues);
    }
    let (protocol, host, username, root) = (protocol.unwrap_or_default(), host.ok().flatten().unwrap_or_default(), username.ok().flatten().unwrap_or_default(), root.ok().flatten().unwrap_or_default());
    let (password, private_key, passphrase) = (password.ok().flatten(), private_key.ok().flatten(), passphrase.ok().flatten());
    if protocol != "sftp" && private_key.as_deref().is_some_and(|k| !k.is_empty()) {
        issues.push(("(root)".into(), "SSH keys require SFTP".into()));
    }
    if protocol == "webdav" && username.contains(':') {
        issues.push(("(root)".into(), "WebDAV usernames cannot contain a colon".into()));
    }
    if protocol == "webdav" && root.split('/').any(|p| p == ".") {
        issues.push(("(root)".into(), "Use a WebDAV root without dot segments".into()));
    }
    if protocol != "sftp" && password.as_deref().unwrap_or("").chars().any(|c| matches!(c, '\r' | '\n' | '\0')) {
        issues.push(("(root)".into(), "FTP passwords cannot contain protocol control characters".into()));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut object = Map::new();
    for key in CONNECTION_KEYS {
        if let Some(v) = o.get(key) {
            object.insert(key.into(), v.clone());
        }
    }
    Ok(ConnInput {
        object,
        config: NasConfig {
            protocol: protocol.to_string(),
            host: host.to_string(),
            port: port.unwrap_or(0.0) as u16,
            username: username.to_string(),
            root: root.to_string(),
            host_fingerprint: fingerprint.ok().flatten().map(str::to_string),
        },
        secret: NasSecret { password, private_key, passphrase },
    })
}

/// `NasImportSchema` -> (connectionId, path).
fn validate_import(body: &Value) -> Result<(String, String), Issues> {
    let o = root_object(body)?;
    let mut issues: Issues = Vec::new();
    let id = string_field(o, "connectionId", "connectionId", true, &mut issues);
    if let Ok(Some(s)) = id {
        if !uuid_valid(s) {
            issues.push(("connectionId".into(), "Invalid uuid".into()));
        }
    }
    let path = string_field(o, "path", "path", true, &mut issues);
    if let Ok(Some(s)) = path {
        safe_text_checks(s, "path", 1, 2048, &mut issues);
    }
    unrecognized(o, &["connectionId", "path"], &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((id.ok().flatten().unwrap_or_default().to_string(), path.ok().flatten().unwrap_or_default().to_string()))
}

/// `NasBatchImportSchema` -> (connectionId, paths).
fn validate_batch(body: &Value) -> Result<(String, Vec<String>), Issues> {
    let o = root_object(body)?;
    let mut issues: Issues = Vec::new();
    let id = string_field(o, "connectionId", "connectionId", true, &mut issues);
    if let Ok(Some(s)) = id {
        if !uuid_valid(s) {
            issues.push(("connectionId".into(), "Invalid uuid".into()));
        }
    }
    let mut paths = Vec::new();
    match o.get("paths") {
        None => issues.push(("paths".into(), "Required".into())),
        Some(Value::Array(items)) => {
            if items.is_empty() {
                issues.push(("paths".into(), "Array must contain at least 1 element(s)".into()));
            }
            if items.len() > 20 {
                issues.push(("paths".into(), "Array must contain at most 20 element(s)".into()));
            }
            for (i, item) in items.iter().enumerate() {
                let path = format!("paths.{i}");
                match item {
                    Value::String(s) => {
                        safe_text_checks(s, &path, 1, 2048, &mut issues);
                        paths.push(s.clone());
                    }
                    other => issues.push((path, format!("Expected string, received {}", type_name(other)))),
                }
            }
        }
        Some(other) => issues.push(("paths".into(), format!("Expected array, received {}", type_name(other)))),
    }
    unrecognized(o, &["connectionId", "paths"], &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((id.ok().flatten().unwrap_or_default().to_string(), paths))
}

/// Express 5 (simple parser) query pairs; a repeated key is an array, never a string.
fn query_pairs(raw: Option<&str>) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for (k, v) in url::form_urlencoded::parse(raw.unwrap_or("").as_bytes()) {
        out.entry(k.into_owned()).or_default().push(v.into_owned());
    }
    out
}

fn query_string(q: &HashMap<String, Vec<String>>, key: &str) -> Option<String> {
    q.get(key).filter(|v| v.len() == 1).map(|v| v[0].clone())
}

/// `NasPathSchema` / `NasListSchema` (strict) over `req.query` -> (path, pageToken).
fn parse_path_query(raw: Option<&str>, allow_page: bool) -> Result<(String, Option<String>), NasError> {
    let q = query_pairs(raw);
    let allowed: &[&str] = if allow_page { &["path", "pageToken"] } else { &["path"] };
    if q.keys().any(|k| !allowed.contains(&k.as_str())) || q.values().any(|v| v.len() != 1) {
        return Err(invalid_request());
    }
    let path = query_string(&q, "path").unwrap_or_default();
    if js_len(&path) > 2048 || has_control(&path) {
        return Err(invalid_request());
    }
    let page = query_string(&q, "pageToken");
    if let Some(token) = &page {
        let canonical = !token.is_empty() && token.chars().all(|c| c.is_ascii_digit()) && (token == "0" || !token.starts_with('0'));
        if !canonical || token.len() > 16 {
            return Err(invalid_request());
        }
    }
    Ok((path, page))
}

fn connection_param(id: &str) -> Result<String, NasError> {
    if uuid_valid(id) {
        Ok(id.to_string())
    } else {
        Err(invalid_request())
    }
}

/// `z.coerce.number().int().positive()`.
fn media_param(id: &str) -> Result<i64, NasError> {
    crate::validation::js_string_to_number(id)
        .filter(|n| n.fract() == 0.0 && *n > 0.0 && *n <= 9_007_199_254_740_991.0)
        .map(|n| n as i64)
        .ok_or_else(invalid_request)
}

// ---------------------------------------------------------------- connection rows

struct Row {
    config: String,
    credential_ref: String,
}

/// `connectionRow(db, id)`.
fn connection_row(conn: &Connection, id: &str) -> Result<Row, NasError> {
    source_profiles::bind(conn, id, &["nas"]).map_err(db_fail)?;
    let row: Option<(String, String, String)> = conn
        .query_row("SELECT provider, config, credentialRef FROM main.sourceConnections WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()
        .map_err(db_fail)?;
    match row {
        Some((provider, config, credential_ref)) if provider == "nas" && !source_profiles::is_removed(conn, id) => {
            Ok(Row { config, credential_ref })
        }
        _ => Err(NasError::new("connection_not_found", "NAS connection is unavailable in this library.", 404)),
    }
}

/// `NasConnectionSchema.parse(JSON.parse(row.config))`.
fn stored_config(config: &str) -> Result<ConnInput, NasError> {
    let value: Value = serde_json::from_str(config).map_err(|_| NasError::connection_failed())?;
    validate_connection(&value).map_err(|_| invalid_request())
}

/// `publicConnection(row)`.
fn public_connection(id: &str, config: &str, credential_ref: &str) -> Result<Value, NasError> {
    let input = stored_config(config)?;
    let v = vault();
    let mut secret = NasSecret::default();
    if v.has(credential_ref).map_err(vault_fail)? {
        if let Ok(text) = v.get(credential_ref) {
            secret = NasSecret::from_json(&text);
        }
    }
    let (has_password, has_private_key) = (secret.has_password(), secret.has_private_key());
    let mut o = input.object;
    o.insert("id".into(), json!(id));
    o.insert("hasCredentials".into(), json!(has_password || has_private_key));
    o.insert("hasPassword".into(), json!(has_password));
    o.insert("hasPrivateKey".into(), json!(has_private_key));
    o.insert("capabilities".into(), json!({ "view": true, "seek": true, "download": true, "move": true, "delete": true }));
    Ok(Value::Object(o))
}

/// What `withTransport` needs once the row is read; no connection is held across awaits.
#[derive(Clone)]
pub(crate) struct Ctx {
    db: String,
    connection_id: String,
    config: NasConfig,
    /// Raw `sourceConnections.config` JSON for the pool fingerprint.
    config_json: String,
    credential_ref: String,
}

pub(crate) fn context(connection_id: &str) -> Result<Ctx, NasError> {
    let (db, conn) = nas_db()?;
    let row = connection_row(&conn, connection_id)?;
    let input = stored_config(&row.config)?;
    Ok(Ctx {
        db,
        connection_id: connection_id.to_string(),
        config: input.config,
        config_json: row.config,
        credential_ref: row.credential_ref,
    })
}

/// `context` for a given library (the original-operations worker may outlive a switch).
pub(crate) fn context_for(db: &str, connection_id: &str) -> Result<Ctx, NasError> {
    let conn = source_profiles::open_library(db).map_err(db_fail)?;
    let row = connection_row(&conn, connection_id)?;
    let input = stored_config(&row.config)?;
    Ok(Ctx {
        db: db.to_string(),
        connection_id: connection_id.to_string(),
        config: input.config,
        config_json: row.config,
        credential_ref: row.credential_ref,
    })
}

fn pool_fingerprint(ctx: &Ctx) -> String {
    nas_pool::nas_pool_fingerprint(&ctx.config_json, &ctx.credential_ref)
}

/// Fresh connect (no pool). Used for save/test and as the pool's connect callback.
pub(crate) async fn open(ctx: &Ctx) -> Result<Transport, NasError> {
    let secret = NasSecret::from_json(&vault().get(&ctx.credential_ref).map_err(vault_fail)?);
    nt::connect(&ctx.config, &secret).await
}

/// A NAS transport that may be returned to the idle pool (`withTransport` / `openSource`).
pub(crate) enum NasSession {
    Pooled(PooledTransport),
    Direct(Transport),
}

impl NasSession {
    pub(crate) fn get_mut(&mut self) -> &mut Transport {
        match self {
            NasSession::Pooled(p) => p.get_mut(),
            NasSession::Direct(t) => t,
        }
    }

    pub(crate) fn get(&self) -> &Transport {
        match self {
            NasSession::Pooled(p) => p.get(),
            NasSession::Direct(t) => t,
        }
    }

    pub(crate) fn release(self, reusable: bool) {
        match self {
            NasSession::Pooled(p) => p.release(reusable),
            NasSession::Direct(t) => t.close(),
        }
    }
}

/// Open a session: SFTP/WebDAV go through the shared pool; FTP is always fresh.
/// `remember` enables unreachable cool-down (Node's `openSource` / `connectRemembered`).
pub(crate) async fn begin_session(ctx: &Ctx, remember: bool) -> Result<(NasSession, bool), NasError> {
    if nas_pool::is_pooled_nas_protocol(&ctx.config.protocol) {
        let (pooled, reused) =
            nas_pool::open_pooled(&ctx.connection_id, &pool_fingerprint(ctx), remember, open(ctx)).await?;
        Ok((NasSession::Pooled(pooled), reused))
    } else {
        Ok((NasSession::Direct(open(ctx).await?), false))
    }
}

/// Take or open a pooled SFTP/WebDAV session the caller releases itself (stream).
pub(crate) async fn take_pooled(ctx: &Ctx, remember: bool) -> Result<(PooledTransport, bool), NasError> {
    nas_pool::open_pooled(&ctx.connection_id, &pool_fingerprint(ctx), remember, open(ctx)).await
}

/// `adapter.stat` through the pool (retry once when an idle session is stale).
pub(crate) async fn pooled_stat(ctx: &Ctx, remember: bool, key: &str) -> Result<nt::NasFile, NasError> {
    let (mut session, reused) = begin_session(ctx, remember).await?;
    match nt::adapter_stat(session.get_mut(), key).await {
        Ok(file) => {
            session.release(true);
            Ok(file)
        }
        Err(_err) if reused => {
            session.release(false);
            let (mut fresh, _) = begin_session(ctx, remember).await?;
            let result = nt::adapter_stat(fresh.get_mut(), key).await;
            fresh.release(result.is_ok());
            result
        }
        Err(err) => {
            session.release(false);
            Err(err)
        }
    }
}

/// `adapter.list` through the pool (retry once when an idle session is stale).
pub(crate) async fn pooled_list(
    ctx: &Ctx,
    remember: bool,
    key: &str,
    page: Option<&str>,
) -> Result<(Vec<nt::NasFile>, Option<String>), NasError> {
    let (mut session, reused) = begin_session(ctx, remember).await?;
    match nt::adapter_list(session.get_mut(), key, page).await {
        Ok(page) => {
            session.release(true);
            Ok(page)
        }
        Err(_err) if reused => {
            session.release(false);
            let (mut fresh, _) = begin_session(ctx, remember).await?;
            let result = nt::adapter_list(fresh.get_mut(), key, page).await;
            fresh.release(result.is_ok());
            result
        }
        Err(err) => {
            session.release(false);
            Err(err)
        }
    }
}

async fn drain_kept(t: &Transport, key: &str, start: u64, end: u64) -> Result<Vec<u8>, NasError> {
    use futures_util::StreamExt;
    let mut body = t.read_kept(key, start, end).await?;
    let mut out = Vec::new();
    while let Some(chunk) = body.next().await {
        out.extend_from_slice(&chunk?);
    }
    Ok(out)
}

/// Bounded range read through the pool; keeps the session for reclaim after the body.
pub(crate) async fn pooled_read_bytes(ctx: &Ctx, remember: bool, key: &str, start: u64, end: u64) -> Result<Vec<u8>, NasError> {
    let (session, reused) = begin_session(ctx, remember).await?;
    match drain_kept(session.get(), key, start, end).await {
        Ok(bytes) => {
            session.release(true);
            Ok(bytes)
        }
        Err(_err) if reused => {
            session.release(false);
            let (fresh, _) = begin_session(ctx, remember).await?;
            let result = drain_kept(fresh.get(), key, start, end).await;
            fresh.release(result.is_ok());
            result
        }
        Err(err) => {
            session.release(false);
            Err(err)
        }
    }
}

/// Re-stat + kept range on one session (playable→Range handoff). On failure the
/// session is released; on success the caller releases after the response body ends.
pub(crate) async fn verified_kept_range(
    mut session: NasSession,
    key: &str,
    start: u64,
    end: u64,
    expected_version: &str,
    expected_size: i64,
) -> Result<(nt::ByteStream, NasSession), NasError> {
    let after = match nt::adapter_stat(session.get_mut(), key).await {
        Ok(file) => file,
        Err(err) => {
            session.release(false);
            return Err(err);
        }
    };
    if after.version() != expected_version || after.size as i64 != expected_size {
        session.release(true);
        return Err(NasError::new(
            "source_version_changed",
            "The NAS file changed. Open the new version.",
            412,
        ));
    }
    match session.get().read_kept(key, start, end).await {
        Ok(stream) => Ok((stream, session)),
        Err(err) => {
            session.release(false);
            Err(err)
        }
    }
}

/// MediaCopies / playable→Range handoff: take the idle pooled session (or open one),
/// re-stat on it, then read while the caller holds the session until the response body
/// ends. FTP is unpooled — consuming read, no session to release.
pub(crate) async fn copies_stream_session(
    ctx: &Ctx,
    key: &str,
    start: u64,
    end: u64,
    expected_version: &str,
    expected_size: i64,
) -> Result<(nt::ByteStream, Option<NasSession>), NasError> {
    if !nas_pool::is_pooled_nas_protocol(&ctx.config.protocol) {
        let transport = open(ctx).await?;
        let stream = transport.read(key, start, end).await?;
        return Ok((stream, None));
    }

    let (session, reused) = begin_session(ctx, true).await?;
    match verified_kept_range(session, key, start, end, expected_version, expected_size).await {
        Ok((stream, session)) => Ok((stream, Some(session))),
        Err(err) if reused && err.code != "source_version_changed" => {
            let (fresh, _) = begin_session(ctx, true).await?;
            let (stream, session) = verified_kept_range(fresh, key, start, end, expected_version, expected_size).await?;
            Ok((stream, Some(session)))
        }
        Err(err) => Err(err),
    }
}

// ---------------------------------------------------------------- playback sessions

#[derive(Clone)]
struct Session {
    library: String,
    media_id: Option<i64>,
    media_path: Option<String>,
    location_id: Option<String>,
    connection_id: String,
    path: String,
    size: u64,
    version: String,
    expires: f64,
}

fn sessions() -> &'static Mutex<Vec<(String, Session)>> {
    static SESSIONS: OnceLock<Mutex<Vec<(String, Session)>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(Vec::new()))
}

fn invalidate_connection(id: &str) {
    nas_pool::invalidate_connection(id);
    if let Ok(mut list) = sessions().lock() {
        list.retain(|(_, s)| s.connection_id != id);
    }
    // `activeRequests`: running streams of this connection stop.
    if let Ok(active) = active_streams().lock() {
        for (_, connection, abort) in active.iter() {
            if connection == id {
                abort.store(true, Ordering::SeqCst);
            }
        }
    }
}

type ActiveStreams = Vec<(u64, String, Arc<AtomicBool>)>;

/// `track(connectionId, controller)`: streams a connection change aborts.
fn active_streams() -> &'static Mutex<ActiveStreams> {
    static ACTIVE: OnceLock<Mutex<ActiveStreams>> = OnceLock::new();
    ACTIVE.get_or_init(Default::default)
}

#[derive(Default)]
struct TraceData {
    status: u16,
    sent: u64,
    stat_at: Option<u128>,
    first_byte_at: Option<u128>,
    body_started: bool,
    done: bool,
    stalled: bool,
    error: Option<String>,
}

/// One stream request: tracked for aborts while alive, and logged as one
/// `[nas-stream]` diagnostics line (timings and outcome) when it ends.
struct StreamTrace {
    token: u64,
    abort: Arc<AtomicBool>,
    line: String,
    size: u64,
    started: std::time::Instant,
    data: Mutex<TraceData>,
    /// Holds background NAS work off while the stream runs (foregroundActivity).
    _foreground: crate::services::nas_media_assets::ForegroundGuard,
}

impl StreamTrace {
    fn start(head: bool, connection_id: &str, path: &str, range: Option<&str>, size: u64) -> Arc<Self> {
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let token = SEQ.fetch_add(1, Ordering::Relaxed);
        let abort = Arc::new(AtomicBool::new(false));
        if let Ok(mut active) = active_streams().lock() {
            active.push((token, connection_id.to_string(), abort.clone()));
        }
        let id8: String = connection_id.chars().take(8).collect();
        let line = format!(
            "[nas-stream] {} {id8} {} range={}",
            if head { "HEAD" } else { "GET" },
            posix_basename(path),
            range.unwrap_or("-")
        );
        let data = Mutex::new(TraceData { status: 200, ..Default::default() });
        let _foreground = crate::services::nas_media_assets::begin_foreground_work();
        Arc::new(StreamTrace { token, abort, line, size, started: std::time::Instant::now(), data, _foreground })
    }
    fn aborted(&self) -> bool {
        self.abort.load(Ordering::SeqCst)
    }
    fn elapsed(&self) -> u128 {
        self.started.elapsed().as_millis()
    }
    fn update(&self, f: impl FnOnce(&mut TraceData)) {
        if let Ok(mut d) = self.data.lock() {
            f(&mut d);
        }
    }
    fn summary(&self) -> String {
        let d = self.data.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default();
        let ms = |v: Option<u128>| v.map_or("-".to_string(), |v| v.to_string());
        let client_closed = d.body_started && !d.done && d.error.is_none();
        format!(
            "{} -> {} size={} sent={} stat={}ms firstByte={}ms total={}ms clientClosed={client_closed} stalled={}{}",
            self.line,
            d.status,
            self.size,
            d.sent,
            ms(d.stat_at),
            ms(d.first_byte_at),
            self.elapsed(),
            d.stalled,
            d.error.map(|e| format!(" error=\"{e}\"")).unwrap_or_default()
        )
    }
}

impl Drop for StreamTrace {
    fn drop(&mut self) {
        if let Ok(mut active) = active_streams().lock() {
            active.retain(|(t, _, _)| *t != self.token);
        }
        eprintln!("{}", self.summary());
    }
}

fn drop_session(id: &str) {
    if let Ok(mut list) = sessions().lock() {
        list.retain(|(key, _)| key != id);
    }
}

/// `playbackPlan(db, session, title)`.
fn playback_plan(session: Session, title: &str) -> Value {
    let id = crate::services::change_history::random_uuid();
    let route = match session.media_id {
        None => format!("/connections/{}", session.connection_id),
        Some(m) => format!("/media/{m}"),
    };
    if let Ok(mut list) = sessions().lock() {
        let now = now_ms();
        list.retain(|(_, s)| s.expires >= now);
        while list.len() >= 100 {
            list.remove(0);
        }
        list.push((id.clone(), Session { expires: now + SESSION_TTL_MS, ..session }));
    }
    json!({ "url": format!("/api/nas{route}/stream?session={id}"), "kind": "mp4", "title": title,
            "qualities": [], "quality": null, "adaptive": false })
}

// ---------------------------------------------------------------- import

fn posix_basename(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

/// `importPath(input)` -> (resourceKey, ext, kind).
fn import_path(input: &str) -> Result<(String, String, &'static str), NasError> {
    let key = nt::normalize_rel(input)?;
    let ext = crate::controllers::cloud_accounts::posix_ext(&key);
    let kind = crate::controllers::copy_discovery::media_file_kind(&key)
        .ok_or_else(|| NasError::new("unsupported_format", "Select a supported video, audio or image file.", 415))?;
    Ok((key, ext, kind))
}

fn invalid_file() -> NasError {
    NasError::new("invalid_file", "Select a non-empty media file.", 422)
}

fn usable_file(file: &nt::NasFile) -> bool {
    !file.is_directory && file.size > 0 && file.size <= 9_007_199_254_740_991
}

async fn read_sample(t: Transport, key: &str, start: u64, length: u64) -> Result<Vec<u8>, NasError> {
    let body = t.read(key, start, start + length - 1).await?;
    let bytes = nt::collect(body, length as usize).await?;
    if bytes.len() as u64 != length {
        return Err(NasError::connection_failed());
    }
    Ok(bytes)
}

async fn sample_transport(ctx: &Ctx, session: Option<&Transport>) -> Result<Transport, NasError> {
    match session.and_then(Transport::reusable) {
        Some(t) => Ok(t),
        None => open(ctx).await,
    }
}

/// `computeSourceOshash` for NAS: head and tail through separate sessions, then a final stat.
async fn nas_oshash(ctx: &Ctx, key: &str, version: &str, session: Option<&Transport>) -> Result<String, NasError> {
    let mut first = sample_transport(ctx, session).await?;
    let before = nt::adapter_stat(&mut first, key).await?;
    assert_library(&ctx.db)?;
    if before.is_directory || before.size <= 8 {
        return Err(NasError::connection_failed());
    }
    if before.version() != version {
        return Err(NasError::new("file_changed", "NAS file changed during import.", 409));
    }
    let size = before.size;
    let chunk = if size < OSHASH_CHUNK { size / 8 * 8 } else { OSHASH_CHUNK };
    let head = read_sample(first, key, 0, chunk).await?;
    let unchanged = |current: &nt::NasFile| -> Result<(), NasError> {
        assert_library(&ctx.db)?;
        if current.is_directory || current.size != size || current.version() != before.version() {
            return Err(NasError::connection_failed());
        }
        Ok(())
    };
    let mut second = sample_transport(ctx, session).await?;
    unchanged(&nt::adapter_stat(&mut second, key).await?)?;
    let tail = read_sample(second, key, size - chunk, chunk).await?;
    let mut third = sample_transport(ctx, session).await?;
    unchanged(&nt::adapter_stat(&mut third, key).await?)?;
    Ok(crate::services::oshash_backfill::compute_from_chunks(size, &head, &tail))
}

fn now_iso(conn: &Connection) -> Result<String, NasError> {
    crate::timestamps::now_iso(conn).map_err(db_fail)
}

/// `storeFile(db, connectionId, input, file, …)`.
async fn store_file(ctx: &Ctx, input: &str, file: &nt::NasFile, session: Option<&Transport>) -> Result<Value, NasError> {
    let (key, ext, kind) = import_path(input)?;
    if !usable_file(file) {
        return Err(invalid_file());
    }
    let version = file.version();
    let basename = posix_basename(&key).to_string();
    let in_trash = || NasError::new("in_trash", "Restore this file from Trash before importing it again.", 409);
    let type_id = {
        let (_, conn) = nas_db()?;
        let locations: Vec<(String, i64, String)> = {
            let mut stmt = conn
                .prepare("SELECT id, mediaId, version FROM mediaLocations WHERE connectionId = ?1 AND resourceKey = ?2")
                .map_err(db_fail)?;
            let rows = stmt
                .query_map(params![ctx.connection_id, key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(db_fail)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db_fail)?;
            rows
        };
        if let Some((location_id, media_id, _)) = locations.iter().find(|(_, _, v)| nt::version_matches(v, &version)) {
            if let Some(existing) = crate::repositories::media::find_by_id(&conn, *media_id).map_err(db_fail)? {
                if !existing.get("deletedAt").is_none_or(Value::is_null) {
                    return Err(in_trash());
                }
                let verified = now_iso(&conn)?;
                conn.execute(
                    "UPDATE mediaLocations SET version = ?1, availability = 'available', lastVerifiedAt = ?2 WHERE id = ?3",
                    params![version, verified, location_id],
                )
                .map_err(db_fail)?;
                crate::controllers::copy_discovery::request_automatic_copy_discovery(
                    &conn,
                    &[crate::controllers::copy_discovery::AutoRootInput::remote(&ctx.connection_id, &key)],
                    "import",
                    false,
                );
                let title = existing.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).unwrap_or(&basename);
                return Ok(json!({ "id": existing.get("id").cloned().unwrap_or(Value::Null), "title": title, "created": false }));
            }
        }
        let media_type = crate::repositories::media_types::find_by_type(&conn, kind).map_err(db_fail)?;
        media_type
            .get("id")
            .and_then(Value::as_i64)
            .ok_or_else(|| NasError::new("media_type", "This media type is not configured.", 422))?
    };
    let oshash = if file.size > 8 {
        connection_row(&nas_db()?.1, &ctx.connection_id)?;
        let reuse = session.filter(|_| ctx.config.protocol != "ftp" && ctx.config.protocol != "ftps");
        Some(nas_oshash(ctx, &key, &version, reuse).await?)
    } else {
        None
    };
    assert_library(&ctx.db)?;
    let (_, conn) = nas_db()?;
    let media_path = format!(
        "nas://{}/{}?v={}",
        ctx.connection_id,
        key.split('/').map(crate::services::scraper::encode_uri_component).collect::<Vec<_>>().join("/"),
        nt::sha256_hex(&version)
    );
    let suffix = format!(".{ext}");
    let name = if basename.ends_with(&suffix) && basename != suffix { &basename[..basename.len() - suffix.len()] } else { &basename };
    let tx = conn.unchecked_transaction().map_err(db_fail)?;
    let (row, created) = crate::repositories::media::find_or_create_by_path(
        &tx,
        &media_path,
        Some(&basename),
        Some(name),
        Some(&ext),
        Some(file.size as f64),
        None,
        Some(type_id),
    )
    .map_err(db_fail)?;
    if !row.get("deletedAt").is_none_or(Value::is_null) {
        return Err(in_trash());
    }
    let media_id = row.get("id").and_then(Value::as_i64).ok_or_else(NasError::connection_failed)?;
    let verified = now_iso(&tx)?;
    tx.execute(
        "INSERT INTO mediaLocations (id, mediaId, connectionId, resourceKey, version, availability, lastVerifiedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, 'available', ?6) ON CONFLICT DO NOTHING",
        params![crate::services::change_history::random_uuid(), media_id, ctx.connection_id, key, version, verified],
    )
    .map_err(db_fail)?;
    if created {
        if let Some(hash) = &oshash {
            let mut data = Map::new();
            data.insert("oshash".into(), json!(hash));
            crate::repositories::media::update_by_id(&tx, media_id, &data, false).map_err(db_fail)?;
        }
        if kind != "image" {
            tx.execute("INSERT INTO videoMetadata (mediaId, duration) VALUES (?1, 0)", [media_id]).map_err(db_fail)?;
        }
    }
    tx.commit().map_err(db_fail)?;
    crate::controllers::copy_discovery::request_automatic_copy_discovery(
        &conn,
        &[crate::controllers::copy_discovery::AutoRootInput::remote(&ctx.connection_id, &key)],
        "import",
        false,
    );
    let title = row.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).unwrap_or(&basename).to_string();
    Ok(json!({ "id": media_id, "title": title, "created": created }))
}

// ---------------------------------------------------------------- service operations

async fn save_connection(input: ConnInput, id: Option<String>) -> Result<Value, NasError> {
    let id = id.unwrap_or_else(crate::services::change_history::random_uuid);
    let removed = || NasError::new("connection_not_found", "NAS connection was removed.", 404);
    let (db, conn) = nas_db()?;
    if source_profiles::is_removed(&conn, &id) {
        return Err(removed());
    }
    let bound = source_profiles::bind(&conn, &id, &["nas"]).map_err(db_fail)?;
    let old: Option<(String, String, String)> = match bound {
        Some(p) => Some((p.provider, p.config, p.credential_ref)),
        None => conn
            .query_row("SELECT provider, config, credentialRef FROM main.sourceConnections WHERE id = ?1", [&id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()
            .map_err(db_fail)?,
    };
    drop(conn);
    if old.as_ref().is_some_and(|(provider, _, _)| provider != "nas") {
        return Err(NasError::new("connection_identity", "This connection belongs to another provider.", 409));
    }
    let has_new_secret = input.secret.has_password() || input.secret.has_private_key();
    let secret = if has_new_secret {
        input.secret.clone()
    } else if let Some((_, _, cred)) = &old {
        NasSecret::from_json(&vault().get(cred).map_err(vault_fail)?)
    } else {
        NasSecret::default()
    };
    if !secret.has_password() && !secret.has_private_key() {
        return Err(NasError::new("credentials_required", "Enter a password or SSH private key.", 400));
    }
    timed(async {
        let mut transport = nt::connect(&input.config, &secret).await?;
        transport.list("").await?;
        Ok(())
    })
    .await?;
    assert_library(&db)?;
    let (_, conn) = nas_db()?;
    if source_profiles::is_removed(&conn, &id) {
        return Err(removed());
    }
    if let Some((_, previous, _)) = &old {
        let previous = stored_config(previous)?.config;
        let c = &input.config;
        if previous.protocol != c.protocol
            || previous.host != c.host
            || previous.port != c.port
            || previous.username != c.username
            || previous.root != c.root
        {
            return Err(NasError::new(
                "connection_identity",
                "Create a new connection to change the server, account or root folder.",
                409,
            ));
        }
    }
    let config = Value::Object(input.stored()).to_string();
    let reference = old.as_ref().map(|(_, _, c)| c.clone()).unwrap_or_else(crate::services::change_history::random_uuid);
    let v = vault();
    if has_new_secret {
        v.set(&reference, &secret.to_json()).map_err(vault_fail)?;
    }
    let created = now_iso(&conn)?;
    let saved = conn.execute(
        "INSERT INTO main.sourceConnections (id, provider, config, credentialRef, createdAt) VALUES (?1, 'nas', ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET config = excluded.config",
        params![id, config, reference, created],
    );
    if saved.is_err() {
        if old.is_none() {
            let _ = v.delete(&reference);
        }
        return Err(NasError::connection_failed());
    }
    invalidate_connection(&id);
    crate::controllers::copy_discovery::notify_copy_source_connected(&conn, &id);
    let row = connection_row(&conn, &id)?;
    public_connection(&id, &row.config, &row.credential_ref)
}

fn disconnect_connection(conn: &Connection, id: &str) -> Result<(), NasError> {
    let row = connection_row(conn, id)?;
    vault().delete(&row.credential_ref).map_err(vault_fail)?;
    invalidate_connection(id);
    crate::controllers::cloud_accounts::mark_catalog_source_disconnected(conn, id).map_err(|_| NasError::connection_failed())
}

async fn list_files(id: &str, relative: &str, page: Option<&str>) -> Result<Value, NasError> {
    let normalized = nt::normalize_rel(relative)?;
    let ctx = context(id)?;
    let (entries, next) = timed(async {
        // Browsing opens many folders in a row; reuse the idle pool like Node `{ pool: true }`.
        let page = pooled_list(&ctx, false, &normalized, page).await?;
        assert_library(&ctx.db)?;
        Ok(page)
    })
    .await?;
    assert_library(&ctx.db)?;
    let (_, conn) = nas_db()?;
    let files: Vec<&str> = entries.iter().filter(|e| !e.is_directory).map(|e| e.path.as_str()).collect();
    let mut imported: HashMap<(String, String), i64> = HashMap::new();
    for chunk in files.chunks(500) {
        let marks = vec!["?"; chunk.len()].join(", ");
        let sql = format!("SELECT resourceKey, version, mediaId FROM mediaLocations WHERE connectionId = ? AND resourceKey IN ({marks})");
        let mut stmt = conn.prepare(&sql).map_err(db_fail)?;
        let mut args: Vec<&dyn rusqlite::ToSql> = vec![&ctx.connection_id];
        args.extend(chunk.iter().map(|p| p as &dyn rusqlite::ToSql));
        let rows = stmt
            .query_map(args.as_slice(), |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
            .map_err(db_fail)?;
        for row in rows {
            let (key, version, media_id) = row.map_err(db_fail)?;
            imported.insert((key, version), media_id);
        }
    }
    let list: Vec<Value> = entries
        .iter()
        .map(|entry| {
            let mut o = entry.object_json();
            o.insert("path".into(), json!(entry.path));
            let media_id = if entry.is_directory {
                Value::Null
            } else {
                imported.get(&(entry.path.clone(), entry.version())).map_or(Value::Null, |m| json!(m))
            };
            o.insert("mediaId".into(), media_id);
            Value::Object(o)
        })
        .collect();
    let mut out = Map::new();
    out.insert("path".into(), json!(normalized));
    out.insert("entries".into(), Value::Array(list));
    out.insert("truncated".into(), json!(next.is_some()));
    if let Some(n) = next {
        out.insert("nextPageToken".into(), json!(n));
    }
    Ok(Value::Object(out))
}

async fn import_one(id: &str, input: &str) -> Result<Value, NasError> {
    let (key, _, _) = import_path(input)?;
    let ctx = context(id)?;
    timed(async {
        let mut t = open(&ctx).await?;
        assert_library(&ctx.db)?;
        let file = nt::adapter_stat(&mut t, &key).await?;
        assert_library(&ctx.db)?;
        store_file(&ctx, &key, &file, Some(&t)).await
    })
    .await
}

async fn import_many(id: &str, inputs: Vec<String>) -> Result<Value, NasError> {
    if inputs.is_empty() || inputs.len() > 20 {
        return Err(NasError::new("invalid_request", "Select between 1 and 20 files per request.", 400));
    }
    let ctx = context(id)?;
    let mut t = timed(open(&ctx)).await?;
    assert_library(&ctx.db)?;
    let mut seen = std::collections::HashSet::new();
    let mut results = Vec::new();
    for input in inputs {
        if !seen.insert(input.clone()) {
            continue;
        }
        assert_library(&ctx.db)?;
        let outcome = timed(async {
            let (key, _, _) = import_path(&input)?;
            // FTP sessions end after a bounded read; each file stats through a live session.
            if matches!(t, Transport::Ftp(_)) {
                t = open(&ctx).await?;
            }
            let file = nt::adapter_stat(&mut t, &key).await?;
            assert_library(&ctx.db)?;
            store_file(&ctx, &key, &file, Some(&t)).await
        })
        .await;
        assert_library(&ctx.db)?;
        let mut item = Map::new();
        item.insert("path".into(), json!(input));
        match outcome {
            Ok(Value::Object(stored)) => {
                item.insert("ok".into(), json!(true));
                item.extend(stored);
            }
            Ok(_) => {}
            Err(e) => {
                item.insert("ok".into(), json!(false));
                item.insert("code".into(), json!(e.code));
                item.insert("message".into(), json!(e.message));
            }
        }
        results.push(Value::Object(item));
    }
    Ok(json!({ "results": results }))
}

async fn prepare_preview(id: &str, input: &str) -> Result<Value, NasError> {
    let (key, _, _) = import_path(input)?;
    let ctx = context(id)?;
    let file = timed(async {
        let file = pooled_stat(&ctx, false, &key).await?;
        assert_library(&ctx.db)?;
        Ok(file)
    })
    .await?;
    assert_library(&ctx.db)?;
    if !usable_file(&file) {
        return Err(invalid_file());
    }
    let title = posix_basename(&key).to_string();
    Ok(playback_plan(
        Session {
            library: ctx.db,
            media_id: None,
            media_path: None,
            location_id: None,
            connection_id: id.to_string(),
            path: key,
            size: file.size,
            version: file.version(),
            expires: 0.0,
        },
        &title,
    ))
}

pub(crate) struct Location {
    pub(crate) id: String,
    pub(crate) connection_id: String,
    pub(crate) resource_key: String,
    pub(crate) version: String,
    availability: String,
}

/// `resolveMediaLocation(db, mediaId)` for a `nas://` card.
pub(crate) fn resolve_nas_location(conn: &Connection, media_id: i64, path: &str) -> Option<Location> {
    let (connection_id, resource_key) = parse_nas_media_path(path)?;
    let mut stmt = conn
        .prepare(
            "SELECT ml.id, ml.connectionId, ml.resourceKey, ml.version, ml.availability FROM mediaLocations ml
             INNER JOIN sourceConnections sc ON sc.id = ml.connectionId WHERE ml.mediaId = ?1 AND sc.provider = 'nas'",
        )
        .ok()?;
    let mut candidates: Vec<Location> = stmt
        .query_map([media_id], |r| {
            Ok(Location {
                id: r.get(0)?,
                connection_id: r.get(1)?,
                resource_key: r.get(2)?,
                version: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                availability: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            })
        })
        .ok()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .ok()?;
    static REV: OnceLock<regex::Regex> = OnceLock::new();
    let revision = REV
        .get_or_init(|| regex::Regex::new(r"(?i)\?v=([0-9a-f]{64})$").expect("regex"))
        .captures(path)
        .map(|c| c[1].to_string());
    let matched = candidates.iter().position(|l| {
        l.connection_id == connection_id
            && l.resource_key == resource_key
            && revision.as_ref().is_none_or(|rev| l.version == format!("sha256:{rev}") || &nt::sha256_hex(&l.version) == rev)
    });
    match matched {
        Some(i) => Some(candidates.swap_remove(i)),
        None if candidates.len() == 1 => candidates.pop(),
        None => None,
    }
}

fn media_alive(media: &Option<Value>) -> Option<&Value> {
    media.as_ref().filter(|m| m.get("deletedAt").is_none_or(Value::is_null))
}

fn media_path_of(media: &Value) -> &str {
    media.get("path").and_then(Value::as_str).unwrap_or("")
}

/// `prepare(db, mediaId)`.
async fn prepare(media_id: i64) -> Result<Value, NasError> {
    let (db, conn) = nas_db()?;
    let media = crate::repositories::media::find_by_id(&conn, media_id).map_err(db_fail)?;
    let Some(card) = media_alive(&media).filter(|m| parse_nas_media_path(media_path_of(m)).is_some()) else {
        return Err(not_found());
    };
    let title = card.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    if let Some(offline) = crate::controllers::source_catalog::offline_playback(&conn, &db, media_id, &title) {
        return Ok(offline);
    }
    let original_path = media_path_of(card).to_string();
    let location = resolve_nas_location(&conn, media_id, &original_path).ok_or_else(|| {
        NasError::new("location_not_found", "NAS location is missing. Reconnect and import the file again.", 409)
    })?;
    drop(conn);
    let ctx = context(&location.connection_id)?;
    let file = timed(async {
        let file = pooled_stat(&ctx, false, &location.resource_key).await?;
        assert_library(&ctx.db)?;
        Ok(file)
    })
    .await?;
    assert_library(&ctx.db)?;
    if !usable_file(&file) {
        return Err(not_found());
    }
    let (_, conn) = nas_db()?;
    let current = crate::repositories::media::find_by_id(&conn, media_id).map_err(db_fail)?;
    if media_alive(&current).is_none_or(|m| media_path_of(m) != original_path) {
        return Err(NasError::new("media_changed", "The file changed. Open it again.", 409));
    }
    let version = file.version();
    if !nt::version_matches(&location.version, &version) {
        return Err(NasError::new(
            "file_changed",
            "The NAS file changed since import. Re-import it as a new version before using saved markers.",
            409,
        ));
    }
    let verified = now_iso(&conn)?;
    conn.execute(
        "UPDATE mediaLocations SET version = ?1, availability = 'available', lastVerifiedAt = ?2 WHERE id = ?3",
        params![version, verified, location.id],
    )
    .map_err(db_fail)?;
    let _ = location.availability;
    Ok(playback_plan(
        Session {
            library: db,
            media_id: Some(media_id),
            media_path: Some(original_path),
            location_id: Some(location.id),
            connection_id: location.connection_id,
            path: location.resource_key,
            size: file.size,
            version,
            expires: 0.0,
        },
        &title,
    ))
}

fn expired_session() -> NasError {
    NasError::new("expired_session", "Playback session expired. Reconnect and retry.", 410)
}

/// `stream(db, req, res, mediaId, connectionId, sessionId)`.
async fn stream(
    media_id: Option<i64>,
    connection_id: Option<&str>,
    session_id: &str,
    head: bool,
    headers: &HeaderMap,
    download: bool,
) -> Result<Response, NasError> {
    let (db, conn) = nas_db()?;
    let session = sessions().lock().ok().and_then(|list| list.iter().find(|(k, _)| k == session_id).map(|(_, s)| s.clone()));
    let Some(session) = session else { return Err(expired_session()) };
    let media = match media_id {
        Some(m) => crate::repositories::media::find_by_id(&conn, m).map_err(db_fail)?,
        None => None,
    };
    let location: Option<(i64, String, String, String)> = match &session.location_id {
        Some(lid) => conn
            .query_row(
                "SELECT mediaId, connectionId, resourceKey, version FROM mediaLocations WHERE id = ?1",
                [lid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, Option<String>>(3)?.unwrap_or_default())),
            )
            .optional()
            .map_err(db_fail)?,
        None => None,
    };
    let valid = session.media_id == media_id
        && session.library == db
        && session.expires >= now_ms()
        && match media_id {
            None => Some(session.connection_id.as_str()) == connection_id,
            Some(m) => {
                media_alive(&media).is_some_and(|card| Some(media_path_of(card)) == session.media_path.as_deref())
                    && location.as_ref().is_some_and(|(lm, lc, lk, lv)| {
                        *lm == m && *lc == session.connection_id && *lk == session.path && *lv == session.version
                    })
            }
        };
    if !valid {
        return Err(expired_session());
    }
    let row = connection_row(&conn, &session.connection_id)?;
    drop(conn);
    let etag = format!("\"{}\"", nt::sha256_hex(&session.version));
    let header_str = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let if_range = header_str(header::IF_RANGE).filter(|v| !v.is_empty());
    let range_header = if if_range.as_ref().is_some_and(|v| *v != etag) { None } else { header_str(header::RANGE) };
    let Some((start, end, partial)) = nt::parse_range(range_header.as_deref(), session.size) else {
        return Ok(Response::builder()
            .status(416)
            .header(header::CONTENT_RANGE, format!("bytes */{}", session.size))
            .body(axum::body::Body::empty())
            .unwrap_or_else(|_| StatusCode::RANGE_NOT_SATISFIABLE.into_response()));
    };
    let trace = StreamTrace::start(head, &session.connection_id, &session.path, header_str(header::RANGE).as_deref(), session.size);
    let result = stream_body(db, row, session, session_id, media_id, (head, download), (start, end, partial), etag, trace.clone()).await;
    if let Err(e) = &result {
        trace.update(|d| d.error = Some(format!("{} {}", e.code, e.message).trim().to_string()));
    }
    result
}

/// Open + stat for a stream request, with one retry when an idle pooled session is stale.
async fn stream_open_stat(
    ctx: &Ctx,
    path: &str,
) -> Result<(Option<PooledTransport>, Option<Transport>, nt::NasFile), NasError> {
    if nas_pool::is_pooled_nas_protocol(&ctx.config.protocol) {
        let (mut pooled, reused) = take_pooled(ctx, false).await?;
        match nt::adapter_stat(pooled.get_mut(), path).await {
            Ok(file) => Ok((Some(pooled), None, file)),
            Err(_err) if reused => {
                pooled.release(false);
                let (mut fresh, _) = take_pooled(ctx, false).await?;
                let file = nt::adapter_stat(fresh.get_mut(), path).await?;
                Ok((Some(fresh), None, file))
            }
            Err(err) => {
                pooled.release(false);
                Err(err)
            }
        }
    } else {
        let mut direct = open(ctx).await?;
        let file = nt::adapter_stat(&mut direct, path).await?;
        Ok((None, Some(direct), file))
    }
}

#[allow(clippy::too_many_arguments)]
async fn stream_body(
    db: String,
    row: Row,
    session: Session,
    session_id: &str,
    media_id: Option<i64>,
    (head, download): (bool, bool),
    (start, end, partial): (u64, u64, bool),
    etag: String,
    trace: Arc<StreamTrace>,
) -> Result<Response, NasError> {
    let cancelled = || NasError::new("cancelled", "Playback request cancelled.", 499);
    let ctx = Ctx {
        db: db.clone(),
        connection_id: session.connection_id.clone(),
        config: stored_config(&row.config)?.config,
        config_json: row.config.clone(),
        credential_ref: row.credential_ref,
    };
    let deadline = tokio::time::Instant::now() + FIRST_BYTE_TIMEOUT;
    let stalled = || NasError::new("cancelled", "Playback request cancelled.", 499);
    let (pooled, direct, file) = tokio::time::timeout_at(deadline, stream_open_stat(&ctx, &session.path))
        .await
        .unwrap_or_else(|_| {
            trace.update(|d| d.stalled = true);
            Err(stalled())
        })?;
    trace.update(|d| d.stat_at = Some(trace.elapsed()));
    if trace.aborted() {
        if let Some(p) = pooled {
            p.release(false);
        }
        return Err(cancelled());
    }
    if file.version() != session.version {
        if let Some(p) = pooled {
            p.release(true);
        }
        return Err(NasError::new("file_changed", "The NAS file changed. Open the new version.", 409));
    }
    let still_open = sessions().lock().ok().is_some_and(|list| list.iter().any(|(k, _)| k == session_id));
    if crate::runtime::active_db().as_deref() != Some(session.library.as_str()) || !still_open {
        if let Some(p) = pooled {
            p.release(true);
        }
        return Err(NasError::new("expired_session", "Playback session expired.", 410));
    }
    if let Some(m) = media_id {
        let (_, conn) = nas_db()?;
        let active = crate::repositories::media::find_by_id(&conn, m).map_err(db_fail)?;
        if media_alive(&active).is_none_or(|card| Some(media_path_of(card)) != session.media_path.as_deref()) {
            if let Some(p) = pooled {
                p.release(true);
            }
            return Err(NasError::new("not_found", "NAS file was removed or changed.", 404));
        }
    }
    let content_type = crate::controllers::copy_discovery::media_file_content_type(&session.path).unwrap_or("application/octet-stream");
    let mut builder = Response::builder()
        .status(if partial { 206 } else { 200 })
        .header(header::CONTENT_TYPE, content_type)
        .header("X-Content-Type-Options", "nosniff")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, &etag)
        .header(header::CACHE_CONTROL, "no-store");
    if download {
        let name = crate::services::scraper::encode_uri_component(posix_basename(&session.path));
        builder = builder.header(header::CONTENT_DISPOSITION, format!("attachment; filename*=UTF-8''{name}"));
    }
    builder = builder.header(header::CONTENT_LENGTH, end - start + 1);
    if partial {
        builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{}", session.size));
    }
    let failed = || NasError::connection_failed();
    trace.update(|d| d.status = if partial { 206 } else { 200 });
    if head {
        if let Some(p) = pooled {
            p.release(true);
        }
        return builder.body(axum::body::Body::empty()).map_err(|_| failed());
    }
    let path = session.path.clone();
    let body = tokio::time::timeout_at(deadline, async {
        if let Some(ref pooled) = pooled {
            pooled.get().read_kept(&path, start, end).await
        } else if let Some(direct) = direct {
            direct.read(&path, start, end).await
        } else {
            Err(NasError::connection_failed())
        }
    })
    .await
    .unwrap_or_else(|_| {
        trace.update(|d| d.stalled = true);
        Err(stalled())
    })?;
    if trace.aborted() {
        if let Some(p) = pooled {
            p.release(false);
        }
        return Err(cancelled());
    }
    trace.update(|d| d.body_started = true);
    let library = session.library.clone();
    // Release the pooled session when the response body ends (or the client aborts).
    // A seek makes the player drop the previous response mid-body; that is not a connection fault.
    let chunks = futures_util::stream::unfold(Some((body, trace, pooled)), move |state| {
        let library = library.clone();
        async move {
            use futures_util::StreamExt;
            let (mut body, trace, pooled) = state?;
            let fail = |trace: &StreamTrace, pooled: Option<PooledTransport>, message: String, stalled: bool, reusable: bool| {
                trace.update(|d| {
                    d.error = Some(message.clone());
                    d.stalled |= stalled;
                });
                if let Some(p) = pooled {
                    p.release(reusable);
                }
                Some((Err(std::io::Error::other(message)), None))
            };
            if crate::runtime::active_db().as_deref() != Some(library.as_str()) || trace.aborted() {
                // Client closed / library switched mid-body: hand the connection back when possible.
                return fail(&trace, pooled, "cancelled Playback request cancelled.".into(), false, true);
            }
            match tokio::time::timeout(OPERATION_TIMEOUT, body.next()).await {
                Ok(Some(Ok(chunk))) => {
                    trace.update(|d| {
                        d.first_byte_at.get_or_insert(trace.elapsed());
                        d.sent += chunk.len() as u64;
                    });
                    Some((Ok::<_, std::io::Error>(chunk), Some((body, trace, pooled))))
                }
                Ok(Some(Err(e))) => fail(&trace, pooled, format!("{} {}", e.code, e.message).trim().to_string(), false, false),
                Ok(None) => {
                    trace.update(|d| d.done = true);
                    if let Some(p) = pooled {
                        p.release(true);
                    }
                    None
                }
                Err(_) => fail(&trace, pooled, "cancelled Playback request cancelled.".into(), true, false),
            }
        }
    });
    builder.body(axum::body::Body::from_stream(chunks)).map_err(|_| failed())
}

// ---------------------------------------------------------------- handlers

/// GET /api/nas/image?path=
pub async fn image(RawQuery(raw): RawQuery, headers: HeaderMap) -> Response {
    let q = query_pairs(raw.as_deref());
    let Some(media_path) = query_string(&q, "path").filter(|p| js_len(p) <= 8192) else {
        return error_response(&invalid_request());
    };
    let result: Result<Response, NasError> = async {
        let parsed = parse_nas_media_path(&media_path)
            .filter(|(_, rel)| crate::controllers::copy_discovery::media_file_kind(rel) == Some("image"))
            .ok_or_else(|| NasError::new("unsupported_format", "Select a supported image file.", 415))?;
        let (db, conn) = nas_db()?;
        let row = crate::repositories::media::find_by_path_variants(&conn, &[media_path.to_lowercase()]).map_err(db_fail)?;
        if media_path.contains("?v=") && row.is_none() {
            return Err(NasError::new("not_found", "NAS image is unavailable.", 404));
        }
        let row_id = row.as_ref().and_then(|r| r.get("id")).and_then(Value::as_i64);
        if let Some(id) = row_id {
            if crate::controllers::source_catalog::offline_playback(&conn, &db, id, "").is_some() {
                drop(conn);
                return Ok(crate::controllers::source_catalog::send_offline_file(db, id, headers.clone()).await);
            }
        }
        drop(conn);
        let plan = match row_id {
            Some(id) => prepare(id).await?,
            None => prepare_preview(&parsed.0, &parsed.1).await?,
        };
        let url = plan.get("url").and_then(Value::as_str).unwrap_or("");
        let session_id = url.split_once("session=").map(|(_, s)| s.to_string()).unwrap_or_default();
        let response = stream(row_id, Some(&parsed.0), &session_id, false, &headers, false).await;
        drop_session(&session_id);
        response
    }
    .await;
    result.unwrap_or_else(|e| error_response(&e))
}

/// GET /api/nas/connections
pub async fn connections() -> Response {
    reply((|| {
        let (_, conn) = nas_db()?;
        let profiles = source_profiles::list(&conn, Some("nas")).map_err(db_fail)?;
        let list = profiles
            .iter()
            .map(|p| public_connection(&p.id, &p.config, &p.credential_ref))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Value::Array(list))
    })())
}

/// POST /api/nas/connections
pub async fn create_connection(body: Bytes) -> Response {
    match validate_connection(&body_json(&body)) {
        Err(issues) => crate::http::send_validation_error(issues),
        Ok(input) => reply(save_connection(input, None).await),
    }
}

/// PUT /api/nas/connections/:id
pub async fn update_connection(AxPath(id): AxPath<String>, body: Bytes) -> Response {
    let input = match validate_connection(&body_json(&body)) {
        Err(issues) => return crate::http::send_validation_error(issues),
        Ok(input) => input,
    };
    match connection_param(&id) {
        Err(e) => error_response(&e),
        Ok(id) => reply(save_connection(input, Some(id)).await),
    }
}

/// DELETE /api/nas/connections/:id
pub async fn delete_connection(AxPath(id): AxPath<String>) -> Response {
    reply((|| {
        let id = connection_param(&id)?;
        let (_, conn) = nas_db()?;
        if source_profiles::is_removed(&conn, &id) {
            return Ok(ok_body());
        }
        disconnect_connection(&conn, &id)?;
        source_profiles::remove(&conn, &id).map_err(db_fail)?;
        Ok(ok_body())
    })())
}

/// POST /api/nas/connections/:id/disconnect
pub async fn disconnect(AxPath(id): AxPath<String>) -> Response {
    reply((|| {
        let id = connection_param(&id)?;
        let (_, conn) = nas_db()?;
        disconnect_connection(&conn, &id)?;
        Ok(ok_body())
    })())
}

/// GET /api/nas/connections/:id/files?path=&pageToken=
pub async fn files(AxPath(id): AxPath<String>, RawQuery(raw): RawQuery) -> Response {
    let result = async {
        let (path, page) = parse_path_query(raw.as_deref(), true)?;
        let id = connection_param(&id)?;
        list_files(&id, &path, page.as_deref()).await
    }
    .await;
    reply(result)
}

/// GET /api/nas/connections/:id/playable?path=
pub async fn preview_playable(AxPath(id): AxPath<String>, RawQuery(raw): RawQuery) -> Response {
    let result = async {
        let (path, _) = parse_path_query(raw.as_deref(), false)?;
        let id = connection_param(&id)?;
        prepare_preview(&id, &path).await
    }
    .await;
    reply(result)
}

fn stream_query(raw: Option<&str>) -> (String, bool) {
    let q = query_pairs(raw);
    (query_string(&q, "session").unwrap_or_default(), query_string(&q, "download").as_deref() == Some("1"))
}

/// GET|HEAD /api/nas/connections/:id/stream?session=
pub async fn connection_stream(AxPath(id): AxPath<String>, RawQuery(raw): RawQuery, method: Method, headers: HeaderMap) -> Response {
    let id = match connection_param(&id) {
        Ok(id) => id,
        Err(e) => return error_response(&e),
    };
    let (session, download) = stream_query(raw.as_deref());
    stream(None, Some(&id), &session, method == Method::HEAD, &headers, download).await.unwrap_or_else(|e| error_response(&e))
}

/// POST /api/nas/import {connectionId, path}
pub async fn import(body: Bytes) -> Response {
    match validate_import(&body_json(&body)) {
        Err(issues) => crate::http::send_validation_error(issues),
        Ok((id, path)) => reply(import_one(&id, &path).await),
    }
}

/// POST /api/nas/import-batch {connectionId, paths}
pub async fn import_batch(body: Bytes) -> Response {
    match validate_batch(&body_json(&body)) {
        Err(issues) => crate::http::send_validation_error(issues),
        Ok((id, paths)) => reply(import_many(&id, paths).await),
    }
}

/// GET /api/nas/media/:id/playable
pub async fn media_playable(AxPath(id): AxPath<String>) -> Response {
    let result = async { prepare(media_param(&id)?).await }.await;
    reply(result)
}

/// GET|HEAD /api/nas/media/:id/stream?session=
pub async fn media_stream(AxPath(id): AxPath<String>, RawQuery(raw): RawQuery, method: Method, headers: HeaderMap) -> Response {
    let media_id = match media_param(&id) {
        Ok(m) => m,
        Err(e) => return error_response(&e),
    };
    let (session, download) = stream_query(raw.as_deref());
    stream(Some(media_id), None, &session, method == Method::HEAD, &headers, download).await.unwrap_or_else(|e| error_response(&e))
}

fn is_nas_media_path(path: &str) -> bool {
    parse_nas_media_path(path).is_some()
}

/// POST /api/nas/media/:id/frame
pub async fn frame(AxPath(id): AxPath<String>, body: Bytes) -> Response {
    let (image, target, mark_id) = match crate::controllers::web_video::validate_frame(&body_json(&body)) {
        Err(issues) => return crate::http::send_validation_error(issues),
        Ok(v) => v,
    };
    let media_id = match media_param(&id) {
        Ok(m) => m,
        Err(e) => return error_response(&e),
    };
    let Some(db) = crate::runtime::active_db() else { return error_response(&NasError::connection_failed()) };
    match crate::services::web_video::save_web_video_frame(&db, media_id as f64, &target, mark_id, &image, is_nas_media_path).await {
        Ok(()) => Json(ok_body()).into_response(),
        Err(_) => error_response(&NasError::connection_failed()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issues(v: Value) -> Issues {
        validate_connection(&v).err().unwrap_or_default()
    }

    #[test]
    fn connection_schema_messages() {
        let ok = json!({"name": "Box", "protocol": "webdav", "host": "nas.local", "port": 443, "username": "me", "root": "/media", "password": "pw"});
        let input = validate_connection(&ok).expect("valid");
        assert_eq!(Value::Object(input.stored()).to_string(), r#"{"name":"Box","protocol":"webdav","host":"nas.local","port":443,"username":"me","root":"/media"}"#);
        assert!(input.secret.has_password());

        assert_eq!(issues(json!([])), vec![("(root)".to_string(), "Expected object, received array".to_string())]);
        let missing = issues(json!({}));
        assert_eq!(missing.len(), 6);
        assert_eq!(missing[0], ("name".into(), "Required".into()));

        let bad = issues(json!({"name": "", "protocol": "smb", "host": "http://x", "port": 1.5, "username": "u", "root": "rel", "extra": 1}));
        assert_eq!(
            bad,
            vec![
                ("name".to_string(), "String must contain at least 1 character(s)".to_string()),
                ("protocol".into(), "Invalid enum value. Expected 'sftp' | 'ftp' | 'ftps' | 'webdav', received 'smb'".into()),
                ("host".into(), "Enter a host name or IP, without a URL".into()),
                ("port".into(), "Expected integer, received float".into()),
                ("root".into(), "Use an absolute remote folder".into()),
                ("(root)".into(), "Unrecognized key(s) in object: 'extra'".into()),
            ]
        );

        let refine = issues(json!({"name": "n", "protocol": "webdav", "host": "h", "port": 70000, "username": "a:b", "root": "/x/./y", "privateKey": "k"}));
        assert_eq!(
            refine,
            vec![
                ("port".to_string(), "Number must be less than or equal to 65535".to_string()),
                ("(root)".into(), "SSH keys require SFTP".into()),
                ("(root)".into(), "WebDAV usernames cannot contain a colon".into()),
                ("(root)".into(), "Use a WebDAV root without dot segments".into()),
            ]
        );
    }

    #[test]
    fn import_schemas() {
        assert_eq!(
            validate_import(&json!({"connectionId": "x", "path": ""})).unwrap_err(),
            vec![
                ("connectionId".to_string(), "Invalid uuid".to_string()),
                ("path".into(), "String must contain at least 1 character(s)".into())
            ]
        );
        let id = "6f1c2b8e-0000-4000-8000-000000000001";
        assert_eq!(
            validate_batch(&json!({"connectionId": id, "paths": []})).unwrap_err(),
            vec![("paths".to_string(), "Array must contain at least 1 element(s)".to_string())]
        );
        assert_eq!(
            validate_batch(&json!({"connectionId": id, "paths": ["a", 1]})).unwrap_err(),
            vec![("paths.1".to_string(), "Expected string, received number".to_string())]
        );
        assert_eq!(validate_batch(&json!({"connectionId": id, "paths": ["a.mp4"]})).unwrap().1, vec!["a.mp4".to_string()]);
    }

    #[test]
    fn query_parsing() {
        assert_eq!(parse_path_query(Some("path=a%2Fb&pageToken=5000"), true).unwrap(), ("a/b".to_string(), Some("5000".to_string())));
        assert!(parse_path_query(Some("path=a&path=b"), true).is_err());
        assert!(parse_path_query(Some("pageToken=05"), true).is_err());
        assert!(parse_path_query(Some("pageToken=1"), false).is_err());
        assert_eq!(parse_path_query(None, false).unwrap(), (String::new(), None));
        assert!(media_param("1.5").is_err());
        assert_eq!(media_param("7").unwrap(), 7);
    }

    #[test]
    fn import_paths() {
        assert_eq!(import_path("a//b/Clip.MP4").unwrap(), ("a/b/Clip.MP4".to_string(), "mp4".to_string(), "video"));
        assert_eq!(import_path("notes.txt").unwrap_err().status, 415);
        assert_eq!(import_path("../x.mp4").unwrap_err().code, "invalid_path");
    }
}

#[cfg(test)]
mod playable_range_handoff_tests {
    use super::*;
    use futures_util::StreamExt;

    #[tokio::test]
    async fn playable_stat_leaves_idle_session_for_range_on_same_pool_entry() {
        let pool = nas_pool::NasConnectionPool::new(60_000, 4);
        let data = b"0123456789abcdefgh";
        let (transport, _, closes) = Transport::fake_bytes(data);
        // playable prepare: stat then release to idle (pooled_stat).
        let mut warmed = NasSession::Pooled(pool.adopt("nas-copy", "fp", transport));
        let file = nt::adapter_stat(warmed.get_mut(), "clip.mp4").await.unwrap();
        assert_eq!(file.size, data.len() as u64);
        warmed.release(true);
        assert_eq!(pool.idle_count("nas-copy"), 1);
        assert_eq!(closes.load(Ordering::SeqCst), 0);

        // Range: take the same idle session, re-stat + read_kept, release after body.
        let taken = pool.take("nas-copy", "fp").expect("idle after playable");
        let version = file.version();
        let (mut stream, held) = verified_kept_range(
            NasSession::Pooled(taken),
            "clip.mp4",
            2,
            5,
            &version,
            data.len() as i64,
        )
        .await
        .unwrap();
        let chunk = stream.next().await.unwrap().unwrap();
        assert_eq!(chunk.as_ref(), b"2345");
        held.release(true);
        assert_eq!(pool.idle_count("nas-copy"), 1);
        assert_eq!(closes.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn verified_kept_range_rejects_a_changed_version_and_returns_the_session() {
        let pool = nas_pool::NasConnectionPool::new(60_000, 4);
        let (transport, _, closes) = Transport::fake_bytes(b"0123456789");
        let session = NasSession::Pooled(pool.adopt("nas-copy", "fp", transport));
        let err = match verified_kept_range(session, "clip.mp4", 0, 3, "stale-version", 10).await {
            Err(e) => e,
            Ok(_) => panic!("expected source_version_changed"),
        };
        assert_eq!(err.code, "source_version_changed");
        // Version mismatch still reclaims the connection for the next request.
        assert_eq!(pool.idle_count("nas-copy"), 1);
        assert_eq!(closes.load(Ordering::SeqCst), 0);
    }
}

#[cfg(test)]
mod stream_trace_tests {
    use super::*;

    #[test]
    fn invalidation_aborts_tracked_streams_and_summary_reports_outcome() {
        let trace = StreamTrace::start(false, "abcdef0123456789", "/videos/clip.mp4", Some("bytes=0-"), 1000);
        let other = StreamTrace::start(true, "zzzzzzzz-other", "/a.mp4", None, 5);
        invalidate_connection("abcdef0123456789");
        assert!(trace.aborted());
        assert!(!other.aborted());
        trace.update(|d| {
            d.status = 206;
            d.body_started = true;
            d.sent = 10;
        });
        let line = trace.summary();
        assert!(line.starts_with("[nas-stream] GET abcdef01 clip.mp4 range=bytes=0- -> 206 size=1000 sent=10 stat=-ms"), "{line}");
        assert!(line.contains("clientClosed=true stalled=false"), "{line}");
        assert!(!line.contains("error="));
        drop(trace);
        assert!(active_streams().lock().unwrap().iter().all(|(_, c, _)| c != "abcdef0123456789"));
    }
}
