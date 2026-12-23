//! Moving parts as boxes that stand somewhere: what somebody on foot runs into, and what a leaf
//! hits on its way.

use bidcad_geom::{Mat4, Vec2, Vec3};

use super::{Piece, Step, chain};
use crate::SceneMesh;
use crate::build::mat;

/// The box around a piece, along its own sides when it is closed.
#[derive(Clone, Debug)]
pub struct Slab {
    steps: Vec<Step>,
    place: Mat4,
    lo: Vec3,
    hi: Vec3,
}

/// Where a slab stands: its outline from above, and its heights.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    /// Counter-clockwise, convex.
    pub outline: Vec<Vec2>,
    pub low: f64,
    pub high: f64,
}

/// The convex outline of a few points, counter-clockwise.
fn around(mut p: Vec<Vec2>) -> Vec<Vec2> {
    p.retain(|q| q.is_finite());
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup_by(|a, b| a.dist(*b) < 1e-9);
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut out: Vec<Vec2> = Vec::new();
        for q in points {
            while let [.., a, b] = out.as_slice()
                && (*b - *a).cross(q - *b) <= 0.0
            {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        out
    };
    let mut out = half(&mut p.iter().copied());
    out.extend(half(&mut p.iter().rev().copied()));
    out
}

impl Slab {
    /// `None` when the piece has nothing to see.
    pub fn of(mesh: &SceneMesh, piece: &Piece) -> Option<Slab> {
        let back = mat::inverse(&chain(&piece.steps, &mesh.drawn()))?.mul(&mat::inverse(&piece.place)?);
        let mut ends: Option<(Vec3, Vec3)> = None;
        for [a, n] in &piece.runs {
            let run = mesh.indices.get(*a as usize..(*a as usize).saturating_add(*n as usize)).unwrap_or(&[]);
            for i in run {
                let Some([x, y, z]) = mesh.positions.get(*i as usize).map(|p| p.map(f64::from)) else { continue };
                let q = back.apply(Vec3::new(x, y, z));
                ends = Some(ends.map_or((q, q), |e| crate::build::body::join(e, (q, q))));
            }
        }
        let (lo, hi) = ends.filter(|e| e.0.is_finite() && e.1.is_finite())?;
        Some(Slab { steps: piece.steps.clone(), place: piece.place, lo, hi })
    }

    /// Where it is with these shares; `node` is the transform of the object.
    pub fn at(&self, node: &Mat4, shares: &[f64]) -> Standing {
        let m = node.mul(&self.place).mul(&chain(&self.steps, shares));
        let (lo, hi) = (self.lo, self.hi);
        let corners: Vec<Vec3> = (0..8)
            .map(|c| {
                let pick = |bit: usize, a: f64, b: f64| if c & bit == 0 { a } else { b };
                m.apply(Vec3::new(pick(1, lo.x, hi.x), pick(2, lo.y, hi.y), pick(4, lo.z, hi.z)))
            })
            .collect();
        let (low, high) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.z), b.max(p.z)));
        Standing { outline: around(corners.iter().map(|p| p.xy()).collect()), low, high }
    }
}

impl Standing {
    /// Whether it is between these heights.
    pub fn between(&self, low: f64, high: f64) -> bool {
        self.low < high && self.high > low
    }

    /// The way out for a round thing of radius `r` at `p` that touches it: `None` when it does not.
    pub fn push(&self, p: Vec2, r: f64) -> Option<Vec2> {
        let n = self.outline.len();
        if n < 3 {
            return None;
        }
        let (mut inside, mut near, mut least) = (true, (f64::INFINITY, Vec2::ZERO), (f64::NEG_INFINITY, Vec2::ZERO));
        for (a, b) in self.outline.iter().zip(self.outline.iter().cycle().skip(1)) {
            let d = *b - *a;
            let out = -d.perp().normalized();
            let off = (p - *a).dot(out);
            if off > 0.0 {
                inside = false;
            }
            if off > least.0 {
                least = (off, out);
            }
            let t = ((p - *a).dot(d) / d.dot(d).max(1e-18)).clamp(0.0, 1.0);
            let q = *a + d * t;
            if q.dist(p) < near.0 {
                near = (q.dist(p), q);
            }
        }
        if inside {
            return Some(least.1 * (r - least.0));
        }
        let away = p - near.1;
        (near.0 < r).then(|| away.normalized() * (r - near.0))
    }

    /// Whether two of them share room, but for a hair.
    pub fn meets(&self, o: &Standing) -> bool {
        const HAIR: f64 = 0.004;
        let apart = |a: &[Vec2], b: &[Vec2]| {
            a.iter().zip(a.iter().cycle().skip(1)).any(|(p, q)| {
                let out = -(*q - *p).perp().normalized();
                b.iter().all(|c| (*c - *p).dot(out) > -HAIR)
            })
        };
        self.between(o.low + HAIR, o.high - HAIR)
            && self.outline.len() > 2
            && o.outline.len() > 2
            && !apart(&self.outline, &o.outline)
            && !apart(&o.outline, &self.outline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Standing {
        let v = Vec2::new;
        Standing { outline: around(vec![v(0.0, 0.0), v(1.0, 1.0), v(1.0, 0.0), v(0.0, 1.0), v(0.5, 0.5)]), low: 0.0, high: 2.0 }
    }

    #[test]
    fn a_person_is_pushed_out_the_nearest_way() {
        let (s, v) = (square(), Vec2::new);
        assert_eq!(s.outline, [v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)]);
        let to = |x: f64, y: f64| s.push(v(x, y), 0.3).map(|d| v(x, y) + d);
        assert_eq!(to(2.0, 0.5), None);
        assert!(to(1.1, 0.5).unwrap().dist(v(1.3, 0.5)) < 1e-9);
        assert!(to(0.9, 0.5).unwrap().dist(v(1.3, 0.5)) < 1e-9);
        // Round the corner.
        assert!((to(1.1, 1.1).unwrap().dist(v(1.0, 1.0)) - 0.3).abs() < 1e-9);
    }

    #[test]
    fn neighbours_that_only_touch_do_not_meet() {
        let s = square();
        let moved = |x: f64| Standing { outline: s.outline.iter().map(|p| *p + Vec2::new(x, 0.0)).collect(), ..s.clone() };
        assert!(s.meets(&moved(0.9)) && !s.meets(&moved(1.0)) && !s.meets(&moved(1.5)));
        assert!(!s.meets(&Standing { low: 2.0, high: 3.0, ..moved(0.5) }));
    }
}
