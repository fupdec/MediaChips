//! Faithful port of `api/services/pathTokenizer.ts` — the tag-suggestion
//! tokenizer used by `Task/getMostPopularWordsFromMedia`.
//!
//! The port reproduces the exact pipeline:
//!   tokenizeFilePath -> (per segment) splitSegment -> normalizeToken ->
//!   filter(isNoiseToken)
//!
//! Character-class fidelity notes:
//!   * The camelCase split regexes use the literal JS classes `[a-zа-яё]` /
//!     `[A-ZА-ЯЁ]` (ASCII + Cyrillic, case-sensitive, no `/i`, no `/u`). The
//!     Cyrillic letters ё (U+0451) / Ё (U+0401) sit outside the а-я / А-Я blocks
//!     so they are listed explicitly, just like the source.
//!   * JS `\d` is always ASCII `[0-9]` (even without `/u`); the Rust `regex`
//!     crate's `\d` is Unicode, so every `\d` is written as `[0-9]`.
//!   * JS `\s` (the split separator) is a fixed set of code points; it is spelled
//!     out explicitly below rather than relying on Rust's Unicode `\s`.
//!   * `normalizeToken` does `String.normalize('NFKD')` then strips combining
//!     marks U+0300–U+036F, lowercases, then removes every char outside
//!     `[a-zа-яё0-9]` (with `/i`, so both cases are kept). We keep both cases to
//!     honor `/i` even though lowercasing runs first.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use crate::validation::js_extname;

/// One tokenized unit, mirroring the JS `{ token, source, segment, weight }`.
pub struct PathToken {
    pub token: String,
    pub source: &'static str,
    pub segment: String,
    pub weight: f64,
}

// ---- compiled regexes ------------------------------------------------------

/// `/([a-zа-яё])([A-ZА-ЯЁ])/g` — lower→Upper camelCase boundary.
static CAMEL_LOWER_UPPER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([a-z\x{0430}-\x{044f}\x{0451}])([A-Z\x{0410}-\x{042f}\x{0401}])").unwrap()
});

/// `/([A-ZА-ЯЁ]+)([A-ZА-ЯЁ][a-zа-яё])/g` — UPPER run followed by Upper+lower.
static CAMEL_UPPER_RUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"([A-Z\x{0410}-\x{042f}\x{0401}]+)([A-Z\x{0410}-\x{042f}\x{0401}][a-z\x{0430}-\x{044f}\x{0451}])",
    )
    .unwrap()
});

/// `/[_\-.()[\]{}]+/g` — separator punctuation collapsed to a single space.
static SEP_PUNCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[_\-.()\[\]{}]+").unwrap());

/// JS `\s+` as a Regex over the exact ECMAScript whitespace set.
static WS_SPLIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"[ \t\n\x{0b}\x{0c}\r\x{00a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}]+",
    )
    .unwrap()
});

/// `/\.zip!\//gi` after `\\` → `/`: strip ZIP virtual-path markers.
static ZIP_MARKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.zip!/").unwrap());

/// `/^\d+$/` — a pure-number token.
static ALL_DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]+$").unwrap());

/// `/^[a-zа-яё]{1,3}\d{1,6}$/` — scene/season codes like `s01`, `dvd5`.
static ALNUM_CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z\x{0430}-\x{044f}\x{0451}]{1,3}[0-9]{1,6}$").unwrap());

/// `PATH_NOISE_PATTERNS_TOKENIZER` (shared codec/resolution/container noise +
/// the tag-suggestion extras), in source order.
static NOISE_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"^(?:19|20)[0-9]{2}$",
        r"^[0-9]{3,4}p$",
        r"^[0-9]+k$",
        r"^x26[45]$",
        r"^h26[45]$",
        r"^hevc$",
        r"^avc$",
        r"^aac$",
        r"^mp[34]$",
        r"^mkv$",
        r"^mov$",
        r"^webm$",
        r"^avi$",
        r"^jpg$",
        r"^jpeg$",
        r"^png$",
        r"^gif$",
        r"^web$",
        r"^www$",
        r"^http$",
        r"^https$",
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});

/// `PATH_STOP_WORDS` (shared/pathParser/stopWords.ts).
static PATH_STOP_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "the", "there", "by", "at", "and", "so", "if", "than", "but", "about", "in", "on", "was",
        "for", "that", "said", "a", "or", "of", "to", "will", "be", "what", "get", "go", "think",
        "just", "every", "are", "it", "were", "had", "i", "very",
    ]
    .into_iter()
    .collect()
});

/// `SUGGESTION_STOP_WORDS` (pathTokenizer.ts).
static SUGGESTION_STOP_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        // Site / domain fragments
        "com", "www", "http", "https", "zip", "net", "org", "site",
        // Organization folders
        "pron", "unsorted", "torrents", "torrent", "best", "downloads", "downloaded", "download",
        "movies", "movie", "videos", "video", "photo", "photos", "pic", "pics", "picture",
        "pictures", "image", "images", "free", "full", "new", "pack", "all", "unknown",
        // Descriptive words that do not form meaningful tags
        "only", "fans",
        // Adult/descriptive noise that pollutes performer tags
        "porn", "cam", "webcam", "whores", "whore", "fart",
        // Language/site prefixes that should not join across folders
        "rus", "de", "von", "re", "la",
        // Codecs / containers / misc
        "dvd", "qtgmc", "vts",
    ]
    .into_iter()
    .collect()
});

// ---- pipeline --------------------------------------------------------------

/// `normalizeToken(value)`.
fn normalize_token(value: &str) -> String {
    // NFKD decomposition, then strip combining diacritical marks U+0300–U+036F.
    let stripped: String = value
        .nfkd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect();
    // toLowerCase() then keep only [a-z A-Z а-я А-Я ё Ё 0-9] (the `/i` class).
    stripped
        .to_lowercase()
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric()
                || ('\u{0410}'..='\u{044f}').contains(c) // А-Я and а-я (contiguous)
                || *c == '\u{0401}' // Ё
                || *c == '\u{0451}' // ё
        })
        .collect()
}

/// `splitSegment(segment)`.
fn split_segment(segment: &str) -> Vec<String> {
    let step1 = CAMEL_LOWER_UPPER.replace_all(segment, "$1 $2");
    let step2 = CAMEL_UPPER_RUN.replace_all(&step1, "$1 $2");
    let step3 = SEP_PUNCT.replace_all(&step2, " ");
    WS_SPLIT
        .split(&step3)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

/// `isNoiseToken(token)` with the default `minLength = 3`.
fn is_noise_token(token: &str) -> bool {
    if token.is_empty() || token.chars().count() < 3 {
        return true;
    }
    if ALL_DIGITS.is_match(token) {
        return true;
    }
    if PATH_STOP_WORDS.contains(token) {
        return true;
    }
    if SUGGESTION_STOP_WORDS.contains(token) {
        return true;
    }
    if ALNUM_CODE.is_match(token) {
        return true;
    }
    NOISE_PATTERNS.iter().any(|re| re.is_match(token))
}

/// `tokenizeSegment(segment)` = splitSegment -> normalizeToken -> !isNoiseToken.
fn tokenize_segment(segment: &str) -> Vec<String> {
    split_segment(segment)
        .into_iter()
        .map(|part| normalize_token(&part))
        .filter(|tok| !is_noise_token(tok))
        .collect()
}

/// `tokenizeFilePath(filePath, { folderWeight, fileWeight })` — returns the flat
/// `tokens` array (the only field the controller consumes). `folder_weight` /
/// `file_weight` are the already-resolved numeric weights.
pub fn tokenize_file_path(file_path: &str, folder_weight: f64, file_weight: f64) -> Vec<PathToken> {
    tokenize_file_path_with_folders(file_path, folder_weight, file_weight).0
}

/// `tokenizeFilePath` returning both `tokens` and the `folders` segment list.
pub fn tokenize_file_path_with_folders(
    file_path: &str,
    folder_weight: f64,
    file_weight: f64,
) -> (Vec<PathToken>, Vec<String>) {
    // `const ext = path.parse(filePath).ext || ''` (win32 extname semantics).
    let ext = js_extname(file_path);
    let ext_u16 = ext.encode_utf16().count();

    // `zipNormalized = filePath.replace(/\\/g,'/').replace(/\.zip!\//gi,'/')`.
    let backslashed = file_path.replace('\\', "/");
    let zip_normalized = ZIP_MARKER.replace_all(&backslashed, "/").into_owned();

    // `withoutExt = ext ? zipNormalized.slice(0, len - ext.length) : zipNormalized`
    // — slice lengths are UTF-16 code units, and a non-positive end yields "".
    let without_ext = if ext_u16 == 0 {
        zip_normalized.clone()
    } else {
        let units: Vec<u16> = zip_normalized.encode_utf16().collect();
        if ext_u16 >= units.len() {
            String::new()
        } else {
            String::from_utf16_lossy(&units[..units.len() - ext_u16])
        }
    };

    // `segments = withoutExt.split(/[\/\\]/).filter(Boolean)`.
    let segments: Vec<&str> = without_ext
        .split(|c| c == '/' || c == '\\')
        .filter(|s| !s.is_empty())
        .collect();

    // `fileName = segments.pop() || ''; folders = segments`.
    let (folders, file_name): (&[&str], &str) = match segments.split_last() {
        Some((last, rest)) => (rest, last),
        None => (&[], ""),
    };

    let mut tokens = Vec::new();
    for folder in folders {
        for tok in tokenize_segment(folder) {
            tokens.push(PathToken {
                token: tok,
                source: "folder",
                segment: (*folder).to_string(),
                weight: folder_weight,
            });
        }
    }
    for tok in tokenize_segment(file_name) {
        tokens.push(PathToken {
            token: tok,
            source: "file",
            segment: file_name.to_string(),
            weight: file_weight,
        });
    }
    (tokens, folders.iter().map(|f| (*f).to_string()).collect())
}
