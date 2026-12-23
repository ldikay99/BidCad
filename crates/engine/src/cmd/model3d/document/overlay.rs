//! A change over what an object already is: fields that say the same thing another way take each
//! other's place, and numbers that only differ by how they were rounded stay as they were.

use serde_json::{Map, Value, json};

use super::super::measure::Unit;
use super::entry::Entry;
use super::fields::{F, Kind};
use super::{AT, OLD};

/// Fields that displace others: when one of the first is given, the second go.
type Rule = (&'static [&'static str], &'static [&'static str]);

fn rules(k: &Kind) -> &'static [Rule] {
    match k.list {
        "furniture" => &[
            (&["at"], &["around", "count", "gap", "center"]),
            (&["center"], &["at", "around", "count", "gap"]),
            (&["wall"], &["at", "center", "facing", "around", "count", "gap"]),
            (&["around"], &["at", "center", "facing", "above"]),
            (&["on"], &["at", "center", "facing", "above", "around", "count", "gap"]),
        ],
        "texts" => &[(&["wall"], &["at", "facing", "radius"])],
        "rooms" => &[(&["at"], &["outline", "holes"]), (&["outline"], &["at", "holes"])],
        "roofs" => &[(&["over"], &["outline"]), (&["outline"], &["over"])],
        "lights" => &[(&["temperature"], &["lightColor"]), (&["lightColor"], &["temperature"])],
        "cameras" => &[(&["fov"], &["lens"]), (&["lens"], &["fov"])],
        "columns" => &[(&["diameter"], &["width", "depth"]), (&["width", "depth"], &["diameter"])],
        "services" => &[(&["diameter"], &["width", "height"]), (&["width", "height"], &["diameter"])],
        "buildings" => &[(&["floors"], &["tiers"]), (&["height"], &["tiers", "floors"]), (&["tiers"], &["floors"])],
        "doors" | "windows" | "openings" => &[
            (&["at"], &["middle", "offset"]),
            (&["middle"], &["at", "offset"]),
            (&["offset"], &["at", "middle"]),
            (&["toward"], &["swing", "hinge"]),
        ],
        _ => &[],
    }
}

/// `new`, or `old` when they are the same within the rounding of the document.
fn settled(old: Option<&Value>, new: &Value, tol: f64) -> Value {
    fn same(a: &Value, b: &Value, tol: f64, depth: usize) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| (a - b).abs() <= tol),
            (Value::Array(a), Value::Array(b)) if depth < 4 => {
                // A bulge of zero may be left out.
                let zero = |v: &[Value]| v.iter().all(|v| v.as_f64() == Some(0.0));
                let n = a.len().min(b.len());
                a.iter().zip(b).all(|(a, b)| same(a, b, tol, depth + 1)) && a.get(n..).is_some_and(zero) && b.get(n..).is_some_and(zero)
            }
            _ => a == b,
        }
    }
    match old {
        Some(o) if same(o, new, tol, 0) => o.clone(),
        _ => new.clone(),
    }
}

/// `patch` over `old`.
pub fn overlay(k: &Kind, old: &Entry, patch: &Entry, u: &Unit) -> Entry {
    let mut out = old.clone();
    let given = |key: &str| patch.get(key).is_some_and(|v| !v.is_null());
    for (when, gone) in rules(k) {
        if when.iter().any(|w| given(w)) {
            for g in *gone {
                out.remove(*g);
            }
        }
    }
    if k.list == "rooms" && (given("at") || given("outline")) {
        // The parts follow the room again.
        for part in ["floor", "ceiling"] {
            if let Some(o) = out.get_mut(part).and_then(Value::as_object_mut) {
                o.remove("outline");
                o.remove("holes");
            }
        }
    }
    for f in k.all() {
        let Some(v) = patch.get(f.key) else { continue };
        if v.is_null() {
            out.remove(f.key);
            continue;
        }
        let was = old.get(f.key);
        let v = match f.form {
            // Entries without a name of their own only make sense together.
            F::List(kind) if kind.field("id").is_none() => {
                let list = v.as_array().into_iter().flatten().filter_map(Value::as_object).map(|o| Value::Object(clean(o))).collect();
                out.insert(f.key.into(), Value::Array(list));
                continue;
            }
            F::List(kind) => {
                let list = merged(kind, was.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default(), v, u);
                out.insert(f.key.into(), list);
                continue;
            }
            F::Part(kind) => match (was.and_then(Value::as_object), v) {
                (Some(o), Value::Object(p)) => Value::Object(overlay(kind, o, p, u)),
                (Some(o), Value::Bool(true)) => Value::Object(o.clone()),
                (None, Value::Bool(true)) => json!({}),
                _ => v.clone(),
            },
            F::Texts | F::Numbers => {
                let mut o = was.and_then(Value::as_object).cloned().unwrap_or_default();
                super::super::edit::merge_map(&mut o, v);
                Value::Object(o)
            }
            F::Len | F::Size | F::Point | F::Point3 | F::Vertices | F::Points3 | F::Holes => settled(was, v, u.noise()),
            F::Num | F::Angle | F::Facing => settled(was, v, 2e-6),
            _ => v.clone(),
        };
        out.insert(f.key.into(), v);
    }
    out
}

/// Openings of a wall: one with the id of another changes it, the others are new.
fn merged(kind: &Kind, old: &[Value], new: &Value, u: &Unit) -> Value {
    let mut used = vec![false; old.len()];
    let mut out = Vec::new();
    for n in new.as_array().into_iter().flatten().filter_map(Value::as_object) {
        let id = n.get("id").and_then(Value::as_str).filter(|t| !t.is_empty());
        let found = id.and_then(|id| {
            let of = |v: &Value| v.get("id").and_then(Value::as_str).is_some_and(|t| t.eq_ignore_ascii_case(id));
            old.iter().zip(&used).position(|(v, u)| !*u && of(v))
        });
        let o = match found.and_then(|i| Some((i, old.get(i)?.as_object()?))) {
            Some((i, o)) => {
                if let Some(u) = used.get_mut(i) {
                    *u = true;
                }
                let mut m = overlay(kind, o, n, u);
                m.remove(OLD);
                m.extend(n.get(AT).map(|v| (AT.to_string(), v.clone())));
                m
            }
            None => clean(n),
        };
        out.push(Value::Object(o));
    }
    out.extend(old.iter().zip(&used).filter(|(_, u)| !**u).map(|(v, _)| v.clone()));
    Value::Array(out)
}

/// Without the fields that are `null`.
pub fn clean(e: &Entry) -> Entry {
    let mut out: Entry = Map::new();
    for (k, v) in e.iter().filter(|(_, v)| !v.is_null()) {
        let v = match v {
            Value::Object(o) => Value::Object(clean(o)),
            Value::Array(a) => Value::Array(
                a.iter().filter(|v| !v.is_null()).map(|v| v.as_object().map_or_else(|| v.clone(), |o| Value::Object(clean(o)))).collect(),
            ),
            v => v.clone(),
        };
        out.insert(k.clone(), v);
    }
    out
}

/// The openings of an entry marked as the ones the wall already had.
pub fn mark_old(e: &mut Entry) {
    for list in ["doors", "windows", "openings"] {
        for o in e.get_mut(list).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            o.insert(OLD.into(), json!(true));
            o.insert(AT.into(), json!(list));
        }
    }
}
