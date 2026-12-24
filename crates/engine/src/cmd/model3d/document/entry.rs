//! Objects of the drawing as entries of a document, in drawing units. An entry is only used when
//! making it again gives the same object; anything else is kept as a whole definition.

use crate::order::Arrange as _;
use bidcad_doc::{Category3d, Drawing, GRADE_INFO, Handle, Level3d, Model3d, OpeningKind, RoofKind, Shape3d, WallSide};
use bidcad_geom::{PolyVertex, Vec2, Vec3};
use serde_json::{Map, Value, json};

use super::super::{building, catalogue, layers3d, lights, openings, plan, xf};
use super::fields::{self, Kind};

pub type Entry = Map<String, Value>;

/// `info` entries that belong to the program: they are not shown as information of the object.
pub const ID: &str = "id";
/// The entry an object of several was made by.
pub const OF: &str = "of";
/// The table chairs were put around.
pub const AROUND: &str = "around";
/// The free area of a room.
pub const AREA: &str = "area";
/// The space left to that table, in metres, when it was given.
pub const GAP: &str = "aroundGap";
const OWN: [&str; 8] = [ID, OF, AROUND, GAP, AREA, super::super::from_plan::FROM, "distance", GRADE_INFO];

pub fn reserved(key: &str) -> bool {
    OWN.contains(&key)
}

/// Levels of a drawing and usual heights.
pub struct Storeys<'a> {
    pub levels: &'a [Level3d],
    pub per_metre: f64,
}

impl Storeys<'_> {
    pub fn named(&self, name: &str) -> Option<&Level3d> {
        self.levels.iter().find(|l| l.name.eq_ignore_ascii_case(name.trim()))
    }
    /// Where entries without a level go.
    pub fn usual(&self) -> Option<&Level3d> {
        self.levels.iter().min_by(|a, b| a.elevation.abs().total_cmp(&b.elevation.abs()))
    }
    /// The level a height belongs to.
    pub fn at(&self, z: f64) -> Option<&Level3d> {
        self.levels.iter().rfind(|l| l.elevation <= z + 1e-3 * self.per_metre).or(self.levels.first())
    }
    pub fn next(&self, l: Option<&Level3d>) -> Option<&Level3d> {
        let l = l?;
        self.levels.iter().find(|n| n.elevation > l.elevation + 0.5 * self.per_metre)
    }
    /// From the floor of a level to the next floor, or to the top of the walls of the last one.
    pub fn storey(&self, l: Option<&Level3d>) -> f64 {
        let usual = 2.7 * self.per_metre;
        let Some(l) = l else { return usual };
        match self.next(Some(l)) {
            Some(n) => n.elevation - l.elevation,
            None if l.height > 0.0 => l.height,
            None => usual,
        }
    }
    /// From the floor to the ceiling: what the floor above leaves.
    pub fn clear(&self, l: Option<&Level3d>, ceiling: f64) -> f64 {
        let (Some(l), up) = (l, self.storey(l)) else { return self.storey(l) - ceiling };
        match self.next(Some(l)) {
            Some(_) => (up - 0.25 * self.per_metre).max(up * 0.6).min(if l.height > 0.0 { l.height } else { up }),
            None => up - ceiling,
        }
    }
}

/// Name, category and material of an object nobody described further.
pub fn usual(k: &Kind, e: &Entry) -> (&'static str, Category3d, &'static str) {
    use Category3d as C;
    match k.list {
        "walls" => ("Wall", C::Wall, "plaster"),
        "footings" => ("Footing", C::Foundation, "concrete"),
        "slabs" => ("Slab", C::Site, "concrete"),
        "roofs" if e.get("kind").and_then(Value::as_str) == Some("flat") => ("Roof", C::Roof, "roof.membrane"),
        "roofs" => ("Roof", C::Roof, "roof.clay"),
        "stairs" => ("Stair", C::Stair, "wood.oak"),
        "railings" => ("Railing", C::Railing, ""),
        "columns" => ("Column", C::Structure, "concrete"),
        "beams" => ("Beam", C::Structure, "concrete"),
        "lights" => ("Lamp", C::Lighting, ""),
        "cameras" => ("Camera", C::Generic, ""),
        "texts" => ("Text", C::Generic, ""),
        "buildings" if e.get("front").and_then(Value::as_str) == Some("curtain") => ("Building", C::Generic, "lacquer.dark"),
        "buildings" => ("Building", C::Generic, "concrete"),
        "services" => match e.get("kind").and_then(Value::as_str) {
            Some("duct") => ("Duct", C::SupplyAir, ""),
            Some("cable") => ("Cable", C::Electrical, ""),
            _ => ("Pipe", C::ColdWater, ""),
        },
        _ => ("", C::Generic, ""),
    }
}

/// Upright and in its own size, not mirrored.
fn plain(m: &Model3d) -> bool {
    let [x, y, z, _] = xf::axes(&m.placement);
    plan::upright(&m.placement) && xf::det(&m.placement) > 0.0 && [x, y, z].iter().all(|v| (v.len() - 1.0).abs() < 1e-9)
}

fn vertices(m: &Model3d, vs: &[PolyVertex]) -> Value {
    json!(
        vs.iter()
            .map(|v| {
                let p = m.placement.apply(v.p.to3(0.0));
                json!([p.x, p.y, v.bulge])
            })
            .collect::<Vec<_>>()
    )
}

/// World outlines of a flat object, as vertices.
pub fn world(m: &Model3d) -> (Value, Vec<Value>) {
    let mut all = plan::outlines(m).into_iter().map(|(v, _)| json!(v.iter().map(|v| json!([v.p.x, v.p.y, v.bulge])).collect::<Vec<_>>()));
    let outer = all.next().unwrap_or(Value::Null);
    (outer, all.collect())
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol + 1e-9 * a.abs().max(b.abs())
}

/// The kind of entry an object belongs to; `None`: only a whole definition describes it.
pub fn kind_of(m: &Model3d) -> Option<&'static Kind> {
    use Category3d as C;
    Some(match &m.shape {
        Shape3d::Wall { .. } if m.category == C::Foundation => &fields::FOOTINGS,
        Shape3d::Wall { .. } => &fields::WALLS,
        // One with an id of its own was described as a slab.
        Shape3d::Slab { .. } if matches!(m.category, C::Floor | C::Ceiling) && (m.info.contains_key(OF) || !m.info.contains_key(ID)) => {
            &fields::ROOMS
        }
        Shape3d::Slab { .. } => &fields::SLABS,
        Shape3d::Roof { .. } => &fields::ROOFS,
        Shape3d::Stair { .. } => &fields::STAIRS,
        Shape3d::Railing { .. } => &fields::RAILINGS,
        Shape3d::Run { .. } => &fields::SERVICES,
        Shape3d::Component { .. } => &fields::FURNITURE,
        Shape3d::Light { .. } => &fields::LIGHTS,
        Shape3d::Camera { .. } => &fields::CAMERAS,
        Shape3d::Text { .. } => &fields::TEXTS,
        Shape3d::Building { .. } => &fields::BUILDINGS,
        Shape3d::Cylinder { .. } if m.category == C::Structure => &fields::COLUMNS,
        Shape3d::Box { size } if m.category == C::Structure => {
            if size.z >= size.x.max(size.y) {
                &fields::COLUMNS
            } else {
                &fields::BEAMS
            }
        }
        _ => return None,
    })
}

/// Doors, windows or holes: the list an opening is written in.
pub fn opening_list(k: OpeningKind) -> &'static str {
    use OpeningKind as K;
    match k {
        K::Hole => "openings",
        k if k.is_window() => "windows",
        _ => "doors",
    }
}

fn round_table(id: &str) -> bool {
    matches!(id, "table.round")
}

/// Whether chairs go around it in a circle.
pub fn is_round(m: &Model3d) -> bool {
    matches!(&m.shape, Shape3d::Component { id, .. } if round_table(id))
}

/// An object as an entry of its kind (rooms: of the part it is), or `None` when no entry can say
/// it.
pub fn entry_of(d: &Drawing, h: Handle, id: &str, m: &Model3d, st: &Storeys) -> Option<(&'static Kind, Entry)> {
    let k = kind_of(m)?;
    if !plain(m) && !matches!(m.shape, Shape3d::Light { .. } | Shape3d::Camera { .. } | Shape3d::Box { .. }) {
        return None;
    }
    let tol = 1e-6 * st.per_metre;
    let o = m.origin();
    let mut e = Entry::new();
    let mut put = |key: &str, v: Value| {
        e.insert(key.into(), v);
    };
    // The height its level is chosen by, and its usual height over that floor.
    let mut z = o.z;
    let floor = |z: f64| st.at(z).map_or(0.0, |l| l.elevation);
    let heading = xf::heading(&m.placement).to_degrees();
    let facing = |h: f64| {
        let a = (h + 90.0).rem_euclid(360.0);
        if (a - 360.0).abs() < 1e-7 { 0.0 } else { a }
    };
    let mut usual_above = 0.0;
    let mut own_height = true;
    match &m.shape {
        Shape3d::Wall { path, closed, thickness, height, side, openings: list } if m.category == Category3d::Foundation => {
            if *side != WallSide::Center || !list.is_empty() {
                return None;
            }
            put("points", vertices(m, path));
            put("width", json!(thickness));
            put("height", json!(height));
            if *closed {
                put("close", json!(true));
            }
            z += height;
        }
        Shape3d::Wall { path, closed, thickness, height, side, openings: list } => {
            put("points", vertices(m, path));
            put("thickness", json!(thickness));
            put("height", json!(height));
            if *closed {
                put("close", json!(true));
            }
            if *side != WallSide::Center {
                put("side", json!(side));
            }
            let mut sorted: Vec<_> = list.iter().collect();
            sorted.arrange_by(|a, b| a.offset.total_cmp(&b.offset));
            for name in ["doors", "windows", "openings"] {
                let of: Vec<Value> = sorted.iter().filter(|x| opening_list(x.kind) == name).map(|x| Value::Object(opening_entry(x))).collect();
                if !of.is_empty() {
                    put(name, json!(of));
                }
            }
        }
        Shape3d::Slab { thickness, .. } => {
            let (outline, holes) = world(m);
            put("outline", outline);
            if !holes.is_empty() {
                put("holes", json!(holes));
            }
            put("thickness", json!(thickness));
            if m.category == Category3d::Ceiling {
                own_height = false;
                put("height", json!(o.z - thickness - floor(o.z - thickness)));
                z = o.z - thickness;
            }
        }
        Shape3d::Roof { outline, kind, angle, overhang, thickness, ridge } => {
            put("kind", json!(kind));
            put("outline", vertices(m, outline));
            if *kind != RoofKind::Flat {
                put("angle", json!(angle.to_degrees()));
                put("ridge", json!(ridge.to_degrees() + heading));
            }
            put("overhang", json!(overhang));
            put("thickness", json!(thickness));
            // It hangs from the top of the walls: the level is the one with those walls.
            let seat = super::build::roof_seat(*kind, *angle, *overhang, *thickness);
            z = o.z + seat;
            let l = st.levels.iter().rfind(|l| l.elevation < z - 0.5 * st.per_metre).or(st.levels.first());
            if let Some(l) = l {
                put("level", json!(l.name));
            }
            let base = l.map_or(0.0, |l| l.elevation);
            if !near(z - base, st.storey(l), tol) {
                put("above", json!(z - base));
            }
            own_height = false;
        }
        Shape3d::Stair { kind, width, height, run, steps, railing } => {
            put("kind", json!(kind));
            put("at", json!([o.x, o.y]));
            put("facing", json!(facing(heading)));
            put("width", json!(width));
            put("height", json!(height));
            put("run", json!(run));
            put("steps", json!(steps));
            if !railing {
                put("railing", json!(false));
            }
        }
        Shape3d::Railing { path, height, glass } => {
            put("points", heights(m, path, floor(z)));
            put("height", json!(height));
            if *glass {
                put("glass", json!(true));
            }
            own_height = false;
        }
        Shape3d::Cylinder { radius, top_radius, height } => {
            if radius != top_radius {
                return None;
            }
            put("at", json!([o.x, o.y]));
            put("diameter", json!(radius * 2.0));
            put("height", json!(height));
        }
        Shape3d::Box { size } if k.list == "columns" => {
            let c = m.placement.apply(Vec3::new(size.x / 2.0, size.y / 2.0, 0.0));
            put("at", json!([c.x, c.y]));
            put("width", json!(size.x));
            if !near(size.x, size.y, tol) {
                put("depth", json!(size.y));
            }
            put("height", json!(size.z));
            if heading.abs() > 1e-9 {
                put("rotation", json!(heading));
            }
        }
        Shape3d::Box { size } => {
            let (a, b) = (m.placement.apply(Vec3::new(0.0, size.y / 2.0, size.z)), m.placement.apply(Vec3::new(size.x, size.y / 2.0, size.z)));
            z = a.z.min(b.z) - 0.5 * st.per_metre;
            let f = floor(z);
            put("from", json!([a.x, a.y, a.z - f]));
            put("to", json!([b.x, b.y, b.z - f]));
            put("width", json!(size.y));
            put("height", json!(size.z));
            own_height = false;
        }
        Shape3d::Run { path, size, corner } => {
            let (kind, bend) = match m.category {
                Category3d::ColdWater | Category3d::HotWater | Category3d::Drainage | Category3d::Vent | Category3d::Gas => ("pipe", 1.5),
                Category3d::SupplyAir | Category3d::ReturnAir | Category3d::ExhaustAir => ("duct", 0.0),
                Category3d::Electrical | Category3d::Data => ("cable", 2.0),
                _ => return None,
            };
            put("kind", json!(kind));
            put("system", json!(m.category));
            put("points", heights(m, path, floor(z)));
            if size.y > 0.0 {
                if kind != "duct" {
                    return None;
                }
                put("width", json!(size.x));
                put("height", json!(size.y));
            } else {
                put("diameter", json!(size.x));
            }
            let usual = if size.y > 0.0 { 0.0 } else { size.x * bend };
            if !near(*corner, usual, tol) {
                put("corner", json!(corner));
            }
            own_height = false;
        }
        Shape3d::Component { id, params } => {
            put("component", json!(id));
            put("at", json!([o.x, o.y]));
            put("facing", json!(facing(heading)));
            let c = catalogue::component(id)?;
            let mut other = Map::new();
            let kept = |k: &str| c.opens() && (k == "on" || k == "inside" || k.starts_with("open"));
            if params.keys().any(|k| k.len() > 4 && k.starts_with("open") && kept(k)) {
                let shares: Vec<f64> = bidcad_scene::moving::movers(m, 1.0 / st.per_metre).iter().map(|m| m.share).collect();
                put("open", json!(shares));
            } else if c.opens() {
                for (key, long) in [("open", "open"), ("on", "lit")] {
                    params.get(key).into_iter().for_each(|v| put(long, json!(v)));
                }
            }
            for (key, v) in params.iter().filter(|(k, _)| !kept(k)) {
                let long = match key.as_str() {
                    "w" => "width",
                    "d" => "depth",
                    "h" => "height",
                    _ => "",
                };
                let listed = c.default(key).map(|v| if bidcad_scene::components::Component::is_length(key) { v * st.per_metre } else { v });
                if listed.is_some_and(|l| near(l, *v, tol)) {
                    continue;
                }
                if long.is_empty() {
                    other.insert(key.clone(), json!(v));
                } else {
                    put(long, json!(v));
                }
            }
            if !other.is_empty() {
                put("params", Value::Object(other));
            }
            // What hangs is always written with its height: the ceiling over it may change.
            usual_above = building::usual_height(id).map_or(f64::NAN, |v| v * st.per_metre);
            // On a table of an upper floor it is still over the floor of that level.
            z = o.z - if usual_above.is_nan() { 0.5 * st.per_metre } else { 0.0 };
        }
        Shape3d::Building { rule: b } => {
            put("outline", vertices(m, &b.profile.outer));
            if !b.profile.holes.is_empty() {
                put("holes", json!(b.profile.holes.iter().map(|h| vertices(m, h)).collect::<Vec<_>>()));
            }
            match b.tiers.as_slice() {
                [t] if t.inset == 0.0 && t.outline.is_none() && t.front.is_none() => put("floors", json!(t.floors)),
                tiers => {
                    let tier = |t: &bidcad_doc::Tier3d| {
                        let mut o = Entry::new();
                        o.insert("floors".into(), json!(t.floors));
                        if t.inset != 0.0 {
                            o.insert("inset".into(), json!(t.inset));
                        }
                        o.extend(t.outline.as_ref().map(|v| ("outline".to_string(), vertices(m, v))));
                        o.extend(t.front.map(|f| ("front".to_string(), json!(f))));
                        Value::Object(o)
                    };
                    put("tiers", tiers.iter().map(tier).collect());
                }
            }
            for (key, v) in [("floorHeight", b.floor_height), ("groundHeight", b.ground_height), ("parapet", b.parapet)] {
                put(key, json!(v));
            }
            for (key, v) in [("bay", b.bay), ("windowWidth", b.window_width), ("windowHeight", b.window_height), ("sill", b.sill)] {
                if v > 0.0 {
                    put(key, json!(v));
                }
            }
            put("front", json!(b.front));
            put("ground", json!(b.ground));
            put("bands", json!(b.bands));
            put("plant", json!(b.plant));
            put("lit", json!(b.lit));
            put("awnings", json!(b.awnings));
            if !b.names.is_empty() {
                put("names", json!(b.names));
            }
            put("seed", json!(b.seed));
            if b.age > 0.0 {
                put("age", json!(b.age));
            }
            if b.simple {
                put("simple", json!(true));
            }
            if !b.blind.is_empty() {
                put("blind", json!(b.blind.iter().map(|p| m.placement.apply(p.to3(0.0))).map(|p| json!([p.x, p.y])).collect::<Vec<_>>()));
            }
        }
        Shape3d::Text { text, font, bold, italic, height, depth, spacing, align, radius } => {
            put("text", json!(text));
            put("at", json!([o.x, o.y]));
            put("facing", json!(facing(heading)));
            put("height", json!(height));
            put("depth", json!(depth));
            if !font.is_empty() {
                put("font", json!(font));
            }
            for (key, on) in [("bold", bold), ("italic", italic)] {
                if *on {
                    put(key, json!(true));
                }
            }
            if *spacing != 1.0 {
                put("spacing", json!(spacing));
            }
            if *align != bidcad_doc::TextAlign3d::Center {
                put("align", json!(align));
            }
            if *radius != 0.0 {
                put("radius", json!(radius));
            }
        }
        Shape3d::Light { kind, power, color, size, angle, blend } => {
            z = o.z - 0.05 * st.per_metre;
            let f = floor(z);
            put("kind", json!(kind));
            put("at", json!([o.x, o.y, o.z - f]));
            let [_, _, back, _] = xf::axes(&m.placement);
            if back.xy().len() > 1e-9 {
                let t = o - back.normalized() * (2.0 * st.per_metre);
                put("target", json!([t.x, t.y, t.z - f]));
            }
            put("power", json!(power));
            let named = [2700.0, 3000.0, 3500.0, 4000.0, 5000.0, 6500.0];
            match named.iter().find(|t| lights::warm(**t).iter().zip(color).all(|(a, b)| (a - b).abs() < 1e-6)) {
                Some(t) => put("temperature", json!(t)),
                None => put("lightColor", json!(color)),
            }
            use bidcad_doc::LightKind as L;
            put("width", json!(size.x));
            if *kind == L::Area {
                put("depth", json!(size.y));
            }
            if *kind == L::Spot || *kind == L::Sun {
                put("angle", json!(angle.to_degrees()));
                put("blend", json!(blend));
            }
            own_height = false;
        }
        Shape3d::Camera { fov, ortho, exposure } => {
            z = o.z - 0.05 * st.per_metre;
            let f = floor(z);
            put("from", json!([o.x, o.y, o.z - f]));
            let away = m.info.get("distance").and_then(|t| t.parse::<f64>().ok()).filter(|d| *d > 0.0 && d.is_finite()).unwrap_or(3.0 * st.per_metre);
            let [_, _, back, _] = xf::axes(&m.placement);
            let t = o - back.normalized() * away;
            put("to", json!([t.x, t.y, t.z - f]));
            put("lens", json!(lights::lens_of(*fov)));
            if *ortho > 0.0 {
                put("ortho", json!(ortho));
            }
            if (*exposure - 1.0).abs() > 1e-9 {
                put("exposure", json!(exposure));
            }
            if d.scene3d.camera.eq_ignore_ascii_case(&h.hex()) {
                put("active", json!(true));
            }
            if let Some(g) = m.grade() {
                put("grade", json!(g));
            }
            own_height = false;
        }
        _ => return None,
    }
    if own_height {
        let above = z - floor(z);
        if !near(above, usual_above, tol) {
            // `NaN` (it hangs) is never near.
            let above = if usual_above.is_nan() { o.z - floor(z) } else { above };
            e.insert("above".into(), json!(above));
        }
    }
    if let (Some(l), false) = (st.at(z), e.contains_key("level")) {
        e.insert("level".into(), json!(l.name));
    }
    common(d, h, id, m, k, &mut e);
    Some((k, e))
}

/// A room from its floor and its ceiling.
pub fn room_entry(id: &str, floor: Option<&Model3d>, ceiling: Option<&Model3d>, st: &Storeys) -> Option<Entry> {
    let first = floor.or(ceiling)?;
    let tol = 1e-6 * st.per_metre;
    let thick = |m: &Model3d| match &m.shape {
        Shape3d::Slab { thickness, .. } => *thickness,
        _ => 0.0,
    };
    let under = |m: &Model3d| m.origin().z - thick(m);
    let level = st.at(floor.map_or_else(|| under(first), |f| f.origin().z));
    let base = level.map_or(0.0, |l| l.elevation);
    let mut e = Entry::new();
    let mut put = |key: &str, v: Value| {
        e.insert(key.into(), v);
    };
    put(ID, json!(id));
    if let Some(n) = first.info.get("room").filter(|n| !n.is_empty()) {
        put("name", json!(n));
    }
    if let Some(l) = level {
        put("level", json!(l.name));
    }
    let (outline, holes) = world(first);
    let part = |m: &Model3d| {
        let mut p = Entry::new();
        p.insert("material".into(), json!(m.material));
        p.insert("thickness".into(), json!(thick(m)));
        let (o, h) = world(m);
        if !same_points(&o, &outline, tol) {
            p.insert("outline".into(), o);
        }
        if !same_points(&json!(h), &json!(holes), tol) {
            p.insert("holes".into(), json!(h));
        }
        p
    };
    let floor = floor.map(|m| {
        let mut p = part(m);
        if !near(m.origin().z, base, tol) {
            p.insert("above".into(), json!(m.origin().z - base));
        }
        p
    });
    let ceiling = ceiling.map(|m| {
        let mut p = part(m);
        p.insert("height".into(), json!(under(m) - base));
        p
    });
    put("floor", floor.map_or(json!(false), Value::Object));
    put("ceiling", ceiling.map_or(json!(false), Value::Object));
    put("outline", outline);
    put("holes", json!(holes));
    Some(e)
}

fn same_points(a: &Value, b: &Value, tol: f64) -> bool {
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_points(a, b, tol)),
        _ => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => near(a, b, tol),
            _ => a == b,
        },
    }
}

/// Several of the same around a table, from one of them.
pub fn around_entry(d: &Drawing, h: Handle, id: &str, m: &Model3d, count: usize, st: &Storeys) -> Option<Entry> {
    let (_, mut e) = entry_of(d, h, id, m, st)?;
    for key in ["at", "facing"] {
        e.remove(key);
    }
    e.insert("around".into(), json!(m.info.get(AROUND)?));
    e.insert("count".into(), json!(count));
    if let Some(g) = m.info.get(GAP).and_then(|g| g.parse::<f64>().ok()).filter(|g| g.is_finite()) {
        e.insert("gap".into(), json!(g * st.per_metre));
    }
    Some(e)
}

/// A path with heights over a floor.
fn heights(m: &Model3d, path: &[Vec3], floor: f64) -> Value {
    json!(
        path.iter()
            .map(|p| {
                let q = m.placement.apply(*p);
                [q.x, q.y, q.z - floor]
            })
            .collect::<Vec<_>>()
    )
}

fn opening_entry(o: &bidcad_doc::Opening3d) -> Entry {
    let mut v = openings::opening_json(o).as_object().cloned().unwrap_or_default();
    let mark = v.remove("mark");
    if !o.mark.is_empty()
        && let Some(m) = mark
    {
        v.insert("id".into(), m);
    }
    if let Some(each) = v.remove("each") {
        v.insert("open".into(), each);
    }
    for (key, idle) in [("open", json!(0.0)), ("panels", json!(0)), ("sill", json!(0.0)), ("hinge", json!("start")), ("swing", json!("left"))] {
        if v.get(key) == Some(&idle) {
            v.remove(key);
        }
    }
    if matches!(o.kind, OpeningKind::Hole) {
        v.remove("kind");
    }
    v
}

/// What every object has: its id, name, layer, colour, materials and information.
fn common(d: &Drawing, h: Handle, id: &str, m: &Model3d, k: &Kind, e: &mut Entry) {
    let (name, category, material) = usual(k, e);
    let made = match &m.shape {
        Shape3d::Component { id, .. } => catalogue::component(id).map(|c| (c.name, c.category)),
        _ => None,
    };
    let (name, category) = made.unwrap_or((name, category));
    e.insert(ID.into(), json!(id));
    if m.name != name && !m.name.is_empty() {
        e.insert("name".into(), json!(m.name));
    }
    // The system of a pipe says its category.
    if m.category != category && k.list != "services" {
        e.insert("category".into(), json!(catalogue::category_name(m.category)));
    }
    if m.material != material && !(m.material.is_empty() && k.list == "furniture") {
        e.insert("material".into(), json!(m.material));
    }
    if !m.parts.is_empty() {
        e.insert("parts".into(), json!(m.parts));
    }
    let info: Map<String, Value> = m.info.iter().filter(|(k, _)| !reserved(k)).map(|(k, v)| (k.clone(), json!(v))).collect();
    if !info.is_empty() {
        e.insert("info".into(), Value::Object(info));
    }
    let Some(x) = d.entity(h) else { return };
    if !x.common.layer.eq_ignore_ascii_case(layers3d::of(m)) {
        e.insert("layer".into(), json!(x.common.layer));
    }
    if x.common.color != bidcad_color::Color::ByLayer {
        e.insert("color".into(), color_json(x.common.color));
    }
}

pub fn color_json(c: bidcad_color::Color) -> Value {
    match c {
        bidcad_color::Color::True(bidcad_color::Rgb(r, g, b)) => json!(format!("#{r:02x}{g:02x}{b:02x}")),
        c => json!(c.to_aci()),
    }
}

// ---------- comparing ----------

/// What an object is, apart from how its definition is laid out: texts, and numbers in the world.
fn signature(m: &Model3d) -> (String, Vec<f64>) {
    let info: Vec<_> = m.info.iter().filter(|(k, _)| !reserved(k) || *k == GRADE_INFO).collect();
    let mut words = format!("{}|{:?}|{}|{}|{:?}|{info:?}", m.shape.type_name(), m.category, m.name, m.material.to_ascii_lowercase(), m.parts);
    let mut n: Vec<f64> = Vec::new();
    let path = |vs: &[PolyVertex], n: &mut Vec<f64>| {
        for v in vs {
            let p = m.placement.apply(v.p.to3(0.0));
            n.extend([p.x, p.y, p.z, v.bulge]);
        }
    };
    let matrix = |n: &mut Vec<f64>| n.extend(xf::axes(&m.placement).iter().flat_map(|v| [v.x, v.y, v.z]));
    match &m.shape {
        Shape3d::Wall { path: p, closed, thickness, height, side, openings } => {
            path(p, &mut n);
            words += &format!("|{closed}|{side:?}");
            n.extend([*thickness, *height]);
            let mut list: Vec<_> = openings.iter().collect();
            list.arrange_by(|a, b| a.offset.total_cmp(&b.offset));
            for o in list {
                words += &format!("|{:?}{}{}{}{}", o.kind, o.hinge_end, o.swing_right, o.panels, o.mark);
                n.extend([o.offset, o.width, o.height, o.sill, o.open]);
                n.extend(&o.each);
            }
        }
        Shape3d::Slab { thickness, .. } => {
            plan::outlines(m).iter().for_each(|(v, _)| n.extend(v.iter().flat_map(|v| [v.p.x, v.p.y, v.bulge])));
            n.extend([m.origin().z, *thickness]);
        }
        Shape3d::Roof { outline, kind, angle, overhang, thickness, ridge } => {
            path(outline, &mut n);
            words += &format!("|{kind:?}");
            let turn = if *kind == RoofKind::Flat { 0.0 } else { ridge + xf::heading(&m.placement) };
            let dir = Vec2::from_angle(turn);
            n.extend([*angle, *overhang, *thickness, dir.x, dir.y]);
        }
        Shape3d::Railing { path, height, glass } => {
            words += &format!("|{glass}");
            n.extend(path.iter().map(|p| m.placement.apply(*p)).flat_map(|p| [p.x, p.y, p.z]));
            n.push(*height);
        }
        Shape3d::Run { path, size, corner } => {
            n.extend(path.iter().map(|p| m.placement.apply(*p)).flat_map(|p| [p.x, p.y, p.z]));
            n.extend([size.x, size.y, *corner]);
        }
        Shape3d::Component { id, params } => {
            matrix(&mut n);
            words += id;
            for (k, v) in params {
                words += k;
                n.push(*v);
            }
        }
        Shape3d::Light { kind, power, color, size, angle, blend } => {
            matrix(&mut n);
            words += &format!("|{kind:?}");
            n.extend([*power, size.x, size.y, *angle, *blend]);
            n.extend(color.iter().map(|c| f64::from(*c)));
        }
        Shape3d::Camera { fov, ortho, exposure } => {
            matrix(&mut n);
            n.extend([*fov, *ortho, *exposure]);
        }
        other => {
            matrix(&mut n);
            flat(&serde_json::to_value(other).unwrap_or_default(), &mut words, &mut n);
        }
    }
    (words, n)
}

/// The texts and the numbers of a definition, each in their order.
fn flat(v: &Value, words: &mut String, n: &mut Vec<f64>) {
    match v {
        Value::Number(x) => n.extend(x.as_f64()),
        Value::Array(a) => {
            *words += &format!("[{}", a.len());
            a.iter().for_each(|v| flat(v, words, n));
        }
        Value::Object(o) => o.iter().for_each(|(k, v)| {
            *words += k;
            flat(v, words, n);
        }),
        v => *words += &v.to_string(),
    }
}

/// Whether two objects are the same thing at the same place, within `tol`.
pub fn same(a: &Model3d, b: &Model3d, tol: f64) -> bool {
    let ((wa, na), (wb, nb)) = (signature(a), signature(b));
    wa == wb && na.len() == nb.len() && na.iter().zip(&nb).all(|(a, b)| near(*a, *b, tol))
}

/// The same without the openings of a wall: a key to find it by.
pub fn place_key(m: &Model3d, per_metre: f64) -> String {
    let mut m = m.clone();
    if let Shape3d::Wall { openings, .. } = &mut m.shape {
        openings.clear();
    }
    m.name.clear();
    m.material.clear();
    m.parts.clear();
    m.info.clear();
    let (words, n) = signature(&m);
    // To the tenth of a millimetre.
    let n: Vec<i64> = n.iter().map(|v| (v / per_metre * 1e4).round() as i64).collect();
    format!("{words}{n:?}")
}
