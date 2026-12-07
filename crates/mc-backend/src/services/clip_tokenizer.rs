//! CLIP text tokenizer — a faithful port of what `@xenova/transformers` 2.17.2
//! (`src/tokenizers.js`) does for `Xenova/clip-vit-base-patch32`'s
//! `tokenizer.json` when `embedClipTexts` calls
//! `tokenizer([text], { padding: true, truncation: true })`.
//!
//! Pipeline (`PreTrainedTokenizer._call` → `_encode_plus` → `_encode_text`):
//! 1. split the raw text on the added (special) tokens
//!    (`text.split(added_tokens_regex).filter(x => x)`), keeping them as-is;
//! 2. every other section: normalizer `Sequence[NFC, Replace(/\s+/gu, " "),
//!    Lowercase]`; an empty result yields no tokens;
//! 3. pre-tokenizer `Sequence[Split(invert → text.match(pattern)),
//!    ByteLevel(use_regex, no prefix space)]`, each piece mapped through the
//!    GPT-2 bytes→unicode table;
//! 4. model `BPE` (heap-based merge with positional bias, `</w>` end-of-word
//!    suffix, unknown → `<|endoftext|>`);
//! 5. post-processor `RobertaProcessing`: `[<|startoftext|>] + tokens +
//!    [<|endoftext|>]`;
//! 6. truncation to `model_max_length` (77) — `truncateHelper` cuts the tail,
//!    so an over-long query loses its final `<|endoftext|>` exactly like Node.
//!
//! A single text is never padded (`max_length` = its own length).
//!
//! Regex note: JS `\s` (used by the normalizer) is spelled out explicitly
//! because Rust's `\s` is Unicode `White_Space` (adds U+0085, lacks U+FEFF).
//! The ByteLevel GPT-2 regex's whitespace alternatives (`\s+(?!\S)|\s+`, a
//! lookahead Rust's `regex` lacks) are dropped: its input is the output of the
//! `Split` pre-tokenizer, whose matches never contain whitespace, so they can
//! never match there.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use regex::Regex;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

/// ECMAScript `WhiteSpace` + `LineTerminator` (the `\s` class).
const JS_WS: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

pub struct ClipTokenizer {
    vocab: HashMap<String, i64>,
    bpe_ranks: HashMap<String, usize>,
    end_of_word_suffix: String,
    unk_token: String,
    /// `(content, id)` of the added tokens, in `added_tokens` order.
    added: Vec<(String, i64)>,
    added_re: Option<Regex>,
    replace_ws: Regex,
    split_re: Regex,
    byte_level_re: Regex,
    byte_encoder: [char; 256],
    cls: String,
    sep: String,
    max_length: usize,
}

/// GPT-2 `bytes_to_unicode()` (`BYTES_TO_UNICODE`).
fn bytes_to_unicode() -> [char; 256] {
    let mut bs: Vec<u32> = (u32::from('!')..=u32::from('~'))
        .chain(0xA1..=0xAC)
        .chain(0xAE..=0xFF)
        .collect();
    let mut cs = bs.clone();
    let mut n = 0u32;
    for b in 0..256u32 {
        if !bs.contains(&b) {
            bs.push(b);
            cs.push(256 + n);
            n += 1;
        }
    }
    let mut out = ['\0'; 256];
    for (b, c) in bs.iter().zip(cs.iter()) {
        out[*b as usize] = char::from_u32(*c).unwrap();
    }
    out
}

/// `createPattern` for a `{ Regex }` pattern: JS-only fixups (`\#`, `\&`, `\~`
/// unescaped), then `\s` rewritten to the JS whitespace class.
fn js_pattern_to_rust(src: &str) -> String {
    let src = src.replace(r"\#", "#").replace(r"\&", "&").replace(r"\~", "~");
    // `\s` → the JS class: bare outside a character class, inlined inside one.
    let mut out = String::with_capacity(src.len() + 64);
    let mut in_class = false;
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('s') if in_class => out.push_str(JS_WS),
                Some('s') => {
                    out.push('[');
                    out.push_str(JS_WS);
                    out.push(']');
                }
                Some(n) => {
                    out.push('\\');
                    out.push(n);
                }
                None => out.push('\\'),
            },
            '[' if !in_class => {
                in_class = true;
                out.push(c);
            }
            ']' if in_class => {
                in_class = false;
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

fn regex_escape(s: &str) -> String {
    regex::escape(s)
}

impl ClipTokenizer {
    /// Build from `tokenizer.json` + `tokenizer_config.json`.
    pub fn from_json(tok: &Value, cfg: &Value) -> Result<Self, String> {
        let model = &tok["model"];
        if model["type"].as_str() != Some("BPE") {
            return Err("CLIP tokenizer: unsupported model type".into());
        }
        let vocab: HashMap<String, i64> = model["vocab"]
            .as_object()
            .ok_or("CLIP tokenizer: missing vocab")?
            .iter()
            .map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(-1)))
            .collect();
        let merges = model["merges"].as_array().ok_or("CLIP tokenizer: missing merges")?;
        let mut bpe_ranks = HashMap::with_capacity(merges.len());
        for (i, m) in merges.iter().enumerate() {
            let key = match m {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts
                    .iter()
                    .map(|p| p.as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => continue,
            };
            // `new Map(merges.map((x, i) => [x, i]))`: a later duplicate wins.
            bpe_ranks.insert(key, i);
        }
        let added: Vec<(String, i64)> = tok["added_tokens"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|t| {
                        (
                            t["content"].as_str().unwrap_or("").to_string(),
                            t["id"].as_i64().unwrap_or(-1),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        // `${lstrip ? '\\s*' : ''}(${escape(content)})${rstrip ? '\\s*' : ''}` joined by `|`.
        let added_re = if added.is_empty() {
            None
        } else {
            let arr = tok["added_tokens"].as_array().unwrap();
            let parts: Vec<String> = arr
                .iter()
                .map(|t| {
                    let ws = format!("[{JS_WS}]*");
                    format!(
                        "{}({}){}",
                        if t["lstrip"].as_bool().unwrap_or(false) { ws.as_str() } else { "" },
                        regex_escape(t["content"].as_str().unwrap_or("")),
                        if t["rstrip"].as_bool().unwrap_or(false) { ws.as_str() } else { "" },
                    )
                })
                .collect();
            Some(Regex::new(&parts.join("|")).map_err(|e| e.to_string())?)
        };

        // Normalizer Replace pattern and Split pattern from the config.
        let mut replace_src = r"\s+".to_string();
        if let Some(list) = tok["normalizer"]["normalizers"].as_array() {
            for n in list {
                if n["type"] == "Replace" {
                    if let Some(r) = n["pattern"]["Regex"].as_str() {
                        replace_src = r.to_string();
                    }
                }
            }
        }
        let mut split_src: Option<String> = None;
        if let Some(list) = tok["pre_tokenizer"]["pretokenizers"].as_array() {
            for p in list {
                if p["type"] == "Split" {
                    split_src = p["pattern"]["Regex"].as_str().map(str::to_string);
                }
            }
        }
        let split_src = split_src.ok_or("CLIP tokenizer: missing Split pre-tokenizer")?;
        let replace_ws = Regex::new(&js_pattern_to_rust(&replace_src)).map_err(|e| e.to_string())?;
        let split_re = Regex::new(&js_pattern_to_rust(&split_src)).map_err(|e| e.to_string())?;
        let byte_level_re = Regex::new(&format!(
            r"'s|'t|'re|'ve|'m|'ll|'d| ?\p{{L}}+| ?\p{{N}}+| ?[^{JS_WS}\p{{L}}\p{{N}}]+"
        ))
        .map_err(|e| e.to_string())?;

        let post = &tok["post_processor"];
        let cls = post["cls"][0].as_str().unwrap_or("<|startoftext|>").to_string();
        let sep = post["sep"][0].as_str().unwrap_or("<|endoftext|>").to_string();
        let max_length = cfg["model_max_length"].as_u64().unwrap_or(77) as usize;

        Ok(ClipTokenizer {
            vocab,
            bpe_ranks,
            end_of_word_suffix: model["end_of_word_suffix"].as_str().unwrap_or("").to_string(),
            unk_token: model["unk_token"].as_str().unwrap_or("").to_string(),
            added,
            added_re,
            replace_ws,
            split_re,
            byte_level_re,
            byte_encoder: bytes_to_unicode(),
            cls,
            sep,
            max_length,
        })
    }

    /// JS `text.split(added_tokens_regex).filter(x => x)`: the pieces between
    /// matches plus every participating capture group of each match.
    fn split_added(&self, text: &str) -> Vec<String> {
        let Some(re) = &self.added_re else {
            return if text.is_empty() { Vec::new() } else { vec![text.to_string()] };
        };
        let mut out = Vec::new();
        let mut prev = 0usize;
        for caps in re.captures_iter(text) {
            let m = caps.get(0).unwrap();
            // `String.prototype.split` skips an empty match at the very end /
            // at the current position; the added-token pattern never matches
            // empty, so every match splits.
            out.push(text[prev..m.start()].to_string());
            for g in caps.iter().skip(1).flatten() {
                out.push(g.as_str().to_string());
            }
            prev = m.end();
        }
        out.push(text[prev..].to_string());
        out.into_iter().filter(|s| !s.is_empty()).collect()
    }

    /// Normalizer `Sequence[NFC, Replace, Lowercase]`.
    fn normalize(&self, text: &str) -> String {
        let nfc: String = text.nfc().collect();
        let replaced = self.replace_ws.replace_all(&nfc, " ");
        replaced.to_lowercase()
    }

    /// Pre-tokenizer `Sequence[Split(invert), ByteLevel]`.
    fn pre_tokenize(&self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for piece in self.split_re.find_iter(text) {
            for sub in self.byte_level_re.find_iter(piece.as_str()) {
                let mapped: String = sub
                    .as_str()
                    .bytes()
                    .map(|b| self.byte_encoder[b as usize])
                    .collect();
                out.push(mapped);
            }
        }
        out
    }

    /// `BPE.bpe(token)` — heap-based merge, lowest `rank + bias` first.
    fn bpe(&self, token: &str) -> Vec<String> {
        if token.is_empty() {
            return Vec::new();
        }
        let mut word: Vec<String> = token.chars().map(|c| c.to_string()).collect();
        if !self.end_of_word_suffix.is_empty() {
            let last = word.len() - 1;
            word[last].push_str(&self.end_of_word_suffix);
        }
        if word.len() <= 1 {
            return word;
        }

        struct Node {
            token: String,
            bias: f64,
            prev: Option<usize>,
            next: Option<usize>,
            deleted: bool,
        }
        #[derive(PartialEq)]
        struct Entry {
            score: f64,
            seq: usize,
            node: usize,
        }
        impl Eq for Entry {}
        impl PartialOrd for Entry {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for Entry {
            // Min-heap on score (then insertion order) inside a max BinaryHeap.
            fn cmp(&self, other: &Self) -> Ordering {
                other
                    .score
                    .partial_cmp(&self.score)
                    .unwrap_or(Ordering::Equal)
                    .then(other.seq.cmp(&self.seq))
            }
        }

        let len = word.len();
        let mut nodes: Vec<Node> = Vec::with_capacity(len * 2);
        for (i, t) in word.into_iter().enumerate() {
            nodes.push(Node {
                token: t,
                bias: i as f64 / len as f64,
                prev: if i == 0 { None } else { Some(i - 1) },
                next: if i + 1 < len { Some(i + 1) } else { None },
                deleted: false,
            });
        }
        let mut heap: BinaryHeap<Entry> = BinaryHeap::new();
        let mut seq = 0usize;
        let ranks = &self.bpe_ranks;
        let add_node = |nodes: &Vec<Node>, heap: &mut BinaryHeap<Entry>, seq: &mut usize, idx: usize| {
            let n = &nodes[idx];
            let Some(next) = n.next else { return };
            let key = format!("{} {}", n.token, nodes[next].token);
            if let Some(&rank) = ranks.get(&key) {
                heap.push(Entry { score: rank as f64 + n.bias, seq: *seq, node: idx });
                *seq += 1;
            }
        };
        for i in 0..len - 1 {
            add_node(&nodes, &mut heap, &mut seq, i);
        }
        let mut start = 0usize;

        while let Some(Entry { node, .. }) = heap.pop() {
            let Some(next) = nodes[node].next else { continue };
            if nodes[node].deleted || nodes[next].deleted {
                continue;
            }
            nodes[node].deleted = true;
            nodes[next].deleted = true;

            // Replace the previous node with a fresh copy.
            if let Some(prev) = nodes[node].prev {
                let copy = Node {
                    token: nodes[prev].token.clone(),
                    bias: nodes[prev].bias,
                    prev: nodes[prev].prev,
                    next: nodes[prev].next,
                    deleted: false,
                };
                nodes[prev].deleted = true;
                let copy_idx = nodes.len();
                nodes.push(copy);
                nodes[node].prev = Some(copy_idx);
                match nodes[copy_idx].prev {
                    Some(pp) => nodes[pp].next = Some(copy_idx),
                    None => start = copy_idx,
                }
            }

            let merged = Node {
                token: format!("{}{}", nodes[node].token, nodes[next].token),
                bias: nodes[node].bias,
                prev: nodes[node].prev,
                next: nodes[next].next,
                deleted: false,
            };
            let merged_idx = nodes.len();
            nodes.push(merged);
            match nodes[merged_idx].prev {
                Some(p) => {
                    nodes[p].next = Some(merged_idx);
                    add_node(&nodes, &mut heap, &mut seq, p);
                }
                None => start = merged_idx,
            }
            if let Some(n) = nodes[merged_idx].next {
                nodes[n].prev = Some(merged_idx);
                add_node(&nodes, &mut heap, &mut seq, merged_idx);
            }
        }

        let mut result = Vec::new();
        let mut cur = Some(start);
        while let Some(i) = cur {
            result.push(nodes[i].token.clone());
            cur = nodes[i].next;
        }
        result
    }

    /// `BPE.encode(tokens)`: out-of-vocab pieces become the unknown token.
    fn model_encode(&self, tokens: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for t in tokens {
            for piece in self.bpe(t) {
                if self.vocab.contains_key(&piece) {
                    out.push(piece);
                } else {
                    out.push(self.unk_token.clone());
                }
            }
        }
        out
    }

    /// `_encode_text(text)`.
    fn encode_text(&self, text: &str) -> Vec<String> {
        let mut tokens = Vec::new();
        for section in self.split_added(text) {
            if self.added.iter().any(|(c, _)| *c == section) {
                tokens.push(section);
                continue;
            }
            let x = self.normalize(&section);
            if x.is_empty() {
                continue;
            }
            let pre = self.pre_tokenize(&x);
            tokens.extend(self.model_encode(&pre));
        }
        tokens
    }

    fn token_id(&self, t: &str) -> i64 {
        // `convert_tokens_to_ids`: `tokens_to_ids.get(t) ?? unk_token_id`.
        self.vocab
            .get(t)
            .copied()
            .or_else(|| self.vocab.get(&self.unk_token).copied())
            .unwrap_or(0)
    }

    /// `tokenizer([text], { padding: true, truncation: true }).input_ids[0]`.
    pub fn encode(&self, text: &str) -> Vec<i64> {
        let mut tokens = vec![self.cls.clone()];
        tokens.extend(self.encode_text(text));
        tokens.push(self.sep.clone());
        let mut ids: Vec<i64> = tokens.iter().map(|t| self.token_id(t)).collect();
        ids.truncate(self.max_length);
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parity vs transformers.js: `MC_CLIP_TOKFIX` = JSON `{dir, cases:[{text, ids}]}`
    /// produced by `AutoTokenizer(text, {padding, truncation}).input_ids`.
    #[test]
    #[ignore]
    fn ids_match_transformers_js_fixture() {
        let fix = std::env::var("MC_CLIP_TOKFIX").expect("MC_CLIP_TOKFIX");
        let fix: Value = serde_json::from_str(&std::fs::read_to_string(fix).unwrap()).unwrap();
        let dir = std::path::Path::new(fix["dir"].as_str().unwrap());
        let read = |n: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(n)).unwrap()).unwrap()
        };
        let t = ClipTokenizer::from_json(&read("tokenizer.json"), &read("tokenizer_config.json")).unwrap();
        let mut bad = 0;
        let cases = fix["cases"].as_array().unwrap();
        for c in cases {
            let text = c["text"].as_str().unwrap();
            let want: Vec<i64> = c["ids"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
            let got = t.encode(text);
            if got != want {
                bad += 1;
                eprintln!("MISMATCH {text:?}\n  want {want:?}\n  got  {got:?}");
            }
        }
        eprintln!("{} / {} cases match", cases.len() - bad, cases.len());
        assert_eq!(bad, 0);
    }
}
