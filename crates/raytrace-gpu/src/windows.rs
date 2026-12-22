//! The windows of a scene, as `bidcad_raytrace::lights` finds them: panes of glass that make one window
//! are one light, and every window of a wall is looked at by itself.

use std::collections::BTreeMap;

use crate::accel::Accel;
use crate::math::{V3, v3};

/// A rectangle of glass: centre, half sides (`v` leads upwards, if one does) and normal.
#[derive(Clone, Copy, Debug)]
pub struct Pane {
    pub center: V3,
    pub u: V3,
    pub v: V3,
    pub n: V3,
}

impl Pane {
    pub fn area(&self) -> f32 {
        4.0 * self.u.len() * self.v.len()
    }
}

/// Triangles of glass of one object, and panes, that are looked at.
pub const MAX_GLASS: usize = 60_000;
const MAX_PANES: usize = 256;

/// A box around glass that hangs together: its middle, unit axes (across, sideways, upwards) with
/// half its size along each, and the surface of the glass in it.
#[derive(Clone, Copy)]
struct Sheet {
    c: V3,
    axes: [V3; 3],
    half: [f32; 3],
    glass: f32,
}

impl Sheet {
    fn around(tris: &[[V3; 3]]) -> Option<Sheet> {
        let area = |t: &[V3; 3]| (t[1] - t[0]).cross(t[2] - t[0]);
        let big = tris.iter().max_by(|a, b| area(a).len2().total_cmp(&area(b).len2()))?;
        let n = area(big).unit_or(v3(0.0, 0.0, 1.0));
        let u = if n.z.abs() < 0.99 {
            v3(-n.y, n.x, 0.0)
        } else {
            // Lying flat: along the longer side of a rectangle cut in two.
            let mut sides = [big[1] - big[0], big[2] - big[1], big[0] - big[2]];
            sides.sort_by(|a, b| a.len2().total_cmp(&b.len2()));
            sides[1]
        };
        let u = u.unit_or(v3(1.0, 0.0, 0.0));
        let v = n.cross(u);
        let glass = tris.iter().map(|t| 0.5 * area(t).len()).sum();
        let all = tris.iter().flatten().copied();
        Some(Sheet { c: V3::ZERO, axes: [n, u, if v.z < 0.0 { -v } else { v }], half: [0.0; 3], glass }.holding(all))
    }

    /// The same directions, as large as it takes to hold some points.
    fn holding(mut self, points: impl Iterator<Item = V3>) -> Sheet {
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in points {
            for ((lo, hi), a) in lo.iter_mut().zip(&mut hi).zip(&self.axes) {
                (*lo, *hi) = (lo.min(p.dot(*a)), hi.max(p.dot(*a)));
            }
        }
        self.c = V3::ZERO;
        for (i, a) in self.axes.iter().enumerate() {
            self.half[i] = 0.5 * (hi[i] - lo[i]);
            self.c += *a * (0.5 * (hi[i] + lo[i]));
        }
        self
    }

    fn corners(&self) -> impl Iterator<Item = V3> + use<> {
        let s = *self;
        (0..8u8).map(move |k| {
            let side = |i: usize| s.axes[i] * if k >> i & 1 == 1 { s.half[i] } else { -s.half[i] };
            s.c + side(0) + side(1) + side(2)
        })
    }

    /// Both together when they are panes of one window: side by side or one above the other.
    fn with(&self, o: &Sheet) -> Option<Sheet> {
        const FRAME: f32 = 0.15;
        let to = o.c - self.c;
        let apart = |i: usize| to.dot(self.axes[i]).abs();
        if self.axes[0].dot(o.axes[0]).abs() < 0.999 || self.axes[1].dot(o.axes[1]).abs() < 0.999 || apart(0) > FRAME {
            return None;
        }
        let near = |i: usize| apart(i) < self.half[i] + o.half[i] + FRAME;
        let same = |i: usize| apart(i) < 0.1 * self.half[i] && (self.half[i] - o.half[i]).abs() < 0.1 * self.half[i];
        (near(1) && same(2) || near(2) && same(1)).then(|| Sheet { glass: self.glass + o.glass, ..*self }.holding(self.corners().chain(o.corners())))
    }

    /// Flat and mostly glass, or it is not a window.
    fn pane(self) -> Option<Pane> {
        let [t, w, h] = self.half;
        let flat = 4.0 * w * h;
        let good = t <= 0.2 * w.min(h) && self.glass >= 0.3 * flat && flat >= 0.02 && flat.is_finite();
        good.then(|| Pane { center: self.c, u: self.axes[1] * w, v: self.axes[2] * h, n: self.axes[0] })
    }
}

/// The windows among the glass of one object, as corners with their material: triangles that
/// share corners make a pane, and panes with a frame between them make a window.
fn sheets(tris: &[(u32, [V3; 3])]) -> Vec<Sheet> {
    let mut group: Vec<usize> = (0..tris.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while let Some(&up) = group.get(i).filter(|up| **up != i) {
            let next = group.get(up).copied().unwrap_or(up);
            if let Some(g) = group.get_mut(i) {
                *g = next;
            }
            i = next;
        }
        i
    }
    let mut first: BTreeMap<(u32, [i32; 3]), usize> = BTreeMap::new();
    for (i, (mat, corners)) in tris.iter().enumerate() {
        for p in corners {
            // (Half a millimetre.)
            let j = *first.entry((*mat, [p.x, p.y, p.z].map(|v| (v * 2000.0).round() as i32))).or_insert(i);
            let (a, b) = (root(&mut group, i), root(&mut group, j));
            if let Some(g) = group.get_mut(a.max(b)) {
                *g = a.min(b);
            }
        }
    }
    let mut parts: BTreeMap<usize, Vec<[V3; 3]>> = BTreeMap::new();
    for (i, (_, corners)) in tris.iter().enumerate() {
        parts.entry(root(&mut group, i)).or_default().push(*corners);
    }
    let mut list: Vec<Sheet> = parts.values().take(4 * MAX_PANES).filter_map(|t| Sheet::around(t)).collect();
    // Rows of panes, then rows of rows.
    for _ in 0..4 {
        let before = list.len();
        let mut out: Vec<Sheet> = Vec::with_capacity(before);
        for s in list {
            match out.iter_mut().find_map(|o| o.with(&s).map(|both| (o, both))) {
                Some((o, both)) => *o = both,
                None => out.push(s),
            }
        }
        list = out;
        if list.len() == before {
            break;
        }
    }
    list
}

/// Panes of glass towards which rooms look for the sky.
pub fn panes(accel: &Accel) -> Vec<Pane> {
    let mut list: Vec<Pane> = accel.objects.iter().flat_map(|o| sheets(&o.glass)).filter_map(Sheet::pane).collect();
    list.truncate(MAX_PANES);
    list
}

/// The windows in outer walls, with their normals to the outside: panes that see far on one side
/// and hardly on the other.
pub fn outlooks(panes: &[Pane], accel: &Accel) -> Vec<Pane> {
    // Up to sixty degrees to the sides; to the ground, low, half and high, each as far as nothing
    // in a room is.
    const SIDES: [(f32, f32); 5] = [(1.0, 0.0), (0.87, -0.5), (0.94, 0.34), (0.5, 0.87), (0.5, -0.87)];
    const UP: [(f32, f32, f32); 4] = [(0.98, -0.2, 12.0), (0.99, 0.14, 12.0), (0.9, 0.44, 5.0), (0.64, 0.77, 3.5)];
    let count = |p: &Pane, n: V3| {
        let flat = v3(n.x, n.y, 0.0).unit_or(v3(1.0, 0.0, 0.0));
        let side = v3(-flat.y, flat.x, 0.0);
        let rays = SIDES.iter().flat_map(|a| UP.iter().map(move |b| ((flat * a.0 + side * a.1) * b.0 + v3(0.0, 0.0, b.1), b.2)));
        let rays: Vec<(V3, f32)> = rays.collect();
        // (The frame between two panes may stand in the middle.)
        let from = [(0.0, 0.0), (0.45, 0.1), (-0.45, 0.1), (0.1, 0.45)].map(|(x, y)| p.center + p.u * x + p.v * y + n * 0.03);
        from.into_iter().map(|o| rays.iter().filter(|(d, far)| accel.closest(o, *d, *far).is_none()).count()).max().unwrap_or(0)
    };
    let outer = |p: &Pane| {
        let (a, b) = (count(p, p.n), count(p, -p.n));
        // Of twenty. (Through a room one may see out of another window.)
        (a.max(b) >= 5 && a.min(b) * 2 <= a.max(b)).then(|| Pane { n: if a > b { p.n } else { -p.n }, ..*p })
    };
    panes.iter().filter(|p| p.n.z.abs() < 0.9).filter_map(outer).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The twelve triangles of a box of glass.
    fn glass(lo: V3, hi: V3, turn: f32) -> Vec<(u32, [V3; 3])> {
        let (s, c) = turn.sin_cos();
        let at = |i: usize| {
            let p = v3(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
            v3(p.x * c - p.y * s, p.x * s + p.y * c, p.z)
        };
        let sides = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
        sides.iter().flat_map(|q| [[at(q[0]), at(q[1]), at(q[2])], [at(q[0]), at(q[2]), at(q[3])]]).map(|t| (3, t)).collect()
    }

    fn windows(tris: &[(u32, [V3; 3])]) -> Vec<Pane> {
        sheets(tris).into_iter().filter_map(Sheet::pane).collect()
    }

    #[test]
    fn every_window_of_a_wall_is_looked_at_by_itself() {
        for turn in [0.0, 0.4, 2.0] {
            // A window of two sliding halves in different planes, and a small one far away.
            let mut tris = glass(v3(1.0, 0.0, 0.9), v3(1.8, 0.006, 2.1), turn);
            tris.extend(glass(v3(1.85, 0.05, 0.9), v3(2.65, 0.056, 2.1), turn));
            tris.extend(glass(v3(9.0, 0.0, 1.5), v3(9.6, 0.006, 2.1), turn));
            let w = windows(&tris);
            assert_eq!(w.len(), 2, "{turn}");
            assert!((w[0].area() - 1.65 * 1.2).abs() < 0.01 && (w[1].area() - 0.36).abs() < 0.01);
            assert!(w.iter().all(|w| w.v.z > 0.25 && w.n.z.abs() < 1e-3 && w.u.z.abs() < 1e-3));
        }
        // Four panes with bars between them.
        let four = [(0.0, 0.0), (0.55, 0.0), (0.0, 0.75), (0.55, 0.75)];
        let tris: Vec<_> = four.iter().flat_map(|(x, z)| glass(v3(*x, 0.0, *z), v3(x + 0.5, 0.006, z + 0.7), 0.7)).collect();
        assert!(matches!(&windows(&tris)[..], [w] if (w.area() - 1.05 * 1.45).abs() < 0.01));
        // A vase is no window, nor is what cannot be measured.
        assert!(windows(&glass(v3(0.0, 0.0, 0.0), v3(0.2, 0.2, 0.4), 0.0)).is_empty());
        assert!(windows(&[(0, [V3::splat(f32::NAN); 3]), (0, [V3::splat(1e30), V3::ZERO, V3::ONE]), (0, [V3::ONE; 3])]).is_empty());
        assert!(windows(&[]).is_empty());
    }
}
