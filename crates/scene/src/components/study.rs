//! Desks, office chairs and what stands on and around them.

use super::build::Args;
use super::dining::{around, frame_chair};
use super::fittings::{Pull, doors, drawer, fronts, reach, shell};
use super::inside::{Keeps, Room, hollow, tray};
use super::kit::{Hold, Kit, count, lerp, mid, oval, rx, rz, split, spread, tr, v};
use super::living::picture;
use crate::moving::{MoverKind, Tie};

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    match id {
        "desk" => desk(a, k),
        "chair.office" => office_chair(a, k),
        "screen" => screen(a, k),
        "filing.cabinet" => filing_cabinet(a, k),
        _ => meeting_table(a, k),
    }
}

/// Top on a metal frame with a drawer unit on the right of the sitter.
fn desk(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, t) = (w * 0.5, 0.028f64.min(h * 0.06));
    k.mat("top", "wood.oak");
    k.slab([-hw, hw], [0.0, d], [h - t, h], 0.012, 0.003, 3, 1);
    k.mat("legs", "metal.black");
    let (s, i) = (0.032f64.min(w * 0.05), 0.05f64.min(w * 0.08));
    let under = h - t;
    for x in [-hw + i, hw - i] {
        for y in [i, d - i] {
            k.block(mid(x, s), mid(y, s), [0.0, under], 0.002);
        }
        k.block(mid(x, s), [i + s * 0.5, d - i - s * 0.5], [under - s, under], 0.002);
    }
    k.block([-hw + i + s * 0.5, hw - i - s * 0.5], mid(i, s), [under - s, under], 0.002);
    // Modesty panel and drawers.
    k.mat("frame", "lacquer.white");
    k.block([-hw + i + s * 0.5, hw - i - s * 0.5], mid(i, 0.016), [h * 0.42, under - s], 0.002);
    let unit = 0.4f64.min(w * 0.32);
    let x = [-hw + i + s * 0.6, -hw + i + s * 0.6 + unit];
    let (y, z) = ([i + s, d * 0.9], [h * 0.22, under - s - 0.003]);
    let list = fronts(k, x, z, 1, &[1.6, 1.0, 1.0], Pull::Slot);
    if list.iter().any(|f| f.hold.inside) {
        hollow(k, Room { x, y: [y[0], y[1] - 0.021], z }, 0.012);
    } else {
        k.block(x, [y[0], y[1] - 0.021], z, 0.002);
    }
    let keeps = [Keeps::Folders, Keeps::Papers, Keeps::Papers];
    doors(k, &list, y[1] - 0.019, y[1] - 0.021 - y[0], Pull::Slot, ("lacquer.white", "metal.black"), &keeps);
}

/// Five-star base on castors, gas column, upholstered seat, back shell and arms.
fn office_chair(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (seat, r, cy) = (h * 0.51, w.min(d) * 0.5, d * 0.5);
    let c = 0.028f64.min(r * 0.12);
    k.at(&[tr(0.0, cy, 0.0)], |k| {
        for i in 0..5 {
            k.at(&[rz(90.0 + 72.0 * f64::from(i))], |k| {
                let out = r - c * 1.1;
                k.mat("base", "metal.black");
                k.limb(&[(v(0.0, 0.0, c * 3.9), c * 0.9), (v(out * 0.5, 0.0, c * 3.3), c * 0.7), (v(out, 0.0, c * 2.5), c * 0.5)], 8, 0.8);
                k.mat("castors", "plastic.black");
                k.tube(&[v(out, 0.0, c * 1.2), v(out, 0.0, c * 2.4)], c * 0.3, 8);
                for s in [-1.0, 1.0] {
                    k.at(&[tr(out, s * c * 0.55, c), rx(90.0)], |k| k.cylinder(0.0, 0.0, mid(0.0, c * 0.7), c, c * 0.2, 16));
                }
            });
        }
        k.mat("base", "metal.black");
        k.cylinder(0.0, 0.0, [c * 2.6, seat * 0.62], c * 0.95, 0.002, 16);
        k.mat("metal", "chrome");
        k.cylinder(0.0, 0.0, [seat * 0.6, seat * 0.84], c * 0.55, 0.0, 14);
        k.mat("base", "metal.black");
        k.block(mid(0.0, w * 0.3), [-d * 0.26, d * 0.2], [seat * 0.82, seat * 0.88], 0.006);
    });
    let t = 0.075f64.min(h * 0.08);
    k.mat_soft("seat", "fabric.dark");
    let fall = |p: bidcad_geom::Vec3| v(p.x * lerp(0.92, 1.0, p.y / d), p.y, p.z - 0.09 * ((p.y / d - 0.7).max(0.0) / 0.3).powi(2) * t / 0.075);
    k.soft_by([-w * 0.4, w * 0.4], [d * 0.16, d * 0.94], [seat - t, seat], t * 0.44, t * 0.14, 8, &fall);
    // Back: a thin shell leaning back, on one upright bar.
    k.mat("base", "metal.black");
    k.pipe(&[v(0.0, d * 0.4, seat * 0.85), v(0.0, d * 0.06, seat * 0.86), v(0.0, d * 0.035, lerp(seat, h, 0.6))], c * 0.55, 0.06);
    k.mat_soft("back", "fabric.dark");
    let line: Vec<(f64, f64)> = spread([-1.0, 1.0], 13).map(|s: f64| (w * 0.37 * s, d * 0.13 * s * s)).collect();
    let tall = h - seat;
    k.at(&[tr(0.0, d * 0.13, seat + t * 0.5), rx(8.0)], |k| {
        shell(k, &line, 0.034f64.min(d * 0.07), 0.0, &|s| tall * 1.0 - t * 0.5 - tall * 0.09 * (2.0 * s - 1.0).abs().powi(4));
    });
    for s in [-1.0, 1.0] {
        let x = s * (w * 0.5 - c * 0.9);
        k.mat("base", "metal.black");
        k.pipe(&[v(s * w * 0.2, d * 0.48, seat * 0.86), v(x, d * 0.48, seat * 0.88), v(x, d * 0.45, seat + 0.2 * h)], c * 0.42, 0.05);
        k.mat_soft("arms", "rubber");
        k.slab(mid(x, c * 1.75), [d * 0.3, d * 0.7], [seat + h * 0.2, seat + h * 0.225], c * 0.8, c * 0.3, 4, 2);
    }
}

/// Flat screen on a stand.
fn screen(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let high = (w * 0.6).min(h * 0.82);
    let (y, z, t) = (d * 0.45, [h - high, h], 0.012f64.min(d * 0.1));
    k.mat("body", "plastic.black");
    k.block(mid(0.0, w), [y, y + t], z, 0.003);
    k.block(mid(0.0, w * 0.42), [y - t * 1.6, y + 0.001], [z[0] + high * 0.24, z[0] + high * 0.8], 0.006);
    k.mat("metal", "aluminium");
    let s = w.min(0.8);
    k.block(mid(0.0, s * 0.09), [y - t * 2.6, y - t * 1.5], [0.004, z[0] + high * 0.6], 0.003);
    k.slab(mid(0.0, s * 0.36), [d * 0.02, d * 0.98], [0.0, 0.008f64.min(h * 0.03)], 0.012, 0.002, 4, 1);
    picture(k, "screen", mid(0.0, w - 0.012), [y + t - 0.001, y + t + 0.001], [z[0] + 0.014f64.min(high * 0.1), z[1] - 0.006], 0.5);
}

/// Steel cabinet with label holders.
fn filing_cabinet(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    k.mat("plinth", "metal.black");
    k.block([-hw + 0.004, hw - 0.004], [0.004, d - 0.04f64.min(d * 0.2)], [0.0, 0.05f64.min(h * 0.1)], 0.0);
    let (levels, high) = split([0.05f64.min(h * 0.08), h - 0.008], count(h, 0.25, 1, 12));
    let face = d - 0.03f64.min(d * 0.2);
    // A lock lets out one drawer at a time, or the cabinet would tip over.
    let holds: Vec<Hold> = levels.clone().map(|_| k.mover("drawer", MoverKind::Drawer, Tie::Turns)).collect();
    let whole = Room { x: [-hw, hw], y: [0.0, face], z: [0.03f64.min(h * 0.06), h] };
    k.mat("frame", "lacquer.grey");
    if holds.iter().any(|h| h.inside) {
        hollow(k, whole, 0.006);
    } else {
        k.block(whole.x, whole.y, whole.z, 0.004);
    }
    let long = face * 0.92;
    for (z, hold) in levels.zip(holds) {
        drawer(k, hold.n, reach(long), |k| {
            k.mat("doors", "lacquer.grey");
            k.block(mid(0.0, w - 0.008), [face, d - 0.01], mid(z, high - 0.005), 0.003);
            k.mat("handles", "aluminium");
            let l = 0.14f64.min(w * 0.4);
            k.block(mid(0.0, l), [d - 0.011, d], mid(z + high * 0.3, 0.012), 0.003);
            k.block(mid(0.0, l * 0.5), [d - 0.011, d - 0.008], mid(z + high * 0.08, 0.03f64.min(high * 0.2)), 0.0);
            if hold.inside {
                tray(
                    k,
                    Room { x: mid(0.0, w - 0.03f64.min(w * 0.1)), y: [face - long, face], z: mid(z, high - 0.01f64.min(high * 0.1)) },
                    Keeps::Folders,
                );
            }
        });
    }
}

/// Boat-shaped top on two panels, with chairs.
fn meeting_table(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (cy, t) = (d * 0.5, 0.032f64.min(h * 0.07));
    let e = 3.6;
    k.mat("top", "wood.walnut");
    let ring = |z: f64, i: f64| oval(0.0, cy, z, w * 0.5 - i, cy - i, e, 64);
    k.skin(&[ring(h - t, t * 0.8), ring(h - t * 0.4, 0.0), ring(h - 0.003, 0.0), ring(h, 0.003)], false);
    k.mat("legs", "metal.black");
    let along = d >= w;
    for s in [-1.0, 1.0] {
        let (long, short) = (d.max(w), d.min(w));
        let p = s * long * 0.27;
        let (plate, thick) = (mid(0.0, short * 0.5), mid(p, 0.05f64.min(long * 0.05)));
        let (x, y) = if along { (plate, mid(cy + p, thick[1] - thick[0])) } else { (thick, mid(cy, short * 0.5)) };
        k.block(x, y, [0.0, h - t], 0.006);
    }
    let beam = mid(0.0, d.max(w) * 0.54);
    let (x, y) = if along { (mid(0.0, 0.05), [cy + beam[0], cy + beam[1]]) } else { (beam, mid(cy, 0.05)) };
    k.block(x, y, [h - t - 0.05f64.min(h * 0.1), h - t], 0.003);
    k.mat("grommet", "aluminium");
    k.block(mid(0.0, 0.12f64.min(w * 0.2)), mid(cy, 0.12f64.min(d * 0.2)), [h - 0.002, h + 0.001], 0.0);
    around(k, w, d, a.count("seats"), 0.54, |k| frame_chair(k, 0.54, 0.56, (h * 1.14).min(0.86), ("metal.black", "leather.black"), false));
}
