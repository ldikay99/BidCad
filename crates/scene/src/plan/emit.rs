//! From recognised things in metres to the drawing's 3D objects.

use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Model3d, Opening3d, OpeningKind, Profile3d, Shape3d};
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};

use super::{
    PlanObject, PlanOptions,
    flatten::Sheet,
    furnish::Item,
    layer_of,
    walls::{OnPath, Path, Wall},
};
use crate::components::{self, Component};

/// A thing to make: a definition in metres, standing at `at` with its front to `front`.
#[derive(Clone, Debug)]
pub(super) struct Made {
    pub name: String,
    /// Its name without what only counts rooms ([`PlanObject::called`]).
    pub called: String,
    pub category: Category3d,
    pub shape: Shape3d,
    pub place: Place,
    pub material: String,
    pub info: BTreeMap<String, String>,
    /// Position in the list of storeys; heights are above its floor.
    pub level: Option<usize>,
    /// It is made for this storey alone, and not for each one its plan stands for.
    pub once: bool,
    pub src: Vec<u32>,
    /// What each opening of a wall was drawn with, in their order.
    pub openings: Vec<Vec<u32>>,
    /// Its line in the report's counts.
    pub count: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Place {
    /// Local +Y points to `front`.
    Stand { at: Vec3, front: Vec2 },
    /// Local -Z looks along `to` (a camera).
    Look { at: Vec3, to: Vec3 },
}

impl Made {
    pub fn new(name: impl Into<String>, category: Category3d, shape: Shape3d, at: Vec3, count: &'static str) -> Made {
        let name = name.into();
        Made {
            called: name.clone(),
            name,
            category,
            shape,
            place: Place::Stand { at, front: Vec2::Y },
            material: String::new(),
            info: BTreeMap::new(),
            level: None,
            once: false,
            src: Vec::new(),
            openings: Vec::new(),
            count,
        }
    }
    pub fn called(mut self, name: String) -> Made {
        self.called = name;
        self
    }
    pub fn facing(mut self, front: Vec2) -> Made {
        if let Place::Stand { front: f, .. } = &mut self.place {
            *f = front;
        }
        self
    }
    pub fn of(mut self, material: &str) -> Made {
        self.material = material.to_string();
        self
    }
    pub fn on(mut self, level: Option<usize>) -> Made {
        self.level = level;
        self
    }
    /// On this storey only.
    pub fn only(mut self, level: usize) -> Made {
        self.level = Some(level);
        self.once = true;
        self
    }
    /// Higher by `z` and further by `v`.
    pub fn moved(mut self, v: Vec2, z: f64) -> Made {
        match &mut self.place {
            Place::Stand { at, .. } | Place::Look { at, .. } => *at = Vec3::new(at.x + v.x, at.y + v.y, at.z + z),
        }
        self
    }
    pub fn from(mut self, src: &[u32]) -> Made {
        self.src = src.to_vec();
        self
    }
    pub fn note(mut self, key: &str, value: impl Into<String>) -> Made {
        self.info.insert(key.to_string(), value.into());
        self
    }
    /// Mark the object as recognised with doubt.
    pub fn doubt(self, sure: f64, why: &str) -> Made {
        if sure >= 0.95 && why.is_empty() {
            return self;
        }
        let sure = if sure.is_finite() { sure.clamp(0.0, 0.95) } else { 0.5 };
        self.note("confidence", format!("{sure:.2}")).note("doubt", why)
    }
}

/// A closed outline around its own first corner, so that a building far from the origin keeps its
/// precision: the outline and where it goes.
pub(super) fn profile(outer: &[Vec2], holes: &[Vec<Vec2>]) -> Option<(Profile3d, Vec2)> {
    let o = *outer.first()?;
    let ring = |p: &[Vec2]| -> Vec<PolyVertex> {
        let mut v: Vec<PolyVertex> = Vec::with_capacity(p.len());
        for q in p {
            if v.last().is_none_or(|l| l.p.dist(*q - o) > 1e-6) {
                v.push(PolyVertex::new(*q - o));
            }
        }
        if v.len() > 1 && v.first().zip(v.last()).is_some_and(|(a, b)| a.p.dist(b.p) <= 1e-6) {
            v.pop();
        }
        v
    };
    let p = Profile3d { outer: ring(outer), holes: holes.iter().map(|h| ring(h)).filter(|h| h.len() > 2).collect() };
    (p.outer.len() > 2).then_some((p, o))
}

/// A horizontal plate with its top at `top`.
pub(super) fn plate(
    name: &str,
    category: Category3d,
    outer: &[Vec2],
    holes: &[Vec<Vec2>],
    top: f64,
    thickness: f64,
    count: &'static str,
) -> Option<Made> {
    let (profile, o) = profile(outer, holes)?;
    Some(Made::new(name, category, Shape3d::Slab { profile, thickness }, o.to3(top), count))
}

/// From where to where a wall stands, over the floor of its storey.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Upright {
    pub base: f64,
    pub top: f64,
    /// Openings end here at the latest.
    pub ceiling: f64,
}

/// A wall path with its openings. `floors` gives the heights the sill and the head of an opening
/// count from; its argument says whether it is a plain passage.
pub(super) fn wall(p: &Path, walls: &[Wall], up: Upright, floors: &dyn Fn(&OnPath, bool) -> (f64, f64), options: &PlanOptions) -> Option<Made> {
    let o = p.verts.first()?.p;
    let verts: Vec<PolyVertex> = p.verts.iter().map(|v| PolyVertex::with_bulge(v.p - o, v.bulge)).collect();
    let (mut openings, mut drawn) = (Vec::new(), Vec::new());
    for on in &p.opens {
        let Some((w, x)) = walls.get(on.wall).and_then(|w| Some((w, w.opens.get(on.open)?))) else { continue };
        let (low, high) = floors(on, x.kind == OpeningKind::Hole);
        let (sill, head) = ((low + x.sill.unwrap_or(0.0) - up.base).max(0.0), (high + x.head.unwrap_or(2.1)).min(up.ceiling) - up.base);
        if head - sill < 0.05 {
            continue;
        }
        let hinge_end = x.hinge.is_some_and(|h| {
            let s = w.c.param(h);
            ((s - x.s1).abs() < (s - x.s0).abs()) != on.back
        });
        let left = w.c.tangent((x.s0 + x.s1) / 2.0).perp();
        let swing_right = x.swing.is_some_and(|v| (v.dot(left) < 0.0) != on.back);
        let swings = matches!(x.kind, OpeningKind::Door | OpeningKind::DoubleDoor);
        openings.push(Opening3d {
            kind: x.kind,
            offset: on.from,
            width: on.to - on.from,
            height: head - sill,
            sill,
            hinge_end,
            swing_right,
            open: if swings { options.door_open } else { 0.0 },
            each: Vec::new(),
            panels: 0,
            mark: x.mark.clone(),
        });
        drawn.push(x.src.clone());
    }
    let shape = Shape3d::Wall { path: verts, closed: p.closed, thickness: p.t, height: up.top - up.base, side: Default::default(), openings };
    let mut src: Vec<u32> =
        p.walls.iter().filter_map(|w| walls.get(*w)).flat_map(|w| w.src.iter().chain(w.opens.iter().flat_map(|o| &o.src))).copied().collect();
    src.sort_unstable();
    src.dedup();
    if up.top - up.base < 0.05 {
        return None;
    }
    let mut m = Made::new("Wall", Category3d::Wall, shape, o.to3(up.base), "walls").of(&options.materials.wall).from(&src);
    m.openings = drawn;
    let doubts: Vec<&str> = p.opens.iter().filter_map(|on| walls.get(on.wall)?.opens.get(on.open)?.doubt).collect();
    if let Some(d) = doubts.first() {
        m = m.doubt(0.7, &format!("an opening of this wall: {d}"));
    }
    Some(m)
}

/// A component of the library, or the plain solid that stands for it.
pub(super) fn item(i: &Item, count: &'static str) -> Option<Made> {
    let at = i.at.to3(i.z);
    let c = components::find(i.id)?;
    let mut params: BTreeMap<String, f64> = BTreeMap::new();
    for (k, v) in [("w", i.w), ("d", i.d), ("h", i.h)] {
        if v > 0.0 {
            params.insert(k.to_string(), v);
        }
    }
    params.extend(i.extra.iter().map(|(k, v)| ((*k).to_string(), *v)));
    let mut m = Made::new(c.name, c.category, Shape3d::Component { id: i.id.to_string(), params }, at, count).facing(i.front).from(&i.src);
    if !i.name.is_empty() {
        m = m.note("block", i.name.clone());
    }
    if !i.doubt.is_empty() || i.sure < 0.65 {
        m = m.doubt(i.sure, &i.doubt);
    }
    Some(m)
}

/// Bring the lengths of a definition from metres to drawing units.
fn scale(s: &mut Shape3d, by: &Sheet) {
    let k = |v: &mut f64| *v = by.length(*v);
    let v2 = |v: &mut Vec2| *v = Vec2::new(by.length(v.x), by.length(v.y));
    let v3 = |v: &mut Vec3| *v = Vec3::new(by.length(v.x), by.length(v.y), by.length(v.z));
    let ring = |p: &mut Vec<PolyVertex>| p.iter_mut().for_each(|v| v2(&mut v.p));
    match s {
        Shape3d::Box { size } | Shape3d::Wedge { size } => v3(size),
        Shape3d::Cylinder { radius, top_radius, height } | Shape3d::Pyramid { radius, top_radius, height, .. } => {
            k(radius);
            k(top_radius);
            k(height);
        }
        Shape3d::Extrude { profile, height, .. } | Shape3d::Slab { profile, thickness: height } => {
            ring(&mut profile.outer);
            profile.holes.iter_mut().for_each(ring);
            k(height);
        }
        Shape3d::Wall { path, thickness, height, openings, .. } => {
            ring(path);
            k(thickness);
            k(height);
            for o in openings {
                k(&mut o.offset);
                k(&mut o.width);
                k(&mut o.height);
                k(&mut o.sill);
            }
        }
        Shape3d::Roof { outline, overhang, thickness, .. } => {
            ring(outline);
            k(overhang);
            k(thickness);
        }
        Shape3d::Stair { width, height, run, .. } => {
            k(width);
            k(height);
            k(run);
        }
        Shape3d::Railing { path, height, .. } => {
            path.iter_mut().for_each(v3);
            k(height);
        }
        Shape3d::Run { path, size, corner } => {
            path.iter_mut().for_each(v3);
            v2(size);
            k(corner);
        }
        Shape3d::Component { params, .. } => {
            for (n, v) in params.iter_mut() {
                if Component::is_length(n) {
                    k(v);
                }
            }
        }
        Shape3d::Light { size, .. } => v2(size),
        // Nothing else is made here.
        _ => {}
    }
}

/// The object in the drawing. `floor` is the height of its storey in metres and `moved` how far
/// its plan is moved on the sheet, in metres.
pub(super) fn object(m: Made, s: &Sheet, floor: f64, moved: Vec2, level: Option<usize>) -> Option<PlanObject> {
    let mut shape = m.shape;
    scale(&mut shape, s);
    let matrix = |x: Vec3, y: Vec3, z: Vec3, at: Vec3| -> Mat4 {
        let p = s.out(at.xy() + moved);
        let h = s.length(at.z + floor);
        Mat4 { m: [[x.x, y.x, z.x, p.x], [x.y, y.y, z.y, p.y], [x.z, y.z, z.z, h], [0.0, 0.0, 0.0, 1.0]] }
    };
    let placement = match m.place {
        Place::Stand { at, front } => {
            // A right angle is written exactly.
            let round = |v: f64| if (v - v.round()).abs() < 1e-9 { v.round() } else { v };
            let f = Vec2::new(round(front.x), round(front.y));
            matrix((-f.perp()).to3(0.0), f.to3(0.0), Vec3::Z, at)
        }
        Place::Look { at, to } => {
            let back = Vec3::new(-to.x, -to.y, -to.z).normalized();
            let right = Vec3::Z.cross(back).normalized();
            matrix(right, back.cross(right), back, at)
        }
    };
    if !placement.m.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let layer = if matches!(shape, Shape3d::Camera { .. }) { super::CAMERA_LAYER } else { layer_of(m.category) };
    let model = Model3d { name: m.name, category: m.category, shape, placement, material: m.material, parts: BTreeMap::new(), info: m.info };
    let openings = m.openings.iter().map(|o| s.handles(o)).collect();
    Some(PlanObject { layer: layer.to_string(), model, level, sources: s.handles(&m.src), called: m.called, openings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_component_looks_where_it_should() {
        let s = Sheet { mpu: 0.001, ..Sheet::default() };
        let m = Made::new("x", Category3d::Generic, Shape3d::Box { size: Vec3::new(1.0, 1.0, 1.0) }, Vec3::new(2.0, 3.0, 0.5), "x")
            .facing(Vec2::new(-1.0, 0.0));
        let o = object(m, &s, 1.0, Vec2::ZERO, None).unwrap();
        let p = o.model.placement.apply(Vec3::new(0.0, 100.0, 0.0));
        assert!((p.x - 1900.0).abs() < 1e-9 && (p.y - 3000.0).abs() < 1e-9 && (p.z - 1500.0).abs() < 1e-9);
        let c = Made {
            place: Place::Look { at: Vec3::ZERO, to: Vec3::new(1.0, 0.0, 0.0) },
            ..Made::new("c", Category3d::Generic, Shape3d::Camera { fov: 1.0, ortho: 0.0, exposure: 0.0 }, Vec3::ZERO, "x")
        };
        let p = object(c, &s, 0.0, Vec2::ZERO, None).unwrap().model.placement;
        let ahead = p.apply(Vec3::new(0.0, 0.0, -1.0));
        let up = p.apply(Vec3::new(0.0, 1.0, 0.0));
        assert!((ahead.x - 1.0).abs() < 1e-12 && (up.z - 1.0).abs() < 1e-12);
    }
}
