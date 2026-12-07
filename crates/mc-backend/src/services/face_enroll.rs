//! Performer-tag face enrollment + enrollment quality (`faceEnrollTag.ts`,
//! `faceEnrollIterate.ts`, `faceEnrollmentPaths.ts`, `enrollmentGates.ts`,
//! `enrollmentQuality.ts`, `enrollmentQualityGrading.ts`, and
//! `enrollTagFaces` / `iterateEnrollFromPerformerImages` of `faceRecognition.ts`).
//!
//! Detection / embedding go through `face_detect` (SCRFD + ArcFace via
//! onnxruntime); raster decode differs from sharp, so scores and embeddings are
//! numerically close but not bit-exact.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::{face_enrollments, tags};
use crate::services::face_detect::{self as fd, Detection, FaceBox};
use crate::services::face_models::{self, FaceModelKind};
use crate::services::face_recognition as fr;
use crate::services::face_scoring::{average_embeddings, cosine, embedding_from_json, embedding_to_json, Embedding};
use crate::validation::{js_boolean, js_number_to_string, js_to_number};

pub const ENROLL_MIN_DETECT_SCORE: f64 = 0.55;
pub const ENROLL_MIN_FACE_AREA_RATIO: f64 = 0.04;
pub const MAX_ENROLLMENTS_PER_TAG: usize = 5;
pub const ENROLL_DUP_COSINE: f64 = 0.92;
pub const ENROLL_DOMINANT_FACE_RATIO: f64 = 0.35;

const LOW_DETECT_SCORE: f64 = ENROLL_MIN_DETECT_SCORE;
const GOOD_DETECT_SCORE: f64 = 0.7;
const MIN_FACE_AREA_RATIO: f64 = ENROLL_MIN_FACE_AREA_RATIO;
const INTRA_WEAK: f64 = 0.4;
const CONFUSION_WARN: f64 = 0.55;

const TAG_IMAGE_PREFERRED_ORDER: [&str; 6] = ["main", "avatar", "alt", "custom1", "custom2", "header"];

fn e2s(e: rusqlite::Error) -> String {
    e.to_string()
}

fn jnum(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.0e15 {
        return Value::from(f as i64);
    }
    serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
}

fn opt_jnum(f: Option<f64>) -> Value {
    f.map(jnum).unwrap_or(Value::Null)
}

fn str_or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(Value::Number(n)) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(other) => other.to_string(),
    }
}

/// `String(row.embedding)` (null → "null", which parses to a zero vector).
fn embedding_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

fn row_num(row: &Value, key: &str) -> f64 {
    js_to_number(row.get(key).unwrap_or(&Value::Null))
}

/// `tag.name ?? null`.
fn tag_name_or_null(tag: &Value) -> Value {
    match tag.get("name") {
        None | Some(Value::Null) => Value::Null,
        Some(v) => v.clone(),
    }
}

/// `tag.name || String(tag.id)`.
fn tag_current(tag: &Value, tag_id: f64) -> String {
    match tag.get("name") {
        Some(v) if js_boolean(v) => match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        },
        _ => js_number_to_string(tag_id),
    }
}

// ---------------------------------------------------------------------------
// Paths (faceEnrollmentPaths.ts)
// ---------------------------------------------------------------------------

pub struct TagImageEntry {
    pub kind: String,
    pub absolute_path: String,
    pub source_path: String,
}

fn win_join(parts: &[&str]) -> String {
    let mut p = std::path::PathBuf::from(parts[0]);
    for part in &parts[1..] {
        p.push(part);
    }
    let joined = p.to_string_lossy().into_owned();
    if cfg!(windows) { joined.replace('/', "\\") } else { joined }
}

fn is_sep(c: char) -> bool {
    c == '\\' || c == '/'
}

/// win32 `path.relative(from, to)` for the cases this module produces
/// (`to` under `from`).
fn relative_under(from: &str, to: &str) -> String {
    let from_t = from.trim_end_matches(is_sep);
    if to.len() >= from_t.len() && to[..from_t.len()].eq_ignore_ascii_case(from_t) {
        let rest = &to[from_t.len()..];
        if rest.is_empty() {
            return String::new();
        }
        if rest.starts_with(is_sep) {
            let rest = rest.trim_start_matches(is_sep);
            return if cfg!(windows) { rest.replace('/', "\\") } else { rest.to_string() };
        }
    }
    // Generic fallback: compare components.
    let a: Vec<&str> = from_t.split(is_sep).filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = to.split(is_sep).filter(|s| !s.is_empty()).collect();
    let mut i = 0;
    while i < a.len() && i < b.len() && a[i].eq_ignore_ascii_case(b[i]) {
        i += 1;
    }
    let mut out: Vec<String> = vec!["..".to_string(); a.len() - i];
    out.extend(b[i..].iter().map(|s| s.to_string()));
    out.join(if cfg!(windows) { "\\" } else { "/" })
}

/// `toEnrollmentSourcePath(dbPath, imagePath)`.
pub fn to_enrollment_source_path(db_path: &str, image_path: &str) -> String {
    if !db_path.is_empty() && image_path.starts_with(db_path) {
        return relative_under(db_path, image_path);
    }
    image_path.to_string()
}

fn is_jpeg_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

fn strip_jpeg_ext(name: &str) -> &str {
    let lower = name.to_lowercase();
    if lower.ends_with(".jpeg") {
        &name[..name.len() - 5]
    } else if lower.ends_with(".jpg") {
        &name[..name.len() - 4]
    } else {
        name
    }
}

/// `findTagImageEntries(dbPath, metaId, tagId)`.
pub fn find_tag_image_entries(db_path: &str, meta_id: f64, tag_id: f64) -> Vec<TagImageEntry> {
    let meta_str = js_number_to_string(meta_id);
    let base = win_join(&[db_path, "meta", &meta_str]);
    let mut found: Vec<(String, String)> = Vec::new();
    if Path::new(&base).exists() {
        let prefix = format!("{}_", js_number_to_string(tag_id));
        if let Ok(entries) = std::fs::read_dir(&base) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.starts_with(&prefix) || !is_jpeg_name(&name) {
                    continue;
                }
                let absolute = win_join(&[&base, &name]);
                if !std::fs::metadata(&absolute).map(|m| m.is_file()).unwrap_or(false) {
                    continue;
                }
                let suffix = strip_jpeg_ext(&name[prefix.len()..]).to_lowercase();
                match found.iter_mut().find(|(k, _)| *k == suffix) {
                    Some(slot) => slot.1 = absolute,
                    None => found.push((suffix, absolute)),
                }
            }
        }
    }
    let mut ordered = Vec::new();
    let push = |ordered: &mut Vec<TagImageEntry>, kind: &str, abs: &str| {
        let source_path = if db_path.is_empty() {
            abs.to_string()
        } else {
            relative_under(db_path, abs).replace('\\', "/")
        };
        ordered.push(TagImageEntry { kind: kind.to_string(), absolute_path: abs.to_string(), source_path });
    };
    for key in TAG_IMAGE_PREFERRED_ORDER {
        if let Some(pos) = found.iter().position(|(k, v)| k == key && !v.is_empty()) {
            let (k, v) = found.remove(pos);
            push(&mut ordered, &k, &v);
        }
    }
    for (k, v) in &found {
        push(&mut ordered, k, v);
    }
    ordered
}

fn find_tag_image_paths(db_path: &str, meta_id: f64, tag_id: f64) -> Vec<String> {
    find_tag_image_entries(db_path, meta_id, tag_id).into_iter().map(|e| e.absolute_path).collect()
}

/// `collectEnrollmentSourcePaths(rows)`.
fn collect_source_paths(rows: &[Value]) -> HashSet<String> {
    rows.iter().map(|r| str_or_empty(r.get("sourcePath"))).filter(|s| !s.is_empty()).collect()
}

/// `collectExistingEmbeddings(rows, embeddingFromJson)`.
fn collect_existing_embeddings(rows: &[Value]) -> Vec<Embedding> {
    rows.iter()
        .filter(|r| match r.get("embedding") {
            None | Some(Value::Null) => false,
            Some(Value::String(s)) => !s.is_empty(),
            Some(_) => true,
        })
        .map(|r| embedding_from_json(&embedding_string(r.get("embedding"))))
        .collect()
}

// ---------------------------------------------------------------------------
// Gates (enrollmentGates.ts)
// ---------------------------------------------------------------------------

fn face_area(b: &FaceBox) -> f64 {
    b.width.max(0.0) * b.height.max(0.0)
}

/// `assessEnrollmentDetections` → the best detection when enrollable.
fn assess_enrollment_detections(detections: &[Detection], w: f64, h: f64) -> Option<Detection> {
    if detections.is_empty() {
        return None;
    }
    let mut ranked: Vec<&Detection> = detections.iter().collect();
    // Stable sort, area descending (`faceArea(b) - faceArea(a)`).
    ranked.sort_by(|a, b| face_area(&b.bbox).partial_cmp(&face_area(&a.bbox)).unwrap_or(std::cmp::Ordering::Equal));
    let best = ranked[0];
    let frame_area = (w * h).max(1.0);
    let area_ratio = face_area(&best.bbox) / frame_area;
    if !(best.score >= ENROLL_MIN_DETECT_SCORE) {
        return None;
    }
    if area_ratio < ENROLL_MIN_FACE_AREA_RATIO {
        return None;
    }
    if ranked.len() > 1 {
        let second = face_area(&ranked[1].bbox);
        if second / face_area(&best.bbox).max(1.0) >= ENROLL_DOMINANT_FACE_RATIO {
            return None;
        }
    }
    Some(best.clone())
}

fn is_near_duplicate_embedding(candidate: &[f32], existing: &[Embedding]) -> bool {
    for r in existing {
        let len = candidate.len().min(r.len());
        let mut sum = 0f64;
        for i in 0..len {
            sum += candidate[i] as f64 * r[i] as f64;
        }
        if sum >= ENROLL_DUP_COSINE {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Detection on a file
// ---------------------------------------------------------------------------

/// `detectFacesInFrame(loadModel(db), path, {minScore, maxFacesPerFrame})`.
fn detect_in_file(conn: &Connection, root: &Path, path: &Path, min_score: f64, max_faces: usize) -> Result<Vec<Detection>, String> {
    let model = face_models::load_model(Some(conn), root, FaceModelKind::Detect)?;
    let raster = fd::read_face_raster(path)?;
    fd::detect_faces_in_raster(&model, &raster, min_score, fd::SCRFD_DEFAULT_IOU, max_faces)
}

// ---------------------------------------------------------------------------
// Enroll (faceEnrollTag.ts)
// ---------------------------------------------------------------------------

/// `enrollTagImage(db, tagId, metaId, imagePath, 'tagImage', {existingEmbeddings})`.
fn enroll_tag_image(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    tag_id: i64,
    meta_id: i64,
    image_path: &str,
    existing: &mut Vec<Embedding>,
) -> Result<bool, String> {
    let p = Path::new(image_path);
    let detections = detect_in_file(conn, root, p, 0.5, 5)?;
    let (w, h) = fd::read_face_raster_size(p)?;
    let Some(best) = assess_enrollment_detections(&detections, w as f64, h as f64) else { return Ok(false) };
    let embedding = fd::embed_image(Some(conn), root, p, Some(&best.bbox), best.kps.as_deref())?;
    if is_near_duplicate_embedding(&embedding, existing) {
        return Ok(false);
    }
    let source_path = to_enrollment_source_path(db_path, image_path);
    face_enrollments::create(conn, tag_id, meta_id, "tagImage", Some(&source_path), &embedding_to_json(&embedding))
        .map_err(e2s)?;
    existing.push(embedding);
    Ok(true)
}

/// `enrollTagFromAllImages(db, tagId, metaId, imagePaths, {force})`.
fn enroll_tag_from_all_images(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    tag_id: i64,
    meta_id: i64,
    image_paths: &[String],
    force: bool,
) -> Result<i64, String> {
    let existing = face_enrollments::find_by_tag_id(conn, tag_id).map_err(e2s)?;
    if force && !existing.is_empty() {
        face_enrollments::delete_by_tag_id(conn, tag_id).map_err(e2s)?;
    }
    let enrolled_rows: Vec<Value> = if force { Vec::new() } else { existing };
    let mut sources = collect_source_paths(&enrolled_rows);
    let mut embeddings = collect_existing_embeddings(&enrolled_rows);
    let mut created = 0i64;
    for image_path in image_paths {
        let source_path = to_enrollment_source_path(db_path, image_path);
        if enrolled_rows.len() + created as usize >= MAX_ENROLLMENTS_PER_TAG {
            break;
        }
        if sources.contains(&source_path) || sources.contains(image_path) {
            continue;
        }
        if enroll_tag_image(conn, db_path, root, tag_id, meta_id, image_path, &mut embeddings)? {
            created += 1;
            sources.insert(source_path);
        }
    }
    Ok(created)
}

fn enroll_result(tag_id: f64, meta_id: f64, created: i64, skipped: bool, reason: Option<&str>) -> Value {
    let mut m = Map::new();
    m.insert("tagId".into(), jnum(tag_id));
    m.insert("metaId".into(), jnum(meta_id));
    m.insert("created".into(), json!(created));
    m.insert("skipped".into(), json!(skipped));
    if let Some(r) = reason {
        m.insert("reason".into(), json!(r));
    }
    Value::Object(m)
}

fn find_tag(conn: &Connection, tag_id: f64) -> Result<Option<Value>, String> {
    if !tag_id.is_finite() || tag_id.fract() != 0.0 {
        return Ok(None);
    }
    tags::find_by_id(conn, tag_id as i64).map_err(e2s)
}

/// `enrollTagFaces(db, tagId, {force})`.
pub fn enroll_tag_faces(conn: &Connection, db_path: &str, root: &Path, tag_id: f64, force_opt: Option<bool>) -> Result<Value, String> {
    let tag = find_tag(conn, tag_id)?;
    let settings = fr::get_face_match_settings(conn)?;
    let tag_meta = tag.as_ref().and_then(|t| t.get("metaId")).filter(|v| js_boolean(v)).map(js_to_number);
    let Some(meta_id) = tag_meta else {
        return Ok(enroll_result(tag_id, 0.0, 0, true, Some("tag_not_found")));
    };
    let image_paths = find_tag_image_paths(db_path, meta_id, tag_id);
    let pm = settings.performer_meta_id.filter(|v| *v != 0);
    if pm.map(|v| v as f64) != Some(meta_id) {
        return Ok(enroll_result(tag_id, meta_id, 0, true, Some("not_people_category")));
    }
    let tid = tag_id as i64;
    if image_paths.is_empty() {
        if force_opt != Some(false) {
            face_enrollments::delete_by_tag_id(conn, tid).map_err(e2s)?;
        }
        return Ok(enroll_result(tag_id, meta_id, 0, false, None));
    }
    face_models::load_model(Some(conn), root, FaceModelKind::Detect)?;
    face_models::load_model(Some(conn), root, FaceModelKind::Embed)?;
    let created = enroll_tag_from_all_images(conn, db_path, root, tid, meta_id as i64, &image_paths, force_opt != Some(false))?;
    Ok(enroll_result(tag_id, meta_id, created, false, None))
}

#[derive(Default)]
struct EnrollCounters {
    processed: i64,
    enrolled: i64,
    skipped: i64,
    failed: i64,
}

fn enroll_progress(c: &EnrollCounters, total: i64, current: Option<String>) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!("progress"));
    m.insert("processed".into(), json!(c.processed));
    m.insert("total".into(), json!(total));
    m.insert("remaining".into(), json!((total - c.processed).max(0)));
    m.insert("enrolled".into(), json!(c.enrolled));
    m.insert("skipped".into(), json!(c.skipped));
    m.insert("failed".into(), json!(c.failed));
    if let Some(cur) = current {
        m.insert("current".into(), json!(cur));
    }
    Value::Object(m)
}

/// `iterateEnrollFromPerformerImages(db, {force, metaId})` → NDJSON events.
pub fn iterate_enroll_from_performer_images(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    force: bool,
    meta_override: Option<f64>,
) -> Vec<Value> {
    let mut events = Vec::new();
    if let Err(msg) = iterate_enroll_inner(conn, db_path, root, force, meta_override, &mut events) {
        let msg = if msg.is_empty() { "Some error occurred while enrolling performer faces.".to_string() } else { msg };
        events.push(json!({"type": "error", "message": msg}));
    }
    events
}

fn iterate_enroll_inner(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    force: bool,
    meta_override: Option<f64>,
    events: &mut Vec<Value>,
) -> Result<(), String> {
    let settings = fr::get_face_match_settings(conn)?;
    let configured = meta_override.or(settings.performer_meta_id.map(|v| v as f64));
    // resolveConfiguredOrScraperMetaId keeps a fractional positive override as-is.
    let meta_id: Option<f64> = match configured {
        Some(c) if c.is_finite() && c > 0.0 => Some(c),
        _ => fr::resolve_performer_meta_id(conn, None)?.map(|v| v as f64),
    };
    let Some(meta_id) = meta_id.filter(|v| *v != 0.0 && !v.is_nan()) else {
        events.push(json!({"type": "error", "message": "Performer category is not configured."}));
        return Ok(());
    };

    face_models::load_model(Some(conn), root, FaceModelKind::Detect)?;
    let (prep, err) = face_models::prepare_model(conn, root, FaceModelKind::Embed);
    events.extend(prep);
    if let Some(e) = err {
        return Err(e);
    }

    let tag_rows = if meta_id.fract() == 0.0 {
        tags::find_by_meta_ids(conn, &[meta_id as i64]).map_err(e2s)?
    } else {
        Vec::new()
    };
    let total = tag_rows.len() as i64;
    let mut c = EnrollCounters::default();
    events.push(enroll_progress(&c, total, None));

    for tag in &tag_rows {
        let tag_id = row_num(tag, "id");
        let tid = tag_id as i64;
        let existing = face_enrollments::find_by_tag_id(conn, tid).map_err(e2s)?;
        let image_paths = find_tag_image_paths(db_path, meta_id, tag_id);
        let existing_sources = collect_source_paths(&existing);
        let pending = if force {
            image_paths.len()
        } else {
            image_paths
                .iter()
                .filter(|p| {
                    let sp = to_enrollment_source_path(db_path, p);
                    !existing_sources.contains(&sp) && !existing_sources.contains(*p)
                })
                .count()
        };
        c.processed += 1;
        if image_paths.is_empty() || pending == 0 {
            c.skipped += 1;
        } else {
            match enroll_tag_from_all_images(conn, db_path, root, tid, meta_id as i64, &image_paths, force) {
                Ok(created) if created > 0 => c.enrolled += 1,
                Ok(_) => c.skipped += 1,
                Err(_) => c.failed += 1,
            }
        }
        events.push(enroll_progress(&c, total, Some(tag_current(tag, tag_id))));
    }

    let mut m = Map::new();
    m.insert("type".into(), json!("complete"));
    m.insert("processed".into(), json!(c.processed));
    m.insert("total".into(), json!(total));
    m.insert("enrolled".into(), json!(c.enrolled));
    m.insert("skipped".into(), json!(c.skipped));
    m.insert("failed".into(), json!(c.failed));
    m.insert("stopped".into(), json!(false));
    events.push(Value::Object(m));
    Ok(())
}

// ---------------------------------------------------------------------------
// Quality (enrollmentQuality.ts / enrollmentQualityGrading.ts)
// ---------------------------------------------------------------------------

fn has(issues: &[&'static str], k: &str) -> bool {
    issues.iter().any(|i| *i == k)
}

fn grade_from_issues(issues: &[&'static str], detect_score: Option<f64>) -> &'static str {
    if has(issues, "missing_file") || has(issues, "no_face") {
        return "bad";
    }
    if has(issues, "not_enrolled") || has(issues, "low_score") || has(issues, "multi_face") || has(issues, "face_too_small") {
        return "weak";
    }
    if let Some(s) = detect_score {
        if s >= GOOD_DETECT_SCORE {
            return "good";
        }
        if s >= LOW_DETECT_SCORE {
            return "ok";
        }
    }
    if issues.is_empty() { "ok" } else { "weak" }
}

fn grade_tag(images: &[&'static str], issues: &[&'static str]) -> &'static str {
    if images.is_empty() && issues.is_empty() {
        return "none";
    }
    if has(issues, "no_face") || images.iter().all(|g| *g == "bad" || *g == "none") {
        return "bad";
    }
    if has(issues, "inconsistent") || has(issues, "confused") || images.iter().any(|g| *g == "weak" || *g == "bad") {
        return "weak";
    }
    if !images.is_empty() && images.iter().all(|g| *g == "good") {
        return "good";
    }
    if images.iter().any(|g| *g == "ok" || *g == "good") {
        return "ok";
    }
    "weak"
}

fn enrollment_matches_path(source_path: &Value, rel: &str, abs: &str) -> bool {
    if !js_boolean(source_path) {
        return false;
    }
    let raw = match source_path {
        Value::String(s) => s.clone(),
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    };
    let normalized = raw.replace('\\', "/");
    let abs_norm = abs.replace('\\', "/");
    normalized == rel || normalized == abs_norm || normalized.ends_with(&format!("/{rel}")) || abs.ends_with(&normalized)
}

fn intra_similarity(embeddings: &[Embedding]) -> Option<f64> {
    if embeddings.len() < 2 {
        return if embeddings.len() == 1 { Some(1.0) } else { None };
    }
    let mut sum = 0f64;
    let mut count = 0u64;
    for i in 0..embeddings.len() {
        for j in (i + 1)..embeddings.len() {
            sum += cosine(&embeddings[i], &embeddings[j]);
            count += 1;
        }
    }
    if count > 0 { Some(sum / count as f64) } else { None }
}

struct ImageQuality {
    json: Value,
    issues: Vec<&'static str>,
    grade: &'static str,
}

fn analyze_image(conn: &Connection, root: &Path, entry: &TagImageEntry, enrollments: &[Value]) -> ImageQuality {
    let abs = Path::new(&entry.absolute_path);
    let exists = abs.exists();
    let enrolled = enrollments
        .iter()
        .any(|r| enrollment_matches_path(r.get("sourcePath").unwrap_or(&Value::Null), &entry.source_path, &entry.absolute_path));
    let mut issues: Vec<&'static str> = Vec::new();
    let mut face_count = 0usize;
    let mut detect_score: Option<f64> = None;
    let mut face_area_ratio: Option<f64> = None;
    if !exists {
        issues.push("missing_file");
    } else {
        let res = (|| -> Result<(), String> {
            let detections = detect_in_file(conn, root, abs, 0.4, 5)?;
            face_count = detections.len();
            if face_count == 0 {
                issues.push("no_face");
                return Ok(());
            }
            let mut best = &detections[0];
            for d in &detections[1..] {
                if !(face_area_raw(&best.bbox) >= face_area_raw(&d.bbox)) {
                    best = d;
                }
            }
            detect_score = Some(best.score);
            let (w, h) = fd::read_face_raster_size(abs)?;
            let frame_area = (w as f64 * h as f64).max(1.0);
            let ratio = face_area_raw(&best.bbox) / frame_area;
            face_area_ratio = Some(ratio);
            if best.score < LOW_DETECT_SCORE {
                issues.push("low_score");
            }
            if face_count > 1 {
                issues.push("multi_face");
            }
            if ratio < MIN_FACE_AREA_RATIO {
                issues.push("face_too_small");
            }
            Ok(())
        })();
        if res.is_err() {
            issues.push("no_face");
        }
        if !enrolled {
            issues.push("not_enrolled");
        }
    }
    let grade = grade_from_issues(&issues, detect_score);
    let mut m = Map::new();
    m.insert("type".into(), json!(entry.kind));
    m.insert("sourcePath".into(), json!(entry.source_path));
    m.insert("absolutePath".into(), json!(entry.absolute_path));
    m.insert("exists".into(), json!(exists));
    m.insert("enrolled".into(), json!(enrolled));
    m.insert("faceCount".into(), json!(face_count));
    m.insert("detectScore".into(), opt_jnum(detect_score));
    m.insert("faceAreaRatio".into(), opt_jnum(face_area_ratio));
    m.insert("issues".into(), json!(issues));
    m.insert("grade".into(), json!(grade));
    ImageQuality { json: Value::Object(m), issues, grade }
}

/// `box.width * box.height` (no clamping, as in the quality reducer).
fn face_area_raw(b: &FaceBox) -> f64 {
    b.width * b.height
}

struct Centroid {
    tag_id: i64,
    centroid: Embedding,
    name: Value,
}

fn analyze_tag_quality(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    tag_id: f64,
    meta_id: f64,
    tag_name: Value,
    centroids: &[Centroid],
) -> Result<(Value, &'static str), String> {
    let enrollments: Vec<Value> = if tag_id.fract() == 0.0 {
        face_enrollments::find_by_tag_id(conn, tag_id as i64).map_err(e2s)?
    } else {
        Vec::new()
    }
    .into_iter()
    .filter(|r| row_num(r, "metaId") == meta_id)
    .collect();
    let entries = if db_path.is_empty() { Vec::new() } else { find_tag_image_entries(db_path, meta_id, tag_id) };
    let images: Vec<ImageQuality> = entries.iter().map(|e| analyze_image(conn, root, e, &enrollments)).collect();
    let embeddings: Vec<Embedding> =
        enrollments.iter().map(|r| embedding_from_json(&embedding_string(r.get("embedding")))).collect();
    let consistency = intra_similarity(&embeddings);
    let mut issues: Vec<&'static str> = Vec::new();
    for img in &images {
        for i in &img.issues {
            if !issues.contains(i) {
                issues.push(i);
            }
        }
    }
    if let Some(c) = consistency {
        if c < INTRA_WEAK {
            issues.push("inconsistent");
        }
    }
    if !entries.is_empty() && enrollments.is_empty() && !issues.contains(&"not_enrolled") {
        issues.push("not_enrolled");
    }
    let mut confusion: Option<f64> = None;
    let mut with_id = Value::Null;
    let mut with_name = Value::Null;
    let refs: Vec<Option<&Embedding>> = embeddings.iter().map(Some).collect();
    if let Some(self_c) = average_embeddings(&refs) {
        if !centroids.is_empty() {
            for other in centroids {
                if other.tag_id as f64 == tag_id {
                    continue;
                }
                let score = cosine(&self_c, &other.centroid);
                if confusion.is_none() || score > confusion.unwrap() {
                    confusion = Some(score);
                    with_id = json!(other.tag_id);
                    with_name = other.name.clone();
                }
            }
            if let Some(s) = confusion {
                if s >= CONFUSION_WARN {
                    issues.push("confused");
                }
            }
        }
    }
    let grades: Vec<&'static str> = images.iter().map(|i| i.grade).collect();
    let grade = grade_tag(&grades, &issues);
    let mut m = Map::new();
    m.insert("tagId".into(), jnum(tag_id));
    m.insert("tagName".into(), tag_name);
    m.insert("imageCount".into(), json!(entries.len()));
    m.insert("enrolledCount".into(), json!(enrollments.len()));
    m.insert("intraSimilarity".into(), opt_jnum(consistency));
    m.insert("confusionScore".into(), opt_jnum(confusion));
    m.insert("confusedWithTagId".into(), with_id);
    m.insert("confusedWithTagName".into(), with_name);
    m.insert("images".into(), Value::Array(images.into_iter().map(|i| i.json).collect()));
    m.insert("issues".into(), json!(issues));
    m.insert("grade".into(), json!(grade));
    Ok((Value::Object(m), grade))
}

/// Enrollments grouped by tag (first-seen order) → centroids.
fn group_embeddings_by_tag(rows: &[Value]) -> Vec<(i64, Vec<Embedding>)> {
    let mut by_tag: Vec<(i64, Vec<Embedding>)> = Vec::new();
    for r in rows {
        let tid = row_num(r, "tagId") as i64;
        let e = embedding_from_json(&embedding_string(r.get("embedding")));
        match by_tag.iter_mut().find(|(k, _)| *k == tid) {
            Some((_, list)) => list.push(e),
            None => by_tag.push((tid, vec![e])),
        }
    }
    by_tag
}

fn centroid_of(list: &[Embedding]) -> Option<Embedding> {
    let refs: Vec<Option<&Embedding>> = list.iter().map(Some).collect();
    average_embeddings(&refs)
}

/// `getEnrollmentQualityForTag(db, tagId)`.
pub fn get_enrollment_quality_for_tag(conn: &Connection, db_path: &str, root: &Path, tag_id: f64) -> Result<Value, String> {
    let Some(tag) = find_tag(conn, tag_id)? else {
        return Ok(json!({
            "tagId": jnum(tag_id),
            "tagName": null,
            "imageCount": 0,
            "enrolledCount": 0,
            "intraSimilarity": null,
            "confusionScore": null,
            "confusedWithTagId": null,
            "confusedWithTagName": null,
            "images": [],
            "issues": ["missing_file"],
            "grade": "none",
        }));
    };
    let meta_id = row_num(&tag, "metaId");
    let settings = fr::get_face_match_settings(conn)?;
    let mut centroids = Vec::new();
    if let Some(pm) = settings.performer_meta_id.filter(|v| *v != 0) {
        if meta_id == pm as f64 {
            let rows = face_enrollments::find_by_meta_id(conn, pm).map_err(e2s)?;
            for (id, list) in group_embeddings_by_tag(&rows) {
                let Some(centroid) = centroid_of(&list) else { continue };
                let name = tags::find_by_id(conn, id)
                    .map_err(e2s)?
                    .map(|t| tag_name_or_null(&t))
                    .unwrap_or(Value::Null);
                centroids.push(Centroid { tag_id: id, centroid, name });
            }
        }
    }
    let (v, _) = analyze_tag_quality(conn, db_path, root, tag_id, meta_id, tag_name_or_null(&tag), &centroids)?;
    Ok(v)
}

/// `iterateEnrollmentQualityReport(db, {metaId})` → NDJSON events.
pub fn iterate_enrollment_quality_report(conn: &Connection, db_path: &str, root: &Path, meta_id: Option<f64>) -> Vec<Value> {
    let mut events = Vec::new();
    if let Err(msg) = quality_report_inner(conn, db_path, root, meta_id, &mut events) {
        let msg = if msg.is_empty() { "Some error occurred while checking enrollment quality.".to_string() } else { msg };
        events.push(json!({"type": "error", "message": msg}));
    }
    events
}

#[derive(Default)]
struct GradeCounters {
    good: i64,
    ok: i64,
    weak: i64,
    bad: i64,
    none: i64,
}

fn quality_event(kind: &str, processed: i64, total: i64, g: &GradeCounters) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("type".into(), json!(kind));
    m.insert("processed".into(), json!(processed));
    m.insert("total".into(), json!(total));
    if kind == "progress" {
        m.insert("remaining".into(), json!((total - processed).max(0)));
    }
    m.insert("good".into(), json!(g.good));
    m.insert("ok".into(), json!(g.ok));
    m.insert("weak".into(), json!(g.weak));
    m.insert("bad".into(), json!(g.bad));
    m.insert("none".into(), json!(g.none));
    m
}

fn quality_report_inner(
    conn: &Connection,
    db_path: &str,
    root: &Path,
    meta_id: Option<f64>,
    events: &mut Vec<Value>,
) -> Result<(), String> {
    let settings = fr::get_face_match_settings(conn)?;
    let resolved = match meta_id {
        Some(m) if m > 0.0 => Some(m),
        _ => settings.performer_meta_id.filter(|v| *v != 0).map(|v| v as f64),
    };
    let Some(resolved) = resolved else {
        events.push(json!({"type": "error", "message": "People category is not configured."}));
        return Ok(());
    };
    let integral = resolved.fract() == 0.0;
    let tag_rows = if integral { tags::find_by_meta_ids(conn, &[resolved as i64]).map_err(e2s)? } else { Vec::new() };
    let enroll_rows =
        if integral { face_enrollments::find_by_meta_id(conn, resolved as i64).map_err(e2s)? } else { Vec::new() };
    let by_tag = group_embeddings_by_tag(&enroll_rows);
    let mut centroids = Vec::new();
    for tag in &tag_rows {
        let tid = row_num(tag, "id") as i64;
        let list = by_tag.iter().find(|(k, _)| *k == tid).map(|(_, l)| l.clone()).unwrap_or_default();
        let Some(centroid) = centroid_of(&list) else { continue };
        centroids.push(Centroid { tag_id: tid, centroid, name: tag_name_or_null(tag) });
    }

    let total = tag_rows.len() as i64;
    let mut processed = 0i64;
    let mut g = GradeCounters::default();
    events.push(Value::Object(quality_event("progress", processed, total, &g)));

    if face_models::load_model(Some(conn), root, FaceModelKind::Detect).is_err() {
        events.push(json!({"type": "error", "message": "Face detection model is unavailable."}));
        return Ok(());
    }

    for tag in &tag_rows {
        let tag_id = row_num(tag, "id");
        let (result, grade) =
            analyze_tag_quality(conn, db_path, root, tag_id, resolved, tag_name_or_null(tag), &centroids)?;
        processed += 1;
        match grade {
            "good" => g.good += 1,
            "ok" => g.ok += 1,
            "weak" => g.weak += 1,
            "bad" => g.bad += 1,
            _ => g.none += 1,
        }
        events.push(json!({"type": "tag", "tag": result}));
        let mut m = quality_event("progress", processed, total, &g);
        m.insert("current".into(), json!(tag_current(tag, tag_id)));
        events.push(Value::Object(m));
    }
    let mut m = quality_event("complete", processed, total, &g);
    m.insert("stopped".into(), json!(false));
    events.push(Value::Object(m));
    Ok(())
}
