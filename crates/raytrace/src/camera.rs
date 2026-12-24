//! Cameras: rays for pixels, and views for a scene that has no camera.

use bidcad_doc::{Category3d, Handle};
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::pattern::det::sincos_turn;
use bidcad_scene::{Node, Scene, SceneCamera};

use crate::accel::{Accel, Stacks};
use crate::material::Mat;
use crate::math::{V3, placement, v3};
use crate::sampler::Sampler;

/// Horizontal field of view of the automatic views, radians: a 28 mm lens.
const FOV: f64 = 1.15;
const EYE: f32 = 1.5;

#[derive(Clone)]
pub struct Lens {
    o: V3,
    x: V3,
    y: V3,
    z: V3,
    ortho: bool,
    /// Angle (or, orthographic, metres) of one pixel.
    pub pixel: f32,
    /// How far away the picture is sharp, and across the opening of the lens to the right and up; `None`:
    /// all is sharp.
    glass: Option<(f32, V3, V3)>,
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
        let tall = half * height as f32 / width as f32;
        let sharp = c.focus.is_finite() && c.focus > 1e-3 && c.opening.is_finite() && c.opening > 0.0 && !ortho;
        let glass = sharp.then(|| (c.focus.min(1e6) as f32, x * c.opening.min(1.0) as f32, y * c.opening.min(1.0) as f32));
        Some(Lens { o: m.t, x: x * half, y: y * tall, z, ortho, pixel: 2.0 * half / width as f32, glass })
    }

    /// Where it stands.
    pub fn eye(&self) -> V3 {
        self.o
    }

    /// The ray through a point of the image, 0..1 from the top left corner.
    pub fn ray(&self, u: f32, v: f32) -> (V3, V3) {
        let off = self.x * (2.0 * u - 1.0) + self.y * (1.0 - 2.0 * v);
        if self.ortho { (self.o + off, self.z) } else { (self.o, (self.z + off).unit_or(self.z)) }
    }
}

impl Lens {
    /// The ray through a point of the image and one of the opening of the lens: what is out of focus is blurred.
    /// Without an opening it takes no numbers of `s`.
    pub fn blurred(&self, u: f32, v: f32, s: &mut Sampler) -> (V3, V3) {
        let (o, d) = self.ray(u, v);
        let Some((focus, right, up)) = self.glass else { return (o, d) };
        let (a, b) = s.pair();
        let (r, (sin, cos)) = (a.sqrt(), sincos_turn(b));
        let off = right * (r * cos) + up * (r * sin);
        let to = d * (focus / d.dot(self.z).max(1e-3));
        (o + off, (to - off).unit_or(d))
    }
}

/// Length 1, or zero; only square roots, which every platform rounds alike.
fn unit(v: Vec3) -> Vec3 {
    let l = v.dot(v).sqrt();
    if l > 1e-9 && l.is_finite() { v * (1.0 / l) } else { Vec3::ZERO }
}

/// A camera at `eye` looking at `target`, upright.
pub fn look_at(name: &str, eye: Vec3, target: Vec3, fov: f64) -> SceneCamera {
    let back = unit(eye - target);
    let back = if back == Vec3::ZERO { Vec3::new(0.0, -1.0, 0.0) } else { back };
    let right = unit(Vec3::Z.cross(back));
    let right = if right == Vec3::ZERO { Vec3::new(1.0, 0.0, 0.0) } else { right };
    let up = back.cross(right);
    let m = [[right.x, up.x, back.x, eye.x], [right.y, up.y, back.y, eye.y], [right.z, up.z, back.z, eye.z], [0.0, 0.0, 0.0, 1.0]];
    SceneCamera { name: name.into(), handle: Handle(0), transform: Mat4 { m }, fov, ortho: 0.0, exposure: 1.0, focus: 0.0, opening: 0.0 }
}

/// Finite, and not so far away that f64 metres lose the millimetre.
pub fn reachable(p: Vec3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.abs() < 1e12)
}

/// Corners of everything that is built (not the terrain and the plants around it).
fn built_bounds(scene: &Scene) -> Option<(Vec3, Vec3)> {
    let mut b: Option<(Vec3, Vec3)> = None;
    for n in &scene.nodes {
        if matches!(n.category, Category3d::Site | Category3d::Vegetation | Category3d::Vehicle) {
            continue;
        }
        let Some(mesh) = scene.meshes.get(n.mesh as usize) else { continue };
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in mesh.positions.iter().filter(|p| p.iter().all(|x| x.is_finite())) {
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
            }
        }
        if lo[0] > hi[0] {
            continue;
        }
        for i in 0..8 {
            let c = [0, 1, 2].map(|k| f64::from(if i >> k & 1 == 0 { lo[k] } else { hi[k] }));
            let p = n.transform.apply(Vec3::new(c[0], c[1], c[2]));
            if !reachable(p) {
                continue;
            }
            let (l, h) = b.unwrap_or((p, p));
            b = Some((Vec3::new(l.x.min(p.x), l.y.min(p.y), l.z.min(p.z)), Vec3::new(h.x.max(p.x), h.y.max(p.y), h.z.max(p.z))));
        }
    }
    b.or(scene.bounds.filter(|(l, h)| reachable(*l) && reachable(*h)))
}

/// A three-quarter view of the whole building from outside, with the sun behind and to the side
/// of the viewer. `aspect` is width over height.
pub fn exterior_camera(scene: &Scene, aspect: f64) -> SceneCamera {
    let (lo, hi) = built_bounds(scene).unwrap_or((Vec3::new(-5.0, -5.0, 0.0), Vec3::new(5.0, 5.0, 3.0)));
    let center = (lo + hi) * 0.5;
    let s = &scene.settings;
    let sun = if s.sun && (s.north - s.sun_azimuth).is_finite() { s.north - s.sun_azimuth } else { -1.0 };
    // Not the platform's sine: the browser and the server must stand in the same place.
    let turn = |a: f64| {
        let (sin, cos) = sincos_turn((a / std::f64::consts::TAU).fract() as f32);
        (f64::from(sin), f64::from(cos))
    };
    let (yaw, pitch) = (turn(sun + 0.65), turn(0.20));
    let back = Vec3::new(yaw.1 * pitch.1, yaw.0 * pitch.1, pitch.0);
    let mut cam = look_at("Exterior", center + back, center, FOV);
    let m = cam.transform.m;
    let axis = |k: usize| Vec3::new(m[0][k], m[1][k], m[2][k]);
    let half = turn(FOV * 0.5);
    let tx = half.0 / half.1;
    let ty = tx / if aspect.is_finite() && aspect > 0.0 { aspect } else { 16.0 / 9.0 };
    // Far enough for every corner to be inside the picture, with a margin.
    let mut dist = 1.0f64;
    for i in 0..8 {
        let c = Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }) - center;
        dist = dist.max(c.dot(axis(2)) + 1.12 * (c.dot(axis(0)).abs() / tx).max(c.dot(axis(1)).abs() / ty));
    }
    let mut eye = center + back * dist;
    if s.ground && s.ground_level.is_finite() {
        eye.z = eye.z.max(s.ground_level + 1.6);
    }
    (cam.transform.m[0][3], cam.transform.m[1][3], cam.transform.m[2][3]) = (eye.x, eye.y, eye.z);
    cam
}

/// Whether a thing can be the floor, the ceiling or a wall of a room: built, and not put into it.
fn encloses(c: Category3d) -> bool {
    use Category3d as C;
    matches!(c, C::Generic | C::Wall | C::Door | C::Window | C::Floor | C::Ceiling | C::Roof | C::Stair | C::Structure | C::Foundation)
}

/// The middle of a node's top, relative to `origin`.
fn top_of(scene: &Scene, n: &Node, origin: Vec3) -> Option<V3> {
    let mesh = scene.meshes.get(n.mesh as usize)?;
    let mut b: Option<(Vec3, Vec3)> = None;
    for p in mesh.positions.iter().filter(|p| p.iter().all(|x| x.is_finite())) {
        let p = n.transform.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
        let (l, h) = b.unwrap_or((p, p));
        b = Some((Vec3::new(l.x.min(p.x), l.y.min(p.y), l.z.min(p.z)), Vec3::new(h.x.max(p.x), h.y.max(p.y), h.z.max(p.z))));
    }
    let (l, h) = b.filter(|(l, h)| reachable(*l) && reachable(*h))?;
    let p = Vec3::new((l.x + h.x) * 0.5, (l.y + h.y) * 0.5, h.z) - origin;
    Some(v3(p.x as f32, p.y as f32, p.z as f32))
}

/// The longest view inside a room, from standing height; `None` when nothing is roofed over.
///
/// Only what is built makes a room: a tree is no ceiling and a table no floor. Furniture, lamps
/// and plants of the room are in the way, above and below eye height too, so that no pendant
/// lamp hangs in front of the lens.
pub fn interior_camera(scene: &Scene) -> Option<SceneCamera> {
    let (lo, hi) = built_bounds(scene)?;
    let origin = (lo + hi) * 0.5;
    let mats: Vec<Mat> = scene.materials.iter().map(|m| Mat::new(m, scene.time)).collect();
    let mut stacks = Stacks::new();
    let mut part = scene.clone();
    part.nodes.retain(|n| encloses(n.category));
    let shell = Accel::build(&part, &[], &mats, origin, &mut |_| ());
    // Plants count where they stand under a roof; a garden is not part of a room.
    part.nodes = scene.nodes.clone();
    part.nodes.retain(|n| match n.category {
        Category3d::Site | Category3d::Vehicle => false,
        Category3d::Vegetation => top_of(scene, n, origin).is_some_and(|p| shell.closest(&mut stacks, p, v3(0.0, 0.0, 1.0), 12.0).is_some()),
        _ => true,
    });
    let accel = Accel::build(&part, &[], &mats, origin, &mut |_| ());
    let half = (hi - lo) * 0.5;
    let (hx, hy, hz) = (half.x as f32, half.y as f32, half.z as f32);
    const GRID: i32 = 16;
    const DIRS: usize = 32;
    /// Rays of the fan that a picture shows.
    const FAN: usize = 6;
    /// Steepness of the rays that look for things below and above eye height.
    const TILTS: [f32; 2] = [-0.27, 0.23];
    let mut best: Option<(f32, V3, V3)> = None;
    for i in 0..GRID * GRID {
        let at = |k: i32, h: f32| ((k as f32 + 0.5) / GRID as f32 * 2.0 - 1.0) * h;
        let (x, y) = (at(i % GRID, hx), at(i / GRID, hy));
        // Down through the building: every gap a person can stand in, with something above.
        let mut z = hz + 0.1;
        let mut roof: Option<f32> = None;
        for _ in 0..64 {
            let down = v3(0.0, 0.0, -1.0);
            let Some(h) = shell.closest(&mut stacks, v3(x, y, z), down, 2.0 * hz + 1.0) else { break };
            let floor = z - h.t;
            let eye = v3(x, y, floor + EYE);
            // Not on or in the furniture: only something low, like a rug, may be underfoot.
            if roof.is_some_and(|r| (1.9..12.0).contains(&(r - floor)))
                && accel.closest(&mut stacks, eye, down, 2.0 * EYE).is_some_and(|h| h.t > EYE - 0.25)
            {
                // How far one sees, and how near the nearest thing is at any height.
                let mut far = [0f32; DIRS];
                let mut near = [0f32; DIRS];
                for (k, (far, near)) in far.iter_mut().zip(&mut near).enumerate() {
                    let (s, c) = sincos_turn(k as f32 / DIRS as f32);
                    // A ray that leaves the building shows no room.
                    *far = accel.closest(&mut stacks, eye, v3(c, s, 0.0), 40.0).map_or(1.0, |h| h.t.min(9.0));
                    let tilted = TILTS.map(|t| accel.closest(&mut stacks, eye, v3(c, s, t), 3.0).map_or(3.0, |h| h.t));
                    *near = tilted.into_iter().fold(*far, f32::min);
                }
                if near.iter().all(|d| *d > 0.45) {
                    for k in 0..DIRS {
                        let fan = |of: &[f32; DIRS]| (0..FAN).map(|j| of[(k + DIRS + j - FAN / 2) % DIRS]).collect::<Vec<f32>>();
                        // Nothing close may fill the picture.
                        let score = fan(&far).iter().sum::<f32>() / FAN as f32 + 1.5 * fan(&near).into_iter().fold(3.0, f32::min);
                        if best.is_none_or(|b| score > b.0) {
                            let (s, c) = sincos_turn((k as f32 - 0.5) / DIRS as f32);
                            best = Some((score, eye, v3(c, s, -0.05)));
                        }
                    }
                }
            }
            roof = Some(floor);
            z = floor - 1e-3;
        }
    }
    let (_, eye, dir) = best?;
    let world = |p: V3| Vec3::new(f64::from(p.x), f64::from(p.y), f64::from(p.z)) + origin;
    Some(look_at("Interior", world(eye), world(eye + dir), FOV))
}
