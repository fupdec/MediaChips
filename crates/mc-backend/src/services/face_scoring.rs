//! `faceMatchScoring.ts` + `shared/faceTimestamp.ts` with Float32Array
//! semantics: embeddings are `Vec<f32>`, every accumulation happens in f64
//! (JS numbers) and is rounded to f32 only where Node stores into a
//! Float32Array.

use serde_json::Value;

use crate::validation::{js_string_to_number, js_to_number};

pub const EMBED_DIM: usize = 512;
pub const MATCH_SCORE_MARGIN: f64 = 0.08;

pub type Embedding = Vec<f32>;

#[derive(Clone, Debug)]
pub struct EnrollmentRef {
    pub tag_id: i64,
    pub embedding: Embedding,
}

#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub tag_id: i64,
    pub score: f64,
}

/// `l2Normalize(values)`.
pub fn l2_normalize_f64(values: &[f64]) -> Embedding {
    let mut sum = 0.0f64;
    for &v in values {
        sum += v * v;
    }
    let mut norm = sum.sqrt();
    if norm == 0.0 || norm.is_nan() {
        norm = 1.0;
    }
    values.iter().map(|&v| (v / norm) as f32).collect()
}

pub fn l2_normalize_f32(values: &[f32]) -> Embedding {
    let as64: Vec<f64> = values.iter().map(|&v| v as f64).collect();
    l2_normalize_f64(&as64)
}

/// `cosineSimilarity(a, b)`.
pub fn cosine(a: &[f32], b: &[f32]) -> f64 {
    let len = a.len().min(b.len());
    let mut sum = 0.0f64;
    for i in 0..len {
        sum += (a[i] as f64) * (b[i] as f64);
    }
    sum
}

/// `embeddingFromJson(value)`.
pub fn embedding_from_json(value: &str) -> Embedding {
    match serde_json::from_str::<Value>(value) {
        Ok(Value::Array(items)) => {
            let nums: Vec<f64> = items.iter().map(js_to_number).collect();
            l2_normalize_f64(&nums)
        }
        _ => vec![0.0f32; EMBED_DIM],
    }
}

/// `averageEmbeddings(embeddings)`.
pub fn average_embeddings(embeddings: &[Option<&Embedding>]) -> Option<Embedding> {
    let usable: Vec<&Embedding> = embeddings.iter().flatten().filter(|e| !e.is_empty()).copied().collect();
    if usable.is_empty() {
        return None;
    }
    if usable.len() == 1 {
        return Some(usable[0].clone());
    }
    let dim = usable[0].len();
    let mut sum = vec![0.0f32; dim];
    for e in &usable {
        let len = dim.min(e.len());
        for i in 0..len {
            sum[i] = ((sum[i] as f64) + (e[i] as f64)) as f32;
        }
    }
    let scale = 1.0f64 / usable.len() as f64;
    for s in sum.iter_mut() {
        *s = ((*s as f64) * scale) as f32;
    }
    Some(l2_normalize_f32(&sum))
}

fn sort_desc(scores: &mut [f64]) {
    scores.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
}

/// `scoreEnrollmentTags(embedding, refs)`: per-tag score in Map insertion order.
pub fn score_enrollment_tags(embedding: &[f32], refs: &[EnrollmentRef]) -> Vec<(i64, f64)> {
    let mut by_tag: Vec<(i64, Vec<f64>)> = Vec::new();
    for r in refs {
        if r.tag_id <= 0 || r.embedding.is_empty() {
            continue;
        }
        let score = cosine(embedding, &r.embedding);
        match by_tag.iter_mut().find(|(t, _)| *t == r.tag_id) {
            Some((_, list)) => list.push(score),
            None => by_tag.push((r.tag_id, vec![score])),
        }
    }
    by_tag
        .into_iter()
        .map(|(tag, mut scores)| {
            sort_desc(&mut scores);
            let s = if scores.len() == 1 { scores[0] } else { scores[0] * 0.7 + scores[1] * 0.3 };
            (tag, s)
        })
        .collect()
}

/// `parseEnrollmentRefs(rows)` over faceEnrollments rows (JSON objects).
pub fn parse_enrollment_refs(rows: &[Value]) -> Vec<EnrollmentRef> {
    let mut out = Vec::new();
    for row in rows {
        let tag_id = js_to_number(row.get("tagId").unwrap_or(&Value::Null));
        if !tag_id.is_finite() || tag_id <= 0.0 {
            continue;
        }
        let raw = match row.get("embedding") {
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        };
        let embedding = embedding_from_json(&raw);
        if embedding.is_empty() {
            continue;
        }
        out.push(EnrollmentRef { tag_id: tag_id as i64, embedding });
    }
    out
}

fn sort_candidates_desc(items: &mut [Candidate]) {
    items.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
}

/// `findTopEnrollmentMatches(embedding, refs, limit)`.
pub fn find_top_enrollment_matches(embedding: &[f32], refs: &[EnrollmentRef], limit: i64) -> Vec<Candidate> {
    let mut items: Vec<Candidate> = score_enrollment_tags(embedding, refs)
        .into_iter()
        .map(|(tag_id, score)| Candidate { tag_id, score })
        .collect();
    sort_candidates_desc(&mut items);
    items.truncate(limit.max(1) as usize);
    items
}

/// `findTopEnrollmentMatchesForEmbeddings(embeddings, refs, limit)`.
pub fn find_top_enrollment_matches_for_embeddings(
    embeddings: &[Option<&Embedding>],
    refs: &[EnrollmentRef],
    limit: i64,
) -> Vec<Candidate> {
    let usable: Vec<&Embedding> = embeddings.iter().flatten().filter(|e| !e.is_empty()).copied().collect();
    if usable.is_empty() {
        return Vec::new();
    }
    let mut frame: Vec<(i64, Vec<f64>)> = Vec::new();
    for e in &usable {
        for (tag, score) in score_enrollment_tags(e, refs) {
            match frame.iter_mut().find(|(t, _)| *t == tag) {
                Some((_, list)) => list.push(score),
                None => frame.push((tag, vec![score])),
            }
        }
    }
    let usable_opts: Vec<Option<&Embedding>> = usable.iter().map(|e| Some(*e)).collect();
    let centroid = average_embeddings(&usable_opts);
    let centroid_scores = centroid.as_ref().map(|c| score_enrollment_tags(c, refs));
    let mut items: Vec<Candidate> = frame
        .into_iter()
        .map(|(tag_id, mut scores)| {
            sort_desc(&mut scores);
            let best = scores[0];
            let top = scores.len().min(3);
            let mut consistency = 0.0f64;
            for s in scores.iter().take(top) {
                consistency += *s;
            }
            consistency /= top as f64;
            let c = centroid_scores
                .as_ref()
                .and_then(|cs| cs.iter().find(|(t, _)| *t == tag_id).map(|(_, s)| *s))
                .unwrap_or(0.0);
            let score = js_max(best, c) * 0.7 + consistency * 0.3;
            Candidate { tag_id, score }
        })
        .collect();
    sort_candidates_desc(&mut items);
    items.truncate(limit.max(1) as usize);
    items
}

/// `Math.max(a, b)` (NaN-propagating).
pub fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

pub struct Pick {
    pub accepted: bool,
    pub ambiguous: bool,
    pub best: Option<Candidate>,
}

/// `pickMatchFromCandidates(candidates, minConfidence)`.
pub fn pick_match_from_candidates(candidates: &[Candidate], min_confidence: f64) -> Pick {
    let best = candidates.first().copied();
    match best {
        Some(b) if !(b.score < min_confidence) => {
            let ambiguous = candidates.get(1).map(|s| (b.score - s.score) < MATCH_SCORE_MARGIN).unwrap_or(false);
            Pick { accepted: !ambiguous, ambiguous, best }
        }
        _ => Pick { accepted: false, ambiguous: false, best },
    }
}

/// `parseFaceTimestampSeconds(value)`.
pub fn parse_face_timestamp_seconds(value: Option<&str>) -> Option<f64> {
    let v = value?;
    if v.is_empty() {
        return None;
    }
    let parts: Vec<f64> = crate::services::clip_runtime::js_trim(v)
        .split(':')
        .map(|p| js_string_to_number(p).unwrap_or(f64::NAN))
        .collect();
    let all_finite = parts.iter().all(|p| p.is_finite());
    if parts.len() == 3 && all_finite {
        return Some(parts[0] * 3600.0 + parts[1] * 60.0 + parts[2]);
    }
    if parts.len() == 2 && all_finite {
        return Some(parts[0] * 60.0 + parts[1]);
    }
    let n = js_string_to_number(v).unwrap_or(f64::NAN);
    if n.is_finite() {
        Some(n)
    } else {
        None
    }
}

/// `embeddingToJson(embedding)` = `JSON.stringify(Array.from(f32))`.
pub fn embedding_to_json(embedding: &[f32]) -> String {
    let mut out = String::from("[");
    let mut buf = ryu_js::Buffer::new();
    for (i, v) in embedding.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let f = *v as f64;
        if f.is_finite() {
            out.push_str(buf.format_finite(f));
        } else {
            out.push_str("null");
        }
    }
    out.push(']');
    out
}
