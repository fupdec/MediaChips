//! CLIP vision runtime: the Rust side of `clipEmbeddingModel.ts`'s
//! `loadClipEmbeddingRuntime` / `getClipEmbeddingStatus` / `embedClipRawImage`.
//!
//! Node runs `Xenova/clip-vit-base-patch32` (`onnx/vision_model_quantized.onnx`)
//! through `@xenova/transformers` on `onnxruntime-node` 1.14. Here the very same
//! onnxruntime 1.14 shared library is loaded at runtime (`libloading`) and driven
//! through the raw C API function table (`OrtGetApiBase()->GetApi(14)`), with
//! default session options like onnxruntime-node, so the `image_embeds` output
//! matches Node's for the same `pixel_values`.
//!
//! Model files are resolved like transformers.js with
//! `env.localModelPath = bundledDir || cacheDir` and `env.cacheDir = cacheDir`:
//! `<bundled>/Xenova/clip-vit-base-patch32/<file>`, else
//! `<cacheDir>/Xenova/clip-vit-base-patch32/<file>`, else downloaded from the
//! Hugging Face hub into the cache. Like Node's `Promise.all([tokenizer,
//! textModel, processor, visionModel])`, the runtime is only "loaded" once the
//! tokenizer, the quantized text model and the vision half are all ready.
//!
//! onnxruntime library lookup: `MC_ORT_DYLIB`, then next to the executable, then
//! the project's `node_modules/onnxruntime-node/bin/napi-v3/<platform>/<arch>/`.

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use serde_json::{json, Value};

use crate::services::chip_recipe_catalog::project_root;
use crate::services::clip_preprocess::{self, ClipPreprocessConfig};
use crate::services::clip_tokenizer::ClipTokenizer;
use crate::services::visual_hash_compute::RgbImage;

/// `CLIP_EMBEDDING_MODEL`.
pub const CLIP_EMBEDDING_MODEL: &str = "Xenova/clip-vit-base-patch32";
/// `CLIP_EMBEDDING_INDEX_KEY` (bump the suffix when packing changes).
pub const CLIP_EMBEDDING_INDEX_KEY: &str = "Xenova/clip-vit-base-patch32#tiles-v1";

const MODEL_FILES: [&str; 6] = [
    "tokenizer.json",
    "tokenizer_config.json",
    "config.json",
    "preprocessor_config.json",
    "onnx/text_model_quantized.onnx",
    "onnx/vision_model_quantized.onnx",
];

// ---------------------------------------------------------------------------
// onnxruntime C API (version 14) — function-table indices used here.
// ---------------------------------------------------------------------------

const ORT_API_VERSION: u32 = 14;
const IDX_GET_ERROR_MESSAGE: usize = 2;
const IDX_CREATE_ENV: usize = 3;
const IDX_CREATE_SESSION: usize = 7;
const IDX_RUN: usize = 9;
const IDX_SESSION_GET_INPUT_COUNT: usize = 30;
const IDX_SESSION_GET_OUTPUT_COUNT: usize = 31;
const IDX_SESSION_GET_INPUT_NAME: usize = 36;
const IDX_SESSION_GET_OUTPUT_NAME: usize = 37;
const IDX_ALLOCATOR_FREE: usize = 76;
const IDX_GET_ALLOCATOR_WITH_DEFAULT_OPTIONS: usize = 78;
const IDX_CREATE_SESSION_OPTIONS: usize = 10;
const IDX_CREATE_TENSOR_WITH_DATA: usize = 49;
const IDX_GET_TENSOR_MUTABLE_DATA: usize = 51;
const IDX_GET_DIMENSIONS_COUNT: usize = 61;
const IDX_GET_DIMENSIONS: usize = 62;
const IDX_GET_TENSOR_TYPE_AND_SHAPE: usize = 65;
const IDX_CREATE_CPU_MEMORY_INFO: usize = 69;
const IDX_RELEASE_ENV: usize = 92;
const IDX_RELEASE_STATUS: usize = 93;
const IDX_RELEASE_MEMORY_INFO: usize = 94;
const IDX_RELEASE_SESSION: usize = 95;
const IDX_RELEASE_VALUE: usize = 96;
const IDX_RELEASE_TENSOR_TYPE_AND_SHAPE: usize = 99;
const IDX_RELEASE_SESSION_OPTIONS: usize = 100;

const ORT_LOGGING_LEVEL_ERROR: i32 = 3;
const ORT_ARENA_ALLOCATOR: i32 = 1;
const ORT_MEM_TYPE_DEFAULT: i32 = 0;
const ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT: i32 = 1;
const ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64: i32 = 7;
const ONNX_TENSOR_ELEMENT_DATA_TYPE_BOOL: i32 = 9;

type Status = *mut c_void;

#[repr(C)]
struct OrtApiBase {
    get_api: unsafe extern "system" fn(u32) -> *const *const c_void,
    get_version_string: unsafe extern "system" fn() -> *const c_char,
}

struct OrtLib {
    _lib: libloading::Library,
    api: *const *const c_void,
}

// The C API table is immutable and onnxruntime's functions are thread-safe
// for the calls made here (sessions are additionally serialized below).
unsafe impl Send for OrtLib {}
unsafe impl Sync for OrtLib {}

macro_rules! ort_fn {
    ($lib:expr, $idx:expr, fn($($arg:ty),*) -> $ret:ty) => {{
        let p = *$lib.api.add($idx);
        std::mem::transmute::<*const c_void, unsafe extern "system" fn($($arg),*) -> $ret>(p)
    }};
}

impl OrtLib {
    fn load(path: &Path) -> Result<Self, String> {
        unsafe {
            let lib = libloading::Library::new(path)
                .map_err(|e| format!("Failed to load onnxruntime ({}): {e}", path.display()))?;
            let base_fn: libloading::Symbol<unsafe extern "system" fn() -> *const OrtApiBase> = lib
                .get(b"OrtGetApiBase\0")
                .map_err(|e| format!("onnxruntime: OrtGetApiBase missing: {e}"))?;
            let base = base_fn();
            if base.is_null() {
                return Err("onnxruntime: OrtGetApiBase returned null".into());
            }
            let api = ((*base).get_api)(ORT_API_VERSION);
            if api.is_null() {
                let ver = CStr::from_ptr(((*base).get_version_string)()).to_string_lossy().into_owned();
                return Err(format!("onnxruntime {ver} does not provide C API version {ORT_API_VERSION}"));
            }
            Ok(Self { _lib: lib, api })
        }
    }

    /// Turn an `OrtStatus*` into `Err(message)` (releasing it).
    fn check(&self, status: Status) -> Result<(), String> {
        if status.is_null() {
            return Ok(());
        }
        unsafe {
            let get_msg = ort_fn!(self, IDX_GET_ERROR_MESSAGE, fn(Status) -> *const c_char);
            let msg = CStr::from_ptr(get_msg(status)).to_string_lossy().into_owned();
            let release = ort_fn!(self, IDX_RELEASE_STATUS, fn(Status) -> ());
            release(status);
            Err(msg)
        }
    }
}

fn ort_dylib_name() -> &'static str {
    if cfg!(windows) {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    }
}

/// Candidate onnxruntime library paths, in lookup order.
fn ort_dylib_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("MC_ORT_DYLIB") {
        if !p.trim().is_empty() {
            out.push(PathBuf::from(p));
        }
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        out.push(dir.join(ort_dylib_name()));
        out.push(dir.join("resources").join(ort_dylib_name()));
    }
    let platform = if cfg!(windows) { "win32" } else if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    if let Some(root) = project_root() {
        let dir = root.join("node_modules/onnxruntime-node/bin/napi-v3").join(platform).join(arch);
        out.push(dir.join(ort_dylib_name()));
        // npm drops symlinks: on Linux the package may ship only the versioned
        // `libonnxruntime.so.1.14.0`.
        out.extend(versioned_dylibs(&dir));
    }
    out
}

/// `<ort_dylib_name()>.<version>` files in `dir`, newest name first.
fn versioned_dylibs(dir: &Path) -> Vec<PathBuf> {
    let head = format!("{}.", ort_dylib_name());
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(&head)))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found.reverse();
    found
}

fn load_ort_lib() -> Result<Arc<OrtLib>, String> {
    static LIB: OnceLock<Result<Arc<OrtLib>, String>> = OnceLock::new();
    LIB.get_or_init(|| {
        let candidates = ort_dylib_candidates();
        let mut last_err = String::from("onnxruntime library not found");
        for c in &candidates {
            if !c.is_file() {
                continue;
            }
            match OrtLib::load(c) {
                Ok(lib) => return Ok(Arc::new(lib)),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    })
    .clone()
}

// ---------------------------------------------------------------------------
// Vision session
// ---------------------------------------------------------------------------

pub struct ClipVision {
    lib: Arc<OrtLib>,
    env: *mut c_void,
    session: *mut c_void,
    text_session: *mut c_void,
    mem_info: *mut c_void,
    pub preprocess: ClipPreprocessConfig,
    pub tokenizer: ClipTokenizer,
    run_lock: Mutex<()>,
}

unsafe impl Send for ClipVision {}
unsafe impl Sync for ClipVision {}

impl Drop for ClipVision {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_info.is_null() {
                ort_fn!(self.lib, IDX_RELEASE_MEMORY_INFO, fn(*mut c_void) -> ())(self.mem_info);
            }
            if !self.session.is_null() {
                ort_fn!(self.lib, IDX_RELEASE_SESSION, fn(*mut c_void) -> ())(self.session);
            }
            if !self.text_session.is_null() {
                ort_fn!(self.lib, IDX_RELEASE_SESSION, fn(*mut c_void) -> ())(self.text_session);
            }
            if !self.env.is_null() {
                ort_fn!(self.lib, IDX_RELEASE_ENV, fn(*mut c_void) -> ())(self.env);
            }
        }
    }
}

#[cfg(windows)]
fn ort_path(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(not(windows))]
fn ort_path(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().iter().copied().chain(std::iter::once(0)).collect()
}

impl ClipVision {
    fn open(
        model_path: &Path,
        text_model_path: &Path,
        preprocess: ClipPreprocessConfig,
        tokenizer: ClipTokenizer,
    ) -> Result<Self, String> {
        let lib = load_ort_lib()?;
        let mut me = ClipVision {
            lib: lib.clone(),
            env: std::ptr::null_mut(),
            session: std::ptr::null_mut(),
            text_session: std::ptr::null_mut(),
            mem_info: std::ptr::null_mut(),
            preprocess,
            tokenizer,
            run_lock: Mutex::new(()),
        };
        unsafe {
            let create_env = ort_fn!(lib, IDX_CREATE_ENV, fn(i32, *const c_char, *mut *mut c_void) -> Status);
            let logid = CString::new("mediachips").unwrap();
            lib.check(create_env(ORT_LOGGING_LEVEL_ERROR, logid.as_ptr(), &mut me.env))?;

            me.session = me.create_session(model_path)?;
            me.text_session = me.create_session(text_model_path)?;

            let create_mem = ort_fn!(lib, IDX_CREATE_CPU_MEMORY_INFO, fn(i32, i32, *mut *mut c_void) -> Status);
            lib.check(create_mem(ORT_ARENA_ALLOCATOR, ORT_MEM_TYPE_DEFAULT, &mut me.mem_info))?;
        }
        Ok(me)
    }

    /// `InferenceSession.create(path)` with default session options.
    fn create_session(&self, model_path: &Path) -> Result<*mut c_void, String> {
        let lib = &self.lib;
        unsafe {
            let create_opts = ort_fn!(lib, IDX_CREATE_SESSION_OPTIONS, fn(*mut *mut c_void) -> Status);
            let mut opts: *mut c_void = std::ptr::null_mut();
            lib.check(create_opts(&mut opts))?;
            let path = ort_path(model_path);
            let create_session = ort_fn!(lib, IDX_CREATE_SESSION,
                fn(*mut c_void, *const c_void, *mut c_void, *mut *mut c_void) -> Status);
            let mut session: *mut c_void = std::ptr::null_mut();
            let res = lib.check(create_session(self.env, path.as_ptr() as *const c_void, opts, &mut session));
            ort_fn!(lib, IDX_RELEASE_SESSION_OPTIONS, fn(*mut c_void) -> ())(opts);
            res?;
            Ok(session)
        }
    }

    /// `visionModel({ pixel_values })` → `image_embeds` `(data, dims)`.
    fn run(&self, pixels: &mut [f32], shape: &[i64]) -> Result<(Vec<f32>, Vec<i64>), String> {
        self.run_session(
            self.session,
            "pixel_values",
            "image_embeds",
            pixels.as_mut_ptr() as *mut c_void,
            std::mem::size_of_val(pixels),
            shape,
            ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT,
        )
    }

    /// `textModel({ input_ids })` → `text_embeds` `(data, dims)`.
    fn run_text(&self, ids: &mut [i64]) -> Result<(Vec<f32>, Vec<i64>), String> {
        let shape = [1i64, ids.len() as i64];
        self.run_session(
            self.text_session,
            "input_ids",
            "text_embeds",
            ids.as_mut_ptr() as *mut c_void,
            std::mem::size_of_val(ids),
            &shape,
            ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64,
        )
    }

    /// One input tensor in, one f32 output tensor out.
    #[allow(clippy::too_many_arguments)]
    fn run_session(
        &self,
        session: *mut c_void,
        in_name: &str,
        out_name: &str,
        data: *mut c_void,
        bytes: usize,
        shape: &[i64],
        elem_type: i32,
    ) -> Result<(Vec<f32>, Vec<i64>), String> {
        let _guard = self.run_lock.lock().unwrap_or_else(|e| e.into_inner());
        let lib = &self.lib;
        unsafe {
            let create_tensor = ort_fn!(lib, IDX_CREATE_TENSOR_WITH_DATA,
                fn(*const c_void, *mut c_void, usize, *const i64, usize, i32, *mut *mut c_void) -> Status);
            let mut input: *mut c_void = std::ptr::null_mut();
            lib.check(create_tensor(
                self.mem_info,
                data,
                bytes,
                shape.as_ptr(),
                shape.len(),
                elem_type,
                &mut input,
            ))?;
            let release_value = ort_fn!(lib, IDX_RELEASE_VALUE, fn(*mut c_void) -> ());

            let in_name = CString::new(in_name).unwrap();
            let out_name = CString::new(out_name).unwrap();
            let in_names = [in_name.as_ptr()];
            let out_names = [out_name.as_ptr()];
            let inputs = [input as *const c_void];
            let mut outputs: [*mut c_void; 1] = [std::ptr::null_mut()];
            let run = ort_fn!(lib, IDX_RUN, fn(*mut c_void, *const c_void, *const *const c_char,
                *const *const c_void, usize, *const *const c_char, usize, *mut *mut c_void) -> Status);
            let res = lib.check(run(
                session,
                std::ptr::null(),
                in_names.as_ptr(),
                inputs.as_ptr(),
                1,
                out_names.as_ptr(),
                1,
                outputs.as_mut_ptr(),
            ));
            release_value(input);
            res?;
            let output = outputs[0];
            let read = (|| -> Result<(Vec<f32>, Vec<i64>), String> {
                let get_shape = ort_fn!(lib, IDX_GET_TENSOR_TYPE_AND_SHAPE, fn(*const c_void, *mut *mut c_void) -> Status);
                let mut info: *mut c_void = std::ptr::null_mut();
                lib.check(get_shape(output, &mut info))?;
                let dims_res = (|| -> Result<Vec<i64>, String> {
                    let count_fn = ort_fn!(lib, IDX_GET_DIMENSIONS_COUNT, fn(*const c_void, *mut usize) -> Status);
                    let mut n = 0usize;
                    lib.check(count_fn(info, &mut n))?;
                    let mut dims = vec![0i64; n];
                    let dims_fn = ort_fn!(lib, IDX_GET_DIMENSIONS, fn(*const c_void, *mut i64, usize) -> Status);
                    lib.check(dims_fn(info, dims.as_mut_ptr(), n))?;
                    Ok(dims)
                })();
                ort_fn!(lib, IDX_RELEASE_TENSOR_TYPE_AND_SHAPE, fn(*mut c_void) -> ())(info);
                let dims = dims_res?;
                let len: i64 = dims.iter().map(|&d| d.max(0)).product();
                let data_fn = ort_fn!(lib, IDX_GET_TENSOR_MUTABLE_DATA, fn(*mut c_void, *mut *mut c_void) -> Status);
                let mut data: *mut c_void = std::ptr::null_mut();
                lib.check(data_fn(output, &mut data))?;
                let slice = std::slice::from_raw_parts(data as *const f32, len as usize);
                Ok((slice.to_vec(), dims))
            })();
            release_value(output);
            read
        }
    }
}

// ---------------------------------------------------------------------------
// Model files
// ---------------------------------------------------------------------------

/// `getWritableModelCacheDir(db)` = `<path_databases>/models`.
pub fn model_cache_dir(databases_root: &Path) -> PathBuf {
    databases_root.join("models")
}

/// `getBundledModelsDir()`: `<resourcesPath>/models`, else the project `models/`.
fn bundled_models_dir() -> Option<PathBuf> {
    if let Ok(res) = std::env::var("MC_RESOURCES_PATH") {
        let p = Path::new(&res).join("models");
        if p.exists() {
            return Some(p);
        }
    }
    let p = project_root()?.join("models");
    p.exists().then_some(p)
}

fn model_file_path(dir: &Path, file: &str) -> PathBuf {
    let mut p = dir.to_path_buf();
    for part in CLIP_EMBEDDING_MODEL.split('/').chain(file.split('/')) {
        p.push(part);
    }
    p
}

/// Download `https://huggingface.co/<model>/resolve/main/<file>` to `dest`
/// (written to a temp name, then renamed). Runs its own small tokio runtime on a
/// dedicated thread so it works from any (sync or blocking) caller.
fn download_model_file(file: &str, dest: &Path) -> Result<(), String> {
    download_hf_file(CLIP_EMBEDDING_MODEL, file, dest)
}

/// Download `https://huggingface.co/<model>/resolve/main/<file>` to `dest`
/// (transformers.js remote fetch, `allowRemoteModels = true`).
pub(crate) fn download_hf_file(model: &str, file: &str, dest: &Path) -> Result<(), String> {
    let url = format!("https://huggingface.co/{model}/resolve/main/{file}");
    let dest = dest.to_path_buf();
    std::thread::spawn(move || -> Result<(), String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let bytes = rt.block_on(async {
            let resp = reqwest::get(&url).await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Could not locate file: \"{url}\"."));
            }
            resp.bytes().await.map_err(|e| e.to_string())
        })?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = dest.with_extension("part");
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())
    })
    .join()
    .map_err(|_| "model download thread panicked".to_string())?
}

/// Local model path, else cached, else downloaded into the cache.
fn resolve_model_file(local_dir: &Path, cache_dir: &Path, file: &str) -> Result<PathBuf, String> {
    let local = model_file_path(local_dir, file);
    if local.is_file() {
        return Ok(local);
    }
    let cached = model_file_path(cache_dir, file);
    if cached.is_file() {
        return Ok(cached);
    }
    download_model_file(file, &cached)?;
    Ok(cached)
}

fn load_vision(cache_dir: &Path) -> Result<ClipVision, String> {
    std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let local_dir = bundled_models_dir().unwrap_or_else(|| cache_dir.to_path_buf());
    let mut paths = Vec::new();
    for f in MODEL_FILES {
        paths.push(resolve_model_file(&local_dir, cache_dir, f)?);
    }
    let read_json = |p: &Path| -> Result<Value, String> {
        let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    };
    let tokenizer = ClipTokenizer::from_json(&read_json(&paths[0])?, &read_json(&paths[1])?)?;
    let pre_json = read_json(&paths[3])?;
    ClipVision::open(&paths[5], &paths[4], ClipPreprocessConfig::from_json(&pre_json), tokenizer)
}

// ---------------------------------------------------------------------------
// Singleton + status (`runtime` / `loadingPromise` / `lastError`)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct RtState {
    runtime: Option<Arc<ClipVision>>,
    loading: bool,
    last_error: Option<String>,
}

fn state() -> &'static (Mutex<RtState>, Condvar) {
    static S: OnceLock<(Mutex<RtState>, Condvar)> = OnceLock::new();
    S.get_or_init(|| (Mutex::new(RtState::default()), Condvar::new()))
}

/// `loadClipEmbeddingRuntime(db)` (vision half): shared, loaded once; a load
/// in flight is awaited; a failure is remembered as `lastError` and retried on
/// the next call.
pub fn load_runtime(databases_root: &Path) -> Result<Arc<ClipVision>, String> {
    let (lock, cv) = state();
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(rt) = &st.runtime {
            return Ok(rt.clone());
        }
        if !st.loading {
            break;
        }
        st = cv.wait(st).unwrap_or_else(|e| e.into_inner());
    }
    st.loading = true;
    drop(st);
    let result = load_vision(&model_cache_dir(databases_root)).map(Arc::new);
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    st.loading = false;
    let out = match result {
        Ok(rt) => {
            st.runtime = Some(rt.clone());
            st.last_error = None;
            Ok(rt)
        }
        Err(e) => {
            st.last_error = Some(e.clone());
            Err(e)
        }
    };
    cv.notify_all();
    out
}

/// `hasDownloadedClipModel(db)`: any `.onnx` / `.json` / `.txt` file under the
/// cache dir whose full path contains `clip-vit-base-patch32`.
pub fn has_downloaded_clip_model(cache_dir: &Path) -> bool {
    if !cache_dir.exists() {
        return false;
    }
    let mut stack = vec![cache_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(p);
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let ext_ok = name.ends_with(".onnx") || name.ends_with(".json") || name.ends_with(".txt");
            if ext_ok && p.to_string_lossy().contains("clip-vit-base-patch32") {
                return true;
            }
        }
    }
    false
}

/// `getClipEmbeddingStatus(db)` → `{ status, model, path[, message] }`.
pub fn get_status(databases_root: &Path) -> Value {
    let cache = model_cache_dir(databases_root);
    let path = cache.to_string_lossy().into_owned();
    let st = state().0.lock().unwrap_or_else(|e| e.into_inner());
    if st.runtime.is_some() {
        return json!({ "status": "loaded", "model": CLIP_EMBEDDING_MODEL, "path": path });
    }
    if st.loading {
        return json!({ "status": "loading", "model": CLIP_EMBEDDING_MODEL, "path": path });
    }
    if let Some(msg) = &st.last_error {
        return json!({ "status": "error", "model": CLIP_EMBEDDING_MODEL, "path": path, "message": msg });
    }
    drop(st);
    let status = if has_downloaded_clip_model(&cache) { "downloaded" } else { "not_downloaded" };
    json!({ "status": status, "model": CLIP_EMBEDDING_MODEL, "path": path })
}

// ---------------------------------------------------------------------------
// Embedding
// ---------------------------------------------------------------------------

/// `l2Normalize(values)` (double precision; all-zero vector when the norm is 0).
pub fn l2_normalize(values: &[f64]) -> Vec<f64> {
    let mut sum = 0.0f64;
    for v in values {
        sum += v * v;
    }
    let norm = sum.sqrt();
    if norm == 0.0 || norm.is_nan() {
        return values.iter().map(|_| 0.0).collect();
    }
    values.iter().map(|v| v / norm).collect()
}

/// `tensorToVector(data, dims)`.
fn tensor_to_vector(data: &[f32], dims: &[i64]) -> Vec<f64> {
    let flat: Vec<f64> = data.iter().map(|&v| v as f64).collect();
    if dims.len() == 2 && dims[0] == 1 {
        let n = (dims[1].max(0) as usize).min(flat.len());
        return l2_normalize(&flat[..n]);
    }
    l2_normalize(&flat)
}

/// `embedClipRawImage(db, image)`.
pub fn embed_raw_image(rt: &ClipVision, img: &RgbImage) -> Result<Vec<f64>, String> {
    let (mut pixels, shape) = clip_preprocess::preprocess(img, &rt.preprocess);
    let (data, dims) = rt.run(&mut pixels, &shape)?;
    Ok(tensor_to_vector(&data, &dims))
}

/// `embedClipImageFile(db, path)`.
pub fn embed_image_file(databases_root: &Path, path: &str) -> Result<Vec<f64>, String> {
    if path.is_empty() || !Path::new(path).exists() {
        return Err(format!("CLIP image not found: {path}"));
    }
    let rt = load_runtime(databases_root)?;
    let img = clip_preprocess::read_raw_image(Path::new(path))?;
    embed_raw_image(&rt, &img)
}

/// `embedClipImageTiles(db, path, cols, rows)`: one vector per grid tile, with
/// the whole-image fallback when the sheet cannot be split.
pub fn embed_image_tiles(databases_root: &Path, path: &str, cols: u32, rows: u32) -> Result<Vec<Vec<f64>>, String> {
    if path.is_empty() || !Path::new(path).exists() {
        return Err(format!("CLIP image not found: {path}"));
    }
    let rt = load_runtime(databases_root)?;
    let img = clip_preprocess::read_raw_image(Path::new(path))?;
    let whole = |img: &RgbImage| -> Result<Vec<Vec<f64>>, String> {
        let v = embed_raw_image(&rt, img)?;
        Ok(if v.is_empty() { Vec::new() } else { vec![v] })
    };
    let boxes = clip_preprocess::grid_tile_crop_boxes(img.width, img.height, cols, rows);
    if boxes.is_empty() {
        return whole(&img);
    }
    let mut tiles = Vec::new();
    for b in boxes {
        let is_full = b == [0, 0, img.width - 1, img.height - 1];
        let v = if is_full {
            embed_raw_image(&rt, &img)?
        } else {
            embed_raw_image(&rt, &clip_preprocess::crop(&img, b))?
        };
        if !v.is_empty() {
            tiles.push(v);
        }
    }
    if !tiles.is_empty() {
        return Ok(tiles);
    }
    whole(&img)
}

/// `embedClipText(db, text)`: `String(text || '').trim()`, empty → `[]`;
/// otherwise tokenize, run the text model, and l2-normalize the single row.
pub fn embed_clip_text(databases_root: &Path, text: &str) -> Result<Vec<f64>, String> {
    let text = js_trim(text);
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let rt = load_runtime(databases_root)?;
    let mut ids = rt.tokenizer.encode(text);
    let (data, dims) = rt.run_text(&mut ids)?;
    if dims.len() == 2 {
        let width = dims[1].max(0) as usize;
        let row = &data[..width.min(data.len())];
        return Ok(tensor_to_vector(row, &[1, width as i64]));
    }
    Ok(tensor_to_vector(&data, &dims))
}

/// `encode` only (for the harness / debugging): CLIP token ids of `text`.
#[allow(dead_code)]
pub fn tokenize_clip_text(databases_root: &Path, text: &str) -> Result<Vec<i64>, String> {
    let rt = load_runtime(databases_root)?;
    Ok(rt.tokenizer.encode(js_trim(text)))
}

/// JS `String.prototype.trim` (ECMAScript whitespace + line terminators).
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}

/// `packFloat32Embeddings(vectors)`: little-endian f32 of each value, concatenated.
pub fn pack_float32_embeddings(vectors: &[Vec<f64>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vectors.iter().map(|v| v.len() * 4).sum());
    for v in vectors {
        for &x in v {
            out.extend_from_slice(&(x as f32).to_le_bytes());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Generic single-session model (faces: SCRFD / ArcFace / genderage)
// ---------------------------------------------------------------------------

/// A typed input tensor for [`OrtModel::run_typed`].
pub enum OrtInput<'a> {
    F32(&'a [f32]),
    I64(&'a [i64]),
    Bool(&'a [bool]),
}

/// One `InferenceSession` with default options, like onnxruntime-node's
/// `InferenceSession.create(path)`.
pub struct OrtModel {
    lib: Arc<OrtLib>,
    env: *mut c_void,
    session: *mut c_void,
    mem_info: *mut c_void,
    run_lock: Mutex<()>,
    input_names: Vec<String>,
    output_names: Vec<String>,
}

unsafe impl Send for OrtModel {}
unsafe impl Sync for OrtModel {}

impl Drop for OrtModel {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_info.is_null() {
                ort_fn!(self.lib, IDX_RELEASE_MEMORY_INFO, fn(*mut c_void) -> ())(self.mem_info);
            }
            if !self.session.is_null() {
                ort_fn!(self.lib, IDX_RELEASE_SESSION, fn(*mut c_void) -> ())(self.session);
            }
            if !self.env.is_null() {
                ort_fn!(self.lib, IDX_RELEASE_ENV, fn(*mut c_void) -> ())(self.env);
            }
        }
    }
}

impl OrtModel {
    pub fn open(model_path: &Path) -> Result<Self, String> {
        let lib = load_ort_lib()?;
        let mut me = OrtModel {
            lib: lib.clone(),
            env: std::ptr::null_mut(),
            session: std::ptr::null_mut(),
            mem_info: std::ptr::null_mut(),
            run_lock: Mutex::new(()),
            input_names: Vec::new(),
            output_names: Vec::new(),
        };
        unsafe {
            let create_env = ort_fn!(lib, IDX_CREATE_ENV, fn(i32, *const c_char, *mut *mut c_void) -> Status);
            let logid = CString::new("mediachips-faces").unwrap();
            lib.check(create_env(ORT_LOGGING_LEVEL_ERROR, logid.as_ptr(), &mut me.env))?;
            let create_opts = ort_fn!(lib, IDX_CREATE_SESSION_OPTIONS, fn(*mut *mut c_void) -> Status);
            let mut opts: *mut c_void = std::ptr::null_mut();
            lib.check(create_opts(&mut opts))?;
            let path = ort_path(model_path);
            let create_session = ort_fn!(lib, IDX_CREATE_SESSION,
                fn(*mut c_void, *const c_void, *mut c_void, *mut *mut c_void) -> Status);
            let res = lib.check(create_session(me.env, path.as_ptr() as *const c_void, opts, &mut me.session));
            ort_fn!(lib, IDX_RELEASE_SESSION_OPTIONS, fn(*mut c_void) -> ())(opts);
            res?;
            let create_mem = ort_fn!(lib, IDX_CREATE_CPU_MEMORY_INFO, fn(i32, i32, *mut *mut c_void) -> Status);
            lib.check(create_mem(ORT_ARENA_ALLOCATOR, ORT_MEM_TYPE_DEFAULT, &mut me.mem_info))?;
            me.input_names = me.read_names(IDX_SESSION_GET_INPUT_COUNT, IDX_SESSION_GET_INPUT_NAME)?;
            me.output_names = me.read_names(IDX_SESSION_GET_OUTPUT_COUNT, IDX_SESSION_GET_OUTPUT_NAME)?;
        }
        Ok(me)
    }

    /// `session.inputNames` / `session.outputNames` (model order).
    unsafe fn read_names(&self, count_idx: usize, name_idx: usize) -> Result<Vec<String>, String> {
        let lib = &self.lib;
        let count_fn = ort_fn!(lib, count_idx, fn(*const c_void, *mut usize) -> Status);
        let mut n = 0usize;
        lib.check(count_fn(self.session, &mut n))?;
        let get_alloc = ort_fn!(lib, IDX_GET_ALLOCATOR_WITH_DEFAULT_OPTIONS, fn(*mut *mut c_void) -> Status);
        let mut alloc: *mut c_void = std::ptr::null_mut();
        lib.check(get_alloc(&mut alloc))?;
        let name_fn = ort_fn!(lib, name_idx, fn(*const c_void, usize, *mut c_void, *mut *mut c_char) -> Status);
        let free_fn = ort_fn!(lib, IDX_ALLOCATOR_FREE, fn(*mut c_void, *mut c_void) -> Status);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let mut p: *mut c_char = std::ptr::null_mut();
            lib.check(name_fn(self.session, i, alloc, &mut p))?;
            out.push(std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned());
            let _ = lib.check(free_fn(alloc, p as *mut c_void));
        }
        Ok(out)
    }

    pub fn input_names(&self) -> &[String] {
        &self.input_names
    }

    pub fn output_names(&self) -> &[String] {
        &self.output_names
    }

    /// One f32 input tensor in, the named f32 outputs out (`(data, dims)` each).
    pub fn run_f32(
        &self,
        in_name: &str,
        data: &mut [f32],
        shape: &[i64],
        out_names: &[&str],
    ) -> Result<Vec<(Vec<f32>, Vec<i64>)>, String> {
        self.run_typed(&[(in_name, OrtInput::F32(data), shape)], out_names)
    }

    /// Several typed input tensors in (`(name, data, dims)`), the named f32
    /// outputs out (`(data, dims)` each). Zero-sized tensors are allowed (the
    /// empty `past_key_values` of a first decoder step).
    pub fn run_typed(
        &self,
        inputs: &[(&str, OrtInput<'_>, &[i64])],
        out_names: &[&str],
    ) -> Result<Vec<(Vec<f32>, Vec<i64>)>, String> {
        let _guard = self.run_lock.lock().unwrap_or_else(|e| e.into_inner());
        let lib = &self.lib;
        unsafe {
            let create_tensor = ort_fn!(lib, IDX_CREATE_TENSOR_WITH_DATA,
                fn(*const c_void, *mut c_void, usize, *const i64, usize, i32, *mut *mut c_void) -> Status);
            let release_value = ort_fn!(lib, IDX_RELEASE_VALUE, fn(*mut c_void) -> ());
            let mut values: Vec<*mut c_void> = Vec::with_capacity(inputs.len());
            let release_all = |vals: &[*mut c_void]| {
                for &v in vals {
                    if !v.is_null() {
                        release_value(v);
                    }
                }
            };
            for (_, data, shape) in inputs {
                let (ptr, bytes, ty) = match data {
                    OrtInput::F32(d) => (d.as_ptr() as *mut c_void, std::mem::size_of_val(*d), ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT),
                    OrtInput::I64(d) => (d.as_ptr() as *mut c_void, std::mem::size_of_val(*d), ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64),
                    OrtInput::Bool(d) => (d.as_ptr() as *mut c_void, std::mem::size_of_val(*d), ONNX_TENSOR_ELEMENT_DATA_TYPE_BOOL),
                };
                let mut v: *mut c_void = std::ptr::null_mut();
                if let Err(e) = lib.check(create_tensor(self.mem_info, ptr, bytes, shape.as_ptr(), shape.len(), ty, &mut v)) {
                    release_all(&values);
                    return Err(e);
                }
                values.push(v);
            }
            let in_c: Vec<CString> = inputs.iter().map(|(n, _, _)| CString::new(*n).unwrap()).collect();
            let in_ptrs: Vec<*const c_char> = in_c.iter().map(|c| c.as_ptr()).collect();
            let out_c: Vec<CString> = out_names.iter().map(|n| CString::new(*n).unwrap()).collect();
            let out_ptrs: Vec<*const c_char> = out_c.iter().map(|c| c.as_ptr()).collect();
            let in_vals: Vec<*const c_void> = values.iter().map(|&v| v as *const c_void).collect();
            let mut outputs: Vec<*mut c_void> = vec![std::ptr::null_mut(); out_names.len()];
            let run = ort_fn!(lib, IDX_RUN, fn(*mut c_void, *const c_void, *const *const c_char,
                *const *const c_void, usize, *const *const c_char, usize, *mut *mut c_void) -> Status);
            let res = lib.check(run(
                self.session,
                std::ptr::null(),
                in_ptrs.as_ptr(),
                in_vals.as_ptr(),
                in_vals.len(),
                out_ptrs.as_ptr(),
                out_ptrs.len(),
                outputs.as_mut_ptr(),
            ));
            release_all(&values);
            if let Err(e) = res {
                release_all(&outputs);
                return Err(e);
            }
            let mut result = Vec::with_capacity(outputs.len());
            let mut err: Option<String> = None;
            for &output in &outputs {
                if err.is_some() {
                    break;
                }
                let read = (|| -> Result<(Vec<f32>, Vec<i64>), String> {
                    let get_shape = ort_fn!(lib, IDX_GET_TENSOR_TYPE_AND_SHAPE, fn(*const c_void, *mut *mut c_void) -> Status);
                    let mut info: *mut c_void = std::ptr::null_mut();
                    lib.check(get_shape(output, &mut info))?;
                    let dims_res = (|| -> Result<Vec<i64>, String> {
                        let count_fn = ort_fn!(lib, IDX_GET_DIMENSIONS_COUNT, fn(*const c_void, *mut usize) -> Status);
                        let mut n = 0usize;
                        lib.check(count_fn(info, &mut n))?;
                        let mut dims = vec![0i64; n];
                        let dims_fn = ort_fn!(lib, IDX_GET_DIMENSIONS, fn(*const c_void, *mut i64, usize) -> Status);
                        lib.check(dims_fn(info, dims.as_mut_ptr(), n))?;
                        Ok(dims)
                    })();
                    ort_fn!(lib, IDX_RELEASE_TENSOR_TYPE_AND_SHAPE, fn(*mut c_void) -> ())(info);
                    let dims = dims_res?;
                    let len: i64 = dims.iter().map(|&d| d.max(0)).product();
                    if len == 0 {
                        return Ok((Vec::new(), dims));
                    }
                    let data_fn = ort_fn!(lib, IDX_GET_TENSOR_MUTABLE_DATA, fn(*mut c_void, *mut *mut c_void) -> Status);
                    let mut p: *mut c_void = std::ptr::null_mut();
                    lib.check(data_fn(output, &mut p))?;
                    let slice = std::slice::from_raw_parts(p as *const f32, len as usize);
                    Ok((slice.to_vec(), dims))
                })();
                match read {
                    Ok(r) => result.push(r),
                    Err(e) => err = Some(e),
                }
            }
            release_all(&outputs);
            match err {
                Some(e) => Err(e),
                None => Ok(result),
            }
        }
    }
}

/// `isModelImportBusy()` (`runtime || loadingPromise`).
pub fn is_model_import_busy() -> bool {
    let st = state().0.lock().unwrap_or_else(|e| e.into_inner());
    st.runtime.is_some() || st.loading
}

/// `clearModelImportError()`.
pub fn clear_model_import_error() {
    state().0.lock().unwrap_or_else(|e| e.into_inner()).last_error = None;
}
