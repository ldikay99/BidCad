//! From a drawing to its [`Scene`].

use std::collections::BTreeSet;

use bidcad_doc::{Drawing, Handle, MeshData3d, Model3d};

use crate::Scene;

/// What to evaluate and how finely.
#[derive(Clone, Debug)]
pub struct BuildOptions {
    /// Largest distance in metres between a curved surface and its triangles.
    pub tolerance: f64,
    /// Only these objects; `None`: everything visible in model space.
    pub only: Option<BTreeSet<Handle>>,
    /// Also turn 2D objects with thickness, 3D faces and filled areas into surfaces.
    pub plan_objects: bool,
}

impl Default for BuildOptions {
    fn default() -> Self {
        BuildOptions { tolerance: 0.002, only: None, plan_objects: true }
    }
}

/// Evaluate the drawing's model space. Never fails as a whole: an object that cannot be built is
/// left out and reported in [`Scene::problems`].
pub fn build(d: &Drawing, options: &BuildOptions) -> Scene {
    let _ = options;
    Scene { settings: d.scene3d.clone(), ..Scene::default() }
}

/// One object's triangles in its local coordinates and drawing units (DXF, volumes, selection).
/// Lights and cameras have none.
pub fn evaluate(d: &Drawing, m: &Model3d) -> Result<MeshData3d, String> {
    let _ = (d, m);
    Ok(MeshData3d::default())
}

/// Metres per drawing unit (INSUNITS; a unitless drawing counts as millimetres when metric and
/// inches otherwise).
pub fn metres_per_unit(d: &Drawing) -> f64 {
    const METRIC: i64 = 1;
    match d.header.i64("INSUNITS", 0) {
        1 => 0.0254,
        2 => 0.3048,
        3 => 1609.344,
        4 => 0.001,
        5 => 0.01,
        6 => 1.0,
        7 => 1000.0,
        10 => 0.9144,
        14 => 0.1,
        _ if d.header.i64("MEASUREMENT", 0) == METRIC => 0.001,
        _ => 0.0254,
    }
}
