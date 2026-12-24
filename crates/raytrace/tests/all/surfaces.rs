//! What windows, copies and tiles must do.

use std::sync::Arc;

use bidcad_doc::{Category3d, LightKind, Material3d, Scene3d};
use bidcad_geom::Mat4;
use bidcad_raytrace::{
    Conductor, Developer, Environment, Exposure, Film, Options, Part, Renderer, Task, Tile, TileSamples, look_at, scene_from_bytes, scene_to_bytes,
};
use bidcad_scene::{Scene, SceneCamera};

use crate::util::*;

fn glass() -> Material3d {
    Material3d { name: "glass".into(), color: [1.0; 3], roughness: 0.0, transmission: 1.0, ior: 1.5, ..Material3d::default() }
}

/// A floor under a roof with one opening, the sun straight above it.
fn under_a_window(pane: Option<Material3d>, sheet: bool) -> f64 {
    let mut b = Build::dark();
    b.scene.settings = Scene3d { sun: true, sun_altitude: std::f64::consts::FRAC_PI_2, sky_strength: 0.0, ground: false, ..Scene3d::default() };
    let m = b.paint([0.8; 3], 1.0);
    b.cuboid(v(-2.0, -2.0, -0.1), v(2.0, 2.0, 0.0), m);
    for (lo, hi) in [((-2.0, -2.0), (-0.5, 2.0)), ((0.5, -2.0), (2.0, 2.0)), ((-0.5, -2.0), (0.5, -0.5)), ((-0.5, 0.5), (0.5, 2.0))] {
        b.cuboid(v(lo.0, lo.1, 2.0), v(hi.0, hi.1, 2.2), m);
    }
    if let Some(p) = pane {
        let g = b.material(p);
        if sheet {
            let s = b.mesh(square(0.5), g);
            b.place(s, shift(0.0, 0.0, 2.1));
        } else {
            b.cuboid(v(-0.5, -0.5, 2.09), v(0.5, 0.5, 2.114), g);
        }
    }
    radiance(b.scene, options(spot(v(0.8, 0.0, 1.0), v(0.0, 0.0, 0.0), 0.2), 8, 128))[1]
}

#[test]
fn window_glass_lets_the_sun_onto_the_floor() {
    let open = under_a_window(None, false);
    // Light from below the open sides, by way of the ceiling.
    let stray = under_a_window(Some(Material3d { color: [0.0; 3], ..glass() }), true);
    let share = |x: f64| (x - stray) / (open - stray);
    assert!(open > 0.5, "{open}");
    for sheet in [false, true] {
        let k = share(under_a_window(Some(glass()), sheet));
        assert!((0.90..0.94).contains(&k), "sheet {sheet}: {k}");
        let k = share(under_a_window(Some(Material3d { color: [0.5; 3], ..glass() }), sheet));
        assert!((0.17..0.23).contains(&k), "tinted, sheet {sheet}: {k}");
    }
    assert!((share(under_a_window(Some(Material3d { opacity: 0.3, ..Material3d::default() }), true)) - 0.7).abs() < 0.03);
    // Frosted glass still lights the floor, from the whole pane.
    let k = share(under_a_window(Some(Material3d { roughness: 0.7, ..glass() }), false));
    assert!((0.05..0.6).contains(&k), "frosted: {k}");
}

fn furnished(copies: bool) -> Scene {
    let mut b = Build::dark();
    b.scene.settings.sky_strength = 1.0;
    let (m, w, g) = (b.paint([0.7, 0.4, 0.2], 0.4), b.paint([0.8; 3], 0.8), b.material(glass()));
    b.cuboid(v(-3.0, -3.0, -0.1), v(3.0, 3.0, 0.0), w);
    let mut turned = Mat4::IDENTITY;
    (turned.m[0][0], turned.m[0][1], turned.m[1][0], turned.m[1][1]) = (0.0, -1.5, 1.5, 0.0);
    let mut mirrored = shift(1.5, 0.0, 0.0);
    mirrored.m[0][0] = -1.0;
    for (mesh, mat) in [(cuboid(v(0.0, 0.0, 0.0), v(0.5, 0.8, 0.6)), m), (sphere(0.3, 40), g)] {
        let shared = b.mesh(mesh.clone(), mat);
        for at in [shift(-1.5, 0.3, 0.5), turned, mirrored] {
            let id = if copies { b.mesh(mesh.clone(), mat) } else { shared };
            b.place(id, at);
        }
    }
    b.light(LightKind::Point, shift(0.0, -1.0, 2.0), 30.0, [0.1, 0.0]);
    b.scene
}

fn small() -> Options {
    Options {
        camera: Some(bidcad_raytrace::look_at("c", v(2.0, -4.0, 2.0), v(0.0, 0.0, 0.3), 1.0)),
        width: 48,
        height: 40,
        samples: 8,
        ..Options::default()
    }
}

#[test]
fn shared_and_copied_meshes_look_the_same() {
    // The ball has enough triangles to be stored once and placed; copies are placed for good, so
    // their last bits differ.
    let r = |copies| bidcad_raytrace::render(Arc::new(furnished(copies)), Options { samples: 64, ..small() }, &|_| true).unwrap();
    let (a, b) = (r(false), r(true));
    let off = a.rgba.iter().zip(&b.rgba).filter(|(a, b)| a.abs_diff(**b) > 3).count();
    assert!(off < a.rgba.len() / 100, "{off} of {}", a.rgba.len());
}

/// A mesh that its place mirrors and stretches looks as the same object made so, whether it is stored
/// once for many places or with the rest of the scene.
#[test]
fn a_mirrored_and_stretched_mesh_looks_as_if_made_so() {
    for rings in [6, 40] {
        let picture = |made: bool| {
            let mut b = Build::dark();
            b.scene.settings.sky_strength = 1.0;
            let (clay, floor) = (b.paint([0.7, 0.4, 0.2], 0.4), b.paint([0.8; 3], 0.8));
            b.cuboid(v(-3.0, -3.0, -0.1), v(3.0, 3.0, 0.0), floor);
            let ball = sphere(0.4, rings);
            let (mesh, place) = if made { (formed(&ball, &uneven()), Mat4::IDENTITY) } else { (ball, uneven()) };
            let id = b.mesh(mesh, clay);
            b.place(id, place);
            // Several places, so that it is worth storing once.
            [1.6, 3.2].into_iter().for_each(|x| b.place(id, shift(x, 0.8, 0.0).mul(&place)));
            b.light(LightKind::Point, shift(0.0, -1.5, 2.0), 40.0, [0.1, 0.0]);
            bidcad_raytrace::render(Arc::new(b.scene), Options { samples: 64, ..small() }, &|_| true).unwrap()
        };
        let (placed, made) = (picture(false), picture(true));
        let off = placed.rgba.iter().zip(&made.rgba).filter(|(a, b)| a.abs_diff(**b) > 3).count();
        assert!(off < made.rgba.len() / 100, "{rings} rings: {off} of {}", made.rgba.len());
    }
}

fn gather(r: &Renderer, parts: &[(Tile, std::ops::Range<u32>)]) -> Film {
    let mut f = Film::new(48, 40).unwrap();
    for (t, s) in parts {
        let t = r.render_tile(*t, s.clone()).unwrap();
        f.merge(&TileSamples::from_bytes(&t.to_bytes()).unwrap()).unwrap();
    }
    f
}

#[test]
fn the_picture_does_not_depend_on_how_work_is_split() {
    let scene = Arc::new(furnished(false));
    let a = Renderer::new(scene.clone(), small()).unwrap();
    // The other worker got the scene as bytes.
    let b = Renderer::new(Arc::new(scene_from_bytes(&scene_to_bytes(&scene)).unwrap()), small()).unwrap();
    let whole = gather(&a, &[(Tile { x: 0, y: 0, width: 48, height: 40 }, 0..8)]);
    let split = gather(
        &b,
        &[
            (Tile { x: 17, y: 0, width: 31, height: 40 }, 3..8),
            (Tile { x: 0, y: 0, width: 17, height: 13 }, 0..8),
            (Tile { x: 17, y: 0, width: 31, height: 40 }, 0..3),
            (Tile { x: 0, y: 13, width: 17, height: 27 }, 5..8),
            (Tile { x: 0, y: 13, width: 17, height: 27 }, 0..5),
        ],
    );
    assert!(whole == split, "sums are exact");
    let jobs: Vec<_> = b.jobs().into_iter().map(|j| (j.tile, j.samples)).collect();
    assert!(gather(&b, &jobs) == whole);
    let image = a.finish(&whole).unwrap();
    assert_eq!(image, b.finish(&split).unwrap());
    assert_eq!(image, bidcad_raytrace::render(scene.clone(), Options { threads: 2, ..small() }, &|_| true).unwrap());
    assert_ne!(image, bidcad_raytrace::render(scene, Options { seed: 2, ..small() }, &|_| true).unwrap());
}

/// Far from the drawing's origin nothing gets coarser.
#[test]
fn large_coordinates_do_not_matter() {
    let near = furnished(false);
    let mut far = near.clone();
    let d = v(512_000.0, 4_096_000.0, 128.0);
    let shifted = |m: &Mat4| {
        let mut m = *m;
        (m.m[0][3], m.m[1][3], m.m[2][3]) = (m.m[0][3] + d.x, m.m[1][3] + d.y, m.m[2][3] + d.z);
        m
    };
    far.nodes.iter_mut().for_each(|n| n.transform = shifted(&n.transform));
    far.lights.iter_mut().for_each(|n| n.transform = shifted(&n.transform));
    far.bounds = far.bounds.map(|(a, b)| (a + d, b + d));
    let mut o = small();
    let a = bidcad_raytrace::render(near.into(), o.clone(), &|_| true).unwrap();
    if let Some(c) = &mut o.camera {
        c.transform = shifted(&c.transform);
    }
    let b = bidcad_raytrace::render(far.into(), o, &|_| true).unwrap();
    let off = a.rgba.iter().zip(&b.rgba).filter(|(a, b)| a.abs_diff(**b) > 12).count();
    assert!(off < a.rgba.len() / 50, "{off} of {}", a.rgba.len());
}

#[test]
fn clean_tiles_need_no_more_samples() {
    let scene = Arc::new(furnished(false));
    let o = Options { samples: 64, width: 96, height: 80, remember: false, ..small() };
    let r = Renderer::new(scene.clone(), o.clone()).unwrap();
    // As a browser would: decide before each round, with everything of the earlier ones.
    let (mut film, mut done, mut all) = (Film::new(96, 80).unwrap(), 0, 0);
    for round in r.jobs().chunk_by(|a, b| a.samples == b.samples) {
        all += round.len();
        let needed: Vec<_> = round.iter().filter(|j| r.needed(&film, j)).collect();
        assert!(needed.len() == round.len() || round[0].samples.start >= 16);
        for j in needed.into_iter().rev() {
            film.merge(&r.render_tile(j.tile, j.samples.clone()).unwrap()).unwrap();
            done += 1;
        }
    }
    assert!(done < all * 9 / 10, "{done} of {all}");
    let quick = r.finish(&film).unwrap();
    assert_eq!(quick, bidcad_raytrace::render(scene.clone(), o.clone(), &|_| true).unwrap());
    let whole = bidcad_raytrace::render(scene, Options { adaptive: false, ..o }, &|_| true).unwrap();
    let off = quick.rgba.iter().zip(&whole.rgba).filter(|(a, b)| a.abs_diff(**b) > 8).count();
    assert!(off < whole.rgba.len() / 100, "{off} of {}", whole.rgba.len());
}

/// Light worked out beforehand changes how fast the picture gets clean, not the picture; and it is
/// the same picture whoever does the tasks, in any order, sent as bytes.
#[test]
fn remembered_light_is_the_light_there_is() {
    let scene = furnished(false);
    let o = Options { samples: 64, width: 96, height: 80, denoise: false, ..small() };
    let first = Renderer::new(Arc::new(scene.clone()), o.clone()).unwrap();
    let mut file = Vec::new();
    first.write(&mut |b| file.extend(b));
    let mut workers = [first, Renderer::open(&mut &file[..], o.clone()).unwrap()];
    let mut c = Conductor::new(Developer::open(&mut &file[..], o.clone()).unwrap()).unwrap();
    let (mut rounds, mut last) = (0, 0.0);
    loop {
        let round = c.next_round().unwrap();
        if round.tasks.is_empty() {
            break;
        }
        rounds += 1;
        for w in workers.iter_mut() {
            round.light.iter().for_each(|l| w.remember(l).unwrap());
        }
        for (i, t) in round.tasks.iter().enumerate().rev() {
            let t = Task::from_bytes(&t.to_bytes()).unwrap();
            let part = workers[i % 2].work(c.filled(&t)).unwrap().to_bytes();
            c.merge(Part::from_bytes(&part).unwrap()).unwrap();
        }
        assert!(c.progress() > last, "{} after {last}", c.progress());
        last = c.progress();
    }
    assert!(rounds > 3 && last > 0.999, "{rounds} {last}");
    let picture = c.image(false);
    assert_eq!(picture, bidcad_raytrace::render(Arc::new(scene.clone()), o.clone(), &|_| true).unwrap());
    let exact = bidcad_raytrace::render(Arc::new(scene), Options { remember: false, adaptive: false, samples: 256, ..o }, &|_| true).unwrap();
    // Blocks of eight pixels, on average.
    let block = |i: &bidcad_raytrace::Image, x: usize, y: usize| {
        (0..64).map(|k| f64::from(i.rgba[((y * 8 + k / 8) * 96 + x * 8 + k % 8) * 4 + 1])).sum::<f64>() / 64.0
    };
    let off = (0..120).map(|k| (block(&picture, k % 12, k / 12) - block(&exact, k % 12, k / 12)).abs());
    let (worst, sum) = off.fold((0f64, 0.0), |(m, s), x| (m.max(x), s + x));
    assert!(worst < 12.0 && sum / 120.0 < 2.5, "{worst} {}", sum / 120.0);
}

/// How wide the edge of a dark plate `far` metres away is, in pixels from a tenth to nine tenths of the light.
fn edge(far: f64, focus: f64, opening: f64) -> f64 {
    let mut b = Build::dark();
    let glow = b.material(Material3d { name: "wall".into(), emission: [1.0; 3], emission_strength: 1.0, color: [0.0; 3], ..Material3d::default() });
    let dark = b.material(Material3d { name: "plate".into(), color: [0.0; 3], roughness: 1.0, ..Material3d::default() });
    b.cuboid(v(-40.0, 30.0, -40.0), v(40.0, 30.1, 40.0), glow);
    b.cuboid(v(0.0, far, -40.0), v(40.0, far + 0.01, 40.0), dark);
    let camera = SceneCamera { focus, opening, ..look_at("lens", v(0.0, 0.0, 0.0), v(0.0, 1.0, 0.0), 0.5) };
    let (w, h, n) = (96, 8, 256);
    let o = Options { width: w, height: h, samples: n, camera: Some(camera), clamp: false, ..Options::default() };
    let r = Renderer::new(Arc::new(b.scene), o).unwrap();
    let mut film = Film::new(w, h).unwrap();
    let whole = Tile { x: 0, y: 0, width: w, height: h };
    let light = r.render_tile(whole, 0..n).unwrap();
    // The same moment gives the same picture.
    assert_eq!(light, r.render_tile(whole, 0..n).unwrap());
    film.merge(&light).unwrap();
    let row: Vec<f64> = (0..w).map(|x| (0..h).map(|y| film.mean(x, y)[1]).sum()).collect();
    let (low, high) = row.iter().fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
    assert!(low < 0.1 * high, "the wall shines and the plate does not: {low} {high}");
    row.iter().filter(|x| (0.1..0.9).contains(&((**x - low) / (high - low)))).count() as f64
}

#[test]
fn what_is_out_of_focus_is_blurred_the_more_the_farther_it_is_from_there() {
    let sharp = edge(4.0, 0.0, 0.0);
    assert!(sharp <= 2.0, "{sharp}");
    assert!(edge(4.0, 4.0, 0.2) <= 2.0);
    let far = [5.0, 7.0, 14.0].map(|d| edge(d, 4.0, 0.2));
    assert!(far[0] > sharp && far[1] > far[0] + 1.0 && far[2] > far[1] + 1.0, "{far:?}");
    // On both sides, and more with a larger opening.
    assert!(edge(2.0, 4.0, 0.2) > far[1]);
    assert!(edge(7.0, 4.0, 0.4) > 1.5 * far[1]);
}

/// A wall across a street far from the middle of a large scene, red, and a green sign in one plane with it: the
/// pixels of the sign that show the wall, and those that show the sign.
fn sign_in_a_wall(category: Category3d) -> (usize, usize) {
    let mut b = Build::dark();
    let (red, green) = (b.paint([0.8, 0.02, 0.02], 1.0), b.paint([0.02, 0.8, 0.02], 1.0));
    let (s, c) = 0.52f64.sin_cos();
    let mut at = shift(612.0, -431.0, 0.0);
    (at.m[0][0], at.m[0][1], at.m[1][0], at.m[1][1]) = (c, -s, s, c);
    let (wall, sign) = (b.mesh(cuboid(v(-6.0, 0.0, 0.0), v(7.0, 0.3, 9.0)), red), b.mesh(cuboid(v(-2.0, 0.0, 2.0), v(3.1, 0.2, 5.3)), green));
    b.place(sign, at);
    b.scene.nodes.last_mut().unwrap().category = category;
    b.place(wall, at);
    let far = b.mesh(square(1.0), red);
    b.place(far, shift(-900.0, 700.0, 0.0));
    let camera = bidcad_raytrace::look_at("c", at.apply(v(2.5, -9.0, 1.7)), at.apply(v(0.5, 0.0, 3.6)), 0.25);
    let o = Options { environment: Environment::Uniform([1.0; 3]), denoise: false, exposure: Exposure::Fixed, ..options(camera, 160, 2) };
    let i = bidcad_raytrace::render(Arc::new(b.scene), o, &|_| true).unwrap();
    let count = |k: usize| i.rgba.as_chunks::<4>().0.iter().filter(|p| p[k] > p[1 - k].saturating_add(30)).count();
    (count(0), count(1))
}

#[test]
fn of_two_faces_in_one_plane_the_same_one_always_shows() {
    let (wall, sign) = sign_in_a_wall(Category3d::Decoration);
    // Plants are not looked at: so it was for everything.
    println!("a sign in the plane of a wall: {wall} pixels of the wall in it, {} without an order", sign_in_a_wall(Category3d::Vegetation).0);
    assert_eq!((wall, sign), (0, 160 * 160));
}
