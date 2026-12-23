//! What is in cabinets, closets and appliances, for whoever opens them. It is made only when it can be
//! seen, of few triangles, and no two shelves hold the same.

use super::fittings::{book_pile, standing_books};
use super::kit::{Kit, Ring, Rng, Span, bend, count, lerp, mid, oval, rect, split, v};

/// The free space in a box, or over a shelf.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub x: Span,
    pub y: Span,
    pub z: Span,
}

/// What a shelf or a drawer is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keeps {
    Crockery,
    Glasses,
    Pots,
    Cutlery,
    Food,
    Cleaning,
    Clothes,
    Towels,
    Papers,
    Folders,
    Books,
}

/// A part and its material.
type Look = (&'static str, &'static str);

const CLOTH: [Look; 6] = [
    ("clothes.white", "fabric.white"),
    ("clothes.blue", "fabric.blue"),
    ("clothes.grey", "fabric.grey"),
    ("clothes.rust", "fabric.rust"),
    ("clothes.cream", "fabric.cream"),
    ("clothes.dark", "fabric.dark"),
];
const LINEN: [Look; 3] = [("towels.white", "fabric.white"), ("towels.cream", "fabric.cream"), ("towels.green", "fabric.green")];
const PACKETS: [Look; 5] = [
    ("packets.terracotta", "paint.terracotta"),
    ("packets.green", "paint.green"),
    ("packets.yellow", "lacquer.yellow"),
    ("packets.white", "paint.white"),
    ("packets.blue", "paint.blue"),
];
const BOTTLES: [Look; 4] = [
    ("bottles.white", "plastic.white"),
    ("bottles.green", "lacquer.green"),
    ("bottles.terracotta", "paint.terracotta"),
    ("bottles.yellow", "lacquer.yellow"),
];

impl Room {
    pub fn wide(&self) -> f64 {
        self.x[1] - self.x[0]
    }
    pub fn deep(&self) -> f64 {
        self.y[1] - self.y[0]
    }
    pub fn high(&self) -> f64 {
        self.z[1] - self.z[0]
    }
    /// Smaller by this much at its sides, its back and its front.
    pub fn less(self, by: f64) -> Room {
        let i = by.min(self.wide() * 0.1).min(self.deep() * 0.1);
        Room { x: [self.x[0] + i, self.x[1] - i], y: [self.y[0] + i, self.y[1] - i], ..self }
    }
    fn seed(&self) -> Rng {
        Rng::new(self.x[0] * 7.3 + self.z[0] * 13.7 + self.wide())
    }
    /// The middles of places beside each other, about `each` wide, and how wide they are.
    fn places(&self, each: f64, most: usize) -> (impl Iterator<Item = f64> + Clone + use<>, f64) {
        split(self.x, count(self.wide(), each, 1, most))
    }
}

/// A box of boards that is open in front, in place of a block that fills the same space. In the part
/// chosen before.
pub fn hollow(k: &mut Kit, r: Room, t: f64) -> Room {
    let Room { x, y, z } = r;
    let t = t.min(r.wide() * 0.15).min(r.high() * 0.15).min(r.deep() * 0.2);
    let (inner, up) = ([x[0] + t, x[1] - t], [z[0] + t, z[1] - t]);
    k.block(x, y, [z[0], up[0]], 0.0);
    k.block(x, y, [up[1], z[1]], 0.0);
    for side in [[x[0], inner[0]], [inner[1], x[1]]] {
        k.block(side, y, up, 0.0);
    }
    k.block(inner, [y[0], y[0] + t], up, 0.0);
    Room { x: inner, y: [y[0] + t, y[1]], z: up }
}

/// Shelves about `each` high, with things on every one.
pub fn shelves(k: &mut Kit, r: Room, each: f64, board: Look, keeps: &[Keeps]) {
    let (rows, step) = split(r.z, count(r.high(), each, 1, 14));
    let t = 0.016f64.min(step * 0.2);
    let front = r.y[1] - 0.012f64.min(r.deep() * 0.1);
    for (i, c) in rows.enumerate() {
        let mut low = c - step * 0.5;
        if i > 0 {
            k.mat(board.0, board.1);
            k.block(r.x, [r.y[0], front], [low, low + t], 0.0);
            low += t;
        }
        let what = keeps.get(i % keeps.len().max(1)).copied().unwrap_or(Keeps::Books);
        fill(k, Room { y: [r.y[0], front], z: [low, c + step * 0.5], ..r }.less(0.015), what);
    }
}

/// A drawer that is open at its top, behind a front whose back is at `r.y[1]`, with things in it.
pub fn tray(k: &mut Kit, r: Room, keeps: Keeps) {
    let t = 0.011f64.min(r.wide() * 0.08).min(r.deep() * 0.08);
    let (x, low) = (r.x, r.z[0]);
    let rim = low + (r.high() * 0.72).min(0.24);
    if rim - low < 0.02 {
        return;
    }
    k.mat("trays", "wood.light");
    k.block(x, r.y, [low, low + t * 0.7], 0.0);
    for side in [[x[0], x[0] + t], [x[1] - t, x[1]]] {
        k.block(side, r.y, [low + t * 0.7, rim], 0.0);
    }
    k.block([x[0] + t, x[1] - t], [r.y[0], r.y[0] + t], [low + t * 0.7, rim], 0.0);
    let inner = Room { x: [x[0] + t, x[1] - t], y: [r.y[0] + t, r.y[1]], z: [low + t * 0.7, r.z[1] - (r.high() * 0.1).min(0.02)] };
    fill(k, inner.less(0.012), keeps);
}

/// Things of a kind in a space that is as high as its shelf.
pub fn fill(k: &mut Kit, r: Room, keeps: Keeps) {
    if r.wide() < 0.06 || r.deep() < 0.06 || r.high() < 0.03 {
        return;
    }
    let mut rng = r.seed();
    match keeps {
        Keeps::Crockery => crockery(k, r, &mut rng),
        Keeps::Glasses => glasses(k, r),
        Keeps::Pots => pots(k, r, &mut rng),
        Keeps::Cutlery => cutlery(k, r),
        Keeps::Food => food(k, r, &mut rng),
        Keeps::Cleaning => cleaning(k, r, &mut rng),
        Keeps::Clothes => piles(k, r, &CLOTH, &mut rng),
        Keeps::Towels => piles(k, r, &LINEN, &mut rng),
        Keeps::Papers => papers(k, r, &mut rng),
        Keeps::Folders => folders(k, r, &mut rng),
        Keeps::Books => books(k, r, &mut rng),
    }
}

fn middle(s: Span) -> f64 {
    (s[0] + s[1]) * 0.5
}

/// Stacks of plates and bowls.
fn crockery(k: &mut Kit, r: Room, rng: &mut Rng) {
    let (places, step) = r.places(0.3, 8);
    let y = middle(r.y);
    for (i, x) in places.enumerate() {
        let wide = (step * 0.46).min(r.deep() * 0.48).min(0.135) * rng.f(0.75, 1.0);
        k.mat("crockery", "ceramic");
        if i % 3 == 2 {
            bowl(k, x, y, r.z[0], wide * 0.9, (wide * 0.8).min(r.high() * 0.6));
        } else {
            let t = 0.014f64.min(r.high() * 0.15);
            let n = (rng.f(3.0, 7.0) as usize).min((r.high() * 0.7 / t) as usize).max(1);
            plates(k, x, y, r.z[0], wide, n, t);
        }
    }
}

/// `n` plates on each other: one solid whose side goes in and out.
fn plates(k: &mut Kit, x: f64, y: f64, z: f64, r: f64, n: usize, t: f64) {
    let mut line: Vec<(f64, f64)> = (0..n).flat_map(|i| [(r * 0.6, z + t * i as f64), (r, z + t * (i as f64 + 0.86))]).collect();
    line.push((r * 0.62, z + t * (n as f64 - 0.35)));
    k.lathe(x, y, &line, 18);
}

pub fn bowl(k: &mut Kit, x: f64, y: f64, z: f64, r: f64, h: f64) {
    let line = [(r * 0.4, z), (r * 0.8, z + h * 0.4), (r, z + h), (r * 0.94, z + h), (r * 0.72, z + h * 0.45), (r * 0.3, z + h * 0.12)];
    k.lathe(x, y, &line, 18);
}

pub fn glasses(k: &mut Kit, r: Room) {
    let h = 0.13f64.min(r.high() * 0.75);
    let each = 0.1f64.max(r.wide() / 9.0);
    let (places, step) = r.places(each, 9);
    let wide = (step * 0.4).min(0.036);
    let rows = if r.deep() > 0.2 { 2 } else { 1 };
    k.mat("glasses", "glass");
    for (i, x) in places.enumerate() {
        for y in split(r.y, rows).0 {
            // Some are out for use.
            if (i * 5 + (y * 40.0) as usize) % 4 != 3 {
                k.lathe(x, y, &[(wide * 0.72, r.z[0]), (wide, r.z[0] + h), (wide * 0.9, r.z[0] + h), (wide * 0.62, r.z[0] + h * 0.07)], 10);
            }
        }
    }
}

fn pots(k: &mut Kit, r: Room, rng: &mut Rng) {
    let (places, step) = r.places(0.32, 6);
    let y = middle(r.y);
    for x in places {
        let wide = (step * 0.36).min(r.deep() * 0.42).min(0.13) * rng.f(0.7, 1.0);
        let (z, h) = (r.z[0], (wide * rng.f(0.9, 1.3)).min(r.high() * 0.66));
        k.mat("pots", "steel");
        k.lathe(x, y, &[(wide * 0.95, z), (wide, z + 0.008), (wide, z + h)], 20);
        k.lathe(
            x,
            y,
            &[(wide * 1.02, z + h), (wide * 1.02, z + h * 1.04), (wide * 0.3, z + h * 1.14), (wide * 0.12, z + h * 1.15), (wide * 0.14, z + h * 1.3)],
            20,
        );
        for s in [-1.0, 1.0] {
            k.block(mid(x + s * wide * 1.12, wide * 0.3), mid(y, wide * 0.5), mid(z + h * 0.85, h * 0.07), 0.0);
        }
    }
}

/// Dividers with knives, forks and spoons lying from front to back.
fn cutlery(k: &mut Kit, r: Room) {
    let (places, step) = r.places(0.09, 7);
    let z = r.z[0];
    for (i, x) in places.enumerate() {
        if i > 0 {
            k.mat("trays", "wood.light");
            k.block(mid(x - step * 0.5, 0.006), r.y, [z, z + 0.04f64.min(r.high() * 0.6)], 0.0);
        }
        k.mat("cutlery", "steel");
        let long = (r.deep() * 0.85).min(0.21);
        for (j, s) in split(mid(x, step * 0.62), 3).0.enumerate() {
            let (y, up) = (middle(r.y), z + 0.004 * (j % 2) as f64);
            k.block(mid(s, 0.007), mid(y, long), [up, up + 0.004], 0.0);
            k.slab(mid(s, (step * 0.24).min(0.024)), mid(y + long * 0.36, long * 0.28), [up, up + 0.005], 0.01, 0.0, 2, 1);
        }
    }
}

fn bottle(k: &mut Kit, x: f64, y: f64, z: f64, r: f64, h: f64) {
    k.lathe(x, y, &[(r, z), (r, z + h * 0.62), (r * 0.36, z + h * 0.8), (r * 0.36, z + h)], 12);
}

/// Packets, jars and bottles.
pub fn food(k: &mut Kit, r: Room, rng: &mut Rng) {
    let (places, step) = r.places(0.11, 14);
    for (i, x) in places.enumerate() {
        let h = r.high() * rng.f(0.45, 0.85);
        let y = middle(r.y) + r.deep() * rng.f(-0.12, 0.2);
        match i % 4 {
            0 | 2 => {
                let (part, look) = rng.pick(&PACKETS, PACKETS[0]);
                k.mat(part, look);
                let (w, h) = (step * rng.f(0.6, 0.86), h.min(0.26));
                k.block(mid(x, w), mid(y, (r.deep() * 0.4).min(0.16)), [r.z[0], r.z[0] + h], 0.0);
            }
            1 => {
                let (part, look) = rng.pick(&BOTTLES, BOTTLES[0]);
                k.mat(part, look);
                bottle(k, x, y, r.z[0], (step * 0.36).min(0.042), h.min(0.31));
            }
            _ => {
                let (w, h) = ((step * 0.42).min(0.05), h.min(0.13));
                k.mat("jars", "glass");
                k.lathe(x, y, &[(w * 0.95, r.z[0]), (w, r.z[0] + h * 0.05), (w, r.z[0] + h * 0.85)], 14);
                k.mat("bottles.terracotta", "paint.terracotta");
                k.lathe(x, y, &[(w * 0.9, r.z[0] + h * 0.85), (w * 0.9, r.z[0] + h)], 14);
            }
        }
    }
}

/// The trap of a sink, a bucket and bottles.
fn cleaning(k: &mut Kit, r: Room, rng: &mut Rng) {
    let (y, h) = (middle(r.y), r.high());
    k.mat("pipe", "plastic.white");
    let p = 0.02f64.min(r.wide() * 0.05);
    let x = middle(r.x);
    let path = [
        v(x, y, r.z[1]),
        v(x, y, r.z[0] + h * 0.5),
        v(x + p * 4.0, y, r.z[0] + h * 0.5),
        v(x + p * 4.0, y, r.z[0] + h * 0.68),
        v(x + p * 4.0, r.y[0], r.z[0] + h * 0.68),
    ];
    k.tube(&bend(&path, p * 1.8), p, 8);
    let wide = (r.wide() * 0.2).min(r.deep() * 0.4).min(0.14);
    k.mat("bucket", "plastic.red");
    let (bx, tall) = (r.x[0] + wide * 1.1, (h * 0.5).min(0.26));
    let z = r.z[0];
    k.lathe(bx, y, &[(wide * 0.74, z), (wide, z + tall), (wide * 0.95, z + tall), (wide * 0.7, z + 0.006)], 20);
    let own = Room { x: [x + p * 6.0, r.x[1]], ..r };
    for x in own.places(0.11, 4).0 {
        let (part, look) = rng.pick(&BOTTLES, BOTTLES[0]);
        k.mat(part, look);
        bottle(k, x, y + r.deep() * rng.f(-0.1, 0.2), z, (own.wide() * 0.12).min(0.045), (h * rng.f(0.4, 0.6)).min(0.3));
    }
}

/// Folded things in piles.
fn piles(k: &mut Kit, r: Room, looks: &[Look], rng: &mut Rng) {
    let (places, step) = r.places(0.32, 8);
    let y = middle(r.y);
    let deep = (r.deep() * 0.8).min(0.38);
    for x in places {
        let mut z = r.z[0];
        let most = r.z[0] + r.high() * rng.f(0.45, 0.82);
        for _ in 0..3 {
            let n = rng.f(1.0, 3.99) as usize;
            let t = 0.034f64.min(r.high() * 0.25);
            if z > r.z[0] && z + t * n as f64 > most {
                break;
            }
            let (part, look) = rng.pick(looks, ("clothes.white", "fabric.white"));
            k.mat_soft(part, look);
            let (w, d) = ((step * 0.84).min(0.33) * rng.f(0.86, 1.0), deep * rng.f(0.9, 1.0));
            let e = t * 0.32;
            let ring = |z: f64, i: f64| rect(mid(x, w - 2.0 * i), mid(y, d - 2.0 * i), z, t * 0.6, 1);
            let mut rings: Vec<Ring> = vec![ring(z, e)];
            for i in 0..n {
                rings.extend([ring(z + t * (i as f64 + 0.5), 0.0), ring(z + t * (i as f64 + 1.0), e)]);
            }
            k.skin(&rings, false);
            z += t * n as f64;
        }
    }
}

/// Clothes on hangers along a rail, and shoes under them when there is room.
pub fn hanging(k: &mut Kit, r: Room) {
    let mut rng = r.seed();
    let (y, rail) = (middle(r.y), r.z[1] - 0.06f64.min(r.high() * 0.08));
    k.mat("rail", "chrome");
    k.tube(&[v(r.x[0], y, rail), v(r.x[1], y, rail)], 0.012f64.min(r.high() * 0.02), 10);
    let half = (r.deep() * 0.42).min(0.23);
    let own = r.less(0.05);
    let mut x = own.x[0];
    for _ in 0..60 {
        x += rng.f(0.055, 0.11);
        if x > own.x[1] {
            break;
        }
        // Gaps where something is worn or in the wash.
        if rng.f(0.0, 1.0) < 0.14 {
            x += 0.09;
            continue;
        }
        let long = ((rail - r.z[0]) * 0.92).min(if rng.f(0.0, 1.0) < 0.3 { rng.f(1.0, 1.2) } else { rng.f(0.66, 0.84) });
        let (top, thick) = (rail - long * 0.07, rng.f(0.014, 0.024));
        k.mat("rail", "chrome");
        k.block(mid(x, 0.004), mid(y, 0.004), [top - 0.004, rail + 0.013f64.min(r.high() * 0.021)], 0.0);
        let (part, look) = rng.pick(&CLOTH, CLOTH[0]);
        k.mat_soft(part, look);
        let ring = |z: f64, s: f64, t: f64| oval(x, y, z, thick * t, half * s, 2.4, 10);
        k.skin(
            &[
                ring(top - long * 0.93, rng.f(0.82, 1.0), 0.9),
                ring(top - long * 0.45, 0.88, 1.0),
                ring(top - long * 0.2, 0.95, 1.1),
                ring(top - long * 0.075, 0.97, 0.9),
                ring(top - long * 0.03, 0.55, 0.8),
                ring(top, 0.2, 0.7),
            ],
            false,
        );
    }
    let (places, step) = own.places(0.26, 6);
    let long = 0.27f64.min(r.deep() * 0.6);
    for (i, x) in places.enumerate().filter(|(i, _)| i % 3 != 1) {
        let (part, look) = CLOTH.get((i * 2 + 5) % CLOTH.len()).copied().unwrap_or(CLOTH[0]);
        k.mat_soft(if i % 2 == 0 { "shoes" } else { part }, if i % 2 == 0 { "leather.brown" } else { look });
        let w = (step * 0.18).min(0.045);
        for s in [-1.0, 1.0] {
            let at = |t: f64, z: f64| v(x + s * w * 1.12, y - long * 0.5 + long * t, r.z[0] + z);
            k.limb(&[(at(0.0, w * 1.0), w * 0.8), (at(0.2, w * 1.05), w), (at(0.75, w * 0.8), w * 1.02), (at(1.0, w * 0.55), w * 0.6)], 8, 0.8);
        }
    }
}

/// Paper, a box and pens.
fn papers(k: &mut Kit, r: Room, rng: &mut Rng) {
    let y = middle(r.y);
    let (w, d) = ((r.wide() * 0.45).min(0.21), (r.deep() * 0.8).min(0.297));
    let z = r.z[0];
    k.mat("papers", "paint.white");
    k.block(mid(r.x[0] + w * 0.55, w), mid(y, d), [z, z + (r.high() * 0.3).min(0.03)], 0.0);
    let (part, look) = rng.pick(&PACKETS, PACKETS[0]);
    k.mat(part, look);
    let box_ = mid(r.x[1] - w * 0.5, w * 0.9);
    k.block(box_, [r.y[0], y], [z, z + (r.high() * 0.45).min(0.06)], 0.0);
    k.mat("pens", "plastic.black");
    for (i, x) in split(box_, 4).0.enumerate() {
        k.block(mid(x, 0.008), [y + 0.01, y + 0.01 + (r.y[1] - y - 0.02).min(0.14)], [z, z + 0.008 + 0.001 * i as f64], 0.0);
    }
}

/// Folders standing one behind the other.
fn folders(k: &mut Kit, r: Room, rng: &mut Rng) {
    let h = (r.high() * 0.86).min(0.24);
    let n = count(r.deep(), 0.035, 2, 16);
    for (i, y) in split(r.y, n).0.enumerate() {
        let (part, look) = if i % 5 == 0 { rng.pick(&PACKETS, PACKETS[0]) } else { ("folders", "paint.warm") };
        k.mat(part, look);
        k.block(r.x, mid(y, r.deep() / n as f64 * rng.f(0.2, 0.7)), [r.z[0], r.z[0] + h * rng.f(0.94, 1.0)], 0.0);
    }
}

fn books(k: &mut Kit, r: Room, rng: &mut Rng) {
    let free = r.high() * 0.92;
    let part = r.x[0] + r.wide() * rng.f(0.35, 0.65);
    standing_books(k, [r.x[0], part], r.y[1], r.deep() * 0.8, r.z[0], free.min(0.3), rng);
    let rest = r.x[1] - part;
    if rest > 0.18 {
        book_pile(k, middle([part, r.x[1]]), middle(r.y), r.z[0], 3, ((rest * 0.7).min(0.26), r.deep() * 0.7), (free * 0.2).min(0.04), rng);
    }
}

/// Bars across an oven or a dishwasher: a frame with wires from front to back.
pub fn wires(k: &mut Kit, x: Span, y: Span, z: f64, each: f64, t: f64) {
    for s in [[y[0], y[0] + t * 1.6], [y[1] - t * 1.6, y[1]]] {
        k.block(x, s, mid(z, t * 1.6), 0.0);
    }
    for s in split(x, count(x[1] - x[0], each, 2, 24)).0 {
        k.block(mid(s, t), y, mid(z, t), 0.0);
    }
}

/// The rack of a dishwasher with plates standing in it or glasses upside down.
pub fn rack(k: &mut Kit, r: Room, plates: bool) {
    let (t, h) = (0.004f64.min(r.high() * 0.05), (r.high() * 0.4).min(0.11));
    k.mat("racks", "plastic.grey");
    wires(k, r.x, r.y, r.z[0] + t, 0.045, t);
    for z in [r.z[0] + h * 0.5, r.z[0] + h] {
        for s in [[r.x[0], r.x[0] + t], [r.x[1] - t, r.x[1]]] {
            k.block(s, r.y, mid(z, t), 0.0);
        }
        for s in [[r.y[0], r.y[0] + t], [r.y[1] - t, r.y[1]]] {
            k.block(r.x, s, mid(z, t), 0.0);
        }
    }
    for (x, y) in r.x.into_iter().flat_map(|x| r.y.map(|y| (x, y))) {
        let to = |a: f64, s: Span| mid(a - (a - middle(s)).signum() * t * 0.5, t);
        k.block(to(x, r.x), to(y, r.y), [r.z[0], r.z[0] + h], 0.0);
    }
    if plates {
        k.mat("crockery", "ceramic");
        let big = (r.high() * 0.44).min(r.wide() * 0.22).min(0.125);
        for (i, y) in split(r.y, count(r.deep(), 0.055, 2, 9)).0.enumerate() {
            for x in split(r.x, 2).0.take(if i % 4 == 3 { 1 } else { 2 }) {
                k.at(&[super::kit::tr(x, y, r.z[0] + 2.0 * t + big), super::kit::rx(82.0)], |k| {
                    k.lathe(0.0, 0.0, &[(big * 0.6, 0.0), (big, 0.012), (big * 0.62, 0.006)], 18);
                });
            }
        }
    } else {
        let h = (r.high() * 0.6).min(0.12);
        k.mat("glasses", "glass");
        for (i, x) in r.places(0.1, 8).0.enumerate() {
            for (j, y) in split(r.y, 3).0.enumerate().filter(|(j, _)| (i + 2 * j) % 5 != 4) {
                let w = (r.wide() * 0.07).min(0.034);
                let z = r.z[0] + 2.0 * t;
                k.lathe(x, y, &[(w, z), (w * lerp(0.7, 0.85, j as f64 * 0.5), z + h)], 10);
            }
        }
    }
}

/// A shelf of a door with bottles, `r.y` from the door to its rail.
pub fn door_bin(k: &mut Kit, r: Room, rng: &mut Rng) {
    let t = 0.006f64.min(r.deep() * 0.1);
    k.mat("liner", "plastic.white");
    k.block(r.x, r.y, [r.z[0], r.z[0] + t], 0.0);
    k.mat("shelves", "glass");
    let rail = (r.high() * 0.3).min(0.08);
    k.block(r.x, [r.y[0], r.y[0] + t], [r.z[0] + t, r.z[0] + rail], 0.0);
    let y = middle(r.y);
    for x in r.less(0.01).places(0.1, 8).0 {
        let (part, look) = rng.pick(&BOTTLES, BOTTLES[0]);
        k.mat(part, look);
        bottle(k, x, y, r.z[0] + t, (r.deep() * 0.36).min(0.04).min(r.wide() * 0.2), (r.high() * rng.f(0.6, 0.9)).min(0.3));
    }
}
