//! Buildings by rule: the `building` command and the `buildings` of the document.

use bidcad_doc::{Bands3d, Building3d, Category3d, Front3d, Ground3d, Model3d, Shape3d, Tier3d};
use bidcad_geom::{PolyVertex, Vec2};
use serde_json::Value;

use super::building::{BY_OBJECTS, BY_OUTLINE, about_middle, by_pick};
use super::guide::{self, Guide, MATERIAL, Q, dist, guide, num, point};
use super::profiles::areas;
use super::{count_opt, flag, length, make, num_opt, one_of, pt3_value, size_opt, with_common, xf};
use crate::cmd::{CommandSpec, bad, refused};
use crate::{Result, Session};

pub const FRONTS: &[&str] = &["windows", "ribbon", "curtain", "grid"];
pub const GROUNDS: &[&str] = &["shops", "same", "blind"];
pub const BANDS: &[&str] = &["tiers", "floors", "none"];
/// What the command takes besides where it stands.
pub const KEYS: [&str; 22] = [
    "outline",
    "floors",
    "height",
    "tiers",
    "floorHeight",
    "groundHeight",
    "front",
    "ground",
    "awnings",
    "names",
    "bay",
    "windowWidth",
    "windowHeight",
    "sill",
    "bands",
    "parapet",
    "plant",
    "lit",
    "seed",
    "age",
    "simple",
    "blind",
];
/// Most tiers of a building.
pub const MAX_TIERS: usize = 100;
const CMD: &str = "building";

fn points(v: &Value, key: &str) -> Result<Vec<PolyVertex>> {
    let wrong = || bad(CMD, format!("`{key}` must be a list of points: [[x, y, bulge?], ...]"));
    let list = v.as_array().filter(|a| a.len() <= super::check::MAX_VERTICES).ok_or_else(wrong)?;
    list.iter()
        .map(|v| {
            let bulge = v.get("bulge").or_else(|| v.get(2)).and_then(Value::as_f64).unwrap_or(0.0);
            Ok(PolyVertex::with_bulge(pt3_value(v, 0.0).ok_or_else(wrong)?.xy(), bulge))
        })
        .collect()
}

/// The tiers of a building; `first` is how much higher the ground floor is than a storey.
fn tiers(p: &Value, storey: f64, first: f64) -> Result<Vec<Tier3d>> {
    let floors = |p: &Value, first: f64| {
        let high = size_opt(CMD, p, "height")?.map(|h| ((h - first) / storey).round().clamp(1.0, 1e6) as u64);
        Ok::<_, crate::EngineError>(count_opt(CMD, p, "floors", 400)?.or(high))
    };
    let Some(list) = p.get("tiers").filter(|v| !v.is_null()) else {
        return Ok(vec![Tier3d { floors: floors(p, first)?.unwrap_or(5) as u32, ..Tier3d::default() }]);
    };
    let list = list.as_array().filter(|a| !a.is_empty() && a.len() <= MAX_TIERS).ok_or_else(|| {
        bad(CMD, format!("`tiers` must be a list of 1 to {MAX_TIERS} tiers: [{{\"floors\": 12}}, {{\"floors\": 20, \"inset\": 4}}]"))
    })?;
    list.iter()
        .enumerate()
        .map(|(i, t)| {
            Ok(Tier3d {
                floors: floors(t, if i == 0 { first } else { 0.0 })?.unwrap_or(1) as u32,
                inset: num_opt(CMD, t, "inset")?.unwrap_or(0.0),
                outline: t.get("outline").filter(|v| !v.is_null()).map(|v| points(v, "outline")).transpose()?,
                front: one_of(CMD, t, "front", FRONTS)?,
            })
        })
        .collect()
}

pub fn build_building(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let usual = Building3d::default();
    // The rule is written in metres; an imperial drawing gets round numbers of its own.
    let size = |key: &str, mm: f64, inches: f64| Ok::<f64, crate::EngineError>(size_opt(CMD, p, key)?.unwrap_or_else(|| length(s, mm, inches)));
    let or_none = |key: &str| Ok::<f64, crate::EngineError>(num_opt(CMD, p, key)?.unwrap_or(0.0));
    let (floor_height, ground_height) = (size("floorHeight", 3400.0, 132.0)?, size("groundHeight", 4500.0, 180.0)?);
    let front = one_of(CMD, p, "front", FRONTS)?.unwrap_or(Front3d::Windows);
    let mut rule = Building3d {
        tiers: tiers(p, floor_height, ground_height - floor_height)?,
        floor_height,
        ground_height,
        front,
        ground: one_of(CMD, p, "ground", GROUNDS)?.unwrap_or(Ground3d::Shops),
        awnings: num_opt(CMD, p, "awnings")?.unwrap_or(usual.awnings),
        names: match p.get("names").filter(|v| !v.is_null()) {
            Some(v) => v.as_str().ok_or_else(|| bad(CMD, "`names` must be a text: \"MOSS AND LAMP | PHARMACY | BOOKS\""))?.trim().to_string(),
            None => String::new(),
        },
        bay: or_none("bay")?,
        window_width: or_none("windowWidth")?,
        window_height: or_none("windowHeight")?,
        sill: or_none("sill")?,
        bands: one_of(CMD, p, "bands", BANDS)?.unwrap_or(if front == Front3d::Curtain { Bands3d::None } else { Bands3d::Tiers }),
        parapet: num_opt(CMD, p, "parapet")?.unwrap_or_else(|| length(s, 1000.0, 42.0)),
        plant: flag(CMD, p, "plant", true)?,
        lit: num_opt(CMD, p, "lit")?.unwrap_or(0.0),
        seed: num_opt(CMD, p, "seed")?.unwrap_or(usual.seed),
        age: num_opt(CMD, p, "age")?.unwrap_or(usual.age),
        simple: flag(CMD, p, "simple", false)?,
        blind: match p.get("blind").filter(|v| !v.is_null()) {
            Some(v) => points(v, "blind")?.into_iter().map(|v| v.p).collect(),
            None => Vec::new(),
        },
        ..usual
    };
    // A height is met exactly where all storeys are alike.
    if let ([t], Some(h)) = (rule.tiers.as_slice(), size_opt(CMD, p, "height")?.filter(|_| p.get("tiers").is_none_or(Value::is_null))) {
        match t.floors {
            0 | 1 => rule.ground_height = h,
            n if h > rule.ground_height => rule.floor_height = (h - rule.ground_height) / f64::from(n - 1),
            _ => {}
        }
    }
    areas(CMD, s, p)?
        .into_iter()
        .map(|a| {
            let (profile, c) = about_middle(&a.profile);
            let from = |v: &PolyVertex| PolyVertex::with_bulge(v.p - c, v.bulge);
            let mut rule = Building3d { profile, blind: rule.blind.iter().map(|p| *p - c).collect::<Vec<Vec2>>(), ..rule.clone() };
            for o in rule.tiers.iter_mut().filter_map(|t| t.outline.as_mut()) {
                *o = o.iter().map(from).collect();
            }
            let shape = Shape3d::Building { rule: Box::new(rule) };
            super::check::shape(&shape).map_err(|e| bad(CMD, e.message))?;
            let mut m = Model3d::new("Building", Category3d::Generic, shape);
            // Whether its tiers and windows fit, only making them says.
            if let Ok(d) = s.doc() {
                bidcad_scene::solid(d, &m).map_err(|e| refused(CMD, e))?;
            }
            m.placement = xf::translate(c.to3(a.z));
            Ok(m)
        })
        .collect()
}

const BUILDING: Guide = guide(
    CMD,
    &[
        Q::If { when: by_pick, ask: &point("at", "Pick a point inside the outline") },
        num("floors", "Specify number of storeys", 5.0),
        Q::Choice {
            key: "front",
            msg: "What do its fronts show?",
            options: &[("Windows", "windows"), ("Ribbon", "ribbon"), ("Curtain", "curtain"), ("Grid", "grid")],
        },
    ],
)
.options(&[
    BY_OBJECTS,
    BY_OUTLINE,
    (
        "Ground",
        Q::Choice { key: "ground", msg: "What is on the ground floor?", options: &[("Shops", "shops"), ("sAme", "same"), ("Blind", "blind")] },
    ),
    ("bAy", dist("bay", "Specify distance from window to window", 2700.0, 108.0)),
    ("Height", dist("floorHeight", "Specify height of a storey", 3400.0, 132.0)),
    ("Lit", num("lit", "Specify share of lit windows, 0 to 1", 0.3)),
    MATERIAL,
])
.preview(build_building);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Building", |s, p| make(s, p, CMD, build_building))
            .menu(&["3D", "Building", "Building"])
            .params(with_common!(
                "at: [x, y] (inside a closed outline) | handles (closed outlines) | outline: [[x, y, bulge?]], holes?, floors? (5) | height? | tiers?: [{floors | height, inset?, outline?, front?}], floorHeight?, groundHeight?, front?: windows|ribbon|curtain|grid, ground?: shops|same|blind, awnings? (0 to 1), names? (of the shops, with | between them), bay?, windowWidth?, windowHeight?, sill?, bands?: tiers|floors|none, parapet?, plant?, lit? (0 to 1), seed?, age? (0 to 1), simple?, blind? (points near fronts without windows)"
            ))
            .interactive(|_| guide::run(&BUILDING)),
    ]
}
