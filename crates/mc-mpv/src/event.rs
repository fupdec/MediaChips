//! Event types matching the N-API JSON payloads from `mpv_view_*.{cc,mm}`.

use serde::Serialize;
use serde_json::Value;

use crate::ffi::{MpvApi, MpvEvent as RawEvent, MpvEventEndFile, MpvEventId, MpvEventProperty, MpvFormat};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum MpvEvent {
  #[serde(rename = "property-change")]
  PropertyChange {
    name: String,
    data: Value,
  },
  #[serde(rename = "file-loaded")]
  FileLoaded,
  #[serde(rename = "playback-restart")]
  PlaybackRestart,
  Seek,
  #[serde(rename = "end-file")]
  EndFile {
    reason: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
  },
  Shutdown,
}

impl MpvEvent {
  pub fn to_json_string(&self) -> String {
    // Match the hand-built shapes from the native addon (flat object with "event" key).
    match self {
      MpvEvent::PropertyChange { name, data } => {
        serde_json::json!({"event": "property-change", "name": name, "data": data}).to_string()
      }
      MpvEvent::FileLoaded => r#"{"event":"file-loaded"}"#.to_string(),
      MpvEvent::PlaybackRestart => r#"{"event":"playback-restart"}"#.to_string(),
      MpvEvent::Seek => r#"{"event":"seek"}"#.to_string(),
      MpvEvent::EndFile { reason, error } => {
        let mut v = serde_json::json!({"event": "end-file", "reason": reason});
        if let Some(err) = error {
          v.as_object_mut()
            .unwrap()
            .insert("error".into(), Value::String(err.clone()));
        }
        v.to_string()
      }
      MpvEvent::Shutdown => r#"{"event":"shutdown"}"#.to_string(),
    }
  }

  /// Translate a raw `mpv_event` into a high-level event, or `None` if ignored.
  pub unsafe fn from_raw(api: &MpvApi, event: *const RawEvent) -> Option<Self> {
    if event.is_null() {
      return None;
    }
    let event = &*event;
    match event.event_id {
      MpvEventId::PropertyChange => {
        if event.data.is_null() {
          return None;
        }
        let prop = &*(event.data as *const MpvEventProperty);
        let name = if prop.name.is_null() {
          String::new()
        } else {
          std::ffi::CStr::from_ptr(prop.name)
            .to_string_lossy()
            .into_owned()
        };
        let data = property_data(prop);
        Some(MpvEvent::PropertyChange { name, data })
      }
      MpvEventId::FileLoaded => Some(MpvEvent::FileLoaded),
      MpvEventId::PlaybackRestart => Some(MpvEvent::PlaybackRestart),
      MpvEventId::Seek => Some(MpvEvent::Seek),
      MpvEventId::EndFile => {
        if event.data.is_null() {
          return Some(MpvEvent::EndFile {
            reason: 0,
            error: None,
          });
        }
        let end = &*(event.data as *const MpvEventEndFile);
        let error = if end.error < 0 {
          Some(api.error_string(end.error))
        } else {
          None
        };
        Some(MpvEvent::EndFile {
          reason: end.reason,
          error,
        })
      }
      MpvEventId::Shutdown => Some(MpvEvent::Shutdown),
      _ => None,
    }
  }
}

unsafe fn property_data(prop: &MpvEventProperty) -> Value {
  if prop.data.is_null() {
    return Value::Null;
  }
  match prop.format {
    MpvFormat::Double => {
      let value = *(prop.data as *const f64);
      if value.is_finite() {
        serde_json::Number::from_f64(value)
          .map(Value::Number)
          .unwrap_or(Value::Null)
      } else {
        Value::Null
      }
    }
    MpvFormat::Flag => {
      let value = *(prop.data as *const i32);
      Value::Bool(value != 0)
    }
    MpvFormat::String => {
      let ptr = *(prop.data as *const *const std::ffi::c_char);
      if ptr.is_null() {
        Value::Null
      } else {
        Value::String(std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned())
      }
    }
    _ => Value::Null,
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObserveKind {
  Double,
  Flag,
  String,
}

impl ObserveKind {
  pub fn as_format(self) -> MpvFormat {
    match self {
      ObserveKind::Double => MpvFormat::Double,
      ObserveKind::Flag => MpvFormat::Flag,
      ObserveKind::String => MpvFormat::String,
    }
  }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
  pub x: f64,
  pub y: f64,
  pub w: f64,
  pub h: f64,
  pub clip_x: f64,
  pub clip_y: f64,
  pub clip_w: f64,
  pub clip_h: f64,
  pub radius: f64,
  pub fit_width: bool,
  pub fit_height: bool,
}

impl Rect {
  pub fn full(w: f64, h: f64) -> Self {
    Self {
      x: 0.0,
      y: 0.0,
      w,
      h,
      clip_x: 0.0,
      clip_y: 0.0,
      clip_w: w,
      clip_h: h,
      radius: 0.0,
      fit_width: false,
      fit_height: false,
    }
  }

  pub fn has_area(&self) -> bool {
    self.w > 0.0 && self.h > 0.0
  }
}

#[derive(Debug, Default, Clone)]
pub struct CreateOpts {
  /// Reserved for future macOS "above webview" / Windows frame HWND options.
  pub _reserved: (),
}
