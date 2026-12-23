//! Small pictures of single materials for the materials panel.

use bidcad_doc::Material3d;
use bidcad_raytrace::{Error, Image, Shape, preview};

/// The material of the JSON text `material`, as `model3d.materials` lists it, on a `"ball"` or a
/// `"wall"`: a square picture of `side` pixels at a moment in seconds.
pub fn material_image(material: &str, shape: &str, side: u32, time: f64) -> Result<Image, Error> {
    let m: Material3d = serde_json::from_str(material).map_err(|_| Error::Bytes("it is not a material"))?;
    let shape = Shape::named(shape).ok_or(Error::Bytes("the shape is `ball` or `wall`"))?;
    Ok(preview(&m, shape, side, time))
}
