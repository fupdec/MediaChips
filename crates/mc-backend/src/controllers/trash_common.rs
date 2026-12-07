//! Validation shared by the Playlist and SavedFilter trash endpoints, which
//! both use `MediaTrashIdsRequestSchema` (`shared/schemas/requests.ts`) for
//! their `trash/restore` and `trash/purge` bodies.

use serde_json::Value;

use crate::controllers::join_common::Issues;
use crate::validation::{js_string_to_number, type_name};

/// `MediaTrashIdsRequestSchema`:
/// `z.object({ ids: z.array(z.union([z.number(), z.string()])).min(1) }).passthrough()`.
/// Returns the validated `ids` elements (untransformed, as the union leaves
/// them), or the zod-shaped validation issues.
pub fn validate_trash_ids(body: Value) -> Result<Vec<Value>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("ids") {
        None => Err(vec![("ids".into(), "Required".into())]),
        Some(Value::Array(arr)) => {
            if arr.is_empty() {
                return Err(vec![(
                    "ids".into(),
                    "Array must contain at least 1 element(s)".into(),
                )]);
            }
            let mut issues: Issues = Vec::new();
            for (i, el) in arr.iter().enumerate() {
                if !matches!(el, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("ids.{i}"), "Invalid input".into()));
                }
            }
            if issues.is_empty() {
                Ok(arr.clone())
            } else {
                Err(issues)
            }
        }
        Some(other) => Err(vec![(
            "ids".into(),
            format!("Expected array, received {}", type_name(other)),
        )]),
    }
}

/// `ids.map(Number).filter(Number.isFinite(n) && n > 0)` reduced to usable
/// integer ids. A finite positive non-integer `Number` matches no row, so
/// dropping it is equivalent for both the DB effect and the returned id list
/// (that list only ever contains ids that existed in trash as integers).
pub fn usable_ids(ids: &[Value]) -> Vec<i64> {
    ids.iter()
        .filter_map(|v| {
            let n = match v {
                Value::Number(num) => num.as_f64(),
                Value::String(s) => js_string_to_number(s),
                _ => None,
            }?;
            if n.is_finite() && n > 0.0 && n.fract() == 0.0 {
                Some(n as i64)
            } else {
                None
            }
        })
        .collect()
}
