//! Small helpers reproducing the pieces of zod / JavaScript coercion the ported
//! request schemas rely on (`shared/schemas/coercion.ts` and `z.coerce.*`), so
//! controllers accept and reject the same inputs the Node `validateBody` /
//! `validateQuery` middleware does.

use serde_json::{Map, Value};

/// zod/JS type label used in "Expected X, received Y" messages.
pub fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// JS `Number(string)`: trim; "" -> 0; otherwise a full-string numeric parse
/// (decimal with optional sign/exponent, or 0x/0o/0b radix, or Infinity), else
/// NaN.
pub fn js_string_to_number(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).ok().map(|v| v as f64);
    }
    if let Some(oct) = t.strip_prefix("0o").or_else(|| t.strip_prefix("0O")) {
        return i64::from_str_radix(oct, 8).ok().map(|v| v as f64);
    }
    if let Some(bin) = t.strip_prefix("0b").or_else(|| t.strip_prefix("0B")) {
        return i64::from_str_radix(bin, 2).ok().map(|v| v as f64);
    }
    match t {
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => t.parse::<f64>().ok(),
    }
}

/// `z.coerce.number()` = `z.number().parse(Number(value))`. Reproduce JS
/// `Number(value)` for every JSON type and reject NaN, as `z.number()` does.
/// Numbers pass through unchanged (exact integer preserved); strings parse per
/// `Number(string)`; booleans map to 1/0; `null` is 0. Arrays and objects follow
/// JS `ToNumber`: `Number(value)` first takes `ToString(value)` (an array joins
/// its elements with `,`, a plain object is `"[object Object]"`), then parses
/// that — so `Number([1]) === 1`, `Number([]) === 0`, `Number([1,2])` and
/// `Number({})` are NaN (rejected). Infinity has no JSON representation so it is
/// rejected for this transport.
pub fn coerce_number(v: &Value) -> Option<serde_json::Number> {
    if let Value::Number(num) = v {
        return Some(num.clone());
    }
    let n = js_to_number(v);
    if n.is_nan() {
        return None;
    }
    serde_json::Number::from_f64(n)
}

/// JS `Number(value)` as an `f64` (NaN for the un-coercible cases). Factored out
/// so [`coerce_number`] can special-case `Value::Number` to preserve its exact
/// representation while still handling array/object coercion here.
pub fn js_to_number(v: &Value) -> f64 {
    match v {
        Value::Number(num) => num.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_string_to_number(s).unwrap_or(f64::NAN),
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        // `Number(obj)` = `Number(ToString(obj))`.
        Value::Array(_) | Value::Object(_) => {
            js_string_to_number(&js_to_string_for_number(v)).unwrap_or(f64::NAN)
        }
    }
}

/// `ToString` as JS applies it inside `Number(value)` for a composite: an array
/// is `Array.prototype.join(',')` over its elements, a plain object is the fixed
/// `"[object Object]"`. `join` renders `null`/`undefined` as the empty string.
fn js_to_string_for_number(v: &Value) -> String {
    match v {
        Value::Array(a) => a
            .iter()
            .map(js_element_to_string)
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
        other => js_element_to_string(other),
    }
}

/// `ToString` of one array element as `join` sees it: `null` -> `""`, booleans
/// -> `"true"`/`"false"`, numbers via [`js_number_to_string`], strings verbatim,
/// nested arrays recurse through `join`, plain objects -> `"[object Object]"`.
fn js_element_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(js_element_to_string)
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// JS `String(value)` for a value already known not to be `null`/`undefined`
/// (e.g. after an `x ?? ''` guard): a string is verbatim, a number renders as JS
/// spells it, a boolean is `"true"`/`"false"`, an array joins its elements with
/// `,` (each element via `join` semantics, `null` -> `""`), and a plain object is
/// `"[object Object]"`.
pub fn js_string_non_null(v: &Value) -> String {
    js_to_string_for_number(v)
}

/// JS `Boolean(value)`: numbers are falsy only for 0 and NaN; booleans map to
/// themselves; null/absent are falsy.
pub fn js_boolean(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => match n.as_f64() {
            Some(f) => f != 0.0 && !f.is_nan(),
            None => true,
        },
        Value::String(s) => !s.is_empty(),
        _ => false,
    }
}

/// JS `Number(param)` restricted to an integer row id. Non-numeric (NaN) or a
/// non-integral value -> None; Node binds NaN, which SQLite matches to no row.
pub fn number_id(param: &str) -> Option<i64> {
    let f = js_string_to_number(param)?;
    if f.is_finite() && f.fract() == 0.0 {
        Some(f as i64)
    } else {
        None
    }
}

/// JS `parseInt(param, 10)`: optional leading whitespace and sign, then decimal
/// digits up to the first non-digit. "12abc" -> 12, "abc"/"" -> None.
pub fn parse_int_id(param: &str) -> Option<i64> {
    let t = param.trim_start();
    let bytes = t.as_bytes();
    let mut i = 0usize;
    let mut sign: i64 = 1;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        if bytes[i] == b'-' {
            sign = -1;
        }
        i += 1;
    }
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return None;
    }
    t[start..i].parse::<i64>().ok().map(|v| sign * v)
}

/// `coercedBooleanSchema` (`shared/schemas/coercion.ts`): accepts boolean,
/// number, null, or the strings "0"/"1"/"true"/"false"/"TRUE"/"FALSE", and maps
/// to `value === true || 1 || "1" || "true" || "TRUE"`. Returns None for any
/// other value (a zod union failure).
pub fn coerce_boolean(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => Some(n.as_f64() == Some(1.0)),
        Value::Null => Some(false),
        Value::String(s) => match s.as_str() {
            "1" | "true" | "TRUE" => Some(true),
            "0" | "false" | "FALSE" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// `String(id)` for a filename / object key. A string id is used verbatim; a
/// number is rendered like JS `String(n)` — an integral value as a plain integer
/// (`5.0` -> `"5"`), which is the only case that can match a real `<id>.jpg`.
/// Non-integral / out-of-range numbers fall back to a decimal rendering; such a
/// name never matches a thumbnail file, so both Node and the Rust port return no
/// entry for it regardless of the exact spelling.
pub fn js_id_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        _ => String::new(),
    }
}

/// JS `String(number)` for the values these endpoints actually form into paths /
/// keys: an integral value in the safe-integer range renders as a plain integer
/// (`5` not `5.0`), anything else via Rust's shortest `f64` formatting. NaN and
/// infinities render as JS spells them (never reached for a valid path segment).
pub fn js_number_to_string(f: f64) -> String {
    if f.is_nan() {
        return "NaN".to_string();
    }
    if f.is_infinite() {
        return if f > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
        return (f as i64).to_string();
    }
    f.to_string()
}

/// Node `path.extname` for a single filename (win32 semantics: both `/` and `\`
/// count as separators, which is harmless for the basenames `readdir` yields).
/// Returns the extension including its leading dot, or "" when there is none —
/// including dotfiles such as `.zip` (whose only dot is the leading one), exactly
/// matching V8/Node so a `extname(name) === '.zip'` filter ports faithfully.
pub fn js_extname(name: &str) -> &str {
    let bytes = name.as_bytes();
    let is_sep = |c: u8| c == b'/' || c == b'\\';
    let mut start_dot: isize = -1;
    let mut start_part: isize = 0;
    let mut end: isize = -1;
    let mut matched_slash = true;
    // 0 = nothing after the dot yet, -1 = a non-dot char followed the dot,
    // 1 = another dot preceded the ext dot (as in a trailing "..").
    let mut pre_dot_state: i32 = 0;
    let mut i: isize = bytes.len() as isize - 1;
    while i >= 0 {
        let code = bytes[i as usize];
        if is_sep(code) {
            if !matched_slash {
                start_part = i + 1;
                break;
            }
            i -= 1;
            continue;
        }
        if end == -1 {
            matched_slash = false;
            end = i + 1;
        }
        if code == b'.' {
            if start_dot == -1 {
                start_dot = i;
            } else if pre_dot_state != 1 {
                pre_dot_state = 1;
            }
        } else if start_dot != -1 {
            pre_dot_state = -1;
        }
        i -= 1;
    }
    if start_dot == -1
        || end == -1
        || pre_dot_state == 0
        || (pre_dot_state == 1 && start_dot == end - 1 && start_dot == start_part + 1)
    {
        return "";
    }
    &name[start_dot as usize..end as usize]
}

/// ECMAScript `Number.prototype.toFixed(2)` for a finite `x >= 0`.
///
/// Backup sizes are formed in Node as `(bytes / 1024 / 1024).toFixed(2)`.
/// `toFixed` rounds to the nearest 1/100 of the EXACT IEEE-754 value of `x`,
/// breaking an exact tie toward the larger `n` (ECMA-262: "if there are two such
/// `n`, pick the larger `n`"). Rust's `format!("{:.2}")` rounds ties to even, so
/// the two diverge on exact ties such as `0.125` (128 KiB) → JS `"0.13"` vs Rust
/// `"0.12"`. This computes `n = round_half_up(x * 100)` on `x`'s exact dyadic
/// value, so it matches V8 byte-for-byte across the whole file-size range.
pub fn js_to_fixed_2(x: f64) -> String {
    debug_assert!(x.is_finite() && x >= 0.0);
    if !(x > 0.0) {
        return "0.00".to_string();
    }
    let bits = x.to_bits();
    let exp_field = ((bits >> 52) & 0x7ff) as i64;
    let frac = bits & 0x000f_ffff_ffff_ffff;
    // x == significand * 2^power, both exact integers.
    let (significand, power): (u128, i64) = if exp_field == 0 {
        (frac as u128, -1074) // subnormal (never reached for a real byte count)
    } else {
        ((frac | 0x0010_0000_0000_0000) as u128, exp_field - 1075)
    };
    // n = round_half_up(x * 100) = round_half_up(significand * 100 * 2^power).
    // significand < 2^53, so `num < 2^60` — comfortably inside u128.
    let num = significand * 100;
    let n: u128 = if power >= 0 {
        // x is a whole number (significand * 2^power with power >= 0); only huge
        // sizes reach here, where `num << power` still fits u128.
        num << (power as u32)
    } else {
        let shift = (-power) as u32;
        if shift >= 128 {
            // den = 2^shift > 2*num (num < 2^60), so it rounds down to 0.
            0
        } else {
            let den = 1u128 << shift;
            let q = num / den;
            let r = num % den;
            // 2*r <= 2^128-2 (r < den <= 2^127), so no overflow; tie rounds up.
            if 2 * r >= den {
                q + 1
            } else {
                q
            }
        }
    };
    format!("{}.{:02}", n / 100, n % 100)
}

#[cfg(test)]
mod to_fixed_tests {
    use super::js_to_fixed_2;

    fn mib(bytes: u64) -> String {
        js_to_fixed_2((bytes as f64 / 1024.0) / 1024.0)
    }

    #[test]
    fn matches_v8_to_fixed_2() {
        assert_eq!(mib(0), "0.00");
        assert_eq!(mib(1024), "0.00"); // 1 KiB -> 0.0009765625
        assert_eq!(mib(131072), "0.13"); // 128 KiB -> 0.125, exact tie rounds up
        assert_eq!(mib(1048576), "1.00"); // 1 MiB
        assert_eq!(mib(1572864), "1.50"); // 1.5 MiB
        assert_eq!(mib(131072 * 3), "0.38"); // 0.375 tie -> up
        assert_eq!(mib(2621440), "2.50"); // 2.5 MiB
        assert_eq!(mib(1234567), "1.18");
        assert_eq!(mib(10485760), "10.00"); // 10 MiB
    }
}

/// ECMAScript "array index" test for an object key. V8 (and the spec's
/// `OrdinaryOwnPropertyKeys`) iterates own string keys that are canonical array
/// indices first, in ascending numeric order, then the remaining string keys in
/// insertion order. A key is an array index iff `ToString(ToUint32(key)) === key`
/// and the value is not `2^32 - 1` — i.e. a canonical decimal uint32 in
/// `0..=4_294_967_294` with no sign, no leading zeros (except `"0"` itself).
/// Returns that numeric value when the key qualifies.
pub fn v8_array_index(key: &str) -> Option<u32> {
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Reject non-canonical forms like "01" (ToString(1) = "1" != "01").
    if key.len() > 1 && key.as_bytes()[0] == b'0' {
        return None;
    }
    match key.parse::<u64>() {
        Ok(n) if n <= 4_294_967_294 => Some(n as u32),
        _ => None,
    }
}

/// Reorder a map the way `JSON.stringify` sees a JS object: canonical
/// integer-index keys first in ascending numeric order, then the rest in their
/// original insertion order. Needed because the Node controllers build plain
/// objects keyed by `String(id)`, so numeric ids are emitted sorted regardless of
/// request order, while serde_json's `preserve_order` keeps pure insertion order.
pub fn order_like_js_object(map: Map<String, Value>) -> Map<String, Value> {
    let mut indexed: Vec<(u32, String, Value)> = Vec::new();
    let mut named: Vec<(String, Value)> = Vec::new();
    for (k, v) in map {
        match v8_array_index(&k) {
            Some(n) => indexed.push((n, k, v)),
            None => named.push((k, v)),
        }
    }
    indexed.sort_by_key(|(n, _, _)| *n); // stable, ascending
    let mut out = Map::new();
    for (_, k, v) in indexed {
        out.insert(k, v);
    }
    for (k, v) in named {
        out.insert(k, v);
    }
    out
}
