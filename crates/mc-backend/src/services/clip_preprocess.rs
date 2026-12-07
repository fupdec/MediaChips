//! Bit-exact port of the CLIP image preprocessing that `@xenova/transformers`
//! 2.17 runs in Node (`RawImage.read` → `CLIPFeatureExtractor.preprocess`):
//!
//! 1. `RawImage.read(path)` = `sharp(buf).rotate().raw()` — decoded 8-bit
//!    pixels with the EXIF orientation applied (greyscale JPEGs stay 1 channel);
//! 2. optional `image.crop([x0, y0, x1, y1])` per grid tile
//!    (`getGridTileCropBoxes`, an exact `sharp.extract`);
//! 3. `rgb()` → resize the shortest edge to 224 with
//!    `sharp.affine([W/w, 0, 0, H/h], { interpolator: 'bicubic' })` (libvips
//!    `vips_affine` + `vips_interpolate_bicubic`, fixed-point 12-bit path,
//!    black background outside the source) → `center_crop(224, 224)`
//!    (extract and/or black `extend`) → rescale + normalize → CHW `f32`.
//!
//! The libvips bicubic affine was verified pixel-identical to sharp in JS on
//! up- and down-scaling cases before this port.

use std::path::Path;

use crate::services::image_dims::read_exif_orientation;
use crate::services::visual_hash_compute::{decode_rgb, RgbImage};

/// Preprocessor parameters (`preprocessor_config.json` of the CLIP model).
#[derive(Clone, Debug)]
pub struct ClipPreprocessConfig {
    pub shortest_edge: u32,
    pub crop_width: u32,
    pub crop_height: u32,
    pub rescale_factor: f64,
    pub image_mean: [f64; 3],
    pub image_std: [f64; 3],
}

impl Default for ClipPreprocessConfig {
    fn default() -> Self {
        Self {
            shortest_edge: 224,
            crop_width: 224,
            crop_height: 224,
            rescale_factor: 0.00392156862745098,
            image_mean: [0.48145466, 0.4578275, 0.40821073],
            image_std: [0.26862954, 0.26130258, 0.27577711],
        }
    }
}

impl ClipPreprocessConfig {
    /// Read the fields the CLIP extractor uses, defaulting each to the
    /// `Xenova/clip-vit-base-patch32` value.
    pub fn from_json(v: &serde_json::Value) -> Self {
        let mut c = Self::default();
        if let Some(s) = v.pointer("/size/shortest_edge").and_then(|x| x.as_u64()) {
            c.shortest_edge = s as u32;
        }
        if let Some(w) = v.pointer("/crop_size/width").and_then(|x| x.as_u64()) {
            c.crop_width = w as u32;
        }
        if let Some(h) = v.pointer("/crop_size/height").and_then(|x| x.as_u64()) {
            c.crop_height = h as u32;
        }
        if let Some(r) = v.get("rescale_factor").and_then(|x| x.as_f64()) {
            c.rescale_factor = r;
        }
        let triple = |k: &str| -> Option<[f64; 3]> {
            let a = v.get(k)?.as_array()?;
            if a.len() != 3 {
                return None;
            }
            Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
        };
        if let Some(m) = triple("image_mean") {
            c.image_mean = m;
        }
        if let Some(s) = triple("image_std") {
            c.image_std = s;
        }
        c
    }
}

// ---------------------------------------------------------------------------
// RawImage.read
// ---------------------------------------------------------------------------

/// Apply an EXIF orientation (1..=8) to raw interleaved pixels, like sharp's
/// argument-less `.rotate()`.
fn apply_orientation(img: RgbImage, orientation: i64) -> RgbImage {
    if !(2..=8).contains(&orientation) {
        return img;
    }
    let (w, h, ch) = (img.width as usize, img.height as usize, img.channels as usize);
    let swap = orientation >= 5;
    let (ow, oh) = if swap { (h, w) } else { (w, h) };
    let mut out = vec![0u8; ow * oh * ch];
    for oy in 0..oh {
        for ox in 0..ow {
            // Source coordinate for each output pixel.
            let (sx, sy) = match orientation {
                2 => (w - 1 - ox, oy),
                3 => (w - 1 - ox, h - 1 - oy),
                4 => (ox, h - 1 - oy),
                5 => (oy, ox),
                6 => (oy, h - 1 - ox),
                7 => (w - 1 - oy, h - 1 - ox),
                8 => (w - 1 - oy, ox),
                _ => (ox, oy),
            };
            let s = (sy * w + sx) * ch;
            let d = (oy * ow + ox) * ch;
            out[d..d + ch].copy_from_slice(&img.data[s..s + ch]);
        }
    }
    RgbImage { width: ow as u32, height: oh as u32, channels: img.channels, data: out }
}

/// `RawImage.read(path)`.
pub fn read_raw_image(path: &Path) -> Result<RgbImage, String> {
    let img = decode_rgb(path)?;
    let orientation = std::fs::read(path).map(|b| read_exif_orientation(&b)).unwrap_or(1);
    Ok(apply_orientation(img, orientation))
}

// ---------------------------------------------------------------------------
// Grid tiles (`getGridTileCropBoxes` + `RawImage.crop`)
// ---------------------------------------------------------------------------

/// `getGridTileCropBoxes(width, height, cols, rows)` → inclusive `[x0, y0, x1, y1]`.
pub fn grid_tile_crop_boxes(width: u32, height: u32, cols: u32, rows: u32) -> Vec<[u32; 4]> {
    let mut boxes = Vec::new();
    if width == 0 || height == 0 || cols == 0 || rows == 0 {
        return boxes;
    }
    let tile_w = width / cols;
    let tile_h = height / rows;
    if tile_w == 0 || tile_h == 0 {
        return boxes;
    }
    for row in 0..rows {
        for col in 0..cols {
            let x0 = col * tile_w;
            let y0 = row * tile_h;
            let x1 = if col == cols - 1 { width - 1 } else { x0 + tile_w - 1 };
            let y1 = if row == rows - 1 { height - 1 } else { y0 + tile_h - 1 };
            boxes.push([x0, y0, x1, y1]);
        }
    }
    boxes
}

/// `RawImage.crop([x_min, y_min, x_max, y_max])` (clamped, inclusive bounds).
pub fn crop(img: &RgbImage, b: [u32; 4]) -> RgbImage {
    let x_min = b[0];
    let y_min = b[1];
    let x_max = b[2].min(img.width.saturating_sub(1));
    let y_max = b[3].min(img.height.saturating_sub(1));
    let cw = (x_max - x_min + 1) as usize;
    let chh = (y_max - y_min + 1) as usize;
    let ch = img.channels as usize;
    let stride = img.width as usize * ch;
    let mut data = Vec::with_capacity(cw * chh * ch);
    for y in 0..chh {
        let start = (y_min as usize + y) * stride + x_min as usize * ch;
        data.extend_from_slice(&img.data[start..start + cw * ch]);
    }
    RgbImage { width: cw as u32, height: chh as u32, channels: img.channels, data }
}

// ---------------------------------------------------------------------------
// preprocess
// ---------------------------------------------------------------------------

/// `RawImage.rgb()`: grey → replicated, RGBA → alpha dropped.
fn to_rgb(img: &RgbImage) -> RgbImage {
    match img.channels {
        3 => RgbImage { width: img.width, height: img.height, channels: 3, data: img.data.clone() },
        1 => RgbImage {
            width: img.width,
            height: img.height,
            channels: 3,
            data: img.data.iter().flat_map(|&v| [v, v, v]).collect(),
        },
        n => {
            let n = n as usize;
            RgbImage {
                width: img.width,
                height: img.height,
                channels: 3,
                data: img.data.chunks_exact(n).flat_map(|p| [p[0], p[1], p[2]]).collect(),
            }
        }
    }
}

/// `Math.floor(Number(x.toFixed(2)))`. Exact 2-decimal ties of a double can only
/// be at `.125/.375/.625/.875`, which never round across an integer, so Rust's
/// exact formatting gives the same floor as JS `toFixed` (round half up).
fn floor_to_fixed2(x: f64) -> u32 {
    let s = format!("{x:.2}");
    s.parse::<f64>().unwrap_or(x).floor().max(0.0) as u32
}

/// `get_resize_output_image_size` for `{ shortest_edge }` (no longest edge).
pub fn resize_output_size(w: u32, h: u32, shortest_edge: u32) -> (u32, u32) {
    let se = shortest_edge as f64;
    let f = (se / w as f64).max(se / h as f64);
    (floor_to_fixed2(w as f64 * f), floor_to_fixed2(h as f64 * f))
}

/// libvips `vips_bicubic_matrixi` table (`VIPS_TRANSFORM_SCALE` = 64 steps,
/// `VIPS_INTERPOLATE_SCALE` = 4096), built from the `float` Catmull-Rom weights.
fn bicubic_matrix() -> &'static [[i32; 4]; 65] {
    static M: std::sync::OnceLock<[[i32; 4]; 65]> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        let mut m = [[0i32; 4]; 65];
        for (x, row) in m.iter_mut().enumerate() {
            // `calculate_coefficients_catmull` in float, widened like JS (f64 math
            // on an f32 input reproduces the C float/double promotion exactly for
            // these dyadic inputs).
            let xx = (x as f32 / 64.0) as f64;
            let cr1 = 1.0 - xx;
            let cr2 = -0.5 * xx;
            let cr3 = cr1 * cr2;
            let cone = cr1 * cr3;
            let cfou = xx * cr3;
            let cr4 = cfou - cone;
            let ctwo = cr1 - cone + cr4;
            let cthr = xx - cfou - cr4;
            *row = [cone, ctwo, cthr, cfou].map(|v| (v * 4096.0).trunc() as i32);
        }
        m
    })
}

#[inline]
fn rnd12(v: i32) -> i32 {
    (v + 2048) >> 12
}

/// `sharp(raw).affine([W/w, 0, 0, H/h], { interpolator: 'bicubic' })`: libvips
/// fixed-point bicubic with a black (`background`) border.
pub fn affine_bicubic(img: &RgbImage, target_w: u32, target_h: u32) -> RgbImage {
    let (w, h, ch) = (img.width as i64, img.height as i64, img.channels as usize);
    let sx = target_w as f64 / w as f64;
    let sy = target_h as f64 / h as f64;
    let det = sx * sy;
    let tmp = 1.0 / det;
    let ia = tmp * sy;
    let id = tmp * sx;
    let ow = (sx * w as f64 + 0.5).trunc() as usize;
    let oh = (sy * h as f64 + 0.5).trunc() as usize;
    let mi = bicubic_matrix();
    let px = |x: i64, y: i64, c: usize| -> i32 {
        if x < 0 || y < 0 || x >= w || y >= h {
            0
        } else {
            img.data[((y * w + x) as usize) * ch + c] as i32
        }
    };
    let mut out = vec![0u8; ow * oh * ch];
    for y in 0..oh {
        // `ix = ia*0 + 0*y - odx(-1) + window_offset(1)`, likewise `iy`.
        let mut ix = ia * 0.0 + 0.0 * y as f64;
        let mut iy = 0.0 * 0.0 + id * y as f64;
        ix -= -1.0;
        iy -= -1.0;
        ix += 1.0;
        iy += 1.0;
        for x in 0..ow {
            let sxx = (ix * 128.0).trunc() as i64;
            let syy = (iy * 128.0).trunc() as i64;
            let tx = (((sxx & 127) + 1) >> 1) as usize;
            let ty = (((syy & 127) + 1) >> 1) as usize;
            let ixi = ix.trunc() as i64;
            let iyi = iy.trunc() as i64;
            let cx = &mi[tx];
            let cy = &mi[ty];
            for c in 0..ch {
                let mut r = [0i32; 4];
                for (j, rj) in r.iter_mut().enumerate() {
                    let yy = iyi - 1 + j as i64 - 2;
                    let mut s = 0i32;
                    for (i, cxi) in cx.iter().enumerate() {
                        s += cxi * px(ixi - 1 + i as i64 - 2, yy, c);
                    }
                    *rj = rnd12(s);
                }
                let v = rnd12(cy[0] * r[0] + cy[1] * r[1] + cy[2] * r[2] + cy[3] * r[3]);
                out[(y * ow + x) * ch + c] = v.clamp(0, 255) as u8;
            }
            ix += ia;
            iy += 0.0;
        }
    }
    RgbImage { width: ow as u32, height: oh as u32, channels: img.channels, data: out }
}

/// `RawImage.center_crop(cw, ch)`: extract, black `extend`, or extend+extract.
pub fn center_crop(img: &RgbImage, cw: u32, chh: u32) -> RgbImage {
    if img.width == cw && img.height == chh {
        return RgbImage { width: cw, height: chh, channels: img.channels, data: img.data.clone() };
    }
    let wo = (img.width as f64 - cw as f64) / 2.0;
    let ho = (img.height as f64 - chh as f64) / 2.0;
    // Unified form of the three sharp branches: output (x, y) reads source
    // (x + extract - pad); outside the source is the black extend background.
    let (pad_l, ext_x) = if wo < 0.0 { ((-wo).floor() as i64, 0i64) } else { (0, wo.floor() as i64) };
    let (pad_t, ext_y) = if ho < 0.0 { ((-ho).floor() as i64, 0i64) } else { (0, ho.floor() as i64) };
    let ch = img.channels as usize;
    let (w, h) = (img.width as i64, img.height as i64);
    let mut out = vec![0u8; cw as usize * chh as usize * ch];
    for y in 0..chh as i64 {
        let sy = y + ext_y - pad_t;
        if sy < 0 || sy >= h {
            continue;
        }
        for x in 0..cw as i64 {
            let sx = x + ext_x - pad_l;
            if sx < 0 || sx >= w {
                continue;
            }
            let s = ((sy * w + sx) as usize) * ch;
            let d = ((y * cw as i64 + x) as usize) * ch;
            out[d..d + ch].copy_from_slice(&img.data[s..s + ch]);
        }
    }
    RgbImage { width: cw, height: chh, channels: img.channels, data: out }
}

/// Full `processor(image)` → `pixel_values` data (`[1, 3, H, W]`, CHW f32).
pub fn preprocess(img: &RgbImage, cfg: &ClipPreprocessConfig) -> (Vec<f32>, [i64; 4]) {
    let rgb = to_rgb(img);
    let (tw, th) = resize_output_size(rgb.width, rgb.height, cfg.shortest_edge);
    let resized = affine_bicubic(&rgb, tw, th);
    let cropped = center_crop(&resized, cfg.crop_width, cfg.crop_height);
    let (w, h) = (cropped.width as usize, cropped.height as usize);
    let mut out = vec![0f32; 3 * w * h];
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let v = cropped.data[(y * w + x) * 3 + c] as f32;
                // `pixelData[i] = rescale_factor * pixelData[i]` (Float32Array store)
                let p = (cfg.rescale_factor * v as f64) as f32;
                // `(p - mean[c]) / std[c]` in double, stored as float
                let n = ((p as f64 - cfg.image_mean[c]) / cfg.image_std[c]) as f32;
                out[c * w * h + y * w + x] = n;
            }
        }
    }
    (out, [1, 3, h as i64, w as i64])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_sizes() {
        assert_eq!(resize_output_size(213, 120, 224), (397, 224));
        assert_eq!(resize_output_size(320, 180, 224), (398, 224));
        assert_eq!(resize_output_size(224, 224, 224), (224, 224));
    }

    #[test]
    fn boxes_cover_image() {
        let b = grid_tile_crop_boxes(640, 362, 3, 3);
        assert_eq!(b.len(), 9);
        assert_eq!(b[0], [0, 0, 212, 119]);
        assert_eq!(b[8], [426, 240, 639, 361]);
    }
}
