//! The boxes of everything that moves in an object, where they stand in the drawing: for checks of
//! what a door hits on its way.

use bidcad_doc::{Model3d, Shape3d};
use bidcad_geom::{Mat4, Vec3};

use super::{Mover, Slab, Standing, chain, movers};
use crate::BuildOptions;
use crate::build::body::{Body, Loose, join};
use crate::build::context::Around;
use crate::build::walk::split;
use crate::build::{mat, shape, wall};

/// What moves in an object, metres.
#[derive(Clone, Debug)]
pub struct Swings {
    pub movers: Vec<Mover>,
    /// Every piece with the mover that moves it first.
    slabs: Vec<(u32, Slab)>,
    node: Mat4,
}

impl Swings {
    /// `None` when nothing opens in it. `metres`: of a drawing unit. Only the parts that move are
    /// made, never the wall around them.
    pub fn of(m: &Model3d, metres: f64) -> Option<Swings> {
        if movers(m, metres).is_empty() {
            return None;
        }
        let p = split(&m.placement, metres)?;
        let around = Around::default();
        let e = around.eval(p.k, BuildOptions::default().tolerance, None);
        let mut body = match &m.shape {
            Shape3d::Wall { .. } => wall::filled(&m.shape, &e),
            Shape3d::Component { .. } => shape::evaluate(&m.shape, &e),
            _ => return None,
        }
        .ok()?;
        if let Some(w) = &p.warp {
            body.transform(w).ok()?;
        }
        let slabs = body.loose.iter().filter_map(|l| Some((l.steps.last()?.mover, slab(&body, l)?))).collect();
        Some(Swings { movers: body.movers, slabs, node: p.world })
    }

    /// Where the parts are that go with one mover, with these shares of all.
    pub fn at(&self, shares: &[f64], mover: usize) -> Vec<Standing> {
        self.slabs.iter().filter(|s| s.0 as usize == mover).map(|s| s.1.at(&self.node, shares)).collect()
    }
}

fn slab(b: &Body, l: &Loose) -> Option<Slab> {
    let drawn: Vec<f64> = b.movers.iter().map(|m| m.share).collect();
    let back = mat::inverse(&chain(&l.steps, &drawn))?.mul(&mat::inverse(&l.place)?);
    let mut ends: Option<(Vec3, Vec3)> = None;
    for s in &b.solids {
        for (t, part) in s.tris.iter().zip(&s.part) {
            if !l.parts.contains(&usize::from(*part)) {
                continue;
            }
            for p in t.iter().filter_map(|i| s.points.get(*i as usize)) {
                let q = back.apply(*p);
                ends = Some(ends.map_or((q, q), |e| join(e, (q, q))));
            }
        }
    }
    let all = ends.filter(|e| e.0.is_finite() && e.1.is_finite())?;
    Some(Slab { steps: l.steps.clone(), place: l.place, boxes: vec![all] })
}
