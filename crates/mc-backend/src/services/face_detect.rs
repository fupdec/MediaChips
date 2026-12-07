//! Faces F2: `faceRaster.ts` / `faceTensorPrep.ts` / `faceScrfdDecode.ts` /
//! `faceScrfdPostprocess.ts` / `faceBoxQuality.ts` / `faceAlign(Math).ts` /
//! `faceEmbedRuntime.ts` / `faceGender(Warp).ts` / `faceFrameExtract.ts` /
//! `faceDetector.ts` `detectMedia` / `faceDetectOrchestrate.ts`
//! `iterateFaceDetection`.
//!
//! Raster decode/resize uses the crate `image` instead of sharp/libvips, so
//! SCRFD inputs (and therefore boxes / scores / embeddings) are close but not
//! bit-identical to Node: parity is checked with tolerances.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use image::imageops::FilterType;
use image::RgbaImage;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::{faces, media, media_types, settings};
use crate::services::clip_runtime::OrtModel;
use crate::services::face_crops::{
    cleanup_dir, compute_padded_square_crop_rect, make_temp_dir_with_prefix, purge_other_media_face_crops,
    write_crop_jpeg, CROP_PADDING, FACE_CROPS_RELATIVE_ROOT, FACE_CROP_FRAME_WIDTH,
};
use crate::services::face_models::{self, FaceModelKind};
use crate::services::face_recognition::{self as fr, FaceMatchContext};
use crate::services::face_scoring::{embedding_to_json, l2_normalize_f32, parse_enrollment_refs, Embedding};
use crate::validation::js_to_number;

pub const SCRFD_DEFAULT_MIN_SCORE: f64 = 0.5;
pub const SCRFD_DEFAULT_IOU: f64 = 0.4;
pub const SCRFD_DEFAULT_MAX_FACES: usize = 20;
const DET_INPUT_SIZE: u32 = 640;
const EMBED_INPUT_SIZE: u32 = 112;
const GENDER_INPUT_SIZE: u32 = 96;
const LANDMARK_INPUT_SIZE: u32 = 192;
pub const GENDER_MIN_CONFIDENCE: f64 = 0.6;

fn jnum(f: f64) -> Value {
    serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct FaceBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl FaceBox {
    pub fn to_json(&self) -> Value {
        json!({"x": jnum(self.x), "y": jnum(self.y), "width": jnum(self.width), "height": jnum(self.height)})
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug)]
pub struct Detection {
    pub score: f64,
    pub bbox: FaceBox,
    pub kps: Option<Vec<Pt>>,
}

fn kps_json(kps: &Option<Vec<Pt>>) -> Value {
    match kps {
        None => Value::Null,
        Some(points) => Value::Array(points.iter().map(|p| json!({"x": jnum(p.x), "y": jnum(p.y)})).collect()),
    }
}

// ---------------------------------------------------------------------------
// Raster (sharp → crate image)
// ---------------------------------------------------------------------------

/// `readFaceRaster(path)`: EXIF-rotated RGBA.
pub fn read_face_raster(path: &Path) -> Result<RgbaImage, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let orientation = crate::services::image_dims::read_exif_orientation(&bytes);
    Ok(crate::services::image_thumbs_generation::apply_orientation(img, orientation).to_rgba8())
}

/// `readFaceRasterSize(path)`: rotated dimensions.
pub fn read_face_raster_size(path: &Path) -> Result<(u32, u32), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let orientation = crate::services::image_dims::read_exif_orientation(&bytes);
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let (w, h) = match reader.into_dimensions() {
        Ok(d) => d,
        Err(_) => {
            let img = read_face_raster(path)?;
            return Ok(img.dimensions());
        }
    };
    if (5..=8).contains(&orientation) {
        Ok((h, w))
    } else {
        Ok((w, h))
    }
}

/// `containFaceRaster(path, size)`: rotate → contain on black.
fn contain_face_raster(path: &Path, size: u32) -> Result<RgbaImage, String> {
    let img = read_face_raster(path)?;
    let (w, h) = img.dimensions();
    let scale = (size as f64 / w.max(1) as f64).min(size as f64 / h.max(1) as f64);
    let nw = ((w as f64 * scale).round() as u32).clamp(1, size);
    let nh = ((h as f64 * scale).round() as u32).clamp(1, size);
    let resized = image::imageops::resize(&img, nw, nh, FilterType::Lanczos3);
    let mut out = RgbaImage::from_pixel(size, size, image::Rgba([0, 0, 0, 255]));
    let left = (size - nw) / 2;
    let top = (size - nh) / 2;
    image::imageops::overlay(&mut out, &resized, left as i64, top as i64);
    Ok(out)
}

#[inline]
fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    img.get_pixel(x, y).0
}

/// `getPixelColor(image, x, y)`: clamp + floor.
fn pixel_color(img: &RgbaImage, x: f64, y: f64) -> [u8; 4] {
    let (w, h) = img.dimensions();
    let ix = x.floor().clamp(0.0, (w as f64 - 1.0).max(0.0)) as u32;
    let iy = y.floor().clamp(0.0, (h as f64 - 1.0).max(0.0)) as u32;
    px(img, ix, iy)
}

// ---------------------------------------------------------------------------
// Box quality (faceBoxQuality.ts / faceDetectorMath.ts)
// ---------------------------------------------------------------------------

pub struct QualityGates {
    pub max_skin_ratio: f64,
    pub min_upper_dark_ratio: f64,
    pub max_area_ratio: f64,
    pub min_luma_std: f64,
    pub apply_skin_filter: bool,
}

pub fn quality_gates_for_score(min_score: f64) -> QualityGates {
    let t = ((min_score - 0.55) / 0.2).max(0.0).min(1.0);
    QualityGates {
        max_skin_ratio: 0.95 - t * 0.12,
        min_upper_dark_ratio: 0.02 + t * 0.03,
        max_area_ratio: 0.5 - t * 0.15,
        min_luma_std: 12.0 + t * 3.0,
        apply_skin_filter: min_score >= 0.7,
    }
}

fn is_likely_skin_pixel(r: f64, g: f64, b: f64) -> bool {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    r > 60.0 && g > 30.0 && b > 15.0 && r >= g && r > b && r - g >= 8.0 && max - min >= 12.0
}

fn box_bounds(img: &RgbaImage, b: &FaceBox) -> (f64, f64, f64, f64) {
    let (w, h) = img.dimensions();
    let left = b.x.floor().max(0.0);
    let top = b.y.floor().max(0.0);
    let right = (w as f64).min((b.x + b.width).ceil());
    let bottom = (h as f64).min((b.y + b.height).ceil());
    (left, top, right, bottom)
}

/// `boxLooksLikeFace(image, box, minScore)`.
pub fn box_looks_like_face(img: &RgbaImage, b: &FaceBox, min_score: f64) -> bool {
    let gates = quality_gates_for_score(min_score);
    let (left, top, right, bottom) = box_bounds(img, b);
    let w = right - left;
    let h = bottom - top;
    if w < 8.0 || h < 8.0 {
        return false;
    }
    let step_x = (w / 28.0).floor().max(1.0);
    let step_y = (h / 28.0).floor().max(1.0);
    let mid_y = top + h * 0.5;
    let upper_limit = top + h * 0.4;
    let mut count = 0f64;
    let mut sum = 0f64;
    let mut sum_sq = 0f64;
    let mut skin = 0f64;
    let mut upper_dark = 0f64;
    let mut upper_sum = 0f64;
    let mut upper_count = 0f64;
    let mut lower_sum = 0f64;
    let mut lower_count = 0f64;
    let mut y = top;
    while y < bottom {
        let mut x = left;
        while x < right {
            let p = pixel_color(img, x, y);
            let (r, g, bl) = (p[0] as f64, p[1] as f64, p[2] as f64);
            let luma = 0.299 * r + 0.587 * g + 0.114 * bl;
            count += 1.0;
            sum += luma;
            sum_sq += luma * luma;
            if y < mid_y {
                upper_sum += luma;
                upper_count += 1.0;
            } else {
                lower_sum += luma;
                lower_count += 1.0;
            }
            if y < upper_limit && luma < 90.0 {
                upper_dark += 1.0;
            }
            if is_likely_skin_pixel(r, g, bl) {
                skin += 1.0;
            }
            x += step_x;
        }
        y += step_y;
    }
    if count < 16.0 {
        return false;
    }
    let mean = sum / count;
    let variance = (sum_sq / count - mean * mean).max(0.0);
    let std = variance.sqrt();
    if std < gates.min_luma_std {
        return false;
    }
    if !gates.apply_skin_filter {
        return true;
    }
    let skin_ratio = skin / count;
    let upper_dark_ratio = upper_dark / (count * 0.4).ceil().max(1.0);
    if skin_ratio >= gates.max_skin_ratio && upper_dark_ratio < gates.min_upper_dark_ratio * 2.0 {
        return false;
    }
    if skin_ratio >= 0.92 {
        return false;
    }
    if upper_dark_ratio < gates.min_upper_dark_ratio && skin_ratio >= 0.55 {
        return false;
    }
    if upper_count > 0.0 && lower_count > 0.0 {
        let upper_mean = upper_sum / upper_count;
        let lower_mean = lower_sum / lower_count;
        if (upper_mean - lower_mean).abs() < 5.0 && std < 24.0 && skin_ratio >= 0.5 {
            return false;
        }
    }
    true
}

/// `estimateBlurVariance(image, box)`: Laplacian variance on luma.
pub fn estimate_blur_variance(img: &RgbaImage, b: &FaceBox) -> f64 {
    let (iw, _) = img.dimensions();
    let data = img.as_raw();
    let (left, top, right, bottom) = box_bounds(img, b);
    let w = right - left;
    let h = bottom - top;
    if w < 8.0 || h < 8.0 {
        return 0.0;
    }
    let step_x = (w / 32.0).floor().max(1.0);
    let step_y = (h / 32.0).floor().max(1.0);
    let luma_at = |x: f64, y: f64| -> f64 {
        let idx = ((y as usize) * iw as usize + x as usize) * 4;
        0.299 * data[idx] as f64 + 0.587 * data[idx + 1] as f64 + 0.114 * data[idx + 2] as f64
    };
    let mut values: Vec<f64> = Vec::new();
    let mut y = top + step_y;
    while y < bottom - step_y {
        let mut x = left + step_x;
        while x < right - step_x {
            let c = luma_at(x, y);
            let lap = luma_at(x - step_x, y) + luma_at(x + step_x, y) + luma_at(x, y - step_y) + luma_at(x, y + step_y)
                - 4.0 * c;
            values.push(lap);
            x += step_x;
        }
        y += step_y;
    }
    if values.len() < 4 {
        return 0.0;
    }
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n
}

/// `assessMatchability(...)`.ok
pub fn assess_matchability(score: f64, b: &FaceBox, frame_w: f64, frame_h: f64, blur: f64) -> bool {
    if !(score >= 0.55) {
        return false;
    }
    let min_side = b.width.min(b.height);
    let frame_min = frame_w.min(frame_h);
    if min_side < 56.0 && min_side < frame_min * 0.045 {
        return false;
    }
    if blur.is_finite() && blur < 18.0 {
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// SCRFD
// ---------------------------------------------------------------------------

fn compute_scrfd_letterbox_size(w: u32, h: u32) -> (u32, u32, f64) {
    let size = DET_INPUT_SIZE as f64;
    let im_ratio = h as f64 / (w.max(1) as f64);
    let (nw, nh) = if im_ratio > 1.0 {
        (((size / im_ratio).round()).max(1.0), size)
    } else {
        (size, ((size * im_ratio).round()).max(1.0))
    };
    let det_scale = nh / (h.max(1) as f64);
    (nw as u32, nh as u32, det_scale)
}

/// `packLetterboxedRgbaToNchw(...)`: zero padding, image at the top-left.
fn pack_letterboxed(img: &RgbaImage, size: u32, mean: f64, std: f64) -> Vec<f32> {
    let s = size as usize;
    let plane = s * s;
    let mut out = vec![0f32; 3 * plane];
    let (w, h) = img.dimensions();
    for y in 0..h.min(size) {
        for x in 0..w.min(size) {
            let p = px(img, x, y);
            let dst = y as usize * s + x as usize;
            for c in 0..3 {
                out[c * plane + dst] = ((p[c] as f64 - mean) / std) as f32;
            }
        }
    }
    out
}

fn tensor_rows(dims: &[i64], len: usize, expected_cols: usize) -> usize {
    if dims.len() == 3 {
        return dims[1].max(0) as usize;
    }
    if dims.len() == 2 {
        let rows = dims[0].max(0) as usize;
        let cols = dims[1].max(0) as usize;
        if cols == expected_cols {
            return rows;
        }
        if rows == 1 && expected_cols == 1 {
            return cols;
        }
        return rows;
    }
    len / expected_cols.max(1)
}

fn score_at(data: &[f32], dims: &[i64], i: usize) -> f64 {
    let get = |k: usize| data.get(k).map(|v| *v as f64).unwrap_or(f64::NAN);
    if dims.len() == 3 {
        let cols = dims[2].max(0) as usize;
        if cols <= 1 {
            return get(i);
        }
        return get(i * cols + cols - 1);
    }
    if dims.len() == 2 {
        let rows = dims[0].max(0) as usize;
        let cols = dims[1].max(0) as usize;
        if cols <= 1 || rows == 1 {
            return get(i);
        }
        return get(i * cols + cols - 1);
    }
    get(i)
}

pub fn iou(a: &FaceBox, b: &FaceBox) -> f64 {
    let x1 = a.x.max(b.x);
    let y1 = a.y.max(b.y);
    let x2 = (a.x + a.width).min(b.x + b.width);
    let y2 = (a.y + a.height).min(b.y + b.height);
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let union = a.width * a.height + b.width * b.height - inter;
    if union > 0.0 {
        inter / union
    } else {
        0.0
    }
}

fn hard_nms(mut detections: Vec<Detection>, iou_threshold: f64, top_k: usize) -> Vec<Detection> {
    // Stable sort, score descending (Array.prototype.sort is stable).
    detections.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let mut kept: Vec<Detection> = Vec::new();
    for c in detections {
        if kept.iter().any(|k| iou(&k.bbox, &c.bbox) > iou_threshold) {
            continue;
        }
        kept.push(c);
        if kept.len() >= top_k {
            break;
        }
    }
    kept
}

/// `detectFacesInFrame(model, framePath, {minScore, iouThreshold, maxFacesPerFrame})`
/// on an already-read raster.
pub fn detect_faces_in_raster(
    model: &OrtModel,
    image: &RgbaImage,
    min_score: f64,
    iou_threshold: f64,
    max_faces: usize,
) -> Result<Vec<Detection>, String> {
    let (width, height) = image.dimensions();
    let (nw, nh, det_scale) = compute_scrfd_letterbox_size(width, height);
    let resized = image::imageops::resize(image, nw, nh, FilterType::Lanczos3);
    let mut tensor = pack_letterboxed(&resized, DET_INPUT_SIZE, 127.5, 128.0);
    let input_name = model.input_names().first().cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "input.1".into());
    let names: Vec<String> = model.output_names().to_vec();
    let name_refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    let size = DET_INPUT_SIZE as i64;
    let outputs = model.run_f32(&input_name, &mut tensor, &[1, 3, size, size], &name_refs)?;
    if names.len() < 6 {
        return Err(format!("SCRFD model returned unexpected outputs ({}).", names.len()));
    }
    let gates = quality_gates_for_score(min_score);
    let (wf, hf) = (width as f64, height as f64);
    let frame_min = wf.min(hf);
    let fmc = 3usize;
    let use_kps = names.len() >= 9;
    let mut candidates: Vec<Detection> = Vec::new();
    for (idx, stride) in [8u32, 16, 32].iter().enumerate() {
        let stride_f = *stride as f64;
        let Some((scores, sdims)) = outputs.get(idx) else { continue };
        let Some((bbox, bdims)) = outputs.get(idx + fmc) else { continue };
        let kps = if use_kps { outputs.get(idx + fmc * 2) } else { None };
        let feat = DET_INPUT_SIZE / stride;
        let expected = (feat * feat * 2) as usize;
        let score_rows = tensor_rows(sdims, scores.len(), 1);
        let bbox_rows = tensor_rows(bdims, bbox.len(), 4);
        let kps_rows = kps.map(|(d, dims)| tensor_rows(dims, d.len(), 10));
        let n = expected.min(score_rows).min(bbox_rows).min(kps_rows.unwrap_or(expected));
        let mut anchors: Vec<(f64, f64)> = Vec::with_capacity(expected);
        for y in 0..feat {
            for x in 0..feat {
                let ax = (x * stride) as f32 as f64;
                let ay = (y * stride) as f32 as f64;
                anchors.push((ax, ay));
                anchors.push((ax, ay));
            }
        }
        for i in 0..n {
            let score = score_at(scores, sdims, i);
            if !(score >= min_score) {
                continue;
            }
            let (cx, cy) = anchors[i];
            let d = |k: usize| bbox.get(i * 4 + k).map(|v| *v as f64).unwrap_or(f64::NAN) * stride_f;
            let x1 = ((cx - d(0)) / det_scale).max(0.0).min(wf);
            let y1 = ((cy - d(1)) / det_scale).max(0.0).min(hf);
            let x2 = ((cx + d(2)) / det_scale).max(0.0).min(wf);
            let y2 = ((cy + d(3)) / det_scale).max(0.0).min(hf);
            let b = FaceBox { x: x1, y: y1, width: x2 - x1, height: y2 - y1 };
            if b.width < 1.0 || b.height < 1.0 {
                continue;
            }
            let min_side = b.width.min(b.height);
            let max_side = b.width.max(b.height);
            if min_side < 48.0 && min_side < frame_min * 0.04 {
                continue;
            }
            if max_side / min_side.max(1.0) > 1.85 {
                continue;
            }
            if (b.width * b.height) / (wf * hf).max(1.0) > gates.max_area_ratio {
                continue;
            }
            if !box_looks_like_face(image, &b, min_score) {
                continue;
            }
            let kps_pts = kps.map(|(k, _)| {
                let base = i * 10;
                (0..5)
                    .map(|p| Pt {
                        x: (cx + k.get(base + p * 2).map(|v| *v as f64).unwrap_or(f64::NAN) * stride_f) / det_scale,
                        y: (cy + k.get(base + p * 2 + 1).map(|v| *v as f64).unwrap_or(f64::NAN) * stride_f) / det_scale,
                    })
                    .collect::<Vec<Pt>>()
            });
            candidates.push(Detection { score, bbox: b, kps: kps_pts });
        }
    }
    Ok(hard_nms(candidates, iou_threshold, max_faces))
}

// ---------------------------------------------------------------------------
// Alignment (faceAlignMath.ts / faceAlign.ts)
// ---------------------------------------------------------------------------

type Affine = [[f64; 3]; 2];

const ARCFACE_DST: [(f64, f64); 5] = [
    (38.2946, 51.6963),
    (73.5318, 51.5014),
    (56.0252, 71.7366),
    (41.5493, 92.3655),
    (70.7299, 92.2041),
];

fn apply_affine(m: &Affine, x: f64, y: f64) -> (f64, f64) {
    (m[0][0] * x + m[0][1] * y + m[0][2], m[1][0] * x + m[1][1] * y + m[1][2])
}

fn invert_affine(m: &Affine) -> Affine {
    let (a, b, tx) = (m[0][0], m[0][1], m[0][2]);
    let (c, d, ty) = (m[1][0], m[1][1], m[1][2]);
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    }
    let ia = d / det;
    let ib = -b / det;
    let ic = -c / det;
    let id = a / det;
    [[ia, ib, -(ia * tx + ib * ty)], [ic, id, -(ic * tx + id * ty)]]
}

fn solve_linear4(mut m: [f64; 20]) -> Option<[f64; 4]> {
    for col in 0..4 {
        let mut pivot = col;
        for row in (col + 1)..4 {
            if m[row * 5 + col].abs() > m[pivot * 5 + col].abs() {
                pivot = row;
            }
        }
        if m[pivot * 5 + col].abs() < 1e-12 {
            return None;
        }
        if pivot != col {
            for k in 0..5 {
                m.swap(col * 5 + k, pivot * 5 + k);
            }
        }
        let div = m[col * 5 + col];
        for k in col..5 {
            m[col * 5 + k] /= div;
        }
        for row in 0..4 {
            if row == col {
                continue;
            }
            let factor = m[row * 5 + col];
            for k in col..5 {
                m[row * 5 + k] -= factor * m[col * 5 + k];
            }
        }
    }
    Some([m[4], m[9], m[14], m[19]])
}

fn estimate_similarity_from_eyes(src: &[Pt], dst: &[(f64, f64)]) -> Option<Affine> {
    if src.len() < 2 || dst.len() < 2 {
        return None;
    }
    let (s0, s1) = (src[0], src[1]);
    let (d0, d1) = (dst[0], dst[1]);
    let sdx = s1.x - s0.x;
    let sdy = s1.y - s0.y;
    let ddx = d1.0 - d0.0;
    let ddy = d1.1 - d0.1;
    let s_len = sdx.hypot(sdy);
    let d_len = ddx.hypot(ddy);
    if s_len < 1e-6 || d_len < 1e-6 {
        return None;
    }
    let scale = d_len / s_len;
    let angle = ddy.atan2(ddx) - sdy.atan2(sdx);
    let cos = angle.cos() * scale;
    let sin = angle.sin() * scale;
    let tx = d0.0 - (cos * s0.x - sin * s0.y);
    let ty = d0.1 - (sin * s0.x + cos * s0.y);
    Some([[cos, -sin, tx], [sin, cos, ty]])
}

fn estimate_similarity(src: &[Pt], dst: &[(f64, f64)]) -> Option<Affine> {
    let n = src.len().min(dst.len());
    if n < 2 {
        return None;
    }
    let mut ata = [0f64; 16];
    let mut atb = [0f64; 4];
    for i in 0..n {
        let (sx, sy) = (src[i].x, src[i].y);
        let (dx, dy) = dst[i];
        let rows: [([f64; 4], f64); 2] = [([sx, -sy, 1.0, 0.0], dx), ([sy, sx, 0.0, 1.0], dy)];
        for (row, rhs) in rows.iter() {
            for r in 0..4 {
                atb[r] += row[r] * rhs;
                for c in 0..4 {
                    ata[r * 4 + c] += row[r] * row[c];
                }
            }
        }
    }
    let mut aug = [0f64; 20];
    for r in 0..4 {
        for c in 0..4 {
            aug[r * 5 + c] = ata[r * 4 + c];
        }
        aug[r * 5 + 4] = atb[r];
    }
    match solve_linear4(aug) {
        Some([a, b, tx, ty]) if a.is_finite() && b.is_finite() => Some([[a, -b, tx], [b, a, ty]]),
        _ => estimate_similarity_from_eyes(src, dst),
    }
}

fn sample_pixel(img: &RgbaImage, x: f64, y: f64) -> [f64; 3] {
    let p = pixel_color(img, x, y);
    [p[0] as f64, p[1] as f64, p[2] as f64]
}

fn sample_bilinear(img: &RgbaImage, x: f64, y: f64) -> [f64; 3] {
    let (w, h) = img.dimensions();
    if x < 0.0 || y < 0.0 || x >= w as f64 - 1.0 || y >= h as f64 - 1.0 {
        return sample_pixel(img, x, y);
    }
    let x0 = x.floor();
    let y0 = y.floor();
    let dx = x - x0;
    let dy = y - y0;
    let (x0u, y0u) = (x0 as u32, y0 as u32);
    let p00 = px(img, x0u, y0u);
    let p01 = px(img, x0u + 1, y0u);
    let p10 = px(img, x0u, y0u + 1);
    let p11 = px(img, x0u + 1, y0u + 1);
    let mut out = [0f64; 3];
    for c in 0..3 {
        out[c] = p00[c] as f64 * (1.0 - dx) * (1.0 - dy)
            + p01[c] as f64 * dx * (1.0 - dy)
            + p10[c] as f64 * (1.0 - dx) * dy
            + p11[c] as f64 * dx * dy;
    }
    out
}

/// `warpAffineRgb(image, M, outW, outH)` → interleaved RGB Uint8.
fn warp_affine_rgb(img: &RgbaImage, m: &Affine, out_w: u32, out_h: u32) -> Vec<u8> {
    let inv = invert_affine(m);
    let mut out = vec![0u8; (out_w * out_h * 3) as usize];
    for y in 0..out_h {
        for x in 0..out_w {
            let (sx, sy) = apply_affine(&inv, x as f64 + 0.5, y as f64 + 0.5);
            let rgb = sample_bilinear(img, sx, sy);
            let idx = ((y * out_w + x) * 3) as usize;
            for c in 0..3 {
                // Uint8Array store: ToUint8 (truncate, mod 256).
                out[idx + c] = (rgb[c].trunc() as i64).rem_euclid(256) as u8;
            }
        }
    }
    out
}

fn build_scale_translate(cx: f64, cy: f64, s: f64, size: u32) -> Affine {
    let half = size as f64 / 2.0;
    [[s, 0.0, half - cx * s], [0.0, s, half - cy * s]]
}

/// `detectLandmarks5(image, box)` with the 2d106 model (only when cached).
fn detect_landmarks5(model: &OrtModel, img: &RgbaImage, b: &FaceBox) -> Option<Vec<Pt>> {
    let w = b.width.max(1.0);
    let h = b.height.max(1.0);
    let cx = b.x + w / 2.0;
    let cy = b.y + h / 2.0;
    let size = LANDMARK_INPUT_SIZE;
    let scale = size as f64 / (w.max(h) * 1.5);
    let m = build_scale_translate(cx, cy, scale, size);
    let rgb = warp_affine_rgb(img, &m, size, size);
    let plane = (size * size) as usize;
    let mut tensor = vec![0f32; 3 * plane];
    for i in 0..plane {
        for c in 0..3 {
            tensor[c * plane + i] = ((rgb[i * 3 + c] as f64 - 127.5) / 128.0) as f32;
        }
    }
    let input_name = model.input_names().first().cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "data".into());
    let output_name = model.output_names().first().cloned()?;
    let s = size as i64;
    let out = model.run_f32(&input_name, &mut tensor, &[1, 3, s, s], &[output_name.as_str()]).ok()?;
    let (data, _) = out.into_iter().next()?;
    if data.len() < 212 {
        return None;
    }
    let inv = invert_affine(&m);
    let half = size as f64 / 2.0;
    let pts: Vec<Pt> = (0..106)
        .map(|i| {
            let rx = (data[i * 2] as f64 + 1.0) * half;
            let ry = (data[i * 2 + 1] as f64 + 1.0) * half;
            let (x, y) = apply_affine(&inv, rx, ry);
            Pt { x, y }
        })
        .collect();
    let avg = |ids: &[usize]| {
        let n = ids.len() as f64;
        Pt { x: ids.iter().map(|i| pts[*i].x).sum::<f64>() / n, y: ids.iter().map(|i| pts[*i].y).sum::<f64>() / n }
    };
    Some(vec![avg(&[33, 35, 40, 39]), avg(&[87, 89, 94, 93]), pts[86], pts[52], pts[61]])
}

/// `alignFaceRgb112(image, box, kps, db)`.
fn align_face_rgb112(root: &Path, img: &RgbaImage, b: &FaceBox, kps: Option<&[Pt]>) -> Option<Vec<u8>> {
    let mut points: Option<Vec<Pt>> = kps.filter(|k| k.len() >= 5).map(|k| k.to_vec());
    if points.is_none() && face_models::has_downloaded(root, FaceModelKind::Landmark) {
        if let Ok(model) = face_models::load_model(None, root, FaceModelKind::Landmark) {
            points = detect_landmarks5(&model, img, b);
        }
    }
    let points = points.filter(|p| p.len() >= 5)?;
    let m = estimate_similarity(&points, &ARCFACE_DST).or_else(|| estimate_similarity_from_eyes(&points, &ARCFACE_DST))?;
    Some(warp_affine_rgb(img, &m, EMBED_INPUT_SIZE, EMBED_INPUT_SIZE))
}

// ---------------------------------------------------------------------------
// Embed (faceEmbedRuntime.ts)
// ---------------------------------------------------------------------------

fn letterbox_embed_tensor(path: &Path) -> Result<Vec<f32>, String> {
    let img = contain_face_raster(path, EMBED_INPUT_SIZE)?;
    let s = EMBED_INPUT_SIZE as usize;
    let plane = s * s;
    let mut out = vec![0f32; 3 * plane];
    for (i, p) in img.pixels().enumerate().take(plane) {
        for c in 0..3 {
            out[c * plane + i] = ((p.0[c] as f64 - 127.5) / 127.5) as f32;
        }
    }
    Ok(out)
}

/// `embedImage(db, imagePath, box?, kps?)` → L2-normalized ArcFace vector.
pub fn embed_image(
    conn: Option<&Connection>,
    root: &Path,
    image_path: &Path,
    bbox: Option<&FaceBox>,
    kps: Option<&[Pt]>,
) -> Result<Embedding, String> {
    let model = face_models::load_model(conn, root, FaceModelKind::Embed)?;
    let mut tensor: Option<Vec<f32>> = None;
    if let Some(b) = bbox.filter(|b| b.width > 1.0 && b.height > 1.0) {
        if let Ok(img) = read_face_raster(image_path) {
            if let Some(rgb) = align_face_rgb112(root, &img, b, kps) {
                let plane = (EMBED_INPUT_SIZE * EMBED_INPUT_SIZE) as usize;
                let mut out = vec![0f32; 3 * plane];
                for i in 0..plane {
                    for c in 0..3 {
                        out[c * plane + i] = ((rgb[i * 3 + c] as f64 - 127.5) / 127.5) as f32;
                    }
                }
                tensor = Some(out);
            }
        }
    }
    let mut tensor = match tensor {
        Some(t) => t,
        None => letterbox_embed_tensor(image_path)?,
    };
    let input_name = model.input_names().first().cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "input".into());
    let output_name = if model.output_names().iter().any(|n| n == "embedding") {
        "embedding".to_string()
    } else {
        model
            .output_names()
            .first()
            .cloned()
            .ok_or_else(|| "Face embed model returned no embedding.".to_string())?
    };
    let s = EMBED_INPUT_SIZE as i64;
    let out = model.run_f32(&input_name, &mut tensor, &[1, 3, s, s], &[output_name.as_str()])?;
    let (data, _) = out.into_iter().next().ok_or_else(|| "Face embed model returned no embedding.".to_string())?;
    Ok(l2_normalize_f32(&data))
}

/// `loadFaceEmbedding(db, face)`: stored vector, else embed the crop file.
pub fn resolve_face_embedding(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    embedding: Option<&Value>,
    crop_path: Option<&Value>,
) -> Option<Embedding> {
    if let Some(e) = fr::parse_stored_face_embedding(embedding) {
        return Some(e);
    }
    let crop = match crop_path {
        Some(Value::String(s)) => Some(s.as_str()),
        _ => None,
    };
    let path = crate::services::face_crops::resolve_stored_crop_path(db_path, crop)?;
    embed_image(Some(conn), root, &path, None, None).ok()
}

// ---------------------------------------------------------------------------
// Gender (faceGender.ts)
// ---------------------------------------------------------------------------

pub struct GenderEstimate {
    pub male: bool,
    pub confidence: f64,
}

fn sample_gender_bilinear(img: &RgbaImage, x: f64, y: f64) -> [f64; 3] {
    let (w, h) = img.dimensions();
    let (wm, hm) = (w as f64 - 1.0, h as f64 - 1.0);
    let cx = x.min(wm).max(0.0);
    let cy = y.min(hm).max(0.0);
    let x0 = cx.floor();
    let y0 = cy.floor();
    let x1 = wm.min(x0 + 1.0);
    let y1 = hm.min(y0 + 1.0);
    let dx = cx - x0;
    let dy = cy - y0;
    let p00 = px(img, x0 as u32, y0 as u32);
    let p01 = px(img, x1 as u32, y0 as u32);
    let p10 = px(img, x0 as u32, y1 as u32);
    let p11 = px(img, x1 as u32, y1 as u32);
    let mut out = [0f64; 3];
    for c in 0..3 {
        out[c] = p00[c] as f64 * (1.0 - dx) * (1.0 - dy)
            + p01[c] as f64 * dx * (1.0 - dy)
            + p10[c] as f64 * (1.0 - dx) * dy
            + p11[c] as f64 * dx * dy;
    }
    out
}

/// `estimateGender(image, box)`: null when the session is not loaded.
pub fn estimate_gender(img: &RgbaImage, b: &FaceBox) -> Result<Option<GenderEstimate>, String> {
    let Some(model) = face_models::loaded_session(FaceModelKind::Gender) else { return Ok(None) };
    let size = GENDER_INPUT_SIZE;
    let num_or_one = |v: f64| if v.is_nan() || v == 0.0 { 1.0 } else { v };
    let w = num_or_one(b.width).max(1.0);
    let h = num_or_one(b.height).max(1.0);
    let cx = b.x + w / 2.0;
    let cy = b.y + h / 2.0;
    let scale = size as f64 / (w.max(h) * 1.5);
    let m = build_scale_translate(cx, cy, scale, size);
    let inv = invert_affine(&m);
    let plane = (size * size) as usize;
    let mut tensor = vec![0f32; 3 * plane];
    for y in 0..size {
        for x in 0..size {
            let (sx, sy) = apply_affine(&inv, x as f64 + 0.5, y as f64 + 0.5);
            let rgb = sample_gender_bilinear(img, sx, sy);
            let dst = (y * size + x) as usize;
            for c in 0..3 {
                tensor[c * plane + dst] = ((rgb[c] - 127.5) / 128.0) as f32;
            }
        }
    }
    let input_name = model.input_names().first().cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "data".into());
    let output_name = model.output_names().first().cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "fc1".into());
    let s = size as i64;
    let out = model.run_f32(&input_name, &mut tensor, &[1, 3, s, s], &[output_name.as_str()])?;
    let Some((data, _)) = out.into_iter().next() else { return Ok(None) };
    if data.len() < 3 {
        return Ok(None);
    }
    let (f, m_, a) = (data[0] as f64, data[1] as f64, data[2] as f64);
    if !(f.is_finite() && m_.is_finite() && a.is_finite()) {
        return Ok(None);
    }
    let mx = f.max(m_);
    let ef = (f - mx).exp();
    let em = (m_ - mx).exp();
    let sum = ef + em;
    let (fp, mp) = (ef / sum, em / sum);
    let male = mp >= fp;
    Ok(Some(GenderEstimate { male, confidence: if male { mp } else { fp } }))
}

/// `passesGenderFilter(gender, filter, confidence)`.
fn passes_gender_filter(estimate: Option<&GenderEstimate>, filter: &str) -> bool {
    if filter == "both" {
        return true;
    }
    let Some(e) = estimate else { return true };
    if e.confidence.is_finite() && e.confidence < GENDER_MIN_CONFIDENCE {
        return true;
    }
    (if e.male { "male" } else { "female" }) == filter
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

pub struct FaceDetectSettings {
    pub min_score: f64,
    pub frames_per_video: f64,
    pub gender_filter: String,
}

fn clamp_min_score(raw: f64, fallback: f64) -> f64 {
    if !raw.is_finite() {
        return fallback;
    }
    raw.max(0.5).min(0.75)
}

fn clamp_frames(raw: f64, fallback: f64) -> f64 {
    if !raw.is_finite() {
        return fallback;
    }
    ((raw + 0.5).floor()).max(1.0).min(99.0)
}

fn setting_raw(conn: &Connection, option: &str) -> Result<Value, String> {
    let row = settings::find_by_option(conn, option).map_err(|e| e.to_string())?;
    Ok(row.get("value").cloned().unwrap_or(Value::Null))
}

/// `getFaceDetectSettings(db)`.
pub fn get_face_detect_settings(conn: &Connection) -> Result<FaceDetectSettings, String> {
    let ms = setting_raw(conn, "faceDetect.minScore")?;
    let fpv = setting_raw(conn, "faceDetect.framesPerVideo")?;
    let gf = setting_raw(conn, "faceDetect.genderFilter")?;
    let num_or = |v: &Value, fb: f64| if v.is_null() { fb } else { js_to_number(v) };
    let gender_raw = match &gf {
        Value::Null => "both".to_string(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => crate::validation::js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    };
    let g = crate::services::clip_runtime::js_trim(&gender_raw).to_lowercase();
    Ok(FaceDetectSettings {
        min_score: clamp_min_score(num_or(&ms, SCRFD_DEFAULT_MIN_SCORE), SCRFD_DEFAULT_MIN_SCORE),
        frames_per_video: clamp_frames(num_or(&fpv, 6.0), 6.0),
        gender_filter: if g == "female" || g == "male" { g } else { "both".into() },
    })
}

// ---------------------------------------------------------------------------
// Frames (faceFrameExtract.ts)
// ---------------------------------------------------------------------------

pub(crate) fn format_timestamp(seconds: f64) -> String {
    let total = seconds.max(0.0).floor() as i64;
    let total = total.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", total / 3600, (total / 60) % 60, total % 60)
}

fn get_frame_timestamps(duration: f64, count: f64) -> Vec<String> {
    let c = if count == 0.0 || count.is_nan() { 6.0 } else { count };
    let safe_count = c.min(99.0).max(1.0) as usize;
    let safe_duration = {
        let d = if duration.is_nan() || duration == 0.0 { 0.1 } else { duration };
        d.max(0.1)
    };
    if safe_count == 1 {
        return vec![format_timestamp(safe_duration * 0.42)];
    }
    let (start, end) = if safe_duration < 20.0 { (0.08, 0.1) } else { (0.05, 0.14) };
    let usable = (1.0f64 - start - end).max(0.25);
    (0..safe_count)
        .map(|i| {
            let u = i as f64 / (safe_count - 1) as f64;
            format_timestamp(safe_duration * (start + usable * u.powf(0.72)))
        })
        .collect()
}

fn oversampled_frame_count(frames: f64) -> (usize, usize) {
    let r = (frames + 0.5).floor();
    let r = if r == 0.0 || r.is_nan() { 6.0 } else { r };
    let target = r.min(99.0).max(1.0);
    let candidate = 99f64.min(target.max((target * 1.75).ceil()));
    (target as usize, candidate as usize)
}

fn frame_fingerprint(path: &Path) -> Result<String, String> {
    let img = image::open(path).map_err(|e| e.to_string())?;
    let small = image::imageops::resize(&img.to_rgb8(), 8, 8, FilterType::Lanczos3);
    let grey = image::DynamicImage::ImageRgb8(small).to_luma8();
    let values: Vec<f64> = grey.pixels().map(|p| p.0[0] as f64).collect();
    if values.is_empty() {
        return Ok(String::new());
    }
    let avg = values.iter().sum::<f64>() / values.len() as f64;
    Ok(values.iter().map(|v| if *v >= avg { '1' } else { '0' }).collect())
}

fn hamming(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let n = a.len().min(b.len());
    (0..n).filter(|i| a[*i] != b[*i]).count() + a.len().abs_diff(b.len())
}

struct FrameCandidate {
    path: PathBuf,
    timestamp: String,
    fingerprint: String,
}

fn pick_diverse_frames(frames: &[FrameCandidate], limit: usize) -> Vec<usize> {
    if frames.len() <= limit {
        return (0..frames.len()).collect();
    }
    let mut kept: Vec<usize> = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        if kept.iter().all(|k| hamming(&f.fingerprint, &frames[*k].fingerprint) >= 10) {
            kept.push(i);
        }
        if kept.len() >= limit {
            break;
        }
    }
    if kept.len() >= limit.min((limit as f64 * 0.5).ceil() as usize) {
        kept.truncate(limit);
        return kept;
    }
    (0..limit).collect()
}

pub struct Frame {
    pub path: PathBuf,
    pub timestamp: String,
}

/// `extractFramesForMedia(item, {framesPerVideo})` → (tmpDir, frames).
fn extract_frames_for_media(media_id: Option<i64>, media_path: Option<&str>, frames_per_video: f64) -> (Option<PathBuf>, Vec<Frame>) {
    let tmp = make_temp_dir_with_prefix("mediachips-faces-").ok();
    let fpv = if frames_per_video == 0.0 || frames_per_video.is_nan() { 6.0 } else { frames_per_video };
    let Some(path) = media_path.filter(|p| !p.is_empty() && Path::new(p).exists()) else { return (tmp, Vec::new()) };
    let Some(tmp_dir) = tmp.clone() else { return (tmp, Vec::new()) };
    let duration = match crate::services::ffprobe::probe_json(path) {
        Ok(info) => {
            let d = info.get("format").and_then(|f| f.get("duration")).cloned().unwrap_or(Value::Null);
            let n = if crate::validation::js_boolean(&d) { js_to_number(&d) } else { 0.0 };
            if n == 0.0 || n.is_nan() {
                return (tmp, Vec::new());
            }
            n
        }
        Err(_) => return (tmp, Vec::new()),
    };
    let (target, candidate_count) = oversampled_frame_count(fpv);
    let timestamps = get_frame_timestamps(duration, candidate_count as f64);
    let vf = format!("scale={FACE_CROP_FRAME_WIDTH}:-1");
    let id_label = media_id.filter(|v| *v != 0).map(|v| v.to_string()).unwrap_or_else(|| "media".into());
    let mut candidates: Vec<FrameCandidate> = Vec::new();
    for (index, ts) in timestamps.iter().enumerate() {
        let out = tmp_dir.join(format!("{id_label}_{index}.jpg"));
        let out_s = out.to_string_lossy().to_string();
        if crate::services::ffmpeg::extract_video_frame(path, &out_s, Some(ts), Some(&vf), None).is_err() {
            continue;
        }
        match frame_fingerprint(&out) {
            Ok(fp) => candidates.push(FrameCandidate { path: out, timestamp: ts.clone(), fingerprint: fp }),
            Err(_) => continue,
        }
    }
    let selected = pick_diverse_frames(&candidates, target);
    for (i, c) in candidates.iter().enumerate() {
        if !selected.contains(&i) {
            let _ = std::fs::remove_file(&c.path);
        }
    }
    let frames = selected
        .into_iter()
        .map(|i| Frame { path: candidates[i].path.clone(), timestamp: candidates[i].timestamp.clone() })
        .collect();
    (tmp, frames)
}

// ---------------------------------------------------------------------------
// detectMedia
// ---------------------------------------------------------------------------

#[derive(Default, Clone)]
pub struct DetectOptions {
    pub force: bool,
    pub frames_per_video: Option<Value>,
    pub min_score: Option<Value>,
    pub persist: bool,
    pub persist_crops: bool,
}

fn base_result(media_id: Option<i64>, media_path: &Option<String>, frames: usize, faces: Vec<Value>) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("mediaId".into(), media_id.map(Value::from).unwrap_or(Value::Null));
    m.insert("mediaPath".into(), media_path.clone().map(Value::String).unwrap_or(Value::Null));
    m.insert("frames".into(), json!(frames));
    m.insert("faces".into(), Value::Array(faces));
    m
}

/// `removeExistingFaceAssets(db, mediaId)`.
fn remove_existing_face_assets(conn: &Connection, db_path: &str, media_id: i64) {
    if let Ok(rows) = faces::find_by_media_id(conn, media_id) {
        for row in rows {
            if let Some(Value::String(cp)) = row.get("cropPath") {
                if cp.is_empty() {
                    continue;
                }
                let p = Path::new(cp);
                let abs = if p.is_absolute() { p.to_path_buf() } else { Path::new(db_path).join(cp) };
                let _ = std::fs::remove_file(abs);
            }
        }
    }
    let _ = faces::delete_by_media_id(conn, media_id);
    if !db_path.is_empty() {
        cleanup_dir(&Path::new(db_path).join(FACE_CROPS_RELATIVE_ROOT.replace('/', std::path::MAIN_SEPARATOR_STR)).join(media_id.to_string()));
    }
}

/// `purgeAllFaceCrops(db)`.
pub fn purge_all_face_crops(conn: &Connection, db_path: &str) {
    if db_path.is_empty() {
        return;
    }
    cleanup_dir(&Path::new(db_path).join(FACE_CROPS_RELATIVE_ROOT.replace('/', std::path::MAIN_SEPARATOR_STR)));
    let _ = faces::clear_all_crop_paths(conn);
}

fn resolve_runtime_number(opt: &Option<Value>, settings_value: f64) -> f64 {
    match opt {
        None | Some(Value::Null) => settings_value,
        Some(v) => js_to_number(v),
    }
}

/// `detectMedia(db, {id, path}, options)`.
pub fn detect_media(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    media_id: Option<i64>,
    media_path: Option<String>,
    options: &DetectOptions,
) -> Value {
    let persist = options.persist;
    let settings = match get_face_detect_settings(conn) {
        Ok(s) => s,
        Err(e) => {
            let mut m = base_result(media_id, &media_path, 0, Vec::new());
            m.insert("failed".into(), json!(true));
            m.insert("error".into(), json!(e));
            return Value::Object(m);
        }
    };
    let frames_raw = resolve_runtime_number(&options.frames_per_video, settings.frames_per_video);
    let score_raw = resolve_runtime_number(&options.min_score, settings.min_score);
    let frames_per_video =
        if frames_raw.is_finite() { clamp_frames(frames_raw, settings.frames_per_video) } else { settings.frames_per_video };
    let min_score = if score_raw.is_finite() { clamp_min_score(score_raw, settings.min_score) } else { settings.min_score };
    let persist_crops = options.persist_crops;

    let existing: Vec<Value> = match media_id {
        Some(id) if id != 0 && !options.force => faces::find_by_media_id(conn, id).unwrap_or_default(),
        _ => Vec::new(),
    };
    let path_ok = media_path.as_deref().map(|p| !p.is_empty() && Path::new(p).exists()).unwrap_or(false);
    if !path_ok {
        let mut m = base_result(media_id, &media_path, 0, Vec::new());
        m.insert("missing".into(), json!(true));
        return Value::Object(m);
    }
    if let Some(id) = media_id.filter(|v| *v != 0) {
        if !options.force && !existing.is_empty() {
            let num0 = |v: Option<&Value>| {
                let n = js_to_number(v.unwrap_or(&Value::Null));
                if n.is_nan() || n == 0.0 {
                    0.0
                } else {
                    n
                }
            };
            let list: Vec<Value> = existing
                .iter()
                .map(|f| {
                    let cp = f.get("cropPath").cloned().unwrap_or(Value::Null);
                    let crop_abs = match &cp {
                        Value::String(s) if !s.is_empty() => {
                            if Path::new(s).is_absolute() {
                                json!(s)
                            } else {
                                json!(Path::new(db_path).join(s).to_string_lossy())
                            }
                        }
                        _ => Value::Null,
                    };
                    let mut o = Map::new();
                    o.insert("score".into(), jnum(num0(f.get("score"))));
                    o.insert(
                        "box".into(),
                        json!({
                            "x": jnum(num0(f.get("x"))),
                            "y": jnum(num0(f.get("y"))),
                            "width": jnum(num0(f.get("width"))),
                            "height": jnum(num0(f.get("height"))),
                        }),
                    );
                    o.insert("timestamp".into(), f.get("timestamp").cloned().unwrap_or(Value::Null));
                    o.insert("cropPath".into(), crop_abs);
                    o.insert("cropRelativePath".into(), cp);
                    o.insert("kps".into(), Value::Null);
                    Value::Object(o)
                })
                .collect();
            let mut m = base_result(Some(id), &media_path, 0, list);
            m.insert("skipped".into(), json!(true));
            return Value::Object(m);
        }
    }

    let mut tmp_dir: Option<PathBuf> = None;
    let result = (|| -> Result<Value, String> {
        let model = face_models::load_model(Some(conn), root, FaceModelKind::Detect)?;
        let (tmp, frames) = extract_frames_for_media(media_id, media_path.as_deref(), frames_per_video);
        tmp_dir = tmp;
        if frames.is_empty() {
            return Ok(Value::Object(base_result(media_id, &media_path, 0, Vec::new())));
        }
        if let Some(id) = media_id.filter(|v| *v != 0) {
            if persist && options.force {
                remove_existing_face_assets(conn, db_path, id);
            }
        }
        let embed_ok = face_models::load_model(Some(conn), root, FaceModelKind::Embed).is_ok();
        let gender_filter = settings.gender_filter.clone();
        let mut gender_ready = false;
        if gender_filter != "both" {
            gender_ready = face_models::load_model(Some(conn), root, FaceModelKind::Gender).is_ok();
        }

        // Detect every frame first (a detect error fails the whole media).
        let mut batches: Vec<(&Frame, Vec<Detection>, Option<RgbaImage>)> = Vec::new();
        for frame in &frames {
            let image = read_face_raster(&frame.path)?;
            let detections = detect_faces_in_raster(&model, &image, min_score, SCRFD_DEFAULT_IOU, SCRFD_DEFAULT_MAX_FACES)?;
            let keep = if detections.is_empty() { None } else { Some(image) };
            batches.push((frame, detections, keep));
        }

        let mut out_faces: Vec<Value> = Vec::new();
        let mut rows: Vec<faces::FaceInsert> = Vec::new();
        let mut crop_index = 0usize;
        let mut faces_dir: Option<PathBuf> = None;
        for (frame, detections, source) in &batches {
            let Some(source) = source else { continue };
            if detections.is_empty() {
                continue;
            }
            for det in detections {
                if gender_ready {
                    if let Ok(pred) = estimate_gender(source, &det.bbox) {
                        if !passes_gender_filter(pred.as_ref(), &gender_filter) {
                            continue;
                        }
                    }
                }
                let filename = format!("face_{:0>3}.jpg", crop_index);
                crop_index += 1;
                if faces_dir.is_none() && persist && persist_crops && media_id.filter(|v| *v != 0).is_some() && !db_path.is_empty() {
                    let dir = Path::new(db_path).join(FACE_CROPS_RELATIVE_ROOT.replace('/', std::path::MAIN_SEPARATOR_STR)).join(media_id.unwrap().to_string());
                    let _ = std::fs::create_dir_all(&dir);
                    faces_dir = Some(dir);
                }
                let absolute_crop: Option<PathBuf> = match (&faces_dir, &tmp_dir) {
                    (Some(d), _) => Some(d.join(&filename)),
                    (None, Some(t)) => Some(t.join(&filename)),
                    _ => None,
                };
                let relative_crop: Option<String> = match (&faces_dir, media_id) {
                    (Some(_), Some(id)) => Some(format!(
                        "{}{sep}{id}{sep}{filename}",
                        FACE_CROPS_RELATIVE_ROOT.replace('/', std::path::MAIN_SEPARATOR_STR),
                        sep = std::path::MAIN_SEPARATOR
                    )),
                    _ => None,
                };
                let mut saved = false;
                if let Some(abs) = &absolute_crop {
                    let (iw, ih) = source.dimensions();
                    let b = &det.bbox;
                    let rect = compute_padded_square_crop_rect(b.x, b.y, b.width, b.height, iw as f64, ih as f64, CROP_PADDING);
                    saved = write_crop_jpeg(source, &rect, abs).is_ok();
                }
                let (crop_path, crop_rel) = if saved {
                    (
                        if relative_crop.is_some() { absolute_crop.as_ref().map(|p| p.to_string_lossy().to_string()) } else { None },
                        relative_crop.clone(),
                    )
                } else {
                    (None, None)
                };
                let mut embedding: Option<String> = None;
                if saved {
                    let abs = absolute_crop.as_ref().unwrap();
                    let (iw, ih) = source.dimensions();
                    let blur = estimate_blur_variance(source, &det.bbox);
                    let ok = assess_matchability(det.score, &det.bbox, iw as f64, ih as f64, blur);
                    if ok && abs.exists() && embed_ok {
                        embedding = embed_image(Some(conn), root, &frame.path, Some(&det.bbox), det.kps.as_deref())
                            .ok()
                            .map(|v| embedding_to_json(&v));
                    }
                }
                let mut o = Map::new();
                o.insert("score".into(), jnum(det.score));
                o.insert("box".into(), det.bbox.to_json());
                o.insert("kps".into(), kps_json(&det.kps));
                o.insert("timestamp".into(), json!(frame.timestamp));
                o.insert("cropPath".into(), crop_path.map(Value::String).unwrap_or(Value::Null));
                o.insert("cropRelativePath".into(), crop_rel.clone().map(Value::String).unwrap_or(Value::Null));
                o.insert("embedding".into(), embedding.clone().map(Value::String).unwrap_or(Value::Null));
                out_faces.push(Value::Object(o));
                if let Some(id) = media_id {
                    rows.push(faces::FaceInsert {
                        media_id: id,
                        timestamp: Some(frame.timestamp.clone()),
                        score: det.score,
                        x: det.bbox.x,
                        y: det.bbox.y,
                        width: det.bbox.width,
                        height: det.bbox.height,
                        crop_path: if persist_crops { crop_rel } else { None },
                        embedding,
                    });
                }
            }
        }
        if let Some(id) = media_id.filter(|v| *v != 0) {
            if persist && !out_faces.is_empty() {
                faces::bulk_create(conn, &rows).map_err(|e| e.to_string())?;
                if persist_crops {
                    purge_other_media_face_crops(conn, db_path, id)?;
                }
            }
        }
        Ok(Value::Object(base_result(media_id, &media_path, frames.len(), out_faces)))
    })();
    if let Some(t) = &tmp_dir {
        cleanup_dir(t);
    }
    match result {
        Ok(v) => v,
        Err(e) => {
            let mut m = base_result(media_id, &media_path, 0, Vec::new());
            m.insert("failed".into(), json!(true));
            m.insert("error".into(), json!(e));
            Value::Object(m)
        }
    }
}

// ---------------------------------------------------------------------------
// iterateFaceDetection
// ---------------------------------------------------------------------------

pub struct DetectIterateOptions {
    pub force: bool,
    pub media_ids: Option<Vec<Value>>,
    pub paths: Option<Vec<String>>,
    pub frames_per_video: Option<Value>,
    pub min_score: Option<Value>,
    /// `applyTags === false`.
    pub apply_tags_false: bool,
    /// `autoBlindTags === true`.
    pub auto_blind_tags_true: bool,
}

#[derive(Default)]
struct DetectCounters {
    processed: i64,
    created: i64,
    skipped: i64,
    missing: i64,
    failed: i64,
    faces: i64,
    blind_tags: i64,
}

fn detect_progress(c: &DetectCounters, total: i64, extra: Option<(Option<String>, Value)>) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!("progress"));
    m.insert("processed".into(), json!(c.processed));
    m.insert("total".into(), json!(total));
    m.insert("remaining".into(), json!((total - c.processed).max(0)));
    m.insert("created".into(), json!(c.created));
    m.insert("skipped".into(), json!(c.skipped));
    m.insert("missing".into(), json!(c.missing));
    m.insert("failed".into(), json!(c.failed));
    m.insert("faces".into(), json!(c.faces));
    m.insert("blindTags".into(), json!(c.blind_tags));
    if let Some((current, media_id)) = extra {
        if let Some(cur) = current {
            m.insert("current".into(), json!(cur));
        }
        m.insert("mediaId".into(), media_id);
    }
    Value::Object(m)
}

fn row_id_path(row: &Value) -> (Option<i64>, Option<String>) {
    let id = row.get("id").and_then(|v| v.as_i64());
    let path = match row.get("path") {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    };
    (id, path)
}

/// `iterateFaceDetection(db, options)` (persistCrops false) → NDJSON events.
pub fn iterate_face_detection(conn: &Connection, db_path: &str, root: &Path, opts: &DetectIterateOptions) -> Vec<Value> {
    let mut events: Vec<Value> = Vec::new();
    if let Err(e) = iterate_face_detection_inner(conn, db_path, root, opts, &mut events) {
        events.push(json!({"type": "error", "message": e}));
    }
    events
}

fn iterate_face_detection_inner(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    opts: &DetectIterateOptions,
    events: &mut Vec<Value>,
) -> Result<(), String> {
    let video_type = media_types::find_by_type(conn, "video").map_err(|e| e.to_string())?;
    let video_type_id = video_type.get("id").and_then(|v| v.as_i64()).filter(|v| *v != 0);
    let settings = get_face_detect_settings(conn)?;
    let frames_value = match &opts.frames_per_video {
        None | Some(Value::Null) => jnum(settings.frames_per_video),
        Some(v) => jnum(js_to_number(v)),
    };
    let score_value = match &opts.min_score {
        None | Some(Value::Null) => jnum(settings.min_score),
        Some(v) => jnum(js_to_number(v)),
    };

    let items: Vec<(Option<i64>, Option<String>)> = match (&opts.media_ids, &opts.paths) {
        (Some(ids), _) if !ids.is_empty() => {
            let mut list = Vec::new();
            for v in ids {
                let n = js_to_number(v);
                if !n.is_finite() || n.fract() != 0.0 {
                    continue;
                }
                if let Some(row) = media::find_by_id(conn, n as i64).map_err(|e| e.to_string())? {
                    list.push(row_id_path(&row));
                }
            }
            list
        }
        (_, Some(paths)) if !paths.is_empty() => media::find_by_paths(conn, paths, video_type_id)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|(id, p)| (Some(id), p))
            .collect(),
        _ => match video_type_id {
            Some(t) => media::find_id_path_by_media_type(conn, t)
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|(id, p)| (Some(id), p))
                .collect(),
            None => Vec::new(),
        },
    };

    purge_all_face_crops(conn, db_path);

    let (ev, err) = face_models::prepare_model(conn, root, FaceModelKind::Detect);
    events.extend(ev);
    if let Some(e) = err {
        events.push(json!({"type": "error", "message": if e.is_empty() { "Face detection model is unavailable.".to_string() } else { e }}));
        return Ok(());
    }
    if settings.gender_filter != "both" {
        let (ev, err) = face_models::prepare_model(conn, root, FaceModelKind::Gender);
        events.extend(ev);
        if let Some(e) = err {
            events.push(json!({"type": "error", "message": if e.is_empty() { "Face gender model is unavailable.".to_string() } else { e }}));
            return Ok(());
        }
    }
    let (ev, _) = face_models::prepare_model(conn, root, FaceModelKind::Embed);
    events.extend(ev);

    let total = items.len() as i64;
    let match_settings = fr::get_face_match_settings(conn)?;
    let match_context: Option<FaceMatchContext> = if match_settings.match_after_detect
        && match_settings.performer_meta_id.filter(|v| *v != 0).is_some()
    {
        let mut s = match_settings.clone();
        if opts.apply_tags_false {
            s.mode_auto = false;
        }
        if opts.auto_blind_tags_true {
            s.auto_blind_tags = true;
        }
        let mid = s.performer_meta_id.unwrap();
        let enrollments = parse_enrollment_refs(
            &crate::repositories::face_enrollments::find_by_meta_id(conn, mid).map_err(|e| e.to_string())?,
        );
        Some(FaceMatchContext { settings: s, enrollments })
    } else {
        None
    };
    let mut blind_only = match_settings.clone();
    if opts.auto_blind_tags_true {
        blind_only.auto_blind_tags = true;
    }

    let mut c = DetectCounters::default();
    events.push(detect_progress(&c, total, None));
    let detect_opts = DetectOptions {
        force: opts.force,
        frames_per_video: Some(frames_value),
        min_score: Some(score_value),
        persist: true,
        persist_crops: false,
    };
    for (id, path) in items {
        let resolved = match &path {
            Some(p) if !p.is_empty() => crate::services::oshash_backfill::resolve_existing_path(p),
            _ => None,
        };
        let use_path = resolved.filter(|s| !s.is_empty()).or(path.clone());
        let result = detect_media(conn, db_path, root, id, use_path, &detect_opts);
        let flag = |k: &str| result.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let (missing, failed, skipped) = (flag("missing"), flag("failed"), flag("skipped"));
        let result_id = result.get("mediaId").and_then(|v| v.as_i64());
        let mut blind_created = 0i64;
        if !failed && !missing && !skipped {
            if let Some(mid) = result_id.filter(|v| *v > 0) {
                if let Some(ctx) = &match_context {
                    blind_created = fr::match_media_faces(conn, db_path, root, mid, opts.force, None, Some(ctx))
                        .ok()
                        .and_then(|r| r.get("blindTagsCreated").and_then(|v| v.as_f64()))
                        .map(|v| v as i64)
                        .unwrap_or(0);
                } else if blind_only.auto_blind_tags {
                    if let Some(meta) = blind_only.performer_meta_id.filter(|v| *v != 0) {
                        blind_created = fr::apply_blind_person_tags_for_media(conn, mid, meta).map(|r| r.0).unwrap_or(0);
                    }
                }
            }
        }
        c.processed += 1;
        c.faces += result.get("faces").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0);
        c.blind_tags += blind_created;
        if missing {
            c.missing += 1;
        } else if failed {
            c.failed += 1;
        } else if skipped {
            c.skipped += 1;
        } else {
            c.created += 1;
        }
        let current = match result.get("mediaPath") {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => None,
        };
        let mid_json = result.get("mediaId").cloned().unwrap_or(Value::Null);
        events.push(detect_progress(&c, total, Some((current, mid_json))));
    }
    events.push(json!({
        "type": "complete",
        "processed": c.processed,
        "total": total,
        "created": c.created,
        "skipped": c.skipped,
        "missing": c.missing,
        "failed": c.failed,
        "faces": c.faces,
        "blindTags": c.blind_tags,
        "stopped": false,
    }));
    Ok(())
}

/// The `match` object of a detect handler: `matchMediaFaces(db, id, {force})`.
pub fn match_after_detect(conn: &Connection, db_path: &str, root: &Path, media_id: i64, force: bool) -> Value {
    fr::match_media_faces(conn, db_path, root, media_id, force, None, None).unwrap_or(Value::Null)
}

#[allow(dead_code)]
fn _arc(_: Arc<OrtModel>) {}
