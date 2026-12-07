//! Local AI assist modes `regex` / `filter` / `meta`: faithful ports of
//! `api/services/localAiAssistNormalize.ts` (prompt builders + normalizers),
//! `api/services/localAiAssistPatterns.ts`, the backend subset of
//! `shared/localAiAssistFilterGoal.ts` (deterministic goal → filter rows) and
//! the pieces of `shared/pathParser/regexMeta.ts` / `regexGenerator.ts` they
//! use. JS regex literals run verbatim through [`super::js_re`].

use serde_json::{json, Map, Value};

use crate::paths::js_trim;
use crate::services::js_re::{self, JsMatch};
use crate::services::js_regex_validate::validate_path_regex;
use crate::services::local_ai::{context_get, truthy, value_text};
use crate::services::media_items_loader::js_number_from_f64;
use crate::services::scraper::v8_stringify;
use crate::validation::js_string_to_number;

// ---------------------------------------------------------------------------
// JS value helpers

/// `obj.key` for an object (anything else → `undefined`).
fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_object().and_then(|m| m.get(key))
}

/// `String(v || fallback)`.
fn or_str_d(v: Option<&Value>, fallback: &str) -> String {
    match v {
        Some(x) if truthy(Some(x)) => value_text(x),
        _ => fallback.to_string(),
    }
}

/// `String(v || '')`.
fn or_str(v: Option<&Value>) -> String {
    or_str_d(v, "")
}

/// `String(v)` (`undefined` → `"undefined"`).
fn s_of(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(x) => value_text(x),
    }
}

/// `v ?? null`-style nullish check.
fn nullish(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null))
}

fn trim(s: &str) -> String {
    js_trim(s).to_string()
}

fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `s.slice(0, n)` in UTF-16 units.
fn slice16(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}

fn stringify_str(s: &str) -> String {
    v8_stringify(&Value::String(s.to_string()))
}

fn t(src: &str, flags: &str, text: &str) -> bool {
    js_re::test(src, flags, text)
}

fn m(src: &str, flags: &str, text: &str) -> Option<JsMatch> {
    js_re::exec(src, flags, text)
}

/// Truthy capture `match[i]` (`undefined` and `''` are falsy).
fn cap(mm: &JsMatch, i: usize) -> Option<&str> {
    mm.get(i).filter(|s| !s.is_empty())
}

fn num(f: f64) -> Value {
    js_number_from_f64(f)
}

// ---------------------------------------------------------------------------
// localAiAssistPatterns

/// `stripRegexDelimiters(pattern)`.
fn strip_regex_delimiters(pattern: &str) -> String {
    let trimmed = trim(pattern);
    if let Some(mm) = m(r"^\/([\s\S]+)\/([gimsuy]+)$", "", &trimmed) {
        return mm.get(1).unwrap_or("").to_string();
    }
    trimmed
}

/// `asStringArray(value, limit)`.
fn as_string_array(value: Option<&Value>, limit: usize) -> Vec<String> {
    let Some(Value::Array(a)) = value else { return Vec::new() };
    let mut out = Vec::new();
    for item in a {
        let text = trim(&or_str(Some(item)));
        if text.is_empty() {
            continue;
        }
        out.push(text);
        if out.len() >= limit {
            break;
        }
    }
    out
}

fn looks_like_filesystem_path(pattern: &str) -> bool {
    if t(r"^(\/Users\/|\/home\/|[A-Za-z]:[\\/])", "", pattern) {
        return true;
    }
    t(r"^\/Media\/", "", pattern) && !t(r"[\\^$*+?[\](){}|.]", "", pattern)
}

/// `s.replace(/\\(.)/g, '$1')`.
fn unescape_backslashes(s: &str) -> String {
    js_re::replace_with(r"\\(.)", "", s, true, |mm| mm.get(1).unwrap_or("").to_string())
}

fn looks_like_echoed_sample(pattern: &str, sample: &str) -> bool {
    let raw_pattern = trim(pattern);
    let raw_sample = trim(sample);
    if raw_pattern.is_empty() || raw_sample.is_empty() {
        return false;
    }
    if raw_pattern == raw_sample {
        return true;
    }
    let unescaped = unescape_backslashes(&raw_pattern);
    if unescaped == raw_sample {
        return true;
    }
    if len16(&raw_sample) >= 12 && len16(&unescaped) >= 12 {
        let sample_core = raw_sample.replace('\\', "/").to_lowercase();
        let pattern_core = unescaped.replace('\\', "/").to_lowercase();
        if pattern_core == sample_core {
            return true;
        }
        let (sl, pl) = (len16(&sample_core) as f64, len16(&pattern_core) as f64);
        if sample_core.contains(&pattern_core) && pl / sl > 0.7 {
            return true;
        }
        if pattern_core.contains(&sample_core) && sl / pl > 0.7 {
            return true;
        }
    }
    false
}

fn looks_like_path_shaped_pattern(pattern: &str) -> bool {
    let raw = trim(pattern);
    if raw.is_empty() {
        return false;
    }
    let unescaped = unescape_backslashes(&raw);
    if t(r"^(\/Users\/|\/home\/|\/Media\/|[A-Za-z]:[\\/])", "", &unescaped) {
        return true;
    }
    let slash_count = unescaped.matches('/').count();
    if slash_count >= 2 && (t(r"\.[a-z0-9]{2,4}$", "i", &unescaped) || raw.contains("\\.")) {
        return true;
    }
    slash_count >= 3 && len16(&unescaped) > 24
}

/// `extractPrimaryCaptureGroup(pattern)` (UTF-16 indexing like JS).
fn extract_primary_capture_group(pattern: &str) -> Option<String> {
    let raw: Vec<u16> = pattern.encode_utf16().collect();
    let (bs, lp, rp, q) = (b'\\' as u16, b'(' as u16, b')' as u16, b'?' as u16);
    let mut depth: i64 = 0;
    let mut start: i64 = -1;
    let mut i = 0usize;
    while i < raw.len() {
        let ch = raw[i];
        if ch == bs {
            i += 2;
            continue;
        }
        if ch == lp {
            let is_special = raw.get(i + 1) == Some(&q);
            if depth == 0 && !is_special {
                start = i as i64;
            }
            depth += 1;
            i += 1;
            continue;
        }
        if ch == rp {
            depth -= 1;
            if depth == 0 && start >= 0 {
                let group = &raw[start as usize..=i];
                return if group.len() > 2 { Some(String::from_utf16_lossy(group)) } else { None };
            }
        }
        i += 1;
    }
    None
}

fn shrink_path_shaped_pattern(pattern: &str) -> String {
    let raw = trim(pattern);
    if !looks_like_path_shaped_pattern(&raw) {
        return raw;
    }
    match extract_primary_capture_group(&raw) {
        Some(g) if len16(&g) + 8 < len16(&raw) => g,
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// regexMeta / regexGenerator (the pieces the assist uses)

/// `applyPathRegexReplace(match, template)`.
fn apply_path_regex_replace(mm: &JsMatch, template: &str) -> String {
    let raw_template = if template.is_empty() { "$1" } else { template };
    js_re::replace_with(r"\$(\d+|\$)", "", raw_template, true, |tok| {
        let group = tok.get(1).unwrap_or("");
        if group == "$" {
            return "$".into();
        }
        let index = group.parse::<f64>().unwrap_or(f64::INFINITY);
        if index == 1.0 && mm.groups.len() <= 1 {
            return mm.get(0).unwrap_or("").to_string();
        }
        if index < mm.groups.len() as f64 {
            mm.get(index as usize).unwrap_or("").to_string()
        } else {
            String::new()
        }
    })
}

pub(crate) fn unique_tag_names(names: Vec<String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for name in names {
        let trimmed = trim(&name);
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(trimmed);
    }
    out
}

pub(crate) fn tag_names_from_regex_match(mm: &JsMatch, template: &str) -> Vec<String> {
    let replaced = trim(&apply_path_regex_replace(mm, template));
    if !replaced.is_empty() {
        return vec![replaced];
    }
    let names: Vec<String> = (1..mm.groups.len())
        .map(|i| trim(mm.get(i).unwrap_or("")))
        .filter(|s| !s.is_empty())
        .collect();
    if !names.is_empty() {
        return unique_tag_names(names);
    }
    let full = trim(mm.full());
    if full.is_empty() { Vec::new() } else { vec![full] }
}

/// `extractPathRegexTagName(filePath, {type:'array', parser:true, pathRegex, pathRegexReplace, pathRegexEnabled:true})`.
fn extract_path_regex_tag_name(file_path: &str, path_regex: &str, replace: &str) -> Option<String> {
    let pattern = trim(path_regex);
    if pattern.is_empty() {
        return None;
    }
    let normalized = file_path.replace('\\', "/");
    let mut names = Vec::new();
    for mm in js_re::match_all(&pattern, "iu", &normalized) {
        names.extend(tag_names_from_regex_match(&mm, replace));
    }
    unique_tag_names(names).into_iter().next()
}

/// `testRegexMatch(pattern, sample).ok` (flags `'i'`).
fn test_regex_match_ok(pattern: &str, sample: &str) -> bool {
    let trimmed = trim(pattern);
    if trimmed.is_empty() {
        return false;
    }
    js_re::exec(&trimmed, "i", sample).is_some()
}

/// `escapeRegExp(value)`.
fn escape_reg_exp(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    for c in value.chars() {
        if ".*+?^${}()|[]\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `generatePathRegexFromSample(samplePath, captureText)` → (pathRegex, replace, kind).
fn generate_path_regex_from_sample(sample_path: &str, capture_text: &str) -> Option<(String, String, &'static str)> {
    let needle = trim(capture_text);
    if needle.is_empty() {
        return None;
    }
    let normalized = sample_path.replace('\\', "/");
    let lower_path: Vec<u16> = normalized.to_lowercase().encode_utf16().collect();
    let lower_needle_s = needle.to_lowercase();
    let lower_needle: Vec<u16> = lower_needle_s.encode_utf16().collect();
    let index = if lower_needle.is_empty() {
        Some(0)
    } else {
        lower_path.windows(lower_needle.len()).position(|w| w == lower_needle.as_slice())
    }?;
    let norm16: Vec<u16> = normalized.encode_utf16().collect();
    let before = if index > 0 { norm16.get(index - 1).copied() } else { None };
    let after = norm16.get(index + len16(&needle)).copied();
    let is = |c: Option<u16>, ch: char| c == Some(ch as u16);
    if is(before, '[') && is(after, ']') {
        return Some((r"\[([^\]]+)\]".into(), "$1".into(), "brackets"));
    }
    if is(before, '(') && is(after, ')') {
        return Some((r"\(([^)]+)\)".into(), "$1".into(), "parentheses"));
    }
    if t(r"^\d+$", "", &needle) {
        if let Some(sm) = m(r"s(\d+)e\d+", "i", &normalized) {
            if sm.get(1) == Some(needle.as_str()) {
                return Some((r"s(\d+)e\d+".into(), "Season $1".into(), "season"));
            }
        }
    }
    if let Some(fm) = m(r"[/\\]([^/\\]+)[/\\][^/\\]+$", "i", &normalized) {
        if fm.get(1).unwrap_or("").to_lowercase() == lower_needle_s {
            return Some((r"([^/\\]+)(?=[/\\][^/\\]+$)".into(), "$1".into(), "literal"));
        }
    }
    Some((format!("({})", escape_reg_exp(&needle)), "$1".into(), "literal"))
}

// ---------------------------------------------------------------------------
// localAiAssistFilterGoal (backend subset)

fn days_from_civil(y: i64, mo: i64, d: i64) -> i64 {
    let y = if mo <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    (if mo <= 2 { y + 1 } else { y }, mo, d)
}

/// `toISOString().slice(0, 10)` for a day number.
fn iso_day(days: i64) -> String {
    let (y, mo, d) = civil_from_days(days);
    let year = if (0..=9999).contains(&y) {
        format!("{y:04}")
    } else if y < 0 {
        format!("-{:06}", -y)
    } else {
        format!("+{y:06}")
    };
    slice16(&format!("{year}-{mo:02}-{d:02}"), 10)
}

/// `new Date(`${s}T00:00:00.000Z`)` → day number (V8 accepts days 1–31 and
/// rolls over), `None` = Invalid Date.
fn parse_iso_day(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<i64> {
        let part = &s[r];
        if part.bytes().all(|c| c.is_ascii_digit()) { part.parse().ok() } else { None }
    };
    let (y, mo, d) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, mo, 1) + d - 1)
}

/// `shiftDateIso(todayIso, dayDelta)`.
fn shift_date_iso(today_iso: &str, day_delta: f64) -> String {
    let head = slice16(today_iso, 10);
    match parse_iso_day(&head) {
        Some(days) => iso_day(days + day_delta as i64),
        None => head,
    }
}

fn utc_today_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    iso_day(secs.div_euclid(86_400))
}

/// `resolveTodayIso(context)`.
fn resolve_today_iso(context: &Value) -> String {
    let raw = or_str(context_get(context, "today"));
    if t(r"^(\d{4}-\d{2}-\d{2})", "", &raw) {
        return slice16(&raw, 10);
    }
    utc_today_iso()
}

/// `parseRelativeDays(text)`.
fn parse_relative_days(text: &str) -> Option<f64> {
    let raw = trim(text).to_lowercase();
    if raw.is_empty() {
        return None;
    }
    if let Some(nm) = m(
        r"(\d+)\s*(days?|day|дн\.?|дня|дней|день|weeks?|week|недел[яиь]?|months?|month|месяц(?:а|ев)?|years?|year|год(?:а|у)?|лет)",
        "i",
        &raw,
    ) {
        let amount: f64 = nm.get(1).unwrap_or("").parse().unwrap_or(f64::NAN);
        if !amount.is_finite() || amount <= 0.0 {
            return None;
        }
        let unit = nm.get(2).unwrap_or("").to_lowercase();
        if t(r"^day|^дн|^день|^дня|^дней", "", &unit) {
            return Some(amount);
        }
        if t(r"^week|^недел", "", &unit) {
            return Some(amount * 7.0);
        }
        if t(r"^month|^месяц", "", &unit) {
            return Some(amount * 30.0);
        }
        if t(r"^year|^год|^лет", "", &unit) {
            return Some(amount * 365.0);
        }
    }
    if t(r"последн\w*\s+месяц|за\s+месяц|for\s+a\s+month|past\s+month|\bmonth\b|месяц|monat|mois|\bmes\b|mês|一个月|1\s*か\s*月|か月", "", &raw) {
        if t(r"этом\s+месяц|this\s+month|текущ\w*\s+месяц|diesen\s+monat|ce\s+mois|este\s+mes|este\s+mês|今月|本月", "", &raw) {
            return None;
        }
        return Some(30.0);
    }
    if t(r"последн\w*\s+недел|за\s+недел|for\s+a\s+week|past\s+week|\bweek\b|недел|woche|semaine|semana|週間|一周", "", &raw) {
        if t(r"этой\s+недел|this\s+week|текущ\w*\s+недел|diese\s+woche|cette\s+semaine|esta\s+semana|今週|本周", "", &raw) {
            return None;
        }
        return Some(7.0);
    }
    if t(r"последн\w*\s+год|за\s+год|for\s+a\s+year|past\s+year|\byear\b|\bгод\b|\bлет\b", "", &raw) {
        if t(r"этом\s+год|this\s+year|текущ\w*\s+год", "", &raw) {
            return None;
        }
        return Some(365.0);
    }
    if t(r"\btoday\b|сегодня", "", &raw) {
        return Some(0.0);
    }
    None
}

fn is_watch_related_goal(goal: &str) -> bool {
    t(r"смотр|watch|viewed|просмотр|unwatched|haven'?t\s+watched|not\s+watched|never\s+watched|nicht\s+gesehen|pas\s+vu|no\s+visto|não\s+assist|見ていない|未观看", "i", goal)
}

fn is_negated_watch_goal(goal: &str) -> bool {
    t(r"не\s*смотр|не\s*просмотр|unwatched|haven'?t\s+watched|not\s+watched|never\s+watched|without\s+watch|непросмотр|nicht\s+gesehen|seit\s+.*nicht\s+gesehen|pas\s+vu|no\s+visto|não\s+assist|見ていない|未观看", "i", goal)
}

fn is_never_watched_goal(goal: &str) -> bool {
    t(r"никогда\s+не\s+смотр|never\s+watched|непросмотрен|unwatched|zero\s+views|0\s+views|без\s+просмотр", "i", goal)
}

fn has_favorite_intent(goal: &str) -> bool {
    t(r"избран|favorite|favourite|\bliked\b|favorit|favoris|favoritos|お気に入り|收藏", "i", goal)
}

fn has_rating_intent(goal: &str) -> bool {
    t(r"рейтинг|rating|\bstars?\b|зв[её]зд|bewertung|\bnote\b|valoraci[oó]n|avalia[cç][aã]o|評価|评分", "i", goal)
}

fn has_duration_intent(goal: &str) -> bool {
    t(r"длительность|duration|длиннее|короче|минут|minutes?|\bmins?\b|час(?:а|ов)?\b|min\.?|分钟|分", "i", goal)
}

fn has_path_intent(goal: &str) -> bool {
    t(r"путь|path|folder|папк|under\s+folder|в\s+папк", "i", goal)
}

fn has_added_date_intent(goal: &str) -> bool {
    t(r"добавлен|date\s+added|created|дата\s+добавлен|недавно\s+добав|hinzugefügt|ajouté|añadido|adicionado|追加|添加", "i", goal)
}

fn has_updated_date_intent(goal: &str) -> bool {
    t(r"обновл|редактир|date\s+updated|updated\s+at|edited|editing\s+date|дата\s+редакт|дата\s+обновл", "i", goal)
}

fn has_name_intent(goal: &str) -> bool {
    t(r"(?:^|[\s,;])(?:имя|name|filename|файл(?:а)?\s+имя|в\s+имени)", "i", goal)
        || t(r"имя\s*(?:файла|содержит|like|:|=)", "i", goal)
}

fn has_bookmark_intent(goal: &str) -> bool {
    t(r"закладк|bookmark", "i", goal)
}

fn has_resolution_intent(goal: &str) -> bool {
    t(r"\b(?:\d{3,4}p|4k|8k|uhd|full\s*hd|fhd|\bhd\b|разрешен|resolution|высот|width|height|ширин)\b", "i", goal)
}

fn has_filesize_intent(goal: &str) -> bool {
    t(r"размер|filesize|file\s*size|\b\d+(?:[.,]\d+)?\s*(?:mb|gb|kb|миб|гиб)\b", "i", goal)
}

fn has_ext_intent(goal: &str) -> bool {
    t(r"формат|extension|\bext\b|\.?(mp4|mkv|avi|mov|wmv|webm|m4v|mp3|flac|jpg|jpeg|png|webp)\b", "i", goal)
}

fn has_views_count_intent(goal: &str) -> bool {
    if is_negated_watch_goal(goal) || is_never_watched_goal(goal) {
        return false;
    }
    if t(r"(?:просмотр(?:ов|а|ы)?|views|aufrufe|vues|vistas|visualiza[cç][oõ]es|再生回数|观看次数)\s*(?:>=|<=|>|<|=|≥|≤)\s*\d+", "i", goal) {
        return true;
    }
    if t(r"\d+\s*\+?\s*(?:просмотр(?:ов|а)?|views|aufrufe|vues|vistas|visualiza[cç][oõ]es)\b", "i", goal) {
        return true;
    }
    t(r"(?:больше|меньше|over|under|at\s+least|more\s+than|less\s+than)\s*\d+\s*(?:просмотр|views)", "i", goal)
}

fn has_resume_intent(goal: &str) -> bool {
    t(r"недосмотр|не\s*досмотр|continue\s+watch|in\s+progress|с\s+прогресс|есть\s+прогресс|resume(?:\s+time)?|частично\s+смотр|начат\w*\s+смотр|watching\s+progress|angefangen|en\s+cours|a\s+medias|em\s+progresso|視聴途中|未看完", "i", goal)
}

fn has_codec_intent(goal: &str) -> bool {
    t(r"(?:^|[\s,;])(?:кодек|codec)\b", "i", goal)
        || t(r"\b(h\.?26[45]|hevc|avc|av1|vp9|vp8|aac|flac|opus|prores|xvid|mpeg-?[24]?)\b", "i", goal)
}

fn has_bitrate_intent(goal: &str) -> bool {
    t(r"битрейт|bitrate|\b\d+(?:[.,]\d+)?\s*(?:kbps|mbps|mbit|kbit)\b", "i", goal)
}

fn has_fps_intent(goal: &str) -> bool {
    t(r"(?:^|[\s,;])(?:fps|framerate|кадр(?:ов)?(?:\/|\\)?с|частота\s+кадр)", "i", goal) || t(r"\b\d{2,3}\s*fps\b", "i", goal)
}

fn is_numeric_meta_param(param: Option<&Value>) -> bool {
    matches!(param, Some(Value::Number(_))) || t(r"^\d+$", "", &s_of(param))
}

fn is_array_meta_field(field: &Value) -> bool {
    or_str(get(field, "type")) == "array" && is_numeric_meta_param(get(field, "param"))
}

fn clean_value_token(raw: &str) -> String {
    let s = trim(raw);
    let s = js_re::replace_literal(r#"^["'`]+|["'`]+$"#, "", &s, true, "");
    let s = js_re::replace_literal(r"\s+", "", &s, true, " ");
    trim(&s)
}

fn split_value_list(raw: &str) -> Vec<String> {
    raw.split([',', ';', '|']).map(clean_value_token).filter(|p| !p.is_empty()).collect()
}

fn field_by_param<'a>(fields: &[&'a Value], param: &str) -> Option<&'a Value> {
    fields.iter().copied().find(|f| s_of(get(f, "param")) == param)
}

fn field_by_name<'a>(fields: &[&'a Value], name: &str) -> Option<&'a Value> {
    let key = trim(name).to_lowercase();
    if key.is_empty() {
        return None;
    }
    fields.iter().copied().find(|f| trim(&or_str(get(f, "name"))).to_lowercase() == key)
}

fn find_tags_field<'a>(fields: &[&'a Value]) -> Option<&'a Value> {
    field_by_name(fields, "Tags")
        .or_else(|| field_by_name(fields, "Tag"))
        .or_else(|| field_by_name(fields, "Теги"))
        .or_else(|| field_by_name(fields, "Тег"))
        .or_else(|| fields.iter().copied().find(|f| is_array_meta_field(f) && t("tag", "i", &or_str(get(f, "name")))))
}

fn push_filter(out: &mut Vec<Value>, field: Option<&Value>, cond: &str, val: Value) {
    let Some(field) = field else { return };
    out.push(json!({
        "param": get(field, "param").cloned().unwrap_or(Value::Null),
        "type": or_str_d(get(field, "type"), "string"),
        "cond": cond,
        "val": val,
        "active": true,
    }));
}

fn start_of_week_iso(today_iso: &str) -> String {
    let day = match parse_iso_day(today_iso) {
        Some(days) => match (days + 4).rem_euclid(7) {
            0 => 7,
            d => d,
        },
        None => 7,
    };
    shift_date_iso(today_iso, (1 - day) as f64)
}

/// `resolveCalendarStart(goal, todayIso)`.
fn resolve_calendar_start(goal: &str, today_iso: &str) -> Option<String> {
    let raw = goal.to_lowercase();
    if t(r"этом\s+месяц|this\s+month|текущ\w*\s+месяц|diesen\s+monat|ce\s+mois|este\s+mes|este\s+mês|今月|本月", "", &raw) {
        return Some(format!("{}-01", slice16(today_iso, 7)));
    }
    if t(r"этой\s+недел|this\s+week|текущ\w*\s+недел|diese\s+woche|cette\s+semaine|esta\s+semana|今週|本周", "", &raw) {
        return Some(start_of_week_iso(today_iso));
    }
    if t(r"этом\s+год|this\s+year|текущ\w*\s+год|dieses\s+jahr|cette\s+année|este\s+año|este\s+ano|今年", "", &raw) {
        return Some(format!("{}-01-01", slice16(today_iso, 4)));
    }
    None
}

fn parse_compare_op(raw: Option<&str>) -> &'static str {
    match trim(raw.unwrap_or("")).as_str() {
        "≥" => ">=",
        "≤" => "<=",
        "≠" | "!=" => "!==",
        ">" => ">",
        "<" => "<",
        ">=" => ">=",
        "<=" => "<=",
        "=" | "==" => "=",
        _ => ">=",
    }
}

/// `parseNumberToken(raw)` (`Number(String(raw).replace(',', '.'))`, finite).
fn parse_number_token(raw: &str) -> Option<f64> {
    let s = raw.replacen(',', ".", 1);
    js_string_to_number(&s).filter(|f| f.is_finite())
}

fn duration_to_seconds(amount: f64, unit: Option<&str>) -> f64 {
    let u = unit.unwrap_or("").to_lowercase();
    if t(r"^час|^hour|^hr", "", &u) {
        return amount * 3600.0;
    }
    if t(r"^мин|^min", "", &u) {
        return amount * 60.0;
    }
    if t(r"^сек|^sec", "", &u) {
        return amount;
    }
    if u.is_empty() {
        return amount * 60.0;
    }
    amount
}

fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `availableFields` filtered to `field && field.param != null`.
fn available_fields(context: &Value) -> Vec<&Value> {
    match context_get(context, "availableFields") {
        Some(Value::Array(a)) => a.iter().filter(|f| !nullish(get(f, "param"))).collect(),
        _ => Vec::new(),
    }
}

/// `synthesizeFiltersFromGoal(context)`.
fn synthesize_filters_from_goal(context: &Value) -> Vec<Value> {
    let goal = trim(&or_str(context_get(context, "goal")));
    if goal.is_empty() {
        return Vec::new();
    }
    let fields = available_fields(context);
    if fields.is_empty() {
        return Vec::new();
    }
    let g = goal.as_str();
    let today = resolve_today_iso(context);
    let mut out: Vec<Value> = Vec::new();

    if has_favorite_intent(g) {
        let negated = t(r"не\s*избран|not\s+favorite|unfavorite|non-?favorite", "i", g);
        push_filter(&mut out, field_by_param(&fields, "favorite"), if negated { "!=" } else { "=" }, json!(!negated));
    }
    if has_rating_intent(g) {
        let mm = m(r"(?:рейтинг|rating)\s*(>=|<=|>|<|=|≥|≤)?\s*(\d+(?:[.,]\d+)?)", "i", g)
            .or_else(|| m(r"(\d+(?:[.,]\d+)?)\s*\+?\s*(?:звезд|stars?)", "i", g))
            .or_else(|| m(r"(?:выше|over|at\s+least)\s*(\d+(?:[.,]\d+)?)", "i", g));
        if let Some(mm) = mm {
            if let Some(amount) = parse_number_token(cap(&mm, 2).or(mm.get(1)).unwrap_or("")) {
                let op = if cap(&mm, 2).is_some() { parse_compare_op(mm.get(1)) } else { ">=" };
                push_filter(&mut out, field_by_param(&fields, "rating"), op, num(amount));
            }
        }
    }
    if is_never_watched_goal(g) && parse_relative_days(g).is_none() && resolve_calendar_start(g, &today).is_none() {
        push_filter(&mut out, field_by_param(&fields, "views"), "=", json!(0));
    }
    if has_views_count_intent(g) {
        let mm = m(r"(?:просмотр(?:ов|а|ы)?|views)\s*(>=|<=|>|<|=|≥|≤)\s*(\d+(?:[.,]\d+)?)", "i", g)
            .or_else(|| m(r"(\d+(?:[.,]\d+)?)\s*\+?\s*(?:просмотр(?:ов|а)?|views)\b", "i", g))
            .or_else(|| m(r"(?:больше|over|at\s+least|more\s+than)\s*(\d+(?:[.,]\d+)?)\s*(?:просмотр|views)", "i", g))
            .or_else(|| m(r"(?:меньше|under|less\s+than)\s*(\d+(?:[.,]\d+)?)\s*(?:просмотр|views)", "i", g));
        if let Some(mm) = mm {
            if let Some(amount) = parse_number_token(cap(&mm, 2).or(mm.get(1)).unwrap_or("")) {
                let whole = mm.full();
                let op = if cap(&mm, 2).is_some() {
                    parse_compare_op(mm.get(1))
                } else if t(r"меньше|under|less\s+than", "i", whole) {
                    "<"
                } else if whole.contains('+') {
                    ">="
                } else if t(r"больше|over|at\s+least|more\s+than", "i", whole) {
                    ">"
                } else {
                    ">="
                };
                push_filter(&mut out, field_by_param(&fields, "views"), op, num(amount));
            }
        }
    }
    if has_resume_intent(g) {
        let negated = t(r"без\s+прогресс|no\s+progress|not\s+started|не\s+начат|без\s+недосмотр", "i", g);
        push_filter(&mut out, field_by_param(&fields, "time"), if negated { "=" } else { ">" }, json!(0));
    }
    if is_watch_related_goal(g) {
        let viewed_at = field_by_param(&fields, "viewedAt");
        let calendar_start = resolve_calendar_start(g, &today);
        let relative_days = parse_relative_days(g);
        let neg = if is_negated_watch_goal(g) { "<" } else { ">=" };
        if let (Some(f), Some(start)) = (viewed_at, &calendar_start) {
            push_filter(&mut out, Some(f), neg, json!(start));
        } else if let (Some(f), Some(days)) = (viewed_at, relative_days) {
            push_filter(&mut out, Some(f), neg, json!(shift_date_iso(&today, -days)));
        } else if !is_negated_watch_goal(g) && !is_never_watched_goal(g) && t(r"просмотренн|viewed|watched", "i", g) {
            push_filter(&mut out, field_by_param(&fields, "views"), ">", json!(0));
        }
    }
    if has_duration_intent(g) {
        synthesize_duration_filters(&mut out, g, &fields);
    }
    if has_filesize_intent(g) {
        synthesize_filesize_filters(&mut out, g, &fields);
    }
    if has_ext_intent(g) {
        synthesize_ext_filters(&mut out, g, &fields);
    }
    if has_codec_intent(g) {
        synthesize_codec_filters(&mut out, g, &fields);
    }
    if has_bitrate_intent(g) {
        synthesize_bitrate_filters(&mut out, g, &fields);
    }
    if has_fps_intent(g) {
        synthesize_fps_filters(&mut out, g, &fields);
    }
    if has_path_intent(g) {
        let mm = m(r#"(?:путь|path|folder|папк[аеиу]?|under\s+folder)\s*(?:contains|like|включает|:|=)?\s*["'`]?([^"'`\n,;]+)["'`]?"#, "i", g);
        let folder = trim(mm.as_ref().and_then(|x| x.get(1)).unwrap_or(""));
        if len16(&folder) >= 2 && !t(r"^(contains|like|включает)$", "i", &folder) {
            if let Some(path_field) = field_by_param(&fields, "path") {
                let cond = if t(r"папк|folder|under", "i", g) && !t(r"like|содерж", "i", g) { "under folder" } else { "like" };
                push_filter(&mut out, Some(path_field), cond, json!(folder));
            }
        }
    }
    for (intent, param) in [(has_added_date_intent(g), "createdAt"), (has_updated_date_intent(g), "updatedAt")] {
        if !intent {
            continue;
        }
        let calendar_start = resolve_calendar_start(g, &today);
        let relative_days = parse_relative_days(g).or_else(|| if t(r"недавно|recent", "i", g) { Some(30.0) } else { None });
        let field = field_by_param(&fields, param);
        if let (Some(f), Some(start)) = (field, &calendar_start) {
            push_filter(&mut out, Some(f), ">=", json!(start));
        } else if let (Some(f), Some(days)) = (field, relative_days) {
            push_filter(&mut out, Some(f), ">=", json!(shift_date_iso(&today, -days)));
        }
    }
    if has_name_intent(g) {
        let mm = m(r#"(?:имя(?:\s+файла)?|name|filename)\s*(?:contains|like|содержит|:|=)?\s*["'`]?([^"'`\n,;]+)"#, "i", g);
        let token = clean_value_token(mm.as_ref().and_then(|x| x.get(1)).unwrap_or(""));
        if len16(&token) >= 2 {
            push_filter(&mut out, field_by_param(&fields, "name"), "like", json!(token));
        }
    }
    if has_bookmark_intent(g) {
        let bookmark = field_by_param(&fields, "bookmark");
        if t(r"без\s+заклад|no\s+bookmark|empty\s+bookmark|без\s+bookmark", "i", g) {
            push_filter(&mut out, bookmark, "is null", Value::Null);
        } else {
            let mm = m(r#"(?:закладк\w*|bookmark)\s*[:=]?\s*["'`]?([^"'`\n,;]+)"#, "i", g);
            let token = clean_value_token(mm.as_ref().and_then(|x| x.get(1)).unwrap_or(""));
            if !token.is_empty() && !t(r"^(есть|yes|true|on)$", "i", &token) {
                push_filter(&mut out, bookmark, "like", json!(token));
            } else {
                push_filter(&mut out, bookmark, "not null", Value::Null);
            }
        }
    }
    if has_resolution_intent(g) {
        synthesize_resolution_filters(&mut out, g, &fields);
    }
    synthesize_meta_field_filters(&mut out, g, &fields);
    dedupe_filters_by_param(out)
}

const UNIT_LONG: &str = r"(мин(?:ут(?:ы|а)?)?|minutes?|mins?|сек(?:унд(?:ы|а)?)?|seconds?|час(?:а|ов)?|hours?|hrs?)";

fn synthesize_duration_filters(out: &mut Vec<Value>, g: &str, fields: &[&Value]) {
    let Some(duration) = field_by_param(fields, "duration") else { return };
    let range = m(&format!(r"(?:от|from)\s*(\d+(?:[.,]\d+)?)\s*(?:до|to|-|—)\s*(\d+(?:[.,]\d+)?)\s*{UNIT_LONG}?"), "i", g)
        .or_else(|| m(r"(\d+(?:[.,]\d+)?)\s*[-–—]\s*(\d+(?:[.,]\d+)?)\s*(мин(?:ут(?:ы|а)?)?|minutes?|mins?|сек|seconds?|час(?:а|ов)?|hours?)", "i", g));
    if let Some(r) = range {
        let a = parse_number_token(r.get(1).unwrap_or(""));
        let b = parse_number_token(r.get(2).unwrap_or(""));
        if let (Some(a), Some(b)) = (a, b) {
            let unit = r.get(3);
            let lo = duration_to_seconds(a.min(b), unit);
            let hi = duration_to_seconds(a.max(b), unit);
            push_filter(out, Some(duration), ">=", num(lo));
            push_filter(out, Some(duration), "<=", num(hi));
            return;
        }
    }
    let mm = m(
        r"(?:длительность|duration|длиннее|короче)\s*(>=|<=|>|<|=|≥|≤)?\s*(\d+(?:[.,]\d+)?)\s*(мин(?:ут(?:ы|а)?)?|minutes?|mins?|сек(?:унд(?:ы|а)?)?|seconds?|secs?|час(?:а|ов)?|hours?|hrs?)?",
        "i",
        g,
    )
    .or_else(|| m(r"(\d+(?:[.,]\d+)?)\s*(мин(?:ут(?:ы|а)?)?|minutes?|mins?|сек(?:унд(?:ы|а)?)?|seconds?|час(?:а|ов)?|hours?)", "i", g));
    let Some(mm) = mm else { return };
    let Some(amount) = parse_number_token(cap(&mm, 2).or(mm.get(1)).unwrap_or("")) else { return };
    let mut op = parse_compare_op(mm.get(1));
    if t(r"короче|shorter|under|менее", "i", g) && cap(&mm, 1).is_none() {
        op = "<";
    }
    if t(r"длиннее|longer|over|более", "i", g) && cap(&mm, 1).is_none() {
        op = ">";
    }
    push_filter(out, Some(duration), op, num(duration_to_seconds(amount, mm.get(3))));
}

fn filesize_to_bytes(amount: f64, unit: &str) -> f64 {
    let u = if unit.is_empty() { "mb".to_string() } else { unit.to_lowercase() };
    if t(r"^gb|^гиб|^gi", "", &u) {
        return js_round(amount * 1024.0 * 1024.0 * 1024.0);
    }
    if t(r"^kb|^киб|^ki", "", &u) {
        return js_round(amount * 1024.0);
    }
    js_round(amount * 1024.0 * 1024.0)
}

fn synthesize_filesize_filters(out: &mut Vec<Value>, g: &str, fields: &[&Value]) {
    let Some(filesize) = field_by_param(fields, "filesize") else { return };
    if let Some(sized) = m(r"(?:размер|filesize|file\s*size)\s*(>=|<=|>|<|=|≥|≤)?\s*(\d+(?:[.,]\d+)?)\s*(mb|gb|kb|миб|гиб|mib|gib)?", "i", g) {
        let Some(amount) = parse_number_token(sized.get(2).unwrap_or("")) else { return };
        let mut op = parse_compare_op(sized.get(1));
        if t(r"меньше|under|smaller|ниже", "i", g) && cap(&sized, 1).is_none() {
            op = "<";
        }
        if t(r"больше|over|larger|выше", "i", g) && cap(&sized, 1).is_none() {
            op = ">";
        }
        let unit = cap(&sized, 3).unwrap_or("mb");
        push_filter(out, Some(filesize), if op == "=" { ">=" } else { op }, num(filesize_to_bytes(amount, unit)));
        return;
    }
    let Some(bare) = m(r"(\d+(?:[.,]\d+)?)\s*(mb|gb|kb|миб|гиб|mib|gib)\b", "i", g) else { return };
    let Some(amount) = parse_number_token(bare.get(1).unwrap_or("")) else { return };
    let mut op = ">=";
    if t(r"меньше|under|smaller|ниже", "i", g) {
        op = "<";
    }
    if t(r"больше|over|larger|выше", "i", g) {
        op = ">";
    }
    push_filter(out, Some(filesize), op, num(filesize_to_bytes(amount, bare.get(2).unwrap_or(""))));
}

fn unique_strings(values: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in values {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

fn synthesize_ext_filters(out: &mut Vec<Value>, g: &str, fields: &[&Value]) {
    let Some(ext) = field_by_param(fields, "ext") else { return };
    let listed = m(r"(?:формат|extension|\bext\b)\s*[:=]?\s*([a-z0-9.,\s]+)", "i", g);
    let from_list: Vec<String> = match listed.as_ref().and_then(|x| cap(x, 1)) {
        Some(l) => split_value_list(l)
            .into_iter()
            .map(|item| item.strip_prefix('.').unwrap_or(&item).to_lowercase())
            .filter(|s| !s.is_empty())
            .collect(),
        None => Vec::new(),
    };
    let found: Vec<String> = js_re::match_all(r"\b(mp4|mkv|avi|mov|wmv|webm|m4v|mp3|flac|jpg|jpeg|png|webp)\b", "i", g)
        .iter()
        .map(|x| x.get(1).unwrap_or("").to_lowercase())
        .collect();
    let picked = if from_list.is_empty() { found } else { from_list };
    let values = unique_strings(picked.into_iter().filter(|s| !s.is_empty()).collect());
    if !values.is_empty() {
        push_filter(out, Some(ext), "in", json!(values));
    }
}

fn normalize_codec_token(raw: &str) -> String {
    let token = js_re::replace_literal(r"\s+", "", &clean_value_token(raw).to_lowercase(), true, "");
    if token.is_empty() {
        return token;
    }
    if t(r"^h\.?265$|^hevc$", "", &token) {
        return "hevc".into();
    }
    if t(r"^h\.?264$|^avc$", "", &token) {
        return "h264".into();
    }
    token
}

fn synthesize_codec_filters(out: &mut Vec<Value>, g: &str, fields: &[&Value]) {
    let Some(codec) = field_by_param(fields, "codec") else { return };
    let labeled = m(r"(?:кодек|codec)\s*[:=]?\s*([a-z0-9.\/,\s-]+)", "i", g);
    let from_label: Vec<String> = match labeled.as_ref().and_then(|x| cap(x, 1)) {
        Some(l) => split_value_list(l).iter().map(|s| normalize_codec_token(s)).filter(|s| !s.is_empty()).collect(),
        None => Vec::new(),
    };
    let found: Vec<String> = js_re::match_all(r"\b(h\.?26[45]|hevc|avc|av1|vp9|vp8|aac|flac|opus|prores|xvid|mpeg-?[24]?)\b", "i", g)
        .iter()
        .map(|x| normalize_codec_token(x.get(1).unwrap_or("")))
        .filter(|s| !s.is_empty())
        .collect();
    let values = unique_strings(if from_label.is_empty() { found } else { from_label });
    if let Some(first) = values.first().filter(|s| !s.is_empty()) {
        push_filter(out, Some(codec), "like", json!(first));
    }
}

fn bitrate_to_kbps(amount: f64, unit: Option<&str>) -> f64 {
    let u = unit.unwrap_or("").to_lowercase();
    if t(r"^mbps|^mbit", "", &u) {
        return amount * 1000.0;
    }
    amount
}

fn synthesize_bitrate_filters(out: &mut Vec<Value>, g: &str, fields: &[&Value]) {
    let Some(bitrate) = field_by_param(fields, "bitrate") else { return };
    let mm = m(r"(?:битрейт|bitrate)\s*(>=|<=|>|<|=|≥|≤)?\s*(\d+(?:[.,]\d+)?)\s*(kbps|mbps|mbit|kbit)?", "i", g)
        .or_else(|| m(r"(\d+(?:[.,]\d+)?)\s*(kbps|mbps|mbit|kbit)\b", "i", g));
    let Some(mm) = mm else { return };
    let Some(amount) = parse_number_token(cap(&mm, 2).or(mm.get(1)).unwrap_or("")) else { return };
    let op = if cap(&mm, 2).is_some() { parse_compare_op(mm.get(1)) } else { ">=" };
    let unit = cap(&mm, 3).or(mm.get(2));
    push_filter(out, Some(bitrate), if op == "=" { ">=" } else { op }, num(bitrate_to_kbps(amount, unit)));
}

fn synthesize_fps_filters(out: &mut Vec<Value>, g: &str, fields: &[&Value]) {
    let Some(fps) = field_by_param(fields, "fps") else { return };
    let mm = m(r"(?:fps|framerate|кадр(?:ов)?(?:\/|\\)?с|частота\s+кадр\w*)\s*(>=|<=|>|<|=|≥|≤)?\s*(\d+(?:[.,]\d+)?)", "i", g)
        .or_else(|| m(r"(\d{2,3})\s*fps\b", "i", g));
    let Some(mm) = mm else { return };
    let Some(amount) = parse_number_token(cap(&mm, 2).or(mm.get(1)).unwrap_or("")) else { return };
    let op = if cap(&mm, 2).is_some() { parse_compare_op(mm.get(1)) } else { ">=" };
    push_filter(out, Some(fps), op, num(amount));
}

fn synthesize_resolution_filters(out: &mut Vec<Value>, g: &str, fields: &[&Value]) {
    let height = field_by_param(fields, "height");
    let width = field_by_param(fields, "width");
    let exact = t(r"(?:^|[\s,;])(?:только|exactly|exact)(?=[\s,;]|$)", "i", g)
        || t(r"\b={1,2}\s*(?:4320|2160|1440|1080|720|480)p?\b", "i", g);
    let height_cond = if exact { "=" } else { ">=" };
    if let Some(labeled) = m(r"\b(4320|2160|1440|1080|720|480)p\b", "i", g) {
        let px: f64 = labeled.get(1).unwrap_or("").parse().unwrap_or(f64::NAN);
        push_filter(out, height, height_cond, num(px));
        return;
    }
    if t(r"\b(?:8k|4320)\b", "i", g) {
        push_filter(out, height, height_cond, json!(4320));
        return;
    }
    if t(r"\b(?:4k|uhd|2160)\b", "i", g) {
        push_filter(out, height, height_cond, json!(2160));
        return;
    }
    if t(r"\b(?:full\s*hd|fhd|1080)\b", "i", g) {
        push_filter(out, height, height_cond, json!(1080));
        return;
    }
    if t(r"\b(?:hd|720)\b", "i", g) && !t(r"full\s*hd|fhd", "i", g) {
        push_filter(out, height, height_cond, json!(720));
        return;
    }
    if let Some(hm) = m(r"(?:высот\w*|height)\s*(>=|<=|>|<|=|≥|≤)?\s*(\d{3,4})", "i", g) {
        if let Some(amount) = parse_number_token(hm.get(2).unwrap_or("")) {
            push_filter(out, height, parse_compare_op(hm.get(1)), num(amount));
        }
    }
    if let Some(wm) = m(r"(?:ширин\w*|width)\s*(>=|<=|>|<|=|≥|≤)?\s*(\d{3,4})", "i", g) {
        if let Some(amount) = parse_number_token(wm.get(2).unwrap_or("")) {
            push_filter(out, width, parse_compare_op(wm.get(1)), num(amount));
        }
    }
}

fn array_cond_from_goal(goal: &str, around: &str) -> &'static str {
    let blob = format!("{goal} {around}").to_lowercase();
    if t(r"not\s+in|кроме|exclude|исключ|without\s+tag|без\s+тег", "", &blob) {
        return "not in";
    }
    if t(r"in\s+only|только|exclusive|exclusively", "", &blob) {
        return "in only";
    }
    if t(r"in\s+all|все\s+из|all\s+of", "", &blob) {
        return "in all";
    }
    "in"
}

fn truncate_at_next_field_assignment(value: &str, current_name: &str, field_names: &[String]) -> String {
    let mut next = value.to_string();
    for other in field_names {
        if other.to_lowercase() == current_name.to_lowercase() || len16(other) < 2 {
            continue;
        }
        let src = format!(r"[,|;]\s*{}\s*[:=]", escape_reg_exp(other));
        if let Some(cut) = js_re::search(&src, "i", &next) {
            next.truncate(cut);
        }
    }
    trim(&next)
}

fn synthesize_meta_field_filters(out: &mut Vec<Value>, g: &str, fields: &[&Value]) {
    let mut named: Vec<&Value> = fields.iter().copied().filter(|f| len16(&trim(&or_str(get(f, "name")))) >= 2).collect();
    named.sort_by(|a, b| len16(&s_of(get(b, "name"))).cmp(&len16(&s_of(get(a, "name")))));
    let field_names: Vec<String> = named.iter().map(|f| trim(&or_str(get(f, "name")))).collect();
    for field in &named {
        let field = *field;
        let name = trim(&or_str(get(field, "name")));
        let ty = or_str_d(get(field, "type"), "string");
        let esc = escape_reg_exp(&name);
        let is_list = ty == "array" || ty == "string";
        if t(&format!(r"(?:без|empty|no|missing|ohne|sans|sin|sem|无|なし|без\s+значен)\s+{esc}"), "i", g)
            || t(&format!(r"{esc}\s+(?:пуст\w*|empty|is\s+null|без\s+значен|なし)"), "i", g)
        {
            if is_list {
                push_filter(out, Some(field), "is null", Value::Null);
                continue;
            }
        }
        if t(&format!(r"{esc}\s+(?:заполнен\w*|not\s+null|is\s+set)"), "i", g)
            || t(&format!(r"(?:есть\s+значен\w*|has\s+value)\s+{esc}"), "i", g)
        {
            if is_list {
                push_filter(out, Some(field), "not null", Value::Null);
                continue;
            }
        }
        if ty == "array" && is_array_meta_field(field) {
            let excluded = m(&format!(r#"(?:кроме|exclude|without|без\s+тег(?:а|ов)?|not)\s+{esc}\s*[:=]\s*["']?([^"'\n;]+)"#), "i", g)
                .or_else(|| m(&format!(r#"{esc}\s*(?:кроме|exclude|without|not)\s*[:=]\s*["']?([^"'\n;]+)"#), "i", g));
            if let Some(v) = excluded.as_ref().and_then(|x| cap(x, 1)) {
                let clipped = truncate_at_next_field_assignment(v, &name, &field_names);
                let values: Vec<String> = split_value_list(&clipped).into_iter().filter(|s| len16(s) >= 2).collect();
                if !values.is_empty() {
                    push_filter(out, Some(field), "not in", json!(values));
                    continue;
                }
            }
            let assigned = m(&format!(r#"{esc}\s*[:=]\s*["']?([^"'\n;]+)"#), "i", g).or_else(|| {
                m(&format!(r#"(?:тег(?:и)?|tags?)\s+[:=]?\s*["']?([^"'\n,;]+)["']?\s+(?:в|in|для|from)\s+{esc}"#), "i", g)
            });
            if let Some(a) = &assigned {
                if let Some(v) = cap(a, 1) {
                    let clipped = truncate_at_next_field_assignment(v, &name, &field_names);
                    let values: Vec<String> = split_value_list(&clipped).into_iter().filter(|s| len16(s) >= 2).collect();
                    if !values.is_empty() {
                        push_filter(out, Some(field), array_cond_from_goal(g, a.full()), json!(values));
                    }
                }
            }
            continue;
        }
        let param = s_of(get(field, "param"));
        if ty == "string" && !["name", "path", "bookmark"].contains(&param.as_str()) {
            let assigned = m(&format!(r#"{esc}\s*[:=]\s*["']?([^"'\n,;]+)"#), "i", g);
            let raw = assigned.as_ref().and_then(|x| cap(x, 1)).unwrap_or("");
            let token = clean_value_token(&truncate_at_next_field_assignment(raw, &name, &field_names));
            if len16(&token) >= 2 {
                push_filter(out, Some(field), "like", json!(token));
            }
            continue;
        }
        if ty == "number" || ty == "rating" {
            if ["rating", "duration", "height", "width", "views", "filesize", "bitrate", "fps", "time"].contains(&param.as_str()) {
                continue;
            }
            if let Some(a) = m(&format!(r"{esc}\s*(>=|<=|>|<|=|≥|≤)?\s*(\d+(?:[.,]\d+)?)"), "i", g) {
                if let Some(amount) = parse_number_token(a.get(2).unwrap_or("")) {
                    push_filter(out, Some(field), parse_compare_op(a.get(1)), num(amount));
                }
            }
        }
    }
    let has_array_row = out.iter().any(|row| {
        s_of(row.get("type")) == "array" && matches!(row.get("val"), Some(Value::Array(a)) if !a.is_empty())
    });
    if !has_array_row {
        if let Some(generic) = m(r#"(?:^|[\s,;])(?:тег(?:и)?|tags?)\s*[:=]?\s*["']?([^"'\\n,;]+)"#, "i", g) {
            if let Some(v) = cap(&generic, 1) {
                let values: Vec<String> = split_value_list(v).into_iter().filter(|s| len16(s) >= 2).collect();
                if let Some(tags_field) = find_tags_field(fields) {
                    if !values.is_empty() {
                        push_filter(out, Some(tags_field), array_cond_from_goal(g, generic.full()), json!(values));
                    }
                }
            }
        }
    }
}

fn row_key(row: &Value) -> String {
    format!("{}::{}", s_of(row.get("param")), s_of(row.get("cond")))
}

/// Insertion-ordered `Map.set` (a later row replaces the value in place).
fn map_set(map: &mut Vec<(String, Value)>, key: String, row: Value) {
    match map.iter_mut().find(|(k, _)| *k == key) {
        Some(e) => e.1 = row,
        None => map.push((key, row)),
    }
}

fn dedupe_filters_by_param(rows: Vec<Value>) -> Vec<Value> {
    let mut map: Vec<(String, Value)> = Vec::new();
    for row in rows {
        map_set(&mut map, row_key(&row), row);
    }
    map.into_iter().map(|(_, v)| v).collect()
}

/// `mergeFilterSuggestions(modelRows, synthesized, context)`.
fn merge_filter_suggestions(model_rows: Vec<Value>, synthesized: Vec<Value>, context: &Value) -> Vec<Value> {
    let goal = trim(&or_str(context_get(context, "goal")));
    if synthesized.is_empty() {
        return dedupe_filters_by_param(model_rows);
    }
    let mut map: Vec<(String, Value)> = Vec::new();
    for row in synthesized {
        map_set(&mut map, row_key(&row), row);
    }
    for row in model_rows {
        let key = row_key(&row);
        if map.iter().any(|(k, _)| *k == key) {
            continue;
        }
        let param = s_of(row.get("param"));
        if param == "favorite" && !has_favorite_intent(&goal) {
            continue;
        }
        if param == "rating" && !has_rating_intent(&goal) {
            continue;
        }
        if param == "views" && is_watch_related_goal(&goal) && !is_never_watched_goal(&goal) && is_watch_window_count(row.get("val")) {
            continue;
        }
        map.push((key, row));
    }
    map.into_iter().map(|(_, v)| v).take(8).collect()
}

/// `typeof v === 'number' && [7, 14, 30, 31, 365].includes(v)`.
fn is_watch_window_count(v: Option<&Value>) -> bool {
    matches!(v.and_then(Value::as_f64), Some(f) if [7.0, 14.0, 30.0, 31.0, 365.0].contains(&f))
}

// ---------------------------------------------------------------------------
// localAiAssistNormalize

fn default_conditions(ty: &str) -> &'static [&'static str] {
    match ty {
        "string" => &["like", "not like", "under folder", "starts with", "is null", "not null", "regex"],
        "number" | "date" | "rating" => &["=", "!==", ">", "<", ">=", "<="],
        "boolean" => &["=", "!="],
        "array" => &["in", "in all", "in only", "not in", "not in all", "is null", "not null"],
        _ => &[],
    }
}

/// `(conditionsByType[type] || FILTER_CONDITIONS_BY_TYPE[type] || []).includes(cond)`.
fn condition_allowed(custom: Option<&Value>, ty: &str, cond: &str) -> bool {
    let entry = custom.and_then(|c| get(c, ty)).filter(|v| truthy(Some(v)));
    match entry {
        Some(Value::Array(a)) => a.iter().any(|v| v.as_str() == Some(cond)),
        Some(Value::String(s)) => s.contains(cond),
        Some(_) => false,
        None => default_conditions(ty).contains(&cond),
    }
}

fn normalize_condition_token(raw: Option<&Value>) -> String {
    let token = trim(&or_str(raw));
    if token.is_empty() {
        return token;
    }
    let alias = |k: &str| -> Option<&'static str> {
        Some(match k {
            "≥" => ">=",
            "≤" => "<=",
            "≠" | "!=" => "!==",
            "==" | "equals" | "equal" => "=",
            "gt" => ">",
            "lt" => "<",
            "gte" => ">=",
            "lte" => "<=",
            "contains" => "like",
            "includes" => "in",
            _ => return None,
        })
    };
    alias(&token).or_else(|| alias(&token.to_lowercase())).map(str::to_string).unwrap_or(token)
}

fn resolve_available_field<'a>(row: &Value, fields: &[&'a Value]) -> Option<&'a Value> {
    if fields.is_empty() {
        return None;
    }
    let raw = [get(row, "param"), get(row, "field"), get(row, "name")].into_iter().find(|v| !nullish(*v)).flatten();
    let key = trim(&match raw {
        Some(v) => value_text(v),
        None => String::new(),
    })
    .to_lowercase();
    if key.is_empty() {
        return None;
    }
    if let Some(f) = fields.iter().copied().find(|f| s_of(get(f, "param")).to_lowercase() == key) {
        return Some(f);
    }
    fields.iter().copied().find(|f| trim(&or_str(get(f, "name"))).to_lowercase() == key)
}

fn bool_token(raw: Option<&Value>) -> Option<bool> {
    if let Some(Value::Bool(b)) = raw {
        return Some(*b);
    }
    let text = trim(&match raw {
        None | Some(Value::Null) => String::new(),
        Some(v) => value_text(v),
    })
    .to_lowercase();
    if ["1", "true", "yes", "y", "on", "favorite"].contains(&text.as_str()) {
        Some(true)
    } else if ["0", "false", "no", "n", "off"].contains(&text.as_str()) {
        Some(false)
    } else {
        None
    }
}

/// `normalizeBooleanFilter(cond, rawVal)` → (cond, val).
fn normalize_boolean_filter(cond: &str, raw: Option<&Value>) -> Option<(String, bool)> {
    let mut next = match cond {
        "!==" | "≠" | "not equal" => "!=",
        "==" | "equal" => "=",
        c => c,
    };
    if next != "=" && next != "!=" {
        return None;
    }
    if next == "=" && bool_token(raw) == Some(false) {
        next = "!=";
    }
    Some((next.to_string(), next == "="))
}

fn coerce_date_value(raw: Option<&Value>, today_iso: &str) -> Value {
    if nullish(raw) {
        return Value::Null;
    }
    let text = trim(&value_text(raw.unwrap()));
    if text.is_empty() {
        return Value::Null;
    }
    if let Some(iso) = m(r"^(\d{4}-\d{2}-\d{2})", "", &text) {
        return json!(iso.get(1).unwrap_or(""));
    }
    let today = if t(r"^(\d{4}-\d{2}-\d{2})", "", today_iso) { slice16(today_iso, 10) } else { utc_today_iso() };
    match parse_relative_days(&text) {
        Some(days) => json!(shift_date_iso(&today, -days)),
        None => Value::Null,
    }
}

/// `coerceFilterValue(type, cond, raw, todayIso)` (boolean rows never get here).
fn coerce_filter_value(ty: &str, cond: &str, raw: Option<&Value>, today_iso: &str) -> Value {
    if cond == "is null" || cond == "not null" {
        return Value::Null;
    }
    let nullish_text = || match raw {
        None | Some(Value::Null) => String::new(),
        Some(v) => value_text(v),
    };
    match ty {
        "boolean" => match bool_token(raw) {
            Some(b) => json!(b),
            None => json!(truthy(raw)),
        },
        "number" | "rating" => {
            if let Some(n @ Value::Number(_)) = raw {
                return n.clone();
            }
            match parse_number_token(&nullish_text()) {
                Some(f) => num(f),
                None => Value::Null,
            }
        }
        "date" => coerce_date_value(raw, today_iso),
        "array" => {
            if let Some(Value::Array(a)) = raw {
                let items: Vec<String> = a
                    .iter()
                    .map(|item| trim(&if item.is_null() { String::new() } else { value_text(item) }))
                    .filter(|s| !s.is_empty())
                    .collect();
                return json!(items);
            }
            let text = trim(&nullish_text());
            if text.is_empty() {
                return json!([]);
            }
            if text.contains(',') {
                let parts: Vec<String> = text.split(',').map(trim).filter(|s| !s.is_empty()).collect();
                return json!(parts);
            }
            json!([text])
        }
        _ => {
            if nullish(raw) {
                Value::Null
            } else {
                json!(value_text(raw.unwrap()))
            }
        }
    }
}

fn repair_watch_related_filters(filters: Vec<Value>, context: &Value) -> Vec<Value> {
    let goal = trim(&or_str(context_get(context, "goal")));
    if goal.is_empty() || !is_watch_related_goal(&goal) {
        return filters;
    }
    let has_viewed_at = match context_get(context, "availableFields") {
        Some(Value::Array(a)) => a.iter().any(|f| s_of(get(f, "param")) == "viewedAt"),
        _ => false,
    };
    if !has_viewed_at {
        return filters;
    }
    let today = resolve_today_iso(context);
    let relative_days = parse_relative_days(&goal);
    let mut next: Vec<Value> = filters
        .into_iter()
        .filter(|row| {
            let param = s_of(row.get("param"));
            if param == "favorite" && !has_favorite_intent(&goal) {
                return false;
            }
            !(param == "views" && relative_days.is_some() && is_watch_window_count(row.get("val")))
        })
        .collect();
    let already = next.iter().any(|row| s_of(row.get("param")) == "viewedAt");
    if let (false, Some(days)) = (already, relative_days) {
        next.push(json!({
            "param": "viewedAt",
            "type": "date",
            "cond": if is_negated_watch_goal(&goal) { "<" } else { ">=" },
            "val": shift_date_iso(&today, -days),
            "active": true,
        }));
    }
    next.truncate(8);
    next
}

fn normalize_filter_rows(rows: &[Value], context: &Value) -> Vec<Value> {
    let fields = available_fields(context);
    let custom = context_get(context, "conditionsByType").filter(|c| matches!(c, Value::Object(_) | Value::Array(_)));
    let today_iso = resolve_today_iso(context);
    let mut out = Vec::new();
    for entry in rows.iter().take(8) {
        if !matches!(entry, Value::Object(_) | Value::Array(_)) {
            continue;
        }
        let Some(field) = resolve_available_field(entry, &fields) else { continue };
        let ty = or_str_d(get(field, "type").filter(|v| truthy(Some(v))).or(get(entry, "type")), "string");
        let cond = normalize_condition_token(get(entry, "cond"));
        let param = get(field, "param").cloned().unwrap_or(Value::Null);
        if ty == "boolean" {
            let Some((c, v)) = normalize_boolean_filter(&cond, get(entry, "val")) else { continue };
            if !condition_allowed(custom, &ty, &c) {
                continue;
            }
            out.push(json!({"param": param, "type": ty, "cond": c, "val": v, "active": true}));
            continue;
        }
        if cond.is_empty() || !condition_allowed(custom, &ty, &cond) {
            continue;
        }
        let val = coerce_filter_value(&ty, &cond, get(entry, "val"), &today_iso);
        if cond != "is null" && cond != "not null" {
            if val.is_null() {
                continue;
            }
            if ty == "array" && matches!(&val, Value::Array(a) if a.is_empty()) {
                continue;
            }
            if ty == "string" && trim(&value_text(&val)).is_empty() {
                continue;
            }
        }
        out.push(json!({"param": param, "type": ty, "cond": cond, "val": val, "active": true}));
    }
    repair_watch_related_filters(out, context)
}

fn regex_works_on_sample(pattern: &str, replace: &str, sample: &str, capture_text: &str, mode: &str) -> bool {
    if trim(pattern).is_empty() || looks_like_filesystem_path(pattern) {
        return false;
    }
    if looks_like_echoed_sample(pattern, sample) || looks_like_path_shaped_pattern(pattern) {
        return false;
    }
    if validate_path_regex(pattern).is_err() {
        return false;
    }
    if mode == "extract" || !capture_text.is_empty() {
        let replace = if replace.is_empty() { "$1" } else { replace };
        let Some(extracted) = extract_path_regex_tag_name(sample, pattern, replace) else { return false };
        let want = trim(capture_text).to_lowercase();
        let got = extracted.to_lowercase();
        if !capture_text.is_empty() && got != want && !got.contains(&want) {
            return false;
        }
        return true;
    }
    test_regex_match_ok(pattern, sample)
}

/// `normalizeRegexAssistParsed(parsed, context)`.
fn normalize_regex_assist_parsed(parsed: &Value, context: &Value) -> Value {
    let sample = or_str(context_get(context, "sample"));
    let capture_text = trim(&or_str(context_get(context, "captureText")));
    let mode = or_str_d(context_get(context, "mode"), "extract");
    let goal = trim(&or_str(context_get(context, "goal")));
    let mut pattern = strip_regex_delimiters(&or_str(get(parsed, "pattern")));
    let replace_raw = match get(parsed, "replace") {
        None | Some(Value::Null) => "$1".to_string(),
        Some(v) => value_text(v),
    };
    let mut replace = trim(&replace_raw);
    if replace.is_empty() {
        replace = "$1".into();
    }
    let mut explanation = trim(&or_str(get(parsed, "explanation")));
    if looks_like_echoed_sample(&pattern, &sample) || looks_like_filesystem_path(&pattern) {
        pattern.clear();
    } else if looks_like_path_shaped_pattern(&pattern) {
        let shrunk = shrink_path_shaped_pattern(&pattern);
        if !shrunk.is_empty() {
            pattern = shrunk;
            if !explanation.is_empty() && !t(r"short|fragment|group", "i", &explanation) {
                explanation = format!("{explanation} (using capture group only)");
            }
        } else {
            pattern.clear();
        }
    }
    let valid = !pattern.is_empty() && validate_path_regex(&pattern).is_ok() && !looks_like_path_shaped_pattern(&pattern);
    let result = |p: &str, r: &str, e: &str| json!({"pattern": p, "replace": r, "explanation": e});
    if !goal.is_empty() {
        return if valid { result(&pattern, &replace, &explanation) } else { Value::Null };
    }
    if valid && trim(&sample).is_empty() {
        return result(&pattern, &replace, &explanation);
    }
    if valid && regex_works_on_sample(&pattern, &replace, &sample, &capture_text, &mode) {
        return result(&pattern, &replace, &explanation);
    }
    if let Some((path_regex, path_replace, kind)) = generate_path_regex_from_sample(&sample, &capture_text) {
        let explanation = if explanation.is_empty() {
            format!("Generated a {kind} path pattern that extracts “{capture_text}” from the sample.")
        } else {
            format!("{explanation} (adjusted to a working {kind} pattern for the sample).")
        };
        return result(&path_regex, &path_replace, &explanation);
    }
    if !valid {
        return Value::Null;
    }
    result(&pattern, &replace, &explanation)
}

/// `normalizeFilterAssistParsed(parsed, context)`.
fn normalize_filter_assist_parsed(parsed: &Value, context: &Value) -> Value {
    let suggestions = as_string_array(get(parsed, "suggestions"), 8);
    let mut summary = trim(&or_str(get(parsed, "summary")));
    let mut explanation = trim(&or_str(get(parsed, "explanation")));
    let rows: &[Value] = match get(parsed, "filters") {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    let model_filters = normalize_filter_rows(rows, context);
    let synthesized = synthesize_filters_from_goal(context);
    let had_synth = !synthesized.is_empty();
    let filters = merge_filter_suggestions(model_filters, synthesized, context);
    if summary.is_empty() && explanation.is_empty() && suggestions.is_empty() && filters.is_empty() {
        return Value::Null;
    }
    let goal = trim(&or_str(context_get(context, "goal")));
    if had_synth && (summary.is_empty() || t(r"favorite|избран", "i", &summary)) && !goal.is_empty() {
        if is_watch_related_goal(&goal) && !has_favorite_intent(&goal) {
            summary = format!("Filters for: {goal}");
            if explanation.is_empty() || t(r"favorite|избран", "i", &explanation) {
                explanation = summary.clone();
            }
        }
    }
    let summary_out = if !summary.is_empty() {
        summary.clone()
    } else if !filters.is_empty() {
        format!("Ready to apply {} filter{}", filters.len(), if filters.len() == 1 { "" } else { "s" })
    } else if let Some(first) = suggestions.first() {
        format!("Filter ideas: {first}")
    } else {
        slice16(&explanation, 120)
    };
    let mut out = Map::new();
    out.insert("summary".into(), json!(summary_out));
    out.insert("suggestions".into(), json!(suggestions));
    out.insert("explanation".into(), json!(if explanation.is_empty() { summary } else { explanation }));
    out.insert("filters".into(), Value::Array(filters));
    Value::Object(out)
}

/// `normalizeAssistParsed(mode, parsed, context)` for `regex` / `filter` / `meta`.
pub fn normalize_assist_parsed(mode: &str, parsed: &Value, context: &Value) -> Value {
    match mode {
        "regex" => normalize_regex_assist_parsed(parsed, context),
        "filter" => normalize_filter_assist_parsed(parsed, context),
        "meta" => normalize_filter_assist_parsed(parsed, &json!({})),
        _ => parsed.clone(),
    }
}

fn build_regex_assist_prompt(context: &Value) -> Vec<String> {
    let mode = or_str_d(context_get(context, "mode"), "extract");
    let extract_mode = mode == "extract";
    let goal = trim(&or_str(context_get(context, "goal")));
    let sample = or_str(context_get(context, "sample"));
    let mut parts: Vec<String> = vec![
        if extract_mode {
            "Task: invent a SHORT JavaScript RegExp SOURCE for MediaChips path/tag extraction."
        } else {
            "Task: invent a SHORT JavaScript RegExp SOURCE for MediaChips text matching."
        }
        .into(),
        "Return ONLY a JSON object (no markdown fences, no commentary) with keys: pattern, replace, explanation.".into(),
        "Rules:".into(),
        "- pattern = a SHORT regex fragment only (usually under ~40 chars). Never a full file path.".into(),
        r"- BAD pattern example: /Media/Library/[Studio]title_(\d{4})\.mp4".into(),
        r"- GOOD pattern examples: (\d{4})  or  (19|20)\d{2}  or  \[([^\]]+)\]  or  /([^/]+)/[^/]+$".into(),
        "- Do NOT copy, escape, or rewrite the sample path into pattern.".into(),
        "- Do NOT put /Users/, /Media/, /home/, or drive letters into pattern unless the user explicitly asked for a path prefix.".into(),
        if extract_mode {
            r#"- Prefer one capturing group; replace uses $1/$2 (default "$1")."#
        } else {
            r#"- Prefer a capturing group when useful; replace may be "$1"."#
        }
        .into(),
        "- Prefer specific, non-greedy patterns over broad .* when possible.".into(),
        "- explanation = one short sentence in the user language describing what the pattern finds.".into(),
    ];
    if !goal.is_empty() {
        parts.push(format!("PRIMARY USER REQUEST (must satisfy this): {}", stringify_str(&goal)));
        parts.push("Invent a NEW short pattern for that request only. Ignore sample paths and previous patterns.".into());
    } else {
        parts.push(format!("Sample path/text: {}", stringify_str(&sample)));
        parts.push(format!("Text to capture / match: {}", stringify_str(&or_str(context_get(context, "captureText")))));
        parts.push(format!("Current pattern (may be empty): {}", stringify_str(&or_str(context_get(context, "pattern")))));
        parts.push(format!("Current replace (may be empty): {}", stringify_str(&or_str_d(context_get(context, "replace"), "$1"))));
    }
    parts.push(format!("Mode: {}", stringify_str(&mode)));
    parts
}

fn build_filter_assist_prompt(context: &Value) -> Vec<String> {
    let available: &[Value] = match context_get(context, "availableFields") {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    let current: Value = match context_get(context, "currentFilters") {
        Some(v @ Value::Array(_)) => v.clone(),
        _ => json!([]),
    };
    let goal = trim(&or_str(context_get(context, "goal")));
    let today = resolve_today_iso(context);
    let field_lines: Vec<String> = available
        .iter()
        .take(36)
        .map(|row| {
            let name = match get(row, "name").filter(|v| truthy(Some(v))) {
                Some(v) => value_text(v),
                None => s_of(get(row, "param")),
            };
            let param = match get(row, "param") {
                None => "undefined".to_string(),
                Some(v) => v8_stringify(v),
            };
            format!("- {} (param={}, type={})", name, param, or_str_d(get(row, "type"), "string"))
        })
        .collect();
    let mut parts: Vec<String> = vec![
        "Design MediaChips Filters-drawer rows. Return ONLY JSON: summary, filters, suggestions, explanation.".into(),
        r#"Each filter: { "param": <exact availableFields param>, "type", "cond", "val" }."#.into(),
        "Conditions by type:".into(),
    ];
    for ty in ["string", "number", "date", "rating", "boolean", "array"] {
        parts.push(format!("  - {}: {}", ty, default_conditions(ty).join(", ")));
    }
    parts.extend([
        "Critical field meanings:".to_string(),
        "- views = view COUNT only. Never use views for calendar periods.".into(),
        "- viewedAt = last watched DATE. Use for watched / not watched / не смотрел / просмотренные.".into(),
        "- favorite only when user asks for favorites / избранное.".into(),
        "- createdAt = date added; duration values are seconds; height/width are pixels (1080p → height >= 1080).".into(),
        "- Pinned meta / Tags fields use their exact param from availableFields. For tag values put NAMES in val (string or string[]); the app resolves IDs.".into(),
        r#"Boolean: cond "=" = YES, "!=" = NO. Never encode NO as {cond:"=", val:false}."#.into(),
        format!("Today (UTC): {today}. Relative times must become absolute YYYY-MM-DD."),
        "Examples:".into(),
        format!(r#"  “не смотрел месяц” → [{{"param":"viewedAt","type":"date","cond":"<","val":"{}"}}]"#, shift_date_iso(&today, -30.0)),
        format!(r#"  “смотрел в этом месяце” → [{{"param":"viewedAt","type":"date","cond":">=","val":"{}-01"}}]"#, slice16(&today, 7)),
        r#"  “избранное” → [{"param":"favorite","type":"boolean","cond":"=","val":true}]"#.into(),
        r#"  “рейтинг > 4” → [{"param":"rating","type":"number","cond":">","val":4}]"#.into(),
        r#"  “1080p” → [{"param":"height","type":"number","cond":">=","val":1080}]"#.into(),
        r#"  “никогда не смотрел” → [{"param":"views","type":"number","cond":"=","val":0}]"#.into(),
        r#"  “Tags: Lara” / “Girls: Name” → array field with cond "in" and val ["Lara"] (names, not ids)"#.into(),
        "Do not invent unrelated favorite/rating filters for watch-date goals.".into(),
        "If currentFilters exist, improve/complement them instead of repeating.".into(),
        format!("Page type: {}", stringify_str(&or_str_d(context_get(context, "pageType"), "media"))),
        format!("Media kind: {}", stringify_str(&or_str(context_get(context, "mediaKind")))),
        "Available fields:".into(),
    ]);
    if field_lines.is_empty() {
        parts.push("- (none listed)".into());
    } else {
        parts.extend(field_lines);
    }
    parts.push(format!("Current filters: {}", v8_stringify(&current)));
    if !goal.is_empty() {
        parts.push(format!("PRIMARY USER REQUEST: {}", stringify_str(&goal)));
        parts.push("Satisfy this request using available fields only. Prefer 1–3 precise filters.".into());
    }
    parts
}

fn build_meta_assist_prompt(context: &Value) -> Vec<String> {
    vec![
        "Help configure MediaChips metadata fields (chips).".into(),
        "Return ONLY a JSON object (no markdown fences) with keys: summary, suggestions (string array of 3–6 concrete setup tips), explanation.".into(),
        "Focus on practical settings the user can toggle: visibility, path parsing, nested tags, synonyms, pinned child fields.".into(),
        format!("Context: {}", v8_stringify(context)),
    ]
}

/// The assist-mode lines of `buildLocalAiSystemPrompt` for `regex` / `filter` / `meta`.
pub fn build_assist_prompt(mode: &str, context: &Value) -> Vec<String> {
    match mode {
        "regex" => build_regex_assist_prompt(context),
        "filter" => build_filter_assist_prompt(context),
        "meta" => build_meta_assist_prompt(context),
        _ => Vec::new(),
    }
}

/// Test hook: `{prompt, normalized}` for one `(mode, parsed, context)` case,
/// used by the parity harness against the compiled Node functions.
#[cfg(test)]
pub fn debug_case(mode: &str, parsed: &Value, context: &Value) -> Value {
    json!({
        "prompt": build_assist_prompt(mode, context),
        "normalized": normalize_assist_parsed(mode, parsed, context),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parity against the compiled Node functions: set `MC_ASSIST_FIXTURE`
    /// to a JSON array of `{mode, parsed, context, expected}` cases.
    #[test]
    fn assist_fixture_parity() {
        let Ok(path) = std::env::var("MC_ASSIST_FIXTURE") else { return };
        let cases: Vec<Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let mut fails = 0;
        for (i, c) in cases.iter().enumerate() {
            let got = v8_stringify(&debug_case(c["mode"].as_str().unwrap(), &c["parsed"], &c["context"]));
            let want = c["expected"].as_str().unwrap();
            if got != want {
                fails += 1;
                if fails <= 12 {
                    println!("#{i} mode={} parsed={} context={}", c["mode"], c["parsed"], c["context"]);
                    println!("  want: {want}");
                    println!("  got:  {got}");
                }
            }
        }
        println!("{}/{} passed", cases.len() - fails, cases.len());
        assert_eq!(fails, 0);
    }
}
