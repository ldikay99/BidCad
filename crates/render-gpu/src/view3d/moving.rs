//! Parts of the model that move by themselves in the view: a door that opens for somebody who
//! walks. The scene stays as it is.

use bidcad_engine::geom::{Mat4, Vec3};

use super::View3d;
use super::camera::corners;
use super::pick::Placement;

impl View3d {
    /// Put a node of the scene (by its index there) somewhere else until the next scene. Shadows
    /// follow once it is `there`: they are drawn anew for each move otherwise. False when there is
    /// no such node, or it cannot be put there.
    pub fn move_node(&mut self, source: usize, to: &Mat4, there: bool) -> bool {
        let (Some(place), Some(n)) = (Placement::new(to), self.nodes.iter_mut().find(|n| n.source as usize == source)) else {
            return false;
        };
        let (lo, hi) = self.meshes.get(n.mesh as usize).and_then(|m| m.bounds).unwrap_or_default();
        n.center = place.point((lo + hi) * 0.5);
        n.radius = corners(lo, hi).iter().map(|c| (place.point(*c) - n.center).len()).fold(0.0, f64::max);
        n.flags = (n.flags & 3) | u32::from(place.mirrored) << 2;
        n.place = place;
        self.nodes_gen += 1;
        self.casters_gen += u64::from(there);
        self.model_gen = self.model_gen.wrapping_add(1);
        self.dirty = true;
        true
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
