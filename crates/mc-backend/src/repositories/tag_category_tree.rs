//! Tag-category tree service — a faithful port of
//! `api/services/tagCategoryTree.ts` together with the pure helpers in
//! `shared/hierarchyTree.ts` it relies on.
//!
//! The Meta create/update endpoints use this to validate and apply category
//! re-parenting: a meta of type `array` is a tag category, categories nest up to
//! `MAX_META_TREE_DEPTH` levels, a category that gains children must first be
//! emptied of tags and unpinned from media types, and cycles are rejected.
//!
//! Validation failures surface as `TreeErr::Http` (an `HttpError` equivalent:
//! status + message + optional `code`, serialized as `{ message }` or
//! `{ message, code }`). Any database error surfaces as `TreeErr::Db` and maps
//! to a 500 at the controller, matching `sendControllerError`.

use std::collections::{HashMap, HashSet};

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::Value;

use crate::repositories::meta;

/// `MAX_META_TREE_DEPTH` from `shared/hierarchyTree.ts`.
pub const MAX_META_TREE_DEPTH: usize = 3;

/// Outcome of a tree operation: an `HttpError`-shaped rejection, or a propagated
/// database error (-> 500).
pub enum TreeErr {
    Http {
        status: u16,
        message: String,
        code: Option<String>,
    },
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for TreeErr {
    fn from(e: rusqlite::Error) -> Self {
        TreeErr::Db(e)
    }
}

fn http(status: u16, message: &str, code: &str) -> TreeErr {
    TreeErr::Http {
        status,
        message: message.to_string(),
        code: Some(code.to_string()),
    }
}

fn http_nocode(status: u16, message: &str) -> TreeErr {
    TreeErr::Http {
        status,
        message: message.to_string(),
        code: None,
    }
}

// --- pure hierarchy helpers (shared/hierarchyTree.ts) ----------------------

/// JS `Number(value)` for the cases these helpers see; unparseable -> NaN.
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

/// `normalizeParentId(value)`: null / '' / false -> None; else `Number(value)`
/// with non-finite or non-positive -> None; otherwise the positive id.
pub fn normalize_parent_id(v: &Value) -> Option<i64> {
    match v {
        Value::Null => return None,
        Value::Bool(false) => return None,
        Value::String(s) if s.is_empty() => return None,
        _ => {}
    }
    let n = js_number(v);
    if !n.is_finite() || n <= 0.0 {
        None
    } else {
        Some(n as i64)
    }
}

/// `parseOptionalParentId(value)`: `undefined` (key absent) -> `None`; otherwise
/// `Some(normalizeParentId(value))`.
pub fn parse_optional_parent_id(v: Option<&Value>) -> Option<Option<i64>> {
    v.map(normalize_parent_id)
}

/// `ancestorIds(id, parentById, limit = 64)`: the chain of ancestor ids with a
/// seen-set cycle guard.
fn ancestor_ids(id: i64, parent_by_id: &HashMap<i64, Option<i64>>, limit: usize) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    let mut current = parent_by_id.get(&id).copied().flatten();
    while let Some(c) = current {
        if out.len() >= limit || seen.contains(&c) {
            break;
        }
        seen.insert(c);
        out.push(c);
        current = parent_by_id.get(&c).copied().flatten();
    }
    out
}

/// `wouldCreateCycle(id, newParentId, parentById)`.
fn would_create_cycle(
    id: i64,
    new_parent_id: Option<i64>,
    parent_by_id: &HashMap<i64, Option<i64>>,
) -> bool {
    match new_parent_id {
        None => false,
        Some(p) if p == id => true,
        Some(p) => ancestor_ids(p, parent_by_id, 64).contains(&id),
    }
}

/// `nodeDepth(id, parentById)`: number of ancestors.
fn node_depth(id: i64, parent_by_id: &HashMap<i64, Option<i64>>) -> usize {
    ancestor_ids(id, parent_by_id, 64).len()
}

/// `buildChildrenMap(parentById)`: parentId -> [childIds] (null parents skipped).
fn build_children_map(parent_by_id: &HashMap<i64, Option<i64>>) -> HashMap<i64, Vec<i64>> {
    let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
    for (child, parent) in parent_by_id.iter() {
        if let Some(p) = parent {
            map.entry(*p).or_default().push(*child);
        }
    }
    map
}

/// `subtreeHeight(id, childrenByParent)`: 0 for a leaf, else `max(1 + height(child))`.
fn subtree_height(id: i64, children_by_parent: &HashMap<i64, Vec<i64>>) -> usize {
    match children_by_parent.get(&id) {
        Some(kids) if !kids.is_empty() => kids
            .iter()
            .map(|c| 1 + subtree_height(*c, children_by_parent))
            .max()
            .unwrap_or(0),
        _ => 0,
    }
}

// --- DB-backed helpers -----------------------------------------------------

/// `loadMetaParentMap(tx)` -> `parentById`: id -> normalized parentMetaId, over
/// every meta row.
fn load_parent_map(conn: &Connection) -> Result<HashMap<i64, Option<i64>>, TreeErr> {
    let mut stmt = conn.prepare("SELECT id, parentMetaId FROM meta")?;
    let rows = stmt.query_map([], |r| {
        let id: i64 = r.get(0)?;
        let parent: Option<i64> = r.get(1)?;
        Ok((id, parent))
    })?;
    let mut map = HashMap::new();
    for row in rows {
        let (id, parent) = row?;
        // normalizeParentId over the stored INTEGER/NULL: <= 0 -> None.
        let normalized = parent.filter(|p| *p > 0);
        map.insert(id, normalized);
    }
    Ok(map)
}

/// Fetch a meta's `type`. `Ok(None)` when the row does not exist, `Ok(Some(..))`
/// otherwise (the inner Option is the nullable `type`).
fn fetch_type(conn: &Connection, meta_id: i64) -> Result<Option<Option<String>>, TreeErr> {
    match conn.query_row("SELECT type FROM meta WHERE id = ?1", [meta_id], |r| {
        r.get::<_, Option<String>>(0)
    }) {
        Ok(t) => Ok(Some(t)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(TreeErr::Db(e)),
    }
}

/// `metaHasActiveTags(tx, metaId)`: any non-deleted tag in this category.
fn meta_has_active_tags(conn: &Connection, meta_id: i64) -> Result<bool, TreeErr> {
    let found: Option<i64> = match conn.query_row(
        "SELECT id FROM tags WHERE metaId = ?1 AND (deletedAt IS NULL OR deletedAt = '') LIMIT 1",
        [meta_id],
        |r| r.get(0),
    ) {
        Ok(v) => Some(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(e) => return Err(TreeErr::Db(e)),
    };
    Ok(found.is_some())
}

/// `metaHasMediaTypeAssignment` (inline in `assertMetaCanBecomeGroup`): any
/// `metaInMediaTypes` row for this meta.
fn meta_has_media_type_assignment(conn: &Connection, meta_id: i64) -> Result<bool, TreeErr> {
    let found: Option<i64> = match conn.query_row(
        "SELECT metaId FROM metaInMediaTypes WHERE metaId = ?1 LIMIT 1",
        [meta_id],
        |r| r.get(0),
    ) {
        Ok(v) => Some(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(e) => return Err(TreeErr::Db(e)),
    };
    Ok(found.is_some())
}

fn meta_has_child_categories(conn: &Connection, meta_id: i64) -> Result<bool, TreeErr> {
    meta::has_child_categories(conn, meta_id).map_err(TreeErr::Db)
}

// --- assertions ------------------------------------------------------------

/// `assertMetaCanBecomeGroup(tx, metaId)` (private): a category about to gain a
/// child must have no active tags and no media-type pins.
fn assert_meta_can_become_group(conn: &Connection, meta_id: i64) -> Result<(), TreeErr> {
    if meta_has_active_tags(conn, meta_id)? {
        return Err(http(
            409,
            "Move or delete tags in this category before nesting another category under it",
            "group_has_tags",
        ));
    }
    if meta_has_media_type_assignment(conn, meta_id)? {
        return Err(http(
            409,
            "Unpin this category from media types before using it as a group",
            "group_has_media_types",
        ));
    }
    Ok(())
}

/// `assertNewMetaParent(tx, parentMetaId)`: validate that a to-be-created
/// category may hang under `parentMetaId` (always a positive id when called).
pub fn assert_new_meta_parent(conn: &Connection, parent_meta_id: i64) -> Result<(), TreeErr> {
    let ty = match fetch_type(conn, parent_meta_id)? {
        None => return Err(http(404, "Parent category was not found", "parent_not_found")),
        Some(t) => t,
    };
    if ty.as_deref() != Some("array") {
        return Err(http(400, "Parent must be a tag category", "parent_not_array"));
    }
    if !meta_has_child_categories(conn, parent_meta_id)? {
        assert_meta_can_become_group(conn, parent_meta_id)?;
    }
    let parent_by_id = load_parent_map(conn)?;
    if node_depth(parent_meta_id, &parent_by_id) + 1 > MAX_META_TREE_DEPTH {
        return Err(http(
            400,
            &format!("Category tree cannot be deeper than {MAX_META_TREE_DEPTH} levels"),
            "max_depth",
        ));
    }
    Ok(())
}

/// `assertMetaIsTagLeaf(tx, metaId, message)`: the target meta must exist, be a
/// tag category (type `array`), and not already be a group (no child categories).
/// Used by tag create/duplicate so tags only land in leaf categories.
pub fn assert_meta_is_tag_leaf(
    conn: &Connection,
    meta_id: i64,
    message: &str,
) -> Result<(), TreeErr> {
    let ty = match fetch_type(conn, meta_id)? {
        None => return Err(http(404, "Tag category was not found", "not_found")),
        Some(t) => t,
    };
    if ty.as_deref() != Some("array") {
        return Err(http(
            400,
            "Target must be a tag category (type array)",
            "not_array",
        ));
    }
    if meta_has_child_categories(conn, meta_id)? {
        return Err(http(400, message, "category_is_group"));
    }
    Ok(())
}

/// `assertMetaCanHoldTags(tx, metaId)`: wrapper over `assertMetaIsTagLeaf` with
/// the tag-create message.
pub fn assert_meta_can_hold_tags(conn: &Connection, meta_id: i64) -> Result<(), TreeErr> {
    assert_meta_is_tag_leaf(conn, meta_id, "Parent tag categories cannot hold tags")
}

/// `assertValidMetaParent(tx, metaId, parentMetaId)`: validate re-parenting
/// `metaId` under `parentMetaId` (None = detach to the root).
fn assert_valid_meta_parent(
    conn: &Connection,
    meta_id: i64,
    parent_meta_id: Option<i64>,
) -> Result<(), TreeErr> {
    let ty = match fetch_type(conn, meta_id)? {
        None => return Err(http(404, "Tag category was not found", "not_found")),
        Some(t) => t,
    };
    if ty.as_deref() != Some("array") {
        // Non-categories may only be detached (parent == null).
        if parent_meta_id.is_none() {
            return Ok(());
        }
        return Err(http(400, "Only tag categories can be nested", "not_array"));
    }
    let parent_meta_id = match parent_meta_id {
        None => return Ok(()),
        Some(p) => p,
    };
    let parent_ty = match fetch_type(conn, parent_meta_id)? {
        None => return Err(http(404, "Parent category was not found", "parent_not_found")),
        Some(t) => t,
    };
    if parent_ty.as_deref() != Some("array") {
        return Err(http(400, "Parent must be a tag category", "parent_not_array"));
    }
    let parent_by_id = load_parent_map(conn)?;
    if would_create_cycle(meta_id, Some(parent_meta_id), &parent_by_id) {
        return Err(http(
            400,
            "Cannot nest a category under its descendant",
            "cycle",
        ));
    }
    if !meta_has_child_categories(conn, parent_meta_id)? {
        assert_meta_can_become_group(conn, parent_meta_id)?;
    }
    let mut next_map = parent_by_id.clone();
    next_map.insert(meta_id, Some(parent_meta_id));
    let children = build_children_map(&next_map);
    if node_depth(meta_id, &next_map) + subtree_height(meta_id, &children) > MAX_META_TREE_DEPTH {
        return Err(http(
            400,
            &format!("Category tree cannot be deeper than {MAX_META_TREE_DEPTH} levels"),
            "max_depth",
        ));
    }
    Ok(())
}

// --- mutations -------------------------------------------------------------

/// `reparentMeta(tx, metaId, parentMetaId)`: validate then set the meta's
/// parent (and bump updatedAt). `parent_raw` is normalized here, as in Node.
pub fn reparent_meta(conn: &Connection, meta_id: i64, parent_raw: &Value) -> Result<(), TreeErr> {
    // asPositiveId(metaId): non-finite or <= 0 -> error.
    if meta_id <= 0 {
        return Err(http_nocode(400, "Category id is required"));
    }
    let next_parent = normalize_parent_id(parent_raw);
    assert_valid_meta_parent(conn, meta_id, next_parent)?;
    let ts = crate::timestamps::now_iso(conn)?;
    conn.execute(
        "UPDATE meta SET parentMetaId = ?1, updatedAt = ?2 WHERE id = ?3",
        rusqlite::params![
            match next_parent {
                Some(p) => SqlValue::Integer(p),
                None => SqlValue::Null,
            },
            ts,
            meta_id,
        ],
    )?;
    Ok(())
}

/// `reparentMetaChildrenTo(tx, sourceIds, nextParentId)`: move every meta whose
/// parent is one of `sourceIds` onto `nextParentId` (used by category merge).
pub fn reparent_meta_children_to(
    conn: &Connection,
    source_ids: &[i64],
    next_parent: Option<i64>,
) -> rusqlite::Result<()> {
    let ids: Vec<i64> = source_ids.iter().copied().filter(|n| *n > 0).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let ts = crate::timestamps::now_iso(conn)?;
    let placeholders: Vec<String> = (0..ids.len()).map(|_| "?".to_string()).collect();
    let sql = format!(
        "UPDATE meta SET parentMetaId = ?, updatedAt = ? WHERE parentMetaId IN ({})",
        placeholders.join(", ")
    );
    let mut params: Vec<SqlValue> = Vec::with_capacity(ids.len() + 2);
    params.push(match next_parent {
        Some(p) => SqlValue::Integer(p),
        None => SqlValue::Null,
    });
    params.push(SqlValue::Text(ts));
    for id in &ids {
        params.push(SqlValue::Integer(*id));
    }
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}
