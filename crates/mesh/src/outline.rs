//! Closed plane outlines with holes: tessellation, cleaning, offsets and triangulation.

use bidcad_geom::{Mat3, PolyVertex, Vec2, Vec3, bulge_to_arc, point_in_polygon, shoelace};

use crate::cdt::{Cdt, CdtError, fill, trace_loops};
use crate::planar::{Touch, touches};
use crate::skeleton::shrink;
use crate::solids::{arc_steps, circle_segments};
use crate::util::{Aabb, At, FastMap, NONE, Pool, check_tol, edge_key, in_range2, invalid, positive};
use crate::{Result, TriMesh};

/// Most points an outline and its holes may have together.
pub const MAX_OUTLINE_POINTS: usize = 200_000;

/// A clean closed region of the XY plane: one outer boundary, counter-clockwise, and any number
/// of holes, clockwise. It never crosses itself, has no repeated or needless points and is safe
/// to give to every generator. Boundaries may touch themselves in single points.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    outer: Vec<Vec2>,
    holes: Vec<Vec<Vec2>>,
}

fn near(p: Vec2) -> String {
    let r = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
    format!("near ({}, {})", r(p.x), r(p.y))
}

/// Straight pieces of a closed polyline, without repeating the first point at the end.
fn tessellate(vertices: &[PolyVertex], tol: f64, out: &mut Vec<Vec2>, budget: &mut usize) -> Result<()> {
    let n = vertices.len();
    for (i, v) in vertices.iter().enumerate() {
        let Some(next) = vertices.get((i + 1) % n.max(1)) else { continue };
        if !in_range2(v.p) || !v.bulge.is_finite() {
            return Err(invalid("the outline has points that are not finite or too far away"));
        }
        out.push(v.p);
        let mut steps = 1;
        if let Some((arc, ccw)) = bulge_to_arc(v.p, next.p, v.bulge) {
            let sweep = 4.0 * v.bulge.abs().atan();
            steps = arc_steps(arc.radius, sweep, tol);
            let from = (v.p - arc.center).y.atan2((v.p - arc.center).x);
            let step = if ccw { sweep } else { -sweep } / f64::from(steps);
            for k in 1..steps {
                let p = Vec2::polar(arc.center, arc.radius, from + step * f64::from(k));
                if !in_range2(p) {
                    return Err(invalid("an arc of the outline is too large"));
                }
                out.push(p);
            }
        }
        *budget = budget.checked_sub(steps as usize).ok_or_else(|| invalid(format!("the outline has more than {MAX_OUTLINE_POINTS} points")))?;
    }
    Ok(())
}

impl Outline {
    /// An outline from polyline vertices; bulges become arcs within `tol`. Both the outer boundary
    /// and the holes are closed for you and may run in either direction. Repeated points, spikes
    /// and boundaries that touch are cleaned up, and holes that overlap are joined; a boundary
    /// that crosses itself or a hole that is not inside is an error.
    pub fn new(outer: &[PolyVertex], holes: &[Vec<PolyVertex>], tol: f64) -> Result<Outline> {
        check_tol(tol)?;
        let mut budget = MAX_OUTLINE_POINTS;
        let mut loops = Vec::with_capacity(1 + holes.len().min(MAX_OUTLINE_POINTS));
        for vertices in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
            let mut points = Vec::new();
            tessellate(vertices, tol, &mut points, &mut budget)?;
            loops.push(points);
        }
        clean(&loops)
    }

    /// An outline with straight sides and no holes.
    pub fn polygon(points: &[Vec2]) -> Result<Outline> {
        Outline::from_loops(points, &[])
    }

    /// An outline with straight sides.
    pub fn from_loops(outer: &[Vec2], holes: &[Vec<Vec2>]) -> Result<Outline> {
        let count = holes.iter().fold(outer.len(), |n, h| n.saturating_add(h.len()));
        if count > MAX_OUTLINE_POINTS {
            return Err(invalid(format!("the outline has more than {MAX_OUTLINE_POINTS} points")));
        }
        if !outer.iter().chain(holes.iter().flatten()).all(|p| in_range2(*p)) {
            return Err(invalid("the outline has points that are not finite or too far away"));
        }
        let mut loops = vec![outer.to_vec()];
        loops.extend_from_slice(holes);
        clean(&loops)
    }

    /// Axis-aligned rectangle between two corners.
    pub fn rectangle(a: Vec2, b: Vec2) -> Result<Outline> {
        Outline::polygon(&[a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)])
    }

    /// Circle within `tol`, with points on both axes.
    pub fn circle(center: Vec2, radius: f64, tol: f64) -> Result<Outline> {
        positive(radius, "the radius")?;
        let n = circle_segments(radius, check_tol(tol)?);
        let points: Vec<Vec2> = (0..n).map(|i| center + circle_point(i, n) * radius).collect();
        Outline::polygon(&points)
    }

    /// Outer boundary, counter-clockwise.
    pub fn outer(&self) -> &[Vec2] {
        &self.outer
    }

    /// Holes, clockwise.
    pub fn holes(&self) -> &[Vec<Vec2>] {
        &self.holes
    }

    /// The outer boundary, then the holes: the material is always on the left.
    pub fn loops(&self) -> impl Iterator<Item = &[Vec2]> {
        std::iter::once(self.outer.as_slice()).chain(self.holes.iter().map(Vec::as_slice))
    }

    /// Area without the holes.
    pub fn area(&self) -> f64 {
        self.loops().map(shoelace).sum()
    }

    /// Lowest and highest corner.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        let b = bidcad_geom::Bounds2::from_points(self.outer.iter().copied());
        (b.min, b.max)
    }

    /// Centre of the area.
    pub fn centroid(&self) -> Vec2 {
        let o = self.outer.at(0u32);
        let (mut sum, mut total) = (Vec2::ZERO, 0.0);
        for l in self.loops() {
            for (i, a) in l.iter().enumerate() {
                let (a, b) = (*a - o, l.at((i + 1) % l.len()) - o);
                let w = a.cross(b);
                total += w;
                sum += (a + b) * (w / 3.0);
            }
        }
        o + sum / total
    }

    /// Whether a point is inside and not in a hole.
    pub fn contains(&self, p: Vec2) -> bool {
        self.loops().filter(|l| point_in_polygon(l, p)).count() % 2 == 1
    }

    /// Moved, turned, scaled or mirrored.
    pub fn transformed(&self, m: &Mat3) -> Result<Outline> {
        let map = |l: &[Vec2]| l.iter().map(|p| m.apply(*p)).collect::<Vec<_>>();
        Outline::from_loops(&map(&self.outer), &self.holes.iter().map(|h| map(h)).collect::<Vec<_>>())
    }

    /// Well-shaped counter-clockwise triangles covering the region, with the points they use.
    pub fn triangulate(&self) -> Result<(Vec<Vec2>, Vec<[u32; 3]>)> {
        let (points, edges) = self.edges();
        let tris = fill(&points, &edges).map_err(|_| invalid("the outline could not be filled"))?;
        Ok((points, tris))
    }

    /// The region as a flat mesh at z = 0, facing up.
    pub fn to_mesh(&self) -> Result<TriMesh> {
        let (points, tris) = self.triangulate()?;
        TriMesh::from_triangles(points.into_iter().map(|p| Vec3::new(p.x, p.y, 0.0)).collect(), tris, 0)
    }

    /// The outline moved by `distance` with sharp corners: outwards when positive, inwards when
    /// negative. The result can be several outlines, or none when the region is narrower than
    /// that.
    pub fn offset(&self, distance: f64) -> Result<Vec<Outline>> {
        if !distance.is_finite() {
            return Err(invalid("the offset distance must be a number"));
        }
        let tol = self.tolerance();
        if distance.abs() <= tol {
            return Ok(vec![self.clone()]);
        }
        let outwards = distance > 0.0;
        // Growing the region is shrinking everything around it.
        let front = shrink(&self.directed(!outwards), distance.abs(), tol)?;
        let points: Vec<Vec2> = front.nodes.iter().map(|n| n.p).collect();
        let edges: Vec<(u32, u32)> = if outwards { front.top.iter().map(|(a, b)| (*b, *a)).collect() } else { front.top };
        group_loops(&points, trace_loops(&points, &edges))
            .into_iter()
            .map(|g| {
                let at = |l: &Vec<u32>| l.iter().map(|i| points.at(*i)).collect::<Vec<_>>();
                let holes: Vec<Vec<Vec2>> = g.iter().skip(1).map(at).collect();
                Outline::from_loops(&g.first().map(at).unwrap_or_default(), &holes)
            })
            .collect()
    }

    /// Coincidence tolerance for this outline.
    pub(crate) fn tolerance(&self) -> f64 {
        Aabb::of(self.outer.iter().map(|p| Vec3::new(p.x, p.y, 0.0))).tolerance()
    }

    /// Loops as they are, or reversed (the region around the outline).
    pub(crate) fn directed(&self, forward: bool) -> Vec<Vec<Vec2>> {
        self.loops()
            .map(|l| {
                let mut l = l.to_vec();
                if !forward {
                    l.reverse();
                }
                l
            })
            .collect()
    }

    /// All points in one list, and the boundary as directed edges with the material on the left.
    pub(crate) fn edges(&self) -> (Vec<Vec2>, Vec<(u32, u32)>) {
        let mut points = Vec::new();
        let mut edges = Vec::new();
        for l in self.loops() {
            let (from, n) = (points.len() as u32, l.len() as u32);
            points.extend_from_slice(l);
            edges.extend((0..n).map(|i| (from + i, from + (i + 1) % n)));
        }
        (points, edges)
    }

    /// An outline from loops that are already clean.
    pub(crate) fn from_clean(outer: Vec<Vec2>, holes: Vec<Vec<Vec2>>) -> Outline {
        Outline { outer, holes }
    }
}

/// Point `i` of `n` on the unit circle, exact on the axes.
pub(crate) fn circle_point(i: u32, n: u32) -> Vec2 {
    if n > 0 && n.is_multiple_of(4) {
        let q = n / 4;
        let (turns, rest) = ((i / q) % 4, i % q);
        let p = if rest == 0 { Vec2::X } else { Vec2::from_angle(f64::from(rest) * std::f64::consts::TAU / f64::from(n)) };
        return match turns {
            0 => p,
            1 => Vec2::new(-p.y, p.x),
            2 => Vec2::new(-p.x, -p.y),
            _ => Vec2::new(p.y, -p.x),
        };
    }
    Vec2::from_angle(f64::from(i) * std::f64::consts::TAU / f64::from(n.max(1)))
}

fn loop_area(points: &[Vec2], l: &[u32]) -> f64 {
    shoelace(&l.iter().map(|i| points.at(*i)).collect::<Vec<_>>())
}

/// Puts every clockwise loop with the smallest counter-clockwise loop around it. Each group is an
/// outer loop followed by its holes.
pub(crate) fn group_loops(points: &[Vec2], loops: Vec<Vec<u32>>) -> Vec<Vec<Vec<u32>>> {
    let mut outers: Vec<(f64, Vec<Vec2>, Vec<Vec<u32>>)> = Vec::new();
    let mut holes = Vec::new();
    for l in loops {
        let a = loop_area(points, &l);
        if a > 0.0 {
            outers.push((a, l.iter().map(|i| points.at(*i)).collect(), vec![l]));
        } else if a < 0.0 {
            holes.push((-a, l));
        }
    }
    for (a, h) in holes {
        // A point of the hole's own inside next to its longest side cannot lie on another loop.
        let n = h.len();
        let side = |i: usize| (points.at(h.at(i)), points.at(h.at((i + 1) % n)));
        let k = (0..n).max_by(|i, j| side(*i).0.dist(side(*i).1).total_cmp(&side(*j).0.dist(side(*j).1))).unwrap_or(0);
        let (p, q) = side(k);
        let probe = p.mid(q);
        let best = outers.iter_mut().filter(|o| o.0 >= a * (1.0 - 1e-9) && inside_or_on(&o.1, probe)).min_by(|x, y| x.0.total_cmp(&y.0));
        if let Some(o) = best {
            o.2.push(h);
        }
    }
    outers.into_iter().map(|o| o.2).collect()
}

fn inside_or_on(l: &[Vec2], p: Vec2) -> bool {
    point_in_polygon(l, p)
        || l.iter().enumerate().any(|(i, a)| {
            let b = l.at((i + 1) % l.len());
            bidcad_geom::Line::new(*a, b).dist(p) <= 1e-9 * a.dist(b)
        })
}

/// A piece of boundary and the loops that run along it an odd number of times. Loop 0 is the
/// outer boundary.
struct Side {
    a: u32,
    b: u32,
    loops: Vec<u32>,
}

fn toggle(loops: &mut Vec<u32>, l: u32) {
    match loops.iter().position(|x| *x == l) {
        Some(i) => {
            loops.remove(i);
        }
        None => loops.push(l),
    }
}

/// The planar arrangement of the loops, from which the region inside loop 0 and outside of all
/// others is read off.
fn clean(loops: &[Vec<Vec2>]) -> Result<Outline> {
    let flat = |p: &Vec2| Vec3::new(p.x, p.y, 0.0);
    let tol = Aabb::of(loops.iter().flatten().map(flat)).tolerance();
    let mut pool = Pool::new(tol);
    let mut sides: Vec<Side> = Vec::new();
    let mut index: FastMap<(u32, u32), u32> = FastMap::default();
    let add = |sides: &mut Vec<Side>, index: &mut FastMap<(u32, u32), u32>, a: u32, b: u32, l: u32| -> u32 {
        let (a, b) = edge_key(a, b);
        let n = sides.len() as u32;
        let i = *index.entry((a, b)).or_insert(n);
        if i == n {
            sides.push(Side { a, b, loops: Vec::new() });
        }
        if let Some(s) = sides.get_mut(i as usize) {
            toggle(&mut s.loops, l);
        }
        i
    };
    for (l, points) in loops.iter().enumerate() {
        let ids: Vec<u32> = points.iter().map(|p| pool.add(flat(p))).collect();
        for (i, a) in ids.iter().enumerate() {
            let b = ids.at((i + 1) % ids.len());
            if *a != b {
                add(&mut sides, &mut index, *a, b, l as u32);
            }
        }
    }
    let name = |l: u32| if l == 0 { "the outline" } else { "a hole" };
    let mut fresh = vec![true; sides.len()];
    let mut settled = false;
    for _ in 0..16 {
        let alive: Vec<u32> = (0..sides.len() as u32).filter(|i| sides.get(*i as usize).is_some_and(|s| !s.loops.is_empty())).collect();
        let segs: Vec<(u32, u32)> = alive.iter().filter_map(|i| sides.get(*i as usize)).map(|s| (s.a, s.b)).collect();
        let new: Vec<bool> = alive.iter().map(|i| fresh.at(*i)).collect();
        let mut splits: Vec<(u32, u32)> = Vec::new();
        let mut crossings = Vec::new();
        touches(&|i| pool.at(i).xy(), &segs, &new, tol, |t| match t {
            Touch::On { s, v } => splits.push((alive.at(s), v)),
            Touch::Cross { s, t, ks, .. } => crossings.push((alive.at(s), alive.at(t), ks)),
        });
        for (s, t, k) in crossings {
            let (Some(x), Some(y)) = (sides.get(s as usize), sides.get(t as usize)) else { continue };
            let p = pool.at(x.a).xy().lerp(pool.at(x.b).xy(), k);
            if let Some(l) = x.loops.iter().find(|l| y.loops.contains(l)) {
                return Err(invalid(format!("{} crosses itself {}", name(*l), near(p))));
            }
            if x.loops.contains(&0) || y.loops.contains(&0) {
                return Err(invalid(format!("a hole crosses the outline {}", near(p))));
            }
            let v = pool.add(flat(&p));
            splits.extend([(s, v), (t, v)]);
        }
        if splits.is_empty() {
            settled = true;
            break;
        }
        splits.sort_unstable();
        splits.dedup();
        fresh = vec![false; sides.len()];
        for run in splits.chunk_by(|x, y| x.0 == y.0) {
            let s = run.at(0u32).0;
            let Some(side) = sides.get_mut(s as usize) else { continue };
            let (a, b, on) = (side.a, side.b, std::mem::take(&mut side.loops));
            index.remove(&(a, b));
            let (pa, d) = (pool.at(a).xy(), pool.at(b).xy() - pool.at(a).xy());
            let mut chain: Vec<u32> = run.iter().map(|x| x.1).collect();
            chain.sort_by(|x, y| (pool.at(*x).xy() - pa).dot(d).total_cmp(&(pool.at(*y).xy() - pa).dot(d)));
            chain.push(b);
            let mut from = a;
            for v in chain {
                if v != from {
                    for l in &on {
                        let i = add(&mut sides, &mut index, from, v, *l) as usize;
                        if fresh.len() <= i {
                            fresh.resize(i + 1, false);
                        }
                        fresh.put(i, true);
                    }
                }
                from = v;
            }
        }
    }
    let broken = || invalid("the outline is too tangled to use");
    if !settled {
        return Err(broken());
    }
    let points: Vec<Vec2> = pool.pts.iter().map(|p| p.xy()).collect();
    let flat_error = || invalid("the outline does not enclose an area");
    if !sides.iter().any(|s| s.loops.contains(&0)) {
        return Err(flat_error());
    }
    let mut cdt = Cdt::new(&points).map_err(|_| flat_error())?;
    let mut pieces = Vec::new();
    let mut along: FastMap<(u32, u32), Vec<u32>> = FastMap::default();
    for s in sides.iter().filter(|s| !s.loops.is_empty()) {
        pieces.clear();
        cdt.constrain(s.a, s.b, &mut pieces).map_err(|e| match e {
            CdtError::Crossing((a, _), _) => invalid(format!("the outline crosses itself {}", near(points.at(a)))),
            _ => broken(),
        })?;
        for (a, b) in &pieces {
            let v = along.entry(edge_key(*a, *b)).or_default();
            for l in &s.loops {
                toggle(v, *l);
            }
        }
    }
    // Which loops surround each region, starting from the outside.
    let (region, count) = cdt.regions();
    let mut borders: Vec<(u32, u32, u32, u32, u32)> = Vec::new();
    cdt.each_fixed(|t, a, b, s| borders.push((region.at(t), region.at(s), a, b, t)));
    borders.sort_unstable();
    let mut first = vec![NONE; count as usize + 1];
    for (i, b) in borders.iter().enumerate().rev() {
        first.put(b.0, i as u32);
    }
    let mut around: Vec<Option<Vec<u32>>> = vec![None; count as usize];
    let mut stack = vec![0u32];
    if let Some(a) = around.first_mut() {
        *a = Some(Vec::new());
    }
    while let Some(r) = stack.pop() {
        let here = around.get(r as usize).cloned().flatten().unwrap_or_default();
        for b in borders.iter().skip(first.at(r) as usize).take_while(|b| b.0 == r) {
            let Some(slot) = around.get_mut(b.1 as usize) else { continue };
            if slot.is_none() {
                let mut there = here.clone();
                for l in along.get(&edge_key(b.2, b.3)).into_iter().flatten() {
                    toggle(&mut there, *l);
                }
                *slot = Some(there);
                stack.push(b.1);
            }
        }
    }
    for (r, loops) in around.iter().enumerate() {
        let Some(loops) = loops else { return Err(broken()) };
        if !loops.is_empty() && !loops.contains(&0) {
            let at = borders.iter().find(|b| b.0 == r as u32).map_or(Vec2::ZERO, |b| points.at(b.2));
            return Err(invalid(format!("a hole lies outside the outline {}", near(at))));
        }
    }
    let solid = |r: u32| around.get(r as usize).and_then(Option::as_ref).is_some_and(|l| l.len() == 1 && l.contains(&0));
    let edges: Vec<(u32, u32)> = borders.iter().filter(|b| solid(b.0) && !solid(b.1)).map(|b| (b.2, b.3)).collect();
    let mut outer: Vec<Vec<u32>> = Vec::new();
    let mut holes: Vec<Vec<Vec2>> = Vec::new();
    let loops = trace_loops(&points, &edges);
    let meet = meetings(&loops, points.len());
    for l in loops {
        if loop_area(&points, &l) > 0.0 {
            outer.push(l);
        } else {
            holes.push(straighten(&points, &l, tol, &meet));
        }
    }
    let mut outer = outer.into_iter();
    let mut main = outer.next().ok_or_else(flat_error)?;
    // Parts of the region that only meet in a point stay one boundary that visits it twice.
    let mut rest: Vec<Vec<u32>> = outer.collect();
    while !rest.is_empty() {
        let joint = rest.iter().enumerate().find_map(|(i, l)| {
            let k = main.iter().position(|v| l.contains(v))?;
            Some((i, k, l.iter().position(|v| *v == main.at(k))?))
        });
        let Some((i, k, j)) = joint else {
            return Err(invalid("the outline falls apart into separate pieces"));
        };
        let mut l = rest.remove(i);
        l.rotate_left(j);
        main.splice(k..k, l);
    }
    let outer = straighten(&points, &main, tol, &meet);
    if outer.len() < 3 || shoelace(&outer) <= tol * tol {
        return Err(flat_error());
    }
    holes.retain(|h| h.len() >= 3);
    Ok(Outline::from_clean(outer, holes))
}

/// The points several loops go through, or one loop more than once: of `count` points.
pub(crate) fn meetings(loops: &[Vec<u32>], count: usize) -> Vec<bool> {
    let (mut seen, mut twice) = (vec![false; count], vec![false; count]);
    for i in loops.iter().flatten() {
        if seen.at(*i) {
            twice.put(*i, true);
        }
        seen.put(*i, true);
    }
    twice
}

/// Drops points that do not turn a corner: every dropped point is within `tol` of the straight
/// line that replaces it. The points in `fixed` stay: where another loop touches a side, both
/// need the point, or what is built on them would not close.
pub(crate) fn straighten(points: &[Vec2], l: &[u32], tol: f64, fixed: &[bool]) -> Vec<Vec2> {
    let n = l.len();
    let id = |i: usize| l.at(i % n.max(1));
    let at = |i: usize| points.at(id(i));
    // The lowest point (the leftmost of several) is always a corner.
    let start = (0..n).min_by(|i, j| at(*i).y.total_cmp(&at(*j).y).then(at(*i).x.total_cmp(&at(*j).x))).unwrap_or(0);
    let mut out: Vec<Vec2> = Vec::with_capacity(n);
    let mut skipped: Vec<Vec2> = Vec::new();
    for i in start..start + n {
        let (p, next) = (at(i), at(i + 1));
        let a = out.last().copied().unwrap_or(p);
        let d = next - a;
        let len = d.len();
        let between = |q: &Vec2| (d.cross(*q - a) / len).abs() <= tol && (*q - a).dot(d) > 0.0 && (next - *q).dot(d) > 0.0;
        if !out.is_empty() && !fixed.at(id(i)) && len > tol && skipped.len() < 256 && between(&p) && skipped.iter().all(between) {
            skipped.push(p);
        } else {
            skipped.clear();
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_points_are_exact_on_the_axes() {
        for n in [4, 16, 60] {
            assert_eq!(circle_point(0, n), Vec2::new(1.0, 0.0));
            assert_eq!(circle_point(n / 4, n), Vec2::new(-0.0, 1.0));
            assert_eq!(circle_point(n / 2, n), Vec2::new(-1.0, 0.0));
        }
    }
}
