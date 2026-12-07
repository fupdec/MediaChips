//! Keeps idle SFTP and WebDAV connections per NAS connection id
//! (`api/services/nas/connectionPool.ts`).
//!
//! An SSH handshake costs 0.25 s to seconds and NAS boxes cap concurrent SSH
//! sessions; a WebDAV connect checks the root folder with a request of its own
//! (a few hundred ms over the internet). Playback, browsing and background
//! processing share one pool. `fingerprint` (config + credential ref) keeps a
//! connection from being reused after the settings changed; `invalidate` drops
//! idle connections and refuses the ones still in use when they come back.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::services::nas_transport::Transport;

const DEFAULT_IDLE_MS: u64 = 60_000;
const DEFAULT_MAX_IDLE: usize = 4;

/// Protocols whose connections are pooled. FTP is not: its control connection
/// allows one transfer at a time and servers drop idle sessions quickly.
pub(crate) fn is_pooled_nas_protocol(protocol: &str) -> bool {
    protocol == "sftp" || protocol == "webdav"
}

/// `nasPoolFingerprint(config, credentialRef)`.
pub(crate) fn nas_pool_fingerprint(config: &str, credential_ref: &str) -> String {
    format!("{credential_ref}\u{0000}{config}")
}

#[derive(Clone)]
struct Owned {
    id: String,
    fingerprint: String,
    generation: u64,
    /// Set when the transport must not return to idle (close / invalidate).
    closed: Arc<AtomicBool>,
}

struct IdleEntry {
    token: u64,
    transport: Transport,
    fingerprint: String,
    /// Cancels the idle-timeout task when the entry is taken or closed early.
    expire: tokio::task::AbortHandle,
}

struct Inner {
    idle: HashMap<String, Vec<IdleEntry>>,
    owned: HashMap<u64, Owned>,
    generations: HashMap<String, u64>,
    next_token: u64,
}

/// `createNasConnectionPool({ idleMs, maxIdle })`.
pub(crate) struct NasConnectionPool {
    idle_ms: u64,
    max_idle: usize,
    inner: Mutex<Inner>,
}

impl NasConnectionPool {
    pub(crate) fn new(idle_ms: u64, max_idle: usize) -> Arc<Self> {
        Arc::new(Self {
            idle_ms,
            max_idle,
            inner: Mutex::new(Inner {
                idle: HashMap::new(),
                owned: HashMap::new(),
                generations: HashMap::new(),
                next_token: 1,
            }),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn generation(inner: &Inner, id: &str) -> u64 {
        inner.generations.get(id).copied().unwrap_or(0)
    }

    /// Register a freshly connected transport. The caller already opened it;
    /// the pool only tracks ownership for later `release` / `close`.
    pub(crate) fn adopt(self: &Arc<Self>, id: &str, fingerprint: &str, transport: Transport) -> PooledTransport {
        let mut inner = self.lock();
        let token = inner.next_token;
        inner.next_token = inner.next_token.wrapping_add(1).max(1);
        let born = Self::generation(&inner, id);
        let closed = Arc::new(AtomicBool::new(false));
        inner.owned.insert(
            token,
            Owned { id: id.to_string(), fingerprint: fingerprint.to_string(), generation: born, closed: closed.clone() },
        );
        drop(inner);
        PooledTransport { pool: Arc::clone(self), token, transport: Some(transport), closed }
    }

    /// Latest idle connection that is still open and was made for the same settings.
    pub(crate) fn take(self: &Arc<Self>, id: &str, fingerprint: &str) -> Option<PooledTransport> {
        let mut inner = self.lock();
        loop {
            let entry = {
                let Some(list) = inner.idle.get_mut(id) else { return None };
                match list.pop() {
                    Some(entry) => entry,
                    None => {
                        inner.idle.remove(id);
                        return None;
                    }
                }
            };
            entry.expire.abort();
            if entry.transport.is_open() && entry.fingerprint == fingerprint {
                if inner.idle.get(id).is_none_or(|l| l.is_empty()) {
                    inner.idle.remove(id);
                }
                let closed = inner.owned.get(&entry.token).expect("idle entry is owned").closed.clone();
                return Some(PooledTransport {
                    pool: Arc::clone(self),
                    token: entry.token,
                    transport: Some(entry.transport),
                    closed,
                });
            }
            inner.owned.remove(&entry.token);
            entry.transport.close();
        }
    }

    /// Hand a connection back: reusable ones go idle, the rest are closed.
    pub(crate) fn release(self: &Arc<Self>, mut pooled: PooledTransport, reusable: bool) {
        let Some(transport) = pooled.transport.take() else { return };
        let token = pooled.token;
        let mut inner = self.lock();
        let Some(info) = inner.owned.get(&token).cloned() else {
            drop(inner);
            transport.close();
            return;
        };
        let generation = Self::generation(&inner, &info.id);
        let list_len = inner.idle.get(&info.id).map(|l| l.len()).unwrap_or(0);
        let reject = !reusable
            || info.generation != generation
            || !transport.is_open()
            || info.closed.load(Ordering::SeqCst)
            || list_len >= self.max_idle;
        if reject {
            inner.owned.remove(&token);
            drop(inner);
            transport.close();
            return;
        }
        let pool = Arc::clone(self);
        let idle_id = info.id.clone();
        let expire_token = token;
        let expire = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(pool.idle_ms)).await;
            pool.expire_idle(&idle_id, expire_token);
        })
        .abort_handle();
        let entry = IdleEntry { token, transport, fingerprint: info.fingerprint.clone(), expire };
        inner.idle.entry(info.id.clone()).or_default().push(entry);
    }

    fn expire_idle(&self, id: &str, token: u64) {
        let mut inner = self.lock();
        let Some(list) = inner.idle.get_mut(id) else { return };
        let Some(index) = list.iter().position(|e| e.token == token) else { return };
        let entry = list.remove(index);
        if list.is_empty() {
            inner.idle.remove(id);
        }
        inner.owned.remove(&token);
        drop(inner);
        entry.transport.close();
    }

    #[allow(dead_code)] // Node `pool.owns` — kept for stream release parity helpers.
    pub(crate) fn owns(&self, pooled: &PooledTransport) -> bool {
        self.lock().owned.contains_key(&pooled.token)
    }

    #[allow(dead_code)] // Node `pool.close` on a tracked transport.
    pub(crate) fn close_pooled(&self, mut pooled: PooledTransport) {
        if let Some(info) = self.lock().owned.get(&pooled.token) {
            info.closed.store(true, Ordering::SeqCst);
        }
        if let Some(transport) = pooled.transport.take() {
            let mut inner = self.lock();
            inner.owned.remove(&pooled.token);
            drop(inner);
            transport.close();
        }
    }

    pub(crate) fn invalidate(&self, id: &str) {
        let mut inner = self.lock();
        let next = Self::generation(&inner, id) + 1;
        inner.generations.insert(id.to_string(), next);
        let idle = inner.idle.remove(id).unwrap_or_default();
        for entry in &idle {
            if let Some(owned) = inner.owned.get(&entry.token) {
                owned.closed.store(true, Ordering::SeqCst);
            }
            inner.owned.remove(&entry.token);
        }
        for (_, owned) in inner.owned.iter() {
            if owned.id == id {
                owned.closed.store(true, Ordering::SeqCst);
            }
        }
        drop(inner);
        for entry in idle {
            entry.expire.abort();
            entry.transport.close();
        }
    }

    pub(crate) fn idle_count(&self, id: &str) -> usize {
        self.lock().idle.get(id).map(|l| l.len()).unwrap_or(0)
    }
}

/// A transport the pool knows about. `release` hands it back; Drop closes it.
pub(crate) struct PooledTransport {
    pool: Arc<NasConnectionPool>,
    token: u64,
    transport: Option<Transport>,
    closed: Arc<AtomicBool>,
}

impl PooledTransport {
    pub(crate) fn get_mut(&mut self) -> &mut Transport {
        self.transport.as_mut().expect("pooled transport still held")
    }

    pub(crate) fn get(&self) -> &Transport {
        self.transport.as_ref().expect("pooled transport still held")
    }

    /// Release back to the idle pool (or close when not reusable).
    pub(crate) fn release(self, reusable: bool) {
        self.pool.clone().release(self, reusable);
    }
}

impl Drop for PooledTransport {
    fn drop(&mut self) {
        if self.transport.is_some() {
            // Caller forgot to release: close like an untracked transport.
            let transport = self.transport.take().expect("checked");
            self.closed.store(true, Ordering::SeqCst);
            let mut inner = self.pool.lock();
            inner.owned.remove(&self.token);
            drop(inner);
            transport.close();
        }
    }
}

/// One pool per API process.
pub(crate) fn shared_nas_pool() -> &'static Arc<NasConnectionPool> {
    static POOL: OnceLock<Arc<NasConnectionPool>> = OnceLock::new();
    POOL.get_or_init(|| NasConnectionPool::new(DEFAULT_IDLE_MS, DEFAULT_MAX_IDLE))
}

/// Open (or take) a pooled SFTP/WebDAV transport.
/// The bool is `true` when an idle connection was reused (Node retries once on failure).
/// When `remember` is set, unreachable cool-down wraps the handshake
/// (Node's `connectRemembered` / `openSource`).
pub(crate) async fn open_pooled(
    id: &str,
    fingerprint: &str,
    remember: bool,
    connect: impl std::future::Future<Output = Result<Transport, crate::services::nas_transport::NasError>>,
) -> Result<(PooledTransport, bool), crate::services::nas_transport::NasError> {
    use crate::services::nas_unreachable::shared_unreachable;

    let pool = shared_nas_pool();
    if let Some(idle) = pool.take(id, fingerprint) {
        return Ok((idle, true));
    }

    if remember {
        shared_unreachable().assert_reachable(id, fingerprint)?;
    }
    match connect.await {
        Ok(transport) => {
            if remember {
                shared_unreachable().note_success(id);
            }
            Ok((pool.adopt(id, fingerprint, transport), false))
        }
        Err(err) => {
            if remember {
                shared_unreachable().note_failure(id, fingerprint, &err, false);
            }
            Err(err)
        }
    }
}

/// Drop idle sockets and clear cool-down after edit / disconnect.
pub(crate) fn invalidate_connection(id: &str) {
    shared_nas_pool().invalidate(id);
    crate::services::nas_unreachable::shared_unreachable().forget(id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::nas_transport::{NasFile, Transport};
    use std::sync::atomic::AtomicUsize;

    /// Minimal stand-in: WebDAV-shaped via a closed flag on a real empty-ish path
    /// is heavy; use a dedicated fake through Transport's test hook below.
    fn fake() -> (Transport, Arc<AtomicBool>, Arc<AtomicUsize>) {
        Transport::fake()
    }

    #[tokio::test]
    async fn reuses_idle_connection_for_same_settings_only() {
        let pool = NasConnectionPool::new(60_000, 4);
        let (first, _, closes) = fake();
        let opened = pool.adopt("nas", "a", first);
        opened.release(true);
        assert!(pool.take("nas", "other-settings").is_none());
        assert_eq!(closes.load(Ordering::SeqCst), 1);
        let (second, _, _) = fake();
        pool.adopt("nas", "a", second).release(true);
        let taken = pool.take("nas", "a").expect("idle");
        assert_eq!(pool.idle_count("nas"), 0);
        taken.release(false);
    }

    #[tokio::test]
    async fn skips_idle_connections_already_closed() {
        let pool = NasConnectionPool::new(60_000, 4);
        let (transport, open, _) = fake();
        pool.adopt("nas", "a", transport).release(true);
        open.store(false, Ordering::SeqCst);
        assert!(pool.take("nas", "a").is_none());
    }

    #[tokio::test]
    async fn closes_non_reusable_over_limit_or_stale() {
        let pool = NasConnectionPool::new(60_000, 1);
        let (broken, _, broken_closes) = fake();
        pool.adopt("nas", "a", broken).release(false);
        assert_eq!(broken_closes.load(Ordering::SeqCst), 1);

        let (kept, _, _) = fake();
        pool.adopt("nas", "a", kept).release(true);
        let (extra, _, extra_closes) = fake();
        pool.adopt("nas", "a", extra).release(true);
        assert_eq!(extra_closes.load(Ordering::SeqCst), 1);

        let (stale, _, stale_closes) = fake();
        let in_use = pool.adopt("nas", "a", stale);
        pool.invalidate("nas");
        // Idle `kept` was closed by invalidate.
        assert_eq!(pool.idle_count("nas"), 0);
        in_use.release(true);
        assert_eq!(stale_closes.load(Ordering::SeqCst), 1);
        assert_eq!(pool.idle_count("nas"), 0);
    }

    #[tokio::test]
    async fn closes_idle_after_timeout() {
        let pool = NasConnectionPool::new(40, 4);
        let (transport, _, closes) = fake();
        pool.adopt("nas", "a", transport).release(true);
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert_eq!(closes.load(Ordering::SeqCst), 1);
        assert_eq!(pool.idle_count("nas"), 0);
    }

    #[test]
    fn pooled_protocol_and_fingerprint() {
        assert!(is_pooled_nas_protocol("sftp"));
        assert!(is_pooled_nas_protocol("webdav"));
        assert!(!is_pooled_nas_protocol("ftp"));
        assert_eq!(nas_pool_fingerprint("{\"a\":1}", "cred"), "cred\u{0000}{\"a\":1}");
    }

    #[allow(dead_code)]
    fn _nas_file() -> NasFile {
        NasFile::default()
    }
}
