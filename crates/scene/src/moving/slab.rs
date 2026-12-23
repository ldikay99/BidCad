//! Moving parts as boxes that stand somewhere: what somebody on foot runs into, and what a leaf
//! hits on its way.

use bidcad_geom::{Mat4, Vec2, Vec3};

use super::{Piece, Step, chain};
use crate::SceneMesh;
use crate::build::mat;

/// The boxes around the parts of a piece, along its own sides when it is closed: that of a leaf, and
/// that of its handle, which stands out only where it is. A box around both would reach into the
/// neighbour that opens beside it.
#[derive(Clone, Debug)]
pub struct Slab {
    pub(super) steps: Vec<Step>,
    pub(super) place: Mat4,
    pub(super) boxes: Vec<(Vec3, Vec3)>,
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
        let own = |[a, n]: &[u32; 2]| {
            let run = mesh.indices.get(*a as usize..(*a as usize).saturating_add(*n as usize)).unwrap_or(&[]);
            let points = run.iter().filter_map(|i| mesh.positions.get(*i as usize)).map(|p| {
                let [x, y, z] = p.map(f64::from);
                back.apply(Vec3::new(x, y, z))
            });
            points.map(|q| (q, q)).reduce(crate::build::body::join).filter(|e| e.0.is_finite() && e.1.is_finite())
        };
        let boxes: Vec<(Vec3, Vec3)> = piece.runs.iter().filter_map(own).collect();
        (!boxes.is_empty()).then(|| Slab { steps: piece.steps.clone(), place: piece.place, boxes })
    }

    /// Where it is with these shares; `node` is the transform of the object.
    pub fn at(&self, node: &Mat4, shares: &[f64]) -> Standing {
        let m = node.mul(&self.place).mul(&chain(&self.steps, shares));
        let corner = |(lo, hi): &(Vec3, Vec3), c: usize| {
            let pick = |bit: usize, a: f64, b: f64| if c & bit == 0 { a } else { b };
            m.apply(Vec3::new(pick(1, lo.x, hi.x), pick(2, lo.y, hi.y), pick(4, lo.z, hi.z)))
        };
        let corners: Vec<Vec3> = self.boxes.iter().flat_map(|b| (0..8).map(move |c| corner(b, c))).collect();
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
    use crate::moving::Way;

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

    #[test]
    fn a_handle_is_no_wider_than_it_is() {
        // Two doors beside each other, 50 cm wide, with a handle 3 cm deep at their free ends.
        let leaf = |pin: f64, to: f64| Slab {
            steps: vec![Step::new(0, Way::Turn { pin: Vec3::new(pin, 0.0, 0.0), axis: Vec3::Z, from: 0.0, to })],
            place: Mat4::IDENTITY,
            boxes: {
                let out = to.signum();
                let along = |a: f64, b: f64, y: (f64, f64)| {
                    let (a, b) = (pin + a * out, pin + b * out);
                    (Vec3::new(a.min(b), y.0, 0.0), Vec3::new(a.max(b), y.1, 1.0))
                };
                vec![along(0.002, 0.498, (-0.02, 0.0)), along(0.45, 0.46, (0.0, 0.03))]
            },
        };
        let (one, two) = (leaf(0.5, -1.45), leaf(0.5, 1.45));
        let at = |s: &Slab, share: f64| s.at(&Mat4::IDENTITY, &[share]);
        for (a, b) in [(1.0, 1.0), (1.0, 0.0), (0.0, 1.0), (0.5, 0.5), (0.0, 0.0)] {
            assert!(!at(&one, a).meets(&at(&two, b)), "{a} {b}");
        }
        // But one does run into what stands before the other.
        assert!(at(&one, 1.0).meets(&Standing { outline: at(&one, 1.0).outline, low: 0.5, high: 0.6 }));
        assert_eq!((at(&one, 0.0).low, at(&one, 0.0).high), (0.0, 1.0));
    }
}
