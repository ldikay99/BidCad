//! Union, difference and intersection of closed meshes.
//!
//! # Method
//!
//! 1. Points of all operands are welded; coplanar neighbouring triangles become *facets*, and
//!    facets of different solids that lie in the same plane share one *plane* record. From here
//!    on "in this plane" is a fact looked up in a table, not a computation repeated with rounding,
//!    which is what makes flush faces ordinary input.
//! 2. Facet borders and the lines where facets of different solids meet form one graph of
//!    *sides* (edges) in space. Sides are split wherever another point lies on them or another
//!    side of the same plane crosses them, until nothing changes. Every plane that a side lies in
//!    uses the very same side, so neighbouring faces of the result always fit together.
//! 3. In each plane where solids meet, the sides cut the facets into *cells*. Each cell knows how
//!    many times every operand encloses the space just above and just below it: a few rays per
//!    connected patch of cells answer that, and the answer spreads across every side that only
//!    two cells share.
//! 4. A cell belongs to the result when exactly one of its two sides is inside the result. The
//!    result is therefore the border of a region of space, and closed by construction.
//! 5. Kept cells of one plane are joined, points that no longer turn a corner are dropped, and
//!    each face is triangulated afresh. Facets that nothing touched keep their triangles.
//!
//! The result is checked (closed, plausible volume). Should rounding have produced a
//! contradiction, the operation is repeated with another coincidence tolerance.

use bidcad_geom::{Vec2, Vec3};

use crate::bvh::Bvh;
use crate::cdt::{Cdt, fill};
use crate::mesh::neighbours;
use crate::planar::{Touch, touches};
use crate::tree::Tree;
use crate::util::{Aabb, At, FastMap, NONE, Pool, Sets, area_vector, dist3, edge_key, invalid, lerp3, plane_axes, unit};
use crate::{MAX_TRIANGLES, MeshError, Result, TriMesh};

/// Most pairs of nearby triangles examined.
const MAX_PAIRS: usize = 40_000_000;

/// How to combine solids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Op {
    /// Everything that is in any of them.
    #[default]
    Union,
    /// The base without the tools.
    Subtract,
    /// Only what is in all of them.
    Intersect,
}

/// Both solids as one.
pub fn union(a: &TriMesh, b: &TriMesh) -> Result<TriMesh> {
    boolean(Op::Union, a, std::slice::from_ref(b))
}

/// `a` with `b` cut out of it.
pub fn subtract(a: &TriMesh, b: &TriMesh) -> Result<TriMesh> {
    boolean(Op::Subtract, a, std::slice::from_ref(b))
}

/// What `a` and `b` have in common.
pub fn intersect(a: &TriMesh, b: &TriMesh) -> Result<TriMesh> {
    boolean(Op::Intersect, a, std::slice::from_ref(b))
}

/// Combines `base` with all `tools` in one operation: a wall and its twenty openings, or all the
/// walls of a storey. Tools may overlap each other, touch the base or lie outside of it.
///
/// Every mesh must be closed. The result is closed and has no needless points or triangles on
/// flat faces; triangles keep the part number of the surface they come from (the base's where
/// surfaces coincide). It is empty when nothing is left.
pub fn boolean(op: Op, base: &TriMesh, tools: &[TriMesh]) -> Result<TriMesh> {
    boolean_with(op, base, tools, coincidence(std::iter::once(base).chain(tools)))
}

/// The tolerance [`boolean`] works with: a billionth of the size of all the meshes together.
/// Points and faces closer than this are the same.
pub fn coincidence<'a>(meshes: impl IntoIterator<Item = &'a TriMesh>) -> f64 {
    let mut b = Aabb::default();
    for m in meshes {
        b.join(&m.aabb());
    }
    b.tolerance()
}

/// [`boolean`] with a given coincidence tolerance, for input that is less exact than that: faces
/// that miss each other by up to `tol` are taken to be flush.
pub fn boolean_with(op: Op, base: &TriMesh, tools: &[TriMesh], tol: f64) -> Result<TriMesh> {
    if !(tol.is_finite() && tol > 0.0) {
        return Err(invalid("the coincidence tolerance must be a positive number"));
    }
    let mut total = 0usize;
    for (i, m) in std::iter::once(base).chain(tools).enumerate() {
        m.validate()?;
        total = total.saturating_add(m.tris.len());
        if !m.is_empty() && !m.volume().is_finite() {
            return Err(invalid(format!("{} is too large to combine", name(i))));
        }
    }
    if total > MAX_TRIANGLES {
        return Err(MeshError::TooLarge);
    }
    if op == Op::Intersect && tools.len() > 1 {
        let mut out = base.clone();
        for t in tools {
            out = boolean_with(op, &out, std::slice::from_ref(t), tol)?;
        }
        return Ok(out);
    }
    // Tools that cannot reach the base change nothing in a difference and empty an intersection.
    let reach = base.aabb().grown(tol);
    let near: Vec<&TriMesh> = tools.iter().filter(|t| !t.is_empty() && (op == Op::Union || t.aabb().touches(&reach))).collect();
    if op == Op::Intersect && (near.is_empty() || base.is_empty()) {
        return Ok(TriMesh::default());
    }
    let floor = coincidence(std::iter::once(base).chain(near.iter().copied())).min(tol);
    let mut last = Fault::Contradiction;
    for scale in [1.0, 7.0, 0.13, 40.0, 0.03, 300.0] {
        let t = tol * scale;
        // Neither finer than numbers resolve, nor so coarse that a tolerance chosen by the caller
        // swallows details.
        if t < floor * 0.02 || scale > 1.0 && t > floor * 400.0 {
            continue;
        }
        match attempt(op, base, &near, t) {
            Ok(m) => return Ok(m),
            Err(Fault::Input(e)) => return Err(e),
            Err(e) => last = e,
        }
    }
    let Fault::Input(e) = last else {
        return Err(invalid(
            "these solids could not be combined: some of their faces almost coincide. Move one of them slightly or make them overlap",
        ));
    };
    Err(e)
}

fn name(i: usize) -> String {
    if i == 0 { "the first solid".to_owned() } else { format!("solid {}", i + 1) }
}

enum Fault {
    /// Something is wrong with the operands.
    Input(MeshError),
    /// Rounding led to a contradiction at this tolerance.
    Contradiction,
}

impl From<crate::cdt::CdtError> for Fault {
    fn from(_: crate::cdt::CdtError) -> Fault {
        Fault::Contradiction
    }
}

type Step<T> = std::result::Result<T, Fault>;

/// Coplanar connected triangles of one solid and one part.
#[derive(Clone, Debug, Default)]
struct Facet {
    /// 0 for the base, 1 for the tools.
    group: usize,
    /// Position among the operands.
    operand: u32,
    part: u16,
    normal: Vec3,
    origin: Vec3,
    area: f64,
    tris: Vec<u32>,
    plane: u32,
    /// Whether its outside is on the upper side of its plane.
    up: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct PlaneOf {
    origin: Vec3,
    normal: Vec3,
    u: Vec3,
    v: Vec3,
    /// Something happens in this plane: its cells have to be worked out.
    active: bool,
}

impl PlaneOf {
    fn height(&self, p: Vec3) -> f64 {
        self.normal.dot(p - self.origin)
    }
    fn flat(&self, p: Vec3) -> Vec2 {
        let d = p - self.origin;
        Vec2::new(self.u.dot(d), self.v.dot(d))
    }
}

/// An edge of the graph, from the point with the smaller number to the larger.
#[derive(Clone, Debug, Default)]
struct Side {
    a: u32,
    b: u32,
    /// Planes it lies in.
    planes: Vec<u32>,
    /// Facets it borders, and whether their counter-clockwise border runs from `a` to `b`.
    borders: Vec<(u32, bool)>,
    dead: bool,
}

/// A piece of a facet, or of several facets lying on each other.
#[derive(Clone, Debug, Default)]
struct Cell {
    plane: u32,
    /// Facets covering it.
    cover: Vec<u32>,
    /// The triangle with the most room in it, and the radius of the circle inside.
    spot: [Vec3; 3],
    room: f64,
    /// How often each group encloses the space above and below.
    above: [i32; 2],
    below: [i32; 2],
    known: bool,
}

impl Cell {
    fn offer(&mut self, t: [Vec3; 3]) {
        let (_, room) = incircle(t);
        if room > self.room {
            (self.spot, self.room) = (t, room);
        }
    }

    /// Points well inside.
    fn samples(&self) -> [Vec3; 4] {
        let [a, b, c] = self.spot;
        let (m, _) = incircle(self.spot);
        [m, lerp3(m, a, 0.4), lerp3(m, b, 0.3), lerp3(m, c, 0.2)]
    }
}

struct Work {
    pool: Pool,
    tris: Vec<[u32; 3]>,
    facet_of: Vec<u32>,
    /// Triangles across the edges of each, `NONE` where there is not exactly one.
    next: Vec<[u32; 3]>,
    facets: Vec<Facet>,
    planes: Vec<PlaneOf>,
    sides: Vec<Side>,
    side_at: FastMap<(u32, u32), u32>,
    /// Sides of every plane.
    in_plane: Vec<Vec<u32>>,
    /// Planes known to contain a point, as sorted pairs (point, plane).
    on_plane: Vec<(u32, u32)>,
    /// Facets whose border got new points before anything met: their triangles no longer fit.
    outdated: Vec<u32>,
    /// Edges with more than two triangles, and a facet each is part of. A facet can lie on both
    /// sides of such an edge and has to keep it, because other faces end there.
    seams: Vec<(u32, u32, u32)>,
    /// Points where edges pass through planes.
    piercings: FastMap<(u32, u32, u32), u32>,
    /// A number shared by the triangles of each connected solid.
    solid_of: Vec<u32>,
    /// Nearby triangles of different solids and different planes.
    pairs: Vec<(u32, u32)>,
}

fn attempt(op: Op, base: &TriMesh, tools: &[&TriMesh], tol: f64) -> Step<TriMesh> {
    let mut w = Work::new(base, tools, tol)?;
    w.join_planes()?;
    w.meet()?;
    w.settle()?;
    let (cells, around) = w.cells()?;
    let cells = w.enclose(cells, &around)?;
    let out = w.assemble(op, &cells, &around)?;
    w.verify(op, out)
}

/// `true` where the combination has material.
fn solid(op: Op, count: [i32; 2]) -> bool {
    let [a, b] = count;
    match op {
        Op::Union => a > 0 || b > 0,
        Op::Subtract => a > 0 && b <= 0,
        Op::Intersect => a > 0 && b > 0,
    }
}

impl Work {
    /// Welds the operands and finds their facets.
    fn new(base: &TriMesh, tools: &[&TriMesh], tol: f64) -> Step<Work> {
        let mut w = Work {
            pool: Pool::new(tol),
            tris: Vec::new(),
            facet_of: Vec::new(),
            next: Vec::new(),
            facets: Vec::new(),
            planes: Vec::new(),
            sides: Vec::new(),
            side_at: FastMap::default(),
            in_plane: Vec::new(),
            on_plane: Vec::new(),
            outdated: Vec::new(),
            seams: Vec::new(),
            piercings: FastMap::default(),
            solid_of: Vec::new(),
            pairs: Vec::new(),
        };
        // Points on the longest edge of triangles that have no area.
        let mut splits = Vec::new();
        for (k, m) in std::iter::once(&base).chain(tools).enumerate() {
            let mut index = vec![NONE; m.points.len()];
            let mut tris: Vec<[u32; 3]> = Vec::with_capacity(m.tris.len());
            let mut parts = Vec::with_capacity(m.tris.len());
            let inverted = m.volume() < 0.0;
            for (t, v) in m.tris.iter().enumerate() {
                let [a, b, c] = v.map(|i| {
                    if index.at(i) == NONE {
                        index.put(i, w.pool.add(m.points.at(i)));
                    }
                    index.at(i)
                });
                let v = if inverted { [a, c, b] } else { [a, b, c] };
                if crate::mesh::distinct(v) {
                    tris.push(v);
                    parts.push(m.part.at(t));
                }
            }
            crate::mesh::flip_slivers(&mut tris, &mut parts, |i| w.pool.at(i), tol);
            let flat = TriMesh { points: Vec::new(), tris, part: parts };
            let check = flat.check();
            if check.open_edges > 0 {
                let n = check.open_edges;
                let edges = if n == 1 { "edge" } else { "edges" };
                return Err(Fault::Input(invalid(format!("{} is not closed ({n} open {edges}), so it has no inside to combine", name(k)))));
            }
            w.add_facets(k as u32, &flat, &mut splits);
        }
        w.on_plane = Vec::with_capacity(w.tris.len() * 3);
        for (t, v) in w.tris.iter().enumerate() {
            let f = w.facet_of.at(t);
            w.on_plane.extend(v.iter().map(|p| (*p, f)));
        }
        w.planes = vec![PlaneOf::default(); w.facets.len()];
        w.in_plane = vec![Vec::new(); w.facets.len()];
        w.border_sides();
        // A sliver next to a sliver waits until the first one has split their common edge.
        for _ in 0..8 {
            let before = splits.len();
            splits.retain(|(a, b, c)| match w.side_at.get(&edge_key(*a, *b)).copied() {
                Some(s) => {
                    w.outdated.extend(w.sides.get(s as usize).into_iter().flat_map(|s| &s.planes));
                    w.split_side(s, &[*c]);
                    false
                }
                None => true,
            });
            if splits.is_empty() || splits.len() == before {
                break;
            }
        }
        Ok(w)
    }

    fn add_facets(&mut self, operand: u32, m: &TriMesh, splits: &mut Vec<(u32, u32, u32)>) {
        let first = self.tris.len() as u32;
        let next = neighbours(&m.tris);
        let area: Vec<Vec3> =
            m.tris.iter().map(|t| area_vector(self.pool.at(t.at(0u32)), self.pool.at(t.at(1u32)), self.pool.at(t.at(2u32)))).collect();
        let mut sets = Sets::new(m.tris.len());
        for (t, n) in next.iter().enumerate() {
            for s in n.iter().filter(|s| **s != NONE) {
                sets.join(t as u32, *s);
            }
        }
        self.solid_of.extend((0..m.tris.len() as u32).map(|t| first + sets.find(t)));
        let tol = self.pool.tol;
        let mut facet = vec![NONE; m.tris.len()];
        let mut order: Vec<u32> = (0..m.tris.len() as u32).collect();
        order.sort_by(|a, b| area.at(*b).len().total_cmp(&area.at(*a).len()).then(a.cmp(b)));
        for seed in order {
            if facet.at(seed) != NONE {
                continue;
            }
            let [a, b, c] = m.tris.at(seed);
            let (pa, pb, pc) = (self.pool.at(a), self.pool.at(b), self.pool.at(c));
            let longest =
                [(dist3(pa, pb), a, b, c), (dist3(pb, pc), b, c, a), (dist3(pc, pa), c, a, b)].into_iter().max_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((l, a, b, c)) = longest
                && area.at(seed).len() <= tol * l
            {
                // No area: its long edge runs over its third corner.
                splits.push((a, b, c));
                continue;
            }
            let id = self.facets.len() as u32;
            let (normal, origin, part) = (unit(area.at(seed)), pa, m.part.at(seed));
            let mut f = Facet { group: usize::from(operand > 0), operand, part, normal, origin, up: true, plane: id, ..Facet::default() };
            facet.put(seed, id);
            let mut stack = vec![seed];
            let mut sum = Vec3::ZERO;
            while let Some(t) = stack.pop() {
                f.tris.push(first + t);
                sum = sum + area.at(t);
                for s in next.at(t) {
                    if s == NONE || facet.at(s) != NONE || m.part.at(s) != part {
                        continue;
                    }
                    let n = area.at(s);
                    let flat = m.tris.at(s).iter().all(|p| normal.dot(self.pool.at(*p) - origin).abs() <= tol);
                    if flat && n.dot(normal) > 0.9 * n.len() {
                        facet.put(s, id);
                        stack.push(s);
                    }
                }
            }
            f.tris.sort_unstable();
            f.area = sum.len();
            self.facets.push(f);
        }
        for ((v, n), f) in m.tris.iter().zip(&next).zip(&facet).filter(|(_, f)| **f != NONE) {
            self.seams.extend(corners(*v).into_iter().zip(n).filter(|(_, n)| **n == NONE).map(|((a, b), _)| (a, b, *f)));
        }
        self.next.extend(next.iter().map(|n| n.map(|s| if s == NONE { NONE } else { first + s })));
        self.tris.extend_from_slice(&m.tris);
        self.facet_of.extend_from_slice(&facet);
    }

    /// The borders of all facets as sides.
    fn border_sides(&mut self) {
        let seams = std::mem::take(&mut self.seams);
        let both_ways: FastMap<(u32, u32, u32), ()> = seams.iter().map(|k| (*k, ())).collect();
        for t in 0..self.tris.len() {
            let f = self.facet_of.at(t);
            if f == NONE {
                continue;
            }
            let next = self.next.at(t);
            for (i, (a, b)) in corners(self.tris.at(t)).into_iter().enumerate() {
                let s = next.at(i);
                let inner = if s == NONE { both_ways.contains_key(&(b, a, f)) } else { self.facet_of.at(s) == f };
                if !inner {
                    let s = self.side(a, b, &[f]);
                    if let Some(s) = self.sides.get_mut(s as usize) {
                        s.borders.push((f, a < b));
                    }
                }
            }
        }
        for (a, b, f) in seams {
            self.side(a, b, &[f]);
        }
    }

    /// The side between two points, created if needed, lying in the given planes.
    fn side(&mut self, a: u32, b: u32, planes: &[u32]) -> u32 {
        let (a, b) = edge_key(a, b);
        let n = self.sides.len() as u32;
        let i = *self.side_at.entry((a, b)).or_insert(n);
        if i == n {
            self.sides.push(Side { a, b, ..Side::default() });
        }
        if let Some(s) = self.sides.get_mut(i as usize) {
            for p in planes {
                if !s.planes.contains(p) {
                    s.planes.push(*p);
                    if let Some(l) = self.in_plane.get_mut(*p as usize) {
                        l.push(i);
                    }
                }
            }
        }
        i
    }

    /// Replaces a side by pieces through the given points. Returns the pieces.
    fn split_side(&mut self, s: u32, through: &[u32]) -> Vec<u32> {
        let Some(side) = self.sides.get_mut(s as usize) else { return Vec::new() };
        if side.dead {
            return Vec::new();
        }
        side.dead = true;
        let (a, b) = (side.a, side.b);
        let (planes, borders) = (std::mem::take(&mut side.planes), std::mem::take(&mut side.borders));
        self.side_at.remove(&(a, b));
        let (o, d) = (self.pool.at(a), self.pool.at(b) - self.pool.at(a));
        let mut chain: Vec<u32> = through.to_vec();
        chain.sort_by(|x, y| d.dot(self.pool.at(*x) - o).total_cmp(&d.dot(self.pool.at(*y) - o)).then(x.cmp(y)));
        chain.dedup();
        chain.push(b);
        let mut out = Vec::with_capacity(chain.len());
        let mut from = a;
        for v in chain {
            if v == from {
                continue;
            }
            let i = self.side(from, v, &planes);
            if let Some(n) = self.sides.get_mut(i as usize) {
                for (f, forward) in &borders {
                    // `forward` is relative to the direction from the smaller number to the larger.
                    let x = (*f, *forward == (from < v));
                    // The same border in both directions is no border.
                    match n.borders.iter().position(|y| *y == (x.0, !x.1)) {
                        Some(k) => {
                            n.borders.swap_remove(k);
                        }
                        None => n.borders.push(x),
                    }
                }
            }
            out.push(i);
            from = v;
        }
        out
    }

    /// Gives facets of different solids that lie in one plane the same plane number.
    fn join_planes(&mut self) -> Step<()> {
        let n = self.facets.len();
        let mut sets = Sets::new(n);
        for (i, f) in self.facets.iter().enumerate() {
            let (u, v) = plane_axes(f.normal);
            self.planes.put(i, PlaneOf { origin: f.origin, normal: f.normal, u, v, active: false });
        }
        let tol = self.pool.tol;
        let boxes: Vec<Aabb> = self.tris.iter().map(|t| Aabb::of(t.map(|p| self.pool.at(p))).grown(tol)).collect();
        let solids = &self.solid_of;
        let tree = Tree::new(&boxes, |t| solids.at(t));
        let mut seen: FastMap<(u32, u32), ()> = FastMap::default();
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        tree.pairs(
            &boxes,
            |t| solids.at(t),
            |t, s| {
                pairs.push((t, s));
                let (f, g) = (self.facet_of.at(t), self.facet_of.at(s));
                if f == NONE || g == NONE || seen.insert(edge_key(f, g), ()).is_some() {
                    return pairs.len() < MAX_PAIRS;
                }
                let (Some(x), Some(y)) = (self.facets.get(f as usize), self.facets.get(g as usize)) else { return true };
                if x.normal.dot(y.normal).abs() > 0.99 {
                    let (large, small) = if x.area >= y.area { (f, y) } else { (g, x) };
                    let plane = self.planes.at(large);
                    if small.tris.iter().flat_map(|t| self.tris.at(*t)).all(|p| plane.height(self.pool.at(p)).abs() <= tol) {
                        sets.join(f, g);
                    }
                }
                pairs.len() < MAX_PAIRS
            },
        );
        if pairs.len() >= MAX_PAIRS {
            return Err(Fault::Input(invalid("these solids are too detailed to combine")));
        }
        // The largest facet of each group stands for the plane; it is the most precise.
        let mut largest: Vec<u32> = (0..n as u32).collect();
        for f in 0..n as u32 {
            let r = sets.find(f);
            let area = |i: u32| self.facets.get(i as usize).map_or(0.0, |f| f.area);
            if area(f) > area(largest.at(r)) {
                largest.put(r, f);
            }
        }
        for f in 0..n as u32 {
            let p = largest.at(sets.find(f));
            let plane = self.planes.at(p);
            let (corners, facets) = (&self.tris, &mut self.facets);
            let Some(facet) = facets.get_mut(f as usize) else { continue };
            facet.plane = p;
            facet.up = facet.normal.dot(plane.normal) > 0.0;
            if p != f {
                if facet.tris.iter().flat_map(|t| corners.at(*t)).any(|v| plane.height(self.pool.at(v)).abs() > tol * 4.0) {
                    return Err(Fault::Contradiction);
                }
                if let Some(x) = self.planes.get_mut(p as usize) {
                    x.active = true;
                }
            }
        }
        for f in std::mem::take(&mut self.outdated) {
            let p = self.facets.get(f as usize).map_or(NONE, |x| x.plane);
            if let Some(x) = self.planes.get_mut(p as usize) {
                x.active = true;
            }
        }
        for (_, f) in &mut self.on_plane {
            *f = self.facets.get(*f as usize).map_or(NONE, |x| x.plane);
        }
        self.on_plane.retain(|x| x.1 != NONE);
        self.on_plane.sort_unstable();
        self.on_plane.dedup();
        for s in &mut self.sides {
            for p in &mut s.planes {
                *p = self.facets.get(*p as usize).map_or(NONE, |x| x.plane);
            }
            s.planes.sort_unstable();
            s.planes.dedup();
        }
        self.in_plane = vec![Vec::new(); n];
        for (i, s) in self.sides.iter().enumerate() {
            for p in &s.planes {
                if let Some(l) = self.in_plane.get_mut(*p as usize) {
                    l.push(i as u32);
                }
            }
        }
        // The pairs are needed once more; keep those with different planes.
        pairs.retain(|(t, s)| {
            let plane = |t: u32| self.facets.get(self.facet_of.at(t) as usize).map(|f| f.plane);
            matches!((plane(*t), plane(*s)), (Some(a), Some(b)) if a != b)
        });
        pairs.sort_unstable();
        self.pairs = pairs;
        Ok(())
    }
    fn plane_of(&self, t: u32) -> u32 {
        self.facets.get(self.facet_of.at(t) as usize).map_or(NONE, |f| f.plane)
    }

    /// Which side of a plane a point is on, 0 when it lies in it.
    fn side_of(&self, p: u32, plane: u32) -> i32 {
        if self.on_plane.binary_search(&(p, plane)).is_ok() {
            return 0;
        }
        let h = self.planes.at(plane).height(self.pool.at(p));
        if h.abs() <= self.pool.tol {
            0
        } else if h > 0.0 {
            1
        } else {
            -1
        }
    }

    /// Where the edge between two points passes through a plane. The same edge and plane always
    /// give the same point, whichever triangles ask.
    fn pierce(&mut self, a: u32, b: u32, plane: u32) -> u32 {
        let (a, b) = edge_key(a, b);
        if let Some(p) = self.piercings.get(&(a, b, plane)) {
            return *p;
        }
        let q = self.planes.at(plane);
        let (pa, pb) = (self.pool.at(a), self.pool.at(b));
        let (ha, hb) = (q.height(pa), q.height(pb));
        let p = self.pool.add(lerp3(pa, pb, (ha / (ha - hb)).clamp(0.0, 1.0)));
        self.piercings.insert((a, b, plane), p);
        p
    }

    /// The part of a plane inside a triangle, as two points.
    fn trace(&mut self, t: u32, plane: u32) -> Step<Option<(u32, u32)>> {
        let v = self.tris.at(t);
        let s = v.map(|p| self.side_of(p, plane));
        if s == [0; 3] {
            return Err(Fault::Contradiction);
        }
        let mut found = [NONE; 2];
        let mut n = 0usize;
        for i in 0..3u32 {
            let j = (i + 1) % 3;
            let p = if s.at(i) == 0 {
                v.at(i)
            } else if s.at(i) * s.at(j) < 0 {
                self.pierce(v.at(i), v.at(j), plane)
            } else {
                continue;
            };
            found.put(n, p);
            n += 1;
        }
        let [a, b] = found;
        Ok((n == 2 && a != b).then_some((a, b)))
    }

    /// Finds the lines along which facets of different solids meet.
    fn meet(&mut self) -> Step<()> {
        for (t, s) in std::mem::take(&mut self.pairs) {
            let (p, q) = (self.plane_of(t), self.plane_of(s));
            let Some((a, b)) = self.trace(t, q)? else { continue };
            let Some((c, d)) = self.trace(s, p)? else { continue };
            // Both pieces lie on the line common to the planes; keep what they share.
            let (ab, cd) = (self.pool.at(b) - self.pool.at(a), self.pool.at(d) - self.pool.at(c));
            let (o, dir) = if ab.len() >= cd.len() { (self.pool.at(a), unit(ab)) } else { (self.pool.at(c), unit(cd)) };
            let at = |i: u32| (dir.dot(self.pool.at(i) - o), i);
            let order = |x: (f64, u32), y: (f64, u32)| if x.0 <= y.0 { (x, y) } else { (y, x) };
            let ((a0, a1), (b0, b1)) = (order(at(a), at(b)), order(at(c), at(d)));
            let lo = if a0.0 >= b0.0 { a0 } else { b0 };
            let hi = if a1.0 <= b1.0 { a1 } else { b1 };
            if lo.0 < hi.0 && lo.1 != hi.1 {
                self.side(lo.1, hi.1, &[p, q]);
                for x in [p, q] {
                    if let Some(x) = self.planes.get_mut(x as usize) {
                        x.active = true;
                    }
                }
            }
        }
        Ok(())
    }

    /// Splits sides until they only meet in their ends.
    fn settle(&mut self) -> Step<()> {
        let tol = self.pool.tol;
        let mut fresh = vec![true; self.sides.len()];
        let mut dirty: Vec<u32> = (0..self.planes.len() as u32).filter(|p| self.planes.at(*p).active).collect();
        for _ in 0..24 {
            let mut splits: Vec<(u32, u32)> = Vec::new();
            for p in &dirty {
                let list: Vec<u32> = self.sides_in(*p);
                let segs: Vec<(u32, u32)> = list.iter().filter_map(|i| self.sides.get(*i as usize)).map(|s| (s.a, s.b)).collect();
                let new: Vec<bool> = list.iter().map(|i| fresh.at(*i)).collect();
                let plane = self.planes.at(*p);
                let mut crossings = Vec::new();
                touches(&|i| plane.flat(self.pool.at(i)), &segs, &new, tol, |t| match t {
                    Touch::On { s, v } => splits.push((list.at(s), v)),
                    Touch::Cross { s, t, ks, kt } => crossings.push((s, t, ks, kt)),
                });
                for (s, t, ks, kt) in crossings {
                    let on = |s: u32, k: f64| {
                        let (a, b) = segs.at(s);
                        lerp3(self.pool.at(a), self.pool.at(b), k)
                    };
                    let v = self.pool.add(lerp3(on(s, ks), on(t, kt), 0.5));
                    splits.extend([(list.at(s), v), (list.at(t), v)]);
                }
                if let Some(l) = self.in_plane.get_mut(*p as usize) {
                    *l = list;
                }
            }
            if splits.is_empty() {
                return Ok(());
            }
            splits.sort_unstable();
            splits.dedup();
            fresh = vec![false; self.sides.len()];
            let mut touched = Vec::new();
            for run in splits.chunk_by(|x, y| x.0 == y.0) {
                let (s, through): (u32, Vec<u32>) = (run.at(0u32).0, run.iter().map(|x| x.1).collect());
                let Some((a, b)) = self.sides.get(s as usize).map(|x| (x.a, x.b)) else { continue };
                let through: Vec<u32> = through.into_iter().filter(|v| *v != a && *v != b).collect();
                if through.is_empty() {
                    // The crossing fell on an end: the sides are closer than can be resolved.
                    return Err(Fault::Contradiction);
                }
                for i in self.split_side(s, &through) {
                    if fresh.len() <= i as usize {
                        fresh.resize(i as usize + 1, false);
                    }
                    fresh.put(i, true);
                    touched.extend(self.sides.get(i as usize).map(|s| s.planes.clone()).unwrap_or_default());
                }
            }
            touched.sort_unstable();
            touched.dedup();
            for p in &touched {
                if let Some(x) = self.planes.get_mut(*p as usize) {
                    x.active = true;
                }
            }
            dirty = touched;
        }
        Err(Fault::Contradiction)
    }

    /// Living sides of a plane, each once.
    fn sides_in(&self, plane: u32) -> Vec<u32> {
        let mut l = self.in_plane.get(plane as usize).cloned().unwrap_or_default();
        l.sort_unstable();
        l.dedup();
        l.retain(|i| self.sides.get(*i as usize).is_some_and(|s| !s.dead));
        l
    }

    /// Cuts every plane into cells. Also returns, for every side, the cells next to it and whether
    /// each is on its left, seen from above the cell's plane.
    fn cells(&self) -> Step<(Vec<Cell>, Vec<Vec<(u32, bool)>>)> {
        let mut cells: Vec<Cell> = Vec::new();
        let mut around: Vec<Vec<(u32, bool)>> = vec![Vec::new(); self.sides.len()];
        let mut note = |side: u32, cell: u32, left: bool| {
            if let Some(a) = around.get_mut(side as usize) {
                a.push((cell, left));
            }
        };
        for (f, facet) in self.facets.iter().enumerate() {
            let plane = self.planes.at(facet.plane);
            if plane.active {
                continue;
            }
            let id = cells.len() as u32;
            for i in self.sides_in(facet.plane) {
                for (g, forward) in self.sides.get(i as usize).iter().flat_map(|s| &s.borders) {
                    if *g == f as u32 {
                        note(i, id, *forward == facet.up);
                    }
                }
            }
            let mut c = Cell { plane: facet.plane, cover: vec![f as u32], ..Cell::default() };
            for t in &facet.tris {
                c.offer(self.tris.at(*t).map(|p| self.pool.at(p)));
            }
            cells.push(c);
        }
        for p in 0..self.planes.len() as u32 {
            if self.planes.at(p).active {
                self.cells_of(p, &mut cells, &mut note)?;
            }
        }
        Ok((cells, around))
    }

    fn cells_of(&self, p: u32, cells: &mut Vec<Cell>, note: &mut impl FnMut(u32, u32, bool)) -> Step<()> {
        let plane = self.planes.at(p);
        let list = self.sides_in(p);
        let mut ids: Vec<u32> = list.iter().filter_map(|i| self.sides.get(*i as usize)).flat_map(|s| [s.a, s.b]).collect();
        ids.sort_unstable();
        ids.dedup();
        let local = |i: u32| ids.binary_search(&i).map_or(NONE, |k| k as u32);
        let points: Vec<Vec2> = ids.iter().map(|i| plane.flat(self.pool.at(*i))).collect();
        let mut cdt = Cdt::new(&points)?;
        let mut pieces = Vec::new();
        for s in list.iter().filter_map(|i| self.sides.get(*i as usize)) {
            pieces.clear();
            cdt.constrain(local(s.a), local(s.b), &mut pieces)?;
            if pieces.len() != 1 {
                return Err(Fault::Contradiction);
            }
        }
        let (region, count) = cdt.regions();
        // Region, neighbour region, side, whether the region is on the left of the side.
        let mut borders: Vec<(u32, u32, u32, bool)> = Vec::new();
        let mut lost = false;
        cdt.each_fixed(|t, a, b, s| {
            let (a, b) = (ids.at(a), ids.at(b));
            match self.side_at.get(&edge_key(a, b)) {
                Some(i) => borders.push((region.at(t), region.at(s), *i, a < b)),
                None => lost = true,
            }
        });
        if lost {
            return Err(Fault::Contradiction);
        }
        borders.sort_unstable();
        borders.dedup();
        let mut first = vec![NONE; count as usize];
        for (i, b) in borders.iter().enumerate().rev() {
            first.put(b.0, i as u32);
        }
        // Which facets cover each region: walk in from the outside, crossing their borders.
        let mut cover: Vec<Option<Vec<u32>>> = vec![None; count as usize];
        if let Some(c) = cover.first_mut() {
            *c = Some(Vec::new());
        }
        let mut stack = vec![0u32];
        while let Some(r) = stack.pop() {
            let here = cover.get(r as usize).cloned().flatten().unwrap_or_default();
            for (_, next, side, left) in borders.iter().skip(first.at(r) as usize).take_while(|b| b.0 == r) {
                let mut there = here.clone();
                for (f, forward) in self.sides.get(*side as usize).iter().flat_map(|s| &s.borders) {
                    let Some(facet) = self.facets.get(*f as usize) else { continue };
                    if facet.plane != p {
                        continue;
                    }
                    let on_this_side = (*forward == facet.up) == *left;
                    match (there.iter().position(|x| x == f), on_this_side) {
                        (Some(k), true) => {
                            there.remove(k);
                        }
                        (None, false) => there.push(*f),
                        _ => return Err(Fault::Contradiction),
                    }
                }
                there.sort_unstable();
                match cover.get_mut(*next as usize) {
                    Some(slot @ None) => {
                        *slot = Some(there);
                        stack.push(*next);
                    }
                    Some(Some(known)) if *known == there => {}
                    _ => return Err(Fault::Contradiction),
                }
            }
        }
        let mut cell_of = vec![NONE; count as usize];
        for (r, c) in cover.into_iter().enumerate() {
            let c = c.ok_or(Fault::Contradiction)?;
            if !c.is_empty() {
                cell_of.put(r, cells.len() as u32);
                cells.push(Cell { plane: p, cover: c, ..Cell::default() });
            }
        }
        for (t, r) in region.iter().enumerate() {
            let Some(c) = cells.get_mut(cell_of.at(*r) as usize) else { continue };
            c.offer(cdt.tri.at(t).map(|i| self.pool.at(ids.at(i))));
        }
        for (r, _, side, left) in &borders {
            if cell_of.at(*r) != NONE {
                note(*side, cell_of.at(*r), *left);
            }
        }
        Ok(())
    }

    /// Works out what encloses the space on both sides of every cell.
    fn enclose(&self, mut cells: Vec<Cell>, around: &[Vec<(u32, bool)>]) -> Step<Vec<Cell>> {
        // Cells joined by a side that no other cell touches see the same space on both sides.
        let mut links: Vec<Vec<(u32, bool)>> = vec![Vec::new(); cells.len()];
        for a in around {
            if let [(c, l), (d, m)] = a.as_slice()
                && c != d
            {
                for (x, y) in [(c, d), (d, c)] {
                    if let Some(k) = links.get_mut(*x as usize) {
                        k.push((*y, l != m));
                    }
                }
            }
        }
        let bvh = Bvh::of(self.tris.iter().map(|t| t.map(|p| self.pool.at(p))).collect());
        let mut order: Vec<u32> = (0..cells.len() as u32).collect();
        let room = |i: &u32| cells.get(*i as usize).map_or(0.0, |c| c.room);
        order.sort_by(|a, b| room(b).total_cmp(&room(a)).then(a.cmp(b)));
        let through = |c: &Cell| {
            let mut n = [0i32; 2];
            for f in c.cover.iter().filter_map(|f| self.facets.get(*f as usize)) {
                let old = n.at(f.group);
                n.put(f.group, old + if f.up { 1 } else { -1 });
            }
            n
        };
        // Another solid may touch a cell in a single point, and just that point would give the
        // wrong answer: only samples that no other surface comes near are asked.
        let probe = |c: &Cell| {
            let normal = self.planes.at(c.plane).normal;
            let group = |t: u32| {
                let f = self.facets.get(self.facet_of.at(t) as usize)?;
                (f.plane != c.plane).then_some(f.group)
            };
            c.samples().iter().find_map(|p| bvh.probe(*p, normal, self.pool.tol * 4.0, 1e-7, &group))
        };
        let mut patch = Vec::new();
        for seed in order {
            let Some(c) = cells.get_mut(seed as usize) else { continue };
            if c.known {
                continue;
            }
            let normal = self.planes.at(c.plane).normal;
            let plane = c.plane;
            c.above = probe(c).unwrap_or_else(|| {
                bvh.winding(c.samples().at(0u32), normal, c.room, |t| {
                    let f = self.facets.get(self.facet_of.at(t) as usize)?;
                    (f.plane != plane).then_some(f.group)
                })
            });
            let n = through(c);
            c.below = [0u32, 1].map(|g| c.above.at(g) + n.at(g));
            c.known = true;
            let mut stack = vec![seed];
            patch.clear();
            while let Some(i) = stack.pop() {
                patch.push(i);
                let Some((above, below)) = cells.get(i as usize).map(|c| (c.above, c.below)) else { continue };
                for (j, same) in links.get(i as usize).into_iter().flatten() {
                    let Some(d) = cells.get_mut(*j as usize) else { continue };
                    let want = if *same { (above, below) } else { (below, above) };
                    if d.known {
                        if (d.above, d.below) != want {
                            return Err(Fault::Contradiction);
                        }
                        continue;
                    }
                    let n = through(d);
                    (d.above, d.below, d.known) = (want.0, want.1, true);
                    if [0u32, 1].map(|g| d.above.at(g) + n.at(g)) != d.below {
                        return Err(Fault::Contradiction);
                    }
                    stack.push(*j);
                }
            }
            // A gap in the line where two surfaces meet would let the answer of one side spread
            // to the other. If both surfaces leak the result can even look closed, so ask again
            // in other places of the patch.
            let step = patch.len() / (12 + patch.len() / 64) + 1;
            for c in patch.iter().skip(step).step_by(step).filter_map(|i| cells.get(*i as usize)) {
                if probe(c).is_some_and(|above| above != c.above) {
                    return Err(Fault::Contradiction);
                }
            }
        }
        Ok(cells)
    }

    /// Joins the kept cells into faces and triangulates them.
    fn assemble(&self, op: Op, cells: &[Cell], around: &[Vec<(u32, bool)>]) -> Step<TriMesh> {
        let mut faces: Vec<Face> = Vec::new();
        let mut face_at: FastMap<(u32, u32), u32> = FastMap::default();
        let mut face_of = vec![NONE; cells.len()];
        for (i, c) in cells.iter().enumerate() {
            let (above, below) = (solid(op, c.above), solid(op, c.below));
            if above == below {
                continue;
            }
            // The surface it comes from: one facing the same way if there is one, the base's first.
            let facet = |f: &u32| self.facets.get(*f as usize);
            let best = c.cover.iter().filter_map(facet).min_by_key(|f| (f.up != below, f.operand, f.part));
            let Some(best) = best else { continue };
            let active = self.planes.at(c.plane).active;
            let id = faces.len() as u32;
            let id = if active { *face_at.entry((c.plane, u32::from(best.part) * 2 + u32::from(below))).or_insert(id) } else { id };
            if id == faces.len() as u32 {
                let facet = if active { NONE } else { c.cover.at(0u32) };
                faces.push(Face { plane: c.plane, up: below, part: best.part, facet, edges: Vec::new() });
            }
            face_of.put(i, id);
        }
        let mut rims: Vec<Rim> = Vec::new();
        for (s, a) in self.sides.iter().zip(around) {
            if s.dead {
                continue;
            }
            let on: Vec<(u32, bool)> = a.iter().map(|(c, l)| (face_of.at(*c), *l)).filter(|x| x.0 != NONE).collect();
            let inner = matches!(on.as_slice(), [(f, l), (g, m)] if f == g && l != m);
            if !on.is_empty() && !inner {
                rims.push(Rim { a: s.a, b: s.b, on, dead: false });
            }
        }
        self.straighten(&mut rims, &faces);
        for r in rims.iter().filter(|r| !r.dead) {
            for (f, left) in &r.on {
                if let Some(f) = faces.get_mut(*f as usize) {
                    f.edges.push(if *left { (r.a, r.b) } else { (r.b, r.a) });
                }
            }
        }
        let mut out = TriMesh::default();
        let mut index = vec![NONE; self.pool.pts.len()];
        let mut push = |out: &mut TriMesh, t: [u32; 3], up: bool, part: u16| {
            let [a, b, c] = t.map(|p| {
                if index.at(p) == NONE {
                    index.put(p, out.points.len() as u32);
                    out.points.push(self.pool.at(p));
                }
                index.at(p)
            });
            out.push(if up { [a, b, c] } else { [a, c, b] }, part);
        };
        for f in &faces {
            if let Some(facet) = self.facets.get(f.facet as usize) {
                for t in &facet.tris {
                    push(&mut out, self.tris.at(*t), f.up == facet.up, f.part);
                }
            } else if let [(a, b), (c, d), (e, g)] = f.edges.as_slice()
                && let [Some(c), _] | [_, Some(c)] = [(c == b && d == e && g == a).then_some(*d), (e == b && g == c && d == a).then_some(*g)]
            {
                push(&mut out, [*a, *b, c], f.up, f.part);
            } else {
                let plane = self.planes.at(f.plane);
                let mut ids: Vec<u32> = f.edges.iter().flat_map(|e| [e.0, e.1]).collect();
                ids.sort_unstable();
                ids.dedup();
                let local = |i: u32| ids.binary_search(&i).map_or(NONE, |k| k as u32);
                let points: Vec<Vec2> = ids.iter().map(|i| plane.flat(self.pool.at(*i))).collect();
                let edges: Vec<(u32, u32)> = f.edges.iter().map(|(a, b)| (local(*a), local(*b))).collect();
                for t in fill(&points, &edges)? {
                    push(&mut out, t.map(|i| ids.at(i)), f.up, f.part);
                }
            }
            if out.tris.len() > MAX_TRIANGLES {
                return Err(Fault::Input(MeshError::TooLarge));
            }
        }
        Ok(out)
    }

    /// Joins two rims in line where nothing else meets them.
    fn straighten(&self, rims: &mut [Rim], faces: &[Face]) {
        let tol = self.pool.tol;
        // The first two rims at every point, and how many there are.
        let mut at: Vec<(u32, u32, u32)> = vec![(0, NONE, NONE); self.pool.pts.len()];
        let mut have: FastMap<(u32, u32), ()> = FastMap::default();
        for (i, r) in rims.iter().enumerate() {
            have.insert((r.a, r.b), ());
            for p in [r.a, r.b] {
                let (n, x, y) = at.at(p);
                at.put(p, (n + 1, if n == 0 { i as u32 } else { x }, if n == 1 { i as u32 } else { y }));
            }
        }
        let redone = |r: &Rim| r.on.iter().all(|(f, _)| faces.get(*f as usize).is_some_and(|f| f.facet == NONE));
        for v in 0..at.len() as u32 {
            let (2, i, j) = at.at(v) else { continue };
            let (Some(e), Some(f)) = (rims.get(i as usize), rims.get(j as usize)) else { continue };
            if !redone(e) || !redone(f) {
                continue;
            }
            let (x, y) = (if e.a == v { e.b } else { e.a }, if f.a == v { f.b } else { f.a });
            if x == y || have.contains_key(&edge_key(x, y)) {
                continue;
            }
            let (px, pv, py) = (self.pool.at(x), self.pool.at(v), self.pool.at(y));
            let d = py - px;
            let k = d.dot(pv - px) / d.dot(d);
            if !(k > 0.0 && k < 1.0 && dist3(lerp3(px, py, k), pv) <= tol) {
                continue;
            }
            // Faces and their sides seen while walking from x over v to y.
            let walk = |on: &[(u32, bool)], forward: bool| {
                let mut l: Vec<(u32, bool)> = on.iter().map(|(f, left)| (*f, *left == forward)).collect();
                l.sort_unstable();
                l
            };
            let (s, t) = (walk(&e.on, x < v), walk(&f.on, v < y));
            if s != t {
                continue;
            }
            have.remove(&edge_key(x, v));
            have.remove(&edge_key(v, y));
            have.insert(edge_key(x, y), ());
            let (a, b) = edge_key(x, y);
            if let Some(e) = rims.get_mut(i as usize) {
                *e = Rim { a, b, on: s.into_iter().map(|(f, l)| (f, l == (x < y))).collect(), dead: false };
            }
            if let Some(f) = rims.get_mut(j as usize) {
                f.dead = true;
            }
            let (n, p, q) = at.at(y);
            at.put(y, (n, if p == j { i } else { p }, if q == j { i } else { q }));
        }
    }

    /// Refuses a result that is not closed or whose volume is impossible.
    fn verify(&self, op: Op, m: TriMesh) -> Step<TriMesh> {
        if !m.check().is_closed() {
            return Err(Fault::Contradiction);
        }
        let volume = |group: usize| {
            let tris = (0..self.tris.len() as u32).filter(|t| self.facets.get(self.facet_of.at(*t) as usize).is_some_and(|f| f.group == group));
            TriMesh { points: self.pool.pts.clone(), tris: tris.map(|t| self.tris.at(t)).collect(), part: Vec::new() }.volume()
        };
        let (a, b, v) = (volume(0), volume(1), m.volume());
        let slack = (a.abs() + b.abs()) * 1e-7 + m.area() * self.pool.tol * 8.0;
        let most = match op {
            Op::Union => a + b,
            Op::Subtract => a,
            Op::Intersect => a.min(b),
        };
        if v < -slack || v > most + slack { Err(Fault::Contradiction) } else { Ok(m) }
    }
}

/// A face of the result: an untouched facet, or cells of one plane with the same outside.
struct Face {
    plane: u32,
    up: bool,
    part: u16,
    /// The untouched facet, or `NONE`.
    facet: u32,
    edges: Vec<(u32, u32)>,
}

/// An edge of the result with the faces next to it and whether each is on its left.
struct Rim {
    a: u32,
    b: u32,
    on: Vec<(u32, bool)>,
    dead: bool,
}

fn corners([a, b, c]: [u32; 3]) -> [(u32, u32); 3] {
    [(a, b), (b, c), (c, a)]
}

/// Centre and radius of the circle inside a triangle.
fn incircle([a, b, c]: [Vec3; 3]) -> (Vec3, f64) {
    let (x, y, z) = (dist3(b, c), dist3(c, a), dist3(a, b));
    let sum = x + y + z;
    if sum.is_nan() || sum <= 0.0 {
        return (a, 0.0);
    }
    ((a * x + b * y + c * z) * (1.0 / sum), area_vector(a, b, c).len() / sum)
}
