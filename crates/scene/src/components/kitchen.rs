//! Kitchen cabinets and appliances.

use super::build::Args;
use super::fittings::{Front, Pull, basin, boxes, door, doors, drain, drawer, flap, fronts, reach, tap};
use super::inside::{Keeps, Room, door_bin, food, hollow, rack, shelves, tray, wires};
use super::kit::{Hold, Kit, NEUTRAL, Rng, Span, WARM, count, mid, rect, rx, split, spread, tr, v};
use crate::moving::{MoverKind, Tie};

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
    let n = count(w, 0.6, 1, 24);
    let (centers, step) = split(x, n);
    let cells: Vec<(Span, Pull, Vec<Front>)> = centers
        .enumerate()
        .map(|(i, cx)| {
            let under_sink = r.sink.is_some() && (cx - c).abs() < step;
            let (cell, z) = (mid(cx, step), [plinth + 0.002, under - 0.004]);
            if i % 4 == 0 && n > 1 && !under_sink {
                (cell, Pull::Across, fronts(k, cell, z, 1, &[1.4, 1.4, 1.0], Pull::Across))
            } else {
                (cell, Pull::High, fronts(k, cell, z, if step > 0.62 { 2 } else { 1 }, &[1.0], Pull::High))
            }
        })
        .collect();
    let back = [y[0], face - 0.002];
    let floor = under - depth - 0.012;
    k.mat("carcass", LOOK.0);
    if r.sink.is_some() {
        // Open where the bowls hang.
        for s in [[x[0], hole[0] - 0.012], [hole[1] + 0.012, x[1]]] {
            k.block(s, back, [floor, under], 0.0);
        }
        for s in [[y[0], deep[0] - 0.012], [deep[1] + 0.012, face - 0.002]] {
            k.block([hole[0] - 0.012, hole[1] + 0.012], s, [floor, under], 0.0);
        }
    }
    let high = if r.sink.is_some() { floor } else { under };
    if cells.iter().any(|(_, _, l)| l.iter().any(|f| f.hold.inside)) {
        for (i, (cell, _, list)) in cells.iter().enumerate() {
            let wet = r.sink.is_some() && cell[0] < hole[1] && cell[1] > hole[0];
            let keeps: &[Keeps] = match (wet, i % 3) {
                (true, _) => &[Keeps::Cleaning],
                (_, 1) => &[Keeps::Pots, Keeps::Crockery],
                (_, 2) => &[Keeps::Crockery, Keeps::Glasses],
                _ => &[Keeps::Food, Keeps::Pots],
            };
            boxes(k, list, Room { x: *cell, y: back, z: [plinth, high] }, ("carcass", LOOK.0), if wet { 9.0 } else { 0.4 }, keeps);
        }
    } else {
        k.block(x, back, [plinth, high], 0.001);
    }
    for (_, pull, list) in &cells {
        doors(k, list, face, face - y[0], *pull, LOOK, &[Keeps::Pots, Keeps::Crockery, Keeps::Cutlery]);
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
    let list = fronts(k, [-hw, hw], [0.012, h], count(w, 0.5, 1, 28), &[1.0], Pull::Low);
    let room = Room { x: [-hw, hw], y: [0.0, face - 0.002], z: [0.012, h] };
    boxes(k, &list, room, ("carcass", LOOK.0), 0.32, &[Keeps::Crockery, Keeps::Glasses, Keeps::Food]);
    k.mat("frame", "wood.oak");
    k.block([-hw, hw], [0.0, face + 0.016], [0.0, 0.012], 0.001);
    doors(k, &list, face, d, Pull::Low, LOOK, &[]);
}

/// Tall cabinet with a pair of doors above each other.
fn tall_cabinet(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (face, plinth) = (d - 0.047f64.min(d * 0.3), 0.1f64.min(h * 0.1));
    k.mat("plinth", "metal.black");
    k.block([-hw + 0.002, hw - 0.002], [0.0, face - 0.05f64.min(d * 0.2)], [0.0, plinth + 0.002], 0.0);
    let columns = count(w, 0.6, 1, 12);
    let split_at = plinth + (h - plinth) * 0.66;
    let low = fronts(k, [-hw, hw], [plinth, split_at], columns, &[1.0], Pull::Hand);
    let high = fronts(k, [-hw, hw], [split_at, h], columns, &[1.0], Pull::Low);
    let (look, body) = (("carcass", LOOK.0), Room { x: [-hw, hw], y: [0.0, face - 0.002], z: [plinth, h] });
    if low.iter().chain(&high).any(|f| f.hold.inside) {
        boxes(k, &low, Room { z: [plinth, split_at], ..body }, look, 0.36, &[Keeps::Cleaning, Keeps::Food, Keeps::Pots, Keeps::Food]);
        boxes(k, &high, Room { z: [split_at, h], ..body }, look, 0.36, &[Keeps::Crockery, Keeps::Food]);
    } else {
        k.mat(look.0, look.1);
        k.block(body.x, body.y, body.z, 0.001);
    }
    doors(k, &low, face, d, Pull::Hand, LOOK, &[]);
    doors(k, &high, face, d, Pull::Low, LOOK, &[]);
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

/// The body of an appliance: a block, or a box with an enamelled inside where it is `open`.
fn body(
    k: &mut Kit,
    look: (&'static str, &'static str),
    r: Room,
    open: Option<Room>,
    lining: (&'static str, &'static str),
    bevel: f64,
) -> Option<Room> {
    k.mat(look.0, look.1);
    let Some(o) = open.filter(|o| o.wide() > 0.02 && o.deep() > 0.02 && o.high() > 0.02) else {
        k.block(r.x, r.y, r.z, bevel);
        return None;
    };
    // What is round the opening.
    k.block(r.x, r.y, [r.z[0], o.z[0]], 0.0);
    k.block(r.x, r.y, [o.z[1], r.z[1]], 0.0);
    for s in [[r.x[0], o.x[0]], [o.x[1], r.x[1]]] {
        k.block(s, r.y, o.z, 0.0);
    }
    k.block(o.x, [r.y[0], o.y[0]], o.z, 0.0);
    k.mat(lining.0, lining.1);
    Some(hollow(k, o, 0.004))
}

/// Two wires to put things on, a tray and the light of an oven.
fn oven_inside(k: &mut Kit, r: Room, share: f64) {
    k.mat("racks", "chrome");
    let t = 0.005f64.min(r.high() * 0.03);
    for s in [0.3, 0.62] {
        wires(
            k,
            [r.x[0] + t, r.x[1] - t],
            [r.y[0] + 0.01f64.min(r.deep() * 0.1), r.y[1] - 0.02f64.min(r.deep() * 0.1)],
            r.z[0] + r.high() * s,
            0.05,
            t,
        );
    }
    k.mat("trays", "metal.black");
    let tray = [r.z[0] + r.high() * 0.3 + t, r.z[0] + r.high() * 0.36 + t];
    k.block([r.x[0] + r.wide() * 0.06, r.x[1] - r.wide() * 0.06], [r.y[0] + r.deep() * 0.1, r.y[1] - r.deep() * 0.1], tray, 0.0);
    light_inside(k, r, 0.8 * share, WARM);
}

/// A lamp under the top of an appliance that stands open.
fn light_inside(k: &mut Kit, r: Room, power: f64, color: [f32; 3]) {
    let (x, y) = ((r.x[0] + r.x[1]) * 0.5, r.y[0] + r.deep() * 0.3);
    let s = 0.02f64.min(r.high() * 0.1).min(r.wide() * 0.2);
    k.mat("bulb", "lamp.neutral");
    k.block(mid(x, s * 2.0), mid(y, s * 2.0), [r.z[1] - s * 0.5, r.z[1] + 0.001], 0.0);
    if power > 0.0 {
        k.bulb(v(x, y, r.z[1] - s * 1.2), s * 0.4, power, color);
    }
}

/// Oven door with its window and bar, below a strip of controls. Fills x and z at the face y.
fn oven_front(k: &mut Kit, hold: Hold, x: Span, y: f64, z: Span, out: f64) {
    let (w, h) = (x[1] - x[0], z[1] - z[0]);
    flap(k, hold.n, y + out * 0.45, z[0], |k| {
        k.mat("doors", "steel");
        k.block(x, [y, y + out * 0.45], z, 0.002);
        k.mat("glass", "screen");
        k.block([x[0] + w * 0.1, x[1] - w * 0.1], [y + out * 0.4, y + out * 0.5], [z[0] + h * 0.16, z[1] - h * 0.26], 0.0);
        if hold.inside {
            // The window seen from inside.
            k.block([x[0] + w * 0.1, x[1] - w * 0.1], [y - 0.001, y + out * 0.05], [z[0] + h * 0.16, z[1] - h * 0.26], 0.0);
        }
        k.mat("handles", "steel");
        let (r, hz) = ((out * 0.17).min(0.011), z[1] - (h * 0.12).min(0.055));
        k.tube(&[v(x[0] + w * 0.07, y + out - r, hz), v(x[1] - w * 0.07, y + out - r, hz)], r, 12);
        for s in [x[0] + w * 0.12, x[1] - w * 0.12] {
            k.tube(&[v(s, y + out * 0.4, hz), v(s, y + out - r, hz)], r * 0.7, 8);
        }
    });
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
    let hold = k.mover("door", MoverKind::Leaf, Tie::Free);
    let (whole, high) = (Room { x: [-hw + 0.004, hw - 0.004], y: [0.0, face - 0.001], z: [0.002, h - 0.002] }, h - strip);
    let open = Room { x: [-hw + w * 0.09, hw - w * 0.09], y: [d * 0.12, face - 0.001], z: [high * 0.1, high * 0.92] };
    if let Some(r) = body(k, ("body", "metal.black"), whole, hold.inside.then_some(open), ("lining", "lacquer.dark"), 0.002) {
        oven_inside(k, r, hold.share);
    }
    oven_front(k, hold, [-hw, hw], face, [0.0, h - strip - 0.003], out);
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
    let tall = (h * 0.16).min(0.16);
    // The door hangs down over the drawer: one after the other.
    let (hold, low) = (k.mover("door", MoverKind::Leaf, Tie::Turns), k.mover("drawer", MoverKind::Drawer, Tie::Turns));
    let whole = Room { x: [-hw, hw], y: [0.0, face - 0.001], z: [foot - 0.002, deck] };
    let front = [foot + tall + 0.004, deck - strip - 0.004];
    let inner = Room { x: [-hw + w * 0.08, hw - w * 0.08], y: [d * 0.1, face - 0.001], z: [front[0] + h * 0.03, front[1] - h * 0.05] };
    let shaft =
        Room { x: [-hw + 0.02f64.min(w * 0.05), hw - 0.02f64.min(w * 0.05)], y: [d * 0.1, face - 0.001], z: [foot + 0.004, foot + tall - 0.004] };
    // Oven and drawer are one above the other, each in its part of the body.
    let line = foot + tall + 0.002;
    let up = Room { z: [line, deck], ..whole };
    if hold.inside || low.inside {
        body(k, ("body", "steel"), Room { z: [whole.z[0], line], ..whole }, low.inside.then_some(shaft), ("lining", "lacquer.dark"), 0.0);
        if let Some(r) = body(k, ("body", "steel"), up, hold.inside.then_some(inner), ("lining", "lacquer.dark"), 0.0) {
            oven_inside(k, r, hold.share);
        }
    } else {
        k.mat("body", "steel");
        k.block(whole.x, whole.y, whole.z, 0.002);
    }
    let long = (face - d * 0.1) * 0.9;
    drawer(k, low.n, reach(long), |k| {
        k.mat("doors", "steel");
        k.block([-hw + 0.002, hw - 0.002], [face, face + out * 0.45], [foot, foot + tall], 0.002);
        if low.inside {
            let i = 0.012f64.min(w * 0.03);
            tray(k, Room { x: [shaft.x[0] + i, shaft.x[1] - i], y: [face - long, face], z: [foot + tall * 0.1, foot + tall] }, Keeps::Pots);
        }
    });
    oven_front(k, hold, [-hw + 0.002, hw - 0.002], face, front, out);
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
    let line = foot + (h - foot) * 0.36;
    let wide = w > 0.74;
    let names: &[&'static str] = if wide { &["left door", "right door"] } else { &["door"] };
    let leaves: Vec<Hold> = names.iter().map(|n| k.mover(n, MoverKind::Leaf, Tie::Free)).collect();
    let names: &[&'static str] = if wide { &["lower drawer", "upper drawer"] } else { &["drawer"] };
    let boxes: Vec<Hold> = names.iter().map(|n| k.mover(n, MoverKind::Drawer, Tie::Free)).collect();
    k.mat("plinth", "metal.black");
    k.block([-hw + 0.02, hw - 0.02], [0.03, face - 0.01], [0.0, foot + 0.002], 0.0);
    let whole = Room { x: [-hw + 0.002, hw - 0.002], y: [0.0, face], z: [foot, h - 0.004] };
    let (skin, white) = (0.045f64.min(w * 0.08), ("liner", "plastic.white"));
    let inner = Room { x: [-hw + skin, hw - skin], y: [skin, face], ..whole };
    let (cold, ice) = (leaves.iter().any(|l| l.inside), boxes.iter().any(|b| b.inside));
    if cold || ice {
        let up = Room { z: [line + 0.02f64.min(h * 0.02), h - skin], ..inner };
        if let Some(r) = body(k, ("body", "lacquer.grey"), Room { z: [line, h - 0.004], ..whole }, cold.then_some(up), white, 0.0) {
            let share = leaves.iter().map(|l| l.share).fold(0.0, f64::max);
            light_inside(k, r, 2.0 * share, NEUTRAL);
            let shelf = Room { y: [r.y[0], r.y[1] - 0.07f64.min(r.deep() * 0.2)], z: [r.z[0], r.z[1] - 0.03f64.min(r.high() * 0.1)], ..r };
            shelves(k, shelf, 0.26, ("shelves", "glass"), &[Keeps::Food, Keeps::Crockery, Keeps::Food, Keeps::Food]);
        }
        let low = Room { z: [foot + 0.02f64.min(h * 0.02), line - 0.02f64.min(h * 0.02)], ..inner };
        body(k, ("body", "lacquer.grey"), Room { z: [foot, line], ..whole }, ice.then_some(low), white, 0.0);
    } else {
        k.mat("body", "lacquer.grey");
        k.block(whole.x, whole.y, whole.z, 0.004);
    }
    let tall = [line + (h - line) * 0.12, line + (h - line) * 0.78];
    let doors: &[(Span, bool, f64)] =
        if wide { &[([-hw, -0.003], true, -0.035), ([0.003, hw], false, 0.035)] } else { &[([-hw, hw], true, 0.42 * w)] };
    for ((x, left, at), hold) in doors.iter().zip(&leaves) {
        door(k, hold.n, *x, [face + 0.004, face + t], *left, |k| {
            k.mat("doors", "steel");
            k.slab(*x, [face + 0.004, face + t], [line + 0.004, h], 0.006, 0.004, 2, 1);
            if hold.inside {
                // The inside of the door comes a little into the body, with three bins.
                let i = (skin + 0.008).min(w * 0.12);
                let own = [x[0] + i, x[1] - i];
                let deep = 0.065f64.min(face * 0.2);
                k.mat("liner", "plastic.white");
                k.block(own, [face - 0.006f64.min(face * 0.02), face + 0.005], [line + 0.03f64.min(h * 0.03), h - skin - 0.01], 0.0);
                let mut rng = Rng::new(x[0] + 3.0);
                for low in [0.06, 0.38, 0.68] {
                    let z = line + (h - line) * low;
                    door_bin(k, Room { x: own, y: [face - deep, face - 0.005f64.min(face * 0.02)], z: [z, z + (h - line) * 0.26] }, &mut rng);
                }
            }
            k.mat("handles", "steel");
            bar(k, [v(*at, d, tall[0]), v(*at, d, tall[1])], out);
        });
    }
    let drawers: &[Span] = if wide { &[[0.0, 0.48], [0.49, 1.0]] } else { &[[0.0, 1.0]] };
    let long = (face - skin) * 0.9;
    for (z, hold) in drawers.iter().zip(&boxes) {
        let z = [foot + 0.01 + (line - foot - 0.012) * z[0], foot + 0.01 + (line - foot - 0.012) * z[1]];
        drawer(k, hold.n, reach(long), |k| {
            k.mat("doors", "steel");
            k.slab([-hw, hw], [face + 0.004, face + t], z, 0.006, 0.004, 2, 1);
            k.mat("handles", "steel");
            let at = z[1] - 0.05f64.min(h * 0.03);
            bar(k, [v(-w * 0.36, d, at), v(w * 0.36, d, at)], out);
            if hold.inside {
                let i = skin + 0.012f64.min(w * 0.02);
                let low = z[0] + 0.03f64.min((z[1] - z[0]) * 0.2);
                let r = Room { x: [-hw + i, hw - i], y: [face - long, face + 0.005], z: [low, z[1] - 0.02f64.min(h * 0.02)] };
                k.mat("liner", "plastic.white");
                let (b, rim) = (0.006f64.min(r.high() * 0.1), r.z[0] + r.high() * 0.6);
                k.block(r.x, r.y, [r.z[0], r.z[0] + b], 0.0);
                for s in [[r.x[0], r.x[0] + b], [r.x[1] - b, r.x[1]]] {
                    k.block(s, r.y, [r.z[0] + b, rim], 0.0);
                }
                k.block([r.x[0] + b, r.x[1] - b], [r.y[0], r.y[0] + b], [r.z[0] + b, rim], 0.0);
                let own = Room { z: [r.z[0] + b, r.z[0] + r.high() * 0.9], ..r };
                for y in split(r.y, 2).0 {
                    let y = mid(y, r.deep() * 0.44);
                    food(k, Room { y, ..own }.less(0.02), &mut Rng::new(y[0] + z[0]));
                }
            }
        });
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
    let hold = k.mover("door", MoverKind::Leaf, Tie::Free);
    let racks = ["lower rack", "upper rack"].map(|n| k.mover(n, MoverKind::Drawer, Tie::Inside(hold.n)));
    k.mat("plinth", "metal.black");
    k.block([-hw + 0.003, hw - 0.003], [0.02, face - 0.03], [0.0, foot + 0.002], 0.0);
    let whole = Room { x: [-hw + 0.002, hw - 0.002], y: [0.0, face - 0.001], z: [foot, h] };
    let i = 0.03f64.min(w * 0.08);
    let open = Room { x: [-hw + i, hw - i], y: [i, face - 0.001], z: [foot + i, h - i] };
    let inner = body(k, ("body", "lacquer.grey"), whole, hold.inside.then_some(open), ("lining", "steel"), 0.002);
    let strip = h * 0.12;
    flap(k, hold.n, face + t, foot + 0.004, |k| {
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
        if hold.inside {
            k.mat("lining", "steel");
            k.block(open.x, [face - 0.008f64.min(d * 0.02), face + 0.001], open.z, 0.0);
            // Where the tablet goes.
            k.mat("soap", "plastic.grey");
            k.block(mid(0.0, w * 0.22), [face - 0.012f64.min(d * 0.03), face - 0.007f64.min(d * 0.018)], mid((foot + h) * 0.5, h * 0.12), 0.0);
        }
    });
    if let Some(r) = inner {
        let gap = 0.012f64.min(w * 0.03);
        let long = r.deep() * 0.9;
        for (i, hold) in racks.iter().enumerate() {
            let z = r.z[0] + r.high() * if i == 0 { 0.06 } else { 0.55 };
            // What is outside stands on nothing: it runs on the rails at its sides.
            drawer(k, hold.n, long * 0.8, |k| {
                rack(
                    k,
                    Room {
                        x: [r.x[0] + gap, r.x[1] - gap],
                        y: [r.y[1] - 0.02f64.min(d * 0.05) - long, r.y[1] - 0.02f64.min(d * 0.05)],
                        z: [z, z + r.high() * 0.43],
                    },
                    i == 0,
                );
            });
        }
    }
}

fn microwave(k: &mut Kit, w: f64, d: f64, h: f64) {
    let hw = w * 0.5;
    let (out, t, foot) = (0.03f64.min(d * 0.12), 0.02f64.min(d * 0.1), 0.012f64.min(h * 0.06));
    let face = d - out - t;
    let hold = k.mover("door", MoverKind::Leaf, Tie::Free);
    k.mat("legs", "rubber");
    for x in [-hw + 0.04f64.min(w * 0.1), hw - 0.04f64.min(w * 0.1)] {
        for y in [d * 0.12, d * 0.78] {
            k.cylinder(x, y, [0.0, foot + 0.001], 0.012f64.min(w * 0.04), 0.0, 12);
        }
    }
    let leaf = [-hw + w * 0.24, hw];
    let whole = Room { x: [-hw, hw], y: [0.0, face], z: [foot, h] };
    let open = Room { x: [leaf[0] + w * 0.03, leaf[1] - w * 0.05], y: [d * 0.08, face], z: [foot + h * 0.08, h * 0.92] };
    if let Some(r) = body(k, ("body", "metal.black"), whole, hold.inside.then_some(open), ("lining", "metal.white"), 0.004) {
        let (x, y) = ((r.x[0] + r.x[1]) * 0.5, (r.y[0] + r.y[1]) * 0.5);
        k.mat("plate", "glass");
        let big = r.wide().min(r.deep()) * 0.44;
        k.lathe(x, y, &[(big * 0.5, r.z[0] + 0.002), (big, r.z[0] + 0.012), (big * 0.94, r.z[0] + 0.014), (big * 0.5, r.z[0] + 0.007)], 28);
        light_inside(k, r, 0.5 * hold.share, WARM);
    }
    door(k, hold.n, leaf, [face, face + t], true, |k| {
        k.mat("doors", "steel");
        k.block(leaf, [face, face + t], [foot, h], 0.003);
        k.mat("glass", "screen");
        k.block([leaf[0] + w * 0.05, leaf[1] - w * 0.12], [face + t - 0.001, face + t + 0.001], [foot + h * 0.16, h * 0.86], 0.0);
        if hold.inside {
            k.block([leaf[0] + w * 0.05, leaf[1] - w * 0.12], [face - 0.001, face + 0.001], [foot + h * 0.16, h * 0.86], 0.0);
        }
        k.mat("handles", "steel");
        bar(k, [v(hw - w * 0.06, d, h * 0.2), v(hw - w * 0.06, d, h * 0.86)], out);
    });
    // The controls are on the sitter's right, seen from the front.
    k.mat("glass", "screen");
    k.block([-hw, leaf[0] - 0.003], [face, face + t], [foot, h], 0.003);
    k.mat("marks", "lamp.neutral");
    k.block(mid(-hw + w * 0.12, w * 0.12), [face + t - 0.0005, face + t + 0.0005], mid(h * 0.84, h * 0.045), 0.0);
    k.mat("knobs", "plastic.grey");
    for (i, z) in (0..4).flat_map(|j| (0..3).map(move |i| (f64::from(i), h * (0.2 + 0.13 * f64::from(j))))) {
        k.block(mid(-hw + w * (0.07 + 0.05 * i), w * 0.034), [face + t - 0.001, face + t + 0.0015], mid(z, h * 0.06), 0.0005);
    }
}
