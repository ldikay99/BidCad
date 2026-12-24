//! Broken, empty and hostile input gives an error or a picture, never a panic.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bidcad_doc::{Blend3d, LAYER_KINDS, Layer3d, LayerKind3d, LayerMask3d, LightKind, MaskBy3d, Material3d, Pattern3d};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_raytrace::{
    Developer, Error, Film, Options, Part, Renderer, Task, Tile, TileSamples, exterior_camera, interior_camera, render, scene_from_bytes,
    scene_to_bytes,
};
use bidcad_scene::picture::from_texels;
use bidcad_scene::{MeshPart, Scene, SceneMesh};

use crate::util::*;

fn tiny() -> Options {
    Options { width: 8, height: 6, samples: 4, threads: 1, ..Options::default() }
}

#[test]
fn an_empty_scene_shows_the_sky() {
    let i = render(Arc::new(Scene::default()), tiny(), &|_| true).unwrap();
    assert_eq!(i.rgba.len(), 8 * 6 * 4);
    assert!(i.rgba[2] > 60, "{:?}", &i.rgba[..4]);
    let dark = render(Arc::new(Build::dark().scene), tiny(), &|_| true).unwrap();
    assert!(dark.rgba.chunks(4).all(|p| p == [0, 0, 0, 255]));
}

#[test]
fn impossible_sizes_are_errors() {
    let s = Arc::new(Scene::default());
    for (width, height) in [(0, 0), (0, 5), (5, 0), (100_000, 1), (16_000, 16_000), (u32::MAX, u32::MAX)] {
        assert_eq!(render(s.clone(), Options { width, height, ..tiny() }, &|_| true), Err(Error::Size { width, height }));
        assert!(Film::new(width, height).is_err());
    }
    for samples in [0, u32::MAX] {
        assert_eq!(render(s.clone(), Options { samples, ..tiny() }, &|_| true), Err(Error::Samples(samples)));
    }
    let r = Renderer::new(s, tiny()).unwrap();
    for t in [Tile { x: 1, y: 0, width: 8, height: 1 }, Tile { x: u32::MAX, y: 0, width: 2, height: 1 }, Tile { x: 0, y: 0, width: 1, height: 7 }] {
        assert_eq!(r.render_tile(t, 0..1), Err(Error::Tile));
    }
    let nothing = r.render_tile(Tile::default(), 0..4).unwrap();
    let mut f = Film::new(8, 6).unwrap();
    f.merge(&nothing).unwrap();
    assert_eq!(f.samples(), 0);
    assert_eq!(r.finish(&f).unwrap().rgba.len(), 8 * 6 * 4);
    #[expect(clippy::reversed_empty_ranges)]
    let backwards = 5..2;
    assert!(r.render_tile(Tile { x: 0, y: 0, width: 2, height: 2 }, backwards).is_ok());
    assert!(r.finish(&Film::new(4, 4).unwrap()).is_err());
}

#[test]
fn a_render_can_be_cancelled() {
    let calls = AtomicU32::new(0);
    let stop = |_| calls.fetch_add(1, Ordering::Relaxed) < 2;
    assert_eq!(render(Arc::new(Scene::default()), Options { width: 200, height: 200, ..tiny() }, &stop), Err(Error::Cancelled));
    assert_eq!(calls.load(Ordering::Relaxed), 3);
}

#[test]
fn broken_triangles_are_skipped() {
    let mut b = Build::default();
    let m = b.paint([0.8, 0.1, 0.1], 0.5);
    let bad = [f32::NAN, f32::INFINITY, f32::MAX, -f32::MAX, 1e30];
    let mut mesh = square(1.0);
    for x in bad {
        let n = mesh.positions.len() as u32;
        mesh.positions.extend([[x, 0.0, 0.0], [0.0, x, 0.0], [0.0, 0.0, x]]);
        mesh.normals.extend([[x; 3]; 3]);
        mesh.uvs.extend([[x; 2]; 3]);
        mesh.indices.extend([n, n + 1, n + 2]);
    }
    // No area, one point, indices outside, a leftover index.
    mesh.indices.extend([0, 1, 1, 2, 2, 2, 0, 1, 9999, u32::MAX, 0, 1, 7]);
    mesh.parts = vec![
        MeshPart { name: String::new(), start: 0, count: u32::MAX, material: m },
        MeshPart { name: String::new(), start: u32::MAX, count: u32::MAX, material: 77 },
        MeshPart { name: String::new(), start: 3, count: 3, material: 99 },
    ];
    let id = b.mesh(mesh, m);
    b.place(id, Mat4::IDENTITY);
    let mut flat = Mat4::IDENTITY;
    flat.m[2][2] = 0.0;
    let mut nan = Mat4::IDENTITY;
    nan.m[1][1] = f64::NAN;
    let mut huge = Mat4::IDENTITY;
    huge.m[0][3] = 1e300;
    for t in [flat, nan, huge, Mat4 { m: [[0.0; 4]; 4] }] {
        b.place(id, t);
        b.light(LightKind::Area, t, 50.0, [1.0, 1.0]);
        b.light(LightKind::Point, t, f64::NAN, [f64::NAN, -1.0]);
        b.light(LightKind::Sun, t, 1e300, [0.0; 2]).angle = f64::INFINITY;
    }
    b.scene.nodes.push(bidcad_scene::Node { mesh: 12345, ..b.scene.nodes[0].clone() });
    // Attributes shorter than the points.
    let short = b.mesh(SceneMesh { normals: vec![].into(), uvs: vec![[0.0; 2]].into(), ..square(0.5) }, m);
    b.place(short, shift(0.0, 0.0, 0.5));
    let bare = b.mesh(SceneMesh { positions: vec![].into(), ..square(0.5) }, m);
    b.place(bare, shift(0.0, 0.0, 0.5));
    let r = render(Arc::new(b.scene.clone()), tiny(), &|_| true).unwrap();
    assert!(r.rgba.chunks(4).any(|p| p[0] > p[2]), "the good triangles are there: {:?}", &r.rgba[..64]);
    for c in [exterior_camera(&b.scene, f64::NAN), exterior_camera(&Scene::default(), 0.0)] {
        assert!(c.transform.m.iter().flatten().all(|x| x.is_finite()));
    }
    let _ = interior_camera(&b.scene);

    b.scene.bounds = Some((Vec3::new(f64::NAN, 0.0, 0.0), Vec3::new(f64::INFINITY, 0.0, 0.0)));
    for x in [f64::NAN, f64::INFINITY, 1e300, -1e300, 0.0] {
        let s = &mut b.scene.settings;
        (s.sun_azimuth, s.sun_altitude, s.sun_strength, s.sky_strength, s.north, s.ground_level, s.exposure) = (x, x, x, x, x, x, x);
        assert!(render(Arc::new(b.scene.clone()), tiny(), &|_| true).is_ok(), "{x}");
    }
}

#[test]
fn hostile_materials_and_cameras_render() {
    for x in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e38] {
        for pattern in [Pattern3d::None, Pattern3d::Tiles, Pattern3d::Water] {
            let mut b = Build::default();
            let m = b.material(Material3d {
                color: [x; 3],
                color2: [x; 3],
                roughness: x,
                metallic: x,
                opacity: if x == 0.0 { 1.0 } else { x },
                transmission: x,
                ior: x,
                clearcoat: x,
                emission: [x; 3],
                emission_strength: x,
                pattern,
                pattern_size: [x; 2],
                bump: x,
                ..Material3d::default()
            });
            b.cuboid(v(-1.0, -1.0, 0.0), v(1.0, 1.0, 1.0), m);
            assert!(render(Arc::new(b.scene.clone()), tiny(), &|_| true).is_ok());
            let mut c = exterior_camera(&b.scene, 1.0);
            (c.fov, c.ortho, c.exposure) = (f64::from(x), f64::from(x), f64::from(x));
            assert!(render(Arc::new(b.scene.clone()), Options { camera: Some(c.clone()), ..tiny() }, &|_| true).is_ok());
            c.transform.m[1] = [f64::from(x); 4];
            assert!(render(Arc::new(b.scene), Options { camera: Some(c), ..tiny() }, &|_| true).is_ok());
        }
    }
}

#[test]
fn hostile_layers_render() {
    for x in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e38] {
        for kinds in LAYER_KINDS.chunks(6) {
            let layers = kinds.iter().map(|k| Layer3d {
                amount: if x == 0.0 { None } else { Some(x) },
                scale: Some(x),
                height: Some(x),
                speed: Some(x),
                roughness: Some(x),
                color: Some([x; 3]),
                ..Layer3d::new(k.kind)
            });
            let m = Material3d {
                layers: layers.collect(),
                sheen: x,
                anisotropy: x,
                thin: x,
                coat_roughness: x,
                iridescence: x,
                clearcoat: 1.0,
                emission_strength: 1.0,
                ..Material3d::default()
            };
            let mut b = Build::default();
            let m = b.material(m);
            b.cuboid(v(-1.0, -1.0, 0.0), v(1.0, 1.0, 1.0), m);
            b.scene.time = f64::from(x);
            let scene = scene_from_bytes(&scene_to_bytes(&b.scene)).unwrap();
            assert!(render(Arc::new(scene), tiny(), &|_| true).is_ok());
        }
    }
}

/// A picture with a hole, red above and blue below, that shines.
fn poster() -> Material3d {
    let texels = (0..12).map(|i| if i == 5 { [0; 4] } else { [[250, 0, 0, 255], [0, 0, 250, 255]][i / 8] }).collect();
    let layer = Layer3d {
        picture: "p".into(),
        size: Some([1.0, 2.0]),
        at: Some([0.0, -1.0]),
        turn: Some(5.0),
        glow: Some(2.0),
        pixels: Some(Arc::new(from_texels(77, 4, 3, texels))),
        ..Layer3d::new(LayerKind3d::Picture)
    };
    Material3d { layers: vec![layer], ..Material3d::default() }
}

fn sample_scene() -> Scene {
    let mut b = Build::default();
    let wet = Layer3d { mask: LayerMask3d { by: MaskBy3d::Ground, from: Some(2.0), to: None }, speed: Some(0.5), ..Layer3d::new(LayerKind3d::Wet) };
    let off = Layer3d { on: false, seed: 9, color: Some([0.1, 0.2, 0.3]), blend: Some(Blend3d::Add), ..Layer3d::new(LayerKind3d::Moss) };
    let cloth = Material3d {
        sheen: 0.5,
        anisotropy: -0.2,
        thin: 0.3,
        coat_roughness: 0.4,
        iridescence: 0.1,
        layers: vec![wet, off],
        ..Material3d::default()
    };
    b.material(cloth);
    b.material(poster());
    b.scene.time = 1.25;
    let m = b.material(Material3d { name: "wood é".into(), pattern: Pattern3d::WoodPlanks, ..Material3d::default() });
    b.cuboid(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0), m);
    b.light(LightKind::Spot, shift(0.0, 0.0, 3.0), 12.0, [0.1, 0.2]).blend = 0.3;
    b.scene.cameras.push(exterior_camera(&b.scene, 1.5));
    b.scene.ground_openings = vec![vec![Vec2::new(-2.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::new(-1.5, 1.0)], Vec::new()];
    b.scene
}

#[test]
fn scenes_survive_the_trip_as_bytes() {
    for s in [sample_scene(), Scene::default(), Build::dark().scene] {
        assert_eq!(scene_from_bytes(&scene_to_bytes(&s)).unwrap(), s);
    }
    // Pictures are the same when their numbers are: here every texel counts.
    let levels = |s: &Scene| s.materials.iter().flat_map(|m| &m.layers).find_map(|l| l.pixels.clone()).unwrap().levels.clone();
    let s = sample_scene();
    assert_eq!(levels(&scene_from_bytes(&scene_to_bytes(&s)).unwrap()), levels(&s));
}

#[test]
fn a_picture_shows_and_lights_the_room() {
    // A shining board 2 m wide in the dark, before a white floor: red above, blue below.
    let mut b = Build::dark();
    let mut m = poster();
    (m.layers[0].size, m.layers[0].at, m.layers[0].turn) = (Some([2.0, 2.0]), Some([-1.0, 0.0]), None);
    m.color = [0.0; 3];
    let m = b.material(m);
    let mut board = square(1.0);
    // It stands on the ground and looks to -y; its texture coordinates are metres along it.
    board.positions = vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 2.0], [-1.0, 0.0, 2.0]].into();
    board.normals = vec![[0.0, -1.0, 0.0]; 4].into();
    board.uvs = vec![[-1.0, 0.0], [1.0, 0.0], [1.0, 2.0], [-1.0, 2.0]].into();
    let id = b.mesh(board, m);
    b.place(id, Mat4::IDENTITY);
    let white = b.paint([0.9; 3], 1.0);
    b.cuboid(v(-3.0, -4.0, -0.1), v(3.0, 0.0, 0.0), white);
    // The light itself, before anything exposes it: what is alone in the dark comes out pale.
    let seen = |eye: Vec3, at: Vec3| radiance(b.scene.clone(), options(spot(eye, at, 0.2), 4, 64));
    let [above, below] = [1.6, 0.2].map(|z| seen(v(0.5, -3.0, z), v(0.5, 0.0, z)));
    let floor = seen(v(0.0, -1.0, 3.0), v(0.0, -1.0, 0.0));
    // The eye takes in a sign mildly: 1.91, the red of the picture times its glow of 2, is seen as 0.81.
    let mild = |c: f64| c > 0.8 && c < 0.9;
    assert!(mild(above[0]) && above[2] < 0.01, "red above: {above:?}");
    assert!(mild(below[2]) && below[0] < 0.01, "blue below: {below:?}");
    assert!(floor[0] > 0.01 && floor[2] > 0.01, "its light is on the floor: {floor:?}");
}

#[test]
fn hostile_bytes_are_errors() {
    let good = scene_to_bytes(&sample_scene());
    for n in 0..good.len() {
        assert!(scene_from_bytes(&good[..n]).is_err(), "cut at {n}");
    }
    assert!(scene_from_bytes(&[good.clone(), vec![0]].concat()).is_err());
    assert!(scene_from_bytes(&vec![0xff; 1 << 20]).is_err());
    let mut h = 7u32;
    for i in 0..4000 {
        let mut b = good.clone();
        for _ in 0..=i % 4 {
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = (h >> 8) as usize % b.len();
            b[at] = if i % 3 == 0 { 0xff } else { b[at] ^ (1 << (h & 7)) };
        }
        if let Ok(s) = scene_from_bytes(&b)
            && i % 40 == 0
        {
            let _ = render(Arc::new(s), Options { samples: 1, ..tiny() }, &|_| true);
        }
    }
    let r = Renderer::new(Arc::new(sample_scene()), tiny()).unwrap();
    let t = r.render_tile(Tile { x: 2, y: 1, width: 3, height: 2 }, 0..2).unwrap();
    let good = t.to_bytes();
    assert_eq!(TileSamples::from_bytes(&good).unwrap(), t);
    for n in 0..good.len() {
        assert!(TileSamples::from_bytes(&good[..n]).is_err());
    }
    let mut wide = good.clone();
    wide[8..16].fill(0xff);
    assert!(TileSamples::from_bytes(&wide).is_err());
    let mut nan = good.clone();
    nan[24..32].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(TileSamples::from_bytes(&nan).is_err());
}

/// A furnished corner with everything a prepared scene holds: things placed once and often, a
/// window, a lamp, patterns.
fn prepared_scene() -> bidcad_scene::Scene {
    let mut b = Build { scene: sample_scene() };
    let wood = b.material(Material3d { pattern: Pattern3d::WoodPlanks, ..Material3d::default() });
    let glass = b.material(Material3d { transmission: 1.0, roughness: 0.0, ..Material3d::default() });
    let ball = b.mesh(sphere(0.2, 40), wood);
    for i in 0..3 {
        b.place(ball, shift(f64::from(i) - 1.0, 0.6, 0.4));
    }
    b.cuboid(v(-1.0, -1.0, 0.0), v(1.0, -0.99, 1.0), glass);
    b.scene
}

#[test]
fn a_prepared_scene_gives_the_same_picture_and_broken_ones_are_errors() {
    let o = || Options { samples: 2, ..tiny() };
    let r = Renderer::prepare(&prepared_scene(), o(), &mut |_| ()).unwrap();
    let mut good = Vec::new();
    r.write(&mut |b| good.extend(b));
    let whole = Tile { x: 0, y: 0, width: o().width, height: o().height };
    let made = r.render_tile(whole, 0..2).unwrap();
    let opened = Renderer::open(&mut &good[..], o()).unwrap();
    assert_eq!(opened.render_tile(whole, 0..2).unwrap(), made);
    let mut film = Film::new(whole.width, whole.height).unwrap();
    film.merge(&made).unwrap();
    let developer = Developer::open(&mut &good[..], o()).unwrap();
    assert_eq!(developer.finish(&film).unwrap(), r.finish(&film).unwrap());

    for n in (0..good.len()).step_by(97) {
        assert!(Renderer::open(&mut &good[..n], o()).is_err(), "cut at {n}");
    }
    let mut h = 7u32;
    for i in 0..200 {
        let mut b = good.clone();
        for _ in 0..=i % 4 {
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = (h >> 8) as usize % b.len();
            b[at] = if i % 3 == 0 { 0xff } else { b[at] ^ (1 << (h & 7)) };
        }
        if let Ok(r) = Renderer::open(&mut &b[..], o()) {
            let _ = r.render_tile(whole, 0..1);
        }
    }
}

#[test]
fn broken_tasks_and_parts_are_errors() {
    let r = Renderer::new(Arc::new(sample_scene()), Options { width: 400, height: 300, ..tiny() }).unwrap();
    let mut c = bidcad_raytrace::Conductor::new(r.developer().clone()).unwrap();
    let sketch = c.next_round().unwrap().tasks;
    let parts: Vec<_> = sketch.iter().map(|t| r.work(t.clone()).unwrap()).collect();
    parts.iter().for_each(|p| c.merge(p.clone()).unwrap());
    let lit = c.next_round().unwrap().tasks;
    let samples = Task::Samples(r.jobs()[0].clone());
    let mut h = 7u32;
    let mut broken = |good: &[u8], i: usize| {
        let mut b = good.to_vec();
        for _ in 0..=i % 3 {
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = (h >> 8) as usize % b.len().min(200);
            b[at] = if i.is_multiple_of(3) { 0xff } else { b[at] ^ (1 << (h & 7)) };
        }
        b
    };
    let clean = c.last_round().unwrap().tasks;
    let clean = [c.filled(&clean[0])];
    for t in [&sketch[0], &lit[0], &samples, &clean[0]] {
        let (task, part) = (t.to_bytes(), r.work(t.clone()).unwrap().to_bytes());
        assert!(Task::from_bytes(&task[..task.len() - 1]).is_err() && Part::from_bytes(&part[..part.len() - 1]).is_err());
        for i in 0..200 {
            if let Ok(Task::Light { patches, first, paths }) = Task::from_bytes(&broken(&task, i)) {
                let _ = r.work(Task::Light { patches, first, paths: paths.min(2) });
            }
            if let Ok(p) = Part::from_bytes(&broken(&part, i)) {
                let _ = c.merge(p);
            }
        }
    }
    let _ = c.image(true);
}
