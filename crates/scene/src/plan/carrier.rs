//! The line or circle a wall runs along, with distances measured along it.

use std::f64::consts::{PI, TAU};

use bidcad_geom::{Circle, Line, Vec2, circle_circle, line_circle, line_line_infinite};

/// A straight or circular axis. Parameters are lengths along it; `left` of it is positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Carrier {
    Line {
        o: Vec2,
        d: Vec2,
    },
    /// Counter-clockwise; parameter 0 is at angle `a0`, and parameters run from -pi r to pi r.
    Arc {
        c: Vec2,
        r: f64,
        a0: f64,
    },
}

/// An angle in (-pi, pi].
pub(super) fn wrap(a: f64) -> f64 {
    let a = a.rem_euclid(TAU);
    if a > PI { a - TAU } else { a }
}

impl Carrier {
    pub fn at(&self, s: f64) -> Vec2 {
        match self {
            Carrier::Line { o, d } => *o + *d * s,
            Carrier::Arc { c, r, a0 } => Vec2::polar(*c, *r, a0 + s / r),
        }
    }
    pub fn tangent(&self, s: f64) -> Vec2 {
        match self {
            Carrier::Line { d, .. } => *d,
            Carrier::Arc { r, a0, .. } => Vec2::from_angle(a0 + s / r).perp(),
        }
    }
    pub fn param(&self, p: Vec2) -> f64 {
        match self {
            Carrier::Line { o, d } => (p - *o).dot(*d),
            Carrier::Arc { c, r, a0 } => wrap(c.angle_to(p) - a0) * r,
        }
    }
    /// Signed distance from the axis, positive on its left.
    pub fn side(&self, p: Vec2) -> f64 {
        match self {
            Carrier::Line { o, d } => d.cross(p - *o),
            Carrier::Arc { c, r, .. } => r - c.dist(p),
        }
    }
    /// The parallel axis `off` to the left, with the same parameters at the same places for a
    /// line (for an arc, the same angles).
    pub fn offset(&self, off: f64) -> Carrier {
        match self {
            Carrier::Line { o, d } => Carrier::Line { o: *o + d.perp() * off, d: *d },
            Carrier::Arc { c, r, a0 } => Carrier::Arc { c: *c, r: (r - off).max(1e-6), a0: *a0 },
        }
    }
    /// Where two axes cross, extended without end: parameters on `self` and on `o`.
    pub fn cross(&self, o: &Carrier) -> Vec<(f64, f64)> {
        let points: Vec<Vec2> = match (self, o) {
            (Carrier::Line { o: a, d: u }, Carrier::Line { o: b, d: v }) => {
                if u.cross(*v).abs() < 0.02 {
                    return Vec::new();
                }
                line_line_infinite(*a, *a + *u, *b, *b + *v).map(|(p, _, _)| p).into_iter().collect()
            }
            (Carrier::Line { o: a, d: u }, Carrier::Arc { c, r, .. }) | (Carrier::Arc { c, r, .. }, Carrier::Line { o: a, d: u }) => {
                line_circle(&Line::new(*a, *a + *u), &Circle::new(*c, *r)).into_iter().map(|(p, _)| p).collect()
            }
            (Carrier::Arc { c, r, .. }, Carrier::Arc { c: c2, r: r2, .. }) => circle_circle(&Circle::new(*c, *r), &Circle::new(*c2, *r2)),
        };
        points.into_iter().filter(|p| p.is_finite()).map(|p| (self.param(p), o.param(p))).collect()
    }
    /// Points along the axis from `a` to `b`, close enough together for polygon tests.
    pub fn trace(&self, a: f64, b: f64, out: &mut Vec<Vec2>) {
        let n = match self {
            Carrier::Line { .. } => 1,
            Carrier::Arc { r, .. } => (((b - a) / r).abs() / 0.1).ceil().clamp(1.0, 64.0) as usize,
        };
        for i in 0..=n {
            out.push(self.at(a + (b - a) * i as f64 / n as f64));
        }
    }
    /// The bulge of the piece from `a` to `b` (positive counter-clockwise).
    pub fn bulge(&self, a: f64, b: f64) -> f64 {
        match self {
            Carrier::Line { .. } => 0.0,
            Carrier::Arc { r, .. } => ((b - a) / r / 4.0).tan(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcs_measure_along_themselves_and_cross_lines() {
        let a = Carrier::Arc { c: Vec2::ZERO, r: 2.0, a0: 0.0 };
        assert!((a.param(Vec2::new(0.0, 2.0)) - PI).abs() < 1e-9);
        assert!(a.at(a.param(Vec2::new(-1.0, 1.7320508075688772))).near(Vec2::new(-1.0, 1.7320508075688772), 1e-9));
        assert!((a.side(Vec2::new(1.5, 0.0)) - 0.5).abs() < 1e-12);
        assert!(a.tangent(0.0).near(Vec2::new(0.0, 1.0), 1e-12));
        let l = Carrier::Line { o: Vec2::new(-5.0, 0.0), d: Vec2::new(1.0, 0.0) };
        let mut x: Vec<f64> = l.cross(&a).iter().map(|c| c.0).collect();
        x.sort_by(f64::total_cmp);
        assert!((x[0] - 3.0).abs() < 1e-9 && (x[1] - 7.0).abs() < 1e-9);
    }
}
