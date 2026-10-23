//! Colours as the UI shows them: a drawing colour resolved to `#rrggbb` (a true colour as is, an
//! index colour through the engine's colour-index palette, ByLayer through the object's layer),
//! and transparency as the Properties palette names it. The resolved values travel next to the
//! stored ones (`LayerInfo.rgb`, `EntityInfo.rgb`, `CommonProps.rgb`), so the UI never keeps a
//! palette of its own.

use bidcad_engine::doc::color::Color;
use bidcad_engine::doc::{Drawing, Entity, Transparency};

/// What ByBlock (and a layer colour that is not a colour) resolves to: index 7.
const FALLBACK: Color = Color::Index(7);

/// `c` as `#rrggbb`: a layer's colour, or an object's colour on a layer of colour `layer`.
pub fn rgb(c: Color, layer: Color) -> String {
    c.resolve(layer, FALLBACK).hex()
}

/// A layer's colour as `#rrggbb`.
pub fn layer_rgb(c: Color) -> String {
    rgb(c, FALLBACK)
}

/// The colour object `e` of drawing `d` is drawn with, as `#rrggbb` (ByLayer: its layer's colour;
/// ByBlock outside a block reference: index 7).
pub fn entity_rgb(d: &Drawing, e: &Entity) -> String {
    let layer = d.layer(&e.common.layer).map_or(FALLBACK, |l| l.color);
    rgb(e.common.color, layer)
}

/// Transparency as the Properties palette names it: `ByLayer`, `ByBlock` or the percentage
/// (`"40"`).
pub fn transparency(t: &Transparency) -> String {
    t.name()
}

/// The colour index palette (indices 0..=255, index 0 unused) as `#rrggbb`: what the colour
/// dialog shows.
pub fn aci_palette() -> Vec<String> {
    (0..=255u8).map(|i| bidcad_engine::doc::color::aci_rgb(i).hex()).collect()
}
