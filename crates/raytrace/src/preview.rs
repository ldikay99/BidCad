//! A small picture of one material in the light of a studio, fast enough to follow a slider. The
//! surface is the one of the renders; of the light only the first step is followed, from a fixed set
//! of directions, so that the picture has no noise.

use std::sync::Arc;

use bidcad_doc::{Category3d, Handle, Material3d, Scene3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::pattern::det;
use bidcad_scene::{MeshPart, Node, Scene, SceneMesh};

use crate::accel::Stacks;
use crate::bsdf::Bsdf;
use crate::math::{Frame, V3, v3};
use crate::tonemap;
use crate::tracer::World;
use crate::{Environment, Image, Options};

/// What the material is shown on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// A ball, a metre across.
    #[default]
    Ball,
    /// The corner of a wall, a metre and a half high, standing on the ground.
    Wall,
}

impl Shape {
    pub fn named(t: &str) -> Option<Shape> {
        match t {
            "ball" => Some(Shape::Ball),
            "wall" => Some(Shape::Wall),
            _ => None,
        }
    }
}

/// Largest picture, pixels on a side.
pub const MAX_PREVIEW: u32 = 512;
/// Directions tried for each pixel: of the surface's own choice, and per lamp.
const OWN: u32 = 12;
const PER_LAMP: u32 = 5;
/// From light to brightness.
const EXPOSURE: f32 = 0.62;

/// A soft lamp of the studio: where it is, the cosine of its half angle, and its light.
struct Soft {
    to: V3,
    cos: f32,
    light: V3,
}

impl Soft {
    fn new(to: V3, cos: f32, light: [f32; 3]) -> Soft {
        Soft { to: to.unit_or(v3(0.0, 0.0, 1.0)), cos, light: V3::from(light) }
    }

    /// Its light in direction `d`: soft at the rim.
    fn seen(&self, d: V3) -> V3 {
        let t = ((d.dot(self.to) - self.cos) / (1.0 - self.cos) * 4.0).clamp(0.0, 1.0);
        self.light * (t * t * (3.0 - 2.0 * t))
    }

    /// Of a direction among those of [`Soft::way`].
    fn density(&self, d: V3) -> f32 {
        if d.dot(self.to) < self.cos { 0.0 } else { 1.0 / (std::f32::consts::TAU * (1.0 - self.cos)) }
    }

    fn way(&self, (u, v): (f32, f32)) -> V3 {
        let c = 1.0 - v * (1.0 - self.cos);
        let (s, k) = (det::sincos_turn(u), (1.0 - c * c).max(0.0).sqrt());
        Frame::new(self.to).world(v3(k * s.1, k * s.0, c))
    }
}

/// The light that the shape stands in.
pub struct Studio {
    lamps: [Soft; 3],
}

impl Studio {
    fn new() -> Studio {
        Studio {
            lamps: [
                Soft::new(v3(-0.62, -0.62, 0.72), 0.94, [9.6, 9.2, 8.6]),
                Soft::new(v3(0.95, 0.1, 0.42), 0.965, [4.6, 5.0, 5.8]),
                Soft::new(v3(-0.5, 0.85, 0.5), 0.975, [3.4, 3.4, 3.6]),
            ],
        }
    }

    /// Light from direction `d`: walls and floor, brighter above, and the lamps.
    pub fn light(&self, d: V3) -> V3 {
        let up = (d.z * 0.5 + 0.5).clamp(0.0, 1.0);
        let floor = ((0.08 - d.z) * 6.0).clamp(0.0, 1.0);
        let wall = v3(0.36, 0.38, 0.41).lerp(v3(0.98, 1.0, 1.04), up * up).lerp(v3(0.34, 0.32, 0.30), floor * 0.75);
        self.lamps.iter().fold(wall, |a, l| a + l.seen(d))
    }

    /// What stands behind a clear material: bright and dark stripes, so that it can be seen to be clear.
    pub fn behind(&self, d: V3) -> V3 {
        let k = (d.x / d.y.abs().max(0.2) * 3.2 + d.z * 1.1).rem_euclid(1.0);
        let edge = ((k - 0.5).abs() - 0.25) * 24.0;
        v3(0.16, 0.2, 0.26).lerp(v3(0.92, 0.9, 0.86), edge.clamp(0.0, 1.0))
    }

    /// What a surface sends back of all this; `k` picks one of four sets of directions.
    pub fn shine(&self, b: &Bsdf, k: u32) -> V3 {
        let place = |i: u32, n: u32| {
            let i = i * 4 + k;
            ((i as f32 * 0.754_877_7 + 0.5).fract(), (i as f32 + 0.5) / (4 * n) as f32)
        };
        let mut sum = V3::ZERO;
        let own = OWN as f32;
        for i in 0..OWN {
            // Which of its lobes has nothing to do with where in it.
            let lobe = ((i * 7 % OWN) as f32 + 0.5) / own;
            if let Some(s) = b.sample(lobe, place(i, OWN)) {
                let lamps: f32 = self.lamps.iter().map(|l| l.density(s.wi)).sum();
                let share = own * s.pdf / (own * s.pdf + PER_LAMP as f32 * lamps);
                sum += self.light(s.wi) * s.weight * (share / own);
            }
        }
        for l in &self.lamps {
            for i in 0..PER_LAMP {
                let d = l.way(place(i, PER_LAMP));
                let ((f, pdf), here) = (b.eval(d), l.density(d));
                if here > 0.0 {
                    sum += self.light(d) * f * (1.0 / (own * pdf + PER_LAMP as f32 * here));
                }
            }
        }
        sum
    }
}

fn mesh(shape: Shape) -> SceneMesh {
    let mut m = SceneMesh::default();
    match shape {
        Shape::Ball => {
            let (rings, cols, radius) = (40u32, 80u32, 0.5f32);
            for i in 0..=rings {
                let v = i as f32 / rings as f32;
                let (s, c) = det::sincos_turn(v * 0.5);
                for j in 0..=cols {
                    let u = j as f32 / cols as f32;
                    // The seam is at the back.
                    let (y, x) = det::sincos_turn(u + 0.25);
                    let n = [s * x, s * y, c];
                    m.positions.push([n[0] * radius, n[1] * radius, (n[2] + 1.0) * radius]);
                    m.normals.push(n);
                    m.uvs.push([u * std::f32::consts::TAU * radius, (1.0 - v) * std::f32::consts::PI * radius]);
                }
            }
            for i in 0..rings {
                for j in 0..cols {
                    let (a, b) = (i * (cols + 1) + j, (i + 1) * (cols + 1) + j);
                    m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
                }
            }
        }
        Shape::Wall => {
            let (lo, hi) = ([-0.6f32, -0.2, 0.0], [0.6f32, 0.2, 1.1]);
            for (n, u, v) in
                [([0i32, -1, 0], 0usize, 2usize), ([1, 0, 0], 1, 2), ([0, 1, 0], 0, 2), ([-1, 0, 0], 1, 2), ([0, 0, 1], 0, 1), ([0, 0, -1], 0, 1)]
            {
                let base = m.positions.len() as u32;
                for (i, j) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                    let ends = [lo, hi];
                    let mut p = [0f32; 3];
                    for (k, p) in p.iter_mut().enumerate() {
                        let end = if k == u {
                            i
                        } else if k == v {
                            j
                        } else {
                            usize::from(n[k] > 0)
                        };
                        *p = ends[end][k];
                    }
                    m.positions.push(p);
                    m.normals.push(n.map(|x| x as f32));
                    m.uvs.push([p[u] + 2.0, p[v]]);
                }
                let outward = matches!(n, [0, -1, 0] | [1, 0, 0] | [0, 0, 1]);
                let order = if outward { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
                m.indices.extend(order.map(|k| base + k));
            }
        }
    }
    m.parts.push(MeshPart { name: String::new(), start: 0, count: m.indices.len() as u32, material: 0 });
    m
}

/// `m` at a moment (seconds), on `shape`: a square picture, sRGB with alpha, clear around the shape.
pub fn preview(m: &Material3d, shape: Shape, side: u32, time: f64) -> Image {
    let side = side.clamp(8, MAX_PREVIEW);
    let (lo, hi) = match shape {
        Shape::Ball => (Vec3::new(-0.5, -0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
        Shape::Wall => (Vec3::new(-0.6, -0.2, 0.0), Vec3::new(0.6, 0.2, 1.1)),
    };
    let node =
        Node { name: String::new(), handle: Handle(1), layer: String::new(), category: Category3d::Generic, mesh: 0, transform: Mat4::IDENTITY };
    let scene = Scene {
        meshes: vec![Arc::new(mesh(shape))],
        nodes: vec![node],
        materials: vec![m.clone()],
        settings: Scene3d { ground: false, sun: false, ..Scene3d::default() },
        bounds: Some((lo, hi)),
        time: if time.is_finite() { time } else { 0.0 },
        ..Scene::default()
    };
    let world = World::new(&scene, &Options { environment: Environment::Uniform([0.5; 3]), ..Options::default() }, None, &mut |_| {});
    let studio = Studio::new();
    // From the front, a little from above, so near that the shape fills the picture. `half`: of the
    // picture, at depth 1. Places count from the middle of the shape.
    let (eye, half) = match shape {
        Shape::Ball => (v3(0.0, -4.2, 0.75), 0.124),
        Shape::Wall => (v3(-2.5, -3.4, 0.95), 0.175),
    };
    let forward = (-eye).unit_or(v3(0.0, 1.0, 0.0));
    let right = forward.cross(v3(0.0, 0.0, 1.0)).unit_or(v3(1.0, 0.0, 0.0));
    let up = right.cross(forward);
    let mut stacks = Stacks::new();
    let pixel = 2.0 * half / side as f32;
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (mut sum, mut hits) = (V3::ZERO, 0u32);
            for k in 0..4u32 {
                let at = |x: u32, sub: u32| (x as f32 + 0.25 + 0.5 * sub as f32) * pixel - half;
                let d = (forward + right * at(x, k & 1) - up * at(y, k >> 1)).unit_or(forward);
                if let Some(c) = world.in_studio(&mut stacks, eye, d, pixel * 0.7, &studio, k) {
                    sum += c;
                    hits += 1;
                }
            }
            let [r, g, b, _] = tonemap::curve(sum * (1.0 / hits.max(1) as f32), EXPOSURE);
            rgba.extend([r, g, b, (hits * 255 / 4) as u8]);
        }
    }
    Image { width: side, height: side, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bidcad_scene::{library, looks};

    fn mean(i: &Image) -> [f32; 4] {
        let mut sum = [0f32; 4];
        for p in i.rgba.as_chunks::<4>().0 {
            sum.iter_mut().zip(p).for_each(|(s, p)| *s += f32::from(*p));
        }
        sum.map(|s| s / (i.width * i.height) as f32)
    }

    #[test]
    fn every_look_has_a_picture_and_the_same_one_again() {
        for m in looks::looks() {
            for shape in [Shape::Ball, Shape::Wall] {
                let a = preview(&m, shape, 40, 1.5);
                assert_eq!(a, preview(&m, shape, 40, 1.5), "{}", m.name);
                let [r, g, b, alpha] = mean(&a);
                assert!((60.0..240.0).contains(&alpha), "{} covers {alpha}", m.name);
                assert!(r + g + b > 20.0, "{} is black", m.name);
            }
        }
    }

    #[test]
    fn colours_and_layers_show() {
        let red = Material3d { color: [0.8, 0.1, 0.1], ..Material3d::default() };
        let [r, g, _, _] = mean(&preview(&red, Shape::Ball, 48, 0.0));
        assert!(r > 2.0 * g, "{r} {g}");
        let wet = library::builtin("asphalt.wet").unwrap();
        let dry = Material3d { layers: Vec::new(), ..wet.clone() };
        assert_ne!(preview(&wet, Shape::Wall, 48, 0.0), preview(&dry, Shape::Wall, 48, 0.0));
    }

    #[test]
    fn hostile_materials_and_sizes_end_in_a_picture() {
        let bad = Material3d { color: [f32::NAN; 3], roughness: f32::INFINITY, ior: -1.0, transmission: 2.0, ..Material3d::default() };
        let i = preview(&bad, Shape::Ball, 0, f64::NAN);
        assert_eq!(i.rgba.len(), (i.width * i.height * 4) as usize);
        assert_eq!(preview(&bad, Shape::Wall, 100_000, 0.0).width, MAX_PREVIEW);
    }
}
