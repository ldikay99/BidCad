//! What an animation needs of the view: the light of a moment (the sun and the exposure change
//! while nothing else of the scene does) and what the way of a camera goes through.

use std::cell::OnceCell;
use std::sync::Arc;

use bidcad_engine::geom::Vec3;
use bidcad_scene::Scene;

use super::View3d;
use super::camera::Ray;
use super::pick::Bvh;

/// The sun moves by no less than this, radians.
const SEEN: f64 = 1e-3;

impl View3d {
    /// Show the scene with the sun at these angles (radians) and with this exposure (stops).
    pub fn set_daylight(&mut self, altitude: f64, azimuth: f64, exposure: f64) {
        let s = &self.scene.settings;
        if [altitude, azimuth, exposure].iter().any(|v| !v.is_finite()) {
            return;
        }
        // The light of a sky takes a while to work out: not for a step nobody can see.
        let sun = (s.sun_altitude - altitude).abs() > SEEN || (s.sun_azimuth - azimuth).abs() > SEEN;
        if !sun && s.exposure == exposure {
            return;
        }
        // Its meshes are shared: this copies no more than lists, and only when somebody else has the scene too.
        let s = &mut Arc::<Scene>::make_mut(&mut self.scene).settings;
        s.exposure = exposure;
        if sun {
            (s.sun_altitude, s.sun_azimuth) = (altitude, azimuth);
            self.light = OnceCell::from(self.skies.light(&self.scene));
            self.light_gen += 1;
        }
        // A realistic picture of the view was made in another light.
        self.model_gen = self.model_gen.wrapping_add(1);
        self.dirty = true;
    }

    /// Whether something of the model, hidden or not, lies between two points.
    pub fn between(&self, a: Vec3, b: Vec3) -> bool {
        let long = (b - a).len();
        if !(long.is_finite() && long > 1e-9) {
            return false;
        }
        let ray = Ray { origin: a, dir: (b - a) * (1.0 / long) };
        self.nodes.iter().any(|n| {
            let to = n.center - a;
            let along = to.dot(ray.dir).clamp(0.0, long);
            if (to - ray.dir * along).len() > n.radius {
                return false;
            }
            let Some(mesh) = self.meshes.get(n.mesh as usize) else { return false };
            let bvh = mesh.bvh.get_or_init(|| Bvh::build(&mesh.data));
            let (o, d) = n.place.ray(&ray);
            bvh.hit(&mesh.data, o, d, 0.0, long).is_some()
        })
    }
}
