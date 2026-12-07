//! llama.cpp runtime for Local AI (tramo L2): the same prebuilt `llama` /
//! `ggml` libraries node-llama-cpp ships (`@node-llama-cpp/<platform>-<arch>[-vulkan]`,
//! `ggml.<variant>.dll` on Windows, `libggml.<variant>.so` on Linux), loaded
//! with libloading, plus a faithful
//! port of the parts of node-llama-cpp's `LlamaChat` streaming that decide the
//! `onTextChunk` sequence: `StopGenerationDetector`, `TokenStreamRegulator`,
//! `getQueuedTokensBeforeStopTrigger`, the partial-UTF-8 hold / lock logic and
//! `SegmentHandler` (thought segments).
//!
//! Sampling is greedy (LlamaChatSession default: no temperature, no penalties),
//! the context is created per chat (contextSize 4096, batch 512) like
//! `loadedModel.createContext({contextSize: 4096})`.

use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_void, CString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use libloading::Library;

type Tok = i32;
const FFFD: u16 = 0xFFFD;
const MAX_RECENT: usize = 3; // maxRecentDetokenizerTokens

// ---------------------------------------------------------------------------
// FFI
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct ModelParams {
    devices: *mut c_void,
    tensor_buft_overrides: *const c_void,
    n_gpu_layers: i32,
    split_mode: i32,
    main_gpu: i32,
    tensor_split: *const f32,
    progress_callback: *const c_void,
    progress_callback_user_data: *mut c_void,
    kv_overrides: *const c_void,
    vocab_only: bool,
    use_mmap: bool,
    use_direct_io: bool,
    use_mlock: bool,
    check_tensors: bool,
    use_extra_bufts: bool,
    no_host: bool,
    no_alloc: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ContextParams {
    n_ctx: u32,
    n_batch: u32,
    n_ubatch: u32,
    n_seq_max: u32,
    n_rs_seq: u32,
    n_outputs_max: u32,
    n_threads: i32,
    n_threads_batch: i32,
    ctx_type: i32,
    rope_scaling_type: i32,
    pooling_type: i32,
    attention_type: i32,
    flash_attn_type: i32,
    rope_freq_base: f32,
    rope_freq_scale: f32,
    yarn_ext_factor: f32,
    yarn_attn_factor: f32,
    yarn_beta_fast: f32,
    yarn_beta_slow: f32,
    yarn_orig_ctx: u32,
    defrag_thold: f32,
    cb_eval: *const c_void,
    cb_eval_user_data: *mut c_void,
    type_k: i32,
    type_v: i32,
    abort_callback: *const c_void,
    abort_callback_data: *mut c_void,
    embeddings: bool,
    offload_kqv: bool,
    no_perf: bool,
    op_offload: bool,
    swa_full: bool,
    kv_unified: bool,
    samplers: *mut c_void,
    n_samplers: usize,
    ctx_other: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Batch {
    n_tokens: i32,
    token: *mut i32,
    embd: *mut f32,
    pos: *mut i32,
    n_seq_id: *mut i32,
    seq_id: *mut *mut i32,
    logits: *mut i8,
}

type LogCb = unsafe extern "C" fn(i32, *const c_char, *mut c_void);

struct Api {
    _ggml: Library,
    _llama: Library,
    model_default_params: unsafe extern "C" fn() -> ModelParams,
    context_default_params: unsafe extern "C" fn() -> ContextParams,
    model_load_from_file: unsafe extern "C" fn(*const c_char, ModelParams) -> *mut c_void,
    model_free: unsafe extern "C" fn(*mut c_void),
    model_get_vocab: unsafe extern "C" fn(*const c_void) -> *const c_void,
    init_from_model: unsafe extern "C" fn(*mut c_void, ContextParams) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    tokenize: unsafe extern "C" fn(*const c_void, *const c_char, i32, *mut i32, i32, bool, bool) -> i32,
    detokenize: unsafe extern "C" fn(*const c_void, *const i32, i32, *mut c_char, i32, bool, bool) -> i32,
    batch_init: unsafe extern "C" fn(i32, i32, i32) -> Batch,
    batch_free: unsafe extern "C" fn(Batch),
    decode: unsafe extern "C" fn(*mut c_void, Batch) -> i32,
    get_logits_ith: unsafe extern "C" fn(*mut c_void, i32) -> *mut f32,
    vocab_n_tokens: unsafe extern "C" fn(*const c_void) -> i32,
    vocab_is_eog: unsafe extern "C" fn(*const c_void, i32) -> bool,
    vocab_eos: unsafe extern "C" fn(*const c_void) -> i32,
    vocab_eot: unsafe extern "C" fn(*const c_void) -> i32,
    vocab_get_attr: unsafe extern "C" fn(*const c_void, i32) -> i32,
}

unsafe impl Send for Api {}
unsafe impl Sync for Api {}

unsafe extern "C" fn noop_log(_level: i32, _text: *const c_char, _data: *mut c_void) {}

#[cfg(windows)]
const LIB_PREFIX: &str = "";
#[cfg(windows)]
const LIB_EXT: &str = ".dll";
#[cfg(not(windows))]
const LIB_PREFIX: &str = "lib";
#[cfg(not(windows))]
const LIB_EXT: &str = ".so";

/// node-llama-cpp's prebuilt package folders for this platform, GPU first.
fn prebuilt_variants() -> &'static [(&'static str, &'static str)] {
    if cfg!(all(windows, target_arch = "x86_64")) {
        &[("win-x64-vulkan", "vulkan."), ("win-x64", "")]
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        &[("win-arm64", "")]
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        &[("linux-x64-vulkan", "vulkan."), ("linux-x64", "")]
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        &[("linux-arm64", "")]
    } else {
        &[]
    }
}

/// `ggml` / `llama` library paths in `dir` for a variant tag: node-llama-cpp
/// names them `<lib>.<tag><release>` (`addVariantSuffix`), where the release is
/// a llama.cpp build (`b10068`) or a version (`v0.9.0`).
fn library_pair(dir: &Path, tag: &str) -> Option<(PathBuf, PathBuf)> {
    let head = format!("{LIB_PREFIX}ggml.{tag}");
    let mut releases: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|name| Some(name.strip_prefix(&head)?.strip_suffix(LIB_EXT)?.to_string()))
        .filter(|release| {
            let mut c = release.chars();
            matches!(c.next(), Some('b' | 'v')) && c.next().is_some_and(|d| d.is_ascii_digit())
        })
        .collect();
    releases.sort();
    releases.into_iter().rev().find_map(|release| {
        let ggml = dir.join(format!("{head}{release}{LIB_EXT}"));
        let llama = dir.join(format!("{LIB_PREFIX}llama.{tag}{release}{LIB_EXT}"));
        llama.exists().then_some((ggml, llama))
    })
}

/// Candidate library folders: `MC_LLAMA_DIR`, then node-llama-cpp's Vulkan and
/// CPU prebuilt binaries under the project's `node_modules`.
fn candidate_dirs() -> Vec<(PathBuf, &'static str)> {
    let mut out = Vec::new();
    if let Ok(dir) = std::env::var("MC_LLAMA_DIR") {
        if !dir.is_empty() {
            let p = PathBuf::from(dir);
            out.push((p.clone(), "vulkan."));
            out.push((p, ""));
        }
    }
    if let Some(root) = crate::services::chip_recipe_catalog::project_root() {
        let nm = root.join("node_modules").join("@node-llama-cpp");
        for (variant, tag) in prebuilt_variants() {
            out.push((nm.join(variant).join("bins").join(variant), tag));
        }
    }
    out
}

fn load_api() -> Result<Api, String> {
    let mut last_err = "llama.cpp binaries were not found".to_string();
    for (dir, tag) in candidate_dirs() {
        let Some((ggml_path, llama_path)) = library_pair(&dir, tag) else {
            continue;
        };
        match unsafe { load_api_from(&dir, &ggml_path, &llama_path) } {
            Ok(api) => return Ok(api),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

/// Windows: resolve the library's own dependencies (`ggml-base.dll`, ...) next to it.
#[cfg(windows)]
unsafe fn open_library(path: &Path) -> Result<Library, String> {
    use libloading::os::windows::{Library as WinLibrary, LOAD_WITH_ALTERED_SEARCH_PATH};
    WinLibrary::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH).map(Library::from).map_err(|e| e.to_string())
}

/// Unix: node-llama-cpp's shared objects carry an `$ORIGIN` rpath for their siblings.
#[cfg(not(windows))]
unsafe fn open_library(path: &Path) -> Result<Library, String> {
    Library::new(path).map_err(|e| e.to_string())
}

unsafe fn load_api_from(dir: &Path, ggml_path: &Path, llama_path: &Path) -> Result<Api, String> {
    let ggml = open_library(ggml_path)?;
    let llama = open_library(llama_path)?;
    macro_rules! sym {
        ($lib:expr, $name:literal) => {
            *$lib.get(concat!($name, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $name))?
        };
    }
    let load_all: unsafe extern "C" fn(*const c_char) = sym!(ggml, "ggml_backend_load_all_from_path");
    let log_set: unsafe extern "C" fn(Option<LogCb>, *mut c_void) = sym!(llama, "llama_log_set");
    let backend_init: unsafe extern "C" fn() = sym!(llama, "llama_backend_init");
    log_set(Some(noop_log), std::ptr::null_mut());
    let dir_c = CString::new(dir.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    load_all(dir_c.as_ptr());
    backend_init();
    Ok(Api {
        model_default_params: sym!(llama, "llama_model_default_params"),
        context_default_params: sym!(llama, "llama_context_default_params"),
        model_load_from_file: sym!(llama, "llama_model_load_from_file"),
        model_free: sym!(llama, "llama_model_free"),
        model_get_vocab: sym!(llama, "llama_model_get_vocab"),
        init_from_model: sym!(llama, "llama_init_from_model"),
        free: sym!(llama, "llama_free"),
        tokenize: sym!(llama, "llama_tokenize"),
        detokenize: sym!(llama, "llama_detokenize"),
        batch_init: sym!(llama, "llama_batch_init"),
        batch_free: sym!(llama, "llama_batch_free"),
        decode: sym!(llama, "llama_decode"),
        get_logits_ith: sym!(llama, "llama_get_logits_ith"),
        vocab_n_tokens: sym!(llama, "llama_vocab_n_tokens"),
        vocab_is_eog: sym!(llama, "llama_vocab_is_eog"),
        vocab_eos: sym!(llama, "llama_vocab_eos"),
        vocab_eot: sym!(llama, "llama_vocab_eot"),
        vocab_get_attr: sym!(llama, "llama_vocab_get_attr"),
        _ggml: ggml,
        _llama: llama,
    })
}

fn api() -> Result<&'static Api, String> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(load_api).as_ref().map_err(|e| e.clone())
}

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

pub struct Model {
    api: &'static Api,
    ptr: *mut c_void,
    vocab: *const c_void,
    n_vocab: usize,
    eos: Option<Tok>,
    eot: Option<Tok>,
    special_cache: Mutex<HashMap<Tok, bool>>,
}

unsafe impl Send for Model {}
unsafe impl Sync for Model {}

impl Drop for Model {
    fn drop(&mut self) {
        unsafe { (self.api.model_free)(self.ptr) }
    }
}

fn opt_tok(t: i32) -> Option<Tok> {
    (t >= 0).then_some(t)
}

/// `llama.loadModel({modelPath})` (gpuLayers auto → full offload of Qwen2.5-1.5B).
pub fn load_model(path: &Path) -> Result<Arc<Model>, String> {
    let api = api()?;
    let c_path = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    unsafe {
        let mut params = (api.model_default_params)();
        params.n_gpu_layers = 29;
        let ptr = (api.model_load_from_file)(c_path.as_ptr(), params);
        if ptr.is_null() {
            return Err("Failed to load model".into());
        }
        let vocab = (api.model_get_vocab)(ptr);
        Ok(Arc::new(Model {
            api,
            ptr,
            vocab,
            n_vocab: (api.vocab_n_tokens)(vocab).max(0) as usize,
            eos: opt_tok((api.vocab_eos)(vocab)),
            eot: opt_tok((api.vocab_eot)(vocab)),
            special_cache: Mutex::new(HashMap::new()),
        }))
    }
}

impl Model {
    /// `AddonModel.tokenize(text, specialTokens)` = `common_tokenize(vocab, text, false, special)`.
    pub fn tokenize_raw(&self, text: &str, special: bool) -> Vec<Tok> {
        let bytes = text.as_bytes();
        let mut buf = vec![0i32; bytes.len() + 2];
        unsafe {
            let mut n = (self.api.tokenize)(self.vocab, bytes.as_ptr() as *const c_char, bytes.len() as i32, buf.as_mut_ptr(), buf.len() as i32, false, special);
            if n < 0 {
                buf.resize((-n) as usize, 0);
                n = (self.api.tokenize)(self.vocab, bytes.as_ptr() as *const c_char, bytes.len() as i32, buf.as_mut_ptr(), buf.len() as i32, false, special);
            }
            buf.truncate(n.max(0) as usize);
        }
        buf
    }

    /// `AddonModel.detokenize(tokens, specialTokens)` decoded like V8 (lossy UTF-8) into UTF-16.
    fn detok_raw(&self, tokens: &[Tok], special: bool) -> Vec<u16> {
        if tokens.is_empty() {
            return Vec::new();
        }
        let mut buf = vec![0u8; tokens.len() * 8 + 16];
        unsafe {
            let mut n = (self.api.detokenize)(self.vocab, tokens.as_ptr(), tokens.len() as i32, buf.as_mut_ptr() as *mut c_char, buf.len() as i32, false, special);
            if n < 0 {
                buf.resize((-n) as usize, 0);
                n = (self.api.detokenize)(self.vocab, tokens.as_ptr(), tokens.len() as i32, buf.as_mut_ptr() as *mut c_char, buf.len() as i32, false, special);
            }
            buf.truncate(n.max(0) as usize);
        }
        String::from_utf8_lossy(&buf).encode_utf16().collect()
    }

    /// `LlamaModel.detokenize(tokens, specialTokens, lastTokens)`.
    fn detok(&self, tokens: &[Tok], special: bool, last_tokens: &[Tok]) -> Vec<u16> {
        if tokens.is_empty() {
            return Vec::new();
        }
        if last_tokens.is_empty() {
            return self.detok_raw(tokens, special);
        }
        let added = &last_tokens[last_tokens.len().saturating_sub(MAX_RECENT)..];
        let added_text = self.detok_raw(added, special);
        if added_text.is_empty() {
            return self.detok_raw(tokens, special);
        }
        let mut all = added.to_vec();
        all.extend_from_slice(tokens);
        let text = self.detok_raw(&all, special);
        if text.len() >= added_text.len() && text[..added_text.len()] == added_text[..] {
            return text[added_text.len()..].to_vec();
        }
        self.detok_raw(tokens, special)
    }

    /// `LlamaModel.tokenize(text, false, "trimLeadingSpace")`.
    fn tokenize_trim_leading_space(&self, text: &[u16]) -> Vec<Tok> {
        if text.is_empty() {
            return Vec::new();
        }
        let s = String::from_utf16_lossy(text);
        let workaround = self.tokenize_raw("\n", false);
        if s.starts_with('\n') {
            let tokens = self.tokenize_raw(&s, false);
            if self.detok(&tokens, false, &[]).first() == Some(&(b'\n' as u16)) {
                return tokens;
            }
        }
        let mut tokens = self.tokenize_raw(&format!("\n{s}"), false);
        if !workaround.is_empty() && workaround.iter().enumerate().all(|(i, t)| tokens.get(i) == Some(t)) {
            tokens.drain(..workaround.len());
            return tokens;
        }
        self.tokenize_raw(&s, false)
    }

    pub fn is_eog(&self, t: Tok) -> bool {
        Some(t) == self.eos || Some(t) == self.eot || unsafe { (self.api.vocab_is_eog)(self.vocab, t) }
    }

    /// `LlamaModel.isSpecialToken(token)`.
    fn is_special(&self, t: Tok) -> bool {
        if let Some(v) = self.special_cache.lock().unwrap_or_else(|e| e.into_inner()).get(&t) {
            return *v;
        }
        let control = unsafe { (self.api.vocab_get_attr)(self.vocab, t) } & 8 != 0;
        let v = control || self.is_eog(t) || (self.detok_raw(&[t], false).is_empty() && !self.detok_raw(&[t], true).is_empty());
        self.special_cache.lock().unwrap_or_else(|e| e.into_inner()).insert(t, v);
        v
    }
}

// ---------------------------------------------------------------------------
// Context (one per chat)
// ---------------------------------------------------------------------------

struct Context<'a> {
    model: &'a Model,
    ctx: *mut c_void,
    batch: Batch,
    n_past: i32,
    n_ctx: i32,
}

const N_BATCH: usize = 512;
const N_CTX: u32 = 4096;

impl<'a> Context<'a> {
    fn new(model: &'a Model) -> Result<Self, String> {
        let api = model.api;
        unsafe {
            let mut p = (api.context_default_params)();
            p.n_ctx = N_CTX;
            p.n_batch = N_BATCH as u32;
            p.n_ubatch = N_BATCH as u32;
            p.n_seq_max = 1;
            p.flash_attn_type = -1;
            p.n_threads = 8;
            p.n_threads_batch = 8;
            p.no_perf = true;
            p.swa_full = false;
            let ctx = (api.init_from_model)(model.ptr, p);
            if ctx.is_null() {
                return Err("Failed to create context".into());
            }
            let batch = (api.batch_init)(N_BATCH as i32, 0, 1);
            Ok(Self { model, ctx, batch, n_past: 0, n_ctx: N_CTX as i32 })
        }
    }

    /// Evaluates `tokens` in batches of 512 and returns the logits of the last one.
    fn eval(&mut self, tokens: &[Tok]) -> Result<Vec<f32>, String> {
        if self.n_past as usize + tokens.len() > self.n_ctx as usize {
            return Err("The context size is too small to generate a response".into());
        }
        let api = self.model.api;
        let mut logits = Vec::new();
        for (ci, chunk) in tokens.chunks(N_BATCH).enumerate() {
            let last_chunk = (ci + 1) * N_BATCH >= tokens.len();
            unsafe {
                let b = &mut self.batch;
                for (i, t) in chunk.iter().enumerate() {
                    *b.token.add(i) = *t;
                    *b.pos.add(i) = self.n_past + i as i32;
                    *b.n_seq_id.add(i) = 1;
                    **b.seq_id.add(i) = 0;
                    *b.logits.add(i) = (last_chunk && i + 1 == chunk.len()) as i8;
                }
                b.n_tokens = chunk.len() as i32;
                let rc = (api.decode)(self.ctx, *b);
                if rc != 0 {
                    return Err(format!("Failed to decode tokens ({rc})"));
                }
                self.n_past += chunk.len() as i32;
                if last_chunk {
                    let ptr = (api.get_logits_ith)(self.ctx, chunk.len() as i32 - 1);
                    if ptr.is_null() {
                        return Err("Failed to read logits".into());
                    }
                    logits = std::slice::from_raw_parts(ptr, self.model.n_vocab).to_vec();
                }
            }
        }
        Ok(logits)
    }
}

impl Drop for Context<'_> {
    fn drop(&mut self) {
        unsafe {
            (self.model.api.batch_free)(self.batch);
            (self.model.api.free)(self.ctx);
        }
    }
}

/// Greedy sampler: first index of the maximum logit.
fn argmax(logits: &[f32]) -> Tok {
    let mut best = 0usize;
    for i in 1..logits.len() {
        if logits[i] > logits[best] {
            best = i;
        }
    }
    best as Tok
}

// ---------------------------------------------------------------------------
// TokenStreamRegulator / QueuedTokenRelease / QueuedTokenReleaseLock
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Lock {
    chunk: usize,
    text: bool,
    id: u64,
    index: usize,
}

struct Chunk {
    tokens: Vec<Tok>,
    text: Vec<u16>,
    text_locks: Vec<(u64, usize)>,
    token_locks: Vec<(u64, usize)>,
}

impl Chunk {
    fn is_free(&self) -> bool {
        self.text_locks.is_empty() && self.token_locks.is_empty()
    }
    fn free_text_index(&self) -> usize {
        self.text_locks.iter().fold(self.text.len(), |r, (_, i)| r.min(*i))
    }
    fn free_token_index(&self) -> usize {
        self.token_locks.iter().fold(self.tokens.len(), |r, (_, i)| r.min(*i))
    }
    fn is_partially_free(&self) -> bool {
        self.is_free() || (self.free_text_index() > 0 && self.free_token_index() > 0)
    }
}

#[derive(Default)]
struct Regulator {
    chunks: Vec<Chunk>,
    queue: VecDeque<usize>,
    last_tokens: Vec<Tok>,
    next_lock: u64,
}

impl Regulator {
    fn add_chunk(&mut self, tokens: Vec<Tok>, text: Vec<u16>) -> usize {
        self.chunks.push(Chunk { tokens, text, text_locks: Vec::new(), token_locks: Vec::new() });
        let id = self.chunks.len() - 1;
        self.queue.push_back(id);
        id
    }

    fn create_lock(&mut self, chunk: usize, text: bool, index: usize) -> Lock {
        self.next_lock += 1;
        let lock = Lock { chunk, text, id: self.next_lock, index };
        let c = &mut self.chunks[chunk];
        let (len, set) = if text { (c.text.len(), &mut c.text_locks) } else { (c.tokens.len(), &mut c.token_locks) };
        if index < len {
            set.push((lock.id, index));
        }
        lock
    }

    fn lock_set(&mut self, lock: &Lock) -> &mut Vec<(u64, usize)> {
        let c = &mut self.chunks[lock.chunk];
        if lock.text {
            &mut c.text_locks
        } else {
            &mut c.token_locks
        }
    }

    /// `lock.duplicate()` (a disposed lock would throw `DisposedError` in Node;
    /// here it yields an unregistered lock).
    fn duplicate(&mut self, lock: &Lock) -> Lock {
        self.next_lock += 1;
        let new = Lock { id: self.next_lock, ..*lock };
        let set = self.lock_set(lock);
        if set.iter().any(|(id, _)| *id == lock.id) {
            set.push((new.id, new.index));
        }
        new
    }

    fn dispose(&mut self, lock: &Lock) {
        self.lock_set(lock).retain(|(id, _)| *id != lock.id);
    }

    fn pop_free_chunk_tokens(&mut self) -> Vec<Tok> {
        let mut res = Vec::new();
        while let Some(&front) = self.queue.front() {
            if !self.chunks[front].is_free() {
                break;
            }
            self.queue.pop_front();
            let tokens = self.chunks[front].tokens.clone();
            res.extend_from_slice(&tokens);
            self.last_tokens.extend_from_slice(&tokens);
        }
        if self.last_tokens.len() > MAX_RECENT {
            let cut = self.last_tokens.len() - MAX_RECENT;
            self.last_tokens.drain(..cut);
        }
        res
    }

    fn get_partially_free_chunk(&self, model: &Model) -> (Vec<Tok>, Vec<u16>) {
        let Some(&front) = self.queue.front() else { return (Vec::new(), Vec::new()) };
        let q = &self.chunks[front];
        if !q.is_partially_free() {
            return (Vec::new(), Vec::new());
        }
        let has_text = !q.text_locks.is_empty();
        let has_tok = !q.token_locks.is_empty();
        if has_text && !has_tok {
            return (Vec::new(), q.text[..q.free_text_index()].to_vec());
        } else if has_tok && !has_text {
            let tokens = q.tokens[..q.free_token_index()].to_vec();
            let text = model.detok(&tokens, false, &self.last_tokens);
            return (tokens, text);
        }
        let free_tok = q.free_token_index();
        let tokens = q.tokens[..free_tok].to_vec();
        let tokens_text = model.detok(&tokens, false, &self.last_tokens);
        let text = q.text[..q.free_text_index()].to_vec();
        if text.len() > tokens_text.len() {
            return (tokens, tokens_text);
        } else if text.len() < tokens_text.len() {
            let mut res_tokens: Vec<Tok> = Vec::new();
            let mut res_text_len = 0usize;
            let mut last = self.last_tokens.clone();
            for &token in &tokens {
                let token_text = model.detok(&[token], false, &last);
                last.push(token);
                if res_text_len + token_text.len() > text.len() {
                    res_text_len = model.detok(&res_tokens, false, &self.last_tokens).len();
                }
                if res_text_len + token_text.len() > text.len() {
                    let remaining = &text[res_text_len.min(text.len())..];
                    res_tokens.extend(model.tokenize_trim_leading_space(remaining));
                    break;
                }
                res_tokens.push(token);
                res_text_len += token_text.len();
            }
            return (res_tokens, text);
        }
        (tokens, text)
    }

    /// `getLastQueuedChunkTokens()` — returns ALL queued tokens (upstream bug, kept).
    fn all_queued_tokens(&self) -> Vec<Tok> {
        self.queue.iter().flat_map(|c| self.chunks[*c].tokens.iter().copied()).collect()
    }

    fn remove_chunk_if_last(&mut self, chunk: usize) {
        if self.queue.back() == Some(&chunk) {
            self.queue.pop_back();
        }
    }

    fn reset(&mut self) {
        self.queue.clear();
        self.last_tokens.clear();
    }
}

// ---------------------------------------------------------------------------
// StopGenerationDetector
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Ch(u16),
    Tok(Tok),
}

#[derive(Clone, Copy)]
enum TriggerItem<'a> {
    Text(&'a str),
    Tokens(&'a [Tok]),
}

struct Node {
    next: Option<HashMap<Key, usize>>,
    /// Whether the completed trigger starts with a string (`typeof stopTrigger[0] === "string"`).
    trigger_starts_with_string: bool,
}

#[derive(Clone)]
enum Remaining {
    Text(Vec<u16>),
    Tokens(Vec<Tok>),
}

impl Remaining {
    fn is_empty(&self) -> bool {
        match self {
            Remaining::Text(t) => t.is_empty(),
            Remaining::Tokens(t) => t.is_empty(),
        }
    }
}

#[derive(Clone, Copy)]
struct Check {
    part: usize,
    lock: Lock,
}

struct Triggered {
    part: usize,
    remaining: Vec<Remaining>,
    locks: Vec<Lock>,
}

#[derive(Default)]
struct Detector {
    nodes: Vec<Node>,
    root: HashMap<Key, usize>,
    active: Vec<Check>,
    triggered: Vec<Triggered>,
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Text(&'a [u16]),
    Tokens(&'a [Tok]),
}

impl Value<'_> {
    fn len(&self) -> usize {
        match self {
            Value::Text(t) => t.len(),
            Value::Tokens(t) => t.len(),
        }
    }
    fn key(&self, i: usize) -> Key {
        match self {
            Value::Text(t) => Key::Ch(t[i]),
            Value::Tokens(t) => Key::Tok(t[i]),
        }
    }
    fn slice_from(&self, i: usize) -> Remaining {
        match self {
            Value::Text(t) => Remaining::Text(t[i..].to_vec()),
            Value::Tokens(t) => Remaining::Tokens(t[i..].to_vec()),
        }
    }
}

impl Detector {
    /// `addStopTrigger(simplifiedTrigger)`.
    fn add_stop_trigger(&mut self, trigger: &[TriggerItem]) -> &mut Self {
        let starts_with_string = matches!(trigger.first(), Some(TriggerItem::Text(_)));
        let mut values: Vec<Key> = Vec::new();
        for item in trigger {
            match item {
                TriggerItem::Text(s) => values.extend(s.encode_utf16().map(Key::Ch)),
                TriggerItem::Tokens(t) => values.extend(t.iter().map(|t| Key::Tok(*t))),
            }
        }
        let mut map_owner: Option<usize> = None; // None = root
        for (i, value) in values.iter().enumerate() {
            let is_last = i + 1 == values.len();
            let existing = match map_owner {
                None => self.root.get(value).copied(),
                Some(n) => self.nodes[n].next.as_ref().and_then(|m| m.get(value).copied()),
            };
            let part = match existing {
                Some(p) => p,
                None => {
                    self.nodes.push(Node { next: Some(HashMap::new()), trigger_starts_with_string: false });
                    let id = self.nodes.len() - 1;
                    match map_owner {
                        None => {
                            self.root.insert(*value, id);
                        }
                        Some(n) => {
                            if let Some(m) = self.nodes[n].next.as_mut() {
                                m.insert(*value, id);
                            }
                        }
                    }
                    id
                }
            };
            if is_last {
                self.nodes[part].next = None;
                self.nodes[part].trigger_starts_with_string = starts_with_string;
            } else if self.nodes[part].next.is_none() {
                break;
            } else {
                map_owner = Some(part);
            }
        }
        self
    }

    fn has_triggered(&self) -> bool {
        !self.triggered.is_empty()
    }

    fn add_found_stop(&mut self, part: usize, remaining: Option<Remaining>, lock: Lock) {
        let idx = match self.triggered.iter().position(|t| t.part == part) {
            Some(i) => i,
            None => {
                self.triggered.push(Triggered { part, remaining: Vec::new(), locks: Vec::new() });
                self.triggered.len() - 1
            }
        };
        let t = &mut self.triggered[idx];
        if let Some(r) = remaining {
            // a Set: equal strings collapse, arrays never do.
            let dup = matches!(&r, Remaining::Text(s) if t.remaining.iter().any(|x| matches!(x, Remaining::Text(y) if y == s)));
            if !dup {
                t.remaining.push(r);
            }
        }
        t.locks.push(lock);
    }

    fn check_trigger_part(&mut self, reg: &mut Regulator, check: Check, value: Value) -> bool {
        let mut part = check.part;
        for i in 0..value.len() {
            let item = value.key(i);
            match &self.nodes[part].next {
                None => {
                    let lock = reg.duplicate(&check.lock);
                    self.add_found_stop(part, Some(value.slice_from(i)), lock);
                    return true;
                }
                Some(m) => match m.get(&item) {
                    Some(&n) => part = n,
                    None => return false,
                },
            }
        }
        let lock = reg.duplicate(&check.lock);
        if self.nodes[part].next.is_none() {
            self.add_found_stop(part, None, lock);
        } else {
            self.active.push(Check { part, lock });
        }
        true
    }

    fn record_generation(&mut self, reg: &mut Regulator, text: &[u16], tokens: &[Tok], chunk: usize) {
        let current = std::mem::take(&mut self.active);
        for check in current {
            let mut kept = false;
            if !text.is_empty() {
                self.check_trigger_part(reg, check, Value::Text(text));
            } else {
                self.active.push(check);
                kept = true;
            }
            if !tokens.is_empty() {
                self.check_trigger_part(reg, check, Value::Tokens(tokens));
            } else if !kept {
                self.active.push(check);
                kept = true;
            }
            if !kept {
                reg.dispose(&check.lock);
            }
        }
        for i in 0..text.len() {
            let Some(&part) = self.root.get(&Key::Ch(text[i])) else { continue };
            let lock = reg.create_lock(chunk, true, i);
            self.check_trigger_part(reg, Check { part, lock }, Value::Text(&text[i + 1..]));
            reg.dispose(&lock);
        }
        for i in 0..tokens.len() {
            let Some(&part) = self.root.get(&Key::Tok(tokens[i])) else { continue };
            let lock = reg.create_lock(chunk, false, i);
            self.check_trigger_part(reg, Check { part, lock }, Value::Tokens(&tokens[i + 1..]));
            reg.dispose(&lock);
        }
    }

    fn clear_triggered(&mut self, reg: &mut Regulator) {
        for t in std::mem::take(&mut self.triggered) {
            for l in &t.locks {
                reg.dispose(l);
            }
        }
    }

    fn clear_in_progress(&mut self, reg: &mut Regulator) {
        for c in std::mem::take(&mut self.active) {
            reg.dispose(&c.lock);
        }
    }

    /// `(triggerStartsWithString, remainingGeneration[])` per triggered stop.
    fn triggered_stops(&self) -> Vec<(bool, Vec<Remaining>)> {
        self.triggered
            .iter()
            .map(|t| (self.nodes[t.part].trigger_starts_with_string, t.remaining.clone()))
            .collect()
    }
}

/// `StopGenerationDetector.getFirstRemainingGenerationAfterStop(...).firstRemainingGenerationAfterStop`.
fn first_remaining_after_stop(stops: &[(bool, Vec<Remaining>)]) -> Option<Remaining> {
    let stop = stops.iter().find(|(_, rem)| rem.iter().any(|r| !r.is_empty()))?;
    stop.1.iter().find(|r| !r.is_empty()).cloned()
}

/// `getQueuedTokensBeforeStopTrigger(triggeredStops, partiallyFreeTokens, tokenizer)`.
fn queued_tokens_before_stop(stops: &[(bool, Vec<Remaining>)], partial: (Vec<Tok>, Vec<u16>), model: &Model) -> Vec<Tok> {
    let (tokens, text) = partial;
    if tokens.is_empty() && text.is_empty() {
        return Vec::new();
    } else if !tokens.is_empty() && text.is_empty() {
        return tokens;
    } else if tokens.is_empty() && !text.is_empty() {
        return model.tokenize_trim_leading_space(&text);
    }
    let string_idx = stops.iter().position(|(s, _)| *s).map(|i| i as i64).unwrap_or(-1);
    let token_idx = stops.iter().position(|(s, _)| !*s).map(|i| i as i64).unwrap_or(-1);
    // upstream compares with `> 0` (not `>= 0`); kept as is.
    if token_idx > 0 && string_idx < 0 {
        return tokens;
    } else if string_idx > 0 && token_idx < 0 {
        return model.tokenize_trim_leading_space(&text);
    }
    let string_tokens = model.tokenize_trim_leading_space(&text);
    if string_tokens == tokens {
        return string_tokens;
    } else if string_idx < token_idx {
        return string_tokens;
    }
    tokens
}

/// `resolveLastTokens(arrays, 3)`.
fn last_tokens_of(arrays: &[&[Tok]]) -> Vec<Tok> {
    let all: Vec<Tok> = arrays.iter().flat_map(|a| a.iter().copied()).collect();
    all[all.len().saturating_sub(MAX_RECENT)..].to_vec()
}

// ---------------------------------------------------------------------------
// SegmentHandler (one segment type: "thought")
// ---------------------------------------------------------------------------

enum Segment {
    Plain(Vec<Tok>),
    Thought(Vec<Tok>),
}

struct SegmentHandler<'a, 'f> {
    model: &'a Model,
    on_text: &'f mut dyn FnMut(&[u16]) -> bool,
    aborted: bool,
    reg: Regulator,
    tokens_trail: Vec<Tok>,
    segments: Vec<Segment>,
    thought_open: bool,
    prefix: Detector,
    suffix: Detector,
}

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Prefix,
    Suffix,
}

impl<'a, 'f> SegmentHandler<'a, 'f> {
    fn new(model: &'a Model, on_text: &'f mut dyn FnMut(&[u16]) -> bool) -> Self {
        let mut prefix = Detector::default();
        prefix.add_stop_trigger(&[TriggerItem::Text("<think>\n")]);
        let mut suffix = Detector::default();
        suffix.add_stop_trigger(&[TriggerItem::Text("\n</think>")]);
        Self {
            model,
            on_text,
            aborted: false,
            reg: Regulator::default(),
            tokens_trail: Vec::new(),
            segments: Vec::new(),
            thought_open: false,
            prefix,
            suffix,
        }
    }

    fn det(&mut self, w: Which) -> (&mut Detector, &mut Regulator) {
        match w {
            Which::Prefix => (&mut self.prefix, &mut self.reg),
            Which::Suffix => (&mut self.suffix, &mut self.reg),
        }
    }

    fn process_tokens(&mut self, tokens: &[Tok]) {
        let mut pending: Vec<Tok> = Vec::new();
        for &t in tokens {
            pending.push(t);
            let text = self.model.detok(&pending, false, &self.tokens_trail);
            if text.last() == Some(&FFFD) {
                continue;
            }
            self.tokens_trail.extend_from_slice(&pending);
            let p = std::mem::take(&mut pending);
            self._process_tokens(p, text);
        }
    }

    fn on_finished_generation(&mut self) {
        self.clear_detectors(None);
        let free = self.reg.pop_free_chunk_tokens();
        self.push_current_tokens(free);
    }

    fn handle_detector(&mut self, w: Which, chunk: usize, text: &[u16], tokens: &[Tok]) -> bool {
        {
            let (d, reg) = self.det(w);
            d.record_generation(reg, text, tokens, chunk);
            if !d.has_triggered() {
                return false;
            }
        }
        let (left_tokens, left_text) = self.handle_triggered(w);
        match w {
            Which::Suffix => {
                if self.thought_open {
                    self.thought_open = false;
                }
            }
            Which::Prefix => {
                self.thought_open = true;
                self.segments.push(Segment::Thought(Vec::new()));
            }
        }
        if !left_tokens.is_empty() {
            self._process_tokens(left_tokens, left_text);
        }
        true
    }

    fn _process_tokens(&mut self, tokens: Vec<Tok>, text: Vec<u16>) {
        let chunk = self.reg.add_chunk(tokens.clone(), text.clone());
        if self.thought_open {
            if self.handle_detector(Which::Suffix, chunk, &text, &tokens) {
                return;
            }
        }
        if !self.thought_open {
            if self.handle_detector(Which::Prefix, chunk, &text, &tokens) {
                return;
            }
        } else {
            let (d, reg) = self.det(Which::Prefix);
            d.clear_in_progress(reg);
        }
        if !self.thought_open {
            let (d, reg) = self.det(Which::Suffix);
            d.clear_in_progress(reg);
        }
        let free = self.reg.pop_free_chunk_tokens();
        self.push_current_tokens(free);
    }

    fn handle_triggered(&mut self, w: Which) -> (Vec<Tok>, Vec<u16>) {
        self.clear_detectors(Some(w));
        let model = self.model;
        let stops;
        let free;
        let queued;
        {
            let (d, reg) = self.det(w);
            d.clear_in_progress(reg);
            stops = d.triggered_stops();
            free = reg.pop_free_chunk_tokens();
            let partial = reg.get_partially_free_chunk(model);
            queued = queued_tokens_before_stop(&stops, partial, model);
        }
        let first = first_remaining_after_stop(&stops);
        let (remaining_tokens, remaining_text) = match first {
            Some(Remaining::Text(s)) => {
                let toks = if s.is_empty() { Vec::new() } else { model.tokenize_raw(&String::from_utf16_lossy(&s), false) };
                (toks, s)
            }
            Some(Remaining::Tokens(t)) => {
                let trail = if queued.is_empty() { self.token_trail_from_result() } else { queued.clone() };
                let text = model.detok(&t, false, &trail);
                (t, text)
            }
            None => (Vec::new(), Vec::new()),
        };
        let mut push = free;
        push.extend_from_slice(&queued);
        self.push_current_tokens(push);
        let (d, reg) = self.det(w);
        d.clear_triggered(reg);
        self.reg.reset();
        (remaining_tokens, remaining_text)
    }

    fn clear_detectors(&mut self, skip: Option<Which>) {
        for w in [Which::Prefix, Which::Suffix] {
            if Some(w) != skip {
                let (d, reg) = self.det(w);
                d.clear_in_progress(reg);
                d.clear_triggered(reg);
            }
        }
    }

    fn push_current_tokens(&mut self, tokens: Vec<Tok>) {
        if self.thought_open {
            match self.segments.last_mut() {
                Some(Segment::Thought(t)) => t.extend_from_slice(&tokens),
                _ => self.segments.push(Segment::Thought(tokens)),
            }
            return;
        }
        let text = self.model.detok(&tokens, false, &self.token_trail_from_result());
        match self.segments.last_mut() {
            Some(Segment::Plain(t)) => t.extend_from_slice(&tokens),
            _ => self.segments.push(Segment::Plain(tokens)),
        }
        if !self.aborted && !(self.on_text)(&text) {
            self.aborted = true;
        }
    }

    fn token_trail_from_result(&self) -> Vec<Tok> {
        let mut res: Vec<Tok> = Vec::new();
        for seg in self.segments.iter().rev() {
            let toks = match seg {
                Segment::Plain(t) | Segment::Thought(t) => t,
            };
            for &t in toks.iter().rev() {
                res.insert(0, t);
                if res.len() >= MAX_RECENT {
                    return res;
                }
            }
        }
        res
    }
}

// ---------------------------------------------------------------------------
// LlamaChatSession.prompt (QwenChatWrapper, greedy)
// ---------------------------------------------------------------------------

/// `QwenChatWrapper` context for `{systemPrompt}` + one user prompt (no BOS).
fn build_prompt_tokens(model: &Model, system: &str, prompt: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let s = |out: &mut Vec<Tok>, t: &str| out.extend(model.tokenize_raw(t, true));
    let t = |out: &mut Vec<Tok>, t: &str| out.extend(model.tokenize_raw(t, false));
    s(&mut out, "<|im_start|>");
    t(&mut out, &format!("system\n{system}"));
    s(&mut out, "<|im_end|>");
    t(&mut out, "\n");
    s(&mut out, "<|im_start|>");
    t(&mut out, &format!("user\n{prompt}"));
    s(&mut out, "<|im_end|>");
    t(&mut out, "\n");
    s(&mut out, "<|im_start|>");
    t(&mut out, "assistant\n");
    out
}

/// Runs one chat turn, calling `on_text` with every `onTextChunk` (UTF-16 text,
/// possibly empty) exactly as node-llama-cpp would. `on_text` returning `false`
/// aborts the generation (`Ok(false)`).
pub fn generate_chat(model: &Model, system: &str, prompt: &str, max_tokens: usize, on_text: &mut dyn FnMut(&[u16]) -> bool) -> Result<bool, String> {
    let prompt_tokens = build_prompt_tokens(model, system, prompt);
    let mut ctx = Context::new(model)?;
    let mut logits = ctx.eval(&prompt_tokens)?;

    let im_end = model.tokenize_raw("<|im_end|>", true);
    let mut stop = Detector::default();
    if let Some(eos) = model.eos {
        stop.add_stop_trigger(&[TriggerItem::Tokens(&[eos])]);
    }
    if !im_end.is_empty() {
        stop.add_stop_trigger(&[TriggerItem::Tokens(&im_end)]);
    }
    stop.add_stop_trigger(&[TriggerItem::Text("<|im_end|>")]);

    let mut reg = Regulator::default();
    let mut seg = SegmentHandler::new(model, on_text);
    let mut generated = 0usize;
    let mut pending_partial: Vec<Tok> = Vec::new();
    let mut pending: Vec<Tok> = Vec::new();
    let mut locks_to_release: Vec<Lock> = Vec::new();

    loop {
        let tok = argmax(&logits);
        generated += 1;
        let mut current_tokens = std::mem::take(&mut pending_partial);
        current_tokens.push(tok);
        let queued = reg.all_queued_tokens();
        let last = last_tokens_of(&[&prompt_tokens, &pending, &queued]);
        let current_text = model.detok(&current_tokens, false, &last);
        let chunk = reg.add_chunk(current_tokens.clone(), current_text.clone());

        let ends_fffd = current_text.last() == Some(&FFFD);
        if ends_fffd && !model.is_special(tok) && !model.is_eog(tok) {
            pending_partial = current_tokens;
            reg.remove_chunk_if_last(chunk);
        } else {
            if ends_fffd || (current_text.is_empty() && !locks_to_release.is_empty() && !model.is_special(tok)) {
                let l = reg.create_lock(chunk, true, 0);
                locks_to_release.push(l);
            } else {
                for l in locks_to_release.drain(..) {
                    reg.dispose(&l);
                }
            }
            stop.record_generation(&mut reg, &current_text, &current_tokens, chunk);
            let eog = model.is_eog(tok);
            if eog {
                reg.create_lock(chunk, false, 0);
            }
            pending.extend(reg.pop_free_chunk_tokens());
            if stop.has_triggered() || eog {
                stop.clear_in_progress(&mut reg);
                pending.extend(reg.pop_free_chunk_tokens());
                let stops = stop.triggered_stops();
                let partial = reg.get_partially_free_chunk(model);
                pending.extend(queued_tokens_before_stop(&stops, partial, model));
                if !pending.is_empty() {
                    seg.process_tokens(&pending);
                    pending.clear();
                }
                seg.on_finished_generation();
                return Ok(!seg.aborted);
            }
            if !pending.is_empty() {
                seg.process_tokens(&pending);
                pending.clear();
            }
        }
        if seg.aborted {
            return Ok(false);
        }
        if generated >= max_tokens {
            seg.on_finished_generation();
            return Ok(!seg.aborted);
        }
        logits = ctx.eval(&[tok])?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_pair_matches_node_llama_cpp_names() {
        let dir = std::env::temp_dir().join(format!("mc-llama-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let touch = |name: String| std::fs::write(dir.join(name), b"").unwrap();
        for lib in ["ggml", "llama"] {
            touch(format!("{LIB_PREFIX}{lib}.vulkan.v0.9.0{LIB_EXT}"));
            touch(format!("{LIB_PREFIX}{lib}.b10068{LIB_EXT}"));
        }
        touch(format!("{LIB_PREFIX}ggml-base{LIB_EXT}"));
        touch(format!("{LIB_PREFIX}ggml.v0.8.0{LIB_EXT}")); // no llama twin

        let (ggml, llama) = library_pair(&dir, "").unwrap();
        assert_eq!(ggml.file_name().unwrap().to_str().unwrap(), format!("{LIB_PREFIX}ggml.b10068{LIB_EXT}"));
        assert_eq!(llama.file_name().unwrap().to_str().unwrap(), format!("{LIB_PREFIX}llama.b10068{LIB_EXT}"));
        let (ggml, _) = library_pair(&dir, "vulkan.").unwrap();
        assert_eq!(ggml.file_name().unwrap().to_str().unwrap(), format!("{LIB_PREFIX}ggml.vulkan.v0.9.0{LIB_EXT}"));
        assert!(library_pair(&dir, "cuda.").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Needs node-llama-cpp's prebuilt binaries installed for this platform.
    #[test]
    #[ignore]
    fn loads_prebuilt_runtime() {
        api().unwrap();
    }
}
