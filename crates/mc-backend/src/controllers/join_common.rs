//! Validation helpers shared by the join-table controllers (PinnedMeta,
//! MetaInMediaType), whose request schemas share the same shape: required
//! `z.coerce.number()` ids, an optional `order` query id, and a nested
//! `{ order, scraper, show }` data object.

use serde_json::{Map, Value};

use crate::validation::{coerce_boolean, coerce_number, type_name};

pub type Issues = Vec<(String, String)>;

/// `z.coerce.number()` (required): an absent key coerces `undefined` -> NaN and
/// is rejected; a present value (null -> 0) is coerced and only NaN is rejected.
pub fn required_coerced(
    obj: &mut Map<String, Value>,
    key: &str,
    issues: &mut Issues,
) -> Option<serde_json::Number> {
    match obj.remove(key) {
        None => {
            issues.push((key.into(), "Expected number, received nan".into()));
            None
        }
        Some(v) => match coerce_number(&v) {
            Some(n) => Some(n),
            None => {
                issues.push((key.into(), "Expected number, received nan".into()));
                None
            }
        },
    }
}

/// A validated JSON number as an i64 (ids are integral in practice).
pub fn num_to_i64(n: &serde_json::Number) -> i64 {
    if let Some(i) = n.as_i64() {
        i
    } else {
        n.as_f64().map(|f| f as i64).unwrap_or(0)
    }
}

/// `coercedId.optional()` then `parseOptionalInt`: coerce a present query id,
/// reject NaN; absent -> None.
pub fn coerce_opt_id(raw: Option<&str>, key: &str) -> Result<Option<i64>, Issues> {
    match raw {
        None => Ok(None),
        Some(s) => match coerce_number(&Value::String(s.to_string())) {
            Some(n) => Ok(Some(num_to_i64(&n))),
            None => Err(vec![(key.into(), "Expected number, received nan".into())]),
        },
    }
}

/// Validate the nested `data` object of the order/assignment update schemas:
/// `{ order: optionalNullableCoerced, scraper: string|null optional, show:
/// coercedBoolean optional }.passthrough()`. Issue paths are prefixed with
/// `data.`.
pub fn validate_order_data(mut d: Map<String, Value>, issues: &mut Issues) -> Map<String, Value> {
    let mut out: Map<String, Value> = Map::new();
    // Nested field order: order, scraper, show.
    if let Some(v) = d.remove("order") {
        if !v.is_null() {
            match coerce_number(&v) {
                Some(n) => {
                    out.insert("order".into(), Value::Number(n));
                }
                None => issues.push(("data.order".into(), "Expected number, received nan".into())),
            }
        }
    }
    if let Some(v) = d.remove("scraper") {
        match v {
            Value::String(_) | Value::Null => {
                out.insert("scraper".into(), v);
            }
            other => issues.push((
                "data.scraper".into(),
                format!("Expected string, received {}", type_name(&other)),
            )),
        }
    }
    if let Some(v) = d.remove("show") {
        match coerce_boolean(&v) {
            Some(b) => {
                out.insert("show".into(), Value::Bool(b));
            }
            None => issues.push(("data.show".into(), "Invalid input".into())),
        }
    }
    for (k, v) in d.into_iter() {
        out.insert(k, v);
    }
    out
}
