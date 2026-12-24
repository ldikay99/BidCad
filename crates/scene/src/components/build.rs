//! From a component id and its sizes to solids and lamps.

use std::collections::BTreeMap;

use bidcad_doc::LightKind;
use bidcad_geom::Mat4;
use bidcad_mesh::TriMesh;

use super::kit::{Kit, Span};
use super::{
    Component, bathroom, bedroom, decoration, dining, kitchen, lamps, living, outdoor, people, services, street, study, vegetation, vehicles,
};
use crate::moving::{Mover, MoverKind, Step};

/// One part of a component: everything in it has the same name and material.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltPart {
    /// What people call it: `"frame"`, `"seat"`, `"glass"`. `Model3d::parts` replaces its
    /// material by this name.
    pub name: &'static str,
    /// Default material, a name of [`crate::library`].
    pub material: &'static str,
    /// Metres, in the component's local coordinates.
    pub mesh: TriMesh,
    /// Edges sharper than this angle (radians) are shown as edges; rounder ones are smooth.
    pub crease: f64,
    /// The one of [`Built::pieces`] it moves with. Pieces have parts of the same name.
    pub piece: Option<usize>,
}

/// Parts that move together, as they are when closed.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltPiece {
    pub steps: Vec<Step>,
    /// From the coordinates of the steps to those of the component.
    pub place: Mat4,
}

/// A lamp of a component, in metres; it shines along local -Z.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltLight {
    pub kind: LightKind,
    pub transform: Mat4,
    /// Watts of light.
    pub power: f64,
    /// Linear RGB.
    pub color: [f32; 3],
    pub size: [f64; 2],
    /// Full cone of a spot, radians.
    pub angle: f64,
    pub blend: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Built {
    pub parts: Vec<BuiltPart>,
    pub lights: Vec<BuiltLight>,
    /// What can be opened in it, and how far each of them is.
    pub movers: Vec<Mover>,
    pub pieces: Vec<BuiltPiece>,
}

/// How open somebody wants an object: the parameters `open` (all that opens), `on` (all that is
/// switched), `open1`, `open2`... (one of them, by its place in [`Built::movers`]) and `inside`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    open: Option<f64>,
    on: Option<f64>,
    each: Vec<(usize, f64)>,
    /// What is in it is made also when it is closed.
    pub inside: bool,
}

/// Most numbered shares of one object.
const MOST: usize = 400;

impl Wanted {
    pub fn of(&self, n: usize, kind: MoverKind) -> Option<f64> {
        let all = if kind.is_switch() { self.on } else { self.open };
        self.each.iter().find(|(i, _)| *i == n).map(|(_, s)| *s).or(all)
    }

    /// Whether a parameter is one of these, and of which mover.
    pub fn is(name: &str) -> bool {
        matches!(name, "open" | "on" | "inside") || Self::number(name).is_some()
    }

    fn number(name: &str) -> Option<usize> {
        let n: usize = name.strip_prefix("open").filter(|n| !n.starts_with(['0', '+'])).and_then(|n| n.parse().ok())?;
        (1..=MOST).contains(&n).then(|| n - 1)
    }

    fn read(c: &Component, params: &BTreeMap<String, f64>) -> Result<Wanted, String> {
        let mut w = Wanted::default();
        for (name, v) in params.iter().filter(|(n, _)| Self::is(n)) {
            if !(0.0..=1.0).contains(v) {
                return Err(format!("{}: \"{name}\" goes from 0 to 1, not {v}.", c.name));
            }
            match name.as_str() {
                "open" => w.open = Some(*v),
                "on" => w.on = Some(*v),
                "inside" => w.inside = *v > 0.0,
                n => w.each.extend(Self::number(n).map(|n| (n, *v))),
            }
        }
        Ok(w)
    }
}

/// The parameters of a component for these shares of its movers; what is as usual is left out.
pub fn keep(params: &mut BTreeMap<String, f64>, movers: &[Mover], shares: &[f64]) {
    params.retain(|n, _| !Wanted::is(n));
    for (switch, name) in [(false, "open"), (true, "on")] {
        let own: Vec<(usize, f64, f64)> = movers
            .iter()
            .zip(shares)
            .enumerate()
            .filter(|(_, (m, _))| m.kind.is_switch() == switch)
            .map(|(i, (m, s))| (i, *s, m.kind.usual()))
            .collect();
        match own.as_slice() {
            [first, rest @ ..] if rest.iter().all(|o| o.1 == first.1) => {
                if own.iter().any(|o| o.1 != o.2) {
                    params.insert(name.to_owned(), first.1);
                }
            }
            list => params.extend(list.iter().filter(|o| o.1 != o.2).map(|o| (format!("open{}", o.0 + 1), o.1))),
        }
    }
}

/// The sizes and options of one object, checked: every number is finite and within reason.
pub(super) struct Args {
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub open: Wanted,
    others: Vec<(&'static str, f64)>,
}

impl Args {
    /// Another parameter of the catalogue (0 if the component has none of that name).
    pub fn get(&self, name: &str) -> f64 {
        self.others.iter().find(|(n, _)| *n == name).map_or(0.0, |(_, v)| *v)
    }
    pub fn count(&self, name: &str) -> usize {
        self.get(name).clamp(0.0, 1000.0) as usize
    }

    /// The same options with other sizes.
    pub fn sized(&self, w: f64, d: f64, h: f64) -> Args {
        Args { w, d, h, open: self.open.clone(), others: self.others.clone() }
    }

    pub fn read(c: &Component, params: &BTreeMap<String, f64>) -> Result<Args, String> {
        if let Some(name) = params.keys().find(|k| c.default(k).is_none() && !(c.opens() && Wanted::is(k))) {
            let known: Vec<&str> = c.params.iter().map(|(n, _)| *n).collect();
            return Err(format!("{} has no parameter \"{name}\". It has {}.", c.name, known.join(", ")));
        }
        let mut a = Args { w: 0.0, d: 0.0, h: 0.0, open: Wanted::read(c, params)?, others: Vec::new() };
        for (name, default) in c.params {
            let mut value = params.get(*name).copied().unwrap_or(*default);
            check(c, name, *default, value, a.w)?;
            if *name == "seats" {
                // Fewer chairs than usual come with a small table, but nobody's number is changed.
                let room = dining::most_seats(a.w, a.d) as f64;
                if value > room && params.contains_key(*name) {
                    return Err(format!("{}: a table of {} x {} m has room for {room} chairs, not {value}.", c.name, a.w, a.d));
                }
                value = value.min(room);
            }
            match *name {
                "w" => a.w = value,
                "d" => a.d = value,
                "h" => a.h = value,
                _ => a.others.push((name, value)),
            }
        }
        Ok(a)
    }
}

/// Kitchen cabinets come in modules down to this width, metres; it also takes the filler between
/// two appliances.
const NARROWEST: f64 = 0.1;

/// Sizes run from a quarter of the usual to six times it: beyond that nothing is recognisable.
fn check(c: &Component, name: &str, default: f64, value: f64, width: f64) -> Result<(), String> {
    let (what, low, high, unit) = match name {
        "w" if c.id.starts_with("cabinet.") => ("width", NARROWEST, default * 6.0, " m"),
        "w" if c.id == "fence" => ("length", 0.2, 120.0, " m"),
        // From a postcard to the side of a building.
        "w" if c.id == "picture" => ("width", 0.05, 100.0, " m"),
        "h" if c.id == "picture" => ("height", 0.05, 100.0, " m"),
        "d" if c.id == "picture" => ("depth", 0.005, 2.0, " m"),
        "frame" => ("width of the frame", 0.0, 1.0, " m"),
        "w" => ("width", default * 0.25, default * 6.0, " m"),
        "d" => ("depth", default * 0.25, default * 6.0, " m"),
        "h" => ("height", default * 0.25, default * 6.0, " m"),
        "chaise" => ("length of the chaise", default * 0.25, default * 3.0, " m"),
        "sink_x" => ("place of the sink from the middle", width * -0.5, width * 0.5, " m"),
        "mirror_h" => ("height of the mirror", 0.0, 1.0, " m"),
        "power" => ("light output", 0.0, 10_000.0, " W"),
        "white" => ("whiteness of the light", 0.0, 1.0, ""),
        "seed" => ("seed", -1e12, 1e12, ""),
        "seats" => ("number of seats", 0.0, 40.0, ""),
        "basins" => ("number of basins", 0.0, 6.0, ""),
        _ => (name, 0.0, c.choices(name).len().max(2) as f64 - 1.0, ""),
    };
    let words = c.choices(name);
    if !words.is_empty() && !(value.fract() == 0.0 && (low..=high).contains(&value)) {
        let list: Vec<String> = words.iter().enumerate().map(|(i, w)| format!("{i} ({w})")).collect();
        return Err(format!("{}: {what} is one of {}, not {value}.", c.name, list.join(", ")));
    }
    let round = |x: f64| (x * 1e4).round() / 1e4;
    if !(low..=high).contains(&value) {
        return Err(format!("{}: the {what} must be between {} and {}{unit}, not {value}.", c.name, round(low), round(high)));
    }
    if value.fract() != 0.0 && !Component::is_length(name) && !matches!(name, "power" | "white" | "seed") {
        return Err(format!("{}: the {what} must be a whole number, not {value}.", c.name));
    }
    Ok(())
}

/// The space an object may fill: from `-w/2` to `w/2`, 0 to `d` and 0 to `h`, but
///
/// - ceiling lamps, diffusers, grilles, the exhaust fan and the smoke alarm hang from z = 0 down
///   to `-h`;
/// - sink and cooktops are let into a worktop at z = 0;
/// - the pool lies below z = 0 with its coping 4 cm above;
/// - what stands on an object or belongs above it is not part of `h`: headboard and pillows of a
///   bed, the lamp of a nightstand, the television, taps, the mirror of a vanity;
/// - the mirrors of a car stand out at its sides;
/// - `w`, `d` and `h` of a person are those of the usual build without a bag: a broad one, a
///   coat and a handbag take more room at the sides, a backpack and long hair at the back;
/// - the chaise of a corner sofa reaches as far as its own length;
/// - `w`, `d` and `h` of a table with chairs are those of the table.
pub(super) fn space(id: &str, a: &Args) -> [Span; 3] {
    let (x, y, z) = ([-a.w * 0.5, a.w * 0.5], [0.0, a.d], [0.0, a.h]);
    let above = |more: f64| [x, y, [0.0, a.h + more]];
    match id {
        "lamp.downlight" | "lamp.pendant" | "lamp.chandelier" | "lamp.linear" | "lamp.ceiling" => [x, y, [-a.h, 0.0]],
        "diffuser.supply" | "grille.return" | "fan.exhaust" | "smoke.alarm" => [x, y, [-a.h, 0.0]],
        "pool" => [x, y, [-a.h, 0.04]],
        "car" | "car.taxi" => [x.map(|x| x * 1.12), y, z],
        "car.van" | "bus.city" => [x.map(|x| x * 1.16), y, z],
        _ if id.starts_with("person") => {
            let wide = if a.count("build") == 2 || a.count("coat") + a.count("bag") > 0 { 1.3 } else { 1.0 };
            let behind = match (a.count("bag"), a.count("hair")) {
                (1, _) => 0.5,
                (_, 1 | 2) => 0.1,
                _ => 0.0,
            };
            [x.map(|x| x * wide), [-a.d * behind, a.d], z]
        }
        "sofa.corner" => [x, [0.0, a.d.max(a.get("chaise"))], z],
        "kitchen.sink" => [x, y, [-a.h, 0.4]],
        "cooktop.gas" => [x, y, [-a.h * 0.25, a.h * 0.75]],
        "cooktop.electric" => [x, y, [-a.h * 0.6, a.h * 0.4]],
        "tableware" => above(0.12),
        "bed.double" | "bed.single" => above(0.7),
        "nightstand" => above(0.45),
        "tv.unit" => above((a.w * 0.5).min(1.2)),
        "vanity" => above(1.3),
        "basin" | "bathtub" | "bathtub.builtin" | "bidet" => above(0.22),
        "cabinet.base" | "kitchen.island" | "sink.laundry" => above(0.4),
        "set.dining" | "table.meeting" | "set.outdoor" => [[x[0] - 0.65, x[1] + 0.65], [-0.65, a.d + 0.65], [0.0, a.h + 0.4]],
        _ => [x, y, z],
    }
}

/// Everything of an object, before it is made to fit its space.
pub(super) fn draft(c: &Component, a: &Args) -> Kit {
    let mut k = Kit::new(a.open.clone());
    let group = match c.group {
        "bedroom" => bedroom::make,
        "living" => living::make,
        "dining" => dining::make,
        "study" => study::make,
        "kitchen" => kitchen::make,
        "bathroom" => bathroom::make,
        "laundry" | "services" => services::make,
        "lamps" => lamps::make,
        "decoration" => decoration::make,
        "outdoor" => outdoor::make,
        "vegetation" => vegetation::make,
        "vehicles" => vehicles::make,
        "street" => street::make,
        _ => people::make,
    };
    group(c.id, a, &mut k);
    k
}

/// What can be opened in a component, without making it. `params` are in metres.
pub fn movers(id: &str, params: &BTreeMap<String, f64>) -> Vec<Mover> {
    let c = super::find(id).filter(|c| c.opens());
    c.and_then(|c| Args::read(c, params).ok().map(|a| draft(c, &a).movers())).unwrap_or_default()
}

/// The object that another one is a scaled or mirrored copy of: its parameters, and what turns it into
/// the other one. `params` are in metres. A figure is drawn once and brought to its size as a whole, so
/// people of any height share it; what adds modules or keeps the thickness of a board has none, and
/// neither has an object that cannot be built.
pub fn alike(id: &str, params: &BTreeMap<String, f64>) -> Option<(BTreeMap<String, f64>, Mat4)> {
    let c = super::find(id).filter(|c| c.group == "people")?;
    let a = Args::read(c, params).ok()?;
    let usual = |name: &str| c.default(name).filter(|v| *v > 0.0);
    let side = if a.get("mirror") > 0.0 { -1.0 } else { 1.0 };
    // Without the noise of a change of units.
    let tidy = |v: f64| (v * 1e9).round() / 1e9;
    let by = [side * tidy(a.w / usual("w")?), tidy(a.d / usual("d")?), tidy(a.h / usual("h")?)];
    let decides = |n: &str| !matches!(n, "w" | "d" | "h" | "mirror");
    if params.keys().all(|n| decides(n)) {
        return None;
    }
    let mut m = Mat4::IDENTITY;
    (m.m[0][0], m.m[1][1], m.m[2][2]) = (by[0], by[1], by[2]);
    Some((params.iter().filter(|(n, _)| decides(n)).map(|(n, v)| (n.clone(), *v)).collect(), m))
}

/// Build a component. `params` are in metres; a missing one takes the catalogue's default. The
/// result fits in `w` x `d` x `h` with the exceptions listed at `space`, and the same input
/// always gives the same result. The message of an error can be shown to the user.
pub fn build(id: &str, params: &BTreeMap<String, f64>) -> Result<Built, String> {
    let c = super::find(id).ok_or_else(|| format!("There is no component named \"{id}\"."))?;
    let a = Args::read(c, params)?;
    let mut k = draft(c, &a);
    k.fit(space(id, &a), false);
    Ok(k.finish())
}
