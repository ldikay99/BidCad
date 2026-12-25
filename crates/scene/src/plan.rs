//! From a 2D floor plan to a 3D model.
//!
//! [`recognise`] reads the plan objects of a drawing and returns ordinary [`Model3d`] objects:
//! walls with their doors and windows, floors, ceilings, a roof, furniture and fixtures, stairs,
//! columns, services, lamps and cameras. It changes nothing in the drawing, is deterministic, and
//! always returns: what it did not understand is listed in the report with the object's handle,
//! the reason and a suggestion.
//!
//! # For the command that calls it
//!
//! ```ignore
//! let r = plan::recognise(&drawing, &PlanOptions::default());
//! for o in &r.objects { /* add o.model on layer o.layer (create the layer if missing) */ }
//! /* r.levels -> scene3d.levels, r.scene -> north, ground level, sun, active camera */
//! ```
//!
//! - Objects are in **drawing units** and world coordinates, ready to add. The walls stand over
//!   the plan they come from; the storeys of a sheet with several plans are moved over the lowest
//!   one.
//! - Lengths in [`PlanOptions`] and in the [`PlanReport`] are **metres**, whatever the drawing's
//!   unit, so the defaults suit every drawing.
//! - [`PlanObject::sources`] are the plan objects it was made from (to hide, select or link them).
//! - `info["confidence"]` of a doubtful object says how sure the recognition is and
//!   `info["doubt"]` why; objects without it were recognised from clear evidence.
//!
//! # How it works
//!
//! 1. The visible objects are flattened to lines, arcs, closed outlines, texts and block
//!    references, in metres; the drawing's unit is checked against the width of its doors.
//! 2. Each layer gets a role from its name (in several languages) or from a rule of the caller.
//! 3. Pairs of parallel faces, filled areas, multilines, wide polylines or centre lines become
//!    wall pieces; collinear pieces are joined across doors, windows and gaps.
//! 4. The wall axes form a planar graph whose faces are the rooms, exactly.
//! 5. Blocks and groups of loose lines become library components, turned by their own drawing
//!    (tank, pillows, backrest), by the wall behind them and by the table they stand at.
//!
//! # Geometry of the result
//!
//! A wall object is one straight or curved run. At a corner one wall passes to the outer face of
//! the other, which ends at its inner face; at a T the stem ends at the face of the through wall:
//! solids touch without gaps or overlaps. Corners that are not square, and curved walls, become
//! one path with mitred corners.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bidcad_doc::{Category3d, Drawing, Handle, Level3d, Model3d, Storey3d, Storeys3d, Worded3d};
use bidcad_geom::Vec2;
use serde::{Deserialize, Serialize};

mod bands;
mod carrier;
mod columns;
mod emit;
mod flatten;
mod furnish;
mod graph;
mod layout;
mod lights;
mod openings;
mod orient;
mod pieces;
mod poly;
mod rims;
mod said;
mod services;
mod shapes;
mod site;
mod steps;
mod storeys;
mod symbols;
mod views;
mod walls;
pub(crate) mod words;

/// Most lines, arcs and outlines read from a drawing; the rest is left out and reported.
pub const MAX_PIECES: usize = 250_000;
/// Elementary comparisons allowed for one recognition. Ordinary plans use well under one per
/// cent of it; a drawing that exhausts it is recognised partly and the report says so.
pub const MAX_WORK: u64 = 120_000_000;
/// Most objects one recognition makes.
pub const MAX_OBJECTS: usize = 20_000;

/// What the objects of a layer are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerRole {
    /// Decided by shape.
    #[default]
    Unknown,
    Wall,
    Door,
    Window,
    Stair,
    Column,
    Railing,
    Furniture,
    Fixture,
    /// Rugs and other flat things under the furniture.
    Soft,
    Site,
    Plant,
    Pool,
    Fence,
    /// Things above the cut plane: canopies, pergolas, beams.
    Overhead,
    /// Floor joints, hatch lines and masks.
    Pattern,
    /// Dimensions, tags, axes, notes: only their texts are read.
    Annotation,
    Light,
    Cold,
    Hot,
    Drain,
    Vent,
    Gas,
    Supply,
    Return,
    Exhaust,
    Power,
    Data,
    /// Not used at all.
    Ignore,
}

/// Gives the layers whose name matches `pattern` (`*` any text, `?` any character, any case) a
/// role, in place of the automatic one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LayerRule {
    pub pattern: String,
    pub role: LayerRole,
}

/// Default sizes of an opening, metres from the finished floor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningSize {
    /// Bottom of the opening.
    pub sill: f64,
    /// Top of the opening.
    pub head: f64,
}

/// Default sizes per kind of opening, used when neither the block, a tag nor a schedule of the
/// drawing gives one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OpeningSizes {
    pub door: OpeningSize,
    pub sliding_door: OpeningSize,
    pub glass_slider: OpeningSize,
    pub garage_door: OpeningSize,
    pub window: OpeningSize,
    /// Windows at least 3 m wide.
    pub picture_window: OpeningSize,
    /// Windows up to 1.3 m wide in bathrooms, laundries and plant rooms.
    pub high_window: OpeningSize,
    /// Windows over a kitchen worktop.
    pub kitchen_window: OpeningSize,
    /// Gaps without a door.
    pub passage: OpeningSize,
}

impl Default for OpeningSizes {
    fn default() -> Self {
        let s = |sill, head| OpeningSize { sill, head };
        OpeningSizes {
            door: s(0.0, 2.1),
            sliding_door: s(0.0, 2.1),
            glass_slider: s(0.0, 2.3),
            garage_door: s(0.0, 2.2),
            window: s(0.9, 2.2),
            picture_window: s(0.3, 2.3),
            high_window: s(1.5, 2.2),
            kitchen_window: s(1.1, 2.1),
            passage: s(0.0, 2.1),
        }
    }
}

/// The roof over the top storey.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RoofChoice {
    #[default]
    None,
    /// A slab with a wall around its edge (`parapet` 0: none).
    Flat {
        parapet: f64,
    },
    /// `angle` in radians, `overhang` beyond the walls.
    Gable {
        angle: f64,
        overhang: f64,
    },
    Hip {
        angle: f64,
        overhang: f64,
    },
}

/// Which plans of a sheet are used.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanChoice {
    /// Every floor plan found, stacked as storeys by title ("Ground floor", "Level 2"), or in
    /// reading order when they have no titles. Plans titled as elevations, sections, details or
    /// roof plans are left out.
    #[default]
    All,
    /// These plans of [`PlanReport::plans`], by index, stacked from the first up.
    Pick(Vec<usize>),
    /// The plans that lie in these areas (two opposite corners, **drawing units**), stacked from
    /// the first up. The indices of `Pick` count what is on the sheet and change when another plan
    /// is drawn; where a plan is does not.
    Areas(Vec<[Vec2; 2]>),
}

/// Materials given to what is made, by name (a material of the drawing or of the library).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanMaterials {
    pub wall: String,
    pub ceiling: String,
    /// Flat roofs.
    pub roof: String,
    /// Gable and hip roofs.
    pub pitched_roof: String,
    pub slab: String,
    pub column: String,
    /// Floor finish per kind of room; [`RoomKind::Other`] serves the kinds not listed.
    pub floors: BTreeMap<RoomKind, String>,
}

impl Default for PlanMaterials {
    fn default() -> Self {
        use RoomKind as R;
        let floors = [
            (R::Bathroom, "tile.grey"),
            (R::Wc, "tile.grey"),
            (R::Kitchen, "tile.stone"),
            (R::Laundry, "tile.grey"),
            (R::Plant, "concrete"),
            (R::Storage, "concrete"),
            (R::Garage, "concrete"),
            (R::Terrace, "decking"),
            (R::Carport, "paving"),
            (R::Driveway, "paving"),
            (R::Garden, "grass"),
            (R::Other, "floor.oak"),
        ];
        PlanMaterials {
            wall: "plaster".into(),
            ceiling: "paint.white".into(),
            roof: "roof.membrane".into(),
            pitched_roof: "roof.clay".into(),
            slab: "concrete".into(),
            column: "concrete".into(),
            floors: floors.iter().map(|(k, m)| (*k, (*m).to_string())).collect(),
        }
    }
}

/// How to read the plan and what to make of it. Lengths are metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanOptions {
    /// Only these objects; `None`: everything visible in model space.
    pub only: Option<BTreeSet<Handle>>,
    /// Only objects that lie inside this window (two opposite corners, **drawing units**).
    pub window: Option<[Vec2; 2]>,
    /// Also read layers that are off or frozen.
    pub hidden_layers: bool,
    /// Read what is hidden now, except what was hidden already when this was noted ([`unseen`]):
    /// turning a layer off is no change of the plan. `None`: only what is seen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unseen: Option<Unseen>,
    /// Metres per drawing unit, when the drawing's own unit is known to be wrong; `None`: the
    /// drawing's unit, checked against the width of the doors.
    pub metres_per_unit: Option<f64>,
    /// Checked in order; the first pattern that matches a layer wins.
    pub layers: Vec<LayerRule>,
    /// What somebody said about shapes of the plan.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<Said>,
    pub plans: PlanChoice,
    /// The storeys of the drawing as they are known: what is settled in them is used as it is, and
    /// the rest is read from the plan around it. They are in the drawing, not in these options'
    /// text.
    #[serde(skip)]
    pub storeys: Option<Arc<Storeys3d>>,
    /// Finished floor to ceiling.
    pub wall_height: f64,
    /// Take the height from floor to floor from the levels written on the plans of two or more
    /// storeys (`+3.00`) where there are any; the walls are then as high as the slab leaves.
    pub height_from_levels: bool,
    /// Thinnest and thickest wall looked for.
    pub wall_thickness: [f64; 2],
    /// Thickness of walls drawn as a single line, when the layer's name does not say it.
    pub centre_line_thickness: f64,
    /// Thickness of the structural floor between storeys.
    pub slab_thickness: f64,
    /// Widest gap in a wall that can be a passage.
    pub max_gap: f64,
    pub openings: OpeningSizes,
    /// How far doors stand open, 0 to 1.
    pub door_open: f64,
    pub floors: bool,
    pub ceilings: bool,
    pub roof: RoofChoice,
    pub furniture: bool,
    /// Terraces, pools, driveways, trees and other things outside the walls.
    pub site: bool,
    /// Pipes, ducts and conduits drawn on their own layers.
    pub services: bool,
    /// Lamps from the plan's symbols, or a layout per room where there are none.
    pub lamps: bool,
    pub sun: bool,
    pub cameras: bool,
    pub materials: PlanMaterials,
}

/// What somebody said a shape of the plan is, where the recognition was wrong or in doubt.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Said {
    /// The objects of the drawing it was said about.
    pub handles: Vec<Handle>,
    pub is: SaidIs,
    /// Also where the same shape is drawn again, turned and mirrored too.
    pub alike: bool,
    /// The ends of a wall in drawing units, when a place is meant and not the objects: lines of a
    /// plan often belong to more than one wall.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<[Vec2; 2]>,
    /// Its thickness in drawing units; `None`: as wide as it is drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f64>,
}

/// What a shape can be.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum SaidIs {
    /// Nothing the model has: it stays lines.
    #[default]
    Nothing,
    Wall,
    Door,
    Window,
    /// An opening without a door.
    Passage,
    /// A component: its id, or a word for it.
    Thing(String),
}

impl From<String> for SaidIs {
    fn from(t: String) -> SaidIs {
        match t.trim().to_ascii_lowercase().as_str() {
            "" | "nothing" | "none" => SaidIs::Nothing,
            "wall" => SaidIs::Wall,
            "door" => SaidIs::Door,
            "window" => SaidIs::Window,
            "passage" => SaidIs::Passage,
            _ => SaidIs::Thing(t.trim().chars().take(100).collect()),
        }
    }
}

impl From<SaidIs> for String {
    fn from(v: SaidIs) -> String {
        match v {
            SaidIs::Nothing => "nothing".into(),
            SaidIs::Wall => "wall".into(),
            SaidIs::Door => "door".into(),
            SaidIs::Window => "window".into(),
            SaidIs::Passage => "passage".into(),
            SaidIs::Thing(id) => id,
        }
    }
}

/// The component a word in any of the languages of the plan names, or its id.
pub fn component_named(word: &str) -> Option<&'static str> {
    said::component(word)
}

impl Default for PlanOptions {
    fn default() -> Self {
        PlanOptions {
            only: None,
            window: None,
            hidden_layers: false,
            unseen: None,
            metres_per_unit: None,
            layers: Vec::new(),
            said: Vec::new(),
            plans: PlanChoice::All,
            storeys: None,
            wall_height: 2.7,
            height_from_levels: true,
            wall_thickness: [0.05, 0.5],
            centre_line_thickness: 0.15,
            slab_thickness: 0.25,
            max_gap: 3.0,
            openings: OpeningSizes::default(),
            door_open: 0.0,
            floors: true,
            ceilings: true,
            roof: RoofChoice::Flat { parapet: 0.4 },
            furniture: true,
            site: true,
            services: true,
            lamps: true,
            sun: true,
            cameras: true,
            materials: PlanMaterials::default(),
        }
    }
}

impl PlanOptions {
    /// The options with lengths a caller could not have meant put back in a usable range.
    fn sane(&self) -> PlanOptions {
        let d = PlanOptions::default();
        let within = |v: f64, lo: f64, hi: f64, or: f64| if v.is_finite() && v >= lo && v <= hi { v } else { or };
        let mut o = self.clone();
        o.wall_height = within(o.wall_height, 1.0, 20.0, d.wall_height);
        let [a, b] = o.wall_thickness;
        o.wall_thickness = if a.is_finite() && b.is_finite() && a > 0.005 && b > a && b <= 2.0 { [a, b] } else { d.wall_thickness };
        o.centre_line_thickness = within(o.centre_line_thickness, 0.01, 2.0, d.centre_line_thickness);
        o.slab_thickness = within(o.slab_thickness, 0.02, 2.0, d.slab_thickness);
        o.max_gap = within(o.max_gap, 0.0, 10.0, d.max_gap);
        o.door_open = within(o.door_open, 0.0, 1.0, 0.0);
        o.metres_per_unit = o.metres_per_unit.filter(|m| m.is_finite() && *m > 1e-7 && *m < 1e5);
        let top = o.wall_height;
        let s = &mut o.openings;
        let list = [
            (&mut s.door, d.openings.door),
            (&mut s.sliding_door, d.openings.sliding_door),
            (&mut s.glass_slider, d.openings.glass_slider),
            (&mut s.garage_door, d.openings.garage_door),
            (&mut s.window, d.openings.window),
            (&mut s.picture_window, d.openings.picture_window),
            (&mut s.high_window, d.openings.high_window),
            (&mut s.kitchen_window, d.openings.kitchen_window),
            (&mut s.passage, d.openings.passage),
        ];
        for (v, or) in list {
            if !(v.sill.is_finite() && v.head.is_finite() && v.sill >= 0.0 && v.head > v.sill) {
                *v = or;
            }
            v.head = v.head.min(top);
            v.sill = v.sill.min(v.head * 0.9);
        }
        let slope = |a: f64| within(a, 0.02, 1.3, 0.5);
        let over = |a: f64| within(a, 0.0, 3.0, 0.5);
        o.roof = match o.roof {
            RoofChoice::None => RoofChoice::None,
            RoofChoice::Flat { parapet } => RoofChoice::Flat { parapet: within(parapet, 0.0, 5.0, 0.4) },
            RoofChoice::Gable { angle, overhang } => RoofChoice::Gable { angle: slope(angle), overhang: over(overhang) },
            RoofChoice::Hip { angle, overhang } => RoofChoice::Hip { angle: slope(angle), overhang: over(overhang) },
        };
        o
    }
}

/// What was hidden in a drawing when its plan was read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Unseen {
    /// Lower-case names of layers that were off or frozen.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub layers: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub objects: BTreeSet<Handle>,
}

/// What a room is for: it chooses the floor finish, the lamps and the height of the windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RoomKind {
    Living,
    Kitchen,
    Dining,
    Bedroom,
    Study,
    Hall,
    Bathroom,
    Wc,
    Laundry,
    Storage,
    Closet,
    Plant,
    Garage,
    Stairs,
    Terrace,
    Pool,
    Driveway,
    Carport,
    Garden,
    #[default]
    Other,
}

impl RoomKind {
    fn outdoors(self) -> bool {
        matches!(self, RoomKind::Terrace | RoomKind::Pool | RoomKind::Driveway | RoomKind::Carport | RoomKind::Garden)
    }
    fn wet(self) -> bool {
        matches!(self, RoomKind::Bathroom | RoomKind::Wc | RoomKind::Laundry | RoomKind::Plant)
    }
}

/// One object to add to the drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanObject {
    /// Layer to put it on ([`layer_of`] its category).
    pub layer: String,
    pub model: Model3d,
    /// Index in [`PlanResult::levels`]; `None` outside the building and for cameras.
    pub level: Option<usize>,
    /// The plan objects it was made from. What is made for a room (its floor, its ceiling, the
    /// lamps laid out in it, its camera) has the text that names the room, or without one the
    /// first of the lines around it. Slabs and roofs, which come from the whole plan, have none.
    pub sources: Vec<Handle>,
    /// Its name without the number that tells it from others of the same kind. Those numbers
    /// count what was found, so they change when something is drawn elsewhere.
    #[serde(default)]
    pub called: String,
    /// The plan objects each opening of a wall was made from, in the order of the openings; a
    /// plain gap has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Vec<Handle>>,
}

/// Scene settings found on the plan, to put in the drawing's `Scene3d`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanScene {
    /// Direction of north, counter-clockwise from +X, radians, when the plan shows it.
    pub north: Option<f64>,
    /// Ground below the finished floor, metres (`Scene3d::ground_level`).
    pub ground_level: f64,
    pub sun: bool,
    /// Index in [`PlanResult::objects`] of the camera to make active.
    pub camera: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanResult {
    pub objects: Vec<PlanObject>,
    /// Lowest first; elevations and heights in drawing units.
    pub levels: Vec<Level3d>,
    pub scene: PlanScene,
    pub report: PlanReport,
    /// The storeys the model was made with, those that are not used at the end. Lengths and points
    /// are drawing units.
    pub storeys: Vec<Storey3d>,
    /// For each of the levels the number of its storey: a plan that stands for several storeys has
    /// as many levels.
    pub storey_of: Vec<u32>,
    /// What the plan leaves open: the objects were made with the proposed answers.
    pub questions: Vec<Question>,
    /// Upright shafts: of lifts, ducts and pipes.
    pub shafts: Vec<Shaft>,
    /// Plans that lie in the area of a storey that has another plan, or that carry the titles of
    /// two storeys.
    pub crowded: Vec<Crowded>,
    /// The outer faces of the buildings on each level.
    pub footprints: Vec<Footprint>,
    /// How well the storeys whose place was settled stand over the one below.
    pub fits: Vec<Fit>,
    /// The levels written in the rooms.
    pub marks: Vec<LevelMark>,
}

/// What a question is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Asked {
    /// Whether a plan is a storey of its own.
    Used,
    /// What stands over what.
    #[default]
    Order,
    /// How many storeys a plan stands for.
    Repeat,
    /// Height from floor to floor.
    Height,
    /// Where a storey stands over the one below.
    Align,
}

impl Asked {
    pub fn word(self) -> &'static str {
        match self {
            Asked::Used => "used",
            Asked::Order => "order",
            Asked::Repeat => "repeat",
            Asked::Height => "height",
            Asked::Align => "align",
        }
    }
}

/// What an answer decides. Heights are metres, points drawing units; storeys go by their number.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "set", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Decision {
    Used {
        storey: u32,
        used: bool,
    },
    /// From the lowest up.
    Order {
        storeys: Vec<u32>,
    },
    Repeat {
        storey: u32,
        times: u32,
    },
    Height {
        storey: u32,
        height: f64,
    },
    /// `here` of its plan stands over `there` of the plan below.
    Align {
        storey: u32,
        here: Vec2,
        there: Vec2,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub text: String,
    /// The text by its code, for an interface in another language.
    pub said: Worded3d,
    /// What is built when nobody answers.
    pub proposed: bool,
    pub decision: Decision,
}

/// Something about the storeys the plan does not say clearly.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Question {
    /// "height:3": what it is about and the storey's number; "order".
    pub id: String,
    pub what: Asked,
    pub storey: Option<u32>,
    pub text: String,
    /// The text by its code, for an interface in another language.
    pub said: Worded3d,
    /// What the proposal rests on, in plain words and by its codes.
    pub why: String,
    pub reasons: Vec<Worded3d>,
    /// How sure it is, 0 to 1.
    pub sure: f64,
    /// Where the plan is, drawing units.
    pub area: Option<[Vec2; 2]>,
    /// The proposed one first.
    pub options: Vec<Answer>,
}

/// An upright shaft in one storey.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Shaft {
    pub name: String,
    /// Index in [`PlanResult::levels`].
    pub level: usize,
    /// Two opposite corners in the building, drawing units.
    pub min: Vec2,
    pub max: Vec2,
    /// The text that names it, or lines around it.
    pub sources: Vec<Handle>,
}

/// A second plan where a storey has one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Crowded {
    /// The storey's number.
    pub storey: u32,
    /// Position in [`PlanReport::plans`].
    pub plan: usize,
    /// The other title it has, when it looks like two plans in one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
}

/// What a building covers on a level.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Footprint {
    /// Index in [`PlanResult::levels`].
    pub level: usize,
    /// In the building, drawing units.
    pub outline: Vec<Vec2>,
}

/// How a storey stands over the one below.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Fit {
    /// The storey's number.
    pub storey: u32,
    /// The part of its walls that stands over walls, 0 to 1, and what it would be where most of
    /// them do.
    pub part: f64,
    pub best: f64,
    /// That place: this point of its plan over that one of the plan below, drawing units.
    pub here: Vec2,
    pub there: Vec2,
}

/// The floor levels written in a room.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LevelMark {
    /// The storey's number.
    pub storey: u32,
    pub room: String,
    /// A point of the room on the sheet, drawing units.
    pub at: Vec2,
    /// What is written, counted from the ground floor, and the floor the room was given. Drawing
    /// units.
    pub levels: Vec<f64>,
    pub floor: f64,
    pub outdoors: bool,
}

/// Move the storeys of a drawing to where their plans are now, when plans were moved on the
/// sheet: the walls each one is known by tell how far. Whether anything changed.
pub fn moved_storeys(d: &Drawing, storeys: &mut Storeys3d) -> bool {
    storeys::follow(d, storeys)
}

/// A plan found on the sheet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FoundPlan {
    /// Its title, or empty.
    pub title: String,
    /// Corners of its walls, drawing units.
    pub min: Vec2,
    pub max: Vec2,
    /// Index in [`PlanResult::levels`]; `None`: not used.
    pub level: Option<usize>,
    /// How far its objects were moved in the plan to stand over the lowest storey, drawing units.
    pub moved: Vec2,
    pub walls: usize,
    pub rooms: usize,
    /// The number of the storey it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storey: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FoundRoom {
    pub name: String,
    pub kind: RoomKind,
    pub level: usize,
    /// Between the wall faces, square metres.
    pub area: f64,
    /// The area written on the plan, square metres.
    pub written_area: Option<f64>,
    /// A point well inside, drawing units.
    pub at: Vec2,
}

/// An object of the plan that was not used.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LeftOut {
    pub handle: Handle,
    /// "Block SCREEN-2500", "Line on layer A-WALL".
    pub what: String,
    pub reason: String,
    pub suggestion: String,
}

/// Lines that may stand for something and were left as lines: a person or a caller says what they
/// are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Unsure {
    /// What they may be: "wall", or "thing" for an outline of a size of furniture.
    pub what: String,
    /// Its ends in the drawing, along the middle.
    pub line: [Vec2; 2],
    /// How thick or wide it is, in drawing units.
    pub thickness: f64,
    pub handles: Vec<Handle>,
    pub reason: String,
    /// The component a thing looks like, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub likely: Option<String>,
}

/// What was found, assumed and left out, in plain English.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanReport {
    /// Metres per drawing unit the plan was read with.
    pub metres_per_unit: f64,
    /// Objects made, by kind ("walls", "doors", "chairs"...).
    pub counts: BTreeMap<String, usize>,
    pub plans: Vec<FoundPlan>,
    pub rooms: Vec<FoundRoom>,
    pub assumptions: Vec<String>,
    /// Things the user should look at.
    pub warnings: Vec<String>,
    pub left_out: Vec<LeftOut>,
    /// Objects left out beyond those listed.
    pub left_out_more: usize,
    /// What may be there too, and was left as lines.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unsure: Vec<Unsure>,
    /// Objects recognised with doubt (`info["confidence"]`).
    pub doubtful: usize,
}

/// Whether the area of a room is another one than the plan says, both in square metres: more than
/// a rounded number and another way to measure explain.
pub fn area_differs(area: f64, written: f64) -> bool {
    (written - area).abs() > 0.05 * written.max(1.0)
}

/// The layer objects of a category are put on.
pub fn layer_of(category: Category3d) -> &'static str {
    use Category3d as C;
    match category {
        C::Generic | C::Decoration => "3D-Decoration",
        C::Wall => "3D-Walls",
        C::Door | C::Window => "3D-Openings",
        C::Floor => "3D-Floors",
        C::Ceiling => "3D-Ceilings",
        C::Roof => "3D-Roof",
        C::Stair | C::Railing => "3D-Stairs",
        C::Structure | C::Foundation => "3D-Structure",
        C::Furniture => "3D-Furniture",
        C::Fixture => "3D-Fixtures",
        C::Appliance => "3D-Appliances",
        C::Lighting => "3D-Lighting",
        C::ColdWater | C::HotWater | C::Drainage | C::Vent | C::Gas => "3D-Plumbing",
        C::SupplyAir | C::ReturnAir | C::ExhaustAir => "3D-Air",
        C::Electrical | C::Data => "3D-Electrical",
        C::Site => "3D-Site",
        C::Vegetation => "3D-Planting",
        C::Vehicle => "3D-Vehicles",
    }
}

/// The layer cameras are put on.
pub const CAMERA_LAYER: &str = "3D-Cameras";

/// Whether a layer is one the objects made here are put on.
fn is_model_layer(name: &str) -> bool {
    const NAMES: [&str; 19] = [
        "3D-Decoration",
        "3D-Walls",
        "3D-Openings",
        "3D-Floors",
        "3D-Ceilings",
        "3D-Roof",
        "3D-Stairs",
        "3D-Structure",
        "3D-Furniture",
        "3D-Fixtures",
        "3D-Appliances",
        "3D-Lighting",
        "3D-Plumbing",
        "3D-Air",
        "3D-Electrical",
        "3D-Site",
        "3D-Planting",
        "3D-Vehicles",
        CAMERA_LAYER,
    ];
    NAMES.contains(&name)
}

/// Turn the floor plan of a drawing into 3D objects. See the module documentation.
pub fn recognise(d: &Drawing, options: &PlanOptions) -> PlanResult {
    recognise_counted(d, options).0
}

/// [`recognise`] with the steps it took of [`MAX_WORK`]: the same number on every machine, however
/// busy it is.
pub fn recognise_counted(d: &Drawing, options: &PlanOptions) -> (PlanResult, u64) {
    let mut work = Work::new();
    let r = layout::run(d, &options.sane(), &mut work);
    (r, MAX_WORK.saturating_sub(work.left))
}

/// What is hidden in a drawing, for [`PlanOptions::unseen`]. With `before`, only what was hidden
/// then too.
pub fn unseen(d: &Drawing, before: Option<&Unseen>) -> Unseen {
    let layers = d.layers.iter().filter(|l| !l.visible()).map(|l| l.name.to_lowercase());
    let hidden = |e: &bidcad_doc::Entity| !e.common.visible || d.is_hidden_object(e.handle);
    let objects = d.model.iter().filter(|e| flatten::readable(&e.kind) && hidden(e)).map(|e| e.handle);
    Unseen {
        layers: layers.filter(|l| before.is_none_or(|b| b.layers.contains(l))).collect(),
        objects: objects.filter(|h| before.is_none_or(|b| b.objects.contains(h))).collect(),
    }
}

/// Whether two states of a drawing show the same plan: what differs between them is nothing
/// [`recognise`] reads. Quick when they share most of their objects, as a drawing does with what
/// it was before a command.
pub fn same_plan(a: &Drawing, b: &Drawing) -> bool {
    flatten::same_plan(a, b)
}

/// The work allowance of a recognition: loops over pairs of objects take from it and stop when it
/// is used up, so that no drawing can keep the engine busy.
#[derive(Debug)]
struct Work {
    left: u64,
    short: bool,
}

impl Work {
    fn new() -> Self {
        Work { left: MAX_WORK, short: false }
    }
    /// Take `n` steps; `false` when there are none left.
    fn take(&mut self, n: u64) -> bool {
        if self.left < n {
            self.short = true;
            return false;
        }
        self.left -= n;
        true
    }
}
