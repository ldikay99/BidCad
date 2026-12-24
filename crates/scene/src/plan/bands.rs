//! Wall pieces from what is drawn: pairs of parallel faces, filled areas, wide lines, single
//! lines. The same search finds double-line ducts.

use bidcad_geom::{Bounds2, BoxTree, Segment, Vec2, point_in_polygon};

use super::{
    Work,
    carrier::{Carrier, wrap},
    flatten::{ArcP, LineP, Sheet, Tag},
    poly,
};

/// Faces drawn in pieces are joined when they are this close sideways...
const LATERAL: f64 = 0.006;
/// ...and this close end to end. Openings are far wider.
const GAP: f64 = 0.012;
/// Most faces compared.
const MAX_FACES: usize = 60_000;
/// Most wall pieces kept.
const MAX_BANDS: usize = 6_000;
/// Directions are sorted in steps of half a degree.
const BUCKETS: i32 = 360;

/// A piece of wall: a length of an axis with a thickness.
#[derive(Clone, Debug)]
pub(super) struct Band {
    pub c: Carrier,
    pub s0: f64,
    pub s1: f64,
    pub t: f64,
    pub src: Vec<u32>,
}

impl Band {
    pub fn len(&self) -> f64 {
        self.s1 - self.s0
    }
    pub fn mid(&self) -> Vec2 {
        self.c.at((self.s0 + self.s1) / 2.0)
    }
}

/// A straight face, and which parts of it a wall already uses.
#[derive(Clone, Debug)]
pub(super) struct Face {
    pub a: Vec2,
    pub b: Vec2,
    pub src: Vec<u32>,
    closed: bool,
    used: Vec<(f64, f64)>,
}

impl Face {
    pub fn len(&self) -> f64 {
        self.a.dist(self.b)
    }
    fn dir(&self) -> Vec2 {
        (self.b - self.a).normalized()
    }
    /// How much of it belongs to a wall.
    pub fn used_len(&self) -> f64 {
        self.used.iter().map(|(a, b)| b - a).sum()
    }
}

#[derive(Debug, Default)]
pub(super) struct Found {
    pub bands: Vec<Band>,
    pub faces: Vec<Face>,
    /// Walls were drawn as single lines and got this thickness.
    pub single: Option<f64>,
    /// Sum of the face lengths looked at.
    pub total: f64,
    /// What may be a wall too, found where no layer says it.
    pub maybe: Vec<super::shapes::Maybe>,
}

/// What to look for.
pub(super) struct Search<'a> {
    pub pick: &'a dyn Fn(Tag) -> bool,
    pub range: [f64; 2],
    /// Thickness for walls drawn as single lines; `None`: single lines are not walls.
    pub single: Option<f64>,
}

/// Call `f` once for every two nearly parallel segments that can be within `reach` of each other
/// sideways and touch or overlap along their direction.
pub(super) fn near_parallel(items: &[(Vec2, Vec2)], reach: f64, work: &mut Work, f: &mut dyn FnMut(usize, usize)) {
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); BUCKETS as usize];
    let mut longest = 0.0f64;
    for (i, (a, b)) in items.iter().enumerate() {
        let d = *b - *a;
        longest = longest.max(d.len());
        let k = (d.angle().rem_euclid(std::f64::consts::PI) / std::f64::consts::PI * f64::from(BUCKETS)) as i32 % BUCKETS;
        if let Some(v) = buckets.get_mut(k as usize) {
            v.push(i);
        }
    }
    for k in 0..BUCKETS {
        let n = Vec2::from_angle((f64::from(k) + 0.5) / f64::from(BUCKETS) * std::f64::consts::PI).perp();
        // (offset, item, own bucket)
        let mut list: Vec<(f64, usize, bool)> = Vec::new();
        for step in 0..3 {
            for i in buckets.get(((k + step) % BUCKETS) as usize).into_iter().flatten() {
                let Some((a, b)) = items.get(*i) else { continue };
                list.push((n.dot(a.mid(*b)), *i, step == 0));
            }
        }
        if !list.iter().any(|x| x.2) {
            continue;
        }
        list.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        for (p, (rho, i, own)) in list.iter().enumerate() {
            let Some((a, b)) = items.get(*i) else { continue };
            // Two pieces that touch along their direction have their middles at most half their
            // lengths apart; at 1.5 degrees that shifts the offset by this much.
            let window = reach + 0.0135 * (a.dist(*b) + longest) + 1e-9;
            for (rho2, j, own2) in list.iter().skip(p + 1) {
                if rho2 - rho > window {
                    break;
                }
                if !(*own || *own2) {
                    continue;
                }
                if !work.take(1) {
                    return;
                }
                f(*i.min(j), *i.max(j));
            }
        }
    }
}

fn find(p: &mut [usize], mut i: usize) -> usize {
    while let Some(&q) = p.get(i) {
        if q == i {
            break;
        }
        let up = p.get(q).copied().unwrap_or(q);
        if let Some(e) = p.get_mut(i) {
            *e = up;
        }
        i = q;
    }
    i
}

/// Union of two sets, the smaller index as the root.
fn join(p: &mut [usize], a: usize, b: usize) {
    let (a, b) = (find(p, a), find(p, b));
    if a != b
        && let Some(e) = p.get_mut(a.max(b))
    {
        *e = a.min(b);
    }
}

/// Groups of indices that `join` connected, in order of their first member.
fn groups(p: &mut [usize]) -> Vec<Vec<usize>> {
    let mut at: std::collections::BTreeMap<usize, Vec<usize>> = std::collections::BTreeMap::new();
    for i in 0..p.len() {
        let r = find(p, i);
        at.entry(r).or_default().push(i);
    }
    at.into_values().collect()
}

/// Connected groups of `n` things, given their pairs.
pub(super) fn connected(n: usize, pairs: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut p: Vec<usize> = (0..n).collect();
    for (a, b) in pairs {
        join(&mut p, *a, *b);
    }
    groups(&mut p)
}

/// Straight faces: duplicates dropped, split lines joined, small misalignments ignored.
pub(super) fn faces(lines: &[LineP], work: &mut Work) -> Vec<Face> {
    let mut items: Vec<(Vec2, Vec2, u32, bool)> =
        lines.iter().filter(|l| l.a.dist(l.b) > 0.02).map(|l| (l.a, l.b, l.tag.src, l.of_loop.is_some())).collect();
    items.truncate(MAX_FACES);
    let ends: Vec<(Vec2, Vec2)> = items.iter().map(|i| (i.0, i.1)).collect();
    let mut parent: Vec<usize> = (0..items.len()).collect();
    near_parallel(&ends, LATERAL, work, &mut |i, j| {
        let (Some(u), Some(v)) = (ends.get(i), ends.get(j)) else { return };
        let (l, s) = if u.0.dist(u.1) >= v.0.dist(v.1) { (u, v) } else { (v, u) };
        let d = (l.1 - l.0).normalized();
        if d.cross(s.0 - l.0).abs() > LATERAL || d.cross(s.1 - l.0).abs() > LATERAL {
            return;
        }
        let len = l.0.dist(l.1);
        let (a, b) = ((s.0 - l.0).dot(d), (s.1 - l.0).dot(d));
        if a.max(b) >= -GAP && a.min(b) <= len + GAP {
            join(&mut parent, i, j);
        }
    });
    let mut out = Vec::new();
    for g in groups(&mut parent) {
        let mut left: Vec<(Vec2, Vec2, u32, bool)> = g.iter().filter_map(|i| items.get(*i).copied()).collect();
        left.sort_by(|a, b| poly::even(b.0.dist(b.1)).total_cmp(&poly::even(a.0.dist(a.1))));
        // A chain can bend slowly (a curve drawn as short lines): keep to the longest piece.
        while let Some(first) = left.first().copied() {
            let d = (first.1 - first.0).normalized();
            let (mine, rest): (Vec<_>, Vec<_>) =
                left.into_iter().partition(|x| d.cross(x.0 - first.0).abs() <= LATERAL && d.cross(x.1 - first.0).abs() <= LATERAL);
            left = rest;
            if !work.take(mine.len() as u64 + left.len() as u64) {
                return out;
            }
            let mut spans: Vec<(f64, f64, u32, bool)> = mine
                .iter()
                .map(|x| {
                    let (a, b) = ((x.0 - first.0).dot(d), (x.1 - first.0).dot(d));
                    (a.min(b), a.max(b), x.2, x.3)
                })
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut cur: Option<(f64, f64, Vec<u32>, bool)> = None;
            let mut close = |c: (f64, f64, Vec<u32>, bool)| {
                let mut src = c.2;
                src.sort_unstable();
                src.dedup();
                out.push(Face { a: first.0 + d * c.0, b: first.0 + d * c.1, src, closed: c.3, used: Vec::new() });
            };
            for (a, b, s, closed) in spans {
                match &mut cur {
                    Some(c) if a <= c.1 + GAP => {
                        c.1 = c.1.max(b);
                        c.2.push(s);
                        c.3 &= closed;
                    }
                    _ => {
                        if let Some(c) = cur.replace((a, b, vec![s], closed)) {
                            close(c);
                        }
                    }
                }
            }
            if let Some(c) = cur {
                close(c);
            }
            if mine.is_empty() {
                break;
            }
        }
    }
    out
}

/// Closed outlines for telling the inside of a wall from a room.
struct Inside {
    polys: Vec<(Vec<Vec2>, bool)>,
    tree: BoxTree,
}

impl Inside {
    fn new(s: &Sheet, pick: &dyn Fn(Tag) -> bool) -> Inside {
        let mut polys = Vec::new();
        let mut boxes = Vec::new();
        for l in s.loops.iter().filter(|l| pick(l.tag)).take(20_000) {
            let p = l.points();
            let b = Bounds2::from_points(p.iter().copied());
            if p.len() > 2 && b.is_finite() && !b.is_empty() {
                boxes.push(([b.min.x, b.min.y], [b.max.x, b.max.y], polys.len() as u32));
                polys.push((p, l.fill));
            }
        }
        Inside { polys, tree: BoxTree::bulk_load(boxes) }
    }
    /// (inside an odd number of plain outlines, inside a filled area).
    fn at(&self, p: Vec2, work: &mut Work) -> (bool, bool) {
        let mut hit = Vec::new();
        self.tree.query_into([p.x, p.y], [p.x, p.y], 0, &mut hit);
        let (mut odd, mut fill) = (false, false);
        for i in hit {
            let Some((poly, filled)) = self.polys.get(i as usize) else { continue };
            if !work.take(1 + poly.len() as u64 / 4) {
                break;
            }
            if point_in_polygon(poly, p) {
                if *filled {
                    fill = !fill;
                } else {
                    odd = !odd;
                }
            }
        }
        (odd, fill)
    }
}

/// Parts of `a..b` outside the used intervals.
pub(super) fn free(a: f64, b: f64, used: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut u: Vec<(f64, f64)> = used.iter().copied().filter(|(x, y)| *y > a && *x < b).collect();
    u.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out = Vec::new();
    let mut at = a;
    for (x, y) in u {
        if x > at {
            out.push((at, x));
        }
        at = at.max(y);
    }
    if b > at {
        out.push((at, b));
    }
    out
}

/// Two faces that can be the sides of one wall.
struct Pair {
    i: usize,
    j: usize,
    /// Along face `i`.
    s0: f64,
    s1: f64,
    /// Signed distance of `j` from `i`.
    d: f64,
    weight: f64,
}

/// Find the pieces of wall among the objects the search picks.
pub(super) fn search(s: &Sheet, q: &Search, work: &mut Work) -> Found {
    let [tmin, tmax] = q.range;
    let lines: Vec<LineP> = s.lines.iter().filter(|l| (q.pick)(l.tag)).copied().collect();
    let mut faces = faces(&lines, work);
    let total: f64 = faces.iter().map(Face::len).sum();
    let mut bands: Vec<Band> = Vec::new();
    // Wide lines and multilines say it all.
    for w in s.wides.iter().filter(|w| (q.pick)(w.tag) && w.width >= tmin * 0.5 && w.width <= tmax * 2.0) {
        let c = match &w.seg {
            Segment::Line(l) => (Carrier::Line { o: l.a, d: l.dir().normalized() }, 0.0, l.len()),
            Segment::Arc { arc, .. } => {
                let half = arc.sweep() * arc.radius / 2.0;
                (Carrier::Arc { c: arc.center, r: arc.radius, a0: arc.start + arc.sweep() / 2.0 }, -half, half)
            }
        };
        if c.2 - c.1 > 0.01 {
            bands.push(Band { c: c.0, s0: c.1, s1: c.2, t: w.width, src: vec![w.tag.src] });
        }
    }
    let wide: f64 = bands.iter().map(Band::len).sum();

    let ends: Vec<(Vec2, Vec2)> = faces.iter().map(|f| (f.a, f.b)).collect();
    let mut pairs: Vec<Pair> = Vec::new();
    near_parallel(&ends, tmax, work, &mut |i, j| {
        let (Some(u), Some(v)) = (ends.get(i), ends.get(j)) else { return };
        let d = (u.1 - u.0).normalized();
        let (x, y) = (d.cross(v.0 - u.0), d.cross(v.1 - u.0));
        let off = (x + y) / 2.0;
        if off.abs() < tmin - 1e-4 || off.abs() > tmax + 1e-4 || (x - y).abs() > 0.03 {
            return;
        }
        let (a, b) = ((v.0 - u.0).dot(d), (v.1 - u.0).dot(d));
        let (s0, s1) = (a.min(b).max(0.0), a.max(b).min(u.0.dist(u.1)));
        if s1 - s0 > 0.04 && pairs.len() < 2_000_000 {
            pairs.push(Pair { i, j, s0, s1, d: off, weight: s1 - s0 });
        }
    });
    // Short lines that close the end of a wall.
    let mut caps: std::collections::HashMap<(i64, i64), Vec<(Vec2, Vec2)>> = std::collections::HashMap::new();
    let cell = |p: Vec2| ((p.x / 0.25).floor() as i64, (p.y / 0.25).floor() as i64);
    for f in faces.iter().filter(|f| f.len() >= tmin - 0.01 && f.len() <= tmax * 1.5) {
        caps.entry(cell(f.a.mid(f.b))).or_default().push((f.a, f.b));
    }
    let inside = Inside::new(s, q.pick);
    let any_fill = inside.polys.iter().any(|p| p.1);
    for p in &mut pairs {
        let (Some(f), Some(g)) = (faces.get(p.i), faces.get(p.j)) else { continue };
        let d = f.dir();
        let n = d.perp() * p.d;
        let m = f.a + d * ((p.s0 + p.s1) / 2.0) + n * 0.5;
        if !inside.polys.is_empty() {
            let (odd, fill) = inside.at(m, work);
            if any_fill && fill {
                p.weight *= 6.0;
            }
            if f.closed && g.closed && !fill {
                p.weight *= if odd { 2.0 } else { 0.3 };
            }
        }
        let capped = [p.s0, p.s1].iter().any(|s| {
            let c = f.a + d * *s + n * 0.5;
            let (cx, cy) = cell(c);
            (-1..=1).any(|i| {
                (-1..=1).any(|j| {
                    caps.get(&(cx + i, cy + j)).is_some_and(|v| {
                        v.iter().take(64).any(|(a, b)| {
                            let on = |q: Vec2, w: Vec2| d.cross(q - w).abs() < 0.012 && (q - w).dot(d).abs() < 0.2;
                            let (u, v) = (f.a + d * *s, f.a + d * *s + n);
                            (on(*a, u) && on(*b, v)) || (on(*b, u) && on(*a, v))
                        })
                    })
                })
            })
        });
        if capped {
            p.weight *= 1.5;
        }
    }
    // Walls of a building have few thicknesses: those that occur along many metres count more.
    let bins = ((tmax / 0.005) as usize + 3).min(4000);
    let mut hist = vec![0.0f64; bins];
    for p in &pairs {
        if let Some(h) = hist.get_mut((p.d.abs() / 0.005) as usize) {
            *h += p.weight;
        }
    }
    for b in bands.iter() {
        if let Some(h) = hist.get_mut((b.t / 0.005) as usize) {
            *h += b.len() * 4.0;
        }
    }
    let smooth: Vec<f64> = (0..bins).map(|i| (i.saturating_sub(1)..=(i + 1).min(bins - 1)).filter_map(|k| hist.get(k)).sum()).collect();
    let top = smooth.iter().copied().fold(1e-9, f64::max);
    for p in &mut pairs {
        let h = smooth.get((p.d.abs() / 0.005) as usize).copied().unwrap_or(0.0) / top;
        p.weight *= 0.04 + h;
    }
    pairs.sort_by(|a, b| b.weight.total_cmp(&a.weight).then((a.i, a.j).cmp(&(b.i, b.j))));
    let mut paired = 0.0;
    for p in &pairs {
        if bands.len() >= MAX_BANDS || !work.take(1) {
            break;
        }
        let (Some(f), Some(g)) = (faces.get(p.i), faces.get(p.j)) else { continue };
        let d = f.dir();
        let gd = g.dir();
        let same = d.dot(gd) > 0.0;
        // The other face's used parts, along this one.
        let at = |s: f64| (g.a + gd * s - f.a).dot(d);
        let mut used = f.used.clone();
        used.extend(g.used.iter().map(|(a, b)| if same { (at(*a), at(*b)) } else { (at(*b), at(*a)) }));
        let parts: Vec<(f64, f64)> = free(p.s0, p.s1, &used).into_iter().filter(|(a, b)| b - a > 0.04).collect();
        if parts.is_empty() {
            continue;
        }
        let axis = Carrier::Line { o: f.a + d.perp() * (p.d / 2.0), d };
        let mut src: Vec<u32> = f.src.iter().chain(&g.src).copied().collect();
        src.sort_unstable();
        src.dedup();
        let (fa, ga) = (f.a, g.a);
        let back = move |s: f64| (fa + d * s - ga).dot(gd);
        for (a, b) in &parts {
            paired += b - a;
            bands.push(Band { c: axis, s0: *a, s1: *b, t: p.d.abs(), src: src.clone() });
        }
        if let Some(f) = faces.get_mut(p.i) {
            f.used.extend(parts.iter().copied());
        }
        if let Some(g) = faces.get_mut(p.j) {
            g.used.extend(parts.iter().map(|(a, b)| (back(*a).min(back(*b)), back(*a).max(back(*b)))));
        }
    }
    let arcs: Vec<ArcP> = s.arcs.iter().filter(|a| (q.pick)(a.tag)).copied().collect();
    let mut curved = arc_bands(&arcs, q.range, work);
    paired += curved.iter().map(Band::len).sum::<f64>();
    bands.append(&mut curved);
    within(&mut bands, work);
    layers_of_one_wall(&mut bands, &mut faces, tmax, work);

    // Nothing pairs up: the lines are the walls.
    let mut single = None;
    if let Some(t) = q.single
        && total > 1.0
        && wide < 0.2 * total
        && paired < 0.12 * total
    {
        bands.clear();
        for f in &mut faces {
            if f.len() > 0.2 && bands.len() < MAX_BANDS {
                bands.push(Band { c: Carrier::Line { o: f.a, d: f.dir() }, s0: 0.0, s1: f.len(), t, src: f.src.clone() });
                f.used = vec![(0.0, f.len())];
            }
        }
        for a in arcs.iter().filter(|a| a.r > 0.5 && a.sweep * a.r > 0.3) {
            let half = a.sweep * a.r / 2.0;
            bands.push(Band { c: Carrier::Arc { c: a.c, r: a.r, a0: a.start + a.sweep / 2.0 }, s0: -half, s1: half, t, src: vec![a.tag.src] });
        }
        single = Some(t);
    }
    Found { bands, faces, single, total, maybe: Vec::new() }
}

/// Drop pieces that lie inside a thicker wall: the glass lines of a window pair up too.
fn within(bands: &mut Vec<Band>, work: &mut Work) {
    let mut keep = vec![true; bands.len()];
    for (i, b) in bands.iter().enumerate() {
        for o in bands.iter() {
            if !work.take(1) {
                return;
            }
            if o.t < b.t + 0.02 || o.len() < b.len() * 0.98 {
                continue;
            }
            let (p, q) = (b.c.at(b.s0), b.c.at(b.s1));
            let fits = |p: Vec2| {
                let s = o.c.param(p);
                o.c.side(p).abs() + b.t / 2.0 <= o.t / 2.0 + 0.005 && s > o.s0 - 0.03 && s < o.s1 + 0.03
            };
            if fits(p) && fits(q) && fits(b.mid()) && o.c.tangent(o.c.param(b.mid())).cross(b.c.tangent((b.s0 + b.s1) / 2.0)).abs() < 0.05 {
                if let Some(k) = keep.get_mut(i) {
                    *k = false;
                }
                break;
            }
        }
    }
    let mut it = keep.into_iter();
    bands.retain(|_| it.next().unwrap_or(false));
}

/// Pairs of arcs around one centre.
pub(super) fn arc_bands(arcs: &[ArcP], [tmin, tmax]: [f64; 2], work: &mut Work) -> Vec<Band> {
    let mut a: Vec<ArcP> = arcs.iter().filter(|a| a.r > 0.15 && a.sweep * a.r > 0.05).take(5000).copied().collect();
    a.sort_by(|x, y| (y.sweep * y.r).total_cmp(&(x.sweep * x.r)));
    let mut out = Vec::new();
    let mut taken: Vec<Vec<(f64, f64)>> = vec![Vec::new(); a.len()];
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, x) in a.iter().enumerate() {
        for (j, y) in a.iter().enumerate().skip(i + 1) {
            if !work.take(1) {
                return out;
            }
            let t = (x.r - y.r).abs();
            if x.c.dist(y.c) < 0.012 && t >= tmin - 1e-4 && t <= tmax + 1e-4 {
                pairs.push((t, i, j));
            }
        }
    }
    pairs.sort_by(|p, q| p.0.total_cmp(&q.0).then((p.1, p.2).cmp(&(q.1, q.2))));
    for (t, i, j) in pairs {
        let (Some(x), Some(y)) = (a.get(i), a.get(j)) else { continue };
        let mid = x.start + x.sweep / 2.0;
        // Angles from the middle of the first arc.
        let other = wrap(y.start + y.sweep / 2.0 - mid);
        let (lo, hi) = ((-x.sweep / 2.0).max(other - y.sweep / 2.0), (x.sweep / 2.0).min(other + y.sweep / 2.0));
        let used: Vec<(f64, f64)> =
            taken.get(i).into_iter().flatten().copied().chain(taken.get(j).into_iter().flatten().map(|(p, q)| (p + other, q + other))).collect();
        let r = (x.r + y.r) / 2.0;
        for (p, q) in free(lo, hi, &used) {
            if (q - p) * r > 0.05 {
                out.push(Band { c: Carrier::Arc { c: x.c.mid(y.c), r, a0: mid }, s0: p * r, s1: q * r, t, src: vec![x.tag.src, y.tag.src] });
                if let Some(u) = taken.get_mut(i) {
                    u.push((p, q));
                }
                if let Some(u) = taken.get_mut(j) {
                    u.push((p - other, q - other));
                }
            }
        }
    }
    out
}

/// A cavity wall is drawn as two walls side by side, a plastered one with extra lines along its
/// faces: make one wall of them.
fn layers_of_one_wall(bands: &mut Vec<Band>, faces: &mut [Face], tmax: f64, work: &mut Work) {
    let along = |b: &Band| match b.c {
        Carrier::Line { o, d } => Some((o + d * b.s0, o + d * b.s1, d)),
        Carrier::Arc { .. } => None,
    };
    let mut gone = vec![false; bands.len()];
    for i in 0..bands.len() {
        for j in i + 1..bands.len() {
            if !work.take(1) {
                return;
            }
            if gone.get(i).copied().unwrap_or(true) || gone.get(j).copied().unwrap_or(true) {
                continue;
            }
            let (Some(x), Some(y)) = (bands.get(i), bands.get(j)) else { continue };
            let (Some((_, _, d)), Some((p, q, e))) = (along(x), along(y)) else { continue };
            if d.cross(e).abs() > 0.01 || x.len() < 0.3 || y.len() < 0.3 {
                continue;
            }
            let off = (x.c.side(p) + x.c.side(q)) / 2.0;
            let whole = off.abs() + (x.t + y.t) / 2.0;
            let cavity = off.abs() - (x.t + y.t) / 2.0;
            if !(-0.002..=0.13).contains(&cavity) || whole > tmax {
                continue;
            }
            let (a, b) = (x.c.param(p).min(x.c.param(q)), x.c.param(p).max(x.c.param(q)));
            let common = b.min(x.s1) - a.max(x.s0);
            if common < 0.8 * x.len() || common < 0.8 * y.len() {
                continue;
            }
            let (lo, hi) = (off - y.t / 2.0, off + y.t / 2.0);
            let (lo, hi) = (lo.min(-x.t / 2.0), hi.max(x.t / 2.0));
            let mut src: Vec<u32> = x.src.iter().chain(&y.src).copied().collect();
            src.sort_unstable();
            src.dedup();
            let new = Band { c: x.c.offset((lo + hi) / 2.0), s0: a.min(x.s0), s1: b.max(x.s1), t: hi - lo, src };
            if let Some(b) = bands.get_mut(i) {
                *b = new;
            }
            if let Some(g) = gone.get_mut(j) {
                *g = true;
            }
        }
    }
    let mut it = gone.into_iter();
    bands.retain(|_| !it.next().unwrap_or(false));
    // Finish lines just outside a face.
    for f in faces.iter_mut().filter(|f| f.used.is_empty() && f.len() > 0.4) {
        for b in bands.iter_mut() {
            if !work.take(1) {
                return;
            }
            let Some((_, _, d)) = along(b) else { continue };
            if d.cross(f.dir()).abs() > 0.01 || b.len() < 0.3 {
                continue;
            }
            let off = (b.c.side(f.a) + b.c.side(f.b)) / 2.0;
            let out = off.abs() - b.t / 2.0;
            let (p, q) = (b.c.param(f.a).min(b.c.param(f.b)), b.c.param(f.a).max(b.c.param(f.b)));
            let common = q.min(b.s1) - p.max(b.s0);
            if !(0.002..0.045).contains(&out) || common < 0.8 * b.len() || common < 0.8 * (q - p) || b.t + out > tmax {
                continue;
            }
            b.c = b.c.offset(out / 2.0 * off.signum());
            b.t += out;
            b.src.extend(f.src.iter().copied());
            f.used = vec![(0.0, f.len())];
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{LayerRole, flatten::LayerP};

    fn sheet(lines: &[[f64; 4]]) -> Sheet {
        let tag = Tag { layer: 0, src: 0 };
        Sheet {
            layers: vec![LayerP { name: "A-WALL".into(), role: LayerRole::Wall }],
            lines: lines
                .iter()
                .enumerate()
                .map(|(i, l)| LineP { a: Vec2::new(l[0], l[1]), b: Vec2::new(l[2], l[3]), tag: Tag { src: i as u32, ..tag }, of_loop: None })
                .collect(),
            ..Sheet::default()
        }
    }
    fn run(lines: &[[f64; 4]]) -> Found {
        search(&sheet(lines), &Search { pick: &|_| true, range: [0.05, 0.5], single: Some(0.15) }, &mut Work::new())
    }

    #[test]
    fn split_and_doubled_faces_make_one_wall() {
        let f = run(&[[0.0, 0.0, 2.0, 0.0], [2.004, 0.001, 5.0, 0.0], [1.0, 0.0, 3.0, 0.002], [0.0, 0.2, 5.0, 0.2]]);
        assert_eq!(f.bands.len(), 1, "{:?}", f.bands);
        assert!((f.bands[0].t - 0.2).abs() < 0.003 && (f.bands[0].len() - 5.0).abs() < 0.01);
    }

    #[test]
    fn the_gap_between_two_walls_is_not_a_wall() {
        // Two 0.2 walls 0.3 apart: with the usual thickness known from elsewhere.
        let f = run(&[
            [0.0, 0.0, 5.0, 0.0],
            [0.0, 0.2, 5.0, 0.2],
            [0.0, 0.5, 5.0, 0.5],
            [0.0, 0.7, 5.0, 0.7],
            [0.0, 9.0, 9.0, 9.0],
            [0.0, 9.2, 9.0, 9.2],
        ]);
        assert_eq!(f.bands.len(), 3);
        assert!(f.bands.iter().all(|b| (b.t - 0.2).abs() < 1e-9));
    }

    #[test]
    fn cavity_and_single_line_walls() {
        let f = run(&[[0.0, 0.0, 5.0, 0.0], [0.0, 0.1, 5.0, 0.1], [0.0, 0.15, 5.0, 0.15], [0.0, 0.25, 5.0, 0.25]]);
        assert_eq!(f.bands.len(), 1, "{:?}", f.bands);
        assert!((f.bands[0].t - 0.25).abs() < 1e-9);
        let f = run(&[[0.0, 0.0, 5.0, 0.0], [5.0, 0.0, 5.0, 4.0], [5.0, 4.0, 0.0, 4.0], [0.0, 4.0, 0.0, 0.0]]);
        assert_eq!((f.bands.len(), f.single), (4, Some(0.15)));
    }
}
