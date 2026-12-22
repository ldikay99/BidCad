//! Plan paths of straight and curved pieces, in metres: positions, side offsets and meetings.

use std::f64::consts::{PI, TAU};

use bidcad_geom::{Circle, Line, Mat3, PolyVertex, Vec2, bulge_to_arc, circle_circle, line_circle, line_line_infinite};

use super::Res;

/// Most pieces of one path.
pub(crate) const MAX_PIECES: usize = 4096;
/// Points closer than this (metres) are one point of a path.
const SAME: f64 = 1e-6;

/// A piece of a path. `station` is the distance along it from its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Curve {
    Line {
        a: Vec2,
        b: Vec2,
    },
    /// From angle `from`, turning by `sweep` (counter-clockwise when positive).
    Arc {
        c: Vec2,
        r: f64,
        from: f64,
        sweep: f64,
    },
}

impl Curve {
    pub fn len(&self) -> f64 {
        match self {
            Curve::Line { a, b } => a.dist(*b),
            Curve::Arc { r, sweep, .. } => r * sweep.abs(),
        }
    }

    /// Point at a station; before 0 and beyond the length the curve goes on.
    pub fn at(&self, s: f64) -> Vec2 {
        match self {
            Curve::Line { a, b } => *a + (*b - *a) * (s / a.dist(*b)),
            Curve::Arc { c, r, from, sweep } => Vec2::polar(*c, *r, from + s / r * sweep.signum()),
        }
    }

    pub fn dir(&self, s: f64) -> Vec2 {
        match self {
            Curve::Line { a, b } => (*b - *a) / a.dist(*b),
            Curve::Arc { r, from, sweep, .. } => {
                let t = Vec2::from_angle(from + s / r * sweep.signum()).perp();
                if *sweep < 0.0 { -t } else { t }
            }
        }
    }

    /// Station of the point of the curve closest to `p` (which may lie before 0 or beyond the end).
    pub fn station(&self, p: Vec2) -> f64 {
        match self {
            Curve::Line { a, .. } => (p - *a).dot(self.dir(0.0)),
            Curve::Arc { c, r, from, sweep } => {
                let turned = ((p - *c).angle() - from) * sweep.signum();
                // The branch that is centred on the arc.
                let middle = sweep.abs() / 2.0;
                (middle + (turned - middle + PI).rem_euclid(TAU) - PI) * r
            }
        }
    }

    /// Signed distance from the curve, positive on its left.
    pub fn lateral(&self, p: Vec2) -> f64 {
        match self {
            Curve::Line { a, .. } => self.dir(0.0).cross(p - *a),
            Curve::Arc { c, r, sweep, .. } => (r - p.dist(*c)) * sweep.signum(),
        }
    }

    /// The curve moved to its left by `d`; `None` when an arc has no room for that.
    pub fn offset(&self, d: f64) -> Option<Curve> {
        match self {
            Curve::Line { a, b } => {
                let n = self.dir(0.0).perp() * d;
                Some(Curve::Line { a: *a + n, b: *b + n })
            }
            Curve::Arc { c, r, from, sweep } => {
                let r = r - d * sweep.signum();
                (r > 1e-4).then_some(Curve::Arc { c: *c, r, from: *from, sweep: *sweep })
            }
        }
    }

    /// Point beside the curve: `d` to its left at a station.
    pub fn beside(&self, s: f64, d: f64) -> Vec2 {
        self.at(s) + self.dir(s).perp() * d
    }

    /// The places where two curves, continued without end, meet.
    pub fn crossings(&self, other: &Curve) -> Vec<Vec2> {
        let circle = |c: &Vec2, r: &f64| Circle { center: *c, radius: *r };
        let mut list: Vec<Vec2> = match (self, other) {
            (Curve::Line { a, b }, Curve::Line { a: c, b: d }) => {
                // Lines less than about half a degree apart have no usable meeting.
                if self.dir(0.0).cross(other.dir(0.0)).abs() < 0.01 {
                    return Vec::new();
                }
                line_line_infinite(*a, *b, *c, *d).map(|m| m.0).into_iter().collect()
            }
            (Curve::Line { a, b }, Curve::Arc { c, r, .. }) | (Curve::Arc { c, r, .. }, Curve::Line { a, b }) => {
                line_circle(&Line { a: *a, b: *b }, &circle(c, r)).into_iter().map(|m| m.0).collect()
            }
            (Curve::Arc { c, r, .. }, Curve::Arc { c: d, r: s, .. }) => circle_circle(&circle(c, r), &circle(d, s)),
        };
        list.retain(|p| p.is_finite());
        list
    }

    /// The crossing closest to `near`.
    pub fn meet(&self, other: &Curve, near: Vec2) -> Option<Vec2> {
        self.crossings(other).into_iter().min_by(|p, q| p.dist(near).total_cmp(&q.dist(near)))
    }

    /// Number of straight pieces that keep within `tol` of the curve moved out by `reach`.
    pub fn steps(&self, reach: f64, tol: f64) -> usize {
        match self {
            Curve::Line { .. } => 1,
            Curve::Arc { r, sweep, .. } => {
                let full = f64::from(bidcad_mesh::circle_segments(r + reach.abs(), tol));
                ((full * sweep.abs() / TAU).ceil() as usize).clamp(1, 1024)
            }
        }
    }

    /// Moved by a plan transform that keeps shapes (it may turn, scale evenly and mirror).
    pub fn transformed(&self, m: &Mat3) -> Curve {
        match self {
            Curve::Line { a, b } => Curve::Line { a: m.apply(*a), b: m.apply(*b) },
            Curve::Arc { c, r, from, sweep } => Curve::Arc {
                c: m.apply(*c),
                r: r * m.scale_factor(),
                from: m.apply_vec(Vec2::from_angle(*from)).angle(),
                sweep: if m.is_mirroring() { -sweep } else { *sweep },
            },
        }
    }
}

/// The pieces of a path given in drawing units, `k` metres each. Repeated points are dropped.
pub(crate) fn pieces(path: &[PolyVertex], closed: bool, k: f64) -> Res<Vec<Curve>> {
    if path.len() > MAX_PIECES {
        return Err(format!("The path has more than {MAX_PIECES} points."));
    }
    if !path.iter().all(|v| bidcad_geom::in_range(v.p.x) && bidcad_geom::in_range(v.p.y) && v.bulge.is_finite()) {
        return Err("The path has points that are not finite or too far away.".into());
    }
    let n = path.len();
    let mut out = Vec::with_capacity(n);
    let mut start: Option<PolyVertex> = None;
    for i in 0..if closed { n + 1 } else { n } {
        let Some(v) = path.get(i % n.max(1)) else { break };
        let v = PolyVertex { p: v.p * k, ..*v };
        let Some(s) = start else {
            start = Some(v);
            continue;
        };
        if s.p.dist(v.p) < SAME {
            // The later vertex says how the path goes on.
            start = Some(PolyVertex { p: s.p, ..v });
            continue;
        }
        out.push(match bulge_to_arc(s.p, v.p, s.bulge) {
            Some((arc, ccw)) if bidcad_geom::in_range(arc.radius) => {
                let sweep = 4.0 * s.bulge.abs().atan();
                Curve::Arc { c: arc.center, r: arc.radius, from: arc.center.angle_to(s.p), sweep: if ccw { sweep } else { -sweep } }
            }
            _ => Curve::Line { a: s.p, b: v.p },
        });
        start = Some(v);
    }
    if out.is_empty() { Err("The path needs at least two different points.".into()) } else { Ok(out) }
}

/// A length that must be a positive number; the result is in metres.
pub(crate) fn length(v: f64, k: f64, what: &str) -> Res<f64> {
    let m = v * k;
    if v.is_finite() && m > 1e-6 && m <= 1e7 { Ok(m) } else { Err(format!("The {what} must be a positive number.")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc() -> Curve {
        // Half circle from (1, 0) over (0, 1) to (-1, 0).
        pieces(&[PolyVertex::with_bulge(Vec2::X, 1.0), PolyVertex::new(-Vec2::X)], false, 1.0).unwrap()[0]
    }

    #[test]
    fn stations_and_sides_of_an_arc() {
        let c = arc();
        assert!((c.len() - PI).abs() < 1e-12);
        assert!(c.at(PI / 2.0).dist(Vec2::Y) < 1e-12 && c.dir(PI / 2.0).dist(-Vec2::X) < 1e-12);
        assert!((c.station(Vec2::new(0.0, 3.0)) - PI / 2.0).abs() < 1e-12);
        assert!((c.station(Vec2::new(1.0, -0.1)) + 0.1f64.atan()).abs() < 1e-9, "just before the start");
        assert!((c.lateral(Vec2::new(0.0, 0.4)) - 0.6).abs() < 1e-12, "the centre is on the left");
        let back = c.transformed(&Mat3::mirror(Vec2::ZERO, Vec2::X));
        assert!(back.at(PI / 2.0).dist(-Vec2::Y) < 1e-12 && back.lateral(Vec2::ZERO) < 0.0);
        assert!(c.offset(1.5).is_none());
    }

    #[test]
    fn repeated_points_are_one() {
        let p = |x: f64, y: f64| PolyVertex::new(Vec2::new(x, y));
        assert_eq!(pieces(&[p(0., 0.), p(0., 0.), p(1000., 0.), p(1000., 0.)], false, 0.001).unwrap().len(), 1);
        assert_eq!(pieces(&[p(0., 0.), p(1., 0.), p(1., 1.), p(0., 0.)], true, 1.0).unwrap().len(), 3);
        assert!(pieces(&[p(0., 0.)], true, 1.0).is_err() && pieces(&[], false, 1.0).is_err());
        assert!(pieces(&[p(f64::NAN, 0.), p(1., 0.)], false, 1.0).is_err());
    }
}
