//! Kitchen cabinets and appliances.

use super::build::Args;
use super::fittings::{Pull, basin, drain, fronts, tap};
use super::kit::{Kit, Span, count, mid, rect, rx, split, spread, tr, v};

/// Doors and handles of the kitchen, and its worktop.
const LOOK: (&str, &str) = ("lacquer.white", "metal.black");
const WORKTOP: &str = "quartz";

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    match id {
        "cabinet.base" => {
            let (x, y) = ([-hw, hw], [0.0, d]);
            base_run(k, &Run { x, y, top: [x, y], h, t: 0.03f64.min(h * 0.08), sink: sink_at(a), material: WORKTOP });
        }
        "cabinet.wall" => wall_cabinets(k, w, d, h),
        "cabinet.tall" => tall_cabinet(k, w, d, h),
        "kitchen.island" => island(k, a),
        // These three are let into a worktop, whose surface is z = 0.
        "kitchen.sink" => sink(k, [-hw, hw], [0.0, d], 0.002, h, true),
        "cooktop.gas" => {
            gas_cooktop(k, [-hw, hw], [0.0, d], [0.0, h * 0.75], true);
            let i = 0.02f64.min(d * 0.05).min(w * 0.05);
            k.mat("body", "steel");
            k.block([-hw + i, hw - i], [i, d - i], [-h * 0.25, 0.001], 0.0);
        }
        "cooktop.electric" => electric_cooktop(k, w, d, h),
        "hood" => hood(k, w, d, h),
        "oven" => oven(k, w, d, h),
        "range" => range(k, w, d, h),
        "refrigerator" => refrigerator(k, w, d, h),
        "dishwasher" => dishwasher(k, w, d, h),
        _ => microwave(k, w, d, h),
    }
}

/// Cabinets of about 60 cm under one worktop: every fourth has drawers. Shared with the laundry.
#[derive(Clone, Copy)]
pub(super) struct Run {
    pub x: Span,
    pub y: Span,
    /// Worktop: its extent, height and thickness.
    pub top: [Span; 2],
    pub h: f64,
    pub t: f64,
    /// How far the middle of the sink is from the middle of the run.
    pub sink: Option<f64>,
    pub material: &'static str,
}

/// Where `sink` and `sink_x` ask for a sink.
fn sink_at(a: &Args) -> Option<f64> {
    (a.get("sink") > 0.0).then(|| a.get("sink_x"))
}

pub(super) fn base_run(k: &mut Kit, r: &Run) {
    let Run { x, y, h, t, .. } = *r;
    let (w, d) = (x[1] - x[0], y[1] - y[0]);
    let (plinth, under) = (0.1f64.min(h * 0.16), h - t);
    // The worktop reaches 2 cm over the fronts, the plinth stands 5 cm behind them.
    let face = y[1] - 0.041f64.min(d * 0.15);
    k.mat("plinth", "metal.black");
    k.block([x[0] + 0.002, x[1] - 0.002], [y[0], face - 0.05f64.min(d * 0.15)], [0.0, plinth + 0.002], 0.0);
    let (sw, sd) = ((w * 0.7).min(0.72), (d * 0.66).min(0.42));
    // The bowls stay clear of the ends of the run.
    let most = ((w - sw) * 0.5 - 0.04).max(0.0);
    let c = (x[0] + x[1]) * 0.5 + r.sink.unwrap_or(0.0).clamp(-most, most);
    let (hole, deep) = (mid(c, sw), mid(y[0] + d * 0.53, sd));
    let depth = 0.19f64.min(h * 0.4);
    k.mat("carcass", LOOK.0);
    if r.sink.is_some() {
        // Open where the bowls hang.
        let floor = under - depth - 0.012;
        k.block(x, [y[0], face - 0.002], [plinth, floor], 0.001);
        for s in [[x[0], hole[0] - 0.012], [hole[1] + 0.012, x[1]]] {
            k.block(s, [y[0], face - 0.002], [floor, under], 0.0);
        }
        for s in [[y[0], deep[0] - 0.012], [deep[1] + 0.012, face - 0.002]] {
            k.block([hole[0] - 0.012, hole[1] + 0.012], s, [floor, under], 0.0);
        }
    } else {
        k.block(x, [y[0], face - 0.002], [plinth, under], 0.001);
    }
    let n = count(w, 0.6, 1, 24);
    let (centers, step) = split(x, n);
    for (i, cx) in centers.enumerate() {
        let under_sink = r.sink.is_some() && (cx - c).abs() < step;
        let (cell, z) = (mid(cx, step), [plinth + 0.002, under - 0.004]);
        if i % 4 == 0 && n > 1 && !under_sink {
            fronts(k, cell, face, z, 1, &[1.4, 1.4, 1.0], Pull::Across, LOOK);
        } else {
            fronts(k, cell, face, z, if step > 0.62 { 2 } else { 1 }, &[1.0], Pull::High, LOOK);
        }
    }
    k.mat("top", r.material);
    let [tx, ty] = r.top;
    if r.sink.is_some() {
        k.frame(tx, ty, [under, h], hole, deep, 0.03, 0.002);
        sink(k, [hole[0] - 0.004, hole[1] + 0.004], [deep[0] - 0.004, deep[1] + 0.004], under + 0.001, depth, false);
        tap(k, c, (y[0] + deep[0]) * 0.5, h, 0.32, sd * 0.48, LOOK.1);
    } else {
        k.block(tx, ty, [under, h], 0.002);
    }
}

/// Steel sink: two bowls from 70 cm on. On its own (`rim`) it has a rim with a tap ledge at the
/// back; its lowest point is then at `top` - `depth`.
fn sink(k: &mut Kit, x: Span, y: Span, top: f64, depth: f64, rim: bool) {
    let (w, d) = (x[1] - x[0], y[1] - y[0]);
    let edge = if rim { 0.02f64.min(w * 0.05) } else { 0.0 };
    let ledge = if rim { 0.07f64.min(d * 0.2) } else { 0.0 };
    let bowls = if w > 0.66 { 2 } else { 1 };
    let t = 0.003;
    let (inner, deep) = ([x[0] + edge, x[1] - edge], [y[0] + ledge, y[1] - edge]);
    let z = top - 0.002;
    k.mat("basin", "steel");
    let middle = 0.03f64.min(w * 0.05);
    for (c, step) in [split(inner, bowls)].into_iter().flat_map(|(c, s)| c.map(move |c| (c, s))) {
        let cell = if bowls == 1 { inner } else { mid(c, step) };
        let hole = if bowls == 1 { inner } else { mid(c + (c - (x[0] + x[1]) * 0.5).signum() * middle * 0.25, step - middle * 0.5) };
        k.mat("basin", "steel");
        // Each bowl has its half of the rim around it.
        if rim {
            let out_x = [if cell[0] <= inner[0] + 1e-9 { x[0] } else { cell[0] }, if cell[1] >= inner[1] - 1e-9 { x[1] } else { cell[1] }];
            k.frame(out_x, y, [top - 0.002, top], hole, deep, 0.025, 0.0005);
        }
        basin(k, [hole[0] - t, hole[1] + t], [deep[0] - t, deep[1] + t], z, depth - t - 0.002, 0.03, t, 0.96);
        drain(k, (hole[0] + hole[1]) * 0.5, (deep[0] + deep[1]) * 0.5, z - depth + t + 0.004, 0.04f64.min(d * 0.12));
    }
    if bowls == 2 && !rim {
        k.mat("basin", "steel");
        k.block(mid((x[0] + x[1]) * 0.5, middle), deep, [top - 0.012, top - 0.004], 0.002);
    }
    if rim {
        tap(k, (x[0] + x[1]) * 0.5, y[0] + ledge * 0.5, top, 0.3, d * 0.42, "chrome");
    }
}

fn wall_cabinets(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let face = d - 0.047f64.min(d * 0.3);
    k.mat("carcass", LOOK.0);
    k.block([-hw, hw], [0.0, face - 0.002], [0.012, h], 0.001);
    k.mat("frame", "wood.oak");
    k.block([-hw, hw], [0.0, face + 0.016], [0.0, 0.012], 0.001);
    fronts(k, [-hw, hw], face, [0.012, h], count(w, 0.5, 1, 28), &[1.0], Pull::Low, LOOK);
}

/// Tall cabinet with a pair of doors above each other.
fn tall_cabinet(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (face, plinth) = (d - 0.047f64.min(d * 0.3), 0.1f64.min(h * 0.1));
    k.mat("plinth", "metal.black");
    k.block([-hw + 0.002, hw - 0.002], [0.0, face - 0.05f64.min(d * 0.2)], [0.0, plinth + 0.002], 0.0);
    k.mat("carcass", LOOK.0);
    k.block([-hw, hw], [0.0, face - 0.002], [plinth, h], 0.001);
    let columns = count(w, 0.6, 1, 12);
    let split_at = plinth + (h - plinth) * 0.66;
    fronts(k, [-hw, hw], face, [plinth, split_at], columns, &[1.0], Pull::Hand, LOOK);
    fronts(k, [-hw, hw], face, [split_at, h], columns, &[1.0], Pull::Low, LOOK);
}

/// Cabinets on the front, a panelled back, and a worktop that reaches over it for stools.
fn island(k: &mut Kit, a: &Args) {
    let (w, d, h) = (a.w, a.d, a.h);
    let (hw, t) = (w * 0.5, 0.04f64.min(h * 0.08));
    let over = (d * 0.3).min(0.32);
    let side = 0.04f64.min(w * 0.05);
    let run = Run { x: [-hw + side, hw - side], y: [over, d], top: [[-hw, hw], [0.0, d]], h, t, sink: sink_at(a), material: WORKTOP };
    base_run(k, &run);
    // The worktop runs down both ends.
    k.mat("top", WORKTOP);
    for x in [[-hw, -hw + side], [hw - side, hw]] {
        k.block(x, [0.0, d], [0.0, h - t + 0.001], 0.002);
    }
    // The back is panelled in upright boards.
    k.mat("frame", "wood.oak");
    let (boards, step) = split(run.x, count(w, 0.1, 3, 120));
    for x in boards {
        k.block(mid(x, step - 0.003), [over - 0.018, over + 0.002], [0.0, h - t], 0.002);
    }
}

/// Four burners (six when wide) under cast grates.
fn gas_cooktop(k: &mut Kit, x: Span, y: Span, z: Span, knobs: bool) {
    let (w, d, h) = (x[1] - x[0], y[1] - y[0], z[1] - z[0]);
    let plate = z[0] + (h * 0.25).min(0.012);
    k.mat("body", "steel");
    k.slab(x, y, [z[0], plate], 0.01, 0.002, 3, 1);
    let ahead = if knobs { (d * 0.2).min(0.09) } else { 0.02 };
    let field = [y[0] + 0.02f64.min(d * 0.1), y[1] - ahead];
    let columns = count(w, 0.34, 1, 6);
    let (across, step) = split([x[0] + 0.02f64.min(w * 0.1), x[1] - 0.02f64.min(w * 0.1)], columns);
    let (rows, deep) = split(field, 2);
    let r = (step.min(deep) * 0.17).min(0.05);
    let bar = (h * 0.13).min(0.007);
    for (i, cx) in across.enumerate() {
        for (j, cy) in rows.clone().enumerate() {
            let r = r * if (i + j) % 2 == 0 { 1.0 } else { 0.74 };
            k.mat("burners", "aluminium");
            k.lathe(cx, cy, &[(r * 1.2, plate), (r * 1.2, plate + h * 0.12), (r, plate + h * 0.2), (r, plate + h * 0.3)], 24);
            k.mat("grate", "metal.black");
            k.lathe(
                cx,
                cy,
                &[(r * 0.86, plate + h * 0.3), (r * 0.9, plate + h * 0.34), (r * 0.86, plate + h * 0.42), (r * 0.7, plate + h * 0.44)],
                24,
            );
            // Fingers of the grate point at the flame.
            let top = [z[1] - bar * 2.0, z[1]];
            for s in [-1.0, 1.0] {
                k.block(mid(cx + s * step * 0.29, step * 0.4), mid(cy, bar * 1.6), top, bar * 0.4);
                k.block(mid(cx, bar * 1.6), mid(cy + s * deep * 0.29, deep * 0.4), top, bar * 0.4);
            }
        }
        k.mat("grate", "metal.black");
        let (gx, gy) = (mid(cx, step - bar), [field[0] + bar, field[1] - bar]);
        let top = [z[1] - bar * 2.0, z[1] - bar * 0.1];
        for s in [[gx[0], gx[0] + bar * 1.8], [gx[1] - bar * 1.8, gx[1]]] {
            k.block(s, gy, top, bar * 0.4);
            for y in gy {
                k.block(s, mid(y - (y - cy_of(gy)).signum() * bar, bar * 2.0), [plate - 0.001, z[1] - bar], 0.0);
            }
        }
        for s in [[gy[0], gy[0] + bar * 1.8], mid(cy_of(gy), bar * 1.8), [gy[1] - bar * 1.8, gy[1]]] {
            k.block(gx, s, top, bar * 0.4);
        }
    }
    if knobs {
        let r = (ahead * 0.24).min(0.019);
        k.mat("knobs", "metal.black");
        for x in split(mid((x[0] + x[1]) * 0.5, (w * 0.8).min(columns as f64 * 0.16)), columns * 2).0 {
            k.cylinder(x, y[1] - ahead * 0.45, [plate - 0.001, plate + (h * 0.4).min(0.022)], r, r * 0.15, 20);
        }
    }
}

fn cy_of(y: Span) -> f64 {
    (y[0] + y[1]) * 0.5
}

/// Black glass with four marked zones.
fn electric_cooktop(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (mark, h, below) = (0.0004f64.min(h * 0.04), h * 0.4, -h * 0.6);
    let top = h - mark;
    k.mat("body", "screen");
    k.slab([-hw, hw], [0.0, d], [0.0, top], 0.012, 0.0015f64.min(h * 0.4), 3, 1);
    let i = 0.02f64.min(d * 0.05).min(w * 0.05);
    k.block([-hw + i, hw - i], [i, d - i], [below, h * 0.3], 0.0);
    k.mat("marks", "plastic.grey");
    let mut ring = |x: f64, y: f64, r: f64| {
        let t = 0.0018f64.min(r * 0.1);
        k.hoop(x, y, &[(r, top - mark), (r, h), (r - t, h), (r - t, top - mark)], 40);
    };
    let (sx, sy) = (w * 0.25, d * 0.23);
    let r = (sx.min(sy) * 0.92).min(0.115);
    for (x, y, s) in [(-sx, 0.27, 0.74), (sx, 0.27, 1.0), (-sx, 0.68, 1.0), (sx, 0.68, 0.7)] {
        ring(x, d * y, r * s);
        ring(x, d * y, r * s * 0.55);
    }
    // Touch controls at the front.
    for x in spread([-0.12f64.max(-w * 0.2), 0.12f64.min(w * 0.2)], 5) {
        ring(x, d * 0.94, 0.007f64.min(d * 0.02));
    }
}

/// Chimney hood: thin canopy, sloping cover and duct cover. z = 0 is its underside.
fn hood(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (lip, slope) = (0.05f64.min(h * 0.12), h * 0.32);
    let (cw, cd) = (0.3f64.min(w * 0.4), 0.27f64.min(d * 0.6));
    k.mat("body", "steel");
    let ring = |z: f64, x: f64, y: f64, c: f64| rect([-x, x], [0.0, y], z, c, 2);
    k.skin(
        &[
            ring(0.004, hw - 0.002, d - 0.002, 0.002),
            ring(0.006, hw, d, 0.003),
            ring(lip, hw, d, 0.003),
            ring(slope, cw * 0.5 + 0.004, cd + 0.004, 0.003),
            ring(slope + 0.002, cw * 0.5, cd, 0.003),
            ring(h, cw * 0.5, cd, 0.003),
        ],
        false,
    );
    k.mat("filters", "aluminium");
    let (cells, step) = split([-hw + 0.03f64.min(w * 0.1), hw - 0.03f64.min(w * 0.1)], count(w, 0.3, 1, 12));
    for x in cells {
        let (fx, fy) = (mid(x, step - 0.01), [d * 0.12, d * 0.78]);
        k.block(fx, fy, [0.001, 0.008], 0.001);
        for y in split(fy, 9).0 {
            k.block([fx[0] + 0.008, fx[1] - 0.008], mid(y, d * 0.02), [0.0, 0.003], 0.0);
        }
    }
    k.mat("handles", "metal.black");
    k.block(mid(0.0, 0.14f64.min(w * 0.3)), [d - 0.001, d], mid(lip * 0.55, lip * 0.3), 0.0);
}

/// Oven door with its window and bar, below a strip of controls. Fills x and z at the face y.
fn oven_front(k: &mut Kit, x: Span, y: f64, z: Span, out: f64) {
    let (w, h) = (x[1] - x[0], z[1] - z[0]);
    k.mat("doors", "steel");
    k.block(x, [y, y + out * 0.45], z, 0.002);
    k.mat("glass", "screen");
    k.block([x[0] + w * 0.1, x[1] - w * 0.1], [y + out * 0.4, y + out * 0.5], [z[0] + h * 0.16, z[1] - h * 0.26], 0.0);
    k.mat("handles", "steel");
    let (r, hz) = ((out * 0.17).min(0.011), z[1] - (h * 0.12).min(0.055));
    k.tube(&[v(x[0] + w * 0.07, y + out - r, hz), v(x[1] - w * 0.07, y + out - r, hz)], r, 12);
    for s in [x[0] + w * 0.12, x[1] - w * 0.12] {
        k.tube(&[v(s, y + out * 0.4, hz), v(s, y + out - r, hz)], r * 0.7, 8);
    }
}

fn knobs(k: &mut Kit, x: Span, y: f64, z: f64, n: usize, r: f64, out: f64) {
    k.mat("knobs", "metal.black");
    for x in split(x, n).0 {
        k.at(&[tr(x, y, z), rx(-90.0)], |k| {
            k.cylinder(0.0, 0.0, [0.0, out], r, r * 0.12, 20);
            k.block(mid(0.0, r * 0.3), [-r * 0.9, r * 0.9], [out - 0.001, out * 1.25], r * 0.08);
        });
    }
}

fn oven(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let out = 0.055f64.min(d * 0.2);
    let face = d - out;
    let strip = h * 0.17;
    k.mat("body", "metal.black");
    k.block([-hw + 0.004, hw - 0.004], [0.0, face - 0.001], [0.002, h - 0.002], 0.002);
    oven_front(k, [-hw, hw], face, [0.0, h - strip - 0.003], out);
    k.mat("doors", "steel");
    k.block([-hw, hw], [face, face + out * 0.45], [h - strip, h], 0.002);
    k.mat("glass", "screen");
    k.block(mid(0.0, w * 0.26), [face + out * 0.4, face + out * 0.48], mid(h - strip * 0.5, strip * 0.5), 0.0);
    let r = strip * 0.22;
    knobs(k, mid(-w * 0.29, w * 0.02), face + out * 0.44, h - strip * 0.5, 1, r, out * 0.4);
    knobs(k, mid(w * 0.29, w * 0.02), face + out * 0.44, h - strip * 0.5, 1, r, out * 0.4);
}

/// Oven with a gas cooktop above it and the knobs between.
fn range(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let out = 0.055f64.min(d * 0.2);
    let face = d - out;
    let (foot, hob) = (0.08f64.min(h * 0.12), 0.05f64.min(h * 0.08));
    let deck = h - hob;
    let strip = 0.1f64.min(h * 0.14);
    k.mat("plinth", "metal.black");
    k.block([-hw + 0.02, hw - 0.02], [0.02, face - 0.04f64.min(d * 0.1)], [0.0, foot], 0.0);
    k.mat("body", "steel");
    k.block([-hw, hw], [0.0, face - 0.001], [foot - 0.002, deck], 0.002);
    let drawer = (h * 0.16).min(0.16);
    k.mat("doors", "steel");
    k.block([-hw + 0.002, hw - 0.002], [face, face + out * 0.45], [foot, foot + drawer], 0.002);
    oven_front(k, [-hw + 0.002, hw - 0.002], face, [foot + drawer + 0.004, deck - strip - 0.004], out);
    k.mat("doors", "steel");
    k.block([-hw + 0.002, hw - 0.002], [face, face + out * 0.5], [deck - strip, deck], 0.003);
    knobs(k, mid(0.0, w * 0.84), face + out * 0.49, deck - strip * 0.5, 5, strip * 0.2, out * 0.4);
    gas_cooktop(k, [-hw, hw], [0.0, face + out * 0.5], [deck - 0.001, h], false);
}

/// Two doors above a freezer drawer; one above the other when narrow.
fn refrigerator(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (out, foot) = (0.05f64.min(d * 0.15), 0.03f64.min(h * 0.05));
    let t = 0.06f64.min(d * 0.2);
    let face = d - out - t;
    k.mat("plinth", "metal.black");
    k.block([-hw + 0.02, hw - 0.02], [0.03, face - 0.01], [0.0, foot + 0.002], 0.0);
    k.mat("body", "lacquer.grey");
    k.block([-hw + 0.002, hw - 0.002], [0.0, face], [foot, h - 0.004], 0.004);
    let line = foot + (h - foot) * 0.36;
    let wide = w > 0.74;
    k.mat("doors", "steel");
    let doors: &[Span] = if wide { &[[-hw, -0.002], [0.002, hw]] } else { &[[-hw, hw]] };
    for x in doors {
        k.slab(*x, [face + 0.004, face + t], [line + 0.004, h], 0.006, 0.004, 2, 1);
    }
    let drawers: &[Span] = if wide { &[[0.0, 0.48], [0.49, 1.0]] } else { &[[0.0, 1.0]] };
    for z in drawers {
        let z = [foot + 0.01 + (line - foot - 0.012) * z[0], foot + 0.01 + (line - foot - 0.012) * z[1]];
        k.mat("doors", "steel");
        k.slab([-hw, hw], [face + 0.004, face + t], z, 0.006, 0.004, 2, 1);
        k.mat("handles", "steel");
        bar(k, [v(-w * 0.36, d, z[1] - 0.05f64.min(h * 0.03)), v(w * 0.36, d, z[1] - 0.05f64.min(h * 0.03))], out);
    }
    k.mat("handles", "steel");
    let tall = [line + (h - line) * 0.12, line + (h - line) * 0.78];
    let sides: &[f64] = if wide { &[-0.035, 0.035] } else { &[0.42] };
    for x in sides {
        let x = if wide { *x } else { x * w };
        bar(k, [v(x, d, tall[0]), v(x, d, tall[1])], out);
    }
}

/// Long bar handle: its front at the given points, `out` from the face behind.
fn bar(k: &mut Kit, ends: [bidcad_geom::Vec3; 2], out: f64) {
    let r = (out * 0.2).min(0.011);
    let [a, b] = ends.map(|p| v(p.x, p.y - r, p.z));
    k.tube(&[a, b], r, 10);
    for t in [0.06, 0.94] {
        let p = a + (b - a) * t;
        k.tube(&[p, v(p.x, p.y - out + r * 0.5, p.z)], r * 0.8, 8);
    }
}

fn dishwasher(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (out, t, foot) = (0.04f64.min(d * 0.12), 0.022f64.min(d * 0.1), 0.1f64.min(h * 0.14));
    let face = d - out - t;
    k.mat("plinth", "metal.black");
    k.block([-hw + 0.003, hw - 0.003], [0.02, face - 0.03], [0.0, foot + 0.002], 0.0);
    k.mat("body", "lacquer.grey");
    k.block([-hw + 0.002, hw - 0.002], [0.0, face - 0.001], [foot, h], 0.002);
    let strip = h * 0.12;
    k.mat("doors", "steel");
    k.block([-hw, hw], [face, face + t], [foot + 0.004, h - strip - 0.003], 0.002);
    k.mat("glass", "screen");
    k.block([-hw, hw], [face, face + t], [h - strip, h], 0.002);
    k.mat("marks", "lamp.neutral");
    for x in spread([w * 0.2, w * 0.38], 4) {
        k.block(mid(x, 0.006), [face + t - 0.0005, face + t + 0.0005], mid(h - strip * 0.5, 0.003), 0.0);
    }
    k.mat("handles", "steel");
    let z = h - strip - 0.06f64.min(h * 0.07);
    bar(k, [v(-w * 0.4, d, z), v(w * 0.4, d, z)], out);
}

fn microwave(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (out, t, foot) = (0.03f64.min(d * 0.12), 0.02f64.min(d * 0.1), 0.012f64.min(h * 0.06));
    let face = d - out - t;
    k.mat("legs", "rubber");
    for x in [-hw + 0.04f64.min(w * 0.1), hw - 0.04f64.min(w * 0.1)] {
        for y in [d * 0.12, d * 0.78] {
            k.cylinder(x, y, [0.0, foot + 0.001], 0.012f64.min(w * 0.04), 0.0, 12);
        }
    }
    k.mat("body", "metal.black");
    k.block([-hw, hw], [0.0, face], [foot, h], 0.004);
    let door = [-hw + w * 0.24, hw];
    k.mat("doors", "steel");
    k.block(door, [face, face + t], [foot, h], 0.003);
    k.mat("glass", "screen");
    k.block([door[0] + w * 0.05, door[1] - w * 0.12], [face + t - 0.001, face + t + 0.001], [foot + h * 0.16, h * 0.86], 0.0);
    // The controls are on the sitter's right, seen from the front.
    k.block([-hw, door[0] - 0.003], [face, face + t], [foot, h], 0.003);
    k.mat("marks", "lamp.neutral");
    k.block(mid(-hw + w * 0.12, w * 0.12), [face + t - 0.0005, face + t + 0.0005], mid(h * 0.84, h * 0.045), 0.0);
    k.mat("knobs", "plastic.grey");
    for (i, z) in (0..4).flat_map(|j| (0..3).map(move |i| (f64::from(i), h * (0.2 + 0.13 * f64::from(j))))) {
        k.block(mid(-hw + w * (0.07 + 0.05 * i), w * 0.034), [face + t - 0.001, face + t + 0.0015], mid(z, h * 0.06), 0.0005);
    }
    k.mat("handles", "steel");
    bar(k, [v(hw - w * 0.06, d, h * 0.2), v(hw - w * 0.06, d, h * 0.86)], out);
}
