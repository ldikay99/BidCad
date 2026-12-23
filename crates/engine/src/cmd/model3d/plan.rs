//! 3D objects seen from above ([`bidcad_pick::outline`]), and what dragging their grips and STRETCH
//! make of them.

use bidcad_doc::{Model3d, Shape3d};
use bidcad_geom::Vec2;

use super::wallpath::WallPath;
use super::xf;
pub use bidcad_pick::outline::*;

/// STRETCH: move the vertices that are inside by `d`, or the whole object when they all are.
pub fn stretch(m: &mut Model3d, inside: &dyn Fn(Vec2) -> bool, d: Vec2) {
    let all = grips(m);
    let ends: Vec<usize> = all.iter().enumerate().filter(|(_, (_, g))| matches!(g, Grip3d::Vertex(_) | Grip3d::Hole(..))).map(|(i, _)| i).collect();
    let hit: Vec<(usize, Vec2)> = ends.iter().filter_map(|i| Some((*i, all.get(*i)?.0))).filter(|(_, p)| inside(*p)).collect();
    if hit.len() == ends.len() {
        let whole = !ends.is_empty() || inside(m.origin().xy());
        if whole {
            m.placement = xf::translate(d.to3(0.0)).mul(&m.placement);
        }
        return;
    }
    for (i, p) in hit {
        // A vertex that cannot go there (an opening would not fit) stays.
        if let Some(n) = drag_grip(m, i, p + d) {
            *m = n;
        }
    }
}

/// The object after dragging grip `index` to `to`; `None` when there is no such grip or the
/// object would not be valid (an opening wider than its wall).
pub fn drag_grip(m: &Model3d, index: usize, to: Vec2) -> Option<Model3d> {
    let (from, grip) = grips(m).get(index).copied()?;
    let mut n = m.clone();
    if grip == Grip3d::Move {
        n.placement = xf::translate((to - from).to3(0.0)).mul(&n.placement);
        return Some(n);
    }
    let local = xf::inverse(&m.placement)?.apply(to.to3(m.origin().z)).xy();
    match (&mut n.shape, grip) {
        (Shape3d::Wall { path, closed, openings, .. }, Grip3d::Vertex(i)) => {
            let before = WallPath::new(path, *closed);
            // Openings stay where they are in the building.
            let middles: Vec<(usize, Vec2)> =
                openings.iter().map(|o| Some((before.segment_of(o)?, before.at(o.offset + o.width / 2.0)?.0))).collect::<Option<_>>()?;
            path.get_mut(i)?.p = local;
            let after = WallPath::new(path, *closed);
            if after.segments.len() != before.segments.len() {
                return None;
            }
            for (o, (seg, middle)) in openings.iter_mut().zip(middles) {
                o.offset = after.fit(seg, after.project_on(seg, middle)?.offset, o.width)?;
            }
        }
        (Shape3d::Wall { path, closed, openings, .. }, g) => {
            let w = WallPath::new(path, *closed);
            let (Grip3d::Opening(i) | Grip3d::OpeningStart(i) | Grip3d::OpeningEnd(i)) = g else { return None };
            let o = openings.get_mut(i)?;
            if g == Grip3d::Opening(i) {
                let q = w.project(local)?;
                o.offset = w.fit(q.segment, q.offset, o.width)?;
            } else {
                let q = w.project_on(w.segment_of(o)?, local)?;
                let end = o.offset + o.width;
                let (a, b) = if g == Grip3d::OpeningStart(i) { (q.offset, end) } else { (o.offset, q.offset) };
                if b - a <= 1e-9 {
                    return None;
                }
                (o.offset, o.width) = (a, b - a);
            }
        }
        (Shape3d::Slab { profile, .. } | Shape3d::Extrude { profile, .. }, Grip3d::Vertex(i)) => profile.outer.get_mut(i)?.p = local,
        (Shape3d::Slab { profile, .. } | Shape3d::Extrude { profile, .. }, Grip3d::Hole(h, i)) => profile.holes.get_mut(h)?.get_mut(i)?.p = local,
        (Shape3d::Roof { outline, .. }, Grip3d::Vertex(i)) => outline.get_mut(i)?.p = local,
        (Shape3d::Tour { stops, .. }, Grip3d::Vertex(i)) => {
            let p = &mut stops.get_mut(i)?.position;
            *p = local.to3(p.z);
        }
        (Shape3d::Run { path, .. } | Shape3d::Railing { path, .. } | Shape3d::Sweep { path, .. }, Grip3d::Vertex(i)) => {
            let v = path.get_mut(i)?;
            (v.x, v.y) = (local.x, local.y);
        }
        _ => return None,
    }
    super::check::shape(&n.shape).is_ok().then_some(n)
}
