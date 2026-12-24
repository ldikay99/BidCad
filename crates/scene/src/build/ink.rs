//! What is filled flat on a plan is its ink: the poché of walls, a north arrow, the bars of a
//! scale. Once a building was made from the plan, that is no surface beside the building any more;
//! filled areas that somebody draws elsewhere, or gives a height or a thickness, stay surfaces.

use bidcad_doc::{Drawing, Entity, EntityKind, PlanRun3d, entity_bounds};
use bidcad_geom::{Bounds2, Mat4, Vec2, Vec3};

use super::{metres_per_unit, plan_objects::extrusion};

/// What the names of the layers begin with that a PDF sheet comes in on.
const SHEET: &str = "PDF ";
/// Most objects of a plan that are asked for their place.
const MOST: usize = 200_000;
/// How far out of the plan its ink may reach, metres.
const EDGE: f64 = 0.001;

/// A plan that a building was made from.
pub(super) struct Plan {
    area: Bounds2,
    /// It came in from a PDF: its title, its legend and its frame are on layers of their own.
    sheet: bool,
}

fn of_sheet(layer: &str) -> bool {
    layer.get(..SHEET.len()).is_some_and(|l| l.eq_ignore_ascii_case(SHEET))
}

/// The plans whose building is still in the drawing.
pub(super) fn plans(d: &Drawing) -> Vec<Plan> {
    let runs = d.scene3d.from_plan.iter().flat_map(|l| &l.runs);
    runs.filter(|r| r.made.iter().any(|m| d.model.get(m.handle).is_some())).map(|r| plan(d, r)).collect()
}

fn plan(d: &Drawing, run: &PlanRun3d) -> Plan {
    // The area somebody chose, and where the objects are that the building was made from.
    let window = run.options.get("window").and_then(|w| serde_json::from_value::<[Vec2; 2]>(w.clone()).ok());
    let mut out = Plan { area: window.map_or(Bounds2::EMPTY, Bounds2::from_points), sheet: false };
    let sources = run.made.iter().flat_map(|m| m.sources.iter().chain(m.openings.iter().flatten()));
    for e in sources.take(MOST).filter_map(|h| d.model.get(*h)) {
        out.sheet |= of_sheet(&e.common.layer);
        let b = entity_bounds(d, e, 0);
        if b.is_finite() && !b.is_empty() {
            out.area = out.area.union(&b);
        }
    }
    if !out.area.is_empty() {
        out.area = out.area.expand(EDGE / metres_per_unit(d));
    }
    out
}

/// Whether an object is a filled area that lies flat at the height of the drawing. `at`: its
/// container to the drawing.
pub(super) fn is_flat(e: &Entity, at: &Mat4) -> bool {
    let flat = |z: f64| z.abs() < 1e-9;
    let own = match &e.kind {
        EntityKind::Hatch(h) => flat(h.elevation),
        EntityKind::LwPolyline(p) => flat(p.elevation),
        EntityKind::Solid(s) | EntityKind::Trace(s) => s.corners.iter().all(|c| flat(c.z)),
        EntityKind::Region(_) => true,
        _ => false,
    };
    own && extrusion(&e.common) == Vec3::ZERO && [Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)].iter().all(|p| flat(at.apply(*p).z))
}

/// Whether a flat area is on one of the plans: in its area, or on a layer of its sheet.
pub(super) fn on_a_plan(plans: &[Plan], d: &Drawing, e: &Entity, layer: &str, at: &Mat4, depth: usize) -> bool {
    if plans.is_empty() {
        return false;
    }
    if of_sheet(layer) && plans.iter().any(|p| p.sheet) {
        return true;
    }
    let b = entity_bounds(d, e, depth);
    if b.is_empty() || !b.is_finite() {
        return false;
    }
    let b = Bounds2::from_points(b.corners().map(|p| at.apply(p.to3(0.0)).xy()));
    plans.iter().any(|p| p.area.contains_box(&b))
}
