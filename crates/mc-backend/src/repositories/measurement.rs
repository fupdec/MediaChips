//! Measurement-unit conversion — a faithful port of the pure helpers in
//! `shared/measurementUnits.ts` and the DB-driven
//! `api/services/measurementUnitChange.ts`.
//!
//! Only the slice the Meta update endpoint needs is ported: normalizing a unit,
//! deciding whether two units convert, parsing a stored value to a number, the
//! length/weight conversions, and `applyMeasurementUnitChange`, which rewrites
//! every stored tag/media value for a meta when its `measurementUnit` changes.

use std::sync::OnceLock;

use regex::Regex;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::{meta, values_in_media, values_in_tags};

const CM_PER_INCH: f64 = 2.54;
const LBS_PER_KG: f64 = 2.2046226218;

const LENGTH_UNITS: &[&str] = &["cm", "in", "ft_in"];
const WEIGHT_UNITS: &[&str] = &["kg", "lbs"];

fn is_measurement_unit(value: &str) -> bool {
    LENGTH_UNITS.contains(&value) || WEIGHT_UNITS.contains(&value)
}

/// `normalizeMeasurementUnit(value)`: null / '' / 'none' -> None; otherwise the
/// value when it is a known unit, else None. Accepts the raw JSON value (a
/// missing field is passed as `None`, i.e. JS `undefined`).
pub fn normalize_measurement_unit(value: Option<&Value>) -> Option<String> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            if s.is_empty() || s == "none" {
                None
            } else if is_measurement_unit(s) {
                Some(s.clone())
            } else {
                None
            }
        }
        // A non-string, non-null value is never a known unit.
        Some(_) => None,
    }
}

/// `getMeasurementKind(unit)`: weight units are 'weight', everything else 'length'.
fn is_weight(unit: &str) -> bool {
    WEIGHT_UNITS.contains(&unit)
}

/// `canConvertMeasurementUnits(from, to)`: both set and the same kind.
pub fn can_convert(from: &str, to: &str) -> bool {
    is_weight(from) == is_weight(to)
}

fn feet_inches_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^(\d+)\s*['\x{2032}]\s*(\d+(?:\.\d+)?)\s*(?:[\x{0022}\x{2033}]|in)?$").unwrap())
}

fn number_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"-?\d+(?:\.\d+)?").unwrap())
}

/// `parseMeasurementNumber(value)`: null/'' -> None; a `feet'inches"` string ->
/// total inches; otherwise the first numeric substring; non-finite -> None.
/// For ft_in, a plain number is treated as total inches by the callers.
fn parse_measurement_number(value: &Value) -> Option<f64> {
    let text = match value {
        Value::Null => return None,
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => {
            // String(true)/String(false) — neither matches a number pattern.
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        _ => return None,
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(caps) = feet_inches_re().captures(text) {
        let feet: f64 = caps[1].parse().ok()?;
        let inches: f64 = caps[2].parse().ok()?;
        if !feet.is_finite() || !inches.is_finite() {
            return None;
        }
        return Some(feet * 12.0 + inches);
    }
    let m = number_re().find(text)?;
    let num: f64 = m.as_str().parse().ok()?;
    if num.is_finite() {
        Some(num)
    } else {
        None
    }
}

fn to_canonical_cm(value: f64, unit: &str) -> f64 {
    match unit {
        "cm" => value,
        "in" => value * CM_PER_INCH,
        "ft_in" => value * CM_PER_INCH,
        _ => value,
    }
}

fn from_canonical_cm(cm: f64, unit: &str) -> String {
    match unit {
        "cm" => format!("{}", cm.round() as i64),
        "in" => format!("{}", (cm / CM_PER_INCH).round() as i64),
        "ft_in" => {
            let total_inches = (cm / CM_PER_INCH).round() as i64;
            let mut feet = total_inches.div_euclid(12);
            let mut inches = total_inches.rem_euclid(12);
            if inches == 12 {
                feet += 1;
                inches = 0;
            }
            format!("{feet}'{inches}\"")
        }
        _ => format!("{}", cm.round() as i64),
    }
}

fn to_canonical_kg(value: f64, unit: &str) -> f64 {
    if unit == "kg" {
        value
    } else {
        value / LBS_PER_KG
    }
}

fn from_canonical_kg(kg: f64, unit: &str) -> String {
    if unit == "kg" {
        format!("{}", kg.round() as i64)
    } else {
        format!("{}", (kg * LBS_PER_KG).round() as i64)
    }
}

/// `convertMeasurementValue(value, fromUnit, toUnit)`: convert a stored value
/// between units of one kind, returning the new stored string, or None when the
/// units are incompatible or the value has no parseable number.
pub fn convert_measurement_value(value: &Value, from_unit: &str, to_unit: &str) -> Option<String> {
    if !can_convert(from_unit, to_unit) {
        return None;
    }
    let num = parse_measurement_number(value)?;
    if !is_weight(from_unit) {
        let cm = to_canonical_cm(num, from_unit);
        Some(from_canonical_cm(cm, to_unit))
    } else {
        let kg = to_canonical_kg(num, from_unit);
        Some(from_canonical_kg(kg, to_unit))
    }
}

/// `applyMeasurementUnitChange(db, metaId, nextUnitRaw)`: when the meta's
/// current unit and the requested unit are both set, differ, and share a kind,
/// rewrite every stored tag/media value; returns
/// `{ converted, skipped, fromUnit, toUnit }` (field order preserved).
pub fn apply_measurement_unit_change(
    conn: &Connection,
    meta_id: i64,
    next_unit_raw: Option<&Value>,
) -> rusqlite::Result<Value> {
    let current = meta::find_by_id(conn, meta_id)?;
    let from_unit = normalize_measurement_unit(
        current.as_ref().and_then(|m| m.get("measurementUnit")),
    );
    let to_unit = normalize_measurement_unit(next_unit_raw);

    let mut converted: i64 = 0;
    let mut skipped: i64 = 0;

    if let (Some(from), Some(to)) = (from_unit.as_ref(), to_unit.as_ref()) {
        if from != to && can_convert(from, to) {
            // valuesInTags rows for this meta.
            if let Value::Array(rows) = values_in_tags::find_all_by_meta_id(conn, meta_id)? {
                for row in rows {
                    let value = row.get("value").cloned().unwrap_or(Value::Null);
                    match convert_measurement_value(&value, from, to) {
                        None => skipped += 1,
                        Some(next) => {
                            let tag_id = row.get("tagId").and_then(Value::as_i64).unwrap_or(0);
                            values_in_tags::update_value(
                                conn,
                                tag_id,
                                meta_id,
                                &Value::String(next),
                            )?;
                            converted += 1;
                        }
                    }
                }
            }
            // valuesInMedia rows for this meta.
            if let Value::Array(rows) = values_in_media::find_all_by_meta_id(conn, meta_id)? {
                for row in rows {
                    let value = row.get("value").cloned().unwrap_or(Value::Null);
                    match convert_measurement_value(&value, from, to) {
                        None => skipped += 1,
                        Some(next) => {
                            let media_id = row.get("mediaId").and_then(Value::as_i64).unwrap_or(0);
                            values_in_media::update_value(
                                conn,
                                media_id,
                                meta_id,
                                &Value::String(next),
                            )?;
                            converted += 1;
                        }
                    }
                }
            }
        }
    }

    let mut obj = Map::new();
    obj.insert("converted".into(), Value::from(converted));
    obj.insert("skipped".into(), Value::from(skipped));
    obj.insert(
        "fromUnit".into(),
        from_unit.map(Value::String).unwrap_or(Value::Null),
    );
    obj.insert(
        "toUnit".into(),
        to_unit.map(Value::String).unwrap_or(Value::Null),
    );
    Ok(Value::Object(obj))
}
