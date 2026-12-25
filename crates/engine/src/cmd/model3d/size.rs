//! One side of an object pulled out or in: it has another length along one of its own axes, and its
//! other side stays. What has sizes gets another size, so that a board stays as thick and a table
//! keeps its legs; anything else is scaled.

use bidcad_doc::{Drawing, Model3d, Profile3d, Shape3d};
use bidcad_geom::Vec3;
use bidcad_pick::{outline, xf};

/// The box of an object along its own axes, as its definition has it.
fn own_box(d: &Drawing, m: &Model3d) -> Option<(Vec3, Vec3)> {
    let (lo, hi) = outline::local_of(&outline::sized(d, m))?;
    (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
}

fn get(v: Vec3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

fn with(v: Vec3, axis: usize, to: f64) -> Vec3 {
    match axis {
        0 => Vec3::new(to, v.y, v.z),
        1 => Vec3::new(v.x, to, v.z),
        _ => Vec3::new(v.x, v.y, to),
    }
}

/// Along which of its own axes an object can have another size.
fn sizes(m: &Model3d) -> [bool; 3] {
    match &m.shape {
        Shape3d::Wall { .. } | Shape3d::Railing { .. } => [false, false, true],
        Shape3d::Box { .. }
        | Shape3d::Wedge { .. }
        | Shape3d::Cylinder { .. }
        | Shape3d::Pyramid { .. }
        | Shape3d::Sphere { .. }
        | Shape3d::Torus { .. }
        | Shape3d::Extrude { .. }
        | Shape3d::Revolve { .. }
        | Shape3d::Sweep { .. }
        | Shape3d::Loft { .. }
        | Shape3d::Mesh { .. }
        | Shape3d::Boolean { .. }
        | Shape3d::Component { .. } => [true; 3],
        _ => [false; 3],
    }
}

/// The sides of an object that can be pulled, drawing units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sides {
    /// Its own directions, of length 1.
    pub axes: [Vec3; 3],
    /// The middles of its sides: against each axis, and along it.
    pub at: [[Vec3; 2]; 3],
    pub long: [f64; 3],
    pub has: [bool; 3],
}

/// What can be pulled of an object; none without sizes of its own.
pub fn sides(d: &Drawing, m: &Model3d) -> Option<Sides> {
    let has = sizes(m);
    if !has.contains(&true) {
        return None;
    }
    let ((lo, hi), [x, y, z, _]) = (own_box(d, m)?, xf::axes(&m.placement));
    let mid = (lo + hi) * 0.5;
    let to = |v: Vec3| m.placement.apply(v);
    let side = |i: usize| [to(with(mid, i, get(lo, i))), to(with(mid, i, get(hi, i)))];
    let long = |i: usize, v: Vec3| (get(hi, i) - get(lo, i)) * v.len();
    let out = Sides {
        axes: [x.normalized(), y.normalized(), z.normalized()],
        at: [side(0), side(1), side(2)],
        long: [long(0, x), long(1, y), long(2, z)],
        // What is flat has no size to change that way.
        has: [has[0] && long(0, x) > 1e-9, has[1] && long(1, y) > 1e-9, has[2] && long(2, z) > 1e-9],
    };
    out.axes.iter().chain(out.at.iter().flatten()).all(|v| v.is_finite()).then_some(out)
}

/// The definition with a side `k` times as long; `to`: how long that is. None: only scaling does it.
fn reshaped(d: &Drawing, m: &Model3d, axis: usize, k: f64, to: f64) -> Option<Shape3d> {
    let up = axis == 2;
    let mut shape = outline::sized(d, m).shape.clone();
    match &mut shape {
        Shape3d::Box { size } | Shape3d::Wedge { size } => *size = with(*size, axis, to),
        Shape3d::Cylinder { radius, top_radius, height } | Shape3d::Pyramid { radius, top_radius, height, .. } => {
            if up {
                *height = to;
            } else {
                (*radius, *top_radius) = (*radius * k, *top_radius * k);
            }
        }
        Shape3d::Sphere { radius } => *radius *= k,
        // Its ring gets wider and stays as thick.
        Shape3d::Torus { radius, tube } if !up && to / 2.0 > 2.0 * *tube => *radius = to / 2.0 - *tube,
        Shape3d::Wall { height, .. } => *height *= k,
        Shape3d::Railing { path, height, .. } if path.iter().all(|p| Some(p.z) == path.first().map(|q| q.z)) => *height = to,
        Shape3d::Extrude { height, taper, .. } if up && *taper == 0.0 => *height = to * height.signum(),
        Shape3d::Extrude { profile: Profile3d { .. }, .. } => return None,
        Shape3d::Component { params, .. } => {
            let name = ["w", "d", "h"].get(axis)?;
            let now = params.get_mut(*name)?;
            *now *= k;
            // What is as long as it is measured gets the number as it was given.
            if (*now - to).abs() < 1e-9 * to {
                *now = to;
            }
        }
        _ => return None,
    }
    Some(shape)
}

/// The object with another length (drawing units) along one of its own axes. `far`: the side along
/// the axis goes and the one against it stays; else the other way round.
pub fn resized(d: &Drawing, m: &Model3d, axis: usize, far: bool, length: f64) -> Result<Model3d, String> {
    let s = sides(d, m).ok_or("It has no sizes of its own to change.")?;
    let (has, now) = (s.has.get(axis).copied().unwrap_or(false), s.long.get(axis).copied().unwrap_or(0.0));
    if !has {
        return Err("It has no size of its own that way: a wall only has its height, and its corners make it longer.".into());
    }
    if !(length.is_finite() && length > 1e-9) {
        return Err("The length must be greater than zero.".into());
    }
    let (k, (lo, hi)) = (length / now, own_box(d, m).ok_or("It has no sizes of its own to change.")?);
    let to = (get(hi, axis) - get(lo, axis)) * k;
    let mut out = m.clone();
    let shaped = reshaped(d, m, axis, k, to).map(|shape| Model3d { shape, ..m.clone() });
    let fits = |n: &Model3d| own_box(d, n).filter(|(a, b)| (get(*b, axis) - get(*a, axis) - to).abs() < 1e-6 * to);
    let (a, b) = match shaped.and_then(|n| fits(&n).map(|b| (n, b))) {
        Some((n, b)) => {
            out = n;
            b
        }
        None if matches!(m.shape, Shape3d::Component { .. } | Shape3d::Wall { .. } | Shape3d::Railing { .. }) => {
            return Err("It cannot be made that long.".into());
        }
        None => {
            out.placement = m.placement.mul(&xf::scale_about(Vec3::ZERO, with(Vec3::new(1.0, 1.0, 1.0), axis, k)));
            // As the new axes count.
            let stays = if far { get(lo, axis) } else { get(hi, axis) };
            out.placement = out.placement.mul(&xf::translate(with(Vec3::ZERO, axis, stays / k - stays)));
            return if xf::is_finite(&out.placement) { Ok(out) } else { Err("It cannot be made that long.".into()) };
        }
    };
    // The side that stays is where it was; round things stay in the middle, and everything on its foot.
    let mut by = (lo + hi) * 0.5 - (a + b) * 0.5;
    by.z = lo.z - a.z;
    by = with(by, axis, if far { get(lo, axis) - get(a, axis) } else { get(hi, axis) - get(b, axis) });
    // Nothing but rounding.
    let tiny = 1e-12 * (hi - lo).len();
    let calm = |v: f64| if v.abs() <= tiny { 0.0 } else { v };
    by = Vec3::new(calm(by.x), calm(by.y), calm(by.z));
    if by != Vec3::ZERO {
        out.placement = m.placement.mul(&xf::translate(by));
    }
    Ok(out)
}
