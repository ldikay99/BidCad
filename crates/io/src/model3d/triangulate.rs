//! Flat polygons of mesh files split into triangles.

use bidcad_geom::{Vec2, Vec3};

/// Longest outline cut ear by ear; longer ones are fanned.
const MAX_EARS: usize = 1024;
/// Point tests one file may cost before its remaining polygons are fanned.
const MAX_WORK: u64 = 2_000_000_000;

/// Splits the polygons of one file, with a limit on the total work.
pub(crate) struct Triangulator {
    work: u64,
}

impl Default for Triangulator {
    fn default() -> Self {
        Triangulator { work: MAX_WORK }
    }
}

impl Triangulator {
    /// Triangles (as positions in `poly`) covering a simple polygon, with its winding. Convex
    /// outlines are fanned from their first corner, others lose one ear at a time.
    pub(crate) fn split(&mut self, poly: &[Vec3], mut emit: impl FnMut([usize; 3])) {
        let n = poly.len();
        if n < 3 {
            return;
        }
        let fan = |emit: &mut dyn FnMut([usize; 3])| (1..n - 1).for_each(|i| emit([0, i, i + 1]));
        if n == 3 || n > MAX_EARS {
            return fan(&mut emit);
        }
        let Some(flat) = flatten(poly) else { return fan(&mut emit) };
        let turn = |a: usize, b: usize, c: usize| match (flat.get(a), flat.get(b), flat.get(c)) {
            (Some(a), Some(b), Some(c)) => (*b - *a).cross(*c - *b),
            _ => 0.0,
        };
        if (0..n).all(|i| turn(i, (i + 1) % n, (i + 2) % n) >= 0.0) {
            return fan(&mut emit);
        }
        let mut left: Vec<usize> = (0..n).collect();
        while left.len() > 3 && self.work > 0 {
            let m = left.len();
            let at = |i: usize| left.get(i % m).copied().unwrap_or(0);
            let ear = (0..m).find(|&i| {
                let (a, b, c) = (at(i), at(i + 1), at(i + 2));
                if turn(a, b, c) <= 0.0 {
                    return false;
                }
                self.work = self.work.saturating_sub(m as u64);
                !left.iter().any(|&p| {
                    // Corners that touch the ear's own are allowed (holes joined by a bridge).
                    let same = |q: usize| flat.get(p) == flat.get(q);
                    !(same(a) || same(b) || same(c)) && turn(a, b, p) >= 0.0 && turn(b, c, p) >= 0.0 && turn(c, a, p) >= 0.0
                })
            });
            // A self-crossing outline can run out of ears: give up a corner that adds nothing, or
            // the first one.
            let i = ear.or_else(|| (0..m).find(|&i| turn(at(i), at(i + 1), at(i + 2)) == 0.0)).unwrap_or(0);
            if ear.is_some() {
                emit([at(i), at(i + 1), at(i + 2)]);
            }
            left.remove((i + 1) % m);
        }
        let first = left.first().copied().unwrap_or(0);
        for w in left.get(1..).unwrap_or(&[]).windows(2) {
            if let [b, c] = w {
                emit([first, *b, *c]);
            }
        }
    }
}

/// The polygon seen along its normal, counter-clockwise; `None` when it has no area.
fn flatten(poly: &[Vec3]) -> Option<Vec<Vec2>> {
    let o = *poly.first()?;
    let mut n = Vec3::ZERO;
    for w in poly.windows(2) {
        if let [a, b] = w {
            n = n + (*a - o).cross(*b - o);
        }
    }
    let n = Some(n.len()).filter(|l| l.is_finite() && *l > 0.0).map(|l| n * (1.0 / l))?;
    // Drop the axis the polygon faces most.
    let (ax, ay, az) = (n.x.abs(), n.y.abs(), n.z.abs());
    let pick = |p: Vec3| {
        if az >= ax && az >= ay {
            Vec2::new(p.x, p.y * n.z.signum())
        } else if ax >= ay {
            Vec2::new(p.y, p.z * n.x.signum())
        } else {
            Vec2::new(p.z, p.x * n.y.signum())
        }
    };
    Some(poly.iter().map(|p| pick(*p - o)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(poly: &[Vec3], t: &mut Triangulator) -> (usize, Vec3) {
        let (mut n, mut sum) = (0, Vec3::ZERO);
        t.split(poly, |[a, b, c]| {
            n += 1;
            let v = (poly[b] - poly[a]).cross(poly[c] - poly[a]) * 0.5;
            assert!(v.dot(Vec3::new(0.0, 0.6, 0.8)) >= -1e-9, "turned over");
            sum = sum + v;
        });
        (n, sum)
    }

    /// A plan outline standing on a slope.
    fn on_slope(p: &[(f64, f64)]) -> Vec<Vec3> {
        p.iter().map(|(x, y)| Vec3::new(*x, *y * 0.8, -*y * 0.6)).collect()
    }

    #[test]
    fn concave_outlines_keep_their_area() {
        let l = on_slope(&[(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (1.0, 1.0), (1.0, 3.0), (0.0, 3.0)]);
        let (n, a) = area(&l, &mut Triangulator::default());
        assert_eq!(n, 4);
        assert!((a.len() - 6.0).abs() < 1e-9, "{a:?}");
        // Starting at the inner corner, where a fan would spill out.
        let c = on_slope(&[(2.0, 1.0), (0.0, 3.0), (0.0, 0.0), (4.0, 0.0), (4.0, 3.0)]);
        let (n, a) = area(&c, &mut Triangulator::default());
        assert_eq!(n, 3);
        assert!((a.len() - 8.0).abs() < 1e-9, "{a:?}");
    }

    #[test]
    fn hostile_outlines_end() {
        let mut t = Triangulator { work: 5_000 };
        let star: Vec<Vec3> = (0..900).map(|i| Vec3::new((i as f64 * 2.4).cos(), (i as f64 * 2.4).sin(), 0.0)).collect();
        let mut n = 0;
        t.split(&star, |_| n += 1);
        assert!(n <= 898);
        for p in
            [vec![], vec![Vec3::ZERO; 2], vec![Vec3::ZERO; 9], vec![Vec3::new(f64::NAN, 1e308, 0.0); 9], vec![Vec3::new(1e308, -1e308, 1e308); 5]]
        {
            t.split(&p, |_| {});
        }
    }
}
