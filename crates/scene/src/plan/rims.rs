//! How the outer walls and the slab above them meet: the walls run up past the slab's edge in one
//! piece, to its top or to the top of a parapet, and the slab lies between them.

use std::collections::BTreeMap;

use bidcad_geom::{PolyVertex, Vec2, shoelace};

use super::{
    carrier::Carrier,
    poly,
    walls::{Path, Wall},
};

/// Outline and wall face are the same within this distance, metres.
const SAME: f64 = 0.006;
/// Edges up to this length may be ends of walls or steps between walls of different thickness.
const STEP: f64 = 0.6;
/// A rest of a wall shorter than this goes with the piece beside it.
const REST: f64 = 0.06;

pub(super) struct Rim {
    /// By wall: the stretches along its axis that rise.
    raised: BTreeMap<usize, Vec<(f64, f64)>>,
    /// How far each edge of the outline stands back to leave room for them.
    back: Vec<f64>,
}

impl Rim {
    /// `outline` is the edge of the slab over `paths`. `None` when some of it has no wall under
    /// it that could rise.
    pub fn new(outline: &[Vec2], walls: &[Wall], paths: &[&Path]) -> Option<Rim> {
        let mut raised: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
        for p in paths {
            let own: Vec<(usize, &Wall)> = p.walls.iter().filter_map(|i| Some((*i, walls.get(*i)?))).collect();
            let found: Vec<Vec<(f64, f64)>> = own.iter().map(|(_, w)| stretches(outline, w)).collect();
            if let ([(i, w)], [s]) = (own.as_slice(), found.as_slice())
                && matches!(w.c, Carrier::Line { .. })
            {
                let s: Vec<(f64, f64)> = join(s.iter().map(|s| to_corners(*s, *i, w, walls)).collect());
                if !s.is_empty() {
                    raised.insert(*i, s);
                }
                continue;
            }
            // Walls with mitred corners, and round ones, rise together or not at all.
            let whole = |w: &Wall, s: &[(f64, f64)]| s.iter().map(|s| s.1 - s.0).sum::<f64>() > 0.85 * (w.solid[1] - w.solid[0]).abs() - w.t;
            if own.iter().zip(&found).all(|((_, w), s)| whole(w, s)) {
                raised.extend(own.iter().map(|(i, w)| (*i, vec![(w.solid[0].min(w.solid[1]) - 1.0, w.solid[0].max(w.solid[1]) + 1.0)])));
            } else if found.iter().any(|s| !s.is_empty()) {
                return None;
            }
        }
        let mut back = Vec::with_capacity(outline.len());
        for (a, b) in poly::edges(outline) {
            let len = a.dist(b);
            let best = raised
                .iter()
                .filter_map(|(i, on)| {
                    let w = walls.get(*i)?;
                    let (lo, hi) = shared(a, b, w)?;
                    let l: f64 = on.iter().map(|s| (s.1.min(hi) - s.0.max(lo)).max(0.0)).sum();
                    Some((l, w.t))
                })
                .collect::<Vec<_>>();
            // The ends of the walls around the corner stand on this edge too.
            let widest = best.iter().map(|b| b.1).fold(0.3, f64::max);
            let covered: f64 = best.iter().map(|b| b.0).sum();
            if len > STEP && covered < len - 2.0 * widest - 0.05 {
                return None;
            }
            back.push(best.into_iter().filter(|b| b.0 > 0.02).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |b| b.1));
        }
        (!raised.is_empty()).then_some(Rim { raised, back })
    }

    /// The outline moved inwards: by `share` of the walls' thickness, and `more`.
    pub fn inset(&self, outline: &[Vec2], share: f64, more: f64) -> Option<Vec<Vec2>> {
        let by: Vec<f64> = self.back.iter().map(|b| b * share + if *b > 0.0 { more } else { 0.0 }).collect();
        inset(outline, &by)
    }

    /// Thickest of the walls that rise.
    pub fn widest(&self) -> f64 {
        self.back.iter().copied().fold(0.0, f64::max)
    }

    /// Divide a path into pieces, and tell which of them rise.
    pub fn pieces(&self, p: &Path, walls: &[Wall]) -> Vec<(Path, bool)> {
        let ([i], Some(w)) = (p.walls.as_slice(), p.walls.first().and_then(|i| walls.get(*i))) else {
            return vec![(p.clone(), p.walls.first().is_some_and(|i| self.raised.contains_key(i)))];
        };
        let Some(up) = self.raised.get(i) else { return vec![(p.clone(), false)] };
        if !matches!(w.c, Carrier::Line { .. }) {
            return vec![(p.clone(), true)];
        }
        let (lo, hi) = (w.solid[0].min(w.solid[1]), w.solid[0].max(w.solid[1]));
        let mut out = Vec::new();
        let mut at = lo;
        for (a, b) in up {
            let (a, b) = (if *a - lo < REST { lo } else { a.max(at) }, if hi - *b < REST { hi } else { b.min(hi) });
            if a > at {
                out.push((at, a, false));
            }
            if b > a {
                out.push((a, b, true));
                at = b;
            }
        }
        if hi > at {
            out.push((at, hi, false));
        }
        // A doorway is never cut in two.
        for k in 1..out.len() {
            let cut = out.get(k).map_or(0.0, |x| x.0);
            let over = w.opens.iter().find(|o| o.s0.min(o.s1) < cut && o.s0.max(o.s1) > cut);
            if let Some(o) = over {
                let up = out.get(k).is_some_and(|x| x.2);
                let to = if up { o.s0.min(o.s1) } else { o.s0.max(o.s1) };
                if let Some(x) = out.get_mut(k) {
                    x.0 = to;
                }
                if let Some(x) = k.checked_sub(1).and_then(|k| out.get_mut(k)) {
                    x.1 = to;
                }
            }
        }
        let kept: Vec<(f64, f64, bool)> = out.into_iter().filter(|(a, b, _)| b - a > 1e-6).collect();
        let ranges: Vec<(f64, f64)> = kept.iter().map(|x| (x.0, x.1)).collect();
        divide(p, w, &ranges).into_iter().filter_map(|(k, q)| Some((q, kept.get(k)?.2))).collect()
    }

    /// Whether a wall rises at a place along it.
    pub fn rises(&self, wall: usize, s: f64) -> bool {
        self.raised.get(&wall).is_some_and(|l| l.iter().any(|(a, b)| s > *a && s < *b))
    }
}

/// The pieces of a straight path between places along its wall, each with its openings. The
/// answer says which range each one is.
pub(super) fn divide(p: &Path, w: &Wall, ranges: &[(f64, f64)]) -> Vec<(usize, Path)> {
    let lo = w.solid[0].min(w.solid[1]);
    let first = p.verts.first().map_or(lo, |v| w.c.param(v.p));
    let backwards = p.verts.last().is_some_and(|v| w.c.param(v.p) < first);
    ranges
        .iter()
        .enumerate()
        .filter(|(_, (a, b))| b - a > 1e-6)
        .map(|(k, (a, b))| {
            let (from, to) = if backwards { (*b, *a) } else { (*a, *b) };
            let mut q = Path { verts: vec![PolyVertex::new(w.c.at(from)), PolyVertex::new(w.c.at(to))], opens: Vec::new(), ..p.clone() };
            let before = (from - first).abs();
            for o in &p.opens {
                let mid = (o.from + o.to) / 2.0 - before;
                if mid > 0.0 && mid < b - a {
                    let mut o = *o;
                    (o.from, o.to) = ((o.from - before).max(0.0), (o.to - before).min(b - a));
                    q.opens.push(o);
                }
            }
            (k, q)
        })
        .collect()
}

/// The part of the edge `a`-`b` that lies on a face of the wall, along the wall's axis.
fn shared(a: Vec2, b: Vec2, w: &Wall) -> Option<(f64, f64)> {
    let on = |p: Vec2| (w.c.side(p).abs() - w.t / 2.0).abs() < SAME;
    if a.dist(b) < 1e-9 || !on(a) || !on(b) || w.c.side(a) * w.c.side(b) < 0.0 {
        return None;
    }
    let (p, q) = (w.c.param(a), w.c.param(b));
    let (lo, hi) = (p.min(q), p.max(q));
    // The long way round a circle is not meant.
    if let Carrier::Arc { r, .. } = w.c
        && hi - lo > std::f64::consts::PI * r
    {
        return None;
    }
    let (s0, s1) = (w.solid[0].min(w.solid[1]), w.solid[0].max(w.solid[1]));
    (hi.min(s1) - lo.max(s0) > 0.01).then_some((lo.max(s0), hi.min(s1)))
}

/// Where the outline runs along a face of the wall.
fn stretches(outline: &[Vec2], w: &Wall) -> Vec<(f64, f64)> {
    join(poly::edges(outline).filter_map(|(a, b)| shared(a, b, w)).collect())
}

fn join(mut list: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for s in list {
        match out.last_mut() {
            Some(l) if s.0 <= l.1 + REST => l.1 = l.1.max(s.1),
            _ => out.push(s),
        }
    }
    out
}

/// Let a stretch end where the wall across it ends, so that the corner between them is filled.
fn to_corners((mut a, mut b): (f64, f64), own: usize, w: &Wall, walls: &[Wall]) -> (f64, f64) {
    for (_, q) in walls.iter().enumerate().filter(|(i, _)| *i != own) {
        for (s, t) in w.c.cross(&q.c) {
            let (lo, hi) = (q.solid[0].min(q.solid[1]), q.solid[0].max(q.solid[1]));
            if t < lo - w.t || t > hi + w.t {
                continue;
            }
            let half = q.t / 2.0;
            if (s + half - a).abs() < SAME * 2.0 {
                a = s - half;
            }
            if (s - half - b).abs() < SAME * 2.0 {
                b = s + half;
            }
        }
    }
    (a, b)
}

/// A closed outline with each edge moved inwards by its own distance. `None` if nothing sensible
/// is left.
pub(super) fn inset(q: &[Vec2], by: &[f64]) -> Option<Vec<Vec2>> {
    shift(q, by).filter(|out| poly::area(out) <= poly::area(q) * (1.0 + 1e-9))
}

/// [`inset`] whose edges may also move outwards.
pub(super) fn shift(q: &[Vec2], by: &[f64]) -> Option<Vec<Vec2>> {
    let sign = if shoelace(q) > 0.0 { 1.0 } else { -1.0 };
    // Edges without a length have no direction.
    let sides: Vec<(Vec2, Vec2, f64)> =
        poly::edges(q).zip(by).filter(|((a, b), _)| a.dist(*b) > 1e-9).map(|((a, b), d)| (a, (b - a).normalized(), d * sign)).collect();
    let n = sides.len();
    let mut out: Vec<Vec2> = Vec::with_capacity(n + 4);
    for i in 0..n {
        let (Some((_, u, du)), Some((p, v, dv))) = (sides.get((i + n - 1) % n), sides.get(i)) else { continue };
        let turn = u.cross(*v);
        if turn.abs() < 1e-3 {
            out.push(*p + u.perp() * *du);
            if (du - dv).abs() > 1e-6 {
                out.push(*p + v.perp() * *dv);
            }
        } else {
            // On both moved lines.
            out.push(*p + (*u * *dv - *v * *du) * (-1.0 / turn));
        }
    }
    let kept = shoelace(&out) * sign;
    (out.len() > 2 && out.iter().all(|p| p.is_finite()) && kept > 0.3 * poly::area(q)).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    #[test]
    fn every_edge_moves_by_its_own_distance() {
        let q = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 4.0), v(6.0, 4.0), v(6.0, 8.0), v(0.0, 8.0)];
        for turn in [false, true] {
            let mut q = q.to_vec();
            let mut by = vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
            if turn {
                q.reverse();
                // The edges now start at their old ends.
                by = vec![0.5, 0.4, 0.3, 0.2, 0.1, 0.6];
            }
            let r = inset(&q, &by).unwrap();
            let want = [v(0.6, 0.1), v(9.8, 0.1), v(9.8, 3.7), v(5.6, 3.7), v(5.6, 7.5), v(0.6, 7.5)];
            assert!(want.iter().all(|w| r.iter().any(|p| p.near(*w, 1e-9))), "{turn} {r:?}");
        }
        // A step where the thickness changes along a straight side.
        let r = inset(&[v(0.0, 0.0), v(5.0, 0.0), v(10.0, 0.0), v(10.0, 5.0), v(0.0, 5.0)], &[0.1, 0.3, 0.1, 0.1, 0.1]).unwrap();
        assert!(r.iter().any(|p| p.near(v(5.0, 0.1), 1e-9)) && r.iter().any(|p| p.near(v(5.0, 0.3), 1e-9)));
        assert!(inset(&q, &[3.0; 6]).is_none());
        assert!(inset(&[], &[]).is_none() && inset(&[v(f64::NAN, 0.0); 4], &[0.1; 4]).is_none());
    }
}
