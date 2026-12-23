//! Small f32 vectors and frames. Positions are relative to the scene's centre, so f32 is enough.

use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub};

use bidcad_geom::{Mat4, Vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub const ZERO: V3 = v3(0.0, 0.0, 0.0);
    pub const ONE: V3 = v3(1.0, 1.0, 1.0);

    #[inline]
    pub fn splat(k: f32) -> V3 {
        v3(k, k, k)
    }
    #[inline]
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    #[inline]
    pub fn len2(self) -> f32 {
        self.dot(self)
    }
    #[inline]
    pub fn len(self) -> f32 {
        self.len2().sqrt()
    }
    /// Unit length, or `or` when it has no direction.
    #[inline]
    pub fn unit_or(self, or: V3) -> V3 {
        let l = self.len();
        if l > 1e-20 && l < f32::INFINITY { self * (1.0 / l) } else { or }
    }
    #[inline]
    pub fn max_part(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }
    #[inline]
    pub fn min_part(self) -> f32 {
        self.x.min(self.y).min(self.z)
    }
    /// Brightness of a linear colour.
    #[inline]
    pub fn lum(self) -> f32 {
        0.2126 * self.x + 0.7152 * self.y + 0.0722 * self.z
    }
    #[inline]
    pub fn map(self, f: impl Fn(f32) -> f32) -> V3 {
        v3(f(self.x), f(self.y), f(self.z))
    }
    #[inline]
    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }
    #[inline]
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    #[inline]
    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
    #[inline]
    pub fn is_black(self) -> bool {
        self.max_part() <= 0.0
    }
    #[inline]
    pub fn axis(self, i: usize) -> f32 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
}

impl From<[f32; 3]> for V3 {
    fn from(a: [f32; 3]) -> V3 {
        v3(a[0], a[1], a[2])
    }
}
impl From<V3> for [f32; 3] {
    fn from(a: V3) -> [f32; 3] {
        [a.x, a.y, a.z]
    }
}
impl Add for V3 {
    type Output = V3;
    #[inline]
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for V3 {
    #[inline]
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}
impl Sub for V3 {
    type Output = V3;
    #[inline]
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    #[inline]
    fn mul(self, k: f32) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}
/// Part by part, for colours.
impl Mul for V3 {
    type Output = V3;
    #[inline]
    fn mul(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
}
impl MulAssign for V3 {
    #[inline]
    fn mul_assign(&mut self, o: V3) {
        *self = *self * o;
    }
}
impl Neg for V3 {
    type Output = V3;
    #[inline]
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

/// A right-handed frame around `n`.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub t: V3,
    pub b: V3,
    pub n: V3,
}

impl Frame {
    #[inline]
    pub fn new(n: V3) -> Frame {
        let s = if n.z >= 0.0 { 1.0 } else { -1.0 };
        let a = -1.0 / (s + n.z);
        let b = n.x * n.y * a;
        Frame { t: v3(1.0 + s * n.x * n.x * a, s * b, -s * n.x), b: v3(b, s + n.y * n.y * a, -n.y), n }
    }
    /// With `t` as near to a direction as it can be.
    pub fn along(n: V3, t: V3) -> Frame {
        let t = t - n * t.dot(n);
        if t.len2() < 1e-8 {
            return Frame::new(n);
        }
        let t = t.unit_or(n);
        Frame { t, b: n.cross(t), n }
    }
    #[inline]
    pub fn local(&self, w: V3) -> V3 {
        v3(w.dot(self.t), w.dot(self.b), w.dot(self.n))
    }
    #[inline]
    pub fn world(&self, l: V3) -> V3 {
        self.t * l.x + self.b * l.y + self.n * l.z
    }
}

/// An affine transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf {
    /// Rows of the linear part.
    pub r: [V3; 3],
    pub t: V3,
}

impl Xf {
    #[inline]
    pub fn point(&self, p: V3) -> V3 {
        self.dir(p) + self.t
    }
    #[inline]
    pub fn dir(&self, d: V3) -> V3 {
        v3(self.r[0].dot(d), self.r[1].dot(d), self.r[2].dot(d))
    }
    /// The transposed linear part applied to `n`: with the inverse of a transform it carries
    /// normals.
    #[inline]
    pub fn normal(&self, n: V3) -> V3 {
        self.r[0] * n.x + self.r[1] * n.y + self.r[2] * n.z
    }
}

/// `m` relative to `origin`, and its inverse; `None` when it is not a usable
/// placement (flat, projective, not finite).
pub fn placement(m: &Mat4, origin: Vec3) -> Option<(Xf, Xf)> {
    let a = &m.m;
    if !a.iter().flatten().all(|x| x.is_finite()) || (a[3][3] - 1.0).abs() > 1e-9 || a[3][..3].iter().any(|x| x.abs() > 1e-12) {
        return None;
    }
    let row = |i: usize| Vec3::new(a[i][0], a[i][1], a[i][2]);
    let (r0, r1, r2) = (row(0), row(1), row(2));
    let (c0, c1, c2) = (r1.cross(r2), r2.cross(r0), r0.cross(r1));
    let det = r0.dot(c0);
    let size = r0.len() * r1.len() * r2.len();
    if !det.is_finite() || det.abs() < 1e-30 || det.abs() < size * 1e-9 {
        return None;
    }
    let t = Vec3::new(a[0][3], a[1][3], a[2][3]) - origin;
    let inv = [Vec3::new(c0.x, c1.x, c2.x) * (1.0 / det), Vec3::new(c0.y, c1.y, c2.y) * (1.0 / det), Vec3::new(c0.z, c1.z, c2.z) * (1.0 / det)];
    let it = -Vec3::new(inv[0].dot(t), inv[1].dot(t), inv[2].dot(t));
    let f = |v: Vec3| v3(v.x as f32, v.y as f32, v.z as f32);
    let to_world = Xf { r: [f(r0), f(r1), f(r2)], t: f(t) };
    let to_local = Xf { r: inv.map(f), t: f(it) };
    let ok = |x: &Xf| x.t.is_finite() && x.r.iter().all(|r| r.is_finite());
    (ok(&to_world) && ok(&to_local)).then_some((to_world, to_local))
}
