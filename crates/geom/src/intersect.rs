use crate::{Arc, Circle, EPS, Line, Segment, Vec2};

/// Intersection of two infinite lines through (a1,a2) and (b1,b2), with parameters on each.
pub fn line_line_infinite(a1: Vec2, a2: Vec2, b1: Vec2, b2: Vec2) -> Option<(Vec2, f64, f64)> {
    let r = a2 - a1;
    let s = b2 - b1;
    let den = r.cross(s);
    if den.abs() < 1e-14 * (r.len() * s.len()).max(1e-300) {
        return None;
    }
    let t = (b1 - a1).cross(s) / den;
    let u = (b1 - a1).cross(r) / den;
    Some((a1 + r * t, t, u))
}

/// Intersection of two finite segments.
pub fn line_line(a: &Line, b: &Line) -> Option<Vec2> {
    let (p, t, u) = line_line_infinite(a.a, a.b, b.a, b.b)?;
    let tol = 1e-9;
    ((-tol..=1.0 + tol).contains(&t) && (-tol..=1.0 + tol).contains(&u)).then_some(p)
}

/// Intersections of the infinite line through `l` with a circle. Returns points with line params.
pub fn line_circle(l: &Line, c: &Circle) -> Vec<(Vec2, f64)> {
    let d = l.b - l.a;
    let f = l.a - c.center;
    let a = d.dot(d);
    if !(a >= EPS * EPS && a.is_finite() && c.radius.is_finite() && f.is_finite()) {
        return Vec::new();
    }
    // The quadratic discriminant subtracts two O(length^4) numbers. For a
    // long construction line nearly tangent to a small circle, that loses the
    // gap entirely and reports a false intersection. Measure from the closest
    // point on the infinite line instead.
    let t = -f.dot(d) / a;
    let nearest = f + d * t;
    let delta = c.radius * c.radius - nearest.len2();
    let tolerance = 1e-12 * c.radius * c.radius;
    if !delta.is_finite() || delta < -tolerance {
        return Vec::new();
    }
    let foot = c.center + nearest;
    if delta <= tolerance {
        return vec![(foot, t)];
    }
    let offset = (delta / a).sqrt();
    let (t1, t2) = (t - offset, t + offset);
    let step = d * offset;
    // Construct the intersections around the foot, not from a tiny change
    // to t on a very long line (which loses the small distance again).
    vec![(foot - step, t1), (foot + step, t2)]
}

/// Intersections of two full circles.
pub fn circle_circle(c1: &Circle, c2: &Circle) -> Vec<Vec2> {
    let delta = c2.center - c1.center;
    let d = delta.len();
    let (r1, r2) = (c1.radius, c2.radius);
    if !(d.is_finite() && r1.is_finite() && r2.is_finite()) || d == 0.0 || r1 < 0.0 || r2 < 0.0 {
        return Vec::new();
    }

    // Work at the scale of the two circles: fixed absolute tolerances classify
    // small secants as tangencies, and raw radius squares overflow on large drawings.
    let scale = d.max(r1).max(r2);
    let (ds, r1s, r2s) = (d / scale, r1 / scale, r2 / scale);
    if ds > r1s + r2s || ds < (r1s - r2s).abs() {
        return Vec::new();
    }
    let a = ((r1s - r2s) * (r1s + r2s) + ds * ds) / (2.0 * ds);
    let h2 = (r1s - a) * (r1s + a);
    if h2 < -1e-12 {
        return Vec::new();
    }
    let dir = delta / d;
    let p = c1.center + dir * (a * scale);
    if !p.is_finite() {
        return Vec::new();
    }
    if h2 <= 1e-12 {
        return vec![p];
    }
    let step = dir.perp() * (h2.sqrt() * scale);
    let (p1, p2) = (p + step, p - step);
    if !p1.is_finite() || !p2.is_finite() {
        return Vec::new();
    }
    vec![p1, p2]
}

fn on_arc(a: &Arc, p: Vec2) -> bool {
    a.contains_angle(a.center.angle_to(p))
}

/// Intersections between two segments (finite).
pub fn intersect_segments(s1: &Segment, s2: &Segment) -> Vec<Vec2> {
    intersect_segments_ext(s1, s2, false)
}

/// Intersections; with `extend` true, lines are infinite and arcs are full circles
/// (used by TRIM/EXTEND edge mode and apparent intersections).
pub fn intersect_segments_ext(s1: &Segment, s2: &Segment, extend: bool) -> Vec<Vec2> {
    let tol = 1e-9;
    match (s1, s2) {
        (Segment::Line(a), Segment::Line(b)) => {
            if extend {
                line_line_infinite(a.a, a.b, b.a, b.b).map(|x| vec![x.0]).unwrap_or_default()
            } else {
                line_line(a, b).into_iter().collect()
            }
        }
        (Segment::Line(l), Segment::Arc { arc, .. }) | (Segment::Arc { arc, .. }, Segment::Line(l)) => {
            line_circle(l, &Circle::new(arc.center, arc.radius))
                .into_iter()
                .filter(|(p, t)| extend || ((-tol..=1.0 + tol).contains(t) && on_arc(arc, *p)))
                .map(|(p, _)| p)
                .collect()
        }
        (Segment::Arc { arc: a, .. }, Segment::Arc { arc: b, .. }) => {
            circle_circle(&Circle::new(a.center, a.radius), &Circle::new(b.center, b.radius))
                .into_iter()
                .filter(|p| extend || (on_arc(a, *p) && on_arc(b, *p)))
                .collect()
        }
    }
}

pub use intersect_segments_ext as intersect_ext;

/// Sign of an orientation value: `0` within `tol` (collinear for this purpose).
fn side(o: f64, tol: f64) -> i8 {
    if o > tol {
        1
    } else if o < -tol {
        -1
    } else {
        0
    }
}

/// Whether the closed segments `a1`–`a2` and `b1`–`b2` share a point (crossing, touching at an
/// end, or overlapping when collinear). A zero-length segment is a point. Non-finite input
/// touches nothing.
///
/// Orientation predicates (signs of cross products) after a bounding-box rejection, with a
/// tolerance of 1e-12 of the squared total length: inside overlapping boxes every distance is
/// bounded by the two lengths, so near-collinear configurations count as touching instead of
/// flipping sign with rounding.
pub fn segments_touch(a1: Vec2, a2: Vec2, b1: Vec2, b2: Vec2) -> bool {
    if !(a1.is_finite() && a2.is_finite() && b1.is_finite() && b2.is_finite()) {
        return false;
    }
    let (da, db) = (a2 - a1, b2 - b1);
    let size = da.len() + db.len();
    let pad = size * 1e-12;
    let (amin, amax) = (a1.min(a2), a1.max(a2));
    let (bmin, bmax) = (b1.min(b2), b1.max(b2));
    if amin.x > bmax.x + pad || bmin.x > amax.x + pad || amin.y > bmax.y + pad || bmin.y > amax.y + pad {
        return false;
    }
    let tol = (size * size * 1e-12).max(f64::MIN_POSITIVE);
    let (s1, s2) = (side(da.cross(b1 - a1), tol), side(da.cross(b2 - a1), tol));
    let (s3, s4) = (side(db.cross(a1 - b1), tol), side(db.cross(a2 - b1), tol));
    // Both ends of one segment strictly on one side of the other: apart. Otherwise they cross,
    // touch, or are collinear with overlapping boxes (for collinear segments: overlapping
    // intervals).
    s1 * s2 <= 0 && s3 * s4 <= 0
}

/// Whether two convex polygons (three or more vertices, either winding) overlap or touch, by
/// the separating axis theorem: they are apart exactly when their projections on some edge
/// normal of either polygon are disjoint. Polygons with fewer than three vertices, or with a
/// non-finite one, overlap nothing.
pub fn convex_polygons_overlap(a: &[Vec2], b: &[Vec2]) -> bool {
    if a.len() < 3 || b.len() < 3 || !a.iter().chain(b).all(|p| p.is_finite()) {
        return false;
    }
    let span = |poly: &[Vec2], axis: Vec2| {
        poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            let t = p.dot(axis);
            (lo.min(t), hi.max(t))
        })
    };
    let separates = |p: Vec2, q: Vec2| {
        let axis = (q - p).perp();
        let len = axis.len();
        if !(len > 0.0 && len.is_finite()) {
            return false;
        }
        let axis = axis * (1.0 / len);
        let ((alo, ahi), (blo, bhi)) = (span(a, axis), span(b, axis));
        let tol = 1e-12 * (ahi - alo + bhi - blo).abs().max(f64::MIN_POSITIVE);
        alo > bhi + tol || blo > ahi + tol
    };
    let edges = |poly: &'_ [Vec2]| poly.iter().copied().zip(poly.iter().copied().cycle().skip(1)).collect::<Vec<_>>();
    !edges(a).into_iter().chain(edges(b)).any(|(p, q)| separates(p, q))
}
