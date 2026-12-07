//! CamGirlFinder result mappers — faithful port (paso 73) of
//! `packages/plugin-adult/src/server/camgirlfinderMap.js`
//! (`mapFaceSearchJobToPerformers`, `mapNameSearchAccountsToPerformers`,
//! `flattenSimilarPredictions`).
//!
//! JS fidelity notes that drive the byte-for-byte output:
//!   * `JSON.stringify` OMITS keys whose value is `undefined` but KEEPS `null`.
//!     An absent JSON key reads back as `undefined`, so a field sourced from a
//!     missing property is dropped from the result; a field sourced from an
//!     explicit `null` is kept as `null`. `insert_opt` reproduces this:
//!     `None` -> key omitted, `Some(Value::Null)` -> key kept as null.
//!   * `a || b || c` returns the first truthy operand, else the last operand
//!     (whose undefined-ness then propagates) -> `js_or`.
//!   * `Number(x).toFixed(3)` with NaN -> "NaN" -> `to_fixed3`.
//!   * `String(x || '')` -> `coerce_or_empty`; template `${x}` -> `tmpl`.
//!   * object key order follows the literal; integer-like keys in an input
//!     object would be reordered by V8's `Object.values`/`JSON.parse`, so the
//!     parity fixtures use only non-numeric keys.

use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

use crate::services::camgirlfinder::platform_label;
use crate::validation::js_string_to_number;

// ---------------------------------------------------------------------------
// JS-value helpers (None == `undefined`, Some(Null) == `null`)
// ---------------------------------------------------------------------------

fn truthy_opt(v: &Option<Value>) -> bool {
    match v {
        None => false,
        Some(x) => truthy(x),
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// `String(value)` for a scalar; arrays join with ',' (null/undefined -> ''),
/// objects -> "[object Object]".
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Number(n) => num_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(a) => a
            .iter()
            .map(|e| match e {
                Value::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

fn num_to_string(x: f64) -> String {
    crate::validation::js_number_to_string(x)
}

/// `Number(value)` for the JS types reached here (undefined -> NaN).
fn js_number(v: &Option<Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js_string_to_number(s).unwrap_or(f64::NAN),
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Some(Value::Null) => 0.0,
        Some(Value::Array(a)) => match a.len() {
            0 => 0.0,
            1 => js_number(&Some(a[0].clone())),
            _ => f64::NAN,
        },
        Some(Value::Object(_)) => f64::NAN,
    }
}

/// Optional member access (`base?.key`): null/undefined/non-object -> undefined.
fn prop(base: Option<&Value>, key: &str) -> Option<Value> {
    match base {
        Some(Value::Object(m)) => m.get(key).cloned(),
        _ => None,
    }
}

/// Optional index access (`base?.[i]`): non-array -> undefined.
fn index_opt(base: Option<&Value>, i: usize) -> Option<Value> {
    match base {
        Some(Value::Array(a)) => a.get(i).cloned(),
        _ => None,
    }
}

/// JS `a || b`.
fn js_or(a: Option<Value>, b: Option<Value>) -> Option<Value> {
    if truthy_opt(&a) {
        a
    } else {
        b
    }
}

/// `String(value || '')`.
fn coerce_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(x) if truthy(x) => js_string(x),
        _ => String::new(),
    }
}

/// `String(value || '').trim()` (Node `normalizeName`).
fn normalize_name(v: Option<&Value>) -> String {
    coerce_or_empty(v).trim().to_string()
}

/// Template-literal coercion `${value}` (undefined -> "undefined", null -> "null").
fn tmpl(v: &Option<Value>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(x) => js_string(x),
    }
}

/// `Number(x).toFixed(3)`.
fn to_fixed3(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    format!("{x:.3}")
}

const GENDER_F: &str = "Female";
const GENDER_M: &str = "Male";
const GENDER_T: &str = "Transgender Female";

/// `mapGender(value)` -> GENDER_MAP lookup, `undefined` when unmapped.
fn map_gender(v: Option<&Value>) -> Option<String> {
    let key = coerce_or_empty(v).trim().to_lowercase();
    match key.as_str() {
        "f" => Some(GENDER_F.to_string()),
        "m" => Some(GENDER_M.to_string()),
        "t" => Some(GENDER_T.to_string()),
        _ => None,
    }
}

/// `accountKey(platform, model)`.
fn account_key(platform: Option<&Value>, model: Option<&Value>) -> String {
    format!(
        "{}::{}",
        coerce_or_empty(platform).trim().to_lowercase(),
        coerce_or_empty(model).trim().to_lowercase()
    )
}

/// `uniqueNames(names, primary)`.
fn unique_names(names: Vec<Option<Value>>, primary: &str) -> Vec<Value> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Value> = Vec::new();
    let primary_key = if primary.is_empty() {
        String::new()
    } else {
        primary.to_lowercase()
    };
    for name in names {
        let trimmed = normalize_name(name.as_ref());
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_lowercase();
        if !primary_key.is_empty() && key == primary_key {
            continue;
        }
        if seen.contains(&key) {
            continue;
        }
        seen.insert(key);
        out.push(Value::String(trimmed));
    }
    out
}

/// `posterFromUrl(url, id)` -> `{ id, url, size: 0 }`, or `None` when the URL is
/// empty (JS `null`, dropped by the subsequent `.filter(Boolean)`).
fn poster_from_url(url: Option<Value>, id: String) -> Option<Value> {
    let href = coerce_or_empty(url.as_ref());
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    let mut m = Map::new();
    m.insert("id".into(), Value::String(id));
    m.insert("url".into(), Value::String(href.to_string()));
    m.insert("size".into(), Value::Number(0.into()));
    Some(Value::Object(m))
}

/// `buildBio(lines)`: trim each, drop empties, and if any remain prefix
/// 'CamGirlFinder' and join with '\n'; otherwise ''.
fn build_bio(lines: Vec<String>) -> String {
    let filtered: Vec<String> = lines
        .into_iter()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if filtered.is_empty() {
        return String::new();
    }
    let mut parts = vec!["CamGirlFinder".to_string()];
    parts.extend(filtered);
    parts.join("\n")
}

/// `Math.min(Math.max(limit, 1), 50)`, then `slice(0, max)` end index
/// (`ToIntegerOrInfinity` truncation).
fn slice_end(limit: f64, len: usize) -> usize {
    let max = limit.max(1.0).min(50.0);
    if !max.is_finite() {
        return len;
    }
    (max.trunc().max(0.0) as usize).min(len)
}

fn insert_opt(m: &mut Map<String, Value>, key: &str, v: Option<Value>) {
    if let Some(val) = v {
        m.insert(key.to_string(), val);
    }
}

/// `platformLabel` on a value we already hold as a plain string variable.
fn label_str(s: &str) -> String {
    platform_label(Some(&Value::String(s.to_string())))
}

/// `item.urls?.externalProfile || item.urls?.profile || ''`, as a string.
fn ext_or_profile_link(urls: Option<&Value>) -> String {
    let link = js_or(
        js_or(prop(urls, "externalProfile"), prop(urls, "profile")),
        Some(Value::String(String::new())),
    );
    coerce_or_empty(link.as_ref())
}

// ---------------------------------------------------------------------------
// mapFaceSearchJobToPerformers
// ---------------------------------------------------------------------------

pub fn map_face_search_job_to_performers(job: &Value, limit: f64) -> Value {
    let predictions: Vec<Value> = match job.get("predictions") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let end = slice_end(limit, predictions.len());
    let job_urls = prop(Some(job), "urls");

    let mut out: Vec<Value> = Vec::new();
    for index in 0..end {
        let prediction = &predictions[index];
        let nm = normalize_name(prop(Some(prediction), "model").as_ref());
        let name = if nm.is_empty() {
            format!("match-{}", index + 1)
        } else {
            nm
        };
        let platform = normalize_name(prop(Some(prediction), "platform").as_ref());

        let aliases = unique_names(
            predictions
                .iter()
                .map(|item| prop(Some(item), "model"))
                .collect(),
            &name,
        );
        let gender = map_gender(prop(Some(prediction), "gender").as_ref());

        let pred_urls = prop(Some(prediction), "urls");
        let p_face = prop(pred_urls.as_ref(), "faceImage");
        let p_full = prop(pred_urls.as_ref(), "fullImage");
        let j_face = prop(job_urls.as_ref(), "faceImage");
        let j_full = prop(job_urls.as_ref(), "fullImage");

        let face = js_or(js_or(p_face.clone(), p_full.clone()), j_face.clone());
        let full_image = js_or(js_or(p_full.clone(), p_face.clone()), j_full.clone());

        let posters: Vec<Value> = [
            poster_from_url(
                p_face.clone(),
                format!(
                    "{}-{}-face",
                    tmpl(&prop(Some(prediction), "platform")),
                    tmpl(&prop(Some(prediction), "model"))
                ),
            ),
            poster_from_url(
                p_full.clone(),
                format!(
                    "{}-{}-full",
                    tmpl(&prop(Some(prediction), "platform")),
                    tmpl(&prop(Some(prediction), "model"))
                ),
            ),
            poster_from_url(
                j_face.clone(),
                format!("{}-query-face", tmpl(&prop(Some(job), "id"))),
            ),
        ]
        .into_iter()
        .flatten()
        .collect();

        // related = predictions.filter(p => p.probability==='high' || p===prediction).slice(0,12)
        let related: Vec<Value> = predictions
            .iter()
            .enumerate()
            .filter(|(j, item)| {
                *j == index
                    || matches!(prop(Some(item), "probability"), Some(Value::String(ref s)) if s == "high")
            })
            .map(|(_, item)| item.clone())
            .take(12)
            .collect();

        // bio
        let line0 = format!(
            "{} / {} \u{b7} {} (distance {})",
            label_str(&platform),
            name,
            tmpl(&prop(Some(prediction), "probability")),
            to_fixed3(js_number(&prop(Some(prediction), "distance")))
        );
        let line1 = {
            let v = js_or(
                js_or(prop(pred_urls.as_ref(), "externalProfile"), prop(pred_urls.as_ref(), "profile")),
                Some(Value::String(String::new())),
            );
            coerce_or_empty(v.as_ref())
        };
        let self_key = account_key(
            Some(&Value::String(platform.clone())),
            Some(&Value::String(name.clone())),
        );
        let related_lines: Vec<String> = related
            .iter()
            .filter(|item| {
                account_key(prop(Some(item), "platform").as_ref(), prop(Some(item), "model").as_ref())
                    != self_key
            })
            .take(8)
            .map(|item| {
                let item_urls = prop(Some(item), "urls");
                let link = ext_or_profile_link(item_urls.as_ref());
                let suffix = if !link.is_empty() {
                    format!(" \u{b7} {link}")
                } else {
                    String::new()
                };
                format!(
                    "{}: {}{}",
                    platform_label(prop(Some(item), "platform").as_ref()),
                    tmpl(&prop(Some(item), "model")),
                    suffix
                )
            })
            .collect();
        let mut bio_lines = vec![line0, line1];
        bio_lines.extend(related_lines);
        let bio = build_bio(bio_lines);

        let accounts: Vec<Value> = related
            .iter()
            .map(|item| {
                let item_urls = prop(Some(item), "urls");
                let mut a = Map::new();
                insert_opt(&mut a, "platform", prop(Some(item), "platform"));
                a.insert(
                    "platformLabel".into(),
                    Value::String(platform_label(prop(Some(item), "platform").as_ref())),
                );
                insert_opt(&mut a, "model", prop(Some(item), "model"));
                insert_opt(&mut a, "distance", prop(Some(item), "distance"));
                a.insert(
                    "probability".into(),
                    Value::String(coerce_or_empty(
                        js_or(prop(Some(item), "probability"), Some(Value::String(String::new())))
                            .as_ref(),
                    )),
                );
                insert_opt(&mut a, "profileUrl", prop(item_urls.as_ref(), "profile"));
                insert_opt(
                    &mut a,
                    "externalProfileUrl",
                    prop(item_urls.as_ref(), "externalProfile"),
                );
                Value::Object(a)
            })
            .collect();

        let mut m = Map::new();
        m.insert("id".into(), Value::String(format!("{platform}:{name}:{index}")));
        m.insert("name".into(), Value::String(name.clone()));
        insert_opt(&mut m, "face", face);
        insert_opt(&mut m, "fullImage", full_image);
        m.insert("aliases".into(), Value::Array(aliases));
        m.insert("bio".into(), Value::String(bio));
        m.insert("extras".into(), extras_value(&gender));
        m.insert("posters".into(), Value::Array(posters));
        m.insert("platform".into(), Value::String(platform.clone()));
        m.insert("platformLabel".into(), Value::String(label_str(&platform)));
        insert_opt(&mut m, "distance", prop(Some(prediction), "distance"));
        m.insert(
            "probability".into(),
            Value::String(coerce_or_empty(
                js_or(prop(Some(prediction), "probability"), Some(Value::String(String::new())))
                    .as_ref(),
            )),
        );
        m.insert("source".into(), Value::String("face".into()));
        m.insert("accounts".into(), Value::Array(accounts));
        out.push(Value::Object(m));
    }
    Value::Array(out)
}

fn extras_value(gender: &Option<String>) -> Value {
    let mut e = Map::new();
    if let Some(g) = gender {
        e.insert("gender".into(), Value::String(g.clone()));
    }
    Value::Object(e)
}

// ---------------------------------------------------------------------------
// mapNameSearchAccountsToPerformers
// ---------------------------------------------------------------------------

pub fn map_name_search_accounts_to_performers(
    accounts: &[Value],
    similar_by_account: &HashMap<String, Vec<Value>>,
    limit: f64,
) -> Value {
    let end = slice_end(limit, accounts.len());
    let mut out: Vec<Value> = Vec::new();
    for index in 0..end {
        let account = &accounts[index];
        let nm = normalize_name(prop(Some(account), "name").as_ref());
        let name = if nm.is_empty() {
            format!("account-{}", index + 1)
        } else {
            nm
        };
        let platform = normalize_name(prop(Some(account), "platform").as_ref());
        let key = account_key(
            Some(&Value::String(platform.clone())),
            Some(&Value::String(name.clone())),
        );
        let empty: Vec<Value> = Vec::new();
        let similar: &Vec<Value> = similar_by_account.get(&key).unwrap_or(&empty);
        let gender = map_gender(prop(Some(account), "gender").as_ref());

        // aliases
        let mut alias_src: Vec<Option<Value>> = similar
            .iter()
            .map(|item| prop(Some(item), "model"))
            .collect();
        alias_src.extend(accounts.iter().map(|item| prop(Some(item), "name")));
        let aliases = unique_names(alias_src, &name);

        let persons = prop(Some(account), "persons");
        let p0 = index_opt(persons.as_ref(), 0);
        let p0_urls = prop(p0.as_ref(), "urls");
        let p0_face = prop(p0_urls.as_ref(), "faceImage");
        let p0_full = prop(p0_urls.as_ref(), "fullImage");
        let sim0 = similar.first();
        let sim0_urls = prop(sim0, "urls");
        let sim0_face = prop(sim0_urls.as_ref(), "faceImage");
        let sim0_full = prop(sim0_urls.as_ref(), "fullImage");

        let person_face = js_or(js_or(p0_face.clone(), p0_full.clone()), sim0_face);
        let person_full = js_or(js_or(p0_full.clone(), p0_face.clone()), sim0_full);

        // posters
        let mut posters: Vec<Value> = Vec::new();
        if let Some(p) = poster_from_url(person_face.clone(), format!("{platform}-{name}-face")) {
            posters.push(p);
        }
        if let Some(p) = poster_from_url(person_full.clone(), format!("{platform}-{name}-full")) {
            posters.push(p);
        }
        if let Some(Value::Array(plist)) = persons.as_ref() {
            for (person_index, person) in plist.iter().take(3).enumerate() {
                let purls = prop(Some(person), "urls");
                if let Some(p) = poster_from_url(
                    prop(purls.as_ref(), "faceImage"),
                    format!("{platform}-{name}-p{person_index}-face"),
                ) {
                    posters.push(p);
                }
                if let Some(p) = poster_from_url(
                    prop(purls.as_ref(), "fullImage"),
                    format!("{platform}-{name}-p{person_index}-full"),
                ) {
                    posters.push(p);
                }
            }
        }

        // bio
        let acct_urls = prop(Some(account), "urls");
        let line0 = format!("{} / {}", label_str(&platform), name);
        let line1 = ext_or_profile_link(acct_urls.as_ref());
        let first_seen = prop(Some(account), "firstSeen");
        let line2 = if truthy_opt(&first_seen) {
            format!("First seen: {}", tmpl(&first_seen))
        } else {
            String::new()
        };
        let last_seen = prop(Some(account), "lastSeen");
        let line3 = if truthy_opt(&last_seen) {
            format!("Last seen: {}", tmpl(&last_seen))
        } else {
            String::new()
        };
        let similar_lines: Vec<String> = similar
            .iter()
            .take(8)
            .map(|item| {
                let item_urls = prop(Some(item), "urls");
                let link = ext_or_profile_link(item_urls.as_ref());
                let suffix = if !link.is_empty() {
                    format!(" \u{b7} {link}")
                } else {
                    String::new()
                };
                format!(
                    "{}: {}{}",
                    platform_label(prop(Some(item), "platform").as_ref()),
                    tmpl(&prop(Some(item), "model")),
                    suffix
                )
            })
            .collect();
        let mut bio_lines = vec![line0, line1, line2, line3];
        bio_lines.extend(similar_lines);
        let bio = build_bio(bio_lines);

        // accounts: primary + similar.slice(0,12)
        let mut accounts_out: Vec<Value> = Vec::new();
        {
            let mut primary = Map::new();
            primary.insert("platform".into(), Value::String(platform.clone()));
            primary.insert("platformLabel".into(), Value::String(label_str(&platform)));
            primary.insert("model".into(), Value::String(name.clone()));
            insert_opt(&mut primary, "profileUrl", prop(acct_urls.as_ref(), "profile"));
            insert_opt(
                &mut primary,
                "externalProfileUrl",
                prop(acct_urls.as_ref(), "externalProfile"),
            );
            accounts_out.push(Value::Object(primary));
        }
        for item in similar.iter().take(12) {
            let item_urls = prop(Some(item), "urls");
            let mut a = Map::new();
            insert_opt(&mut a, "platform", prop(Some(item), "platform"));
            a.insert(
                "platformLabel".into(),
                Value::String(platform_label(prop(Some(item), "platform").as_ref())),
            );
            insert_opt(&mut a, "model", prop(Some(item), "model"));
            insert_opt(&mut a, "distance", prop(Some(item), "distance"));
            a.insert(
                "probability".into(),
                Value::String(coerce_or_empty(
                    js_or(prop(Some(item), "probability"), Some(Value::String(String::new())))
                        .as_ref(),
                )),
            );
            insert_opt(&mut a, "profileUrl", prop(item_urls.as_ref(), "profile"));
            insert_opt(
                &mut a,
                "externalProfileUrl",
                prop(item_urls.as_ref(), "externalProfile"),
            );
            accounts_out.push(Value::Object(a));
        }

        let mut m = Map::new();
        m.insert("id".into(), Value::String(format!("{platform}:{name}")));
        m.insert("name".into(), Value::String(name.clone()));
        insert_opt(&mut m, "face", person_face);
        insert_opt(&mut m, "fullImage", person_full);
        m.insert("aliases".into(), Value::Array(aliases));
        m.insert("bio".into(), Value::String(bio));
        m.insert("extras".into(), extras_value(&gender));
        m.insert("posters".into(), Value::Array(posters));
        m.insert("platform".into(), Value::String(platform.clone()));
        m.insert("platformLabel".into(), Value::String(label_str(&platform)));
        insert_opt(&mut m, "distance", prop(Some(account), "distance"));
        m.insert("source".into(), Value::String("name".into()));
        m.insert("accounts".into(), Value::Array(accounts_out));
        out.push(Value::Object(m));
    }
    Value::Array(out)
}

// ---------------------------------------------------------------------------
// flattenSimilarPredictions
// ---------------------------------------------------------------------------

/// `flattenSimilarPredictions(similar)`: iterate `Object.values` (insertion
/// order — fixtures avoid integer-like keys), dedup by `accountKey`, then
/// stable-sort by `Number(distance)` ascending.
pub fn flatten_similar_predictions(similar: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    // `Object.values(similar || {})` — object values in insertion order, or an
    // array's own elements; each `list` is then iterated as `list || []`.
    let lists: Vec<&Value> = match similar {
        Value::Object(m) => m.values().collect(),
        Value::Array(a) => a.iter().collect(),
        _ => Vec::new(),
    };
    for list in lists {
        if let Value::Array(items) = list {
            for item in items {
                let key = account_key(
                    prop(Some(item), "platform").as_ref(),
                    prop(Some(item), "model").as_ref(),
                );
                if seen.contains(&key) {
                    continue;
                }
                seen.insert(key);
                out.push(item.clone());
            }
        }
    }
    // Stable sort by Number(distance) ascending; NaN/equal keep order.
    out.sort_by(|a, b| {
        let da = js_number(&prop(Some(a), "distance"));
        let db = js_number(&prop(Some(b), "distance"));
        let diff = da - db;
        if diff < 0.0 {
            std::cmp::Ordering::Less
        } else if diff > 0.0 {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    out
}
