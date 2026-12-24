//! From the JSON of a document to its entries, checked one by one and in the order they are made.

use crate::order::Arrange as _;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use super::super::measure::{Unit, closest};
use super::AT;
use super::entry::Entry;
use super::fields::{self, Kind, Note, Reader, join};
use crate::Result;
use crate::cmd::{bad, refused};

const CMD: &str = "model3d.apply";
/// Parameters that are about the command, not about the building.
const CONTROL: [&str; 4] = ["document", "dryRun", "allOrNone", "advice"];
/// Everything a document may have at its top.
pub fn parts() -> Vec<&'static str> {
    let mut v = vec!["units", "levels", "pictures", "materials"];
    v.extend(fields::KINDS.iter().map(|k| k.list));
    v.extend(["roof", "objects", "sun", "site", "render", "remove"]);
    v
}

pub struct Item {
    pub kind: &'static Kind,
    pub path: String,
    pub entry: Entry,
}

pub fn text<'e>(e: &'e Entry, key: &str) -> Option<&'e str> {
    e.get(key).and_then(Value::as_str).filter(|t| !t.is_empty())
}

/// Entries in an order that makes first what others refer to.
pub fn ordered(items: Vec<Item>) -> Vec<Item> {
    let ids: BTreeMap<String, usize> = items.iter().enumerate().filter_map(|(i, x)| Some((text(&x.entry, "id")?.to_lowercase(), i))).collect();
    let next = |i: usize| {
        let e = &items.get(i)?.entry;
        ids.get(&text(e, "around").or_else(|| text(e, "on"))?.to_lowercase()).copied()
    };
    let rank: Vec<usize> = (0..items.len())
        .map(|i| {
            let (mut at, mut n) = (i, 0);
            while let Some(j) = next(at).filter(|_| n < 16) {
                (at, n) = (j, n + 1);
            }
            n
        })
        .collect();
    let mut v: Vec<(usize, Item)> = rank.into_iter().zip(items).collect();
    v.arrange_by_key(|(r, _)| *r);
    v.into_iter().map(|(_, x)| x).collect()
}

/// Lamps of the library are furniture that shines.
fn as_lamp(r: &mut Reader, path: &str, mut e: Entry) -> Option<Entry> {
    let mut params = Map::new();
    for key in ["kind", "target", "lightColor", "angle", "blend"] {
        if e.remove(key).is_some_and(|v| !v.is_null()) {
            r.problems.push(Note::new(
                join(path, key),
                format!("A lamp of the library has no `{key}`."),
                "Leave out `component` for a light with this field.",
            ));
            return None;
        }
    }
    for key in ["power", "temperature"] {
        if let Some(v) = e.remove(key) {
            params.insert(key.into(), v);
        }
    }
    if !params.is_empty() {
        e.insert("params".into(), Value::Object(params));
    }
    if let Some(at) = e.remove("at") {
        if let Some(z) = at.get(2).filter(|z| z.is_number()) {
            e.insert("above".into(), z.clone());
        }
        e.insert("center".into(), json!([at.get(0), at.get(1)]));
    }
    Some(e)
}

pub struct Parsed {
    pub levels: Vec<(String, Entry)>,
    pub items: Vec<Item>,
    pub settings: Vec<(&'static Kind, Entry)>,
    pub problems: Vec<Note>,
}

pub fn parse(doc: &Map<String, Value>, unit: Unit, materials: &dyn Fn(&str) -> bool, lamp: &dyn Fn(&str) -> bool) -> Parsed {
    let mut r = Reader { unit, materials, problems: Vec::new() };
    let known = parts();
    for k in doc.keys().filter(|k| !known.contains(&k.as_str())) {
        let near = closest(k, known.iter().copied()).map(|n| format!("Did you mean `{n}`? "));
        r.problems.push(Note::new(
            k.clone(),
            format!("A document has no `{k}`."),
            format!("{}It may have {}.", near.unwrap_or_default(), known.join(", ")),
        ));
    }
    let list = |r: &mut Reader, key: &str| -> Vec<(String, Value)> {
        match doc.get(key) {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a.iter().enumerate().map(|(i, v)| (format!("{key}[{i}]"), v.clone())).collect(),
            // One entry does not need a list.
            Some(v @ Value::Object(_)) => vec![(key.to_string(), v.clone())],
            Some(_) => {
                r.problems.push(Note::new(
                    key,
                    format!("`{key}` must be a list."),
                    format!("For example \"{key}\": [...]; model3d.help shows entries."),
                ));
                Vec::new()
            }
        }
    };
    let mut levels = Vec::new();
    for (path, v) in list(&mut r, "levels") {
        levels.extend(r.entry(&fields::LEVELS, &v, &path).map(|e| (path, e)));
    }
    let mut items = Vec::new();
    for kind in fields::KINDS {
        let mut entries = list(&mut r, kind.list);
        if kind.list == "roofs" {
            entries.extend(list(&mut r, "roof"));
        }
        let mut seen = BTreeSet::new();
        for (path, v) in entries {
            let Some(mut e) = r.entry(kind, &v, &path) else { continue };
            // Marks of openings may repeat: they are names of types too.
            if let Some(id) = text(&e, "id")
                && !matches!(kind.list, "doors" | "windows" | "openings")
                && !seen.insert(id.to_lowercase())
            {
                let m = format!("Two entries have the id \"{id}\": only the first was used.");
                r.problems.push(Note::new(join(&path, "id"), m, "Give each entry its own id."));
                continue;
            }
            for l in ["doors", "windows", "openings"] {
                for (i, o) in e.get_mut(l).and_then(Value::as_array_mut).into_iter().flatten().enumerate() {
                    if let Some(o) = o.as_object_mut() {
                        o.insert(AT.into(), json!(format!("{l}[{i}]")));
                    }
                }
            }
            if kind.list == "lights" && (text(&e, "component").is_some() || text(&e, "id").is_some_and(lamp)) {
                let Some(e) = as_lamp(&mut r, &path, e) else { continue };
                items.push(Item { kind: &fields::FURNITURE, path, entry: e });
                continue;
            }
            items.push(Item { kind, path, entry: e });
        }
    }
    let mut settings = Vec::new();
    for k in [&fields::SUN, &fields::SITE, &fields::RENDER] {
        if let Some(v) = doc.get(k.list).filter(|v| !v.is_null()) {
            // `"sun": false` turns it off.
            let v = if k.list == "sun" && v.is_boolean() { json!({ "on": v }) } else { v.clone() };
            settings.extend(r.entry(k, &v, k.list).map(|e| (k, e)));
        }
    }
    Parsed { levels, items, settings, problems: r.problems }
}

/// The document of the parameters, and whether it came as text.
pub fn document(p: &Value) -> Result<Map<String, Value>> {
    let d = match p.get("document") {
        None | Some(Value::Null) => {
            let mut o = p.as_object().cloned().unwrap_or_default();
            o.retain(|k, _| !CONTROL.contains(&k.as_str()));
            Value::Object(o)
        }
        Some(Value::String(t)) => serde_json::from_str(t).map_err(|e| {
            bad(CMD, format!("`document` is not valid JSON at line {}, column {}. Check commas, quotes and brackets there.", e.line(), e.column()))
        })?,
        Some(v) => v.clone(),
    };
    match d {
        Value::Object(o) if !o.is_empty() => Ok(o),
        Value::Object(_) => {
            Err(refused(CMD, format!("The document is empty: describe the building with {}. model3d.help explains each one.", parts().join(", "))))
        }
        _ => Err(bad(CMD, "`document` must be a JSON object, or its text")),
    }
}
