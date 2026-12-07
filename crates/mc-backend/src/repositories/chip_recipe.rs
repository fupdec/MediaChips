//! Chip-recipe export — a faithful port of the pure-DB `exportChipRecipe`
//! service (`api/services/chipRecipe.js`) together with the shared builders it
//! calls (`shared/chipRecipe.js`): `buildChipRecipe`, `fieldKeyFromName`,
//! `slugifyRecipeId` and the `pickFieldFlags` projection.
//!
//! The export reads across `meta`, `tags`, `tagsInTags`, `mediaTypes` and
//! `metaInMediaTypes`; it performs NO writes (so the controller applies no
//! `confirm=1` gate). The only non-reproducible part is `createdAt`, which the
//! service fills with `new Date().toISOString()` on every call; here it is
//! `timestamps::now_iso` (the identical ISO-8601 UTC / millisecond format), so
//! the value is a fresh wall-clock instant on both sides and parity harnesses
//! must normalize that one field.
//!
//! `previewChipRecipe` (dry run) and `importChipRecipe` (write) are both ported
//! here as `applyChipRecipe(dryRun)`. The catalog helpers stay DEFERRED (network
//! + filesystem I/O). `importChipRecipe` performs real DB writes (meta, tags,
//! tagsInTags, metaInMediaTypes) plus, like the `create` handler, the array-meta
//! asset `mkdir` and `ensureArrayMetaResources`.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::Connection;
use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::repositories::{media_types, meta, meta_in_media_types, tags, tags_in_tags};
use crate::timestamps::now_iso;
use crate::validation::js_string_to_number;

const CHIP_RECIPE_FORMAT: &str = "mediachips.chip-recipe";
const CHIP_RECIPE_VERSION: i64 = 1;

/// `RECIPE_FIELD_FLAG_KEYS` in order — the meta columns copied into a recipe
/// field. The entries flagged `true` are the boolean-mode columns that
/// `pickFieldFlags` funnels through `asBool`; the rest are copied verbatim.
const FIELD_FLAG_KEYS: &[(&str, bool)] = &[
    ("icon", false),
    ("hint", false),
    ("chipVariant", false),
    ("chipLabel", true),
    ("color", true),
    ("autoColorFromImage", true),
    ("synonyms", true),
    ("nested", true),
    ("favorite", true),
    ("rating", true),
    ("bookmark", true),
    ("country", true),
    ("parser", true),
    ("pathRegex", false),
    ("pathRegexReplace", false),
    ("pathRegexCreateTags", true),
    ("pathRegexEnabled", true),
    ("imageAspectRatio", false),
    ("tagPageDesign", false),
    ("hidden", true),
    ("marks", true),
    ("scraper", true),
    ("measurementUnit", false),
    ("ratingMax", false),
];

/// Validated `ExportChipRecipeRequestSchema` body (the controller builds this).
pub struct ExportInput {
    pub meta_ids: Option<Vec<Value>>,
    pub name: String,
    pub id: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub category: Option<String>,
    pub sfw: Option<bool>,
    pub include_tags: bool,
}

pub enum ExportErr {
    /// `HttpError(400, 'No metadata fields selected for export.')`.
    NoFields,
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for ExportErr {
    fn from(e: rusqlite::Error) -> Self {
        ExportErr::Db(e)
    }
}

// --- shared/chipRecipe.js helpers -----------------------------------------

/// `slugifyRecipeId(name)`: NFKD-normalize, drop combining marks, lowercase,
/// collapse every non `[a-z0-9]` run to `-`, trim leading/trailing `-`, cap at
/// 80 chars, and fall back to `recipe` when empty.
fn slugify_recipe_id(value: &str) -> String {
    // normalize('NFKD').replace(/[̀-ͯ]/g, '')
    let stripped: String = value
        .nfkd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect();
    // toLowerCase().replace(/[^a-z0-9]+/g, '-')
    let lowered = stripped.to_lowercase();
    let mut out = String::new();
    let mut in_dash = false;
    for ch in lowered.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            in_dash = false;
        } else if !in_dash {
            out.push('-');
            in_dash = true;
        }
    }
    // replace(/^-+|-+$/g, '')
    let trimmed = out.trim_matches('-');
    // slice(0, 80) — the string is ASCII here, so chars == code units.
    let slug: String = trimmed.chars().take(80).collect();
    if slug.is_empty() {
        "recipe".to_string()
    } else {
        slug
    }
}

/// `fieldKeyFromName(name, type)` = `typeSlug-base` unless the type slug equals
/// the base slug (slugs are never empty, so the `typeSlug &&` guard always holds).
fn field_key_from_name(name: &str, type_: &str) -> String {
    let base = slugify_recipe_id(name);
    let type_slug = slugify_recipe_id(type_);
    if type_slug != base {
        format!("{type_slug}-{base}")
    } else {
        base
    }
}

/// `asBool(value)`: 1/true/"1" -> true; 0/false/"0" -> false; else None (skip).
fn as_bool(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f == 1.0 => Some(true),
            Some(f) if f == 0.0 => Some(false),
            _ => None,
        },
        Value::String(s) if s == "1" => Some(true),
        Value::String(s) if s == "0" => Some(false),
        _ => None,
    }
}

/// `pickFieldFlags(meta)`: copy the present/non-empty recipe-flag columns off a
/// meta row, in `RECIPE_FIELD_FLAG_KEYS` order. Boolean-mode columns go through
/// `asBool` (a non-coercible value is dropped); the rest are copied as-is. A
/// value that is absent, `null` or `""` is skipped.
fn pick_field_flags(meta: &Map<String, Value>, out: &mut Map<String, Value>) {
    for (key, is_bool) in FIELD_FLAG_KEYS {
        let value = match meta.get(*key) {
            None => continue,
            Some(Value::Null) => continue,
            Some(Value::String(s)) if s.is_empty() => continue,
            Some(v) => v,
        };
        if *is_bool {
            if let Some(b) = as_bool(value) {
                out.insert((*key).to_string(), Value::Bool(b));
            }
        } else {
            out.insert((*key).to_string(), value.clone());
        }
    }
}

// --- value helpers --------------------------------------------------------

/// `String(x)` for a value already known to be a string/number/bool/null: a
/// string stays itself. (Export only ever stringifies text columns here.)
fn as_trimmed_nonempty(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        _ => None,
    }
}

/// JS truthy string: a present, non-empty string.
fn truthy_string(v: Option<&Value>) -> Option<&str> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => Some(s.as_str()),
        _ => None,
    }
}

/// `Number(metaId)` compared with `===`: null/undefined behave as `Number(null)
/// === 0`, so a missing/null metaId collapses to 0 (matching the JS compare).
fn meta_id_num(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        _ => 0,
    }
}

/// The matchable integer meta ids from the request's `metaIds`: `Number(id)`
/// filtered by `Number.isFinite(id) && id > 0`, then intersected (via `Set.has`)
/// with the integer `meta.id`s — so only finite, positive, integral values can
/// ever match.
fn selected_id_set(meta_ids: &Option<Vec<Value>>) -> Option<HashSet<i64>> {
    match meta_ids {
        Some(arr) if !arr.is_empty() => {
            let mut set = HashSet::new();
            for el in arr {
                let n = match el {
                    Value::Number(num) => num.as_f64(),
                    Value::String(s) => js_string_to_number(s),
                    _ => None,
                };
                if let Some(f) = n {
                    if f.is_finite() && f > 0.0 && f.fract() == 0.0 {
                        set.insert(f as i64);
                    }
                }
            }
            Some(set)
        }
        _ => None,
    }
}

// --- export ---------------------------------------------------------------

/// `exportChipRecipe(db, input)` — build a chip-recipe pack from the selected
/// (or all) meta fields.
pub fn export_chip_recipe(conn: &Connection, input: &ExportInput) -> Result<Value, ExportErr> {
    let all_meta = match meta::find_all(conn)? {
        Value::Array(a) => a,
        _ => Vec::new(),
    };

    let selected = selected_id_set(&input.meta_ids);
    let metas: Vec<Map<String, Value>> = all_meta
        .into_iter()
        .filter_map(|m| match m {
            Value::Object(obj) => Some(obj),
            _ => None,
        })
        .filter(|obj| match &selected {
            Some(set) => {
                let id = obj.get("id").and_then(Value::as_i64).unwrap_or(0);
                set.contains(&id)
            }
            None => true,
        })
        .collect();

    if metas.is_empty() {
        return Err(ExportErr::NoFields);
    }

    let meta_ids: Vec<i64> = metas
        .iter()
        .map(|m| m.get("id").and_then(Value::as_i64).unwrap_or(0))
        .collect();

    let tags: Vec<Value> = if input.include_tags {
        tags::find_by_meta_ids(conn, &meta_ids)?
    } else {
        Vec::new()
    };

    // tagById: id -> tag row.
    let mut tag_by_id: HashMap<i64, &Value> = HashMap::new();
    for tag in &tags {
        if let Some(id) = tag.get("id").and_then(Value::as_i64) {
            tag_by_id.insert(id, tag);
        }
    }

    // parentNamesByTagId: nested-parent display names per child tag id.
    let mut parent_names_by_tag_id: HashMap<i64, Vec<String>> = HashMap::new();
    if input.include_tags && !tags.is_empty() {
        let tag_ids: Vec<i64> = tags
            .iter()
            .filter_map(|t| t.get("id").and_then(Value::as_i64))
            .collect();
        let ph = vec!["?"; tag_ids.len()].join(", ");
        let sql = format!(
            "SELECT parentTagId, tagId FROM tagsInTags \
             WHERE tagId IN ({ph}) OR parentTagId IN ({ph})"
        );
        let mut params: Vec<i64> = Vec::with_capacity(tag_ids.len() * 2);
        params.extend_from_slice(&tag_ids);
        params.extend_from_slice(&tag_ids);
        let mut stmt = conn.prepare(&sql)?;
        let links: Vec<(i64, i64)> = stmt
            .query_map(rusqlite::params_from_iter(params.iter()), |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        for (parent_tag_id, child_id) in links {
            let parent = tag_by_id.get(&parent_tag_id);
            let child = tag_by_id.get(&child_id);
            let (parent, child) = match (parent, child) {
                (Some(p), Some(c)) => (p, c),
                _ => continue, // !parent || !child
            };
            // !parent?.name -> skip when the parent name is null/empty.
            let parent_name = match truthy_string(parent.get("name")) {
                Some(s) => s.to_string(),
                None => continue,
            };
            if meta_id_num(parent.get("metaId")) != meta_id_num(child.get("metaId")) {
                continue;
            }
            let list = parent_names_by_tag_id.entry(child_id).or_default();
            if !list.contains(&parent_name) {
                list.push(parent_name);
            }
        }
    }

    // tagsByMetaId: tags grouped by metaId, in find order.
    let mut tags_by_meta_id: HashMap<i64, Vec<&Value>> = HashMap::new();
    for tag in &tags {
        let meta_id = meta_id_num(tag.get("metaId"));
        tags_by_meta_id.entry(meta_id).or_default().push(tag);
    }

    // fields.
    let mut fields: Vec<Value> = Vec::new();
    let mut key_by_meta_id: HashMap<i64, String> = HashMap::new();
    let mut used_keys: HashSet<String> = HashSet::new();
    for meta in &metas {
        let meta_id = meta.get("id").and_then(Value::as_i64).unwrap_or(0);
        // type = String(meta.type || 'string')
        let type_ = match meta.get("type") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            _ => "string".to_string(),
        };
        // name = String(meta.name || '').trim() || `Field ${meta.id}`
        let name = as_trimmed_nonempty(meta.get("name"))
            .unwrap_or_else(|| format!("Field {meta_id}"));

        let mut key = field_key_from_name(&name, &type_);
        if used_keys.contains(&key) {
            key = format!("{key}-{meta_id}");
        }
        used_keys.insert(key.clone());
        key_by_meta_id.insert(meta_id, key.clone());

        let mut field = Map::new();
        field.insert("key".into(), Value::String(key));
        field.insert("type".into(), Value::String(type_.clone()));
        field.insert("name".into(), Value::String(name));
        pick_field_flags(meta, &mut field);

        if input.include_tags && type_ == "array" {
            let seeds = build_seed_tags(
                tags_by_meta_id.get(&meta_id),
                &parent_names_by_tag_id,
            );
            if !seeds.is_empty() {
                field.insert("tags".into(), Value::Array(seeds));
            }
        }
        fields.push(Value::Object(field));
    }

    // mediaTypePins.
    let media_types = match media_types::find_all(conn)? {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    let mut media_type_by_id: HashMap<i64, Value> = HashMap::new();
    for mt in media_types {
        if let Some(id) = mt.get("id").and_then(Value::as_i64) {
            media_type_by_id.insert(id, mt);
        }
    }

    // Insertion-ordered map of mediaTypeName -> field keys.
    let mut pin_order: Vec<String> = Vec::new();
    let mut pins: HashMap<String, Vec<String>> = HashMap::new();
    for meta_id in &meta_ids {
        let key = match key_by_meta_id.get(meta_id) {
            Some(k) => k.clone(),
            None => continue,
        };
        let assignments = match meta_in_media_types::find_by_meta_id(conn, *meta_id)? {
            Value::Array(a) => a,
            _ => Vec::new(),
        };
        for assignment in assignments {
            // mediaTypeById.get(Number(assignment.mediaTypeId)) || assignment.mediaType
            let mtid = assignment.get("mediaTypeId").and_then(Value::as_i64);
            let media_type = mtid
                .and_then(|i| media_type_by_id.get(&i))
                .or_else(|| assignment.get("mediaType"));
            let media_type_name = match media_type.and_then(|mt| as_trimmed_nonempty(mt.get("name")))
            {
                Some(n) => n,
                None => continue,
            };
            let list = match pins.get_mut(&media_type_name) {
                Some(l) => l,
                None => {
                    pin_order.push(media_type_name.clone());
                    pins.entry(media_type_name).or_default()
                }
            };
            if !list.contains(&key) {
                list.push(key.clone());
            }
        }
    }
    let media_type_pins: Vec<Value> = pin_order
        .into_iter()
        .map(|name| {
            let keys = pins.remove(&name).unwrap_or_default();
            let mut obj = Map::new();
            obj.insert("mediaTypeName".into(), Value::String(name));
            obj.insert(
                "fieldKeys".into(),
                Value::Array(keys.into_iter().map(Value::String).collect()),
            );
            Value::Object(obj)
        })
        .collect();

    let created_at = now_iso(conn)?;
    Ok(build_chip_recipe(input, fields, media_type_pins, created_at))
}

/// Seed tags for one array field: map each grouped tag to its recipe seed and
/// drop the ones whose name is empty (`.filter(tag => tag.name)`).
fn build_seed_tags(
    tags: Option<&Vec<&Value>>,
    parent_names_by_tag_id: &HashMap<i64, Vec<String>>,
) -> Vec<Value> {
    let tags = match tags {
        Some(t) => t,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for tag in tags {
        // name = String(tag.name || '').trim()
        let name = match as_trimmed_nonempty(tag.get("name")) {
            Some(n) => n,
            None => continue, // .filter(tag => tag.name) drops empty names
        };
        let mut seed = Map::new();
        seed.insert("name".into(), Value::String(name));
        if let Some(s) = truthy_string(tag.get("synonyms")) {
            seed.insert("synonyms".into(), Value::String(s.to_string()));
        }
        if let Some(s) = truthy_string(tag.get("color")) {
            seed.insert("color".into(), Value::String(s.to_string()));
        }
        if let Some(s) = truthy_string(tag.get("country")) {
            seed.insert("country".into(), Value::String(s.to_string()));
        }
        if tag.get("favorite") == Some(&Value::Bool(true)) {
            seed.insert("favorite".into(), Value::Bool(true));
        }
        // if (tag.rating) -> truthy number (non-zero, non-null)
        if let Some(Value::Number(n)) = tag.get("rating") {
            let r = n.as_f64().unwrap_or(0.0);
            if r != 0.0 {
                // Number(tag.rating) || 0
                seed.insert("rating".into(), Value::Number(n.clone()));
            }
        }
        if let Some(s) = truthy_string(tag.get("bookmark")) {
            seed.insert("bookmark".into(), Value::String(s.to_string()));
        }
        if let Some(id) = tag.get("id").and_then(Value::as_i64) {
            if let Some(parents) = parent_names_by_tag_id.get(&id) {
                if !parents.is_empty() {
                    seed.insert(
                        "parentNames".into(),
                        Value::Array(parents.iter().cloned().map(Value::String).collect()),
                    );
                }
            }
        }
        out.push(Value::Object(seed));
    }
    out
}

/// `buildChipRecipe(input)` — assemble the pack object in its canonical key
/// order. `description`/`author`/`category` are trimmed and dropped when empty;
/// `sfw` defaults to `true`; `createdAt` is the caller's wall-clock stamp;
/// `mediaTypePins` is omitted when empty.
fn build_chip_recipe(
    input: &ExportInput,
    fields: Vec<Value>,
    media_type_pins: Vec<Value>,
    created_at: String,
) -> Value {
    // name = String(input.name || '').trim() || 'Untitled recipe'
    let name = {
        let t = input.name.trim();
        if t.is_empty() {
            "Untitled recipe".to_string()
        } else {
            t.to_string()
        }
    };
    // id = slugifyRecipeId(input.id || name)
    let id_source = match input.id.as_deref() {
        Some(s) if !s.is_empty() => s,
        _ => name.as_str(),
    };
    let id = slugify_recipe_id(id_source);

    let mut obj = Map::new();
    obj.insert("format".into(), Value::String(CHIP_RECIPE_FORMAT.into()));
    obj.insert("version".into(), Value::from(CHIP_RECIPE_VERSION));
    obj.insert("id".into(), Value::String(id));
    obj.insert("name".into(), Value::String(name));
    if let Some(s) = trimmed_nonempty(&input.description) {
        obj.insert("description".into(), Value::String(s));
    }
    if let Some(s) = trimmed_nonempty(&input.author) {
        obj.insert("author".into(), Value::String(s));
    }
    if let Some(s) = trimmed_nonempty(&input.category) {
        obj.insert("category".into(), Value::String(s));
    }
    // typeof input.sfw === 'boolean' ? input.sfw : true
    obj.insert("sfw".into(), Value::Bool(input.sfw.unwrap_or(true)));
    obj.insert("createdAt".into(), Value::String(created_at));
    obj.insert("fields".into(), Value::Array(fields));
    if !media_type_pins.is_empty() {
        obj.insert("mediaTypePins".into(), Value::Array(media_type_pins));
    }
    Value::Object(obj)
}

/// `input.<field>?.trim() ? input.<field>.trim() : (omit)`.
fn trimmed_nonempty(v: &Option<String>) -> Option<String> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

// ===================== previewChipRecipe (dry-run import) =====================
//
// `previewChipRecipe(db, recipe)` == `applyChipRecipe(db, recipe, dryRun=true)`.
// A dry run performs NO writes (no meta/tag create, no `metaInMediaTypes`
// insert, no `<db.path>/meta/<id>` mkdir), so it is a pure READ and the
// controller applies no `confirm=1` gate. The output is the deterministic
// summary of counts + the recipe header + the field-name list; it has no
// `createdAt`, so (unlike export) the parity harness needs no normalization.
//
// The service re-parses `recipe` with `ChipRecipeSchema` inside `applyChipRecipe`,
// but the route's `validateBody(ImportChipRecipeRequestSchema)` has already
// produced that exact transformed value, so the re-parse is idempotent. The
// controller therefore only ever reaches here with a fully validated recipe.
//
// Divergence note: name matching uses `normalizeRecipeName` = trim + lowercase.
// JS `String.prototype.toLowerCase` and Rust `str::to_lowercase` are both full
// Unicode mappings; they can differ only for a few locale-specific code points
// (the same class as the documented `localeCompare` deferral), never for the
// ASCII category/tag names in practice.

/// A validated `ChipRecipeSchema` recipe — only the parts the dry run reads are
/// captured (all string fields already trimmed where the schema trims).
pub struct PreviewRecipe {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub category: Option<String>,
    pub sfw: Option<bool>,
    pub fields: Vec<PreviewField>,
    pub media_type_pins: Vec<PreviewPin>,
}

pub struct PreviewField {
    pub key: String,
    pub type_: String,
    pub name: String,
    pub tags: Vec<PreviewSeed>,
    /// Raw (validated) field object, used only by the import write path to build
    /// the `metaRepo.create` payload. The dry run ignores it.
    pub raw: Map<String, Value>,
}

pub struct PreviewSeed {
    pub name: String,
    pub parent_names: Vec<String>,
    /// Raw (validated) seed object, used only by the import write path to build
    /// the `tagsRepo.bulkCreate` payload. The dry run ignores it.
    pub raw: Map<String, Value>,
}

pub struct PreviewPin {
    pub media_type_name: String,
    pub field_keys: Vec<String>,
}

/// `normalizeRecipeName(value)` = `String(value ?? '').trim().toLowerCase()` for a
/// JSON cell (meta/mediaTypes `name`/`type` are always TEXT or NULL).
fn normalize_recipe_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_lowercase(),
        _ => String::new(),
    }
}

/// `normalizeRecipeName` for a value already known to be a Rust string.
fn normalize_recipe_str(s: &str) -> String {
    s.trim().to_lowercase()
}

/// `findMetaByTypeName(metas, type, name)` — the first meta whose normalized
/// type and name both match.
fn find_meta_by_type_name<'a>(metas: &'a [Value], type_: &str, name: &str) -> Option<&'a Value> {
    let target_type = normalize_recipe_str(type_);
    let target_name = normalize_recipe_str(name);
    metas.iter().find(|m| {
        normalize_recipe_value(m.get("type").unwrap_or(&Value::Null)) == target_type
            && normalize_recipe_value(m.get("name").unwrap_or(&Value::Null)) == target_name
    })
}

/// `applyChipRecipe(db, recipe, dryRun=true)`.
pub fn preview_chip_recipe(conn: &Connection, recipe: &PreviewRecipe) -> rusqlite::Result<Value> {
    let metas = meta::find_all(conn)?;
    let metas = metas.as_array().cloned().unwrap_or_default();
    let media_types = media_types::find_all(conn)?;
    let media_types = media_types.as_array().cloned().unwrap_or_default();

    // mediaTypeByName / mediaTypeByType (last entry wins, like `new Map(arr.map)`);
    // mediaTypeByType only includes rows whose `type` is truthy (non-empty string).
    let mut mt_by_name: HashMap<String, Value> = HashMap::new();
    let mut mt_by_type: HashMap<String, Value> = HashMap::new();
    for row in &media_types {
        let name_key = normalize_recipe_value(row.get("name").unwrap_or(&Value::Null));
        mt_by_name.insert(name_key, row.clone());
        if let Some(Value::String(t)) = row.get("type") {
            if !t.is_empty() {
                mt_by_type.insert(normalize_recipe_str(t), row.clone());
            }
        }
    }

    let mut fields_created: i64 = 0;
    let mut fields_skipped: i64 = 0;
    let mut tags_created: i64 = 0;
    let mut tags_skipped: i64 = 0;
    let tags_conflicted: i64 = 0; // never incremented by applyChipRecipe
    let mut nested_links_created: i64 = 0;
    let mut pins_created: i64 = 0;
    let mut pins_skipped: i64 = 0;
    let mut media_types_missing: Vec<String> = Vec::new();

    // field.key -> metaId (-1 = would-be-created). Duplicate keys overwrite, like
    // `Map.set`.
    let mut key_to_meta_id: HashMap<String, i64> = HashMap::new();
    // (metaId, childName, parentNames) collected for the nested-link pass.
    let mut nested_pending: Vec<Vec<String>> = Vec::new(); // only parentNames length matters in dry run

    for field in &recipe.fields {
        let meta_id = match find_meta_by_type_name(&metas, &field.type_, &field.name) {
            Some(existing) => {
                fields_skipped += 1;
                existing.get("id").and_then(Value::as_i64).unwrap_or(0)
            }
            None => {
                fields_created += 1;
                -1
            }
        };
        key_to_meta_id.insert(field.key.clone(), meta_id);

        if field.type_ != "array" || field.tags.is_empty() {
            continue;
        }

        if meta_id < 0 {
            // A would-be-created field: every seed tag counts as created.
            for seed in &field.tags {
                tags_created += 1;
                if !seed.parent_names.is_empty() {
                    nested_pending.push(seed.parent_names.clone());
                }
            }
            continue;
        }

        // Existing array field: compare seeds against the category's live tags.
        let existing_tags = tags::find_by_meta_ids(conn, &[meta_id])?;
        let mut existing_by_name: HashSet<String> = HashSet::new();
        for t in &existing_tags {
            existing_by_name.insert(normalize_recipe_value(t.get("name").unwrap_or(&Value::Null)));
        }
        for seed in &field.tags {
            let seed_name = seed.name.trim();
            if seed_name.is_empty() {
                continue;
            }
            if existing_by_name.contains(&normalize_recipe_str(seed_name)) {
                tags_skipped += 1;
            } else {
                tags_created += 1;
            }
            if !seed.parent_names.is_empty() {
                nested_pending.push(seed.parent_names.clone());
            }
        }
    }

    // dry-run nested-link approximation: sum of pending parent counts.
    for parents in &nested_pending {
        nested_links_created += parents.len() as i64;
    }

    // When every resolved field would be newly created there is nothing assigned
    // yet, so `findByMediaTypeId` is skipped entirely.
    let all_new = key_to_meta_id.values().all(|v| *v < 0);

    for pin in &recipe.media_type_pins {
        let key = normalize_recipe_str(&pin.media_type_name);
        let media_type = mt_by_name.get(&key).or_else(|| mt_by_type.get(&key));
        let media_type = match media_type {
            Some(mt) => mt,
            None => {
                if !media_types_missing.iter().any(|m| m == &pin.media_type_name) {
                    media_types_missing.push(pin.media_type_name.clone());
                }
                continue;
            }
        };

        let assigned_ids: HashSet<i64> = if all_new {
            HashSet::new()
        } else {
            let mt_id = media_type.get("id").and_then(Value::as_i64).unwrap_or(0);
            let assigned = meta_in_media_types::find_by_media_type_id(conn, mt_id)?;
            assigned
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|r| r.get("metaId").and_then(Value::as_i64))
                        .collect()
                })
                .unwrap_or_default()
        };

        for field_key in &pin.field_keys {
            let meta_id = match key_to_meta_id.get(field_key) {
                Some(m) => *m,
                None => continue,
            };
            if meta_id < 0 {
                pins_created += 1;
            } else if assigned_ids.contains(&meta_id) {
                pins_skipped += 1;
            } else {
                pins_created += 1;
            }
        }
    }

    // Build the result in the service's exact key order.
    let mut out = Map::new();
    out.insert("fieldsCreated".into(), Value::from(fields_created));
    out.insert("fieldsSkipped".into(), Value::from(fields_skipped));
    out.insert("tagsCreated".into(), Value::from(tags_created));
    out.insert("tagsSkipped".into(), Value::from(tags_skipped));
    out.insert("tagsConflicted".into(), Value::from(tags_conflicted));
    out.insert("nestedLinksCreated".into(), Value::from(nested_links_created));
    out.insert("pinsCreated".into(), Value::from(pins_created));
    out.insert("pinsSkipped".into(), Value::from(pins_skipped));
    out.insert(
        "mediaTypesMissing".into(),
        Value::Array(media_types_missing.into_iter().map(Value::String).collect()),
    );

    let mut rmap = Map::new();
    rmap.insert("id".into(), Value::String(recipe.id.clone()));
    rmap.insert("name".into(), Value::String(recipe.name.clone()));
    if let Some(d) = &recipe.description {
        rmap.insert("description".into(), Value::String(d.clone()));
    }
    if let Some(a) = &recipe.author {
        rmap.insert("author".into(), Value::String(a.clone()));
    }
    if let Some(c) = &recipe.category {
        rmap.insert("category".into(), Value::String(c.clone()));
    }
    if let Some(s) = recipe.sfw {
        rmap.insert("sfw".into(), Value::Bool(s));
    }
    out.insert("recipe".into(), Value::Object(rmap));

    let field_names: Vec<Value> = recipe
        .fields
        .iter()
        .map(|f| Value::String(f.name.clone()))
        .collect();
    out.insert("fieldNames".into(), Value::Array(field_names));

    Ok(Value::Object(out))
}

/// The exact keys `applyChipRecipe` copies from a field into `metaRepo.create`
/// (an explicit object literal, so recipe `.passthrough()` extras are NOT passed).
/// `name` and `type` are overridden with the trimmed/validated values.
const META_CREATE_FIELD_KEYS: [&str; 25] = [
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
    "oldId", // not a recipe key; absent in practice, kept out of the body below
];

/// `applyChipRecipe(db, recipe, dryRun=false)` — the import write path. Mirrors
/// the dry run but creates metas/tags/nested links/pins for real and returns the
/// same count shape. `meta_folder_base` is `<dirname(db.sqlite)>/meta` for the
/// array-meta asset `mkdir` (matching the `create` handler).
pub fn import_chip_recipe(
    conn: &Connection,
    recipe: &PreviewRecipe,
    meta_folder_base: &Path,
) -> rusqlite::Result<Value> {
    let mut metas = meta::find_all(conn)?.as_array().cloned().unwrap_or_default();
    let media_types = media_types::find_all(conn)?
        .as_array()
        .cloned()
        .unwrap_or_default();

    let mut mt_by_name: HashMap<String, Value> = HashMap::new();
    let mut mt_by_type: HashMap<String, Value> = HashMap::new();
    for row in &media_types {
        let name_key = normalize_recipe_value(row.get("name").unwrap_or(&Value::Null));
        mt_by_name.insert(name_key, row.clone());
        if let Some(Value::String(t)) = row.get("type") {
            if !t.is_empty() {
                mt_by_type.insert(normalize_recipe_str(t), row.clone());
            }
        }
    }

    let mut fields_created: i64 = 0;
    let mut fields_skipped: i64 = 0;
    let mut tags_created: i64 = 0;
    let mut tags_skipped: i64 = 0;
    let tags_conflicted: i64 = 0; // never incremented by applyChipRecipe
    let mut nested_links_created: i64 = 0;
    let mut pins_created: i64 = 0;
    let mut pins_skipped: i64 = 0;
    let mut media_types_missing: Vec<String> = Vec::new();

    let mut key_to_meta_id: HashMap<String, i64> = HashMap::new();
    // (metaId, childName, parentNames) for the real nested-link pass.
    let mut nested_pending: Vec<(i64, String, Vec<String>)> = Vec::new();

    for field in &recipe.fields {
        let meta_id = match find_meta_by_type_name(&metas, &field.type_, &field.name) {
            Some(existing) => {
                fields_skipped += 1;
                existing.get("id").and_then(Value::as_i64).unwrap_or(0)
            }
            None => {
                // metaRepo.create({ explicit field list, pageSetting for array }).
                let mut body: Map<String, Value> = Map::new();
                body.insert("type".into(), Value::String(field.type_.clone()));
                body.insert("name".into(), Value::String(field.name.clone()));
                for key in META_CREATE_FIELD_KEYS {
                    if key == "oldId" {
                        continue;
                    }
                    if let Some(v) = field.raw.get(key) {
                        body.insert(key.into(), v.clone());
                    }
                }
                if field.type_ == "array" {
                    let mut ps = Map::new();
                    ps.insert("page".into(), Value::from(1));
                    body.insert("pageSetting".into(), Value::Object(ps));
                }
                let created = meta::create(conn, &body)?;
                let created_id = created.get("id").and_then(Value::as_i64).unwrap_or(0);
                // array meta: mkdir asset folder + ensureArrayMetaResources.
                if created.get("type").and_then(Value::as_str) == Some("array") {
                    let dir = meta_folder_base.join(created_id.to_string());
                    let _ = std::fs::create_dir_all(&dir);
                    meta::ensure_array_meta_resources(conn, created_id)?;
                }
                fields_created += 1;
                metas.push(created);
                created_id
            }
        };
        key_to_meta_id.insert(field.key.clone(), meta_id);

        if field.type_ != "array" || field.tags.is_empty() {
            continue;
        }

        // metaId is always real here (import never produces -1), so the live-tags
        // branch runs for both existing and freshly created categories.
        let existing_tags = tags::find_by_meta_ids(conn, &[meta_id])?;
        let mut existing_by_name: HashSet<String> = HashSet::new();
        for t in &existing_tags {
            existing_by_name.insert(normalize_recipe_value(t.get("name").unwrap_or(&Value::Null)));
        }
        for seed in &field.tags {
            let seed_name = seed.name.trim().to_string();
            if seed_name.is_empty() {
                continue;
            }
            let norm = normalize_recipe_str(&seed_name);
            if existing_by_name.contains(&norm) {
                tags_skipped += 1;
                if !seed.parent_names.is_empty() {
                    nested_pending.push((meta_id, seed_name.clone(), seed.parent_names.clone()));
                }
                continue;
            }
            // tagsRepo.bulkCreate([{ name, metaId, synonyms??null, color??null,
            // country??null, favorite:Boolean, rating:Number||0, bookmark??null }]).
            let mut item: Map<String, Value> = Map::new();
            item.insert("name".into(), Value::String(seed_name.clone()));
            item.insert("metaId".into(), Value::from(meta_id));
            for key in ["synonyms", "color", "country", "bookmark"] {
                item.insert(key.into(), seed.raw.get(key).cloned().unwrap_or(Value::Null));
            }
            item.insert(
                "favorite".into(),
                Value::Bool(match seed.raw.get("favorite") {
                    Some(v) => crate::validation::js_boolean(v),
                    None => false,
                }),
            );
            item.insert(
                "rating".into(),
                seed.raw.get("rating").cloned().unwrap_or(Value::from(0)),
            );
            tags::bulk_create(conn, &[item])?;
            tags_created += 1;
            existing_by_name.insert(norm);
            if !seed.parent_names.is_empty() {
                nested_pending.push((meta_id, seed_name.clone(), seed.parent_names.clone()));
            }
        }
    }

    // Real nested-link pass: index every positive-meta tag by `metaId:name`.
    let positive_ids: Vec<i64> = {
        let mut set: Vec<i64> = key_to_meta_id
            .values()
            .copied()
            .filter(|id| *id > 0)
            .collect();
        set.sort_unstable();
        set.dedup();
        set
    };
    let all_tags = tags::find_by_meta_ids(conn, &positive_ids)?;
    let mut tags_by_meta_and_name: HashMap<String, i64> = HashMap::new();
    for tag in &all_tags {
        let mid = tag.get("metaId").and_then(Value::as_i64).unwrap_or(0);
        let name = normalize_recipe_value(tag.get("name").unwrap_or(&Value::Null));
        let id = tag.get("id").and_then(Value::as_i64).unwrap_or(0);
        tags_by_meta_and_name.insert(format!("{mid}:{name}"), id);
    }
    for (pending_meta, child_name, parent_names) in &nested_pending {
        let child_key = format!("{pending_meta}:{}", normalize_recipe_str(child_name));
        let child_id = match tags_by_meta_and_name.get(&child_key) {
            Some(id) => *id,
            None => continue,
        };
        for parent_name in parent_names {
            let parent_key = format!("{pending_meta}:{}", normalize_recipe_str(parent_name));
            let parent_id = match tags_by_meta_and_name.get(&parent_key) {
                Some(id) => *id,
                None => continue,
            };
            if parent_id == child_id {
                continue;
            }
            let (_, created) = tags_in_tags::find_or_create(conn, parent_id, child_id, *pending_meta)?;
            if created {
                nested_links_created += 1;
            }
        }
    }

    for pin in &recipe.media_type_pins {
        let key = normalize_recipe_str(&pin.media_type_name);
        let media_type = mt_by_name.get(&key).or_else(|| mt_by_type.get(&key));
        let media_type = match media_type {
            Some(mt) => mt,
            None => {
                if !media_types_missing.iter().any(|m| m == &pin.media_type_name) {
                    media_types_missing.push(pin.media_type_name.clone());
                }
                continue;
            }
        };
        let mt_id = media_type.get("id").and_then(Value::as_i64).unwrap_or(0);
        let assigned = meta_in_media_types::find_by_media_type_id(conn, mt_id)?;
        let assigned_rows = assigned.as_array().cloned().unwrap_or_default();
        let mut assigned_ids: HashSet<i64> = assigned_rows
            .iter()
            .filter_map(|r| r.get("metaId").and_then(Value::as_i64))
            .collect();
        let mut order = assigned_rows.len() as i64;

        for field_key in &pin.field_keys {
            let meta_id = match key_to_meta_id.get(field_key) {
                Some(m) => *m,
                None => continue,
            };
            if meta_id < 0 {
                pins_created += 1;
                continue;
            }
            if assigned_ids.contains(&meta_id) {
                pins_skipped += 1;
                continue;
            }
            meta_in_media_types::create(conn, meta_id, mt_id, Some(&Value::from(order)))?;
            order += 1;
            assigned_ids.insert(meta_id);
            pins_created += 1;
        }
    }

    let mut out = Map::new();
    out.insert("fieldsCreated".into(), Value::from(fields_created));
    out.insert("fieldsSkipped".into(), Value::from(fields_skipped));
    out.insert("tagsCreated".into(), Value::from(tags_created));
    out.insert("tagsSkipped".into(), Value::from(tags_skipped));
    out.insert("tagsConflicted".into(), Value::from(tags_conflicted));
    out.insert("nestedLinksCreated".into(), Value::from(nested_links_created));
    out.insert("pinsCreated".into(), Value::from(pins_created));
    out.insert("pinsSkipped".into(), Value::from(pins_skipped));
    out.insert(
        "mediaTypesMissing".into(),
        Value::Array(media_types_missing.into_iter().map(Value::String).collect()),
    );

    let mut rmap = Map::new();
    rmap.insert("id".into(), Value::String(recipe.id.clone()));
    rmap.insert("name".into(), Value::String(recipe.name.clone()));
    if let Some(d) = &recipe.description {
        rmap.insert("description".into(), Value::String(d.clone()));
    }
    if let Some(a) = &recipe.author {
        rmap.insert("author".into(), Value::String(a.clone()));
    }
    if let Some(c) = &recipe.category {
        rmap.insert("category".into(), Value::String(c.clone()));
    }
    if let Some(s) = recipe.sfw {
        rmap.insert("sfw".into(), Value::Bool(s));
    }
    out.insert("recipe".into(), Value::Object(rmap));

    let field_names: Vec<Value> = recipe
        .fields
        .iter()
        .map(|f| Value::String(f.name.clone()))
        .collect();
    out.insert("fieldNames".into(), Value::Array(field_names));

    Ok(Value::Object(out))
}
