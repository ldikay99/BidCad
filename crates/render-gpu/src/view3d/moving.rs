//! Parts of the model that move by themselves in the view: a door that opens for somebody who
//! walks, and a model that is built in front of one's eyes. The scene stays as it is.

use bidcad_engine::geom::{Mat4, Vec3};
use bidcad_scene::tour::Stand;

use super::camera::corners;
use super::pick::{Placement, lower, upper};
use super::{NodeRec, View3d};

/// The height of an object that is not there yet.
pub(super) const GONE: f64 = f64::NEG_INFINITY;

/// Where objects are while the model is built: both lists as those of the view, or empty.
#[derive(Default)]
pub(super) struct Built {
    /// Their own places.
    rest: Vec<Placement>,
    stands: Vec<Stand>,
    /// Around what is on its way.
    moved: Option<(Vec3, Vec3)>,
}

impl Built {
    /// How a node of the view stands.
    pub(super) fn stand(&self, i: usize) -> Stand {
        self.stands.get(i).copied().unwrap_or(Stand::There)
    }
}

impl View3d {
    /// Put a node of the scene (by its index there) somewhere else until the next scene. Shadows
    /// follow once it is `there`: they are drawn anew for each move otherwise. False when there is
    /// no such node, or it cannot be put there.
    pub fn move_node(&mut self, source: usize, to: &Mat4, there: bool) -> bool {
        let (Some(place), Some(i)) = (Placement::new(to), self.nodes.iter().position(|n| n.source as usize == source)) else {
            return false;
        };
        if let Some(rest) = self.built.rest.get_mut(i) {
            *rest = place;
        }
        self.put(i, place, self.built.stand(i));
        self.nodes_gen += 1;
        self.casters_gen += u64::from(there);
        self.model_gen = self.model_gen.wrapping_add(1);
        self.dirty = true;
        true
    }

    /// A node at its own place `rest`, as far as it stands.
    pub(super) fn put(&mut self, i: usize, rest: Placement, stand: Stand) {
        let place = match stand {
            Stand::At(m) => Placement::new(&m.mul(&rest.m)),
            _ => Some(rest),
        };
        let Some(n) = self.nodes.get_mut(i) else { return };
        let (lo, hi) = self.meshes.get(n.mesh as usize).and_then(|m| m.bounds).unwrap_or_default();
        n.top = match (stand, &place) {
            (Stand::Gone, _) | (_, None) => GONE,
            (Stand::UpTo(h), _) => h,
            _ => f64::INFINITY,
        };
        let place = place.unwrap_or(rest);
        n.center = place.point((lo + hi) * 0.5);
        n.radius = corners(lo, hi).iter().map(|c| (place.point(*c) - n.center).len()).fold(0.0, f64::max);
        n.flags = (n.flags & 3) | u32::from(place.mirrored) << 2;
        n.place = place;
    }

    /// Put the objects of the scene, by their numbers there, where they are while it is built, until the next
    /// scene. Doors that are moved keep their moves.
    pub fn build_up(&mut self, stand: impl Fn(usize) -> Stand) {
        let of = |n: &NodeRec| stand(n.source as usize);
        if self.built.rest.is_empty() {
            if self.nodes.iter().all(|n| of(n) == Stand::There) {
                return;
            }
            self.built = Built { rest: self.nodes.iter().map(|n| n.place).collect(), stands: vec![Stand::There; self.nodes.len()], moved: None };
        }
        let now: Vec<Stand> = self.nodes.iter().map(of).collect();
        let old = std::mem::take(&mut self.built.stands);
        let mut seen = false;
        for (i, (a, b)) in old.iter().zip(&now).enumerate().filter(|(_, (a, b))| a != b) {
            seen |= (*a == Stand::Gone) != (*b == Stand::Gone);
            if let Some(rest) = self.built.rest.get(i).copied() {
                self.put(i, rest, *b);
            }
        }
        let changed = old != now;
        self.built.stands = now;
        if !changed {
            return;
        }
        let ball = |n: &NodeRec| (n.center - Vec3::new(n.radius, n.radius, n.radius), n.center + Vec3::new(n.radius, n.radius, n.radius));
        let moved = self.nodes.iter().zip(&self.built.stands).filter(|(_, s)| matches!(s, Stand::At(_))).map(|(n, _)| ball(n));
        self.built.moved = moved.reduce(|a, b| (lower(a.0, b.0), upper(a.1, b.1)));
        if seen {
            self.refresh();
        }
        self.nodes_gen += 1;
        self.casters_gen += 1;
        self.model_gen = self.model_gen.wrapping_add(1);
        self.dirty = true;
    }

    /// How objects stand while the model is built ([`Self::build_up`]), in no order; empty while all are there.
    pub fn stands(&self) -> &[Stand] {
        &self.built.stands
    }

    /// The box around the scene and what is still on its way.
    pub(super) fn reach(&self) -> Option<(Vec3, Vec3)> {
        match (self.bounds, self.built.moved) {
            (Some(a), Some(b)) => Some((lower(a.0, b.0), upper(a.1, b.1))),
            (a, b) => a.or(b),
        }
    }

    /// Where a node of the scene is in the view.
    pub fn node_at(&self, source: usize) -> Option<Mat4> {
        self.nodes.iter().find(|n| n.source as usize == source).map(|n| n.place.m)
    }

    /// A flat ring on a floor, as lines, and the disc in it.
    pub fn ring(at: Vec3, radius: f64) -> (Vec<[Vec3; 2]>, Vec<[Vec3; 3]>) {
        const SIDES: usize = 28;
        let p = |i: usize| {
            let a = std::f64::consts::TAU * i as f64 / SIDES as f64;
            at + Vec3::new(a.cos(), a.sin(), 0.0) * radius
        };
        (0..SIDES).map(|i| ([p(i), p(i + 1)], [at, p(i), p(i + 1)])).unzip()
    }
}
