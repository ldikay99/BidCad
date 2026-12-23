//! Affine maps in space.

use bidcad_geom::{Mat4, Vec3};

/// The map that sends the axes to `x`, `y`, `z` and the origin to `o`.
pub(crate) fn basis(x: Vec3, y: Vec3, z: Vec3, o: Vec3) -> Mat4 {
    Mat4 { m: [[x.x, y.x, z.x, o.x], [x.y, y.y, z.y, o.y], [x.z, y.z, z.z, o.z], [0.0, 0.0, 0.0, 1.0]] }
}

pub(crate) const X: Vec3 = Vec3::new(1.0, 0.0, 0.0);
pub(crate) const Y: Vec3 = Vec3::new(0.0, 1.0, 0.0);
pub(crate) const Z: Vec3 = Vec3::Z;

pub(crate) fn translate(v: Vec3) -> Mat4 {
    basis(X, Y, Z, v)
}

pub(crate) fn scale(v: Vec3) -> Mat4 {
    basis(X * v.x, Y * v.y, Z * v.z, Vec3::ZERO)
}

/// Counter-clockwise around the vertical through `o`.
pub(crate) fn turn_z(angle: f64, o: Vec3) -> Mat4 {
    let (s, c) = angle.sin_cos();
    translate(o).mul(&basis(Vec3::new(c, s, 0.0), Vec3::new(-s, c, 0.0), Z, Vec3::ZERO)).mul(&translate(-o))
}

/// Around the horizontal X axis through `o`.
pub(crate) fn turn_x(angle: f64, o: Vec3) -> Mat4 {
    let (s, c) = angle.sin_cos();
    translate(o).mul(&basis(X, Vec3::new(0.0, c, s), Vec3::new(0.0, -s, c), Vec3::ZERO)).mul(&translate(-o))
}

/// Around the line through `o` along `axis`, counter-clockwise seen from its tip.
pub(crate) fn turn_about(angle: f64, axis: Vec3, o: Vec3) -> Mat4 {
    if axis == Z {
        return turn_z(angle, o);
    }
    if axis == X {
        return turn_x(angle, o);
    }
    let (a, (s, c)) = (unit(axis), angle.sin_cos());
    let turned = |v: Vec3| v * c + a.cross(v) * s + a * (a.dot(v) * (1.0 - c));
    translate(o).mul(&basis(turned(X), turned(Y), turned(Z), Vec3::ZERO)).mul(&translate(-o))
}

/// Images of the three axes.
pub(crate) fn columns(m: &Mat4) -> [Vec3; 3] {
    let [a, b, c, _] = m.m;
    [Vec3::new(a[0], b[0], c[0]), Vec3::new(a[1], b[1], c[1]), Vec3::new(a[2], b[2], c[2])]
}

pub(crate) fn origin(m: &Mat4) -> Vec3 {
    Vec3::new(m.m[0][3], m.m[1][3], m.m[2][3])
}

/// The image of a direction.
pub(crate) fn turn(m: &Mat4, v: Vec3) -> Vec3 {
    let [x, y, z] = columns(m);
    x * v.x + y * v.y + z * v.z
}

pub(crate) fn det(m: &Mat4) -> f64 {
    let [x, y, z] = columns(m);
    x.dot(y.cross(z))
}

/// Finite, affine, and it keeps solids solid.
pub(crate) fn is_usable(m: &Mat4) -> bool {
    let [x, y, z] = columns(m);
    let d = det(m).abs();
    m.m.iter().flatten().all(|v| v.is_finite())
        && m.m[3] == [0.0, 0.0, 0.0, 1.0]
        && bidcad_geom::in_range(origin(m).len())
        && d > 1e-12 * x.len() * y.len() * z.len()
        && d > 1e-30
}

pub(crate) fn inverse(m: &Mat4) -> Option<Mat4> {
    if !is_usable(m) {
        return None;
    }
    let [x, y, z] = columns(m);
    let d = 1.0 / det(m);
    let (a, b, c) = (y.cross(z) * d, z.cross(x) * d, x.cross(y) * d);
    let o = origin(m);
    Some(Mat4 { m: [[a.x, a.y, a.z, -a.dot(o)], [b.x, b.y, b.z, -b.dot(o)], [c.x, c.y, c.z, -c.dot(o)], [0.0, 0.0, 0.0, 1.0]] })
}

pub(crate) fn unit(v: Vec3) -> Vec3 {
    let l = v.len();
    if l > 1e-12 && l.is_finite() { v * (1.0 / l) } else { Vec3::ZERO }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inverse_undoes_the_map() {
        let m = turn_z(0.7, Vec3::new(1.0, 2.0, 3.0)).mul(&scale(Vec3::new(2.0, -1.0, 0.5))).mul(&translate(Vec3::new(5.0, 6.0, 7.0)));
        let p = Vec3::new(0.3, -4.0, 9.0);
        let q = inverse(&m).map(|i| i.apply(m.apply(p)));
        assert!(q.is_some_and(|q| (q - p).len() < 1e-12));
        assert!(inverse(&scale(Vec3::new(1.0, 0.0, 1.0))).is_none());
    }
}
