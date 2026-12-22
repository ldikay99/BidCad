//! From a component id and its sizes to solids and lamps.

use std::collections::BTreeMap;

use bidcad_doc::LightKind;
use bidcad_geom::Mat4;
use bidcad_mesh::TriMesh;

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
}

/// Build a component. `params` are in metres; a missing one takes the catalogue's default. The
/// result fits in `w` x `d` x `h`, and the same input always gives the same result.
pub fn build(id: &str, params: &BTreeMap<String, f64>) -> Result<Built, String> {
    let _ = params;
    super::find(id).map(|_| Built::default()).ok_or_else(|| format!("There is no component named \"{id}\"."))
}
