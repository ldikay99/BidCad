//! The camera and the settings block of the kernels (`Settings` in `shaders/common.wgsl`).

use bidcad_geom::Vec3;
use bidcad_scene::SceneCamera;
use bidcad_scene::pattern::det::sincos_turn;

use crate::math::{V3, placement, v3};

/// Horizontal field of view of a camera that has none, radians.
const FOV: f64 = 1.15;

/// Rays for the pixels of a picture.
#[derive(Clone, Copy, Debug)]
pub struct Lens {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
    pub ortho: bool,
    /// Angle (or, orthographic, metres) of one pixel.
    pub pixel: f32,
    /// Metres to the plane that is sharp, and radius of the opening; 0: all is sharp.
    pub focus: f32,
    pub opening: f32,
}

impl Lens {
    pub fn new(c: &SceneCamera, width: u32, height: u32, origin: Vec3) -> Option<Lens> {
        let (m, _) = placement(&c.transform, origin)?;
        let axis = |a: V3| m.dir(a).unit_or(a);
        let z = -axis(v3(0.0, 0.0, 1.0));
        let x = axis(v3(1.0, 0.0, 0.0));
        // Square to the view, whatever the transform.
        let y = x.cross(z).unit_or(v3(0.0, 0.0, 1.0));
        let y = if y.dot(axis(v3(0.0, 1.0, 0.0))) < 0.0 { -y } else { y };
        let x = if y.cross(z).dot(x) < 0.0 { -y.cross(z) } else { y.cross(z) };
        let ortho = c.ortho.is_finite() && c.ortho > 0.0;
        let half = if ortho {
            c.ortho.min(1e6) as f32 * 0.5
        } else {
            let f = if c.fov.is_finite() && c.fov > 0.0 { c.fov.clamp(0.01, 3.0) } else { FOV } as f32;
            let (s, c) = sincos_turn(f * 0.25 / std::f32::consts::PI);
            s / c
        };
        let (width, height) = (width.max(1) as f32, height.max(1) as f32);
        let blurs = c.focus.is_finite() && c.focus > 1e-3 && c.opening.is_finite() && c.opening > 0.0 && !ortho;
        let (focus, opening) = if blurs { (c.focus.min(1e6) as f32, c.opening.min(1.0) as f32) } else { (1.0, 0.0) };
        Some(Lens { o: m.t, x: x * half, y: y * (half * height / width), z, ortho, pixel: 2.0 * half / width, focus, opening })
    }
}
