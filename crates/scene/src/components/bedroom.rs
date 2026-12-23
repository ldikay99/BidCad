//! Beds and bedroom storage.

use bidcad_geom::Vec2;

use super::build::Args;
use super::fittings::{Pull, book_pile, doors, drawer, fronts, legs, pillow, reach, table_lamp};
use super::inside::{Keeps, Room, hanging, hollow, shelves, tray};
use super::kit::{Glow, Hold, Kit, Rng, Span, count, mid, smooth, split, tr, v};
use crate::moving::{FOLDED, KNUCKLE, MoverKind, Step, Tie, Way};

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    match id {
        "bed.double" => bed(a, k, 2),
        "bed.single" => bed(a, k, 1),
        "nightstand" => nightstand(a, k),
        "wardrobe" => wardrobe(a, k),
        "dresser" => dresser(a, k),
        _ => crib(a, k),
    }
}

/// Upholstered bed with its bedding. `h` is the top of the mattress.
fn bed(a: &Args, k: &mut Kit, sleepers: usize) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, head) = (w * 0.5, 0.09f64.min(d * 0.1));
    let base = [h * 0.2, h * 0.52];
    k.mat("legs", "wood.oak");
    legs(k, mid(0.0, w - 0.2f64.min(w * 0.3)), [head + 0.06, d - 0.12], base[0] + 0.01, 0.024, 0.0);
    k.mat_soft("frame", "fabric.grey");
    k.soft([-hw, hw], [0.0, d - 0.01], base, 0.02, 0.0);
    // Headboard in upright padded channels.
    let tall = (h * 0.35).min(0.16) + 0.42 + h * 0.4;
    k.mat_soft("headboard", "fabric.grey");
    let (channels, step) = split([-hw, hw], count(w, 0.2, 3, 30));
    for c in channels {
        k.soft_by(mid(c, step - 0.002), [0.0, head], [base[0], h * 0.55 + tall], 0.02, 0.012, 2, &|p| p);
    }
    // Mattress.
    k.mat_soft("mattress", "fabric.white");
    k.soft([-hw + 0.02, hw - 0.02], [head + 0.005, d - 0.03], [base[1] - 0.01, h], 0.05, 0.006);
    // Duvet: hangs down on three sides, wavy at its edge.
    let (low, top) = (h - 0.2f64.min(h * 0.4), h + 0.045);
    let folds = |p: bidcad_geom::Vec3| {
        let drop = smooth(top, low, p.z);
        let (sx, sy) = (p.x * 9.0 + 1.3 * (p.y * 5.0).sin(), p.y * 13.0 + 2.0 * (p.x * 4.0).sin());
        let crumple = 0.005 * (sx.sin() + 0.7 * sy.sin() + 0.4 * ((p.x + p.y) * 21.0).sin()) * smooth(h, top, p.z);
        // Pressed in, never out: the edge stays within the bed.
        let wave = 1.0 - 0.018 * drop * (1.0 + (p.y * 17.0 + p.x * 17.0).sin());
        v(p.x * wave, p.y - 0.012 * drop * (1.0 + (p.x * 19.0).sin()), p.z + crumple - 0.008)
    };
    let start = head + 0.62f64.min(d * 0.3);
    k.mat_soft("bedding", "fabric.white");
    k.soft_by([-hw + 0.002, hw - 0.002], [start, d - 0.004], [low, top], 0.045, 0.012, 15, &folds);
    // The turned-back end of the duvet.
    k.soft_by([-hw + 0.004, hw - 0.004], [start - 0.01, start + 0.24f64.min(d * 0.12)], [h - 0.06, top + 0.024], 0.03, 0.006, 10, &folds);
    // Throw across the foot.
    k.mat_soft("throw", "fabric.rust");
    let foot = (d * 0.72, d - 0.14f64.min(d * 0.1));
    let over = |p: bidcad_geom::Vec3| {
        let q = folds(p);
        v(q.x * 1.0, q.y + 0.012 * (p.x * 8.0).sin(), q.z + 0.004)
    };
    k.soft_by([-hw, hw], [foot.0, foot.1], [low + 0.03, top + 0.014], 0.045, 0.012, 10, &over);
    // Pillows lean on the headboard, a pair behind and a pair in front.
    let each = (w - 0.06) / sleepers as f64;
    let size = ((each - 0.08).min(0.72), 0.46f64.min(d * 0.25), 0.17f64.min(d * 0.09));
    let (sides, _) = split(mid(0.0, w - 0.04), sleepers);
    for (i, x) in sides.enumerate() {
        let turn = if i == 0 { -2.0 } else { 2.5 };
        k.mat_soft("pillows.back", "fabric.grey");
        pillow(k, (x, head + 0.115f64.min(d * 0.06), h - 0.02), size, 16.0, -turn);
        k.mat_soft("pillows", "fabric.white");
        pillow(k, (x + turn * 0.004, head + 0.27f64.min(d * 0.14), h - 0.015), (size.0 * 0.95, size.1 * 0.92, size.2), 34.0, turn);
    }
    k.mat_soft("throw", "fabric.rust");
    let small = (0.46f64.min(w * 0.5), 0.3f64.min(d * 0.16), 0.13f64.min(d * 0.07));
    pillow(k, (w * 0.02, head + 0.44f64.min(d * 0.22), h), small, 42.0, 5.0);
}

/// Two drawers on slim legs, with a lamp and books on top.
fn nightstand(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    let low = 0.14f64.min(h * 0.3);
    k.mat("legs", "metal.black");
    let r = 0.011f64.min(w * 0.05);
    legs(k, mid(0.0, w - 5.0 * r), [2.5 * r, d - 3.5 * r], low + 0.002, r, r);
    let x = [-hw + 0.012, hw - 0.012];
    let (levels, high) = split([low + 0.012, h - 0.014], 2);
    let holds: Vec<Hold> = levels.clone().map(|_| k.mover("drawer", MoverKind::Drawer, Tie::Free)).collect();
    k.mat("frame", "wood.walnut");
    if holds.iter().any(|h| h.inside) {
        let r = hollow(k, Room { x: [-hw, hw], y: [0.0, d - 0.021], z: [low, h] }, 0.012);
        k.block(r.x, r.y, mid((low + h) * 0.5 - 0.001, 0.01), 0.0);
    } else {
        k.block([-hw, hw], [0.0, d - 0.021], [low, h], 0.003);
    }
    for (z, (hold, keeps)) in levels.zip(holds.iter().zip([Keeps::Papers, Keeps::Books])) {
        let (long, z) = (d - 0.045f64.min(d * 0.2), mid(z, high - 0.004));
        drawer(k, hold.n, reach(long), |k| {
            k.mat("drawers", "wood.walnut");
            k.block(x, [d - 0.021, d - 0.003], z, 0.0015);
            k.mat("handles", "brass");
            k.block(mid(0.0, 0.1f64.min(w * 0.4)), [d - 0.004, d], mid((z[0] + z[1]) * 0.5 + high * 0.28, 0.006), 0.001);
            if hold.inside {
                let i = 0.008f64.min(w * 0.05);
                tray(k, Room { x: [x[0] + i, x[1] - i], y: [d - 0.021 - long, d - 0.021], z }, keeps);
            }
        });
    }
    let r = 0.12f64.min(w * 0.3).min(d * 0.33);
    let light = k.mover("light", MoverKind::Lamp, Tie::Free);
    table_lamp(k, -hw * 0.38, d * 0.4, h, 0.4, r, Glow::warm(1.2).switched(light));
    book_pile(k, hw * 0.48, d * 0.5, h, 2, (w * 0.3, d * 0.5), 0.028, &mut Rng::new(3.0));
}

/// Doors from wall to wall on a dark plinth: hinged, sliding past each other or folding.
fn wardrobe(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    let (face, plinth, side) = (d - 0.047f64.min(d * 0.4), 0.07f64.min(h * 0.1), 0.02f64.min(w * 0.1));
    let (x, z) = ([-hw + side, hw - side], [plinth, h - side]);
    let look = ("lacquer.white", "brass");
    let wide = x[1] - x[0];
    let kind = a.count("doors");
    let mut list = Vec::new();
    let holds: Vec<Hold> = match kind {
        // Two leaves pass each other in every stretch of about 2.4 m.
        1 => (0..2 * count(wide, 2.4, 1, 8)).map(|i| k.mover_of("door", MoverKind::Leaf, Tie::Turns, i as u32 / 2)).collect(),
        2 => (0..count(wide, 1.0, 1, 14)).map(|_| k.mover("door", MoverKind::Leaf, Tie::Free)).collect(),
        _ => {
            list = fronts(k, x, z, count(wide, 0.55, 1, 24), &[1.0], Pull::Hand);
            list.iter().map(|f| f.hold).collect()
        }
    };
    // Sliding doors run between the sides.
    let edge = if kind == 1 { d - 0.002 } else { face + 0.019 };
    k.mat("plinth", "metal.black");
    k.block([-hw, hw], [0.0, face - 0.03], [0.0, plinth], 0.0);
    k.mat("frame", "lacquer.white");
    k.block([-hw, -hw + side], [0.0, edge], [plinth, h], 0.0015);
    k.block([hw - side, hw], [0.0, edge], [plinth, h], 0.0015);
    k.block(x, [0.0, edge], [h - side, h], 0.0015);
    k.mat("carcass", "wood.light");
    if holds.iter().any(|h| h.inside) {
        closet(k, Room { x, y: [0.0, face - 0.002], z });
    } else {
        k.block(x, [0.0, face - 0.002], z, 0.0);
    }
    match kind {
        1 => sliding(k, &holds, x, [face, d], z),
        2 => folding(k, &holds, x, face, z),
        _ => doors(k, &list, face, d, Pull::Hand, look, &[]),
    }
}

/// Compartments of about a metre: a rail with clothes in one, shelves in the next, and a shelf over all.
fn closet(k: &mut Kit, r: Room) {
    let inner = hollow(k, r, 0.018);
    // What folds needs a hair of room behind the face.
    let y = [inner.y[0], inner.y[1] - 0.02f64.min(r.deep() * 0.1)];
    let (cells, step) = split(inner.x, count(inner.wide(), 1.0, 1, 14));
    let top = inner.z[1] - 0.34f64.min(inner.high() * 0.2);
    let look = ("carcass", "wood.light");
    for (i, c) in cells.enumerate() {
        k.mat(look.0, look.1);
        if i > 0 {
            k.block(mid(c - step * 0.5, 0.018f64.min(step * 0.1)), y, inner.z, 0.0);
        }
        let x = mid(c, step - 0.018f64.min(step * 0.1));
        k.block(x, y, [top, top + 0.018f64.min(r.high() * 0.02)], 0.0);
        let own = Room { x, y, z: [inner.z[0], top] };
        if i % 2 == 0 {
            hanging(k, own);
        } else {
            shelves(k, own, 0.36, look, &[Keeps::Books, Keeps::Clothes, Keeps::Towels, Keeps::Clothes, Keeps::Clothes]);
        }
        let above = Room { x, y, z: [top + 0.018f64.min(r.high() * 0.02), inner.z[1]] };
        super::inside::fill(k, above.less(0.03), if i % 2 == 0 { Keeps::Towels } else { Keeps::Clothes });
    }
}

/// Pairs of leaves on two rails: the first of each pair runs before the second.
fn sliding(k: &mut Kit, holds: &[Hold], x: Span, y: Span, z: Span) {
    let deep = y[1] - y[0];
    let t = deep * 0.38;
    let (pairs, wide) = split(x, holds.len() / 2);
    let lap = 0.04f64.min(wide * 0.06);
    let each = (wide + lap) * 0.5;
    k.mat("rail", "aluminium");
    for s in [[z[0], z[0] + 0.004], [z[1] - 0.004, z[1]]] {
        k.block(x, [y[0] + deep * 0.04, y[1] - deep * 0.08], s, 0.0);
    }
    for (c, pair) in pairs.zip(holds.chunks(2)) {
        for (i, hold) in pair.iter().enumerate() {
            let own = if i == 0 { [c - wide * 0.5, c - wide * 0.5 + each] } else { [c + wide * 0.5 - each, c + wide * 0.5] };
            let own = [own[0] + 0.001, own[1] - 0.001];
            let back = y[0] + if i == 0 { deep * 0.54 } else { deep * 0.08 };
            let by = (each - lap) * if i == 0 { 1.0 } else { -1.0 };
            k.hang(vec![Step::new(hold.n, Way::Slide { by: v(by, 0.0, 0.0) })], |k| {
                let (e, high) = (0.022f64.min(wide * 0.04), [z[0] + 0.006, z[1] - 0.006]);
                k.mat("doors", "lacquer.white");
                k.block([own[0] + e, own[1] - e], [back + t * 0.2, back + t * 0.8], high, 0.0);
                // An upright profile at both edges is what one takes hold of.
                k.mat("handles", "brass");
                for s in [[own[0], own[0] + e], [own[1] - e, own[1]]] {
                    k.block(s, [back, back + t], high, t * 0.1);
                }
            });
        }
    }
}

/// Pairs of leaves that fold in front of the closet, by turns to the left and to the right.
fn folding(k: &mut Kit, holds: &[Hold], x: Span, face: f64, z: Span) {
    let (t, play) = (0.019, 0.003);
    let (packs, wide) = split(x, holds.len());
    let each = (wide - 2.0 * play) * 0.5;
    // As far in that the corner behind the pin stays clear of what is beside it.
    let set = (((t * t / 4.0 - play * play) / (2.0 * play)).max(t * 0.5) + 0.002).min(each * 0.3);
    let y = face + t * 0.5 + 0.001;
    for (i, (c, hold)) in packs.zip(holds).enumerate() {
        let away = if i % 2 == 0 { 1.0 } else { -1.0 };
        let jamb = c - away * (wide * 0.5 - play);
        for nth in 0..2u32 {
            let (a, b) = (jamb + away * each * f64::from(nth), jamb + away * each * f64::from(nth + 1));
            let leaf = [a.min(b) + 0.001, a.max(b) - 0.001];
            let fold = Way::Fold {
                first: Vec2::new(jamb + away * set, y),
                inner: y - t * 0.5 - KNUCKLE,
                outer: y + t * 0.5 + KNUCKLE,
                inset: set,
                each: away * each,
                nth,
                side: 1.0,
                from: 0.0,
                to: FOLDED,
            };
            k.hang(vec![Step::new(hold.n, fold)], |k| {
                k.mat("doors", "lacquer.white");
                k.block(leaf, [y - t * 0.5, y + t * 0.5], [z[0] + 0.002, z[1] - 0.002], 0.0015);
                if nth == 1 {
                    k.mat("handles", "brass");
                    let l = 0.3f64.min((z[1] - z[0]) * 0.3);
                    let at = a + away * 0.04f64.min(each * 0.3);
                    let high = (z[0] + 1.05).clamp(z[0] + l * 0.6, (z[1] - l * 0.6).max(z[0] + l * 0.6));
                    k.block(mid(at, 0.01f64.min(each * 0.1)), [y + t * 0.5 - 0.001, y + t * 0.5 + 0.016], mid(high, l), 0.002);
                }
            });
        }
    }
}

/// Three drawers wide, more when wider.
fn dresser(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    let low = 0.16f64.min(h * 0.3);
    k.mat("legs", "metal.black");
    let r = 0.014f64.min(d * 0.05);
    legs(k, mid(0.0, w - 0.14f64.min(w * 0.3)), [d * 0.12, d * 0.86], low + 0.002, r, r);
    k.mat("frame", "wood.oak");
    let (t, face) = (0.02f64.min(h * 0.05), d - 0.02);
    // The drawers lie between the sides and under the top.
    k.block([-hw, hw], [0.0, d], [h - t, h], 0.003);
    k.block([-hw, hw], [0.0, d], [low, low + t], 0.003);
    for s in [[-hw, -hw + t], [hw - t, hw]] {
        k.block(s, [0.0, d], [low + t, h - t], 0.002);
    }
    let columns = count(w - 2.0 * t, 0.5, 1, 16);
    let rows = count(h - low, 0.28, 1, 6);
    let (centers, step) = split([-hw + t, hw - t], columns);
    let (levels, high) = split([low + t, h - t], rows);
    let mut list: Vec<(f64, f64, usize, Hold)> = Vec::with_capacity(columns * rows);
    for x in centers {
        for (row, z) in levels.clone().enumerate() {
            list.push((x, z, row, k.mover("drawer", MoverKind::Drawer, Tie::Free)));
        }
    }
    k.mat("carcass", "wood.dark");
    let body = Room { x: [-hw + t, hw - t], y: [0.001, face - 0.002], z: [low + t, h - t] };
    if list.iter().any(|l| l.3.inside) {
        hollow(k, body, 0.008);
    } else {
        k.block(body.x, body.y, body.z, 0.0);
    }
    let long = body.deep() * 0.92;
    for (x, z, row, hold) in list {
        let (own, up) = (mid(x, step - 0.004), mid(z, high - 0.004));
        drawer(k, hold.n, reach(long), |k| {
            k.mat("drawers", "wood.oak");
            k.block(own, [face, d - 0.002], up, 0.0015);
            k.mat("handles", "brass");
            k.block(mid(x, step.min(1.0) * 0.36), [d - 0.002, d], mid(z + high * 0.33, 0.008), 0.0);
            if hold.inside {
                let i = 0.012f64.min(step * 0.06);
                let keeps = if row % 2 == 0 { Keeps::Clothes } else { Keeps::Towels };
                tray(k, Room { x: [own[0] + i, own[1] - i], y: [face - long, face], z: up }, keeps);
            }
        });
    }
}

/// Slatted cot with a mattress and a folded blanket.
fn crib(a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    let p = 0.04f64.min(w * 0.12);
    k.mat("frame", "wood.light");
    for x in [[-hw, -hw + p], [hw - p, hw]] {
        for y in [[0.0, p], [d - p, d]] {
            k.block(x, y, [0.0, h], p * 0.2);
        }
    }
    let (low, rail) = (h * 0.28, p * 0.9);
    let bars = [low + rail * 0.5, h - rail * 0.7];
    for z in [[low, low + rail], [h - rail * 1.2, h - rail * 0.2]] {
        for x in [-hw + p * 0.5, hw - p * 0.5] {
            k.block(mid(x, p * 0.6), [p * 0.9, d - p * 0.9], z, p * 0.12);
        }
        for y in [p * 0.5, d - p * 0.5] {
            k.block([-hw + p * 0.9, hw - p * 0.9], mid(y, p * 0.6), z, p * 0.12);
        }
    }
    let s = p * 0.26;
    for y in split([p, d - p], count(d, 0.08, 2, 40)).0 {
        for x in [-hw + p * 0.5, hw - p * 0.5] {
            k.block(mid(x, s), mid(y, s * 1.6), bars, 0.0);
        }
    }
    for x in split([-hw + p, hw - p], count(w, 0.08, 2, 40)).0 {
        for y in [p * 0.5, d - p * 0.5] {
            k.block(mid(x, s * 1.6), mid(y, s), bars, 0.0);
        }
    }
    k.block([-hw + p * 0.6, hw - p * 0.6], [p * 0.6, d - p * 0.6], [low, low + 0.012], 0.0);
    k.mat_soft("mattress", "fabric.white");
    let (x, y, top) = ([-hw + p, hw - p], [p, d - p], low + 0.012 + 0.1f64.min(h * 0.15));
    k.soft(x, y, [low + 0.012, top], 0.03, 0.006);
    k.mat_soft("throw", "fabric.green");
    k.soft_by([x[0] + 0.002, x[1] - 0.002], [d * 0.55, d - p - 0.01], [low + 0.03, top + 0.018], 0.03, 0.005, 10, &|p| {
        v(p.x, p.y + 0.008 * (p.x * 14.0).sin(), p.z + 0.003 * (p.x * 23.0 + p.y * 17.0).sin())
    });
    k.mat_soft("pillows", "fabric.cream");
    k.at(&[tr(0.0, p + 0.16f64.min(d * 0.14), top + 0.028f64.min(h * 0.05))], |k| {
        k.pillow((w - 2.0 * p) * 0.7, 0.28f64.min(d * 0.22), 0.07f64.min(h * 0.1))
    });
}
