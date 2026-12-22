//! Where line segments of one plane touch and cross each other.

use bidcad_geom::Vec2;

use crate::tree::Tree;
use crate::util::{Aabb, At};
use bidcad_geom::Vec3;

pub(crate) enum Touch {
    /// Point `v` lies on the inside of segment `s`.
    On { s: u32, v: u32 },
    /// Two segments cross; `ks` and `kt` are the fractions along each.
    Cross { s: u32, t: u32, ks: f64, kt: f64 },
}

/// Distance of `p` from the line `a`-`b` and its fraction along it.
fn project(a: Vec2, b: Vec2, p: Vec2) -> (f64, f64) {
    let d = b - a;
    let l2 = d.len2();
    if l2.is_nan() || l2 <= 0.0 {
        return (f64::INFINITY, 0.0);
    }
    (d.cross(p - a).abs() / l2.sqrt(), d.dot(p - a) / l2)
}

/// Finds every point on a segment and every crossing among `segs` (pairs of point indices).
/// Points are known to be more than `tol` apart. Only pairs with at least one `fresh` segment are
/// compared. A pair that touches is not also tested for a crossing: once the segments are split
/// at the touching points, a second pass finds what is left.
pub(crate) fn touches(points: &impl Fn(u32) -> Vec2, segs: &[(u32, u32)], fresh: &[bool], tol: f64, mut found: impl FnMut(Touch)) {
    let boxes: Vec<Aabb> = segs
        .iter()
        .map(|(a, b)| {
            let (a, b) = (points(*a), points(*b));
            Aabb::of([Vec3::new(a.x, a.y, 0.0), Vec3::new(b.x, b.y, 0.0)]).grown(tol)
        })
        .collect();
    let mut test = |i: u32, j: u32| {
        if !fresh.at(i) && !fresh.at(j) {
            return;
        }
        let ((a, b), (c, d)) = (segs.at(i), segs.at(j));
        let (pa, pb, pc, pd) = (points(a), points(b), points(c), points(d));
        let mut touching = false;
        for (s, p, q, v, pv) in [(i, pa, pb, c, pc), (i, pa, pb, d, pd), (j, pc, pd, a, pa), (j, pc, pd, b, pb)] {
            let (x, y) = segs.at(s);
            if v == x || v == y {
                continue;
            }
            let (dist, k) = project(p, q, pv);
            if dist <= tol && k > 0.0 && k < 1.0 {
                touching = true;
                found(Touch::On { s, v });
            }
        }
        if touching || a == c || a == d || b == c || b == d {
            return;
        }
        let (e, f) = (pb - pa, pd - pc);
        let den = e.cross(f);
        if den == 0.0 {
            return;
        }
        let w = pc - pa;
        let (ks, kt) = (w.cross(f) / den, w.cross(e) / den);
        if ks > 0.0 && ks < 1.0 && kt > 0.0 && kt < 1.0 {
            found(Touch::Cross { s: i, t: j, ks, kt });
        }
    };
    if segs.len() <= 24 {
        for i in 0..segs.len() as u32 {
            for j in i + 1..segs.len() as u32 {
                if boxes.at(i).touches(&boxes.at(j)) {
                    test(i, j);
                }
            }
        }
    } else {
        let tree = Tree::new(&boxes, |i| i);
        tree.pairs(
            &boxes,
            |i| i,
            |i, j| {
                test(i, j);
                true
            },
        );
    }
}
