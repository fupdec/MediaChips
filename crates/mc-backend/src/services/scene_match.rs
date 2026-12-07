//! Port of the pure scene-matching helpers of `packages/plugin-adult`:
//! `utils/sceneFilenameParse.ts`, `utils/sceneMatchScoring.ts` and
//! `server/sceneMatchCascade.ts` (filename parse -> search terms -> ranking).
//!
//! The JS regexes use lookbehind (`(?<!\d)`), which the `regex` crate lacks; the
//! date patterns have a fixed match length, so the look-around checks are done by
//! hand around each candidate (same leftmost result as V8).

use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Map, Value};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedSceneFilename {
    pub studio: Option<String>,
    pub date: Option<String>,
    pub title: String,
    pub query: String,
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

static SEPARATORS: OnceLock<Regex> = OnceLock::new();
static QUALITY: OnceLock<Regex> = OnceLock::new();
static BRACKETS: OnceLock<Regex> = OnceLock::new();
static DASHES: OnceLock<Regex> = OnceLock::new();
static SPACES: OnceLock<Regex> = OnceLock::new();
static EXT: OnceLock<Regex> = OnceLock::new();
static LEAD_BRACKET: OnceLock<Regex> = OnceLock::new();
static DATE_YMD: OnceLock<Regex> = OnceLock::new();
static DATE_YY: OnceLock<Regex> = OnceLock::new();
static NON_ALNUM: OnceLock<Regex> = OnceLock::new();

fn clean(text: &str) -> String {
    let s = re(&SEPARATORS, r"[._]+").replace_all(text, " ");
    let s = re(
        &QUALITY,
        r"(?i)(?-u:\b)(?:2160p|1440p|1080p|720p|480p|4k|8k|uhd|fhd|hd|sd|x264|x265|h264|h265|hevc|avc|webrip|web[- ]?dl|bluray|bdrip|dvdrip|hdr|sdr|mp4|mkv)(?-u:\b)",
    )
    .replace_all(&s, " ");
    let s = re(&BRACKETS, r"[\[\](){}]").replace_all(&s, " ");
    let s = re(&DASHES, r"\s+-\s+|\s+-+|-+\s+").replace_all(&s, " ");
    let s = re(&SPACES, r"\s+").replace_all(&s, " ");
    s.trim().to_string()
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn is_real_date(y: i64, m: i64, d: i64) -> bool {
    if !(1..=12).contains(&m) || d < 1 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    d <= days[(m - 1) as usize]
}

/// First match of a fixed-length date regex not preceded/followed by an ASCII digit.
fn find_date<'a>(regex: &Regex, text: &'a str) -> Option<regex::Captures<'a>> {
    let mut start = 0;
    while start <= text.len() {
        let caps = regex.captures_at(text, start)?;
        let m = caps.get(0).unwrap();
        let before_ok = !text[..m.start()].chars().next_back().is_some_and(|c| c.is_ascii_digit());
        let after_ok = !text[m.end()..].chars().next().is_some_and(|c| c.is_ascii_digit());
        if before_ok && after_ok {
            return Some(caps);
        }
        start = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// `parseSceneFilename(filename)`.
pub fn parse_scene_filename(filename: &str) -> ParsedSceneFilename {
    let normalized = filename.replace('\\', "/");
    let base = normalized.rsplit('/').next().unwrap_or("");
    let no_ext = re(&EXT, r"(?i)\.[a-z0-9]{2,4}$").replace(base, "").into_owned();

    let mut studio: Option<String> = None;
    let mut rest = no_ext;

    if let Some(c) = re(&LEAD_BRACKET, r"^\s*\[([^\]]{2,60})\]\s*(.*)$").captures(&rest) {
        let cleaned = clean(&c[1]);
        studio = if cleaned.is_empty() { None } else { Some(cleaned) };
        rest = c[2].to_string();
    }

    let mut date: Option<String> = None;
    let mut before = String::new();
    let mut after = rest.clone();

    let ymd_re = re(
        &DATE_YMD,
        r"((?:19|20)[0-9]{2})[-._ ](0[1-9]|1[0-2])[-._ ](0[1-9]|[12][0-9]|3[01])",
    );
    if let Some(c) = find_date(ymd_re, &rest) {
        let (y, m, d) = (c[1].parse::<i64>().unwrap(), c[2].parse::<i64>().unwrap(), c[3].parse::<i64>().unwrap());
        if is_real_date(y, m, d) {
            let whole = c.get(0).unwrap();
            date = Some(format!("{y}-{m:02}-{d:02}"));
            before = rest[..whole.start()].to_string();
            after = rest[whole.end()..].to_string();
        }
    }

    if date.is_none() {
        let yy_re = re(&DATE_YY, r"([0-9]{2})[-. ](0[1-9]|1[0-2])[-. ](0[1-9]|[12][0-9]|3[01])");
        if let Some(c) = find_date(yy_re, &rest) {
            let whole = c.get(0).unwrap();
            if utf16_len(&clean(&rest[..whole.start()])) >= 2 {
                let y = 2000 + c[1].parse::<i64>().unwrap();
                let (m, d) = (c[2].parse::<i64>().unwrap(), c[3].parse::<i64>().unwrap());
                if is_real_date(y, m, d) && y <= crate::services::tag_photos::current_year() + 1 {
                    date = Some(format!("{y}-{m:02}-{d:02}"));
                    before = rest[..whole.start()].to_string();
                    after = rest[whole.end()..].to_string();
                }
            }
        }
    }

    if date.is_some() && studio.is_none() {
        let guess = clean(&before);
        studio = if guess.is_empty() { None } else { Some(guess) };
    }

    let title = clean(if date.is_some() { &after } else { &rest });
    let query = [studio.clone().unwrap_or_default(), title.clone()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();

    ParsedSceneFilename { studio, date, title, query }
}

/// `String(v || '')` for the media name fields.
fn truthy_str(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) if n.as_f64().is_some_and(|f| f != 0.0) => {
            Some(crate::validation::js_number_to_string(n.as_f64().unwrap()))
        }
        Some(Value::Bool(true)) => Some("true".into()),
        Some(Value::Object(_)) | Some(Value::Array(_)) => Some(String::new()),
        _ => None,
    }
}

/// `parseMediaFilename(media)`: basename, else the last path segment, else name.
pub fn parse_media_filename(media: &Value) -> ParsedSceneFilename {
    let from_path = truthy_str(media.get("path"))
        .unwrap_or_default()
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let file_name = truthy_str(media.get("basename"))
        .or(if from_path.is_empty() { None } else { Some(from_path) })
        .or_else(|| truthy_str(media.get("name")))
        .unwrap_or_default();
    parse_scene_filename(&file_name)
}

/// `buildSceneSearchTerms(parsed, clientQuery)`: unique non-empty terms in order.
pub fn build_scene_search_terms(parsed: &ParsedSceneFilename, client_query: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    [parsed.query.as_str(), parsed.title.as_str(), client_query.trim()]
        .iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && seen.insert(t.clone()))
        .collect()
}

// ---------------------------------------------------------------------------
// Scoring
// ---------------------------------------------------------------------------

pub const SCENE_MATCH_HIGH: f64 = 0.85;
pub const SCENE_MATCH_MEDIUM: f64 = 0.5;

/// `normalizeMatchText(text)`.
pub fn normalize_match_text(text: &str) -> String {
    let stripped: String = text.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    let lower = stripped.to_lowercase();
    re(&NON_ALNUM, r"[^a-z0-9]+").replace_all(&lower, " ").trim().to_string()
}

fn tokens(text: &str) -> HashSet<String> {
    normalize_match_text(text).split(' ').filter(|t| t.len() > 1).map(str::to_string).collect()
}

pub fn title_similarity(a: &str, b: &str) -> f64 {
    let (ta, tb) = (tokens(a), tokens(b));
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let common = ta.iter().filter(|t| tb.contains(*t)).count();
    common as f64 / ta.len().min(tb.len()) as f64
}

pub fn duration_similarity(media_sec: f64, scene_sec: f64) -> f64 {
    let diff = (media_sec - scene_sec).abs() / media_sec.max(scene_sec);
    if diff <= 0.02 {
        1.0
    } else if diff <= 0.05 {
        0.6
    } else if diff <= 0.1 {
        0.2
    } else {
        0.0
    }
}

fn studio_similarity(parsed: &str, scene: &str) -> f64 {
    let a = normalize_match_text(parsed).replace(' ', "");
    let b = normalize_match_text(scene).replace(' ', "");
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b || a.contains(&b) || b.contains(&a) {
        1.0
    } else {
        0.0
    }
}

/// JS `Number(value)` for a JSON value.
fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
        Some(_) => f64::NAN,
    }
}

/// Truthy JSON value rendered with `String(v)` (None when falsy).
fn truthy_text(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            (f != 0.0 && !f.is_nan()).then(|| crate::validation::js_number_to_string(f))
        }
        Some(Value::Bool(true)) => Some("true".into()),
        Some(Value::Object(_)) => Some("[object Object]".into()),
        Some(Value::Array(a)) => Some(a.iter().map(|x| truthy_text(Some(x)).unwrap_or_default()).collect::<Vec<_>>().join(",")),
        _ => None,
    }
}

/// `signals` / `durationMismatch` are kept for parity with the TS type.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SceneMatchScore {
    pub score: f64,
    pub confidence: &'static str,
    pub signals: usize,
    pub duration_mismatch: bool,
}

/// `scoreSceneMatch({durationSec, parsed}, scene)`.
pub fn score_scene_match(parsed: &ParsedSceneFilename, duration_sec: f64, scene: &Value) -> SceneMatchScore {
    let mut parts: Vec<(f64, f64)> = Vec::new(); // (weight, value)
    let mut duration_mismatch = false;

    let query_text = if parsed.title.is_empty() { &parsed.query } else { &parsed.title };
    if !query_text.is_empty() {
        if let Some(title) = truthy_text(scene.get("title")) {
            parts.push((0.4, title_similarity(query_text, &title)));
        }
    }

    let scene_sec = js_number(scene.get("duration"));
    if duration_sec > 0.0 && scene_sec > 0.0 {
        let sim = duration_similarity(duration_sec, scene_sec);
        parts.push((0.3, sim));
        duration_mismatch = sim == 0.0;
    }

    if let Some(studio) = parsed.studio.as_deref() {
        if let Some(name) = truthy_text(scene.get("studio").and_then(|s| s.get("name"))) {
            parts.push((0.15, studio_similarity(studio, &name)));
        }
    }

    let scene_date = truthy_text(scene.get("release_date")).or_else(|| truthy_text(scene.get("date")));
    if let (Some(date), Some(scene_date)) = (parsed.date.as_deref(), scene_date) {
        let prefix: String = String::from_utf16_lossy(&scene_date.encode_utf16().take(10).collect::<Vec<_>>());
        parts.push((0.15, if date == prefix { 1.0 } else { 0.0 }));
    }

    if parts.is_empty() {
        return SceneMatchScore { score: 0.0, confidence: "low", signals: 0, duration_mismatch };
    }

    let weight_sum = parts.iter().fold(0.0, |sum, (w, _)| sum + w);
    let score = parts.iter().fold(0.0, |sum, (w, v)| sum + w * v) / weight_sum;

    let confidence = if score >= SCENE_MATCH_HIGH && parts.len() >= 2 && !duration_mismatch {
        "high"
    } else if score >= SCENE_MATCH_MEDIUM {
        "medium"
    } else {
        "low"
    };

    SceneMatchScore { score, confidence, signals: parts.len(), duration_mismatch }
}

/// `rankTextMatches({scenes, parsed, durationSec, limit})` ->
/// `{data, matches, autoApplySceneId}` as separate values.
pub fn rank_text_matches(
    scenes: Vec<Value>,
    parsed: &ParsedSceneFilename,
    duration_sec: f64,
    limit: usize,
) -> (Vec<Value>, Vec<Value>, Value) {
    let mut ranked: Vec<(usize, Value, SceneMatchScore)> = scenes
        .into_iter()
        .enumerate()
        .map(|(i, scene)| {
            let m = score_scene_match(parsed, duration_sec, &scene);
            (i, scene, m)
        })
        .collect();
    ranked.sort_by(|x, y| {
        y.2.score.partial_cmp(&x.2.score).unwrap_or(std::cmp::Ordering::Equal).then(x.0.cmp(&y.0))
    });

    // pickAutoApplyCandidate(ranked, 0.15)
    let auto = match ranked.first() {
        Some(best) if best.2.confidence == "high" => match ranked.get(1) {
            Some(second) if best.2.score - second.2.score < 0.15 => None,
            _ => Some(best.1.get("id").cloned().unwrap_or(Value::Null)),
        },
        _ => None,
    };

    let top: Vec<_> = ranked.into_iter().take(limit).collect();
    let matches = top
        .iter()
        .map(|(_, scene, m)| {
            let mut entry = Map::new();
            if let Some(id) = scene.get("id") {
                entry.insert("sceneId".into(), id.clone());
            }
            entry.insert("score".into(), json!((m.score * 1000.0).round() / 1000.0));
            entry.insert("confidence".into(), Value::String(m.confidence.into()));
            Value::Object(entry)
        })
        .collect();
    let data = top.into_iter().map(|(_, scene, _)| scene).collect();
    (data, matches, auto.unwrap_or(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str) -> ParsedSceneFilename {
        parse_scene_filename(name)
    }

    #[test]
    fn parses_studio_date_title() {
        let r = p("C:\\videos\\Brazzers.2023.05.14.Some.Title.1080p.mp4");
        assert_eq!(r.studio.as_deref(), Some("Brazzers"));
        assert_eq!(r.date.as_deref(), Some("2023-05-14"));
        assert_eq!(r.title, "Some Title");
        assert_eq!(r.query, "Brazzers Some Title");
    }

    #[test]
    fn parses_bracket_studio_and_short_date() {
        let r = p("[My Studio] Cool_Scene_720p.mkv");
        assert_eq!(r.studio.as_deref(), Some("My Studio"));
        assert_eq!(r.date, None);
        assert_eq!(r.title, "Cool Scene");
        let r = p("SiteName.23.05.14.Title.Here.mp4");
        assert_eq!(r.studio.as_deref(), Some("SiteName"));
        assert_eq!(r.date.as_deref(), Some("2023-05-14"));
        assert_eq!(r.title, "Title Here");
        // no prefix -> short date ignored
        assert_eq!(p("12 05 03 abc.mp4").date, None);
        // invalid calendar date stays in the title
        assert_eq!(p("Site 2023-02-30 X.mp4").date, None);
        // digits glued to the date are not a date
        assert_eq!(p("Site 12023-05-14 X.mp4").date, None);
    }

    #[test]
    fn dash_and_quality_cleanup() {
        assert_eq!(p("Studio - Title - Part [HEVC] (x265).mp4").title, "Studio Title Part");
    }

    #[test]
    fn search_terms_dedup() {
        let parsed = p("Some.Title.mp4");
        assert_eq!(build_scene_search_terms(&parsed, "  Some Title "), vec!["Some Title".to_string()]);
    }

    #[test]
    fn scoring_and_ranking() {
        let parsed = p("Brazzers.2023.05.14.Some.Title.mp4");
        let good = json!({"id": "a", "title": "Some Title", "duration": 600, "studio": {"name": "Brazzers"}, "date": "2023-05-14"});
        let bad = json!({"id": "b", "title": "Other", "duration": 100});
        let s = score_scene_match(&parsed, 605.0, &good);
        assert_eq!(s.confidence, "high");
        assert!((s.score - 1.0).abs() < 1e-12);
        let (data, matches, auto) = rank_text_matches(vec![bad, good], &parsed, 605.0, 24);
        assert_eq!(data[0]["id"], "a");
        assert_eq!(matches[0]["score"], json!(1.0));
        assert_eq!(matches[1]["score"], json!(0.0));
        assert_eq!(auto, json!("a"));
    }

    #[test]
    fn normalize_strips_accents() {
        assert_eq!(normalize_match_text("Café  Ñoño!"), "cafe nono");
    }
}
