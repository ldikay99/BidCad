//! MODEL3D.VIEWS: ordinary 2D drawings of the 3D model. Plans at a cut height, ceiling plans,
//! elevations, sections and axonometric views, drawn beside the model on layers of their own,
//! and on a sheet at a scale when asked for. Every view is a group with a name; drawing it again
//! puts the new one where the old one was.

use std::collections::BTreeSet;
use std::sync::Arc;

use bidcad_color::{Color, Rgb};
use bidcad_doc::{
    Block, Category3d, Common, Entity, EntityKind, Group, Handle, Hatch, HatchLoop, Insert, Layer, Level3d, Line, Lineweight, Scene3d, Space, Text,
};
use bidcad_geom::{Bounds2, PolyVertex, Vec2, Vec3};
use bidcad_scene::hidden_line::{CutArea, LineKind, ViewLine, ViewSpec, hidden_line};
use bidcad_scene::{BuildOptions, MeshPart, Scene, SceneMesh};
use serde_json::{Map, Value, json};

use super::guide::{self, Guide, Q, guide, point, point_from};
use super::{base_level, catalogue, current_level, flag, length, size_opt, storey};
use crate::cmd::{CommandSpec, bad, blocks, groups, point_value, refused, str_param};
use crate::{Result, Session};

mod plain;
use plain::Plain;

const CMD: &str = "model3d.views";
const KINDS: [&str; 10] = ["plan", "ceiling", "north", "south", "east", "west", "section", "axonometric", "elevations", "all"];
const CORNERS: [&str; 4] = ["southeast", "southwest", "northeast", "northwest"];
/// Most objects of one call.
const MAX_OBJECTS: usize = 400_000;
/// Scale of a drawing that is not told its own, 1 to so many.
const USUAL: f64 = 50.0;
/// Scales of a sheet, 1 to so many.
const METRIC: [f64; 16] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 250.0, 500.0, 1000.0, 2000.0];
const IMPERIAL: [f64; 15] = [1.0, 2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0, 192.0, 384.0, 768.0];

const CUT: &str = "3D-View-Cut";
const LINES: &str = "3D-View-Lines";
const HIDDEN: &str = "3D-View-Hidden";
const FILL: &str = "3D-View-Fill";
const TITLES: &str = "3D-View-Titles";

/// One view to draw.
struct Job {
    /// Name of the group, the same every time.
    group: String,
    title: String,
    view: ViewSpec,
    /// A ceiling plan is drawn as in a mirror on the floor.
    mirrored: bool,
}

fn kinds(p: &Value) -> Result<Vec<&'static str>> {
    let named = |v: &Value| {
        let t = v.as_str().map(str::trim).unwrap_or_default();
        KINDS
            .iter()
            .copied()
            .find(|k| k.eq_ignore_ascii_case(t))
            .ok_or_else(|| bad(CMD, format!("`views` must be one or more of: {}", KINDS.join(", "))))
    };
    let list = match p.get("views") {
        None | Some(Value::Null) => vec!["plan", "elevations"],
        Some(Value::Array(a)) if a.is_empty() || a.len() > 50 => return Err(bad(CMD, "`views` must name from 1 to 50 views")),
        Some(Value::Array(a)) => a.iter().map(named).collect::<Result<_>>()?,
        Some(v) => vec![named(v)?],
    };
    let mut out: Vec<&'static str> = Vec::new();
    for k in list {
        let more: &[&'static str] = match k {
            "elevations" => &["north", "south", "east", "west"],
            "all" => &["plan", "ceiling", "north", "south", "east", "west", "axonometric"],
            _ => &[k],
        };
        for k in more {
            if !out.contains(k) {
                out.push(k);
            }
        }
    }
    // A line to cut along asks for the section.
    if (p.get("line").is_some_and(|v| !v.is_null()) || p.get("p1").is_some_and(|v| !v.is_null())) && !out.contains(&"section") {
        out.push("section");
    }
    Ok(out)
}

/// The line of a section and the side it looks to, drawing units.
fn section_line(p: &Value) -> Result<(Vec2, Vec2, Option<Vec2>)> {
    let need = "A section needs a `line` to cut along: [[x, y], [x, y]], and may have a point on the `side` to look to.";
    let pair = match p.get("line").filter(|v| !v.is_null()) {
        Some(v) => match v.as_array().map(Vec::as_slice) {
            Some([a, b]) => point_value(a).zip(point_value(b)),
            _ => None,
        },
        None => p.get("p1").and_then(point_value).zip(p.get("p2").and_then(point_value)),
    };
    let (a, b) = pair.ok_or_else(|| bad(CMD, need))?;
    let side = match p.get("side") {
        None | Some(Value::Null) => None,
        Some(v) => Some(point_value(v).ok_or_else(|| bad(CMD, "`side` must be a point [x, y] on the side to look to"))?),
    };
    if a.dist(b) < 1e-9 {
        return Err(bad(CMD, "The two points of `line` must be apart."));
    }
    Ok((a, b, side))
}

/// The levels to draw plans of: the one asked for, all, the current one, or where new objects stand.
fn levels(s: &Session, p: &Value) -> Result<Vec<Level3d>> {
    let all = &s.doc()?.scene3d.levels;
    match p.get("level") {
        None | Some(Value::Null) => {
            let here = current_level(s).unwrap_or_else(|| Level3d { name: String::new(), elevation: base_level(s), height: storey(s) });
            Ok(vec![here])
        }
        Some(Value::String(t)) if t.trim().eq_ignore_ascii_case("all") && !all.is_empty() => Ok(all.clone()),
        Some(Value::String(t)) => match all.iter().find(|l| l.name.eq_ignore_ascii_case(t.trim())) {
            Some(l) => Ok(vec![l.clone()]),
            None => {
                let names: Vec<&str> = all.iter().map(|l| l.name.as_str()).collect();
                Err(refused(
                    CMD,
                    format!("There is no level \"{}\". Levels: {}.", t.trim(), if names.is_empty() { "none".into() } else { names.join(", ") }),
                ))
            }
        },
        Some(_) => Err(bad(CMD, "`level` must be the name of a level, or \"all\"")),
    }
}

/// A name for a group: letters and numbers of the parts.
fn group_name(parts: &[&str]) -> String {
    let mut out = String::from("3D-VIEW");
    for t in parts.iter().filter(|t| !t.trim().is_empty()) {
        out.push('-');
        out.extend(t.trim().chars().take(60).map(|c| if c.is_alphanumeric() { c } else { '-' }).flat_map(char::to_uppercase));
    }
    out
}

/// The views asked for, metres.
fn jobs(s: &Session, p: &Value, k: f64) -> Result<Vec<Job>> {
    let hidden = flag(CMD, p, "hidden", false)?;
    let depth = size_opt(CMD, p, "depth")?.map(|d| d * k);
    let cut = size_opt(CMD, p, "cut")?.unwrap_or_else(|| length(s, 1200.0, 48.0));
    let sc: &Scene3d = &s.doc()?.scene3d;
    let north = Vec2::from_angle(sc.north);
    let plain = ViewSpec { depth: depth.unwrap_or(f64::INFINITY), hidden, ..ViewSpec::along(-Vec3::Z) };
    let kinds = kinds(p)?;
    let floors = if kinds.iter().any(|v| matches!(*v, "plan" | "ceiling")) { levels(s, p)? } else { Vec::new() };
    let mut out = Vec::new();
    for kind in kinds {
        match kind {
            "plan" | "ceiling" => {
                for l in &floors {
                    let up = kind == "ceiling";
                    if cut >= l.height && l.height > 0.0 {
                        return Err(bad(CMD, "`cut` must be lower than the height of the level"));
                    }
                    let origin = Vec3::new(0.0, 0.0, (l.elevation + cut) * k);
                    // Down to the finished floor, or up to the finished ceiling, and a little into it.
                    let reach = if up { (l.height - cut).max(0.0) * k + 0.02 } else { cut * k + 0.02 };
                    let direction = if up { Vec3::Z } else { -Vec3::Z };
                    let what = if up { "Ceiling plan" } else { "Floor plan" };
                    out.push(Job {
                        group: group_name(&[kind, &l.name]),
                        title: if l.name.trim().is_empty() { what.into() } else { format!("{what}: {}", l.name.trim()) },
                        view: ViewSpec { origin, direction, section: true, depth: depth.unwrap_or(reach), ..plain },
                        mirrored: up,
                    });
                }
            }
            "section" => {
                let (a, b, side) = section_line(p)?;
                let along = (b - a).normalized();
                let left = along.perp();
                let look = if side.is_some_and(|q| left.dot(q - a) < 0.0) { -left } else { left };
                let name = str_param(p, "name").map(str::trim).filter(|t| !t.is_empty()).unwrap_or("A");
                let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
                out.push(Job {
                    group: group_name(&[kind, &name]),
                    title: format!("Section {name}"),
                    view: ViewSpec { origin: (a * k).to3(0.0), direction: look.to3(0.0), up: Vec3::Z, section: true, ..plain },
                    mirrored: false,
                });
            }
            "axonometric" => {
                let from = match p.get("from") {
                    None | Some(Value::Null) => "southeast",
                    Some(v) => {
                        let t = v.as_str().map(str::trim).unwrap_or_default();
                        CORNERS
                            .iter()
                            .copied()
                            .find(|c| c.eq_ignore_ascii_case(t))
                            .ok_or_else(|| bad(CMD, format!("`from` must be one of: {}", CORNERS.join(", "))))?
                    }
                };
                let (ns, ew) = (if from.starts_with("north") { 1.0 } else { -1.0 }, if from.ends_with("east") { 1.0 } else { -1.0 });
                let to_corner = north * ns - north.perp() * ew;
                out.push(Job {
                    group: group_name(&[kind, from]),
                    title: format!("Axonometric view from the {from}"),
                    view: ViewSpec { direction: Vec3::new(-to_corner.x, -to_corner.y, -1.0), up: Vec3::Z, ..plain },
                    mirrored: false,
                });
            }
            face => {
                // An elevation is named for the side of the building that it shows.
                let toward = match face {
                    "north" => north,
                    "south" => -north,
                    "east" => -north.perp(),
                    _ => north.perp(),
                };
                let mut title = format!("{face} elevation");
                if let Some(c) = title.get_mut(0..1) {
                    c.make_ascii_uppercase();
                }
                out.push(Job {
                    group: group_name(&["elevation", face]),
                    title,
                    view: ViewSpec { direction: (-toward).to3(0.0), up: Vec3::Z, ..plain },
                    mirrored: false,
                });
            }
        }
    }
    Ok(out)
}

/// The layers of the drawings: name, colour, lineweight in hundredths of a millimetre.
fn layers(s: &mut Session) -> Result<()> {
    let d = s.doc_mut()?;
    let dashed = d.linetypes.iter().find(|l| l.name.eq_ignore_ascii_case("HIDDEN")).map(|l| l.name.clone()).or_else(|| {
        let l = bidcad_doc::library::standard_linetypes_for(d).into_iter().find(|l| l.name == "HIDDEN")?;
        d.linetypes.push(l);
        Some("HIDDEN".into())
    });
    for (name, color, weight) in [
        (CUT, Color::Index(7), 50),
        (LINES, Color::Index(7), 18),
        (HIDDEN, Color::Index(8), 13),
        (FILL, Color::True(Rgb(150, 150, 150)), 0),
        (TITLES, Color::Index(7), 25),
    ] {
        if d.layer(name).is_some() {
            continue;
        }
        let mut l = Layer::new(name);
        l.color = color;
        l.lineweight = Lineweight::Mm100(weight);
        if let (true, Some(t)) = (name == HIDDEN, &dashed) {
            l.linetype = t.clone();
        }
        d.layers.push(l);
    }
    Ok(())
}

/// The categories a caller leaves out.
fn without(p: &Value) -> Result<Vec<Category3d>> {
    let list = match p.get("without") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a.iter().map(|v| v.as_str().unwrap_or_default()).collect(),
        Some(Value::String(t)) => t.split(',').collect::<Vec<_>>(),
        Some(_) => return Err(bad(CMD, "`without` must be a list of categories")),
    };
    let names = || catalogue::CATEGORIES.iter().map(|c| catalogue::category_name(*c)).collect::<Vec<_>>().join(", ");
    list.into_iter()
        .map(|t| {
            catalogue::category(t.trim()).ok_or_else(|| bad(CMD, format!("`without`: \"{}\" is not a category. Categories: {}", t.trim(), names())))
        })
        .collect()
}

/// A plant as a drawing shows it: a round crown, on a trunk when it is a tree. Every leaf would
/// take thousands of lines.
fn plain_plant(mesh: &SceneMesh) -> SceneMesh {
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = -lo;
    for p in &mesh.positions {
        let p = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
        lo = Vec3::new(lo.x.min(p[0]), lo.y.min(p[1]), lo.z.min(p[2]));
        hi = Vec3::new(hi.x.max(p[0]), hi.y.max(p[1]), hi.z.max(p[2]));
    }
    let mut out = SceneMesh::default();
    if !(lo.is_finite() && hi.is_finite()) {
        return out;
    }
    let (c, half, tall) = ((lo + hi) * 0.5, (hi - lo) * 0.5, hi.z - lo.z);
    let tree = tall > 2.0;
    let foot = if tree { lo.z + 0.3 * tall } else { lo.z };
    let (middle, up) = ((foot + hi.z) / 2.0, (hi.z - foot) / 2.0);
    // Rings from bottom to top, closed by a point at each end.
    let mut turned = |rings: &[(f64, f64, f64)], around: u32| {
        let first = out.positions.len() as u32;
        for (z, rx, ry) in rings {
            for i in 0..around {
                let a = bidcad_geom::TAU * f64::from(i) / f64::from(around);
                out.positions.push([(c.x + rx * a.cos()) as f32, (c.y + ry * a.sin()) as f32, *z as f32]);
            }
        }
        for r in 0..(rings.len() as u32).saturating_sub(1) {
            for i in 0..around {
                let j = (i + 1) % around;
                let at = |r: u32, i: u32| first + r * around + i;
                // At a pole one of the two has no area.
                let wide = |r: u32| rings.get(r as usize).is_some_and(|v| v.1 > 1e-9);
                if wide(r) {
                    out.indices.extend([at(r, i), at(r, j), at(r + 1, j)]);
                }
                if wide(r + 1) {
                    out.indices.extend([at(r, i), at(r + 1, j), at(r + 1, i)]);
                }
            }
        }
    };
    let crown: Vec<(f64, f64, f64)> = (0..=10)
        .map(|i| {
            let a = std::f64::consts::PI * (f64::from(i) / 10.0 - 0.5);
            // Exactly nothing at the poles, so that their points are one.
            let r = if i % 10 == 0 { 0.0 } else { a.cos() };
            (middle + up * a.sin(), half.x * r, half.y * r)
        })
        .collect();
    turned(&crown, 20);
    if tree {
        let r = 0.025 * tall;
        turned(&[(lo.z, 0.0, 0.0), (lo.z, r, r), (foot + 0.1 * tall, r, r), (foot + 0.1 * tall, 0.0, 0.0)], 8);
    }
    out.normals = vec![[0.0, 0.0, 1.0]; out.positions.len()].into();
    out.uvs = vec![[0.0, 0.0]; out.positions.len()].into();
    out.parts =
        vec![MeshPart { name: String::new(), start: 0, count: out.indices.len() as u32, material: mesh.parts.first().map_or(0, |p| p.material) }];
    out
}

/// What a view shows, drawing units.
struct Drawn {
    plain: Plain,
    areas: Vec<CutArea>,
    bounds: Bounds2,
}

impl Drawn {
    fn new(mut plain: Plain, mut areas: Vec<CutArea>, unit: f64) -> Drawn {
        let to = |p: &mut Vec2| *p = *p * unit;
        plain.lines.iter_mut().chain(plain.repeats.iter_mut().flat_map(|r| r.lines.iter_mut())).for_each(|l| {
            to(&mut l.a);
            to(&mut l.b);
        });
        plain.repeats.iter_mut().flat_map(|r| r.places.iter_mut()).for_each(|(at, _)| to(at));
        areas.iter_mut().flat_map(|a| a.loops.iter_mut()).flatten().for_each(to);
        let ends = |l: &ViewLine| [l.a, l.b];
        let repeated = plain
            .repeats
            .iter()
            .flat_map(|r| r.places.iter().flat_map(move |(at, turn)| r.lines.iter().flat_map(ends).map(move |p| p.rotate(*turn) + *at)));
        let bounds = Bounds2::from_points(plain.lines.iter().flat_map(ends).chain(repeated));
        Drawn { plain, areas, bounds }
    }
}

fn line(l: &ViewLine, shift: Vec2) -> (&'static str, EntityKind) {
    let layer = match l.kind {
        LineKind::Cut => CUT,
        LineKind::Visible => LINES,
        LineKind::Hidden => HIDDEN,
    };
    (layer, EntityKind::Line(Line { a: (l.a + shift).to3(0.0), b: (l.b + shift).to3(0.0) }))
}

fn on(layer: &str) -> Common {
    Common { layer: layer.into(), ..Common::default() }
}

/// Remove the blocks that only the view drawn before used.
fn drop_blocks(s: &mut Session, names: &[String], group: &str) -> Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    let used = blocks::purge::used_blocks(s.doc()?);
    let d = s.doc_mut()?;
    d.blocks.retain(|n, _| used.contains(&n.to_ascii_uppercase()) || !(names.contains(n) && n.starts_with(group)));
    Ok(())
}

/// A view drawn before: where its title is, and the group with its objects.
fn previous(s: &Session, group: &str) -> Option<(Option<Vec2>, Vec<Handle>)> {
    let d = s.doc().ok()?;
    let g: &Group = d.groups.get(groups::find(d, group)?)?;
    let title = g.members.iter().find_map(|h| match &d.entity(*h)?.kind {
        EntityKind::Text(t) => Some(t.insert.xy()),
        _ => None,
    });
    Some((title, g.members.clone()))
}

/// Draw a view with its title at `foot`; its objects and the box they take.
fn put(s: &mut Session, job: &Job, drawn: &Drawn, foot: Vec2, size: f64, fill: bool) -> Result<(Vec<Handle>, Bounds2)> {
    let b = drawn.bounds;
    // The title is under the lower left corner.
    let shift = foot + Vec2::new(0.0, 2.0 * size) - b.min;
    let mut out = Vec::with_capacity(drawn.plain.lines.len().saturating_add(2));
    let d = s.doc_mut()?;
    let mut inserts = Vec::new();
    for r in &drawn.plain.repeats {
        let stem = format!("{}-{}", job.group, group_name(&[&r.name]).trim_start_matches("3D-VIEW-"));
        let name = (1..100_000).map(|i| if i == 1 { stem.clone() } else { format!("{stem}-{i}") }).find(|n| d.block(n).is_none()).unwrap_or(stem);
        let mut block = Block::new(&name);
        block.description.clone_from(&r.name);
        for l in &r.lines {
            let (layer, kind) = line(l, Vec2::ZERO);
            block.entities.push(Entity { handle: d.new_handle(), common: on(layer), kind });
        }
        d.blocks.insert(name.clone(), Arc::new(block));
        inserts.extend(r.places.iter().map(|(at, turn)| Insert {
            block: name.clone(),
            insert: (*at + shift).to3(0.0),
            scale: Vec3::new(1.0, 1.0, 1.0),
            rotation: *turn,
            attribs: Vec::new(),
            cols: 1,
            rows: 1,
            col_spacing: 0.0,
            row_spacing: 0.0,
        }));
    }
    let mut add = |layer: &str, kind: EntityKind| -> Result<()> {
        out.push(d.add(&Space::Model, on(layer), kind)?);
        Ok(())
    };
    if fill {
        for a in &drawn.areas {
            let outline =
                |l: &Vec<Vec2>| HatchLoop { vertices: l.iter().map(|p| PolyVertex::new(*p + shift)).collect(), outer: true, sources: Vec::new() };
            let hatch = Hatch {
                pattern: "SOLID".into(),
                solid: true,
                loops: a.loops.iter().map(outline).collect(),
                scale: 1.0,
                angle: 0.0,
                associative: false,
                style: 0,
                elevation: 0.0,
                gradient: None,
                origin: Vec2::ZERO,
                background: None,
                pattern_lines: Vec::new(),
            };
            add(FILL, EntityKind::Hatch(hatch))?;
        }
    }
    for l in &drawn.plain.lines {
        let (layer, kind) = line(l, shift);
        add(layer, kind)?;
    }
    for i in inserts {
        add(LINES, EntityKind::Insert(i))?;
    }
    let title = Text {
        insert: foot.to3(0.0),
        align_pt: None,
        height: size,
        value: job.title.clone(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".into(),
        halign: Default::default(),
        valign: Default::default(),
    };
    add(TITLES, EntityKind::Text(title))?;
    let wide = foot + Vec2::new(size * job.title.chars().count() as f64, 0.0);
    let all = Bounds2::from_points([b.min + shift, b.max + shift, foot - Vec2::new(0.0, size * 0.5), wide]);
    Ok((out, all))
}

fn command(s: &mut Session, id: &str, p: &Value) -> Result<Value> {
    let spec = crate::cmd::find_command(id).ok_or_else(|| refused(CMD, format!("The {id} command is not available.")))?;
    (spec.run)(s, p)
}

/// Rows of boxes on a sheet, from the top left; `None` when they do not fit.
fn pack(sizes: &[Vec2], sheet: Bounds2, gap: f64) -> Option<Vec<Vec2>> {
    let mut out = Vec::with_capacity(sizes.len());
    let (mut x, mut top, mut row) = (sheet.min.x, sheet.max.y, 0.0f64);
    for v in sizes {
        if x > sheet.min.x && x + v.x > sheet.max.x {
            (x, top, row) = (sheet.min.x, top - row - gap, 0.0);
        }
        if x + v.x > sheet.max.x + 1e-9 || top - v.y < sheet.min.y - 1e-9 {
            return None;
        }
        out.push(Vec2::new(x, top - v.y));
        x += v.x + gap;
        row = row.max(v.y);
    }
    Some(out)
}

/// Put the views on a layout, each in a viewport of its own, all at one scale.
fn sheet(s: &mut Session, name: &str, boxes: &[Bounds2], asked: Option<f64>, k: f64) -> Result<Value> {
    let exists = s.doc()?.layouts.iter().find(|l| l.name.eq_ignore_ascii_case(name)).map(|l| l.name.clone());
    let name = match exists {
        Some(n) => {
            // The viewports of an earlier run give way to the new ones.
            let old: Vec<Handle> = s
                .doc()?
                .layout(&n)
                .map(|l| l.entities.iter().filter(|e| matches!(&e.kind, EntityKind::Viewport(v) if v.id != 1)).map(|e| e.handle).collect())
                .unwrap_or_default();
            let d = s.doc_mut()?;
            old.iter().for_each(|h| drop(d.remove_entity(*h)));
            n
        }
        None => {
            let r = command(s, "layout.new", &json!({ "name": name, "viewport": false }))?;
            r.get("name").and_then(Value::as_str).unwrap_or(name).to_string()
        }
    };
    let area =
        bidcad_render::sheet(s.doc()?, &name).map(|v| v.printable).ok_or_else(|| refused(CMD, format!("The sheet \"{name}\" has no paper.")))?;
    let paper = bidcad_render::paper::paper_unit_mm(s.doc()?);
    // Paper units per drawing unit at 1:1.
    let full = k * 1000.0 / if paper > 0.0 { paper } else { 1.0 };
    let gap = 5.0 / if paper > 0.0 { paper } else { 1.0 };
    let place = |n: f64| pack(&boxes.iter().map(|b| Vec2::new(b.width(), b.height()) * (full / n)).collect::<Vec<_>>(), area, gap);
    let list: &[f64] = if super::imperial(s) { &IMPERIAL } else { &METRIC };
    let (n, spots) = match asked {
        Some(n) => (
            n,
            place(n).ok_or_else(|| {
                let fits = list.iter().copied().find(|n| place(*n).is_some());
                refused(
                    CMD,
                    format!("The views do not fit on the sheet at 1:{n}.{}", fits.map(|n| format!(" They fit at 1:{n}.")).unwrap_or_default()),
                )
            })?,
        ),
        None => list
            .iter()
            .find_map(|n| Some((*n, place(*n)?)))
            .ok_or_else(|| refused(CMD, "The views are too large for the sheet: give fewer `views`, or a larger sheet."))?,
    };
    let mut viewports = Vec::new();
    for (b, at) in boxes.iter().zip(spots) {
        let far = at + Vec2::new(b.width(), b.height()) * (full / n);
        let r = command(s, "mview", &json!({ "layout": name, "p1": [at.x, at.y], "p2": [far.x, far.y] }))?;
        let Some(h) = r.get("viewports").and_then(|v| v.get(0)).cloned() else { continue };
        let c = b.center();
        command(s, "viewport.set", &json!({ "handle": h, "center": [c.x, c.y], "scale": full / n, "locked": true }))?;
        viewports.push(h);
    }
    Ok(json!({ "layout": name, "scale": format!("1:{n}"), "viewports": viewports }))
}

/// What to say when a drawing would have too many objects, with what most of them come from.
fn too_many(plain: &Plain, detail: bool) -> String {
    let mut from: Vec<(usize, Category3d)> = Vec::new();
    for l in plain.lines.iter().chain(plain.repeats.iter().flat_map(|r| &r.lines)) {
        match from.iter_mut().find(|(_, c)| *c == l.category) {
            Some((n, _)) => *n += 1,
            None => from.push((1, l.category)),
        }
    }
    let most = from.iter().max_by_key(|(n, _)| *n).map(|(_, c)| catalogue::category_name(*c)).unwrap_or_else(|| "furniture".into());
    let less = if detail { "do without `detail`, give a smaller `scale` such as 200," } else { "give a smaller `scale` such as 200," };
    format!(
        "These views have more than {MAX_OBJECTS} objects, most of them for {most}. Draw fewer `views`, {less} or leave categories out with `without`."
    )
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    super::in_model_space(CMD, s)?;
    // Everything is read before anything changes.
    let k = bidcad_scene::metres_per_unit(s.doc()?);
    let jobs = jobs(s, p, k)?;
    let skip = without(p)?;
    let fill = flag(CMD, p, "fill", true)?;
    let keep = flag(CMD, p, "keep", false)?;
    let detail = flag(CMD, p, "detail", false)?;
    let at = match p.get("at") {
        None | Some(Value::Null) => None,
        Some(v) => Some(point_value(v).ok_or_else(|| bad(CMD, "`at` must be a point [x, y]"))?),
    };
    let scale = size_opt(CMD, p, "scale")?;
    let on_sheet = match p.get("sheet") {
        None | Some(Value::Null | Value::Bool(false)) => None,
        Some(Value::Bool(true)) => Some("3D Views".to_string()),
        Some(Value::String(t)) if !t.trim().is_empty() => Some(t.trim().to_string()),
        Some(_) => return Err(bad(CMD, "`sheet` must be true or the name of a layout")),
    };
    let fine = plain::FINE * scale.unwrap_or(USUAL);
    // Half a centimetre is less than a line is wide on paper.
    let mut full = bidcad_scene::build(s.doc()?, &BuildOptions { plan_objects: false, tolerance: 0.005, ..BuildOptions::default() });
    if !detail {
        let plants: BTreeSet<usize> = full.nodes.iter().filter(|n| n.category == Category3d::Vegetation).map(|n| n.mesh as usize).collect();
        for i in plants {
            if let Some(m) = full.meshes.get_mut(i) {
                *m = Arc::new(plain_plant(m));
            }
        }
    }
    let mut drawings = Vec::new();
    let mut problems: Vec<String> = full.problems.iter().map(|(h, m)| format!("{}: {m}", h.hex())).collect();
    let mut total = 0usize;
    for job in &jobs {
        let scene = Scene { nodes: full.nodes.iter().filter(|n| !skip.contains(&n.category)).cloned().collect(), ..full.clone() };
        let mut view = job.view;
        if !view.section
            && let Some((lo, hi)) = full.bounds
        {
            // How far to look counts from the nearest point of the model.
            let corners = (0..8u8)
                .map(|i| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }));
            let look = view.direction.normalized();
            view.origin = look * corners.map(|c| look.dot(c)).fold(f64::INFINITY, f64::min);
        }
        let mut d = hidden_line(&scene, &view);
        problems.extend(d.problems.drain(..).map(|(h, m)| if h.0 == 0 { m } else { format!("{}: {m}", h.hex()) }));
        if job.mirrored {
            let turn = |p: &mut Vec2| p.x = -p.x;
            d.lines.iter_mut().for_each(|l| {
                turn(&mut l.a);
                turn(&mut l.b);
            });
            d.areas.iter_mut().flat_map(|a| a.loops.iter_mut()).flatten().for_each(turn);
        }
        let plain = plain::plain(&scene, &view, job.mirrored, std::mem::take(&mut d.lines), if detail { 0.0 } else { fine });
        total = total.saturating_add(plain.count());
        if total > MAX_OBJECTS {
            return Err(refused(CMD, too_many(&plain, detail)));
        }
        drawings.push(Drawn::new(plain, d.areas, 1.0 / k));
    }
    if total == 0 {
        return Err(refused(CMD, "There is nothing to draw in these views: make 3D objects first, or choose another `level` or `line`."));
    }
    layers(s)?;
    let size = length(s, 250.0, 10.0);
    let gap = 6.0 * size;
    // To the right of everything in the drawing, except the views that are drawn again.
    let mut old: Vec<Option<(Option<Vec2>, Vec<Handle>)>> = Vec::new();
    for job in &jobs {
        let was = if keep { None } else { previous(s, &job.group) };
        if let Some((_, members)) = &was {
            let d = s.doc_mut()?;
            let mut used: Vec<String> = Vec::new();
            for h in members {
                if let Some(EntityKind::Insert(i)) = d.entity(*h).map(|e| &e.kind)
                    && !used.contains(&i.block)
                {
                    used.push(i.block.clone());
                }
                drop(d.remove_entity(*h));
            }
            drop_blocks(s, &used, &job.group)?;
            if let Some(i) = groups::find(s.doc()?, &job.group) {
                groups::ungroup(s, &[i])?;
            }
        }
        old.push(was);
    }
    let around = super::plan::extents(s.doc()?, &Space::Model);
    let start = at.unwrap_or_else(|| if around.is_empty() { Vec2::ZERO } else { Vec2::new(around.max.x + gap, around.min.y) });
    let widest = drawings.iter().map(|d| d.bounds.width()).filter(|w| w.is_finite()).fold(0.0, f64::max) * 2.5;
    let (mut x, mut y, mut row) = (start.x, start.y, 0.0f64);
    let (mut boxes, mut views, mut handles) = (Vec::new(), Vec::new(), Vec::new());
    for ((job, drawn), was) in jobs.iter().zip(&drawings).zip(&old) {
        let b = drawn.bounds;
        if b.is_empty() {
            problems.push(format!("{}: there is nothing to see in this view.", job.title));
            continue;
        }
        let spot = was.as_ref().and_then(|w| w.0).filter(|_| at.is_none());
        let foot = match spot {
            Some(q) => q,
            None => {
                if x > start.x && x + b.width() > start.x + widest {
                    (x, y, row) = (start.x, y + row + gap, 0.0);
                }
                let q = Vec2::new(x, y);
                x += b.width().max(size * job.title.chars().count() as f64) + gap;
                row = row.max(b.height() + 2.0 * size);
                q
            }
        };
        let (hs, area) = put(s, job, drawn, foot, size, fill)?;
        let mut name = job.group.clone();
        let mut i = 2;
        while groups::find(s.doc()?, &name).is_some() && i < 1000 {
            name = format!("{}-{i}", job.group);
            i += 1;
        }
        groups::create(s, Some(&name), &job.title, &hs, true)?;
        views.push(json!({
            "title": job.title, "group": name, "objects": hs.len(), "at": [foot.x, foot.y],
            "box": [[area.min.x, area.min.y], [area.max.x, area.max.y]],
        }));
        boxes.push(area);
        handles.extend(hs);
    }
    let on_sheet = match on_sheet {
        Some(n) => sheet(s, &n, &boxes, scale, k)?,
        None => Value::Null,
    };
    let mut message = format!("{} view{} drawn with {} objects.", views.len(), if views.len() == 1 { "" } else { "s" }, handles.len());
    if let (Some(n), Some(at)) = (on_sheet.get("layout").and_then(Value::as_str), on_sheet.get("scale").and_then(Value::as_str)) {
        message += &format!(" On the sheet \"{n}\" at {at}.");
    }
    let more = problems.len().saturating_sub(50);
    problems.truncate(50);
    Ok(
        json!({ "views": views, "sheet": on_sheet, "layers": [CUT, LINES, HIDDEN, FILL, TITLES], "problems": problems, "problemsMore": more, "message": message }),
    )
}

fn is_section(a: &Map<String, Value>) -> bool {
    a.get("views").and_then(Value::as_str) == Some("section")
}
const VIEWS: Guide = guide(
    CMD,
    &[
        Q::Choice {
            key: "views",
            msg: "Which drawings of the model?",
            options: &[
                ("All", "all"),
                ("Plan", "plan"),
                ("Ceiling", "ceiling"),
                ("Elevations", "elevations"),
                ("Section", "section"),
                ("aXonometric", "axonometric"),
            ],
        },
        Q::If { when: is_section, ask: &point("p1", "Specify first point of the line to cut along") },
        Q::If { when: is_section, ask: &point_from("p2", "Specify second point of the line to cut along", "p1") },
        Q::If { when: is_section, ask: &point_from("side", "Specify a point on the side to look to", "p1") },
        Q::Point { key: "at", msg: "Specify where the drawings go, or press Enter for beside the model", from: None, optional: true },
    ],
)
.options(&[
    ("Hidden lines", Q::YesNo { key: "hidden", msg: "Draw the lines behind other things too?", default: false }),
    ("Fill", Q::YesNo { key: "fill", msg: "Fill what is cut?", default: true }),
    ("shEet", Q::YesNo { key: "sheet", msg: "Put them on a layout sheet at a scale?", default: false }),
]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Drawings from the Model", run)
            .menu(&["3D", "Drawings from the Model"])
            .alias(&["drawings3d", "views3d"])
            .params(
                "{views?: plan|ceiling|north|south|east|west|elevations|section|axonometric|all, or a list (default: plan and the four elevations), level?: name|\"all\" (plans; default: the current level), cut? (height of the plan cut above the floor, default 1.2 m), line?: [[x, y], [x, y]] and side?: [x, y] (section), name? (of the section, default A), from?: southeast|southwest|northeast|northwest (axonometric), depth? (how far to look), hidden? (also the lines behind things), fill? (of what is cut, default true), detail? (true: every leaf of the plants, and what is too small to see at the scale: under 0.3 mm on paper), without?: [categories], at?: [x, y] (default: beside the model), sheet?: true | \"name\" (also on a layout, in viewports), scale? (50 for 1:50; default: the largest that fits on the sheet, and the details of 1:50), keep? (true: do not replace the same view drawn before)}. What is there several times is a block \u{2192} {views: [{title, group, objects, at, box}], sheet: {layout, scale, viewports}, layers, problems, message}. Lengths in drawing units",
            )
            .interactive(|_| guide::run(&VIEWS)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plant_is_drawn_as_a_closed_crown() {
        let mesh = SceneMesh { positions: vec![[-1.0, -1.0, 0.0], [1.0, 1.0, 5.0]].into(), ..SceneMesh::default() };
        let plain = plain_plant(&mesh);
        assert!(plain.positions.iter().all(|p| p[2] >= -1e-6 && p[2] <= 5.0 + 1e-6));
        let node = bidcad_scene::Node {
            name: "Tree".into(),
            handle: Handle(1),
            layer: "0".into(),
            category: Category3d::Vegetation,
            mesh: 0,
            transform: bidcad_geom::Mat4::IDENTITY,
        };
        let scene = Scene { meshes: vec![Arc::new(plain)], nodes: vec![node], materials: vec![Default::default()], ..Scene::default() };
        let d = hidden_line(&scene, &ViewSpec::along(Vec3::new(0.0, 1.0, 0.0)));
        let b = Bounds2::from_points(d.lines.iter().flat_map(|l| [l.a, l.b]));
        // From the ground to the very top of the crown.
        assert!((b.height() - 5.0).abs() < 1e-3 && (b.width() - 2.0).abs() < 0.03, "{b:?}");
        assert!(plain_plant(&SceneMesh::default()).positions.is_empty());
    }
}
