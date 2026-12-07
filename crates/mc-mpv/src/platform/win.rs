//! Windows `wid` embedding: child HWND of the host window (simplified vs Electron —
//! no owned-window / frame-subclass path; spike has no transparent overlay).

use std::sync::atomic::{AtomicBool, Ordering};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
  CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetDpiForWindow, GetWindow,
  LoadCursorW, MoveWindow, RegisterClassExW, ShowWindow, GW_CHILD, IDC_ARROW, SW_HIDE, SW_SHOWNA,
  WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_SIZE, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN,
  WS_CLIPSIBLINGS, MA_NOACTIVATE,
};

use crate::event::Rect;

const HOST_CLASS: &[u16] = &[
  b'M' as u16, b'e' as u16, b'd' as u16, b'i' as u16, b'a' as u16, b'C' as u16, b'h' as u16,
  b'i' as u16, b'p' as u16, b's' as u16, b'M' as u16, b'p' as u16, b'v' as u16, b'R' as u16,
  b'u' as u16, b's' as u16, b't' as u16, 0,
];

static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
  match msg {
    WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
    WM_ERASEBKGND => 1,
    WM_SIZE => {
      let child = GetWindow(hwnd, GW_CHILD);
      if child != 0 {
        let w = (lparam as u32) & 0xffff;
        let h = ((lparam as u32) >> 16) & 0xffff;
        MoveWindow(child, 0, 0, w as i32, h as i32, 1);
      }
      0
    }
    _ => DefWindowProcW(hwnd, msg, wparam, lparam),
  }
}

fn register_host_class() {
  if CLASS_REGISTERED.swap(true, Ordering::SeqCst) {
    return;
  }
  unsafe {
    let mut wc: WNDCLASSEXW = std::mem::zeroed();
    wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(host_proc);
    wc.hInstance = GetModuleHandleW(std::ptr::null());
    wc.hCursor = LoadCursorW(0, IDC_ARROW);
    wc.hbrBackground = GetStockObject(BLACK_BRUSH) as HBRUSH;
    wc.lpszClassName = HOST_CLASS.as_ptr();
    RegisterClassExW(&wc);
  }
}

pub struct PlatformSurface {
  host: HWND,
  parent: HWND,
  shown: bool,
}

impl PlatformSurface {
  pub fn from_window(window: &impl HasWindowHandle) -> Result<Self, String> {
    let handle = window
      .window_handle()
      .map_err(|e| format!("window handle: {e}"))?;
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
      return Err("expected Win32 window handle".into());
    };
    let parent = win.hwnd.get() as HWND;
    if parent == 0 {
      return Err("hwnd is null".into());
    }

    register_host_class();
    // "MediaChips video\0" as UTF-16
    const TITLE: &[u16] = &[
      b'M' as u16, b'e' as u16, b'd' as u16, b'i' as u16, b'a' as u16, b'C' as u16, b'h' as u16,
      b'i' as u16, b'p' as u16, b's' as u16, b' ' as u16, b'v' as u16, b'i' as u16, b'd' as u16,
      b'e' as u16, b'o' as u16, 0,
    ];
    let host = unsafe {
      CreateWindowExW(
        0,
        HOST_CLASS.as_ptr(),
        TITLE.as_ptr(),
        WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        0,
        0,
        16,
        16,
        parent,
        0,
        GetModuleHandleW(std::ptr::null()),
        std::ptr::null(),
      )
    };
    if host == 0 {
      return Err("CreateWindowEx failed".into());
    }

    Ok(Self {
      host,
      parent,
      shown: false,
    })
  }

  pub fn wid_string(&self) -> Option<String> {
    Some((self.host as usize).to_string())
  }

  /// macOS OpenGL path only — no-op on Windows (`wid` embedding).
  pub fn bind_render(
    &mut self,
    _api: std::sync::Arc<crate::ffi::MpvApi>,
    _handle: *mut crate::ffi::MpvHandle,
  ) -> Result<(), String> {
    Ok(())
  }

  pub fn release_render(&mut self) {}

  pub fn set_rect(&mut self, rect: Rect) {
    if !rect.has_area() {
      if self.shown {
        unsafe { ShowWindow(self.host, SW_HIDE) };
        self.shown = false;
      }
      return;
    }

    let scale = unsafe {
      let dpi = GetDpiForWindow(self.parent);
      if dpi > 0 {
        dpi as f64 / 96.0
      } else {
        1.0
      }
    };

    let mut client = RECT {
      left: 0,
      top: 0,
      right: 0,
      bottom: 0,
    };
    unsafe { GetClientRect(self.parent, &mut client) };
    let _ = (client.right - client.left, client.bottom - client.top);

    let x = (rect.x * scale).round() as i32;
    let y = (rect.y * scale).round() as i32;
    let w = (rect.w * scale).round().max(1.0) as i32;
    let h = (rect.h * scale).round().max(1.0) as i32;

    unsafe {
      MoveWindow(self.host, x, y, w, h, 1);
      if !self.shown {
        ShowWindow(self.host, SW_SHOWNA);
        self.shown = true;
      }
    }
  }

  pub fn destroy(&mut self) {
    if self.host != 0 {
      unsafe { DestroyWindow(self.host) };
      self.host = 0;
    }
  }
}

impl Drop for PlatformSurface {
  fn drop(&mut self) {
    self.destroy();
  }
}
