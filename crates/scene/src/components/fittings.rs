//! Pieces that many objects share: cabinet fronts, handles, legs, taps, basins, books, lamps.

use bidcad_geom::Vec3;

use super::inside::{Keeps, Room, hollow, shelves, tray};
use super::kit::{Glow, Hold, Kit, Ring, Rng, Span, bend, count, lerp, mid, oval, rect, rx, rz, split, tr, v};
use crate::moving::{MoverKind, Step, Tie, Way};

/// Half of the shadow gap between two fronts.
const GAP: f64 = 0.0015;

/// Where the handle of a cabinet front is.
#[derive(Clone, Copy, PartialEq)]
pub enum Pull {
    /// Bar across a drawer, near its top.
    Across,
    /// A thin strip on a drawer, right under its upper edge.
    Slot,
    /// Upright bar beside the opening edge, doors opening in pairs: near the top of the door
    /// (base cabinets), near its bottom (wall cabinets) or at hand height (tall doors).
    High,
    Low,
    Hand,
}

/// A handle: bar of length `l` on two posts, standing out from the face at y.
pub fn handle(k: &mut Kit, x: f64, y: f64, z: f64, l: f64, upright: bool) {
    let (r, out) = (0.005, 0.028);
    let end = l * 0.5 - 0.012;
    let at = |s: f64, y: f64| if upright { v(x, y, z + s) } else { v(x + s, y, z) };
    k.tube(&[at(-l * 0.5, y + out), at(l * 0.5, y + out)], r, 8);
    for s in [-end, end] {
        k.tube(&[at(s, y - 0.001), at(s, y + out)], r * 0.8, 8);
    }
}

/// A door or a drawer of a cabinet.
#[derive(Clone, Copy, Debug)]
pub struct Front {
    /// With half of the gap around it.
    pub x: Span,
    pub z: Span,
    pub column: usize,
    /// From the bottom.
    pub row: usize,
    pub hold: Hold,
    drawer: bool,
    /// Its hinges are at `x[0]`.
    left: bool,
}

impl Front {
    /// Whether its hinges are at the lower end of its x.
    pub fn opens_left(&self) -> bool {
        self.left
    }
}

/// The doors (or drawers, which their handle tells) of a cabinet: `columns` times the rows, given as
/// shares of the height from the bottom.
pub fn fronts(k: &mut Kit, x: Span, z: Span, columns: usize, rows: &[f64], pull: Pull) -> Vec<Front> {
    let total: f64 = rows.iter().sum();
    let drawer = matches!(pull, Pull::Across | Pull::Slot);
    let (centers, step) = split(x, columns);
    let mut out = Vec::with_capacity(columns * rows.len());
    for (column, c) in centers.enumerate() {
        let mut low = z[0];
        for (row, share) in rows.iter().enumerate() {
            let high = low + (z[1] - z[0]) * share / total.max(1e-9);
            let hold = if drawer { k.mover("drawer", MoverKind::Drawer, Tie::Free) } else { k.mover("door", MoverKind::Leaf, Tie::Free) };
            // Of a pair both open away from the middle; the last one alone opens at its left.
            let left = column % 2 == 0 && columns > 1;
            out.push(Front { x: mid(c, step), z: [low, high], column, row, hold, drawer, left });
            low = high;
        }
    }
    out
}

const QUARTER: f64 = std::f64::consts::FRAC_PI_2;
/// How far a door opens, radians: a little less than square, so that two that open back to back do not
/// catch each other's handles.
const WIDE: f64 = QUARTER * 0.93;

/// What `f` draws turns to the front about its upright edge at `x[0]` (`left`) or `x[1]`. `y`: its
/// back and its face. The hinge is at the face, so that the leaf stays clear of its neighbours.
pub fn door(k: &mut Kit, n: u32, x: Span, y: Span, left: bool, f: impl FnOnce(&mut Kit)) {
    let (at, to) = if left { (x[0], WIDE) } else { (x[1], -WIDE) };
    k.hang(vec![Step::new(n, Way::Turn { pin: v(at, y[1], 0.0), axis: Vec3::Z, from: 0.0, to })], f);
}

/// What `f` draws falls to the front about the lower edge of its face, which is at `y` and `z`: open,
/// it lies on what is below it and not in it.
pub fn flap(k: &mut Kit, n: u32, y: f64, z: f64, f: impl FnOnce(&mut Kit)) {
    k.hang(vec![Step::new(n, Way::Turn { pin: v(0.0, y, z), axis: v(1.0, 0.0, 0.0), from: 0.0, to: -QUARTER })], f);
}

/// What `f` draws comes `by` to the front.
pub fn drawer(k: &mut Kit, n: u32, by: f64, f: impl FnOnce(&mut Kit)) {
    k.hang(vec![Step::new(n, Way::Slide { by: v(0.0, by, 0.0) })], f);
}

/// How far a drawer `long` from front to back comes out.
pub fn reach(long: f64) -> f64 {
    long * 0.86
}

/// The body behind the doors: a block as long as all of them are closed, a box with shelves about
/// `shelf` high behind those that are open. In the part `look`.
pub fn boxes(k: &mut Kit, list: &[Front], room: Room, look: (&'static str, &'static str), shelf: f64, keeps: &[Keeps]) {
    k.mat(look.0, look.1);
    if !list.iter().any(|f| f.hold.inside) {
        return k.block(room.x, room.y, room.z, 0.001);
    }
    let columns = list.iter().map(|f| f.column + 1).max().unwrap_or(1);
    for c in 0..columns {
        let own = || list.iter().filter(|f| f.column == c);
        let Some(x) = own().map(|f| f.x).next() else { continue };
        // The outermost reach to the sides of the cabinet.
        let x = [if c == 0 { room.x[0] } else { x[0] }, if c + 1 == columns { room.x[1] } else { x[1] }];
        let cell = Room { x, ..room };
        k.mat(look.0, look.1);
        if !own().any(|f| f.hold.inside) {
            k.block(x, room.y, room.z, 0.0);
            continue;
        }
        let inner = hollow(k, cell, 0.018);
        if own().all(|f| !f.drawer) {
            let from = keeps.iter().copied().cycle().skip(c).take(keeps.len()).collect::<Vec<_>>();
            shelves(k, inner, shelf, look, &from);
        }
    }
}

/// The doors and drawers themselves, on the face at `y`. Parts "doors" and "handles". `deep`: how much
/// room is behind them for a drawer, `keeps`: what is in the drawers, by their rows.
pub fn doors(k: &mut Kit, list: &[Front], y: f64, deep: f64, pull: Pull, look: (&'static str, &'static str), keeps: &[Keeps]) {
    let t = 0.019;
    for f in list {
        let [low, high] = f.z;
        let (c, step) = ((f.x[0] + f.x[1]) * 0.5, f.x[1] - f.x[0]);
        let (cx, cz) = (mid(c, step - 2.0 * GAP), [low + GAP, high - GAP]);
        let draw = |k: &mut Kit| {
            k.mat("doors", look.0);
            k.block(cx, [y, y + t], cz, 0.0015);
            let l = 0.16f64.min((cz[1] - cz[0]) * 0.6);
            let side = if f.left { cx[1] - 0.035 } else { cx[0] + 0.035 };
            k.mat("handles", look.1);
            match pull {
                Pull::Slot => k.block(mid(c, step * 0.34), [y + t - 0.001, y + t + 0.008], mid(high - 0.018, 0.006), 0.001),
                Pull::Across => handle(k, c, y + t, cz[1] - 0.04f64.min((cz[1] - cz[0]) * 0.5), 0.16f64.min(step * 0.6), false),
                Pull::High => handle(k, side, y + t, cz[1] - 0.05 - l * 0.5, l, true),
                Pull::Low => handle(k, side, y + t, cz[0] + 0.05 + l * 0.5, l, true),
                Pull::Hand => {
                    let l = 0.4f64.min((cz[1] - cz[0]) * 0.4);
                    let bottom = list.first().map_or(low, |f| f.z[0]);
                    handle(k, side, y + t, (bottom + 1.05).clamp(cz[0] + l * 0.6, (cz[1] - l * 0.6).max(cz[0] + l * 0.6)), l, true);
                }
            }
        };
        if f.drawer {
            let long = deep * 0.92;
            drawer(k, f.hold.n, reach(long), |k| {
                draw(k);
                if f.hold.inside {
                    let i = 0.016f64.min(step * 0.08);
                    let what = keeps.get(f.row % keeps.len().max(1)).copied().unwrap_or(Keeps::Papers);
                    tray(k, Room { x: [cx[0] + i, cx[1] - i], y: [y - long, y], z: [cz[0] + 0.012f64.min(step * 0.05), cz[1]] }, what);
                }
            });
        } else {
            door(k, f.hold.n, cx, [y, y + t], f.left, draw);
        }
    }
}

/// Doors with thin upright battens on a dark ground. Parts "doors" and "gaps".
pub fn reeded(k: &mut Kit, list: &[Front], y: f64, wood: &'static str) {
    for f in list {
        let (c, step) = ((f.x[0] + f.x[1]) * 0.5, f.x[1] - f.x[0]);
        let leaf = mid(c, step - 0.004);
        door(k, f.hold.n, leaf, [y, y + 0.022], f.left, |k| {
            k.mat("gaps", "wood.dark");
            k.block(leaf, [y, y + 0.012], f.z, 0.0);
            k.mat("doors", wood);
            let (battens, pitch) = split(leaf, count(step, 0.022, 3, 60));
            for b in battens {
                k.block(mid(b, pitch * 0.68), [y + 0.012, y + 0.022], f.z, 0.002);
            }
        });
    }
}

/// Four round tapered legs under a rectangle, their feet `splay` further out.
pub fn legs(k: &mut Kit, x: Span, y: Span, top: f64, r: f64, splay: f64) {
    for (px, sx) in [(x[0], -1.0), (x[1], 1.0)] {
        for (py, sy) in [(y[0], -1.0), (y[1], 1.0)] {
            k.limb(&[(v(px + sx * splay, py + sy * splay, 0.0), r * 0.62), (v(px, py, top), r)], 10, 1.0);
        }
    }
}

/// Tap with a curved spout standing at (x, y, z), its outlet `reach` in front. Part "tap".
pub fn tap(k: &mut Kit, x: f64, y: f64, z: f64, high: f64, reach: f64, look: &'static str) {
    k.mat("tap", look);
    let r = 0.011f64.min(reach * 0.12);
    k.cylinder(x, y, [z, z + 0.012], r * 2.2, 0.002, 20);
    k.cylinder(x, y, [z, z + high * 0.35], r * 1.55, 0.002, 16);
    let path = [v(x, y, z), v(x, y, z + high), v(x, y + reach, z + high), v(x, y + reach, z + high * 0.72)];
    k.tube(&bend(&path, reach * 0.48), r, 12);
    // Lever.
    k.limb(&[(v(x + r, y, z + high * 0.24), r * 0.7), (v(x + r * 5.0, y, z + high * 0.24 + r), r * 0.5)], 8, 1.0);
}

/// Hollow vessel with rounded corners: outer spans at the rim, `depth` deep, wall `t` thick. The
/// bottom is `tight` times as large as the rim.
pub fn basin(k: &mut Kit, x: Span, y: Span, top: f64, depth: f64, corner: f64, t: f64, tight: f64) {
    const STEPS: usize = 5;
    let (cx, cy, hx, hy) = ((x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5, (x[1] - x[0]) * 0.5, (y[1] - y[0]) * 0.5);
    let t = t.min(hx * 0.3).min(hy * 0.3).min(depth * 0.4);
    let ring = |z: f64, share: f64, inset: f64| {
        let (a, b) = (hx * share - inset, hy * share - inset);
        rect([cx - a, cx + a], [cy - b, cy + b], z, corner * share - inset * 0.5, STEPS)
    };
    let low = top - depth;
    let round = depth * 0.22;
    k.skin(
        &[
            ring(low - t, tight * 0.8, 0.0),
            ring(low - t + round * 0.3, tight * 0.95, 0.0),
            ring(low + round, tight + (1.0 - tight) * 0.35, 0.0),
            ring(top - t * 0.4, 1.0, 0.0),
            ring(top, 1.0, t * 0.3),
            ring(top, 1.0, t * 0.7),
            ring(top - t * 0.4, 1.0, t),
            ring(low + round, tight + (1.0 - tight) * 0.35, t),
            ring(low + round * 0.3, tight * 0.95, t),
            ring(low, tight * 0.8, t),
            ring(low - t * 0.1, 0.12, 0.0),
        ],
        false,
    );
}

/// Drain in the bottom of a basin.
pub fn drain(k: &mut Kit, x: f64, y: f64, z: f64, r: f64) {
    k.mat("drain", "chrome");
    k.lathe(x, y, &[(r, z), (r, z + 0.002), (r * 0.8, z + 0.004), (r * 0.7, z + 0.002)], 20);
}

/// Colours of book covers: part and material.
const COVERS: [(&str, &str); 5] = [
    ("books.light", "fabric.cream"),
    ("books.dark", "paint.dark"),
    ("books.red", "paint.terracotta"),
    ("books.blue", "paint.blue"),
    ("books.green", "paint.green"),
];

/// A row of standing books from `x[0]` on, spines at `front`, up to `high`. Some lean.
pub fn standing_books(k: &mut Kit, x: Span, front: f64, depth: f64, z: f64, high: f64, rng: &mut Rng) {
    let mut at = x[0];
    for _ in 0..80 {
        let t = rng.f(0.016, 0.045);
        if at + t > x[1] {
            break;
        }
        let (h, l) = (high * rng.f(0.68, 0.97), depth * rng.f(0.72, 1.0));
        let (part, look) = rng.pick(&COVERS, COVERS[0]);
        k.mat(part, look);
        k.block([at, at + t - 0.001], [front - l, front], [z, z + h], 0.0012);
        at += t;
    }
}

/// Books lying on each other, centred on (x, y).
pub fn book_pile(k: &mut Kit, x: f64, y: f64, z: f64, books: usize, size: (f64, f64), thick: f64, rng: &mut Rng) {
    let mut low = z;
    for i in 0..books {
        let t = thick * rng.f(0.8, 1.0);
        let shrink = 1.0 - 0.07 * i as f64;
        let (w, l) = (size.0 * shrink * rng.f(0.93, 1.0), size.1 * shrink * rng.f(0.93, 1.0));
        let (part, look) = COVERS.get((i * 3 + books) % COVERS.len()).copied().unwrap_or(COVERS[0]);
        let turn = if books > 1 { rng.f(-6.0, 6.0) } else { 0.0 };
        k.at(&[tr(x, y, low), rz(turn)], |k| {
            let (cx, cy, c) = (mid(0.0, w), mid(0.0, l), t * 0.12);
            k.mat(part, look);
            k.block(cx, cy, [0.0, c], 0.0008);
            k.block(cx, cy, [t - c, t], 0.0008);
            k.block(cx, [cy[0], cy[0] + c], [c * 0.5, t - c * 0.5], 0.0);
            k.mat("pages", "paint.white");
            k.block([cx[0] + 0.004, cx[1] - 0.004], [cy[0] + c, cy[1] - 0.004], [c, t - c], 0.0);
        });
        low += t;
    }
}

/// Lampshade from z[0] to z[1], its radius going from r.0 to r.1, on a stem that comes up from
/// `foot` as far as the bulb; a wire goes round the bulb to hold the shade at its top.
pub fn shade(k: &mut Kit, x: f64, y: f64, z: Span, r: (f64, f64), foot: (f64, f64), glow: Glow) {
    let (cz, b) = ((z[0] + z[1]) * 0.5, (r.1 * 0.3).min(0.03).min((z[1] - z[0]) * 0.2));
    let (stem, wire, top) = (foot.1, (b * 0.07).min(0.002), z[1] - (z[1] - z[0]) * 0.03);
    k.mat("metal", "brass");
    k.cylinder(x, y, [foot.0, cz - b * 1.6], stem, 0.0, 14);
    k.cylinder(x, y, [cz - b * 2.0, cz - b * 0.85], b * 0.55, wire, 14);
    for s in [-1.0, 1.0] {
        let out = b * 1.5 * s;
        k.tube(&bend(&[v(x + s * b * 0.5, y, cz - b * 1.5), v(x + out, y, cz - b * 1.2), v(x + out, y, cz + b * 0.9), v(x, y, top)], b), wire, 6);
    }
    for a in [90.0, 210.0, 330.0f64] {
        let (s, c) = a.to_radians().sin_cos();
        let reach = lerp(r.0, r.1, 0.97) - 0.001;
        k.tube(&[v(x, y, top), v(x + reach * c, y + reach * s, top)], wire, 6);
    }
    k.cylinder(x, y, [top - wire, z[1] + (z[1] - z[0]) * 0.07], b * 0.3, wire, 12);
    k.mat("shade", glow.shade());
    let t = 0.002f64.min(r.1 * 0.05);
    k.hoop(x, y, &[(r.0, z[0]), (r.1, z[1]), (r.1 - t, z[1]), (r.0 - t, z[0])], 32);
    bulb(k, x, y, cz, b, glow);
}

/// Glowing bulb and its light.
pub fn bulb(k: &mut Kit, x: f64, y: f64, z: f64, r: f64, glow: Glow) {
    k.mat_soft("bulb", glow.material());
    ball(k, x, y, z, r, 12);
    if glow.power > 0.0 {
        k.bulb(v(x, y, z), r, glow.power, glow.color());
    }
}

pub fn ball(k: &mut Kit, x: f64, y: f64, z: f64, r: f64, sides: usize) {
    let n = (sides / 2).max(3);
    let profile: Vec<(f64, f64)> = (0..=n)
        .map(|i| {
            let (s, c) = (std::f64::consts::PI * i as f64 / n as f64).sin_cos();
            (if i == 0 || i == n { 0.0 } else { r * s }, z - r * c)
        })
        .collect();
    k.lathe(x, y, &profile, sides);
}

/// Table lamp `h` high, its shade `r` wide from the middle.
pub fn table_lamp(k: &mut Kit, x: f64, y: f64, z: f64, h: f64, r: f64, glow: Glow) {
    k.mat_soft("base", "ceramic");
    let b = r * 0.62;
    k.turned(
        x,
        y,
        &[(b * 0.62, z), (b * 0.72, z + 0.006), (b, z + h * 0.16), (b * 0.86, z + h * 0.3), (b * 0.35, z + h * 0.42), (b * 0.2, z + h * 0.47)],
        32,
    );
    shade(k, x, y, [z + h * 0.52, z + h * 0.969], (r, r * 0.74), (z + h * 0.45, 0.006f64.min(r * 0.1)), glow);
}

/// Pillow of a bed or sofa standing on (x, y, z), leaning back by `lean` degrees from upright and
/// turned by `turn`.
pub fn pillow(k: &mut Kit, at: (f64, f64, f64), size: (f64, f64, f64), lean: f64, turn: f64) {
    let (x, y, z) = at;
    k.at(&[tr(x, y, z), rz(turn), rx(90.0 + lean), tr(0.0, size.1 * 0.5, 0.0)], |k| k.pillow(size.0, size.1, size.2));
}

/// Soft round cushion or pouf section, for seats.
pub fn round_cushion(k: &mut Kit, cx: f64, cy: f64, z: Span, a: f64, b: f64, e: f64) {
    let t = z[1] - z[0];
    let r = (t * 0.45).min(a * 0.3).min(b * 0.3);
    let ring = |z: f64, i: f64| oval(cx, cy, z, a - i, b - i, e, 28);
    k.skin(
        &[
            ring(z[0], r),
            ring(z[0] + r * 0.3, r * 0.3),
            ring(z[0] + r, 0.0),
            ring(z[1] - r * 1.1, 0.0),
            ring(z[1] - r * 0.4, r * 0.3),
            ring(z[1] - r * 0.12, r),
            ring(z[1], r + (a.min(b) - r) * 0.5),
        ],
        false,
    );
}

/// Padded shell that stands along a line in plan: `t` thick, from z to `top(share of the way)`,
/// its edges and ends rounded.
pub fn shell(k: &mut Kit, line: &[(f64, f64)], t: f64, z: f64, top: &dyn Fn(f64) -> f64) {
    let n = line.len();
    let r = t * 0.46;
    let at = |i: usize| line.get(i.min(n.saturating_sub(1))).copied().unwrap_or_default();
    let mut rings: Vec<Ring> = Vec::with_capacity(n + 4);
    // `back`: how far from the point against the direction of the line, `inset`: how much smaller.
    let mut ring = |i: usize, back: f64, inset: f64| {
        let ((ax, ay), (x, y), (bx, by)) = (at(i.saturating_sub(1)), at(i), at(i + 1));
        let l = (bx - ax).hypot(by - ay).max(1e-9);
        let (dx, dy) = ((bx - ax) / l, (by - ay) / l);
        let (half, high) = (t * 0.5 - inset, top(i as f64 / (n.max(2) - 1) as f64) - inset);
        let section = rect([-half, half], [z + inset, high.max(z + inset + 1e-4)], 0.0, r - inset, 3);
        rings.push(section.iter().map(|p| v(x + dy * p.x - dx * back, y - dx * p.x - dy * back, p.y)).collect());
    };
    for i in 0..n {
        if i == 0 {
            ring(0, 0.0, r * 0.75);
            ring(0, -r * 0.3, r * 0.25);
            ring(0, -r, 0.0);
        } else if i + 1 == n {
            ring(i, r, 0.0);
            ring(i, r * 0.3, r * 0.25);
            ring(i, 0.0, r * 0.75);
        } else {
            ring(i, 0.0, 0.0);
        }
    }
    k.skin(&rings, false);
}
