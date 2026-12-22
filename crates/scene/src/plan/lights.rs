//! Lamps and cameras.

use bidcad_doc::{Category3d, OpeningKind, Shape3d};
use bidcad_geom::{Bounds2, Vec2, Vec3, point_in_polygon};

use super::{
    LayerRole, RoomKind,
    emit::{Made, Place},
    flatten::Sheet,
    furnish::{Item, LampMark, plain},
    graph::{Face, Rooms},
    poly,
    walls::Wall,
};

/// Eye height of an interior view.
const EYE: f64 = 1.6;
/// Least distance of a lamp from a wall, and of a camera.
const LAMP_EDGE: f64 = 0.45;
const CAMERA_EDGE: f64 = 0.35;

/// Lamps on the ceiling from the plan's symbols: blocks on a lighting layer or called lamps, and
/// loose circles on such a layer.
pub(super) fn drawn(s: &Sheet, marks: &[LampMark], ceiling: f64, inside: &dyn Fn(Vec2) -> bool) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    let mut put = |id: &'static str, at: Vec2, along: Vec2, size: f64, src: &[u32]| {
        if out.len() >= 3_000 || out.iter().any(|i: &Item| i.center().dist(at) < 0.08) {
            return;
        }
        let mut i = plain(id, at, along.perp(), 0);
        i.src = src.to_vec();
        i.z = if id == "lamp.wall" { 1.9 } else { ceiling };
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
        let n = ((w.max(d) / 0.8).floor() as usize).clamp(1, 3);
        for k in 0..n {
            let s = (k as f64 - (n as f64 - 1.0) / 2.0) * 0.6;
            put("lamp.pendant", t.center() + along * s, t.front);
        }
        tables.push(t.center());
    }
    let (nx, ny) = (((b.width() / 2.2).round() as usize).clamp(1, 12), ((b.height() / 2.2).round() as usize).clamp(1, 12));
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

fn camera(name: String, at: Vec3, to: Vec3, fov: f64) -> Made {
    let mut m = Made::new(name, Category3d::Generic, Shape3d::Camera { fov, ortho: 0.0, exposure: 0.0 }, at, "cameras");
    m.place = Place::Look { at, to };
    m
}

/// Height above the floor under which an object does not stand in the way of a view.
fn blocks_view(i: &Item) -> bool {
    i.z < 1.7 && !matches!(i.id, "rug") && i.top_height() > 1.35
}

/// One view of a room at eye height: from where the longest open view is, clear of furniture.
pub(super) fn interior(f: &Face, name: &str, items: &[Item]) -> Option<Made> {
    let near: Vec<&Item> = items.iter().filter(|i| f.contains(i.center()) || f.contains(i.at)).collect();
    let b = Bounds2::from_points(f.clear.iter().copied());
    let free = |p: Vec2| {
        f.contains(p)
            && std::iter::once(&f.clear).chain(&f.holes).filter_map(|r| poly::closest(r, p)).all(|q| q.dist(p) >= CAMERA_EDGE)
            && !near.iter().any(|i| i.id != "rug" && (i.covers(p) || poly::closest(&i.outline(), p).is_some_and(|q| q.dist(p) < 0.12)))
    };
    let sight = |p: Vec2, d: Vec2| -> f64 {
        let wall = std::iter::once(&f.clear).chain(&f.holes).filter_map(|r| poly::ray(r, p, d)).fold(f64::INFINITY, f64::min);
        let tall = near.iter().filter(|i| blocks_view(i)).filter_map(|i| poly::ray(&i.outline(), p, d)).fold(f64::INFINITY, f64::min);
        wall.min(tall)
    };
    let mut best: Option<(f64, Vec2, Vec2)> = None;
    let n = 14;
    for i in 0..=n {
        for j in 0..=n {
            let p = Vec2::new(
                b.min.x + CAMERA_EDGE + 0.02 + (b.width() - 2.0 * CAMERA_EDGE - 0.04) * f64::from(i) / f64::from(n),
                b.min.y + CAMERA_EDGE + 0.02 + (b.height() - 2.0 * CAMERA_EDGE - 0.04) * f64::from(j) / f64::from(n),
            );
            if !free(p) {
                continue;
            }
            let rays: Vec<f64> = (0..24).map(|k| sight(p, Vec2::from_angle(f64::from(k) * std::f64::consts::TAU / 24.0)).min(30.0)).collect();
            for k in 0..24usize {
                let at = |o: usize| rays.get((k + o) % 24).copied().unwrap_or(0.0);
                // Straight ahead counts most; what fills the picture on both sides counts too.
                let v = at(0) + 0.5 * (at(1) + at(23)) + 0.25 * (at(2) + at(22));
                let blocked = at(1).min(at(23)) < 1.0;
                if !blocked && best.is_none_or(|b| v > b.0 + 1e-9) {
                    best = Some((v, p, Vec2::from_angle(k as f64 * std::f64::consts::TAU / 24.0)));
                }
            }
        }
    }
    let (_, p, d) = best?;
    Some(camera(format!("Camera {name}"), p.to3(EYE), Vec3::new(d.x, d.y, -0.08), 74f64.to_radians()))
}

/// A view of the building from the side of its entrance, clear of trees.
pub(super) fn exterior(walls: &[Wall], rooms: &Rooms, kinds: &[Option<RoomKind>], items: &[Item], height: f64) -> Option<Made> {
    let outline = rooms.outlines.first()?;
    let b = Bounds2::from_points(outline.iter().copied());
    // The entrance: an outer door, best into a hall or a living room.
    let mut entrance: Option<(f64, Vec2)> = None;
    for (i, w) in walls.iter().enumerate() {
        for o in w.opens.iter().filter(|o| matches!(o.kind, OpeningKind::Door | OpeningKind::DoubleDoor | OpeningKind::GarageDoor)) {
            let s = (o.s0 + o.s1) / 2.0;
            let (l, r) = rooms.beside(i, s);
            let (room, out) = match (l, r) {
                (Some(l), None) => (l, -w.c.tangent(s).perp()),
                (None, Some(r)) => (r, w.c.tangent(s).perp()),
                _ => continue,
            };
            let kind = match kinds.get(room).copied().flatten() {
                Some(RoomKind::Hall) => 2.0,
                Some(RoomKind::Living) => 1.5,
                Some(RoomKind::Garage | RoomKind::Laundry | RoomKind::Plant | RoomKind::Storage) => 0.2,
                _ => 1.0,
            };
            let v = kind + (o.s1 - o.s0);
            if entrance.is_none_or(|e| v > e.0) {
                entrance = Some((v, out));
            }
        }
    }
    let out = entrance.map_or(Vec2::new(0.0, -1.0), |e| e.1);
    let c = b.center();
    let fov = 56f64.to_radians();
    let crowns: Vec<(Vec2, f64)> = items
        .iter()
        .filter(|i| i.id.starts_with("tree") || i.id == "car" || i.id == "carport")
        .map(|i| (i.center(), i.outline()[0].dist(i.outline()[1]) / 2.0))
        .collect();
    let mut best: Option<(f64, Vec2)> = None;
    for a in [32.0f64, -32.0, 24.0, -24.0, 40.0, -40.0, 15.0, -15.0, 48.0, -48.0, 0.0] {
        let d = out.rotate(a.to_radians());
        // Far enough for the whole outline to be in the picture.
        let mut far = 0.0f64;
        for p in outline {
            let v = *p - c;
            let side = v.dot(d.perp()).abs();
            far = far.max(side / (fov * 0.46).tan() + v.dot(d));
        }
        let p = c + d * (far + 0.5);
        let hidden = crowns.iter().filter(|(q, r)| poly::seg_dist(*q, p, c + d * (0.3 * far)) < *r + 0.4).count();
        let v = -(hidden as f64) * 2.0 - (a.abs() - 32.0).abs() / 40.0;
        if !point_in_polygon(outline, p) && best.is_none_or(|b| v > b.0 + 1e-9) {
            best = Some((v, p));
        }
    }
    let (_, p) = best?;
    let to = c - p;
    let at = p.to3(EYE + super::site::GROUND);
    // Look at the middle of the walls: a little up from eye height.
    let up = (height * 0.5 - at.z) / to.len().max(1.0);
    let d = to.normalized();
    Some(camera("Camera exterior".into(), at, Vec3::new(d.x, d.y, up), fov))
}
