//! Small scenes built by hand, and measurements on them.

use std::sync::Arc;

use bidcad_doc::{Category3d, Handle, LightKind, Material3d, Scene3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_raytrace::{Film, Options, Renderer, Tile, look_at};
use bidcad_scene::{MeshPart, Node, Scene, SceneCamera, SceneLight, SceneMesh};

pub fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

pub fn shift(x: f64, y: f64, z: f64) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    (m.m[0][3], m.m[1][3], m.m[2][3]) = (x, y, z);
    m
}

#[derive(Default)]
pub struct Build {
    pub scene: Scene,
}

impl Build {
    /// Nothing around: no sun, sky or ground.
    pub fn dark() -> Build {
        let settings = Scene3d { sun: false, sky_strength: 0.0, ground: false, ..Scene3d::default() };
        Build { scene: Scene { settings, ..Scene::default() } }
    }

    pub fn material(&mut self, m: Material3d) -> u32 {
        self.scene.materials.push(m);
        self.scene.materials.len() as u32 - 1
    }

    pub fn paint(&mut self, color: [f32; 3], roughness: f32) -> u32 {
        self.material(Material3d { color, roughness, ..Material3d::default() })
    }

    pub fn mesh(&mut self, mut m: SceneMesh, material: u32) -> u32 {
        if m.parts.is_empty() {
            m.parts.push(MeshPart { name: String::new(), start: 0, count: m.indices.len() as u32, material });
        }
        self.scene.meshes.push(Arc::new(m));
        self.scene.meshes.len() as u32 - 1
    }

    pub fn place(&mut self, mesh: u32, transform: Mat4) {
        for p in &self.scene.meshes[mesh as usize].positions {
            let p = transform.apply(v(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
            if p.is_finite() {
                let (a, b) = self.scene.bounds.unwrap_or((p, p));
                self.scene.bounds = Some((v(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), v(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z))));
            }
        }
        self.scene.nodes.push(Node { name: String::new(), handle: Handle(1), layer: "0".into(), category: Category3d::Generic, mesh, transform });
    }

    pub fn cuboid(&mut self, lo: Vec3, hi: Vec3, material: u32) {
        let m = self.mesh(cuboid(lo, hi), material);
        self.place(m, Mat4::IDENTITY);
    }

    pub fn light(&mut self, kind: LightKind, at: Mat4, power: f64, size: [f64; 2]) -> &mut SceneLight {
        self.scene.lights.push(SceneLight {
            name: String::new(),
            handle: Handle(2),
            kind,
            transform: at,
            power,
            color: [1.0; 3],
            size,
            angle: 0.0,
            blend: 0.0,
        });
        self.scene.lights.last_mut().unwrap()
    }
}

/// A box with outward faces and UVs in metres.
pub fn cuboid(lo: Vec3, hi: Vec3) -> SceneMesh {
    let mut m = SceneMesh::default();
    let at = |i: usize, k: usize| [[lo.x, hi.x], [lo.y, hi.y], [lo.z, hi.z]][k][i];
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for side in 0..2 {
            let base = m.positions.len() as u32;
            for (i, j) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let mut p = [0f32; 3];
                (p[axis], p[a], p[b]) = (at(side, axis) as f32, at(i, a) as f32, at(j, b) as f32);
                let mut n = [0f32; 3];
                n[axis] = if side == 1 { 1.0 } else { -1.0 };
                m.positions.push(p);
                m.normals.push(n);
                // Horizontal coordinate first, height second on walls.
                m.uvs.push(match axis {
                    0 => [p[1], p[2]],
                    1 => [p[0], p[2]],
                    _ => [p[0], p[1]],
                });
            }
            let f = if side == 1 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
            m.indices.extend(f.map(|i| base + i));
        }
    }
    m
}

pub fn sphere(radius: f32, rings: u32) -> SceneMesh {
    let mut m = SceneMesh::default();
    let cols = rings * 2;
    for i in 0..=rings {
        let (s, c) = (i as f32 / rings as f32 * std::f32::consts::PI).sin_cos();
        for j in 0..=cols {
            let (y, x) = (j as f32 / cols as f32 * std::f32::consts::TAU).sin_cos();
            let n = [s * x, s * y, c];
            m.positions.push(n.map(|k| k * radius));
            m.normals.push(n);
            m.uvs.push([j as f32 / cols as f32 * std::f32::consts::TAU * radius, c.acos() * radius]);
        }
    }
    for i in 0..rings {
        for j in 0..cols {
            let (a, b) = (i * (cols + 1) + j, (i + 1) * (cols + 1) + j);
            m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    m
}

/// A flat square facing up, centred on the origin.
pub fn square(half: f32) -> SceneMesh {
    SceneMesh {
        positions: vec![[-half, -half, 0.0], [half, -half, 0.0], [half, half, 0.0], [-half, half, 0.0]].into(),
        normals: vec![[0.0, 0.0, 1.0]; 4].into(),
        uvs: vec![[-half, -half], [half, -half], [half, half], [-half, half]].into(),
        indices: vec![0, 1, 2, 0, 2, 3].into(),
        ..SceneMesh::default()
    }
}

/// A camera looking at a spot of `size` metres, without perspective.
pub fn spot(eye: Vec3, target: Vec3, size: f64) -> SceneCamera {
    SceneCamera { ortho: size, ..look_at("spot", eye, target, 1.0) }
}

pub fn options(camera: SceneCamera, side: u32, samples: u32) -> Options {
    Options { width: side, height: side, samples, camera: Some(camera), clamp: false, ..Options::default() }
}

/// Average radiance over the picture.
pub fn radiance(scene: Scene, o: Options) -> [f64; 3] {
    let (w, h, n) = (o.width, o.height, o.samples);
    let r = Renderer::new(Arc::new(scene), o).unwrap();
    let mut film = Film::new(w, h).unwrap();
    film.merge(&r.render_tile(Tile { x: 0, y: 0, width: w, height: h }, 0..n).unwrap()).unwrap();
    let mut sum = [0.0; 3];
    for y in 0..h {
        for x in 0..w {
            let c = film.mean(x, y);
            (0..3).for_each(|k| sum[k] += c[k]);
        }
    }
    sum.map(|s| s / f64::from(w * h) * f64::from(r.level()))
}

/// A picture as a PNG file (stored, not compressed).
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let crc = |d: &[u8]| {
        !d.iter().fold(!0u32, |mut c, b| {
            c ^= u32::from(*b);
            (0..8).for_each(|_| c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 });
            c
        })
    };
    let mut raw = Vec::new();
    for row in rgba.chunks_exact(width as usize * 4) {
        raw.push(0);
        raw.extend(row);
    }
    let mut z = vec![0x78, 1];
    let parts = raw.chunks(65535).count();
    for (i, c) in raw.chunks(65535).enumerate() {
        z.push(u8::from(i + 1 == parts));
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), x| {
        let a = (a + u32::from(*x)) % 65521;
        (a, (b + a) % 65521)
    });
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let body = [kind, data].concat();
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    };
    chunk(b"IHDR", &[&width.to_be_bytes()[..], &height.to_be_bytes(), &[8, 6, 0, 0, 0]].concat());
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

/// How a person of another size stands who is mirrored: turned, moved, and scaled unevenly.
pub fn uneven() -> Mat4 {
    let (s, c) = 0.6f64.sin_cos();
    Mat4 { m: [[-c * 1.3, -s * 0.8, 0.0, 0.4], [-s * 1.3, c * 0.8, 0.0, -0.3], [0.0, 0.0, 1.6, 0.7], [0.0, 0.0, 0.0, 1.0]] }
}

/// A mesh in the form a mirroring place gives it, facing out.
pub fn formed(m: &SceneMesh, place: &Mat4) -> SceneMesh {
    let mut out = m.clone();
    for p in &mut out.positions {
        let q = place.apply(v(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
        *p = [q.x as f32, q.y as f32, q.z as f32];
    }
    // Normals go with the inverse: for a turn after a scaling, that is each axis divided by its square.
    let axes = [0, 1, 2].map(|c| v(place.m[0][c], place.m[1][c], place.m[2][c]));
    for n in &mut out.normals {
        let q = (0..3).fold(Vec3::ZERO, |s, i| s + axes[i] * (f64::from(n[i]) / axes[i].dot(axes[i])));
        let q = q * (1.0 / q.len());
        *n = [q.x as f32, q.y as f32, q.z as f32];
    }
    out.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
    out
}
