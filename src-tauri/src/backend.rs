//! Backend supervisor for the Tauri shell — the Rust counterpart of
//! `electron/serverProcess.ts` + `createWaitForBackend`: spawns the ported
//! `mc-backend` executable in host mode (`MEDIA_CHIPS_DATA_DIR`), respawns it
//! with exponential backoff when it dies, and polls `/api/ping` on the port the
//! backend publishes in `config.json` before the window loads the SPA.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// `FIXED_PORT` (`app/server/ports.ts`).
pub const FIXED_PORT: u16 = 12321;

const RESPAWN_INITIAL_BACKOFF_MS: u64 = 500;
const RESPAWN_MAX_BACKOFF_MS: u64 = 10_000;
const RESPAWN_MAX_CONSECUTIVE: u32 = 20;
/// After the child stays alive this long, the consecutive crash counter resets.
const RESPAWN_STABLE_MS: u64 = 30_000;

/// `resolveElectronDataDir`: `MEDIA_CHIPS_DATA_DIR` override (dev/tests), the
/// portable executable dir, else `<appData>/MediaChipsRust`. The Rust build
/// keeps its own config and libraries, apart from the Electron app's
/// `<appData>/MediaChips`, so both versions can be installed side by side.
/// Folder name under `<appData>` for the Rust build.
pub const DATA_DIR_NAME: &str = "MediaChipsRust";

pub fn resolve_data_dir(config_dir: Option<PathBuf>) -> PathBuf {
    for key in ["MEDIA_CHIPS_DATA_DIR", "PORTABLE_EXECUTABLE_DIR"] {
        if let Ok(v) = std::env::var(key) {
            if !v.trim().is_empty() {
                return PathBuf::from(v.trim());
            }
        }
    }
    config_dir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
        .join(DATA_DIR_NAME)
}

/// `MC_BACKEND_EXE`, else `mc-backend[.exe]` next to the shell executable (the
/// shared workspace `target/<profile>/` in dev; the bundled sidecar when packaged).
pub fn resolve_backend_exe() -> PathBuf {
    if let Ok(v) = std::env::var("MC_BACKEND_EXE") {
        if !v.trim().is_empty() {
            return PathBuf::from(v.trim());
        }
    }
    let name = if cfg!(windows) { "mc-backend.exe" } else { "mc-backend" };
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

/// `syncPortFromConfigFile()`: the port the backend wrote into `config.json`.
pub fn read_config_port(data_dir: &Path) -> u16 {
    std::fs::read_to_string(data_dir.join("config.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("port").and_then(|p| p.as_u64()))
        .filter(|p| (1..=65535).contains(p))
        .map(|p| p as u16)
        .unwrap_or(FIXED_PORT)
}

/// `nextRespawnBackoffMs`.
fn next_backoff(previous: u64) -> u64 {
    if previous == 0 {
        RESPAWN_INITIAL_BACKOFF_MS
    } else {
        (previous * 2).min(RESPAWN_MAX_BACKOFF_MS)
    }
}

pub struct Backend {
    exe: PathBuf,
    data_dir: PathBuf,
    resources_dir: Option<PathBuf>,
    child: Mutex<Option<Child>>,
    stopping: AtomicBool,
    /// While true the supervisor waits instead of respawning (alternate-port UI).
    hold_respawn: AtomicBool,
    /// Port chosen in the alternate-port prompt. A fresh `config.json` holding
    /// only `port` fails `normalizeServerConfig` (no databases) and would be
    /// replaced by the default config, so the choice also rides on the env.
    port_override: Mutex<Option<u16>>,
}

impl Backend {
    pub fn new(exe: PathBuf, data_dir: PathBuf, resources_dir: Option<PathBuf>) -> Arc<Self> {
        Arc::new(Self {
            exe,
            data_dir,
            resources_dir,
            child: Mutex::new(None),
            stopping: AtomicBool::new(false),
            hold_respawn: AtomicBool::new(false),
            port_override: Mutex::new(None),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn port(&self) -> u16 {
        self.port_override.lock().unwrap().unwrap_or_else(|| read_config_port(&self.data_dir))
    }

    pub fn set_port_override(&self, port: u16) {
        *self.port_override.lock().unwrap() = Some(port);
    }

    /// `buildServerProcessEnv` + `startServerProcess`.
    fn spawn_child(&self) -> std::io::Result<Child> {
        let mut cmd = Command::new(&self.exe);
        cmd.env("MEDIA_CHIPS_DATA_DIR", &self.data_dir)
            // Desktop child, not Docker (the Electron child's
            // `ELECTRON_RUN_AS_NODE=1`): browse roots fall back to the system
            // places instead of `/media` mounts.
            .env("MEDIA_CHIPS_DESKTOP", "1")
            // Host mode only: a stray MC_DB_PATH / MC_BACKEND_PORT would switch the
            // backend to the side-by-side migration mode / a fixed port.
            .env_remove("MC_DB_PATH")
            .env_remove("MC_BACKEND_PORT")
            .env_remove("MEDIA_CHIPS_PORT_OVERRIDE");
        if let Some(p) = *self.port_override.lock().unwrap() {
            cmd.env("MEDIA_CHIPS_PORT_OVERRIDE", p.to_string());
        }
        if let Some(res) = &self.resources_dir {
            cmd.env("MEDIA_CHIPS_RESOURCES_PATH", res);
        }
        if let Some(dir) = self.exe.parent() {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // windowsHide: true
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let child = cmd.spawn()?;
        #[cfg(windows)]
        kill_on_close_job::assign(&child);
        Ok(child)
    }

    /// Start the supervisor thread (spawn + respawn with backoff).
    pub fn start(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::Builder::new()
            .name("mc-backend-supervisor".into())
            .spawn(move || me.supervise())
            .expect("spawn backend supervisor");
    }

    fn supervise(&self) {
        let mut backoff = 0u64;
        let mut consecutive = 0u32;
        while !self.stopping.load(Ordering::SeqCst) {
            let started = Instant::now();
            match self.spawn_child() {
                Ok(child) => {
                    log::info!("[backend] started {} (pid {})", self.exe.display(), child.id());
                    *self.child.lock().unwrap() = Some(child);
                }
                Err(e) => {
                    log::error!("[backend] could not start {}: {e}", self.exe.display());
                }
            }
            // Wait for the child to exit (polling so `stop` can kill it).
            loop {
                let mut guard = self.child.lock().unwrap();
                let Some(child) = guard.as_mut() else { break };
                match child.try_wait() {
                    Ok(Some(status)) => {
                        log::warn!("[backend] exited ({status})");
                        *guard = None;
                        break;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        *guard = None;
                        break;
                    }
                }
                drop(guard);
                std::thread::sleep(Duration::from_millis(200));
            }
            if self.stopping.load(Ordering::SeqCst) {
                break;
            }
            // Alternate-port prompt: wait here so we do not crash-loop on the
            // still-busy port while the user picks another one.
            while self.hold_respawn.load(Ordering::SeqCst)
                && !self.stopping.load(Ordering::SeqCst)
            {
                std::thread::sleep(Duration::from_millis(200));
            }
            if self.stopping.load(Ordering::SeqCst) {
                break;
            }
            if started.elapsed() >= Duration::from_millis(RESPAWN_STABLE_MS) {
                consecutive = 0;
                backoff = 0;
            }
            consecutive += 1;
            if consecutive > RESPAWN_MAX_CONSECUTIVE {
                log::error!("[backend] gave up after {RESPAWN_MAX_CONSECUTIVE} consecutive crashes");
                break;
            }
            backoff = next_backoff(backoff);
            log::warn!("[backend] respawning in {backoff}ms");
            std::thread::sleep(Duration::from_millis(backoff));
        }
    }

    /// `stopServerProcess`: no respawn, kill the child.
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// True while the supervised child process is still running.
    pub fn child_alive(&self) -> bool {
        let mut guard = self.child.lock().unwrap();
        let Some(child) = guard.as_mut() else {
            return false;
        };
        match child.try_wait() {
            Ok(None) => true,
            Ok(Some(_)) => {
                *guard = None;
                false
            }
            Err(_) => {
                *guard = None;
                false
            }
        }
    }

    /// Pause supervisor respawns while the alternate-port UI is open.
    pub fn set_hold_respawn(&self, hold: bool) {
        self.hold_respawn.store(hold, Ordering::SeqCst);
    }

    /// Kill the current child so the supervisor respawns it (e.g. after an
    /// alternate-port choice mid-start). Does not stop the supervisor.
    pub fn kill_child_for_respawn(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// `waitForBackend(port, timeoutMs)` plus the Electron listen-race case:
    /// when the child dies while the configured port is still busy, return
    /// `PortBusy` so the shell can re-open the alternate-port prompt.
    pub fn wait_ready(&self, timeout: Duration) -> WaitOutcome {
        let deadline = Instant::now() + timeout;
        let started = Instant::now();
        let mut saw_alive = false;
        // Instant AddrInUse exits can finish before the first alive sample.
        const PORT_BUSY_GRACE: Duration = Duration::from_secs(2);
        loop {
            let port = self.port();
            if ping(port) {
                return WaitOutcome::Ready(port);
            }
            if self.child_alive() {
                saw_alive = true;
            } else if is_port_in_use(port) && (saw_alive || started.elapsed() >= PORT_BUSY_GRACE) {
                return WaitOutcome::PortBusy(port);
            }
            if Instant::now() >= deadline || self.stopping.load(Ordering::SeqCst) {
                return WaitOutcome::Timeout(port);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

/// Result of waiting for `/api/ping` (or an early port-busy crash).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitOutcome {
    Ready(u16),
    PortBusy(u16),
    Timeout(u16),
}

/// A Windows Job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: the shell
/// holds the only handle for its whole life, so when the shell process ends —
/// even by `taskkill /F` or a crash, where `RunEvent::Exit` never runs — the
/// OS closes the handle and kills the backend with it (no orphaned
/// mc-backend holding the port on the next launch).
#[cfg(windows)]
mod kill_on_close_job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    struct Job(isize);

    fn job() -> Option<isize> {
        static JOB: OnceLock<Option<Job>> = OnceLock::new();
        JOB.get_or_init(|| unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                log::warn!("[backend] CreateJobObjectW failed");
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                log::warn!("[backend] SetInformationJobObject failed");
                return None;
            }
            // Never closed: the handle must live as long as the shell process.
            Some(Job(handle as isize))
        })
        .as_ref()
        .map(|j| j.0)
    }

    pub fn assign(child: &Child) {
        let Some(job) = job() else { return };
        let ok = unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle() as _) };
        if ok == 0 {
            log::warn!("[backend] AssignProcessToJobObject failed (pid {})", child.id());
        }
    }
}

/// `true` when nothing can listen on `port` (`isPortInUse`, `EADDRINUSE`) on
/// either bind host the backend may use (`0.0.0.0` with LAN access, loopback
/// without).
pub fn is_port_in_use(port: u16) -> bool {
    use std::net::TcpListener;
    let busy = |addr: [u8; 4]| match TcpListener::bind(SocketAddr::from((addr, port))) {
        Ok(_) => false,
        Err(e) => e.kind() == std::io::ErrorKind::AddrInUse,
    };
    busy([127, 0, 0, 1]) || busy([0, 0, 0, 0])
}

/// Persist the chosen alternate port into `config.json` (the backend reads it
/// at startup and normalizes the rest of the file).
pub fn write_config_port(data_dir: &Path, port: u16) -> std::io::Result<()> {
    let path = data_dir.join("config.json");
    let mut value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    value["port"] = serde_json::json!(port);
    std::fs::create_dir_all(data_dir)?;
    let payload = serde_json::to_string_pretty(&value).map_err(std::io::Error::other)?;
    let temp = data_dir.join("config.json.tmp");
    std::fs::write(&temp, &payload)?;
    if std::fs::rename(&temp, &path).is_err() {
        std::fs::write(&path, &payload)?;
        let _ = std::fs::remove_file(&temp);
    }
    Ok(())
}

/// `fetch('http://127.0.0.1:<port>/api/ping')` → `response.ok`.
pub fn ping(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET /api/ping HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if s.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 16];
    let mut n = 0;
    while n < head.len() {
        match s.read(&mut head[n..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    let line = String::from_utf8_lossy(&head[..n]);
    line.starts_with("HTTP/1.") && line.get(9..12).map(|c| c.starts_with('2')).unwrap_or(false)
}

#[cfg(test)]
mod data_dir_tests {
    use super::*;

    #[test]
    fn default_data_dir_is_separate_from_electron() {
        if std::env::var("MEDIA_CHIPS_DATA_DIR").is_ok() || std::env::var("PORTABLE_EXECUTABLE_DIR").is_ok() {
            return;
        }
        let dir = resolve_data_dir(Some(PathBuf::from("C:/AppData/Roaming")));
        assert_eq!(dir, PathBuf::from("C:/AppData/Roaming").join("MediaChipsRust"));
    }

    #[test]
    fn wait_outcome_ports() {
        assert_eq!(WaitOutcome::Ready(12321), WaitOutcome::Ready(FIXED_PORT));
        assert_ne!(WaitOutcome::PortBusy(12321), WaitOutcome::Timeout(12321));
    }
}
