//! Objects as they look from above: furniture, plants, meshes and everything combined.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bidcad_doc::{Category3d, Handle, Model3d, Shape3d};
use bidcad_geom::{BoxTree, Mat3, Mat4, Vec2, Vec3};

use super::draw::{arc, chain};
use super::{PlanPen, PlanSymbol};
use crate::build::body::Baked;
use crate::build::context::Around;
use crate::build::{Key, Res, make, mat, opening, points, tidy, walk};
use crate::hidden_line::lines::boxed;
use crate::hidden_line::{ViewSpec, hidden_line};
use crate::{Node, Scene};

/// Largest distance between a curve and its pieces, metres.
const COARSE: f64 = 0.002;
/// Objects with more triangles than this are drawn as their outline.
const MAX_FACES: usize = 60_000;
/// Most lines of one object.
const MAX_LINES: usize = 1500;

struct Seen {
    key: Key,
    /// How the object is turned, without its direction in the plan.
    turn: Option<Mat4>,
    plant: bool,
    made: Res<Arc<(PlanSymbol, f64)>>,
    used: u64,
    /// What it keeps in memory, about, in bytes.
    weight: usize,
}

/// Definitions seen from above before.
#[derive(Default)]
struct Known {
    now: u64,
    weight: usize,
    list: BTreeMap<u64, Vec<Seen>>,
}

/// A symbol that takes time, drawn as an outline until [`SymbolLater::make`] has run.
#[derive(Clone)]
pub struct SymbolLater(Arc<Wanted>);

struct Wanted {
    key: Key,
    hash: u64,
    turn: Option<Mat4>,
    plant: bool,
    /// The object, once it is evaluated.
    baked: Mutex<Option<Baked>>,
}

impl std::fmt::Debug for SymbolLater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SymbolLater({:x})", self.0.hash)
    }
}

impl SymbolLater {
    /// Work it out; from then on it is drawn like any other.
    pub fn make(&self) {
        while !self.step() {}
    }

    /// The first or the second half of [`Self::make`]. True when it is done.
    pub fn step(&self) -> bool {
        let w = &*self.0;
        let baked = w.baked.lock().unwrap_or_else(PoisonError::into_inner).take();
        if baked.is_none()
            && !w.plant
            && known().find(w.hash, &w.key, &w.turn, w.plant).is_none()
            && let Ok(b) = evaluated(&w.key)
        {
            *w.baked.lock().unwrap_or_else(PoisonError::into_inner) = Some(b);
            return false;
        }
        let _ = made(w.hash, &w.key, &w.turn, w.plant, baked);
        true
    }
}

thread_local! {
    /// What [`outlines_first`] was asked for so far, while it runs.
    static LATER: RefCell<Option<Vec<SymbolLater>>> = const { RefCell::new(None) };
}

/// Runs `f`, in which symbols that would take time to work out are drawn as plain outlines. They
/// come back with its result: once all of them are made, `f` draws everything as it is.
pub fn outlines_first<T>(f: impl FnOnce() -> T) -> (T, Vec<SymbolLater>) {
    let before = LATER.replace(Some(Vec::new()));
    let r = f();
    (r, LATER.replace(before).unwrap_or_default())
}

static KNOWN: Mutex<Known> = Mutex::new(Known { now: 0, weight: 0, list: BTreeMap::new() });
/// Bytes that remembered symbols may take. By size and not by number: a site has tens of thousands
/// of small objects of its own, and all of them must stay while it is on screen.
const MAX_KNOWN: usize = 128 << 20;

/// Bytes of a definition, about.
fn weight(s: &Shape3d) -> usize {
    let vertices = |n: usize| n * size_of::<bidcad_geom::PolyVertex>();
    let profile = |p: &bidcad_doc::Profile3d| vertices(p.outer.len() + p.holes.iter().map(Vec::len).sum::<usize>());
    let points = |p: &[Vec3]| size_of_val(p);
    let more = match s {
        Shape3d::Extrude { profile: p, .. } | Shape3d::Revolve { profile: p, .. } | Shape3d::Slab { profile: p, .. } => profile(p),
        Shape3d::Sweep { profile: p, path, .. } => profile(p) + points(path),
        Shape3d::Loft { sections, .. } => sections.iter().map(|s| size_of::<Mat4>() + vertices(s.outline.len())).sum(),
        Shape3d::Mesh { mesh } => {
            size_of_val(mesh.points.as_slice())
                + size_of_val(mesh.triangles.as_slice())
                + size_of_val(mesh.normals.as_slice())
                + size_of_val(mesh.uvs.as_slice())
        }
        Shape3d::Boolean { base, tools, .. } => weight(&base.shape) + tools.iter().map(|t| size_of::<Mat4>() + weight(&t.shape)).sum::<usize>(),
        Shape3d::Wall { path, openings, .. } => vertices(path.len()) + size_of_val(openings.as_slice()),
        Shape3d::Roof { outline, .. } => vertices(outline.len()),
        Shape3d::Railing { path, .. } | Shape3d::Run { path, .. } => points(path),
        Shape3d::Component { params, .. } => params.len() * 64,
        _ => 0,
    };
    size_of::<Shape3d>() + more
}

impl PlanSymbol {
    /// Bytes in memory, about.
    fn weight(&self) -> usize {
        let lines: usize = self.lines.iter().map(|l| size_of::<super::PlanLine>() + size_of_val(l.points.as_slice())).sum();
        lines + size_of_val(self.fills.as_slice())
    }
}

impl Known {
    fn find(&mut self, hash: u64, key: &Key, turn: &Option<Mat4>, plant: bool) -> Option<Res<Arc<(PlanSymbol, f64)>>> {
        self.now += 1;
        let now = self.now;
        let s = self.list.get_mut(&hash)?.iter_mut().find(|s| s.plant == plant && s.turn == *turn && s.key.is(key))?;
        s.used = now;
        Some(s.made.clone())
    }

    fn add(&mut self, hash: u64, mut s: Seen) {
        s.used = self.now;
        s.weight = size_of::<Seen>() + weight(&s.key.shape) + s.made.as_ref().map_or(0, |m| m.0.weight());
        self.weight += s.weight;
        self.list.entry(hash).or_default().push(s);
        if self.weight > MAX_KNOWN {
            self.trim(MAX_KNOWN);
        }
    }

    /// Down to `most` bytes: without the meshes that nobody else has any more, and if that is not
    /// enough without the half that was used least lately. A mesh that the drawing has as well
    /// takes no memory here.
    fn trim(&mut self, most: usize) {
        self.list.retain(|_, v| {
            v.retain_mut(|s| match &s.key.shape {
                Shape3d::Mesh { mesh } if Arc::strong_count(mesh) == 1 => false,
                Shape3d::Mesh { .. } => {
                    s.weight = size_of::<Seen>() + s.made.as_ref().map_or(0, |m| m.0.weight());
                    true
                }
                _ => true,
            });
            !v.is_empty()
        });
        let sum = |k: &Known| k.list.values().flatten().map(|s| s.weight).sum();
        self.weight = sum(self);
        if self.weight > most {
            let mut ages: Vec<u64> = self.list.values().flatten().map(|s| s.used).collect();
            ages.sort_unstable();
            let old = ages.get(ages.len() / 2).copied().unwrap_or(0);
            self.list.retain(|_, v| {
                v.retain(|s| s.used >= old);
                !v.is_empty()
            });
            self.weight = sum(self);
        }
    }
}

/// The symbol in the metres of the container, and the height of its lowest point.
pub(super) fn symbol(m: &Model3d, unit: f64) -> Res<(PlanSymbol, f64)> {
    let p = walk::split(&m.placement, unit).ok_or("It is flat or out of range.")?;
    let [x, y, z] = mat::columns(&p.world);
    let o = mat::origin(&p.world);
    let (turn, plan) = if z.z > 1.0 - 1e-9 {
        (None, Mat3 { a: x.x, b: x.y, c: y.x, d: y.y, e: o.x, f: o.y })
    } else {
        let tidy = |v: Vec3| Vec3::new(tidy(v.x), tidy(v.y), tidy(v.z));
        (Some(mat::basis(tidy(x), tidy(y), tidy(z), Vec3::ZERO)), Mat3::translate(o.xy()))
    };
    let plant = m.category == Category3d::Vegetation;
    let key = Key::alone(m.shape.clone(), p.k, COARSE, p.warp);
    let hash = key.hash();
    let made = if LATER.with_borrow(Option::is_some) {
        let Some(m) = known().find(hash, &key, &turn, plant) else {
            LATER.with_borrow_mut(|l| l.as_mut().map(|l| l.push(SymbolLater(Arc::new(Wanted { key, hash, turn, plant, baked: Mutex::default() })))));
            return Err("It comes later.".into());
        };
        m
    } else {
        made(hash, &key, &turn, plant, None)
    }?;
    let mut s = made.0.clone();
    s.transform(&plan);
    Ok((s, o.z + made.1))
}

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Remembered, or worked out now; `baked` if the object is evaluated already.
fn made(hash: u64, key: &Key, turn: &Option<Mat4>, plant: bool, baked: Option<Baked>) -> Res<Arc<(PlanSymbol, f64)>> {
    let found = known().find(hash, key, turn, plant);
    found.unwrap_or_else(|| {
        let made = from_above(key, turn.as_ref(), plant, baked).map(Arc::new);
        known().add(hash, Seen { key: key.clone(), turn: *turn, plant, made: made.clone(), used: 0, weight: 0 });
        made
    })
}

fn evaluated(key: &Key) -> Res<Baked> {
    Ok(make(key, &Around::default(), &opening::Store::default())?.baked)
}

fn from_above(key: &Key, turn: Option<&Mat4>, plant: bool, baked: Option<Baked>) -> Res<(PlanSymbol, f64)> {
    if matches!(key.shape, Shape3d::Light { .. } | Shape3d::Camera { .. } | Shape3d::Tour { .. }) {
        return Err("It has no surface.".into());
    }
    let mut s = PlanSymbol::default();
    let turned = turn.copied().unwrap_or(Mat4::IDENTITY);
    if plant {
        let points: Vec<Vec3> = points(key)?.into_iter().map(|p| turned.apply(p)).collect();
        let (low, high) = heights(&points);
        let hull = hull(points.iter().map(|p| p.xy()).collect());
        if hull.len() > 2 && high - low > 0.3 {
            foliage(&mut s, &hull);
            return Ok((s, low));
        }
    }
    let baked = baked.map_or_else(|| evaluated(key), Ok)?;
    let transform = turned.mul(&mat::translate(baked.origin));
    let wide = |[x, y, z]: &[f32; 3]| Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z));
    let points: Vec<Vec3> = baked.mesh.positions.iter().map(|p| transform.apply(wide(p))).collect();
    let (low, _) = heights(&points);
    let hull = hull(points.iter().map(|p| p.xy()).collect());
    if hull.len() < 3 {
        return Err("It has no surface.".into());
    }
    if baked.mesh.indices.len() / 3 > MAX_FACES {
        s.ring(PlanPen::Main, &hull);
        return Ok((s, low));
    }
    let shadow = Shadow::new(&points, &baked.mesh.indices);
    let node = Node { name: String::new(), handle: Handle(0), layer: String::new(), category: Category3d::Generic, mesh: 0, transform };
    let scene = Scene { meshes: vec![Arc::new(baked.mesh)], nodes: vec![node], ..Scene::default() };
    let seen = hidden_line(&scene, &ViewSpec::along(-Vec3::Z));
    let (outline, inner): (Vec<_>, Vec<_>) = seen.lines.iter().map(|l| (l.a, l.b)).partition(|(a, b)| shadow.ends_at(*a, *b));
    // Screws and seams only make a plan dark.
    let (lo, hi) = bounds(&hull);
    let mut least = ((hi - lo).len() * 0.03).clamp(0.005, 0.06);
    let mut inner = chain(&inner);
    let extent = |l: &Vec<Vec2>| {
        let (lo, hi) = bounds(l);
        (hi - lo).len()
    };
    inner.retain(|l| extent(l) > least);
    while inner.iter().map(Vec::len).sum::<usize>() > MAX_LINES && least < 10.0 {
        least *= 1.7;
        inner.retain(|l| extent(l) > least);
    }
    chain(&outline).into_iter().for_each(|l| s.line(PlanPen::Main, l));
    inner.into_iter().for_each(|l| s.line(PlanPen::Fine, l));
    if s.lines.is_empty() {
        s.ring(PlanPen::Main, &hull);
    }
    Ok((s, low))
}

fn heights(p: &[Vec3]) -> (f64, f64) {
    p.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.z), b.max(p.z)))
}

/// The area that an object covers in the plan.
struct Shadow {
    tris: Vec<[Vec2; 3]>,
    tree: BoxTree,
}

impl Shadow {
    fn new(points: &[Vec3], indices: &[u32]) -> Shadow {
        let at = |i: &u32| points.get(*i as usize).map(|p| p.xy()).unwrap_or_default();
        let tris: Vec<[Vec2; 3]> =
            indices.as_chunks::<3>().0.iter().map(|t| t.each_ref().map(at)).filter(|[a, b, c]| (*b - *a).cross(*c - *a) > 1e-12).collect();
        let boxes = tris.iter().enumerate().map(|(i, [a, b, c])| boxed(a.min(*b).min(*c), a.max(*b).max(*c), 0.0, i)).collect();
        Shadow { tris, tree: BoxTree::bulk_load(boxes) }
    }

    fn covers(&self, p: Vec2) -> bool {
        let mut found = Vec::new();
        self.tree.query_into([p.x, p.y], [p.x, p.y], 0, &mut found);
        found
            .iter()
            .filter_map(|i| self.tris.get(*i as usize))
            .any(|[a, b, c]| [(a, b), (b, c), (c, a)].iter().all(|(u, v)| (**v - **u).cross(p - **u) >= 0.0))
    }

    /// Whether a line is part of the outline: beside it there is nothing.
    fn ends_at(&self, a: Vec2, b: Vec2) -> bool {
        let (mid, side) = (a.mid(b), (b - a).normalized().perp() * 0.003);
        !self.covers(mid + side) || !self.covers(mid - side)
    }
}

fn bounds(p: &[Vec2]) -> (Vec2, Vec2) {
    let first = p.first().copied().unwrap_or_default();
    p.iter().fold((first, first), |(a, b), q| (a.min(*q), b.max(*q)))
}

/// Convex outline, counter-clockwise.
fn hull(mut p: Vec<Vec2>) -> Vec<Vec2> {
    p.retain(|p| p.is_finite());
    p.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup();
    let half = |p: &mut dyn Iterator<Item = Vec2>| {
        let mut h: Vec<Vec2> = Vec::new();
        for q in p {
            while let [.., a, b] = h.as_slice()
                && (*b - *a).cross(q - *b) <= 1e-12
            {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut out = half(&mut p.iter().copied());
    out.extend(half(&mut p.iter().rev().copied()));
    out
}

/// A crown of leaves around the outline of a plant, and its stem.
fn foliage(s: &mut PlanSymbol, hull: &[Vec2]) {
    let mut length = 0.0;
    let mut at = vec![0.0];
    for (a, b) in hull.iter().zip(hull.iter().cycle().skip(1)) {
        length += a.dist(*b);
        at.push(length);
    }
    let along = |d: f64| {
        let i = at.partition_point(|s| *s <= d).saturating_sub(1).min(hull.len() - 1);
        let (Some(a), Some(b), Some(from)) = (hull.get(i), hull.get((i + 1) % hull.len()), at.get(i)) else { return Vec2::ZERO };
        a.lerp(*b, (d - from) / a.dist(*b).max(1e-9))
    };
    let (lo, hi) = bounds(hull);
    let n = (length / (0.45f64.min((hi - lo).len() * 0.25))).round().clamp(6.0, 400.0) as u32;
    let mut line = Vec::new();
    for i in 0..n {
        // Bows between points on the outline, a little uneven and always the same.
        let (a, b) = (along(length * f64::from(i) / f64::from(n)), along(length * f64::from(i + 1) / f64::from(n)));
        let bow = 0.75 + 0.35 * f64::from((i * 7 + 3) % 5) / 5.0;
        let half = a.dist(b) / 2.0;
        let r = half / bow.clamp(0.5, 1.0);
        let c = a.mid(b) + (b - a).perp() * ((r * r - half * half).max(0.0).sqrt() / (half * 2.0).max(1e-9));
        let (from, mut to) = ((a - c).angle(), (b - c).angle());
        if to < from {
            to += TAU;
        }
        let bow = arc(c, r, from, to);
        let steps = bow.len().div_ceil(14).max(1);
        line.extend(bow.into_iter().step_by(steps));
    }
    s.ring(PlanPen::Main, &line);
    let (c, r) = (lo.mid(hi), (hi - lo).len() * 0.02);
    // A hedge has no single stem.
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    if w.max(d) < w.min(d) * 1.6 {
        for d in [Vec2::X, Vec2::Y] {
            s.line(PlanPen::Fine, [c - d * r.max(0.03), c + d * r.max(0.03)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use bidcad_doc::MeshData3d;

    use super::*;

    #[test]
    fn meshes_of_the_drawing_are_not_forgotten_for_their_size() {
        let mesh = |n: usize| Arc::new(MeshData3d { points: vec![[0.0; 3]; n], ..MeshData3d::default() });
        let (of_the_drawing, gone) = ([mesh(10_000), mesh(10_001)], mesh(10_002));
        let mut known = Known::default();
        for (i, m) in of_the_drawing.iter().chain([&gone]).enumerate() {
            let key = Key::alone(Shape3d::Mesh { mesh: m.clone() }, 1.0, COARSE, None);
            let made = Ok(Arc::new((PlanSymbol::default(), 0.0)));
            known.now += 1;
            known.add(i as u64, Seen { key, turn: None, plant: false, made, used: 0, weight: 0 });
        }
        assert!(known.weight > 30_000 * 12);
        drop(gone);
        known.trim(100_000);
        assert_eq!(known.list.keys().copied().collect::<Vec<_>>(), [0, 1]);
        assert!(known.weight < 10_000);
        // Without room for those either, half of them stay.
        known.trim(known.weight - 1);
        assert_eq!(known.list.keys().copied().collect::<Vec<_>>(), [1]);
    }
}
