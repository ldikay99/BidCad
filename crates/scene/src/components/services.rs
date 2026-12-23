//! Laundry, heating, electrical and ventilation equipment.

use super::build::Args;
use super::fittings::{ball, door};
use super::inside::{Room, hollow};
use super::kit::{Kit, Span, circle, count, mid, rect, rx, rz, split, spread, tr, v};
use super::kitchen::{Run, base_run};
use crate::moving::{MoverKind, Step, Tie, Way};

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    match id {
        "washer" => laundry_machine(k, w, d, h, false),
        "dryer" => laundry_machine(k, w, d, h, true),
        "sink.laundry" => {
            let (x, y) = ([-hw, hw], [0.0, d]);
            base_run(k, &Run { x, y, top: [x, y], h, t: 0.03f64.min(h * 0.08), sink: Some(0.0), material: "wood.oak" });
        }
        "water.heater" => wall_heater(k, w, d, h),
        "water.heater.tank" => tank_heater(k, w, d, h),
        "furnace" => furnace(k, w, d, h),
        "condenser" => condenser(k, w, d, h),
        "panel.electrical" => electrical_panel(k, w, d, h),
        "meter.gas" => gas_meter(k, w, d, h),
        "meter.electric" => electric_meter(k, w, d, h),
        "diffuser.supply" => diffuser(k, w, d, h),
        "grille.return" => return_grille(k, w, d, h),
        "fan.exhaust" => exhaust_fan(k, w, d, h),
        "receptacle" => receptacle(k, w, d, h),
        "switch" => switch(k, w, d, h),
        "smoke.alarm" => smoke_alarm(k, w, d, h),
        _ => steel_shelving(k, w, d, h),
    }
}

/// Draws lying down what stands on the face at `y`: x to the side, -y up, z outwards.
fn on_face(k: &mut Kit, x: f64, y: f64, z: f64, f: impl FnOnce(&mut Kit)) {
    k.at(&[tr(x, y, z), rx(-90.0)], f);
}

/// Front loader with a round door; the dryer has a wider door and a grille instead of a drawer.
fn laundry_machine(k: &mut Kit, w: f64, d: f64, h: f64, dryer: bool) {
    let hw = w * 0.5;
    let foot = 0.015f64.min(h * 0.03);
    let face = d - 0.06f64.min(d * 0.16);
    let hold = k.mover("door", MoverKind::Leaf, Tie::Free);
    let r = (w * if dryer { 0.36 } else { 0.34 }).min(h * 0.29);
    k.mat("legs", "rubber");
    for x in [-hw * 0.82, hw * 0.82] {
        for y in [d * 0.1, face - d * 0.08] {
            k.cylinder(x, y, [0.0, foot + 0.002], 0.022f64.min(w * 0.05), 0.0, 12);
        }
    }
    k.mat("body", "metal.white");
    let body = Room { x: [-hw, hw], y: [0.0, face], z: [foot, h - 0.022f64.min(h * 0.04)] };
    if hold.inside {
        drum(k, body, [0.0, h * 0.46], r * 0.76);
    } else {
        k.slab(body.x, body.y, body.z, 0.008, 0.004, 2, 1);
    }
    k.slab([-hw, hw], [0.0, face + 0.004], [h - 0.02f64.min(h * 0.036), h], 0.01, 0.006, 2, 2);
    // Control panel across the top of the front.
    let strip = h * 0.14;
    let z = h - 0.024f64.min(h * 0.045) - strip * 0.5;
    k.mat("panel", if dryer { "lacquer.grey" } else { "metal.white" });
    k.block([-hw + 0.003, hw - 0.003], [face - 0.002, face + 0.008], mid(z, strip * 0.96), 0.003);
    k.mat("glass", "screen");
    k.block(mid(-w * 0.24, w * 0.3), [face + 0.007, face + 0.009], mid(z, strip * 0.5), 0.0);
    k.mat("marks", "lamp.neutral");
    k.block(mid(-w * 0.3, w * 0.07), [face + 0.0085, face + 0.0095], mid(z, strip * 0.12), 0.0);
    k.mat("knobs", "aluminium");
    on_face(k, w * 0.04, face + 0.007, z, |k| {
        let r = strip * 0.27;
        k.lathe(0.0, 0.0, &[(r * 1.15, 0.0), (r * 1.15, 0.003), (r, 0.004), (r * 0.94, 0.022), (r * 0.86, 0.025)], 28);
    });
    if dryer {
        k.mat("gaps", "plastic.black");
        for z in spread([h * 0.06, h * 0.12], 4) {
            k.block(mid(0.0, w * 0.6), [face - 0.001, face + 0.0015], mid(z, h * 0.008), 0.0);
        }
    } else {
        k.mat("body", "metal.white");
        k.block(mid(w * 0.34, w * 0.26), [face + 0.007, face + 0.012], mid(z, strip * 0.66), 0.002);
        k.mat("gaps", "plastic.black");
        k.block(mid(w * 0.34, w * 0.27), [face + 0.007, face + 0.0088], mid(z, strip * 0.72), 0.0);
    }
    // The door turns about its right edge, a little before the body.
    let room = d - face;
    let way = Way::Turn { pin: v(r, face + room * 0.35, 0.0), axis: bidcad_geom::Vec3::Z, from: 0.0, to: -1.9 };
    k.hang(vec![Step::new(hold.n, way)], |k| {
        on_face(k, 0.0, face, h * 0.46, |k| {
            k.mat("doors", if dryer { "metal.white" } else { "chrome" });
            k.hoop(
                0.0,
                0.0,
                &[(r, 0.0), (r, room * 0.35), (r * 0.95, room * 0.62), (r * 0.82, room * 0.68), (r * 0.76, room * 0.5), (r * 0.76, 0.0)],
                48,
            );
            k.mat("glass", "screen");
            k.lathe(0.0, 0.0, &[(r * 0.78, 0.001), (r * 0.78, room * 0.48), (r * 0.66, room * 0.62), (r * 0.4, room * 0.74), (0.0, room * 0.78)], 40);
            k.mat("handles", "plastic.black");
            k.slab(mid(-r * 0.88, r * 0.14), mid(0.0, r * 0.36), [room * 0.4, room * 0.76], r * 0.05, 0.003, 3, 1);
        })
    });
}

/// A body with a round hole in its front and the drum behind it. `at`: the middle of the hole.
fn drum(k: &mut Kit, b: Room, at: [f64; 2], r: f64) {
    let t = 0.02f64.min(b.deep() * 0.1).min(b.wide() * 0.05);
    let front = b.y[1] - t;
    let inner = hollow(k, Room { y: [b.y[0], front], ..b }, t);
    // The front: a plate between its outline and the hole, with a point at each of its corners.
    let (wide, high) = ([b.x[0] - at[0], b.x[1] - at[0]], [b.z[0] - at[1], b.z[1] - at[1]]);
    let mut turns: Vec<f64> = (0..36).map(|i| std::f64::consts::TAU * f64::from(i) / 36.0).collect();
    turns.extend(wide.into_iter().flat_map(|x| high.map(|z| z.atan2(x).rem_euclid(std::f64::consts::TAU))));
    turns.sort_by(f64::total_cmp);
    let far = |d: f64, s: Span| if d.abs() < 1e-9 { f64::MAX } else { (if d > 0.0 { s[1] } else { s[0] }) / d };
    let ring = |y: f64, hole: bool| -> Vec<bidcad_geom::Vec3> {
        turns
            .iter()
            .map(|a| {
                let (s, c) = a.sin_cos();
                let l = if hole { r } else { far(c, wide).min(far(s, high)) };
                v(at[0] + c * l, y, at[1] + s * l)
            })
            .collect()
    };
    k.skin(&[ring(front, false), ring(b.y[1], false), ring(b.y[1], true), ring(front, true)], true);
    // The drum opens to the front, with ribs that carry the clothes round.
    k.mat("drum", "steel");
    let wide = (r * 1.2).min(inner.wide() * 0.48).min(at[1] - inner.z[0]).min(inner.z[1] - at[1]).max(r);
    let deep = (front - inner.y[0]) * 0.92;
    k.at(&[tr(at[0], front, at[1]), rx(-90.0)], |k| {
        let wall = 0.004f64.min(deep * 0.1);
        k.skin(
            &[
                circle(0.0, 0.0, 0.0, r, 28),
                circle(0.0, 0.0, -deep * 0.08, wide, 28),
                circle(0.0, 0.0, -deep, wide, 28),
                circle(0.0, 0.0, -deep, wide * 0.05, 28),
                circle(0.0, 0.0, -deep + wall, wide * 0.05, 28),
                circle(0.0, 0.0, -deep + wall, wide - wall, 28),
                circle(0.0, 0.0, -deep * 0.08, wide - wall, 28),
                circle(0.0, 0.0, 0.0, r - wall, 28),
            ],
            true,
        );
        for i in 0..3 {
            k.at(&[super::kit::rz(120.0 * f64::from(i) + 30.0)], |k| {
                let out = wide - wall;
                k.block([out * 0.84, out + wall * 0.5], mid(0.0, out * 0.12), [-deep * 0.92, -deep * 0.14], 0.0);
            });
        }
    });
}

/// Pipe that leaves an object, with a nut.
fn stub(k: &mut Kit, x: f64, y: f64, z: Span, r: f64, part: &'static str, look: &'static str) {
    k.mat(part, look);
    k.cylinder(x, y, z, r, 0.0, 12);
    k.mat("fittings", "brass");
    let up = z[1] - z[0];
    k.cylinder(x, y, [z[0] + up * 0.55, z[0] + up * 0.8], r * 1.5, 0.001, 6);
}

/// Tankless heater; pipes below and flue stubs above are part of the height.
fn wall_heater(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let z = [h * 0.13, h * 0.93];
    k.mat("body", "metal.white");
    k.slab([-hw, hw], [0.0, d - 0.004], z, 0.03f64.min(w * 0.08), 0.012, 5, 3);
    k.mat("gaps", "plastic.grey");
    k.block([-hw + 0.001, hw - 0.001], [d * 0.12, d * 0.13], z, 0.0);
    k.mat("glass", "screen");
    k.slab(mid(0.0, w * 0.34), [d - 0.006, d], mid(h * 0.42, h * 0.1), 0.0, 0.0015, 1, 1);
    k.mat("marks", "lamp.neutral");
    k.block(mid(0.0, w * 0.1), [d - 0.0005, d + 0.0005], mid(h * 0.42, h * 0.025), 0.0);
    let low = [0.0, z[0] + 0.01];
    for (x, r, part, look) in [
        (-0.32, 0.011, "pipes.hot", "copper"),
        (-0.1, 0.011, "pipes.gas", "pipe.gas"),
        (0.12, 0.011, "pipes.cold", "copper"),
        (0.32, 0.008, "pipes.drain", "pipe.drain"),
    ] {
        stub(k, x * w, d * 0.45, low, r * (w / 0.47).min(1.5), part, look);
    }
    k.mat("flue", "pipe.vent");
    for x in [-0.14, 0.14] {
        k.cylinder(x * w, d * 0.42, [z[1] - 0.01, h], w * 0.075, 0.002, 24);
        k.cylinder(x * w, d * 0.42, [z[1] - 0.005, z[1] + h * 0.02], w * 0.09, 0.003, 24);
    }
}

/// Insulated tank with its controls in front and pipes on top.
fn tank_heater(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (cy, r) = (d * 0.48, w.min(d * 0.96) * 0.5);
    let (foot, top) = (0.05f64.min(h * 0.05), h * 0.9);
    k.mat("legs", "metal.black");
    for i in 0..3 {
        let (s, c) = (90.0 + 120.0 * f64::from(i)).to_radians().sin_cos();
        k.cylinder(r * 0.75 * c, cy + r * 0.75 * s, [0.0, foot + 0.01], 0.02f64.min(r * 0.1), 0.0, 10);
    }
    k.mat("body", "metal.white");
    k.lathe(
        0.0,
        cy,
        &[
            (r * 0.94, foot),
            (r * 0.97, foot + r * 0.04),
            (r * 0.97, top - r * 0.2),
            (r * 0.94, top - r * 0.08),
            (r * 0.82, top - r * 0.01),
            (0.0, top),
        ],
        48,
    );
    k.mat("bands", "metal.black");
    for z in [foot + h * 0.05, top - h * 0.09] {
        k.hoop(0.0, cy, &[(r * 0.985, z), (r * 0.985, z + h * 0.012), (r * 0.96, z + h * 0.012), (r * 0.96, z)], 48);
    }
    // Burner or element controls.
    k.mat("controls", "plastic.black");
    k.block(mid(0.0, r * 0.5), [cy + r * 0.88, d - 0.002], mid(h * 0.2, h * 0.09), 0.006);
    k.mat("knobs", "paint.terracotta");
    on_face(k, 0.0, d - 0.012, h * 0.2, |k| k.cylinder(0.0, 0.0, [0.0, 0.012], r * 0.12, 0.002, 20));
    k.mat("labels", "paint.white");
    k.at(&[tr(0.0, cy, h * 0.52)], |k| {
        let line: Vec<(f64, f64)> =
            spread([60.0, 120.0], 9).map(|a: f64| (r * 0.973 * a.to_radians().cos(), r * 0.973 * a.to_radians().sin())).collect();
        k.skin(&[super::kit::ribbon(&line, 0.002, -h * 0.06), super::kit::ribbon(&line, 0.002, h * 0.06)], false);
    });
    for (x, part, look) in [(-0.45, "pipes.hot", "copper"), (0.45, "pipes.cold", "copper")] {
        stub(k, r * x, cy, [top - r * 0.06, h], 0.012f64.min(r * 0.06), part, look);
    }
    k.mat("flue", "galvanized");
    k.lathe(0.0, cy, &[(r * 0.34, top - r * 0.02), (r * 0.34, top + (h - top) * 0.3), (r * 0.2, top + (h - top) * 0.6), (r * 0.2, h)], 24);
    // Relief valve with its drain pipe down the side.
    k.mat("pipes.drain", "copper");
    let q = r * 0.72;
    k.pipe(&[v(q * 0.9, cy + q * 0.9, h * 0.8), v(q * 1.06, cy + q * 1.06, h * 0.8), v(q * 1.06, cy + q * 1.06, 0.06)], 0.009f64.min(r * 0.04), 0.03);
}

/// Upright cabinet: blower below, furnace above, with louvres, seams and a plenum on top.
fn furnace(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (foot, top) = (0.05f64.min(h * 0.05), h * 0.88);
    k.mat("legs", "metal.black");
    k.block([-hw + 0.02, hw - 0.02], [0.02, d - 0.04], [0.0, foot + 0.001], 0.0);
    let face = d - 0.012f64.min(d * 0.05);
    k.mat("body", "lacquer.grey");
    k.block([-hw, hw], [0.0, face - 0.002], [foot, top], 0.004);
    let line = foot + (top - foot) * 0.44;
    k.mat("doors", "metal.white");
    for z in [[foot + 0.006, line - 0.003], [line + 0.003, top - 0.006]] {
        k.block([-hw + 0.004, hw - 0.004], [face - 0.002, face + 0.008f64.min(d * 0.02)], z, 0.003);
    }
    k.mat("gaps", "plastic.black");
    for z in spread([line + h * 0.05, line + h * 0.17], 8) {
        k.block(mid(0.0, w * 0.66), [face, face + 0.0095f64.min(d * 0.022)], mid(z, h * 0.006), 0.0);
    }
    k.mat("handles", "metal.black");
    for z in [line - h * 0.05, top - h * 0.06] {
        k.block(mid(0.0, w * 0.18), [face, d], mid(z, h * 0.014), 0.003);
    }
    k.mat("duct", "galvanized");
    k.block([-hw + 0.03f64.min(w * 0.05), hw - 0.03f64.min(w * 0.05)], [d * 0.08, d * 0.9], [top - 0.001, h - 0.012f64.min(h * 0.01)], 0.002);
    k.block([-hw + 0.015f64.min(w * 0.03), hw - 0.015f64.min(w * 0.03)], [d * 0.05, d * 0.93], [h - 0.014f64.min(h * 0.012), h], 0.001);
    k.mat("pipes.gas", "pipe.gas");
    let r = 0.012f64.min(w * 0.02);
    k.pipe(
        &[v(hw - r * 1.4, d * 0.5, h * 0.62), v(hw - r * 1.4, face + r * 0.2 - r * 1.2, h * 0.62), v(hw - r * 1.4, face - r, h * 0.5)],
        r * 0.9,
        0.02,
    );
}

/// Outdoor unit: fan behind a round guard, fins on the side, service valves.
fn condenser(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let foot = 0.05f64.min(h * 0.08);
    let face = d - 0.025f64.min(d * 0.1);
    k.mat("legs", "metal.black");
    for x in [-hw * 0.7, hw * 0.7] {
        k.block(mid(x, 0.05f64.min(w * 0.08)), [0.0, d], [0.0, foot * 0.4], 0.002);
        k.block(mid(x, 0.04f64.min(w * 0.07)), [d * 0.08, face - d * 0.05], [foot * 0.4, foot + 0.001], 0.0);
    }
    let r = (h - foot) * 0.43;
    let r = r.min(w * 0.38);
    let (cx, cz) = (-hw + r + (w * 0.05).min(0.05), foot + (h - foot) * 0.5);
    k.mat("body", "metal.white");
    k.slab([-hw, hw], [0.004, face - 0.03f64.min(d * 0.1)], [foot, h - 0.016], 0.01, 0.003, 3, 1);
    k.slab([-hw - 0.0, hw], [0.0, face + 0.002], [h - 0.018f64.min(h * 0.04), h], 0.012, 0.005, 3, 2);
    // Front panel around the opening of the fan.
    let y = [face - 0.032f64.min(d * 0.11), face];
    let square = r * 1.04;
    let (left, right) = ([-hw, cx - square], [cx + square, hw]);
    let z = [foot, h - 0.018f64.min(h * 0.04)];
    k.block(left, y, z, 0.0);
    k.block(right, y, z, 0.002);
    k.block([cx - square, cx + square], y, [z[0], cz - square], 0.0);
    k.block([cx - square, cx + square], y, [cz + square, z[1]], 0.0);
    on_face(k, cx, y[0], cz, |k| {
        // Square hole to round hole.
        let depth = y[1] - y[0];
        let outer = |z: f64| corner_square(square, z);
        k.skin(&[outer(0.0), outer(depth), circle(0.0, 0.0, depth, r, 40), circle(0.0, 0.0, 0.0, r, 40)], true);
        k.mat("gaps", "metal.black");
        k.cylinder(0.0, 0.0, [0.004, 0.006], r, 0.0, 40);
        k.mat("fan", "plastic.grey");
        for i in 0..3 {
            k.at(&[rz(120.0 * f64::from(i) + 20.0), tr(r * 0.52, 0.0, depth * 0.5), rx(24.0)], |k| {
                k.slab(mid(0.0, r * 0.78), mid(0.0, r * 0.46), [-0.0015, 0.0015], r * 0.16, 0.0, 5, 1);
            });
        }
        k.cylinder(0.0, 0.0, [0.002, depth * 0.9], r * 0.17, 0.004, 24);
        // Guard of rings and spokes.
        k.mat("guard", "metal.black");
        let wire = 0.0022f64.min(r * 0.01);
        for i in 1..=7 {
            let q = r * (0.16 + 0.14 * f64::from(i)) * 0.98;
            k.band(&circle(0.0, 0.0, depth + wire * 2.0, q, 28), wire, 4);
        }
        for i in 0..8 {
            let (s, c) = (45.0 * f64::from(i) + 22.5f64).to_radians().sin_cos();
            k.tube(&[v(r * 0.2 * c, r * 0.2 * s, depth + wire * 3.0), v(r * 1.02 * c, r * 1.02 * s, depth + wire * 3.0)], wire, 4);
        }
        k.cylinder(0.0, 0.0, [depth, depth + 0.008f64.min(d * 0.02)], r * 0.2, 0.002, 24);
    });
    k.mat("fins", "aluminium");
    for z in split([foot + h * 0.06, h * 0.93], count(h, 0.03, 4, 40)).0 {
        k.block([-hw - 0.0005, -hw + 0.004], [d * 0.1, face - d * 0.14], mid(z, h * 0.012), 0.0);
    }
    k.mat("controls", "plastic.grey");
    k.block([hw - 0.03f64.min(w * 0.05), hw], [d * 0.3, d * 0.62], [h * 0.5, h * 0.7], 0.003);
    k.mat("pipes.cold", "copper");
    for (z, r) in [(0.22, 0.008), (0.3, 0.012)] {
        let r = r * (h / 0.8).min(1.2);
        k.pipe(&[v(hw - 0.012, d * 0.4, h * z), v(hw - r * 1.2, d * 0.4, h * z), v(hw - r * 1.2, 0.0, h * z)], r, 0.01);
    }
}

/// Square of half-size `s` in as many points as a circle of 40, joined to it by direction.
fn corner_square(s: f64, z: f64) -> Vec<bidcad_geom::Vec3> {
    circle(0.0, 0.0, z, 1.0, 40).iter().map(|p| *p * (s / p.x.abs().max(p.y.abs()))).map(|p| v(p.x, p.y, z)).collect()
}

fn electrical_panel(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let e = 0.018f64.min(w * 0.08);
    let hold = k.mover("door", MoverKind::Leaf, Tie::Free);
    k.mat("body", "lacquer.grey");
    k.block([-hw + e * 0.4, hw - e * 0.4], [0.0, d * 0.84], [e * 0.4, h - e * 0.4], 0.003);
    k.block([-hw, hw], [d * 0.8, d * 0.88], [0.0, h], 0.003);
    if hold.inside {
        // Two rows of breakers on a white plate, the main one over them.
        k.mat("plate", "metal.white");
        k.block([-hw + e * 1.6, hw - e * 1.6], [d * 0.875, d * 0.885], [e * 1.6, h - e * 1.6], 0.0);
        k.mat("breakers", "plastic.black");
        k.block(mid(0.0, w * 0.2), [d * 0.88, d * 0.92], mid(h * 0.84, h * 0.07), 0.0);
        let rows = count(h * 0.62, 0.05, 2, 24);
        for (z, high) in [split([h * 0.12, h * 0.74], rows)].into_iter().flat_map(|(z, s)| z.map(move |z| (z, s))) {
            for x in [-w * 0.17, w * 0.17] {
                k.block(mid(x, w * 0.28), [d * 0.88, d * 0.9], mid(z, high * 0.84), 0.0);
                k.block(mid(x * 0.72, w * 0.06), [d * 0.89, d * 0.925], mid(z, high * 0.34), 0.0);
            }
        }
    }
    let y = [d * if hold.inside { 0.93 } else { 0.87 }, d * 0.95];
    door(k, hold.n, [-hw + e, hw - e], y, true, |k| {
        k.mat("doors", "lacquer.grey");
        k.block([-hw + e, hw - e], y, [e, h - e], 0.003);
        k.mat("handles", "metal.black");
        k.slab(mid(hw - e * 2.6, e * 1.2), [d * 0.94, d], mid(h * 0.5, h * 0.07), 0.0, 0.002, 1, 1);
        k.mat("labels", "pipe.gas");
        k.block(mid(-hw * 0.45, w * 0.16), [d * 0.945, d * 0.955], mid(h * 0.88, h * 0.05), 0.0);
    });
    k.mat("hinges", "galvanized");
    for z in [0.2, 0.8] {
        k.cylinder(-hw + e * 0.9, d * 0.93, mid(h * z, h * 0.07), e * 0.3, 0.0, 10);
    }
}

fn gas_meter(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (hw, cy) = (w * 0.5, d * 0.5);
    let body = h * 0.66;
    k.mat("body", "lacquer.grey");
    let ring = |z: f64, i: f64| rect([-hw + i, hw - i], [i, d - 0.008 - i], z, (d * 0.3 - i).max(0.004), 5);
    let e = d * 0.12;
    k.skin(
        &[
            ring(0.0, e),
            ring(e * 0.4, e * 0.3),
            ring(e, 0.0),
            ring(body * 0.52, 0.0),
            ring(body * 0.53, -0.0),
            ring(body - e, 0.0),
            ring(body - e * 0.4, e * 0.3),
            ring(body, e),
        ],
        false,
    );
    k.mat("bands", "aluminium");
    k.frame([-hw, hw], [0.0, d - 0.006], mid(body * 0.52, h * 0.025), [-hw + 0.01, hw - 0.01], [0.01, d - 0.016], d * 0.25, 0.001);
    k.mat("panel", "plastic.white");
    k.block(mid(0.0, w * 0.46), [d - 0.012, d - 0.003], mid(body * 0.74, body * 0.26), 0.003);
    k.mat("glass", "screen");
    k.block(mid(0.0, w * 0.34), [d - 0.004, d], mid(body * 0.76, body * 0.09), 0.0);
    for x in [-0.28, 0.28] {
        k.mat("fittings", "aluminium");
        k.cylinder(x * w, cy, [body - e * 0.5, body + h * 0.05], w * 0.085, 0.002, 6);
        k.mat("pipes.gas", "pipe.gas");
        k.cylinder(x * w, cy, [body, h], w * 0.05, 0.0, 16);
    }
}

fn electric_meter(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let face = d * 0.5;
    k.mat("body", "lacquer.grey");
    k.block([-hw, hw], [0.0, face], [h * 0.06, h * 0.9], 0.004);
    k.mat("fittings", "galvanized");
    k.cylinder(0.0, face * 0.5, [h * 0.89, h], (w * 0.12).min(face * 0.45), 0.0, 16);
    k.cylinder(0.0, face * 0.5, [0.0, h * 0.07], (w * 0.12).min(face * 0.45), 0.0, 16);
    let r = (w * 0.38).min(h * 0.27);
    on_face(k, 0.0, face, h * 0.54, |k| {
        let room = d - face;
        k.mat("metal", "aluminium");
        k.lathe(0.0, 0.0, &[(r * 1.06, 0.0), (r * 1.06, room * 0.22), (r * 0.98, room * 0.26)], 40);
        k.mat("panel", "plastic.white");
        k.cylinder(0.0, 0.0, [room * 0.2, room * 0.5], r * 0.8, 0.001, 32);
        k.mat("marks", "screen");
        k.block(mid(0.0, r * 0.9), mid(-r * 0.2, r * 0.34), [room * 0.5, room * 0.52], 0.0);
        k.mat("glass", "glass");
        // A thin cover, hollow inside.
        k.hoop(
            0.0,
            0.0,
            &[
                (r * 0.94, room * 0.24),
                (r * 0.94, room * 0.8),
                (r * 0.84, room),
                (0.0, room),
                (0.0, room * 0.98),
                (r * 0.82, room * 0.98),
                (r * 0.91, room * 0.78),
                (r * 0.91, room * 0.24),
            ],
            40,
        );
    });
    k.mat("labels", "pipe.gas");
    k.block(mid(0.0, w * 0.3), [face - 0.001, face + 0.001], mid(h * 0.16, h * 0.05), 0.0);
}

/// Square ceiling diffuser with nested cones. Hangs from z = 0.
fn diffuser(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (hw, cy) = (w * 0.5, d * 0.5);
    let hd = cy;
    let square = |s: f64, z: f64| rect([-hw * s, hw * s], [cy - hd * s, cy + hd * s], z, 0.0, 1);
    let t = 0.012;
    k.mat("gaps", "plastic.black");
    k.skin(&[square(0.86, -h * 0.05), square(0.86, 0.0)], false);
    k.mat("body", "metal.white");
    k.skin(&[square(1.0, -h * 0.02), square(1.0, 0.0), square(0.84, 0.0), square(0.84, -h * 0.3), square(0.86, -h * 0.34)], true);
    for s in [0.78, 0.58, 0.38] {
        k.skin(&[square(s, -h), square(s + t, -h * 0.96), square(s * 0.82 + t, -h * 0.12), square(s * 0.82, -h * 0.12)], true);
    }
    k.skin(&[square(0.2, -h), square(0.21, -h * 0.94), square(0.14, -h * 0.12)], false);
}

/// Ceiling frame with slanted blades. Hangs from z = 0.
fn return_grille(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let e = 0.03f64.min(w * 0.12).min(d * 0.12);
    k.mat("gaps", "plastic.black");
    k.block([-hw + e * 0.5, hw - e * 0.5], [e * 0.5, d - e * 0.5], [-h * 0.06, 0.0], 0.0);
    k.mat("body", "metal.white");
    k.frame([-hw, hw], [0.0, d], [-h * 0.3, 0.0], [-hw + e, hw - e], [e, d - e], 0.0, 0.002);
    k.frame([-hw + e * 0.8, hw - e * 0.8], [e * 0.8, d - e * 0.8], [-h, -h * 0.02], [-hw + e, hw - e], [e, d - e], 0.0, 0.0);
    let (blades, step) = split([e, d - e], count(d - 2.0 * e, 0.025, 3, 100));
    for y in blades {
        k.at(&[tr(0.0, y, -h * 0.5), rx(-35.0)], |k| k.block([-hw + e * 0.95, hw - e * 0.95], mid(0.0, step * 0.8), mid(0.0, 0.0012), 0.0));
    }
}

/// Bathroom fan: a plate hangs below a frame, air goes in round it. Hangs from z = 0.
fn exhaust_fan(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let r = w.min(d) * 0.12;
    k.mat("body", "plastic.white");
    k.slab([-hw, hw], [0.0, d], [-h * 0.34, 0.0], r, h * 0.1, 6, 2);
    k.mat("gaps", "plastic.black");
    k.slab(mid(0.0, w * 0.8), mid(d * 0.5, d * 0.8), [-h * 0.66, -h * 0.3], r * 0.8, 0.0, 6, 1);
    k.mat("panel", "plastic.white");
    k.slab(mid(0.0, w * 0.9), mid(d * 0.5, d * 0.9), [-h, -h * 0.62], r * 0.9, h * 0.12, 6, 2);
}

/// Cover plate that fills the height; its lowest point is at z = 0.
fn plate(k: &mut Kit, w: f64, d: f64, h: f64, thick: f64) {
    k.mat("frame", "plastic.white");
    on_face(k, 0.0, 0.0, h * 0.5, |k| k.slab(mid(0.0, w), mid(0.0, h), [0.0, thick], 0.005f64.min(w * 0.08), d * 0.12, 3, 2));
}

/// Two earthed sockets.
fn receptacle(k: &mut Kit, w: f64, d: f64, h: f64) {
    let face = d * 0.45;
    plate(k, w, d, h, face);
    let s = w.min(h * 0.6);
    let gangs = count(w, 0.05, 1, 6);
    for (x, z) in split([-w * 0.5, w * 0.5], gangs).0.flat_map(|x| [0.3, 0.7].map(|z| (x, h * z))) {
        let s = s.min(w / gangs as f64);
        on_face(k, x, face, z, |k| {
            k.mat("body", "ceramic");
            k.slab(mid(0.0, s * 0.5), mid(0.0, h * 0.27), [-0.001, d * 0.54], s * 0.16, d * 0.05, 5, 1);
            k.mat("gaps", "plastic.black");
            let top = [d * 0.5, d * 0.55];
            for (x, l) in [(-0.1, 0.085), (0.1, 0.07)] {
                k.block(mid(x * s, s * 0.028), mid(-h * 0.03, h * l), top, 0.0);
            }
            k.cylinder(0.0, h * 0.065, top, s * 0.045, 0.0, 12);
        });
    }
    k.mat("screws", "chrome");
    on_face(k, 0.0, face - 0.0005, h * 0.5, |k| k.cylinder(0.0, 0.0, [0.0, d * 0.06], w.min(0.09) * 0.045, 0.0, 12));
}

/// Rockers, one for every 6 cm of width.
fn switch(k: &mut Kit, w: f64, d: f64, h: f64) {
    plate(k, w, d, h, d * 0.32);
    let (gangs, step) = split([-w * 0.5, w * 0.5], count(w, 0.06, 1, 8));
    for x in gangs {
        on_face(k, x, d * 0.32, h * 0.5, |k| {
            let (rw, rh) = (step.min(h * 0.6) * 0.5, h * 0.58);
            k.mat("gaps", "plastic.grey");
            k.block(mid(0.0, rw * 1.06), mid(0.0, rh * 1.03), [-0.001, d * 0.02], 0.0);
            // Pressed in at the top.
            k.mat("body", "ceramic");
            let ring = |x: f64, low: f64, high: f64| {
                vec![v(x, -rh * 0.5, -0.001), v(x, rh * 0.5, -0.001), v(x, rh * 0.5, high), v(x, 0.0, (low + high) * 0.36), v(x, -rh * 0.5, low)]
            };
            k.skin(&[ring(-rw * 0.5, d * 0.16, d * 0.62), ring(rw * 0.5, d * 0.16, d * 0.62)], false);
        });
    }
}

/// Round alarm that hangs from z = 0.
fn smoke_alarm(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (r, cy) = (w.min(d) * 0.5, d * 0.5);
    k.at(&[tr(0.0, cy, 0.0), super::kit::scale(w * 0.5 / r, cy / r, 1.0)], |k| {
        k.mat("body", "plastic.white");
        k.lathe(0.0, 0.0, &[(0.0, -h), (r * 0.45, -h * 0.99), (r * 0.62, -h * 0.9), (r * 0.7, -h * 0.74), (r * 0.7, -h * 0.6)], 40);
        k.lathe(0.0, 0.0, &[(r * 0.9, -h * 0.56), (r * 0.98, -h * 0.46), (r, -h * 0.3), (r, 0.0)], 40);
        k.mat("gaps", "plastic.black");
        k.cylinder(0.0, 0.0, [-h * 0.62, -h * 0.5], r * 0.6, 0.0, 32);
        k.mat("marks", "lamp.neutral");
        ball(k, r * 0.4, 0.0, -h * 0.985, r * 0.045, 8);
    });
}

/// Boltless rack: four angle posts and a shelf every 45 cm.
fn steel_shelving(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (hw, p, t) = (w * 0.5, 0.035f64.min(w * 0.08).min(d * 0.15), 0.002);
    k.mat("frame", "metal.black");
    for (x, sx) in [(-hw, 1.0), (hw, -1.0)] {
        for (y, sy) in [(0.0, 1.0), (d, -1.0)] {
            let side = |a: f64, b: f64| [a.min(b), a.max(b)];
            k.block(side(x, x + sx * p), side(y, y + sy * t), [0.0, h], 0.0);
            k.block(side(x, x + sx * t), side(y + sy * t, y + sy * p), [0.0, h], 0.0);
        }
    }
    let levels = count(h, 0.46, 2, 12);
    let bay = 0.032f64.min(h * 0.03);
    for z in spread([0.08f64.min(h * 0.1), h - 0.02f64.min(h * 0.02)], levels.max(2)) {
        k.mat("frame", "metal.black");
        for y in [[t, t * 2.0], [d - t * 2.0, d - t]] {
            k.block([-hw + t, hw - t], y, [z - bay * 1.6, z - 0.002], 0.0);
        }
        for x in [[-hw + t, -hw + 2.0 * t], [hw - 2.0 * t, hw - t]] {
            k.block(x, [2.0 * t, d - 2.0 * t], [z - bay * 1.6, z - 0.002], 0.0);
        }
        k.mat("shelves", "galvanized");
        k.block([-hw + 2.0 * t, hw - 2.0 * t], [2.0 * t, d - 2.0 * t], [z - bay * 0.4, z], 0.0015);
    }
}
