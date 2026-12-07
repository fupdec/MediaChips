//! Platform embedding backends.
//!
//! - **Windows:** child HWND + mpv `wid` (same idea as Electron).
//! - **macOS:** OpenGL render API into an `NSOpenGLView` (Cocoa `wid` was removed
//!   from modern libmpv; Electron already uses this path).

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
pub use mac::PlatformSurface;

#[cfg(windows)]
pub use win::PlatformSurface;

#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("mc-mpv currently supports macOS and Windows only");
