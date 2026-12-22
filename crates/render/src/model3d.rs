//! 3D objects in the plan: the symbols of [`bidcad_scene::PlanSymbols`] in the object's colour,
//! linetype and lineweight.

use bidcad_doc::{Linetype, Model3d, Shape3d};
use bidcad_geom::{Bounds2, Vec2};
use bidcad_scene::{DASH, PlanPen};

use crate::{Builder, Ctx, Ink, stroke_with};

/// Transparency (percent) of the areas that the plan cuts: walls look grey on any background,
/// and what stands in them still shows.
const POCHE: u8 = 65;

pub(crate) fn draw(b: &mut Builder, ctx: &Ctx, m: &Model3d, ink: Ink, lw: f32, lt: Option<&Linetype>, ltscale: f64) {
    let s = b.plan.symbol(m, Some(ctx.store));
    if s.screen_only && b.plotting {
        return;
    }
    if b.opts.fill && !s.fills.is_empty() && ctx.d.header.i64("FILLMODE", 1) != 0 {
        let own = b.transparency;
        b.transparency = own.max(POCHE);
        b.tris(ctx, ink, &s.fills);
        b.transparency = own;
    }
    let unit = b.plan.unit();
    let dashed = Linetype::simple("", "", &[DASH.0 / unit, -DASH.1 / unit]);
    for l in &s.lines {
        match l.pen {
            PlanPen::Cut | PlanPen::Main => stroke_with(b, ctx, ink, lw, lt, ltscale, &l.points),
            PlanPen::Fine => stroke_with(b, ctx, ink, lw * 0.5, lt, ltscale, &l.points),
            // A linetype of its own takes the place of the dashes.
            PlanPen::Dashed if lt.is_some() => stroke_with(b, ctx, ink, lw * 0.5, lt, ltscale, &l.points),
            PlanPen::Dashed => stroke_with(b, ctx, ink, lw * 0.5, Some(&dashed), 1.0, &l.points),
        }
    }
}

/// Whether the symbol of an object can reach into a window. Only what is surely away is left
/// out: building the symbols of a whole site to find out would take longer than drawing them.
pub(crate) fn may_show(m: &Model3d, win: &Bounds2) -> bool {
    let mut own = Bounds2::EMPTY;
    for (v, _) in m.shape.plan_outline() {
        for v in v {
            own.add(m.placement.apply(v.p.to3(0.0)).xy());
        }
    }
    if own.is_empty() {
        return true;
    }
    // Doors, eaves and the thickness of walls go beyond the outline.
    let beyond = match &m.shape {
        Shape3d::Wall { thickness, .. } => *thickness,
        Shape3d::Roof { overhang, .. } => *overhang,
        Shape3d::Run { size, .. } => size.x + size.y,
        Shape3d::Railing { height, .. } => *height,
        _ => 0.0,
    };
    let [x, y, ..] = m.placement.m;
    let scale = x.iter().take(3).chain(y.iter().take(3)).map(|v| v * v).sum::<f64>().sqrt();
    let reach = own.width().hypot(own.height()) + beyond.abs() * scale;
    let more = Vec2::new(reach, reach);
    Bounds2::new(own.min - more, own.max + more).intersects(win)
}
