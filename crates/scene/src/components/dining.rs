//! Dining chairs and tables, and tables with their chairs.

use super::build::Args;
use super::fittings::shell;
use super::kit::{Kit, Span, circle, count, lerp, mid, oval, rect, rx, rz, smooth, spread, tr, v};
use super::living::credenza;

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    match id {
        "chair.dining" => chair(k, w, d, h),
        "stool.bar" => stool(k, w, d, h),
        "table.dining" => table(k, w, d, h),
        "table.round" => round_table(k, w, d, h),
        "set.dining" => {
            table(k, w, d, h);
            around(k, w, d, a.count("seats"), 0.52, |k| chair(k, 0.48, 0.55, (h * 1.12).min(0.84)));
        }
        _ => credenza(k, w, d, h),
    }
}

/// Seats that fit around a table, each side with at least 50 cm per person.
pub(super) fn most_seats(w: f64, d: f64) -> usize {
    let on = |side: f64| (side / 0.5) as usize;
    2 * (on(w) + on(d))
}

/// Places chairs around the table, facing it: along the long sides first, a comfortable width
/// apart, then at the ends. `depth` is how far the back of a chair stands from the table.
pub(super) fn around(k: &mut Kit, w: f64, d: f64, seats: usize, depth: f64, mut one: impl FnMut(&mut Kit)) {
    let (long, short) = (w.max(d), w.min(d));
    let room = |side: f64, each: f64| (side / each) as usize;
    let mut sides = (seats / 2).min(room(long, 0.62));
    let ends = (seats - 2 * sides).min(2 * room(short, 0.5));
    sides = sides.max((seats - ends).div_ceil(2));
    let mut left = seats;
    // Side after side: its middle, the turn of the chairs, its length and number of seats.
    let (first, last) = (if d >= w { [90.0, -90.0] } else { [180.0, 0.0] }, if d >= w { [180.0, 0.0] } else { [90.0, -90.0] });
    let plan = [(first[0], long, sides), (first[1], long, sides), (last[0], short, ends.div_ceil(2)), (last[1], short, ends / 2)];
    for (turn, length, n) in plan {
        let n = n.min(left);
        left -= n;
        let away = if turn == 0.0 || turn == 180.0 { d * 0.5 } else { w * 0.5 };
        let free = (length - 0.62 * n as f64).max(0.0) * 0.3;
        let half = (length - free) * 0.5 * (1.0 - 1.0 / n.max(1) as f64);
        for s in spread([-half, half], n) {
            k.at(&[tr(0.0, d * 0.5, 0.0), rz(turn), tr(s, -away - depth + 0.16, 0.0)], &mut one);
        }
    }
}

/// Upholstered seat and curved back on wooden legs.
fn chair(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (seat, t) = (h * 0.56, 0.07f64.min(h * 0.09));
    let r = 0.017f64.min(w * 0.04);
    k.mat("legs", "wood.oak");
    let (x, front, back) = (w * 0.5 - r * 2.6, d - r * 2.2, r * 1.2);
    for s in [-1.0, 1.0] {
        k.limb(&[(v(s * (x + r), front, 0.0), r * 0.62), (v(s * (x - r), front - r * 2.0, seat - t * 0.8), r)], 10, 1.0);
        k.limb(
            &[(v(s * (x + r), back, 0.0), r * 0.62), (v(s * (x - r), d * 0.2, seat - t * 0.8), r), (v(s * (x - r), d * 0.17, seat + t), r * 0.8)],
            10,
            1.0,
        );
        k.block(mid(s * (x - r), r * 1.1), [d * 0.2, front - r * 2.0], [seat - t * 1.15, seat - t * 0.6], 0.002);
    }
    for y in [d * 0.24, front - r * 2.0] {
        k.block([-x + r, x - r], mid(y, r * 1.1), [seat - t * 1.15, seat - t * 0.6], 0.002);
    }
    k.mat_soft("seat", "fabric.grey");
    let taper = |p: bidcad_geom::Vec3| v(p.x * lerp(0.9, 1.0, p.y / d), p.y, p.z - 0.012 * smooth(d * 0.8, d, p.y));
    k.soft_by([-w * 0.5 + 0.004, w * 0.5 - 0.004], [d * 0.16, d - 0.002], [seat - t * 0.75, seat + t * 0.25], t * 0.42, t * 0.16, 7, &taper);
    // The back curves around the sitter and leans.
    k.mat_soft("back", "fabric.grey");
    let half = w * 0.47;
    let line: Vec<(f64, f64)> = spread([-1.0, 1.0], 13).map(|s: f64| (half * s, d * 0.16 * s * s)).collect();
    let tall = h - seat;
    k.at(&[tr(0.0, d * 0.135, seat + t * 0.4), rx(9.0)], |k| {
        shell(k, &line, 0.042f64.min(d * 0.09), 0.0, &|s| tall * 0.985 - t * 0.4 - tall * 0.12 * (2.0 * s - 1.0).abs().powi(3));
    });
}

/// High stool with a low back and a foot ring.
fn stool(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (seat, t) = (h * 0.76, 0.065f64.min(h * 0.08));
    let r = 0.011f64.min(w * 0.035);
    k.mat("legs", "metal.black");
    let (x, front, back) = (w * 0.5 - r * 1.2, d - r * 1.2, r * 1.2);
    let (ix, inner) = (w * 0.34, [d * 0.22, d * 0.8]);
    let z = h * 0.27;
    let part = z / (seat - t);
    for s in [-1.0, 1.0] {
        k.tube(&[v(s * x, front, 0.0), v(s * ix, inner[1], seat - t)], r, 10);
        k.tube(&[v(s * x, back, 0.0), v(s * ix, inner[0], seat - t)], r, 10);
    }
    k.mat("footrest", "brass");
    let (rx_, y) = (lerp(x, ix, part), [lerp(back, inner[0], part), lerp(front, inner[1], part)]);
    let ring: Vec<_> = rect([-rx_, rx_], y, z, 0.03f64.min(w * 0.1), 4);
    k.band(&ring, r * 0.8, 8);
    k.mat_soft("seat", "leather.brown");
    k.soft([-w * 0.46, w * 0.46], [d * 0.1, d * 0.95], [seat - t, seat], t * 0.4, t * 0.14);
    k.mat_soft("back", "leather.brown");
    let line: Vec<(f64, f64)> = spread([-1.0, 1.0], 13).map(|s: f64| (w * 0.46 * s, d * 0.05 + d * 0.3 * s.abs().powi(3))).collect();
    shell(k, &line, 0.036f64.min(d * 0.08), seat - t * 0.4, &|s| h - (h - seat) * 0.35 * (2.0 * s - 1.0).abs().powi(4));
}

/// Solid top with a shadow line underneath, on tapered legs.
fn table(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (hw, t) = (w * 0.5, 0.036f64.min(h * 0.07));
    k.mat("top", "wood.oak");
    let ring = |z: f64, i: f64| rect([-hw + i, hw - i], [i, d - i], z, 0.03f64.min(w * 0.05), 4);
    let slope = t * 0.9;
    k.skin(&[ring(h - t, slope), ring(h - t * 0.45, 0.0), ring(h - 0.003, 0.0), ring(h, 0.003)], false);
    k.mat("legs", "wood.oak");
    let (s, i) = (0.085f64.min(w * 0.1), (w * 0.1).min(0.12));
    for x in [-hw + i, hw - i] {
        for (y, e) in [(i, -1.0), (d - i, 1.0)] {
            k.leg(v(x, y, h - t), v(x + x.signum() * s * 0.25, y + e * s * 0.25, 0.0), s, s * 0.55);
        }
    }
    let (a, b) = (h - t - 0.055f64.min(h * 0.1), h - t);
    for x in [-hw + i, hw - i] {
        k.block(mid(x, s * 0.3), [i, d - i], [a, b], 0.002);
    }
    for y in [i, d - i] {
        k.block([-hw + i, hw - i], mid(y, s * 0.3), [a, b], 0.002);
    }
}

/// Round (or oval) top on a fluted pedestal.
fn round_table(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (a, b, cy) = (w * 0.5, d * 0.5, d * 0.5);
    let t = 0.034f64.min(h * 0.07);
    k.mat("top", "wood.walnut");
    let ring = |z: f64, i: f64| oval(0.0, cy, z, a - i, b - i, 2.0, 56);
    k.skin(&[ring(h - t, t), ring(h - t * 0.4, 0.0), ring(h - 0.003, 0.0), ring(h, 0.003)], false);
    k.mat("legs", "wood.walnut");
    // The pedestal widens to the floor; its flutes are ridges of the section.
    let flute = |z: f64, r: f64| {
        let n = 72;
        let c = circle(0.0, 0.0, z, 1.0, n);
        c.iter().enumerate().map(|(i, p)| v(p.x * r * a * dent(i), cy + p.y * r * b * dent(i), z)).collect::<Vec<_>>()
    };
    k.skin(&[flute(0.0, 0.46), flute(h * 0.035, 0.46), flute(h * 0.3, 0.31), flute(h * 0.7, 0.24), flute(h - t, 0.3)], false);
}

fn dent(i: usize) -> f64 {
    if i.is_multiple_of(3) { 0.955 } else { 1.0 }
}

/// Chair on a thin metal frame: meetings and the terrace.
pub(super) fn frame_chair(k: &mut Kit, w: f64, d: f64, h: f64, looks: (&'static str, &'static str), slats: bool) {
    let seat = h * 0.55;
    let r = 0.0105f64.min(w * 0.03);
    k.mat("legs", looks.0);
    let hx = w * 0.5 - r;
    for s in [-1.0, 1.0] {
        // Front leg, arm and back leg are one bent tube.
        let x = s * hx;
        k.pipe(&[v(x, d - r, 0.0), v(x, d * 0.86, h * 0.76), v(x, d * 0.16, h * 0.78), v(x, r, 0.0)], r, 0.05);
        k.tube(&[v(s * hx * 0.9, d * 0.9, seat - 0.012), v(s * hx * 0.9, d * 0.18, seat - 0.03), v(s * hx * 0.86, r * 2.5, h - 0.01)], r * 0.9, 8);
    }
    for (y, z) in [(d * 0.88, seat - 0.014), (d * 0.2, seat - 0.03)] {
        k.tube(&[v(-hx, y, z), v(hx, y, z)], r * 0.9, 8);
    }
    let cw: Span = [-hx * 0.86, hx * 0.86];
    if slats {
        k.mat("seat", looks.1);
        for y in spread([d * 0.24, d * 0.9], 7) {
            k.block(cw, mid(y, d * 0.085), [seat - 0.012, seat + 0.006], 0.003);
        }
        k.mat("back", looks.1);
        for t in spread([0.32, 0.97], count(h - seat, 0.075, 2, 6)) {
            let (y, z) = (lerp(d * 0.18, r * 2.5, t) + r * 0.9, lerp(seat, h - 0.01, t));
            k.at(&[tr(0.0, y, z), rx(16.0)], |k| k.block(cw, [0.0, 0.014], mid(0.0, (h - seat) * 0.14), 0.003));
        }
    } else {
        k.mat_soft("seat", looks.1);
        k.soft(cw, [d * 0.16, d * 0.93], [seat - 0.02, seat + 0.03], 0.02, 0.006);
        k.mat_soft("back", looks.1);
        k.at(&[tr(0.0, d * 0.17, seat + 0.05), rx(atan_deg(d * 0.17 - r * 2.5, h - seat))], |k| {
            k.soft_by(cw, [0.0, 0.04f64.min(d * 0.1)], [0.0, (h - seat) * 0.97 - 0.055], 0.018, 0.006, 5, &|p| p);
        });
    }
}

fn atan_deg(a: f64, b: f64) -> f64 {
    a.atan2(b).to_degrees()
}
