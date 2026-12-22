//! Broken, empty and hostile input gives an error or a picture, never a panic.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bidcad_doc::{LightKind, Material3d, Pattern3d};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_raytrace::{
    Error, Film, Options, Renderer, Tile, TileSamples, exterior_camera, interior_camera, render, scene_from_bytes, scene_to_bytes,
};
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
    let short = b.mesh(SceneMesh { normals: vec![], uvs: vec![[0.0; 2]], ..square(0.5) }, m);
    b.place(short, shift(0.0, 0.0, 0.5));
    let bare = b.mesh(SceneMesh { positions: vec![], ..square(0.5) }, m);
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

fn sample_scene() -> Scene {
    let mut b = Build::default();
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
