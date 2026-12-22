//! Things that make a room lived in.

use super::build::Args;
use super::fittings::book_pile;
use super::kit::{Kit, Ring, Rng, Span, circle, count, lerp, mid, ribbon, rx, split, spread, tr, v};
use super::living::vase;
use super::vegetation::potted_plant;

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    match id {
        "rug" => rug(k, w, d, h),
        "curtain" => curtains(k, w, d, h),
        "painting" => painting(k, w, d, h),
        "vase" => vase(k, 0.0, d * 0.5, 0.0, h, w.min(d) * 0.5, 0),
        "plant.indoor" => potted_plant(k, w, d, h),
        "books" => {
            book_pile(k, 0.0, d * 0.5, 0.0, count(h, 0.033, 1, 12), (w * 0.97, d * 0.95), h / count(h, 0.033, 1, 12) as f64, &mut Rng::new(9.0))
        }
        _ => place_setting(k, w, d, h),
    }
}

/// Woven rug: a border around the field, stripes, and fringes at the short ends.
fn rug(k: &mut Kit, w: f64, d: f64, h: f64) {
    let along = d >= w;
    // Fringes stand out at the ends of the longer side.
    let f = 0.045f64.min(w.min(d) * 0.05);
    let (x, y) = if along { (mid(0.0, w), [f, d - f]) } else { (mid(0.0, w - 2.0 * f), [0.0, d]) };
    // (The layers are far enough apart for exported files, which may move a surface by a
    // millimetre or two.)
    k.mat_soft("border", "fabric.grey");
    k.soft_by(x, y, [0.0, h * 0.6], h * 0.35, 0.0, 6, &|p| p);
    let b = 0.09f64.min(w.min(d) * 0.08);
    let inner = |s: Span, b: f64| [s[0] + b, s[1] - b];
    k.mat_soft("field", "fabric.cream");
    k.soft_by(inner(x, b), inner(y, b), [h * 0.2, h * 0.88], h * 0.3, 0.0, 6, &|p| p);
    // Thin lines across the field, close together at its ends.
    k.mat("stripes", "fabric.rust");
    let (long, wide) = if along { (inner(y, b * 2.0), inner(x, b * 1.6)) } else { (inner(x, b * 2.0), inner(y, b * 1.6)) };
    let t = b * 0.16;
    for s in [0.0, 0.035, 0.07, 0.93, 0.965, 1.0, 0.5] {
        let p = mid(lerp(long[0], long[1], s), t);
        let (sx, sy) = if along { (wide, p) } else { (p, wide) };
        k.block(sx, sy, [h * 0.5, h], 0.0);
    }
    k.mat("fringe", "fabric.cream");
    let (ends, side) = if along { ([0.0, d], x) } else { ([x[0] - f, x[1] + f], y) };
    let (threads, step) = split(side, count(side[1] - side[0], 0.022, 8, 220));
    for (i, s) in threads.enumerate() {
        for (e, dir) in [(ends[0], 1.0), (ends[1], -1.0)] {
            let l = f * if i % 2 == 0 { 0.0 } else { 0.12 };
            let (a, b) = (e + dir * l, e + dir * (f + 0.004));
            let run = [a.min(b), a.max(b)];
            let (sx, sy) = if along { (mid(s, step * 0.5), run) } else { (run, mid(s, step * 0.5)) };
            k.block(sx, sy, [0.0, h * 0.3], 0.0);
        }
    }
}

/// Two gathered panels on a rod with rings.
fn curtains(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (hw, y) = (w * 0.5, d * 0.5);
    let r = 0.013f64.min(d * 0.14).min(h * 0.02);
    let rod = h - r * 1.9;
    k.mat("rod", "metal.black");
    k.tube(&[v(-hw + r * 3.0, y, rod), v(hw - r * 3.0, y, rod)], r, 12);
    for s in [-1.0, 1.0] {
        k.at(&[tr(s * (hw - r * 3.4), y, rod), super::kit::ry(90.0 * s)], |k| {
            k.lathe(0.0, 0.0, &[(r, 0.0), (r * 1.7, r * 0.5), (r * 1.9, r * 1.6), (r * 1.4, r * 2.8), (0.0, r * 3.4)], 16);
        });
        let x = s * (hw - r * 6.0);
        k.block(mid(x, r * 1.6), [0.0, y], mid(rod, r * 1.4), r * 0.2);
    }
    let panel = (w * 0.23).min(1.2);
    let folds = count(panel, 0.085, 2, 16);
    let hem = 0.012f64.min(h * 0.01);
    let top = rod - r * 2.3;
    let deep = (d * 0.5 - 0.006).max(d * 0.2);
    let steps = folds * 8;
    for s in [-1.0, 1.0] {
        let outer = s * (hw - r * 7.0);
        k.mat_soft("curtain", "fabric.cream");
        // Folds are even at the top and wander towards the hem.
        let ring = |z: f64, open: f64, sway: f64| -> Ring {
            let line: Vec<(f64, f64)> = (0..=steps)
                .map(|i| {
                    let t = i as f64 / steps as f64;
                    let phase = t * folds as f64 * std::f64::consts::TAU;
                    let drift = sway * ((t * 9.0 + s).sin() * 0.6 + (t * 23.0).sin() * 0.3);
                    let a = deep * open * (0.82 + 0.18 * (t * 13.0 + s * 2.0).sin());
                    (outer - s * (t * panel * (1.0 + 0.05 * sway) + 0.012 * drift), y + a * (phase + drift * 0.8).sin())
                })
                .collect();
            ribbon(&line, 0.003, z)
        };
        k.skin(
            &[ring(hem, 1.0, 1.0), ring(h * 0.3, 0.96, 0.7), ring(h * 0.65, 0.88, 0.3), ring(top - h * 0.02, 0.7, 0.0), ring(top, 0.62, 0.0)],
            false,
        );
        k.mat("rings", "metal.black");
        for x in split([outer - s * panel, outer], folds).0 {
            k.at(&[tr(x, y, rod - r * 0.5), super::kit::ry(90.0)], |k| k.band(&circle(0.0, 0.0, 0.0, r * 1.75, 14), r * 0.16, 5));
        }
    }
}

/// The area between two lines with the same x, as a thin plate.
fn hills(k: &mut Kit, line: &[(f64, f64)], low: f64, z: Span) {
    let ring = |z: f64| line.iter().map(|p| v(p.0, p.1, z)).chain(line.iter().rev().map(|p| v(p.0, low, z))).collect::<Ring>();
    k.skin(&[ring(z[0]), ring(z[1])], false);
}

/// Abstract landscape on paper in a slim frame, facing +Y.
fn painting(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let e = 0.018f64.min(w * 0.06).min(h * 0.06);
    k.at(&[tr(0.0, 0.0, h * 0.5), rx(-90.0), rx(180.0)], |k| {
        // Drawn from behind: y is up, the picture faces -z.
        k.mat("frame", "wood.oak");
        k.frame([-hw, hw], mid(0.0, h), [-d, 0.0], [-hw + e, hw - e], mid(0.0, h - 2.0 * e), 0.0, d * 0.08);
        let (paper, step) = (d * 0.55, d * 0.012);
        k.mat("paper", "paint.white");
        k.block(mid(0.0, w - 1.9 * e), mid(0.0, h - 1.9 * e), [-paper, -d * 0.1], 0.0);
        let (px, py) = (w * 0.5 - e - w.min(h) * 0.12, h * 0.5 - e - w.min(h) * 0.12);
        let layer = |i: f64| [-paper - step * i, -paper + 0.0005 * d];
        k.mat("art.sky", "paint.warm");
        k.block([-px, px], [-py, py], layer(1.0), 0.0);
        k.mat("art.sun", "paint.terracotta");
        let r = (px * 0.42).min(py * 0.36);
        k.cylinder(px * 0.22, py * 0.36, layer(2.0), r, 0.0, 40);
        for (i, part, look, high, amp, phase) in [
            (3.0, "art.far", "paint.blue", 0.02, 0.16, 0.4),
            (4.0, "art.middle", "paint.green", -0.3, 0.15, 2.6),
            (5.0, "art.near", "paint.dark", -0.62, 0.11, 4.4),
        ] {
            k.mat(part, look);
            let line: Vec<(f64, f64)> = spread([-1.0, 1.0], 25)
                .map(|t: f64| (px * t, py * (high + amp * (t * 2.6 + phase).sin() + amp * 0.3 * (t * 6.1 + phase).sin())))
                .collect();
            hills(k, &line, -py, layer(i));
        }
    });
}

/// Mat, two plates, cutlery and a glass, seen by someone sitting at y = `d`.
fn place_setting(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let t = h * 0.1;
    k.mat("mat", "fabric.grey");
    k.slab([-hw, hw], [0.0, d], [0.0, t], 0.01, t * 0.3, 3, 1);
    let r = (w * 0.31).min(d * 0.42);
    let cy = d * 0.52;
    k.mat("plate", "ceramic");
    let plate = |k: &mut Kit, r: f64, z: f64, high: f64| {
        k.lathe(
            0.0,
            cy,
            &[
                (r * 0.6, z),
                (r * 0.62, z + high * 0.14),
                (r * 0.97, z + high * 0.8),
                (r, z + high * 0.92),
                (r * 0.99, z + high),
                (r * 0.68, z + high * 0.42),
                (r * 0.62, z + high * 0.28),
                (0.0, z + high * 0.26),
            ],
            40,
        );
    };
    plate(k, r, t, h * 0.52);
    plate(k, r * 0.7, t + h * 0.3, h * 0.56);
    k.mat("cutlery", "chrome");
    let (l, z) = (r * 1.5, t + 0.0006);
    let s = l / 0.2;
    let handle = |k: &mut Kit, x: f64, from: f64, to: f64| {
        k.limb(
            &[(v(x, to, z + 0.002 * s), 0.005 * s), (v(x, lerp(to, from, 0.5), z + 0.003 * s), 0.0032 * s), (v(x, from, z + 0.003 * s), 0.0026 * s)],
            8,
            0.42,
        );
    };
    // For the sitter facing -Y the fork is on the left (+X), knife and spoon on the right.
    let (near, far) = (cy + l * 0.5, cy - l * 0.5);
    let (fork, knife) = ((r + 0.018 * s).min(hw - 0.012), -(r + 0.016 * s).min(hw - 0.012));
    handle(k, fork, far + l * 0.3, near);
    k.slab(mid(fork, 0.021 * s), [far + l * 0.2, far + l * 0.32], [z + 0.0015 * s, z + 0.0036 * s], 0.008 * s, 0.0005 * s, 4, 1);
    for x in spread([fork - 0.0088 * s, fork + 0.0088 * s], 4) {
        k.block(mid(x, 0.0028 * s), [far, far + l * 0.22], [z + 0.0018 * s, z + 0.0036 * s], 0.0);
    }
    handle(k, knife, far + l * 0.48, near);
    k.slab(mid(knife, 0.016 * s), [far, far + l * 0.5], [z, z + 0.0016 * s], 0.008 * s, 0.0003, 4, 1);
    let g = 0.034f64.min(w * 0.08).min(d * 0.1);
    let (gx, gy, z, high) = (knife + g * 0.6, (cy - r - g * 0.2).max(g * 1.02), t, 0.1);
    k.mat("glass", "glass");
    k.lathe(
        gx.max(-hw + g),
        gy,
        &[(g * 0.8, z), (g * 0.84, z + 0.003), (g, z + high), (g * 0.95, z + high), (g * 0.78, z + 0.014), (0.0, z + 0.012)],
        32,
    );
}
