//! From an entry of a document (in drawing units) to objects.

use crate::order::Arrange as _;
use bidcad_doc::{Category3d, Handle, Model3d, OpeningKind, Profile3d, RoofKind, Shape3d};
use bidcad_geom::{Bounds2, PolyVertex, Polyline, Vec2, region};
use serde_json::{Map, Value, json};

use super::super::wallpath::{WallPath, faces};
use super::super::{building, catalogue, check, fronts, layers3d, lights, openings, plan, services, solids, xf};
use super::entry::{self, Entry, Storeys};
use super::fields::Kind;
use crate::Session;

/// Why an entry could not be made: the field it is about (or nothing), what is wrong and what to
/// do.
#[derive(Debug)]
pub struct Fault {
    pub field: String,
    pub message: String,
    pub suggestion: String,
}

pub fn fault(field: &str, message: impl Into<String>, suggestion: impl Into<String>) -> Fault {
    Fault { field: field.into(), message: message.into(), suggestion: suggestion.into() }
}

pub type Made<T> = Result<T, Fault>;

/// One object of an entry: what comes after the entry's id in its own, and its definition.
pub type Piece = (Option<String>, Model3d);

/// The drawing as the entries see it.
pub struct Site<'a> {
    pub s: &'a Session,
    pub st: Storeys<'a>,
    /// Finds an object by the id of its entry.
    pub find: &'a dyn Fn(&str) -> Option<(Handle, Model3d)>,
}

pub(super) fn num(e: &Entry, key: &str) -> Option<f64> {
    e.get(key).and_then(Value::as_f64)
}
pub(super) fn text<'e>(e: &'e Entry, key: &str) -> Option<&'e str> {
    e.get(key).and_then(Value::as_str).filter(|t| !t.is_empty())
}
pub(super) fn point(e: &Entry, key: &str) -> Option<Vec2> {
    let a = e.get(key)?.as_array()?;
    Some(Vec2::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?))
}
fn outline(v: &Value) -> Option<Vec<PolyVertex>> {
    let one = |p: &Value| {
        Some(PolyVertex::with_bulge(Vec2::new(p.get(0)?.as_f64()?, p.get(1)?.as_f64()?), p.get(2).and_then(Value::as_f64).unwrap_or(0.0)))
    };
    let mut o: Vec<PolyVertex> = v.as_array()?.iter().map(one).collect::<Option<_>>()?;
    // The first point again at the end closes it: once is enough.
    if o.len() > 3 && o.first().zip(o.last()).is_some_and(|(a, b)| a.p.near(b.p, 1e-9)) {
        o.pop();
    }
    Some(o)
}

/// Only the parameters a builder of the commands knows, plus some of our own.
fn pass(e: &Entry, keys: &[&str], more: &[(&str, Value)]) -> Value {
    let mut o: Map<String, Value> = keys.iter().filter_map(|k| Some(((*k).to_string(), e.get(*k).filter(|v| !v.is_null())?.clone()))).collect();
    o.extend(more.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| ((*k).to_string(), v.clone())));
    Value::Object(o)
}

/// The distance from the eaves of a roof up to its underside over the line of the walls.
pub fn roof_seat(kind: RoofKind, angle: f64, overhang: f64, thickness: f64) -> f64 {
    if kind == RoofKind::Flat { -thickness } else { angle.tan() * overhang - thickness / angle.cos().max(1e-6) }
}

impl Site<'_> {
    pub(super) fn u(&self, metres: f64) -> f64 {
        metres * self.st.per_metre
    }

    pub(super) fn built(&self, r: crate::Result<Vec<Model3d>>, hint: &str) -> Made<Model3d> {
        let one = r.map_err(|e| fault("", crate::as_sentence(&e.reprompt_message()), hint))?;
        one.into_iter().next().ok_or_else(|| fault("", "Nothing to make: its points are all the same.", hint))
    }

    /// The level of an entry.
    pub fn level(&self, e: &Entry) -> Made<Option<&bidcad_doc::Level3d>> {
        match text(e, "level") {
            None => Ok(self.st.usual()),
            Some(n) => self.st.named(n).map(Some).ok_or_else(|| {
                let names: Vec<&str> = self.st.levels.iter().map(|l| l.name.as_str()).collect();
                let how = match names.as_slice() {
                    [] => "Describe it in `levels` first: [{\"name\": \"Ground floor\", \"elevation\": 0, \"height\": 3}].".to_string(),
                    n => format!("The levels are {}.", n.join(", ")),
                };
                fault("level", format!("There is no level \"{n}\"."), how)
            }),
        }
    }

    /// The objects of an entry.
    pub fn build(&self, k: &Kind, e: &Entry) -> Made<Vec<Piece>> {
        let level = self.level(e)?;
        let floor = level.map_or(0.0, |l| l.elevation);
        let up = self.st.storey(level);
        let above = num(e, "above");
        let z = floor + above.unwrap_or(0.0);
        let s = self.s;
        let one = |m: Model3d| Ok(vec![(None, m)]);
        let mut list = match k.list {
            "walls" => one(self.wall(e, z, up)?)?,
            "footings" => {
                let deep = num(e, "height").unwrap_or(self.u(0.3));
                let p = pass(
                    e,
                    &["points", "close"],
                    &[("thickness", json!(num(e, "width").unwrap_or(self.u(0.6)))), ("height", json!(deep)), ("elevation", json!(z - deep))],
                );
                let mut m = self.built(self.need(e, "points", 2).map(|()| building::build_wall(s, &p))?, "Give two points or more.")?;
                m.name = "Footing".into();
                m.category = Category3d::Foundation;
                one(m)?
            }
            "rooms" => return self.room(e, level, floor),
            "slabs" => {
                let o = e
                    .get("outline")
                    .and_then(outline)
                    .ok_or_else(|| fault("outline", "A slab needs an `outline`.", "Give three points or more: [[0, 0], [4, 0], [4, 3]]."))?;
                let holes = self.holes(e)?.unwrap_or_default();
                one(slab(o, holes, z, num(e, "thickness").unwrap_or(self.u(0.15)), "Slab", Category3d::Site))?
            }
            "roofs" => one(self.roof(e, level, floor, up)?)?,
            "stairs" => {
                let at = point(e, "at").ok_or_else(|| {
                    fault("at", "A stair needs a point `at`: the left end of its first step.", "Give also the way it climbs with `facing`.")
                })?;
                let climb = match num(e, "height") {
                    Some(h) => h,
                    None => up - above.unwrap_or(0.0),
                };
                if climb <= 0.0 {
                    return Err(fault(
                        "height",
                        "The stair has nothing to climb: it starts at the next level.",
                        "Give its `height`, or another `above`.",
                    ));
                }
                let turn = self.facing(e, at)?.unwrap_or(90.0) - 90.0;
                let steps = num(e, "steps").unwrap_or_else(|| (climb / self.u(0.178)).ceil().max(2.0));
                let p = pass(
                    e,
                    &["kind", "width", "railing"],
                    &[
                        ("at", json!([at.x, at.y, z])),
                        ("height", json!(climb)),
                        ("steps", json!(steps)),
                        ("run", json!(num(e, "run").unwrap_or(steps * self.u(0.28)))),
                        ("rotation", json!(turn)),
                    ],
                );
                one(self.built(building::build_stair(s, &p), "Check its height and its number of steps.")?)?
            }
            "railings" => {
                self.need(e, "points", 2)?;
                let p = pass(e, &["glass"], &[("points", self.path(e, floor, 0.0)), ("height", json!(num(e, "height").unwrap_or(self.u(1.0))))]);
                one(self.built(building::build_railing(s, &p), "Give two points or more.")?)?
            }
            "columns" => {
                let at = point(e, "at")
                    .ok_or_else(|| fault("at", "A column needs a point `at`: the middle of its foot.", "For example \"at\": [2, 3]."))?;
                let w = num(e, "width").unwrap_or(self.u(0.3));
                let p = pass(
                    e,
                    &["depth", "diameter", "rotation"],
                    &[("at", json!([at.x, at.y, z])), ("height", json!(num(e, "height").unwrap_or(up - above.unwrap_or(0.0)))), ("width", json!(w))],
                );
                one(self.built(building::build_column(s, &p), "Check its size.")?)?
            }
            "beams" => {
                let ends = |key: &str| {
                    self.lifted(e, key, floor, up).ok_or_else(|| {
                        fault(key, format!("A beam needs both ends: `{key}` is missing."), "For example \"from\": [0, 0], \"to\": [4, 0].")
                    })
                };
                let p = pass(
                    e,
                    &[],
                    &[
                        ("from", ends("from")?),
                        ("to", ends("to")?),
                        ("width", json!(num(e, "width").unwrap_or(self.u(0.2)))),
                        ("height", json!(num(e, "height").unwrap_or(self.u(0.4)))),
                    ],
                );
                one(self.built(building::build_beam(s, &p), "Give two different points.")?)?
            }
            "furniture" => self.furniture(e, level, floor)?,
            "services" => one(self.service(e, floor, up)?)?,
            "lights" if text(e, "component").is_some() => {
                let mut e = e.clone();
                // The height of its point is where it hangs or stands.
                if let Some(h) = e.get("at").and_then(|v| v.get(2)).and_then(Value::as_f64) {
                    e.insert("above".into(), json!(h));
                }
                self.furniture(&e, level, floor)?
            }
            "lights" => {
                let clear = self.st.clear(level, self.u(0.015));
                let at = self
                    .lifted(e, "at", floor, clear - self.u(0.05))
                    .ok_or_else(|| fault("at", "A light needs a point `at`.", "For example \"at\": [2, 3, 2.5]."))?;
                let p = pass(
                    e,
                    &["kind", "power", "temperature", "lightColor", "width", "depth", "angle", "blend"],
                    &[("at", at), ("target", self.lifted(e, "target", floor, 0.0).unwrap_or(Value::Null))],
                );
                one(self.built(lights::build_light(s, &p), "Check its numbers.")?)?
            }
            "buildings" => {
                self.need(e, "outline", 3)?;
                let flat = |h: &Vec<PolyVertex>| h.iter().map(|v| json!([v.p.x, v.p.y, v.bulge])).collect::<Value>();
                let holes = self.holes(e)?.unwrap_or_default().iter().map(flat).collect::<Value>();
                let p = pass(e, &fronts::KEYS, &[("elevation", json!(z)), ("holes", holes)]);
                one(self.built(fronts::build_building(s, &p), "Look at its outline, its storeys and its insets.")?)?
            }
            "texts" => {
                let (at, facing, round) = match text(e, "wall") {
                    Some(w) => self.against(e, w, floor, false)?,
                    None if e.contains_key("along") || e.contains_key("side") => {
                        return Err(fault("wall", "`along` and `side` are about a wall, and none is named.", "Give the id of the wall in `wall`."));
                    }
                    None => {
                        let at = point(e, "at").ok_or_else(|| {
                            let how = "For example \"wall\": \"south\", \"along\": 2, \"above\": 3; or \"at\": [2, 0, 3].";
                            fault("at", "Say where the text goes: on a `wall`, or `at` a point, its foot.", how)
                        })?;
                        (at, self.facing(e, at)?.unwrap_or(270.0), 0.0)
                    }
                };
                let high = e.get("at").and_then(|v| v.get(2)).and_then(Value::as_f64).map_or(z, |h| floor + h);
                let p = pass(
                    e,
                    &["text", "font", "bold", "italic", "depth", "spacing", "align"],
                    &[
                        ("at", json!([at.x, at.y, high])),
                        ("height", json!(num(e, "height").unwrap_or(self.u(0.3)))),
                        // Read from the south it runs along +X.
                        ("rotation", json!(facing - 270.0)),
                        ("radius", json!(num(e, "radius").unwrap_or(round))),
                    ],
                );
                one(self.built(solids::build_text(s, &p), "Give what it says as `text`, and look at its sizes.")?)?
            }
            "cameras" => {
                let eye = self
                    .lifted(e, "from", floor, self.u(1.6))
                    .ok_or_else(|| fault("from", "A camera needs a point `from` where it stands.", "Give also `to`, the point it looks at."))?;
                let level_with = eye.get(2).and_then(Value::as_f64).unwrap_or(0.0) - floor;
                let to = self
                    .lifted(e, "to", floor, level_with)
                    .ok_or_else(|| fault("to", "A camera needs a point `to` it looks at.", "For example \"to\": [3, 4]."))?;
                // One of the three ways to say how wide it sees.
                let lens = if num(e, "fov").is_some() { "fov" } else { "lens" };
                let p = pass(e, &[lens, "ortho", "exposure"], &[("from", eye), ("to", to)]);
                let mut list = one(self.built(lights::build_camera(s, &p), "It must look at a point away from it.")?)?;
                if e.contains_key("grade") || e.contains_key("look") {
                    let g = super::super::grade::of_entry(e).map_err(|m| fault("look", m, "Use one of these names, or none."))?;
                    list.iter_mut().for_each(|(_, m)| m.set_grade(Some(&g)));
                }
                list
            }
            _ => return Err(fault("", "This kind of entry cannot be made here.", "")),
        };
        for (_, m) in &mut list {
            self.dress(k, e, m)?;
        }
        Ok(list)
    }

    /// Name, category, materials and information of an object.
    fn dress(&self, k: &Kind, e: &Entry, m: &mut Model3d) -> Made<()> {
        let (name, category, material) = entry::usual(k, e);
        if !matches!(m.shape, Shape3d::Component { .. } | Shape3d::Run { .. }) {
            m.name = name.into();
            m.category = category;
        }
        if let Some(n) = text(e, "name") {
            m.name = n.into();
        }
        if let Some(c) = text(e, "category") {
            m.category = catalogue::category(c).ok_or_else(|| {
                let names: Vec<String> = catalogue::CATEGORIES.iter().map(|c| catalogue::category_name(*c)).collect();
                fault("category", format!("There is no category \"{c}\"."), format!("Use one of: {}.", names.join(", ")))
            })?;
        }
        m.material = match e.get("material").and_then(Value::as_str) {
            Some(t) => t.into(),
            None if matches!(m.shape, Shape3d::Component { .. }) => String::new(),
            None => material.into(),
        };
        let texts = |key: &str| -> Vec<(String, String)> {
            let Some(o) = e.get(key).and_then(Value::as_object) else { return Vec::new() };
            o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
        };
        for (part, material) in texts("parts") {
            if !catalogue::material_known(self.s.doc().map_err(|e| fault("", e.to_string(), ""))?, &material) {
                return Err(fault(
                    &format!("parts.{part}"),
                    format!("There is no material \"{material}\"."),
                    "model3d.materials lists them; `materials` makes new ones.",
                ));
            }
            m.parts.insert(part, material);
        }
        m.info.extend(texts("info").into_iter().filter(|(k, _)| !entry::reserved(k)));
        Ok(())
    }

    pub(super) fn need(&self, e: &Entry, key: &str, least: usize) -> Made<()> {
        let n = e.get(key).and_then(Value::as_array).map_or(0, Vec::len);
        if n >= least {
            return Ok(());
        }
        Err(fault(
            key,
            format!("`{key}` needs at least {least} points: there {}.", if n == 1 { "is 1".into() } else { format!("are {n}") }),
            "Write them as [[0, 0], [5, 0]].",
        ))
    }

    /// A point with its height over the floor turned into an elevation.
    pub(super) fn lifted(&self, e: &Entry, key: &str, floor: f64, usual: f64) -> Option<Value> {
        let p = point(e, key)?;
        let h = e.get(key).and_then(|v| v.get(2)).and_then(Value::as_f64).unwrap_or(usual);
        Some(json!([p.x, p.y, floor + h]))
    }

    pub(super) fn path(&self, e: &Entry, floor: f64, usual: f64) -> Value {
        let list = e.get("points").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        json!(list.iter().map(|p| json!([p.get(0), p.get(1), floor + p.get(2).and_then(Value::as_f64).unwrap_or(usual)])).collect::<Vec<_>>())
    }

    /// Degrees; a point is faced from `at`.
    pub(super) fn facing(&self, e: &Entry, at: Vec2) -> Made<Option<f64>> {
        match e.get("facing") {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(n)) => Ok(n.as_f64()),
            Some(_) => match point(e, "facing").map(|p| p - at).filter(|d| d.len() > 1e-9) {
                Some(d) => Ok(Some(d.angle().to_degrees())),
                None => Err(fault("facing", "It cannot face the point it stands on.", "Give a point away from it, or degrees.")),
            },
        }
    }

    // ---------- walls ----------

    fn wall(&self, e: &Entry, z: f64, up: f64) -> Made<Model3d> {
        self.need(e, "points", 2)?;
        let height = num(e, "height").unwrap_or(up - num(e, "above").unwrap_or(0.0));
        if height <= 0.0 {
            return Err(fault("height", "The wall has no height left under the next level.", "Give its `height`, or another `above`."));
        }
        let p = pass(
            e,
            &["points", "close", "side"],
            &[("thickness", json!(num(e, "thickness").unwrap_or(self.u(0.15)))), ("height", json!(height)), ("elevation", json!(z))],
        );
        let mut m = self.built(building::build_wall(self.s, &p), "Give two different points or more.")?;
        let list = self.openings(e, &m)?;
        if let Shape3d::Wall { openings, .. } = &mut m.shape {
            *openings = list;
        }
        Ok(m)
    }

    /// The openings of a wall. The ones of the document come first; one of the drawing stays
    /// unless a new one without a mark takes its place.
    fn openings(&self, e: &Entry, wall: &Model3d) -> Made<Vec<bidcad_doc::Opening3d>> {
        // Each with whether it has no mark, and where it is in the document.
        let mut out: Vec<(bidcad_doc::Opening3d, bool, String)> = Vec::new();
        for old in [false, true] {
            for (list, usual) in [("doors", OpeningKind::Door), ("windows", OpeningKind::Window), ("openings", OpeningKind::Hole)] {
                let entries = e.get(list).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                for (i, x) in entries.iter().enumerate().filter(|(_, x)| x.is_object() && x.get(super::OLD).is_some() == old) {
                    let at = x.get(super::AT).and_then(Value::as_str).map_or_else(|| format!("{list}[{i}]"), str::to_string);
                    let Some(x) = x.as_object() else { continue };
                    let mut p = x.clone();
                    if let Some(id) = p.remove("id") {
                        p.insert("mark".into(), id);
                    }
                    if ["at", "middle", "offset"].iter().all(|k| p.get(*k).is_none_or(Value::is_null)) {
                        return Err(fault(
                            &at,
                            "Say where it goes in the wall.",
                            "Give `middle` (distance along the wall to its middle), `offset` or a point `at`.",
                        ));
                    }
                    let o = openings::opening_for("", self.s, wall, &Value::Object(p), usual).map_err(|e| {
                        fault(
                            &at,
                            crate::as_sentence(&e.reprompt_message()),
                            "Check its place and its size: a wall must be longer and higher than what it holds.",
                        )
                    })?;
                    let over = |a: &bidcad_doc::Opening3d| a.offset < o.offset + o.width - 1e-9 && o.offset < a.offset + a.width - 1e-9;
                    if old && out.iter().any(|(a, nameless, _)| *nameless && over(a)) {
                        continue;
                    }
                    if let Some((a, _, place)) = out.iter().find(|(a, ..)| over(a) && a.sill < o.sill + o.height && o.sill < a.sill + a.height) {
                        // The new one is at fault, and the one the wall already had is what it meets.
                        let (at, other) = if old { (place, &o) } else { (&at, a) };
                        let other =
                            if other.mark.is_empty() { format!("another {}", check::opening_name(other)) } else { format!("\"{}\"", other.mark) };
                        return Err(fault(
                            at,
                            format!("It would overlap {other} of the same wall."),
                            "Move one of them along the wall, make them narrower, or put the old one in `remove`.",
                        ));
                    }
                    let end = WallPath::new(path_of(wall), closed(wall)).length;
                    if o.offset < -1e-6 * self.st.per_metre || o.offset + o.width > end + 1e-6 * self.st.per_metre {
                        let u = |v: f64| super::super::measure::round(v / self.st.per_metre, 2);
                        return Err(fault(
                            &at,
                            format!(
                                "It goes past the end of the wall: the wall is {} m long, and it would go from {} m to {} m.",
                                u(end),
                                u(o.offset),
                                u(o.offset + o.width)
                            ),
                            "Move it along the wall, or make it narrower.",
                        ));
                    }
                    let nameless = o.mark.is_empty();
                    out.push((o, nameless, at));
                }
            }
        }
        let mut list: Vec<_> = out.into_iter().map(|(o, ..)| o).collect();
        list.arrange_by(|a, b| a.offset.total_cmp(&b.offset));
        Ok(list)
    }

    // ---------- rooms ----------

    /// Walls that stand through a height, as the lines of their faces or of their middle, wall by
    /// wall, and the thickest of them.
    fn lines(&self, z: f64, middle: bool) -> (Vec<Vec<Vec<Vec2>>>, f64) {
        let mut out = Vec::new();
        let mut thickest: f64 = 0.0;
        for (_, m) in self.walls(z) {
            let Shape3d::Wall { path, closed, thickness, side, .. } = &m.shape else { continue };
            thickest = thickest.max(*thickness);
            let shapes = if middle {
                let (l, r) = faces(*side, *thickness);
                let line = Polyline { vertices: path.clone(), closed: *closed };
                let axis = if l + r == 0.0 { Some(path.clone()) } else { crate::cmd::modify::offset_polyline(&line, (l + r) / 2.0) };
                let at = |v: &PolyVertex| PolyVertex::with_bulge(m.placement.apply(v.p.to3(0.0)).xy(), v.bulge);
                vec![(axis.unwrap_or_else(|| path.clone()).iter().map(at).collect::<Vec<_>>(), *closed)]
            } else {
                plan::outlines(&m)
            };
            let mut own: Vec<Vec<Vec2>> = Vec::new();
            for (vertices, closed) in shapes {
                let l = Polyline { vertices, closed };
                let b = l.bounds();
                let mut pts = l.tessellate(((b.width() + b.height()) * 5e-4).max(1e-9));
                if let (true, Some(f)) = (closed, pts.first().copied()) {
                    pts.push(f);
                }
                // Both faces of a wall that closes on itself belong together.
                if let Some((a, b)) = own.first().and_then(|l| l.first().copied()).zip(pts.first().copied()) {
                    own.push(vec![a, b]);
                }
                own.push(pts);
            }
            out.push(own);
        }
        (out, thickest)
    }

    /// The walls that can be seen standing just over a floor.
    pub fn walls(&self, z: f64) -> Vec<(Handle, Model3d)> {
        let knee = z + self.u(0.3);
        let stands = |m: &Model3d| {
            let (lo, hi) = plan::box_of(m);
            matches!(m.shape, Shape3d::Wall { .. })
                && m.category != Category3d::Foundation
                && plan::upright(&m.placement)
                && lo.z < knee
                && hi.z > knee
        };
        super::super::visible(self.s).into_iter().filter(|(_, m)| stands(m)).collect()
    }

    /// The room around a point: the free outline between the faces of its walls, and the outline
    /// along their middle, which a floor fills so that it goes on under the doors.
    pub fn room_around(&self, at: Vec2, z: f64) -> Option<(Vec<Vec2>, Vec<Vec2>)> {
        let (sides, thickest) = self.lines(z, false);
        let sides = sides.concat();
        let free = region::enclosing_loop_gap(&sides, at, building::tolerance(&sides), thickest)?;
        let axes = self.lines(z, true).0.concat();
        let whole = region::enclosing_loop_gap(&axes, at, building::tolerance(&axes), thickest);
        let covers = |o: &[Vec2]| free.iter().all(|p| bidcad_geom::point_in_polygon(o, *p) || on_edge(o, *p, thickest * 0.6));
        let whole = whole.filter(|w| {
            covers(w) && Bounds2::from_points(w.iter().copied()).width() <= Bounds2::from_points(free.iter().copied()).width() + 2.5 * thickest
        });
        Some((whole.unwrap_or_else(|| free.clone()), free))
    }

    /// The outline round the walls of a level that join: round the building at a point, or round
    /// the largest one.
    pub(super) fn building(&self, z: f64, at: Option<Vec2>) -> Option<Vec<PolyVertex>> {
        let (sides, thickest) = self.lines(z, false);
        // Garden walls and other buildings are groups of their own.
        let boxes: Vec<Bounds2> = sides.iter().map(|w| Bounds2::from_points(w.iter().flatten().copied()).expand(thickest / 2.0)).collect();
        let touch = |i: usize, j: usize| -> bool {
            let (Some(a), Some(b), Some(x), Some(y)) = (sides.get(i), sides.get(j), boxes.get(i), boxes.get(j)) else { return false };
            let near = |l: &[Vec<Vec2>], m: &[Vec<Vec2>]| l.iter().flatten().any(|p| m.iter().any(|r| on_edge(r, *p, thickest)));
            x.intersects(y) && (near(a, b) || near(b, a))
        };
        let mut group = vec![usize::MAX; sides.len()];
        let mut found: Vec<Vec<PolyVertex>> = Vec::new();
        for first in 0..sides.len() {
            if group.get(first) != Some(&usize::MAX) {
                continue;
            }
            let mut stack = vec![first];
            let mut lines = Vec::new();
            while let Some(i) = stack.pop() {
                match group.get_mut(i) {
                    Some(g) if *g == usize::MAX => *g = first,
                    _ => continue,
                }
                lines.extend(sides.get(i).into_iter().flatten().cloned());
                stack.extend((0..sides.len()).filter(|j| group.get(*j) == Some(&usize::MAX) && touch(i, *j)));
            }
            found.extend(region::outline(&lines, building::tolerance(&lines), thickest).map(|o| building::corners_only(&o)));
        }
        let area = |o: &Vec<PolyVertex>| bidcad_geom::shoelace(&o.iter().map(|v| v.p).collect::<Vec<_>>()).abs();
        let holds = |o: &Vec<PolyVertex>| at.is_none_or(|p| Polyline { vertices: o.clone(), closed: true }.contains(p));
        found.into_iter().filter(holds).max_by(|a, b| area(a).total_cmp(&area(b)))
    }

    fn holes(&self, e: &Entry) -> Made<Option<Vec<Vec<PolyVertex>>>> {
        let Some(list) = e.get("holes").and_then(Value::as_array) else { return Ok(None) };
        let mut out = Vec::with_capacity(list.len());
        for (i, h) in list.iter().enumerate() {
            match h.as_str() {
                Some(id) => {
                    let m = (self.find)(id).filter(|(_, m)| matches!(m.shape, Shape3d::Stair { .. })).map(|(_, m)| m);
                    let m = m.ok_or_else(|| {
                        fault(&format!("holes[{i}]"), format!("There is no stair \"{id}\"."), "Give the id of a stair, or an outline.")
                    })?;
                    out.extend(plan::outlines(&m).into_iter().map(|(v, _)| v));
                }
                None => out.extend(outline(h)),
            }
        }
        Ok(Some(out))
    }

    /// Stairs that climb through a height inside an outline, as holes.
    fn wells(&self, inside: &[PolyVertex], z: f64) -> Vec<Vec<PolyVertex>> {
        let round = Polyline { vertices: inside.to_vec(), closed: true };
        let edge = self.u(0.02);
        super::super::visible(self.s)
            .into_iter()
            .filter(|(_, m)| matches!(m.shape, Shape3d::Stair { .. }))
            .filter(|(_, m)| {
                let (lo, hi) = plan::box_of(m);
                lo.z < z - edge && hi.z > z - self.u(0.4)
            })
            .flat_map(|(_, m)| plan::outlines(&m).into_iter().map(|(v, _)| v))
            .filter(|v| {
                let pts = Polyline { vertices: v.clone(), closed: true }.tessellate(self.u(0.05));
                !pts.is_empty() && pts.iter().all(|p| round.contains(*p))
            })
            .collect()
    }

    fn room(&self, e: &Entry, level: Option<&bidcad_doc::Level3d>, floor: f64) -> Made<Vec<Piece>> {
        let mut area = None;
        let own = e.get("outline").and_then(outline);
        let whole = match (&own, point(e, "at")) {
            (None, Some(at)) => {
                let (whole, free) = self.room_around(at, floor).ok_or_else(|| {
                    fault(
                        "at",
                        "No walls join all round this point on its level.",
                        "Move the point inside a room, close the gaps between the walls, or give an `outline`.",
                    )
                })?;
                area = Some(bidcad_geom::shoelace(&free).abs() / (self.st.per_metre * self.st.per_metre));
                Some(building::corners_only(&whole))
            }
            _ => own,
        };
        let parts: Vec<(&str, Option<&Entry>)> = ["floor", "ceiling"]
            .into_iter()
            .filter(|k| e.get(*k).is_none_or(|v| v.as_bool() != Some(false)))
            .map(|k| (k, e.get(k).and_then(Value::as_object)))
            .collect();
        if parts.is_empty() {
            return Err(fault(
                "",
                "This room has neither floor nor ceiling, so there is nothing to make.",
                "Leave out `floor` or `ceiling` to get the usual ones.",
            ));
        }
        let name = text(e, "name").unwrap_or_default();
        let empty = Entry::new();
        let mut out = Vec::new();
        for (part, given) in parts {
            let x = given.unwrap_or(&empty);
            let o = x.get("outline").and_then(outline).or_else(|| whole.clone());
            let o = o.ok_or_else(|| fault("at", "Say where the room is.", "Give a point `at` inside its walls, or an `outline`."))?;
            let ceiling = part == "ceiling";
            let t = num(x, "thickness").unwrap_or(self.u(if ceiling { 0.015 } else { 0.2 }));
            let top = if ceiling {
                floor + num(x, "height").unwrap_or_else(|| self.st.clear(level, t)) + t
            } else {
                floor + num(x, "above").unwrap_or(0.0)
            };
            let holes = match (self.holes(x)?, self.holes(e)?) {
                (Some(h), _) | (None, Some(h)) => h,
                (None, None) => self.wells(&o, if ceiling { top - t } else { top }),
            };
            let (title, category, usual) =
                if ceiling { ("Ceiling", Category3d::Ceiling, "paint.white") } else { ("Floor", Category3d::Floor, "floor.oak") };
            let title = if name.is_empty() { title.to_string() } else { format!("{title} {name}") };
            let mut m = slab(o, holes, top, t, &title, category);
            m.material = text(x, "material").unwrap_or(usual).to_string();
            if !name.is_empty() {
                m.info.insert("room".into(), name.into());
            }
            if let Some(a) = area {
                m.info.insert(entry::AREA.into(), format!("{a:.2} m2"));
            }
            out.push((Some(part.to_string()), m));
        }
        Ok(out)
    }

    fn roof(&self, e: &Entry, level: Option<&bidcad_doc::Level3d>, floor: f64, up: f64) -> Made<Model3d> {
        let o = match e.get("outline").and_then(outline) {
            Some(o) => o,
            None => self.building(floor, point(e, "over")).ok_or_else(|| {
                let of = level.map(|l| format!(" of \"{}\"", l.name)).unwrap_or_default();
                fault(
                    "outline",
                    format!("The walls{of} do not enclose a building to cover."),
                    "Give the `outline` of the roof, or its `level`, or close the walls.",
                )
            })?,
        };
        let kind: RoofKind = e.get("kind").and_then(|k| serde_json::from_value(k.clone()).ok()).unwrap_or(RoofKind::Gable);
        let flat = kind == RoofKind::Flat;
        let angle = num(e, "angle").unwrap_or(30.0);
        let over = num(e, "overhang").unwrap_or(if flat { 0.0 } else { self.u(0.5) });
        let t = num(e, "thickness").unwrap_or(self.u(0.2));
        let top = floor + num(e, "above").unwrap_or(up);
        let z = top - roof_seat(kind, angle.to_radians(), over, t);
        let p = pass(
            e,
            &["ridge"],
            &[
                ("outline", json!(o.iter().map(|v| json!([v.p.x, v.p.y, v.bulge])).collect::<Vec<_>>())),
                ("kind", json!(kind)),
                ("angle", json!(angle)),
                ("overhang", json!(over)),
                ("thickness", json!(t)),
                ("elevation", json!(z)),
            ],
        );
        let m = self.built(building::build_roof(self.s, &p), "Check its outline and its slope.")?;
        Ok(m)
    }

    fn service(&self, e: &Entry, floor: f64, up: f64) -> Made<Model3d> {
        self.need(e, "points", 2)?;
        let system = text(e, "system");
        // The system says what it is when the kind does not.
        let kind = text(e, "kind").unwrap_or(match system {
            Some("supplyAir" | "returnAir" | "exhaustAir") => "duct",
            Some("electrical" | "data") => "cable",
            _ => "pipe",
        });
        let p = pass(e, &["system", "diameter", "width", "height", "corner"], &[("points", self.path(e, floor, up - self.u(0.3)))]);
        let r = match kind {
            "duct" => services::build_duct(self.s, &p),
            "cable" => services::build_cable(self.s, &p),
            _ => services::build_pipe(self.s, &p),
        };
        r.map_err(|e| {
            let m = crate::as_sentence(&e.reprompt_message());
            let of_system = m.contains("`system`");
            fault(
                if of_system { "system" } else { "" },
                m,
                if of_system { "The `kind` and the `system` must belong together." } else { "Check its points and its size." },
            )
        })
        .and_then(|l| l.into_iter().next().ok_or_else(|| fault("points", "Its points are all the same.", "Give two different points.")))
    }
}

pub(super) fn path_of(m: &Model3d) -> &[PolyVertex] {
    match &m.shape {
        Shape3d::Wall { path, .. } => path,
        _ => &[],
    }
}
pub(super) fn closed(m: &Model3d) -> bool {
    matches!(m.shape, Shape3d::Wall { closed: true, .. })
}

pub(super) fn on_edge(o: &[Vec2], p: Vec2, reach: f64) -> bool {
    let n = o.len();
    (0..n).filter_map(|i| Some((*o.get(i)?, *o.get((i + 1) % n)?))).any(|(a, b)| {
        let d = b - a;
        let t = ((p - a).dot(d) / d.dot(d).max(1e-300)).clamp(0.0, 1.0);
        p.dist(a + d * t) <= reach
    })
}

/// Whether a flat object covers a point (its holes do not).
pub fn inside(m: &Model3d, p: Vec2) -> bool {
    plan::bounds2(m).contains(p)
        && plan::outlines(m).into_iter().filter(|(v, _)| Polyline { vertices: v.clone(), closed: true }.contains(p)).count() % 2 == 1
}

pub(super) fn slab(outer: Vec<PolyVertex>, holes: Vec<Vec<PolyVertex>>, top: f64, thickness: f64, name: &str, category: Category3d) -> Model3d {
    let (profile, c) = building::about_middle(&Profile3d { outer, holes });
    let mut m = Model3d::new(name, category, Shape3d::Slab { profile, thickness });
    m.placement = xf::translate(c.to3(top));
    m
}

/// The layer an object goes to when nobody says another.
pub fn layer(e: &Entry, m: &Model3d) -> String {
    text(e, "layer").map_or_else(|| layers3d::of(m).to_string(), str::to_string)
}
