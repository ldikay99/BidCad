//! 3D objects seen from above: the outlines they are picked, snapped and measured by, their box
//! in space, and their grips. Everything comes from the definition, without triangles, so it is
//! cheap enough for every move of the cursor.

use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::{Arc, Weak};

use bidcad_doc::{BoolOp, Drawing, Entity, EntityKind, MeshData3d, Model3d, Prim, Shape3d, Space, StairKind};
use bidcad_geom::{Bounds2, Mat4, PolyVertex, Polyline, Vec2, Vec3};

use super::wallpath::{WallPath, faces};
use super::{catalogue, xf};
use crate::cmd::modify::offset_polyline;

/// Outlines of an object in the plan, with whether each is closed.
pub type Outlines = Vec<(Vec<PolyVertex>, bool)>;
/// Lowest and highest corner.
pub type Box3 = (Vec3, Vec3);

/// Deepest nesting of combined solids looked into.
const MAX_DEPTH: usize = bidcad_doc::MAX_SHAPE_DEPTH;

fn vertex(x: f64, y: f64) -> PolyVertex {
    PolyVertex::new(Vec2::new(x, y))
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PolyVertex> {
    vec![vertex(x0, y0), vertex(x1, y0), vertex(x1, y1), vertex(x0, y1)]
}

fn circle(c: Vec2, r: f64) -> Vec<PolyVertex> {
    vec![PolyVertex::with_bulge(Vec2::new(c.x - r, c.y), 1.0), PolyVertex::with_bulge(Vec2::new(c.x + r, c.y), 1.0)]
}

/// The same outline walked the other way.
pub fn reversed(vs: &[PolyVertex], closed: bool) -> Vec<PolyVertex> {
    let n = vs.len();
    (0..n)
        .rev()
        .filter_map(|i| {
            let before = if i > 0 { Some(i - 1) } else { closed.then(|| n - 1) };
            Some(PolyVertex::with_bulge(vs.get(i)?.p, before.and_then(|j| vs.get(j)).map_or(0.0, |v| -v.bulge)))
        })
        .collect()
}

/// The area between two parallels of a path, `left` and `right` of it.
fn band(path: &[PolyVertex], closed: bool, left: f64, right: f64) -> Outlines {
    let line = Polyline { vertices: path.to_vec(), closed };
    let side = |d: f64| if d == 0.0 { Some(path.to_vec()) } else { offset_polyline(&line, d) };
    match (side(left), side(right)) {
        (Some(l), Some(r)) if closed => vec![(l, true), (r, true)],
        (Some(mut l), Some(r)) => {
            if let Some(last) = l.last_mut() {
                last.bulge = 0.0;
            }
            l.extend(reversed(&r, false));
            if let Some(last) = l.last_mut() {
                last.bulge = 0.0;
            }
            vec![(l, true)]
        }
        // An arc tighter than the offset: the path itself.
        _ => vec![(path.to_vec(), closed)],
    }
}

/// The band a path in space covers in the plan, `half` to each side; a circle where it only
/// climbs.
fn path_band(path: &[Vec3], closed: bool, half: f64) -> Outlines {
    let mut flat: Vec<PolyVertex> = Vec::with_capacity(path.len());
    for p in path {
        if !flat.last().is_some_and(|l| l.p.near(p.xy(), 1e-9)) {
            flat.push(PolyVertex::new(p.xy()));
        }
    }
    match flat.as_slice() {
        [] => Vec::new(),
        [only] => vec![(circle(only.p, half.max(1e-9)), true)],
        _ => band(&flat, closed && flat.len() > 2, half, -half),
    }
}

/// `outline` moved out by `d`.
fn grown(outline: &[PolyVertex], d: f64) -> Vec<PolyVertex> {
    if d == 0.0 {
        return outline.to_vec();
    }
    let line = Polyline { vertices: outline.to_vec(), closed: true };
    let out = if signed_area(outline) > 0.0 { -d } else { d };
    offset_polyline(&line, out).unwrap_or_else(|| outline.to_vec())
}

fn signed_area(outline: &[PolyVertex]) -> f64 {
    let pts: Vec<Vec2> = outline.iter().map(|v| v.p).collect();
    let straight = bidcad_geom::shoelace(&pts);
    if straight != 0.0 { straight } else { outline.iter().map(|v| v.bulge).sum() }
}

/// Convex hull, counter-clockwise.
fn hull(mut pts: Vec<Vec2>) -> Vec<Vec2> {
    pts.retain(|p| p.is_finite());
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a == b);
    if pts.len() < 3 {
        return pts;
    }
    let half = |it: &mut dyn Iterator<Item = Vec2>| {
        let mut out: Vec<Vec2> = Vec::new();
        for p in it {
            while let [.., a, b] = out.as_slice()
                && (*b - *a).cross(p - *b) <= 0.0
            {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut lower = half(&mut pts.iter().copied());
    lower.extend(half(&mut pts.iter().rev().copied()));
    lower
}

fn corners(b: Box3) -> [Vec3; 8] {
    let (a, c) = b;
    [
        a,
        Vec3::new(c.x, a.y, a.z),
        Vec3::new(c.x, c.y, a.z),
        Vec3::new(a.x, c.y, a.z),
        Vec3::new(a.x, a.y, c.z),
        Vec3::new(c.x, a.y, c.z),
        c,
        Vec3::new(a.x, c.y, c.z),
    ]
}

fn around(points: impl IntoIterator<Item = Vec3>) -> Option<Box3> {
    points.into_iter().filter(|p| p.is_finite()).fold(None, |b: Option<Box3>, p| {
        let (a, c) = b.unwrap_or((p, p));
        Some((Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), Vec3::new(c.x.max(p.x), c.y.max(p.y), c.z.max(p.z))))
    })
}

fn join(a: Option<Box3>, b: Option<Box3>) -> Option<Box3> {
    match (a, b) {
        (Some(a), Some(b)) => around([a.0, a.1, b.0, b.1]),
        (a, b) => a.or(b),
    }
}

thread_local! {
    /// Boxes of stored meshes, found once per mesh. A weak reference keeps the address from being
    /// used again, so an entry can only be found for the mesh it was made for.
    static MESH_BOXES: RefCell<Vec<(Weak<MeshData3d>, Option<Box3>)>> = const { RefCell::new(Vec::new()) };
}
/// Most mesh boxes remembered.
const MAX_MESH_BOXES: usize = 4096;

fn mesh_box(mesh: &Arc<MeshData3d>) -> Option<Box3> {
    let measure = || around(mesh.points.iter().map(|p| Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))));
    // A small mesh is measured faster than it is looked up.
    if mesh.points.len() < 64 {
        return measure();
    }
    MESH_BOXES.with(|c| {
        let Ok(mut c) = c.try_borrow_mut() else { return measure() };
        if let Some((_, b)) = c.iter().find(|(w, _)| std::ptr::eq(w.as_ptr(), Arc::as_ptr(mesh))) {
            return *b;
        }
        if c.len() >= MAX_MESH_BOXES {
            c.retain(|(w, _)| w.strong_count() > 0);
            c.truncate(MAX_MESH_BOXES / 2);
        }
        let b = measure();
        c.push((Arc::downgrade(mesh), b));
        b
    })
}

/// Whether the object stands upright: its Z axis is the world's.
pub fn upright(m: &Mat4) -> bool {
    let [x, y, z, _] = xf::axes(m);
    let flat = |v: Vec3| v.z.abs() <= 1e-9 * v.len();
    flat(x) && flat(y) && z.xy().len() <= 1e-9 * z.len()
}

/// An outline carried to the plan by an upright placement.
fn placed(m: &Mat4, outlines: Outlines) -> Outlines {
    let mirror = m.m[0][0] * m.m[1][1] - m.m[0][1] * m.m[1][0] < 0.0;
    outlines
        .into_iter()
        .map(|(vs, closed)| {
            let vs = vs.into_iter().map(|v| PolyVertex::with_bulge(m.apply(v.p.to3(0.0)).xy(), if mirror { -v.bulge } else { v.bulge })).collect();
            (vs, closed)
        })
        .collect()
}

/// Outlines of a shape under `m`.
fn shape_outlines(s: &Shape3d, m: &Mat4, depth: usize) -> Outlines {
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    if let Shape3d::Boolean { op, base, tools } = s {
        let of = |p: &bidcad_doc::Placed3d| shape_outlines(&p.shape, &m.mul(&p.placement), depth + 1);
        let first = of(base);
        return match op {
            BoolOp::Union => first.into_iter().chain(tools.iter().take(1000).flat_map(of)).collect(),
            BoolOp::Intersect if tools.iter().all(|t| matches!(t.shape, Shape3d::Box { .. })) => {
                tools.iter().take(1000).fold(first, |a, t| cut(a, &of(t), true))
            }
            BoolOp::Intersect => {
                let size = |o: &Outlines| bounds(o).map_or(f64::INFINITY, |b| b.width() * b.height());
                tools.iter().take(1000).map(of).fold(first, |a, b| if size(&b) < size(&a) { b } else { a })
            }
            BoolOp::Subtract => tools.iter().take(1000).fold(first, |a, t| match &t.shape {
                Shape3d::Box { .. } => cut(a, &of(t), false),
                _ => a,
            }),
        };
    }
    if let Shape3d::Loft { sections, .. } = s {
        return sections
            .iter()
            .take(1000)
            .map(|c| {
                let t = m.mul(&c.placement);
                if upright(&t) {
                    return placed(&t, vec![(c.outline.clone(), true)]).into_iter().next().map(|o| o.0).unwrap_or_default();
                }
                let line = Polyline { vertices: c.outline.clone(), closed: true };
                let pts = line.tessellate(0.01 * (line.bounds().width() + line.bounds().height()).max(1e-9));
                pts.iter().map(|p| PolyVertex::new(t.apply(p.to3(0.0)).xy())).collect()
            })
            .map(|vs: Vec<PolyVertex>| (vs, true))
            .collect();
    }
    if !upright(m) {
        return local_box(s, 0)
            .map(|b| hull(corners(b).iter().map(|c| m.apply(*c).xy()).collect()))
            .filter(|h| h.len() > 1)
            .map(|h| vec![(h.into_iter().map(PolyVertex::new).collect(), true)])
            .unwrap_or_default();
    }
    placed(m, local_outlines(s))
}

/// Cut a closed outline by a box when everything on one side of one of its edges goes (a slice);
/// otherwise the outline stays as it is. `keep` keeps what is inside the box, not outside.
fn cut(mut of: Outlines, tool: &Outlines, keep: bool) -> Outlines {
    let Some((edges, _)) = tool.first() else { return of };
    let mut knife: Vec<Vec2> = edges.iter().map(|v| v.p).collect();
    if bidcad_geom::shoelace(&knife) < 0.0 {
        knife.reverse();
    }
    let n = knife.len();
    for (vs, closed) in &mut of {
        if !*closed || vs.iter().any(|v| v.bulge != 0.0) && vs.len() > 4096 {
            continue;
        }
        let b = Polyline { vertices: vs.clone(), closed: true };
        let tol = (b.bounds().width() + b.bounds().height()).max(1e-9) * 1e-6;
        let pts = b.tessellate(tol * 1e3);
        let crossing: Vec<(Vec2, Vec2)> = (0..n)
            .filter_map(|i| Some((*knife.get(i)?, *knife.get((i + 1) % n)?)))
            .filter(|(a, c)| pts.iter().any(|p| (*c - *a).normalized().cross(*p - *a) < -tol))
            .collect();
        let [(a, c)] = crossing.as_slice() else { continue };
        let dir = (*c - *a).normalized();
        let side = if keep { 1.0 } else { -1.0 };
        let height = |p: Vec2| side * dir.cross(p - *a);
        if pts.iter().all(|p| height(*p) >= -tol) {
            continue;
        }
        let mut kept: Vec<PolyVertex> = Vec::new();
        for (i, p) in pts.iter().enumerate() {
            let Some(q) = pts.get((i + 1) % pts.len()) else { continue };
            let (hp, hq) = (height(*p), height(*q));
            if hp >= 0.0 {
                kept.push(PolyVertex::new(*p));
            }
            if (hp > 0.0) != (hq > 0.0) && hp != hq {
                kept.push(PolyVertex::new(p.lerp(*q, hp / (hp - hq))));
            }
        }
        if kept.len() > 2 {
            *vs = kept;
        }
    }
    of
}

/// Half the size of a profile, for the band of a sweep.
fn half_size(profile: &[PolyVertex]) -> f64 {
    let b = Polyline { vertices: profile.to_vec(), closed: true }.bounds();
    if b.is_empty() { 0.0 } else { b.min.x.abs().max(b.max.x.abs()) }
}

fn local_outlines(s: &Shape3d) -> Outlines {
    match s {
        Shape3d::Wall { path, closed, thickness, side, .. } => {
            let (l, r) = faces(*side, *thickness);
            band(path, *closed, l, r)
        }
        Shape3d::Revolve { profile, angle } => {
            let r = profile.outer.iter().map(|v| v.p.x).fold(0.0, f64::max);
            if angle.abs() >= bidcad_geom::TAU - 1e-9 {
                return vec![(circle(Vec2::ZERO, r), true)];
            }
            // A slice of the circle, in pieces of at most half a turn.
            let half = angle / 2.0;
            let b = bidcad_geom::arc_to_bulge(half);
            let at = |a: f64, bulge: f64| PolyVertex::with_bulge(Vec2::from_angle(a) * r, bulge);
            vec![(vec![vertex(0.0, 0.0), at(0.0, b), at(half, b), at(*angle, 0.0)], true)]
        }
        Shape3d::Sweep { profile, path, closed, .. } => path_band(path, *closed, half_size(&profile.outer)),
        Shape3d::Run { path, size, .. } => path_band(path, false, size.x / 2.0),
        Shape3d::Railing { path, .. } => path_band(path, false, 0.0),
        Shape3d::Roof { outline, overhang, .. } => vec![(grown(outline, *overhang), true)],
        Shape3d::Pyramid { sides, radius, top_radius, .. } => {
            let (n, r) = ((*sides).clamp(3, 1024), radius.max(*top_radius));
            vec![((0..n).map(|i| PolyVertex::new(Vec2::from_angle(bidcad_geom::TAU * f64::from(i) / f64::from(n)) * r)).collect(), true)]
        }
        Shape3d::Component { .. } | Shape3d::Mesh { .. } => local_box(s, 0).map(|(a, c)| vec![(rect(a.x, a.y, c.x, c.y), true)]).unwrap_or_default(),
        Shape3d::Light { kind: bidcad_doc::LightKind::Area, size, .. } if size.x > 0.0 => {
            let h = Vec2::new(size.x / 2.0, if size.y > 0.0 { size.y } else { size.x } / 2.0);
            vec![(rect(-h.x, -h.y, h.x, h.y), true)]
        }
        Shape3d::Stair { kind, width, run, .. } => match kind {
            StairKind::Straight => vec![(rect(0.0, 0.0, *width, *run), true)],
            // Half the climb along +Y, a square landing, and the other half to the right.
            StairKind::LShaped => {
                let (w, h) = (*width, run / 2.0);
                vec![(vec![vertex(0.0, 0.0), vertex(w, 0.0), vertex(w, h), vertex(w + h, h), vertex(w + h, h + w), vertex(0.0, h + w)], true)]
            }
            StairKind::UShaped => vec![(rect(0.0, 0.0, 2.0 * width, run / 2.0 + width), true)],
            StairKind::Spiral => vec![(circle(Vec2::ZERO, *width), true)],
        },
        other => other.plan_outline(),
    }
}

/// The plan outlines of an object in the drawing.
pub fn outlines(m: &Model3d) -> Outlines {
    shape_outlines(&m.shape, &m.placement, 0)
}

/// What an object is picked and snapped by in the plan: its outlines, or its insertion point.
pub fn prims(m: &Model3d) -> Vec<Prim> {
    let out: Vec<Prim> = outlines(m).into_iter().flat_map(|(vertices, closed)| Polyline { vertices, closed }.segments()).map(Prim::Seg).collect();
    if out.is_empty() { vec![Prim::Point(m.origin().xy())] } else { out }
}

fn bounds(o: &Outlines) -> Option<Bounds2> {
    let b = o.iter().map(|(v, closed)| Polyline { vertices: v.clone(), closed: *closed }.bounds()).reduce(|a, b| a.union(&b))?;
    (!b.is_empty()).then_some(b)
}

/// The rectangle an object covers in the plan.
pub fn bounds2(m: &Model3d) -> Bounds2 {
    let o = m.origin().xy();
    bounds(&outlines(m)).unwrap_or_else(|| Bounds2::new(o, o))
}

/// Objects picked anywhere inside their outline (a wall by its band, a chair by its box). Floors,
/// roofs and solids are picked by their edges, so they do not cover what stands on them.
pub fn picked_inside(m: &Model3d, p: Vec2) -> bool {
    let filled = matches!(
        m.shape,
        Shape3d::Wall { .. } | Shape3d::Component { .. } | Shape3d::Run { .. } | Shape3d::Stair { .. } | Shape3d::Light { .. } | Shape3d::Mesh { .. }
    );
    filled && outlines(m).into_iter().filter(|(_, c)| *c).filter(|(v, _)| Polyline { vertices: v.clone(), closed: true }.contains(p)).count() % 2 == 1
}

/// The object with every size of its component in the units of the drawing. The commands store
/// them all; a file or a program may leave out what is as the library lists it.
pub fn sized<'a>(d: &Drawing, m: &'a Model3d) -> Cow<'a, Model3d> {
    match &m.shape {
        Shape3d::Component { id, params } if ["w", "d", "h"].iter().any(|k| !params.contains_key(*k)) => {
            let params = catalogue::complete_params(id, params, 1.0 / bidcad_scene::metres_per_unit(d));
            Cow::Owned(Model3d { shape: Shape3d::Component { id: id.clone(), params }, ..m.clone() })
        }
        _ => Cow::Borrowed(m),
    }
}

/// What any object is picked and snapped by: 3D objects by [`outlines`], others by their own
/// curves.
pub fn prims_of(d: &Drawing, k: &EntityKind) -> Vec<Prim> {
    match k {
        EntityKind::Model3d(m) => prims(&sized(d, m)),
        k => k.prims(),
    }
}

/// The rectangle any object covers in the plan.
pub fn entity_bounds(d: &Drawing, e: &Entity) -> Bounds2 {
    match &e.kind {
        EntityKind::Model3d(m) if seats_outside(m) => {
            // The chairs stand outside the size of their table: ask the symbol where.
            let s = bidcad_scene::plan_symbol(d, m);
            let drawn = Bounds2::from_points(s.lines.iter().flat_map(|l| l.points.iter().copied()));
            if drawn.is_finite() { bounds2(&sized(d, m)).union(&drawn) } else { bounds2(&sized(d, m)) }
        }
        EntityKind::Model3d(m) => bounds2(&sized(d, m)),
        _ => bidcad_doc::entity_bounds(d, e, 0),
    }
}

/// Whether an object is a component with chairs round it.
fn seats_outside(m: &Model3d) -> bool {
    matches!(&m.shape, Shape3d::Component { id, .. } if bidcad_scene::components::find(id).is_some_and(|c| c.default("seats").is_some()))
}

/// What a space covers. The document cannot know the size of a component of the library that
/// does not say it, and counts it as a point.
pub fn extents(d: &Drawing, space: &Space) -> Bounds2 {
    let all = d.extents(space);
    let Some(store) = d.space(space) else { return all };
    let components = store.iter().filter(|e| matches!(&e.kind, EntityKind::Model3d(m) if matches!(m.shape, Shape3d::Component { .. })));
    components
        .filter(|e| d.is_visible(e))
        .map(|e| entity_bounds(d, e))
        .filter(|b| !b.is_empty() && b.is_finite() && b.reach() <= bidcad_geom::MAX_COORD)
        .fold(all, |a, b| a.union(&b))
}

/// The grips of any object: 3D objects have more than the document knows of.
pub fn grip_points(k: &EntityKind) -> Vec<Vec2> {
    match k {
        EntityKind::Model3d(m) => grips(m).into_iter().map(|g| g.0).collect(),
        k => k.grips(),
    }
}

/// STRETCH: move the vertices that are inside by `d`, or the whole object when they all are.
pub fn stretch(m: &mut Model3d, inside: &dyn Fn(Vec2) -> bool, d: Vec2) {
    let all = grips(m);
    let ends: Vec<usize> = all.iter().enumerate().filter(|(_, (_, g))| matches!(g, Grip3d::Vertex(_) | Grip3d::Hole(..))).map(|(i, _)| i).collect();
    let hit: Vec<(usize, Vec2)> = ends.iter().filter_map(|i| Some((*i, all.get(*i)?.0))).filter(|(_, p)| inside(*p)).collect();
    if hit.len() == ends.len() {
        let whole = !ends.is_empty() || inside(m.origin().xy());
        if whole {
            m.placement = xf::translate(d.to3(0.0)).mul(&m.placement);
        }
        return;
    }
    for (i, p) in hit {
        // A vertex that cannot go there (an opening would not fit) stays.
        if let Some(n) = drag_grip(m, i, p + d) {
            *m = n;
        }
    }
}

/// Whether a placement turns boxes only by right angles, so their box is exact.
fn square(m: &Mat4) -> bool {
    m.m.iter().take(3).all(|r| r.iter().take(3).filter(|v| v.abs() > 1e-9).count() <= 1)
}

/// What two boxes have in common; the first when they do not meet.
fn common(a: Box3, b: Box3) -> Option<Box3> {
    let lo = Vec3::new(a.0.x.max(b.0.x), a.0.y.max(b.0.y), a.0.z.max(b.0.z));
    let hi = Vec3::new(a.1.x.min(b.1.x), a.1.y.min(b.1.y), a.1.z.min(b.1.z));
    Some(if lo.x <= hi.x && lo.y <= hi.y && lo.z <= hi.z { (lo, hi) } else { a })
}

/// A box less another that takes away one whole end of it (a slice); otherwise as it was.
fn trimmed(a: Box3, tool: Option<Box3>) -> Box3 {
    let Some(t) = tool else { return a };
    let of = |v: Vec3| [v.x, v.y, v.z];
    let (mut lo, mut hi) = (of(a.0), of(a.1));
    let (tl, th) = (of(t.0), of(t.1));
    let covers = |i: usize| match (tl.get(i), lo.get(i), th.get(i), hi.get(i)) {
        (Some(tl), Some(l), Some(th), Some(h)) => tl <= &(l + 1e-9) && th >= &(h - 1e-9),
        _ => false,
    };
    let all: [bool; 3] = std::array::from_fn(covers);
    let open: Vec<usize> = (0..3).filter(|i| all.get(*i) == Some(&false)).collect();
    if let [i] = open.as_slice()
        && let (Some(tl), Some(th), Some(l), Some(h)) = (tl.get(*i), th.get(*i), lo.get_mut(*i), hi.get_mut(*i))
    {
        if *tl <= *l && *th < *h {
            *l = l.max(*th);
        } else if *th >= *h && *tl > *l {
            *h = h.min(*tl);
        }
    }
    (Vec3::new(lo[0], lo[1], lo[2]), Vec3::new(hi[0], hi[1], hi[2]))
}

/// The box around a shape in its own coordinates; never smaller than the shape, exact for simple
/// ones. `None` for cameras and lights without size.
pub fn local_box(s: &Shape3d, depth: usize) -> Option<Box3> {
    if depth > MAX_DEPTH {
        return None;
    }
    let flat = |o: &Outlines, z0: f64, z1: f64| bounds(o).map(|b| (b.min.to3(z0), b.max.to3(z1)));
    match s {
        Shape3d::Box { size } | Shape3d::Wedge { size } => Some((Vec3::ZERO, *size)),
        Shape3d::Cylinder { height, .. } | Shape3d::Pyramid { height, .. } => flat(&local_outlines(s), 0.0, *height),
        Shape3d::Sphere { radius } => Some((Vec3::new(-radius, -radius, -radius), Vec3::new(*radius, *radius, *radius))),
        Shape3d::Torus { radius, tube } => {
            let r = radius + tube;
            Some((Vec3::new(-r, -r, -tube), Vec3::new(r, r, *tube)))
        }
        Shape3d::Extrude { profile, height, taper } => {
            let widen = if *taper < 0.0 { height.abs() * taper.tan().abs() } else { 0.0 };
            let b = Polyline { vertices: profile.outer.clone(), closed: true }.bounds();
            (!b.is_empty()).then(|| {
                let w = Vec2::new(widen, widen);
                ((b.min - w).to3(height.min(0.0)), (b.max + w).to3(height.max(0.0)))
            })
        }
        Shape3d::Revolve { profile, .. } => {
            let b = Polyline { vertices: profile.outer.clone(), closed: true }.bounds();
            flat(&local_outlines(s), b.min.y, b.max.y)
        }
        Shape3d::Sweep { profile, path, .. } => {
            let b = Polyline { vertices: profile.outer.clone(), closed: true }.bounds();
            let r = b.min.len().max(b.max.len());
            around(path.iter().copied()).map(|(a, c)| (a - Vec3::new(r, r, r), c + Vec3::new(r, r, r)))
        }
        Shape3d::Loft { sections, .. } => around(sections.iter().take(1000).flat_map(|c| {
            let b = Polyline { vertices: c.outline.clone(), closed: true }.bounds();
            b.corners().into_iter().map(|p| c.placement.apply(p.to3(0.0)))
        })),
        Shape3d::Mesh { mesh } => mesh_box(mesh),
        Shape3d::Boolean { op, base, tools } => {
            let of = |p: &bidcad_doc::Placed3d| local_box(&p.shape, depth + 1).and_then(|b| around(corners(b).iter().map(|c| p.placement.apply(*c))));
            let first = of(base);
            let tools = tools.iter().take(1000);
            match op {
                BoolOp::Union => tools.map(of).fold(first, join),
                BoolOp::Intersect => tools.map(of).fold(first, |a, b| common(a?, b?)),
                BoolOp::Subtract => {
                    tools.filter(|t| matches!(t.shape, Shape3d::Box { .. }) && square(&t.placement)).map(of).fold(first, |a, b| Some(trimmed(a?, b)))
                }
            }
        }
        Shape3d::Wall { height, .. } => flat(&local_outlines(s), 0.0, *height),
        Shape3d::Slab { thickness, .. } => flat(&local_outlines(s), -thickness, 0.0),
        Shape3d::Roof { outline, kind, angle, overhang, thickness, .. } => {
            let b = Polyline { vertices: outline.clone(), closed: true }.bounds();
            let (long, short) = (b.width().hypot(b.height()), b.width().min(b.height()));
            // How far from the eaves the roof still climbs.
            let climb = match kind {
                bidcad_doc::RoofKind::Flat => 0.0,
                bidcad_doc::RoofKind::Shed => long,
                bidcad_doc::RoofKind::Hip => short / 2.0,
                bidcad_doc::RoofKind::Gable => long / 2.0,
            };
            let t = angle.tan();
            flat(&local_outlines(s), -thickness - overhang * t, climb * t)
        }
        Shape3d::Stair { height, .. } => flat(&local_outlines(s), 0.0, *height),
        Shape3d::Railing { path, height, .. } => around(path.iter().copied()).map(|(a, c)| (a, c + Vec3::new(0.0, 0.0, *height))),
        Shape3d::Run { path, size, .. } => {
            let (x, z) = (size.x / 2.0, if size.y > 0.0 { size.y / 2.0 } else { size.x / 2.0 });
            around(path.iter().copied()).map(|(a, c)| (a - Vec3::new(x, x, z), c + Vec3::new(x, x, z)))
        }
        Shape3d::Component { id, params } => {
            let s = catalogue::component_size(id, params);
            let (low, high) = if catalogue::hangs(id) { (-s.z, 0.0) } else { (0.0, s.z) };
            Some((Vec3::new(-s.x / 2.0, 0.0, low), Vec3::new(s.x / 2.0, s.y, high)))
        }
        Shape3d::Light { .. } => flat(&local_outlines(s), 0.0, 0.0),
        Shape3d::Camera { .. } => None,
    }
}

/// The box around an object in the drawing.
pub fn box_of(m: &Model3d) -> Box3 {
    let o = m.origin();
    let Some(local) = local_box(&m.shape, 0) else { return (o, o) };
    let around_corners = around(corners(local).iter().map(|c| m.placement.apply(*c))).unwrap_or((o, o));
    if upright(&m.placement) {
        let b = bounds2(m);
        return (b.min.to3(around_corners.0.z), b.max.to3(around_corners.1.z));
    }
    around_corners
}

// ---------- grips ----------

/// Most grips one object shows.
const MAX_GRIPS: usize = 500;

/// What a grip of a 3D object changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip3d {
    /// The whole object.
    Move,
    /// A vertex of the wall path, outline or run.
    Vertex(usize),
    /// A vertex of hole `.0`.
    Hole(usize, usize),
    /// Slides an opening along its wall.
    Opening(usize),
    OpeningStart(usize),
    OpeningEnd(usize),
}

/// The grips of a 3D object, in display order. The first always moves it.
pub fn grips(m: &Model3d) -> Vec<(Vec2, Grip3d)> {
    let at = |p: Vec2| m.placement.apply(p.to3(0.0)).xy();
    let mut out = Vec::new();
    match &m.shape {
        Shape3d::Wall { path, closed, openings, .. } => {
            let w = WallPath::new(path, *closed);
            let middle = w.at(w.length / 2.0).map_or(Vec2::ZERO, |(p, _)| p);
            out.push((at(middle), Grip3d::Move));
            out.extend(path.iter().enumerate().map(|(i, v)| (at(v.p), Grip3d::Vertex(i))));
            for (i, o) in openings.iter().enumerate() {
                let spots = [(o.width / 2.0, Grip3d::Opening(i)), (0.0, Grip3d::OpeningStart(i)), (o.width, Grip3d::OpeningEnd(i))];
                out.extend(spots.into_iter().filter_map(|(d, g)| Some((at(w.at(o.offset + d)?.0), g))));
            }
        }
        Shape3d::Slab { profile, .. } | Shape3d::Extrude { profile, .. } => {
            out.push((bounds2(m).center(), Grip3d::Move));
            out.extend(profile.outer.iter().enumerate().map(|(i, v)| (at(v.p), Grip3d::Vertex(i))));
            let holes = profile.holes.iter().enumerate();
            out.extend(holes.flat_map(|(h, l)| l.iter().enumerate().map(move |(i, v)| (h, i, v.p))).map(|(h, i, p)| (at(p), Grip3d::Hole(h, i))));
        }
        Shape3d::Roof { outline, .. } => {
            out.push((bounds2(m).center(), Grip3d::Move));
            out.extend(outline.iter().enumerate().map(|(i, v)| (at(v.p), Grip3d::Vertex(i))));
        }
        Shape3d::Run { path, .. } | Shape3d::Railing { path, .. } | Shape3d::Sweep { path, .. } => {
            let flat: Vec<PolyVertex> = path.iter().map(|p| PolyVertex::new(p.xy())).collect();
            let w = WallPath::new(&flat, false);
            out.push((w.at(w.length / 2.0).map_or(m.origin().xy(), |(p, _)| at(p)), Grip3d::Move));
            out.extend(path.iter().enumerate().map(|(i, p)| (m.placement.apply(*p).xy(), Grip3d::Vertex(i))));
        }
        _ => out.push((m.origin().xy(), Grip3d::Move)),
    }
    if !upright(&m.placement) {
        // Tilted: its plan is not where its definition is edited.
        out = vec![(m.origin().xy(), Grip3d::Move)];
    }
    out.truncate(MAX_GRIPS);
    out
}

/// The object after dragging grip `index` to `to`; `None` when there is no such grip or the
/// object would not be valid (an opening wider than its wall).
pub fn drag_grip(m: &Model3d, index: usize, to: Vec2) -> Option<Model3d> {
    let (from, grip) = grips(m).get(index).copied()?;
    let mut n = m.clone();
    if grip == Grip3d::Move {
        n.placement = xf::translate((to - from).to3(0.0)).mul(&n.placement);
        return Some(n);
    }
    let local = xf::inverse(&m.placement)?.apply(to.to3(m.origin().z)).xy();
    match (&mut n.shape, grip) {
        (Shape3d::Wall { path, closed, openings, .. }, Grip3d::Vertex(i)) => {
            let before = WallPath::new(path, *closed);
            // Openings stay where they are in the building.
            let middles: Vec<(usize, Vec2)> =
                openings.iter().map(|o| Some((before.segment_of(o)?, before.at(o.offset + o.width / 2.0)?.0))).collect::<Option<_>>()?;
            path.get_mut(i)?.p = local;
            let after = WallPath::new(path, *closed);
            if after.segments.len() != before.segments.len() {
                return None;
            }
            for (o, (seg, middle)) in openings.iter_mut().zip(middles) {
                o.offset = after.fit(seg, after.project_on(seg, middle)?.offset, o.width)?;
            }
        }
        (Shape3d::Wall { path, closed, openings, .. }, g) => {
            let w = WallPath::new(path, *closed);
            let (Grip3d::Opening(i) | Grip3d::OpeningStart(i) | Grip3d::OpeningEnd(i)) = g else { return None };
            let o = openings.get_mut(i)?;
            if g == Grip3d::Opening(i) {
                let q = w.project(local)?;
                o.offset = w.fit(q.segment, q.offset, o.width)?;
            } else {
                let q = w.project_on(w.segment_of(o)?, local)?;
                let end = o.offset + o.width;
                let (a, b) = if g == Grip3d::OpeningStart(i) { (q.offset, end) } else { (o.offset, q.offset) };
                if b - a <= 1e-9 {
                    return None;
                }
                (o.offset, o.width) = (a, b - a);
            }
        }
        (Shape3d::Slab { profile, .. } | Shape3d::Extrude { profile, .. }, Grip3d::Vertex(i)) => profile.outer.get_mut(i)?.p = local,
        (Shape3d::Slab { profile, .. } | Shape3d::Extrude { profile, .. }, Grip3d::Hole(h, i)) => profile.holes.get_mut(h)?.get_mut(i)?.p = local,
        (Shape3d::Roof { outline, .. }, Grip3d::Vertex(i)) => outline.get_mut(i)?.p = local,
        (Shape3d::Run { path, .. } | Shape3d::Railing { path, .. } | Shape3d::Sweep { path, .. }, Grip3d::Vertex(i)) => {
            let v = path.get_mut(i)?;
            (v.x, v.y) = (local.x, local.y);
        }
        _ => return None,
    }
    super::check::shape(&n.shape).is_ok().then_some(n)
}
