//! Walls in the plan, joined with their neighbours.

use bidcad_doc::Model3d;
use bidcad_geom::Vec2;
use bidcad_mesh::Outline;

use super::{CUT, PlanPen, PlanSymbol, TOL, draw, joinery};
use crate::build::context::{Upright, ends_of, standing};
use crate::build::wall;
use crate::hidden_line::lines::{borders, ring_lines};

/// Sides closer than this (metres) are one.
const SAME: f64 = 0.001;
/// Shortest line worth drawing, metres.
const SHORT: f64 = 0.002;

/// Symbols of walls that stand together, in metres. `None`: a wall that is not upright or whose
/// plan is tangled. `k`: metres per unit.
pub(super) fn symbols(models: &[&Model3d], k: f64) -> Vec<Option<PlanSymbol>> {
    let mut lines = Vec::new();
    let mut walls: Vec<(usize, Upright)> = Vec::new();
    for (i, m) in models.iter().enumerate() {
        if let Some((at, l)) = standing(m, k) {
            walls.push((i, at));
            lines.push(l);
        }
    }
    let ends = ends_of(&lines, walls.iter().map(|w| &w.1));
    let mut out: Vec<Option<PlanSymbol>> = Vec::new();
    out.resize_with(models.len(), || None);
    let mut sides: Vec<(Vec2, Vec2, u32)> = Vec::new();
    for (j, ((i, at), ends)) in walls.iter().zip(&ends).enumerate() {
        let (Some(m), Some(slot)) = (models.get(*i), out.get_mut(*i)) else { continue };
        let Ok(l) = wall::layout(&m.shape, k * at.scale, TOL * 2.0, ends.as_ref()) else { continue };
        let mut s = PlanSymbol::default();
        let level = level(l.height);
        for mut ring in l.plan(level) {
            ring.iter_mut().for_each(|p| *p = at.plan.apply(*p));
            if at.plan.is_mirroring() {
                ring.reverse();
            }
            ring_lines(&ring, j as u32, &mut sides);
            if l.height > CUT
                && let Ok(o) = Outline::polygon(&ring)
            {
                s.fill(&o);
            }
        }
        for o in l.shown(level) {
            let mut f = joinery::symbol(&o.fill, o.sill, l.height);
            let along = |v: Vec2| at.plan.apply_vec(v);
            let (x, y, p) = (along(o.dir), along(o.dir.perp()), at.plan.apply(o.at));
            f.transform(&bidcad_geom::Mat3 { a: x.x, b: x.y, c: y.x, d: y.y, e: p.x, f: p.y });
            s.lines.append(&mut f.lines);
        }
        *slot = Some(s);
    }
    // Walls of one material that are cut in the same storey are one.
    let own = |j: u32| Some((*models.get(walls.get(j as usize)?.0)?, lines.get(j as usize)?.z));
    let one = |a: u32, b: u32| {
        a == b
            || own(a).zip(own(b)).is_some_and(|((m, y), (n, z))| {
                let at = |z: (f64, f64)| z.0 + level(z.1 - z.0);
                let both = (y.1 - y.0 > CUT) == (z.1 - z.0 > CUT) && at(y) < z.1 && at(y) > z.0 && at(z) < y.1 && at(z) > y.0;
                both && m.category == n.category && m.material.eq_ignore_ascii_case(&n.material)
            })
    };
    let mut rest: Vec<Vec<(Vec2, Vec2)>> = vec![Vec::new(); walls.len()];
    for (a, b, j) in borders(&sides, SAME, SHORT, one) {
        if let Some(r) = rest.get_mut(j as usize) {
            r.push((a, b));
        }
    }
    for (((i, _), l), r) in walls.iter().zip(&lines).zip(&rest) {
        let Some(Some(s)) = out.get_mut(*i) else { continue };
        let pen = if l.z.1 - l.z.0 > CUT { PlanPen::Cut } else { PlanPen::Main };
        let mut outline: Vec<_> = draw::chain(r).into_iter().map(|points| super::PlanLine { points, pen }).collect();
        outline.append(&mut s.lines);
        s.lines = outline;
    }
    out
}

/// Height at which a wall is cut, above its foot. One that is lower than the cut is seen from
/// above.
fn level(height: f64) -> f64 {
    if height > CUT { CUT } else { height * 0.999 }
}
