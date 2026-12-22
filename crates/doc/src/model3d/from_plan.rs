//! What the 3D objects of a drawing come from when they were made from its floor plan: enough to
//! make the model follow the plan later and to tell what was changed by hand in the meantime.
//!
//! For each object it keeps what the plan gave ([`PlanMade3d::base`]). The object as it is now,
//! what the plan gave then and what the plan gives now are three versions of the same thing, so
//! every property can be told apart: changed in the plan, changed by hand, or neither.
//!
//! It is kept here and not in the objects: a copy of an object is one made by hand, and it is
//! that without anybody having to clean it.

use std::sync::Arc;

use bidcad_geom::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

use super::{Level3d, Model3d};
use crate::{Drawing, Entity, EntityKind, Handle, Space};

/// Most times a plan is converted beside what was made before.
pub const MAX_PLAN_RUNS: usize = 64;
/// Most objects of one of them.
pub const MAX_PLAN_OBJECTS: usize = 200_000;

fn is_false(v: &bool) -> bool {
    !v
}

/// The link between the plan of a drawing and its 3D model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FromPlan3d {
    /// Carry every change of the plan over to the model at once.
    #[serde(skip_serializing_if = "is_false")]
    pub follow: bool,
    /// Mostly one; another for each plan that was converted keeping what was there.
    pub runs: Vec<PlanRun3d>,
}

/// One conversion of the plan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanRun3d {
    /// The settings of the recognition, as the scene crate writes them.
    pub options: serde_json::Value,
    /// When only some objects were read: the next free handle then. What is drawn later among
    /// them belongs to the plan too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer: Option<Handle>,
    pub scene: PlanGave3d,
    pub made: Vec<PlanMade3d>,
}

/// What the plan gave for the drawing as a whole. Each storey has its own floor level and height.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanGave3d {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<Level3d>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub north: Option<f64>,
    pub ground_level: f64,
    pub sun: bool,
}

/// An object made from the plan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanMade3d {
    /// The 3D object. When the drawing has it no more it was erased by hand, and stays so.
    pub handle: Handle,
    /// The objects of the plan it was made from; none for what comes from the plan as a whole.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Handle>,
    /// The objects of the plan each opening of a wall was made from, in the order of `base`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Vec<Handle>>,
    /// The storey it was on: its place in the `levels` of the run, which are those of the same
    /// reading of the plan. `None`: outside the building, or not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<usize>,
    /// Its name without the number that only counts.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub called: String,
    /// The layer it was put on.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer: String,
    /// What the plan gave, as it was put in the drawing. `None` when that is not known any more:
    /// then what the drawing has counts as changed by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<Arc<Model3d>>,
    /// The plan has it no more: the object as it was, with what was changed by hand, to come
    /// back as it was when the plan has it again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gone: Option<Arc<Entity>>,
    /// Only in files, in the place of `base`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same: Option<SameModel3d>,
}

/// In files: what the plan gave is what the object is, standing at `place`. Most objects are never
/// changed by hand, and this is far shorter than their definition again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SameModel3d {
    /// Of the definition: another program may have changed the object since.
    pub check: u64,
    /// Nothing for the origin, x, y, z, or a whole matrix by rows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub place: Vec<f64>,
}

/// A number for everything but the place of an object (FNV-1a of its JSON text).
fn check(m: &Model3d) -> Option<u64> {
    let m = Model3d { placement: Mat4::IDENTITY, ..m.clone() };
    let text = serde_json::to_vec(&m).ok()?;
    Some(text.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)))
}

fn place_numbers(m: &Mat4) -> Vec<f64> {
    if *m == Mat4::IDENTITY {
        return Vec::new();
    }
    let at = m.apply(Vec3::ZERO);
    if *m == moved(at) { vec![at.x, at.y, at.z] } else { m.m.iter().flatten().copied().collect() }
}

fn moved(at: Vec3) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    for (row, v) in m.m.iter_mut().zip([at.x, at.y, at.z]) {
        row[3] = v;
    }
    m
}

fn place_of(n: &[f64]) -> Option<Mat4> {
    match n {
        [] => Some(Mat4::IDENTITY),
        [x, y, z] => Some(moved(Vec3::new(*x, *y, *z))),
        _ if n.len() == 16 => {
            let mut m = Mat4::IDENTITY;
            m.m.iter_mut().flatten().zip(n).for_each(|(a, b)| *a = *b);
            Some(m)
        }
        _ => None,
    }
}

/// The 3D object of the model with a handle.
fn model_of(d: &Drawing, h: Handle) -> Option<&Model3d> {
    match d.space(&Space::Model)?.get(h).map(|e| &e.kind) {
        Some(EntityKind::Model3d(m)) => Some(m),
        _ => None,
    }
}

impl FromPlan3d {
    /// Every object of every run.
    pub fn made(&self) -> impl Iterator<Item = &PlanMade3d> {
        self.runs.iter().flat_map(|r| &r.made)
    }

    /// As it is written in a file of the drawing: without what the objects themselves say.
    pub fn packed(&self, d: &Drawing) -> FromPlan3d {
        let mut out = self.clone();
        for m in out.runs.iter_mut().flat_map(|r| &mut r.made) {
            let (Some(base), Some(now)) = (&m.base, model_of(d, m.handle)) else { continue };
            let rest = |x: &Model3d| (x.name.clone(), x.category, x.material.clone());
            if rest(base) != rest(now) || base.shape != now.shape || base.parts != now.parts || base.info != now.info {
                continue;
            }
            let Some(check) = check(now) else { continue };
            m.same = Some(SameModel3d { check, place: place_numbers(&base.placement) });
            m.base = None;
        }
        out
    }

    /// From a file of the drawing `d`, bounded.
    pub fn unpacked(mut self, d: &Drawing) -> FromPlan3d {
        self.runs.truncate(MAX_PLAN_RUNS);
        for r in &mut self.runs {
            r.made.truncate(MAX_PLAN_OBJECTS);
            for m in &mut r.made {
                let Some(same) = m.same.take() else { continue };
                let now = model_of(d, m.handle).filter(|now| check(now) == Some(same.check));
                m.base = now.zip(place_of(&same.place)).map(|(now, placement)| Arc::new(Model3d { placement, ..now.clone() }));
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Category3d, Common, Shape3d};

    fn drawing() -> (Drawing, Handle, Handle) {
        let mut d = Drawing::new_metric();
        let mut put = |x: f64| {
            let mut m = Model3d::new("Chair", Category3d::Furniture, Shape3d::Box { size: Vec3::new(0.1, 0.2, 0.3) });
            m.placement = moved(Vec3::new(x, 1.0 / 3.0, 0.0));
            d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m))).unwrap()
        };
        let (a, b) = (put(1.5), put(2.5));
        (d, a, b)
    }

    #[test]
    fn what_was_not_changed_is_short_in_a_file_and_comes_back() {
        let (mut d, a, b) = drawing();
        let base = |h| model_of(&d, h).cloned().map(Arc::new);
        let made = [a, b].map(|h| PlanMade3d { handle: h, sources: vec![Handle(7)], base: base(h), ..PlanMade3d::default() });
        let link = FromPlan3d { follow: true, runs: vec![PlanRun3d { made: made.to_vec(), ..PlanRun3d::default() }] };
        // The first is moved by hand and the second gets another material.
        let turned = Mat4 { m: [[0.0, -1.0, 0.0, 9.0], [1.0, 0.0, 0.0, 8.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] };
        let mut set = |h, f: &dyn Fn(&mut Model3d)| {
            d.modify_entity(h, |e| {
                if let EntityKind::Model3d(m) = &mut e.kind {
                    f(m);
                }
            })
            .unwrap();
        };
        set(a, &|m| m.placement = turned);
        set(b, &|m| m.material = "wood.oak".into());
        let file = link.packed(&d);
        let same: Vec<bool> = file.made().map(|m| m.same.is_some() && m.base.is_none()).collect();
        assert_eq!(same, [true, false]);
        let text = serde_json::to_string(&file).unwrap();
        let back: FromPlan3d = serde_json::from_str(&text).unwrap();
        assert_eq!(back.unpacked(&d), link);
        // Another program changed the object: what the plan gave is not known any more.
        let back: FromPlan3d = serde_json::from_str(&text).unwrap();
        let mut d = d.clone();
        d.modify_entity(a, |e| {
            if let EntityKind::Model3d(m) = &mut e.kind {
                m.shape = Shape3d::Sphere { radius: 1.0 };
            }
        })
        .unwrap();
        assert!(back.unpacked(&d).made().next().unwrap().base.is_none());
    }

    #[test]
    fn a_placement_is_written_as_short_as_it_can_be() {
        for m in [Mat4::IDENTITY, moved(Vec3::new(0.1, -7.25, 1e9)), Mat4 { m: [[2.0, 0.0, 0.0, 0.0]; 4] }] {
            assert_eq!(place_of(&place_numbers(&m)), Some(m));
        }
        assert_eq!(place_of(&[1.0, 2.0]), None);
    }
}
