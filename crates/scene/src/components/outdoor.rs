//! Terrace furniture, garden structures and the pool.

use super::build::Args;
use super::dining::{around, frame_chair};
use super::fittings::{handle, pillow};
use super::kit::{Kit, Ring, count, lerp, mid, rect, rx, split, spread, tr, v};

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    match id {
        "lounger" => lounger(k, w, d, h),
        "sofa.outdoor" => sofa(k, w, d, h),
        "set.outdoor" => {
            slatted_table(k, w, d, h);
            around(k, w, d, a.count("seats"), 0.52, |k| frame_chair(k, 0.54, 0.56, (h * 1.15).min(0.86), ("metal.black", "wood.teak"), true));
        }
        "grill" => grill(k, w, d, h),
        "umbrella" => umbrella(k, w, d, h),
        "pergola" => pergola(k, w, d, h),
        "carport" => carport(k, w, d, h),
        "pool" => pool(k, w, d, h),
        "fence" => fence(k, w, d, h),
        "bench.outdoor" => bench(k, w, d, h),
        _ => bin(k, w, d, h),
    }
}

/// Slatted wooden frame with a cushion; the raised head end is at the back.
fn lounger(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (bed, t, rail) = (h * 0.4, 0.075f64.min(h * 0.12), 0.05f64.min(h * 0.08));
    let hinge = d * 0.36;
    k.mat("frame", "wood.teak");
    let s = 0.05f64.min(w * 0.1);
    for x in [[-hw, -hw + s * 0.7], [hw - s * 0.7, hw]] {
        k.block(x, [d * 0.04, d], [bed - rail * 1.5, bed], 0.003);
        for y in [[d * 0.1, d * 0.1 + s], [d - s * 1.6, d - s * 0.6]] {
            k.block(x, y, [0.0, bed - rail * 1.4], 0.003);
        }
    }
    let slat = |k: &mut Kit, y: f64, step: f64, z: f64| k.block([-hw + s * 0.68, hw - s * 0.68], mid(y, step * 0.72), [z - rail * 0.4, z], 0.002);
    let (flat, step) = split([hinge, d], count(d - hinge, 0.09, 3, 60));
    for y in flat {
        slat(k, y, step, bed - 0.004);
    }
    // The back turns about the hinge.
    let long = hinge.min(((h - bed - t) / 0.62).max(0.05)) * 0.98;
    let rise = ((h - bed - t * 1.05) / long).clamp(0.05, 0.95).asin().to_degrees();
    k.at(&[tr(0.0, hinge, bed), rx(-rise)], |k| {
        let (slats, step) = split([-long, 0.0], count(long, 0.09, 2, 30));
        for y in slats {
            slat(k, y, step, 0.0);
        }
        k.mat_soft("cushion", "fabric.white");
        k.soft_by(mid(0.0, w * 0.88), [-long, 0.01], [0.0, t], t * 0.42, t * 0.1, 7, &|p| p);
        k.at(&[tr(0.0, -long * 0.8, t * 1.0)], |k| k.pillow((w * 0.7).min(0.5), 0.24f64.min(long * 0.4), t));
        k.mat("frame", "wood.teak");
        k.block(mid(0.0, w * 0.5), mid(-long * 0.55, s * 0.6), [-rail * 1.1, -rail * 0.4], 0.0);
    });
    k.mat_soft("cushion", "fabric.white");
    k.soft_by(mid(0.0, w * 0.88), [hinge + 0.005, d - 0.01], [bed, bed + t], t * 0.42, t * 0.1, 7, &|p| p);
}

/// Wooden case with thick cushions.
fn sofa(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let s = 0.065f64.min(w * 0.07);
    let (deck, seat, arm) = (h * 0.36, h * 0.62, h * 0.8);
    k.mat("frame", "wood.teak");
    for x in [[-hw, -hw + s], [hw - s, hw]] {
        for y in [[0.0, s], [d - s, d]] {
            k.block(x, y, [0.0, arm - s * 0.4], 0.004);
        }
        k.block(x, [0.0, d], [arm - s * 0.42, arm], 0.004);
        k.block(x, [s, d - s], [deck - s * 1.4, deck], 0.003);
        for z in spread([deck + s * 0.8, arm - s * 1.3], 2) {
            k.block([x[0] + s * 0.3, x[1] - s * 0.3], [s, d - s], mid(z, s * 0.9), 0.002);
        }
    }
    for y in [[s * 0.1, s * 0.6], [d - s * 0.8, d - s * 0.3]] {
        k.block([-hw + s, hw - s], y, [deck - s * 1.4, deck], 0.003);
    }
    k.block([-hw + s, hw - s], [s * 0.6, d - s * 0.8], [deck - s * 0.5, deck - s * 0.1], 0.0);
    for z in spread([deck + s, arm - s * 0.7], 3) {
        k.block([-hw + s, hw - s], [s * 0.2, s * 0.6], mid(z, s), 0.002);
    }
    let seats = count(w - 2.0 * s, 0.65, 1, 16);
    let (centers, step) = split([-hw + s, hw - s], seats);
    for x in centers {
        k.mat_soft("seat", "fabric.white");
        k.soft_by(mid(x, step - 0.008), [s * 0.8, d - s * 0.2], [deck - 0.004, seat], 0.04, 0.02, 7, &|p| p);
        k.mat_soft("back", "fabric.white");
        let t = 0.15f64.min(d * 0.18);
        k.at(&[tr(x, s * 0.75, seat - 0.02), rx(8.0)], |k| {
            k.soft_by(mid(0.0, step - 0.014), [0.0, t], [0.0, (h - seat) * 0.99 + 0.01], t * 0.42, t * 0.14, 7, &|p| p)
        });
    }
    let q = 0.42f64.min(step * 0.7).min(h * 0.5);
    for (part, look, side, turn) in [("cushions", "fabric.green", -1.0, 12.0), ("cushions.dark", "fabric.blue", 1.0, -10.0)] {
        k.mat_soft(part, look);
        pillow(k, (side * (hw - s - q * 0.52), s + d * 0.33, seat - 0.015), (q, q * 0.72, q * 0.3), 24.0, turn * -side.signum() * side);
    }
}

fn slatted_table(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (t, s) = (0.028f64.min(h * 0.06), 0.05f64.min(w * 0.08));
    k.mat("top", "wood.teak");
    let (boards, step) = split([-hw - 0.003, hw + 0.003], count(w, 0.12, 2, 60));
    for x in boards {
        k.block(mid(x, step - 0.006), [0.0, d], [h - t, h], 0.003);
    }
    k.mat("legs", "metal.black");
    for y in [d * 0.13, d * 0.87] {
        for x in [-hw + s * 1.4, hw - s * 1.4] {
            k.block(mid(x, s), mid(y, s), [0.0, h - t], 0.003);
        }
        k.block([-hw + s * 1.9, hw - s * 1.9], mid(y, s), [h - t - s * 0.8, h - t], 0.003);
    }
    k.block(mid(0.0, s), [d * 0.13 + s * 0.5, d * 0.87 - s * 0.5], [h - t - s * 0.8, h - t - 0.001], 0.003);
}

/// Gas grill on a cabinet with wheels, lid closed.
fn grill(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (body, wheel) = (w * 0.56, 0.05f64.min(h * 0.06));
    let hb = body * 0.5;
    let (deck, y) = (h * 0.72, [d * 0.06, d * 0.86]);
    k.mat("wheels", "rubber");
    for x in [-hb * 0.84, hb * 0.84] {
        for y in [y[0] + wheel * 1.2, y[1] - wheel * 1.2] {
            k.tube(&[v(x - wheel * 0.3, y, wheel), v(x + wheel * 0.3, y, wheel)], wheel, 16);
        }
    }
    k.mat("body", "metal.black");
    k.block([-hb, hb], y, [wheel * 1.5, deck * 0.8], 0.006);
    k.mat("doors", "steel");
    for x in [[-hb + 0.006, -0.0015], [0.0015, hb - 0.006]] {
        k.block(x, [y[1] - 0.001, y[1] + 0.016], [wheel * 2.0, deck * 0.78], 0.002);
    }
    k.mat("handles", "steel");
    for x in [-0.03f64.max(-hb * 0.2), 0.03f64.min(hb * 0.2)] {
        handle(k, x, y[1] + 0.016, deck * 0.6, 0.16f64.min(deck * 0.3), true);
    }
    // Firebox with the controls, then the lid.
    k.mat("panel", "steel");
    k.block([-hb - 0.006, hb + 0.006], [y[0], y[1] + 0.03], [deck * 0.8 + 0.003, deck], 0.004);
    k.mat("knobs", "metal.black");
    for x in split([-hb * 0.9, hb * 0.9], count(body, 0.17, 2, 8)).0 {
        k.at(&[tr(x, y[1] + 0.029, deck * 0.9), rx(-90.0)], |k| {
            let r = 0.024f64.min(deck * 0.06);
            k.lathe(0.0, 0.0, &[(r * 1.2, 0.0), (r * 1.15, 0.004), (r, 0.006), (r * 0.9, 0.026f64.min(d * 0.05))], 20);
        });
    }
    k.mat("lid", "metal.black");
    let section = |x: f64| -> Ring {
        let depth = y[1] - y[0] - 0.02;
        let mut r: Ring = vec![v(x, y[0] + 0.01, deck + 0.004), v(x, y[0] + 0.01 + depth, deck + 0.004)];
        r.extend(spread([4.0, 90.0], 8).map(|a: f64| {
            let (s, c) = a.to_radians().sin_cos();
            v(x, y[0] + 0.01 + depth * (0.42 + 0.58 * c.powf(0.8)), deck + 0.004 + (h - deck - 0.004) * s.powf(0.8))
        }));
        r.push(v(x, y[0] + 0.01 + depth * 0.16, h - (h - deck) * 0.05));
        r.push(v(x, y[0] + 0.01, h - (h - deck) * 0.24));
        r
    };
    k.skin(&[section(-hb), section(hb)], false);
    k.mat("handles", "steel");
    let (hy, hz) = (d - 0.012, lerp(deck, h, 0.36));
    k.tube(&[v(-hb * 0.8, hy, hz), v(hb * 0.8, hy, hz)], 0.012f64.min(d * 0.03), 12);
    for x in [-hb * 0.7, hb * 0.7] {
        k.tube(&[v(x, y[1] - d * 0.05, hz), v(x, hy, hz)], 0.008f64.min(d * 0.02), 8);
    }
    k.mat("gauge", "ceramic");
    k.at(&[tr(0.0, y[1] - d * 0.055, lerp(deck, h, 0.66)), rx(-62.0)], |k| {
        k.cylinder(0.0, 0.0, [-0.01, 0.012], 0.034f64.min((h - deck) * 0.14), 0.003, 24)
    });
    // Side shelves.
    k.mat("shelves", "steel");
    let t = 0.03f64.min(h * 0.04);
    for x in [[-w * 0.5, -hb - 0.008], [hb + 0.008, w * 0.5]] {
        k.slab(x, [y[0] + d * 0.06, y[1]], [deck - t, deck], 0.02, 0.004, 3, 1);
    }
}

/// Eight-sided canopy on a central mast.
pub(super) fn umbrella(k: &mut Kit, w: f64, d: f64, h: f64) {
    const SIDES: usize = 8;
    let (hw, cy) = (w * 0.5, d * 0.5);
    let (rim, top, drop) = (h * 0.79, h * 0.965, h * 0.04);
    let mast = 0.024f64.min(w * 0.02);
    k.mat("base", "concrete.dark");
    let b = (w.min(d) * 0.11).min(0.3);
    k.lathe(0.0, cy, &[(b, 0.0), (b, h * 0.018), (b * 0.92, h * 0.028), (b * 0.2, h * 0.034)], 32);
    k.mat("frame", "wood.oak");
    k.cylinder(0.0, cy, [0.01, h * 0.97], mast, 0.0, 14);
    // Ring of the canopy: corners on the ribs, the cloth between them hangs in a little.
    let ring = |s: f64, z: f64, sag: f64| -> Ring {
        (0..SIDES * 4)
            .map(|i| {
                let (a, m) = (std::f64::consts::TAU * i as f64 / (SIDES * 4) as f64, (i % 4) as f64 / 4.0);
                let flat = (std::f64::consts::PI / SIDES as f64).cos() / (std::f64::consts::TAU * (m - 0.5) / SIDES as f64).cos();
                let bow = 4.0 * m * (1.0 - m);
                v(hw * s * a.cos() * flat, cy + cy * s * a.sin() * flat, z - sag * bow * s)
            })
            .collect()
    };
    let t = 0.004;
    k.mat("canopy", "fabric.cream");
    let sag = h * 0.012;
    k.skin(
        &[
            ring(0.03, top, 0.0),
            ring(0.5, lerp(top, rim, 0.44), sag * 0.6),
            ring(1.0, rim, sag),
            ring(1.0, rim - drop, sag),
            ring(0.996, rim - drop, sag),
            ring(0.994, rim - t, sag),
            ring(0.5, lerp(top, rim, 0.44) - t, sag * 0.6),
            ring(0.03, top - t, 0.0),
        ],
        false,
    );
    k.mat("frame", "wood.oak");
    let hub = h * 0.7;
    k.cylinder(0.0, cy, mid(hub, 0.05f64.min(h * 0.03)), mast * 1.7, 0.002, 16);
    k.lathe(0.0, cy, &[(mast * 1.4, top - 0.002), (mast * 1.4, top + (h - top) * 0.3), (mast * 0.5, h - (h - top) * 0.3), (0.0, h)], 16);
    for i in 0..SIDES {
        let (s, c) = (std::f64::consts::TAU * i as f64 / SIDES as f64).sin_cos();
        // The corners of the ring lie on the ribs.
        let at = |q: f64, z: f64| v(hw * q * c, cy + cy * q * s, z);
        let r = mast * 0.36;
        k.tube(&[at(0.02, top - t - r), at(0.985, rim - t - r)], r, 6);
        k.tube(&[at(0.02, hub), at(0.5, lerp(top, rim, 0.5) - t - r)], r * 0.9, 6);
    }
}

/// Posts, two beams along the width, rafters and battens above.
fn pergola(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let p = 0.14f64.min(w * 0.08).min(d * 0.08);
    let (beam, rafter, batten) = (0.18f64.min(h * 0.1), 0.14f64.min(h * 0.08), 0.045f64.min(h * 0.03));
    let deck = h - batten - rafter;
    let over = 0.18f64.min(w * 0.06).min(d * 0.08);
    let (x, y) = ([-hw + over + p * 0.5, hw - over - p * 0.5], [over + p * 0.5, d - over - p * 0.5]);
    k.mat("posts", "wood.teak");
    for cx in spread(x, count(w, 3.4, 2, 12).max(2)) {
        for cy in y {
            k.block(mid(cx, p), mid(cy, p), [0.0, deck - 0.001], 0.006);
        }
    }
    k.mat("beams", "wood.teak");
    for cy in y {
        for s in [-1.0, 1.0] {
            k.block([-hw + over * 0.3, hw - over * 0.3], mid(cy + s * (p * 0.5 + 0.024), 0.045f64.min(p * 0.4)), [deck - beam, deck], 0.004);
        }
    }
    for cx in spread([-hw + over, hw - over], count(w, 0.55, 2, 60)) {
        k.block(mid(cx, 0.055f64.min(p * 0.5)), [0.0, d], [deck, deck + rafter], 0.004);
    }
    k.mat("battens", "wood.teak");
    for cy in spread([over * 0.5, d - over * 0.5], count(d, 0.16, 3, 120)) {
        k.block([-hw, hw], mid(cy, batten * 1.1), [deck + rafter, h], 0.003);
    }
}

/// Four posts and a sheet roof that falls to the back.
fn carport(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let p = 0.12f64.min(w * 0.06);
    let (fall, beam) = (h * 0.045, 0.2f64.min(h * 0.09));
    let sheet = 0.03f64.min(h * 0.02);
    let under = |y: f64| h - sheet * 1.6 - fall * (1.0 - y / d);
    let gap = d * 0.07;
    let xs = [-hw + p, hw - p];
    k.mat("posts", "metal.black");
    for cy in spread([gap, d - gap], count(d, 4.6, 2, 8).max(2)) {
        for cx in xs {
            k.block(mid(cx, p), mid(cy, p), [0.0, under(cy) - beam * 0.5], 0.003);
            k.block(mid(cx, p * 1.8), mid(cy, p * 1.8), [0.0, 0.012f64.min(h * 0.01)], 0.0);
        }
    }
    let slope = (fall / d).atan().to_degrees();
    let long = d / slope.to_radians().cos() - 0.002;
    k.at(&[tr(0.0, 0.001, h - sheet * 1.6 - fall), rx(slope)], |k| {
        k.mat("beams", "metal.black");
        for cx in xs {
            k.block(mid(cx, p * 0.8), [0.02, long - 0.02], [-beam, -beam * 0.35], 0.003);
        }
        k.mat("rafters", "wood.teak");
        let (rafters, _) = split([0.02, long - 0.02], count(d, 0.7, 3, 60));
        for y in rafters {
            k.block([-hw + 0.03, hw - 0.03], mid(y, 0.06f64.min(d * 0.02)), [-beam * 0.4, 0.0], 0.003);
        }
        // Standing seams every 40 cm.
        k.mat("roof", "roof.metal");
        k.block([-hw, hw], [0.0, long], [0.0, sheet * 0.4], 0.0);
        for x in spread([-hw + 0.012, hw - 0.012], count(w, 0.42, 2, 60) + 1) {
            k.block(mid(x, 0.016), [0.0, long], [sheet * 0.3, sheet * 1.4], 0.003);
        }
    });
    k.mat("gutter", "metal.black");
    let z = h - sheet * 1.6 - fall;
    let g = 0.09f64.min(d * 0.03);
    k.block([-hw, hw], [0.0, 0.004], [z - g, z + 0.002], 0.0);
    k.block([-hw, hw], [g, g + 0.004], [z - g, z - 0.012], 0.0);
    k.block([-hw, hw], [0.0, g], [z - g, z - g + 0.004], 0.0);
    k.cylinder(hw - p, g * 0.5, [0.0, z - g + 0.002], g * 0.34, 0.0, 12);
}

/// Tiled basin below z = 0 with steps, a stone coping and water. The ground needs an opening.
fn pool(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (edge, t) = (0.35f64.min(w.min(d) * 0.1), 0.15f64.min(w.min(d) * 0.05));
    let coping = 0.04;
    let water = -0.1f64.max(-h * 0.2);
    let r = 0.1f64.min(w.min(d) * 0.05);
    let ring = |z: f64, i: f64| rect([-hw + i, hw - i], [i, d - i], z, r, 3);
    k.mat("basin", "tile.pool");
    let out = edge - t;
    let floor = -h + 0.1f64.min(h * 0.1);
    k.skin(&[ring(-h, out), ring(-0.004, out), ring(-0.004, edge + 0.01), ring(floor, edge + 0.01)], false);
    // Steps across the end at -X.
    let steps = 4;
    let (deep, run) = (floor - water, 0.32f64.min((w - 2.0 * edge) * 0.07));
    for i in 1..steps {
        let s = f64::from(i) / f64::from(steps);
        k.block([-hw + edge, -hw + edge + run * f64::from(i)], [edge, d - edge], [floor - 0.01, water + deep * s], 0.006);
    }
    k.mat("coping", "tile.stone");
    k.frame([-hw, hw], [0.0, d], [-0.004, coping], [-hw + edge, hw - edge], [edge, d - edge], r, 0.012);
    k.mat("water", "water");
    k.slab([-hw + edge + 0.004, hw - edge - 0.004], [edge + 0.004, d - edge - 0.004], [water - 0.02, water], r, 0.0, 3, 1);
    // Ladder at the other end.
    k.mat("metal", "chrome");
    let (lx, lw) = (hw - edge, 0.5f64.min(d * 0.2));
    let q = 0.019f64.min(edge * 0.1);
    for y in [d * 0.5 - lw * 0.5, d * 0.5 + lw * 0.5] {
        let inside = lx - 0.09f64.min(w * 0.02);
        let up = coping * 0.7;
        k.pipe(&[v(lx + edge * 0.5, y, up * 0.4), v(lx + edge * 0.5, y, up), v(inside, y, up), v(inside, y, lerp(water, floor, 0.7))], q, 0.01);
    }
    for z in [0.25, 0.5] {
        let x = lx - 0.09f64.min(w * 0.02);
        k.block(mid(x, 0.07f64.min(w * 0.02)), mid(d * 0.5, lw), mid(lerp(water, floor, z), 0.02), 0.004);
    }
}

/// Posts every two metres; between them horizontal boards with narrow gaps, or for a low fence
/// upright bars, which nobody can climb: they guard pools.
fn fence(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let p = d.max(w * 0.01).min(0.1);
    k.mat("posts", "metal.black");
    let posts = count(w, 1.8, 1, 60) + 1;
    for x in spread([-hw + p * 0.5, hw - p * 0.5], posts) {
        k.block(mid(x, p), [0.0, d * 0.62], [0.0, h], 0.002);
    }
    if h < 1.45 {
        k.mat("bars", "metal.black");
        for z in [0.1 * h, h - 0.03] {
            k.block([-hw, hw], mid(d * 0.5, d * 0.5), mid(z, 0.03), 0.002);
        }
        for x in spread([-hw + p * 0.5, hw - p * 0.5], count(w, 0.11, 2, 1100) + 1) {
            k.block(mid(x, 0.016), mid(d * 0.5, 0.016), [0.1 * h, h - 0.03], 0.0);
        }
        return;
    }
    k.mat("boards", "wood.teak");
    let (boards, step) = split([0.06f64.min(h * 0.06), h - 0.004], count(h, 0.12, 2, 60));
    for z in boards {
        k.block([-hw, hw], [d * 0.6, d], mid(z, step - 0.012f64.min(step * 0.2)), 0.003);
    }
}

/// Slats on two cast sides with armrests.
fn bench(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (hw, seat) = (w * 0.5, h * 0.52);
    let r = 0.018f64.min(w * 0.02).min(d * 0.05);
    k.mat("frame", "metal.black");
    let supports = count(w, 1.5, 1, 10) + 1;
    for (i, x) in spread([-hw + r, hw - r], supports).enumerate() {
        let end = i == 0 || i + 1 == supports;
        k.pipe(&[v(x, d - r, 0.0), v(x, d * 0.88, seat - r * 2.0), v(x, d * 0.3, seat - r * 2.9), v(x, r * 1.5, 0.0)], r, 0.04);
        k.tube(&[v(x, d * 0.3, seat - r * 2.9), v(x, d * 0.2, seat + r), v(x, r * 1.4, h - r * 0.5)], r * 0.9, 8);
        if end {
            k.pipe(&[v(x, d * 0.9, seat - r * 2.0), v(x, d * 0.95, h * 0.75), v(x, d * 0.13, h * 0.77)], r * 0.9, 0.05);
        }
    }
    k.mat("seat", "wood.teak");
    let (slats, step) = split([d * 0.26, d * 0.98], count(d, 0.09, 3, 20));
    for y in slats {
        k.block([-hw + 0.002, hw - 0.002], mid(y, step * 0.8), [seat - r * 1.2, seat + 0.002], 0.004);
    }
    k.mat("back", "wood.teak");
    let tall = h - seat;
    let lean = (d * 0.2 - r * 1.4).atan2(tall).to_degrees();
    k.at(&[tr(0.0, d * 0.2 + r * 0.8, seat), rx(lean)], |k| {
        let (slats, step) = split([tall * 0.22, tall * 0.99], count(tall, 0.09, 2, 14));
        for z in slats {
            k.block([-hw + 0.002, hw - 0.002], [0.0, 0.02f64.min(d * 0.05)], mid(z, step * 0.78), 0.004);
        }
    });
}

/// Wheeled bin: lid hinged at the back, wheels at the back.
fn bin(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let wheel = 0.1f64.min(h * 0.12).min(d * 0.2);
    let lid = h * 0.92;
    let back = d * 0.12;
    k.mat("body", "plastic.grey");
    let ring = |z: f64, s: f64, i: f64| {
        rect([-hw * s + i, hw * s - i], [back + d * 0.05 * (1.0 - s) + i, lerp(back, d, s) - i], z, 0.045f64.min(w * 0.12), 4)
    };
    k.skin(
        &[
            ring(0.015f64.min(h * 0.02), 0.76, 0.01),
            ring(0.03f64.min(h * 0.04), 0.78, 0.0),
            ring(lid * 0.93, 0.94, 0.0),
            ring(lid * 0.935, 0.985, 0.0),
            ring(lid, 0.99, 0.0),
        ],
        false,
    );
    k.mat("lid", "lacquer.green");
    let top = |z: f64, i: f64| rect([-hw + i, hw - i], [back * 0.7 + i, d - i], z, 0.05f64.min(w * 0.14), 4);
    k.skin(&[top(lid + 0.003, 0.004), top(lid + (h - lid) * 0.3, 0.0), top(lid + (h - lid) * 0.7, w * 0.05), top(h, w * 0.16)], false);
    k.block(mid(0.0, w * 0.4), [d - 0.03f64.min(d * 0.1), d - 0.002], [lid - 0.004, lid + (h - lid) * 0.3], 0.004);
    k.mat("handles", "plastic.grey");
    let r = 0.014f64.min(w * 0.04);
    let z = lid * 0.97;
    k.pipe(&[v(-hw * 0.8, back * 1.2, z), v(-hw * 0.8, r, z), v(hw * 0.8, r, z), v(hw * 0.8, back * 1.2, z)], r, 0.03);
    k.mat("wheels", "rubber");
    let wide = 0.05f64.min(w * 0.12);
    for s in [-1.0, 1.0] {
        let x = s * (hw - wide * 0.5 - 0.004);
        k.at(&[tr(x, wheel, wheel), super::kit::ry(90.0)], |k| {
            k.lathe(
                0.0,
                0.0,
                &[
                    (wheel * 0.62, -wide * 0.4),
                    (wheel * 0.9, -wide * 0.5),
                    (wheel, -wide * 0.36),
                    (wheel, wide * 0.36),
                    (wheel * 0.9, wide * 0.5),
                    (wheel * 0.62, wide * 0.4),
                ],
                24,
            )
        });
    }
    k.mat("metal", "galvanized");
    k.tube(&[v(-hw + 0.01, wheel, wheel), v(hw - 0.01, wheel, wheel)], r * 0.8, 8);
}
