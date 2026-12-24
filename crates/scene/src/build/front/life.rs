//! What years and people add to a front of separate windows: sills, air conditioners, fire escapes.

use bidcad_doc::{Bands3d, Building3d};
use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::TriMesh;

use super::{BANDS, Bays, COOLERS, ESCAPES, Front, Layout, Maker, Tier, Use, between, share};

/// Higher up nobody can tell them from the street, metres.
const SEEN: f64 = 34.0;
/// From this age on old houses have fire escapes, and up to this many storeys over the ground floor.
const OLD: f64 = 0.5;
const STOREYS: usize = 8;

/// `rows`: where the floor of each storey is, and how far over it its windows begin and end.
pub(super) fn add(make: &mut Maker, b: &Building3d, t: &Tier, used: Use, layout: &Layout, sides: &[(Front, Bays)], rows: &[(f64, f64, f64)]) {
    let age = if b.age.is_finite() { b.age.clamp(0.0, 1.0) } else { 0.0 };
    for (n, (f, bays)) in sides.iter().enumerate().filter(|(_, (_, b))| b.count > 0) {
        for (j, (z, from, _)) in rows.iter().enumerate().filter(|(_, r)| r.0 < SEEN) {
            for i in 0..bays.count {
                let (a, c) = layout.pane(bays, i);
                let (s, wide) = (a.midpoint(c), c - a);
                if b.bands != Bands3d::None {
                    make.bar(BANDS, f, s, wide + 0.18, (0.02, 0.07), (z + from - 0.1, z + from));
                }
                let r = |what: u32| share(b.seed, [9 + what, t.n, n as u32, j as u32, i as u32]);
                if used != Use::Offices && wide > 0.6 && r(0) < age * 0.3 {
                    // It stands on the sill, in one half of the window.
                    let at = s + if r(1) < 0.5 { wide } else { -wide } * 0.24;
                    make.bar(COOLERS, f, at, (wide * 0.46).min(0.68), (layout.depth, 0.3), (z + from, z + from + 0.42));
                }
            }
        }
        // Straight fronts of old houses, not every one.
        let long = bays.count > 2 && f.points.len() == 2;
        if t.n == 0 && age >= OLD && long && (2..=STOREYS).contains(&rows.len()) && share(b.seed, [12, n as u32, 0, 0, 0]) < age {
            let first = (share(b.seed, [13, n as u32, 0, 0, 0]) * (bays.count - 1) as f64) as usize;
            let (a, c) = (layout.pane(bays, first).0, layout.pane(bays, first + 1).1);
            escape(make, f, (a - 0.2, c + 0.2), rows);
        }
    }
}

/// Balconies of iron before two windows of every storey, with flights of steps from one to the next and
/// a ladder under the lowest.
fn escape(make: &mut Maker, f: &Front, (from, to): (f64, f64), rows: &[(f64, f64, f64)]) {
    let (mid, wide) = (from.midpoint(to), to - from);
    let levels: Vec<f64> = rows.iter().map(|(z, sill, _)| z + sill - 0.14).collect();
    for (j, z) in levels.iter().enumerate() {
        make.bar(ESCAPES, f, mid, wide, (-0.03, 0.95), (z - 0.05, *z));
        for (low, high) in [(0.42, 0.45), (0.86, 0.9)] {
            make.bar(ESCAPES, f, mid, wide, (-0.92, 0.95), (z + low, z + high));
            for s in [from, to] {
                make.bar(ESCAPES, f, s, 0.03, (-0.03, 0.92), (z + low, z + high));
            }
        }
        let posts = (wide / 0.7).ceil().clamp(2.0, 12.0) as u32;
        for i in 0..=posts {
            make.bar(ESCAPES, f, from + wide * f64::from(i) / f64::from(posts), 0.025, (-0.92, 0.945), (z - 0.05, z + 0.86));
        }
        // The flight up from here, one time to the right and one time to the left.
        let Some(next) = levels.get(j + 1) else { continue };
        let run = (wide - 0.9).clamp(0.6, 2.4);
        let way = if j % 2 == 0 { 1.0 } else { -1.0 };
        let steps = ((next - z) / 0.28).round().clamp(2.0, 20.0) as u32;
        let at = |t: f64| mid + way * run * (t - 0.5);
        for out in [0.42, 0.86] {
            let foot = |t: f64, z: f64| {
                let (p, along) = f.point(at(t));
                (p - along.perp() * out).to3(z)
            };
            beam(make.small(ESCAPES), foot(0.0, *z), foot(1.0, *next), f.point(mid).1.perp() * 0.015, 0.07);
        }
        for i in 1..steps {
            let t = f64::from(i) / f64::from(steps);
            let h = z + (next - z) * t;
            make.bar(ESCAPES, f, at(t), 0.2, (-0.42, 0.86), (h - 0.015, h + 0.015));
        }
    }
    if let Some(z) = levels.first() {
        let low = (z - 1.9).max(2.4);
        for s in [to - 0.62, to - 0.2] {
            make.bar(ESCAPES, f, s, 0.03, (-0.86, 0.9), (low, z - 0.05));
        }
        for i in 1..6 {
            let h = low + (z - 0.05 - low) * f64::from(i) / 6.0;
            make.bar(ESCAPES, f, to - 0.41, 0.39, (-0.87, 0.89), (h - 0.012, h + 0.012));
        }
    }
}

/// A bar from `a` to `b`, `side` to both sides of its line and `high` over and under it.
fn beam(m: &mut TriMesh, a: Vec3, b: Vec3, side: Vec2, high: f64) {
    let (u, v) = (side.to3(0.0), (b - a).cross(side.to3(0.0)).normalized() * high);
    let ring = |p: Vec3| [p - u - v, p + u - v, p + u + v, p - u + v];
    between(m, ring(a).into_iter().chain(ring(b)), 4, &[[0, 1, 2, 3]]);
}
