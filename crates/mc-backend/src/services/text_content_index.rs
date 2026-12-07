//! Port of the `extractTextIndexFromPath` path of `api/services/textContentIndex.ts`
//! (what `mediaPostProcess.processTextMedia` consumes). Only the add-time
//! indexing surface is ported here; the search-time `buildContentSnippet` helper
//! is not needed by addMedia.

use std::io::Read;
use std::sync::OnceLock;

use regex::Regex;

/// `TEXT_INDEX_EXTENSIONS`.
const TEXT_INDEX_EXTENSIONS: [&str; 4] = ["txt", "html", "htm", "md"];
/// `TEXT_INDEX_MAX_BYTES`.
const TEXT_INDEX_MAX_BYTES: usize = 65_536;
/// `TEXT_EXCERPT_MAX_CHARS`.
const TEXT_EXCERPT_MAX_CHARS: usize = 280;

/// `extractTextIndexFromPath` payload.
pub struct TextIndexPayload {
    pub content: String,
    pub excerpt: String,
    pub truncated: bool,
}

/// `getTextIndexExtension(filePath)`: the lowercased extension of the last path
/// segment, or "" when there is no usable extension (no dot, leading dot, or a
/// trailing dot).
fn get_text_index_extension(file_path: &str) -> String {
    // base = String(filePath).split(/[/\\]/).pop()
    let base = file_path
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or("");
    // dot = base.lastIndexOf('.'); if (dot <= 0 || dot === base.length-1) return ''
    match base.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < base.len() => base[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// `isTextIndexablePath(filePath)`.
pub fn is_text_indexable_path(file_path: &str) -> bool {
    let ext = get_text_index_extension(file_path);
    TEXT_INDEX_EXTENSIONS.contains(&ext.as_str())
}

/// `looksLikeBinaryBuffer(buf)`: a NUL in the first 4 KiB, or > 5% "weird"
/// control bytes (code < 32, excluding TAB/LF/CR).
fn looks_like_binary_buffer(buf: &[u8]) -> bool {
    if buf.is_empty() {
        return false;
    }
    let n = buf.len().min(4096);
    let slice = &buf[..n];
    let mut weird = 0usize;
    for &code in slice {
        if code == 0 {
            return true;
        }
        if code == 9 || code == 10 || code == 13 {
            continue;
        }
        if code < 32 {
            weird += 1;
        }
    }
    (weird as f64) / (slice.len() as f64) > 0.05
}

fn html_regexes() -> &'static [(Regex, &'static str)] {
    static RE: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    RE.get_or_init(|| {
        vec![
            // `(?is)` = case-insensitive + dot-matches-newline, mirroring JS
            // `gi` over `[\s\S]*?`. Lazy `*?` matches JS non-greedy.
            (Regex::new(r"(?is)<script.*?</script>").unwrap(), " "),
            (Regex::new(r"(?is)<style.*?</style>").unwrap(), " "),
            (Regex::new(r"<[^>]+>").unwrap(), " "),
            (Regex::new(r"(?i)&nbsp;").unwrap(), " "),
            (Regex::new(r"(?i)&amp;").unwrap(), "&"),
            (Regex::new(r"(?i)&lt;").unwrap(), "<"),
            (Regex::new(r"(?i)&gt;").unwrap(), ">"),
            (Regex::new(r"(?i)&quot;").unwrap(), "\""),
            (Regex::new(r"&#39;").unwrap(), "'"),
        ]
    })
}

fn whitespace_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

/// `stripHtmlToText(html)`.
fn strip_html_to_text(html: &str) -> String {
    let mut text = html.to_string();
    for (re, rep) in html_regexes() {
        text = re.replace_all(&text, *rep).into_owned();
    }
    let collapsed = whitespace_regex().replace_all(&text, " ");
    collapsed.trim().to_string()
}

/// `content.replace(/\s+/g,' ').trim().slice(0, 280)` — the excerpt. `slice` is
/// by UTF-16 code units in JS; we slice by Unicode scalar chars, which agrees for
/// BMP text (the overwhelming case for indexable text files).
fn build_excerpt(content: &str) -> String {
    let collapsed = whitespace_regex().replace_all(content, " ");
    let trimmed = collapsed.trim();
    trimmed.chars().take(TEXT_EXCERPT_MAX_CHARS).collect()
}

/// `extractTextIndexFromPath(filePath)` → `None` for a non-indexable extension,
/// a missing file, a binary-looking prefix, or any read error.
pub fn extract_text_index_from_path(file_path: &str) -> Option<TextIndexPayload> {
    if !is_text_indexable_path(file_path) {
        return None;
    }
    if std::fs::metadata(file_path).is_err() {
        return None;
    }

    let mut file = std::fs::File::open(file_path).ok()?;
    // Read up to TEXT_INDEX_MAX_BYTES + 1 to detect truncation.
    let mut buf = Vec::new();
    file.by_ref()
        .take((TEXT_INDEX_MAX_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    let bytes_read = buf.len();
    let truncated = bytes_read > TEXT_INDEX_MAX_BYTES;
    let slice = &buf[..bytes_read.min(TEXT_INDEX_MAX_BYTES)];
    if looks_like_binary_buffer(slice) {
        return None;
    }

    // `slice.toString('utf8').replace(/\u0000/g, '')`.
    let mut text = String::from_utf8_lossy(slice).replace('\u{0}', "");
    let ext = get_text_index_extension(file_path);
    if ext == "html" || ext == "htm" {
        text = strip_html_to_text(&text);
    }

    let excerpt = build_excerpt(&text);
    Some(TextIndexPayload {
        content: text,
        excerpt,
        truncated,
    })
}
