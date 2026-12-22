//! Orientation and in-circle tests.
//!
//! `orient` always has the exact sign: a floating-point filter answers almost every call and the
//! rest is summed without rounding as a floating-point expansion (error-free transformations,
//! Dekker 1971, Knuth 1969). `in_circle` answers `true` only when the sign is certain, which is
//! all that edge flipping needs to terminate.

use bidcad_geom::Vec2;

/// Unit roundoff of a double.
const U: f64 = 1.110_223_024_625_156_5e-16;
const ORIENT_BOUND: f64 = (3.0 + 16.0 * U) * U;
const CIRCLE_BOUND: f64 = (10.0 + 96.0 * U) * U;

fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let bv = x - a;
    let av = x - bv;
    (x, (a - av) + (b - bv))
}

fn split(a: f64) -> (f64, f64) {
    let c = 134_217_729.0 * a;
    let hi = c - (c - a);
    (hi, a - hi)
}

fn two_product(a: f64, b: f64) -> (f64, f64) {
    let x = a * b;
    let (ah, al) = split(a);
    let (bh, bl) = split(b);
    (x, al * bl - (((x - ah * bh) - al * bh) - ah * bl))
}

/// Exact sign of the sum of the six products of the expanded determinant.
fn orient_exact(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    let products = [(a.x, b.y), (-a.x, c.y), (-c.x, b.y), (-a.y, b.x), (a.y, c.x), (c.y, b.x)];
    let mut sum = [0.0f64; 12];
    let mut len = 0;
    for (p, q) in products {
        let (hi, lo) = two_product(p, q);
        for term in [lo, hi] {
            let mut carry = term;
            for slot in sum.iter_mut().take(len) {
                let (s, e) = two_sum(carry, *slot);
                *slot = e;
                carry = s;
            }
            if let Some(slot) = sum.get_mut(len) {
                *slot = carry;
            }
            len += 1;
        }
    }
    sum.into_iter().rev().find(|v| *v != 0.0).unwrap_or(0.0)
}

/// Positive when `a`, `b`, `c` turn left, negative when they turn right, zero when they are
/// exactly on a line. The magnitude is about twice the triangle's area.
pub(crate) fn orient(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    let l = (a.x - c.x) * (b.y - c.y);
    let r = (a.y - c.y) * (b.x - c.x);
    let det = l - r;
    if det.abs() > (l.abs() + r.abs()) * ORIENT_BOUND { det } else { orient_exact(a, b, c) }
}

/// Whether `d` is certainly inside the circle through the counter-clockwise triangle `a`, `b`, `c`.
pub(crate) fn in_circle(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let (ax, ay, bx, by, cx, cy) = (a.x - d.x, a.y - d.y, b.x - d.x, b.y - d.y, c.x - d.x, c.y - d.y);
    let (bc1, bc2) = (bx * cy, cx * by);
    let (ca1, ca2) = (cx * ay, ax * cy);
    let (ab1, ab2) = (ax * by, bx * ay);
    let (al, bl, cl) = (ax * ax + ay * ay, bx * bx + by * by, cx * cx + cy * cy);
    let det = al * (bc1 - bc2) + bl * (ca1 - ca2) + cl * (ab1 - ab2);
    let size = (bc1.abs() + bc2.abs()) * al + (ca1.abs() + ca2.abs()) * bl + (ab1.abs() + ab2.abs()) * cl;
    det > size * CIRCLE_BOUND
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference with 128-bit integers for points on a fine grid.
    fn exact(a: (i64, i64), b: (i64, i64), c: (i64, i64)) -> i128 {
        let f = |v: i64| i128::from(v);
        (f(a.0) - f(c.0)) * (f(b.1) - f(c.1)) - (f(a.1) - f(c.1)) * (f(b.0) - f(c.0))
    }

    #[test]
    fn orientation_sign_is_exact_next_to_a_line() {
        // Points one unit in the last place around a long diagonal.
        let g = 2f64.powi(-40);
        let v = |p: (i64, i64)| Vec2::new(p.0 as f64 * g, p.1 as f64 * g);
        let a = (123_456_789_012_345, 98_765_432_109_876);
        let b = (a.0 + 3_000_000_019, a.1 + 1_000_000_007);
        let mut zeros = 0;
        for k in 0..40i64 {
            for dx in -2..=2 {
                for dy in -2..=2 {
                    let c = (a.0 + k * 3_000_000_019 + dx, a.1 + k * 1_000_000_007 + dy);
                    let want = exact(a, b, c).signum();
                    let got = orient(v(a), v(b), v(c));
                    assert_eq!(
                        want,
                        if got > 0.0 {
                            1
                        } else if got < 0.0 {
                            -1
                        } else {
                            0
                        }
                    );
                    zeros += i32::from(want == 0);
                }
            }
        }
        assert_eq!(zeros, 40);
    }

    #[test]
    fn circle_test_is_strict() {
        let (a, b, c) = (Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, 1.0));
        assert!(in_circle(a, b, c, Vec2::new(0.5, 0.5)));
        assert!(!in_circle(a, b, c, Vec2::new(0.0, 1.0)), "on the circle is not inside");
        assert!(!in_circle(a, b, c, Vec2::new(-0.1, 1.1)));
    }
}
