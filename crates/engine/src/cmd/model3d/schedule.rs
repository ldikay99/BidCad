//! Schedules and quantities: doors, windows, rooms, furniture, materials and services as rows,
//! ready for a table in the drawing.

use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Handle, Model3d, Opening3d, OpeningKind, Shape3d};
use bidcad_geom::Polyline;
use serde_json::{Value, json};

use super::guide::{self, Guide, Q, guide, number_text};
use super::{catalogue, imperial, per_metre, pick, query};
use crate::cmd::{CommandSpec, bad, find_command, refused, str_param};
use crate::{Result, Session};

const KINDS: [&str; 6] = ["doors", "windows", "rooms", "furniture", "materials", "services"];

/// One schedule: a heading for each column and a value for each cell.
struct Schedule {
    kind: &'static str,
    title: &'static str,
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

/// How quantities are shown: metres in metric drawings, feet in imperial ones.
struct Units {
    /// Drawing units in one unit of length shown.
    length: f64,
    name: &'static str,
}

impl Units {
    fn of(s: &Session) -> Units {
        let u = per_metre(s);
        if imperial(s) { Units { length: u * 0.3048, name: "ft" } } else { Units { length: u, name: "m" } }
    }
    fn round(v: f64) -> Value {
        json!((v * 1000.0).round() / 1000.0)
    }
    fn long(&self, v: f64) -> Value {
        Self::round(v / self.length)
    }
    fn area(&self, v: f64) -> Value {
        Self::round(v / self.length.powi(2))
    }
    fn volume(&self, v: f64) -> Value {
        Self::round(v / self.length.powi(3))
    }
    fn heading(&self, what: &str, power: u8) -> String {
        match power {
            2 => format!("{what} (sq {})", self.name),
            3 => format!("{what} (cu {})", self.name),
            _ => format!("{what} ({})", self.name),
        }
    }
}

fn opening_type(k: OpeningKind) -> &'static str {
    match k {
        OpeningKind::Hole => "Opening",
        OpeningKind::Door => "Single door",
        OpeningKind::DoubleDoor => "Double door",
        OpeningKind::SlidingDoor => "Sliding door",
        OpeningKind::GlassSlider => "Glass sliding door",
        OpeningKind::GarageDoor => "Garage door",
        OpeningKind::Window => "Casement window",
        OpeningKind::SlidingWindow => "Sliding window",
        OpeningKind::AwningWindow => "Awning window",
        OpeningKind::FixedWindow => "Fixed window",
        OpeningKind::SwingDoor => "Swing door, both ways",
        OpeningKind::WallSlidingDoor => "Sliding door on the wall",
        OpeningKind::BypassDoor => "Bypass door",
        OpeningKind::FoldingDoor => "Folding door",
        OpeningKind::AccordionDoor => "Accordion door",
        OpeningKind::PivotDoor => "Pivot door",
        OpeningKind::RollerDoor => "Roller door",
        OpeningKind::Gate => "Gate",
        OpeningKind::TiltTurnWindow => "Tilt and turn window",
        OpeningKind::HopperWindow => "Hopper window",
        OpeningKind::HungWindow => "Hung window",
        OpeningKind::LouvreWindow => "Louvre window",
    }
}

type Objects = [(Handle, Model3d)];

fn openings(list: &Objects, windows: bool) -> Schedule {
    // Sizes to a hundredth of a drawing unit make one type.
    let size = |v: f64| (v * 100.0).round() as i64;
    let mut groups: BTreeMap<(String, &str, i64, i64, i64), usize> = BTreeMap::new();
    let mine = |o: &&Opening3d| match super::check::opening_name(o) {
        "window" => windows,
        "door" | "gate" => !windows,
        _ => false,
    };
    for (_, m) in list {
        if let Shape3d::Wall { openings, .. } = &m.shape {
            for o in openings.iter().filter(mine) {
                *groups.entry((o.mark.clone(), opening_type(o.kind), size(o.width), size(o.height), size(o.sill))).or_default() += 1;
            }
        }
    }
    let back = |v: i64| json!(v as f64 / 100.0);
    let mut columns: Vec<String> = ["Mark", "Type", "Width", "Height"].map(str::to_string).to_vec();
    if windows {
        columns.push("Sill".into());
    }
    columns.push("Count".into());
    let rows = groups
        .into_iter()
        .map(|((mark, kind, w, h, sill), n)| {
            let mut r = vec![json!(mark), json!(kind), back(w), back(h)];
            if windows {
                r.push(back(sill));
            }
            r.push(json!(n));
            r
        })
        .collect();
    Schedule { kind: if windows { "windows" } else { "doors" }, title: if windows { "Window Schedule" } else { "Door Schedule" }, columns, rows }
}

fn rooms(s: &Session, list: &Objects, u: &Units) -> Schedule {
    let levels = s.doc().map(|d| d.scene3d.levels.clone()).unwrap_or_default();
    let mut rows = Vec::new();
    for (_, m) in list.iter().filter(|(_, m)| m.category == Category3d::Floor) {
        let Shape3d::Slab { profile, .. } = &m.shape else { continue };
        let z = m.origin().z;
        let level = levels.iter().rev().find(|l| l.elevation <= z + 1e-6).map(|l| l.name.clone()).unwrap_or_default();
        let around = Polyline { vertices: profile.outer.clone(), closed: true }.len();
        rows.push(vec![json!(m.name), json!(level), u.area(query::face_area(m).unwrap_or(0.0)), u.long(around), json!(m.material)]);
    }
    let columns = vec!["Room".into(), "Level".into(), u.heading("Area", 2), u.heading("Perimeter", 1), "Material".into()];
    Schedule { kind: "rooms", title: "Room Schedule", columns, rows }
}

fn furniture(list: &Objects) -> Schedule {
    let mut groups: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    for (_, m) in list {
        let furnishes =
            matches!(m.category, Category3d::Furniture | Category3d::Fixture | Category3d::Appliance | Category3d::Decoration | Category3d::Lighting);
        if !furnishes || matches!(m.shape, Shape3d::Camera { .. } | Shape3d::Tour { .. }) {
            continue;
        }
        let id = if let Shape3d::Component { id, .. } = &m.shape { id.clone() } else { String::new() };
        *groups.entry((catalogue::category_name(m.category), m.name.clone(), id)).or_default() += 1;
    }
    let rows = groups.into_iter().map(|((c, name, id), n)| vec![json!(name), json!(c), json!(id), json!(n)]).collect();
    Schedule {
        kind: "furniture",
        title: "Furniture and Fixtures",
        columns: ["Name", "Category", "Component", "Count"].map(str::to_string).to_vec(),
        rows,
    }
}

fn by_material(s: &Session, list: &Objects, u: &Units) -> Schedule {
    let mut groups: BTreeMap<(String, String), (usize, f64, f64)> = BTreeMap::new();
    for (_, m) in list {
        if matches!(m.shape, Shape3d::Light { .. } | Shape3d::Camera { .. } | Shape3d::Tour { .. }) {
            continue;
        }
        let g = groups.entry((m.material.clone(), catalogue::category_name(m.category))).or_default();
        g.0 += 1;
        g.1 += query::solid_props(s, m).map_or(0.0, |p| p.volume);
        g.2 += query::face_area(m).unwrap_or(0.0);
    }
    let rows = groups
        .into_iter()
        .map(|((m, c), (n, v, a))| {
            vec![json!(if m.is_empty() { "(layer colour)".to_string() } else { m }), json!(c), json!(n), u.area(a), u.volume(v)]
        })
        .collect();
    let columns = vec!["Material".into(), "Used for".into(), "Objects".into(), u.heading("Area", 2), u.heading("Volume", 3)];
    Schedule { kind: "materials", title: "Material Quantities", columns, rows }
}

fn services(list: &Objects, u: &Units) -> Schedule {
    let mut groups: BTreeMap<(String, String, String), (usize, f64)> = BTreeMap::new();
    for (_, m) in list {
        let Shape3d::Run { size, .. } = &m.shape else { continue };
        let size = if size.y > 0.0 { format!("{} x {}", number_text(size.x), number_text(size.y)) } else { format!("dia. {}", number_text(size.x)) };
        let g = groups.entry((catalogue::category_name(m.category), size, m.material.clone())).or_default();
        g.0 += 1;
        g.1 += query::length_of(m).unwrap_or(0.0);
    }
    let rows = groups.into_iter().map(|((c, size, mat), (n, l))| vec![json!(c), json!(size), json!(mat), json!(n), u.long(l)]).collect();
    let columns = vec!["System".into(), "Size".into(), "Material".into(), "Runs".into(), u.heading("Length", 1)];
    Schedule { kind: "services", title: "Pipes, Ducts and Cables", columns, rows }
}

/// A cell as text of a table.
fn text(v: &Value) -> String {
    v.as_f64().map(number_text).or_else(|| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// Most rows of a table put in the drawing.
const MAX_ROWS: usize = 2000;

fn insert(s: &mut Session, at: bidcad_geom::Vec2, c: &Schedule) -> Result<(Value, f64)> {
    let cmd = "model3d.schedule";
    if c.rows.len() > MAX_ROWS {
        return Err(refused(cmd, format!("That schedule has {} rows: a table takes at most {MAX_ROWS}.", c.rows.len())));
    }
    let mut cells: Vec<Vec<String>> = vec![vec![c.title.to_string()], c.columns.clone()];
    cells.extend(c.rows.iter().map(|r| r.iter().map(text).collect()));
    cells.iter_mut().for_each(|r| r.resize(c.columns.len(), String::new()));
    // Wide enough for the longest text of any column.
    let style = s.doc()?.table_styles.first().map_or(1.0, |t| t.text_height).max(1e-9);
    let longest = cells.iter().skip(1).flatten().map(|t| t.chars().count()).max().unwrap_or(8).clamp(8, 40);
    let (width, height) = (style * longest as f64, style * 2.0);
    let rows = cells.len();
    let spec = find_command("table").ok_or_else(|| refused(cmd, "Tables cannot be made here."))?;
    let p = json!({ "at": [at.x, at.y], "rows": rows, "cols": c.columns.len(), "cells": cells, "title": true, "header": true, "colWidth": width, "rowHeight": height });
    let r = (spec.run)(s, &p)?;
    Ok((r.get("handle").cloned().unwrap_or(r), height * rows as f64))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.schedule";
    let kind = str_param(p, "kind").unwrap_or("all").trim().to_ascii_lowercase();
    let wanted: Vec<&str> = if kind == "all" { KINDS.to_vec() } else { KINDS.iter().copied().filter(|k| *k == kind).collect() };
    if wanted.is_empty() {
        return Err(bad(cmd, format!("`kind` must be one of: {}, all", KINDS.join(", "))));
    }
    let at = pick(cmd, p, "insert")?;
    let list = if p.get("handles").is_some() { super::models(cmd, s, p)? } else { super::visible(s) };
    let u = Units::of(s);
    let mut all = Vec::new();
    for k in wanted {
        let c = match k {
            "doors" => openings(&list, false),
            "windows" => openings(&list, true),
            "rooms" => rooms(s, &list, &u),
            "furniture" => furniture(&list),
            "materials" => by_material(s, &list, &u),
            _ => services(&list, &u),
        };
        // Asked for by name: also when it is empty.
        if kind != "all" || !c.rows.is_empty() {
            all.push(c);
        }
    }
    let mut tables = Vec::new();
    if let Some(at) = at {
        if all.iter().all(|c| c.rows.is_empty()) {
            return Err(refused(cmd, "There is nothing to put in the schedule yet: draw the objects it lists first."));
        }
        let mut y = at.y;
        for c in &all {
            let (h, tall) = insert(s, bidcad_geom::Vec2::new(at.x, y), c)?;
            tables.push(h);
            y -= tall * 1.2;
        }
    }
    let count: usize = all.iter().map(|c| c.rows.len()).sum();
    let out: Vec<Value> = all.iter().map(|c| json!({ "kind": c.kind, "title": c.title, "columns": c.columns, "rows": c.rows })).collect();
    let mut r = json!({ "schedules": out, "tables": tables, "message": format!("{count} rows.") });
    // One kind: its rows at hand.
    if let ([only], Some(o)) = (all.as_slice(), r.as_object_mut()) {
        o.insert("columns".into(), json!(only.columns));
        o.insert("rows".into(), json!(only.rows));
    }
    Ok(r)
}

const SCHEDULE: Guide = guide(
    "model3d.schedule",
    &[
        Q::Choice {
            key: "kind",
            msg: "What to list?",
            options: &[
                ("Doors", "doors"),
                ("Windows", "windows"),
                ("Rooms", "rooms"),
                ("Furniture", "furniture"),
                ("Materials", "materials"),
                ("Services", "services"),
                ("All", "all"),
            ],
        },
        guide::point("insert", "Specify where to put the table"),
    ],
);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("model3d.schedule", "Schedule", run)
            .menu(&["3D", "Building", "Schedule"])
            .params("{kind? (doors|windows|rooms|furniture|materials|services|all), handles? (else everything visible), insert?: [x, y] (put it in the drawing as a table)} → {schedules: [{kind, title, columns, rows}], tables, columns?, rows?}")
            .interactive(|_| guide::run(&SCHEDULE)),
    ]
}
