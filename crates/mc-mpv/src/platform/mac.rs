//! macOS embedding via libmpv's OpenGL render API into a child NSOpenGLView.
//!
//! Modern Homebrew/libmpv dropped Cocoa `wid` (NSView) embedding with the old
//! cocoa VO. Passing `wid` now just opens a top-level mpv window — the bug the
//! Tauri player hit. Electron already uses this render-API path
//! (`native/mpv-view/src/mpv_view.mm`); we mirror it for the opaque player-frame.
//!
//! Apple deprecates NSOpenGL* in favor of Metal; libmpv's public render API is
//! still OpenGL on macOS, matching Electron `mpv_view.mm`.

#![allow(deprecated)]

use std::ffi::{c_char, c_void};
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::Arc;

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadOnly};
use objc2_app_kit::{
  NSOpenGLContext, NSOpenGLPFAAccelerated, NSOpenGLPFADoubleBuffer, NSOpenGLPFAOpenGLProfile,
  NSOpenGLPixelFormat, NSOpenGLPixelFormatAttribute, NSOpenGLProfileVersion3_2Core, NSOpenGLView,
  NSView,
};
use objc2_core_foundation::{CFBundle, CFString};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::event::Rect;
use crate::ffi::{
  MpvApi, MpvHandle, MpvOpenGlFbo, MpvOpenGlInitParams, MpvRenderContext, MpvRenderParam,
  MpvRenderParamType, MPV_RENDER_API_TYPE_OPENGL,
};

/// Shared with the mpv render update callback (any thread → main-queue draw).
struct RenderShared {
  alive: AtomicBool,
  api: Arc<MpvApi>,
  render: AtomicPtr<MpvRenderContext>,
  /// Borrowed from `PlatformSurface::gl_view`; only touched on the main thread.
  gl_view: AtomicPtr<NSOpenGLView>,
}

impl RenderShared {
  fn draw(&self) {
    if !self.alive.load(Ordering::SeqCst) {
      return;
    }
    let view_ptr = self.gl_view.load(Ordering::SeqCst);
    let render = self.render.load(Ordering::SeqCst);
    if view_ptr.is_null() || render.is_null() {
      return;
    }
    // Safety: view lives until `release_render` / `destroy` clears the ptr on the main thread
    // after draining the queue; draw only runs on the main queue.
    let view = unsafe { &*view_ptr };
    let Some(gl) = view.openGLContext() else {
      return;
    };
    gl.makeCurrentContext();
    view.update();

    let backing = view.convertSizeToBacking(view.bounds().size);
    let w = backing.width.max(1.0) as i32;
    let h = backing.height.max(1.0) as i32;
    let mut fbo = MpvOpenGlFbo {
      fbo: 0,
      w,
      h,
      internal_format: 0,
    };
    let mut flip_y: i32 = 1;
    let mut params = [
      MpvRenderParam {
        type_: MpvRenderParamType::OpenGlFbo,
        data: std::ptr::addr_of_mut!(fbo) as *mut c_void,
      },
      MpvRenderParam {
        type_: MpvRenderParamType::FlipY,
        data: std::ptr::addr_of_mut!(flip_y) as *mut c_void,
      },
      MpvRenderParam {
        type_: MpvRenderParamType::Invalid,
        data: ptr::null_mut(),
      },
    ];
    unsafe {
      self.api.render_context_update(render);
      let _ = self.api.render_context_render(render, &mut params);
    }
    gl.flushBuffer();
  }
}

unsafe extern "C" fn on_render_update(ctx: *mut c_void) {
  if ctx.is_null() {
    return;
  }
  let shared = unsafe { &*(ctx as *const RenderShared) };
  if !shared.alive.load(Ordering::SeqCst) {
    return;
  }
  let ctx_addr = ctx as usize;
  DispatchQueue::main().exec_async(move || {
    let shared = unsafe { &*(ctx_addr as *const RenderShared) };
    shared.draw();
  });
}

unsafe extern "C" fn gl_get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
  // Same approach as Electron `mpv_view.mm`: resolve through the OpenGL framework bundle.
  let bundle_id = CFString::from_static_str("com.apple.opengl");
  let Some(bundle) = CFBundle::bundle_with_identifier(Some(&bundle_id)) else {
    return ptr::null_mut();
  };
  if name.is_null() {
    return ptr::null_mut();
  }
  let c_name = unsafe { std::ffi::CStr::from_ptr(name) };
  let Ok(symbol) = c_name.to_str() else {
    return ptr::null_mut();
  };
  let cf_name = CFString::from_str(symbol);
  bundle.function_pointer_for_name(Some(&cf_name))
}

pub struct PlatformSurface {
  gl_view: Retained<NSOpenGLView>,
  parent: Retained<NSView>,
  shared: Option<*mut RenderShared>,
  destroyed: bool,
}

impl PlatformSurface {
  pub fn from_window(window: &impl HasWindowHandle) -> Result<Self, String> {
    let handle = window
      .window_handle()
      .map_err(|e| format!("window handle: {e}"))?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
      return Err("expected AppKit window handle".into());
    };
    let ns_view_ptr = appkit.ns_view.as_ptr() as *mut AnyObject;
    if ns_view_ptr.is_null() {
      return Err("ns_view is null".into());
    }

    let mtm =
      MainThreadMarker::new().ok_or_else(|| "PlatformSurface must be created on the main thread".to_string())?;

    // Safety: ns_view comes from the live winit/tao window.
    let parent: Retained<NSView> = unsafe {
      let view: *mut NSView = ns_view_ptr.cast();
      Retained::retain(view).ok_or_else(|| "failed to retain ns_view".to_string())?
    };

    let attrs: [NSOpenGLPixelFormatAttribute; 5] = [
      NSOpenGLPFAOpenGLProfile,
      NSOpenGLProfileVersion3_2Core,
      NSOpenGLPFADoubleBuffer,
      NSOpenGLPFAAccelerated,
      0,
    ];
    let format = unsafe {
      NSOpenGLPixelFormat::initWithAttributes(
        NSOpenGLPixelFormat::alloc(),
        NonNull::new_unchecked(attrs.as_ptr() as *mut NSOpenGLPixelFormatAttribute),
      )
    }
    .ok_or_else(|| "NSOpenGLPixelFormat init failed".to_string())?;

    let frame = NSRect {
      origin: NSPoint { x: 0.0, y: 0.0 },
      size: NSSize {
        width: 16.0,
        height: 16.0,
      },
    };
    let gl_view = NSOpenGLView::initWithFrame_pixelFormat(NSOpenGLView::alloc(mtm), frame, Some(&format))
      .ok_or_else(|| "NSOpenGLView init failed".to_string())?;
    gl_view.setWantsBestResolutionOpenGLSurface(true);
    parent.addSubview(&gl_view);

    Ok(Self {
      gl_view,
      parent,
      shared: None,
      destroyed: false,
    })
  }

  /// Windows-only `wid` token. macOS uses the render API instead.
  pub fn wid_string(&self) -> Option<String> {
    None
  }

  /// After `mpv_initialize` with `vo=libmpv`: create the OpenGL render context.
  pub fn bind_render(&mut self, api: Arc<MpvApi>, handle: *mut MpvHandle) -> Result<(), String> {
    self.release_render();

    let Some(gl) = self.gl_view.openGLContext() else {
      return Err("NSOpenGLView has no context".into());
    };
    gl.makeCurrentContext();

    let mut gl_init = MpvOpenGlInitParams {
      get_proc_address: Some(gl_get_proc_address),
      get_proc_address_ctx: ptr::null_mut(),
    };
    // Stable C string for the render API type.
    let api_type = MPV_RENDER_API_TYPE_OPENGL.as_ptr() as *mut c_void;
    let mut params = [
      MpvRenderParam {
        type_: MpvRenderParamType::ApiType,
        data: api_type,
      },
      MpvRenderParam {
        type_: MpvRenderParamType::OpenGlInitParams,
        data: std::ptr::addr_of_mut!(gl_init) as *mut c_void,
      },
      MpvRenderParam {
        type_: MpvRenderParamType::Invalid,
        data: ptr::null_mut(),
      },
    ];
    let render = unsafe { api.render_context_create(handle, &mut params) }?;

    let shared = Box::new(RenderShared {
      alive: AtomicBool::new(true),
      api: Arc::clone(&api),
      render: AtomicPtr::new(render),
      gl_view: AtomicPtr::new(Retained::as_ptr(&self.gl_view) as *mut NSOpenGLView),
    });
    let shared_ptr = Box::into_raw(shared);
    unsafe {
      api.render_context_set_update_callback(render, Some(on_render_update), shared_ptr as *mut c_void);
    }
    self.shared = Some(shared_ptr);
    Ok(())
  }

  /// Free the render context (must run before `mpv_terminate_destroy`).
  pub fn release_render(&mut self) {
    let Some(shared_ptr) = self.shared.take() else {
      return;
    };
    // Safety: we own the Box; callback may still be racing until we clear it + drain.
    let shared = unsafe { &*shared_ptr };
    shared.alive.store(false, Ordering::SeqCst);
    let render = shared.render.swap(ptr::null_mut(), Ordering::SeqCst);
    let api = Arc::clone(&shared.api);
    if !render.is_null() {
      unsafe {
        api.render_context_set_update_callback(render, None, ptr::null_mut());
      }
    }
    // Drain in-flight main-queue draws before freeing GL / the shared box.
    // `exec_sync` to main deadlocks if we are already on the main thread.
    if MainThreadMarker::new().is_none() {
      DispatchQueue::main().exec_sync(|| {});
    }
    shared.gl_view.store(ptr::null_mut(), Ordering::SeqCst);
    if !render.is_null() {
      if let Some(gl) = self.gl_view.openGLContext() {
        gl.makeCurrentContext();
      }
      unsafe {
        api.render_context_free(render);
      }
      NSOpenGLContext::clearCurrentContext();
    }
    unsafe {
      drop(Box::from_raw(shared_ptr));
    }
  }

  pub fn set_rect(&mut self, rect: Rect) {
    let parent_height = self.parent.bounds().size.height;
    // CSS/top-left → AppKit bottom-left within the parent.
    let x = rect.x;
    let y = parent_height - rect.y - rect.h;
    let frame = NSRect {
      origin: NSPoint { x, y },
      size: NSSize {
        width: rect.w.max(0.0),
        height: rect.h.max(0.0),
      },
    };
    self.gl_view.setFrame(frame);
    self.gl_view.setHidden(!rect.has_area());
    if let Some(gl) = self.gl_view.openGLContext() {
      let mtm = MainThreadMarker::new().expect("set_rect on main thread");
      gl.update(mtm);
    }
  }

  pub fn destroy(&mut self) {
    if self.destroyed {
      return;
    }
    self.destroyed = true;
    self.release_render();
    self.gl_view.removeFromSuperview();
  }
}

impl Drop for PlatformSurface {
  fn drop(&mut self) {
    self.destroy();
  }
}
