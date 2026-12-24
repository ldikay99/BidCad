//! Scene data shared by every consumer.

use std::sync::Arc;

use bidcad_doc::{Category3d, Handle, LightKind, Material3d, Scene3d};
use bidcad_geom::{Mat4, Vec2, Vec3};

use crate::moving::{Mover, Piece};
pub use crate::tour::SceneTour;

/// A list that meshes have in common: a copy of it takes no room, and one that is changed becomes a list of its own.
#[derive(Clone, Debug)]
pub struct Shared<T>(Arc<Vec<T>>);

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Shared(Arc::default())
    }
}

impl<T> From<Vec<T>> for Shared<T> {
    fn from(v: Vec<T>) -> Self {
        Shared(Arc::new(v))
    }
}

impl<T> FromIterator<T> for Shared<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        iter.into_iter().collect::<Vec<T>>().into()
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        Arc::make_mut(&mut self.0)
    }
}

impl<'a, T> IntoIterator for &'a Shared<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut Shared<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        Arc::make_mut(&mut self.0).iter_mut()
    }
}

/// Triangles ready to draw. A copy with other materials has its triangles in common with the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneMesh {
    pub positions: Shared<[f32; 3]>,
    /// Unit length, one per position.
    pub normals: Shared<[f32; 3]>,
    /// In metres on the surface (materials divide by their pattern size), one per position.
    pub uvs: Shared<[f32; 2]>,
    pub indices: Shared<u32>,
    pub parts: Vec<MeshPart>,
    /// Feature edges (sharp and open) as pairs of points, for edge display and line drawings.
    pub edges: Shared<[[f32; 3]; 2]>,
    /// What can be opened, closed or switched in it.
    pub movers: Shared<Mover>,
    /// What moves with them.
    pub pieces: Shared<Piece>,
}

/// Which triangles a mesh has, whatever its materials: see [`SceneMesh::form`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Form {
    lists: [usize; 7],
    parts: Vec<(u32, u32)>,
}

impl SceneMesh {
    /// The same for meshes that differ in nothing but materials and names of parts, because they have their lists
    /// in common, what moves in them included. It holds as long as one of them is there.
    pub fn form(&self) -> Form {
        // Lists with nothing in them are all the same.
        fn at<T>(list: &Shared<T>) -> usize {
            if list.is_empty() { 0 } else { Arc::as_ptr(&list.0).cast::<()>() as usize }
        }
        Form {
            lists: [at(&self.positions), at(&self.normals), at(&self.uvs), at(&self.indices), at(&self.edges), at(&self.movers), at(&self.pieces)],
            parts: self.parts.iter().map(|p| (p.start, p.count)).collect(),
        }
    }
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
    /// Metres from the eye to the plane that is sharp.
    pub focus: f64,
    /// Radius of the opening of the lens in metres; 0: all is sharp.
    pub opening: f64,
}

/// The shape (width over height) a camera of the drawing is taken to show: it stores how wide it sees,
/// not how tall.
pub const SAVED_SHAPE: f64 = 4.0 / 3.0;

/// How much of what a view of the shape `view` sees across is in a picture of the shape `shape`: a
/// narrower one is the middle of the view, as tall as it, and does not see more above and below. 1 for
/// all others.
pub fn share_across(shape: f64, view: f64) -> f64 {
    let k = shape / view;
    if shape > 0.0 && view > 0.0 && k.is_finite() && k < 1.0 { k } else { 1.0 }
}

impl SceneCamera {
    /// Sees what belongs into a picture of the shape `shape` when its view has the shape `view`: see
    /// [`share_across`].
    pub fn narrow(&mut self, shape: f64, view: f64) {
        let k = share_across(shape, view);
        if k < 1.0 {
            self.ortho *= k;
            self.fov = 2.0 * ((self.fov / 2.0).tan() * k).atan();
        }
    }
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
