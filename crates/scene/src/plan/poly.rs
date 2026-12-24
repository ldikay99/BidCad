//! Small polygon helpers.

use bidcad_geom::{Bounds2, Vec2, point_in_polygon, shoelace};

/// Distance from `p` to the segment `a`-`b`.
pub(super) fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let d = b - a;
    let l = d.len2();
    let t = if l < 1e-18 { 0.0 } else { ((p - a).dot(d) / l).clamp(0.0, 1.0) };
    p.dist(a + d * t)
}

/// A length for comparing: lengths that are equal on the plan are equal here, wherever on the sheet
/// it is. The last digits of a coordinate must not decide what comes first.
pub(super) fn even(v: f64) -> f64 {
    (v * 1e6).round()
}

/// The edges of a closed polygon.
pub(super) fn edges(poly: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    poly.iter().copied().zip(poly.iter().copied().cycle().skip(1)).take(poly.len())
}

/// Closest point of a polygon's outline.
pub(super) fn closest(poly: &[Vec2], p: Vec2) -> Option<Vec2> {
    edges(poly)
        .map(|(a, b)| {
            let d = b - a;
            let l = d.len2();
            a + d * if l < 1e-18 { 0.0 } else { ((p - a).dot(d) / l).clamp(0.0, 1.0) }
        })
        .min_by(|a, b| a.dist(p).total_cmp(&b.dist(p)))
}

/// Where a ray from `p` along the unit vector `d` first meets the outline, as a distance.
pub(super) fn ray(poly: &[Vec2], p: Vec2, d: Vec2) -> Option<f64> {
    edges(poly)
        .filter_map(|(a, b)| {
            let e = b - a;
            let den = d.cross(e);
            if den.abs() < 1e-12 {
                return None;
            }
            let t = (a - p).cross(e) / den;
            let u = (a - p).cross(d) / den;
            (t > 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u)).then_some(t)
        })
        .min_by(f64::total_cmp)
}

/// A point well inside a polygon with holes: the grid point farthest from every edge, refined.
pub(super) fn inside_point(outer: &[Vec2], holes: &[Vec<Vec2>]) -> Option<Vec2> {
    let b = Bounds2::from_points(outer.iter().copied());
    if b.is_empty() || !b.is_finite() {
        return None;
    }
    let clear = |p: Vec2| -> f64 {
        if !point_in_polygon(outer, p) || holes.iter().any(|h| point_in_polygon(h, p)) {
            return -1.0;
        }
        std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)).flat_map(edges).map(|(u, v)| seg_dist(p, u, v)).fold(f64::INFINITY, f64::min)
    };
    let n = 12;
    let step = Vec2::new(b.width() / n as f64, b.height() / n as f64);
    let mut best = (f64::MIN, b.center());
    for i in 0..n {
        for j in 0..n {
            let p = b.min + Vec2::new(step.x * (i as f64 + 0.5), step.y * (j as f64 + 0.5));
            let c = clear(p);
            if c > best.0 + 1e-9 {
                best = (c, p);
            }
        }
    }
    let mut s = step * 0.5;
    for _ in 0..10 {
        for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            let p = best.1 + Vec2::new(s.x * x, s.y * y);
            let c = clear(p);
            if c > best.0 + 1e-9 {
                best = (c, p);
            }
        }
        s = s * 0.6;
    }
    (best.0 > 0.0).then_some(best.1)
}

/// The rectangle a closed outline is, within `tol`: centre, half sizes and direction of the first
/// half size.
pub(super) fn as_rect(poly: &[Vec2], tol: f64) -> Option<(Vec2, Vec2, Vec2)> {
    // Corners only: collinear vertices dropped.
    let mut c: Vec<Vec2> = Vec::new();
    let n = poly.len();
    for (i, p) in poly.iter().enumerate() {
        let (Some(a), Some(b)) = (poly.get((i + n - 1) % n), poly.get((i + 1) % n)) else { continue };
        if seg_dist(*p, *a, *b) > tol * 0.5 && c.last().is_none_or(|q| q.dist(*p) > tol) {
            c.push(*p);
        }
        if c.len() > 5 {
            return None;
        }
    }
    let [a, b, cc, d] = c.as_slice() else { return None };
    let (u, v) = (*b - *a, *d - *a);
    let (lu, lv) = (u.len(), v.len());
    if lu < tol || lv < tol || (*a + *cc).dist(*b + *d) > 2.0 * tol || u.dot(v).abs() / (lu.max(lv)) > tol * 2.0 {
        return None;
    }
    Some((a.mid(*cc), Vec2::new(lu / 2.0, lv / 2.0), u / lu))
}

/// Middle and radius of a circle that is drawn with short straight strokes.
pub(super) fn as_circle(poly: &[Vec2]) -> Option<(Vec2, f64)> {
    if poly.len() < 8 {
        return None;
    }
    let n = poly.len() as f64;
    let c = poly.iter().fold(Vec2::ZERO, |s, p| s + *p) * (1.0 / n);
    let r = poly.iter().map(|p| p.dist(c)).sum::<f64>() / n;
    let round = r > 1e-3 && poly.iter().all(|p| (p.dist(c) - r).abs() < 0.04 * r) && edges(poly).all(|(a, b)| a.dist(b) < 0.85 * r);
    round.then_some((c, r))
}

/// Whether two boxes, turned any way, have more than a touch in common.
pub(super) fn meet(a: &[Vec2; 4], b: &[Vec2; 4]) -> bool {
    let apart = |d: Vec2| {
        let on = |q: &[Vec2; 4]| q.iter().map(|p| p.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(v), s.1.max(v)));
        let (p, q) = (on(a), on(b));
        // (Not a number: nothing is known of it.)
        !(p.1 - q.0 > 0.01 && q.1 - p.0 > 0.01)
    };
    ![a, b].into_iter().any(|q| {
        let [p, x, _, y] = q;
        apart((*x - *p).normalized()) || apart((*y - *p).normalized())
    })
}

/// Area of a polygon, positive.
pub(super) fn area(poly: &[Vec2]) -> f64 {
    shoelace(poly).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_is_told_from_other_outlines() {
        let r = [Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0), Vec2::new(2.0, 1.0), Vec2::new(0.0, 1.0)];
        let (c, h, u) = as_rect(&r, 0.01).unwrap();
        assert!(c.near(Vec2::new(1.0, 0.5), 1e-9) && h.near(Vec2::new(1.0, 0.5), 1e-9) && u.near(Vec2::new(1.0, 0.0), 1e-9));
        assert!(as_rect(&r[..4], 0.01).is_none());
        let p = inside_point(&r, &[]).unwrap();
        assert!((p.y - 0.5).abs() < 0.05);
        assert!((ray(&r, p, Vec2::new(1.0, 0.0)).unwrap() - (2.0 - p.x)).abs() < 1e-9);
    }
}
