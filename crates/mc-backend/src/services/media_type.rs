//! Media-type key helpers — a faithful port of `api/utils/mediaType.ts`.
//!
//! The Node helpers accept a `MediaTypeLike = string | {type?} | null`. In the
//! Rust backend a media type is always the `Value` returned by
//! `mediaTypes.findById` (a row object or `Value::Null`), or occasionally a bare
//! string, so these operate on `&Value`.

use crate::validation::{js_boolean, js_string_non_null};
use serde_json::Value;

/// `normalizeMediaTypeKey(value) = String(value || '').trim().toLowerCase()`.
fn normalize_media_type_key(value: &Value) -> String {
    // `value || ''`: a falsy value (null/undefined/''/0/false/NaN) becomes '',
    // otherwise `String(value)`.
    let s = if js_boolean(value) {
        js_string_non_null(value)
    } else {
        String::new()
    };
    s.trim().to_lowercase()
}

/// `getMediaTypeKey(mediaType)`: for an object, read its `type`; otherwise the
/// value itself, then normalize.
pub fn get_media_type_key(media_type: &Value) -> String {
    let inner = match media_type {
        Value::Object(m) => m.get("type").cloned().unwrap_or(Value::Null),
        other => other.clone(),
    };
    normalize_media_type_key(&inner)
}

/// `isImageMediaType(mediaType)`.
pub fn is_image_media_type(media_type: &Value) -> bool {
    get_media_type_key(media_type) == "image"
}

/// `isVideoMediaType(mediaType)`.
pub fn is_video_media_type(media_type: &Value) -> bool {
    get_media_type_key(media_type) == "video"
}

/// `isAudioMediaType(mediaType)`.
pub fn is_audio_media_type(media_type: &Value) -> bool {
    get_media_type_key(media_type) == "audio"
}

/// `isTextMediaType(mediaType)`.
#[allow(dead_code)]
pub fn is_text_media_type(media_type: &Value) -> bool {
    get_media_type_key(media_type) == "text"
}
