//! Port of `api/services/libraryMaintenance.ts` + the lease/409 half of
//! `app/server/libraryMaintenance.ts#libraryMaintenanceMiddleware`.
//!
//! A restore, an import (library merge) or a compaction holds the library
//! exclusively: new `/api/*` requests answer **409** `library_restoring` with
//! `Retry-After: 1`, and running requests (leases) get up to 30 s to finish
//! before the exclusive action starts. Requests hold their lease until the
//! response body is fully sent or dropped (Node: `finish` / `close`).
//!
//! Not ported: `generation` / `library_changed` (Rust opens a connection per
//! request, so there are no late callbacks on a replaced handle) and the
//! restore listeners (no in-process watchers to stop).

use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::{Body, Bytes, HttpBody};
use axum::extract::Request;
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use tokio::sync::Notify;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExclusiveKind {
    Restore,
    Import,
    Compact,
}

struct State {
    exclusive: Option<ExclusiveKind>,
    active: usize,
}

static STATE: Mutex<State> = Mutex::new(State { exclusive: None, active: 0 });
static IDLE: Notify = Notify::const_new();

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A 409 maintenance error (`HttpError(409, message, {code})`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintenanceError {
    pub code: &'static str,
    pub message: &'static str,
}

impl MaintenanceError {
    /// `sendAsClientError` shape: `{message, code}` with status 409.
    pub fn into_response(self) -> Response {
        (StatusCode::CONFLICT, Json(json!({ "message": self.message, "code": self.code })))
            .into_response()
    }
}

pub const RESTORING_MESSAGE: &str =
    "Library restoration is in progress. Try again after it finishes.";

fn blocked_error(kind: ExclusiveKind) -> MaintenanceError {
    match kind {
        ExclusiveKind::Import => MaintenanceError {
            code: "library_importing",
            message: "A library import is in progress. Try again after it finishes.",
        },
        ExclusiveKind::Compact => MaintenanceError {
            code: "library_compacting",
            message: "The library database is being compacted. Try again after it finishes.",
        },
        ExclusiveKind::Restore => MaintenanceError { code: "library_restoring", message: RESTORING_MESSAGE },
    }
}

fn busy_error(kind: ExclusiveKind) -> MaintenanceError {
    MaintenanceError {
        code: "library_busy",
        message: match kind {
            ExclusiveKind::Restore => {
                "Library operations are still running. Wait for them to finish and retry restoration."
            }
            ExclusiveKind::Import => {
                "Library operations are still running. Wait for them to finish and retry the import."
            }
            ExclusiveKind::Compact => {
                "Library operations are still running. Wait for them to finish and retry compacting."
            }
        },
    }
}

/// `isLibraryRestoring()`: true while a restore, an import or a compaction
/// holds the library (periodic workers stand by).
pub fn is_library_restoring() -> bool {
    lock().exclusive.is_some()
}

/// One running library operation; released on drop.
pub struct Lease {
    active: bool,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let mut s = lock();
        s.active = s.active.saturating_sub(1);
        if s.active == 0 {
            IDLE.notify_waiters();
        }
    }
}

/// `beginLibraryOperation()`.
pub fn begin_library_operation() -> Result<Lease, MaintenanceError> {
    let mut s = lock();
    if let Some(kind) = s.exclusive {
        return Err(blocked_error(kind));
    }
    s.active += 1;
    Ok(Lease { active: true })
}

/// Clears `exclusive` however the action ends (Node's `finally`).
struct ExclusiveGuard;

impl Drop for ExclusiveGuard {
    fn drop(&mut self) {
        lock().exclusive = None;
    }
}

/// `withExclusiveLibraryOperation(kind, action, timeoutMs)`: block new work,
/// give running leases `timeout` to drain (409 `library_busy` otherwise,
/// nothing touched), then run `action` while still holding the library.
pub async fn with_exclusive_library_operation<T>(
    kind: ExclusiveKind,
    timeout: Duration,
    action: impl FnOnce() -> T,
) -> Result<T, MaintenanceError> {
    {
        let mut s = lock();
        if let Some(current) = s.exclusive {
            return Err(blocked_error(current));
        }
        s.exclusive = Some(kind);
    }
    let _guard = ExclusiveGuard;
    let drained = tokio::time::timeout(timeout, async {
        loop {
            let notified = IDLE.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if lock().active == 0 {
                return;
            }
            notified.await;
        }
    })
    .await;
    if drained.is_err() {
        return Err(busy_error(kind));
    }
    // Restore/merge/compaction replace or rewrite the library file: close pooled
    // idle connections first (an open handle blocks the replacement on Windows
    // and would read a deleted file elsewhere), and again afterwards in case a
    // background worker pooled one while the action ran.
    crate::db::close_idle_connections();
    let result = action();
    crate::db::close_idle_connections();
    Ok(result)
}

pub const EXCLUSIVE_TIMEOUT: Duration = Duration::from_secs(30);

const EXCLUSIVE_REQUESTS: &[&str] =
    &["/api/tasksbackups/restorebackup", "/api/task/streammergelibrary", "/api/task/compactdatabase"];

/// Response body that keeps the request's lease until it is fully sent or dropped.
struct LeasedBody {
    inner: Body,
    _lease: Lease,
}

impl HttpBody for LeasedBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Bytes>, Self::Error>>> {
        Pin::new(&mut self.inner).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> http_body::SizeHint {
        self.inner.size_hint()
    }
}

/// `libraryMaintenanceMiddleware` (409 + lease half; the 503 block half is
/// `library_compat::block_gate`, layered outside this one).
pub async fn maintenance_gate(req: Request, next: Next) -> Response {
    let path = req.uri().path().trim_end_matches('/').to_lowercase();
    if !path.starts_with("/api/") || ["/api/ping", "/api/config", "/api/health"].contains(&path.as_str()) {
        return next.run(req).await;
    }
    if is_library_restoring() {
        let mut res = (
            StatusCode::CONFLICT,
            Json(json!({ "code": "library_restoring", "message": RESTORING_MESSAGE })),
        )
            .into_response();
        res.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        return res;
    }
    if req.method() == Method::POST && EXCLUSIVE_REQUESTS.contains(&path.as_str()) {
        return next.run(req).await;
    }
    let lease = match begin_library_operation() {
        Ok(l) => l,
        // Lost a race with an exclusive action starting: same answer as above.
        Err(e) => return e.into_response(),
    };
    let res = next.run(req).await;
    let (parts, body) = res.into_parts();
    Response::from_parts(parts, Body::new(LeasedBody { inner: body, _lease: lease }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;
    use axum::Router;
    use tower::ServiceExt;

    fn app() -> Router {
        Router::new()
            .route("/api/Media/items", get(|| async { "ok" }))
            .route("/api/ping", get(|| async { "pong" }))
            .layer(axum::middleware::from_fn(maintenance_gate))
    }

    async fn call(uri: &str) -> Response {
        app().oneshot(axum::http::Request::get(uri).body(Body::empty()).unwrap()).await.unwrap()
    }

    // One test: the state is process-global.
    #[tokio::test]
    async fn exclusive_operation_blocks_and_drains() {
        // A running lease makes the exclusive action wait, then time out untouched.
        let lease = begin_library_operation().unwrap();
        let mut ran = false;
        let err = with_exclusive_library_operation(ExclusiveKind::Import, Duration::from_millis(50), || ran = true)
            .await
            .unwrap_err();
        assert_eq!(err.code, "library_busy");
        assert!(!ran);
        assert!(!is_library_restoring());

        // Releasing the lease lets a waiting restore start.
        let waiter = tokio::spawn(with_exclusive_library_operation(
            ExclusiveKind::Restore,
            Duration::from_secs(5),
            || 7,
        ));
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(is_library_restoring());
        assert_eq!(begin_library_operation().err().map(|e| e.code), Some("library_restoring"));
        drop(lease);
        assert_eq!(waiter.await.unwrap(), Ok(7));
        assert!(!is_library_restoring());

        // While held: /api/* -> 409 + Retry-After: 1, ping passes, nested exclusive refused.
        // Hold the library as a running restore action would.
        lock().exclusive = Some(ExclusiveKind::Restore);
        let res = call("/api/media/items/").await;
        assert_eq!(res.status(), StatusCode::CONFLICT);
        assert_eq!(res.headers().get(header::RETRY_AFTER).unwrap(), "1");
        let body = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
        assert_eq!(
            std::str::from_utf8(&body).unwrap(),
            r#"{"code":"library_restoring","message":"Library restoration is in progress. Try again after it finishes."}"#
        );
        assert_eq!(call("/api/ping").await.status(), StatusCode::OK);
        assert_eq!(
            with_exclusive_library_operation(ExclusiveKind::Import, Duration::from_secs(1), || ())
                .await
                .unwrap_err()
                .code,
            "library_restoring"
        );
        lock().exclusive = None;

        // Normal request: lease held until the body is consumed.
        let res = call("/api/Media/items").await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(lock().active, 1);
        drop(res);
        assert_eq!(lock().active, 0);
    }
}
