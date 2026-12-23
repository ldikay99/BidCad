//! Faces of two objects in one plane, or nearly: which one a picture shows there is decided here, once
//! for every renderer, and [`pairs`] names them.
//!
//! Only flat pieces count, those a hand covers or more. Faces that look away from each other are not
//! met: where a box stands on a floor nobody looks between them. A surface without a body, such as a
//! sign or a line on a road, is seen from both sides.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

use bidcad_doc::{Category3d, Material3d, Pattern3d};
use bidcad_geom::{Mat4, Vec3};

use crate::{Scene, SceneMesh};

mod overlap;
mod tree;

/// Faces this close are in one plane, metres.
pub const SAME: f64 = 1e-4;
/// The most that objects are ordered over each other.
pub const MOST: u8 = 15;
/// Smallest flat piece, and smallest overlap, square metres.
const PIECE: f64 = 0.01;
const LEAST: f64 = 4e-4;
/// Flat pieces of one mesh: the largest.
const PIECES: usize = 512;
/// A body is at least this thick, metres.
const THICK: f64 = 1e-3;

/// A flat piece of a mesh, in its own coordinates.
#[derive(Clone, Debug)]
struct Flat {
    normal: Vec3,
    middle: Vec3,
    lo: Vec3,
    hi: Vec3,
    area: f64,
    corners: Vec<[Vec3; 3]>,
    material: u32,
    /// How deep the whole mesh is behind it.
    deep: f64,
}

/// The flat pieces of a mesh.
#[derive(Clone, Debug, Default)]
pub struct Flats(Vec<Flat>);

/// Two objects with faces in the same place. The second one is in front.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    /// Indices in [`Scene::nodes`].
    pub under: u32,
    pub over: u32,
    /// Where they meet, some places with the largest part first, and the way the faces look.
    pub at: Vec<Vec3>,
    pub normal: Vec3,
    /// How far the faces are apart, metres.
    pub gap: f64,
    /// Of what they share, square metres; at least, when it was not measured to the end.
    pub area: f64,
    /// Materials of both, indices in [`Scene::materials`].
    pub materials: [u32; 2],
    /// They look the same: nobody can tell which one shows.
    pub alike: bool,
    /// Neither has a body: they are seen from both sides, and in front is only so from one.
    pub open: bool,
}

pub(crate) fn lower(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z))
}

pub(crate) fn upper(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z))
}

fn bounds(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.fold(None, |b, p| Some(b.map_or((p, p), |(lo, hi)| (lower(lo, p), upper(hi, p)))))
}

/// Numbers of planes, for as many triangles as there are: nobody chooses them to collide.
#[derive(Clone, Default)]
struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<4>();
        words.iter().for_each(|w| self.write_u32(u32::from_le_bytes(*w)));
        rest.iter().for_each(|b| self.write_u32(u32::from(*b)));
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0.rotate_left(23) ^ u64::from(v)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 ^= self.0 >> 29;
    }
}

impl Flats {
    /// `grown`: how much larger an area of the mesh is in the scene, at most.
    pub fn of(m: &SceneMesh, grown: f64) -> Flats {
        let least = PIECE / grown.max(1e-9);
        let around = bounds(m.positions.iter().map(|p| vec3(*p)).filter(|p| p.is_finite()));
        let Some((lo, hi)) = around else { return Flats::default() };
        // The largest cut through its box.
        let mut d = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
        d.sort_by(|a, b| b.total_cmp(a));
        if d[0] * d[1].hypot(d[2]) < least {
            return Flats::default();
        }
        let point = |i: u32| m.positions.get(i as usize).map(|p| vec3(*p)).filter(|p| p.is_finite());
        let whole = [crate::MeshPart { count: u32::MAX, material: u32::MAX, ..Default::default() }];
        let parts = if m.parts.is_empty() { &whole[..] } else { &m.parts };
        let triangles = |part: &crate::MeshPart| {
            let from = (part.start as usize).min(m.indices.len());
            let to = from.saturating_add(part.count as usize).min(m.indices.len());
            m.indices.get(from..to).unwrap_or(&[]).as_chunks::<3>().0
        };
        // First which plane each triangle is in and how large the planes are: most are too small to keep.
        let mut planes: HashMap<[i32; 5], u32, BuildHasherDefault<Quick>> = HashMap::default();
        let mut sums: Vec<(Vec3, f64)> = Vec::new();
        let mut of: Vec<u32> = Vec::new();
        let mut last = ([i32::MIN; 5], u32::MAX);
        for part in parts {
            for [a, b, c] in triangles(part) {
                of.push(u32::MAX);
                let (Some(p), Some(q), Some(r)) = (point(*a), point(*b), point(*c)) else { continue };
                let across = (q - p).cross(r - p);
                let area = across.len() / 2.0;
                if area < least * 1e-6 {
                    continue;
                }
                let mut normal = across * (0.5 / area);
                // Outside is where the light of the surface comes from, whichever way it is wound.
                if m.normals.get(*a as usize).is_some_and(|n| normal.dot(vec3(*n)) < 0.0) {
                    normal = -normal;
                }
                let n = |v: f64| (v * 1000.0).round() as i32;
                let key = [n(normal.x), n(normal.y), n(normal.z), n(normal.dot(p) * 2.0), part.material.cast_signed()];
                if key != last.0 {
                    let at = *planes.entry(key).or_insert_with(|| {
                        sums.push((Vec3::ZERO, 0.0));
                        sums.len() as u32 - 1
                    });
                    last = (key, at);
                }
                if let (Some(s), Some(t)) = (sums.get_mut(last.1 as usize), of.last_mut()) {
                    *s = (s.0 + normal * area, s.1 + area);
                    *t = last.1;
                }
            }
        }
        let mut kept: Vec<(u32, f64)> = (0u32..).zip(&sums).filter(|(_, s)| s.1 >= least).map(|(i, s)| (i, s.1)).collect();
        if kept.len() > PIECES {
            kept.sort_by(|a, b| b.1.total_cmp(&a.1));
            kept.truncate(PIECES);
        }
        let box_: [Vec3; 8] = std::array::from_fn(|i| corner(lo, hi, i));
        let mut slots = vec![u32::MAX; sums.len()];
        let mut out: Vec<Flat> = Vec::with_capacity(kept.len());
        for (i, area) in kept {
            let (Some(sum), Some(slot)) = (sums.get(i as usize), slots.get_mut(i as usize)) else { continue };
            *slot = out.len() as u32;
            let normal = sum.0.normalized();
            let along = box_.map(|p| p.dot(normal));
            let deep = along.iter().copied().fold(f64::NEG_INFINITY, f64::max) - along.iter().copied().fold(f64::INFINITY, f64::min);
            out.push(Flat { normal, middle: Vec3::ZERO, lo: hi, hi: lo, area, corners: Vec::new(), material: 0, deep });
        }
        let mut of = of.into_iter();
        for part in parts {
            for t in triangles(part) {
                let slot = of.next().and_then(|i| slots.get(i as usize)).copied();
                let Some(f) = slot.and_then(|s| out.get_mut(s as usize)) else { continue };
                let [Some(p), Some(q), Some(r)] = t.map(point) else { continue };
                f.middle = f.middle + (p + q + r) * ((q - p).cross(r - p).len() / 6.0);
                (f.lo, f.hi) = (lower(f.lo, lower(p, lower(q, r))), upper(f.hi, upper(p, upper(q, r))));
                f.corners.push([p, q, r]);
                f.material = part.material;
            }
        }
        out.iter_mut().for_each(|f| f.middle = f.middle * (1.0 / f.area));
        Flats(out)
    }
}

fn corner(lo: Vec3, hi: Vec3, i: usize) -> Vec3 {
    let c = |bit: usize, a: f64, b: f64| if i & bit == 0 { a } else { b };
    Vec3::new(c(1, lo.x, hi.x), c(2, lo.y, hi.y), c(4, lo.z, hi.z))
}

/// Where an object stands: its transform and what turns its normals.
struct Placing {
    m: Mat4,
    turn: [Vec3; 3],
    /// How much larger a volume is in the scene.
    grown: f64,
}

impl Placing {
    fn new(m: &Mat4) -> Option<Placing> {
        let r = &m.m;
        if !r.iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let [a, b, c, _] = r.map(|r| Vec3::new(r[0], r[1], r[2]));
        let det = a.dot(b.cross(c));
        // (Rows of cofactors: the inverse transpose, but for its size.)
        let k = 1.0 / det;
        (det.abs() > 1e-18 && k.is_finite()).then(|| Placing { m: *m, turn: [b.cross(c) * k, c.cross(a) * k, a.cross(b) * k], grown: det.abs() })
    }

    /// How far apart two planes with this normal are in the scene that are 1 apart in the object.
    fn apart(&self, n: Vec3) -> f64 {
        1.0 / Vec3::new(self.turn[0].dot(n), self.turn[1].dot(n), self.turn[2].dot(n)).len().max(1e-12)
    }

    /// How much larger a face with this normal is in the scene.
    fn face(&self, n: Vec3) -> f64 {
        self.grown / self.apart(n)
    }

    /// The same for any face, at most.
    fn largest(&self) -> f64 {
        self.grown * self.turn.map(|t| t.dot(t)).iter().sum::<f64>().sqrt()
    }

    /// Where the object's own origin is.
    fn at(&self) -> Vec3 {
        let [x, y, z, _] = self.m.m.map(|r| r[3]);
        Vec3::new(x, y, z)
    }

    /// A way of the scene in the object's coordinates.
    fn back(&self, v: Vec3) -> Vec3 {
        self.turn[0] * v.x + self.turn[1] * v.y + self.turn[2] * v.z
    }

    fn normal(&self, n: Vec3) -> Vec3 {
        Vec3::new(self.turn[0].dot(n), self.turn[1].dot(n), self.turn[2].dot(n)).normalized()
    }
}

/// A flat piece where it is in the scene.
#[derive(Clone, Copy)]
struct Face {
    node: u32,
    flat: u32,
    normal: Vec3,
    middle: Vec3,
    /// There is no body behind it.
    sheet: bool,
}

/// The flat pieces of meshes that were looked at: with them a changed scene takes less time.
#[derive(Default)]
pub struct Known(HashMap<usize, (Arc<SceneMesh>, f64, Arc<Flats>)>);

/// The search for the faces of a scene that meet, a little at a time.
pub struct Search {
    within: f64,
    whole: bool,
    old: Known,
    known: Known,
    /// By mesh and by node.
    flats: Vec<Option<Arc<Flats>>>,
    placings: Vec<Option<Placing>>,
    /// How much larger areas of each mesh are where it is largest, and the area of all flat pieces of each node.
    grown: Vec<f64>,
    areas: Vec<f64>,
    faces: Vec<Face>,
    boxes: Vec<(Vec3, Vec3)>,
    touching: Option<tree::Touching>,
    out: Vec<Pair>,
    /// Two objects and the way of looking: where in `out`.
    at: HashMap<(u32, u32, [i32; 3]), usize>,
}

impl Search {
    /// For pairs of objects with faces no farther apart than `within` metres. `whole`: with the area of all
    /// they share.
    pub fn new(within: f64, whole: bool, known: Known) -> Search {
        Search {
            within: if within.is_finite() { within.clamp(0.0, 0.1) } else { SAME },
            whole,
            old: known,
            known: Known::default(),
            flats: Vec::new(),
            placings: Vec::new(),
            grown: Vec::new(),
            areas: Vec::new(),
            faces: Vec::new(),
            boxes: Vec::new(),
            touching: None,
            out: Vec::new(),
            at: HashMap::new(),
        }
    }

    /// Go on for as long as `more` says, always with the same scene. True when all is found.
    pub fn step(&mut self, scene: &Scene, mut more: impl FnMut() -> bool) -> bool {
        if self.grown.len() != scene.meshes.len() {
            self.flats.resize(scene.meshes.len(), None);
            self.grown.resize(scene.meshes.len(), 0.0);
            for n in &scene.nodes {
                if let (Some(g), Some(p)) = (self.grown.get_mut(n.mesh as usize), Placing::new(&n.transform)) {
                    *g = g.max(p.largest());
                }
            }
        }
        while self.placings.len() < scene.nodes.len() {
            self.place(scene);
            if !more() {
                return false;
            }
        }
        let mut touching = self.touching.take().unwrap_or_else(|| tree::Touching::new(std::mem::take(&mut self.boxes)));
        while touching.step(&mut |i, j| self.meet(scene, i, j)) {
            if !more() {
                self.touching = Some(touching);
                return false;
            }
        }
        true
    }

    /// What was found, each two objects once for every way their faces look, and what to begin the next
    /// search with.
    pub fn done(mut self) -> (Vec<Pair>, Known) {
        self.out.sort_by_key(|p| (p.under, p.over));
        (self.out, self.known)
    }

    /// The faces of the next node.
    fn place(&mut self, scene: &Scene) {
        let node = self.placings.len() as u32;
        let Some(n) = scene.nodes.get(node as usize) else { return };
        // Leaves and needles are no walls.
        let placing = Placing::new(&n.transform).filter(|_| n.category != Category3d::Vegetation);
        let mut area = 0.0;
        if let (Some(p), Some(mesh), Some(slot)) = (&placing, scene.meshes.get(n.mesh as usize), self.flats.get_mut(n.mesh as usize)) {
            let made = slot.get_or_insert_with(|| {
                let key = Arc::as_ptr(mesh) as usize;
                let grown = self.grown.get(n.mesh as usize).copied().unwrap_or(1.0);
                let new = || (Arc::clone(mesh), grown, Arc::new(Flats::of(mesh, grown)));
                let old = self.old.0.remove(&key).filter(|o| o.1 >= grown);
                Arc::clone(&self.known.0.entry(key).or_insert_with(|| old.unwrap_or_else(new)).2)
            });
            let grow = Vec3::new(1.0, 1.0, 1.0) * (self.within / 2.0 + 1e-6);
            for (flat, f) in (0u32..).zip(&made.0) {
                let own = f.area * p.face(f.normal);
                area += own;
                let Some((lo, hi)) = bounds((0..8).map(|i| p.m.apply(corner(f.lo, f.hi, i)))).filter(|_| own >= PIECE) else { continue };
                let sheet = f.deep * p.apart(f.normal) < THICK;
                self.faces.push(Face { node, flat, normal: p.normal(f.normal), middle: p.m.apply(f.middle), sheet });
                self.boxes.push((lo - grow, hi + grow));
            }
        }
        self.areas.push(area);
        self.placings.push(placing);
    }

    fn flat(&self, scene: &Scene, f: &Face) -> Option<(&Flat, &Placing)> {
        let mesh = scene.nodes.get(f.node as usize)?.mesh;
        let flat = self.flats.get(mesh as usize)?.as_ref()?.0.get(f.flat as usize)?;
        Some((flat, self.placings.get(f.node as usize)?.as_ref()?))
    }

    /// Who wins in one plane: what is put on others before what carries them, then the smaller one, then
    /// the later one of the drawing.
    fn weight(&self, scene: &Scene, node: u32) -> (bool, i64, u32) {
        use Category3d::{Ceiling, Floor, Foundation, Generic, Roof, Site, Structure, Wall};
        let n = scene.nodes.get(node as usize);
        let carries = n.is_none_or(|n| matches!(n.category, Generic | Site | Foundation | Structure | Floor | Ceiling | Roof | Wall));
        let area = self.areas.get(node as usize).copied().unwrap_or(0.0);
        (!carries, -(area.max(1e-9).ln() * 25.0).round() as i64, node)
    }

    /// Two faces whose boxes touch.
    fn meet(&mut self, scene: &Scene, i: u32, j: u32) {
        let (Some(a), Some(b)) = (self.faces.get(i as usize).copied(), self.faces.get(j as usize).copied()) else { return };
        let facing = a.normal.dot(b.normal);
        if a.node == b.node || facing.abs() < 1.0 - 1e-6 {
            return;
        }
        let (Some((fa, pa)), Some((fb, pb))) = (self.flat(scene, &a), self.flat(scene, &b)) else { return };
        if facing < 0.0 && !a.sheet && !b.sheet {
            return;
        }
        // The way of the one with a body.
        let normal = if a.sheet && !b.sheet { b.normal } else { a.normal };
        let apart = b.middle - a.middle;
        if apart.dot(normal).abs() > self.within + apart.len() * 2e-3 {
            return;
        }
        let key = (a.node.min(b.node), a.node.max(b.node), [normal.x, normal.y, normal.z].map(|v| (v * 100.0).round() as i32));
        let known = self.at.get(&key).copied();
        if known.is_some() && !self.whole {
            return;
        }
        let Some(o) = overlap::of((fa, pa), (fb, pb), normal, self.whole) else { return };
        let Some(&there) = o.spots.first() else { return };
        // How far the second one is in front of the first, there.
        let gap = height(there, &a) * a.normal.dot(normal).signum() - height(there, &b) * b.normal.dot(normal).signum();
        if gap.abs() > self.within {
            return;
        }
        let (materials, open) = ([fa.material, fb.material], a.sheet && b.sheet);
        if let Some(p) = known.and_then(|k| self.out.get_mut(k)) {
            p.area += o.area;
            p.at.extend(o.spots);
            return;
        }
        let first = if gap.abs() > SAME { gap > 0.0 } else { self.weight(scene, b.node) > self.weight(scene, a.node) };
        let (under, over, materials) = if first { (a.node, b.node, materials) } else { (b.node, a.node, [materials[1], materials[0]]) };
        self.at.insert(key, self.out.len());
        self.out.push(Pair { under, over, at: o.spots, normal, gap: gap.abs(), area: o.area, materials, alike: alike(scene, materials), open });
    }
}

/// Two materials look the same wherever they are.
fn alike(scene: &Scene, [a, b]: [u32; 2]) -> bool {
    let look = |i: u32| scene.materials.get(i as usize).map(|m| Material3d { name: String::new(), ..m.clone() });
    let plain = |i: u32| scene.materials.get(i as usize).is_none_or(|m| m.pattern == Pattern3d::None && m.layers.is_empty());
    plain(a) && (a == b || plain(b) && look(a) == look(b))
}

/// How far a point is over a face.
fn height(p: Vec3, f: &Face) -> f64 {
    (p - f.middle).dot(f.normal)
}

/// All of a [`Search`] at once.
pub fn pairs(scene: &Scene, within: f64, whole: bool) -> Vec<Pair> {
    let mut search = Search::new(within, whole, Known::default());
    search.step(scene, || true);
    search.done().0
}

/// How many objects each node is laid over ([`MOST`] at most): the higher one shows.
pub fn ranks(nodes: usize, pairs: &[Pair]) -> Vec<u8> {
    let mut rank = vec![0u8; nodes];
    let mut over: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut under: HashMap<u32, usize> = HashMap::new();
    for p in pairs {
        over.entry(p.under).or_default().push(p.over);
        *under.entry(p.over).or_default() += 1;
    }
    let mut waiting: std::collections::BTreeSet<u32> = under.keys().copied().collect();
    let mut ready: Vec<u32> = over.keys().filter(|n| !under.contains_key(n)).copied().collect();
    ready.sort_unstable();
    loop {
        // Three that lie over each other in turn have no first one: the earliest is.
        let Some(n) = ready.pop().or_else(|| waiting.pop_first()) else { return rank };
        waiting.remove(&n);
        let mine = rank.get(n as usize).copied().unwrap_or(0);
        for o in over.remove(&n).unwrap_or_default() {
            if let Some(r) = rank.get_mut(o as usize).filter(|_| waiting.contains(&o)) {
                *r = (*r).max(mine.saturating_add(1).min(MOST));
            }
            if let Some(k) = under.get_mut(&o) {
                *k = k.saturating_sub(1);
                if *k == 0 && waiting.remove(&o) {
                    ready.push(o);
                }
            }
        }
    }
}

/// Transforms for renderers that follow rays, of the nodes that need another one: with them the faces that
/// win stand out by the tenths of a millimetre that a ray can tell apart.
pub fn settled(scene: &Scene) -> Vec<(u32, Mat4)> {
    let mut pairs = pairs(scene, 1e-3, false);
    pairs.retain(|p| !p.alike);
    let rank = ranks(scene.nodes.len(), &pairs);
    let reach = scene.bounds.map_or(0.0, |(lo, hi)| (hi - lo).len() / 2.0);
    let step = if reach.is_finite() { (reach * 1e-6).clamp(2e-4, 2e-3) } else { 2e-4 };
    // The faces of each node that win: the way they look, and how far along it they are.
    let mut won: std::collections::BTreeMap<u32, Vec<(Vec3, f64)>> = std::collections::BTreeMap::new();
    for p in &pairs {
        let l = won.entry(p.over).or_default();
        if !l.iter().any(|(n, _)| n.dot(p.normal) > 0.999) {
            l.push((p.normal, p.at.first().map_or(0.0, |a| a.dot(p.normal))));
        }
    }
    let mut out = Vec::new();
    for (node, mut faces) in won {
        let (Some(n), Some(rank)) = (scene.nodes.get(node as usize), rank.get(node as usize)) else { continue };
        let by = f64::from(*rank) * step;
        let mut m = n.transform;
        while let Some((n, s)) = faces.pop() {
            let back = faces.iter().position(|(o, _)| o.dot(n) < -0.999).map(|i| faces.swap_remove(i).1);
            // Along `n` a point at `s` goes out by `by`; with a face on the other side the object grows both ways.
            let (grow, shift) = match back.map(|b| s + b).filter(|t| *t > THICK) {
                Some(thick) => (2.0 * by / thick, by - 2.0 * by / thick * s),
                None => (0.0, if back.is_some() { 0.0 } else { by }),
            };
            m = pushed(&m, n, grow, shift);
        }
        out.push((node, m));
    }
    out
}

/// Every point `p` of `m` moved along `n` by `grow * n.p + shift`.
fn pushed(m: &Mat4, n: Vec3, grow: f64, shift: f64) -> Mat4 {
    let mut out = *m;
    let axis = [n.x, n.y, n.z];
    for c in 0..4 {
        let at = |r: usize| m.m.get(r).and_then(|r| r.get(c)).copied().unwrap_or(0.0);
        let along = axis[0] * at(0) + axis[1] * at(1) + axis[2] * at(2);
        let by = along * grow + if c == 3 { shift } else { 0.0 };
        for (row, k) in out.m.iter_mut().zip(axis) {
            if let Some(v) = row.get_mut(c) {
                *v += k * by;
            }
        }
    }
    out
}

/// Which of the pairs somebody can see: the others lie in another object or right behind one, such as the
/// heads of walls under a slab.
pub fn seen(scene: &Scene, pairs: &[Pair]) -> Vec<bool> {
    /// Nobody looks into a gap this narrow, and no object is thicker than this, metres.
    const GAP: f64 = 0.03;
    const DEEP: f64 = 30.0;
    let placings: Vec<Option<Placing>> = scene.nodes.iter().map(|n| Placing::new(&n.transform)).collect();
    let inner: Vec<Option<(Vec3, Vec3)>> =
        scene.meshes.iter().map(|m| bounds(m.positions.iter().map(|p| vec3(*p)).filter(|p| p.is_finite()))).collect();
    let inner_of = |mesh: u32| inner.get(mesh as usize).copied().flatten();
    // The boxes of the objects, then those of the ways out from every place.
    let nowhere = (Vec3::new(f64::NAN, 0.0, 0.0), Vec3::ZERO);
    let mut boxes: Vec<(Vec3, Vec3)> = Vec::new();
    for (n, p) in scene.nodes.iter().zip(&placings) {
        let b = inner_of(n.mesh).zip(p.as_ref());
        boxes.push(b.and_then(|((lo, hi), p)| bounds((0..8).map(|i| p.m.apply(corner(lo, hi, i))))).unwrap_or(nowhere));
    }
    let mut ways: Vec<(usize, Vec3, Vec3)> = Vec::new();
    for (i, p) in pairs.iter().enumerate() {
        // A little beside the middle: there edges of triangles meet, and one would count twice.
        let side = if p.normal.x.abs() < 0.7 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        let aside = p.normal.cross(side) * 7.1e-4 + p.normal.cross(p.normal.cross(side)) * 1.13e-3;
        for at in p.at.iter().take(12) {
            // On both sides of it: at the edge of what covers a place, one of them is beside the cover.
            for aside in [aside, -aside] {
                let from = *at + aside + p.normal * (p.gap + 2e-3);
                let to = from + p.normal * DEEP;
                ways.push((i, from, p.normal));
                boxes.push((lower(from, to), upper(from, to)));
            }
        }
    }
    // For each the nearest surface in the way, and whether it begins inside of a body: more ways out of it
    // than into it. (The nearest surface alone does not tell: things are built into walls.)
    let mut met: Vec<(f64, bool)> = vec![(DEEP, false); ways.len()];
    let first = scene.nodes.len();
    let mut touching = tree::Touching::new(boxes);
    let mut look = |i: u32, j: u32| {
        let i = i as usize;
        let Some(k) = (j as usize).checked_sub(first).filter(|_| i < first) else { return };
        let (Some((_, from, dir)), Some(best)) = (ways.get(k), met.get_mut(k)) else { return };
        let (Some(node), Some(Some(p))) = (scene.nodes.get(i), placings.get(i)) else { return };
        let Some(mesh) = scene.meshes.get(node.mesh as usize) else { return };
        let thin = inner_of(node.mesh).is_none_or(|(lo, hi)| {
            let along = (0..8).map(|c| p.m.apply(corner(lo, hi, c)).dot(*dir));
            along.clone().fold(f64::NEG_INFINITY, f64::max) - along.fold(f64::INFINITY, f64::min) < THICK
        });
        // In the object's own coordinates, where shares of the way stay what they are.
        let (o, d) = (p.back(*from - p.at()), p.back(*dir));
        let mut out = 0i32;
        for t in mesh.indices.as_chunks::<3>().0 {
            let [Some(a), Some(b), Some(c)] = t.map(|i| mesh.positions.get(i as usize).map(|p| vec3(*p))) else { continue };
            let Some(s) = crossing(o, d, [a, b, c]).filter(|s| *s > 0.0 && *s < DEEP) else { continue };
            let normal = mesh.normals.get(t[0] as usize).map_or(Vec3::ZERO, |n| p.normal(vec3(*n)));
            out += if normal.dot(*dir) > 0.0 { 1 } else { -1 };
            best.0 = best.0.min(s);
        }
        best.1 |= !thin && out > 0;
    };
    while touching.step(&mut look) {}
    let mut out = vec![false; pairs.len()];
    for (way, met) in ways.as_chunks::<2>().0.iter().zip(met.as_chunks::<2>().0) {
        if let Some(o) = out.get_mut(way[0].0) {
            *o |= met.iter().all(|(far, inside)| !inside && *far >= GAP);
        }
    }
    out
}

fn vec3(p: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

/// How far along `d` from `o` a triangle is.
fn crossing(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let s = o - a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    (u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9).then_some(e2.dot(q) / det)
}
