//! `faceRecognition.ts` (F1: the parts that need no detection inference):
//! face-match settings, status snapshots, media matching from stored
//! embeddings (+ blind `Person N` tags), manual assign / clear, the review
//! list, and the batch matching iterator.
//!
//! Faces without a stored embedding fall back to embedding their crop file
//! (`embedImage` on the crop, F2 ArcFace pipeline in `face_detect`).

use std::collections::HashMap;
use std::path::Path;

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::{face_enrollments, faces, media, media_types, meta, settings, tags, tags_in_media};
use crate::services::face_cluster::{cluster_faces_in_media, ClusterInfo, ClusterInput};
use crate::services::face_models::{self, FaceModelKind};
use crate::services::face_scoring::{
    average_embeddings, embedding_from_json, find_top_enrollment_matches,
    find_top_enrollment_matches_for_embeddings, parse_enrollment_refs, pick_match_from_candidates, Candidate,
    Embedding, EnrollmentRef,
};
use crate::validation::{js_boolean, js_to_number};

pub const MATCH_MIN_DETECT_SCORE: f64 = 0.55;
pub const MATCH_MIN_FACE_SIDE_PX: f64 = 56.0;

fn e2s(e: rusqlite::Error) -> String {
    e.to_string()
}

/// JS truthiness of a JSON value.
fn truthy(v: &Value) -> bool {
    js_boolean(v)
}

fn opt_f64(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    }
}

fn opt_str(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

fn num_or_zero(v: Option<&Value>) -> f64 {
    let n = js_to_number(v.unwrap_or(&Value::Null));
    if n.is_nan() {
        0.0
    } else {
        n
    }
}

/// `Math.round` (half toward +∞).
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// f64 → JSON number (integral values print as integers via v8_stringify anyway).
fn jnum(f: f64) -> Value {
    serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct FaceMatchSettings {
    pub performer_meta_id: Option<i64>,
    pub min_confidence: f64,
    pub candidate_limit: i64,
    pub mode_auto: bool,
    pub match_after_detect: bool,
    pub auto_blind_tags: bool,
}

impl FaceMatchSettings {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("performerMetaId".into(), self.performer_meta_id.map(Value::from).unwrap_or(Value::Null));
        m.insert("minConfidence".into(), jnum(self.min_confidence));
        m.insert("candidateLimit".into(), Value::from(self.candidate_limit));
        m.insert("mode".into(), json!(if self.mode_auto { "auto" } else { "suggest" }));
        m.insert("matchAfterDetect".into(), Value::Bool(self.match_after_detect));
        m.insert("autoBlindTags".into(), Value::Bool(self.auto_blind_tags));
        Value::Object(m)
    }
}

/// `parseBooleanSetting(value, fallback)`.
pub fn parse_boolean_setting(value: &Value, fallback: bool) -> bool {
    match value {
        Value::Null => fallback,
        Value::String(s) if s.is_empty() => fallback,
        Value::Bool(b) => *b,
        Value::Number(n) if n.as_f64() == Some(1.0) => true,
        Value::Number(n) if n.as_f64() == Some(0.0) => false,
        other => {
            let s = match other {
                Value::String(s) => s.clone(),
                Value::Number(n) => crate::validation::js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
                _ => return fallback,
            };
            let normalized = s.to_lowercase();
            if ["1", "true", "yes", "on"].contains(&normalized.as_str()) {
                true
            } else if ["0", "false", "no", "off"].contains(&normalized.as_str()) {
                false
            } else {
                fallback
            }
        }
    }
}

fn setting_value(conn: &Connection, option: &str) -> Result<Value, String> {
    let row = settings::find_by_option(conn, option).map_err(e2s)?;
    Ok(row.get("value").cloned().unwrap_or(Value::Null))
}

/// `resolveConfiguredOrScraperMetaId(configuredId, metas)`.
pub(crate) fn resolve_performer_meta_id(conn: &Connection, configured: Option<f64>) -> Result<Option<i64>, String> {
    if let Some(c) = configured {
        if c.is_finite() && c > 0.0 {
            return Ok(Some(c as i64));
        }
    }
    let metas = meta::find_all(conn).map_err(e2s)?;
    if let Value::Array(items) = metas {
        for m in &items {
            let scraper = m.get("scraper").map(truthy).unwrap_or(false);
            let is_array = m.get("type").and_then(|v| v.as_str()) == Some("array");
            if scraper && is_array {
                return Ok(match m.get("id") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        let n = js_to_number(v);
                        if n.is_finite() { Some(n as i64) } else { None }
                    }
                });
            }
        }
    }
    Ok(None)
}

/// `getFaceMatchSettings(db)`.
pub fn get_face_match_settings(conn: &Connection) -> Result<FaceMatchSettings, String> {
    let pm = setting_value(conn, "faceMatch.performerMetaId")?;
    let conf = setting_value(conn, "faceMatch.minConfidence")?;
    let limit = setting_value(conn, "faceMatch.candidateLimit")?;
    let mode = setting_value(conn, "faceMatch.mode")?;
    let after = setting_value(conn, "faceMatch.matchAfterDetect")?;
    let blind = setting_value(conn, "faceMatch.autoBlindTags")?;

    // Number(value || 0) || null
    let configured = if truthy(&pm) { js_to_number(&pm) } else { 0.0 };
    let configured = if configured.is_nan() || configured == 0.0 { None } else { Some(configured) };
    let performer_meta_id = resolve_performer_meta_id(conn, configured)?;

    let min_confidence = {
        let raw = if pm_is_null(&conf) { 0.55 } else { js_to_number(&conf) };
        if !raw.is_finite() { 0.55 } else { raw.max(0.2).min(0.95) }
    };
    let candidate_limit = {
        let raw = if pm_is_null(&limit) { 10.0 } else { js_to_number(&limit) };
        if !raw.is_finite() { 10 } else { (20.0f64).min((3.0f64).max(js_round(raw))) as i64 }
    };
    let mode_str = if truthy(&mode) {
        match &mode {
            Value::String(s) => s.clone(),
            Value::Number(n) => crate::validation::js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
            Value::Bool(b) => b.to_string(),
            other => other.to_string(),
        }
    } else {
        "suggest".to_string()
    };
    Ok(FaceMatchSettings {
        performer_meta_id,
        min_confidence,
        candidate_limit,
        mode_auto: mode_str == "auto",
        match_after_detect: parse_boolean_setting(&after, true),
        auto_blind_tags: parse_boolean_setting(&blind, false),
    })
}

fn pm_is_null(v: &Value) -> bool {
    v.is_null()
}

/// `nextBlindPersonName(existingNames)`.
pub fn next_blind_person_name(existing: &[String]) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?i)^Person\s+(\d+)$").unwrap());
    let mut max = 0.0f64;
    for name in existing {
        let trimmed = crate::services::clip_runtime::js_trim(name);
        if let Some(c) = re.captures(trimmed) {
            let n = crate::validation::js_string_to_number(&c[1]).unwrap_or(f64::NAN);
            if n.is_finite() && n > max {
                max = n;
            }
        }
    }
    format!("Person {}", crate::validation::js_number_to_string(max + 1.0))
}

// ---------------------------------------------------------------------------
// Status snapshots
// ---------------------------------------------------------------------------

/// `getFaceMatchStatus(db)`.
pub fn get_face_match_status(conn: &Connection, databases_root: &Path) -> Result<Value, String> {
    let s = get_face_match_settings(conn)?;
    let pm = s.performer_meta_id;
    let performer_tags = match pm {
        Some(id) => tags::find_by_meta_ids(conn, &[id]).map_err(e2s)?.len() as i64,
        None => 0,
    };
    let embed_model = face_models::get_embed_status(conn, databases_root)?;
    let faces_count = faces::count_all(conn).map_err(e2s)?;
    let matched = faces::count_matched(conn).map_err(e2s)?;
    let (enrolled_faces, enrolled_tags) = match pm {
        Some(id) => (
            face_enrollments::count_by_meta_id(conn, id).map_err(e2s)?,
            face_enrollments::count_distinct_tags_by_meta_id(conn, id).map_err(e2s)?,
        ),
        None => (0, 0),
    };
    let mut m = Map::new();
    m.insert("settings".into(), s.to_json());
    m.insert("embedModel".into(), embed_model);
    m.insert("faces".into(), json!(faces_count));
    m.insert("matchedFaces".into(), json!(matched));
    m.insert("performerTags".into(), json!(performer_tags));
    m.insert("enrolledFaces".into(), json!(enrolled_faces));
    m.insert("enrolledTags".into(), json!(enrolled_tags));
    Ok(Value::Object(m))
}

/// `getFaceDetectionStatus(db)`.
pub fn get_face_detection_status(conn: &Connection) -> Result<Value, String> {
    let video_type = media_types::find_by_type(conn, "video").map_err(e2s)?;
    let video_type_id = video_type.get("id").and_then(|v| v.as_i64());
    let total = match video_type_id {
        Some(id) if id != 0 => media::count_by_media_type(conn, id).map_err(e2s)?,
        _ => 0,
    };
    let generated = faces::count_distinct_media_ids(conn).map_err(e2s)?;
    let faces_count = faces::count_all(conn).map_err(e2s)?;
    Ok(json!({
        "total": total,
        "generated": generated,
        "pending": (total - generated).max(0),
        "faces": faces_count,
    }))
}

// ---------------------------------------------------------------------------
// Face row helpers
// ---------------------------------------------------------------------------

/// `isMatchableStoredFace(face)`.
fn is_matchable_stored_face(face: &Value) -> bool {
    let score = num_or_zero(face.get("score"));
    let width = num_or_zero(face.get("width"));
    let height = num_or_zero(face.get("height"));
    if !(score >= MATCH_MIN_DETECT_SCORE) {
        return false;
    }
    if width.min(height) < MATCH_MIN_FACE_SIDE_PX {
        return false;
    }
    true
}

/// `parseStoredFaceEmbedding(value)`: falsy → null, else `embeddingFromJson`.
pub(crate) fn parse_stored_face_embedding(v: Option<&Value>) -> Option<Embedding> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => Some(embedding_from_json(s)),
        Some(Value::Number(n)) if n.as_f64().map(|f| f != 0.0).unwrap_or(false) => {
            Some(embedding_from_json(&n.to_string()))
        }
        _ => None,
    }
}

/// `parseUsableFaceEmbedding(value)`: also null when the vector is ~zero.
fn parse_usable_face_embedding(v: Option<&Value>) -> Option<Embedding> {
    let s = match v {
        None | Some(Value::Null) => return None,
        Some(Value::String(s)) if s.is_empty() => return None,
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    let e = embedding_from_json(&s);
    let mut sum = 0.0f64;
    for x in &e {
        sum += (*x as f64) * (*x as f64);
    }
    if sum < 1e-6 {
        None
    } else {
        Some(e)
    }
}

fn face_id(face: &Value) -> i64 {
    js_to_number(face.get("id").unwrap_or(&Value::Null)) as i64
}

fn tag_id_of(face: &Value) -> Option<i64> {
    match face.get("tagId") {
        None | Some(Value::Null) => None,
        Some(v) => Some(js_to_number(v) as i64),
    }
}

// ---------------------------------------------------------------------------
// matchMediaFaces
// ---------------------------------------------------------------------------

pub struct FaceMatchContext {
    pub settings: FaceMatchSettings,
    pub enrollments: Vec<EnrollmentRef>,
}

struct MatchPrepared {
    id: i64,
    tag_id: Option<i64>,
    match_score: Option<f64>,
    score: f64,
    timestamp: Option<String>,
    skip: bool,
    candidates: Vec<Candidate>,
    embedding: Option<Embedding>,
}

fn gate_result(matched: i64, applied: i64, skipped: i64, faces: i64, error: Option<&str>) -> Value {
    let mut m = Map::new();
    m.insert("matched".into(), json!(matched));
    m.insert("applied".into(), json!(applied));
    m.insert("skipped".into(), json!(skipped));
    m.insert("faces".into(), json!(faces));
    if let Some(e) = error {
        m.insert("error".into(), json!(e));
    }
    Value::Object(m)
}

/// `matchMediaFaces(db, mediaId, {force, settings, context})`.
pub fn match_media_faces(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    media_id: i64,
    force: bool,
    settings_override: Option<&FaceMatchSettings>,
    context: Option<&FaceMatchContext>,
) -> Result<Value, String> {
    let settings = match (context, settings_override) {
        (Some(c), _) => c.settings.clone(),
        (None, Some(s)) => s.clone(),
        (None, None) => get_face_match_settings(conn)?,
    };
    let meta_id = settings.performer_meta_id.filter(|v| *v != 0);
    let face_rows = match meta_id {
        Some(_) => faces::find_by_media_id(conn, media_id).map_err(e2s)?,
        None => Vec::new(),
    };
    let owned_enrollments;
    let enrollments: &[EnrollmentRef] = match context {
        Some(c) => &c.enrollments,
        None => {
            owned_enrollments = match meta_id {
                Some(mid) if !face_rows.is_empty() => {
                    parse_enrollment_refs(&face_enrollments::find_by_meta_id(conn, mid).map_err(e2s)?)
                }
                _ => Vec::new(),
            };
            &owned_enrollments
        }
    };
    let n_faces = face_rows.len() as i64;

    let gate: Option<Value> = if meta_id.is_none() {
        Some(gate_result(0, 0, 0, 0, Some("Performer category is not configured.")))
    } else if face_rows.is_empty() {
        Some(gate_result(0, 0, 0, 0, None))
    } else if enrollments.is_empty() {
        Some(gate_result(0, 0, n_faces, n_faces, Some("No enrolled performer faces.")))
    } else {
        None
    };
    let can_blind = settings.auto_blind_tags && meta_id.is_some() && !face_rows.is_empty();
    if let Some(g) = &gate {
        if !can_blind {
            return Ok(g.clone());
        }
    }

    let mut matched = 0i64;
    let mut applied = 0i64;
    let skipped;

    if gate.is_none() {
        let meta_id = meta_id.unwrap();
        face_models::load_model(Some(conn), databases_root, FaceModelKind::Embed)?;

        let mut prepared: Vec<MatchPrepared> = Vec::new();
        let mut skip_count = 0i64;
        for face in &face_rows {
            let id = face_id(face);
            let score = num_or_zero(face.get("score"));
            let timestamp = opt_str(face.get("timestamp"));
            let has_tag = face.get("tagId").map(truthy).unwrap_or(false);
            let skipped_face = |tag_id: Option<i64>, match_score: Option<f64>| MatchPrepared {
                id,
                tag_id,
                match_score,
                score,
                timestamp: timestamp.clone(),
                skip: true,
                candidates: Vec::new(),
                embedding: None,
            };
            if has_tag && !force {
                skip_count += 1;
                prepared.push(skipped_face(tag_id_of(face), opt_f64(face.get("matchScore"))));
                continue;
            }
            if !is_matchable_stored_face(face) {
                skip_count += 1;
                prepared.push(skipped_face(None, None));
                continue;
            }
            // Stored embedding, else embed the crop file (errors → skip).
            match crate::services::face_detect::resolve_face_embedding(
                conn,
                db_path,
                databases_root,
                face.get("embedding"),
                face.get("cropPath"),
            ) {
                None => {
                    skip_count += 1;
                    prepared.push(skipped_face(None, None));
                }
                Some(embedding) => {
                    let candidates = find_top_enrollment_matches(&embedding, enrollments, settings.candidate_limit);
                    prepared.push(MatchPrepared {
                        id,
                        tag_id: None,
                        match_score: None,
                        score,
                        timestamp: timestamp.clone(),
                        skip: false,
                        candidates,
                        embedding: Some(embedding),
                    });
                }
            }
        }
        skipped = skip_count;

        let clusters = {
            let inputs: Vec<ClusterInput> = prepared
                .iter()
                .map(|p| ClusterInput {
                    id: p.id,
                    tag_id: p.tag_id,
                    match_score: p.match_score,
                    score: p.score,
                    timestamp: p.timestamp.as_deref(),
                    candidates: &p.candidates,
                    embedding: p.embedding.as_ref(),
                })
                .collect();
            cluster_faces_in_media(&inputs)
        };

        let mut updates: Vec<(i64, Option<i64>, Option<f64>, &'static str)> = Vec::new();
        let mut tags_to_apply: Vec<(i64, i64, i64)> = Vec::new();
        let mut handled: Vec<i64> = Vec::new();
        for (idx, face) in prepared.iter().enumerate() {
            let cid = clusters[idx].cluster_id;
            if face.skip || handled.contains(&cid) {
                continue;
            }
            handled.push(cid);
            let members: Vec<&MatchPrepared> = prepared
                .iter()
                .enumerate()
                .filter(|(j, p)| clusters[*j].cluster_id == cid && !p.skip)
                .map(|(_, p)| p)
                .collect();
            if members.is_empty() {
                continue;
            }
            let member_embs: Vec<Option<&Embedding>> = members.iter().map(|m| m.embedding.as_ref()).collect();
            let avg = average_embeddings(&member_embs);
            let mut query = member_embs.clone();
            query.push(avg.as_ref());
            let candidates = find_top_enrollment_matches_for_embeddings(&query, enrollments, settings.candidate_limit);
            let pick = pick_match_from_candidates(&candidates, settings.min_confidence);
            let (u_tag, u_score, u_status): (Option<i64>, Option<f64>, &'static str) = match pick.best {
                Some(b) if pick.accepted => {
                    (Some(b.tag_id), Some(b.score), if settings.mode_auto { "matched" } else { "suggested" })
                }
                Some(b) if pick.ambiguous => (Some(b.tag_id), Some(b.score), "suggested"),
                best => (None, best.filter(|b| b.score > 0.0).map(|b| b.score), "unmatched"),
            };
            for m in &members {
                updates.push((m.id, u_tag, u_score, u_status));
                if pick.best.is_some() && (pick.accepted || pick.ambiguous) {
                    matched += 1;
                    if pick.accepted && settings.mode_auto {
                        if let Some(t) = u_tag {
                            tags_to_apply.push((media_id, t, meta_id));
                        }
                    }
                }
            }
        }

        for (fid, t, s, st) in &updates {
            faces::update_match(conn, *fid, *t, *s, Some(st)).map_err(e2s)?;
        }
        if !tags_to_apply.is_empty() {
            let mut unique: Vec<(i64, i64, i64)> = Vec::new();
            for t in tags_to_apply {
                if !unique.contains(&t) {
                    unique.push(t);
                }
            }
            tags_in_media::bulk_create(conn, &unique).map_err(e2s)?;
            applied = unique.len() as i64;
        }
    } else {
        skipped = n_faces;
    }

    let mut blind_tags_created = 0i64;
    let mut blind_faces_applied = 0i64;
    if can_blind {
        let blind = apply_blind_person_tags_for_media(conn, media_id, meta_id.unwrap())?;
        blind_tags_created = blind.0;
        blind_faces_applied = blind.1;
        if blind.0 != 0 {
            applied += blind.0;
        }
    }

    let mut m = Map::new();
    m.insert("matched".into(), json!(matched));
    m.insert("applied".into(), json!(applied));
    m.insert("skipped".into(), json!(skipped));
    m.insert("faces".into(), json!(n_faces));
    m.insert("blindTagsCreated".into(), json!(blind_tags_created));
    m.insert("blindFacesApplied".into(), json!(blind_faces_applied));
    Ok(Value::Object(m))
}

// ---------------------------------------------------------------------------
// applyBlindPersonTagsForMedia
// ---------------------------------------------------------------------------

struct BlindPrepared {
    id: i64,
    tag_id: Option<i64>,
    match_score: Option<f64>,
    score: f64,
    timestamp: Option<String>,
    embedding: Embedding,
    crop_path: Option<String>,
    embedding_json: Option<String>,
}

struct BlindCandidate {
    cluster_id: i64,
    face_ids: Vec<i64>,
    representative_face_id: i64,
    size: usize,
}

/// `applyBlindPersonTagsForMedia(db, mediaId, {metaId})` →
/// `(createdTags, appliedFaces, clusters)`.
pub fn apply_blind_person_tags_for_media(
    conn: &Connection,
    media_id: i64,
    meta_id: i64,
) -> Result<(i64, i64, i64), String> {
    if meta_id <= 0 || media_id <= 0 {
        return Ok((0, 0, 0));
    }
    let rows = faces::find_by_media_id(conn, media_id).map_err(e2s)?;
    let mut prepared: Vec<BlindPrepared> = Vec::new();
    for face in &rows {
        let Some(embedding) = parse_usable_face_embedding(face.get("embedding")) else { continue };
        let id = face_id(face);
        if id <= 0 {
            continue;
        }
        let embedding_json = match face.get("embedding") {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => None,
        };
        prepared.push(BlindPrepared {
            id,
            tag_id: tag_id_of(face),
            match_score: match face.get("matchScore") {
                None | Some(Value::Null) => None,
                Some(v) => Some(js_to_number(v)),
            },
            score: num_or_zero(face.get("score")),
            timestamp: opt_str(face.get("timestamp")),
            embedding,
            crop_path: opt_str(face.get("cropPath")),
            embedding_json,
        });
    }

    let clusters: Vec<ClusterInfo> = {
        let inputs: Vec<ClusterInput> = prepared
            .iter()
            .map(|p| ClusterInput {
                id: p.id,
                tag_id: p.tag_id,
                match_score: p.match_score,
                score: p.score,
                timestamp: p.timestamp.as_deref(),
                candidates: &[],
                embedding: Some(&p.embedding),
            })
            .collect();
        cluster_faces_in_media(&inputs)
    };

    // selectBlindClustersForAutoTag (minClusterSize 2, maxClusters 5).
    let mut groups: Vec<(i64, Vec<usize>)> = Vec::new();
    for (i, c) in clusters.iter().enumerate() {
        match groups.iter_mut().find(|(id, _)| *id == c.cluster_id) {
            Some((_, list)) => list.push(i),
            None => groups.push((c.cluster_id, vec![i])),
        }
    }
    let mut candidates: Vec<BlindCandidate> = Vec::new();
    for (cluster_id, members) in &groups {
        if members.iter().any(|&i| prepared[i].tag_id.map(|t| t > 0).unwrap_or(false)) {
            continue;
        }
        let mut size = clusters[members[0]].cluster_size.max(members.len());
        for &i in members {
            size = size.max(clusters[i].cluster_face_ids.len());
        }
        if size < 2 {
            continue;
        }
        let representative = match members.iter().find(|&&i| clusters[i].cluster_representative) {
            Some(&i) => i,
            None => {
                let mut sorted = members.clone();
                sorted.sort_by(|&a, &b| {
                    prepared[b].score.partial_cmp(&prepared[a].score).unwrap_or(std::cmp::Ordering::Equal)
                });
                sorted[0]
            }
        };
        let mut face_ids: Vec<i64> = Vec::new();
        for &i in members {
            let ids = if clusters[i].cluster_face_ids.is_empty() {
                vec![prepared[i].id]
            } else {
                clusters[i].cluster_face_ids.clone()
            };
            for id in ids {
                if !face_ids.contains(&id) {
                    face_ids.push(id);
                }
            }
        }
        candidates.push(BlindCandidate {
            cluster_id: *cluster_id,
            face_ids,
            representative_face_id: prepared[representative].id,
            size,
        });
    }
    candidates.sort_by(|a, b| b.size.cmp(&a.size).then(a.cluster_id.cmp(&b.cluster_id)));
    candidates.truncate(5);
    if candidates.is_empty() {
        return Ok((0, 0, 0));
    }

    let mut existing_names: Vec<String> = tags::find_by_meta_ids(conn, &[meta_id])
        .map_err(e2s)?
        .iter()
        .map(|t| match t.get("name") {
            Some(Value::String(s)) => s.clone(),
            Some(v) if truthy(v) => match v {
                Value::Number(n) => crate::validation::js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
                other => other.to_string(),
            },
            _ => String::new(),
        })
        .collect();
    let mut created_tags = 0i64;
    let mut applied_faces = 0i64;
    for cand in &candidates {
        let name = next_blind_person_name(&existing_names);
        existing_names.push(name.clone());
        let mut item = Map::new();
        item.insert("name".into(), json!(name));
        item.insert("metaId".into(), json!(meta_id));
        let created = tags::bulk_create(conn, &[item]).map_err(e2s)?;
        let tag_id = created
            .get(0)
            .and_then(|t| t.get("id"))
            .map(js_to_number)
            .filter(|n| *n != 0.0 && n.is_finite());
        let Some(tag_id) = tag_id else { continue };
        let tag_id = tag_id as i64;
        created_tags += 1;

        for &fid in &cand.face_ids {
            let Some(face) = prepared.iter().find(|p| p.id == fid) else { continue };
            faces::update_match(conn, fid, Some(tag_id), Some(1.0), Some("manual")).map_err(e2s)?;
            applied_faces += 1;
            if fid == cand.representative_face_id {
                if let Some(json) = &face.embedding_json {
                    let source_path = match &face.crop_path {
                        Some(p) if !p.is_empty() => p.clone(),
                        _ => format!("face:{fid}"),
                    };
                    let _ = face_enrollments::create(conn, tag_id, meta_id, "faceCrop", Some(&source_path), json);
                }
            }
        }
        tags_in_media::bulk_create(conn, &[(media_id, tag_id, meta_id)]).map_err(e2s)?;
    }
    Ok((created_tags, applied_faces, candidates.len() as i64))
}

// ---------------------------------------------------------------------------
// Assign / clear
// ---------------------------------------------------------------------------

/// Error from a face-service call: a thrown `Error(message)` (500 upstream).
pub type ServiceError = String;

fn find_face(conn: &Connection, face_id: f64) -> Result<Option<Value>, String> {
    if !face_id.is_finite() || face_id.fract() != 0.0 {
        return Ok(None);
    }
    faces::find_by_id(conn, face_id as i64).map_err(e2s)
}

/// `assignFaceToPerformer(db, faceId, tagId, {enroll, applyTag, matchScore})`.
pub fn assign_face_to_performer(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    face_id: f64,
    tag_id: f64,
    enroll: bool,
    apply_tag: bool,
    match_score: Option<f64>,
) -> Result<Value, ServiceError> {
    let face = find_face(conn, face_id)?;
    let tag = if tag_id.is_finite() && tag_id.fract() == 0.0 {
        tags::find_by_id(conn, tag_id as i64).map_err(e2s)?
    } else {
        None
    };
    let Some(face) = face else { return Err("Face not found".into()) };
    let meta_id = match tag.as_ref().and_then(|t| t.get("metaId")) {
        None | Some(Value::Null) => return Err("Performer tag not found".into()),
        Some(v) => js_to_number(v) as i64,
    };
    let fid = face_id as i64;
    let tid = tag_id as i64;
    let score = match match_score {
        Some(s) => s,
        None => {
            if apply_tag {
                1.0
            } else {
                let existing = js_to_number(face.get("matchScore").unwrap_or(&Value::Null));
                if existing.is_nan() || existing == 0.0 { 1.0 } else { existing }
            }
        }
    };
    let status = if apply_tag { "manual" } else { "suggested" };
    faces::update_match(conn, fid, Some(tid), Some(score), Some(status)).map_err(e2s)?;
    let media_id = js_to_number(face.get("mediaId").unwrap_or(&Value::Null)) as i64;
    if apply_tag {
        tags_in_media::bulk_create(conn, &[(media_id, tid, meta_id)]).map_err(e2s)?;
    }
    if enroll {
        // try { embeddingJson = face.embedding ? String(face.embedding)
        //       : embeddingToJson(embedImage(crop)) → faceEnrollments.create } catch {}.
        let stored = match face.get("embedding") {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            Some(Value::Number(n)) if n.as_f64().map(|f| f != 0.0).unwrap_or(false) => {
                Some(crate::validation::js_number_to_string(n.as_f64().unwrap()))
            }
            _ => None,
        };
        let embedding_json = stored.or_else(|| {
            crate::services::face_detect::resolve_face_embedding(
                conn,
                db_path,
                databases_root,
                None,
                face.get("cropPath"),
            )
            .map(|e| crate::services::face_scoring::embedding_to_json(&e))
        });
        if let Some(json) = embedding_json {
            let source_path = match face.get("cropPath") {
                Some(Value::String(p)) if !p.is_empty() => p.clone(),
                _ => format!("face:{fid}"),
            };
            let _ = face_enrollments::create(conn, tid, meta_id, "faceCrop", Some(&source_path), &json);
        }
    }
    Ok(json!({"faceId": fid, "tagId": tid, "metaId": meta_id, "mediaId": media_id}))
}

/// `clearFaceMatch(db, faceId)`.
pub fn clear_face_match(conn: &Connection, face_id: f64) -> Result<Value, ServiceError> {
    let Some(face) = find_face(conn, face_id)? else { return Err("Face not found".into()) };
    let fid = face_id as i64;
    faces::update_match(conn, fid, None, None, Some("unmatched")).map_err(e2s)?;
    let media_id = js_to_number(face.get("mediaId").unwrap_or(&Value::Null));
    Ok(json!({"faceId": fid, "mediaId": jnum(media_id), "tagId": null, "matchStatus": "unmatched"}))
}

// ---------------------------------------------------------------------------
// listFacesForMedia
// ---------------------------------------------------------------------------

struct TagResolver<'c> {
    conn: &'c Connection,
    cache: HashMap<i64, Value>,
}

impl<'c> TagResolver<'c> {
    fn resolve(&mut self, tag_id: i64) -> Option<Value> {
        if let Some(t) = self.cache.get(&tag_id) {
            return Some(t.clone());
        }
        let found = tags::find_by_id(self.conn, tag_id).ok().flatten();
        if let Some(t) = &found {
            self.cache.insert(tag_id, t.clone());
        }
        found
    }
}

fn tag_name(tag: Option<&Value>) -> Value {
    match tag.and_then(|t| t.get("name")) {
        None | Some(Value::Null) => Value::Null,
        Some(v) => v.clone(),
    }
}

fn tag_meta_id(tag: Option<&Value>) -> Value {
    match tag.and_then(|t| t.get("metaId")) {
        None | Some(Value::Null) => Value::Null,
        Some(v) => jnum(js_to_number(v)),
    }
}

fn candidate_json(c: &Candidate, tag: Option<&Value>) -> Value {
    let mut m = Map::new();
    m.insert("tagId".into(), json!(c.tag_id));
    m.insert("score".into(), jnum(c.score));
    m.insert("tagName".into(), tag_name(tag));
    m.insert("tagMetaId".into(), tag_meta_id(tag));
    Value::Object(m)
}

/// `listFacesForMedia(db, mediaId, {ensureCrops})`.
pub fn list_faces_for_media(
    conn: &Connection,
    db_path: &str,
    media_id: i64,
    ensure_crops: bool,
) -> Result<Value, String> {
    let settings = get_face_match_settings(conn)?;
    if ensure_crops {
        let _ = crate::services::face_crops::ensure_face_crops_for_media(conn, db_path, media_id);
    }
    let rows = faces::find_by_media_id(conn, media_id).map_err(e2s)?;
    let refs: Vec<EnrollmentRef> = match settings.performer_meta_id.filter(|v| *v != 0) {
        Some(pm) => parse_enrollment_refs(&face_enrollments::find_by_meta_id(conn, pm).map_err(e2s)?),
        None => Vec::new(),
    };
    let mut resolver = TagResolver { conn, cache: HashMap::new() };
    if let Some(pm) = settings.performer_meta_id.filter(|v| *v != 0) {
        for t in tags::find_by_meta_ids(conn, &[pm]).map_err(e2s)? {
            let id = js_to_number(t.get("id").unwrap_or(&Value::Null));
            resolver.cache.insert(id as i64, t);
        }
    }

    struct Listed {
        obj: Map<String, Value>,
        tag_id: Option<i64>,
        match_score: Option<f64>,
        score: f64,
        timestamp: Option<String>,
        candidates: Vec<Candidate>,
        candidates_json: Vec<Value>,
        embedding: Option<Embedding>,
    }

    let limit = settings.candidate_limit;
    let mut listed: Vec<Listed> = Vec::new();
    for row in &rows {
        let embedding = parse_stored_face_embedding(row.get("embedding"));
        let mut cands: Vec<Candidate> = Vec::new();
        let mut cands_json: Vec<Value> = Vec::new();
        if let Some(e) = &embedding {
            if !refs.is_empty() && is_matchable_stored_face(row) {
                cands = find_top_enrollment_matches(e, &refs, limit);
                for c in &cands {
                    let t = resolver.resolve(c.tag_id);
                    cands_json.push(candidate_json(c, t.as_ref()));
                }
            }
        }
        let assigned = tag_id_of(row);
        let primary = assigned.or_else(|| cands.first().map(|c| c.tag_id));
        let tag = primary.and_then(|p| resolver.resolve(p));
        let raw = |k: &str| row.get(k).cloned().unwrap_or(Value::Null);
        let mut obj = Map::new();
        obj.insert("id".into(), jnum(js_to_number(&raw("id"))));
        obj.insert("mediaId".into(), jnum(js_to_number(&raw("mediaId"))));
        for k in ["timestamp", "score", "x", "y", "width", "height", "cropPath"] {
            obj.insert(k.into(), raw(k));
        }
        obj.insert("tagId".into(), assigned.map(Value::from).unwrap_or(Value::Null));
        for k in ["matchScore", "matchStatus", "createdAt"] {
            obj.insert(k.into(), raw(k));
        }
        obj.insert(
            "tagName".into(),
            if assigned.is_some() { tag_name(tag.as_ref()) } else { Value::Null },
        );
        obj.insert(
            "tagMetaId".into(),
            if assigned.is_some() { tag_meta_id(tag.as_ref()) } else { Value::Null },
        );
        listed.push(Listed {
            obj,
            tag_id: assigned,
            match_score: opt_f64(row.get("matchScore")),
            score: js_to_number(&raw("score")),
            timestamp: opt_str(row.get("timestamp")),
            candidates: cands,
            candidates_json: cands_json,
            embedding,
        });
    }

    let clusters = {
        let inputs: Vec<ClusterInput> = listed
            .iter()
            .map(|l| ClusterInput {
                id: js_to_number(l.obj.get("id").unwrap_or(&Value::Null)) as i64,
                tag_id: l.tag_id,
                match_score: l.match_score,
                score: l.score,
                timestamp: l.timestamp.as_deref(),
                candidates: &l.candidates,
                embedding: l.embedding.as_ref(),
            })
            .collect();
        cluster_faces_in_media(&inputs)
    };

    if !refs.is_empty() {
        let mut groups: Vec<(i64, Vec<usize>)> = Vec::new();
        for (i, c) in clusters.iter().enumerate() {
            match groups.iter_mut().find(|(id, _)| *id == c.cluster_id) {
                Some((_, list)) => list.push(i),
                None => groups.push((c.cluster_id, vec![i])),
            }
        }
        for (_, members) in &groups {
            let member_embs: Vec<Option<&Embedding>> = members.iter().map(|&i| listed[i].embedding.as_ref()).collect();
            let avg = average_embeddings(&member_embs);
            let mut query = member_embs.clone();
            query.push(avg.as_ref());
            let top = find_top_enrollment_matches_for_embeddings(&query, &refs, limit);
            if top.is_empty() {
                continue;
            }
            let mut cj = Vec::new();
            for c in &top {
                let t = resolver.resolve(c.tag_id);
                cj.push(candidate_json(c, t.as_ref()));
            }
            let members = members.clone();
            for i in members {
                listed[i].candidates_json = cj.clone();
            }
        }
    }

    let mut out = Vec::with_capacity(listed.len());
    for (i, l) in listed.into_iter().enumerate() {
        let mut obj = l.obj;
        obj.insert("candidates".into(), Value::Array(l.candidates_json));
        let c = &clusters[i];
        obj.insert("clusterId".into(), json!(c.cluster_id));
        obj.insert("clusterFaceIds".into(), json!(c.cluster_face_ids));
        obj.insert("clusterSize".into(), json!(c.cluster_size));
        obj.insert("clusterRepresentative".into(), json!(c.cluster_representative));
        out.push(Value::Object(obj));
    }
    Ok(json!({"mediaId": media_id, "faces": out}))
}

// ---------------------------------------------------------------------------
// iterateFaceMatching
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Counters {
    processed: i64,
    matched: i64,
    applied: i64,
    skipped: i64,
    failed: i64,
}

fn progress_event(c: &Counters, total: i64, extra: Option<(String, i64)>) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!("progress"));
    m.insert("processed".into(), json!(c.processed));
    m.insert("total".into(), json!(total));
    m.insert("remaining".into(), json!((total - c.processed).max(0)));
    m.insert("matched".into(), json!(c.matched));
    m.insert("applied".into(), json!(c.applied));
    m.insert("skipped".into(), json!(c.skipped));
    m.insert("failed".into(), json!(c.failed));
    if let Some((current, media_id)) = extra {
        m.insert("current".into(), json!(current));
        m.insert("mediaId".into(), json!(media_id));
    }
    Value::Object(m)
}

fn int_field(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(|x| x.as_i64()).unwrap_or(0)
}

/// `iterateFaceMatching(db, {force, mediaIds})` → NDJSON events. A thrown error
/// ends the stream with `{type:'error', message}` (the runner's catch).
pub fn iterate_face_matching(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    force: bool,
    media_ids: Option<Vec<f64>>,
) -> Vec<Value> {
    let mut events = Vec::new();
    if let Err(msg) = iterate_face_matching_inner(conn, db_path, databases_root, force, media_ids, &mut events) {
        let msg = if msg.is_empty() { "Some error occurred while matching faces.".to_string() } else { msg };
        events.push(json!({"type": "error", "message": msg}));
    }
    events
}

fn iterate_face_matching_inner(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    force: bool,
    media_ids: Option<Vec<f64>>,
    events: &mut Vec<Value>,
) -> Result<(), String> {
    let settings = get_face_match_settings(conn)?;
    let pm = settings.performer_meta_id.filter(|v| *v != 0);
    let enrollments_count = match pm {
        Some(id) => face_enrollments::count_by_meta_id(conn, id).map_err(e2s)?,
        None => 0,
    };
    let Some(pm) = pm else {
        events.push(json!({"type": "error", "message": "Performer category is not configured."}));
        return Ok(());
    };
    if enrollments_count == 0 {
        events.push(json!({
            "type": "error",
            "message": "No enrolled performer faces. Enroll from performer images first.",
        }));
        return Ok(());
    }

    let (prep_events, err) = face_models::prepare_model(conn, databases_root, FaceModelKind::Embed);
    events.extend(prep_events);
    if let Some(e) = err {
        return Err(e);
    }

    let context = FaceMatchContext {
        settings: settings.clone(),
        enrollments: parse_enrollment_refs(&face_enrollments::find_by_meta_id(conn, pm).map_err(e2s)?),
    };
    let requested: Vec<f64> = match media_ids {
        Some(ids) if !ids.is_empty() => ids,
        _ => faces::find_distinct_media_ids(conn).map_err(e2s)?.into_iter().map(|v| v as f64).collect(),
    };
    let finite: Vec<i64> = requested
        .iter()
        .filter(|v| v.is_finite() && v.fract() == 0.0)
        .map(|v| *v as i64)
        .collect();
    let mut by_id: HashMap<i64, Value> = HashMap::new();
    for row in media::find_by_ids(conn, &finite).map_err(e2s)? {
        if let Some(id) = row.get("id").and_then(|v| v.as_i64()) {
            by_id.insert(id, row);
        }
    }
    let ids: Vec<i64> = requested
        .iter()
        .filter(|v| v.is_finite() && v.fract() == 0.0 && by_id.contains_key(&(**v as i64)))
        .map(|v| *v as i64)
        .collect();
    let total = ids.len() as i64;
    let mut c = Counters::default();
    events.push(progress_event(&c, total, None));
    for id in ids {
        match match_media_faces(conn, db_path, databases_root, id, force, None, Some(&context)) {
            Ok(r) => {
                c.processed += 1;
                c.matched += int_field(&r, "matched");
                c.applied += int_field(&r, "applied");
                c.skipped += int_field(&r, "skipped");
                let has_error = r.get("error").map(truthy).unwrap_or(false);
                if has_error && int_field(&r, "faces") == 0 {
                    c.failed += 1;
                }
            }
            Err(_) => {
                c.processed += 1;
                c.failed += 1;
            }
        }
        let current = by_id
            .get(&id)
            .and_then(|m| m.get("path"))
            .filter(|p| truthy(p))
            .and_then(|p| p.as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| id.to_string());
        events.push(progress_event(&c, total, Some((current, id))));
    }
    let mut m = Map::new();
    m.insert("type".into(), json!("complete"));
    m.insert("processed".into(), json!(c.processed));
    m.insert("total".into(), json!(total));
    m.insert("matched".into(), json!(c.matched));
    m.insert("applied".into(), json!(c.applied));
    m.insert("skipped".into(), json!(c.skipped));
    m.insert("failed".into(), json!(c.failed));
    m.insert("stopped".into(), json!(false));
    events.push(Value::Object(m));
    Ok(())
}
