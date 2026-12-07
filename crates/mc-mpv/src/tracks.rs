//! Port of `readTracks` from `electron/mpvNative.ts`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MpvTrack {
  pub id: i64,
  pub track_type: TrackType,
  pub lang: String,
  pub title: String,
  pub codec: String,
  pub selected: bool,
  pub default: bool,
  pub forced: bool,
  pub external: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackType {
  Video,
  Audio,
  Sub,
}

impl TrackType {
  fn parse(value: &str) -> Option<Self> {
    match value {
      "video" => Some(TrackType::Video),
      "audio" => Some(TrackType::Audio),
      "sub" => Some(TrackType::Sub),
      _ => None,
    }
  }
}

/// Reads mpv's track list property by property (the host only exposes scalar values).
pub fn read_tracks(mut read: impl FnMut(&str) -> Option<String>) -> Vec<MpvTrack> {
  let count = read("track-list/count")
    .and_then(|v| v.parse::<usize>().ok())
    .unwrap_or(0);
  let mut tracks = Vec::new();
  for index in 0..count {
    let type_s = read(&format!("track-list/{index}/type")).unwrap_or_default();
    let Some(track_type) = TrackType::parse(&type_s) else {
      continue;
    };
    tracks.push(MpvTrack {
      id: read(&format!("track-list/{index}/id"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0),
      track_type,
      lang: read(&format!("track-list/{index}/lang")).unwrap_or_default(),
      title: read(&format!("track-list/{index}/title")).unwrap_or_default(),
      codec: read(&format!("track-list/{index}/codec")).unwrap_or_default(),
      selected: read(&format!("track-list/{index}/selected")).as_deref() == Some("yes"),
      default: read(&format!("track-list/{index}/default")).as_deref() == Some("yes"),
      forced: read(&format!("track-list/{index}/forced")).as_deref() == Some("yes"),
      external: read(&format!("track-list/{index}/external")).as_deref() == Some("yes"),
    });
  }
  tracks
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::collections::HashMap;

  #[test]
  fn reads_track_list_property_by_property() {
    let values: HashMap<&str, &str> = HashMap::from([
      ("track-list/count", "3"),
      ("track-list/0/type", "video"),
      ("track-list/0/id", "1"),
      ("track-list/0/codec", "h264"),
      ("track-list/1/type", "audio"),
      ("track-list/1/id", "1"),
      ("track-list/1/lang", "eng"),
      ("track-list/1/codec", "ac3"),
      ("track-list/1/selected", "yes"),
      ("track-list/1/default", "yes"),
      ("track-list/2/type", "sub"),
      ("track-list/2/id", "2"),
      ("track-list/2/title", "Signs"),
      ("track-list/2/external", "yes"),
    ]);
    let tracks = read_tracks(|name| values.get(name).map(|s| (*s).to_string()));
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[1].id, 1);
    assert_eq!(tracks[1].track_type, TrackType::Audio);
    assert_eq!(tracks[1].lang, "eng");
    assert_eq!(tracks[1].codec, "ac3");
    assert!(tracks[1].selected);
    assert!(tracks[1].default);
    assert_eq!(tracks[2].id, 2);
    assert_eq!(tracks[2].track_type, TrackType::Sub);
    assert_eq!(tracks[2].title, "Signs");
    assert!(tracks[2].external);
    assert!(!tracks[2].selected);
  }

  #[test]
  fn empty_when_nothing_loaded() {
    assert!(read_tracks(|_| None).is_empty());
  }
}
