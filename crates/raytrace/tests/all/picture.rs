//! A furnished room and a small house: checked by numbers here, and written as pictures to look
//! at when `BIDCAD_RENDER_OUT` names a folder.

use std::sync::Arc;

use bidcad_doc::{Category3d, LightKind, Material3d, Pattern3d, Scene3d};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_raytrace::{Image, Options, interior_camera, look_at, render, scene_to_bytes};
use bidcad_scene::{Scene, SceneCamera};

use crate::util::*;

fn mat(color: [f32; 3], color2: [f32; 3], roughness: f32, pattern: Pattern3d, size: [f32; 2]) -> Material3d {
    Material3d { color, color2, roughness, pattern, pattern_size: size, bump: 1.0, ..Material3d::default() }
}

/// A living room 5 x 6 x 2.7 m with a wide window towards the sun.
pub fn room(sun: bool, lamps: bool) -> Scene {
    let mut b = Build::default();
    b.scene.settings =
        Scene3d { sun: true, sun_azimuth: 262f64.to_radians(), sun_altitude: if sun { 34f64.to_radians() } else { -0.25 }, ..Scene3d::default() };
    let wall = b.material(mat([0.93, 0.92, 0.90], [0.85; 3], 0.9, Pattern3d::Plaster, [1.0, 1.0]));
    let floor = b.material(Material3d { clearcoat: 0.25, ..mat([0.72, 0.53, 0.35], [0.42, 0.27, 0.15], 0.42, Pattern3d::WoodPlanks, [0.14, 1.4]) });
    let brick = b.material(mat([0.66, 0.36, 0.27], [0.74, 0.71, 0.66], 0.9, Pattern3d::Bricks, [0.24, 0.075]));
    let sofa = b.material(mat([0.36, 0.45, 0.50], [0.25, 0.32, 0.37], 0.95, Pattern3d::Fabric, [0.006, 0.006]));
    let rug = b.material(mat([0.86, 0.81, 0.72], [0.62, 0.55, 0.46], 1.0, Pattern3d::Fabric, [0.02, 0.02]));
    let oak = b.material(mat([0.66, 0.46, 0.28], [0.40, 0.25, 0.13], 0.38, Pattern3d::WoodGrain, [0.6, 1.2]));
    let steel = b.material(Material3d { metallic: 1.0, ..mat([0.80, 0.80, 0.81], [0.6; 3], 0.28, Pattern3d::Brushed, [0.3, 0.3]) });
    let gold = b.material(Material3d { metallic: 1.0, color: [0.95, 0.75, 0.42], roughness: 0.12, ..Material3d::default() });
    let marble = b.material(Material3d { clearcoat: 0.5, ..mat([0.93, 0.93, 0.92], [0.45, 0.46, 0.49], 0.15, Pattern3d::Marble, [0.8, 0.8]) });
    let frame = b.paint([0.14, 0.14, 0.15], 0.4);
    let glass = b.material(Material3d {
        name: "glass".into(),
        color: [0.95, 0.98, 0.97],
        roughness: 0.0,
        transmission: 1.0,
        ior: 1.5,
        ..Material3d::default()
    });
    let green = b.material(Material3d { color: [0.55, 0.85, 0.72], roughness: 0.0, transmission: 1.0, ior: 1.5, ..Material3d::default() });
    let bulb = b.material(Material3d {
        color: [1.0; 3],
        emission: [1.0, 0.82, 0.60],
        emission_strength: if lamps { 14.0 } else { 0.0 },
        ..Material3d::default()
    });
    let red = b.paint([0.72, 0.20, 0.13], 0.5);

    b.cuboid(v(-2.7, -0.2, -0.2), v(2.7, 6.2, 0.0), floor);
    b.cuboid(v(-2.7, -0.2, 2.7), v(2.7, 6.2, 2.9), wall);
    b.cuboid(v(-2.7, 6.0, 0.0), v(2.7, 6.2, 2.7), brick);
    b.cuboid(v(-2.7, -0.2, 0.0), v(2.7, 0.0, 2.7), wall);
    b.cuboid(v(2.5, 0.0, 0.0), v(2.7, 6.0, 2.7), wall);
    // The window wall: around an opening 2.6 m wide.
    b.cuboid(v(-2.7, 0.0, 0.0), v(-2.5, 2.4, 2.7), wall);
    b.cuboid(v(-2.7, 5.0, 0.0), v(-2.5, 6.0, 2.7), wall);
    b.cuboid(v(-2.7, 2.4, 0.0), v(-2.5, 5.0, 0.5), wall);
    b.cuboid(v(-2.7, 2.4, 2.3), v(-2.5, 5.0, 2.7), wall);
    b.cuboid(v(-2.612, 2.4, 0.5), v(-2.588, 5.0, 2.3), glass);
    for y in [2.4, 3.67, 4.94] {
        b.cuboid(v(-2.64, y, 0.5), v(-2.56, y + 0.06, 2.3), frame);
    }
    for z in [0.5, 2.24] {
        b.cuboid(v(-2.64, 2.46, z), v(-2.56, 4.94, z + 0.06), frame);
    }
    // Skirting, rug, sofa.
    b.cuboid(v(2.485, 0.0, 0.0), v(2.5, 6.0, 0.08), wall);
    b.cuboid(v(-1.3, 2.3, 0.0), v(1.3, 4.3, 0.012), rug);
    b.cuboid(v(0.95, 2.2, 0.12), v(1.95, 4.4, 0.42), sofa);
    b.cuboid(v(1.75, 2.2, 0.42), v(1.98, 4.4, 0.85), sofa);
    b.cuboid(v(0.95, 2.05, 0.12), v(1.98, 2.22, 0.62), sofa);
    b.cuboid(v(0.95, 4.38, 0.12), v(1.98, 4.55, 0.62), sofa);
    b.cuboid(v(1.45, 2.4, 0.43), v(1.72, 2.85, 0.80), red);
    // Coffee table with a marble top, a vase and a ball.
    b.cuboid(v(-0.7, 2.75, 0.36), v(0.25, 3.85, 0.40), marble);
    for (x, y) in [(-0.65, 2.8), (0.16, 2.8), (-0.65, 3.76), (0.16, 3.76)] {
        b.cuboid(v(x, y, 0.012), v(x + 0.04, y + 0.04, 0.36), steel);
    }
    let vase = b.mesh(sphere(0.11, 48), green);
    b.place(vase, shift(-0.35, 3.1, 0.511));
    let ball = b.mesh(sphere(0.07, 48), gold);
    b.place(ball, shift(-0.05, 3.5, 0.471));
    // Sideboard against the brick wall, with a picture.
    b.cuboid(v(-1.6, 5.55, 0.15), v(0.6, 5.98, 0.70), oak);
    b.cuboid(v(-1.5, 5.6, 0.0), v(-1.4, 5.9, 0.15), frame);
    b.cuboid(v(0.4, 5.6, 0.0), v(0.5, 5.9, 0.15), frame);
    b.cuboid(v(-1.0, 5.96, 1.15), v(0.0, 6.0, 1.85), frame);
    b.cuboid(v(-0.95, 5.95, 1.2), v(-0.05, 5.965, 1.8), wall);
    // A standing lamp in the corner: a glowing shade around a lamp.
    b.cuboid(v(1.55, 5.33, 0.0), v(1.60, 5.38, 1.45), frame);
    let shade = b.mesh(sphere(0.17, 24), bulb);
    b.place(shade, shift(1.575, 5.355, 1.6));
    if lamps {
        b.light(LightKind::Point, shift(1.575, 5.355, 1.6), 22.0, [0.08, 0.0]).color = [1.0, 0.72, 0.45];
        b.light(LightKind::Area, shift(0.0, 2.5, 2.68), 30.0, [1.2, 0.5]).color = [1.0, 0.86, 0.68];
    }
    b.scene.cameras.push(look_at("Room", v(-0.9, 0.35, 1.5), v(0.05, 4.6, 0.85), 1.25));
    b.scene
}

/// A white house with a gravel path, a pool and a lawn.
fn house() -> Scene {
    let mut b = Build::default();
    let wall = b.material(mat([0.93, 0.93, 0.91], [0.8; 3], 0.9, Pattern3d::Plaster, [1.0, 1.0]));
    let brick = b.material(mat([0.60, 0.33, 0.25], [0.72, 0.69, 0.64], 0.9, Pattern3d::Bricks, [0.24, 0.075]));
    let roof = b.material(mat([0.62, 0.62, 0.61], [0.48, 0.48, 0.48], 0.8, Pattern3d::Concrete, [1.5, 1.5]));
    let deck = b.material(mat([0.62, 0.44, 0.29], [0.36, 0.23, 0.13], 0.6, Pattern3d::WoodPlanks, [0.14, 2.0]));
    let tiles = b.material(mat([0.80, 0.82, 0.83], [0.55, 0.60, 0.62], 0.3, Pattern3d::Tiles, [0.15, 0.15]));
    let gravel = b.material(mat([0.74, 0.70, 0.64], [0.48, 0.45, 0.41], 0.95, Pattern3d::Gravel, [1.0, 1.0]));
    let glass = b.material(Material3d { color: [0.93, 0.97, 0.96], roughness: 0.0, transmission: 1.0, ior: 1.5, ..Material3d::default() });
    let water = b.material(Material3d {
        transmission: 1.0,
        ior: 1.33,
        roughness: 0.0,
        bump: 0.35,
        ..mat([0.45, 0.80, 0.86], [0.2; 3], 0.0, Pattern3d::Water, [1.5, 1.5])
    });
    let dark = b.paint([0.12, 0.12, 0.13], 0.4);
    let warm = b.material(Material3d { emission: [1.0, 0.8, 0.55], emission_strength: 3.0, ..Material3d::default() });
    b.scene.materials.push(Material3d { name: "grass".into(), ..mat([0.35, 0.48, 0.20], [0.20, 0.30, 0.10], 0.95, Pattern3d::Grass, [3.0, 3.0]) });
    b.scene.settings.ground_level = 0.0;

    b.cuboid(v(0.0, 0.0, 0.0), v(9.0, 6.0, 0.15), roof);
    b.cuboid(v(0.0, 5.8, 0.15), v(9.0, 6.0, 3.0), wall);
    b.cuboid(v(0.0, 0.0, 0.15), v(0.2, 6.0, 3.0), brick);
    b.cuboid(v(8.8, 0.0, 0.15), v(9.0, 6.0, 3.0), wall);
    b.cuboid(v(0.2, 0.0, 0.15), v(3.0, 0.2, 3.0), wall);
    b.cuboid(v(7.6, 0.0, 0.15), v(8.8, 0.2, 3.0), brick);
    b.cuboid(v(3.0, 0.0, 2.6), v(7.6, 0.2, 3.0), wall);
    b.cuboid(v(-0.5, -1.4, 3.0), v(9.5, 6.4, 3.25), roof);
    b.cuboid(v(3.0, 0.09, 0.15), v(7.6, 0.11, 2.6), glass);
    for x in [3.0, 4.5, 6.05, 7.54] {
        b.cuboid(v(x, 0.05, 0.15), v(x + 0.06, 0.15, 2.6), dark);
    }
    b.cuboid(v(4.4, 3.0, 2.85), v(6.0, 3.6, 2.95), warm);
    b.cuboid(v(3.5, 3.0, 0.15), v(6.5, 4.0, 0.9), brick);
    b.cuboid(v(2.0, -3.2, 0.0), v(9.0, 0.0, 0.14), deck);
    b.cuboid(v(-1.2, -9.0, -0.05), v(1.2, 0.0, 0.02), gravel);
    // A raised pool.
    b.cuboid(v(3.0, -7.4, 0.0), v(8.6, -4.0, 0.05), tiles);
    for (lo, hi) in [((3.0, -7.4), (3.25, -4.0)), ((8.35, -7.4), (8.6, -4.0)), ((3.25, -7.4), (8.35, -7.15)), ((3.25, -4.25), (8.35, -4.0))] {
        b.cuboid(v(lo.0, lo.1, 0.05), v(hi.0, hi.1, 0.75), tiles);
    }
    b.cuboid(v(3.251, -7.149, 0.051), v(8.349, -4.251, 0.62), water);
    b.scene
}

fn save(name: &str, i: &Image) {
    if let Some(dir) = std::env::var_os("BIDCAD_RENDER_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), png(i.width, i.height, &i.rgba)).unwrap();
    }
}

fn number(key: &str, or: u32) -> u32 {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(or)
}

/// The pictures to look at: `BIDCAD_RENDER_OUT=<dir> cargo test --release ... -- --ignored`.
#[test]
#[ignore = "writes pictures; run by hand"]
fn gallery() {
    let (w, n) = (number("BIDCAD_RENDER_WIDTH", 640), number("BIDCAD_RENDER_SAMPLES", 96));
    let only = std::env::var("BIDCAD_RENDER_ONLY").unwrap_or_default();
    for (name, s) in [("day", room(true, false)), ("lamps", room(false, true)), ("mixed", room(true, true)), ("house", house())] {
        if !name.contains(&only) {
            continue;
        }
        let base = Options { width: w, height: w * 9 / 16, samples: n, ..Options::default() };
        let s = Arc::new(s);
        let t = std::time::Instant::now();
        let i = render(s.clone(), base.clone(), &|_| true).unwrap();
        println!("{name}: {:.2} s", t.elapsed().as_secs_f32());
        save(name, &i);
        // To compare with what the browser's module makes of the same scene.
        if let Ok(dir) = std::env::var("BIDCAD_RENDER_OUT") {
            let dir = std::path::Path::new(&dir);
            std::fs::write(dir.join(format!("{name}.scene")), scene_to_bytes(&s)).unwrap();
            std::fs::write(dir.join(format!("{name}.rgba")), &i.rgba).unwrap();
        }
        if number("BIDCAD_RENDER_RAW", 0) == 1 {
            save(&format!("{name}-raw"), &render(s.clone(), Options { denoise: false, ..base.clone() }, &|_| true).unwrap());
        }
        if name == "day"
            && let Some(c) = interior_camera(&s)
        {
            save("auto", &render(s, Options { camera: Some(c), width: 320, height: 180, ..base }, &|_| true).unwrap());
        }
    }
    for (i, p) in [
        ("planks", mat([0.72, 0.53, 0.35], [0.42, 0.27, 0.15], 0.4, Pattern3d::WoodPlanks, [0.14, 1.2])),
        ("grain", mat([0.66, 0.46, 0.28], [0.40, 0.25, 0.13], 0.4, Pattern3d::WoodGrain, [0.6, 1.2])),
        ("tiles", mat([0.85, 0.83, 0.79], [0.5; 3], 0.4, Pattern3d::Tiles, [0.3, 0.3])),
        ("bricks", mat([0.66, 0.36, 0.27], [0.74, 0.71, 0.66], 0.4, Pattern3d::Bricks, [0.24, 0.075])),
        ("marble", mat([0.93; 3], [0.45, 0.46, 0.49], 0.4, Pattern3d::Marble, [0.8, 0.8])),
        ("concrete", mat([0.68; 3], [0.5; 3], 0.4, Pattern3d::Concrete, [1.0, 1.0])),
        ("plaster", mat([0.93; 3], [0.8; 3], 0.4, Pattern3d::Plaster, [1.0, 1.0])),
        ("fabric", mat([0.36, 0.45, 0.50], [0.25, 0.32, 0.37], 0.4, Pattern3d::Fabric, [0.006, 0.006])),
        ("grass", mat([0.35, 0.48, 0.20], [0.20, 0.30, 0.10], 0.4, Pattern3d::Grass, [2.0, 2.0])),
        ("gravel", mat([0.74, 0.70, 0.64], [0.48, 0.45, 0.41], 0.4, Pattern3d::Gravel, [1.0, 1.0])),
        ("water", Material3d { transmission: 0.0, ..mat([0.1, 0.3, 0.35], [0.2; 3], 0.05, Pattern3d::Water, [1.0, 1.0]) }),
        ("brushed", Material3d { metallic: 1.0, ..mat([0.8; 3], [0.6; 3], 0.3, Pattern3d::Brushed, [0.3, 0.3]) }),
    ]
    .into_iter()
    .enumerate()
    {
        if !"patterns".contains(&only) {
            break;
        }
        let mut b = Build::default();
        b.scene.settings.ground = false;
        b.scene.settings.sun_altitude = 0.5;
        let m = b.material(p.1);
        let mesh = b.mesh(square(2.0), m);
        b.place(mesh, Mat4::IDENTITY);
        let o = Options {
            width: 320,
            height: 240,
            samples: 64,
            camera: Some(look_at("p", v(0.0, -0.75, 0.75), v(0.0, 0.0, 0.0), 0.9)),
            ..Options::default()
        };
        save(&format!("p{i:02}-{}", p.0), &render(Arc::new(b.scene), o, &|_| true).unwrap());
    }
}

fn at(i: &Image, x: f32, y: f32) -> [f32; 3] {
    // Average over a small neighbourhood.
    let (cx, cy) = ((x * i.width as f32) as usize, (y * i.height as f32) as usize);
    let mut sum = [0.0; 3];
    for dy in 0..3 {
        for dx in 0..3 {
            let p = ((cy + dy).min(i.height as usize - 1) * i.width as usize + (cx + dx).min(i.width as usize - 1)) * 4;
            (0..3).for_each(|k| sum[k] += f32::from(i.rgba[p + k]) / 9.0);
        }
    }
    sum
}

/// Pixels that stand out from all their neighbours by more than `by`.
fn specks(i: &Image, by: i32) -> usize {
    let l = |x: u32, y: u32| {
        let p = ((y * i.width + x) * 4) as usize;
        i.rgba[p..p + 3].iter().map(|c| i32::from(*c)).sum::<i32>() / 3
    };
    let mut n = 0;
    for y in 1..i.height - 1 {
        for x in 1..i.width - 1 {
            let around = [(0, 1), (2, 1), (1, 0), (1, 2), (0, 0), (2, 2), (0, 2), (2, 0)].map(|(a, b)| l(x + a - 1, y + b - 1));
            let (lo, hi) = (around.iter().min().unwrap(), around.iter().max().unwrap());
            let c = l(x, y);
            n += usize::from(c > hi + by || c < lo - by);
        }
    }
    n
}

#[test]
fn a_room_is_bright_and_clean_by_day_and_by_lamplight() {
    for (name, s) in [("day", room(true, false)), ("lamps", room(false, true))] {
        let o = Options { width: 160, height: 90, samples: 32, threads: 2, ..Options::default() };
        let i = render(Arc::new(s), o, &|_| true).unwrap();
        assert!(specks(&i, 40) < 8, "{name}: {} specks", specks(&i, 40));
        let ceiling = at(&i, 0.6, 0.0);
        assert!(ceiling.iter().all(|c| *c > 95.0), "{name}: the ceiling is lit: {ceiling:?}");
        let dark = i.rgba.chunks(4).filter(|p| p[..3].iter().all(|c| *c < 12)).count();
        assert!(dark < i.rgba.len() / 4 / 25, "{name}: {dark} black pixels");
        let mean = i.rgba.chunks(4).map(|p| f64::from(p[1])).sum::<f64>() / f64::from(160 * 90);
        assert!((80.0..190.0).contains(&mean), "{name}: mean {mean}");
    }
}

/// Every joint of a room is a pixel that belongs to two surfaces, which no neighbour resembles.
#[test]
fn joints_between_walls_and_ceiling_have_no_dots() {
    let mut b = Build::dark();
    let white = b.paint([0.85, 0.85, 0.84], 0.9);
    let floor = b.paint([0.5, 0.36, 0.24], 0.6);
    b.cuboid(v(0.0, 0.0, -0.1), v(4.0, 4.0, 0.0), floor);
    b.cuboid(v(0.0, 0.0, 2.6), v(4.0, 4.0, 2.7), white);
    for (lo, hi) in [((-0.1, 0.0), (0.0, 4.0)), ((4.0, 0.0), (4.1, 4.0)), ((0.0, -0.1), (4.0, 0.0)), ((0.0, 4.0), (4.0, 4.1))] {
        b.cuboid(v(lo.0, lo.1, 0.0), v(hi.0, hi.1, 2.6), white);
    }
    b.light(LightKind::Point, shift(1.2, 1.6, 2.1), 20.0, [0.05, 0.05]);
    b.light(LightKind::Point, shift(3.2, 0.5, 0.6), 6.0, [0.05, 0.05]);
    let camera = look_at("Corner", v(0.5, 0.4, 1.5), v(3.1, 3.9, 1.5), 1.5);
    let o = Options { width: 240, height: 150, samples: 24, threads: 2, camera: Some(camera), ..Options::default() };
    let i = render(Arc::new(b.scene), o, &|_| true).unwrap();
    assert!(specks(&i, 6) < 2, "{} dots", specks(&i, 6));
}

/// The lamps of a room do not decide what colour the garden behind its window has.
#[test]
fn a_view_through_a_window_keeps_its_own_colours() {
    let mut b = Build::default();
    let white = b.paint([0.85; 3], 0.9);
    let grey = b.paint([0.6; 3], 0.9);
    let glass = b.material(Material3d { color: [1.0; 3], transmission: 1.0, roughness: 0.0, ..Material3d::default() });
    b.cuboid(v(0.0, 0.0, -0.1), v(4.0, 4.0, 0.0), white);
    b.cuboid(v(-0.1, -0.1, 2.6), v(4.1, 4.1, 2.7), white);
    for (lo, hi) in [((-0.1, 0.0), (0.0, 4.0)), ((4.0, 0.0), (4.1, 4.0)), ((0.0, -0.1), (4.0, 0.0))] {
        b.cuboid(v(lo.0, lo.1, 0.0), v(hi.0, hi.1, 2.6), white);
    }
    // The north wall around a window, and a wall in the garden behind it.
    for (x0, x1, z0, z1) in [(0.0, 1.2, 0.0, 2.6), (2.8, 4.0, 0.0, 2.6), (1.2, 2.8, 0.0, 0.8), (1.2, 2.8, 2.2, 2.6)] {
        b.cuboid(v(x0, 4.0, z0), v(x1, 4.1, z1), white);
    }
    // (Two panes, one behind the other, with a frame where they meet.)
    let mut window = cuboid(v(1.2, 4.04, 0.8), v(1.98, 4.05, 2.2));
    let other = cuboid(v(2.02, 4.06, 0.8), v(2.8, 4.07, 2.2));
    let n = window.positions.len() as u32;
    window.positions.extend(&other.positions);
    window.normals.extend(&other.normals);
    window.uvs.extend(&other.uvs);
    window.indices.extend(other.indices.iter().map(|i| i + n));
    let window = b.mesh(window, glass);
    b.place(window, Mat4::IDENTITY);
    b.cuboid(v(1.97, 4.02, 0.8), v(2.03, 4.09, 2.2), white);
    b.cuboid(v(-6.0, 12.0, 0.0), v(10.0, 12.2, 9.0), grey);
    b.light(LightKind::Point, shift(2.0, 1.5, 2.2), 30.0, [0.05, 0.05]);
    if let Some(l) = b.scene.lights.last_mut() {
        l.color = [1.0, 0.62, 0.3];
    }
    let camera = look_at("Room", v(2.0, 0.5, 1.5), v(2.0, 4.0, 1.5), 1.4);
    let o = Options { width: 120, height: 75, samples: 24, threads: 2, camera: Some(camera), ..Options::default() };
    let s = Arc::new(b.scene);
    let warmth = |i: &Image, x: f32, y: f32| {
        let c = at(i, x, y);
        c[0] / c[2]
    };
    let plain = render(s.clone(), Options { white_balance: 0.0, ..o.clone() }, &|_| true).unwrap();
    let done = render(s, o, &|_| true).unwrap();
    assert!(warmth(&plain, 0.1, 0.5) > 1.4, "{}", warmth(&plain, 0.1, 0.5));
    assert!((1.0..1.2).contains(&warmth(&done, 0.1, 0.5)), "the wall is nearly white: {:?}", at(&done, 0.1, 0.5));
    assert!((0.9..1.1).contains(&warmth(&done, 0.5, 0.45)), "the garden wall is grey: {:?}", at(&done, 0.5, 0.45));
    assert!(at(&done, 0.5, 0.45)[1] < 250.0, "and not burnt out: {:?}", at(&done, 0.5, 0.45));
}

/// One sample in ten sees what a pane mirrors; the denoiser must not take that for the surface.
#[test]
fn what_is_behind_glass_is_as_clean_as_in_the_open() {
    let mut b = Build::default();
    let (dark, white) = (b.paint([0.06, 0.06, 0.07], 0.7), b.paint([0.85; 3], 0.9));
    let glass = b.material(Material3d { color: [1.0; 3], transmission: 1.0, roughness: 0.0, ..Material3d::default() });
    b.cuboid(v(-9.0, 5.0, 0.0), v(9.0, 5.2, 6.0), dark);
    b.cuboid(v(-9.0, 2.0, 0.0), v(9.0, 2.01, 6.0), glass);
    b.cuboid(v(-9.0, -4.2, 0.0), v(9.0, -4.0, 6.0), white);
    let camera = look_at("Pane", v(0.0, 0.0, 1.5), v(1.0, 5.0, 1.9), 0.8);
    let o = Options { width: 120, height: 75, samples: 24, threads: 2, camera: Some(camera), ..Options::default() };
    let i = render(Arc::new(b.scene), o, &|_| true).unwrap();
    assert!(specks(&i, 5) < 4, "{} specks", specks(&i, 5));
}

#[test]
fn a_pool_below_the_ground_is_seen_and_lit() {
    let picture = |open: bool| {
        let mut b = Build::default();
        b.scene.settings.ground_level = 0.0;
        b.scene.settings.ground_material = "lawn".into();
        b.scene.materials.push(Material3d { name: "Lawn".into(), color: [0.1, 0.5, 0.1], roughness: 1.0, ..Material3d::default() });
        let blue = b.paint([0.1, 0.2, 0.8], 0.9);
        b.cuboid(v(-2.0, -2.0, -1.3), v(2.0, 2.0, -1.2), blue);
        for (lo, hi) in [((-2.1, -2.0), (-2.0, 2.0)), ((2.0, -2.0), (2.1, 2.0)), ((-2.0, -2.1), (2.0, -2.0)), ((-2.0, 2.0), (2.0, 2.1))] {
            b.cuboid(v(lo.0, lo.1, -1.3), v(hi.0, hi.1, -0.01), blue);
        }
        if open {
            b.scene.ground_openings = vec![[(-2.05, -2.05), (2.05, -2.05), (2.05, 2.05), (-2.05, 2.05)].map(|(x, y)| Vec2::new(x, y)).to_vec()];
        }
        let camera = look_at("Above", v(0.0, -0.01, 9.0), v(0.0, 0.0, 0.0), 1.1);
        let o = Options { width: 80, height: 60, samples: 16, threads: 2, camera: Some(camera), ..Options::from_scene(&b.scene) };
        render(Arc::new(b.scene), o, &|_| true).unwrap()
    };
    let (shut, open) = (picture(false), picture(true));
    let (lawn, water, edge) = (at(&shut, 0.5, 0.5), at(&open, 0.5, 0.5), at(&open, 0.05, 0.5));
    assert!(lawn[1] > lawn[2] * 1.3, "{lawn:?}");
    assert!(edge[1] > edge[2] * 1.3, "the ground around stays: {edge:?}");
    assert!(water[2] > water[1] * 1.3 && water[2] > 90.0, "{water:?}");
}

/// A tree in the garden is no ceiling, a pendant lamp is something to stay clear of.
#[test]
fn the_view_of_a_room_is_from_inside_and_past_the_lamps() {
    let at = |c: &SceneCamera| Vec3::new(c.transform.m[0][3], c.transform.m[1][3], c.transform.m[2][3]);
    let mut b = Build::default();
    let white = b.paint([0.8; 3], 0.9);
    let put = |b: &mut Build, lo, hi, c| {
        b.cuboid(lo, hi, white);
        b.scene.nodes.last_mut().unwrap().category = c;
    };
    // A garden with a crown six metres across, wider than the room of the small house beside it.
    put(&mut b, v(-14.0, -7.0, -0.1), v(-1.0, 7.0, 0.0), Category3d::Floor);
    put(&mut b, v(-13.0, -6.0, 2.6), v(-2.0, 6.0, 5.0), Category3d::Vegetation);
    assert!(interior_camera(&b.scene).is_none(), "under a tree is not in a room");
    put(&mut b, v(0.0, 0.0, -0.1), v(5.0, 4.0, 0.0), Category3d::Floor);
    put(&mut b, v(0.0, 0.0, 2.6), v(5.0, 4.0, 2.7), Category3d::Ceiling);
    for (lo, hi) in [((-0.1, 0.0), (0.0, 4.0)), ((5.0, 0.0), (5.1, 4.0)), ((0.0, -0.1), (5.0, 0.0)), ((0.0, 4.0), (5.0, 4.1))] {
        put(&mut b, v(lo.0, lo.1, 0.0), v(hi.0, hi.1, 2.6), Category3d::Wall);
    }
    let inside = |c: &SceneCamera| (0.0..5.0).contains(&at(c).x) && (0.0..4.0).contains(&at(c).y);
    let free = interior_camera(&b.scene).unwrap();
    assert!(inside(&free), "{:?}", at(&free));
    // Hang a lamp just above eye height a step in front of the view it chose.
    let (eye, m) = (at(&free), free.transform.m);
    let ahead = Vec3::new(-m[0][2], -m[1][2], 0.0);
    let lamp = eye + ahead * 0.9;
    put(&mut b, v(lamp.x - 0.2, lamp.y - 0.2, 1.6), v(lamp.x + 0.2, lamp.y + 0.2, 1.85), Category3d::Lighting);
    let clear = interior_camera(&b.scene).unwrap();
    assert!(inside(&clear), "{:?}", at(&clear));
    let (to, m) = (lamp - at(&clear), clear.transform.m);
    let (along, dist) = (to.x * -m[0][2] + to.y * -m[1][2], to.xy().len());
    assert!(along < dist * 0.8 || dist > 2.0, "the lamp hangs in front of the lens: {dist} m away");
}
