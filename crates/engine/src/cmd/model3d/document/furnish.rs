//! Furniture of a document: where each component stands, alone, along a wall or round a table.

use bidcad_doc::{Category3d, Model3d, Shape3d};
use bidcad_geom::{Bounds2, Polyline, Segment, Vec2, Vec3};
use bidcad_scene::components::SITS;
use serde_json::Value;

use super::super::wallpath::{WallPath, faces};
use super::super::{building, catalogue, plan, xf};
use bidcad_scene::moving;

use super::build::*;
use super::entry::{self, Entry};

impl Site<'_> {
    /// How far its doors and drawers are open, and whether its lamp is on.
    fn opened(&self, e: &Entry, c: &bidcad_scene::components::Component, m: &mut Model3d) -> Made<()> {
        let (open, lit) = (e.get("open").filter(|v| !v.is_null()), num(e, "lit"));
        if open.is_none() && lit.is_none() {
            return Ok(());
        }
        let movers = moving::movers(m, 1.0 / self.st.per_metre);
        let field = if open.is_some() { "open" } else { "lit" };
        let has = |switch: bool| movers.iter().any(|m| m.kind.is_switch() == switch);
        if (open.is_some_and(|v| v.is_number()) && !has(false)) || (open.is_none() && !has(true)) || movers.is_empty() {
            let what = if field == "open" { "opens" } else { "can be switched on" };
            return Err(fault(field, format!("Nothing in a \"{}\" {what}.", c.id), "Leave it out; model3d.components tells what `opens` in each."));
        }
        let each = open.and_then(Value::as_array);
        if let Some(l) = each.filter(|l| l.len() != movers.len()) {
            let names: Vec<&str> = movers.iter().take(24).map(|m| m.name).collect();
            let how = format!("Its parts are {}; one number opens all of them.", names.join(", "));
            return Err(fault(
                "open",
                format!("A list for this \"{}\" has {} numbers, one for each part, not {}.", c.id, movers.len(), l.len()),
                how,
            ));
        }
        let shares: Vec<f64> = movers
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let own = if m.kind.is_switch() { lit } else { open.and_then(Value::as_f64) };
                each.and_then(|l| l.get(i)).and_then(Value::as_f64).or(own).unwrap_or(m.share)
            })
            .collect();
        if shares.iter().any(|v| !(0.0..=1.0).contains(v)) {
            return Err(fault(field, "Doors and drawers of furniture go from 0 (closed) to 1 (open).", "Give a number between 0 and 1."));
        }
        // What cannot be open at the same time is brought together, as by hand.
        moving::keep(m, &movers, &moving::allowed(&movers, &shares));
        Ok(())
    }

    pub(super) fn furniture(&self, e: &Entry, level: Option<&bidcad_doc::Level3d>, floor: f64) -> Made<Vec<Piece>> {
        let id = text(e, "component").ok_or_else(|| {
            fault("component", "Say which component of the library it is.", "For example \"component\": \"sofa\"; model3d.components lists them.")
        })?;
        let c = catalogue::component(id).ok_or_else(|| {
            let mut near = catalogue::similar(id);
            near.extend(super::super::measure::closest(id, bidcad_scene::components::catalogue().iter().map(|c| c.id)).filter(|n| !near.contains(n)));
            let how = if near.is_empty() {
                "model3d.components lists the ones there are.".into()
            } else {
                format!("Perhaps {}; model3d.components lists them all.", near.join(", "))
            };
            fault("component", format!("There is no component \"{id}\" in the library."), how)
        })?;
        let mut params = std::collections::BTreeMap::new();
        if let Some(o) = e.get("params").and_then(Value::as_object) {
            for (k, v) in o {
                if !c.params.iter().any(|(n, _)| n == k) {
                    let names: Vec<&str> = c.params.iter().map(|(n, _)| *n).filter(|n| !catalogue::SIDES.contains(n)).collect();
                    let how = if c.opens() && (k.starts_with("open") || matches!(k.as_str(), "on" | "inside")) {
                        "How far it is open goes in the fields `open` and `lit`.".into()
                    } else if names.is_empty() {
                        "It only has `width`, `depth` and `height`.".into()
                    } else {
                        format!("It has {}.", names.join(", "))
                    };
                    return Err(fault(&format!("params.{k}"), format!("\"{}\" has no number `{k}`.", c.id), how));
                }
                if v.is_null() {
                    continue;
                }
                let v = catalogue::param_value(c, k, v).map_err(|what| {
                    fault(
                        &format!("params.{k}"),
                        format!("`{k}` must be {what}."),
                        format!("model3d.components {{\"search\": \"{}\"}} shows its options.", c.id),
                    )
                })?;
                params.insert(k.clone(), v);
            }
        }
        for (key, short) in [("width", "w"), ("depth", "d"), ("height", "h")] {
            params.extend(num(e, key).map(|v| (short.to_string(), v)));
        }
        let mut m = Model3d::new(c.name, c.category, Shape3d::Component { id: c.id.into(), params });
        super::super::complete(self.s, &mut m);
        self.opened(e, c, &mut m)?;
        let Shape3d::Component { params, .. } = &m.shape else { return Ok(Vec::new()) };
        let size = catalogue::component_size(c.id, params);
        let stand = |at: Vec2, z: f64, facing: f64| {
            let mut n = m.clone();
            n.placement = super::super::upright_at(at.to3(z), (facing - 90.0).to_radians());
            n
        };
        let above = num(e, "above");
        let z = |at: Vec2| {
            floor + above.unwrap_or_else(|| building::usual_height(c.id).map_or_else(|| self.ceiling_over(at, level, floor), |v| self.u(v)))
        };
        let sits = c.id == "person.sitting";
        if let Some(t) = text(e, "around") {
            // Who sits has the place of the chair.
            let chair = if sits { Vec3::new(size.x, self.u(SITS.1), size.z) } else { size };
            let spots = self.around(e, t, chair)?;
            return Ok(spots
                .into_iter()
                .enumerate()
                .map(|(i, (at, facing))| {
                    let mut n = stand(at, z(at), facing);
                    n.info.insert(entry::AROUND.into(), t.to_string());
                    if let Some(g) = num(e, "gap") {
                        n.info.insert(entry::GAP.into(), format!("{:.6}", g / self.st.per_metre));
                    }
                    (Some((i + 1).to_string()), n)
                })
                .collect());
        }
        if let Some(base) = text(e, "on") {
            let (_, b) = (self.find)(base).ok_or_else(|| self.missing("on", base))?;
            if sits {
                let (at, z, facing) = self.seated(e, &b)?;
                return Ok(vec![(None, stand(at, z + above.unwrap_or(0.0), facing))]);
            }
            let (lo, hi) = plan::box_of(&b);
            let facing = self.facing(e, (lo.xy() + hi.xy()) * 0.5)?.unwrap_or(xf::heading(&b.placement).to_degrees() + 90.0);
            let dir = Vec2::from_angle(facing.to_radians());
            let middle = point(e, "center").or_else(|| point(e, "at").map(|p| p + dir * (size.y / 2.0))).unwrap_or((lo.xy() + hi.xy()) * 0.5);
            return Ok(vec![(None, stand(middle - dir * (size.y / 2.0), hi.z + above.unwrap_or(0.0), facing))]);
        }
        if let Some(w) = text(e, "wall") {
            let (at, facing, _) = self.against(e, w, floor, true)?;
            return Ok(vec![(None, stand(at, z(at), facing))]);
        }
        if e.contains_key("along") || e.contains_key("side") {
            return Err(fault("wall", "`along` and `side` are about a wall, and none is named.", "Give the id of the wall in `wall`."));
        }
        if let Some(c) = point(e, "center") {
            let facing = self.facing(e, c)?.unwrap_or(90.0);
            let at = c - Vec2::from_angle(facing.to_radians()) * (size.y / 2.0);
            return Ok(vec![(None, stand(at, z(at), facing))]);
        }
        let at = point(e, "at").ok_or_else(|| {
            fault(
                "at",
                "Say where it goes.",
                "Give `at` (the middle of its back), `center`, `wall` with `along`, `around` a table, or `on` another piece.",
            )
        })?;
        let facing = match self.facing(e, at)? {
            Some(f) => f,
            None => self.nearest_face(at, floor, self.u(0.4)).map_or(90.0, |(_, f)| f),
        };
        Ok(vec![(None, stand(at, z(at), facing))])
    }

    /// Where someone sits on an object: the middle of their back line, the height of their feet and
    /// the way they look. On a seat of the library the knees bend at its front edge, `at` tells
    /// where along a wide one; on anything else they sit on its top.
    fn seated(&self, e: &Entry, base: &Model3d) -> Made<(Vec2, f64, f64)> {
        let ahead = xf::heading(&base.placement).to_degrees() + 90.0;
        let (high, deep) = (self.u(SITS.0), self.u(SITS.1));
        // From the back line to the middle of the hips, around which they turn.
        let hips = self.u(0.24);
        if let (Some(seat), Shape3d::Component { id, params }) = (catalogue::seat(base, self.st.per_metre), &base.shape) {
            let size = catalogue::component_size(id, params);
            let along = point(e, "at").or_else(|| point(e, "center")).and_then(|p| Some(xf::inverse(&base.placement)?.apply(p.to3(0.0)).x));
            let room = (size.x / 2.0 - self.u(0.25)).max(0.0);
            let y = (size.y - deep).max(self.u(-0.15)) + hips;
            let q = base.placement.apply(Vec3::new(along.unwrap_or(0.0).clamp(-room, room), y, 0.0));
            let facing = self.facing(e, q.xy())?.unwrap_or(ahead);
            // Cushions give way, and nobody's feet hang from a chair.
            let lift = if (seat - high).abs() < self.u(0.1) { 0.0 } else { seat - high };
            return Ok((q.xy() - Vec2::from_angle(facing.to_radians()) * hips, q.z + lift, facing));
        }
        let (lo, hi) = plan::box_of(base);
        let middle = (lo.xy() + hi.xy()) * 0.5;
        let given = point(e, "at").or_else(|| point(e, "center"));
        let facing = self.facing(e, given.unwrap_or(middle))?.unwrap_or(ahead);
        let dir = Vec2::from_angle(facing.to_radians());
        let half = (hi.xy() - lo.xy()) * 0.5;
        let front = half.x * dir.x.abs() + half.y * dir.y.abs();
        Ok((given.unwrap_or(middle + dir * (front - deep)), hi.z - high, facing))
    }

    pub(super) fn missing(&self, field: &str, id: &str) -> Fault {
        fault(field, format!("There is no object \"{id}\"."), "Give the id of an entry of this document or of the drawing (model3d.read shows them).")
    }

    /// Height of the ceiling over a point, over the floor.
    pub(super) fn ceiling_over(&self, at: Vec2, level: Option<&bidcad_doc::Level3d>, floor: f64) -> f64 {
        let up = self.st.storey(level);
        let under = |m: &Model3d| match &m.shape {
            Shape3d::Slab { thickness, .. } if m.category == Category3d::Ceiling => {
                let h = m.origin().z - thickness - floor;
                (h > 0.3 * up && h < 1.5 * up && inside(m, at)).then_some(h)
            }
            _ => None,
        };
        super::super::visible(self.s)
            .iter()
            .filter_map(|(_, m)| under(m))
            .min_by(f64::total_cmp)
            .unwrap_or_else(|| self.st.clear(level, self.u(0.015)))
    }

    /// The place on the nearest wall face, and the direction away from the wall.
    pub fn nearest_face(&self, at: Vec2, floor: f64, reach: f64) -> Option<(f64, f64)> {
        let near = Bounds2::new(at, at).expand(reach);
        self.walls(floor)
            .iter()
            .filter(|(_, m)| plan::bounds2(m).intersects(&near))
            .filter_map(|(_, m)| building::against(m, at))
            .filter(|(_, _, d)| *d <= reach)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(_, a, d)| (d, a.to_degrees() + 90.0))
    }

    /// Whether a floor of the level covers a point: there is a room.
    pub(super) fn room_at(&self, at: Vec2, floor: f64) -> Option<Model3d> {
        let of = |m: &Model3d| {
            m.category == Category3d::Floor && matches!(m.shape, Shape3d::Slab { .. }) && (m.origin().z - floor).abs() < self.u(0.3) && inside(m, at)
        };
        super::super::visible(self.s).into_iter().map(|(_, m)| m).find(|m| of(m))
    }

    /// With its back to a wall: the place, the way it looks, and the radius of a round wall there
    /// (below zero on its hollow side, 0 for a straight one). When nothing names the side, it is
    /// the one `within` the building or the other.
    pub(super) fn against(&self, e: &Entry, wall: &str, floor: f64, within: bool) -> Made<(Vec2, f64, f64)> {
        let (_, w) = (self.find)(wall).ok_or_else(|| self.missing("wall", wall))?;
        let Shape3d::Wall { path, closed, thickness, side, .. } = &w.shape else {
            return Err(fault("wall", format!("\"{wall}\" is not a wall."), "Give the id of a wall."));
        };
        let line = WallPath::new(path, *closed);
        let (l, r) = faces(*side, *thickness);
        let world = |v: Vec2| w.placement.apply(v.to3(0.0)).xy();
        let local = point(e, "at").and_then(|p| Some(xf::inverse(&w.placement)?.apply(p.to3(0.0)).xy())).and_then(|p| line.project(p));
        let along = num(e, "along").or(local.as_ref().map(|o| o.offset)).unwrap_or(line.length / 2.0);
        if along < -1e-6 * self.st.per_metre || along > line.length + 1e-6 * self.st.per_metre {
            let m = |v: f64| super::super::measure::round(v / self.st.per_metre, 2);
            return Err(fault(
                "along",
                format!("The wall is {} m long: {} m along it is past its end.", m(line.length), m(along)),
                "Give a distance within the wall.",
            ));
        }
        let (p, dir) = line.at(along.clamp(0.0, line.length)).ok_or_else(|| fault("wall", "That wall has no length.", "Give another wall."))?;
        let beside = |left: bool| world(p + dir.perp() * if left { l + self.u(0.3) } else { r - self.u(0.3) });
        let left = match (text(e, "side"), &local, text(e, "room")) {
            (Some(s), ..) => s == "left",
            (None, Some(o), _) if point(e, "at").is_some() => o.left >= (l + r) / 2.0,
            (.., Some(room)) => {
                let (_, floor_of) = (self.find)(&format!("{room}.floor")).or_else(|| (self.find)(room)).ok_or_else(|| self.missing("room", room))?;
                match (inside(&floor_of, beside(true)), inside(&floor_of, beside(false))) {
                    (true, _) => true,
                    (_, true) => false,
                    _ => {
                        return Err(fault(
                            "room",
                            format!("The wall \"{wall}\" does not touch the room \"{room}\" there."),
                            "Give another wall, or another distance along it.",
                        ));
                    }
                }
            }
            _ => {
                let rooms = [true, false].map(|left| self.room_at(beside(left), floor).is_some());
                let inner = match rooms {
                    [true, false] => true,
                    [false, true] => false,
                    [true, true] => {
                        return Err(fault(
                            "side",
                            format!("There is a room on both sides of the wall \"{wall}\"."),
                            "Say which with `room` (its id) or `side` (left or right, looking along the wall).",
                        ));
                    }
                    // No rooms yet: the inside of the building.
                    _ => match self.building(floor, None) {
                        Some(o) => {
                            let o = Polyline { vertices: o, closed: true };
                            let within = [true, false].map(|left| o.contains(beside(left)));
                            within != [false, true]
                        }
                        None => true,
                    },
                };
                inner == within
            }
        };
        let out = if left { dir.perp() } else { -dir.perp() };
        let q = p + dir.perp() * if left { l } else { r } + out * num(e, "gap").unwrap_or(0.0);
        let normal = world(q + out) - world(q);
        let radius = match line.segment_at(along).and_then(|i| line.segments.get(i)) {
            Some(Segment::Arc { arc, .. }) => arc.center.dist(q) * if (arc.center - q).dot(out) > 0.0 { -1.0 } else { 1.0 },
            _ => 0.0,
        };
        Ok((world(q), normal.angle().to_degrees(), radius))
    }

    /// Places round a table: the back of each chair, and the way it looks.
    pub(super) fn around(&self, e: &Entry, table: &str, chair: Vec3) -> Made<Vec<(Vec2, f64)>> {
        let (_, t) = (self.find)(table).ok_or_else(|| self.missing("around", table))?;
        let (lo, hi) = plan::local_box(&t.shape, 0)
            .ok_or_else(|| fault("around", format!("\"{table}\" has no size to sit around."), "Give the id of a table."))?;
        let n = num(e, "count").map_or(4, |n| n as usize);
        let gap = num(e, "gap").unwrap_or(self.u(0.05));
        let world = |v: Vec2| t.placement.apply(v.to3(0.0)).xy();
        let turn = xf::heading(&t.placement).to_degrees();
        let c = (lo.xy() + hi.xy()) * 0.5;
        let half = (hi.xy() - lo.xy()) * 0.5;
        let back = gap + chair.y;
        if entry::is_round(&t) {
            let r = half.x.max(half.y);
            let fits = (bidcad_geom::TAU * (r + gap) / (chair.x * 1.05)).floor().max(1.0) as usize;
            if n > fits {
                return Err(fault("count", format!("Only {fits} fit around \"{table}\"."), "Give a smaller `count`, or a larger table."));
            }
            return Ok((0..n)
                .map(|i| {
                    let a = bidcad_geom::TAU * i as f64 / n as f64 + std::f64::consts::FRAC_PI_2;
                    (world(c + Vec2::from_angle(a) * (r + back)), turn + a.to_degrees() + 180.0)
                })
                .collect());
        }
        // Along the long sides first; the heads when they are needed.
        let long_y = half.y >= half.x;
        let (long, short) = if long_y { (half.y * 2.0, half.x * 2.0) } else { (half.x * 2.0, half.y * 2.0) };
        let place = chair.x * 1.1;
        let (per_long, per_short) = ((long / place).floor() as usize, (short / place).floor() as usize);
        let most = 2 * per_long + 2 * per_short;
        if n > most {
            return Err(fault("count", format!("Only {most} fit around \"{table}\"."), "Give a smaller `count`, or a larger table."));
        }
        let heads = if n % 2 == 1 { 1.min(per_short) } else { 0 }.max(n.saturating_sub(2 * per_long));
        let heads = if n > 4 && n.is_multiple_of(2) && per_short >= 1 { heads.max(2) } else { heads };
        let sides = n - heads;
        let share = |n: usize| (n.div_ceil(2), n / 2);
        let (a, b) = share(sides);
        let (h1, h2) = share(heads);
        let mut out = Vec::with_capacity(n);
        // `u` runs along the side, `v` out of the table.
        let mut row = |count: usize, u: Vec2, v: Vec2, length: f64, reach: f64| {
            for i in 0..count {
                let at = length * ((i as f64 + 0.5) / count as f64 - 0.5);
                out.push((world(c + u * at + v * (reach + back)), turn + (-v).angle().to_degrees()));
            }
        };
        let (along, across) = if long_y { (Vec2::Y, Vec2::X) } else { (Vec2::X, Vec2::Y) };
        row(a, along, across, long, short / 2.0);
        row(b, along, -across, long, short / 2.0);
        row(h1, across, along, short, long / 2.0);
        row(h2, across, -along, short, long / 2.0);
        Ok(out)
    }
}
