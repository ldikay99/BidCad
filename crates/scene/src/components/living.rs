//! Seats, low tables, shelves and what else stands in a living room.

use super::build::Args;
use super::fittings::{Front, Pull, book_pile, boxes, door, fronts, legs, pillow, reeded, round_cushion, shell, standing_books};
use super::inside::{Keeps, Room, hollow, shelves};
use super::kit::{Glow, Kit, Rng, Span, count, lerp, mid, rect, rx, rz, scale, smooth, split, tr, v};
use crate::moving::{MoverKind, Tie};

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    match id {
        "sofa" => sofa(a, k, 0.0),
        "sofa.corner" => {
            // Drawn with the chaise on the +X side.
            let side = if a.get("mirror") > 0.0 { 1.0 } else { -1.0 };
            k.at(&[scale(side, 1.0, 1.0)], |k| sofa(a, k, a.get("chaise")));
        }
        "armchair" => armchair(a, k),
        "chair.lounge" => lounge(a, k),
        "table.coffee" => coffee_table(a, k),
        "table.side" => side_table(a, k),
        "console" => console(a, k),
        "tv.unit" => media_unit(a, k),
        "cabinet.display" => display_cabinet(a, k),
        "bookcase" => bookcase(a, k),
        "bench" => bench(a, k),
        "divider" => divider(a, k),
        "fireplace" => fireplace(a, k),
        _ => piano(a, k),
    }
}

/// Seat cushions of about 75 cm between two arms. With a chaise, the last seat on the +X side
/// reaches that far forward.
fn sofa(a: &Args, k: &mut Kit, chaise: f64) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    let arm = 0.2f64.min(w * 0.14);
    let back = 0.2f64.min(d * 0.24);
    let (low, seat) = (h * 0.13, h * 0.54);
    let base = [low, h * 0.34];
    let inner = [-hw + arm, hw - arm];
    let seats = count(inner[1] - inner[0], 0.75, 1, 14).max(if chaise > 0.0 { 2 } else { 1 });
    let long = chaise.max(d);
    let (centers, step) = split(inner, seats);
    let corner = inner[1] - step;
    k.mat("legs", "wood.walnut");
    let r = 0.02f64.min(arm * 0.2);
    legs(k, mid(0.0, w - arm), [back * 0.5, d - back * 0.6], low + 0.01, r, 0.0);
    if chaise > 0.0 {
        legs(k, [corner + 0.08, hw - arm * 0.5], [d, long - 0.1], low + 0.01, r, 0.0);
    }
    k.mat_soft("frame", "fabric.cream");
    k.soft([-hw + 0.01, hw - 0.01], [0.01, d - 0.03], base, 0.02, 0.0);
    if chaise > 0.0 {
        k.soft([corner, hw - 0.01], [0.01, long - 0.03], base, 0.02, 0.0);
    }
    k.soft([-hw, hw], [0.0, back], [low, h * 0.86], 0.05, 0.006);
    let ends = [d, if chaise > 0.0 { d.max(chaise * 0.6) } else { d }];
    k.soft([-hw, -hw + arm], [0.004, ends[0] - 0.01], [low, h * 0.72], 0.055, 0.008);
    k.soft([hw - arm, hw], [0.004, ends[1] - 0.01], [low, h * 0.72], 0.055, 0.008);
    for (i, x) in centers.enumerate() {
        let front = if chaise > 0.0 && i + 1 == seats { long } else { d };
        k.mat_soft("seat", "fabric.cream");
        k.soft_by(mid(x, step - 0.006), [back * 0.9, front], [base[1] - 0.004, seat], 0.045, 0.022, 6, &|p| p);
        // Loose back cushions, slumped a little.
        k.mat_soft("back", "fabric.cream");
        let tall = h - seat;
        k.at(&[tr(x, back * 0.96, seat - 0.02), rx(11.0)], |k| {
            let slump = |p: bidcad_geom::Vec3| v(p.x * (1.0 - 0.04 * smooth(0.0, tall, p.z)), p.y - 0.2 * p.x * p.x, p.z - 0.10 * p.x * p.x);
            k.soft_by(mid(0.0, step - 0.012), [0.0, 0.2f64.min(d * 0.2)], [0.0, tall * 0.99], 0.06, 0.028, 7, &slump);
        });
    }
    // Scatter cushions in the corners.
    let y = back + 0.24f64.min(d * 0.26);
    let s = 0.46f64.min(step * 0.8).min((h - seat) * 1.4).min(d * 0.45);
    for (part, look, x, size, turn) in [
        ("cushions", "fabric.rust", inner[0] + s * 0.42, s, -14.0),
        ("cushions.dark", "fabric.green", inner[1] - s * 0.42, s, 13.0),
        ("cushions.light", "fabric.white", inner[1] - s * 1.05, s * 0.85, 5.0),
    ] {
        if seats > 1 || part == "cushions" {
            k.mat_soft(part, look);
            pillow(k, (x, y, seat - 0.015), (size, size * 0.92, size * 0.32), 24.0, turn);
        }
    }
}

/// Tub chair: one padded shell curves round the seat, higher at the back.
fn armchair(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let t = 0.11f64.min(w * 0.16).min(d * 0.16);
    let (hx, low, seat) = (w * 0.5 - t * 0.5, h * 0.2, h * 0.54);
    let round = hx.min(d * 0.5);
    let cy = round + t * 0.5;
    let front = (d - t * 0.4).max(cy + 0.01);
    let mut line = vec![(hx, front), (hx, lerp(cy, front, 0.5))];
    line.extend((0..=16).map(|i| {
        let (s, c) = (180.0 * f64::from(i) / 16.0).to_radians().sin_cos();
        (hx * c, cy - round * s)
    }));
    line.extend([(-hx, lerp(cy, front, 0.5)), (-hx, front)]);
    k.mat("legs", "wood.walnut");
    let r = 0.018f64.min(w * 0.03);
    legs(k, mid(0.0, w * 0.62), [d * 0.2, d * 0.78], low + 0.02, r, (w * 0.08).min(d * 0.08));
    k.mat_soft("frame", "fabric.green");
    shell(k, &line, t, low, &|s| lerp(h * 0.74, h, smooth(0.12, 0.42, s) * smooth(0.12, 0.42, 1.0 - s)));
    let (iy, iw) = ([t * 0.8, front - t * 0.1], w - t * 1.7);
    round_cushion(k, 0.0, (iy[0] + iy[1]) * 0.5, [low + 0.02, h * 0.36], iw * 0.5, (iy[1] - iy[0]) * 0.5, 3.2);
    k.mat_soft("seat", "fabric.green");
    round_cushion(k, 0.0, (iy[0] + iy[1]) * 0.5 + t * 0.12, [h * 0.35, seat], iw * 0.5, (iy[1] - iy[0]) * 0.5, 3.2);
    k.mat_soft("cushions", "fabric.cream");
    let s = 0.4f64.min(w * 0.5).min(h * 0.5);
    pillow(k, (0.0, t + s * 0.36, seat - 0.015), (s, s * 0.7, s * 0.3), 20.0, 3.0);
}

/// Long seat without a back: a leather cushion on a wooden frame.
fn bench(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, r) = (w * 0.5, 0.018f64.min(w * 0.03).min(d * 0.06));
    let low = h * 0.72;
    k.mat("frame", "wood.walnut");
    legs(k, mid(0.0, w - r * 5.0), [r * 2.5, d - r * 2.5], low + 0.002, r, 0.0);
    k.block([-hw + r, hw - r], [r, d - r], [low - h * 0.08, low], 0.004);
    k.mat_soft("seat", "leather.brown");
    k.soft([-hw, hw], [0.0, d], [low, h], (h * 0.09).min(d * 0.2), 0.004);
}

/// Upright battens between a rail on the floor and one at the top.
fn divider(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, rail) = (w * 0.5, 0.05f64.min(h * 0.05));
    k.mat("frame", "wood.oak");
    k.block([-hw, hw], [0.0, d], [0.0, rail], 0.002);
    k.block([-hw, hw], [0.0, d], [h - rail, h], 0.002);
    let (slats, pitch) = split([-hw, hw], count(w, 0.085, 2, 200));
    k.mat("slats", "wood.oak");
    for x in slats {
        k.block(mid(x, pitch * 0.42), [d * 0.08, d * 0.92], [rail, h - rail], 0.002);
    }
}

/// Easy chair with an open wooden frame and two leather cushions.
fn lounge(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    let r = 0.018f64.min(w * 0.035);
    k.mat("frame", "wood.walnut");
    let (sf, sb) = (h * 0.44, h * 0.33);
    let top = v(0.0, d * 0.09, h * 0.97);
    for s in [-1.0, 1.0] {
        let x = s * (hw - r * 1.3);
        // Front leg and arm in one line, the arm flat and wide; back leg leaning.
        k.limb(&[(v(x, d - r * 2.2, 0.0), r * 0.7), (v(x, d * 0.86, h * 0.64), r)], 10, 1.0);
        k.limb(&[(v(x, r, 0.0), r * 0.7), (v(x, d * 0.3, h * 0.66), r)], 10, 1.0);
        let arm = |y: f64, z: f64, wide: f64| rect(mid(x, wide), [z, z + r * 1.2], y, r * 0.5, 2).iter().map(|p| v(p.x, p.z, p.y)).collect();
        k.skin(
            &[arm(d * 0.2, h * 0.645, r * 1.7), arm(d * 0.34, h * 0.65, r * 2.2), arm(d * 0.8, h * 0.66, r * 2.6), arm(d * 0.93, h * 0.655, r * 2.0)],
            false,
        );
        // Seat rail and back post.
        let i = s * (hw - r * 3.4);
        k.limb(&[(v(i, d * 0.9, sf - r), r), (v(i, d * 0.22, sb - r), r)], 10, 1.0);
        k.limb(&[(v(i, d * 0.27, sb - r * 1.6), r), (v(i, top.y, top.z), r * 0.7)], 10, 1.0);
    }
    for (y, z) in [(d * 0.88, sf - r), (d * 0.27, sb - r)] {
        k.tube(&[v(-hw + r, y, z), v(hw - r, y, z)], r * 0.8, 10);
    }
    for t in [0.35, 0.6, 0.85, 0.97] {
        let p = v(0.0, lerp(d * 0.27, top.y, t), lerp(sb, top.z, t));
        k.tube(&[v(-hw + r * 3.4, p.y, p.z), v(hw - r * 3.4, p.y, p.z)], r * 0.6, 8);
    }
    let (cw, t) = (w - r * 9.5, 0.12f64.min(h * 0.14));
    let slope = ((sf - sb) / (d * 0.66)).atan().to_degrees();
    k.mat_soft("seat", "leather.brown");
    k.at(&[tr(0.0, d * 0.27, sb), rx(slope)], |k| k.soft_by(mid(0.0, cw), [0.0, d * 0.66], [0.0, t], t * 0.36, t * 0.12, 7, &|p| p));
    let lean = ((d * 0.27 - top.y) / (top.z - sb)).atan().to_degrees();
    k.mat_soft("back", "leather.brown");
    k.at(&[tr(0.0, d * 0.29, sb + t * 0.55), rx(lean)], |k| {
        k.soft_by(mid(0.0, cw), [0.0, t], [t * 0.3, (h - sb) * 0.94], t * 0.36, t * 0.12, 7, &|p| p)
    });
}

/// Rounded top over a shelf, on turned legs.
fn coffee_table(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, t) = (w * 0.5, 0.032f64.min(h * 0.12));
    let corner = w.min(d) * 0.24;
    k.mat("top", "wood.oak");
    k.slab([-hw, hw], [0.0, d], [h - t, h], corner, t * 0.3, 8, 2);
    let inset = corner * 0.42;
    k.slab([-hw + inset, hw - inset], [inset, d - inset], [h * 0.34, h * 0.34 + t * 0.6], corner * 0.7, 0.003, 8, 1);
    k.mat("legs", "metal.black");
    legs(k, mid(0.0, w - 2.4 * inset), [1.2 * inset, d - 1.2 * inset], h - t * 0.9, 0.013f64.min(w * 0.03), 0.0);
}

/// Round top with a raised rim on a stem.
fn side_table(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, cy) = (w * 0.5, d * 0.5);
    let r = hw.min(cy);
    let t = 0.02f64.min(h * 0.08);
    k.at(&[tr(0.0, cy, 0.0), scale(hw / r, cy / r, 1.0)], |k| {
        k.mat("top", "wood.walnut");
        k.lathe(
            0.0,
            0.0,
            &[
                (r * 0.3, h - t * 1.6),
                (r * 0.98, h - t * 1.2),
                (r, h - t),
                (r, h - 0.001),
                (r - 0.002, h),
                (r - 0.008, h),
                (r - 0.01, h - t * 0.4),
                (0.0, h - t * 0.4),
            ],
            48,
        );
        k.mat("legs", "metal.black");
        k.cylinder(0.0, 0.0, [0.0, h - t * 1.5], 0.014f64.min(r * 0.2), 0.0, 16);
        k.lathe(0.0, 0.0, &[(r * 0.68, 0.0), (r * 0.7, 0.003), (r * 0.7, 0.008), (r * 0.66, 0.012), (r * 0.12, 0.018), (r * 0.08, 0.03)], 40);
    });
}

/// Narrow table on two metal frames with a low shelf.
fn console(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, t, s) = (w * 0.5, 0.028f64.min(h * 0.06), 0.024f64.min(d * 0.1));
    k.mat("top", "wood.walnut");
    k.block([-hw, hw], [0.0, d], [h - t, h], 0.003);
    k.block([-hw + s, hw - s], [d * 0.05, d * 0.95], [h * 0.22, h * 0.22 + t * 0.7], 0.002);
    k.mat("legs", "metal.black");
    for x in [-hw + s * 0.9, hw - s * 0.9] {
        for y in [d * 0.06 + s * 0.5, d * 0.94 - s * 0.5] {
            k.block(mid(x, s), mid(y, s), [0.0, h - t], 0.0015);
        }
        k.block(mid(x, s), [d * 0.06 + s, d * 0.94 - s], [0.0, s], 0.0015);
        k.block(mid(x, s), [d * 0.06 + s, d * 0.94 - s], [h - t - s, h - t], 0.0015);
    }
}

/// Case of a low cabinet: top, bottom, sides and dark inside, open at the front, with
/// shelves behind those of its doors that are open.
fn case(k: &mut Kit, x: Span, d: f64, z: Span, wood: &'static str, list: &[Front]) {
    let t = 0.022f64.min((z[1] - z[0]) * 0.08);
    k.mat("frame", wood);
    k.block(x, [0.0, d], [z[1] - t, z[1]], 0.002);
    k.block(x, [0.0, d], [z[0], z[0] + t], 0.002);
    for s in [[x[0], x[0] + t], [x[1] - t, x[1]]] {
        k.block(s, [0.0, d], [z[0] + t, z[1] - t], 0.0015);
    }
    let room = Room { x: [x[0] + t, x[1] - t], y: [0.002, d - 0.03f64.min(d * 0.2)], z: [z[0] + t, z[1] - t] };
    boxes(k, list, room, ("gaps", "wood.dark"), 0.24, &[Keeps::Crockery, Keeps::Books, Keeps::Glasses, Keeps::Papers]);
}

/// Low cabinet with battened doors on slim legs: media unit and sideboard. The doors are its first
/// movers.
pub(super) fn credenza(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (hw, low, t) = (w * 0.5, 0.13f64.min(h * 0.24), 0.022f64.min(h * 0.06));
    let list = fronts(k, [-hw + t, hw - t], [low + t + 0.002, h - t - 0.002], count(w, 0.5, 1, 20), &[1.0], Pull::High);
    case(k, [-hw, hw], d, [low, h], "wood.walnut", &list);
    reeded(k, &list, d - 0.028f64.min(d * 0.15), "wood.walnut");
    k.mat("legs", "metal.black");
    let r = 0.013f64.min(d * 0.05);
    legs(k, mid(0.0, w - 0.2f64.min(w * 0.3)), [d * 0.14, d * 0.84], low + 0.002, r, r);
}

/// Low cabinet and a television standing on it.
fn media_unit(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    credenza(k, w, d, h);
    let tw = (w * 0.72).min(1.9);
    let (th, foot, y) = (tw * 0.5625, tw * 0.035, d * 0.4);
    let z = [h + foot, h + foot + th];
    k.mat("body", "plastic.black");
    k.block(mid(0.0, tw), [y, y + 0.014], z, 0.003);
    k.block(mid(0.0, tw * 0.7), [y - 0.022, y + 0.001], [z[0] + th * 0.06, z[0] + th * 0.55], 0.008);
    for s in [-1.0, 1.0] {
        let x = s * tw * 0.36;
        k.limb(&[(v(x, y + 0.006, z[0] + 0.01), 0.007), (v(x + s * 0.01, y - d * 0.22, h + 0.005), 0.005)], 8, 1.0);
        k.limb(&[(v(x, y + 0.006, z[0] + 0.01), 0.007), (v(x + s * 0.01, y + d * 0.24, h + 0.005), 0.005)], 8, 1.0);
    }
    let edge = 0.007;
    picture(k, "television", mid(0.0, tw - 2.0 * edge), [y + 0.013, y + 0.0155], [z[0] + edge * 1.8, z[1] - edge], 2.0);
}

/// The screen of a television or a computer, dark or with a picture that lights the room. It faces +Y.
pub(super) fn picture(k: &mut Kit, name: &'static str, x: Span, y: Span, z: Span, power: f64) {
    let hold = k.mover(name, MoverKind::Screen, Tie::Free);
    k.mat("screen", "screen");
    k.block(x, y, z, 0.0);
    let (w, h, t) = (x[1] - x[0], z[1] - z[0], 0.0004);
    if hold.share <= 0.0 || w < 0.02 || h < 0.02 {
        return;
    }
    // Sky, a sun over hills, and a strip of words.
    let at = |a: f64| x[0] + w * a;
    let up = |a: f64| z[0] + h * a;
    k.mat("screen.sky", "window.lit.cool");
    k.block([at(0.01), at(0.99)], [y[1], y[1] + t], [up(0.42), up(0.985)], 0.0);
    k.mat("screen.land", "sign.green");
    for (a, b, high) in [(0.01, 0.4, 0.5), (0.4, 0.72, 0.43), (0.72, 0.99, 0.55)] {
        k.block([at(a), at(b)], [y[1], y[1] + 2.0 * t], [up(0.13), up(high)], 0.0);
    }
    k.mat("screen.sun", "sign.amber");
    let r = h * 0.09;
    k.at(&[tr(at(0.68), y[1] + t, up(0.74)), rx(-90.0)], |k| k.cylinder(0.0, 0.0, [0.0, t], r, 0.0, 24));
    k.mat("screen.words", "window.lit.cool");
    for (row, long) in [(0.075, 0.6), (0.03, 0.42)] {
        k.block([at(0.04), at(0.04 + long)], [y[1], y[1] + t], mid(up(row), h * 0.022), 0.0);
    }
    k.at(&[tr((x[0] + x[1]) * 0.5, y[1] + 0.004, (z[0] + z[1]) * 0.5), rx(90.0)], |k| {
        k.panel(v(0.0, 0.0, 0.0), [w, h], power * hold.share, [0.72, 0.86, 1.0]);
    });
}

/// Cabinet with glass doors, glass shelves and a light over the good china.
fn display_cabinet(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, t, foot) = (w * 0.5, 0.024f64.min(w * 0.08).min(h * 0.04), 0.08f64.min(h * 0.08));
    let (out, face) = (0.024f64.min(d * 0.1), d - 0.024f64.min(d * 0.1));
    let list = fronts(k, [-hw, hw], [foot, h], count(w, 0.5, 1, 16), &[1.0], Pull::Hand);
    let light = k.mover("light", MoverKind::Lamp, Tie::Free);
    k.mat("plinth", "metal.black");
    k.block([-hw + t, hw - t], [0.01f64.min(d * 0.1), face - 0.03f64.min(d * 0.2)], [0.0, foot + 0.001], 0.0);
    k.mat("frame", "wood.walnut");
    let r = hollow(k, Room { x: [-hw, hw], y: [0.0, face - 0.002], z: [foot, h] }, t);
    let rows = count(r.high(), 0.36, 1, 10);
    let glass = Room { z: [r.z[0], r.z[1] - 0.03f64.min(r.high() * 0.1)], ..r };
    shelves(
        k,
        glass,
        r.high() / rows as f64,
        ("shelves", "glass"),
        &[Keeps::Crockery, Keeps::Glasses, Keeps::Crockery, Keeps::Glasses, Keeps::Books],
    );
    let glow = Glow { power: 2.0, white: 0.0, on: true }.switched(light);
    k.mat("bulb", glow.material());
    let lamp = 0.012f64.min(r.high() * 0.04);
    k.block([r.x[0] + t, r.x[1] - t], mid(r.y[1] - r.deep() * 0.2, 0.014f64.min(d * 0.06)), [r.z[1] - lamp, r.z[1] + 0.001], 0.0);
    if glow.power > 0.0 {
        k.panel(v(0.0, r.y[1] - r.deep() * 0.2, r.z[1] - lamp - 0.002), [r.wide() * 0.9, 0.014f64.min(d * 0.06)], glow.power, glow.color());
    }
    for f in &list {
        let (x, z) = ([f.x[0] + 0.0015, f.x[1] - 0.0015], [f.z[0] + 0.0015, f.z[1] - 0.0015]);
        let y = [face, face + out * 0.75];
        let left = f.opens_left();
        door(k, f.hold.n, x, y, left, |k| {
            let s = 0.045f64.min((x[1] - x[0]) * 0.18).min((z[1] - z[0]) * 0.1);
            k.mat("doors", "wood.walnut");
            for side in [[x[0], x[0] + s], [x[1] - s, x[1]]] {
                k.block(side, y, z, 0.0015);
            }
            for rail in [[z[0], z[0] + s], [z[1] - s, z[1]]] {
                k.block([x[0] + s, x[1] - s], y, rail, 0.0);
            }
            k.mat("glass", "glass");
            let m = (y[0] + y[1]) * 0.5;
            k.block(
                [x[0] + s - 0.004f64.min(s * 0.3), x[1] - s + 0.004f64.min(s * 0.3)],
                mid(m, 0.004f64.min(out * 0.2)),
                [z[0] + s - 0.004f64.min(s * 0.3), z[1] - s + 0.004f64.min(s * 0.3)],
                0.0,
            );
            k.mat("handles", "brass");
            let at = if left { x[1] - s * 0.5 } else { x[0] + s * 0.5 };
            let l = 0.12f64.min((z[1] - z[0]) * 0.2);
            k.block(mid(at, 0.01f64.min(s * 0.4)), [y[1] - 0.001, d], mid((z[0] + 0.95).min((z[0] + z[1]) * 0.5), l), 0.0);
        });
    }
}

/// Open shelves, about 60 x 35 cm each, with books, boxes and vases.
fn bookcase(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, t) = (w * 0.5, 0.022f64.min(w * 0.06).min(h * 0.05));
    let foot = 0.06f64.min(h * 0.08);
    let columns = count(w, 0.6, 1, 12);
    let rows = count(h - foot, 0.36, 1, 12);
    k.mat("frame", "wood.oak");
    k.block([-hw + 0.002, hw - 0.002], [0.0, 0.008], [foot, h - 0.002], 0.0);
    let step = (w - t) / columns as f64;
    for i in 0..=columns {
        let x = -hw + step * i as f64;
        k.block([x, x + t], [0.004, d], [0.0, h], 0.0015);
    }
    let high = (h - foot - t) / rows as f64;
    for i in 0..columns {
        let x = -hw + t + step * i as f64;
        let span = [x - 0.001, x + step - t + 0.001];
        k.mat("frame", "wood.oak");
        k.block(span, [d * 0.86, d * 0.9], [0.0, foot + 0.001], 0.0);
        for j in 0..=rows {
            let z = foot + high * j as f64;
            k.block(span, [0.004, d - 0.002], [z, z + t], 0.0015);
        }
    }
    let mut rng = Rng::new(w * 7.0 + h);
    let front = d * 0.86;
    for (i, j) in (0..columns).flat_map(|i| (0..rows).map(move |j| (i, j))) {
        let x = [-hw + t + step * i as f64 + 0.004, -hw + step * (i + 1) as f64 - 0.004];
        let (z, free, wide) = (foot + high * j as f64 + t, high - t, x[1] - x[0]);
        let cx = (x[0] + x[1]) * 0.5;
        match (i + 2 * j + j / 2) % 4 {
            0 => standing_books(k, x, front, d * 0.72, z, free * 0.94, &mut rng),
            1 => {
                standing_books(k, [x[0], x[0] + wide * 0.58], front, d * 0.72, z, free * 0.9, &mut rng);
                vase(k, x[0] + wide * 0.79, d * 0.5, z, free * rng.f(0.5, 0.75), (wide * 0.15).min(d * 0.35), rng.f(0.0, 3.0) as usize);
            }
            2 => {
                book_pile(k, x[0] + wide * 0.3, d * 0.52, z, 3, ((wide * 0.46).min(0.27), d * 0.6), (free * 0.14).min(0.035), &mut rng);
                standing_books(k, [x[0] + wide * 0.62, x[1]], front, d * 0.72, z, free * 0.9, &mut rng);
            }
            _ => {
                k.mat("boxes", "fabric.cream");
                let l = (wide * 0.44).min(0.34);
                for s in [-0.5, 0.5] {
                    k.block(mid(cx + s * (l + 0.012), l), [d * 0.14, front], [z, z + (free * 0.62).min(0.24)], 0.006);
                }
            }
        }
    }
}

/// Vases of three shapes. Part "vase".
pub(super) fn vase(k: &mut Kit, x: f64, y: f64, z: f64, h: f64, r: f64, shape: usize) {
    const SHAPES: [&[(f64, f64)]; 3] = [
        // Bottle, bowl-shaped, and slender cylinder: (radius, height) as shares.
        &[
            (0.55, 0.0),
            (0.62, 0.01),
            (0.95, 0.22),
            (1.0, 0.36),
            (0.86, 0.52),
            (0.42, 0.7),
            (0.3, 0.82),
            (0.34, 0.97),
            (0.38, 1.0),
            (0.32, 1.0),
            (0.24, 0.84),
            (0.3, 0.7),
            (0.0, 0.6),
        ],
        &[
            (0.42, 0.0),
            (0.46, 0.012),
            (0.82, 0.3),
            (1.0, 0.6),
            (0.94, 0.84),
            (0.72, 0.985),
            (0.7, 1.0),
            (0.66, 0.99),
            (0.84, 0.8),
            (0.6, 0.3),
            (0.0, 0.2),
        ],
        &[(0.6, 0.0), (0.64, 0.012), (0.68, 0.4), (0.74, 0.99), (0.72, 1.0), (0.66, 1.0), (0.64, 0.98), (0.58, 0.3), (0.0, 0.26)],
    ];
    k.mat_soft("vase", "ceramic");
    let profile: Vec<(f64, f64)> = SHAPES.iter().cycle().nth(shape).unwrap_or(&SHAPES[0]).iter().map(|(a, b)| (a * r, z + b * h)).collect();
    k.turned(x, y, &profile, 32);
}

/// Stone surround with a mantel; a fire burns on the grate.
fn fireplace(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    let t = 0.055f64.min(h * 0.07);
    let hearth = 0.05f64.min(h * 0.06);
    let (open_w, open_h) = (w * 0.27, h * 0.62);
    let y = [0.0, d * 0.72];
    k.mat("frame", "marble.white");
    k.block([-hw, hw], [0.0, d], [h - t, h], 0.004);
    k.block([-hw + d * 0.04, hw - d * 0.04], [0.0, d * 0.9], [h - t * 1.6, h - t], 0.003);
    k.block([-hw, hw], [0.0, d], [0.0, hearth], 0.004);
    for s in [[-hw + d * 0.12, -open_w], [open_w, hw - d * 0.12]] {
        k.block(s, y, [hearth, h - t * 1.6], 0.003);
        k.block(mid((s[0] + s[1]) * 0.5, (s[1] - s[0]) * 0.72), [y[1], y[1] + d * 0.06], [hearth, h - t * 1.6], 0.003);
    }
    k.block([-open_w, open_w], y, [open_h, h - t * 1.6], 0.003);
    // Lining of the firebox.
    k.mat("firebox", "concrete.dark");
    k.block([-open_w, open_w], [0.0, 0.02], [hearth, open_h], 0.0);
    let b = 0.018f64.min(open_w * 0.1);
    for s in [[-open_w, -open_w + b], [open_w - b, open_w]] {
        k.block(s, [0.02, y[1] + 0.006], [hearth, open_h], 0.001);
    }
    k.block([-open_w, open_w], [0.02, y[1] + 0.006], [open_h - b, open_h], 0.001);
    k.mat("grate", "metal.black");
    let (g, gz) = (open_w * 0.66, hearth + 0.05f64.min(h * 0.05));
    let r = 0.006f64.min(h * 0.008);
    for x in split([-g, g], 9).0 {
        k.pipe(&[v(x, d * 0.18, gz + r * 5.0), v(x, d * 0.18, gz), v(x, d * 0.58, gz), v(x, d * 0.58, gz + r * 7.0)], r, r * 3.0);
    }
    for y in [d * 0.24, d * 0.52] {
        k.block(mid(0.0, 2.0 * g), mid(y, r * 2.0), [hearth, gz], 0.0);
    }
    k.mat("logs", "bark");
    let l = (d * 0.075).min(open_h * 0.09);
    for (x, y, z, turn, s) in [(0.0, 0.29, 0.9, 4.0, 1.0), (0.03, 0.47, 0.85, -5.0, 0.95), (-0.02, 0.38, 2.45, 14.0, 0.85)] {
        k.at(&[tr(x * open_w, y * d, gz + l * z), rz(turn)], |k| {
            k.limb(&[(v(-g * 0.85 * s, 0.0, 0.0), l * 0.9), (v(-g * 0.2, 0.006, 0.004), l), (v(g * 0.85 * s, 0.0, 0.0), l * 0.84)], 9, 1.0)
        });
    }
    // Tongues of fire: broad and low behind, slender in front, each twisted a little.
    k.mat_soft("fire", "flame");
    let mut rng = Rng::new(5.0);
    for x in split([-g * 0.6, g * 0.6], 9).0 {
        let tall = (open_h - gz) * rng.f(0.3, 0.62) * (1.0 - (x / g).abs() * 0.6);
        let (r, y, z) = (l * rng.f(0.5, 0.95), d * rng.f(0.3, 0.46), gz + l * 2.2);
        let mut lean = || rng.f(-0.5, 0.5) * l;
        let (a, b, c) = (lean(), lean(), lean());
        let at = |t: f64, q: f64, s: f64| (v(x + q, y, z + tall * t), r * s);
        k.limb(
            &[
                at(0.0, 0.0, 0.5),
                at(0.14, a * 0.3, 0.95),
                at(0.3, a * 0.6, 0.9),
                at(0.5, a, 0.6),
                at(0.7, b, 0.36),
                at(0.87, b + c, 0.15),
                at(1.0, c, 0.02),
            ],
            8,
            0.6,
        );
    }
}

/// Upright piano: tall case, keyboard shelf on two legs, pedals.
fn piano(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, t) = (w * 0.5, 0.035f64.min(w * 0.05));
    let (body, key) = (d * 0.58, h * 0.6);
    k.mat("body", "lacquer.dark");
    for s in [[-hw, -hw + t], [hw - t, hw]] {
        k.block(s, [0.0, body], [0.0, h - t], 0.004);
        // Arms beside the keyboard, and their legs.
        k.block(s, [body - 0.01, d], [key - t * 1.6, key + t * 0.6], 0.006);
        k.leg(v((s[0] + s[1]) * 0.5, d - t * 0.9, key - t * 1.5), v((s[0] + s[1]) * 0.5, d - t * 0.9, 0.03), t * 0.95, t * 0.8);
        k.block(s, [body * 0.5, d], [0.0, 0.05f64.min(h * 0.05)], 0.005);
    }
    k.block([-hw, hw], [0.0, body + 0.012], [h - t * 0.7, h], 0.005);
    k.block([-hw + t, hw - t], [0.0, body - 0.03], [0.05, h - t * 0.7], 0.0);
    // Lower and upper panel, key bed, fallboard turned up, music desk.
    k.block([-hw + t + 0.003, hw - t - 0.003], [body - 0.031, body - 0.012], [h * 0.1, key - t * 1.7], 0.003);
    k.block([-hw + t + 0.003, hw - t - 0.003], [body - 0.031, body - 0.006], [key + t * 2.6, h - t * 0.8], 0.003);
    k.block([-hw + t * 0.9, hw - t * 0.9], [body - 0.02, d - 0.006], [key - t * 1.5, key - t * 0.5], 0.004);
    let inner = [-hw + t * 1.6, hw - t * 1.6];
    for s in [[-hw + t, inner[0]], [inner[1], hw - t]] {
        k.block(s, [body - 0.02, d - 0.008], [key - t * 0.5, key + t * 0.25], 0.003);
    }
    k.at(&[tr(0.0, body + 0.004, key + t * 0.4), rx(12.0)], |k| k.block(inner, [-0.012, 0.0], [0.0, t * 3.0], 0.003));
    k.at(&[tr(0.0, body + 0.05, key + t * 3.0), rx(14.0)], |k| k.block(mid(0.0, w * 0.6), [-0.012, 0.0], [0.0, h * 0.18], 0.003));
    k.block(mid(0.0, w * 0.6), [body - 0.01, body + 0.075], [key + t * 2.8, key + t * 3.1], 0.002);
    // Seven white keys and five black ones to the octave.
    let whites = count(inner[1] - inner[0], 0.0235, 7, 140);
    let (keys, step) = split(inner, whites);
    let (front, bed) = (d - 0.016, key - t * 0.5);
    for (i, x) in keys.enumerate() {
        k.mat("keys", "ceramic");
        k.block(mid(x, step - 0.001), [body + 0.002, front], [bed, bed + 0.02], 0.0);
        if ![2, 6].contains(&(i % 7)) && i + 1 < whites {
            k.mat("keys.black", "plastic.black");
            k.block(mid(x + step * 0.5, step * 0.5), [body + 0.002, front - (front - body) * 0.36], [bed + 0.019, bed + 0.031], 0.0015);
        }
    }
    k.mat("pedals", "brass");
    for x in [-1.0, 0.0, 1.0] {
        k.slab(mid(x * w * 0.05, w * 0.017), [body - 0.03, body + d * 0.1], [h * 0.035, h * 0.035 + 0.01], w * 0.008, 0.003, 4, 1);
    }
}
