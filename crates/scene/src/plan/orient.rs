//! Which way a piece of furniture faces.
//!
//! Every symbol has a box; its front is one of the four sides. Each side is scored by what is
//! drawn (pillows, a tank, a backrest, door lines near the front edge), by the wall behind it, by
//! the free space in front of it and by where its insertion point is. The best side wins; how
//! far it is ahead is the confidence.

use bidcad_geom::{Bounds2, Vec2, point_in_polygon};

use super::{flatten::Symbol, graph::Rooms, poly, symbols::Shape};
use crate::components;

/// Distances behind and ahead count up to here, metres.
const SIGHT: f64 = 3.0;

/// A symbol seen with its back at y = 0 and its front at y = `d`, x from -w/2 to w/2.
struct Canon {
    w: f64,
    d: f64,
    rings: Vec<(Bounds2, f64, bool)>,
    circles: Vec<(Vec2, f64)>,
    lines: Vec<(Vec2, Vec2)>,
    /// Middle of each arc and its centre.
    arcs: Vec<(Vec2, Vec2, f64)>,
}

/// The four fronts in the symbol's own coordinates.
pub(super) const FRONTS: [Vec2; 4] = [Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0)];

/// Middle of the back edge, width and depth of a box for a front.
pub(super) fn frame(b: &Bounds2, f: Vec2) -> (Vec2, f64, f64) {
    let (w, d) = if f.x.abs() < 0.5 { (b.width(), b.height()) } else { (b.height(), b.width()) };
    (b.center() - f * (d / 2.0), w, d)
}

fn canon(s: &Shape, b: &Bounds2, f: Vec2) -> Canon {
    let (o, w, d) = frame(b, f);
    let x = -f.perp();
    let to = |p: Vec2| Vec2::new((p - o).dot(x), (p - o).dot(f));
    let bx = |b: &Bounds2| Bounds2::new(to(b.min), to(b.max));
    Canon {
        w,
        d,
        rings: s.rings.iter().take(400).map(|r| (bx(&r.b), r.fill(), r.round)).collect(),
        circles: s.circles.iter().take(400).map(|(c, r)| (to(*c), *r)).collect(),
        lines: s.lines.iter().take(1000).map(|(a, b)| (to(*a), to(*b))).collect(),
        arcs: s.arcs.iter().take(200).map(|(c, r, a, w)| (to(Vec2::polar(*c, *r, a + w / 2.0)), to(*c), *w)).collect(),
    }
}

impl Canon {
    /// A strip along the whole back: a backrest, a headboard, a tank.
    fn back_strip(&self, least: f64) -> bool {
        self.rings
            .iter()
            .any(|(b, _, _)| b.width() > least * self.w && b.min.y < 0.09 * self.d.min(1.0) + 0.01 && b.height() < 0.36 * self.d && b.height() < 0.36)
            || self
                .lines
                .iter()
                .any(|(a, b)| (a.x - b.x).abs() > least * self.w && (a.y - b.y).abs() < 0.01 && a.y > 0.05 * self.d && a.y < 0.3 * self.d)
    }
    /// A line across the whole front, close to it: doors and drawer fronts.
    fn front_line(&self) -> bool {
        let at = |y: f64| self.d - y > 0.008 && self.d - y < 0.075;
        self.lines.iter().any(|(a, b)| (a.x - b.x).abs() > 0.88 * self.w && (a.y - b.y).abs() < 0.005 && at(a.y))
            || self.rings.iter().any(|(b, fill, _)| *fill > 0.9 && b.width() > 0.88 * self.w && b.height() < 0.075 && b.max.y > self.d - 0.01)
    }
    /// Margin behind the cushions less the margin in front of them.
    fn cushions(&self) -> f64 {
        let mut u = Bounds2::EMPTY;
        for (b, _, _) in &self.rings {
            let whole = b.width() > 0.93 * self.w && b.height() > 0.93 * self.d;
            if !whole && b.width() > 0.22 * self.w && b.height() > 0.4 * self.d {
                u = u.union(b);
            }
        }
        if u.is_empty() { 0.0 } else { ((u.min.y - (self.d - u.max.y)) / 0.12).clamp(-1.0, 1.0) }
    }
    /// Arcs that bulge towards the back, as a chair's round backrest does.
    fn round_back(&self) -> f64 {
        let mut s: f64 = 0.0;
        for (m, c, w) in &self.arcs {
            if (0.9..=4.4).contains(w) && m.dist(*c) > 0.1 && (m.x - c.x).abs() < 0.3 * m.dist(*c) {
                s = if m.y < c.y && m.y < 0.4 * self.d { s.max(1.0) } else { s };
            }
        }
        s
    }
}

/// What the drawing itself says about this front, for a component.
fn drawn(id: &str, c: &Canon) -> f64 {
    let kind = id.split('.').next().unwrap_or(id);
    match kind {
        "sofa" | "armchair" | "chair" | "bench" | "stool" => {
            (if c.back_strip(0.7) { 0.7 } else { 0.0 }) + 0.7 * c.cushions().max(0.0) + 0.6 * c.round_back()
        }
        "bed" | "crib" | "lounger" => {
            let pillow = |b: &Bounds2| b.width() > 0.25 && b.width() < 1.05 && b.height() > 0.15 && b.height() < 0.66;
            let head = c.rings.iter().filter(|r| pillow(&r.0) && r.0.center().y < 0.3 * c.d).count();
            let foot = c.rings.iter().filter(|r| pillow(&r.0) && r.0.center().y > 0.7 * c.d).count();
            let fold = c.lines.iter().any(|(a, b)| (a.x - b.x).abs() > 0.9 * c.w && a.y > 0.25 * c.d && a.y < 0.48 * c.d);
            (if head > foot { 1.6 } else { 0.0 }) + if fold { 0.3 } else { 0.0 }
        }
        "toilet" | "bidet" | "urinal" => {
            let tank = c.rings.iter().any(|(b, f, r)| !r && *f > 0.8 && b.width() > 0.6 * c.w && b.min.y < 0.03 && b.height() < 0.4 * c.d);
            let bowl = c.rings.iter().find(|(b, f, r)| (*r || *f < 0.9) && b.width() > 0.5 * c.w && b.height() < 0.93 * c.d);
            (if tank { 1.2 } else { 0.0 }) + bowl.map_or(0.0, |(b, _, _)| if b.center().y > 0.53 * c.d { 0.6 } else { 0.0 })
        }
        "basin" | "vanity" | "sink" | "kitchen" | "cabinet" if id != "kitchen.island" && id != "cabinet.wall" => {
            let tap = c.circles.iter().filter(|(_, r)| *r < 0.045).map(|(p, _)| p.y).fold(f64::INFINITY, f64::min);
            let far = c.circles.iter().filter(|(_, r)| *r < 0.045).map(|(p, _)| c.d - p.y).fold(f64::INFINITY, f64::min);
            let bowl = c.rings.iter().find(|(b, _, _)| b.width() < 0.93 * c.w && b.height() > 0.35 * c.d && b.height() < 0.93 * c.d);
            (if tap < far - 0.03 && tap < 0.3 * c.d { 0.7 } else { 0.0 })
                + (if c.front_line() { 0.5 } else { 0.0 })
                + bowl.map_or(0.0, |(b, _, _)| if b.min.y > c.d - b.max.y + 0.03 { 0.4 } else { 0.0 })
        }
        "nightstand" | "wardrobe" | "dresser" | "sideboard" | "bookcase" | "filing" | "refrigerator" | "dishwasher" | "oven" | "range"
        | "console" => {
            if c.front_line() {
                0.8
            } else {
                0.0
            }
        }
        "tv" => {
            let set = c.rings.iter().any(|(b, _, _)| b.width() > 0.3 * c.w && b.height() < 0.14 && b.max.y < 0.45 * c.d && b.width() < 0.98 * c.w);
            (if c.front_line() { 0.6 } else { 0.0 }) + if set { 0.4 } else { 0.0 }
        }
        "desk" => {
            let screen = c.rings.iter().any(|(b, _, _)| b.width() > 0.25 && b.width() < 0.95 * c.w && b.height() < 0.22 && b.max.y < 0.5 * c.d);
            if screen { 0.6 } else { 0.0 }
        }
        "car" => {
            // Mirrors stand out at the windscreen, ahead of the middle.
            let body = c.rings.iter().map(|r| r.0).max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())));
            let mirrors: Vec<f64> = body
                .map(|body| {
                    c.rings
                        .iter()
                        .filter(|(b, _, _)| b.height() < 0.4 && b.width() < 0.4 && (b.max.x > body.max.x + 0.02 || b.min.x < body.min.x - 0.02))
                        .map(|(b, _, _)| b.center().y - body.center().y)
                        .collect()
                })
                .unwrap_or_default();
            let m = if mirrors.is_empty() { 0.0 } else { mirrors.iter().sum::<f64>() / mirrors.len() as f64 };
            // The windscreen narrows forwards and is longer than the rear window.
            let slope: f64 = c
                .lines
                .iter()
                .filter(|(a, b)| (a.y - b.y).abs() > 0.15 && (a.x - b.x).abs() > 0.05 && a.x * b.x > 0.0)
                .map(|(a, b)| {
                    let (near, far) = if a.y < b.y { (a, b) } else { (b, a) };
                    if near.x.abs() > far.x.abs() && near.y > c.d * 0.4 { far.y - near.y } else { 0.0 }
                })
                .fold(0.0, f64::max);
            (if m > 0.05 { 1.2 } else { 0.0 }) + slope.min(0.6)
        }
        _ => 0.0,
    }
}

/// How much the wall behind it matters.
fn wall_weight(id: &str) -> f64 {
    match id.split('.').next().unwrap_or(id) {
        "chair" | "stool" => {
            if id == "chair.lounge" {
                0.2
            } else {
                0.15
            }
        }
        "armchair" => 0.35,
        "lounger" | "car" => 0.1,
        "sofa" => 0.6,
        "bench" => 0.8,
        "desk" => 0.8,
        "bed" => 1.0,
        "table" => 0.2,
        _ => 1.3,
    }
}

/// Whether a component is wider than deep, when that rules sides of a box of this proportion out.
fn proportion(id: &str, long: f64) -> Option<bool> {
    let c = components::find(id)?;
    let (w, d) = (c.default("w")?, c.default("d")?);
    // A single wardrobe or cabinet can be deeper than wide, a long one cannot.
    let free = long < 1.5
        && matches!(
            id,
            "bathtub"
                | "washer"
                | "dryer"
                | "refrigerator"
                | "dishwasher"
                | "cabinet.base"
                | "cabinet.tall"
                | "wardrobe"
                | "basin"
                | "vanity"
                | "table.side"
                | "nightstand"
                | "bookcase"
                | "shelf.steel"
                | "water.heater"
                | "furnace"
        );
    (!free && id != "shower" && w.max(d) > 1.2 * w.min(d)).then_some(w > d)
}

/// The surroundings a symbol is looked at in.
pub(super) struct Scene<'a> {
    pub rooms: &'a Rooms,
    /// Middles of televisions, coffee tables and fireplaces: seats turn to them.
    pub targets: Vec<Vec2>,
    /// The boxes of the things that stand on the floor.
    pub things: Vec<[Vec2; 4]>,
}

impl Scene<'_> {
    /// Distance from `p` along `d` to the next wall.
    pub fn sight(&self, p: Vec2, d: Vec2) -> Option<f64> {
        match self.rooms.at(p).and_then(|i| self.rooms.faces.get(i)) {
            Some(f) => std::iter::once(&f.clear).chain(&f.holes).filter_map(|r| poly::ray(r, p, d)).min_by(f64::total_cmp),
            None => self.rooms.outlines.iter().filter_map(|r| poly::ray(r, p, d)).min_by(f64::total_cmp),
        }
    }
    /// How much of the way into a box is taken, 0 to 1: the half metre before the middle of its side.
    fn taken(&self, c: Vec2, out: Vec2, half_w: f64, half_d: f64) -> f64 {
        let mut n = 0;
        for i in 0..5 {
            for j in 0..3 {
                let p = c + out.perp() * (half_w * 0.4 * f64::from(i - 2)) + out * (half_d + 0.1 + 0.2 * f64::from(j));
                n += i32::from(self.things.iter().any(|q| point_in_polygon(q, p)));
            }
        }
        f64::from(n) / 15.0
    }
    /// Whether the side of a box is shut: a wall or a thing stands at it.
    pub fn shut(&self, c: Vec2, out: Vec2, half_w: f64, half_d: f64) -> bool {
        self.gap(c, out, half_w, half_d) < 0.1 || self.things.iter().any(|q| point_in_polygon(q, c + out * (half_d + 0.06)))
    }
    /// Gap between a box side and the wall it faces: `None` when the wall is far or not parallel.
    fn gap(&self, c: Vec2, out: Vec2, half_w: f64, half_d: f64) -> f64 {
        let side = out.perp() * (half_w * 0.6);
        let d: Vec<f64> = [c + side, c - side].iter().filter_map(|p| self.sight(*p, out)).map(|v| v - half_d).collect();
        match d.as_slice() {
            [a, b] if (a - b).abs() < 0.12 + 0.1 * half_w => (a + b) / 2.0,
            [a, b] => a.min(*b) + 0.3,
            [a] => a + 0.3,
            _ => SIGHT,
        }
    }
}

/// A front with its reasons weighed.
#[derive(Clone, Copy, Debug)]
pub(super) struct Facing {
    pub front: Vec2,
    /// 0.5 a guess between two sides, 1 sure.
    pub sure: f64,
}

/// Choose the front of a symbol, in its own coordinates.
pub(super) fn face(id: &str, y: &Symbol, s: &Shape, b: &Bounds2, scene: &Scene) -> Facing {
    let long = b.width().max(b.height()) / b.width().min(b.height()).max(1e-6);
    let square = long < 1.15;
    let wide = proportion(id, long);
    let ww = wall_weight(id);
    let mut list: Vec<(f64, Vec2, f64)> = Vec::new();
    for f in FRONTS {
        let (back, w, d) = frame(b, f);
        if !square && wide.is_some_and(|wide| wide != (w > d)) {
            continue;
        }
        let c = canon(s, b, f);
        let (mid, front) = (y.place.apply(b.center()), y.place.apply_vec(f).normalized());
        let behind = scene.gap(mid, -front, w / 2.0, d / 2.0);
        let ahead = scene.gap(mid, front, w / 2.0, d / 2.0);
        let touch = match behind {
            g if g < 0.07 => 1.0,
            g if g < 0.16 => 0.85,
            g if g < 0.35 => 0.45,
            g if g < 0.7 => 0.15,
            _ => 0.0,
        };
        let own = drawn(id, &c);
        let mut v = own + ww * touch;
        if ahead < 0.3 && !id.starts_with("table") {
            v -= 0.5 * (0.5 + ww).min(1.2);
        }
        v += 0.1 * ahead.clamp(0.0, SIGHT) / SIGHT;
        // One steps into a shower: its way in is the side where nothing stands.
        if id == "shower" {
            v -= scene.taken(mid, front, w / 2.0, d / 2.0);
        }
        // Libraries put the insertion point in the middle of the back.
        if !y.name.is_empty() && back.dist(Vec2::ZERO) < 0.03 + 0.02 * w {
            v += 0.3;
        }
        if matches!(id.split('.').next(), Some("sofa" | "armchair")) || id == "chair.lounge" {
            let to = scene.targets.iter().map(|t| *t - mid).filter(|t| t.len() < 4.5).map(|t| t.normalized().dot(front)).fold(0.0, f64::max);
            v += 0.35 * to.max(0.0);
        }
        list.push((v, f, own));
    }
    list.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some((v, front, own)) = list.first().copied() else {
        return Facing { front: Vec2::new(0.0, 1.0), sure: 0.5 };
    };
    let ahead = v - list.get(1).map_or(v - 1.0, |x| x.0);
    // A tap or a cistern on the free side: the sheet and the wall do not agree, and a person decides.
    let other = matches!(id.split('.').next(), Some("basin" | "vanity" | "toilet")) && list.iter().any(|x| x.2 > own + 0.6);
    Facing { front, sure: (0.5 + ahead).min(if other { 0.6 } else { 1.0 }) }
}

/// Whether a component looks the same from every side, or from both ends, so that its front says
/// nothing.
pub(super) fn faceless(id: &str) -> bool {
    matches!(
        id,
        "table.dining"
            | "table.round"
            | "table.coffee"
            | "table.side"
            | "rug"
            | "umbrella"
            | "vase"
            | "lamp.floor"
            | "lamp.table"
            | "bin"
            | "pergola"
            | "carport"
            | "bathtub"
            | "bathtub.builtin"
            | "furnace"
            | "water.heater.tank"
            | "kitchen.island"
    ) || matches!(id.split('.').next(), Some("tree" | "plant" | "shrub" | "hedge" | "grass" | "set"))
}
