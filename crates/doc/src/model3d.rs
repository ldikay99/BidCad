//! The 3D model objects of a drawing (ADR-0007).
//!
//! A [`Model3d`] entity keeps the *definition* of a 3D object (a wall with its openings, an
//! extrusion, a chair of the component library, a lamp, a camera), never its triangles: the
//! `bidcad-scene` crate evaluates definitions into meshes. Lengths are drawing units, angles
//! radians, +Z up. In local coordinates a component stands on z = 0 with its back on y = 0 and
//! its front facing +Y.

use std::{collections::BTreeMap, sync::Arc};

use bidcad_geom::{Mat3, Mat4, PolyVertex, Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Deepest nesting of boolean operands that is read, evaluated or written.
pub const MAX_SHAPE_DEPTH: usize = 24;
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
    /// How open it is drawn, 0 closed to 1 fully open.
    pub open: f64,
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
    /// Looks along local -Z with +Y up. `fov` is horizontal; `ortho` > 0 is an orthographic width.
    Camera {
        fov: f64,
        #[serde(default)]
        ortho: f64,
        #[serde(default = "one")]
        exposure: f64,
    },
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
            camera: String::new(),
            width: 1600,
            height: 900,
            samples: 128,
            levels: Vec::new(),
            current_level: String::new(),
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
            Shape3d::Camera { .. } => "Camera",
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
            Shape3d::Wall { path, closed, .. } => vec![(path.clone(), *closed)],
            Shape3d::Roof { outline, .. } => vec![(outline.clone(), true)],
            Shape3d::Railing { path, .. } | Shape3d::Run { path, .. } => line(path),
            Shape3d::Stair { kind: StairKind::Straight, width, run, .. } => {
                vec![(vec![v(0.0, 0.0, 0.0), v(*width, 0.0, 0.0), v(*width, *run, 0.0), v(0.0, *run, 0.0)], true)]
            }
            _ => Vec::new(),
        }
    }
}

impl Model3d {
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
