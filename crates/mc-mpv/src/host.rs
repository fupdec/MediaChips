//! `MpvHost` — Rust mirror of the N-API `MpvView` class.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use raw_window_handle::HasWindowHandle;

use crate::event::{CreateOpts, MpvEvent, ObserveKind, Rect};
use crate::ffi::MpvApi;
use crate::platform::PlatformSurface;

type EventCallback = Box<dyn Fn(MpvEvent) + Send + 'static>;

pub struct MpvHost {
  api: Arc<MpvApi>,
  handle: *mut crate::ffi::MpvHandle,
  surface: PlatformSurface,
  alive: Arc<AtomicBool>,
  worker: Option<JoinHandle<()>>,
  on_event: Arc<Mutex<Option<EventCallback>>>,
}

// mpv_handle is used from the worker thread via wait_event; property/command calls
// are documented as thread-safe for distinct handles. We serialize destroy.
unsafe impl Send for MpvHost {}

impl MpvHost {
  pub fn create(
    window: &impl HasWindowHandle,
    lib_path: &Path,
    _opts: CreateOpts,
  ) -> Result<Self, String> {
    let api = MpvApi::load(lib_path)?;
    let mut surface = PlatformSurface::from_window(window)?;

    let handle = unsafe { api.create() };
    if handle.is_null() {
      return Err("mpv_create failed".into());
    }

    unsafe {
      // macOS: modern libmpv dropped Cocoa `wid`; use vo=libmpv + render API.
      // Windows: still embeds via child HWND `wid`.
      #[cfg(target_os = "macos")]
      {
        api.set_option_string(handle, "vo", "libmpv");
      }
      #[cfg(windows)]
      {
        let wid = surface
          .wid_string()
          .ok_or_else(|| "missing wid for Windows surface".to_string())?;
        api.set_option_string(handle, "wid", &wid);
      }
      api.set_option_string(handle, "hwdec", "auto-safe");
      api.set_option_string(handle, "keep-open", "yes");
      api.set_option_string(handle, "idle", "yes");
      api.set_option_string(handle, "input-default-bindings", "no");
      api.set_option_string(handle, "input-vo-keyboard", "no");
      api.set_option_string(handle, "osc", "no");
      api.set_option_string(handle, "cursor-autohide", "no");
      let status = api.initialize(handle);
      if status < 0 {
        let msg = api.error_string(status);
        api.terminate_destroy(handle);
        return Err(format!("mpv_initialize: {msg}"));
      }
    }

    if let Err(e) = surface.bind_render(Arc::clone(&api), handle) {
      unsafe {
        api.terminate_destroy(handle);
      }
      return Err(e);
    }

    // Start covering the window with a tiny rect; caller should set_rect on resize.
    surface.set_rect(Rect::full(16.0, 16.0));

    let alive = Arc::new(AtomicBool::new(true));
    let on_event: Arc<Mutex<Option<EventCallback>>> = Arc::new(Mutex::new(None));
    let worker = {
      let api = Arc::clone(&api);
      let alive = Arc::clone(&alive);
      let on_event = Arc::clone(&on_event);
      // SAFETY: handle lives until we join the worker in destroy/Drop.
      let handle = handle as usize;
      thread::spawn(move || {
        let handle = handle as *mut crate::ffi::MpvHandle;
        while alive.load(Ordering::SeqCst) {
          let event_ptr = unsafe { api.wait_event(handle, 1.0) };
          if event_ptr.is_null() {
            continue;
          }
          let event_id = unsafe { (*event_ptr).event_id };
          if matches!(event_id, crate::ffi::MpvEventId::None) {
            continue;
          }
          let Some(ev) = (unsafe { MpvEvent::from_raw(&api, event_ptr) }) else {
            continue;
          };
          if let Ok(guard) = on_event.lock() {
            if let Some(cb) = guard.as_ref() {
              cb(ev);
            }
          }
        }
      })
    };

    Ok(Self {
      api,
      handle,
      surface,
      alive,
      worker: Some(worker),
      on_event,
    })
  }

  pub fn set_rect(&mut self, rect: Rect) {
    self.surface.set_rect(rect);
  }

  pub fn command(&self, args: &[&str]) -> i32 {
    if self.handle.is_null() {
      return -1;
    }
    unsafe { self.api.command(self.handle, args) }
  }

  pub fn set_property(&self, name: &str, value: &str) -> i32 {
    if self.handle.is_null() {
      return -1;
    }
    unsafe { self.api.set_property_string(self.handle, name, value) }
  }

  pub fn get_property(&self, name: &str) -> Option<String> {
    if self.handle.is_null() {
      return None;
    }
    unsafe { self.api.get_property_string(self.handle, name) }
  }

  pub fn observe(&self, name: &str, kind: ObserveKind) {
    if self.handle.is_null() {
      return;
    }
    unsafe {
      self
        .api
        .observe_property(self.handle, 0, name, kind.as_format());
    }
  }

  pub fn on_event(&self, cb: impl Fn(MpvEvent) + Send + 'static) {
    if let Ok(mut guard) = self.on_event.lock() {
      *guard = Some(Box::new(cb));
    }
  }

  pub fn destroy(mut self) {
    self.teardown();
  }

  fn teardown(&mut self) {
    self.alive.store(false, Ordering::SeqCst);
    if !self.handle.is_null() {
      unsafe { self.api.wakeup(self.handle) };
    }
    if let Some(worker) = self.worker.take() {
      let _ = worker.join();
    }
    // Render context must die before the mpv core.
    self.surface.release_render();
    if !self.handle.is_null() {
      unsafe { self.api.terminate_destroy(self.handle) };
      self.handle = std::ptr::null_mut();
    }
    self.surface.destroy();
    if let Ok(mut guard) = self.on_event.lock() {
      *guard = None;
    }
  }
}

impl Drop for MpvHost {
  fn drop(&mut self) {
    self.teardown();
  }
}
