//! What stands along streets: signals, barriers, benches, stands that sell things, flags.

use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::{Outline, extrude};

use super::build::Args;
use super::kit::{Kit, Ring, Rng, Span, count, lerp, mid, rect, rx, rz, scale, split, spread, tr, v};
use super::outdoor::umbrella;

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    match id {
        "signal.traffic" => traffic_signal(k, a),
        "signal.pedestrian" => crossing_signal(k, a),
        "hydrant" => hydrant(k, w, d, h),
        "flagpole" => flagpole(k, a),
        "food.cart" => food_cart(k, w, d, h),
        "bench.street" => bench(k, w, d, h),
        "kiosk" => kiosk(k, a),
        "barrier" => barrier(k, w, d, h),
        _ => bollard(k, w, d, h),
    }
}

/// Lamps of a signal: the part, its colour when it is on. Off, they are dark glass.
const LIGHTS: [(&str, &str); 3] = [("light.red", "lamp.red"), ("light.amber", "lamp.amber"), ("light.green", "lamp.green")];

/// What `f` draws on a sheet stands up at `p` and faces +Y, x to the right of who looks at it and z
/// towards them.
fn facing(k: &mut Kit, p: Vec3, f: impl FnOnce(&mut Kit)) {
    k.at(&[tr(p.x, p.y, p.z), rz(180.0), rx(90.0)], f);
}

/// A head of three round lights with hoods, `u` high for each of them.
fn signal_head(k: &mut Kit, p: Vec3, u: f64, on: usize) {
    k.mat("head", "metal.black");
    k.slab(mid(p.x, u * 1.02), [p.y, p.y + u * 0.6], mid(p.z, u * 3.05), 0.04 * u / 0.3, 0.02 * u / 0.3, 2, 1);
    for (i, (name, lit)) in LIGHTS.into_iter().enumerate() {
        let z = p.z + u * (1.0 - i as f64);
        k.mat(name, if on == i + 1 { lit } else { "screen" });
        facing(k, v(p.x, p.y + u * 0.58, z), |k| {
            k.lathe(0.0, 0.0, &[(u * 0.36, 0.0), (u * 0.36, u * 0.05), (u * 0.22, u * 0.11), (0.0, u * 0.13)], 20)
        });
        // The hood over it is open below.
        k.mat("head", "metal.black");
        let ring = |y: f64, r: f64, low: f64| -> Ring {
            let at = |r: f64| move |a: f64| v(p.x + r * a.to_radians().cos(), y, z + r * a.to_radians().sin());
            spread([low, 180.0 - low], 12).map(at(r)).chain(spread([180.0 - low, low], 12).map(at(r * 0.93))).collect()
        };
        k.skin(&[ring(p.y + u * 0.57, u * 0.41, -50.0), ring(p.y + u * 0.78, u * 0.41, -28.0), ring(p.y + u * 1.02, u * 0.4, 12.0)], false);
    }
}

/// Mast at one end with an arm over the lanes: a head for every three metres of it, and one lower
/// at the mast.
fn traffic_signal(k: &mut Kit, a: &Args) {
    let (w, d, h) = (a.w, a.d, a.h);
    let on = a.count("light");
    let side = if a.get("mirror") > 0.0 { -1.0 } else { 1.0 };
    k.at(&[scale(side, 1.0, 1.0)], |k| {
        let u = 0.31f64.min(h * 0.06).min(w * 0.2);
        let r = 0.1f64.min(d * 0.2).min(w * 0.06);
        let (x, y) = (-w * 0.5 + (r * 2.0).max(u * 0.7), r * 2.0);
        k.mat("pole", "galvanized");
        k.lathe(
            x,
            y,
            &[(r * 2.0, 0.0), (r * 2.0, h * 0.005), (r * 1.25, h * 0.012), (r * 1.2, h * 0.16), (r, h * 0.17), (r * 0.7, h * 0.985), (r * 0.5, h)],
            16,
        );
        let z = h - u * 1.65;
        let end = w * 0.5 - u * 0.5;
        k.limb(&[(v(x, y, z - h * 0.02), r * 0.72), (v(lerp(x, end, 0.4), y, z), r * 0.6), (v(end, y, z), r * 0.42)], 12, 1.0);
        k.cylinder(x, y, mid(z - h * 0.02, r * 3.0), r * 1.1, 0.01, 16);
        let front = y + r * 0.75;
        for x in spread([end, x + u * 0.5], count(w, 3.0, 1, 8) + 1).take(count(w, 3.0, 1, 8)) {
            signal_head(k, v(x, front, z), u, on);
        }
        signal_head(k, v(x, y + r * 0.95, h * 0.5), u, on);
    });
}

/// Post with a dark square that shows someone who waits or someone who walks, and its button.
fn crossing_signal(k: &mut Kit, a: &Args) {
    let (w, d, h) = (a.w, a.d, a.h);
    let r = 0.045f64.min(w * 0.12).min(d * 0.14);
    let y = r * 2.0;
    k.mat("pole", "galvanized");
    k.lathe(0.0, y, &[(r * 2.0, 0.0), (r * 2.0, h * 0.006), (r * 1.2, h * 0.012), (r, h * 0.05), (r, h * 0.985), (r * 0.7, h)], 14);
    let u = w.min(h * 0.16) * 0.94;
    let (z, face) = (h - u * 1.05, y + r * 0.8 + (d - y - r).min(u * 0.5) * 0.9);
    k.mat("head", "metal.black");
    let top = z + u * 1.02;
    k.slab(mid(0.0, u), [y + r * 0.8, face], [z - u, top], u * 0.06, u * 0.04, 2, 1);
    for (x, z, size) in
        [([-u * 0.5, u * 0.5], [top - u * 0.05, top], 0.0), ([-u * 0.5, -u * 0.45], [z - u, top], 0.0), ([u * 0.45, u * 0.5], [z - u, top], 0.0)]
    {
        k.block(x, [face - 0.01, (face + u * 0.3).min(d)], z, size);
    }
    let on = a.count("light");
    for (i, (name, lit)) in [LIGHTS[0], LIGHTS[2]].into_iter().enumerate() {
        k.mat(name, if on == i + 1 { lit } else { "screen" });
        let s = u * 0.88 / 1.72;
        facing(k, v(0.0, face, z + if i == 0 { u * 0.06 } else { -u * 0.92 }), |k| walker(k, s, i == 1));
    }
    k.mat("button", "metal.white");
    let b = h * 0.38;
    k.slab(mid(0.0, r * 2.6), [y + r * 0.6, y + r * 2.4], mid(b, r * 4.4), 0.01, 0.006, 1, 1);
    facing(k, v(0.0, y + r * 2.4, b), |k| k.cylinder(0.0, 0.0, [-0.004, r * 0.3], r * 0.7, 0.002, 14));
}

/// A flat figure of 1.72 units drawn on a sheet with its feet at the origin: it waits or walks.
fn walker(k: &mut Kit, s: f64, walks: bool) {
    let t = 0.02 * s.max(0.05);
    k.at(&[scale(s, s, 1.0)], |k| {
        k.cylinder(0.0, 1.56, [-t, t], 0.15, 0.0, 14);
        let mut stroke = |line: &[(f64, f64)], r: f64| {
            for l in line.windows(2) {
                let ([(ax, ay), (bx, by)], 2) = (l, l.len()) else { continue };
                let (dx, dy) = (bx - ax, by - ay);
                let q = r / dx.hypot(dy).max(1e-9);
                let side = |x: f64, y: f64, s: f64, e: f64| v(x - dy * q * s + dx * q * e, y + dx * q * s + dy * q * e, 0.0);
                let ring = |z: f64| {
                    [side(*ax, *ay, -1.0, -0.6), side(*bx, *by, -1.0, 0.6), side(*bx, *by, 1.0, 0.6), side(*ax, *ay, 1.0, -0.6)]
                        .map(|p| p + Vec3::Z * z)
                        .to_vec()
                };
                k.skin(&[ring(-t), ring(t)], false);
            }
        };
        if walks {
            stroke(&[(0.0, 1.22), (0.0, 0.85)], 0.15);
            stroke(&[(-0.02, 0.85), (-0.2, 0.45), (-0.42, 0.1)], 0.085);
            stroke(&[(0.03, 0.85), (0.22, 0.46), (0.3, 0.08)], 0.085);
            stroke(&[(0.03, 1.27), (0.27, 1.02), (0.4, 0.86)], 0.065);
            stroke(&[(-0.03, 1.27), (-0.26, 1.02), (-0.36, 0.82)], 0.065);
        } else {
            stroke(&[(0.0, 1.22), (0.0, 0.85)], 0.18);
            for x in [-1.0, 1.0] {
                stroke(&[(x * 0.095, 0.85), (x * 0.1, 0.06)], 0.085);
                stroke(&[(x * 0.22, 1.29), (x * 0.27, 0.78)], 0.06);
            }
        }
    });
}

fn hydrant(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (cy, r) = (d * 0.45, (w * 0.3).min(d * 0.33));
    k.mat("body", "plastic.red");
    k.lathe(
        0.0,
        cy,
        &[
            (r * 1.35, 0.0),
            (r * 1.35, h * 0.04),
            (r * 0.95, h * 0.05),
            (r * 0.9, h * 0.1),
            (r * 0.86, h * 0.64),
            (r * 1.2, h * 0.65),
            (r * 1.2, h * 0.69),
            (r * 1.02, h * 0.7),
            (r * 0.98, h * 0.77),
            (r * 0.78, h * 0.86),
            (r * 0.42, h * 0.915),
            (r * 0.3, h * 0.92),
        ],
        24,
    );
    for i in 0..8 {
        let (s, c) = (f64::from(i) * 45.0 + 22.5f64).to_radians().sin_cos();
        k.cylinder(r * 1.08 * c, cy + r * 1.08 * s, [h * 0.63, h * 0.71], r * 0.09, 0.0, 6);
    }
    k.mat("caps", "aluminium");
    k.cylinder(0.0, cy, [h * 0.91, h], r * 0.2, 0.004, 5);
    let z = h * 0.5;
    // One large outlet at the front, two small ones at the sides.
    for (turn, reach, q) in [(0.0, d - cy, 0.62), (90.0, w * 0.5, 0.44), (-90.0, w * 0.5, 0.44)] {
        k.at(&[tr(0.0, cy, z), rz(turn), rx(-90.0)], |k| {
            k.mat("body", "plastic.red");
            k.cylinder(0.0, 0.0, [r * 0.5, lerp(r * 0.8, reach, 0.45)], r * q * 0.8, 0.0, 16);
            k.mat("caps", "aluminium");
            let (a, b) = (lerp(r * 0.8, reach, 0.4), lerp(r * 0.8, reach, 0.85));
            k.lathe(0.0, 0.0, &[(r * q, a), (r * q, b), (r * q * 0.8, b + r * 0.05), (r * q * 0.3, b + r * 0.05), (r * q * 0.3, reach)], 12);
        });
    }
}

/// Pole at one end and a cloth that flies from it in a light wind.
fn flagpole(k: &mut Kit, a: &Args) {
    let (w, d, h) = (a.w, a.d, a.h);
    let r = 0.05f64.min(w * 0.05).min(d * 0.2);
    let (x, cy) = (-w * 0.5 + r * 2.0, d * 0.5);
    k.mat("pole", "aluminium");
    k.lathe(x, cy, &[(r * 2.0, 0.0), (r * 2.0, h * 0.004), (r * 1.2, h * 0.01), (r, h * 0.03), (r * 0.6, h * 0.98)], 14);
    k.mat("ball", "brass");
    k.lathe(x, cy, &[(r * 0.4, h * 0.975), (r * 1.1, h - r * 1.3), (r * 1.1, h - r * 0.9), (r * 0.7, h - r * 0.2), (0.0, h)], 14);
    let (from, top) = (x + r * 0.8, h * 0.965);
    let (long, high) = (w * 0.5 - from, ((w * 0.5 - from) * 0.6).min(h * 0.6));
    let mut rng = Rng::new(a.get("seed"));
    let (start, waves) = (rng.f(0.0, 6.0), rng.f(1.3, 1.8));
    // The wave grows away from the pole, runs slanting down and lets the free end sag.
    let at = |s: f64, t: f64| {
        let swing = (d * 0.58).min(long * 0.12) * (1.0 - (-3.0 * s).exp());
        let phase = std::f64::consts::TAU * waves * (s - 0.16 * t);
        v(
            from + long * s * (1.0 - 0.04 * t),
            cy + swing * ((start + phase).sin() - start.sin() * (1.0 - s)) * 0.75,
            top - high * t - high * 0.1 * s * s - high * 0.02 * (start + phase).cos() * s,
        )
    };
    const ACROSS: usize = 6;
    let mut cloth = |name, look, s: Span, n: usize| {
        k.mat_soft(name, look);
        let half = 0.004f64.min(w * 0.004);
        let ring = |s: f64| -> Ring {
            let side = |o: f64| move |t: f64| (t, o);
            spread([0.0, 1.0], ACROSS)
                .map(side(half))
                .chain(spread([1.0, 0.0], ACROSS).map(side(-half)))
                .map(|(t, o)| {
                    let n = (at(s + 0.01, t) - at(s - 0.01, t)).cross(Vec3::Z).normalized();
                    at(s, t) + n * o
                })
                .collect()
        };
        k.skin(&spread(s, n).map(ring).collect::<Vec<_>>(), false);
    };
    cloth("flag.band", "fabric.white", [0.0, 0.3], 7);
    cloth("flag", "fabric.blue", [0.3, 1.0], 15);
}

/// Steel cart on wheels under a sunshade, with a shelf for the customers at its front.
fn food_cart(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (deck, wheel) = (h * 0.42, 0.24f64.min(h * 0.12).min(d * 0.25));
    let (x, y) = ([-w * 0.46, w * 0.42], [d * 0.12, d * 0.8]);
    k.mat("body", "steel");
    k.block(x, y, [wheel * 0.9, deck], 0.012);
    k.slab([x[0] - w * 0.02, x[1] + w * 0.02], [y[0] - d * 0.03, y[1] + d * 0.03], [deck, deck + h * 0.014], 0.03, 0.006, 3, 1);
    k.mat("doors", "aluminium");
    let (doors, step) = split([x[0] + 0.02, x[1] - 0.02], count(w, 0.6, 1, 8));
    for c in doors {
        k.block(mid(c, step - 0.03), [y[1] - 0.002, y[1] + 0.01], [wheel * 1.2, deck * 0.8], 0.003);
    }
    k.mat("board", "lacquer.dark");
    k.block([x[0] + 0.03, x[1] - 0.03], [y[1] - 0.002, y[1] + 0.012], [deck * 0.84, deck * 0.98], 0.002);
    for c in [lerp(x[0], x[1], 0.22), lerp(x[0], x[1], 0.8)] {
        for s in [y[0] + 0.01, y[1] + 0.03] {
            k.at(&[tr(c, s, wheel), rx(90.0)], |k| {
                k.mat("wheels", "rubber");
                k.hoop(0.0, 0.0, &[(wheel * 0.8, -0.022), (wheel, -0.016), (wheel, 0.016), (wheel * 0.8, 0.022)], 28);
                k.mat("body", "steel");
                k.cylinder(0.0, 0.0, [-0.02, 0.02], wheel * 0.16, 0.0, 12);
                for i in 0..4 {
                    k.at(&[rz(45.0 * f64::from(i))], |k| k.block(mid(0.0, wheel * 1.64), mid(0.0, 0.016), mid(0.0, 0.01), 0.0));
                }
            });
        }
    }
    // Hot plates with lids, bottles, the shelf and the bar to push it with.
    let top = deck + h * 0.014;
    k.mat("lids", "chrome");
    for (c, s) in [(0.2, 0.13), (0.42, 0.13)] {
        let c = lerp(x[0], x[1], c);
        k.at(&[tr(c, lerp(y[0], y[1], 0.45), top), scale(w * s * 0.9, d * 0.36, h * 0.09)], |k| {
            k.lathe(0.0, 0.0, &[(0.7, 0.0), (0.7, 0.15), (0.6, 0.62), (0.4, 0.86), (0.1, 0.96), (0.08, 1.2), (0.0, 1.25)], 20);
        });
    }
    for (name, look, c) in
        [("bottles.red", "plastic.red", 0.62), ("bottles.yellow", "lacquer.yellow", 0.69), ("bottles.white", "plastic.white", 0.76)]
    {
        k.mat(name, look);
        let c = lerp(x[0], x[1], c);
        let q = h * 0.08;
        k.lathe(c, lerp(y[0], y[1], 0.75), &[(q * 0.32, top), (q * 0.32, top + q * 0.9), (q * 0.1, top + q * 1.15), (q * 0.05, top + q * 1.5)], 12);
    }
    k.mat("napkins", "steel");
    k.block(mid(lerp(x[0], x[1], 0.88), w * 0.08), mid(lerp(y[0], y[1], 0.7), d * 0.14), [top, top + h * 0.07], 0.004);
    k.mat("body", "steel");
    k.block(x, [y[1] + d * 0.03, d * 0.99], [deck - h * 0.012, deck], 0.004);
    let z = deck * 0.86;
    k.pipe(
        &[
            v(x[1] - 0.02, y[0] + d * 0.08, z),
            v(w * 0.5 - 0.02, y[0] + d * 0.08, z),
            v(w * 0.5 - 0.02, y[1] - d * 0.08, z),
            v(x[1] - 0.02, y[1] - d * 0.08, z),
        ],
        0.014,
        0.04,
    );
    // The sunshade stands on the deck.
    let (sw, sd) = (w * 0.98, d * 0.98);
    k.at(&[tr(-w * 0.01, 0.01 * d, deck), scale(1.0, 1.0, (h - deck) / h)], |k| umbrella(k, sw, sd, h));
}

/// Thick slats on cast sides, with armrests between the seats.
fn bench(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (hw, seat) = (w * 0.5, h * 0.53);
    let t = 0.05f64.min(w * 0.05).min(h * 0.08);
    k.mat("frame", "metal.black");
    for x in spread([-hw + w * 0.06, hw - w * 0.06], count(w, 1.0, 1, 12) + 1) {
        // A side: legs and back in one piece, then the armrest.
        let outline = [
            (0.98, 0.0),
            (0.98, 0.05),
            (0.85, 0.09),
            (0.78, 0.86),
            (0.86, 0.92),
            (0.86, 0.98),
            (0.3, 0.94),
            (0.16, 1.86),
            (0.08, 1.86),
            (0.2, 0.9),
            (0.13, 0.09),
            (0.02, 0.05),
            (0.02, 0.0),
            (0.22, 0.0),
            (0.31, 0.74),
            (0.67, 0.76),
            (0.75, 0.0),
        ]
        .map(|(y, z)| Vec2::new(y * d, (z * seat).min(h * 0.99)));
        side_plate(k, x, t, &outline);
        k.pipe(&[v(x, d * 0.8, seat * 0.9), v(x, d * 0.86, seat * 1.5), v(x, d * 0.2, seat * 1.54)], t * 0.42, 0.05);
    }
    k.mat("seat", "wood.teak");
    let (slats, step) = split([d * 0.24, d * 0.99], count(d, 0.12, 3, 20));
    for y in slats {
        k.block([-hw, hw], mid(y, step * 0.86), [seat - t * 0.1, seat + t * 0.7], 0.006);
    }
    k.mat("back", "wood.teak");
    let tall = h - seat;
    let lean = (d * 0.15).atan2(tall).to_degrees();
    k.at(&[tr(0.0, d * 0.19, seat), rx(lean)], |k| {
        let (slats, step) = split([tall * 0.24, tall * 0.99], count(tall, 0.13, 2, 10));
        for z in slats {
            k.block([-hw, hw], [0.0, t * 0.8], mid(z, step * 0.84), 0.006);
        }
    });
}

/// A flat piece in the plane of depth and height, `t` thick around `x`.
fn side_plate(k: &mut Kit, x: f64, t: f64, outline: &[Vec2]) {
    // An outline of this module that is squeezed until it crosses itself is left out.
    if let Ok(m) = Outline::polygon(outline).and_then(|o| extrude(&o, t, 0.0)) {
        let points: Vec<Vec3> = m.points.iter().map(|p| v(x - t * 0.5 + p.z, p.x, p.y)).collect();
        k.add(&points, m.tris.into_iter(), true);
    }
}

/// Stand that sells papers: open at the front under a roof with a lit band.
fn kiosk(k: &mut Kit, a: &Args) {
    let (w, d, h) = (a.w, a.d, a.h);
    let hw = w * 0.5;
    let (back, front) = (d * 0.08, d * 0.72);
    let (x, wall) = ([-hw * 0.92, hw * 0.92], 0.06f64.min(w * 0.03));
    let (counter, eave) = (h * 0.32, h * 0.84);
    let y = [back, front];
    k.mat("walls", "lacquer.green");
    k.block(x, [y[0], y[0] + wall], [0.0, eave], 0.004);
    for x in [[x[0], x[0] + wall], [x[1] - wall, x[1]]] {
        k.block(x, [y[0] + wall * 0.9, y[1]], [0.0, eave], 0.004);
    }
    k.block([x[0] + wall * 0.9, x[1] - wall * 0.9], [y[1] - wall, y[1]], [0.0, counter], 0.004);
    k.mat("plinth", "metal.black");
    k.block([x[0] - 0.01, x[1] + 0.01], [y[0] - 0.01, y[1] + 0.012], [0.0, h * 0.04], 0.003);
    k.mat("counter", "steel");
    k.slab([x[0] + wall, x[1] - wall], [y[1] - d * 0.2, d * 0.88], [counter, counter + h * 0.012], 0.03, 0.005, 3, 1);
    k.mat("floor", "wood.dark");
    k.block([x[0] + wall * 0.5, x[1] - wall * 0.5], [y[0] + wall * 0.5, y[1] - wall * 0.5], [0.002, h * 0.03], 0.0);
    // Shelves inside, papers on them and in front of the counter.
    k.mat("shelves", "metal.white");
    let inner = [x[0] + wall, x[1] - wall];
    let rows: Vec<f64> = spread([counter * 1.15, eave * 0.86], count(eave - counter, 0.4, 2, 8)).collect();
    for z in &rows {
        k.block(inner, [y[0] + wall * 0.8, y[0] + wall + d * 0.12], [*z, *z + 0.02], 0.0);
    }
    let mut rng = Rng::new(3.0);
    let looks = [("papers", "paint.white"), ("papers.red", "plastic.red"), ("papers.blue", "fabric.blue"), ("papers.warm", "brass")];
    let mut papers = |k: &mut Kit, y: f64, z: f64, high: f64, lean: f64| {
        let (places, step) = split(inner, count(w, 0.24, 2, 60));
        for x in places {
            let (name, look) = rng.pick(&looks, ("papers", "paint.white"));
            k.mat(name, look);
            let tall = high * rng.f(0.8, 1.0);
            k.at(&[tr(x, y, z), rx(lean)], |k| k.block(mid(0.0, step * rng.f(0.7, 0.86)), [0.0, 0.006], [0.0, tall], 0.0));
        }
    };
    let high = (rows.get(1).zip(rows.first()).map_or(0.3, |(b, a)| b - a) - 0.05).max(0.05);
    for z in &rows {
        papers(k, y[0] + wall + d * 0.05, *z + 0.02, high.min(eave - z - 0.03), 8.0);
    }
    for z in [counter * 0.2, counter * 0.58] {
        papers(k, y[1] + d * 0.035, z, counter * 0.34, 8.0);
    }
    k.mat("counter", "steel");
    for z in [counter * 0.19, counter * 0.57] {
        k.block(inner, [y[1] - 0.004, y[1] + d * 0.06], [z - 0.012, z], 0.0);
    }
    // The roof reaches over the customers; its edge is a sign.
    k.mat("roof", "metal.black");
    let edge = |z: f64, i: f64| rect([-hw + i, hw - i], [i, d - i], z, (w.min(d) * 0.12 - i).max(0.0), 5);
    let deep = w.min(d) * 0.06;
    k.skin(&[edge(eave, deep), edge(eave + h * 0.012, deep * 0.4), edge(eave + h * 0.03, deep * 0.4)], false);
    k.skin(&[edge(h * 0.965, 0.0), edge(h * 0.975, 0.0), edge(h * 0.99, deep), edge(h, deep * 3.0)], false);
    k.mat("sign", if a.get("lights") > 0.0 { "lamp.warm" } else { "plastic.white" });
    k.skin(&[edge(eave + h * 0.028, deep * 0.7), edge(h * 0.967, deep * 0.7)], false);
}

/// Steel barrier that keeps crowds back, in pieces of about 2.3 m.
fn barrier(k: &mut Kit, w: f64, d: f64, h: f64) {
    let r = 0.019f64.min(w * 0.02).min(h * 0.03).min(d * 0.1);
    let cy = d * 0.5;
    let (pieces, step) = split([-w * 0.5, w * 0.5], count(w, 2.3, 1, 60));
    for c in pieces {
        let x = [c - step * 0.5 + r * 1.4, c + step * 0.5 - r * 1.4];
        let low = h * 0.2;
        k.mat("frame", "galvanized");
        let (q, top) = ((h * 0.12).min(step * 0.2), h - r);
        k.pipe(&[v(x[0], cy, 0.0), v(x[0], cy, top), v(x[1], cy, top), v(x[1], cy, 0.0)], r, q);
        k.tube(&[v(x[0], cy, low), v(x[1], cy, low)], r * 0.8, 8);
        k.mat("bars", "galvanized");
        for x in spread(x, count(step, 0.13, 3, 60) + 1).skip(1) {
            if x < c + step * 0.5 - r * 2.0 - 0.001 {
                k.tube(&[v(x, cy, low), v(x, cy, top)], r * 0.42, 5);
            }
        }
        k.mat("feet", "galvanized");
        for x in [lerp(x[0], x[1], 0.12), lerp(x[0], x[1], 0.88)] {
            k.tube(
                &[
                    v(x, r, r * 0.8),
                    v(x, d * 0.13, low * 0.45),
                    v(x, d * 0.3, low * 0.85),
                    v(x, cy, low),
                    v(x, d * 0.7, low * 0.85),
                    v(x, d * 0.87, low * 0.45),
                    v(x, d - r, r * 0.8),
                ],
                r * 0.8,
                6,
            );
        }
    }
}

fn bollard(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (r, cy) = (w.min(d) * 0.5, d * 0.5);
    k.mat("body", "metal.black");
    k.lathe(
        0.0,
        cy,
        &[
            (r, 0.0),
            (r, h * 0.02),
            (r * 0.76, h * 0.03),
            (r * 0.72, h * 0.9),
            (r * 0.82, h * 0.91),
            (r * 0.82, h * 0.94),
            (r * 0.6, h * 0.98),
            (r * 0.2, h),
        ],
        24,
    );
    k.mat("band", "metal.white");
    k.hoop(0.0, cy, &[(r * 0.7, h * 0.78), (r * 0.75, h * 0.785), (r * 0.75, h * 0.855), (r * 0.7, h * 0.86)], 24);
}
