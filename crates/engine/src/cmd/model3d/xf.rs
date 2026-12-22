//! Affine transforms in space, for placing 3D objects.

use bidcad_geom::{Mat4, Vec3};

pub fn translate(v: Vec3) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    let [r0, r1, r2, _] = &mut m.m;
    r0[3] = v.x;
    r1[3] = v.y;
    r2[3] = v.z;
    m
}

/// Columns: where the local axes and the origin go.
pub fn frame(x: Vec3, y: Vec3, z: Vec3, o: Vec3) -> Mat4 {
    Mat4 { m: [[x.x, y.x, z.x, o.x], [x.y, y.y, z.y, o.y], [x.z, y.z, z.z, o.z], [0.0, 0.0, 0.0, 1.0]] }
}

/// The local axes and origin of `m`.
pub fn axes(m: &Mat4) -> [Vec3; 4] {
    let m = &m.m;
    let col = |i: usize| {
        let at = |r: usize| m.get(r).and_then(|r| r.get(i)).copied().unwrap_or(0.0);
        Vec3::new(at(0), at(1), at(2))
    };
    [col(0), col(1), col(2), col(3)]
}

/// Turn about the line through `p` along `axis` (any length), right-handed.
pub fn rotate_about(p: Vec3, axis: Vec3, angle: f64) -> Mat4 {
    let u = axis.normalized();
    let (s, c) = angle.sin_cos();
    let k = 1.0 - c;
    let x = Vec3::new(c + u.x * u.x * k, u.y * u.x * k + u.z * s, u.z * u.x * k - u.y * s);
    let y = Vec3::new(u.x * u.y * k - u.z * s, c + u.y * u.y * k, u.z * u.y * k + u.x * s);
    let z = Vec3::new(u.x * u.z * k + u.y * s, u.y * u.z * k - u.x * s, c + u.z * u.z * k);
    let r = frame(x, y, z, Vec3::ZERO);
    frame(x, y, z, p - r.apply(p))
}

/// Scale about `p`, by a factor along each axis.
pub fn scale_about(p: Vec3, k: Vec3) -> Mat4 {
    frame(
        Vec3::new(k.x, 0.0, 0.0),
        Vec3::new(0.0, k.y, 0.0),
        Vec3::new(0.0, 0.0, k.z),
        Vec3::new(p.x * (1.0 - k.x), p.y * (1.0 - k.y), p.z * (1.0 - k.z)),
    )
}

/// Mirror in the plane through `p` with normal `n`.
pub fn mirror(p: Vec3, n: Vec3) -> Mat4 {
    let n = n.normalized();
    let flip = |v: Vec3| v - n * (2.0 * v.dot(n));
    let o = p - flip(p);
    frame(flip(Vec3::new(1.0, 0.0, 0.0)), flip(Vec3::new(0.0, 1.0, 0.0)), flip(Vec3::Z), o)
}

/// How much `m` scales volumes; negative when it mirrors.
pub fn det(m: &Mat4) -> f64 {
    let [x, y, z, _] = axes(m);
    x.dot(y.cross(z))
}

/// The inverse of an affine transform; `None` when it flattens space.
pub fn inverse(m: &Mat4) -> Option<Mat4> {
    let [x, y, z, o] = axes(m);
    let d = det(m);
    if !d.is_finite() || d == 0.0 {
        return None;
    }
    let (a, b, c) = (y.cross(z) * (1.0 / d), z.cross(x) * (1.0 / d), x.cross(y) * (1.0 / d));
    let r = Mat4 { m: [[a.x, a.y, a.z, -a.dot(o)], [b.x, b.y, b.z, -b.dot(o)], [c.x, c.y, c.z, -c.dot(o)], [0.0, 0.0, 0.0, 1.0]] };
    is_finite(&r).then_some(r)
}

pub fn is_finite(m: &Mat4) -> bool {
    m.m.iter().flatten().all(|v| v.is_finite())
}

/// Turn of the local X axis in the plan, radians.
pub fn heading(m: &Mat4) -> f64 {
    let [x, ..] = axes(m);
    x.xy().angle()
}

/// Axes that look from `eye` to `target`: -Z towards the target, +Y as near `up` as possible.
/// `None` when the two points coincide.
pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Option<Mat4> {
    let back = eye - target;
    if !(back.is_finite() && back.len() > 1e-12) {
        return None;
    }
    let z = back.normalized();
    let mut x = up.cross(z);
    if x.len() < 1e-9 {
        // Straight up or down: north stays at the top of the picture.
        x = Vec3::new(0.0, 1.0, 0.0).cross(z);
    }
    if x.len() < 1e-9 {
        x = Vec3::new(1.0, 0.0, 0.0);
    }
    let x = x.normalized();
    Some(frame(x, z.cross(x), z, eye))
}

/// Axes whose +Z is `n`, turned as the plan where possible (for circles and profiles).
pub fn facing(n: Vec3, o: Vec3) -> Mat4 {
    let z = n.normalized();
    let mut x = Vec3::Z.cross(z);
    if x.len() < 1e-9 {
        x = Vec3::new(1.0, 0.0, 0.0);
    }
    let x = x.normalized();
    frame(x, z.cross(x), z, o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).len() < 1e-9
    }

    #[test]
    fn transforms_do_what_they_say_and_invert() {
        let p = Vec3::new(3.0, -2.0, 5.0);
        let quarter = rotate_about(Vec3::new(1.0, 0.0, 0.0), Vec3::Z, std::f64::consts::FRAC_PI_2);
        assert!(near(quarter.apply(Vec3::new(2.0, 0.0, 7.0)), Vec3::new(1.0, 1.0, 7.0)));
        let tilt = rotate_about(Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), std::f64::consts::FRAC_PI_2);
        assert!(near(tilt.apply(Vec3::new(0.0, 1.0, 0.0)), Vec3::Z));
        assert!(near(scale_about(p, Vec3::new(2.0, 2.0, 2.0)).apply(p), p));
        let m = mirror(Vec3::new(0.0, 0.0, 1.0), Vec3::Z);
        assert!(near(m.apply(Vec3::new(4.0, 4.0, 0.0)), Vec3::new(4.0, 4.0, 2.0)) && det(&m) < 0.0);
        for m in [quarter, tilt, m, scale_about(p, Vec3::new(1.0, 2.0, 3.0)), translate(p)] {
            assert!(near(inverse(&m).unwrap().apply(m.apply(p)), p));
        }
        assert!(inverse(&scale_about(p, Vec3::new(1.0, 1.0, 0.0))).is_none());
    }

    #[test]
    fn cameras_look_at_their_target() {
        for (eye, to) in [(Vec3::new(5.0, 5.0, 5.0), Vec3::ZERO), (Vec3::new(0.0, 0.0, 9.0), Vec3::ZERO), (Vec3::ZERO, Vec3::new(0.0, 0.0, 3.0))] {
            let m = look_at(eye, to, Vec3::Z).unwrap();
            let [x, y, z, o] = axes(&m);
            assert!(near(o, eye) && near(z * -1.0, (to - eye).normalized()));
            assert!((det(&m) - 1.0).abs() < 1e-9 && x.dot(y).abs() < 1e-9);
        }
        assert!(look_at(Vec3::ZERO, Vec3::ZERO, Vec3::Z).is_none());
    }
}
