//! The layers 3D objects go to by themselves: one for each category, in a colour of its own, so a
//! model can be shown and hidden by discipline.

use bidcad_color::{Color, Rgb};
use bidcad_doc::{Category3d, Handle, Layer, Model3d, Shape3d};
use bidcad_scene::plan::{CAMERA_LAYER, layer_of};

use crate::{Result, Session};

/// Colours that tell the disciplines apart on dark and on light backgrounds.
const COLORS: &[(&str, Rgb)] = &[
    ("3D-Walls", Rgb(168, 160, 149)),
    ("3D-Openings", Rgb(74, 144, 184)),
    ("3D-Floors", Rgb(176, 133, 88)),
    ("3D-Ceilings", Rgb(190, 190, 184)),
    ("3D-Roof", Rgb(178, 90, 62)),
    ("3D-Stairs", Rgb(196, 146, 62)),
    ("3D-Structure", Rgb(132, 140, 150)),
    ("3D-Furniture", Rgb(160, 112, 72)),
    ("3D-Fixtures", Rgb(96, 170, 190)),
    ("3D-Appliances", Rgb(128, 128, 168)),
    ("3D-Lighting", Rgb(222, 178, 44)),
    ("3D-Plumbing", Rgb(48, 128, 214)),
    ("3D-Air", Rgb(64, 174, 158)),
    ("3D-Electrical", Rgb(214, 88, 60)),
    ("3D-Site", Rgb(140, 148, 120)),
    ("3D-Planting", Rgb(88, 154, 72)),
    ("3D-Vehicles", Rgb(120, 104, 176)),
    ("3D-Decoration", Rgb(186, 110, 150)),
    ("3D-Cameras", Rgb(150, 150, 150)),
];

/// The layer an object belongs on.
pub fn of(m: &Model3d) -> &'static str {
    match m.shape {
        Shape3d::Camera { .. } | Shape3d::Tour { .. } => CAMERA_LAYER,
        Shape3d::Light { .. } => layer_of(Category3d::Lighting),
        Shape3d::Building { .. } => layer_of(Category3d::Site),
        _ => layer_of(m.category),
    }
}

/// Make a layer when it is missing; the ones of this module get their colour. `true`: it was made.
pub fn ensure(s: &mut Session, name: &str) -> Result<bool> {
    if s.doc()?.layer(name).is_some() {
        return Ok(false);
    }
    let color = COLORS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, c)| Color::True(*c));
    let mut l = Layer::new(name);
    if let Some(c) = color {
        l.color = c;
    }
    // Cameras are for looking through, not for printing.
    l.plot = !name.eq_ignore_ascii_case(CAMERA_LAYER);
    s.doc_mut()?.layers.push(l);
    Ok(true)
}

/// Put an object on a layer, showing the layer's colour.
pub fn put(s: &mut Session, h: Handle, layer: &str) -> Result<()> {
    ensure(s, layer)?;
    let d = s.doc_mut()?;
    let name = d.layer(layer).map_or_else(|| layer.to_string(), |l| l.name.clone());
    d.modify_entity(h, |e| {
        e.common.layer = name;
        e.common.color = Color::ByLayer;
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_has_a_colour() {
        for c in crate::cmd::model3d::catalogue::CATEGORIES {
            assert!(COLORS.iter().any(|(n, _)| *n == layer_of(c)), "{c:?}");
        }
        assert!(COLORS.iter().any(|(n, _)| *n == CAMERA_LAYER));
    }
}
