//! A skin through outlines placed in space.

use bidcad_geom::{Mat4, Vec2, Vec3};

use crate::cdt::fill;
use crate::mesh::finish;
use crate::outline::Outline;
use crate::solids::band;
use crate::util::{At, check_tol, dist3, in_range3, invalid, unit};
use crate::{MAX_TRIANGLES, MeshError, Result, TriMesh};

/// Most points of one section (matching two sections compares all pairs of points).
const MAX_SECTION: usize = 4096;
/// Most rings between two sections of a smooth loft.
const MAX_RINGS: f64 = 64.0;

/// An outline and where it stands. Its holes, if any, are not used by [`loft`] and are refused.
#[derive(Clone, Debug, PartialEq)]
pub struct LoftSection {
    pub outline: Outline,
    pub placement: Mat4,
}

/// A section as a ring of points with a position from 0 to 1 around it.
struct Ring {
    flat: Vec<Vec2>,
    /// Increasing, all in [0, 1).
    at: Vec<f64>,
    placement: Mat4,
    /// Runs clockwise in its own plane, to go the same way round as the first section.
    reversed: bool,
}

impl Ring {
    /// The point at position `t`.
    fn point(&self, t: f64) -> Vec2 {
        let n = self.at.len();
        let next = self.at.partition_point(|x| *x <= t) % n.max(1);
        let prev = (next + n - 1) % n.max(1);
        let (a, b) = (self.at.at(prev), self.at.at(next));
        let span = (b - a).rem_euclid(1.0);
        let span = if span == 0.0 { 1.0 } else { span };
        self.flat.at(prev).lerp(self.flat.at(next), ((t - a).rem_euclid(1.0) / span).clamp(0.0, 1.0))
    }

    fn place(&self, p: Vec2) -> Vec3 {
        self.placement.apply(Vec3::new(p.x, p.y, 0.0))
    }

    fn rotate(&mut self, start: usize) {
        self.flat.rotate_left(start);
    }
}

fn axis(m: &Mat4, k: u32) -> Vec3 {
    let [a, b, c, _] = m.m;
    Vec3::new(a.at(k), b.at(k), c.at(k))
}

/// Skins outlines in the given order and closes both ends. With `ruled`, or with only two
/// sections, the sides run straight from section to section; otherwise they curve smoothly
/// through all of them, within `tol`.
///
/// Outlines with the same number of points are joined point to point; others by direction from
/// their centre (a square to a round duct), or by length for shapes where that is not possible.
pub fn loft(sections: &[LoftSection], ruled: bool, tol: f64) -> Result<TriMesh> {
    check_tol(tol)?;
    if sections.len() < 2 {
        return Err(invalid("a loft needs at least two sections"));
    }
    if sections.len() > MAX_SECTION {
        return Err(MeshError::TooLarge);
    }
    for s in sections {
        if !s.outline.holes().is_empty() {
            return Err(invalid("the sections of a loft cannot have holes"));
        }
        if s.outline.outer().len() > MAX_SECTION {
            return Err(invalid(format!("a loft section has more than {MAX_SECTION} points")));
        }
        let (x, y) = (axis(&s.placement, 0), axis(&s.placement, 1));
        let flattens = x.cross(y).len() <= 1e-12 * x.len() * y.len();
        if flattens || !s.placement.m.iter().flatten().all(|v| v.is_finite()) {
            return Err(invalid("a loft section has a placement that flattens it"));
        }
    }
    let rings = matched(sections);
    let stations = stations(&rings);
    let mut levels: Vec<Vec<Vec3>> = Vec::with_capacity(rings.len());
    let mut flats: Vec<Vec<Vec2>> = Vec::with_capacity(rings.len());
    for (r, at) in rings.iter().zip(&stations) {
        let flat: Vec<Vec2> = at.iter().map(|t| r.point(*t)).collect();
        levels.push(flat.iter().map(|p| r.place(*p)).collect());
        flats.push(flat);
    }
    let levels = if ruled || levels.len() < 3 { levels } else { smooth(&levels, tol) };
    let n = stations.first().map_or(0, Vec::len);
    if levels.len().saturating_mul(n).saturating_mul(2) > MAX_TRIANGLES {
        return Err(MeshError::TooLarge);
    }
    let mut m = TriMesh::default();
    for l in &levels {
        m.points.extend_from_slice(l);
    }
    if !m.points.iter().all(|p| in_range3(*p)) {
        return Err(invalid("the loft reaches out of the drawing range"));
    }
    let k = n as u32;
    for i in 1..levels.len() as u32 {
        let (low, high): (Vec<u32>, Vec<u32>) = (((i - 1) * k..i * k).collect(), (i * k..(i + 1) * k).collect());
        band(&mut m, &low, &high);
    }
    let last = (levels.len() as u32 - 1) * k;
    for (ring, flat, from, end) in [(rings.first(), flats.first(), 0, false), (rings.last(), flats.last(), last, true)] {
        let (Some(ring), Some(flat)) = (ring, flat) else { continue };
        let edges: Vec<(u32, u32)> = (0..k).map(|i| (i, (i + 1) % k)).map(|(a, b)| if ring.reversed { (b, a) } else { (a, b) }).collect();
        for [a, b, c] in fill(flat, &edges).map_err(|_| invalid("a loft section could not be filled"))? {
            m.push(if end == ring.reversed { [a + from, c + from, b + from] } else { [a + from, b + from, c + from] }, 0);
        }
    }
    finish(m, "loft")
}

/// Rings that all run the same way round, with positions that correspond.
fn matched(sections: &[LoftSection]) -> Vec<Ring> {
    let mut rings: Vec<Ring> = Vec::with_capacity(sections.len());
    let mut normal = Vec3::ZERO;
    for s in sections {
        let n = unit(axis(&s.placement, 0).cross(axis(&s.placement, 1)));
        let mut flat = s.outline.outer().to_vec();
        let reversed = rings.last().is_some_and(|_| n.dot(normal) < 0.0);
        if reversed {
            flat.reverse();
        }
        normal = if reversed { -n } else { n };
        rings.push(Ring { flat, at: Vec::new(), placement: s.placement, reversed });
    }
    let count = rings.first().map_or(0, |r| r.flat.len());
    if rings.iter().all(|r| r.flat.len() == count) {
        for i in 0..rings.len() {
            if i > 0 {
                let best = best_start(&rings, i);
                if let Some(r) = rings.get_mut(i) {
                    r.rotate(best);
                }
            }
            if let Some(r) = rings.get_mut(i) {
                r.at = (0..count).map(|k| k as f64 / count as f64).collect();
            }
        }
        return rings;
    }
    // Direction from the centre, measured from an axis carried from section to section.
    let centers: Vec<Vec2> = sections.iter().map(|s| s.outline.centroid()).collect();
    let round = rings.iter().zip(&centers).all(|(r, c)| {
        let n = r.flat.len();
        let sign = if r.reversed { -1.0 } else { 1.0 };
        (0..n).all(|i| (r.flat.at(i) - *c).cross(r.flat.at((i + 1) % n) - *c) * sign > 0.0)
    });
    let mut reference = sections.first().map_or(Vec3::ZERO, |s| unit(axis(&s.placement, 0)));
    for (i, c) in centers.iter().enumerate() {
        let Some(r) = rings.get(i) else { continue };
        let (x, y) = (unit(axis(&r.placement, 0)), axis(&r.placement, 1));
        let y = unit(y - x * x.dot(y));
        let here = Vec2::new(reference.dot(x), reference.dot(y));
        let zero = if here.len() > 1e-6 { here.y.atan2(here.x) } else { 0.0 };
        reference = x * zero.cos() + y * zero.sin();
        let sign = if r.reversed { -1.0 } else { 1.0 };
        let position = |p: Vec2| {
            let d = p - *c;
            let turns = ((d.y.atan2(d.x) - zero) * sign / std::f64::consts::TAU).rem_euclid(1.0);
            // A hair before zero is zero.
            if turns > 1.0 - 1e-9 { 0.0 } else { turns }
        };
        let n = r.flat.len();
        let start = (0..n).min_by(|a, b| position(r.flat.at(*a)).total_cmp(&position(r.flat.at(*b)))).unwrap_or(0);
        let Some(r) = rings.get_mut(i) else { continue };
        r.rotate(start);
        if round {
            r.at = r.flat.iter().map(|p| position(*p)).collect();
        } else {
            let total: f64 = (0..n).map(|k| r.flat.at(k).dist(r.flat.at((k + 1) % n))).sum();
            let mut gone = 0.0;
            r.at = (0..n)
                .map(|k| {
                    let t = gone / total;
                    gone += r.flat.at(k).dist(r.flat.at((k + 1) % n));
                    t
                })
                .collect();
        }
    }
    rings
}

/// The starting point that twists ring `i` the least against the ring before it.
fn best_start(rings: &[Ring], i: usize) -> usize {
    let (Some(a), Some(b)) = (rings.get(i - 1), rings.get(i)) else { return 0 };
    let place = |r: &Ring| {
        let p: Vec<Vec3> = r.flat.iter().map(|p| r.place(*p)).collect();
        let c = p.iter().fold(Vec3::ZERO, |s, q| s + *q) * (1.0 / p.len().max(1) as f64);
        p.into_iter().map(|q| q - c).collect::<Vec<_>>()
    };
    let (p, q) = (place(a), place(b));
    let n = p.len();
    let cost = |s: usize| (0..n).map(|k| dist3(p.at(k), q.at((k + s) % n)).powi(2)).sum::<f64>();
    let size = cost(0).max(1e-300);
    // Without a clear winner the given starting points decide.
    (0..n).map(|s| (cost(s) + if s == 0 { 0.0 } else { size * 1e-9 }, s)).min_by(|x, y| x.0.total_cmp(&y.0)).map_or(0, |x| x.1)
}

/// Positions of the corners of all sections together, for every section in turn. Corners of
/// different sections that almost coincide are joined, so no slivers appear between them; every
/// section keeps all of its own corners exactly.
fn stations(rings: &[Ring]) -> Vec<Vec<f64>> {
    let most = rings.iter().map(|r| r.at.len()).max().unwrap_or(1);
    let close = 0.1 / most.max(1) as f64;
    let mut all: Vec<(f64, usize)> = rings.iter().enumerate().flat_map(|(i, r)| r.at.iter().map(move |t| (*t, i))).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<Vec<f64>> = vec![Vec::with_capacity(all.len()); rings.len()];
    // Where the present group starts, and the last group in which each ring had a corner.
    let (mut start, mut group) = (f64::NEG_INFINITY, 0u32);
    let mut seen = vec![0u32; rings.len()];
    for (t, r) in all {
        if t - start >= close || seen.at(r) == group {
            start = t;
            group += 1;
            for o in &mut out {
                o.push(t);
            }
        }
        seen.put(r, group);
        if let Some(last) = out.get_mut(r).and_then(|o| o.last_mut()) {
            *last = t;
        }
    }
    out
}

/// Extra rings on smooth curves through the sections.
fn smooth(levels: &[Vec<Vec3>], tol: f64) -> Vec<Vec<Vec3>> {
    let m = levels.len();
    let row = |i: usize| levels.get(i).map(Vec::as_slice).unwrap_or_default();
    let n = row(0).len();
    let gap = |i: usize| (0..n).map(|k| dist3(row(i).at(k), row(i + 1).at(k))).sum::<f64>() / n.max(1) as f64;
    let gaps: Vec<f64> = (0..m - 1).map(|i| gap(i).max(1e-300)).collect();
    // Tangents of the parabola through three neighbouring sections.
    let slope = |i: usize, k: usize| (row(i + 1).at(k) - row(i).at(k)) * (1.0 / gaps.at(i));
    let tangent = |i: usize, k: usize| -> Vec3 {
        if i == 0 {
            let (a, b) = (gaps.at(0u32), gaps.at(1u32));
            slope(0, k) * (1.0 + a / (a + b)) - slope(1, k) * (a / (a + b))
        } else if i == m - 1 {
            let (a, b) = (gaps.at(m - 3), gaps.at(m - 2));
            slope(m - 2, k) * (1.0 + b / (a + b)) - slope(m - 3, k) * (b / (a + b))
        } else {
            let (a, b) = (gaps.at(i - 1), gaps.at(i));
            (slope(i - 1, k) * b + slope(i, k) * a) * (1.0 / (a + b))
        }
    };
    let mut out: Vec<Vec<Vec3>> = Vec::new();
    for i in 0..m - 1 {
        let h = gaps.at(i);
        let ends: Vec<(Vec3, Vec3, Vec3, Vec3)> =
            (0..n).map(|k| (row(i).at(k), row(i + 1).at(k), tangent(i, k) * h, tangent(i + 1, k) * h)).collect();
        // Largest second derivative of the cubics, which bounds the distance to a chord.
        let bend = ends
            .iter()
            .map(|(p, q, u, v)| {
                let d = *q - *p;
                (d * 6.0 - *u * 4.0 - *v * 2.0).len().max((d * -6.0 + *u * 2.0 + *v * 4.0).len())
            })
            .fold(0.0, f64::max);
        let steps = (bend / (8.0 * tol)).sqrt().ceil().clamp(1.0, MAX_RINGS) as u32;
        for s in 0..steps {
            let t = f64::from(s) / f64::from(steps);
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                ends.iter()
                    .map(|(p, q, u, v)| *p * (2.0 * t3 - 3.0 * t2 + 1.0) + *u * (t3 - 2.0 * t2 + t) + *q * (3.0 * t2 - 2.0 * t3) + *v * (t3 - t2))
                    .collect(),
            );
        }
    }
    out.push(row(m - 1).to_vec());
    out
}
