//! A small hand-made scene for the 3D exporters: a room corner with instanced boxes, a glass
//! ball, a glowing panel, one light of each kind and two cameras.

use std::sync::Arc;

use bidcad_doc::{Category3d, Common, Drawing, EntityKind, Handle, LightKind, Material3d, Model3d, Pattern3d, Scene3d, Shape3d, Space};
use bidcad_geom::{Mat4, Vec3};
use bidcad_io::model3d::{BakedTextures, Image, ImportOptions, read_gltf};
use bidcad_scene::{MeshPart, Node, Scene, SceneCamera, SceneLight, SceneMesh};

pub fn at(x: f64, y: f64, z: f64) -> Mat4 {
    Mat4 { m: [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]] }
}

/// A box from the origin with flat sides, the last side a part of its own when `parts` has two.
pub fn boxed(sx: f32, sy: f32, sz: f32, materials: &[u32]) -> SceneMesh {
    let mut m = SceneMesh::default();
    let sides: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([0.0, 0.0, 0.0], [0.0, sy, 0.0], [sx, 0.0, 0.0]),
        ([0.0, 0.0, 0.0], [sx, 0.0, 0.0], [0.0, 0.0, sz]),
        ([sx, 0.0, 0.0], [0.0, sy, 0.0], [0.0, 0.0, sz]),
        ([sx, sy, 0.0], [-sx, 0.0, 0.0], [0.0, 0.0, sz]),
        ([0.0, sy, 0.0], [0.0, -sy, 0.0], [0.0, 0.0, sz]),
        ([0.0, 0.0, sz], [sx, 0.0, 0.0], [0.0, sy, 0.0]),
    ];
    let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    for (o, u, v) in sides {
        let first = m.positions.len() as u32;
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        for (a, b) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            m.positions.push(std::array::from_fn(|k| o[k] + u[k] * a + v[k] * b));
            m.normals.push(n.map(|c| c / len(n)));
            m.uvs.push([len(u) * a, len(v) * b]);
        }
        m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    let part = |name: &str, start, count, material| MeshPart { name: name.into(), start, count, material };
    m.parts = match materials {
        [a, b] => vec![part("", 0, 30, *a), part("top", 30, 6, *b)],
        a => vec![part("", 0, 36, a[0])],
    };
    m
}

fn ball(r: f32, material: u32) -> SceneMesh {
    let (nu, nv) = (32u32, 16u32);
    let mut m = SceneMesh::default();
    for j in 0..=nv {
        for i in 0..=nu {
            let (a, b) = (i as f32 / nu as f32 * std::f32::consts::TAU, j as f32 / nv as f32 * std::f32::consts::PI);
            let n = [b.sin() * a.cos(), b.sin() * a.sin(), -b.cos()];
            m.positions.push(n.map(|c| c * r));
            m.normals.push(n);
            m.uvs.push([a * r, b * r]);
        }
    }
    for j in 0..nv {
        for i in 0..nu {
            let a = j * (nu + 1) + i;
            m.indices.extend([a, a + 1, a + nu + 2, a, a + nu + 2, a + nu + 1]);
        }
    }
    m.parts = vec![MeshPart { name: String::new(), start: 0, count: m.indices.len() as u32, material }];
    m
}

/// A transform at `eye` looking at `target` along -Z.
pub fn look(eye: Vec3, target: Vec3) -> Mat4 {
    let z = (eye - target).normalized();
    let x = Vec3::Z.cross(z).normalized();
    let y = z.cross(x);
    Mat4 { m: [[x.x, y.x, z.x, eye.x], [x.y, y.y, z.y, eye.y], [x.z, y.z, z.z, eye.z], [0.0, 0.0, 0.0, 1.0]] }
}

pub fn scene() -> Scene {
    let mat = |name: &str, color: [f32; 3]| Material3d { name: name.into(), color, ..Material3d::default() };
    let materials = vec![
        Material3d { pattern: Pattern3d::Tiles, pattern_size: [0.5, 0.5], roughness: 0.3, ..mat("Tiles", [0.8, 0.75, 0.7]) },
        mat("Plaster", [0.9, 0.88, 0.84]),
        Material3d { roughness: 0.35, clearcoat: 0.6, ..mat("Red lacquer", [0.75, 0.1, 0.08]) },
        Material3d { metallic: 1.0, roughness: 0.2, ..mat("Brass", [0.9, 0.7, 0.35]) },
        Material3d { transmission: 1.0, ior: 1.52, roughness: 0.0, ..mat("Glass", [0.95, 1.0, 0.98]) },
        Material3d { emission: [1.0, 0.8, 0.5], emission_strength: 6.0, ..mat("Lamp", [1.0, 0.9, 0.8]) },
        Material3d { opacity: 0.5, ..mat("Curtain", [0.3, 0.4, 0.8]) },
        Material3d { roughness: 0.95, ..mat("grass", [0.33, 0.45, 0.2]) },
    ];
    let meshes = [
        boxed(6.0, 5.0, 0.2, &[0]),
        boxed(6.0, 0.15, 2.8, &[1]),
        boxed(0.5, 0.5, 0.5, &[2, 3]),
        ball(0.4, 4),
        boxed(0.8, 0.04, 0.4, &[5]),
        boxed(1.2, 0.02, 1.8, &[6]),
    ];
    let node = |h: u64, name: &str, layer: &str, category, mesh, transform| Node {
        name: name.into(),
        handle: Handle(h),
        layer: layer.into(),
        category,
        mesh,
        transform,
    };
    let quarter = Mat4 { m: [[0.0, -1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] };
    let mut tilted = at(3.6, 2.4, 0.0);
    // Turned 30°, twice as high.
    let (s, c) = 30f64.to_radians().sin_cos();
    (tilted.m[0][0], tilted.m[0][1], tilted.m[1][0], tilted.m[1][1], tilted.m[2][2]) = (c, -s, s, c, 2.0);
    let light = |h: u64, name: &str, kind, transform, power, size, angle| SceneLight {
        name: name.into(),
        handle: Handle(h),
        kind,
        transform,
        power,
        color: [1.0, 0.85, 0.65],
        size,
        angle,
        blend: 0.4,
    };
    Scene {
        meshes: meshes.into_iter().map(Arc::new).collect(),
        nodes: vec![
            node(0x10, "Floor", "A-FLOR", Category3d::Floor, 0, at(0.0, 0.0, -0.2)),
            node(0x11, "North wall", "A-WALL", Category3d::Wall, 1, at(0.0, 4.85, 0.0)),
            node(0x12, "West wall", "A-WALL", Category3d::Wall, 1, at(0.15, 0.0, 0.0).mul(&quarter)),
            node(0x13, "Stool", "A-FURN", Category3d::Furniture, 2, at(1.2, 1.4, 0.0)),
            node(0x14, "Stool", "A-FURN", Category3d::Furniture, 2, tilted),
            node(0x15, "Ball", "A-FURN", Category3d::Decoration, 3, at(2.6, 1.6, 0.4)),
            node(0x16, "Panel", "E-LITE", Category3d::Lighting, 4, at(3.0, 4.8, 1.9)),
            node(0x17, "Curtain", "A-FURN", Category3d::Decoration, 5, at(4.4, 4.7, 0.2)),
        ],
        materials,
        lights: vec![
            light(0x20, "Pendant", LightKind::Point, at(1.5, 3.0, 2.2), 15.0, [0.05, 0.0], 0.0),
            light(0x21, "Spot", LightKind::Spot, look(Vec3::new(4.5, 2.0, 2.6), Vec3::new(3.8, 2.8, 0.0)), 40.0, [0.04, 0.0], 1.0),
            light(0x22, "Ceiling", LightKind::Area, at(3.0, 2.5, 2.7), 30.0, [1.2, 0.6], 0.0),
        ],
        cameras: vec![
            SceneCamera {
                name: "Entrance".into(),
                handle: Handle(0x30),
                transform: look(Vec3::new(5.6, -2.6, 2.1), Vec3::new(2.4, 2.4, 0.8)),
                fov: 1.1,
                ortho: 0.0,
                exposure: 1.0,
                focus: 0.0,
                opening: 0.0,
            },
            SceneCamera {
                name: "Top".into(),
                handle: Handle(0x31),
                transform: at(3.0, 2.5, 20.0),
                fov: 1.0,
                ortho: 8.0,
                exposure: 2.0,
                focus: 0.0,
                opening: 0.0,
            },
        ],
        settings: Scene3d { camera: "30".into(), width: 320, height: 180, samples: 16, ground_level: -0.2, ..Scene3d::default() },
        bounds: Some((Vec3::new(0.0, 0.0, -0.2), Vec3::new(6.0, 5.0, 2.8))),
        ground_openings: Vec::new(),
        tours: Vec::new(),
        problems: Vec::new(),
        time: 0.0,
    }
}

/// Tiles baked to a small picture: a light square with a dark joint at its left and bottom.
pub fn textures(m: &Material3d) -> Option<BakedTextures> {
    let n = 64u32;
    let paint = |f: &dyn Fn(bool) -> [u8; 3]| {
        let rgba = (0..n * n).flat_map(|i| {
            let [r, g, b] = f(i % n < 2 || i / n >= n - 2);
            [r, g, b, 255]
        });
        Image { width: n, height: n, rgba: rgba.collect() }
    };
    (m.pattern == Pattern3d::Tiles).then(|| BakedTextures {
        color: Some(paint(&|joint| if joint { [60, 55, 50] } else { [205, 190, 178] })),
        normal: Some(paint(&|_| [128, 128, 255])),
        surface: Some(paint(&|joint| if joint { [0, 240, 0] } else { [0, 76, 0] })),
        size: m.pattern_size,
        ..BakedTextures::default()
    })
}

/// Three people who are one figure in different sizes, two of them mirrored: one mesh, three places.
pub fn people() -> Scene {
    let mut d = Drawing::new_metric();
    d.header.set_i64("INSUNITS", 6);
    for (i, (h, w, mirror)) in [(1.55, 0.44, 1.0), (1.72, 0.5, 0.0), (1.9, 0.52, 1.0)].into_iter().enumerate() {
        let params = [("h", h), ("w", w), ("mirror", mirror)].map(|(n, v)| (n.to_string(), v)).into();
        let (s, c) = (0.7 * i as f64).sin_cos();
        let placement = Mat4 { m: [[c, -s, 0.0, 2.0 * i as f64], [s, c, 0.0, 1.0], [0.0, 0.0, 1.0, 0.1], [0.0, 0.0, 0.0, 1.0]] };
        let m = Model3d { name: format!("Person {i}"), shape: Shape3d::Component { id: "person".into(), params }, placement, ..Model3d::default() };
        d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    }
    let s = bidcad_scene::build(&d, &bidcad_scene::BuildOptions::default());
    assert_eq!((s.nodes.len(), s.meshes.len()), (3, 1), "{:?}", s.problems);
    s
}

/// Checks what a program finds in a GLB of [`people`]: everyone in the right size and place, facing out,
/// and the figure in the file once.
pub fn check_people(glb: &[u8], s: &Scene) {
    let got = read_gltf(glb, &ImportOptions { drawing_unit: 1.0, ..ImportOptions::default() }).unwrap();
    let mut meshes = std::collections::HashSet::new();
    for n in &s.nodes {
        let volume = |t: [Vec3; 3]| t[0].dot(t[1].cross(t[2])) / 6.0;
        let (mut lo, mut hi, mut inside) = (Vec3::new(9.0, 9.0, 9.0), Vec3::new(-9.0, -9.0, -9.0), 0.0);
        let own = got.objects.iter().filter(|o| o.name == n.name || o.name.starts_with(&format!("{} (", n.name)));
        for o in own {
            let Shape3d::Mesh { mesh } = &o.shape else { panic!("{:?}", o.shape) };
            meshes.insert(Arc::as_ptr(mesh));
            let points: Vec<Vec3> = mesh.points.iter().map(|p| o.placement.apply(Vec3::new(p[0].into(), p[1].into(), p[2].into()))).collect();
            for p in &points {
                (lo, hi) = (Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)), Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)));
            }
            // A mirroring placement turns the winding, as programs expect.
            let [x, y, z] = [0, 1, 2].map(|c| Vec3::new(o.placement.m[0][c], o.placement.m[1][c], o.placement.m[2][c]));
            let side = x.cross(y).dot(z).signum();
            inside += side * mesh.triangles.iter().map(|t| volume(t.map(|i| points[i as usize]))).sum::<f64>();
        }
        let m = &s.meshes[n.mesh as usize];
        let points: Vec<Vec3> = m.positions.iter().map(|p| n.transform.apply(Vec3::new(p[0].into(), p[1].into(), p[2].into()))).collect();
        let side = if n.transform.m[0][0] * n.transform.m[1][1] - n.transform.m[0][1] * n.transform.m[1][0] < 0.0 { -1.0 } else { 1.0 };
        let real = side * m.indices.as_chunks::<3>().0.iter().map(|t| volume(t.map(|i| points[i as usize]))).sum::<f64>();
        assert!(real > 0.03 && (inside - real).abs() < 0.001 * real, "{}: {inside} m3 of {real}", n.name);
        let top = points.iter().map(|p| p.z).fold(f64::MIN, f64::max);
        let (left, right) = points.iter().fold((f64::MAX, f64::MIN), |b, p| (b.0.min(p.x), b.1.max(p.x)));
        assert!((hi.z - top).abs() < 1e-4 && (lo.x - left).abs() < 1e-4 && (hi.x - right).abs() < 1e-4, "{}: {lo:?} to {hi:?}", n.name);
    }
    let parts = s.meshes[0].parts.len();
    assert_eq!(meshes.len(), parts, "each part of the figure is there once");
}
