//! Dynamic libmpv client + render API bindings (headers in `native/mpv-view/include/mpv`).
//! Loaded at runtime with `libloading` — never linked at build time.

use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::Arc;

use libloading::Library;

pub type MpvHandle = c_void;
pub type MpvRenderContext = c_void;

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MpvFormat {
  None = 0,
  String = 1,
  OsdString = 2,
  Flag = 3,
  Int64 = 4,
  Double = 5,
  Node = 6,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MpvEventId {
  None = 0,
  Shutdown = 1,
  LogMessage = 2,
  GetPropertyReply = 3,
  SetPropertyReply = 4,
  CommandReply = 5,
  StartFile = 6,
  EndFile = 7,
  FileLoaded = 8,
  Idle = 11,
  Tick = 14,
  ClientMessage = 16,
  VideoReconfig = 17,
  AudioReconfig = 18,
  Seek = 20,
  PlaybackRestart = 21,
  PropertyChange = 22,
  QueueOverflow = 24,
  Hook = 25,
}

#[repr(C)]
pub struct MpvEventProperty {
  pub name: *const c_char,
  pub format: MpvFormat,
  pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvEventEndFile {
  pub reason: c_int,
  pub error: c_int,
  pub playlist_entry_id: i64,
  pub playlist_insert_id: i64,
  pub playlist_insert_num_entries: c_int,
}

#[repr(C)]
pub struct MpvEvent {
  pub event_id: MpvEventId,
  pub error: c_int,
  pub reply_userdata: u64,
  pub data: *mut c_void,
}

/// `mpv_render_param_type` (subset used by the OpenGL path).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MpvRenderParamType {
  Invalid = 0,
  ApiType = 1,
  OpenGlInitParams = 2,
  OpenGlFbo = 3,
  FlipY = 4,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MpvRenderParam {
  pub type_: MpvRenderParamType,
  pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvOpenGlInitParams {
  pub get_proc_address:
    Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
  pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub struct MpvOpenGlFbo {
  pub fbo: c_int,
  pub w: c_int,
  pub h: c_int,
  pub internal_format: c_int,
}

pub const MPV_RENDER_API_TYPE_OPENGL: &[u8] = b"opengl\0";

type FnCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnInitialize = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
type FnSetOptionString = unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnSetPropertyString = unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnCommand = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
type FnObserveProperty =
  unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, MpvFormat) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(*mut MpvHandle, c_double) -> *mut MpvEvent;
type FnWakeup = unsafe extern "C" fn(*mut MpvHandle);
type FnTerminateDestroy = unsafe extern "C" fn(*mut MpvHandle);
type FnErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnGetPropertyString = unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> *mut c_char;
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnSetWakeupCallback =
  unsafe extern "C" fn(*mut MpvHandle, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void);
type FnRenderContextCreate = unsafe extern "C" fn(
  *mut *mut MpvRenderContext,
  *mut MpvHandle,
  *mut MpvRenderParam,
) -> c_int;
type FnRenderContextSetUpdateCallback = unsafe extern "C" fn(
  *mut MpvRenderContext,
  Option<unsafe extern "C" fn(*mut c_void)>,
  *mut c_void,
);
type FnRenderContextUpdate = unsafe extern "C" fn(*mut MpvRenderContext) -> u64;
type FnRenderContextRender =
  unsafe extern "C" fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int;
type FnRenderContextFree = unsafe extern "C" fn(*mut MpvRenderContext);

/// Owned library + resolved client symbols. Keep the `Library` alive for the process lifetime
/// of any `mpv_handle` created from it.
pub struct MpvApi {
  _lib: Library,
  create: FnCreate,
  initialize: FnInitialize,
  set_option_string: FnSetOptionString,
  set_property_string: FnSetPropertyString,
  command: FnCommand,
  observe_property: FnObserveProperty,
  wait_event: FnWaitEvent,
  wakeup: FnWakeup,
  terminate_destroy: FnTerminateDestroy,
  error_string: FnErrorString,
  get_property_string: FnGetPropertyString,
  free: FnFree,
  set_wakeup_callback: FnSetWakeupCallback,
  render_context_create: FnRenderContextCreate,
  render_context_set_update_callback: FnRenderContextSetUpdateCallback,
  render_context_update: FnRenderContextUpdate,
  render_context_render: FnRenderContextRender,
  render_context_free: FnRenderContextFree,
}

impl MpvApi {
  pub fn load(path: &Path) -> Result<Arc<Self>, String> {
    let lib = unsafe { Library::new(path) }.map_err(|e| format!("load failed ({e}): {}", path.display()))?;

    // Copy fn pointers out of `Symbol`s before moving `lib` into the struct.
    let (
      create,
      initialize,
      set_option_string,
      set_property_string,
      command,
      observe_property,
      wait_event,
      wakeup,
      terminate_destroy,
      error_string,
      get_property_string,
      free,
      set_wakeup_callback,
      render_context_create,
      render_context_set_update_callback,
      render_context_update,
      render_context_render,
      render_context_free,
    ) = unsafe {
      let create: FnCreate = *lib
        .get(b"mpv_create\0")
        .map_err(|_| "missing symbol mpv_create".to_string())?;
      let initialize: FnInitialize = *lib
        .get(b"mpv_initialize\0")
        .map_err(|_| "missing symbol mpv_initialize".to_string())?;
      let set_option_string: FnSetOptionString = *lib
        .get(b"mpv_set_option_string\0")
        .map_err(|_| "missing symbol mpv_set_option_string".to_string())?;
      let set_property_string: FnSetPropertyString = *lib
        .get(b"mpv_set_property_string\0")
        .map_err(|_| "missing symbol mpv_set_property_string".to_string())?;
      let command: FnCommand = *lib
        .get(b"mpv_command\0")
        .map_err(|_| "missing symbol mpv_command".to_string())?;
      let observe_property: FnObserveProperty = *lib
        .get(b"mpv_observe_property\0")
        .map_err(|_| "missing symbol mpv_observe_property".to_string())?;
      let wait_event: FnWaitEvent = *lib
        .get(b"mpv_wait_event\0")
        .map_err(|_| "missing symbol mpv_wait_event".to_string())?;
      let wakeup: FnWakeup = *lib
        .get(b"mpv_wakeup\0")
        .map_err(|_| "missing symbol mpv_wakeup".to_string())?;
      let terminate_destroy: FnTerminateDestroy = *lib
        .get(b"mpv_terminate_destroy\0")
        .map_err(|_| "missing symbol mpv_terminate_destroy".to_string())?;
      let error_string: FnErrorString = *lib
        .get(b"mpv_error_string\0")
        .map_err(|_| "missing symbol mpv_error_string".to_string())?;
      let get_property_string: FnGetPropertyString = *lib
        .get(b"mpv_get_property_string\0")
        .map_err(|_| "missing symbol mpv_get_property_string".to_string())?;
      let free: FnFree = *lib
        .get(b"mpv_free\0")
        .map_err(|_| "missing symbol mpv_free".to_string())?;
      let set_wakeup_callback: FnSetWakeupCallback = *lib
        .get(b"mpv_set_wakeup_callback\0")
        .map_err(|_| "missing symbol mpv_set_wakeup_callback".to_string())?;
      let render_context_create: FnRenderContextCreate = *lib
        .get(b"mpv_render_context_create\0")
        .map_err(|_| "missing symbol mpv_render_context_create".to_string())?;
      let render_context_set_update_callback: FnRenderContextSetUpdateCallback = *lib
        .get(b"mpv_render_context_set_update_callback\0")
        .map_err(|_| "missing symbol mpv_render_context_set_update_callback".to_string())?;
      let render_context_update: FnRenderContextUpdate = *lib
        .get(b"mpv_render_context_update\0")
        .map_err(|_| "missing symbol mpv_render_context_update".to_string())?;
      let render_context_render: FnRenderContextRender = *lib
        .get(b"mpv_render_context_render\0")
        .map_err(|_| "missing symbol mpv_render_context_render".to_string())?;
      let render_context_free: FnRenderContextFree = *lib
        .get(b"mpv_render_context_free\0")
        .map_err(|_| "missing symbol mpv_render_context_free".to_string())?;
      (
        create,
        initialize,
        set_option_string,
        set_property_string,
        command,
        observe_property,
        wait_event,
        wakeup,
        terminate_destroy,
        error_string,
        get_property_string,
        free,
        set_wakeup_callback,
        render_context_create,
        render_context_set_update_callback,
        render_context_update,
        render_context_render,
        render_context_free,
      )
    };

    Ok(Arc::new(Self {
      _lib: lib,
      create,
      initialize,
      set_option_string,
      set_property_string,
      command,
      observe_property,
      wait_event,
      wakeup,
      terminate_destroy,
      error_string,
      get_property_string,
      free,
      set_wakeup_callback,
      render_context_create,
      render_context_set_update_callback,
      render_context_update,
      render_context_render,
      render_context_free,
    }))
  }

  pub unsafe fn create(&self) -> *mut MpvHandle {
    (self.create)()
  }

  pub unsafe fn initialize(&self, handle: *mut MpvHandle) -> c_int {
    (self.initialize)(handle)
  }

  pub unsafe fn set_option_string(&self, handle: *mut MpvHandle, name: &str, value: &str) -> c_int {
    let name = CString::new(name).unwrap_or_default();
    let value = CString::new(value).unwrap_or_default();
    (self.set_option_string)(handle, name.as_ptr(), value.as_ptr())
  }

  pub unsafe fn set_property_string(&self, handle: *mut MpvHandle, name: &str, value: &str) -> c_int {
    let name = CString::new(name).unwrap_or_default();
    let value = CString::new(value).unwrap_or_default();
    (self.set_property_string)(handle, name.as_ptr(), value.as_ptr())
  }

  pub unsafe fn command(&self, handle: *mut MpvHandle, args: &[&str]) -> c_int {
    let owned: Vec<CString> = args
      .iter()
      .map(|s| CString::new(*s).unwrap_or_default())
      .collect();
    let mut ptrs: Vec<*const c_char> = owned.iter().map(|s| s.as_ptr()).collect();
    ptrs.push(ptr::null());
    (self.command)(handle, ptrs.as_ptr())
  }

  pub unsafe fn observe_property(
    &self,
    handle: *mut MpvHandle,
    reply_userdata: u64,
    name: &str,
    format: MpvFormat,
  ) -> c_int {
    let name = CString::new(name).unwrap_or_default();
    (self.observe_property)(handle, reply_userdata, name.as_ptr(), format)
  }

  pub unsafe fn wait_event(&self, handle: *mut MpvHandle, timeout: f64) -> *mut MpvEvent {
    (self.wait_event)(handle, timeout)
  }

  pub unsafe fn wakeup(&self, handle: *mut MpvHandle) {
    (self.wakeup)(handle)
  }

  pub unsafe fn terminate_destroy(&self, handle: *mut MpvHandle) {
    (self.terminate_destroy)(handle)
  }

  pub unsafe fn error_string(&self, code: c_int) -> String {
    let ptr = (self.error_string)(code);
    if ptr.is_null() {
      return format!("mpv error {code}");
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
  }

  pub unsafe fn get_property_string(&self, handle: *mut MpvHandle, name: &str) -> Option<String> {
    let name = CString::new(name).unwrap_or_default();
    let ptr = (self.get_property_string)(handle, name.as_ptr());
    if ptr.is_null() {
      return None;
    }
    let value = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    (self.free)(ptr as *mut c_void);
    Some(value)
  }

  #[allow(dead_code)]
  pub unsafe fn set_wakeup_callback(
    &self,
    handle: *mut MpvHandle,
    cb: Option<unsafe extern "C" fn(*mut c_void)>,
    data: *mut c_void,
  ) {
    (self.set_wakeup_callback)(handle, cb, data)
  }

  pub unsafe fn render_context_create(
    &self,
    handle: *mut MpvHandle,
    params: &mut [MpvRenderParam],
  ) -> Result<*mut MpvRenderContext, String> {
    let mut render: *mut MpvRenderContext = ptr::null_mut();
    let status = (self.render_context_create)(&mut render, handle, params.as_mut_ptr());
    if status < 0 {
      return Err(format!("render context: {}", self.error_string(status)));
    }
    Ok(render)
  }

  pub unsafe fn render_context_set_update_callback(
    &self,
    render: *mut MpvRenderContext,
    cb: Option<unsafe extern "C" fn(*mut c_void)>,
    data: *mut c_void,
  ) {
    (self.render_context_set_update_callback)(render, cb, data)
  }

  pub unsafe fn render_context_update(&self, render: *mut MpvRenderContext) -> u64 {
    (self.render_context_update)(render)
  }

  pub unsafe fn render_context_render(
    &self,
    render: *mut MpvRenderContext,
    params: &mut [MpvRenderParam],
  ) -> c_int {
    (self.render_context_render)(render, params.as_mut_ptr())
  }

  pub unsafe fn render_context_free(&self, render: *mut MpvRenderContext) {
    (self.render_context_free)(render)
  }
}
