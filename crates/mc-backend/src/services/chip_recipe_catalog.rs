//! Port of the read-only chip-recipe *catalog* paths from
//! `api/services/chipRecipe.ts` — the two network endpoints
//! `Meta/chipRecipeCatalog` and `Meta/chipRecipeCatalogFile`.
//!
//! These fetch a catalog index / a single recipe over HTTP(S) (axios in Node,
//! `reqwest` here), validate the payload with the shared zod schemas
//! (`shared/schemas/chipRecipe.ts`), and return the validated object. On a
//! network/parse failure they fall back to the repo-bundled `chip-recipes/`
//! directory, and otherwise surface an `HttpError` (404 / 502).
//!
//! Parity notes / known limits (this is a best-effort port of deferred network
//! endpoints, verified for the *deterministic* code paths only):
//!   * The success path is byte-verified against the Node oracle by pointing
//!     both at a local mock HTTP server via `CHIP_RECIPE_CATALOG_URL`.
//!   * `assertSafeCatalogPath` 400s and the `validateQuery` 400 are
//!     deterministic and byte-verified.
//!   * The local-FS fallback emits install-path-dependent `file://` URLs and the
//!     502/404 network-failure branches are NOT byte-verified (they depend on
//!     the live network and the bundled catalog); they are ported faithfully for
//!     real-world behaviour but excluded from the parity harness.
//!   * Numbers inside passthrough / validate-only fields pass through unchanged;
//!     a JSON number whose text form differs between V8's `JSON.stringify` and
//!     serde_json (e.g. `1.0`) can therefore diverge, same class of limitation
//!     as the CLIP score formatting handled elsewhere with ryu-js.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{Map, Value};

pub const DEFAULT_CHIP_RECIPE_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/mediachips/chip-recipes/main/index.json";
pub const DISCORD_CHIP_RECIPES_URL: &str = "https://discord.gg/dEQPper2yu";
const CATALOG_FETCH_TIMEOUT_MS: u64 = 20000;
const CATALOG_USER_AGENT: &str = "mediachips/1.0 (+https://github.com/fupdec/MediaChips)";

/// Build-output directory names `getProjectRoot` skips while walking up for the
/// repo's `package.json` (mirrors `shared/projectRoot.ts`).
const BUILD_DIR_NAMES: &[&str] = &[
    ".api-build",
    ".app-build",
    ".shared-build",
    ".backend-build",
    ".electron-build",
    ".main-build",
    ".scripts-build",
    "node_modules",
];

/// `HttpError(status, message)` mapped by the controller to `{ message }` at the
/// given status.
#[derive(Debug)]
pub struct CatalogError {
    pub status: u16,
    pub message: String,
}

impl CatalogError {
    fn new(status: u16, message: impl Into<String>) -> Self {
        CatalogError { status, message: message.into() }
    }
}

// --------------------------------------------------------------------------
// ECMAScript `String.prototype.trim`
// --------------------------------------------------------------------------

/// The exact ECMAScript WhiteSpace + LineTerminator set stripped by `String#trim`
/// (Zs category plus TAB/LF/VT/FF/CR, LS, PS and BOM). Rust's `char::is_whitespace`
/// differs (e.g. it excludes U+FEFF and includes U+0085), so we match JS precisely.
fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\u{0009}' | '\u{000A}' | '\u{000B}' | '\u{000C}' | '\u{000D}' | '\u{0020}'
            | '\u{00A0}' | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
            | '\u{FEFF}'
    )
}

/// `String.prototype.trim()` semantics.
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

// --------------------------------------------------------------------------
// zod-faithful parse of ChipRecipeCatalogSchema / ChipRecipeSchema
// --------------------------------------------------------------------------
//
// Each `.parse()` throws on any failure; we model that as `Result<_, ()>`. The
// controller's try/catch then takes the fallback / error branch.
//
// Key ordering reproduces zod: declared fields are emitted in *shape* order
// (only when present and valid), then `.passthrough()` appends unknown input
// keys in input order. A non-passthrough object (the media-type pin) strips
// unknowns. Absent optionals are dropped (JSON has no `undefined`, so a present
// key is always validated; `null` only passes a `.nullable()` field).

const FIELD_TYPES: &[&str] = &["array", "string", "number", "boolean", "date", "rating"];

fn p_string_plain(v: &Value) -> Result<Value, ()> {
    if v.is_string() {
        Ok(v.clone())
    } else {
        Err(())
    }
}

fn p_string_trim_min1(v: &Value) -> Result<Value, ()> {
    match v {
        Value::String(s) => {
            let t = js_trim(s);
            if t.is_empty() {
                Err(())
            } else {
                Ok(Value::String(t.to_string()))
            }
        }
        _ => Err(()),
    }
}

fn p_bool(v: &Value) -> Result<Value, ()> {
    if v.is_boolean() {
        Ok(v.clone())
    } else {
        Err(())
    }
}

fn p_number(v: &Value) -> Result<Value, ()> {
    if v.is_number() {
        Ok(v.clone())
    } else {
        Err(())
    }
}

/// `z.string().optional()` / the `category` union (enum ∪ string) — any string.
fn p_string(v: &Value) -> Result<Value, ()> {
    p_string_plain(v)
}

/// `z.string().nullable().optional()` — string or JSON null.
fn p_string_nullable(v: &Value) -> Result<Value, ()> {
    if v.is_string() || v.is_null() {
        Ok(v.clone())
    } else {
        Err(())
    }
}

fn p_enum(v: &Value, set: &[&str]) -> Result<Value, ()> {
    match v.as_str() {
        Some(s) if set.contains(&s) => Ok(v.clone()),
        _ => Err(()),
    }
}

fn p_literal_str(v: &Value, lit: &str) -> Result<Value, ()> {
    if v.as_str() == Some(lit) {
        Ok(v.clone())
    } else {
        Err(())
    }
}

/// `z.literal(1)` — V8 compares the parsed JS number, so `1` and `1.0` both pass.
fn p_literal_num(v: &Value, lit: f64) -> Result<Value, ()> {
    if v.as_f64() == Some(lit) {
        Ok(v.clone())
    } else {
        Err(())
    }
}

/// Validate + insert a declared (known) object field.
/// `required`: a missing key fails the parse; a present key is always validated.
fn known(
    inp: &Map<String, Value>,
    out: &mut Map<String, Value>,
    key: &str,
    required: bool,
    f: impl Fn(&Value) -> Result<Value, ()>,
) -> Result<(), ()> {
    match inp.get(key) {
        None => {
            if required {
                Err(())
            } else {
                Ok(())
            }
        }
        Some(val) => {
            let parsed = f(val)?;
            out.insert(key.to_string(), parsed);
            Ok(())
        }
    }
}

/// Append `.passthrough()` extras: input keys not among the declared ones, in
/// input order.
fn passthrough(inp: &Map<String, Value>, out: &mut Map<String, Value>, declared: &[&str]) {
    for (k, v) in inp {
        if !declared.contains(&k.as_str()) {
            out.insert(k.clone(), v.clone());
        }
    }
}

fn as_object(v: &Value) -> Result<&Map<String, Value>, ()> {
    v.as_object().ok_or(())
}

fn as_array(v: &Value) -> Result<&Vec<Value>, ()> {
    v.as_array().ok_or(())
}

/// `z.array(elem)` with an optional `.min(1)`.
fn parse_array(
    v: &Value,
    min1: bool,
    elem: impl Fn(&Value) -> Result<Value, ()>,
) -> Result<Value, ()> {
    let arr = as_array(v)?;
    if min1 && arr.is_empty() {
        return Err(());
    }
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(elem(item)?);
    }
    Ok(Value::Array(out))
}

fn parse_seed_tag(v: &Value) -> Result<Value, ()> {
    const DECLARED: &[&str] = &[
        "name",
        "synonyms",
        "color",
        "country",
        "favorite",
        "rating",
        "bookmark",
        "parentNames",
    ];
    let inp = as_object(v)?;
    let mut out = Map::new();
    known(inp, &mut out, "name", true, p_string_trim_min1)?;
    known(inp, &mut out, "synonyms", false, p_string)?;
    known(inp, &mut out, "color", false, p_string_nullable)?;
    known(inp, &mut out, "country", false, p_string_nullable)?;
    known(inp, &mut out, "favorite", false, p_bool)?;
    known(inp, &mut out, "rating", false, p_number)?;
    known(inp, &mut out, "bookmark", false, p_string_nullable)?;
    known(inp, &mut out, "parentNames", false, |pn| {
        parse_array(pn, false, p_string_trim_min1)
    })?;
    passthrough(inp, &mut out, DECLARED);
    Ok(Value::Object(out))
}

fn parse_field(v: &Value) -> Result<Value, ()> {
    const DECLARED: &[&str] = &[
        "key",
        "type",
        "name",
        "icon",
        "hint",
        "chipVariant",
        "chipLabel",
        "color",
        "autoColorFromImage",
        "synonyms",
        "nested",
        "favorite",
        "rating",
        "bookmark",
        "country",
        "parser",
        "pathRegex",
        "pathRegexReplace",
        "pathRegexCreateTags",
        "pathRegexEnabled",
        "imageAspectRatio",
        "tagPageDesign",
        "hidden",
        "marks",
        "scraper",
        "measurementUnit",
        "ratingMax",
        "tags",
    ];
    let inp = as_object(v)?;
    let mut out = Map::new();
    known(inp, &mut out, "key", true, p_string_trim_min1)?;
    known(inp, &mut out, "type", true, |t| p_enum(t, FIELD_TYPES))?;
    known(inp, &mut out, "name", true, p_string_trim_min1)?;
    known(inp, &mut out, "icon", false, p_string)?;
    known(inp, &mut out, "hint", false, p_string)?;
    known(inp, &mut out, "chipVariant", false, p_string)?;
    known(inp, &mut out, "chipLabel", false, p_bool)?;
    known(inp, &mut out, "color", false, p_bool)?;
    known(inp, &mut out, "autoColorFromImage", false, p_bool)?;
    known(inp, &mut out, "synonyms", false, p_bool)?;
    known(inp, &mut out, "nested", false, p_bool)?;
    known(inp, &mut out, "favorite", false, p_bool)?;
    known(inp, &mut out, "rating", false, p_bool)?;
    known(inp, &mut out, "bookmark", false, p_bool)?;
    known(inp, &mut out, "country", false, p_bool)?;
    known(inp, &mut out, "parser", false, p_bool)?;
    known(inp, &mut out, "pathRegex", false, p_string_nullable)?;
    known(inp, &mut out, "pathRegexReplace", false, p_string_nullable)?;
    known(inp, &mut out, "pathRegexCreateTags", false, p_bool)?;
    known(inp, &mut out, "pathRegexEnabled", false, p_bool)?;
    known(inp, &mut out, "imageAspectRatio", false, p_number)?;
    known(inp, &mut out, "tagPageDesign", false, p_string)?;
    known(inp, &mut out, "hidden", false, p_bool)?;
    known(inp, &mut out, "marks", false, p_bool)?;
    known(inp, &mut out, "scraper", false, p_bool)?;
    known(inp, &mut out, "measurementUnit", false, p_string_nullable)?;
    known(inp, &mut out, "ratingMax", false, p_number)?;
    known(inp, &mut out, "tags", false, |t| parse_array(t, false, parse_seed_tag))?;
    passthrough(inp, &mut out, DECLARED);
    Ok(Value::Object(out))
}

/// `ChipRecipeMediaTypePinSchema` — a plain `z.object` (strips unknown keys).
fn parse_pin(v: &Value) -> Result<Value, ()> {
    let inp = as_object(v)?;
    let mut out = Map::new();
    known(inp, &mut out, "mediaTypeName", true, p_string_trim_min1)?;
    known(inp, &mut out, "fieldKeys", true, |fk| {
        parse_array(fk, true, p_string_trim_min1)
    })?;
    // No passthrough — unknown keys are stripped.
    Ok(Value::Object(out))
}

/// `parseChipRecipe` — `ChipRecipeSchema.parse(data)`.
pub fn parse_recipe(v: &Value) -> Result<Value, ()> {
    const DECLARED: &[&str] = &[
        "format",
        "version",
        "id",
        "name",
        "description",
        "author",
        "category",
        "sfw",
        "createdAt",
        "fields",
        "mediaTypePins",
    ];
    let inp = as_object(v)?;
    let mut out = Map::new();
    known(inp, &mut out, "format", true, |f| {
        p_literal_str(f, "mediachips.chip-recipe")
    })?;
    known(inp, &mut out, "version", true, |f| p_literal_num(f, 1.0))?;
    known(inp, &mut out, "id", true, p_string_trim_min1)?;
    known(inp, &mut out, "name", true, p_string_trim_min1)?;
    known(inp, &mut out, "description", false, p_string)?;
    known(inp, &mut out, "author", false, p_string)?;
    // category: z.union([z.enum(CATEGORIES), z.string()]) — any string.
    known(inp, &mut out, "category", false, p_string)?;
    known(inp, &mut out, "sfw", false, p_bool)?;
    known(inp, &mut out, "createdAt", false, p_string)?;
    known(inp, &mut out, "fields", true, |f| parse_array(f, true, parse_field))?;
    known(inp, &mut out, "mediaTypePins", false, |p| {
        parse_array(p, false, parse_pin)
    })?;
    passthrough(inp, &mut out, DECLARED);
    Ok(Value::Object(out))
}

fn parse_catalog_entry(v: &Value) -> Result<Value, ()> {
    const DECLARED: &[&str] = &[
        "id",
        "name",
        "description",
        "author",
        "category",
        "sfw",
        "version",
        "path",
    ];
    let inp = as_object(v)?;
    let mut out = Map::new();
    known(inp, &mut out, "id", true, p_string_trim_min1)?;
    known(inp, &mut out, "name", true, p_string_trim_min1)?;
    known(inp, &mut out, "description", false, p_string)?;
    known(inp, &mut out, "author", false, p_string)?;
    known(inp, &mut out, "category", false, p_string)?;
    known(inp, &mut out, "sfw", false, p_bool)?;
    known(inp, &mut out, "version", false, p_number)?;
    known(inp, &mut out, "path", true, p_string_trim_min1)?;
    passthrough(inp, &mut out, DECLARED);
    Ok(Value::Object(out))
}

/// `parseChipRecipeCatalog` — `ChipRecipeCatalogSchema.parse(data)`.
pub fn parse_catalog(v: &Value) -> Result<Value, ()> {
    const DECLARED: &[&str] = &["updatedAt", "recipes"];
    let inp = as_object(v)?;
    let mut out = Map::new();
    known(inp, &mut out, "updatedAt", true, p_string_plain)?;
    known(inp, &mut out, "recipes", true, |r| {
        parse_array(r, false, parse_catalog_entry)
    })?;
    passthrough(inp, &mut out, DECLARED);
    Ok(Value::Object(out))
}

// --------------------------------------------------------------------------
// URL helpers
// --------------------------------------------------------------------------

/// `getChipRecipeCatalogUrl()` — env `CHIP_RECIPE_CATALOG_URL` (JS-trimmed) or
/// the default GitHub URL.
pub fn get_chip_recipe_catalog_url() -> String {
    match std::env::var("CHIP_RECIPE_CATALOG_URL") {
        Ok(raw) => {
            let t = js_trim(&raw);
            if t.is_empty() {
                DEFAULT_CHIP_RECIPE_CATALOG_URL.to_string()
            } else {
                t.to_string()
            }
        }
        Err(_) => DEFAULT_CHIP_RECIPE_CATALOG_URL.to_string(),
    }
}

/// `resolveCatalogBaseUrl(catalogUrl)`.
pub fn resolve_catalog_base_url(catalog_url: &str) -> String {
    // trimmed = catalogUrl.replace(/\/+$/, '')
    let trimmed = catalog_url.trim_end_matches('/');
    if let Some(stripped) = trimmed.strip_suffix("/index.json") {
        return stripped.to_string();
    }
    // trimmed.replace(/\/[^/]*$/, '') — drop the last '/' + segment.
    match trimmed.rfind('/') {
        Some(pos) => trimmed[..pos].to_string(),
        None => trimmed.to_string(),
    }
}

/// `assertSafeCatalogPath(relativePath)` — returns the normalized path or a 400.
pub fn assert_safe_catalog_path(relative_path: &str) -> Result<String, CatalogError> {
    // String(relativePath || '').replace(/\\/g, '/').replace(/^\/+/, '')
    let normalized: String = relative_path.replace('\\', "/");
    let normalized = normalized.trim_start_matches('/');
    if normalized.is_empty() || normalized.contains("..") || normalized.contains(':') {
        return Err(CatalogError::new(400, "Invalid catalog path."));
    }
    if !normalized.starts_with("recipes/") || !normalized.ends_with(".chiprecipe.json") {
        return Err(CatalogError::new(
            400,
            "Catalog path must be under recipes/*.chiprecipe.json",
        ));
    }
    Ok(normalized.to_string())
}

// --------------------------------------------------------------------------
// HTTP fetch (axios → reqwest)
// --------------------------------------------------------------------------

/// `axios.get(url, { responseType: 'json', ... })` with a 2xx-only status gate.
/// Returns the parsed JSON body, or an error string (any non-2xx / transport /
/// JSON-parse failure — all of which land in the Node catch block).
async fn http_get_json(url: &str) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(CATALOG_FETCH_TIMEOUT_MS))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::USER_AGENT, CATALOG_USER_AGENT)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Request failed with status code {}", status.as_u16()));
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
}

// --------------------------------------------------------------------------
// Local (repo-bundled) fallback — install-path-dependent, not byte-verified.
// --------------------------------------------------------------------------

pub(crate) fn project_root() -> Option<&'static Path> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        repo_root_from_exe().or_else(|| {
            // Packaged desktop build: the Tauri bundle mirrors the repo layout
            // (api/db/migrations-drizzle, app/configs, node_modules/..., models,
            // chip-recipes, dist) under MEDIA_CHIPS_RESOURCES_PATH.
            crate::services::embedding_model::resources_path()
                .filter(|r| r.join("api").join("db").join("migrations-drizzle").is_dir())
        })
    })
    .as_deref()
}

fn repo_root_from_exe() -> Option<PathBuf> {
    {
        let start = std::env::current_exe().ok()?;
        let mut dir: PathBuf = start.parent()?.to_path_buf();
        loop {
            let pkg = dir.join("package.json");
            let base_is_build = dir
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| BUILD_DIR_NAMES.contains(&n))
                .unwrap_or(false);
            if pkg.is_file() && !base_is_build {
                if let Ok(text) = std::fs::read_to_string(&pkg) {
                    if let Ok(json) = serde_json::from_str::<Value>(&text) {
                        if json.get("name").and_then(|n| n.as_str()) == Some("mediachips") {
                            return Some(dir);
                        }
                    }
                }
            }
            match dir.parent() {
                Some(parent) if parent != dir => dir = parent.to_path_buf(),
                _ => return None,
            }
        }
    }
}

fn local_chip_recipes_root() -> Option<PathBuf> {
    project_root().map(|r| r.join("chip-recipes"))
}

/// `readLocalChipRecipeCatalog()` — parse the bundled index and tag it with
/// `file://` base/catalog URLs.
fn read_local_catalog() -> Option<Value> {
    let root = local_chip_recipes_root()?;
    let index_path = root.join("index.json");
    if !index_path.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&index_path).ok()?;
    let data: Value = serde_json::from_str(&text).ok()?;
    let catalog = parse_catalog(&data).ok()?;
    let mut obj = match catalog {
        Value::Object(m) => m,
        _ => return None,
    };
    obj.insert(
        "baseUrl".into(),
        Value::String(format!("file://{}", root.display())),
    );
    obj.insert(
        "catalogUrl".into(),
        Value::String(format!("file://{}", index_path.display())),
    );
    Some(Value::Object(obj))
}

/// `readLocalChipRecipeFile(relativePath)` — `relativePath` is already safe.
fn read_local_file(safe_path: &str) -> Option<Value> {
    let root = local_chip_recipes_root()?;
    let mut full = root.clone();
    for seg in safe_path.split('/') {
        full.push(seg);
    }
    if !full.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&full).ok()?;
    let data: Value = serde_json::from_str(&text).ok()?;
    parse_recipe(&data).ok()
}

// --------------------------------------------------------------------------
// Public service entrypoints
// --------------------------------------------------------------------------

/// `fetchChipRecipeCatalog()` — returns `{ ...catalog, baseUrl, catalogUrl }`.
pub async fn fetch_chip_recipe_catalog() -> Result<Value, CatalogError> {
    let catalog_url = get_chip_recipe_catalog_url();
    let fetched = http_get_json(&catalog_url).await;
    let parsed = match &fetched {
        Ok(data) => parse_catalog(data).ok(),
        Err(_) => None,
    };
    if let Some(catalog) = parsed {
        let mut obj = match catalog {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        obj.insert(
            "baseUrl".into(),
            Value::String(resolve_catalog_base_url(&catalog_url)),
        );
        obj.insert("catalogUrl".into(), Value::String(catalog_url));
        return Ok(Value::Object(obj));
    }
    // Network or parse failure → bundled fallback, else 502.
    if let Some(local) = read_local_catalog() {
        return Ok(local);
    }
    let message = match fetched {
        Err(e) => e,
        Ok(_) => "catalog validation failed".to_string(),
    };
    Err(CatalogError::new(
        502,
        format!("Failed to fetch chip recipe catalog: {message}"),
    ))
}

/// `fetchChipRecipeFromCatalog(relativePath)` — returns the validated recipe.
pub async fn fetch_chip_recipe_from_catalog(relative_path: &str) -> Result<Value, CatalogError> {
    let safe_path = assert_safe_catalog_path(relative_path)?;
    let base_url = resolve_catalog_base_url(&get_chip_recipe_catalog_url());
    if !base_url.starts_with("file://") {
        let url = format!("{base_url}/{safe_path}");
        if let Ok(data) = http_get_json(&url).await {
            if let Ok(recipe) = parse_recipe(&data) {
                return Ok(recipe);
            }
            // parse failure → fall through to bundled fallback
        }
    }
    if let Some(local) = read_local_file(&safe_path) {
        return Ok(local);
    }
    Err(CatalogError::new(
        404,
        format!("Chip recipe not found: {safe_path}"),
    ))
}

/// `chipRecipeDiscordInfo()` — a static object; `filenameExample` is
/// `chipRecipeFilename('movies-basic')` = `slugify('movies-basic') + '.chiprecipe.json'`.
pub fn chip_recipe_discord_info() -> Value {
    let mut obj = Map::new();
    obj.insert(
        "discordUrl".into(),
        Value::String(DISCORD_CHIP_RECIPES_URL.into()),
    );
    obj.insert(
        "filenameExample".into(),
        Value::String("movies-basic.chiprecipe.json".into()),
    );
    obj.insert(
        "shareHint".into(),
        Value::String(
            "Export a .chiprecipe.json and attach it in the MediaChips Discord #chip-recipes channel."
                .into(),
        ),
    );
    Value::Object(obj)
}
