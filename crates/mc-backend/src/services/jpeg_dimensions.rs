//! Port of `api/services/jpegDimensions.ts`.
//!
//! Width/height from a JPEG frame header without decoding the pixels — a few
//! reads instead of an `image` crate decode. Callers fall back to a full decode
//! when this returns `None`.

/// Start-of-frame markers carry the dimensions; C4 (DHT), C8 (JPG) and CC (DAC) do not.
fn is_start_of_frame(marker: u8) -> bool {
  (0xc0..=0xcf).contains(&marker) && marker != 0xc4 && marker != 0xc8 && marker != 0xcc
}

/// Frame headers of generated thumbs and most photos sit well inside this.
const HEAD_BYTES: usize = 64 * 1024;

pub fn parse_jpeg_dimensions_from_buffer(buffer: &[u8]) -> Option<(u32, u32)> {
  if buffer.len() < 4 || buffer[0] != 0xff || buffer[1] != 0xd8 {
    return None;
  }
  let mut offset = 2usize;
  while offset + 9 <= buffer.len() {
    if buffer[offset] != 0xff {
      return None;
    }
    let marker = buffer[offset + 1];
    if marker == 0xff {
      offset += 1;
      continue;
    }
    if marker == 0xd9 || marker == 0xda {
      return None;
    }
    let length = u16::from_be_bytes([buffer[offset + 2], buffer[offset + 3]]) as usize;
    if length < 2 {
      return None;
    }
    if is_start_of_frame(marker) {
      let height = u16::from_be_bytes([buffer[offset + 5], buffer[offset + 6]]) as u32;
      let width = u16::from_be_bytes([buffer[offset + 7], buffer[offset + 8]]) as u32;
      return if width > 0 && height > 0 {
        Some((width, height))
      } else {
        None
      };
    }
    offset += 2 + length;
  }
  None
}

/// One read of the file head, parsed in memory. A frame header beyond
/// [`HEAD_BYTES`] (huge EXIF/ICC) yields `None`.
pub fn read_jpeg_dimensions(file_path: &str) -> Option<(u32, u32)> {
  use std::io::Read;
  let mut file = std::fs::File::open(file_path).ok()?;
  let mut head = vec![0u8; HEAD_BYTES];
  let n = file.read(&mut head).ok()?;
  parse_jpeg_dimensions_from_buffer(&head[..n])
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Minimal SOF0 JPEG: SOI + SOF0 (8x8) + EOI. Enough for the header parser.
  fn tiny_sof0_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8]; // SOI
    out.extend_from_slice(&[
      0xff, 0xc0, // SOF0
      0x00, 0x0b, // length
      0x08, // precision
    ]);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&[
      0x01, // components
      0x01, 0x11, 0x00, // Y component
      0xff, 0xd9, // EOI
    ]);
    out
  }

  #[test]
  fn parses_sof0_dimensions() {
    let jpeg = tiny_sof0_jpeg(569, 320);
    assert_eq!(parse_jpeg_dimensions_from_buffer(&jpeg), Some((569, 320)));
  }

  #[test]
  fn rejects_non_jpeg() {
    assert_eq!(parse_jpeg_dimensions_from_buffer(b"\x89PNG"), None);
    assert_eq!(parse_jpeg_dimensions_from_buffer(b""), None);
  }

  #[test]
  fn read_jpeg_dimensions_from_temp_file() {
    let dir = std::env::temp_dir().join(format!("mc-jpeg-dims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("thumb.jpg");
    std::fs::write(&path, tiny_sof0_jpeg(480, 270)).unwrap();
    assert_eq!(
      read_jpeg_dimensions(path.to_str().unwrap()),
      Some((480, 270))
    );
    let _ = std::fs::remove_dir_all(&dir);
  }
}
