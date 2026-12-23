//! Lamps. `power` is the light they give, in watts, `white` its colour: 0 warm, 1 neutral. A
//! glowing part never hides the light inside it, a metal one does: bulbs sit where they can shine out.

use super::build::Args;
use super::fittings::{ball, bulb, shade, table_lamp};
use super::kit::{Glow, Kit, bend, mid, rx, tr, v};
use crate::moving::{MoverKind, Tie};

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let light = k.mover("light", MoverKind::Lamp, Tie::Free);
    let glow = Glow { power: a.get("power"), white: a.get("white"), on: true }.switched(light);
    let (r, cy) = (w.min(d) * 0.5, d * 0.5);
    match id {
        "lamp.downlight" => {
            // Trim ring and a glowing disc set back into it.
            k.mat("frame", "metal.white");
            k.hoop(0.0, cy, &[(r, -h * 0.55), (r, 0.0), (r * 0.7, 0.0), (r * 0.72, -h * 0.4), (r * 0.8, -h), (r * 0.9, -h)], 40);
            k.mat("bulb", glow.material());
            k.cylinder(0.0, cy, [-h * 0.42, -h * 0.2], r * 0.72, 0.0, 32);
            if glow.power > 0.0 {
                k.spot(v(0.0, cy, -h - 0.004), r * 0.5, 100.0, glow.power, glow.color());
            }
        }
        "lamp.pendant" => pendant(k, cy, r, h, glow),
        "lamp.chandelier" => chandelier(k, cy, r, h, glow),
        "lamp.floor" => floor_lamp(k, cy, r, h, glow),
        "lamp.table" => table_lamp(k, 0.0, cy, 0.0, h, r, glow),
        "lamp.wall" => wall_lamp(k, w, d, h, glow),
        "lamp.wall.outdoor" => outdoor_wall_lamp(k, w, d, h, glow),
        "lamp.linear" => {
            k.mat("body", "metal.black");
            let t = 0.004f64.min(d * 0.1);
            k.block(mid(0.0, w), [0.0, d], [-h * 0.7, 0.0], 0.002);
            for y in [[0.0, t], [d - t, d]] {
                k.block(mid(0.0, w), y, [-h, -h * 0.69], 0.0);
            }
            k.mat("bulb", glow.material());
            k.block(mid(0.0, w - 0.004), [t, d - t], [-h * 0.94, -h * 0.68], 0.0);
            if glow.power > 0.0 {
                k.panel(v(0.0, cy, -h - 0.002), [w - 0.01, (d - 2.0 * t).max(0.002)], glow.power, glow.color());
            }
        }
        "lamp.ceiling" => {
            k.mat("frame", "brass");
            k.hoop(0.0, cy, &[(r, -h * 0.42), (r, 0.0), (r * 0.9, 0.0), (r * 0.9, -h * 0.42)], 48);
            k.mat_soft("shade", glow.material());
            k.lathe(
                0.0,
                cy,
                &[(0.0, -h), (r * 0.5, -h * 0.98), (r * 0.8, -h * 0.88), (r * 0.94, -h * 0.68), (r * 0.955, -h * 0.4), (r * 0.955, -h * 0.05)],
                48,
            );
            if glow.power > 0.0 {
                k.bulb(v(0.0, cy, -h * 0.72), (h * 0.2).min(r * 0.4), glow.power, glow.color());
            }
        }
        "lamp.street.tall" => tall_street_lamp(k, w, d, h, glow),
        _ => street_lamp(k, w, d, h, glow),
    }
}

/// Metal dome on a cord.
fn pendant(k: &mut Kit, cy: f64, r: f64, h: f64, glow: Glow) {
    let dome = (r * 1.15).min(h * 0.5);
    let z = -h;
    k.mat("metal", "brass");
    let rose = 0.05f64.min(r * 0.5);
    k.lathe(0.0, cy, &[(rose * 0.2, -0.026f64.max(z * 0.1)), (rose, -0.02f64.max(z * 0.08)), (rose, 0.0)], 28);
    k.lathe(0.0, cy, &[(r * 0.16, z + dome * 0.96), (r * 0.17, z + dome * 1.12), (r * 0.06, z + dome * 1.2)], 20);
    k.mat("cord", "plastic.black");
    k.cylinder(0.0, cy, [z + dome * 1.18, -0.02f64.max(z * 0.08)], 0.003f64.min(r * 0.03), 0.0, 8);
    k.mat_soft("shade", "metal.black");
    let t = 0.003f64.min(r * 0.03);
    let outer = [(1.0, 0.0), (0.985, 0.14), (0.9, 0.42), (0.7, 0.7), (0.42, 0.89), (0.2, 0.97)];
    let mut profile: Vec<(f64, f64)> = outer.iter().map(|(a, b)| (a * r, z + b * dome)).collect();
    profile.push((0.0, z + dome));
    k.hoop(0.0, cy, &[profile, inside(&outer, r, z, dome, t, true)].concat(), 48);
    // Bright inside, a skin of its own just within the dome.
    k.mat_soft("lining", "paint.white");
    k.hoop(0.0, cy, &[inside(&outer, r, z + t * 0.2, dome, t * 1.3, false), inside(&outer, r, z + t * 0.2, dome, t * 2.0, true)].concat(), 48);
    k.mat("metal", "brass");
    k.cylinder(0.0, cy, [z + dome * 0.6, z + dome * 0.96], r * 0.09, 0.002, 16);
    bulb(k, 0.0, cy, z + dome * 0.36, (r * 0.24).min(0.045), glow);
}

/// The profile of a dome moved inwards; `down`: from the middle to the rim.
fn inside(outer: &[(f64, f64)], r: f64, z: f64, dome: f64, t: f64, down: bool) -> Vec<(f64, f64)> {
    let mut line: Vec<(f64, f64)> = outer.iter().map(|(a, b)| ((a * r - t).max(0.0), z + (b * dome - t * b).max(0.0))).collect();
    line.push((0.0, z + dome - t));
    if down {
        line.reverse();
    }
    line
}

/// Curved arms with glass globes around a turned column.
fn chandelier(k: &mut Kit, cy: f64, r: f64, h: f64, glow: Glow) {
    let globe = (r * 0.17).min(h * 0.12);
    let (hub, arms) = (-h * 0.86, if r > 0.6 { 8 } else { 6 });
    k.mat("metal", "brass");
    let s = r * 0.05;
    k.lathe(0.0, cy, &[(r * 0.04, -h * 0.05), (r * 0.17, -h * 0.03), (r * 0.17, 0.0)], 28);
    k.cylinder(0.0, cy, [hub, -h * 0.03], s * 0.4, 0.0, 10);
    k.mat_soft("column", "brass");
    k.lathe(
        0.0,
        cy,
        &[
            (0.0, -h),
            (s * 0.7, -h * 0.985),
            (s * 0.5, -h * 0.965),
            (s * 1.8, -h * 0.92),
            (s * 2.0, hub),
            (s * 1.2, -h * 0.81),
            (s * 0.6, -h * 0.77),
            (s * 1.0, -h * 0.72),
            (s * 0.4, -h * 0.68),
        ],
        28,
    );
    for i in 0..arms {
        let turn = 360.0 * f64::from(i) / f64::from(arms);
        k.at(&[tr(0.0, cy, 0.0), super::kit::rz(turn)], |k| {
            let out = r - globe * 1.02;
            let seat = -h * 0.8;
            k.mat("metal", "brass");
            let path = bend(&[v(s, 0.0, hub), v(out * 0.45, 0.0, hub - h * 0.09), v(out, 0.0, hub - h * 0.05), v(out, 0.0, seat)], r * 0.3);
            k.tube(&path, s * 0.26, 8);
            k.lathe(out, 0.0, &[(s * 0.3, seat - s * 0.3), (globe * 0.5, seat), (globe * 0.52, seat + s * 0.3)], 20);
            k.mat_soft("shade", glow.shade());
            let z = seat + globe * 0.96;
            ball(k, out, 0.0, z, globe, 16);
            bulb(k, out, 0.0, z, globe * 0.42, glow.share(f64::from(arms)));
        });
    }
}

/// Drum shade on a slim stem.
fn floor_lamp(k: &mut Kit, cy: f64, r: f64, h: f64, glow: Glow) {
    k.mat("metal", "metal.black");
    let foot = r * 0.72;
    k.lathe(0.0, cy, &[(foot * 0.98, 0.0), (foot, 0.003), (foot, 0.014), (foot * 0.97, 0.018), (foot * 0.08, 0.022)], 40);
    k.mat("knobs", "brass");
    k.cylinder(0.0, cy, [h * 0.72, h * 0.755], 0.015f64.min(r * 0.12), 0.002, 16);
    let tall = (r * 1.35).min(h * 0.24);
    let top = h - tall * 0.07;
    shade(k, 0.0, cy, [top - tall, top], (r, r * 0.92), (0.01, 0.0095f64.min(r * 0.08)), glow);
}

/// Frosted globe on a bracket. Its lowest point is at z = 0.
fn wall_lamp(k: &mut Kit, w: f64, d: f64, h: f64, glow: Glow) {
    let g = (w * 0.5).min(d * 0.42).min(h * 0.3);
    let (y, plate) = (d - g, (w * 0.36).min(h * 0.2));
    k.mat("metal", "brass");
    k.at(&[tr(0.0, 0.0, plate), rx(-90.0)], |k| k.cylinder(0.0, 0.0, [0.0, 0.014f64.min(d * 0.1)], plate, 0.003, 32));
    let r = 0.006f64.min(w * 0.06);
    let seat = h - 2.0 * g - r * 1.5;
    k.pipe(&[v(0.0, 0.004, plate), v(0.0, y, plate), v(0.0, y, seat)], r, 0.03);
    k.lathe(0.0, y, &[(r, seat - r), (g * 0.5, seat), (g * 0.52, seat + r * 1.6)], 24);
    k.mat_soft("shade", glow.shade());
    ball(k, 0.0, y, h - g, g, 24);
    bulb(k, 0.0, y, h - g, g * 0.36, glow);
}

/// Dark box that lights the wall upwards and downwards. Its lowest point is at z = 0.
fn outdoor_wall_lamp(k: &mut Kit, w: f64, d: f64, h: f64, glow: Glow) {
    let (hw, t) = (w * 0.5, 0.006f64.min(w * 0.08).min(d * 0.08));
    let y = [d * 0.16, d];
    k.mat("body", "metal.black");
    k.block(mid(0.0, w * 0.7), [0.0, y[0] + t], [h * 0.2, h * 0.8], 0.002);
    k.frame([-hw, hw], y, [0.0, h], [-hw + t, hw - t], [y[0] + t, y[1] - t], 0.002, 0.0015);
    k.block([-hw + t * 0.9, hw - t * 0.9], [y[0] + t * 0.9, y[1] - t * 0.9], [h * 0.14, h * 0.86], 0.0);
    k.mat("bulb", glow.material());
    let (cy, inner) = ((y[0] + y[1]) * 0.5, [-hw + t, hw - t]);
    for z in [[h * 0.1, h * 0.141], [h * 0.859, h * 0.9]] {
        k.block(inner, [y[0] + t, y[1] - t], z, 0.0);
    }
    if glow.power > 0.0 {
        k.spot(v(0.0, cy, -0.004), w * 0.2, 80.0, glow.power * 0.5, glow.color());
        k.at(&[tr(0.0, cy, h + 0.004), rx(180.0)], |k| k.spot(v(0.0, 0.0, 0.0), w * 0.2, 80.0, glow.power * 0.5, glow.color()));
    }
}

/// Mast at the back, flat head reaching over the street.
fn street_lamp(k: &mut Kit, w: f64, d: f64, h: f64, glow: Glow) {
    let r = 0.055f64.min(w * 0.16).min(d * 0.08);
    let y = r * 2.2;
    k.mat("body", "metal.black");
    k.lathe(0.0, y, &[(r * 2.1, 0.0), (r * 2.1, h * 0.004), (r * 1.3, h * 0.01), (r * 1.25, h * 0.16), (r, h * 0.17)], 20);
    k.limb(&[(v(0.0, y, h * 0.16), r), (v(0.0, y, h * 0.9), r * 0.7)], 16, 1.0);
    let head = (d * 0.42).min(0.55);
    let top = h - 0.05f64.min(h * 0.03);
    let arm: Vec<_> = bend(&[v(0.0, y, h * 0.89), v(0.0, y, top), v(0.0, d - head * 0.7, top)], d * 0.4).iter().map(|p| (*p, r * 0.62)).collect();
    k.limb(&arm, 12, 1.0);
    let hw = w * 0.5;
    let z = h - 0.09f64.min(h * 0.05);
    k.slab([-hw, hw], [d - head, d], [z, h], hw * 0.7, 0.02f64.min(h * 0.01), 6, 2);
    k.mat("bulb", glow.material());
    k.slab([-hw * 0.7, hw * 0.7], [d - head * 0.82, d - head * 0.12], [z - 0.006, z + 0.002], hw * 0.4, 0.002, 4, 1);
    if glow.power > 0.0 {
        k.spot(v(0.0, d - head * 0.47, z - 0.012), hw * 0.4, 130.0, glow.power, glow.color());
    }
}

/// Tall mast whose upper part bends over the road in one curve, with a head that follows it.
fn tall_street_lamp(k: &mut Kit, w: f64, d: f64, h: f64, glow: Glow) {
    let r = 0.1f64.min(w * 0.24).min(d * 0.06);
    let y = r * 2.0;
    k.mat("body", "galvanized");
    k.lathe(0.0, y, &[(r * 2.0, 0.0), (r * 2.0, h * 0.003), (r * 1.3, h * 0.008), (r * 1.25, h * 0.12), (r, h * 0.13)], 20);
    // A quarter of an ellipse from the mast to a little before the head.
    let long = (d * 0.36).min(h * 0.12);
    let (bend, end, top) = (h * 0.72, d - long * 0.9, h - long * 0.31);
    let (tilt, steps) = (76.0f64, 14);
    let arc = (0..=steps).map(|i| {
        let (s, c) = (tilt * f64::from(i) / f64::from(steps)).to_radians().sin_cos();
        let q = tilt.to_radians();
        (v(0.0, y + (end - y) * (1.0 - c) / (1.0 - q.cos()), bend + (top - bend) * s / q.sin()), r * (0.72 - 0.3 * f64::from(i) / f64::from(steps)))
    });
    k.limb(&std::iter::once((v(0.0, y, h * 0.12), r)).chain(arc).collect::<Vec<_>>(), 14, 1.0);
    let hw = w * 0.5;
    k.at(&[tr(0.0, end, top), rx(90.0 - tilt)], |k| {
        let t = long * 0.09;
        k.slab([-hw, hw], [-long * 0.12, long * 0.9], [-t * 0.8, t], hw * 0.8, t * 0.5, 6, 2);
        k.mat("bulb", glow.material());
        k.slab([-hw * 0.72, hw * 0.72], [long * 0.12, long * 0.8], [-t * 0.95, -t * 0.7], hw * 0.5, t * 0.05, 4, 1);
        if glow.power > 0.0 {
            k.at(&[tr(0.0, long * 0.46, -t * 1.05), rx(tilt - 90.0)], |k| k.spot(v(0.0, 0.0, 0.0), hw * 0.4, 135.0, glow.power, glow.color()));
        }
    });
}
