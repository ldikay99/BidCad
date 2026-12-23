//! Scene data shared by every consumer.

use std::sync::Arc;

use bidcad_doc::{Category3d, Handle, LightKind, Material3d, Scene3d};
use bidcad_geom::{Mat4, Vec2, Vec3};

pub use crate::tour::SceneTour;

/// Triangles ready to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneMesh {
    pub positions: Vec<[f32; 3]>,
    /// Unit length, one per position.
    pub normals: Vec<[f32; 3]>,
    /// In metres on the surface (materials divide by their pattern size), one per position.
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub parts: Vec<MeshPart>,
    /// Feature edges (sharp and open) as pairs of points, for edge display and line drawings.
    pub edges: Vec<[[f32; 3]; 2]>,
}

/// A run of `indices` with one material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshPart {
    /// Part name of the definition (`"glass"`), empty for the body.
    pub name: String,
    pub start: u32,
    pub count: u32,
    /// Index in [`Scene::materials`].
    pub material: u32,
}

/// One object of the drawing. Several nodes may share a mesh (repeated chairs, block references).
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    /// The drawing entity it comes from (the outermost block reference for block contents).
    pub handle: Handle,
    pub layer: String,
    pub category: Category3d,
    /// Index in [`Scene::meshes`].
    pub mesh: u32,
    /// Mesh to scene, metres.
    pub transform: Mat4,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneLight {
    pub name: String,
    pub handle: Handle,
    pub kind: LightKind,
    /// Shines along local -Z.
    pub transform: Mat4,
    /// Watts of light; W/m2 for a sun.
    pub power: f64,
    /// Linear RGB.
    pub color: [f32; 3],
    /// Metres.
    pub size: [f64; 2],
    pub angle: f64,
    pub blend: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneCamera {
    pub name: String,
    pub handle: Handle,
    /// Looks along local -Z, +Y up.
    pub transform: Mat4,
    /// Horizontal, radians.
    pub fov: f64,
    /// Orthographic width in metres, 0 for perspective.
    pub ortho: f64,
    pub exposure: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub meshes: Vec<Arc<SceneMesh>>,
    pub nodes: Vec<Node>,
    pub materials: Vec<Material3d>,
    pub lights: Vec<SceneLight>,
    pub cameras: Vec<SceneCamera>,
    /// Cameras that move, in the order of the drawing.
    pub tours: Vec<SceneTour>,
    pub settings: Scene3d,
    /// Lowest and highest corner in metres; `None` for an empty scene.
    pub bounds: Option<(Vec3, Vec3)>,
    /// Where the ground plane is left out (pools, light wells, basements): closed outlines in
    /// metres, counter-clockwise, that do not overlap.
    pub ground_openings: Vec<Vec<Vec2>>,
    /// Objects that could not be evaluated, with the reason in plain English.
    pub problems: Vec<(Handle, String)>,
    /// The moment shown, seconds: layers of materials that move ([`crate::layer`]) are where they
    /// are then. The same moment always gives the same picture.
    pub time: f64,
}
