//! Parts of a building: walls, floors, ceilings, roofs, stairs, railings, structure and the
//! components of the library.

use bidcad_doc::{Category3d, EntityKind, Handle, Model3d, Profile3d, RoofKind, Shape3d, StairKind, WallSide};
use bidcad_geom::region;
use bidcad_geom::{Bounds2, PolyVertex, Polyline, Vec2, Vec3, shoelace};
use serde_json::{Map, Value};

use super::guide::{self, Def, ELEVATION, Guide, MATERIAL, Q, ROTATION, dist, guide, object, objects, point, point_from};
use super::profiles::{Area, areas as area_params};
use super::wallpath::{WallPath, faces};
use super::{
    angle_opt, base_level, catalogue, count_opt, elevation, flag, in_model_space, length, make, num_opt, one_of, per_metre, pick, plan, pt3,
    size_opt, standing, storey, with_common, xf,
};
use crate::cmd::{CommandSpec, bad, refused, targets};
use crate::{Result, Session};

const SIDES: &[&str] = &["left", "center", "right"];

// ---------- walls ----------

/// The `points` of a wall as vertices, with the elevation of the first.
fn wall_points(cmd: &str, p: &Value, z: f64) -> Result<(Vec<PolyVertex>, f64)> {
    let a = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(cmd, "`points` ([[x, y, bulge?], ...]) is required"))?;
    let mut out: Vec<PolyVertex> = Vec::with_capacity(a.len().min(super::check::MAX_VERTICES));
    for (i, v) in a.iter().take(super::check::MAX_VERTICES + 1).enumerate() {
        let b = v.get("bulge").or_else(|| v.get(2)).and_then(Value::as_f64).unwrap_or(0.0);
        let q = super::pt3_value(v, 0.0).ok_or_else(|| bad(cmd, format!("`points[{i}]` must be a point: [x, y] or [x, y, bulge]")))?;
        if !out.last().is_some_and(|l| l.p.near(q.xy(), 1e-9)) {
            out.push(PolyVertex::with_bulge(q.xy(), b));
        }
    }
    Ok((out, z))
}

struct WallKind {
    category: Category3d,
    name: &'static str,
    thickness: f64,
    height: f64,
    side: WallSide,
}

/// A wall whose definition starts at its first point, so it turns and copies naturally.
fn wall_of(path: &[PolyVertex], closed: bool, z: f64, k: &WallKind, thickness: f64) -> Option<Model3d> {
    let origin = path.first()?.p;
    let path = path.iter().map(|v| PolyVertex::with_bulge(v.p - origin, v.bulge)).collect();
    let shape = Shape3d::Wall { path, closed, thickness, height: k.height, side: k.side, openings: Vec::new() };
    let mut m = Model3d::new(k.name, k.category, shape);
    m.placement = xf::translate(origin.to3(z));
    Some(m)
}

/// Walls along `points` or along drawn lines and polylines.
fn along(cmd: &str, s: &Session, p: &Value, z: f64, k: &WallKind) -> Result<Vec<Model3d>> {
    if p.get("points").is_some_and(|v| !v.is_null()) {
        let (mut path, z) = wall_points(cmd, p, z)?;
        let mut closed = flag(cmd, p, "close", false)?;
        // Coming back to the first point closes the wall.
        if path.len() > 3 && path.first().zip(path.last()).is_some_and(|(a, b)| a.p.near(b.p, 1e-9)) {
            path.pop();
            closed = true;
        }
        if closed && path.len() < 3 && path.iter().all(|v| v.bulge == 0.0) {
            closed = false;
        }
        return Ok(wall_of(&path, closed, z, k, k.thickness).into_iter().collect());
    }
    let hs = targets(s, p)?;
    if hs.is_empty() {
        return Err(bad(cmd, "Give the `points` of the wall, or `handles` of lines and polylines to follow."));
    }
    let given = size_opt(cmd, p, "thickness")?.or(size_opt(cmd, p, "width")?);
    let d = s.doc()?;
    let mut out = Vec::new();
    for h in &hs {
        let Some(e) = d.entity(*h) else { return Err(refused(cmd, format!("There is no object {} in the drawing.", h.hex()))) };
        let (path, closed, width) = match &e.kind {
            EntityKind::LwPolyline(l) => {
                let w = l.vertices.first().map_or(0.0, |v| v.start_width).max(l.const_width);
                (l.vertices.iter().map(|v| PolyVertex::with_bulge(v.p, v.bulge)).collect(), l.closed, w)
            }
            EntityKind::Circle(c) => {
                let (o, r) = (c.center.xy(), c.radius);
                (vec![PolyVertex::with_bulge(o - Vec2::X * r, 1.0), PolyVertex::with_bulge(o + Vec2::X * r, 1.0)], true, 0.0)
            }
            EntityKind::Arc(a) => {
                let arc = bidcad_geom::Arc::new(a.center.xy(), a.radius, a.start, a.end);
                (
                    vec![PolyVertex::with_bulge(arc.start_point(), bidcad_geom::arc_to_bulge(arc.sweep())), PolyVertex::new(arc.end_point())],
                    false,
                    0.0,
                )
            }
            EntityKind::Model3d(_) => continue,
            _ => match super::profiles::path_of(e) {
                Some((pts, closed)) => (pts.into_iter().map(|q| PolyVertex::new(q.xy())).collect::<Vec<_>>(), closed, 0.0),
                None => continue,
            },
        };
        let t = given.or(Some(width).filter(|w| *w > 0.0)).unwrap_or(k.thickness);
        let own = super::profiles::height_of(e);
        out.extend(wall_of(&path, closed, if own == 0.0 { z } else { own }, k, t));
    }
    if out.is_empty() {
        return Err(refused(cmd, "Select lines, polylines, arcs or circles to turn into walls."));
    }
    Ok(out)
}

pub fn build_wall(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "wall";
    let k = WallKind {
        category: Category3d::Wall,
        name: "Wall",
        thickness: size_opt(cmd, p, "thickness")?.or(size_opt(cmd, p, "width")?).unwrap_or_else(|| length(s, 150.0, 6.0)),
        height: size_opt(cmd, p, "height")?.unwrap_or_else(|| storey(s)),
        side: one_of(cmd, p, "side", SIDES)?.unwrap_or_default(),
    };
    along(cmd, s, p, elevation(cmd, s, p)?, &k)
}

/// Walls (and footings) made along drawn lines delete them only when asked to.
fn run_along(s: &mut Session, p: &Value, cmd: &str, build: super::Build) -> Result<Value> {
    in_model_space(cmd, s)?;
    let drawn = p.get("points").is_none_or(Value::is_null);
    let used: Vec<Handle> = if drawn && super::deletes_sources(cmd, s, p)? { targets(s, p)? } else { Vec::new() };
    let d = s.doc()?;
    let used: Vec<Handle> = used.into_iter().filter(|h| d.entity(*h).is_some_and(|e| !matches!(e.kind, EntityKind::Model3d(_)))).collect();
    let r = make(s, p, cmd, build)?;
    super::delete_sources(s, cmd, &used)?;
    Ok(r)
}

// ---------- rooms ----------

/// The walls that can be seen, with their outlines as polylines.
fn wall_lines(s: &Session) -> (Vec<Vec<Vec2>>, f64) {
    let mut lines = Vec::new();
    let mut thickest: f64 = 0.0;
    for (_, m) in super::visible(s) {
        let Shape3d::Wall { thickness, .. } = m.shape else { continue };
        if m.category == Category3d::Foundation {
            continue;
        }
        thickest = thickest.max(thickness);
        for (v, closed) in plan::outlines(&m) {
            let l = Polyline { vertices: v, closed };
            let b = l.bounds();
            let mut pts = l.tessellate(((b.width() + b.height()) * 5e-4).max(1e-9));
            if let (true, Some(f)) = (closed, pts.first().copied()) {
                pts.push(f);
            }
            lines.push(pts);
        }
    }
    (lines, thickest)
}

pub fn tolerance(lines: &[Vec<Vec2>]) -> f64 {
    let b = Bounds2::from_points(lines.iter().flatten().copied());
    ((b.width() + b.height()) * 1e-9).max(1e-9)
}

/// Points in a line with their neighbours say nothing about a room: drop them.
pub fn corners_only(pts: &[Vec2]) -> Vec<PolyVertex> {
    let n = pts.len();
    let keep = |i: usize| {
        let (a, b, c) = (pts.get((i + n - 1) % n)?, pts.get(i)?, pts.get((i + 1) % n)?);
        let (u, v) = (*b - *a, *c - *b);
        (u.cross(v).abs() > 1e-9 * u.len() * v.len()).then_some(PolyVertex::new(*b))
    };
    (0..n).filter_map(keep).collect()
}

/// The room around a point: the inside of the walls, else any closed boundary of the drawing.
pub fn area_at(cmd: &str, s: &Session, at: Vec2) -> Result<Area> {
    let (lines, thickest) = wall_lines(s);
    if let Some(b) = region::enclosing_loop_gap(&lines, at, tolerance(&lines), thickest) {
        return Ok(Area { profile: Profile3d { outer: corners_only(&b), holes: Vec::new() }, ..Area::default() });
    }
    let loops = crate::cmd::hatch::loops_at(s, at).map_err(|_| {
        refused(cmd, "No closed boundary around that point: pick inside a room whose walls or lines join all round, or select a closed outline.")
    })?;
    let mut loops = loops.into_iter();
    let outer = loops.next().ok_or_else(|| refused(cmd, "No closed boundary around that point."))?;
    let holes = loops.map(|l| l.vertices).collect();
    Ok(Area { profile: Profile3d { outer: outer.vertices, holes }, z: 0.0, sources: outer.sources })
}

/// The outside of the walls around a point, for roofs and foundations.
fn outside_at(cmd: &str, s: &Session, at: Vec2) -> Result<Area> {
    let (lines, thickest) = wall_lines(s);
    let around = region::outline(&lines, tolerance(&lines), thickest).filter(|o| bidcad_geom::point_in_polygon(o, at));
    match around {
        Some(o) => Ok(Area { profile: Profile3d { outer: corners_only(&o), holes: Vec::new() }, ..Area::default() }),
        None => area_at(cmd, s, at),
    }
}

// ---------- floors and ceilings ----------

/// An outline relative to its own middle, and that middle.
pub fn about_middle(p: &Profile3d) -> (Profile3d, Vec2) {
    let c = Polyline { vertices: p.outer.clone(), closed: true }.bounds().center();
    let shift = |v: &PolyVertex| PolyVertex::with_bulge(v.p - c, v.bulge);
    (Profile3d { outer: p.outer.iter().map(shift).collect(), holes: p.holes.iter().map(|h| h.iter().map(shift).collect()).collect() }, c)
}

fn slabs(cmd: &str, s: &Session, p: &Value, name: &str, category: Category3d, top: impl Fn(f64) -> f64, thickness: f64) -> Result<Vec<Model3d>> {
    let list = area_params(cmd, s, p)?;
    Ok(list
        .into_iter()
        .map(|a| {
            let (profile, c) = about_middle(&a.profile);
            let mut m = Model3d::new(name, category, Shape3d::Slab { profile, thickness });
            m.placement = xf::translate(c.to3(top(a.z)));
            m
        })
        .collect())
}

fn build_floor(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let t = size_opt("floor", p, "thickness")?.unwrap_or_else(|| length(s, 200.0, 8.0));
    slabs("floor", s, p, "Floor", Category3d::Floor, |z| z, t)
}

fn build_ceiling(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "ceiling";
    let t = size_opt(cmd, p, "thickness")?.unwrap_or_else(|| length(s, 15.0, 0.625));
    let h = size_opt(cmd, p, "height")?.unwrap_or_else(|| storey(s));
    // `height` is what stands under it.
    slabs(cmd, s, p, "Ceiling", Category3d::Ceiling, |z| z + h + t, t)
}

// ---------- roofs ----------

const ROOFS: &[&str] = &["flat", "shed", "gable", "hip"];

pub fn build_roof(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "roof";
    let kind: RoofKind = one_of(cmd, p, "kind", ROOFS)?.unwrap_or(RoofKind::Gable);
    let angle = match (angle_opt(cmd, p, "angle")?, num_opt(cmd, p, "slope")?) {
        (Some(a), _) => a,
        // Rise for each unit across: 0.5 is 6 in 12.
        (None, Some(k)) if k >= 0.0 => k.atan(),
        (None, Some(_)) => return Err(bad(cmd, "`slope` must be zero or a positive number")),
        (None, None) => 30f64.to_radians(),
    };
    let angle = if kind == RoofKind::Flat { 0.0 } else { angle };
    let overhang = num_opt(cmd, p, "overhang")?.unwrap_or_else(|| length(s, 500.0, 18.0));
    let thickness = size_opt(cmd, p, "thickness")?.unwrap_or_else(|| length(s, 200.0, 8.0));
    // On top of the walls of the current level unless told where.
    let z = match num_opt(cmd, p, "elevation")? {
        Some(z) => z,
        None => base_level(s) + storey(s),
    };
    let list = match pick(cmd, p, "at")? {
        Some(at) if p.get("outline").is_none() => vec![outside_at(cmd, s, at)?],
        _ => area_params(cmd, s, p)?,
    };
    list.into_iter()
        .map(|a| {
            let (profile, c) = about_middle(&a.profile);
            let ridge = match angle_opt(cmd, p, "ridge")? {
                Some(r) => r,
                // Along the longer side.
                None => {
                    let b = Polyline { vertices: profile.outer.clone(), closed: true }.bounds();
                    if b.width() >= b.height() { 0.0 } else { std::f64::consts::FRAC_PI_2 }
                }
            };
            let shape = Shape3d::Roof { outline: profile.outer, kind, angle, overhang, thickness, ridge };
            let mut m = Model3d::new("Roof", Category3d::Roof, shape);
            m.placement = xf::translate(c.to3(z));
            Ok(m)
        })
        .collect()
}

// ---------- stairs and railings ----------

const STAIRS: &[&str] = &["straight", "lShaped", "uShaped", "spiral"];

/// The rotation of something that faces +Y towards a point.
fn towards(cmd: &str, p: &Value, at: Vec2) -> Result<Option<f64>> {
    let to = pick(cmd, p, "toward")?.filter(|q| q.dist(at) > 1e-9);
    Ok(to.map(|q| (q - at).angle() - std::f64::consts::FRAC_PI_2))
}

pub fn build_stair(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "stair";
    let at = pt3(cmd, p, "at", elevation(cmd, s, p)?)?;
    let kind: StairKind = one_of(cmd, p, "kind", STAIRS)?.unwrap_or_default();
    let height = size_opt(cmd, p, "height")?.unwrap_or_else(|| storey(s));
    let width = size_opt(cmd, p, "width")?.unwrap_or_else(|| length(s, 1000.0, 40.0));
    // Comfortable steps: a rise of about 175 mm (7 in) and a tread of about 280 mm (11 in).
    let steps = match count_opt(cmd, p, "steps", u64::from(super::check::MAX_STEPS))? {
        Some(n) => n as f64,
        None => (height / length(s, 178.0, 7.25)).ceil().max(2.0),
    };
    if steps > f64::from(super::check::MAX_STEPS) {
        return Err(refused(
            cmd,
            format!("That stair would need {steps} steps: the most is {}. Check its `height` and the units of the drawing.", super::check::MAX_STEPS),
        ));
    }
    let run = size_opt(cmd, p, "run")?.unwrap_or_else(|| steps * length(s, 280.0, 11.0));
    let shape = Shape3d::Stair { kind, width, height, run, steps: steps as u32, railing: flag(cmd, p, "railing", true)? };
    let mut m = Model3d::new("Stair", Category3d::Stair, shape);
    if let Some(a) = towards(cmd, p, at.xy())? {
        m.placement = super::upright_at(at, a);
        return Ok(vec![m]);
    }
    Ok(vec![standing(cmd, p, at, m)?])
}

/// A path in space with its first point as the origin of the definition.
pub fn from_first(path: &[Vec3]) -> (Vec<Vec3>, bidcad_geom::Mat4) {
    let o = path.first().copied().unwrap_or(Vec3::ZERO);
    (path.iter().map(|q| *q - o).collect(), xf::translate(o))
}

pub fn build_railing(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "railing";
    let (mut path, closed, _) = super::profiles::path_param(cmd, s, p, elevation(cmd, s, p)?)?;
    if closed && let Some(f) = path.first().copied() {
        path.push(f);
    }
    let height = size_opt(cmd, p, "height")?.unwrap_or_else(|| length(s, 1000.0, 42.0));
    let (path, placement) = from_first(&path);
    let mut m = Model3d::new("Railing", Category3d::Railing, Shape3d::Railing { path, height, glass: flag(cmd, p, "glass", false)? });
    m.placement = placement;
    Ok(vec![m])
}

// ---------- structure ----------

/// A box or cylinder with its middle on the origin.
fn post(cmd: &str, p: &Value, width: f64, height: f64) -> Result<Shape3d> {
    if let Some(r) = super::radius(cmd, p)? {
        return Ok(Shape3d::Cylinder { radius: r, top_radius: r, height });
    }
    let w = size_opt(cmd, p, "width")?.unwrap_or(width);
    Ok(Shape3d::Box { size: Vec3::new(w, size_opt(cmd, p, "depth")?.unwrap_or(w), height) })
}

fn centred(mut m: Model3d) -> Model3d {
    if let Shape3d::Box { size } = &m.shape {
        m.placement = m.placement.mul(&xf::translate(Vec3::new(-size.x / 2.0, -size.y / 2.0, 0.0)));
    }
    m
}

pub fn build_column(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "column";
    let at = pt3(cmd, p, "at", elevation(cmd, s, p)?)?;
    let height = size_opt(cmd, p, "height")?.unwrap_or_else(|| storey(s));
    let m = centred(Model3d::new("Column", Category3d::Structure, post(cmd, p, length(s, 300.0, 12.0), height)?));
    Ok(vec![standing(cmd, p, at, m)?])
}

pub fn build_beam(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "beam";
    // Its top is level with the top of the walls unless told where.
    let z = num_opt(cmd, p, "elevation")?.unwrap_or_else(|| base_level(s) + storey(s));
    let (a, b) = (pt3(cmd, p, "from", z)?, pt3(cmd, p, "to", z)?);
    let along = b - a;
    if along.len() <= 1e-9 {
        return Err(bad(cmd, "The ends of the beam must be apart."));
    }
    let w = size_opt(cmd, p, "width")?.unwrap_or_else(|| length(s, 200.0, 8.0));
    let h = size_opt(cmd, p, "height")?.unwrap_or_else(|| length(s, 400.0, 16.0));
    let mut m = Model3d::new("Beam", Category3d::Structure, Shape3d::Box { size: Vec3::new(along.len(), w, h) });
    let x = along.normalized();
    let mut y = Vec3::Z.cross(x);
    if y.len() < 1e-9 {
        y = Vec3::new(0.0, 1.0, 0.0);
    }
    let y = y.normalized();
    m.placement = xf::frame(x, y, x.cross(y), a).mul(&xf::translate(Vec3::new(0.0, -w / 2.0, -h)));
    Ok(vec![m])
}

/// A pad under a column at `at`, or a strip along `points`, lines or walls. Its top is at the
/// level, and it goes down.
fn build_footing(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "footing";
    let z = elevation(cmd, s, p)?;
    let deep = size_opt(cmd, p, "height")?.unwrap_or_else(|| length(s, 300.0, 12.0));
    if p.get("at").is_some_and(|v| !v.is_null()) {
        let at = pt3(cmd, p, "at", z)?;
        let mut m = centred(Model3d::new("Footing", Category3d::Foundation, post(cmd, p, length(s, 1200.0, 48.0), deep)?));
        m.placement = xf::translate(Vec3::new(0.0, 0.0, -deep)).mul(&m.placement);
        return Ok(vec![standing(cmd, p, at, m)?]);
    }
    let width = size_opt(cmd, p, "width")?.unwrap_or_else(|| length(s, 600.0, 24.0));
    let k = WallKind { category: Category3d::Foundation, name: "Footing", thickness: width, height: deep, side: WallSide::Center };
    if p.get("points").is_none_or(Value::is_null) {
        // Under walls: along their middle line.
        let hs = targets(s, p)?;
        let d = s.doc()?;
        let mut out = Vec::new();
        for m in hs.iter().filter_map(|h| match &d.entity(*h)?.kind {
            EntityKind::Model3d(m) => Some(m),
            _ => None,
        }) {
            let Shape3d::Wall { path, closed, thickness, side, .. } = &m.shape else { continue };
            let (l, r) = faces(*side, *thickness);
            let line = Polyline { vertices: path.clone(), closed: *closed };
            let middle =
                if l + r == 0.0 { path.clone() } else { crate::cmd::modify::offset_polyline(&line, (l + r) / 2.0).unwrap_or_else(|| path.clone()) };
            let mut f = Model3d::new(
                k.name,
                k.category,
                Shape3d::Wall { path: middle, closed: *closed, thickness: width, height: deep, side: k.side, openings: Vec::new() },
            );
            let down = xf::translate(Vec3::new(0.0, 0.0, -deep));
            f.placement = down.mul(&m.placement);
            out.push(f);
        }
        if !out.is_empty() {
            return Ok(out);
        }
    }
    along(cmd, s, p, z - deep, &k)
}

// ---------- components ----------

/// How high above the floor things usually hang or stand, metres; `None`: on the ceiling.
pub fn usual_height(id: &str) -> Option<f64> {
    Some(match id {
        _ if catalogue::hangs(id) => return None,
        "cabinet.wall" => 1.4,
        "hood" => 1.55,
        "kitchen.sink" | "cooktop.gas" | "cooktop.electric" | "microwave" => 0.9,
        "tableware" | "books" | "vase" | "screen" | "lamp.table" => 0.75,
        "switch" => 1.05,
        "receptacle" => 0.3,
        "painting" | "picture" | "mirror" | "water.heater" | "panel.electrical" => 1.2,
        "meter.electric" | "meter.gas" => 0.8,
        "lamp.wall" => 1.6,
        "lamp.wall.outdoor" => 1.9,
        "towel.rail" | "urinal" => 0.5,
        _ => 0.0,
    })
}

/// The place against a wall nearest to `at`: the point on the face on that side, and the turn
/// that puts the back there.
pub fn against(m: &Model3d, at: Vec2) -> Option<(Vec2, f64, f64)> {
    let Shape3d::Wall { path, closed, thickness, side, .. } = &m.shape else { return None };
    if !plan::upright(&m.placement) {
        return None;
    }
    let local = xf::inverse(&m.placement)?.apply(at.to3(0.0)).xy();
    let w = WallPath::new(path, *closed);
    let on = w.project(local)?;
    let (p, dir) = w.at(on.offset)?;
    let (l, r) = faces(*side, *thickness);
    let face = if on.left >= (l + r) / 2.0 { l } else { r };
    let out = if face == l { dir.perp() } else { -dir.perp() };
    let q = p + dir.perp() * face;
    let world = |v: Vec2| m.placement.apply(v.to3(0.0)).xy();
    let normal = world(q + out) - world(q);
    Some((world(q), normal.angle() - std::f64::consts::FRAC_PI_2, world(q).dist(at)))
}

/// The nearest wall face within `reach` of a point.
fn nearest_face(s: &Session, at: Vec2, reach: f64) -> Option<(Vec2, f64)> {
    let near = Bounds2::new(at, at).expand(reach);
    let list = super::visible(s);
    let faces = list
        .iter()
        .filter(|(_, m)| matches!(m.shape, Shape3d::Wall { .. }) && plan::bounds2(m).intersects(&near))
        .filter_map(|(_, m)| against(m, at));
    // Inside a wall counts as on it.
    faces.filter(|(_, _, d)| *d <= reach).min_by(|a, b| a.2.total_cmp(&b.2)).map(|(q, a, _)| (q, a))
}

fn build_component(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "component";
    let id = super::text_param(cmd, p, "id")?;
    let c = catalogue::component(id).ok_or_else(|| {
        let near = catalogue::similar(id);
        let hint = if near.is_empty() { "model3d.components lists the ones there are".to_string() } else { format!("perhaps {}", near.join(", ")) };
        bad(cmd, format!("There is no component \"{id}\" in the library: {hint}."))
    })?;
    let mut params = std::collections::BTreeMap::new();
    if let Some(o) = p.get("params").filter(|v| !v.is_null()) {
        let o = o.as_object().ok_or_else(|| bad(cmd, "`params` must be an object of numbers"))?;
        for (k, v) in o {
            params.insert(k.clone(), catalogue::param_value(c, k, v).map_err(|what| bad(cmd, format!("`params.{k}` must be {what}")))?);
        }
    }
    for (key, short) in [("width", "w"), ("depth", "d"), ("height", "h")] {
        if let Some(v) = size_opt(cmd, p, key)? {
            params.insert(short.into(), v);
        }
    }
    let floor = elevation(cmd, s, p)?;
    let raised = match num_opt(cmd, p, "above")? {
        Some(v) => v,
        // Told where it goes: exactly there.
        None if num_opt(cmd, p, "elevation")?.is_some() => 0.0,
        None => usual_height(c.id).map_or_else(|| storey(s), |m| m * per_metre(s)),
    };
    let mut at = pt3(cmd, p, "at", floor + raised)?;
    let mut turn = angle_opt(cmd, p, "rotation")?.unwrap_or(0.0) + towards(cmd, p, at.xy())?.unwrap_or(0.0);
    let snapped = match super::model_param(cmd, s, p, "wall")? {
        Some((_, w)) => Some(against(&w, at.xy()).map(|(q, a, _)| (q, a)).ok_or_else(|| refused(cmd, "`wall` must be a standing wall."))?),
        None if flag(cmd, p, "snap", false)? => nearest_face(s, at.xy(), length(s, 400.0, 16.0)),
        None => None,
    };
    if let Some((q, a)) = snapped {
        at = q.to3(at.z);
        turn += a;
    }
    let mut m = Model3d::new(c.name, c.category, Shape3d::Component { id: c.id.into(), params });
    super::complete(s, &mut m);
    m.placement = super::upright_at(at, turn);
    Ok(vec![m])
}

/// The area of an outline less its holes.
pub fn area_of(p: &Profile3d) -> f64 {
    let one = |v: &[PolyVertex]| {
        let l = Polyline { vertices: v.to_vec(), closed: true };
        let a = l.area().abs();
        if a.is_finite() { a } else { shoelace(&v.iter().map(|v| v.p).collect::<Vec<_>>()).abs() }
    };
    (one(&p.outer) - p.holes.iter().map(|h| one(h)).sum::<f64>()).max(0.0)
}

// ---------- questions ----------

const SIDE: (&str, Q) = (
    "Side",
    Q::Choice {
        key: "side",
        msg: "Which face of the wall do the points run along?",
        options: &[("Center", "center"), ("Left", "left"), ("Right", "right")],
    },
);
const THICKNESS: (&str, Q) = ("Thickness", dist("thickness", "Specify wall thickness", 150.0, 6.0));
const STOREY: Def = Def::From(|s, _| Some(storey(s)));
const HEIGHT: (&str, Q) = ("Height", Q::Dist { key: "height", msg: "Specify height", def: STOREY, from: None });
const WALL: Guide = guide(
    "wall",
    &[Q::Points { key: "points", first: "Specify start point of the wall", next: "Specify next point", min: 2, close: true, rise: false }],
)
.options(&[THICKNESS, HEIGHT, SIDE, ELEVATION, MATERIAL])
.sticky()
.preview(build_wall);

/// Something to follow or fill was given another way than by a pick.
pub fn by_pick(a: &Map<String, Value>) -> bool {
    !a.contains_key("handles") && !a.contains_key("outline")
}
const INSIDE: Q = Q::If { when: by_pick, ask: &point("at", "Pick a point inside the room") };
pub const BY_OBJECTS: (&str, Q) = ("Objects", objects("Select closed outlines"));
pub const BY_OUTLINE: (&str, Q) =
    ("oUtline", Q::Points { key: "outline", first: "Specify first corner", next: "Specify next corner", min: 3, close: true, rise: false });
const FLOOR: Guide = guide("floor", &[INSIDE, dist("thickness", "Specify thickness", 200.0, 8.0)])
    .options(&[BY_OBJECTS, BY_OUTLINE, ELEVATION, MATERIAL])
    .preview(build_floor);
const CEILING: Guide = guide("ceiling", &[INSIDE, Q::Dist { key: "height", msg: "Specify height above the floor", def: STOREY, from: None }])
    .options(&[BY_OBJECTS, BY_OUTLINE, ELEVATION, MATERIAL])
    .preview(build_ceiling);
fn sloped(a: &Map<String, Value>) -> bool {
    a.get("kind").and_then(Value::as_str) != Some("flat")
}
const ROOF: Guide = guide(
    "roof",
    &[
        Q::If { when: by_pick, ask: &point("at", "Pick a point inside the building") },
        Q::Choice { key: "kind", msg: "Which kind of roof?", options: &[("Gable", "gable"), ("Hip", "hip"), ("Shed", "shed"), ("Flat", "flat")] },
        Q::If { when: sloped, ask: &guide::num("angle", "Specify slope in degrees", 30.0) },
        dist("overhang", "Specify overhang", 500.0, 18.0),
    ],
)
.options(&[
    BY_OBJECTS,
    BY_OUTLINE,
    ("Ridge", guide::num("ridge", "Specify direction of the ridge in degrees", 0.0)),
    ("Elevation", Q::Num { key: "elevation", msg: "Specify elevation of the eaves", def: Def::From(|s, _| Some(base_level(s) + storey(s))) }),
    MATERIAL,
])
.preview(build_roof);
const STAIR: Guide = guide(
    "stair",
    &[
        Q::Choice {
            key: "kind",
            msg: "Which kind of stair?",
            options: &[("Straight", "straight"), ("L-shaped", "lShaped"), ("U-shaped", "uShaped"), ("sPiral", "spiral")],
        },
        point("at", "Specify the left corner of the first step"),
        point_from("toward", "Specify the direction it climbs", "at"),
        dist("width", "Specify width", 1000.0, 40.0),
        Q::Dist { key: "height", msg: "Specify height from floor to floor", def: STOREY, from: None },
    ],
)
.options(&[
    ("Railing", Q::YesNo { key: "railing", msg: "With a railing?", default: true }),
    ("sTeps", Q::Num { key: "steps", msg: "Enter number of steps", def: Def::None }),
    ELEVATION,
    MATERIAL,
])
.preview(build_stair);
const RAILING: Guide = guide(
    "railing",
    &[Q::Points { key: "points", first: "Specify start point of the railing", next: "Specify next point", min: 2, close: true, rise: true }],
)
.options(&[
    ("Height", dist("height", "Specify height", 1000.0, 42.0)),
    ("Glass", Q::YesNo { key: "glass", msg: "Glass panels?", default: true }),
    ELEVATION,
    MATERIAL,
])
.sticky()
.preview(build_railing);
const COLUMN: Guide = guide(
    "column",
    &[
        point("at", "Specify centre of the column"),
        Q::If { when: |a| !a.contains_key("diameter"), ask: &dist("width", "Specify width", 300.0, 12.0) },
        Q::Dist { key: "height", msg: "Specify height", def: STOREY, from: None },
    ],
)
.options(&[
    ("Depth", dist("depth", "Specify depth", 300.0, 12.0)),
    ("rOund", dist("diameter", "Specify diameter", 300.0, 12.0)),
    ELEVATION,
    ROTATION,
    MATERIAL,
])
.preview(build_column);
const BEAM: Guide = guide(
    "beam",
    &[
        point("from", "Specify start point of the beam"),
        point_from("to", "Specify end point", "from"),
        dist("width", "Specify width", 200.0, 8.0),
        dist("height", "Specify height of the beam", 400.0, 16.0),
    ],
)
.options(&[
    ("Elevation", Q::Num { key: "elevation", msg: "Specify elevation of the top", def: Def::From(|s, _| Some(base_level(s) + storey(s))) }),
    MATERIAL,
])
.preview(build_beam);
fn strip(a: &Map<String, Value>) -> bool {
    !a.contains_key("handles")
}
const FOOTING: Guide = guide(
    "footing",
    &[
        Q::If {
            when: strip,
            ask: &Q::Points {
                key: "points",
                first: "Specify start point of the footing",
                next: "Specify next point",
                min: 2,
                close: true,
                rise: false,
            },
        },
        dist("width", "Specify width", 600.0, 24.0),
        dist("height", "Specify depth", 300.0, 12.0),
    ],
)
.options(&[("Walls", objects("Select walls or lines to put footings under")), ELEVATION, MATERIAL])
.preview(build_footing);
const COMPONENT: Guide = guide(
    "component",
    &[
        Q::Text { key: "id", msg: "Enter the component id (for example chair.dining)", optional: false },
        point("at", "Specify where it goes (near a wall it turns its back to it)"),
    ],
)
.options(&[
    ROTATION,
    ELEVATION,
    ("Above", Q::Num { key: "above", msg: "Specify height above the floor", def: Def::Num(0.0) }),
    ("Wall", object("wall", "Select the wall to put it against")),
    MATERIAL,
])
.fixed(&[("snap", true)])
.preview(build_component);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("wall", "Wall", |s, p| run_along(s, p, "wall", build_wall))
            .menu(&["3D", "Building", "Wall"])
            .alias(&["polysolid", "psolid"])
            .params(with_common!(
                "points: [[x, y, bulge?]] | handles (lines and polylines to follow), close?, thickness? | width?, height?, side? (left|center|right: the face of the wall the points run along, looking along them), keep?"
            ))
            .interactive(|_| guide::run(&WALL)),
        CommandSpec::new("floor", "Floor", |s, p| make(s, p, "floor", build_floor))
            .menu(&["3D", "Building", "Floor"])
            .alias(&["slab"])
            .params(with_common!("at: [x, y] (inside the room) | handles (closed outlines) | outline: [[x, y, bulge?]], holes?, thickness? (down from the elevation)"))
            .interactive(|_| guide::run(&FLOOR)),
        CommandSpec::new("ceiling", "Ceiling", |s, p| make(s, p, "ceiling", build_ceiling))
            .menu(&["3D", "Building", "Ceiling"])
            .params(with_common!("at: [x, y] (inside the room) | handles (closed outlines) | outline: [[x, y, bulge?]], holes?, height? (above the elevation), thickness?"))
            .interactive(|_| guide::run(&CEILING)),
        CommandSpec::new("roof", "Roof", |s, p| make(s, p, "roof", build_roof))
            .menu(&["3D", "Building", "Roof"])
            .params(with_common!(
                "at: [x, y] (inside the building) | handles (closed outlines) | outline: [[x, y]], kind? (gable|hip|shed|flat), angle? (degrees) | slope? (rise per unit), overhang?, thickness?, ridge? (direction, degrees)"
            ))
            .interactive(|_| guide::run(&ROOF)),
        CommandSpec::new("stair", "Stair", |s, p| make(s, p, "stair", build_stair))
            .menu(&["3D", "Building", "Stair"])
            .params(with_common!(
                "at: [x, y, z?] (left corner of the first step), toward?: [x, y] (the way it climbs), kind? (straight|lShaped|uShaped|spiral), width?, height?, run?, steps?, railing? (true)"
            ))
            .interactive(|_| guide::run(&STAIR)),
        CommandSpec::new("railing", "Railing", |s, p| make(s, p, "railing", build_railing))
            .menu(&["3D", "Building", "Railing"])
            .params(with_common!("points: [[x, y, z?]] | path: handle, close?, height?, glass?"))
            .interactive(|_| guide::run(&RAILING)),
        CommandSpec::new("column", "Column", |s, p| make(s, p, "column", build_column))
            .menu(&["3D", "Building", "Column"])
            .params(with_common!("at: [x, y, z?] (centre of the base), width?, depth? | radius | diameter, height?"))
            .interactive(|_| guide::run(&COLUMN)),
        CommandSpec::new("beam", "Beam", |s, p| make(s, p, "beam", build_beam))
            .menu(&["3D", "Building", "Beam"])
            .params(with_common!("from: [x, y, z?], to: [x, y, z?] (along the middle of its top), width?, height?"))
            .interactive(|_| guide::run(&BEAM)),
        CommandSpec::new("footing", "Footing", |s, p| run_along(s, p, "footing", build_footing))
            .menu(&["3D", "Building", "Footing"])
            .params(with_common!("points: [[x, y, bulge?]] | handles (walls or lines) | at: [x, y] (a pad), width?, depth? (of a pad), radius? (round pad), height? (how deep)"))
            .interactive(|_| guide::run(&FOOTING)),
        CommandSpec::new("component", "Place Component", |s, p| make(s, p, "component", build_component))
            .menu(&["3D", "Components", "Place Component"])
            .params(with_common!(
                "id (see model3d.components), at: [x, y, z?], toward?: [x, y] (where its front faces), above? (height over the level), wall?: handle | snap? (back to the nearest wall), width?, depth?, height?, params?: {name: number}"
            ))
            .interactive(|_| guide::run(&COMPONENT)),
    ]
}
