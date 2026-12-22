//! Solids from drawings in the plan: extrude, press or pull, revolve, sweep, loft, and objects
//! with thickness made solid.

use bidcad_doc::{Category3d, Entity, EntityKind, Handle, LoftSection3d, Model3d, Profile3d, Shape3d};
use bidcad_geom::{Mat4, PolyVertex, Polyline, Segment, Vec2, Vec3, point_in_polygon, shoelace};
use serde_json::{Value, json};

use super::guide::{self, Def, Guide, Q, guide, num, object, objects, point, point_from};
use super::{angle_opt, deletes_sources, elevation, flag, in_model_space, length, num_opt, pick, pts3, size_opt, with_common, xf};
use crate::cmd::{CommandSpec, bad, curves, refused, targets};
use crate::{Result, Session};

/// A closed area of the plan, where it lies and what it was drawn with.
#[derive(Clone, Debug, Default)]
pub struct Area {
    pub profile: Profile3d,
    pub z: f64,
    pub sources: Vec<Handle>,
}

/// Width plus height of the box around some points.
fn spread(pts: &[Vec2]) -> f64 {
    let b = bidcad_geom::Bounds2::from_points(pts.iter().copied());
    if b.is_empty() { 0.0 } else { b.width() + b.height() }
}

const MAX_CHAIN: usize = 20_000;

/// The loops of a closed object, and its elevation.
fn closed_loops(e: &Entity) -> Option<(Vec<Vec<PolyVertex>>, f64)> {
    let dots = |pts: Vec<Vec2>| pts.into_iter().map(PolyVertex::new).collect::<Vec<_>>();
    Some(match &e.kind {
        EntityKind::Circle(c) => {
            let (o, r) = (c.center.xy(), c.radius);
            (vec![vec![PolyVertex::with_bulge(o - Vec2::X * r, 1.0), PolyVertex::with_bulge(o + Vec2::X * r, 1.0)]], c.center.z)
        }
        EntityKind::LwPolyline(p) => {
            let mut v = p.vertices.clone();
            let back = v.len() > 2 && v.first().zip(v.last()).is_some_and(|(a, b)| a.p.near(b.p, 1e-9));
            if !p.closed && !back {
                return None;
            }
            if back {
                v.pop();
            }
            (vec![v], p.elevation)
        }
        EntityKind::Polyline3d(p) => {
            let mut v = p.points.clone();
            let back = v.len() > 3 && v.first().zip(v.last()).is_some_and(|(a, b)| (*a - *b).len() < 1e-9);
            if back {
                v.pop();
            }
            let z = v.first()?.z;
            if !(p.closed || back) || v.iter().any(|q| (q.z - z).abs() > 1e-6 * (1.0 + z.abs())) {
                return None;
            }
            (vec![dots(v.iter().map(|q| q.xy()).collect())], z)
        }
        EntityKind::Ellipse(el) => {
            let g = bidcad_geom::Ellipse { center: el.center.xy(), major: el.major.xy(), ratio: el.ratio, start: el.start, end: el.end };
            if !g.is_full() {
                return None;
            }
            let mut pts = Vec::new();
            g.tessellate(el.major.xy().len() * 5e-4, &mut pts);
            pts.pop();
            (vec![dots(pts)], el.center.z)
        }
        EntityKind::Spline(sp) if sp.closed => {
            let b = spread(&sp.tessellate(1.0));
            let mut pts = sp.tessellate((b * 1e-4).max(1e-9));
            if pts.len() > 2 && pts.first().zip(pts.last()).is_some_and(|(a, b)| a.near(*b, b.len().max(1.0) * 1e-9)) {
                pts.pop();
            }
            (vec![dots(pts)], 0.0)
        }
        EntityKind::Region(r) => (r.loops.iter().map(|l| l.vertices.clone()).collect(), 0.0),
        EntityKind::Hatch(h) => (h.loops.iter().map(|l| l.vertices.clone()).collect(), 0.0),
        EntityKind::Solid(q) | EntityKind::Trace(q) => {
            let [a, b, c, d] = q.corners;
            let mut v = vec![a.xy(), b.xy(), d.xy(), c.xy()];
            v.dedup_by(|a, b| a.near(*b, 1e-12));
            (vec![dots(v)], a.z)
        }
        EntityKind::Wipeout(w) => (vec![dots(w.boundary.clone())], 0.0),
        _ => return None,
    })
}

/// Open lines and arcs joined end to end into closed outlines.
fn chained(open: &[(Handle, Vec<Segment>, f64)]) -> Vec<(Vec<PolyVertex>, f64, Vec<Handle>)> {
    let mut left: Vec<(Handle, Segment, f64)> = open.iter().flat_map(|(h, s, z)| s.iter().map(|s| (*h, *s, *z))).take(MAX_CHAIN).collect();
    let size = left.iter().map(|(_, s, _)| s.len()).fold(0.0, f64::max);
    let tol = size * 1e-6 + 1e-9;
    let mut out = Vec::new();
    while let Some((h, first, z)) = left.pop() {
        let mut chain = vec![first];
        let mut used = vec![h];
        while let Some(end) = chain.last().map(Segment::end) {
            if chain.first().is_some_and(|f| f.start().near(end, tol)) && (chain.len() > 1) {
                break;
            }
            let Some(i) = left.iter().position(|(_, s, _)| s.start().near(end, tol) || s.end().near(end, tol)) else { break };
            let (h, s, _) = left.swap_remove(i);
            chain.push(if s.start().near(end, tol) { s } else { s.reversed() });
            if !used.contains(&h) {
                used.push(h);
            }
        }
        let closes = chain.len() > 1 && chain.first().zip(chain.last()).is_some_and(|(a, b)| a.start().near(b.end(), tol));
        if closes {
            let bulge = |s: &Segment| match s {
                Segment::Line(_) => 0.0,
                Segment::Arc { arc, ccw } => bidcad_geom::arc_to_bulge(if *ccw { arc.sweep() } else { -arc.sweep() }),
            };
            out.push((chain.iter().map(|s| PolyVertex::with_bulge(s.start(), bulge(s))).collect(), z, used));
        }
    }
    out
}

fn dots(v: &[PolyVertex]) -> Vec<Vec2> {
    let l = Polyline { vertices: v.to_vec(), closed: true };
    let b = l.bounds();
    l.tessellate(((b.width() + b.height()) * 1e-3).max(1e-9))
}

/// Put loops that lie inside others as their holes.
fn nested(loops: Vec<(Vec<PolyVertex>, f64, Vec<Handle>)>) -> Vec<Area> {
    let shapes: Vec<(Vec<Vec2>, f64)> = loops.iter().map(|(v, ..)| dots(v)).map(|p| (shoelace(&p).abs(), p)).map(|(a, p)| (p, a)).collect();
    let inside = |i: usize, j: usize| {
        let (Some((a, area)), Some((b, bigger))) = (shapes.get(i), shapes.get(j)) else { return false };
        i != j && bigger > area && bidcad_geom::region::interior_point(a).is_some_and(|p| point_in_polygon(b, p))
    };
    let n = loops.len();
    let depth: Vec<usize> = (0..n).map(|i| (0..n).filter(|j| inside(i, *j)).count()).collect();
    let mut areas: Vec<(usize, Area)> = Vec::new();
    for (i, (v, z, sources)) in loops.iter().enumerate() {
        if depth.get(i).is_some_and(|d| d % 2 == 0) {
            areas.push((i, Area { profile: Profile3d { outer: v.clone(), holes: Vec::new() }, z: *z, sources: sources.clone() }));
        }
    }
    for (i, (v, _, sources)) in loops.iter().enumerate() {
        let Some(d) = depth.get(i).filter(|d| *d % 2 == 1) else { continue };
        if let Some((_, a)) = areas.iter_mut().find(|(j, _)| depth.get(*j) == Some(&(d - 1)) && inside(i, *j)) {
            a.profile.holes.push(v.clone());
            a.sources.extend(sources);
        }
    }
    areas.into_iter().map(|(_, a)| a).collect()
}

/// The closed areas drawn by these objects. Lines and arcs that join end to end count as one
/// outline, and an outline inside another is a hole in it.
pub fn areas_of(cmd: &str, s: &Session, hs: &[Handle]) -> Result<Vec<Area>> {
    let d = s.doc()?;
    let mut loops = Vec::new();
    let mut open = Vec::new();
    for h in hs {
        let Some(e) = d.entity(*h) else { return Err(refused(cmd, format!("There is no object {} in the drawing.", h.hex()))) };
        if let Some((l, z)) = closed_loops(e) {
            loops.extend(l.into_iter().map(|v| (v, z, vec![*h])));
        } else if matches!(e.kind, EntityKind::Line(_) | EntityKind::Arc(_) | EntityKind::LwPolyline(_)) {
            let segs = e.kind.prims().into_iter().filter_map(|p| if let bidcad_doc::Prim::Seg(s) = p { Some(s) } else { None }).collect();
            open.push((*h, segs, height_of(e)));
        }
    }
    loops.extend(chained(&open));
    let areas = nested(loops);
    if areas.is_empty() {
        return Err(refused(cmd, "Select a closed outline: a closed polyline, circle, ellipse, region, or lines that join end to end."));
    }
    Ok(areas)
}

/// The elevation an object is drawn at.
pub fn height_of(e: &Entity) -> f64 {
    let z = match &e.kind {
        EntityKind::Line(l) => l.a.z,
        EntityKind::Arc(a) => a.center.z,
        EntityKind::Circle(c) => c.center.z,
        EntityKind::Ellipse(c) => c.center.z,
        EntityKind::LwPolyline(p) => p.elevation,
        EntityKind::Polyline3d(p) => p.points.first().map_or(0.0, |p| p.z),
        EntityKind::Model3d(m) => m.origin().z,
        _ => 0.0,
    };
    if z.is_finite() { z } else { 0.0 }
}

/// The areas a command was given: `outline` (with `holes`), a point `at` inside a boundary, or
/// objects. `z` replaces the elevation of areas given by points.
pub fn areas(cmd: &str, s: &Session, p: &Value) -> Result<Vec<Area>> {
    let base = elevation(cmd, s, p)?;
    let fixed = num_opt(cmd, p, "elevation")?;
    if let Some(o) = p.get("outline").filter(|v| !v.is_null()) {
        let profile = outline_param(cmd, o, p.get("holes"))?;
        return Ok(vec![Area { profile, z: base, sources: Vec::new() }]);
    }
    if let Some(at) = pick(cmd, p, "at")? {
        return Ok(vec![Area { z: base, ..super::building::area_at(cmd, s, at)? }]);
    }
    let hs = targets(s, p)?;
    if hs.is_empty() {
        return Err(bad(cmd, "Give `handles`, a point `at` inside a boundary, or an `outline`."));
    }
    let mut v = areas_of(cmd, s, &hs)?;
    for a in &mut v {
        a.z = match fixed {
            Some(z) => z,
            // Drawings in the plan are at zero: they stand on the current level.
            None if a.z == 0.0 => base,
            None => a.z,
        };
    }
    Ok(v)
}

/// `[[x, y, bulge?], ...]` with optional holes.
pub fn outline_param(cmd: &str, v: &Value, holes: Option<&Value>) -> Result<Profile3d> {
    let mut o =
        json!({ "type": "slab", "thickness": 1.0, "profile": { "outer": v, "holes": holes.filter(|h| !h.is_null()).cloned().unwrap_or(json!([])) } });
    super::check::normalize_shape(&mut o, 0);
    let profile = o.get_mut("profile").map(Value::take).unwrap_or_default();
    serde_json::from_value(profile).map_err(|_| bad(cmd, "`outline` must be a list of points: [x, y] or [x, y, bulge]"))
}

/// Every area of a command as a solid, remembering which objects it came from.
pub fn from_areas(s: &mut Session, p: &Value, cmd: &str, build: super::Build) -> Result<Value> {
    in_model_space(cmd, s)?;
    let delete = deletes_sources(cmd, s, p)?;
    // Only what was really used: areas() reads the same parameters as `build`.
    let used: Vec<Handle> = if delete && p.get("outline").is_none() && p.get("at").is_none() {
        areas_of(cmd, s, &targets(s, p)?)?.into_iter().flat_map(|a| a.sources).collect()
    } else {
        Vec::new()
    };
    let r = super::make(s, p, cmd, build)?;
    delete_unique(s, cmd, used)?;
    Ok(r)
}

fn delete_unique(s: &mut Session, cmd: &str, mut hs: Vec<Handle>) -> Result<()> {
    hs.sort_unstable();
    hs.dedup();
    super::delete_sources(s, cmd, &hs)
}

// ---------- extrude ----------

fn extruded(cmd: &str, p: &Value, a: Area, h: f64) -> Result<Model3d> {
    let taper = angle_opt(cmd, p, "taper")?.unwrap_or(0.0);
    let mut m = Model3d::new("Extrusion", Category3d::Generic, Shape3d::Extrude { profile: a.profile, height: h, taper });
    m.placement = xf::translate(Vec3::new(0.0, 0.0, a.z));
    if let Some(v) = super::pt3_opt(cmd, p, "direction", 0.0)? {
        if v.z.abs() <= 1e-9 * v.len() || v.len() <= 1e-12 {
            return Err(bad(cmd, "`direction` must climb or go down: give it a z that is not zero"));
        }
        // The profile stays level while it slides along the direction.
        m.placement = m.placement.mul(&xf::frame(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), v * (1.0 / v.z), Vec3::ZERO));
    }
    Ok(m)
}

fn build_extrude(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "extrude";
    let by_direction = super::pt3_opt(cmd, p, "direction", 0.0)?.map(|v| v.z);
    let h = num_opt(cmd, p, "height")?.or(by_direction).filter(|h| h.abs() > 1e-9);
    let h = h.ok_or_else(|| bad(cmd, "`height` (a number, not zero) is required"))?;
    areas(cmd, s, p)?.into_iter().map(|a| extruded(cmd, p, a, h)).collect()
}

// ---------- press or pull ----------

/// How a solid gets taller by `d` (its top moves; the base stays).
fn pulled(m: &mut Model3d, d: f64) -> bool {
    let grow = |h: &mut f64| {
        *h += d;
        *h > 1e-9
    };
    match &mut m.shape {
        Shape3d::Box { size } | Shape3d::Wedge { size } => grow(&mut size.z),
        Shape3d::Cylinder { height, .. } | Shape3d::Pyramid { height, .. } | Shape3d::Wall { height, .. } | Shape3d::Railing { height, .. } => {
            grow(height)
        }
        Shape3d::Extrude { height, .. } => {
            *height += d;
            height.abs() > 1e-9
        }
        Shape3d::Slab { thickness, .. } => {
            m.placement = m.placement.mul(&xf::translate(Vec3::new(0.0, 0.0, d)));
            grow(thickness)
        }
        _ => false,
    }
}

fn run_presspull(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "presspull";
    in_model_space(cmd, s)?;
    let d = num_opt(cmd, p, "height")?.filter(|h| h.abs() > 1e-9).ok_or_else(|| bad(cmd, "`height` (a number, not zero) is required"))?;
    let at = pick(cmd, p, "at")?;
    // A solid under the point, or named, grows; anything else is a boundary to extrude.
    let solid = match at {
        Some(at) => super::query::under(s, at).map(|(h, m)| vec![(h, m)]).unwrap_or_default(),
        None => {
            let hs = targets(s, p)?;
            let d = s.doc()?;
            let all = hs.iter().filter_map(|h| match &d.entity(*h)?.kind {
                EntityKind::Model3d(m) => Some((*h, (**m).clone())),
                _ => None,
            });
            all.collect()
        }
    };
    if !solid.is_empty() {
        return super::change(s, cmd, solid, |m| {
            if pulled(m, d) { Ok(()) } else { Err(refused(cmd, "That solid cannot be pulled this far: use a smaller height, or edit its sizes.")) }
        });
    }
    from_areas(s, &super::with(p, "keep", p.get("keep").cloned().unwrap_or(json!(true))), "presspull", |s, p| {
        let h = num_opt("presspull", p, "height")?.unwrap_or(0.0);
        areas("presspull", s, p)?.into_iter().map(|a| extruded("presspull", p, a, h)).collect()
    })
}

// ---------- revolve ----------

/// The axis of a revolution: two points, or a line of the drawing.
fn axis(cmd: &str, s: &Session, p: &Value) -> Result<(Vec2, Vec2)> {
    let ends = match p.get("axis") {
        Some(Value::Array(a)) => match a.as_slice() {
            [a, b] => super::pt3_value(a, 0.0).zip(super::pt3_value(b, 0.0)).map(|(a, b)| (a.xy(), b.xy())),
            _ => None,
        },
        Some(v) => curves::handle_value(v).and_then(|h| match &s.doc().ok()?.entity(h)?.kind {
            EntityKind::Line(l) => Some((l.a.xy(), l.b.xy())),
            _ => None,
        }),
        None => pick(cmd, p, "from")?.zip(pick(cmd, p, "to")?),
    };
    let (a, b) = ends.ok_or_else(|| bad(cmd, "`axis` must be two points ([[x, y], [x, y]]) or the handle of a line"))?;
    if a.dist(b) <= 1e-9 {
        return Err(bad(cmd, "The two points of the axis must be apart."));
    }
    Ok((a, b))
}

fn build_revolve(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "revolve";
    let (a, b) = axis(cmd, s, p)?;
    let dir = (b - a).normalized();
    let angle = angle_opt(cmd, p, "angle")?.unwrap_or(bidcad_geom::TAU);
    let upright = flag(cmd, p, "upright", false)?;
    let hs_z = elevation(cmd, s, p)?;
    let mut out = Vec::new();
    for area in areas(cmd, s, p)? {
        // Which side of the axis the outline is on.
        let b = Polyline { vertices: area.profile.outer.clone(), closed: true }.bounds();
        let side = if dir.cross(b.center() - a) < 0.0 { 1.0 } else { -1.0 };
        let turn = |v: &PolyVertex| {
            let q = v.p - a;
            // Distance to the axis across, height along it; the bulge keeps or changes its turn.
            PolyVertex::with_bulge(Vec2::new(-dir.cross(q) * side, dir.dot(q)), v.bulge * side)
        };
        let profile = Profile3d {
            outer: area.profile.outer.iter().map(turn).collect(),
            holes: area.profile.holes.iter().map(|h| h.iter().map(turn).collect()).collect(),
        };
        let mut m = Model3d::new("Revolution", Category3d::Generic, Shape3d::Revolve { profile, angle });
        let z = Vec3::new(dir.x, dir.y, 0.0);
        let x = Vec3::new(dir.y * side, -dir.x * side, 0.0);
        m.placement = if upright { super::upright_at(a.to3(hs_z), 0.0) } else { xf::frame(x, z.cross(x), z, a.to3(area.z)) };
        out.push(m);
    }
    Ok(out)
}

// ---------- sweep ----------

/// The points of a path: `points`, or an object of the drawing.
pub fn path_param(cmd: &str, s: &Session, p: &Value, base: f64) -> Result<(Vec<Vec3>, bool, Option<Handle>)> {
    if p.get("points").is_some_and(|v| !v.is_null()) {
        let closed = flag(cmd, p, "close", false)?;
        return Ok((distinct(pts3(cmd, p, "points", base)?), closed, None));
    }
    let Some(v) = p.get("path").filter(|v| !v.is_null()) else {
        return Err(bad(cmd, "Give the `points` of the path, or `path`: the handle of a line, polyline, arc or spline."));
    };
    if v.is_array() {
        let closed = flag(cmd, p, "close", false)?;
        return Ok((distinct(pts3(cmd, p, "path", base)?), closed, None));
    }
    let h = curves::handle_value(v).ok_or_else(|| bad(cmd, "`path` must be an object handle or a list of points"))?;
    let e = s.doc()?.entity(h).ok_or_else(|| refused(cmd, format!("There is no object {} in the drawing.", h.hex())))?;
    let (pts, closed) = path_of(e).ok_or_else(|| refused(cmd, "The path must be a line, polyline, arc, circle, ellipse, spline or helix."))?;
    let lift = |q: Vec3| if q.z == 0.0 { Vec3::new(q.x, q.y, base) } else { q };
    let level = pts.iter().all(|q| q.z == 0.0);
    Ok((distinct(if level { pts.into_iter().map(lift).collect() } else { pts }), closed, Some(h)))
}

fn distinct(pts: Vec<Vec3>) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::with_capacity(pts.len());
    for p in pts {
        if !out.last().is_some_and(|l| (*l - p).len() < 1e-9) {
            out.push(p);
        }
    }
    out
}

/// A curve as points in space, and whether it is closed.
pub fn path_of(e: &Entity) -> Option<(Vec<Vec3>, bool)> {
    let smooth = |pl: Polyline, z: f64| {
        let b = pl.bounds();
        let tol = ((b.width() + b.height()) * 2e-4).max(1e-9);
        (pl.tessellate(tol).into_iter().map(|p| p.to3(z)).collect::<Vec<_>>(), pl.closed)
    };
    Some(match &e.kind {
        EntityKind::Line(l) => (vec![l.a, l.b], false),
        EntityKind::Polyline3d(p) => (p.points.clone(), p.closed),
        EntityKind::LwPolyline(p) => smooth(Polyline { vertices: p.vertices.clone(), closed: p.closed }, p.elevation),
        EntityKind::Arc(a) => {
            let arc = bidcad_geom::Arc::new(a.center.xy(), a.radius, a.start, a.end);
            let mut pts = Vec::new();
            arc.tessellate(a.radius * 1e-3, &mut pts);
            (pts.into_iter().map(|p| p.to3(a.center.z)).collect(), false)
        }
        EntityKind::Circle(_) | EntityKind::Ellipse(_) => {
            let (l, z) = closed_loops(e)?;
            smooth(Polyline { vertices: l.into_iter().next()?, closed: true }, z)
        }
        EntityKind::Spline(sp) => {
            let size = spread(&sp.tessellate(1.0));
            (sp.tessellate((size * 2e-4).max(1e-9)).into_iter().map(|p| p.to3(0.0)).collect(), sp.closed)
        }
        EntityKind::Helix(h) => {
            let n = ((h.turns.abs() * 32.0).ceil().clamp(8.0, 5000.0)) as usize;
            let at = |i: usize| {
                let t = i as f64 / n as f64;
                let a = h.start_angle + bidcad_geom::TAU * h.turns * t * if h.ccw { 1.0 } else { -1.0 };
                let r = h.base_radius + (h.top_radius - h.base_radius) * t;
                (h.center.xy() + Vec2::from_angle(a) * r).to3(h.center.z + h.height * t)
            };
            ((0..=n).map(at).collect(), false)
        }
        _ => return None,
    })
}

/// An outline moved so that `about` is its origin.
fn centred(p: &Profile3d, about: Vec2) -> Profile3d {
    let shift = |v: &PolyVertex| PolyVertex::with_bulge(v.p - about, v.bulge);
    Profile3d { outer: p.outer.iter().map(shift).collect(), holes: p.holes.iter().map(|h| h.iter().map(shift).collect()).collect() }
}

fn build_sweep(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "sweep";
    let base = elevation(cmd, s, p)?;
    let (path, closed, _) = path_param(cmd, s, p, base)?;
    let corner = num_opt(cmd, p, "corner")?.unwrap_or(0.0);
    let about = pick(cmd, p, "base")?;
    let made = areas(cmd, s, p)?.into_iter().map(|a| {
        let b = Polyline { vertices: a.profile.outer.clone(), closed: true };
        let middle = about.or_else(|| b.centroid()).unwrap_or_else(|| b.bounds().center());
        let shape = Shape3d::Sweep { profile: centred(&a.profile, middle), path: path.clone(), closed, corner };
        Model3d::new("Sweep", Category3d::Generic, shape)
    });
    Ok(made.collect())
}

// ---------- loft ----------

fn build_loft(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "loft";
    let hs = targets(s, p)?;
    // One outline from each object, in the order they were given.
    let mut list = Vec::new();
    for h in &hs {
        list.extend(areas_of(cmd, s, &[*h])?.into_iter().take(1));
    }
    if list.len() < 2 {
        return Err(refused(cmd, "Select at least two closed outlines, from the lowest to the highest."));
    }
    let base = elevation(cmd, s, p)?;
    let given: Option<Vec<f64>> = match p.get("elevations") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let z: Option<Vec<f64>> = v.as_array().and_then(|a| a.iter().map(|v| v.as_f64().filter(|v| bidcad_geom::in_range(*v))).collect());
            Some(
                z.filter(|z| z.len() == list.len())
                    .ok_or_else(|| bad(cmd, format!("`elevations` must be {} numbers, one for each outline", list.len())))?,
            )
        }
    };
    let height = size_opt(cmd, p, "height")?;
    let level = list.iter().all(|a| list.first().is_some_and(|f| (f.z - a.z).abs() < 1e-9));
    let steps = (list.len() - 1) as f64;
    let z = |i: usize, a: &Area| match (&given, height, level) {
        (Some(g), ..) => g.get(i).copied().unwrap_or(a.z),
        // Outlines drawn on the same level are spread evenly over the height.
        (None, Some(h), true) => base + h * i as f64 / steps,
        (None, None, true) => base + length(s, 3000.0, 120.0) * i as f64 / steps,
        (None, _, false) => a.z,
    };
    // The definition starts at the first outline, so the solid turns and scales about it.
    let origin =
        list.first().map(|a| Polyline { vertices: a.profile.outer.clone(), closed: true }.bounds().center().to3(z(0, a))).unwrap_or(Vec3::ZERO);
    let sections = list
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let about = Polyline { vertices: a.profile.outer.clone(), closed: true }.bounds().center();
            LoftSection3d { outline: centred(&a.profile, about).outer, placement: xf::translate(about.to3(z(i, a)) - origin) }
        })
        .collect();
    let mut m = Model3d::new("Loft", Category3d::Generic, Shape3d::Loft { sections, ruled: flag(cmd, p, "ruled", false)? });
    m.placement = xf::translate(origin);
    Ok(vec![m])
}

/// Sweep and loft delete what they were made from by the same rule as extrude.
fn run_from_objects(s: &mut Session, p: &Value, cmd: &str, build: super::Build) -> Result<Value> {
    in_model_space(cmd, s)?;
    let used = if deletes_sources(cmd, s, p)? && p.get("outline").is_none() && p.get("at").is_none() { targets(s, p)? } else { Vec::new() };
    let r = super::make(s, p, cmd, build)?;
    delete_unique(s, cmd, used)?;
    Ok(r)
}

// ---------- objects with thickness ----------

fn build_convert(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "convtosolid";
    let given = num_opt(cmd, p, "height")?.filter(|h| h.abs() > 1e-9);
    let d = s.doc()?;
    let tall = |h: &Handle| d.entity(*h).map(|e| e.common.thickness).filter(|t| t.is_finite() && t.abs() > 1e-9);
    let mut out = Vec::new();
    for a in areas(cmd, s, p)? {
        let h = given.or_else(|| a.sources.iter().find_map(tall));
        let h = h.ok_or_else(|| refused(cmd, "These objects have no thickness: give a height."))?;
        out.push(extruded(cmd, p, a, h)?);
    }
    Ok(out)
}

// ---------- shell ----------

/// The inside of a solid, `t` away from its faces.
fn hollow(shape: &Shape3d, t: f64, top: bool, bottom: bool) -> Option<(Shape3d, Mat4)> {
    // An open side is cut through, a little beyond the face.
    let over = t.max(1e-6);
    let low = if bottom { -over } else { t };
    let deep = |h: f64| h - low + if top { over } else { -t };
    let lift = |x: f64, y: f64| xf::translate(Vec3::new(x, y, low));
    match shape {
        Shape3d::Box { size } => {
            let s = Vec3::new(size.x - 2.0 * t, size.y - 2.0 * t, deep(size.z));
            (s.x > 1e-9 && s.y > 1e-9 && s.z > 1e-9).then(|| (Shape3d::Box { size: s }, lift(t, t)))
        }
        Shape3d::Cylinder { radius, top_radius, height } if (radius - top_radius).abs() < 1e-9 => {
            let (r, h) = (radius - t, deep(*height));
            (r > 1e-9 && h > 1e-9).then(|| (Shape3d::Cylinder { radius: r, top_radius: r, height: h }, lift(0.0, 0.0)))
        }
        Shape3d::Sphere { radius } => (radius - t > 1e-9).then(|| (Shape3d::Sphere { radius: radius - t }, Mat4::IDENTITY)),
        Shape3d::Extrude { profile, height, taper } if *taper == 0.0 && *height > 0.0 && profile.holes.is_empty() => {
            let line = Polyline { vertices: profile.outer.clone(), closed: true };
            let inward = if shoelace(&dots(&profile.outer)) > 0.0 { t } else { -t };
            let outer = crate::cmd::modify::offset_polyline(&line, inward)?;
            let inner = Polyline { vertices: outer.clone(), closed: true };
            let h = deep(*height);
            let smaller = shoelace(&dots(&outer)) * shoelace(&dots(&profile.outer)) > 0.0 && inner.area().abs() < line.area().abs();
            (smaller && h > 1e-9)
                .then(|| (Shape3d::Extrude { profile: Profile3d { outer, holes: Vec::new() }, height: h, taper: 0.0 }, lift(0.0, 0.0)))
        }
        _ => None,
    }
}

fn run_shell(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "shell3d";
    let t = super::size_req(cmd, p, "thickness")?;
    let open = p.get("open").and_then(Value::as_str).unwrap_or("top").trim().to_ascii_lowercase();
    let (top, bottom) = match open.as_str() {
        "top" => (true, false),
        "bottom" => (false, true),
        "both" => (true, true),
        "none" | "" => (false, false),
        _ => return Err(bad(cmd, "`open` must be one of: top, bottom, both, none")),
    };
    let list = super::models(cmd, s, p)?;
    super::change(s, cmd, list, |m| {
        let (inside, at) = hollow(&m.shape, t, top, bottom).ok_or_else(|| {
            refused(cmd, "Only boxes, cylinders, spheres and straight extrusions thicker than two shells can be hollowed: use a thinner shell, or subtract a smaller solid.")
        })?;
        let base = bidcad_doc::Placed3d { shape: std::mem::take(&mut m.shape), placement: Mat4::IDENTITY };
        m.shape = Shape3d::Boolean {
            op: bidcad_doc::BoolOp::Subtract,
            base: Box::new(base),
            tools: vec![bidcad_doc::Placed3d { shape: inside, placement: at }],
        };
        Ok(())
    })
}

const HEIGHT: Q = Q::Num { key: "height", msg: "Specify height", def: Def::From(|s, _| Some(super::storey(s))) };
const TAPER: (&str, Q) = ("Taper", num("taper", "Specify taper angle in degrees", 0.0));
const EXTRUDE: Guide = guide("extrude", &[objects("Select closed outlines to extrude"), HEIGHT]).options(&[TAPER, guide::ELEVATION, guide::MATERIAL]);
const PRESSPULL: Guide =
    guide("presspull", &[point("at", "Pick inside a closed area, or on a solid"), HEIGHT]).options(&[guide::ELEVATION, guide::MATERIAL]);
const REVOLVE: Guide = guide(
    "revolve",
    &[
        objects("Select closed outlines to revolve"),
        point("from", "Specify start point of the axis"),
        point_from("to", "Specify end point of the axis", "from"),
        num("angle", "Specify angle of revolution in degrees", 360.0),
    ],
)
.options(&[
    ("Upright", Q::YesNo { key: "upright", msg: "Stand the result upright, with the axis vertical?", default: true }),
    guide::ELEVATION,
    guide::MATERIAL,
])
.preview(build_revolve);
const SWEEP: Guide =
    guide("sweep", &[objects("Select the closed outline to sweep"), object("path", "Select the path")]).options(&[guide::ELEVATION, guide::MATERIAL]);
const LOFT: Guide = guide(
    "loft",
    &[
        objects("Select closed outlines, from the lowest to the highest"),
        Q::Dist { key: "height", msg: "Specify total height", def: Def::Len(3000.0, 120.0), from: None },
    ],
)
.options(&[guide::ELEVATION, guide::MATERIAL]);
const CONVERT: Guide = guide(
    "convtosolid",
    &[
        objects("Select closed objects with thickness"),
        Q::Num { key: "height", msg: "Specify height, or press Enter to use their thickness", def: Def::Skip },
    ],
);
const SHELL: Guide = guide(
    "shell3d",
    &[
        objects("Select solids to hollow out"),
        guide::dist("thickness", "Specify thickness of the shell", 50.0, 2.0),
        Q::Choice {
            key: "open",
            msg: "Which side stays open?",
            options: &[("Top", "top"), ("Bottom", "bottom"), ("bOTh", "both"), ("None", "none")],
        },
    ],
);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("extrude", "Extrude", |s, p| from_areas(s, p, "extrude", build_extrude))
            .menu(&["3D", "Solids", "Extrude"])
            .alias(&["ext"])
            .params(with_common!(
                "handles? | at: [x, y] (inside a boundary) | outline: [[x, y, bulge?]], holes?, height, direction?: [x, y, z], taper? (degrees), keep? (the outlines)"
            ))
            .interactive(|_| guide::run(&EXTRUDE)),
        CommandSpec::new("presspull", "Press or Pull", run_presspull)
            .menu(&["3D", "Solids", "Press or Pull"])
            .params(with_common!("at: [x, y] (inside a boundary or on a solid) | handles, height (negative presses in)"))
            .interactive(|_| guide::run(&PRESSPULL)),
        CommandSpec::new("revolve", "Revolve", |s, p| from_areas(s, p, "revolve", build_revolve))
            .menu(&["3D", "Solids", "Revolve"])
            .alias(&["rev"])
            .params(with_common!(
                "handles? | outline, axis: [[x, y], [x, y]] | handle of a line, angle? (degrees, 360), upright? (stand it with the axis vertical), keep?"
            ))
            .interactive(|_| guide::run(&REVOLVE)),
        CommandSpec::new("sweep", "Sweep", |s, p| run_from_objects(s, p, "sweep", build_sweep))
            .menu(&["3D", "Solids", "Sweep"])
            .params(with_common!("handles? | outline, path: handle | points: [[x, y, z]], close?, corner? (radius), base?: [x, y] (of the outline, on the path), keep?"))
            .interactive(|_| guide::run(&SWEEP)),
        CommandSpec::new("loft", "Loft", |s, p| run_from_objects(s, p, "loft", build_loft))
            .menu(&["3D", "Solids", "Loft"])
            .params(with_common!("handles? (two or more closed outlines), elevations?: [z] | height?, ruled?, keep?"))
            .interactive(|_| guide::run(&LOFT)),
        CommandSpec::new("convtosolid", "Convert to Solid", |s, p| from_areas(s, p, "convtosolid", build_convert))
            .menu(&["3D", "Solids", "Convert to Solid"])
            .params(with_common!("handles? (closed objects with thickness), height?, keep?"))
            .interactive(|_| guide::run(&CONVERT)),
        CommandSpec::new("shell3d", "Hollow Out", run_shell)
            .menu(&["3D", "Edit", "Hollow Out"])
            .params("{handles?, thickness, open? (top|bottom|both|none)}")
            .interactive(|_| guide::run(&SHELL)),
    ]
}
