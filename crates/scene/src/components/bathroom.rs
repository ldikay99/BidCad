//! Sanitary fixtures and what hangs on bathroom walls. Taps are at the wall side.

use super::build::Args;
use super::fittings::{basin, door, drain, drawer, reach, tap};
use super::inside::{Keeps, Room, hollow, tray};
use super::kit::{Hold, Kit, Ring, Span, bend, count, egg, lerp, mid, oval, rect, rx, split, tr, v};
use crate::moving::{MoverKind, Step, Tie, Way};

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    match id {
        "toilet" => toilet(k, w, d, h),
        "bidet" => bidet(k, w, d, h),
        "vanity" => vanity(k, w, d, h, a.count("basins").max(1), a.get("mirror_h")),
        "basin" => wall_basin(k, w, d, h),
        "shower" => shower(k, w, d, h, a.count("doors") == 1),
        "bathtub" => bathtub(k, w, d, h),
        "bathtub.builtin" => builtin_bathtub(k, w, d, h),
        "urinal" => urinal(k, w, d, h),
        "towel.rail" => towel_rail(k, w, d, h),
        _ => mirror(k, "frame", [-w * 0.5, w * 0.5], d, [0.0, h]),
    }
}

/// A section of a bowl that is straight at the wall and round in front: half-width, back, front.
fn bowl_ring(z: f64, half: f64, y: Span) -> Ring {
    let cy = lerp(y[0], y[1], 0.42);
    egg(0.0, cy, z, half, [cy - y[0], y[1] - cy], 2.35, 36)
}

/// Close-coupled: cistern against the wall, bowl in front, lid down.
fn toilet(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (tank, rim) = (d * 0.26, h * 0.5);
    let lid = k.mover("lid", MoverKind::Lid, Tie::Free);
    let seat = k.mover("seat", MoverKind::Lid, Tie::Inside(lid.n));
    k.mat("body", "ceramic");
    // The foot is narrower than the rim and goes back to the wall.
    let mut rings = vec![
        bowl_ring(0.0, hw * 0.62, [d * 0.06, d * 0.8]),
        bowl_ring(0.006, hw * 0.64, [d * 0.055, d * 0.81]),
        bowl_ring(rim * 0.45, hw * 0.68, [d * 0.05, d * 0.84]),
        bowl_ring(rim * 0.8, hw * 0.88, [d * 0.045, d * 0.94]),
        bowl_ring(rim * 0.95, hw * 0.94, [d * 0.04, d * 0.965]),
        bowl_ring(rim, hw * 0.93, [d * 0.045, d * 0.96]),
    ];
    // Under the lid, from the rim down to the water.
    let well = |z: f64, s: f64| {
        let (c, half) = (d * 0.64, d * 0.27 * s);
        bowl_ring(z, hw * 0.66 * s, [c - half, c + half])
    };
    if lid.inside {
        rings.extend([well(rim, 1.0), well(rim * 0.94, 0.97), well(rim * 0.72, 0.8), well(rim * 0.52, 0.46), well(rim * 0.5, 0.1)]);
    }
    k.skin(&rings, false);
    if lid.inside {
        k.mat("water", "water");
        k.skin(&[well(rim * 0.505, 0.3), well(rim * 0.6, 0.55)], false);
        k.mat("body", "ceramic");
    }
    k.block([-hw * 0.8, hw * 0.8], [0.01, tank], [rim * 0.55, rim * 1.02], 0.012);
    let top = h - 0.004;
    k.slab([-hw, hw], [0.0, tank], [rim * 1.02, top - 0.032f64.min(h * 0.05)], 0.03f64.min(w * 0.1), 0.012, 4, 2);
    k.slab([-hw - 0.0, hw], [0.0, tank + 0.006], [top - 0.031f64.min(h * 0.048), top], 0.03f64.min(w * 0.1), 0.008, 4, 2);
    // Seat and lid, 3 mm apart.
    let y = [tank + 0.015, d];
    let t = 0.018f64.min(h * 0.03);
    let sheet = |k: &mut Kit, z: Span, i: f64, back: f64, hole: bool| {
        let ring = |z: f64, i: f64| bowl_ring(z, hw * 0.97 - i, [back + i, y[1] - i]);
        let e = (z[1] - z[0]) * 0.4;
        let mut rings = vec![ring(z[0], i + e), ring(z[0] + e, i), ring(z[1] - e, i), ring(z[1], i + e * 1.4)];
        if hole {
            rings.extend([well(z[1], 0.94), well(z[1] - e, 0.88), well(z[0], 0.9)]);
        }
        k.mat("seat", "plastic.white");
        k.skin(&rings, hole);
    };
    // Both turn up to the cistern about their upper edge at the back.
    let mut up = |hold: Hold, z: Span, i: f64, back: f64, hole: bool| {
        let way = Way::Turn { pin: v(0.0, back + i, z[1]), axis: v(1.0, 0.0, 0.0), from: 0.0, to: std::f64::consts::FRAC_PI_2 };
        k.hang(vec![Step::new(hold.n, way)], |k| sheet(k, z, i, back, hole));
    };
    // The seat begins farther in front, for the lid that stands behind it when both are up.
    up(seat, [rim + 0.002, rim + t], 0.004, y[0] + t, lid.inside);
    up(lid, [rim + t + 0.003, rim + 2.0 * t + 0.003], 0.0, y[0], false);
    k.mat("metal", "chrome");
    for s in [-1.0, 1.0] {
        k.cylinder(s * hw * 0.42, y[0] - 0.002, [rim + 0.002, rim + 2.0 * t], 0.011f64.min(w * 0.03), 0.002, 12);
    }
    let r = 0.022f64.min(tank * 0.2);
    k.cylinder(0.0, tank * 0.5, [top - 0.001, h], r, 0.0015, 24);
    k.cylinder(0.0, tank * 0.5, [h - 0.0005, h + 0.001], r * 0.55, 0.0, 20);
}

/// Bowl with an open basin and a tap at the wall.
fn bidet(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let y = [0.0, d];
    k.mat("body", "ceramic");
    let deck = d * 0.27;
    let inner = [deck, d - 0.035f64.min(d * 0.08)];
    let hx = hw - 0.035f64.min(w * 0.1);
    let hole = |z: f64, s: f64| {
        let c = (inner[0] + inner[1]) * 0.5;
        let half = (inner[1] - inner[0]) * 0.5 * s;
        bowl_ring(z, hx * s, [c - half, c + half])
    };
    k.skin(
        &[
            bowl_ring(0.0, hw * 0.62, [0.02, d * 0.78]),
            bowl_ring(0.006, hw * 0.64, [0.015, d * 0.79]),
            bowl_ring(h * 0.45, hw * 0.7, [0.01, d * 0.84]),
            bowl_ring(h * 0.8, hw * 0.93, [0.002, d * 0.95]),
            bowl_ring(h * 0.96, hw, y),
            bowl_ring(h, hw - 0.012, [0.012, d - 0.012]),
            hole(h, 1.03),
            hole(h - 0.012, 1.0),
            hole(h * 0.72, 0.88),
            hole(h * 0.62, 0.6),
            hole(h * 0.6, 0.15),
        ],
        false,
    );
    drain(k, 0.0, (inner[0] + inner[1]) * 0.48, h * 0.6, 0.022f64.min(w * 0.08));
    tap(k, 0.0, deck * 0.52, h - 0.002, 0.13f64.min(h * 0.4), deck * 0.75, "chrome");
}

/// Hanging cabinet with drawers, one or more basins let into the top, and a mirror above each,
/// `glass` high; a low one hangs lower, and there is none below 20 cm.
fn vanity(k: &mut Kit, w: f64, d: f64, h: f64, basins: usize, glass: f64) {
    let hw = w * 0.5;
    let (t, low) = (0.03f64.min(h * 0.06), h * 0.42);
    let face = d - 0.026f64.min(d * 0.1);
    let columns = count(w, 0.7, 1, 12).max(basins);
    let (cells, step) = split([-hw + 0.004, hw - 0.004], columns);
    let middle = lerp(low, h - t, 0.48);
    let mut list: Vec<(f64, usize, Hold)> = Vec::with_capacity(columns * 2);
    for x in cells {
        list.extend([0, 1].map(|row| (x, row, k.mover("drawer", MoverKind::Drawer, Tie::Free))));
    }
    let seen = list.iter().any(|l| l.2.inside);
    k.mat("frame", "wood.oak");
    let floor = h - t - 0.13f64.min(h * 0.2);
    if seen {
        hollow(k, Room { x: [-hw + 0.004, hw - 0.004], y: [0.0, face - 0.002], z: [low, floor] }, 0.014);
    } else {
        k.block([-hw + 0.004, hw - 0.004], [0.0, face - 0.002], [low, floor], 0.002);
    }
    for x in [[-hw + 0.004, -hw + 0.022], [hw - 0.022, hw - 0.004]] {
        k.block(x, [0.0, face - 0.002], [floor, h - t], 0.0);
    }
    k.block([-hw + 0.022, hw - 0.022], [face - 0.02, face - 0.002], [floor, h - t], 0.0);
    // Handleless fronts: a dark groove under the top and between the drawers.
    k.mat("gaps", "wood.dark");
    if seen {
        k.block([-hw + 0.006, hw - 0.006], [face - 0.003, face], mid(middle, 0.012), 0.0);
    } else {
        k.block([-hw + 0.006, hw - 0.006], [face - 0.003, face], [low + 0.004, h - t - 0.002], 0.0);
    }
    let long = (face - 0.03) * 0.85;
    for (x, row, hold) in list {
        let z = if row == 0 { [low, middle - 0.006] } else { [middle + 0.006, h - t - 0.016] };
        let own = mid(x, step - 0.003);
        drawer(k, hold.n, reach(long), |k| {
            k.mat("doors", "wood.oak");
            k.block(own, [face, d - 0.006], z, 0.002);
            if hold.inside {
                // The upper one goes under the bowl.
                let i = 0.02f64.min(step * 0.06);
                let top = if row == 0 { z[1] } else { floor.min(z[1]) - 0.004 };
                let room = Room { x: [own[0] + i, own[1] - i], y: [face - long, face], z: [z[0] + 0.016f64.min((z[1] - z[0]) * 0.1), top] };
                tray(k, room, if row == 0 { Keeps::Towels } else { Keeps::Papers });
            }
        });
    }
    let (across, step) = split([-hw, hw], basins);
    for x in across {
        let cell = mid(x, step);
        let (bw, bd) = ((step * 0.7).min(0.52), (d * 0.62).min(0.34));
        let (bx, by) = (mid(x, bw), mid(d * 0.55, bd));
        k.mat("top", "quartz");
        k.frame(cell, [0.0, d], [h - t, h], bx, by, 0.05, 0.002);
        k.mat("basin", "ceramic");
        let deep = 0.11f64.min(h * 0.17);
        basin(k, [bx[0] - 0.012, bx[1] + 0.012], [by[0] - 0.012, by[1] + 0.012], h - t + 0.001, deep, 0.06, 0.012, 0.86);
        drain(k, x, d * 0.55, h - t - deep, 0.024f64.min(bd * 0.15));
        tap(k, x, by[0] * 0.5, h, 0.2, bd * 0.45 + by[0] * 0.5, "metal.black");
        if glass >= 0.2 {
            let low = h + lerp(0.12, 0.28, ((glass - 0.3) / 0.4).clamp(0.0, 1.0)).min(h * 0.33);
            mirror(k, "metal", mid(x, (step - 0.06).min(1.1)), 0.026f64.min(d * 0.1), [low, low + glass]);
        }
    }
}

/// Mirror in a slim metal frame, facing +Y.
fn mirror(k: &mut Kit, rim: &'static str, x: Span, d: f64, z: Span) {
    let (w, h) = (x[1] - x[0], z[1] - z[0]);
    let e = 0.012f64.min(w * 0.06).min(h * 0.06);
    let r = 0.03f64.min(w * 0.12).min(h * 0.12);
    // Both are drawn lying down and set upright.
    let up = [tr(0.0, d, 0.0), rx(-90.0)];
    k.mat(rim, "metal.black");
    let flat = [-z[1], -z[0]];
    k.at(&up, |k| k.frame(x, flat, [-d, 0.0], [x[0] + e, x[1] - e], [flat[0] + e, flat[1] - e], r, d * 0.1));
    k.mat("mirror", "mirror");
    k.at(&up, |k| k.slab([x[0] + e * 0.9, x[1] - e * 0.9], [flat[0] + e * 0.9, flat[1] - e * 0.9], [-d * 0.7, -d * 0.12], r * 1.1, 0.0, 4, 1));
}

/// Basin on a pedestal. `h` is the height of its rim.
fn wall_basin(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let deep = 0.17f64.min(h * 0.25);
    k.mat("body", "ceramic");
    let ring = |z: f64, half: f64, y: Span, e: f64| {
        let cy = lerp(y[0], y[1], 0.5);
        egg(0.0, cy, z, half, [cy - y[0], y[1] - cy], e, 40)
    };
    let hole = |z: f64, s: f64, e: f64| {
        let (cy, b) = (d * 0.57, d * 0.36 * s);
        ring(z, hw * 0.84 * s, [cy - b, cy + b], e)
    };
    k.skin(
        &[
            ring(h - deep, hw * 0.33, [d * 0.14, d * 0.58], 2.6),
            ring(h - deep * 0.8, hw * 0.56, [d * 0.04, d * 0.72], 2.6),
            ring(h - deep * 0.4, hw * 0.88, [0.0, d * 0.94], 3.2),
            ring(h - deep * 0.16, hw, [0.0, d], 3.6),
            ring(h - 0.006, hw, [0.0, d], 3.6),
            ring(h, hw - 0.006, [0.006, d - 0.006], 3.6),
            hole(h, 1.02, 2.8),
            hole(h - 0.008, 1.0, 2.8),
            hole(h - deep * 0.5, 0.86, 2.5),
            hole(h - deep * 0.72, 0.55, 2.2),
            hole(h - deep * 0.76, 0.1, 2.0),
        ],
        false,
    );
    let post = |z: f64, s: f64| ring(z, hw * 0.3 * s, [d * 0.36 - d * 0.2 * s, d * 0.36 + d * 0.2 * s], 2.6);
    k.skin(
        &[
            post(0.0, 1.16),
            post(0.02, 1.16),
            post(h * 0.16, 0.92),
            post(h * 0.5, 0.82),
            post(h - deep * 1.5, 0.92),
            post(h - deep * 1.05, 1.13),
            post(h - deep * 0.9, 1.16),
        ],
        false,
    );
    drain(k, 0.0, d * 0.57, h - deep * 0.76, 0.022f64.min(w * 0.05));
    tap(k, 0.0, d * 0.11, h - 0.001, 0.17, d * 0.3, "chrome");
}

/// Tray, glass on the front and on the +X side, rain shower on the back wall. Its door turns or,
/// with `slides`, runs behind the fixed glass.
fn shower(k: &mut Kit, w: f64, d: f64, h: f64, slides: bool) {
    let hw = w * 0.5;
    let base = 0.045f64.min(h * 0.04);
    k.mat("tray", "ceramic");
    let e = 0.045f64.min(w * 0.08);
    let ring = |z: f64, i: f64, c: f64| rect([-hw + i, hw - i], [i, d - i], z, c, 4);
    k.skin(
        &[
            ring(0.0, 0.0, 0.01),
            ring(base - 0.004, 0.0, 0.01),
            ring(base, 0.004, 0.008),
            ring(base, e, 0.03),
            ring(base - 0.016f64.min(base * 0.4), e + 0.01, 0.025),
            ring(base - 0.018f64.min(base * 0.45), w.min(d) * 0.46, 0.0),
        ],
        false,
    );
    k.mat("drain", "chrome");
    let r = 0.055f64.min(w * 0.1);
    k.slab(mid(0.0, r * 2.0), mid(d * 0.24, r * 2.0), [base * 0.5, base - 0.008f64.min(base * 0.2)], 0.004, 0.001, 2, 1);
    // Glass 8 mm thick; the door on the front opens beside a fixed part.
    let (g, gx, gy) = (0.008, hw - 0.022f64.min(w * 0.05), d - 0.022f64.min(d * 0.05));
    let z = [base, h - 0.02];
    let post = if slides { 0.0 } else { -hw + w * 0.34 };
    k.mat("glass", "glass");
    k.block(mid(gx, g), [0.012, gy - g * 0.7], z, 0.0);
    k.block([-hw + 0.012, post - 0.003], mid(gy, g), z, 0.0);
    let hold = k.mover("door", MoverKind::Leaf, Tie::Free);
    let leaf = [post + if slides { -0.03f64.min(w * 0.03) } else { 0.003 }, gx - g * 0.7];
    let behind = gy - 0.016f64.min(d * 0.04);
    let pane = |k: &mut Kit| {
        k.mat("glass", "glass");
        k.block(leaf, mid(if slides { behind } else { gy }, g), [z[0] + 0.012, z[1]], 0.0);
        k.mat("handles", "metal.black");
        let hx = gx - 0.09f64.min(w * 0.12);
        if slides {
            // On the inside of the glass: it passes behind the fixed pane.
            return k.block(mid(hx, 0.02f64.min(w * 0.03)), mid(behind - g * 1.4, g * 1.6), [h * 0.4, h * 0.56], 0.002);
        }
        let grip = [v(hx, d - 0.006, h * 0.44), v(hx, d - 0.006, h * 0.56)];
        k.tube(&grip, 0.006, 8);
        k.tube(&[v(hx, gy, h * 0.45), v(hx, d - 0.006, h * 0.45)], 0.005, 8);
        k.tube(&[v(hx, gy, h * 0.55), v(hx, d - 0.006, h * 0.55)], 0.005, 8);
    };
    if slides {
        let by = -(hw + leaf[0] - 0.02f64.min(w * 0.03));
        k.hang(vec![Step::new(hold.n, Way::Slide { by: v(by, 0.0, 0.0) })], pane);
    } else {
        door(k, hold.n, leaf, mid(gy, g), true, pane);
    }
    k.mat("metal", "metal.black");
    let p = 0.012f64.min(w * 0.02);
    for (x, y) in [(gx, p), (-hw + p, gy), (gx, gy)] {
        k.block(mid(x, p * 1.8), mid(y, p * 1.8), [base - 0.001, h], 0.002);
    }
    k.block([-hw, gx + p * 0.9], mid(gy, p * 1.8), [h - p * 1.6, h], 0.002);
    k.block(mid(gx, p * 1.8), [0.0, gy], [h - p * 1.6, h], 0.002);
    for z in [0.22, 0.8] {
        k.block(mid(post, 0.05f64.min(w * 0.08)), mid(gy, g * 2.6), mid(h * z, 0.05f64.min(h * 0.03)), 0.003);
    }
    // Riser from the mixer to the rain head, hand shower beside it.
    k.mat("tap", "metal.black");
    let (y, r) = (0.045f64.min(d * 0.05), 0.011f64.min(w * 0.02));
    let (mix, up, out) = (h * 0.5, h * 0.955, d * 0.36);
    k.pipe(&[v(0.0, y, mix), v(0.0, y, up), v(0.0, out, up), v(0.0, out, up - 0.03)], r, 0.05);
    let head = 0.12f64.min(w * 0.2).min(d * 0.14);
    k.lathe(0.0, out, &[(head, up - 0.042), (head, up - 0.036), (head * 0.3, up - 0.028), (r, up - 0.02)], 36);
    k.tube(&[v(-0.075f64.max(-w * 0.12), y, mix), v(0.075f64.min(w * 0.12), y, mix)], r * 1.9, 14);
    for z in [mix * 1.1, h * 0.86] {
        k.tube(&[v(0.0, 0.0, z), v(0.0, y, z)], r * 0.8, 8);
    }
    let hand = v(0.0, y + 0.03, h * 0.7);
    k.limb(
        &[
            (hand - v(0.0, 0.0, 0.09), r * 0.8),
            (hand + v(0.0, 0.0, 0.08), r),
            (hand + v(0.0, 0.03, 0.13), r * 2.6),
            (hand + v(0.0, 0.045, 0.135), r * 2.8),
        ],
        14,
        1.0,
    );
    k.tube(&[v(0.0, y, hand.z), hand], r * 1.3, 8);
    k.tube(
        &bend(&[hand - v(0.0, 0.0, 0.09), v(0.02, y + 0.05, mix - 0.3f64.min(h * 0.16)), v(0.05f64.min(w * 0.08), y + 0.01, mix)], 0.2),
        r * 0.5,
        6,
    );
}

/// Oval tub that widens to its rim, with a standing tap at the wall.
fn bathtub(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let cy = d * 0.5;
    let t = 0.028f64.min(w * 0.03);
    let ring = |z: f64, s: f64, i: f64| oval(0.0, cy, z, hw * s - i, cy * (s * 1.3 - 0.3).max(0.3) - i, 2.5, 48);
    k.mat("body", "ceramic");
    k.skin(
        &[
            ring(0.0, 0.8, 0.012),
            ring(0.012, 0.8, 0.0),
            ring(h * 0.25, 0.81, 0.0),
            ring(h * 0.6, 0.88, 0.0),
            ring(h * 0.9, 0.975, 0.0),
            ring(h - 0.012, 1.0, 0.0),
            ring(h - 0.003, 1.0, 0.002),
            ring(h, 1.0, t * 0.4),
            ring(h - 0.004, 1.0, t),
            ring(h * 0.85, 0.96, t),
            ring(h * 0.5, 0.86, t),
            ring(h * 0.3, 0.78, t),
            ring(h * 0.21, 0.68, t),
            ring(h * 0.18, 0.5, t),
            ring(h * 0.175, 0.12, 0.0),
        ],
        false,
    );
    drain(k, 0.0, cy, h * 0.176, 0.026f64.min(d * 0.05));
    k.mat("tap", "metal.black");
    let (x, r) = (hw * 0.8, 0.013f64.min(d * 0.025));
    let (y, top) = (r * 1.6, h + 0.2f64.min(h * 0.35));
    k.cylinder(x, r * 3.0, [0.0, 0.01], r * 3.0, 0.002, 20);
    k.pipe(&[v(x, y, 0.0), v(x, y, top), v(x - hw * 0.1, y + d * 0.24, top), v(x - hw * 0.1, y + d * 0.24, top - 0.04)], r, 0.03);
    k.cylinder(x, y + r * 0.8, [h * 0.95, h * 1.12], r * 1.8, 0.003, 16);
}

/// Tub in a tiled surround with a flat front.
fn builtin_bathtub(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (rim, t) = (0.03f64.min(h * 0.08), 0.065f64.min(d * 0.12));
    k.mat("frame", "tile.white");
    k.block([-hw, hw], [d - 0.03f64.min(d * 0.08), d - 0.004], [0.0, h - rim], 0.002);
    k.block([-hw, hw], [0.0, 0.012], [0.0, h - rim], 0.0);
    for x in [[-hw, -hw + 0.012], [hw - 0.012, hw]] {
        k.block(x, [0.012, d - 0.03f64.min(d * 0.08)], [0.0, h - rim], 0.0);
    }
    k.mat("body", "ceramic");
    let ring = |z: f64, i: f64, c: f64| rect([-hw + i, hw - i], [i, d - i], z, c, 6);
    // The inside slopes at the head end (+X).
    let hole = |z: f64, i: f64, head: f64| rect([-hw + t + i, hw - t - i - head], [t + i, d - t - i], z, (d * 0.2).min(0.16), 6);
    let e = 0.006f64.min(rim * 0.3);
    k.skin(
        &[
            ring(h * 0.2, d * 0.07, 0.05),
            ring(h - rim, 0.02f64.min(d * 0.04), 0.02),
            ring(h - rim, 0.0, e),
            ring(h - e, 0.0, e),
            ring(h, e, 0.0),
            hole(h, -e, 0.0),
            hole(h - e, 0.0, 0.0),
            hole(h * 0.6, d * 0.03, w * 0.05),
            hole(h * 0.32, d * 0.06, w * 0.12),
            hole(h * 0.25, d * 0.1, w * 0.16),
            hole(h * 0.24, d * 0.2, w * 0.24),
        ],
        false,
    );
    let x = -hw + t + d * 0.25;
    drain(k, x, d * 0.5, h * 0.24, 0.026f64.min(d * 0.05));
    k.mat("tap", "chrome");
    let (y, r) = (t * 0.55, 0.014f64.min(t * 0.3));
    let tx = -hw + w * 0.24;
    k.pipe(&[v(tx, y, h - 0.001), v(tx, y, h + 0.09), v(tx, y + d * 0.2, h + 0.085), v(tx, y + d * 0.2, h + 0.05)], r, 0.04);
    for s in [-1.0, 1.0] {
        let x = tx + s * 0.09f64.min(w * 0.08);
        k.cylinder(x, y, [h - 0.001, h + 0.03], r * 1.2, 0.002, 16);
        k.cylinder(x, y, [h + 0.028, h + 0.055], r * 1.7, 0.004, 16);
    }
}

/// Wall urinal: deep bowl below, shield above. Its lowest point is at z = 0.
fn urinal(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let t = 0.03f64.min(w * 0.1).min(d * 0.1);
    let ring = |z: f64, half: f64, depth: f64, i: f64| {
        let back = if i > 0.0 { t } else { 0.0 };
        let cy = lerp(back, depth - i, 0.35);
        egg(0.0, cy, z, half - i, [cy - back, depth - i - cy], 2.7, 36)
    };
    let lip = h * 0.42;
    k.mat("body", "ceramic");
    k.skin(
        &[
            ring(0.0, hw * 0.45, d * 0.45, 0.0),
            ring(h * 0.05, hw * 0.62, d * 0.62, 0.0),
            ring(h * 0.2, hw * 0.86, d * 0.88, 0.0),
            ring(lip - 0.02, hw * 0.97, d * 0.99, 0.0),
            ring(lip, hw, d, 0.0),
            ring(lip + 0.004, hw, d, t * 0.4),
            ring(lip - 0.004, hw * 0.98, d, t),
            ring(h * 0.22, hw * 0.84, d * 0.86, t),
            ring(h * 0.12, hw * 0.55, d * 0.6, t),
            ring(h * 0.11, hw * 0.16, d * 0.4, t * 0.2),
        ],
        false,
    );
    // Shield: a wall that wraps forward at both sides and leans out less and less upwards.
    let wrap = |z: f64, half: f64, side: f64| -> Ring {
        let line: Vec<(f64, f64)> = super::kit::spread([-90.0, 90.0], 25)
            .map(|a: f64| {
                let (s, c) = a.to_radians().sin_cos();
                (half * s.signum() * s.abs().powf(0.7), t * 0.55 + side * (1.0 - c.max(0.0).powf(0.7)))
            })
            .collect();
        super::kit::ribbon(&line, t, z)
    };
    let half = hw - t * 0.6;
    k.skin(
        &[
            wrap(lip * 0.7, half * 0.96, d * 0.5),
            wrap(lip * 1.05, half, d * 0.56),
            wrap(h * 0.62, half, d * 0.4),
            wrap(h * 0.8, half * 0.99, d * 0.28),
            wrap(h * 0.96, half * 0.95, d * 0.2),
            wrap(h, half * 0.88, d * 0.16),
        ],
        false,
    );
    k.mat("metal", "chrome");
    k.at(&[tr(0.0, t, h * 0.84), rx(-90.0)], |k| k.cylinder(0.0, 0.0, [-0.001, 0.012], 0.024f64.min(w * 0.08), 0.003, 20));
    drain(k, 0.0, d * 0.24, h * 0.112, 0.022f64.min(w * 0.07));
}

/// Ladder of bars in groups, with a towel over the lower ones.
fn towel_rail(k: &mut Kit, w: f64, d: f64, h: f64) {
    let r = 0.012f64.min(w * 0.05).min(d * 0.12);
    let (hx, y) = (w * 0.5 - r, d * 0.6);
    k.mat("metal", "chrome");
    for s in [-1.0, 1.0] {
        k.cylinder(s * hx, y, [0.0, h], r, 0.002, 14);
        for z in [0.12, 0.88] {
            k.tube(&[v(s * hx, 0.0, h * z), v(s * hx, y, h * z)], r * 0.7, 8);
        }
    }
    let bars = count(h, 0.055, 4, 60);
    for (i, z) in split([r * 2.0, h - r * 2.0], bars).0.enumerate() {
        // Every sixth place is left free for towels.
        if i % 6 != 5 {
            k.tube(&[v(-hx, y, z), v(hx, y, z)], r * 0.75, 10);
        }
    }
    k.mat_soft("towel", "fabric.white");
    let (tw, t, top) = (w * 0.66, 0.009f64.min(d * 0.08), h * 0.6);
    let front = (y + r + t).min(d - t);
    let back = (y - r - t).max(t);
    let line = [
        (front + t * 0.3, h * 0.2),
        (front, h * 0.36),
        (front, top - 0.02),
        (y + r * 0.6, top + r * 0.6),
        (y, top + r * 0.9),
        (y - r * 0.6, top + r * 0.6),
        (back, top - 0.02),
        (back, h * 0.33),
    ];
    // The section hangs in the YZ plane and is pulled along X.
    let section = super::kit::ribbon(&line, t, 0.0);
    let place = |x: f64| section.iter().map(|p| v(x + 0.004 * (p.y * 30.0).sin(), p.x, p.y)).collect::<Ring>();
    k.skin(&[place(-tw * 0.5), place(-tw * 0.17), place(tw * 0.17), place(tw * 0.5)], false);
}
