//! The 3D model objects of a drawing (ADR-0007).
//!
//! A [`Model3d`] entity keeps the *definition* of a 3D object (a wall with its openings, an
//! extrusion, a chair of the component library, a lamp, a camera), never its triangles: the
//! `bidcad-scene` crate evaluates definitions into meshes. Lengths are drawing units, angles
//! radians, +Z up. In local coordinates a component stands on z = 0 with its back on y = 0 and
//! its front facing +Y.

use std::{collections::BTreeMap, sync::Arc};

use bidcad_geom::{Mat3, Mat4, PolyVertex, Polyline, Vec2, Vec3};
use serde::{Deserialize, Serialize};

mod from_plan;
mod grade;
mod layers;
mod pictures;
mod storeys;
mod tour;
pub use from_plan::*;
pub use grade::*;
pub use layers::*;
pub use pictures::*;
pub use storeys::*;
pub use tour::*;

/// Deepest nesting of boolean operands that is read, evaluated or written.
pub const MAX_SHAPE_DEPTH: usize = 24;
/// Most characters of a text that stands in space.
pub const MAX_TEXT3D: usize = 1_000;
/// The font of such a text that names none.
pub const TEXT3D_FONT: &str = "Liberation Sans";
/// Most triangles one stored mesh may have.
pub const MAX_MESH_TRIANGLES: usize = 5_000_000;

fn one() -> f64 {
    1.0
}

/// What an object is, for schedules, layers by discipline, colour coding and hiding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category3d {
    #[default]
    Generic,
    Wall,
    Floor,
    Ceiling,
    Roof,
    Door,
    Window,
    Stair,
    Railing,
    Structure,
    Foundation,
    Furniture,
    Fixture,
    Appliance,
    Lighting,
    ColdWater,
    HotWater,
    Drainage,
    Vent,
    Gas,
    SupplyAir,
    ReturnAir,
    ExhaustAir,
    Electrical,
    Data,
    Site,
    Vegetation,
    Vehicle,
    Decoration,
}

/// A 3D object of the drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Model3d {
    pub name: String,
    pub category: Category3d,
    /// Definition in local coordinates.
    pub shape: Shape3d,
    /// Local to world.
    pub placement: Mat4,
    /// Name of a [`Material3d`] of the drawing or of the built-in library. Empty: the object's
    /// drawing colour with a plain matte finish.
    pub material: String,
    /// Materials of named parts (`"frame"`, `"glass"`, `"legs"`), overriding the defaults.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, String>,
    /// Free data for schedules (mark, manufacturer, cost).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub info: BTreeMap<String, String>,
}

impl Default for Model3d {
    fn default() -> Self {
        Model3d {
            name: String::new(),
            category: Category3d::Generic,
            shape: Shape3d::default(),
            placement: Mat4::IDENTITY,
            material: String::new(),
            parts: BTreeMap::new(),
            info: BTreeMap::new(),
        }
    }
}

/// A closed outline with holes in the local XY plane; bulges make arcs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile3d {
    pub outer: Vec<PolyVertex>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<PolyVertex>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BoolOp {
    #[default]
    Union,
    Subtract,
    Intersect,
}

/// A shape placed in its parent's coordinates.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Placed3d {
    pub shape: Shape3d,
    pub placement: Mat4,
}

/// Triangles as given (imported or edited meshes).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MeshData3d {
    pub points: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// One per point, or empty (computed).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub normals: Vec<[f32; 3]>,
    /// One per point, or empty (computed).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uvs: Vec<[f32; 2]>,
}

/// Where a wall's path runs in its thickness, looking along the path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WallSide {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpeningKind {
    /// A bare hole.
    #[default]
    Hole,
    Door,
    DoubleDoor,
    SlidingDoor,
    GlassSlider,
    GarageDoor,
    Window,
    SlidingWindow,
    AwningWindow,
    FixedWindow,
    /// Swings to both sides; two leaves when it is wide, or with `panels` 2.
    SwingDoor,
    /// Slides along the face of the wall, on a rail over it.
    WallSlidingDoor,
    /// Two or three leaves that slide past each other: one part of the opening is free at a time.
    BypassDoor,
    /// Pairs of leaves that fold against the jambs.
    FoldingDoor,
    /// Many narrow leaves, folded like a bellows.
    AccordionDoor,
    /// Turns about a line inside the opening.
    PivotDoor,
    /// Slats that roll up over the opening.
    RollerDoor,
    /// Bars in a frame, as in a fence.
    Gate,
    /// A sash that turns like a door or leans inward from its lower edge.
    TiltTurnWindow,
    /// Hinged at its lower edge.
    HopperWindow,
    /// Two sashes, one over the other, that slide up and down; with `panels` 1 only the lower one.
    HungWindow,
    /// Blades of glass that turn together.
    LouvreWindow,
}

impl OpeningKind {
    pub fn is_window(self) -> bool {
        use OpeningKind as K;
        matches!(
            self,
            K::Window | K::SlidingWindow | K::AwningWindow | K::FixedWindow | K::TiltTurnWindow | K::HopperWindow | K::HungWindow | K::LouvreWindow
        )
    }

    pub fn is_door(self) -> bool {
        self != OpeningKind::Hole && !self.is_window()
    }

    /// The least [`Opening3d::open`]: -1 where it also opens the other way.
    pub fn least_open(self) -> f64 {
        if matches!(self, OpeningKind::SwingDoor | OpeningKind::TiltTurnWindow) { -1.0 } else { 0.0 }
    }
}

/// A door, window or hole of a wall.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Opening3d {
    pub kind: OpeningKind,
    /// Distance along the wall path to the start of the opening.
    pub offset: f64,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
    /// Hinge at the end of the opening instead of its start.
    pub hinge_end: bool,
    /// Opens to the right of the path instead of its left.
    pub swing_right: bool,
    /// How open it is drawn, 0 closed to 1 fully open. Below 0 (to -1) a door that swings both ways
    /// opens to the other side, and a tilt and turn window leans.
    pub open: f64,
    /// How open each moving part is, in their order along the wall, where they differ from `open`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub each: Vec<f64>,
    /// Panes or leaves; 0 chooses by width.
    pub panels: u32,
    pub mark: String,
}

impl Default for Opening3d {
    fn default() -> Self {
        Opening3d {
            kind: OpeningKind::Hole,
            offset: 0.0,
            width: 0.0,
            height: 0.0,
            sill: 0.0,
            hinge_end: false,
            swing_right: false,
            open: 0.0,
            each: Vec::new(),
            panels: 0,
            mark: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RoofKind {
    #[default]
    Flat,
    Shed,
    Gable,
    Hip,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StairKind {
    #[default]
    Straight,
    LShaped,
    UShaped,
    Spiral,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LightKind {
    #[default]
    Point,
    /// Shines along local -Z.
    Spot,
    /// Rectangle in local XY shining along -Z.
    Area,
    /// Parallel rays along local -Z.
    Sun,
}

/// The definition of a 3D object. Every variant is plain JSON (`{"type": "box", ...}`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Shape3d {
    /// Corner at the origin.
    Box {
        size: Vec3,
    },
    /// A box whose top slopes from full height at x = 0 to zero at x = size.x.
    Wedge {
        size: Vec3,
    },
    /// Cylinder, cone or truncated cone standing on the origin.
    Cylinder {
        radius: f64,
        top_radius: f64,
        height: f64,
    },
    /// Regular pyramid, frustum or prism standing on the origin.
    Pyramid {
        sides: u32,
        radius: f64,
        top_radius: f64,
        height: f64,
    },
    /// Centred on the origin.
    Sphere {
        radius: f64,
    },
    /// Around Z, centred on the origin.
    Torus {
        radius: f64,
        tube: f64,
    },
    /// `taper` is the inward slope of the sides.
    Extrude {
        profile: Profile3d,
        height: f64,
        #[serde(default)]
        taper: f64,
    },
    /// Profile (x = distance from the axis, y = height) turned around Z by `angle`.
    Revolve {
        profile: Profile3d,
        angle: f64,
    },
    /// Profile carried along a path; `corner` rounds the path's corners.
    Sweep {
        profile: Profile3d,
        path: Vec<Vec3>,
        #[serde(default)]
        closed: bool,
        #[serde(default)]
        corner: f64,
    },
    /// Skin through outlines placed in space.
    Loft {
        sections: Vec<LoftSection3d>,
        #[serde(default)]
        ruled: bool,
    },
    Mesh {
        mesh: Arc<MeshData3d>,
    },
    Boolean {
        op: BoolOp,
        base: Box<Placed3d>,
        tools: Vec<Placed3d>,
    },
    Wall {
        path: Vec<PolyVertex>,
        #[serde(default)]
        closed: bool,
        thickness: f64,
        height: f64,
        #[serde(default)]
        side: WallSide,
        #[serde(default)]
        openings: Vec<Opening3d>,
    },
    /// Floor, ceiling, terrace: top face at z = 0, going down by `thickness`.
    Slab {
        profile: Profile3d,
        thickness: f64,
    },
    /// Eaves of the outer face at z = 0. `angle` is the slope, `ridge` the direction of the ridge
    /// (or, for a shed roof, of its low edge) in the plan.
    Roof {
        outline: Vec<PolyVertex>,
        kind: RoofKind,
        angle: f64,
        overhang: f64,
        thickness: f64,
        ridge: f64,
    },
    /// Climbs from the origin along +Y.
    Stair {
        kind: StairKind,
        width: f64,
        height: f64,
        run: f64,
        steps: u32,
        #[serde(default)]
        railing: bool,
    },
    Railing {
        path: Vec<Vec3>,
        height: f64,
        #[serde(default)]
        glass: bool,
    },
    /// Round pipe, conduit or cable; rectangular duct when `size` has a height.
    Run {
        path: Vec<Vec3>,
        size: Vec2,
        #[serde(default)]
        corner: f64,
    },
    /// An object of the component library, by id (`"chair.dining"`), sized by `params`.
    Component {
        id: String,
        #[serde(default)]
        params: BTreeMap<String, f64>,
    },
    /// `power` in watts of light; `color` linear RGB; `size` of an area light, or the radius in x;
    /// `angle` the full cone of a spot, `blend` its soft edge 0..1.
    Light {
        kind: LightKind,
        power: f64,
        color: [f32; 3],
        #[serde(default)]
        size: Vec2,
        #[serde(default)]
        angle: f64,
        #[serde(default)]
        blend: f64,
    },
    /// Storeys round an outline with their windows: see [`Building3d`].
    Building {
        #[serde(flatten)]
        rule: Box<Building3d>,
    },
    /// Letters in space, read from +Y: their back on y = 0, the baseline of the last line on z = 0.
    /// `height` is that of a capital letter and `spacing` 1 the usual one. `radius` sets them along
    /// a round front: in front of it above zero, on its inside below.
    Text {
        text: String,
        #[serde(default)]
        font: String,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        height: f64,
        depth: f64,
        #[serde(default = "one")]
        spacing: f64,
        #[serde(default)]
        align: TextAlign3d,
        #[serde(default)]
        radius: f64,
    },
    /// Looks along local -Z with +Y up. `fov` is horizontal; `ortho` > 0 is an orthographic width.
    Camera {
        fov: f64,
        #[serde(default)]
        ortho: f64,
        #[serde(default = "one")]
        exposure: f64,
    },
    /// A camera that moves from stop to stop: how is decided by `bidcad_scene::tour::Motion`.
    Tour {
        stops: Vec<TourStop3d>,
        /// After the last stop it goes back to the first one.
        #[serde(default)]
        closed: bool,
        /// What else changes with time: light, exposure.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tracks: Vec<Track3d>,
        /// What a flight was asked for, so that it can be planned again: places and lengths as the stops have them.
        #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
        plan: serde_json::Value,
        /// Fields of a newer version.
        #[serde(flatten)]
        other: BTreeMap<String, serde_json::Value>,
    },
}

/// What the storeys of a building show outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Front3d {
    #[default]
    Windows,
    /// Glass from end to end between bands of wall.
    Ribbon,
    /// Glass before the floors, with a grid of bars.
    Curtain,
    /// A deep grid of piers and beams with glass behind it.
    Grid,
}

/// The ground floor of a building.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ground3d {
    #[default]
    Shops,
    /// As the storeys over it.
    Same,
    Blind,
}

/// Mouldings round a building.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Bands3d {
    None,
    /// Over the ground floor and at the top of every tier.
    #[default]
    Tiers,
    /// At every floor too.
    Floors,
}

/// Storeys with one outline: that of the tier below, set back by `inset`, or one of their own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tier3d {
    pub floors: u32,
    pub inset: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<Vec<PolyVertex>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub front: Option<Front3d>,
}

/// A building by rule, its ground at z = 0. A size of zero is chosen by the rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Building3d {
    pub profile: Profile3d,
    /// From the ground up.
    pub tiers: Vec<Tier3d>,
    pub floor_height: f64,
    pub ground_height: f64,
    pub front: Front3d,
    pub ground: Ground3d,
    /// From the middle of a window to that of the next.
    pub bay: f64,
    /// Share of the shops with an awning, 0 to 1.
    pub awnings: f64,
    /// Names of the shops from the first side of the outline on, with `|` between them; nothing between two
    /// is a shop without a sign. The shops after the last one get words of the program.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub names: String,
    pub window_width: f64,
    pub window_height: f64,
    pub sill: f64,
    pub bands: Bands3d,
    /// Height of the wall round its roofs.
    pub parapet: f64,
    /// Machines on its roof.
    pub plant: bool,
    /// Share of the windows with light, 0 to 1, and which ones.
    pub lit: f64,
    pub seed: f64,
    /// How old and lived in, 0 to 1: air conditioners in its windows and, from the middle on, fire escapes
    /// before houses of a few storeys.
    pub age: f64,
    /// For buildings far away: flat windows, no bars and no awnings.
    pub simple: bool,
    /// A point near every front without windows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blind: Vec<Vec2>,
}

impl Default for Building3d {
    fn default() -> Self {
        Building3d {
            profile: Profile3d::default(),
            tiers: Vec::new(),
            floor_height: 3.4,
            ground_height: 4.5,
            front: Front3d::Windows,
            ground: Ground3d::Shops,
            bay: 0.0,
            awnings: 0.35,
            names: String::new(),
            window_width: 0.0,
            window_height: 0.0,
            sill: 0.0,
            bands: Bands3d::Tiers,
            parapet: 1.0,
            plant: true,
            lit: 0.0,
            seed: 1.0,
            age: 0.0,
            simple: false,
            blind: Vec::new(),
        }
    }
}

impl Building3d {
    /// Height of its last roof.
    pub fn height(&self) -> f64 {
        let storeys: u64 = self.tiers.iter().map(|t| u64::from(t.floors)).sum();
        self.ground_height + self.floor_height * storeys.saturating_sub(1) as f64
    }
}

/// Which end of its lines stands on the origin of a text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign3d {
    Left,
    #[default]
    Center,
    Right,
}

impl Default for Shape3d {
    fn default() -> Self {
        Shape3d::Box { size: Vec3::new(1.0, 1.0, 1.0) }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LoftSection3d {
    pub outline: Vec<PolyVertex>,
    pub placement: Mat4,
}

/// Procedural surface pattern of a material, evaluated the same way by every renderer and baked
/// to images for other programs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Pattern3d {
    #[default]
    None,
    WoodPlanks,
    WoodGrain,
    Tiles,
    Bricks,
    Marble,
    Concrete,
    Plaster,
    Fabric,
    Grass,
    Gravel,
    Water,
    Brushed,
}

/// A physically based material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Material3d {
    pub name: String,
    /// sRGB, 0..1.
    pub color: [f32; 3],
    /// Second colour of the pattern (grout, dark grain), sRGB.
    pub color2: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    /// 1 opaque, 0 invisible.
    pub opacity: f32,
    /// 0..1: how much light passes through, as in glass and water.
    pub transmission: f32,
    pub ior: f32,
    pub clearcoat: f32,
    /// Emitted colour (sRGB) and strength.
    pub emission: [f32; 3],
    pub emission_strength: f32,
    pub pattern: Pattern3d,
    /// Size of one pattern repeat in metres (plank or tile width, length).
    pub pattern_size: [f32; 2],
    pub bump: f32,
    /// 0..1: soft light at grazing angles, as on velvet and wool.
    #[serde(skip_serializing_if = "is_none")]
    pub sheen: f32,
    /// -1..1: the reflection is drawn out across the lines of a brush: above 0 they run along the
    /// length of the piece, below 0 across it.
    #[serde(skip_serializing_if = "is_none")]
    pub anisotropy: f32,
    /// 0..1: share of the light that shines through a leaf, a curtain or a lamp shade.
    #[serde(skip_serializing_if = "is_none")]
    pub thin: f32,
    /// Roughness of the clear coat.
    #[serde(skip_serializing_if = "is_usual_coat")]
    pub coat_roughness: f32,
    /// 0..1: colours that change with the angle, as on soap and mother-of-pearl.
    #[serde(skip_serializing_if = "is_none")]
    pub iridescence: f32,
    /// What lies on it, from the bottom up; at most [`MAX_LAYERS`] are drawn.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer3d>,
}

/// Roughness of a clear coat that does not say it.
pub const COAT_ROUGHNESS: f32 = 0.08;

fn is_none(v: &f32) -> bool {
    *v == 0.0
}
fn is_usual_coat(v: &f32) -> bool {
    *v == COAT_ROUGHNESS
}

impl Default for Material3d {
    fn default() -> Self {
        Material3d {
            name: String::new(),
            color: [0.8, 0.8, 0.8],
            color2: [0.6, 0.6, 0.6],
            roughness: 0.6,
            metallic: 0.0,
            opacity: 1.0,
            transmission: 0.0,
            ior: 1.45,
            clearcoat: 0.0,
            emission: [0.0; 3],
            emission_strength: 0.0,
            pattern: Pattern3d::None,
            pattern_size: [1.0, 1.0],
            bump: 0.0,
            sheen: 0.0,
            anisotropy: 0.0,
            thin: 0.0,
            coat_roughness: COAT_ROUGHNESS,
            iridescence: 0.0,
            layers: Vec::new(),
        }
    }
}

/// A storey of the building.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Level3d {
    pub name: String,
    /// Finished floor, drawing units.
    pub elevation: f64,
    /// Floor to floor, drawing units.
    pub height: f64,
}

/// Sun, sky, ground, levels and render settings of a drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Scene3d {
    pub sun: bool,
    /// Clockwise from north, radians.
    pub sun_azimuth: f64,
    pub sun_altitude: f64,
    /// 1 is a clear day.
    pub sun_strength: f64,
    pub sky_strength: f64,
    /// Direction of north in the plan, counter-clockwise from +X, radians.
    pub north: f64,
    pub ground: bool,
    /// Metres in the scene (z of the drawing times metres per unit).
    pub ground_level: f64,
    pub ground_material: String,
    /// Photographic exposure in stops.
    pub exposure: f64,
    /// What is done with the light of its pictures; cameras and animations may have their own
    /// ([`Model3d::grade`]).
    #[serde(skip_serializing_if = "Grade3d::is_plain")]
    pub grade: Grade3d,
    /// Handle of the active camera (hex), or empty.
    pub camera: String,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    /// Lowest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<Level3d>,
    /// Name of the level new objects stand on; empty: elevation 0.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub current_level: String,
    /// What was made from the floor plan of the drawing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_plan: Option<Arc<FromPlan3d>>,
    /// The storeys of the building whose plans are in the drawing. `None`: not looked at yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storeys: Option<Arc<Storeys3d>>,
}

impl Default for Scene3d {
    fn default() -> Self {
        Scene3d {
            sun: true,
            sun_azimuth: 220f64.to_radians(),
            sun_altitude: 42f64.to_radians(),
            sun_strength: 1.0,
            sky_strength: 1.0,
            north: std::f64::consts::FRAC_PI_2,
            ground: true,
            ground_level: 0.0,
            ground_material: "grass".into(),
            exposure: 0.0,
            grade: Grade3d::default(),
            camera: String::new(),
            width: 1600,
            height: 900,
            samples: 128,
            levels: Vec::new(),
            current_level: String::new(),
            from_plan: None,
            storeys: None,
        }
    }
}

impl Shape3d {
    /// Plain name for lists and the Properties palette.
    pub fn type_name(&self) -> &'static str {
        match self {
            Shape3d::Box { .. } => "Box",
            Shape3d::Wedge { .. } => "Wedge",
            Shape3d::Cylinder { .. } => "Cylinder",
            Shape3d::Pyramid { .. } => "Pyramid",
            Shape3d::Sphere { .. } => "Sphere",
            Shape3d::Torus { .. } => "Torus",
            Shape3d::Extrude { .. } => "Extrusion",
            Shape3d::Revolve { .. } => "Revolution",
            Shape3d::Sweep { .. } => "Sweep",
            Shape3d::Loft { .. } => "Loft",
            Shape3d::Mesh { .. } => "Mesh",
            Shape3d::Boolean { .. } => "Combined Solid",
            Shape3d::Wall { .. } => "Wall",
            Shape3d::Slab { .. } => "Slab",
            Shape3d::Roof { .. } => "Roof",
            Shape3d::Stair { .. } => "Stair",
            Shape3d::Railing { .. } => "Railing",
            Shape3d::Run { .. } => "Pipe or Duct",
            Shape3d::Component { .. } => "Component",
            Shape3d::Light { .. } => "Light",
            Shape3d::Text { .. } => "Text",
            Shape3d::Building { .. } => "Building",
            Shape3d::Camera { .. } => "Camera",
            Shape3d::Tour { .. } => "Camera Tour",
        }
    }

    /// The object's outline seen from above, in local coordinates: closed or open polylines for
    /// selection, snapping and the plan view. Empty when the plan needs the evaluated mesh (the
    /// scene crate supplies it).
    pub fn plan_outline(&self) -> Vec<(Vec<PolyVertex>, bool)> {
        let v = |x: f64, y: f64, bulge: f64| PolyVertex { p: Vec2::new(x, y), bulge, start_width: 0.0, end_width: 0.0 };
        let circle = |r: f64| vec![(vec![v(-r, 0.0, 1.0), v(r, 0.0, 1.0)], true)];
        let line = |p: &[Vec3]| vec![(p.iter().map(|q| v(q.x, q.y, 0.0)).collect::<Vec<_>>(), false)];
        match self {
            Shape3d::Box { size } | Shape3d::Wedge { size } => {
                vec![(vec![v(0.0, 0.0, 0.0), v(size.x, 0.0, 0.0), v(size.x, size.y, 0.0), v(0.0, size.y, 0.0)], true)]
            }
            Shape3d::Cylinder { radius, top_radius, .. } => circle(radius.max(*top_radius)),
            Shape3d::Sphere { radius } => circle(*radius),
            Shape3d::Torus { radius, tube } => circle(radius + tube),
            Shape3d::Extrude { profile, .. } | Shape3d::Slab { profile, .. } => {
                std::iter::once(&profile.outer).chain(&profile.holes).map(|l| (l.clone(), true)).collect()
            }
            // Its walls on the ground and the outlines given for its tiers.
            Shape3d::Building { rule: b } => {
                let own = b.tiers.iter().filter_map(|t| t.outline.as_ref());
                std::iter::once(&b.profile.outer).chain(&b.profile.holes).chain(own).map(|l| (l.clone(), true)).collect()
            }
            Shape3d::Wall { path, closed, .. } => vec![(path.clone(), *closed)],
            Shape3d::Roof { outline, .. } => vec![(outline.clone(), true)],
            Shape3d::Railing { path, .. } | Shape3d::Run { path, .. } => line(path),
            Shape3d::Tour { stops, .. } if stops.len() > 1 => line(&stops.iter().map(|s| s.position).collect::<Vec<_>>()),
            Shape3d::Stair { kind: StairKind::Straight, width, run, .. } => {
                vec![(vec![v(0.0, 0.0, 0.0), v(*width, 0.0, 0.0), v(*width, *run, 0.0), v(0.0, *run, 0.0)], true)]
            }
            _ => Vec::new(),
        }
    }
}

/// The area between two parallels of a path, `left` and `right` of it.
fn band(path: &[PolyVertex], closed: bool, left: f64, right: f64) -> Vec<(Vec<PolyVertex>, bool)> {
    let line = Polyline { vertices: path.to_vec(), closed };
    if path.len() < 2 || left == right {
        return vec![(line.vertices, closed)];
    }
    let (l, mut r) = (parallel(path, closed, left), parallel(path, closed, right));
    if closed {
        return vec![(l, true), (r, true)];
    }
    // Back along the other side: the bulge belongs to the vertex a stretch now starts from.
    let bulges: Vec<f64> = r.iter().rev().skip(1).map(|v| -v.bulge).chain([0.0]).collect();
    r.reverse();
    r.iter_mut().zip(bulges).for_each(|(v, b)| v.bulge = b);
    let mut out = l;
    if let Some(v) = out.last_mut() {
        v.bulge = 0.0;
    }
    out.extend(r);
    vec![(out, true)]
}

/// A path moved `d` to its left, its corners kept.
fn parallel(path: &[PolyVertex], closed: bool, d: f64) -> Vec<PolyVertex> {
    let n = path.len();
    // Direction at the start and at the end of the stretch from a vertex to the next.
    let ends = |i: usize| -> Option<(Vec2, Vec2)> {
        if i + 1 >= n && !closed {
            return None;
        }
        let (a, b) = (path.get(i % n)?, path.get((i + 1) % n)?);
        let c = (b.p - a.p).normalized();
        let half = 2.0 * a.bulge.atan();
        (c != Vec2::ZERO).then(|| (c.rotate(-half), c.rotate(half)))
    };
    path.iter()
        .enumerate()
        .map(|(i, v)| {
            let before = if i > 0 {
                ends(i - 1)
            } else if closed {
                ends(n - 1)
            } else {
                None
            };
            let (a, b) = (before.map(|e| e.1), ends(i).map(|e| e.0));
            let (a, b) = (a.or(b).unwrap_or(Vec2::X).perp(), b.or(a).unwrap_or(Vec2::X).perp());
            let open = 1.0 + a.dot(b);
            // A turn back on itself has no corner to keep.
            let by = if open > 0.05 { (a + b) * (d / open) } else { a * d };
            PolyVertex { p: v.p + by, ..*v }
        })
        .collect()
}

/// Convex hull, counter-clockwise.
fn hull(mut pts: Vec<Vec2>) -> Vec<Vec2> {
    pts.retain(|p| p.is_finite());
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a == b);
    if pts.len() < 3 {
        return pts;
    }
    let half = |it: &mut dyn Iterator<Item = Vec2>| {
        let mut out: Vec<Vec2> = Vec::new();
        for p in it {
            while let [.., a, b] = out.as_slice()
                && (*b - *a).cross(p - *b) <= 0.0
            {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut lower = half(&mut pts.iter().copied());
    lower.extend(half(&mut pts.iter().rev().copied()));
    lower
}

/// Most tools of a combined solid that are looked at, and most points of a mesh.
const MAX_LOOKED_AT: usize = 1000;

impl Shape3d {
    /// Calls `f` with this shape and every shape it is combined from.
    pub fn each(&self, f: &mut dyn FnMut(&Shape3d)) {
        self.each_at(0, f);
    }

    fn each_at(&self, depth: usize, f: &mut dyn FnMut(&Shape3d)) {
        f(self);
        if let Shape3d::Boolean { base, tools, .. } = self
            && depth < MAX_SHAPE_DEPTH
        {
            std::iter::once(base.as_ref()).chain(tools).for_each(|p| p.shape.each_at(depth + 1, f));
        }
    }

    /// The box around a building, and that around a text, near enough without its font.
    pub fn about(&self) -> Option<(Vec3, Vec3)> {
        let (Shape3d::Text { .. } | Shape3d::Building { .. }) = self else { return None };
        let (lo, hi) = self.heights();
        let b = self.local_footprint().into_iter().map(|(vertices, closed)| Polyline { vertices, closed }.bounds()).reduce(|a, b| a.union(&b))?;
        Some((b.min.to3(lo), b.max.to3(hi)))
    }

    /// Everything the shape covers in the plan of its own coordinates: a wall with its thickness,
    /// a component by its box, a pipe by its width. [`Shape3d::plan_outline`] is the path alone.
    fn local_footprint(&self) -> Vec<(Vec<PolyVertex>, bool)> {
        let v = |x: f64, y: f64| PolyVertex::new(Vec2::new(x, y));
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64| vec![(vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)], true)];
        let circle = |r: f64| vec![(vec![PolyVertex::with_bulge(Vec2::new(-r, 0.0), 1.0), PolyVertex::with_bulge(Vec2::new(r, 0.0), 1.0)], true)];
        let along = |path: &[Vec3], closed: bool, half: f64| {
            let mut flat: Vec<PolyVertex> = Vec::with_capacity(path.len());
            for p in path {
                if !flat.last().is_some_and(|l| l.p.near(p.xy(), 1e-9)) {
                    flat.push(PolyVertex::new(p.xy()));
                }
            }
            match flat.as_slice() {
                [only] if half > 0.0 => rect(only.p.x - half, only.p.y - half, only.p.x + half, only.p.y + half),
                _ => band(&flat, closed && flat.len() > 2, half, -half),
            }
        };
        let reach = |p: &Profile3d| p.outer.iter().map(|v| v.p.x.abs()).fold(0.0, f64::max);
        match self {
            Shape3d::Wall { path, closed, thickness, side, .. } => {
                let (l, r) = match side {
                    WallSide::Left => (0.0, -thickness),
                    WallSide::Center => (thickness / 2.0, -thickness / 2.0),
                    WallSide::Right => (*thickness, 0.0),
                };
                band(path, *closed, l, r)
            }
            Shape3d::Roof { outline, overhang, .. } => {
                let area: f64 = outline.iter().zip(outline.iter().cycle().skip(1)).map(|(a, b)| a.p.cross(b.p)).sum();
                vec![(parallel(outline, true, if area > 0.0 { -overhang } else { *overhang }), true)]
            }
            Shape3d::Run { path, size, .. } => along(path, false, size.x / 2.0),
            Shape3d::Sweep { profile, path, closed, .. } => along(path, *closed, reach(profile)),
            Shape3d::Revolve { profile, .. } => circle(reach(profile)),
            Shape3d::Pyramid { radius, top_radius, .. } => circle(radius.max(*top_radius)),
            Shape3d::Stair { kind, width, run, .. } => match kind {
                StairKind::Straight => rect(0.0, 0.0, *width, *run),
                StairKind::LShaped => rect(0.0, 0.0, width + run / 2.0, run / 2.0 + width),
                StairKind::UShaped => rect(0.0, 0.0, 2.0 * width, run / 2.0 + width),
                StairKind::Spiral => circle(*width),
            },
            Shape3d::Component { params, .. } => {
                let side = |k: &str| params.get(k).copied().filter(|v| v.is_finite() && *v > 0.0);
                match (side("w"), side("d")) {
                    (Some(w), Some(d)) => rect(-w / 2.0, 0.0, w / 2.0, d),
                    // Every size is stored when a component is made; without them only its point is known.
                    _ => Vec::new(),
                }
            }
            Shape3d::Building { rule } => {
                std::iter::once(&rule.profile.outer).chain(rule.tiers.iter().filter_map(|t| t.outline.as_ref())).map(|o| (o.clone(), true)).collect()
            }
            // The letters themselves need their font, which the document does not have.
            Shape3d::Text { text, height, depth, spacing, align, radius, .. } => {
                let w = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * height * spacing;
                let (a, b) = match align {
                    TextAlign3d::Left => (-w, 0.0),
                    TextAlign3d::Center => (-w / 2.0, w / 2.0),
                    TextAlign3d::Right => (0.0, w),
                };
                if *radius == 0.0 {
                    return rect(a, 0.0, b, *depth);
                }
                let r = radius.abs();
                let turn = (a.abs().max(b) / r).min(std::f64::consts::PI);
                let side = |v: f64| v.signum() * if v == 0.0 { 0.0 } else { r * turn.min(std::f64::consts::FRAC_PI_2).sin() + depth };
                let back = radius * (turn.cos() - 1.0);
                rect(side(a), back.min(0.0) - depth, side(b), back.max(0.0) + depth)
            }
            Shape3d::Mesh { mesh } => {
                let (mut lo, mut hi) = (Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
                for [x, y, _] in &mesh.points {
                    let p = Vec2::new(f64::from(*x), f64::from(*y));
                    if p.is_finite() {
                        lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
                        hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
                    }
                }
                if lo.x <= hi.x { rect(lo.x, lo.y, hi.x, hi.y) } else { Vec::new() }
            }
            Shape3d::Light { kind: LightKind::Area, size, .. } if size.x > 0.0 => {
                let h = Vec2::new(size.x / 2.0, if size.y > 0.0 { size.y } else { size.x } / 2.0);
                rect(-h.x, -h.y, h.x, h.y)
            }
            other => other.plan_outline(),
        }
    }

    /// Lowest and highest point of a shape in its own coordinates, where a tilt would show it.
    fn heights(&self) -> (f64, f64) {
        match self {
            Shape3d::Box { size } | Shape3d::Wedge { size } => (0.0, size.z),
            Shape3d::Cylinder { height, .. }
            | Shape3d::Pyramid { height, .. }
            | Shape3d::Extrude { height, .. }
            | Shape3d::Wall { height, .. }
            | Shape3d::Stair { height, .. } => (0.0, *height),
            Shape3d::Sphere { radius } => (-radius, *radius),
            Shape3d::Torus { tube, .. } => (-tube, *tube),
            Shape3d::Slab { thickness, .. } => (-thickness, 0.0),
            Shape3d::Component { params, .. } => (0.0, params.get("h").copied().unwrap_or(0.0)),
            Shape3d::Building { rule } => (0.0, rule.height() + rule.parapet.max(0.0)),
            Shape3d::Text { text, height, .. } => (-0.3 * height, height * (1.6 * text.lines().count().max(1) as f64 - 0.3)),
            Shape3d::Mesh { mesh } => {
                let z = mesh.points.iter().map(|p| f64::from(p[2])).filter(|z| z.is_finite());
                z.fold((0.0, 0.0), |(a, b), z| (f64::min(a, z), f64::max(b, z)))
            }
            Shape3d::Revolve { profile, .. } => profile.outer.iter().map(|v| v.p.y).fold((0.0, 0.0), |(a, b), y| (f64::min(a, y), f64::max(b, y))),
            _ => (0.0, 0.0),
        }
    }

    fn footprint_under(&self, m: &Mat4, depth: usize, out: &mut Vec<(Vec<PolyVertex>, bool)>) {
        if depth > MAX_SHAPE_DEPTH {
            return;
        }
        match self {
            Shape3d::Boolean { op, base, tools } => {
                base.shape.footprint_under(&m.mul(&base.placement), depth + 1, out);
                // What is cut away covers nothing, and an intersection is inside its base.
                if *op == BoolOp::Union {
                    for t in tools.iter().take(MAX_LOOKED_AT) {
                        t.shape.footprint_under(&m.mul(&t.placement), depth + 1, out);
                    }
                }
                return;
            }
            Shape3d::Loft { sections, .. } => {
                for c in sections.iter().take(MAX_LOOKED_AT) {
                    let t = m.mul(&c.placement);
                    let pts = c.outline.iter().map(|v| PolyVertex { p: t.apply(v.p.to3(0.0)).xy(), bulge: 0.0, ..*v }).collect();
                    out.push((pts, true));
                }
                return;
            }
            _ => {}
        }
        let r = &m.m;
        let size = r[0][0].abs().max(r[0][1].abs()).max(r[1][0].abs()).max(r[1][1].abs()).max(1e-300);
        let upright = [r[2][0], r[2][1], r[0][2], r[1][2]].iter().all(|v| v.abs() <= 1e-9 * size);
        if upright {
            let mirror = r[0][0] * r[1][1] - r[0][1] * r[1][0] < 0.0;
            for (mut vs, closed) in self.local_footprint() {
                for v in &mut vs {
                    v.p = m.apply(v.p.to3(0.0)).xy();
                    v.bulge = if mirror { -v.bulge } else { v.bulge };
                }
                out.push((vs, closed));
            }
            return;
        }
        // Leaning: the shadow of its lower and its upper face.
        let (lo, hi) = self.heights();
        let mut pts = Vec::new();
        for (vertices, closed) in self.local_footprint() {
            let l = Polyline { vertices, closed };
            let b = l.bounds();
            for p in l.tessellate(((b.width() + b.height()) * 1e-3).max(1e-9)) {
                pts.extend([m.apply(p.to3(lo)).xy(), m.apply(p.to3(hi)).xy()]);
            }
        }
        let h = hull(pts);
        if h.len() > 1 {
            out.push((h.into_iter().map(PolyVertex::new).collect(), true));
        }
    }
}

impl Model3d {
    /// What the object covers in the plan of the drawing, as outlines and open lines.
    pub fn footprint(&self) -> Vec<(Vec<PolyVertex>, bool)> {
        let mut out = Vec::new();
        self.shape.footprint_under(&self.placement, 0, &mut out);
        out
    }

    pub fn new(name: impl Into<String>, category: Category3d, shape: Shape3d) -> Self {
        Model3d { name: name.into(), category, shape, ..Model3d::default() }
    }

    /// Insertion point in the world.
    pub fn origin(&self) -> Vec3 {
        self.placement.apply(Vec3::ZERO)
    }

    /// Apply a plan transform. A uniform plan scale scales heights too.
    pub fn transform(&mut self, m: &Mat3) {
        let mut t = Mat4::from_mat3(m);
        t.m[2][2] = m.scale_factor();
        self.placement = t.mul(&self.placement);
    }
}
