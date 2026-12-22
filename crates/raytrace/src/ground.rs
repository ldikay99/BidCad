//! The level ground around the model, with its openings.

use bidcad_geom::Vec3;
use bidcad_scene::Scene;

use crate::math::V3;

/// Most openings and corners of them that are looked at.
const MAX_OPENINGS: usize = 1024;
const MAX_CORNERS: usize = 65_536;

pub struct Ground {
    /// Height and material.
    pub z: f32,
    pub mat: u32,
    /// Lowest and highest x and y of each opening, and its corners.
    openings: Vec<([f32; 4], Vec<[f32; 2]>)>,
}

impl Ground {
    /// `None` when the scene has no ground.
    pub fn new(scene: &Scene, origin: Vec3, mat: u32) -> Option<Ground> {
        let s = &scene.settings;
        if !s.ground || !s.ground_level.is_finite() {
            return None;
        }
        let mut left = MAX_CORNERS;
        let mut openings = Vec::new();
        for o in scene.ground_openings.iter().take(MAX_OPENINGS) {
            if o.len() < 3 || o.len() > left || !o.iter().all(|p| p.is_finite()) {
                continue;
            }
            left -= o.len();
            let points: Vec<[f32; 2]> = o.iter().map(|p| [(p.x - origin.x) as f32, (p.y - origin.y) as f32]).collect();
            let far = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            let b = points.iter().fold(far, |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
            openings.push((b, points));
        }
        Some(Ground { z: (s.ground_level - bidcad_scene::ground::GAP - origin.z) as f32, mat, openings })
    }

    /// Distance at which a ray from above meets the ground.
    #[inline]
    pub fn hit(&self, o: V3, d: V3) -> Option<f32> {
        if d.z >= -1e-6 || o.z <= self.z {
            return None;
        }
        let t = (self.z - o.z) / d.z;
        (self.openings.is_empty() || !self.is_open(o.x + d.x * t, o.y + d.y * t)).then_some(t)
    }

    fn is_open(&self, x: f32, y: f32) -> bool {
        self.openings.iter().any(|(b, points)| {
            if x < b[0] || y < b[1] || x > b[2] || y > b[3] {
                return false;
            }
            let Some(mut a) = points.last() else { return false };
            let mut inside = false;
            for p in points {
                if (a[1] > y) != (p[1] > y) && x < (p[0] - a[0]) * (y - a[1]) / (p[1] - a[1]) + a[0] {
                    inside = !inside;
                }
                a = p;
            }
            inside
        })
    }
}
