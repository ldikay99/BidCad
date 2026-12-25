//! What a camera must not go through, the doors it may go through and the rooms it may visit.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bidcad_doc::{Category3d, Drawing, EntityKind, Handle, Model3d, OpeningKind, Shape3d, WallSide};
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3, point_in_polygon, shoelace, work};
use bidcad_mesh::{Bvh, TriMesh};

use super::Motion;
use super::boxes::{Boxes, meet};
use crate::build::opening::Fill;
use crate::build::{mat, path};
use crate::{Node, Scene, SceneMesh};

/// Closest the eye comes to anything, metres: nearer than this the picture is cut open.
const TOUCH: f64 = 0.08;
/// Longest step looked at in one go, metres.
const STEP: f64 = 0.08;
/// Most steps of a tour.
const MAX_STEPS: usize = 40_000;
/// A leaf that is open this far is out of the way.
const OPEN: f64 = 0.75;
/// How far a door is opened whose leaf would stand before a camera: less than all, still out of
/// the way.
const AJAR: f64 = 0.78;
/// Thickness of a leaf with some room, metres.
const LEAF: f64 = 0.09;
/// Closer behind an open leaf than this a camera sees little else, metres.
const BESIDE_LEAF: f64 = 0.25;
/// Openings with a sill this low let people through, metres.
const STEP_OVER: f64 = 0.4;
/// Smallest room worth a visit, square metres.
const SMALL_ROOM: f64 = 0.8;
/// Most rooms looked at.
const MAX_ROOMS: usize = 500;

/// A door, or a hole one can walk through; metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Door {
    pub wall: Handle,
    /// Number of the opening in its wall.
    pub index: usize,
    pub mark: String,
    pub kind: OpeningKind,
    /// In the middle of the wall, on the sill.
    pub at: Vec3,
    /// Along the wall, level.
    pub along: Vec2,
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub open: f64,
}

impl Door {
    /// It has leaves that are not open: the camera goes through them, which looks like a jump.
    pub fn shut(&self) -> bool {
        self.leaf() && self.open.abs() < OPEN
    }
    /// How far to open it for a camera that goes through and stops at `eyes`: all of it, unless
    /// the open leaf would stand between one of them and the room.
    pub fn opening(&self, eyes: &[Vec3]) -> f64 {
        if self.kind == OpeningKind::GlassSlider {
            return 1.0;
        }
        let (across, half) = (self.along.perp(), self.width / 2.0);
        let near = |p: Vec2| {
            let v = p - self.at.xy();
            // Open, the leaf stands at the edge of the doorway: who is in front of it is not shut in.
            (-LEAF..BESIDE_LEAF).contains(&(v.dot(self.along).abs() - half)) && v.dot(across).abs() < self.width + self.thickness + BESIDE_LEAF
        };
        if eyes.iter().any(|e| near(e.xy())) { AJAR } else { 1.0 }
    }
    fn leaf(&self) -> bool {
        self.kind.is_door()
    }
    /// Whether the way from `a` to `b` goes through it.
    pub fn passed(&self, a: Vec3, b: Vec3) -> bool {
        let across = self.along.perp();
        let (da, db) = ((a.xy() - self.at.xy()).dot(across), (b.xy() - self.at.xy()).dot(across));
        if da * db > 0.0 || da == db {
            return false;
        }
        let p = a + (b - a) * (da / (da - db));
        let (x, z) = ((p.xy() - self.at.xy()).dot(self.along).abs(), p.z - self.at.z);
        x < self.width / 2.0 && (-0.1..self.height + 0.1).contains(&z)
    }
}

/// A floor with a name; metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub handle: Handle,
    pub name: String,
    pub area: f64,
    pub outline: Vec<Vec2>,
    pub holes: Vec<Vec<Vec2>>,
    pub z: f64,
}

impl Room {
    pub fn holds(&self, p: Vec2) -> bool {
        point_in_polygon(&self.outline, p) && !self.holes.iter().any(|h| point_in_polygon(h, p))
    }
}

fn models(d: &Drawing) -> impl Iterator<Item = (Handle, &Model3d)> {
    d.model.iter().filter(|e| d.is_visible(e)).filter_map(|e| match &e.kind {
        EntityKind::Model3d(m) if mat::is_usable(&m.placement) => Some((e.handle, &**m)),
        _ => None,
    })
}

/// The rooms of a drawing, the largest first: its floors.
pub fn rooms(d: &Drawing) -> Vec<Room> {
    let k = crate::metres_per_unit(d);
    let mut out: Vec<Room> = models(d)
        .filter(|(_, m)| m.category == Category3d::Floor)
        .filter_map(|(handle, m)| {
            let Shape3d::Slab { profile, .. } = &m.shape else { return None };
            let flat = |l: &[PolyVertex]| l.iter().map(|v| (m.placement.apply(v.p.to3(0.0)) * k).xy()).collect::<Vec<Vec2>>();
            let (outline, holes) = (flat(&profile.outer), profile.holes.iter().map(|h| flat(h)).collect::<Vec<_>>());
            let area = shoelace(&outline).abs() - holes.iter().map(|h| shoelace(h).abs()).sum::<f64>();
            let name = m.info.get("room").map_or(m.name.as_str(), String::as_str).trim().chars().take(120).collect();
            let z = mat::origin(&m.placement).z * k;
            (area >= SMALL_ROOM && area.is_finite() && z.is_finite()).then_some(Room { handle, name, area, outline, holes, z })
        })
        .collect();
    out.sort_by(|a, b| b.area.total_cmp(&a.area).then(a.handle.cmp(&b.handle)));
    out.truncate(MAX_ROOMS);
    out
}

pub(crate) fn doors(d: &Drawing) -> Vec<Door> {
    let k = crate::metres_per_unit(d);
    let mut out = Vec::new();
    for (wall, m) in models(d) {
        let Shape3d::Wall { path: line, closed, thickness, side, openings, .. } = &m.shape else { continue };
        let Ok(curves) = path::pieces(line, *closed, 1.0) else { continue };
        let aside = match side {
            WallSide::Left => -thickness / 2.0,
            WallSide::Center => 0.0,
            WallSide::Right => thickness / 2.0,
        };
        for (index, o) in openings.iter().enumerate() {
            if o.sill * k > STEP_OVER || o.kind.is_window() {
                continue;
            }
            let mut width = o.width;
            let mut s = o.offset + o.width / 2.0;
            if o.kind == OpeningKind::GlassSlider {
                // One goes through where it opens, not through the pane that stays.
                let (a, b) = Fill::new(o, (o.width * k, o.height * k, thickness * k)).way_through();
                if b > a && k > 0.0 {
                    (s, width) = (o.offset + a.midpoint(b) / k, (b - a) / k);
                }
            }
            let Some(c) = curves.iter().find(|c| {
                let here = s <= c.len();
                if !here {
                    s -= c.len();
                }
                here
            }) else {
                continue;
            };
            let world = |p: Vec2| m.placement.apply(p.to3(o.sill)) * k;
            let (p, dir) = (c.beside(s, aside), c.dir(s));
            let (at, ahead) = (world(p), world(p + dir));
            let scale = (ahead - at).len();
            let along = (ahead - at).xy().normalized();
            if !at.is_finite() || along == Vec2::ZERO || !scale.is_finite() {
                continue;
            }
            let (width, height, thickness) = (width * scale, o.height * scale, thickness * scale);
            out.push(Door { wall, index, mark: o.mark.clone(), kind: o.kind, at, along, width, height, thickness, open: o.open });
        }
    }
    out
}

/// One object that stands in the way.
#[derive(Clone, Debug)]
struct Body {
    node: usize,
    lo: Vec3,
    hi: Vec3,
    to_local: Mat4,
    place: Mat4,
    bvh: Arc<Bvh>,
    /// The triangles of its window panes: from, to.
    glass: Arc<Vec<(u32, u32)>>,
}

/// What the tree of a mesh is made of: the mesh and which of its leaves are left out.
#[derive(PartialEq, Eq, Hash)]
struct Key {
    mesh: *const SceneMesh,
    shut: Vec<u32>,
}

/// The tree of a mesh and its panes.
type Made = Option<(Arc<Bvh>, Arc<Vec<(u32, u32)>>)>;

/// The doors of a node that are shut.
fn shut_of(node: &Node, doors: &[Door]) -> Vec<u32> {
    doors.iter().filter(|d| d.wall == node.handle && d.shut()).map(|d| d.index as u32).collect()
}

pub(super) fn closet(size: Vec3) -> bool {
    size.z > 1.7 && size.x.min(size.y) < 0.8
}

/// The model as something a camera cannot go through.
#[derive(Clone, Debug, Default)]
pub struct Solids {
    bodies: Vec<Body>,
    boxes: Boxes,
    /// Furniture that is tall and flat.
    closets: HashSet<Handle>,
    pub doors: Vec<Door>,
    /// Name, object and kind of the nodes of the scene.
    names: Vec<(String, Handle, Category3d)>,
    ground: Option<f64>,
    openings: Vec<Vec<Vec2>>,
    /// Lowest and highest corner of what was looked at.
    pub bounds: Option<(Vec3, Vec3)>,
}

fn vec(p: [f32; 3]) -> Vec3 {
    let [x, y, z] = p.map(f64::from);
    Vec3::new(x, y, z)
}

fn box_of(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    let (hi, lo) = (Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY), Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY));
    points.fold((lo, hi), |(a, b), p| (Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), Vec3::new(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z))))
}

/// Triangles of a node in the coordinates of its mesh, without the leaves of doors that are
/// shut: a person opens them. Glass stays; which triangles are glass comes with them.
pub(super) fn triangles(node: &Node, mesh: &SceneMesh, doors: &[Door]) -> (Vec<[u32; 3]>, Vec<(u32, u32)>) {
    let shut = shut_of(node, doors);
    let left = mesh.without(|m| shut.contains(&m.of));
    let at = |i: u32| left.partition_point(|t| t.0 * 3 < i as usize) as u32;
    let panes = mesh.parts.iter().filter(|p| p.name == "glass").map(|p| (at(p.start), at(p.start.saturating_add(p.count))));
    let panes = panes.collect();
    (left.into_iter().map(|t| t.1).collect(), panes)
}

impl Solids {
    /// Everything of the scene that comes into `region`, or all of it.
    pub fn new(d: &Drawing, scene: &Scene, region: Option<(Vec3, Vec3)>) -> Solids {
        Solids::made(d, scene, region, false, HashMap::new())
    }

    /// All of a scene that differs in some doors from `was`, whose solids these are: what did not change is taken from them.
    pub fn again(&self, was: &Scene, d: &Drawing, scene: &Scene) -> Solids {
        let known = self.bodies.iter().filter_map(|b| {
            let n = was.nodes.get(b.node)?;
            let shut = shut_of(n, &self.doors);
            Some((Key { mesh: Arc::as_ptr(was.meshes.get(n.mesh as usize)?), shut }, Some((b.bvh.clone(), b.glass.clone()))))
        });
        Solids::made(d, scene, None, false, known.collect())
    }

    /// All of the scene as it is seen: doors that are shut are in the way.
    pub fn as_drawn(d: &Drawing, scene: &Scene) -> Solids {
        Solids::made(d, scene, None, true, HashMap::new())
    }

    fn made(d: &Drawing, scene: &Scene, region: Option<(Vec3, Vec3)>, leaves: bool, mut known: HashMap<Key, Made>) -> Solids {
        let doors = doors(d);
        let mut boxes: HashMap<u32, (Vec3, Vec3)> = HashMap::new();
        let mut out = Solids {
            names: scene.nodes.iter().map(|n| (n.name.clone(), n.handle, n.category)).collect(),
            ground: Some(scene.settings.ground_level).filter(|z| scene.settings.ground && z.is_finite()),
            openings: scene.ground_openings.clone(),
            bounds: scene.bounds,
            ..Solids::default()
        };
        for (i, n) in scene.nodes.iter().enumerate() {
            if work::stop(i as f64 / scene.nodes.len() as f64) {
                break;
            }
            let Some(mesh) = scene.meshes.get(n.mesh as usize) else { continue };
            let local = *boxes.entry(n.mesh).or_insert_with(|| box_of(mesh.positions.iter().map(|p| vec(*p))));
            if !(local.0.is_finite() && local.1.is_finite()) {
                continue;
            }
            let corners = (0..8).map(|c| {
                let pick = |bit: usize, a: f64, b: f64| if c & bit == 0 { a } else { b };
                n.transform.apply(Vec3::new(pick(1, local.0.x, local.1.x), pick(2, local.0.y, local.1.y), pick(4, local.0.z, local.1.z)))
            });
            let (lo, hi) = box_of(corners);
            let Some(to_local) = mat::inverse(&n.transform) else { continue };
            if region.is_some_and(|r| !meet(r, (lo, hi))) {
                continue;
            }
            let shut = if leaves { Vec::new() } else { shut_of(n, &doors) };
            let make = || {
                let (tris, glass) = triangles(n, mesh, if leaves { &[] } else { &doors });
                let t = TriMesh::from_triangles(mesh.positions.iter().map(|p| vec(*p)).collect(), tris, 0).ok()?;
                Some((Arc::new(Bvh::new(&t).ok()?), Arc::new(glass)))
            };
            let bvh = known.entry(Key { mesh: Arc::as_ptr(mesh), shut }).or_insert_with(make).clone();
            if let Some((bvh, glass)) = bvh {
                out.bodies.push(Body { node: i, lo, hi, to_local, place: n.transform, bvh, glass });
            }
        }
        out.boxes = Boxes::new(&out.bodies.iter().map(|b| (b.lo, b.hi)).collect::<Vec<_>>());
        out.closets = out.things().filter(|(_, _, c, lo, hi)| *c == Category3d::Furniture && closet(*hi - *lo)).map(|t| t.1).collect();
        out.doors = doors;
        out
    }

    /// The first thing between two points: how far along, where and which node.
    pub fn between(&self, a: Vec3, b: Vec3) -> Option<(f64, Vec3, usize)> {
        let d = b - a;
        if !(a.is_finite() && b.is_finite()) || d == Vec3::ZERO {
            return None;
        }
        let (t, i, _) = self.first(a, d, 1.0)?;
        Some((t, a + d * t, self.bodies.get(i)?.node))
    }

    /// What one sees from `at` in a direction of unit length: how far away, where, of which object and of
    /// what kind; panes of windows are windows.
    pub(super) fn sight(&self, at: Vec3, dir: Vec3, reach: f64) -> Option<(f64, Vec3, Handle, Category3d)> {
        if !(at.is_finite() && dir.is_finite() && reach > 0.0) {
            return None;
        }
        let (t, i, tri) = self.first(at, dir, reach)?;
        let b = self.bodies.get(i)?;
        let (_, handle, category) = self.names.get(b.node)?;
        let pane = b.glass.iter().any(|(from, to)| (*from..*to).contains(&tri))
            && matches!(category, Category3d::Wall | Category3d::Door | Category3d::Window);
        Some((t, at + dir * t, *handle, if pane { Category3d::Window } else { *category }))
    }

    /// The first thing a ray meets: how far away in lengths of `dir`, the number of its body and the triangle.
    fn first(&self, at: Vec3, dir: Vec3, reach: f64) -> Option<(f64, usize, u32)> {
        let mut best: Option<(f64, usize, u32)> = None;
        self.boxes.ray(at, dir, reach, |i, limit| {
            let Some(b) = self.bodies.get(i) else { return limit };
            let o = b.to_local.apply(at);
            match b.bvh.ray(o, b.to_local.apply(at + dir) - o, limit) {
                // Of two at the same place the first counts, in whatever order they are asked.
                Some(h) if best.is_none_or(|q| h.t < q.0 || (h.t == q.0 && i < q.1)) => {
                    best = Some((h.t, i, h.tri));
                    h.t
                }
                _ => limit,
            }
        });
        best
    }

    /// The nodes of the scene with their boxes.
    pub(super) fn things(&self) -> impl Iterator<Item = (&str, Handle, Category3d, Vec3, Vec3)> {
        self.bodies.iter().filter_map(|b| self.names.get(b.node).map(|(n, h, c)| (n.as_str(), *h, *c, b.lo, b.hi)))
    }

    /// Tall and flat furniture: nobody looks at a closet.
    pub(super) fn closet(&self, h: Handle) -> bool {
        self.closets.contains(&h)
    }

    pub(super) fn touching(&self, p: Vec3, far: f64) -> bool {
        self.touches(p, far).is_some()
    }

    /// It is inside of something.
    pub(super) fn holds(&self, p: Vec3) -> bool {
        self.inside(p).is_some()
    }

    /// How far one sees from `at` in a direction of unit length, `reach` at most.
    pub fn free(&self, at: Vec3, dir: Vec3, reach: f64) -> f64 {
        self.between(at, at + dir * reach).map_or(reach, |h| h.0 * reach)
    }

    fn inside(&self, p: Vec3) -> Option<usize> {
        self.near(p, p).find(|b| b.bvh.contains(b.to_local.apply(p))).map(|b| b.node)
    }

    /// The bodies that come into a box, in their order.
    fn near(&self, lo: Vec3, hi: Vec3) -> impl Iterator<Item = &Body> {
        self.boxes.near((lo, hi)).into_iter().filter_map(|i| self.bodies.get(i)).filter(move |b| meet((lo, hi), (b.lo, b.hi)))
    }

    /// Nothing comes into a box.
    pub(super) fn empty(&self, lo: Vec3, hi: Vec3) -> bool {
        self.near(lo, hi).next().is_none()
    }

    /// The room a camera at `p` has, up to [`TOUCH`]: some stand in the very corner of a room.
    fn room(&self, p: Vec3) -> f64 {
        [TOUCH, 0.06, 0.045, 0.03].into_iter().find(|r| self.touches(p, *r).is_none()).unwrap_or(0.02)
    }

    /// Something closer to `p` than `far`.
    fn touches(&self, p: Vec3, far: f64) -> Option<(Vec3, usize)> {
        let reach = Vec3::new(far, far, far);
        const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
        const AROUND: [(f64, f64, f64); 10] = [
            (1.0, 0.0, 0.0),
            (-1.0, 0.0, 0.0),
            (0.0, 1.0, 0.0),
            (0.0, -1.0, 0.0),
            (0.0, 0.0, 1.0),
            (0.0, 0.0, -1.0),
            (D, D, 0.0),
            (-D, D, 0.0),
            (D, -D, 0.0),
            (-D, -D, 0.0),
        ];
        self.near(p - reach, p + reach).find_map(|b| {
            let o = b.to_local.apply(p);
            AROUND.iter().find_map(|(x, y, z)| {
                let e = p + Vec3::new(*x, *y, *z) * far;
                b.bvh.ray(o, b.to_local.apply(e) - o, 1.0).map(|h| (b.place.apply(h.point), b.node))
            })
        })
    }

    fn open_ground(&self, p: Vec2) -> bool {
        self.openings.iter().any(|o| point_in_polygon(o, p))
    }

    /// The ground between two points.
    fn ground_between(&self, a: Vec3, b: Vec3) -> Option<Vec3> {
        let z = self.ground?;
        if (a.z - z) * (b.z - z) >= 0.0 {
            return None;
        }
        let p = a + (b - a) * ((a.z - z) / (a.z - b.z));
        (!self.open_ground(p.xy())).then_some(p)
    }

    fn named(&self, node: Option<usize>) -> (String, Option<Handle>, Option<Category3d>) {
        match node.and_then(|n| self.names.get(n)) {
            Some((name, h, c)) => (name.clone(), Some(*h), Some(*c)),
            None => ("the ground".into(), None, None),
        }
    }

    pub(super) fn open_grounds(&self) -> &[Vec<Vec2>] {
        &self.openings
    }
    /// Only the doors, the ground and the bounds: for whoever looks at the triangles anyway.
    pub(crate) fn outline(d: &Drawing, scene: &Scene) -> Solids {
        Solids {
            ground: Some(scene.settings.ground_level).filter(|z| scene.settings.ground && z.is_finite()),
            openings: scene.ground_openings.clone(),
            bounds: scene.bounds,
            doors: doors(d),
            ..Solids::default()
        }
    }

    pub(super) fn ground(&self) -> Option<f64> {
        self.ground
    }
    pub(super) fn ground_is_open(&self, p: Vec2) -> bool {
        self.open_ground(p)
    }
}

/// A stretch that goes through something.
#[derive(Clone, Debug, PartialEq)]
pub struct Crossing {
    /// From stop `stretch` (counting from 0) to the next one.
    pub stretch: usize,
    /// Seconds from the beginning of the tour.
    pub time: f64,
    pub at: Vec3,
    pub name: String,
    pub handle: Option<Handle>,
    pub category: Option<Category3d>,
    /// The camera stands in it at stop `stretch`, before and after a cut.
    pub still: bool,
}

/// The first thing each stretch goes through or touches, if any.
pub fn crossings(m: &Motion, solids: &Solids) -> Vec<Crossing> {
    let mut out: Vec<Crossing> = (0..m.stretches()).filter_map(|i| crossing(m, i, solids)).collect();
    // Where the camera never moves nothing was looked at yet.
    let jumps = |i: Option<usize>| i.is_none_or(|i| m.stretch(i).is_none());
    for (i, time) in m.arrivals().into_iter().enumerate().filter(|(i, _)| jumps(i.checked_sub(1)) && jumps(Some(*i))) {
        let at = m.at(time).eye;
        if let Some(n) = solids.inside(at) {
            let (name, handle, category) = solids.named(Some(n));
            out.push(Crossing { stretch: i, time, at, name, handle, category, still: true });
        }
    }
    out.sort_by_key(|c| c.stretch);
    out
}

/// What stretch `i` goes through or touches first.
pub(super) fn crossing(m: &Motion, i: usize, solids: &Solids) -> Option<Crossing> {
    let (from, to) = m.stretch(i)?;
    let long = line_length(m, from, to);
    let steps = ((long / STEP).ceil() as usize).clamp(4, (MAX_STEPS / m.stretches().max(1)).max(8));
    let mut last = m.at(from).eye;
    let found = |time: f64, at: Vec3, node: Option<usize>| {
        let (name, handle, category) = solids.named(node);
        Some(Crossing { stretch: i, time, at, name, handle, category, still: false })
    };
    if let Some(n) = solids.inside(last) {
        return found(from, last, Some(n));
    }
    // Where the person put the camera is near enough: between two such places it need not keep off more.
    let far = solids.room(last).min(solids.room(m.at(to).eye));
    if let Some((at, n)) = solids.touches(last, far) {
        return found(from, at, Some(n));
    }
    for j in 1..=steps {
        let t = from + (to - from) * j as f64 / steps as f64;
        let p = m.at(t).eye;
        if let Some((_, at, n)) = solids.between(last, p) {
            return found(t, at, Some(n));
        }
        if let Some(at) = solids.ground_between(last, p) {
            return found(t, at, None);
        }
        if (p - last).len() > 1e-6
            && let Some((at, n)) = solids.touches(p, far)
        {
            return found(t, at, Some(n));
        }
        last = p;
    }
    None
}

fn line_length(m: &Motion, from: f64, to: f64) -> f64 {
    let at = |i: usize| m.at(from + (to - from) * i as f64 / 12.0).eye;
    (1..=12).map(|i| (at(i) - at(i - 1)).len()).sum::<f64>().min(1e9)
}

/// The doors a tour goes through, as the stretch and the number in [`Solids::doors`].
pub fn doors_passed(m: &Motion, solids: &Solids) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for i in 0..m.stretches() {
        let Some((from, to)) = m.stretch(i) else { continue };
        let steps = ((line_length(m, from, to) / 0.2).ceil() as usize).clamp(4, 2000);
        let mut last = m.at(from).eye;
        for j in 1..=steps {
            let p = m.at(from + (to - from) * j as f64 / steps as f64).eye;
            for (n, _) in solids.doors.iter().enumerate().filter(|(_, d)| d.passed(last, p)) {
                if !out.contains(&(i, n)) {
                    out.push((i, n));
                }
            }
            last = p;
        }
    }
    out
}

#[cfg(test)]
#[path = "solid_tests.rs"]
mod tests;
