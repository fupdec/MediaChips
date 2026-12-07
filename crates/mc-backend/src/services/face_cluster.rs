//! `faceCluster.ts` `clusterFacesInMedia(items)`: union-find over the faces of
//! one media, linking by assigned tag, shared candidates, or embedding cosine.

use crate::services::face_scoring::{cosine, parse_face_timestamp_seconds, Candidate, Embedding};

pub const FACE_CLUSTER_SIMILARITY: f64 = 0.34;
pub const FACE_CLUSTER_UNMATCHED_SIMILARITY: f64 = 0.28;
pub const FACE_CLUSTER_TEMPORAL_SIMILARITY: f64 = 0.22;
pub const FACE_CLUSTER_TEMPORAL_WINDOW_SEC: f64 = 20.0;
pub const FACE_CLUSTER_CANDIDATE_SCORE: f64 = 0.28;

/// The fields `clusterFacesInMedia` reads from each item.
pub struct ClusterInput<'a> {
    pub id: i64,
    pub tag_id: Option<i64>,
    /// `Number(item.matchScore)`: None = null (0) / NaN.
    pub match_score: Option<f64>,
    pub score: f64,
    pub timestamp: Option<&'a str>,
    pub candidates: &'a [Candidate],
    pub embedding: Option<&'a Embedding>,
}

#[derive(Clone, Debug)]
pub struct ClusterInfo {
    pub cluster_id: i64,
    pub cluster_face_ids: Vec<i64>,
    pub cluster_size: usize,
    pub cluster_representative: bool,
}

fn find(parent: &mut [usize], index: usize) -> usize {
    let mut current = index;
    while parent[current] != current {
        current = parent[current];
    }
    let mut cursor = index;
    while parent[cursor] != current {
        let next = parent[cursor];
        parent[cursor] = current;
        cursor = next;
    }
    current
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let ra = find(parent, a);
    let rb = find(parent, b);
    if ra != rb {
        parent[rb] = ra;
    }
}

fn pos_tag(t: Option<i64>) -> Option<i64> {
    t.filter(|v| *v > 0)
}

fn top_candidate(item: &ClusterInput) -> Option<Candidate> {
    let best = item.candidates.first()?;
    if best.tag_id <= 0 {
        return None;
    }
    Some(*best)
}

fn shares_candidate(left: &ClusterInput, right: &ClusterInput) -> bool {
    let mut left_tags: Vec<i64> = Vec::new();
    for c in left.candidates {
        if c.tag_id <= 0 || c.score < FACE_CLUSTER_CANDIDATE_SCORE {
            continue;
        }
        left_tags.push(c.tag_id);
    }
    if left_tags.is_empty() {
        return false;
    }
    right
        .candidates
        .iter()
        .any(|c| c.tag_id > 0 && !(c.score < FACE_CLUSTER_CANDIDATE_SCORE) && left_tags.contains(&c.tag_id))
}

fn embedding_threshold(left: &ClusterInput, right: &ClusterInput) -> f64 {
    let lt = pos_tag(left.tag_id);
    let rt = pos_tag(right.tag_id);
    if let (Some(a), Some(b)) = (lt, rt) {
        if a != b {
            return f64::INFINITY;
        }
    }
    if lt.is_none() && rt.is_none() {
        let a = parse_face_timestamp_seconds(left.timestamp);
        let b = parse_face_timestamp_seconds(right.timestamp);
        if let (Some(a), Some(b)) = (a, b) {
            if (a - b).abs() <= FACE_CLUSTER_TEMPORAL_WINDOW_SEC {
                return FACE_CLUSTER_TEMPORAL_SIMILARITY;
            }
        }
        return FACE_CLUSTER_UNMATCHED_SIMILARITY;
    }
    FACE_CLUSTER_SIMILARITY
}

fn quality(item: &ClusterInput) -> f64 {
    let m = item.match_score.filter(|v| v.is_finite()).unwrap_or(0.0);
    let d = if item.score.is_finite() { item.score } else { 0.0 };
    m * 10.0 + d
}

/// `clusterFacesInMedia(items)` → cluster info per input index.
pub fn cluster_faces_in_media(items: &[ClusterInput]) -> Vec<ClusterInfo> {
    let n = items.len();
    if n == 0 {
        return Vec::new();
    }
    let mut parent: Vec<usize> = (0..n).collect();
    for i in 0..n {
        for j in (i + 1)..n {
            let left = &items[i];
            let right = &items[j];
            let lt = pos_tag(left.tag_id);
            let rt = pos_tag(right.tag_id);
            if let (Some(a), Some(b)) = (lt, rt) {
                if a == b {
                    union(&mut parent, i, j);
                }
                continue;
            }
            if let Some(a) = lt {
                if right.candidates.iter().any(|c| c.tag_id == a && !(c.score < FACE_CLUSTER_CANDIDATE_SCORE)) {
                    union(&mut parent, i, j);
                    continue;
                }
            }
            if let Some(b) = rt {
                if left.candidates.iter().any(|c| c.tag_id == b && !(c.score < FACE_CLUSTER_CANDIDATE_SCORE)) {
                    union(&mut parent, i, j);
                    continue;
                }
            }
            if let (Some(lc), Some(rc)) = (top_candidate(left), top_candidate(right)) {
                if lc.tag_id == rc.tag_id
                    && !(lc.score < FACE_CLUSTER_CANDIDATE_SCORE)
                    && !(rc.score < FACE_CLUSTER_CANDIDATE_SCORE)
                {
                    union(&mut parent, i, j);
                    continue;
                }
            }
            if shares_candidate(left, right) {
                union(&mut parent, i, j);
                continue;
            }
            if let (Some(le), Some(re)) = (left.embedding, right.embedding) {
                let sim = cosine(le, re);
                if sim >= embedding_threshold(left, right) {
                    union(&mut parent, i, j);
                }
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..n {
        let root = find(&mut parent, i);
        match groups.iter_mut().find(|(r, _)| *r == root) {
            Some((_, list)) => list.push(i),
            None => groups.push((root, vec![i])),
        }
    }
    let mut result: Vec<Option<ClusterInfo>> = vec![None; n];
    for (seq, (_, indexes)) in groups.iter().enumerate() {
        let cluster_id = seq as i64 + 1;
        let ids: Vec<i64> = indexes.iter().map(|&i| items[i].id).collect();
        let mut best = indexes[0];
        for &i in indexes {
            if quality(&items[i]) > quality(&items[best]) {
                best = i;
            }
        }
        for &i in indexes {
            result[i] = Some(ClusterInfo {
                cluster_id,
                cluster_face_ids: ids.clone(),
                cluster_size: ids.len(),
                cluster_representative: i == best,
            });
        }
    }
    result.into_iter().map(|r| r.expect("every index is grouped")).collect()
}
