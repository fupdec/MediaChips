//! Visual-hash computation — a faithful port of `computeGridVisualFingerprint`
//! (`api/services/visualHash.ts`): whole-grid aHash + 3×3 tile aHashes of a
//! video contact-sheet JPEG.
//!
//! Node runs every aHash through sharp/libvips as
//! `resize(8, 8, { fit: 'fill', kernel: 'nearest' }).greyscale().raw()` and
//! thresholds the 64 grey samples against their mean. To reproduce the hashes
//! bit-for-bit this module reimplements, on decoded RGB pixels:
//!
//! * the libvips 8.18 `vips_resize` nearest pipeline (integer `vips_subsample`
//!   when the shrink is ≥ 2× the gap, then the residual `vips_reducev` /
//!   `vips_reduceh` with a 1-point mask, centre-sampled with libvips' exact
//!   `hoffset` and `(int) X` truncation), which selects one source pixel per
//!   output pixel per axis; and
//! * the libvips sRGB → B_W colourspace path (`vips_v2Y_8` linearising LUT,
//!   Rec.709 luminance in `float`, and the interpolated `vips_Y2v_8` gamma LUT
//!   rounded with `rintf`).
//!
//! Nearest sampling and greyscale are both per-pixel point operations, so the
//! order sharp applies them in (and its alpha premultiply, a no-op for the
//! opaque alpha `ensureAlpha` adds) does not change the result.

use std::path::Path;
use std::sync::OnceLock;

use crate::services::visual_hash::bits_to_hex;

/// `VIDEO_GRID_SPRITE` cols/rows (shared/videoPreview.ts).
pub const GRID_COLS: u32 = 3;
pub const GRID_ROWS: u32 = 3;

const AHASH_SIZE: u32 = 8;
/// `vips_resize` default `gap`.
const RESIZE_GAP: f64 = 2.0;

/// `VIPS_ROUND_UINT`.
fn round_uint(v: f64) -> i64 {
    (v + 0.5) as i64
}

/// Source indices (0-based, within `len`) libvips' nearest `vips_resize`
/// picks along one axis when sharp asks for `target` output pixels.
///
/// sharp: `shrink = len / target`, `vips_resize(scale = 1 / shrink)`.
pub fn nearest_axis_indices(len: u32, target: u32) -> Vec<u32> {
    if len == 0 || target == 0 {
        return Vec::new();
    }
    let shrink = len as f64 / target as f64;
    let mut scale = 1.0 / shrink;
    let mut cur_len = len as i64;
    let mut step: i64 = 1;

    // vips_resize, kernel nearest, gap >= 1.
    let target_px = round_uint(len as f64 * scale);
    let int_shrink = if target_px > 0 {
        ((len as f64 / target_px as f64 / RESIZE_GAP).floor() as i64).max(1)
    } else {
        1
    };
    if int_shrink > 1 {
        // vips_subsample: output pixel x reads input x * xfac.
        cur_len = len as i64 / int_shrink;
        step = int_shrink;
        scale *= int_shrink as f64;
    }
    scale = scale.max(1.0 / cur_len as f64);

    let sub: Vec<i64> = if scale < 1.0 {
        // vips_reduceh / vips_reducev, nearest (no shrinkh/v, 1-point mask,
        // embed offset 0, EXTEND_COPY at the right edge).
        let r = 1.0 / scale;
        let width = round_uint(cur_len as f64 / r);
        let extra = width as f64 * r - cur_len as f64;
        let offset = (1.0 + extra) / 2.0 - 1.0;
        let mut x = 0.5 * r - 0.5 - offset;
        let mut out = Vec::with_capacity(width.max(0) as usize);
        for _ in 0..width.max(0) {
            let ix = (x as i64).clamp(0, cur_len - 1);
            out.push(ix);
            x += r;
        }
        out
    } else if scale == 1.0 {
        (0..cur_len).collect()
    } else {
        // Upsizing (axis shorter than 8 px) never happens for grid tiles; fall
        // back to a plain nearest map so the call still yields `target` samples.
        (0..target as i64)
            .map(|i| ((i as f64 + 0.5) * cur_len as f64 / target as f64) as i64)
            .map(|i| i.clamp(0, cur_len - 1))
            .collect()
    };
    sub.into_iter().map(|i| (i * step) as u32).collect()
}

struct GreyTables {
    /// `vips_v2Y_8`: sRGB 8-bit → linear float.
    v2y: [f32; 256],
    /// `vips_Y2v_8` (+1 duplicated tail entry for interpolation).
    y2v: [i32; 257],
}

/// `calcul_tables(256, vips_Y2v_8, vips_v2Y_8)`.
fn grey_tables() -> &'static GreyTables {
    static T: OnceLock<GreyTables> = OnceLock::new();
    T.get_or_init(|| {
        let mut y2v = [0i32; 257];
        let mut v2y = [0f32; 256];
        for i in 0..256 {
            let f = i as f32 / 255.0f32;
            let v = if (f as f64) <= 0.0031308 {
                12.92f32 * f
            } else {
                (1.0f32 + 0.055f32) * f.powf(1.0f32 / 2.4f32) - 0.055f32
            };
            y2v[i] = (255.0f32 * v).round_ties_even() as i32;
        }
        y2v[256] = y2v[255];
        for i in 0..256 {
            let f = i as f32 / 255.0f32;
            v2y[i] = if (f as f64) <= 0.04045 {
                f / 12.92f32
            } else {
                ((f + 0.055f32) / (1.0f32 + 0.055f32)).powf(2.4f32)
            };
        }
        GreyTables { v2y, y2v }
    })
}

/// libvips `sRGB2scRGB` + `scRGB2BW` for one 8-bit pixel.
pub fn srgb_to_grey(r: u8, g: u8, b: u8) -> u8 {
    let t = grey_tables();
    let (rf, gf, bf) = (t.v2y[r as usize], t.v2y[g as usize], t.v2y[b as usize]);
    let y = 0.2126f32 * rf + 0.7152f32 * gf + 0.0722f32 * bf;
    if y.is_nan() {
        return 0;
    }
    let mut yf = y * 255.0f32;
    yf = yf.clamp(0.0, 255.0);
    let yi = yf as i32 as usize;
    let lo = t.y2v[yi] as f32;
    let hi = t.y2v[yi + 1] as f32;
    let v = lo + (hi - lo) * (yf - yi as f32);
    v.round_ties_even().clamp(0.0, 255.0) as u8
}

/// A decoded 8-bit image: 3 interleaved RGB channels, or 1 grey channel for a
/// greyscale JPEG (libvips keeps those B_W, so `greyscale()` is a no-op).
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub data: Vec<u8>,
}

/// Grey samples of the 8×8 nearest-resized region `(left, top, w, h)`.
fn grey_samples(img: &RgbImage, left: u32, top: u32, w: u32, h: u32) -> Vec<u8> {
    let xs = nearest_axis_indices(w, AHASH_SIZE);
    let ys = nearest_axis_indices(h, AHASH_SIZE);
    let ch = img.channels as usize;
    let stride = img.width as usize * ch;
    let mut out = Vec::with_capacity(xs.len() * ys.len());
    for &y in &ys {
        let row = (top + y) as usize * stride;
        for &x in &xs {
            let p = row + (left + x) as usize * ch;
            out.push(if ch == 1 {
                img.data[p]
            } else {
                srgb_to_grey(img.data[p], img.data[p + 1], img.data[p + 2])
            });
        }
    }
    out
}

/// `averageHashFromLumaValues` + `bitsToHex`.
fn ahash_hex(values: &[u8]) -> String {
    if values.is_empty() {
        return bits_to_hex("");
    }
    let sum: f64 = values.iter().map(|&v| v as f64).sum();
    let avg = sum / values.len() as f64;
    let bits: String = values
        .iter()
        .map(|&v| if v as f64 >= avg { '1' } else { '0' })
        .collect();
    bits_to_hex(&bits)
}

/// `computeGridVisualFingerprint` on already-decoded pixels.
pub fn grid_fingerprint_from_rgb(img: &RgbImage, cols: u32, rows: u32) -> (String, Vec<String>) {
    let hash = ahash_hex(&grey_samples(img, 0, 0, img.width, img.height));
    let tile_w = img.width / cols;
    let tile_h = img.height / rows;
    let mut tiles = Vec::with_capacity((cols * rows) as usize);
    for row in 0..rows {
        for col in 0..cols {
            tiles.push(ahash_hex(&grey_samples(img, col * tile_w, row * tile_h, tile_w, tile_h)));
        }
    }
    (hash, tiles)
}

/// Decode a JPEG with mozjpeg (the libjpeg-turbo fork sharp's libvips links:
/// ISLOW IDCT + fancy upsampling, so pixels match sharp bit-for-bit).
fn decode_jpeg_mozjpeg(bytes: &[u8]) -> Result<RgbImage, String> {
    let run = || -> std::io::Result<RgbImage> {
        let d = mozjpeg::Decompress::new_mem(bytes)?;
        let grey = matches!(d.color_space(), mozjpeg::ColorSpace::JCS_GRAYSCALE);
        let mut started = if grey { d.grayscale()? } else { d.rgb()? };
        let (width, height) = (started.width() as u32, started.height() as u32);
        let data = started.read_scanlines::<u8>()?;
        started.finish()?;
        Ok(RgbImage { width, height, channels: if grey { 1 } else { 3 }, data })
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .map_err(|_| "JPEG decode failed".to_string())?
        .map_err(|e| e.to_string())
}

/// Decode an image file to 8-bit pixels (EXIF orientation is not applied:
/// sharp does not auto-rotate without `.rotate()`). JPEGs go through mozjpeg;
/// anything else through the `image` crate.
pub fn decode_rgb(path: &Path) -> Result<RgbImage, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return decode_jpeg_mozjpeg(&bytes);
    }
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let rgb = img.to_rgb8();
    Ok(RgbImage {
        width: rgb.width(),
        height: rgb.height(),
        channels: 3,
        data: rgb.into_raw(),
    })
}

/// `computeGridVisualFingerprint(gridPath)` with the default 3×3 sprite.
pub fn compute_grid_visual_fingerprint(path: &Path) -> Result<(String, Vec<String>), String> {
    let img = decode_rgb(path)?;
    if img.width == 0 || img.height == 0 {
        return Err("Empty image".to_string());
    }
    Ok(grid_fingerprint_from_rgb(&img, GRID_COLS, GRID_ROWS))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Differential hook: `MC_VH_MODE=grey` dumps the grey value of every
    /// 24-bit colour (r-major) to `MC_VH_OUT`; `MC_VH_MODE=axis` dumps
    /// `nearest_axis_indices(n, 8)` for n in 1..=4096; `MC_VH_MODE=files` reads
    /// paths (one per line) from `MC_VH_IN` and writes `hash tiles` lines;
    /// `MC_VH_MODE=raw` writes decoded RGB of the single `MC_VH_IN` file.
    #[test]
    #[ignore]
    fn vh_dump() {
        let (Ok(mode), Ok(out)) = (std::env::var("MC_VH_MODE"), std::env::var("MC_VH_OUT")) else {
            return;
        };
        match mode.as_str() {
            "grey" => {
                let mut buf = Vec::with_capacity(1 << 24);
                for r in 0..=255u8 {
                    for g in 0..=255u8 {
                        for b in 0..=255u8 {
                            buf.push(srgb_to_grey(r, g, b));
                        }
                    }
                }
                std::fs::write(out, buf).unwrap();
            }
            "axis" => {
                let mut s = String::new();
                for n in 1..=4096u32 {
                    let v: Vec<String> = nearest_axis_indices(n, 8).iter().map(|i| i.to_string()).collect();
                    s.push_str(&v.join(","));
                    s.push('\n');
                }
                std::fs::write(out, s).unwrap();
            }
            "files" => {
                let inp = std::fs::read_to_string(std::env::var("MC_VH_IN").unwrap()).unwrap();
                let mut s = String::new();
                for line in inp.lines().filter(|l| !l.is_empty()) {
                    match compute_grid_visual_fingerprint(Path::new(line)) {
                        Ok((h, t)) => s.push_str(&format!("{} {}\n", h, t.join(":"))),
                        Err(e) => s.push_str(&format!("ERR {e}\n")),
                    }
                }
                std::fs::write(out, s).unwrap();
            }
            "raw" => {
                let img = decode_rgb(Path::new(&std::env::var("MC_VH_IN").unwrap())).unwrap();
                std::fs::write(out, img.data).unwrap();
            }
            _ => {}
        }
    }
}

/// `computeAHashHex(imagePath)`: 8x8 nearest-sampled grey average hash of the
/// whole image (used to spot the same tag photo twice).
pub fn compute_ahash_hex(path: &Path) -> Result<String, String> {
    let img = decode_rgb(path)?;
    Ok(ahash_hex(&grey_samples(&img, 0, 0, img.width, img.height)))
}
