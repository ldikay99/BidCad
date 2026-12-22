//! Edges to draw: lines where objects cross, joints that do not show, and lines on top of others.

use std::collections::HashMap;

use bidcad_doc::Category3d;
use bidcad_geom::{BoxTree, Vec2, Vec3};

use super::faces::{Face, Faces};
use super::{CutArea, LineKind, SHORT, ViewLine};
use crate::Scene;

/// Lines this close (metres) to each other are one line.
const SAME: f64 = 2e-4;
/// Faces have to go this far (metres) through each other to cross.
const THROUGH: f64 = 1e-4;
/// Most pairs of faces compared for one pair of objects.
const MAX_PAIRS: usize = 20_000_000;

/// One of the faces at an edge, in the view.
#[derive(Clone, Copy, Debug)]
pub(super) struct Beside {
    pub normal: Vec3,
    pub into: Vec3,
    pub material: u32,
}

/// A line in the view that may be covered.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub a: Vec3,
    pub b: Vec3,
    pub node: u32,
    pub sides: [Option<Beside>; 2],
    /// Something is in front of it.
    pub hidden: bool,
}

/// Space that a drawn node takes in the view.
pub(super) struct Seen {
    lo: Vec3,
    hi: Vec3,
    node: u32,
}

impl Seen {
    pub fn new(points: &[Vec3], node: u32) -> Seen {
        let first = points.first().copied().unwrap_or_default();
        let (lo, hi) = points.iter().fold((first, first), |(a, b), p| {
            (Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), Vec3::new(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z)))
        });
        Seen { lo, hi, node }
    }
}

pub(super) fn mix(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    a + (b - a) * t
}

pub(crate) fn boxed(a: Vec2, b: Vec2, r: f64, i: usize) -> ([f64; 2], [f64; 2], u32) {
    let (lo, hi) = (a.min(b), a.max(b));
    ([lo.x - r, lo.y - r], [hi.x + r, hi.y + r], i as u32)
}

/// Parts of the building, which other things may run through.
fn is_fabric(c: Category3d) -> bool {
    use Category3d::{Ceiling, Floor, Foundation, Generic, Roof, Site, Structure, Wall};
    matches!(c, Wall | Floor | Ceiling | Roof | Structure | Foundation | Generic | Site)
}

/// Lines where the faces of different objects go through each other: a chimney in a roof.
pub(super) fn crossings(scene: &Scene, seen: &[Seen], faces: &Faces, near: f64, out: &mut Vec<Edge>) {
    let category = |n: u32| scene.nodes.get(n as usize).map(|n| n.category);
    // The faces of a node are next to each other.
    let mut ranges: HashMap<u32, (usize, usize)> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        ranges.entry(f.node).or_insert((i, i)).1 = i + 1;
    }
    let tree = BoxTree::bulk_load(seen.iter().enumerate().map(|(i, s)| boxed(s.lo.xy(), s.hi.xy(), 0.0, i)).collect());
    let mut found: Vec<u32> = Vec::new();
    for (i, s) in seen.iter().enumerate() {
        found.clear();
        tree.query_into([s.lo.x, s.lo.y], [s.hi.x, s.hi.y], 0, &mut found);
        found.sort_unstable();
        for o in found.iter().filter(|j| **j as usize > i).filter_map(|j| seen.get(*j as usize)) {
            let fabric = category(s.node).is_some_and(is_fabric) || category(o.node).is_some_and(is_fabric);
            let lo = Vec3::new(s.lo.x.max(o.lo.x), s.lo.y.max(o.lo.y), s.lo.z.max(o.lo.z));
            let hi = Vec3::new(s.hi.x.min(o.hi.x), s.hi.y.min(o.hi.y), s.hi.z.min(o.hi.z).min(near));
            if !fabric || hi.x - lo.x < THROUGH || hi.y - lo.y < THROUGH || hi.z - lo.z < THROUGH {
                continue;
            }
            let inside = |n: u32| -> Vec<&Face> {
                let (from, to) = ranges.get(&n).copied().unwrap_or((0, 0));
                let near = |f: &&Face| {
                    let [a, b, c] = f.v;
                    let off = |g: fn(&Vec3) -> f64, l: f64, h: f64| g(&a).max(g(&b)).max(g(&c)) < l || g(&a).min(g(&b)).min(g(&c)) > h;
                    !(off(|p| p.x, lo.x, hi.x) || off(|p| p.y, lo.y, hi.y) || off(|p| p.z, lo.z, hi.z))
                };
                (from..to).filter_map(|i| faces.get(i)).filter(near).collect()
            };
            let (mut few, mut many) = (inside(s.node), inside(o.node));
            // The line belongs to the smaller object: the chimney, not the roof.
            let size = |s: &Seen| (s.hi - s.lo).len();
            let node = if size(s) < size(o) { s.node } else { o.node };
            if few.len() > many.len() {
                std::mem::swap(&mut few, &mut many);
            }
            if few.is_empty() || few.len().saturating_mul(many.len()) > MAX_PAIRS {
                continue;
            }
            let mut add = |f: &Face, g: &Face| {
                if let Some((a, b)) = cross(f, g)
                    && (a.xy() - b.xy()).len() > SHORT
                {
                    out.push(Edge { a, b, node, sides: [None, None], hidden: false });
                }
            };
            if many.len() < 32 {
                few.iter().for_each(|f| many.iter().for_each(|g| add(f, g)));
                continue;
            }
            let of = |f: &Face, i: usize| {
                let [a, b, c] = f.v.map(|p| p.xy());
                boxed(a.min(b).min(c), a.max(b).max(c), 0.0, i)
            };
            let tree = BoxTree::bulk_load(many.iter().enumerate().map(|(i, f)| of(f, i)).collect());
            let mut near = Vec::new();
            for f in few {
                near.clear();
                let (lo, hi, _) = of(f, 0);
                tree.query_into(lo, hi, 0, &mut near);
                near.sort_unstable();
                near.iter().filter_map(|i| many.get(*i as usize)).for_each(|g| add(f, g));
            }
        }
    }
}

/// The line in which two triangles go through each other.
fn cross(f: &Face, g: &Face) -> Option<(Vec3, Vec3)> {
    let plane = |f: &Face| {
        let [a, b, c] = f.v;
        let n = (b - a).cross(c - a);
        n * (1.0 / n.len())
    };
    let (n, m) = (plane(f), plane(g));
    let from = |f: &Face, n: Vec3, g: &Face| g.v.map(|p| (p - f.v[0]).dot(n));
    let through = |d: &[f64; 3]| d.iter().any(|d| *d > THROUGH) && d.iter().any(|d| *d < -THROUGH);
    let df = from(g, m, f);
    if !through(&df) || !through(&from(f, n, g)) {
        return None;
    }
    let [a, b, c] = f.v;
    let mut ends = [(a, b, df[0], df[1]), (b, c, df[1], df[2]), (c, a, df[2], df[0])]
        .into_iter()
        .filter(|(_, _, s, t)| (*s < 0.0) != (*t < 0.0))
        .map(|(p, q, s, t)| mix(p, q, s / (s - t)));
    let (p, q) = (ends.next()?, ends.next()?);
    let (mut s, mut t) = (0.0f64, 1.0f64);
    let [x, y, z] = g.v;
    for (u, v) in [(x, y), (y, z), (z, x)] {
        let inward = m.cross(v - u);
        let (d, e) = ((p - u).dot(inward), (q - u).dot(inward));
        if d <= 0.0 && e <= 0.0 {
            return None;
        }
        if d < 0.0 {
            s = s.max(d / (d - e));
        } else if e < 0.0 {
            t = t.min(d / (d - e));
        }
    }
    (s < t).then(|| (mix(p, q, s), mix(p, q, t)))
}

/// The stretch of the line `a b` beside which `c d` runs, as fractions.
pub(crate) fn beside(a: Vec2, b: Vec2, c: Vec2, d: Vec2, same: f64) -> Option<(f64, f64)> {
    let (v, w) = (b - a, d - c);
    let (l, k) = (v.len(), w.len());
    // The shorter line has to lie on the longer one.
    let far = if l >= k { v.cross(c - a).abs().max(v.cross(d - a).abs()) / l } else { w.cross(a - c).abs().max(w.cross(b - c).abs()) / k };
    if far.is_nan() || far > same {
        return None;
    }
    let (s, t) = ((c - a).dot(v) / (l * l), (d - a).dot(v) / (l * l));
    let (s, t) = (s.min(t).max(0.0), s.max(t).min(1.0));
    ((t - s) * l > SHORT).then_some((s, t))
}

/// What is left of 0 to 1 without the given stretches.
pub(crate) fn rest(gone: &mut [(f64, f64)], short: f64) -> Vec<(f64, f64)> {
    gone.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut from = 0.0;
    for (s, t) in gone.iter().copied().chain([(1.0, 1.0)]) {
        if s - from > short {
            out.push((from, s));
        }
        from = t.max(from);
    }
    out
}

/// Faces of two walls in line, or of a wall and the one it stands against, are one face: the
/// joint between them is no edge.
pub(super) fn drop_flush(scene: &Scene, edges: &mut Vec<Edge>) {
    let fabric = |e: &Edge| {
        scene.nodes.get(e.node as usize).map(|n| n.category).filter(|c| is_fabric(*c)).filter(|_| e.sides.iter().flatten().any(|s| s.normal.z > 1e-6))
    };
    let own: Vec<(usize, Category3d)> = edges.iter().enumerate().filter_map(|(i, e)| Some((i, fabric(e)?))).collect();
    let get = |i: u32| own.get(i as usize).and_then(|(i, c)| Some((*i, *c, *edges.get(*i)?)));
    let boxes: Vec<_> = (0..own.len()).filter_map(|i| get(i as u32).map(|(_, _, e)| boxed(e.a.xy(), e.b.xy(), SAME, i))).collect();
    let tree = BoxTree::bulk_load(boxes.clone());
    let mut gone: HashMap<usize, Vec<(f64, f64)>> = HashMap::new();
    let mut found = Vec::new();
    for (lo, hi, i) in boxes {
        found.clear();
        tree.query_into(lo, hi, 0, &mut found);
        let Some((n, category, e)) = get(i) else { continue };
        for (_, other, o) in found.iter().filter(|j| **j != i).filter_map(|j| get(*j)) {
            if o.node == e.node || other != category {
                continue;
            }
            let same = e.sides.iter().flatten().filter(|s| s.normal.z > 1e-6).any(|s| {
                let faces = o.sides.iter().flatten();
                faces.into_iter().any(|t| t.material == s.material && t.normal.dot(s.normal) > 1.0 - 1e-6 && t.into.dot(s.into) < -0.9)
            });
            let Some((s, t)) = beside(e.a.xy(), e.b.xy(), o.a.xy(), o.b.xy(), SAME).filter(|_| same) else { continue };
            // On the drawing they lie on each other; they have to in space too.
            let depth = |s: f64| {
                let p = mix(e.a, e.b, s);
                let d = o.b.xy() - o.a.xy();
                mix(o.a, o.b, (p.xy() - o.a.xy()).dot(d) / d.dot(d)).z - p.z
            };
            if depth(s).abs() < SAME * 2.0 && depth(t).abs() < SAME * 2.0 {
                gone.entry(n).or_default().push((s, t));
            }
        }
    }
    if gone.is_empty() {
        return;
    }
    let old = std::mem::take(edges);
    for (i, e) in old.into_iter().enumerate() {
        let Some(g) = gone.get_mut(&i) else {
            edges.push(e);
            continue;
        };
        let short = SHORT / e.a.xy().dist(e.b.xy());
        edges.extend(rest(g, short).into_iter().map(|(s, t)| Edge { a: mix(e.a, e.b, s), b: mix(e.a, e.b, t), ..e }));
    }
}

/// Outlines of the cut areas. Between areas of one material and category there is no line.
pub(super) fn cut_lines(scene: &Scene, areas: &[CutArea], out: &mut Vec<ViewLine>) {
    let mut lines: Vec<(Vec2, Vec2, u32)> = Vec::new();
    for (i, a) in areas.iter().enumerate() {
        a.loops.iter().for_each(|l| ring_lines(l, i as u32, &mut lines));
    }
    let get = |i: u32| areas.get(i as usize);
    let one = |i: u32, j: u32| {
        get(i).zip(get(j)).is_some_and(|(a, b)| a.node != b.node && a.category == b.category && same_material(scene, a.material, b.material))
    };
    out.extend(borders(&lines, SAME, SHORT, one).into_iter().filter_map(|(a, b, i)| {
        let area = get(i)?;
        Some(ViewLine { a, b, kind: LineKind::Cut, node: area.node, handle: area.handle, category: area.category })
    }));
}

/// The sides of a closed outline that belongs to `owner`.
pub(crate) fn ring_lines(ring: &[Vec2], owner: u32, out: &mut Vec<(Vec2, Vec2, u32)>) {
    out.extend(ring.iter().zip(ring.iter().cycle().skip(1)).filter(|(p, q)| p.dist(**q) > SHORT).map(|(p, q)| (*p, *q, owner)));
}

/// Sides of areas without the stretches where two areas that are `one` touch: there the sides
/// run in opposite directions, at most `same` apart. What is shorter than `short` is dropped.
pub(crate) fn borders(lines: &[(Vec2, Vec2, u32)], same: f64, short: f64, one: impl Fn(u32, u32) -> bool) -> Vec<(Vec2, Vec2, u32)> {
    let boxes: Vec<_> = lines.iter().enumerate().map(|(i, l)| boxed(l.0, l.1, same, i)).collect();
    let tree = BoxTree::bulk_load(boxes.clone());
    let mut found = Vec::new();
    let mut out = Vec::with_capacity(lines.len());
    for ((lo, hi, i), (a, b, owner)) in boxes.iter().zip(lines) {
        found.clear();
        tree.query_into(*lo, *hi, 0, &mut found);
        let mut gone = Vec::new();
        for (c, d, other) in found.iter().filter(|j| *j != i).filter_map(|j| lines.get(*j as usize)) {
            if (*b - *a).dot(*d - *c) < 0.0 && one(*owner, *other) {
                gone.extend(beside(*a, *b, *c, *d, same));
            }
        }
        out.extend(rest(&mut gone, short / a.dist(*b)).into_iter().map(|(s, t)| (a.lerp(*b, s), a.lerp(*b, t), *owner)));
    }
    out
}

fn same_material(scene: &Scene, a: u32, b: u32) -> bool {
    a == b || scene.materials.get(a as usize).map(|m| &m.name) == scene.materials.get(b as usize).map(|m| &m.name)
}

/// Leaves one of the lines that lie on each other, and joins those that continue each other.
pub(super) fn merge(lines: &mut Vec<ViewLine>) {
    lines.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.a.dist(b.b).total_cmp(&a.a.dist(a.b))).then(a.node.cmp(&b.node)));
    let boxes: Vec<_> = lines.iter().enumerate().map(|(i, l)| boxed(l.a, l.b, SAME, i)).collect();
    let tree = BoxTree::bulk_load(boxes.clone());
    let mut found = Vec::new();
    let mut out: Vec<ViewLine> = Vec::with_capacity(lines.len());
    for ((lo, hi, i), l) in boxes.iter().zip(lines.iter()) {
        found.clear();
        tree.query_into(*lo, *hi, 0, &mut found);
        // What covers a more important line covers this one too, so the whole of it counts.
        let mut gone: Vec<(f64, f64)> =
            found.iter().filter(|j| *j < i).filter_map(|j| lines.get(*j as usize)).filter_map(|o| beside(l.a, l.b, o.a, o.b, SAME)).collect();
        let at = |s: f64| l.a.lerp(l.b, s);
        out.extend(rest(&mut gone, SHORT / l.a.dist(l.b)).into_iter().map(|(s, t)| ViewLine { a: at(s), b: at(t), ..*l }));
    }
    *lines = join(&out);
    lines.sort_by(|a, b| a.node.cmp(&b.node).then(a.kind.cmp(&b.kind)));
}

/// Joins lines of one object and kind that continue each other.
fn join(lines: &[ViewLine]) -> Vec<ViewLine> {
    let key = |l: &ViewLine, p: Vec2| (l.node, l.kind, (p.x * 2e4).round() as i64, (p.y * 2e4).round() as i64);
    let mut ends: HashMap<_, Vec<u32>> = HashMap::new();
    for (i, l) in lines.iter().enumerate() {
        ends.entry(key(l, l.a)).or_default().push(i as u32);
        ends.entry(key(l, l.b)).or_default().push(i as u32);
    }
    let mut used = vec![false; lines.len()];
    let mut out = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        if used.get(i).copied().unwrap_or(true) {
            continue;
        }
        if let Some(u) = used.get_mut(i) {
            *u = true;
        }
        let mut l = *l;
        for end in [false, true] {
            loop {
                let (tip, tail) = if end { (l.b, l.a) } else { (l.a, l.b) };
                let d = (tip - tail).normalized();
                let next = ends.get(&key(&l, tip)).into_iter().flatten().find_map(|j| {
                    let o = lines.get(*j as usize).filter(|_| !used.get(*j as usize).copied().unwrap_or(true))?;
                    let (near, far) = if o.a.dist(tip) < o.b.dist(tip) { (o.a, o.b) } else { (o.b, o.a) };
                    let on = d.cross(far - tail).abs() < SAME * 0.5 && (far - near).dot(d) > 0.0 && near.dist(tip) < SAME;
                    on.then_some((*j as usize, far))
                });
                let Some((j, far)) = next else { break };
                if let Some(u) = used.get_mut(j) {
                    *u = true;
                }
                if end {
                    l.b = far;
                } else {
                    l.a = far;
                }
            }
        }
        out.push(l);
    }
    out
}
