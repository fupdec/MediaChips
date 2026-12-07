//! Run JavaScript `RegExp` sources verbatim (ECMAScript semantics via the
//! `regress` crate): `test`, `exec`, `matchAll`, `search` and `replace`
//! with a fixed or computed replacement. Compiled regexes are cached by
//! `(source, flags)`. Indices are UTF-8 byte offsets into the input; callers
//! slice the same `&str`, which is equivalent to JS UTF-16 slicing at match
//! boundaries.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use regress::Regex;

type Cache = Mutex<HashMap<(String, String), Option<Arc<Regex>>>>;

fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The compiled regex, or `None` when `regress` rejects the source (callers
/// treat that like `new RegExp` throwing).
pub fn compile(src: &str, flags: &str) -> Option<Arc<Regex>> {
    let key = (src.to_string(), flags.to_string());
    if let Some(hit) = cache().lock().unwrap().get(&key) {
        return hit.clone();
    }
    let re = Regex::with_flags(src, flags).ok().map(Arc::new);
    let mut c = cache().lock().unwrap();
    if c.len() > 4096 {
        c.clear();
    }
    c.insert(key, re.clone());
    re
}

/// One match: `groups[0]` is the whole match, `groups[i]` capture `i`
/// (`None` = `undefined`). `start`/`end` are byte offsets.
#[derive(Debug, Clone)]
pub struct JsMatch {
    pub groups: Vec<Option<String>>,
    pub start: usize,
    pub end: usize,
}

impl JsMatch {
    /// `match[i]` as a string, `undefined` → `None`.
    pub fn get(&self, i: usize) -> Option<&str> {
        self.groups.get(i).and_then(|g| g.as_deref())
    }
    /// `match[0]`.
    pub fn full(&self) -> &str {
        self.get(0).unwrap_or("")
    }
}

fn to_match(m: &regress::Match, text: &str) -> JsMatch {
    let mut groups = Vec::with_capacity(m.captures.len() + 1);
    groups.push(Some(text[m.range.clone()].to_string()));
    for c in &m.captures {
        groups.push(c.as_ref().map(|r| text[r.clone()].to_string()));
    }
    JsMatch { groups, start: m.range.start, end: m.range.end }
}

/// `re.test(text)` (a fresh, non-global regex).
pub fn test(src: &str, flags: &str, text: &str) -> bool {
    compile(src, flags).map(|re| re.find(text).is_some()).unwrap_or(false)
}

/// `text.match(re)` / `re.exec(text)` for a non-global regex.
pub fn exec(src: &str, flags: &str, text: &str) -> Option<JsMatch> {
    let re = compile(src, flags)?;
    let m = re.find(text)?;
    Some(to_match(&m, text))
}

/// `[...text.matchAll(re)]` (`re` global).
pub fn match_all(src: &str, flags: &str, text: &str) -> Vec<JsMatch> {
    match compile(src, flags) {
        Some(re) => re.find_iter(text).map(|m| to_match(&m, text)).collect(),
        None => Vec::new(),
    }
}

/// `text.search(re)` as a byte offset.
pub fn search(src: &str, flags: &str, text: &str) -> Option<usize> {
    compile(src, flags)?.find(text).map(|m| m.range.start)
}

/// `text.replace(re, fn)` — every match when `global`, else only the first.
pub fn replace_with(src: &str, flags: &str, text: &str, global: bool, mut f: impl FnMut(&JsMatch) -> String) -> String {
    let Some(re) = compile(src, flags) else { return text.to_string() };
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in re.find_iter(text) {
        let jm = to_match(&m, text);
        out.push_str(&text[last..jm.start]);
        out.push_str(&f(&jm));
        last = jm.end;
        if !global {
            break;
        }
    }
    out.push_str(&text[last..]);
    out
}

/// `text.replace(re, literal)` where `literal` has no `$` patterns.
pub fn replace_literal(src: &str, flags: &str, text: &str, global: bool, literal: &str) -> String {
    replace_with(src, flags, text, global, |_| literal.to_string())
}
