//! BidCad geometry: double-precision 2D/3D math for drafting.
//!
//! Everything a CAD kernel needs below the document model: vectors and affine transforms,
//! bounding boxes, angles, lines, circular arcs (and polyline bulges), ellipses, NURBS splines,
//! intersections, closest points, offsets and tessellation. All angles are radians,
//! counter-clockwise from +X, as in DXF. And [`work`]: how work that takes long is followed and stopped.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod bounds;
mod boxtree;
mod curve;
mod fillet;
mod intersect;
mod mat;
mod nurbs;
pub mod region;
mod spline;
mod spline_fit;
mod vec;
pub mod work;

pub use bounds::Bounds2;
pub use boxtree::BoxTree;
pub use curve::{
    Arc, Circle, Ellipse, Line, PolyVertex, Polyline, Segment, arc_to_bulge, bulge_to_arc, point_in_polygon, polygon_centroid, shoelace,
};
pub use fillet::{CornerFit, TanCurve, tangent_circles};
pub use intersect::{
    circle_circle, convex_polygons_overlap, intersect_ext, intersect_segments, line_circle, line_line, line_line_infinite, segments_touch,
};
pub use mat::{Mat3, Mat4, Plane};
pub use spline::Spline;
pub use spline_fit::{FitOptions, KnotParam};
pub use vec::{Vec2, Vec3};

/// Geometric tolerance for coincidence tests in drawing units.
pub const EPS: f64 = 1e-9;

/// The safe range of drawing coordinates: BidCad works with coordinates (and sizes) up to this
/// magnitude in drawing units, and commands refuse objects that would reach beyond it.
///
/// Why this bound: a double keeps 53 bits, so at 1e12 neighbouring values are about 1.2e-4
/// apart, still sub-millimetre for a drawing in metres and sub-micrometre in millimetres, and
/// sums, differences and squared distances of in-range values stay far from overflow (a 1e12
/// square's diagonal squared is 2e24). Geodetic plans in millimetres reach about 1e10. Beyond the
/// bound precision collapses quickly and products overflow to infinity (QA1-023: a circle of
/// radius 1e308 made the extents infinite and froze Zoom Extents). Every engine guard that limits
/// a coordinate, size or view uses this constant.
pub const MAX_COORD: f64 = 1.0e12;

/// Whether `v` is a finite number within the safe range (`|v| <= MAX_COORD`).
pub fn in_range(v: f64) -> bool {
    v.is_finite() && v.abs() <= MAX_COORD
}
pub const TAU: f64 = std::f64::consts::TAU;
pub const PI: f64 = std::f64::consts::PI;

/// Normalize an angle to `[0, 2π)`.
pub fn norm_angle(a: f64) -> f64 {
    if !a.is_finite() {
        return 0.0;
    }
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

/// Counter-clockwise sweep from `start` to `end`, in `(0, 2π]`.
pub fn ccw_sweep(start: f64, end: f64) -> f64 {
    let s = norm_angle(end - start);
    if s <= EPS { TAU } else { s }
}

/// True when angle `a` lies on the CCW sweep from `start` to `end` (inclusive, with tolerance).
pub fn angle_in_sweep(a: f64, start: f64, end: f64) -> bool {
    let sweep = ccw_sweep(start, end);
    let d = norm_angle(a - start);
    d <= sweep + 1e-12 || (TAU - d) < 1e-12
}

pub fn deg(r: f64) -> f64 {
    r.to_degrees()
}
pub fn rad(d: f64) -> f64 {
    d.to_radians()
}

/// Number of segments needed to approximate an arc of `radius` and `sweep` within `tol`.
pub fn arc_segments(radius: f64, sweep: f64, tol: f64) -> usize {
    let r = radius.abs();
    if !(r.is_finite() && sweep.is_finite()) || r <= EPS {
        return 1;
    }
    let tol = tol.max(r * 1e-6).min(r);
    // chord error e = r(1 - cos(θ/2)) → θ = 2 acos(1 - e/r)
    let step = 2.0 * (1.0 - tol / r).clamp(-1.0, 1.0).acos();
    let n = if step > 1e-6 { (sweep.abs() / step).ceil() } else { 4096.0 };
    (n as usize).clamp(1, 4096)
}

#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod tests;
