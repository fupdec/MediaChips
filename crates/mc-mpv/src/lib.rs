//! MediaChips libmpv host.
//!
//! Dynamically loads libmpv and embeds video into a native window/view:
//! OpenGL render API on macOS, `wid` child HWND on Windows.
//! API mirrors the Electron N-API `MpvView` class.

pub mod event;
pub mod ffi;
pub mod host;
pub mod platform;
pub mod resolve;
pub mod throttle;
pub mod tracks;

pub use event::{CreateOpts, MpvEvent, ObserveKind, Rect};
pub use host::MpvHost;
pub use resolve::{resolve_libmpv_path, resolve_libmpv_path_default, Platform};
pub use throttle::{EventThrottle, ThrottlePump};
pub use tracks::{read_tracks, MpvTrack, TrackType};

/// Convenience wrapper mirroring the TS `createEventThrottle(send, now)` shape.
pub fn create_event_throttle_pump<S, N>(send: S, now: N) -> ThrottlePump<S, N>
where
  S: FnMut(String),
  N: FnMut() -> u64,
{
  ThrottlePump::new(send, now)
}
