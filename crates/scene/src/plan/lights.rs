//! Lamps: those of the plan, a layout for rooms without any, and their power.

use std::collections::BTreeMap;

use bidcad_geom::{Bounds2, Vec2};

use super::{
    LayerRole, RoomKind,
    flatten::Sheet,
    furnish::{Item, LampMark, plain},
    graph::{Face, Rooms},
    poly,
};

/// Least distance of a lamp from a wall.
const LAMP_EDGE: f64 = 0.45;
/// A length that is right at a limit goes over it, whatever the last digit of a calculation says.
const ROUNDING: f64 = 1e-6;

/// Lamps on the ceiling from the plan's symbols: blocks on a lighting layer or called lamps, and
/// loose circles on such a layer.
pub(super) fn drawn(s: &Sheet, marks: &[LampMark], ceiling: &dyn Fn(Vec2) -> f64, inside: &dyn Fn(Vec2) -> bool) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    let mut put = |id: &'static str, at: Vec2, along: Vec2, size: f64, src: &[u32]| {
        if out.len() >= 3_000 || out.iter().any(|i: &Item| i.center().dist(at) < 0.08) {
            return;
        }
        let mut i = plain(id, at, along.perp(), 0);
        i.src = src.to_vec();
        i.z = if id == "lamp.wall" { 1.9 } else { ceiling(at) };
        match id {
            "lamp.linear" => i.w = size.clamp(0.3, 6.0),
            "lamp.ceiling" => (i.w, i.d) = (size.clamp(0.15, 1.2), size.clamp(0.15, 1.2)),
            _ => {}
        }
        if id != "lamp.wall" {
            // The symbol's middle is the lamp's middle.
            i.at = at - i.front * (i.center() - i.at).len();
        }
        out.push(i);
    };
    for m in marks {
        let id = if m.id == "lamp.ceiling" && m.size < 0.22 { "lamp.downlight" } else { m.id };
        put(id, m.at, m.along, m.size, &m.src);
    }
    for (c, r, t) in s.circles.iter().filter(|c| s.role(c.2) == LayerRole::Light && (0.025..=0.6).contains(&c.1) && inside(c.0)) {
        put(if *r < 0.11 { "lamp.downlight" } else { "lamp.ceiling" }, *c, Vec2::X, 2.0 * r, &[t.src]);
    }
    for l in s.loops.iter().filter(|l| s.role(l.tag) == LayerRole::Light) {
        if let Some((c, h, u)) = poly::as_rect(&l.points(), 0.02).filter(|(c, h, _)| h.x.max(h.y) < 2.0 && inside(*c)) {
            let (long, thin) = (h.x.max(h.y) * 2.0, h.x.min(h.y) * 2.0);
            let along = if h.x >= h.y { u } else { u.perp() };
            put(if long > 2.5 * thin { "lamp.linear" } else { "lamp.ceiling" }, c, along, long, &[l.tag.src]);
        }
    }
    out
}

/// A sensible set of lamps for a room without any: an even grid, pendants over the dining table,
/// a linear light in service rooms.
pub(super) fn layout(f: &Face, kind: Option<RoomKind>, items: &[Item], ceiling: f64) -> Vec<Item> {
    let mut out = Vec::new();
    let mut put = |id: &'static str, at: Vec2, front: Vec2| {
        let mut i = plain(id, at, front, 0);
        i.src.clear();
        i.z = ceiling;
        i.at = at - front * (i.center() - i.at).len();
        out.push(i);
    };
    let clear =
        |p: Vec2| f.contains(p) && std::iter::once(&f.clear).chain(&f.holes).filter_map(|r| poly::closest(r, p)).all(|q| q.dist(p) >= LAMP_EDGE);
    let b = Bounds2::from_points(f.clear.iter().copied());
    let across = if b.width() >= b.height() { Vec2::Y } else { Vec2::X };
    if matches!(kind, Some(RoomKind::Garage | RoomKind::Plant | RoomKind::Storage | RoomKind::Laundry)) {
        put("lamp.linear", f.at, across);
        if f.area > 25.0 {
            for s in [-0.25, 0.25] {
                let p = b.center() - across.perp() * (s * b.width().max(b.height()) * 1.2);
                if clear(p) {
                    put("lamp.linear", p, across);
                }
            }
        }
        return out;
    }
    let mut tables: Vec<Vec2> = Vec::new();
    for t in items.iter().filter(|i| matches!(i.id, "table.dining" | "table.round" | "kitchen.island") && f.contains(i.center())) {
        let o = t.outline();
        let (w, d) = (o[0].dist(o[1]), o[1].dist(o[2]));
        let along = if d >= w { t.front } else { t.front.perp() };
        let n = ((w.max(d) / 0.8 + ROUNDING).floor() as usize).clamp(1, 3);
        for k in 0..n {
            let s = (k as f64 - (n as f64 - 1.0) / 2.0) * 0.6;
            put("lamp.pendant", t.center() + along * s, t.front);
        }
        tables.push(t.center());
    }
    let rows = |l: f64| ((l / 2.2 + ROUNDING).round() as usize).clamp(1, 12);
    let (nx, ny) = (rows(b.width()), rows(b.height()));
    let before = tables.len();
    let mut n = 0;
    for i in 0..nx {
        for j in 0..ny {
            let p = b.min + Vec2::new(b.width() * (i as f64 + 0.5) / nx as f64, b.height() * (j as f64 + 0.5) / ny as f64);
            if clear(p) && !tables.iter().any(|t| t.dist(p) < 1.1) && n < 48 {
                put("lamp.downlight", p, Vec2::Y);
                n += 1;
            }
        }
    }
    if n == 0 && before == 0 {
        put("lamp.downlight", f.at, Vec2::Y);
    }
    out
}

/// Light wanted on the floor of a room, lux, and how white it is: 0 warm, 1 neutral.
fn wanted(kind: Option<RoomKind>) -> (f64, f64) {
    match kind {
        Some(RoomKind::Kitchen) => (500.0, 0.8),
        Some(RoomKind::Bathroom) => (450.0, 0.8),
        Some(RoomKind::Study) => (500.0, 0.5),
        Some(RoomKind::Laundry | RoomKind::Plant) => (400.0, 0.9),
        Some(RoomKind::Garage | RoomKind::Storage) => (250.0, 0.9),
        Some(RoomKind::Bedroom) => (300.0, 0.1),
        Some(RoomKind::Hall) => (250.0, 0.2),
        _ => (350.0, 0.15),
    }
}

/// Lumens of one watt of light, and the share of them that reaches the floor, walls helping.
const LUMENS: f64 = 683.0;
const ARRIVES: f64 = 0.65;

/// Give the lamps of each room the power it needs, shared out by their kind, and its colour.
/// Lamps that stand on something or outdoors keep their own.
pub(super) fn tune(rooms: &Rooms, kinds: &[Option<RoomKind>], items: &mut [Item]) {
    let part = |id: &str| match id {
        "lamp.downlight" | "lamp.pendant" => 1.0,
        "lamp.ceiling" | "lamp.linear" => 2.5,
        "lamp.chandelier" => 4.0,
        "lamp.wall" => 0.6,
        _ => 0.0,
    };
    let mut by_room: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, i) in items.iter().enumerate().filter(|(_, i)| part(i.id) > 0.0) {
        if let Some(r) = rooms.at(i.center()) {
            by_room.entry(r).or_default().push(k);
        }
    }
    for (r, lamps) in by_room {
        let kind = kinds.get(r).copied().flatten();
        let Some(f) = rooms.faces.get(r).filter(|_| !kind.is_some_and(RoomKind::outdoors)) else { continue };
        let (lux, white) = wanted(kind);
        let parts: f64 = lamps.iter().filter_map(|k| items.get(*k)).map(|i| part(i.id)).sum();
        // One lamp alone in a large hall does not become a floodlight.
        let each = (lux * f.area / (LUMENS * ARRIVES) / parts.max(1e-6)).clamp(0.4, 8.0);
        for k in lamps {
            if let Some(i) = items.get_mut(k) {
                i.extra = vec![("power", (each * part(i.id) * 10.0).round() / 10.0), ("white", white)];
            }
        }
    }
}
