//! Joints for figures: shapes drawn standing at rest are carried to where a pose puts them.

use bidcad_geom::Vec3;

use super::kit::smooth;

/// `p` turned by an angle in radians about the line through `o` along the unit vector `axis`.
pub fn spin(p: Vec3, o: Vec3, axis: Vec3, angle: f64) -> Vec3 {
    let ((s, c), d) = (angle.sin_cos(), p - o);
    o + d * c + axis.cross(d) * s + axis * (axis.dot(d) * (1.0 - c))
}

/// An arm or a leg: two stiff bones that hang down at rest, with a hinge between them.
pub struct Bones {
    /// The three directions of the upper bone at rest and in the pose: along it, its hinge, across.
    from: [Vec3; 3],
    to: [Vec3; 3],
    hang: Vec3,
    root: Vec3,
    joint: Vec3,
    /// How far the hinge turns from its rest, and between which heights at rest it does.
    angle: f64,
    z: f64,
    half: f64,
}

impl Bones {
    /// Bones drawn at rest from `rest[0]` over the joint to `rest[2]`, with the axis `hinge`. In
    /// the pose they go from `root` to `end`, or as far that way as they reach, and their joint
    /// points towards `pole`. The skin bends within `half` of the joint.
    pub fn reach(rest: [Vec3; 3], hinge: Vec3, root: Vec3, end: Vec3, pole: Vec3, half: f64) -> Bones {
        let mut b = Bones::toward(rest, hinge, root, end, pole, half);
        // Bones at rest are not quite in the plane of the hinge: aim again by what was missed.
        let mut aim = end;
        for _ in 0..6 {
            aim = aim + (end - b.place(rest[2]));
            b = Bones::toward(rest, hinge, root, aim, pole, half);
        }
        b
    }

    fn toward([a, b, c]: [Vec3; 3], hinge: Vec3, root: Vec3, end: Vec3, pole: Vec3, half: f64) -> Bones {
        let (upper, lower) = (b - a, c - b);
        let (l, m) = (upper.len(), lower.len());
        let way = (end - root).normalized();
        let reach = (end - root).len().clamp((l - m).abs() + 0.2 * l.min(m), (l + m) * 0.9998);
        // The joint lies this far along the way, and beside it on the side of the pole.
        let along = (l * l - m * m + reach * reach) / (2.0 * reach);
        let aside = (l * l - along * along).max(0.0).sqrt();
        let joint = root + way * along + (pole - way * way.dot(pole)).normalized() * aside;
        let bent = |u: Vec3, w: Vec3, h: Vec3| h.dot(u.cross(w)).atan2(u.dot(w));
        let frame = |u: Vec3, h: Vec3| {
            let u = u.normalized();
            let h = (h - u * u.dot(h)).normalized();
            [u, h, u.cross(h)]
        };
        let (u, w) = (joint - root, root + way * reach - joint);
        let (from, to) = (frame(upper, hinge), frame(u, u.cross(w)));
        Bones { from, to, hang: a, root, joint, angle: bent(u, w, to[1]) - bent(upper, lower, from[1]), z: b.z, half }
    }

    /// Where a point drawn at rest goes.
    pub fn place(&self, p: Vec3) -> Vec3 {
        let d = p - self.hang;
        let [a, b, c] = self.from;
        let q = self.root + self.to[0] * a.dot(d) + self.to[1] * b.dot(d) + self.to[2] * c.dot(d);
        spin(q, self.joint, self.to[1], self.angle * smooth(self.z + self.half, self.z - self.half, p.z))
    }

    /// Where the hinge is.
    pub fn joint(&self) -> Vec3 {
        self.joint
    }
}

/// Rows of numbers that start with a height, with more of them where a joint bends: five within
/// `half` of `z`.
pub fn dense<const N: usize>(rows: &[[f64; N]], (z, half): (f64, f64)) -> Vec<[f64; N]> {
    let mut out: Vec<[f64; N]> = rows.iter().filter(|r| (r[0] - z).abs() > half * 1.2).copied().collect();
    let last = rows.len().saturating_sub(1);
    for t in [-1.0, -0.42, 0.0, 0.42, 1.0] {
        let z = z + half * t;
        let i = rows.iter().take_while(|r| r[0] < z).count();
        if let (Some(a), Some(b)) = (rows.get(i.saturating_sub(1)), rows.get(i.min(last))) {
            let t = if b[0] > a[0] { (z - a[0]) / (b[0] - a[0]) } else { 0.0 };
            out.push(std::array::from_fn(|k| super::kit::lerp(a[k], b[k], t)));
        }
    }
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out
}
