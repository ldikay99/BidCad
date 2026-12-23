//! Scenes of a whole quarter: what is far away costs little, and nobody sees the difference.

use super::super::detail::{Details, level};
use super::super::lists::{Casters, Draw};
use super::*;

/// Triangles of a [`ball`].
const BALL: u64 = 2 * 96 * 48;

/// A ball of one metre with as many triangles as a detailed car.
fn ball() -> SceneMesh {
    let mut m = SceneMesh::default();
    for j in 0..=48u32 {
        for i in 0..=96u32 {
            let (a, e) = (f64::from(i) / 48.0 * PI, f64::from(j) / 48.0 * PI);
            let n = [a.cos() * e.sin(), a.sin() * e.sin(), -e.cos()].map(|c| c as f32);
            m.positions.push(n.map(|c| c * 0.5));
            m.normals.push(n);
            m.uvs.push([a as f32, e as f32]);
            if i < 96 && j < 48 {
                let c = j * 97 + i;
                m.indices.extend([c, c + 1, c + 98, c, c + 98, c + 97]);
            }
        }
    }
    m.parts.push(MeshPart { name: String::new(), start: 0, count: m.indices.len() as u32, material: 5 });
    m
}

/// `n` rows of 20 balls, 8 m apart.
fn balls(n: u32) -> Scene {
    let place = |i: u32| at(v(f64::from(i % 20) * 8.0, f64::from(i / 20) * 8.0, 0.5), 0.0, v(1.0, 1.0, 1.0));
    let nodes = (0..n * 20).map(|i| node(0, u64::from(i) + 1, "a", Category3d::Furniture, place(i))).collect();
    Scene { materials: house().materials, ..scene_of(vec![ball()], nodes) }
}

fn triangles(draws: &[Draw]) -> u64 {
    draws.iter().map(|d| u64::from(d.count / 3) * u64::from(d.last - d.first)).sum()
}

#[test]
fn view3d_what_is_small_in_a_large_scene_has_few_triangles() {
    let mut view = view_of(balls(20), 1000.0, 640.0);
    view.choose_details();
    assert_eq!(view.unmade, 0);
    let l = view.lists();
    assert!(l.nodes > 390, "{}", l.nodes);
    let (whole, seen, thrown) = (400 * BALL, triangles(&l.solid), triangles(&view.casters(Casters::Sun)));
    assert!(seen * 20 < whole && thrown * 10 < whole, "{seen} in the picture, {thrown} in the shadow map");
    // One of them from nearby is whole, and the ones behind it are not.
    view.camera_mut().set_pose(Pose3d { target: v(80.0, 80.0, 0.5), distance: 3.0, elevation: 0.2, ..Pose3d::default() });
    view.choose_details();
    let l = view.lists();
    let near = view.nodes.iter().position(|n| (n.center - v(80.0, 80.0, 0.5)).len() < 0.1).unwrap() as u32;
    assert!(l.solid.iter().any(|d| d.copy == 0 && (d.first..d.last).contains(&near)));
    assert!(triangles(&l.solid) * 2 < u64::from(l.nodes) * BALL);
    // What others read is as it was.
    assert_eq!(view.scene().meshes[0].indices.len() as u64, 3 * BALL);
}

#[test]
fn view3d_a_house_is_drawn_whole() {
    for scene in [house(), balls(5)] {
        let mut view = view_of(scene, 200.0, 100.0);
        view.choose_details();
        assert!(view.meshes.iter().all(|m| m.details.is_none() && m.wanted == 1));
        assert!(view.lists().solid.iter().chain(&view.casters(Casters::Sun)).all(|d| d.copy == 0));
    }
}

#[test]
fn view3d_detail_does_not_flicker() {
    assert_eq!([500.0, 100.0, 60.0, 30.0, 12.0, 6.0].map(|px| level(px, 0)), [0, 1, 2, 3, 4, 5]);
    for px in 1..200 {
        let px = f64::from(px);
        let now = level(px, 0);
        for k in [0.9, 1.0, 1.1] {
            assert!(level(px * k, now) >= now, "{px}: a small turn does not bring the finer one back");
        }
        // And a level found there stays until the size has changed by a fifth.
        let coarser = level(px * 0.9, now);
        assert_eq!(level(px, coarser), coarser, "{px}");
    }
}

#[test]
fn view3d_copies_stay_near_the_mesh_and_keep_thin_parts() {
    let ball = sphere(1.0, 3);
    let d = Details::new(&ball, 12f64.sqrt());
    assert!(d.steps().len() >= 2 && d.of(0) == 0);
    let mut last = ball.indices.len();
    for s in d.steps() {
        assert!(s.mesh.indices.len() < last && s.mesh.parts.len() == 1 && s.mesh.parts[0].material == 3);
        last = s.mesh.indices.len();
        for (p, n) in s.mesh.positions.iter().zip(&s.mesh.normals) {
            let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            assert!((0.7..1.01).contains(&r) && n.iter().all(|v| v.is_finite()));
        }
    }
    // Wires, thinner than any cell: none of the copies would show them.
    let wires: Vec<(Vec3, Vec3, u32)> = (0..60).map(|i| f64::from(i) * 0.1 + 0.05).map(|x| (v(x, 0.05, 0.0), v(x + 0.002, 0.052, 8.0), 0)).collect();
    assert!(Details::new(&boxes(&wires), 12.8).steps().is_empty());
    // Broken numbers and empty meshes.
    let mut bad = sphere(1.0, 0);
    bad.positions[7][1] = f32::NAN;
    bad.indices[3] = u32::MAX;
    assert!(Details::new(&bad, 2.0).steps().is_empty());
    assert!(Details::new(&SceneMesh::default(), 0.0).steps().is_empty() && Details::new(&ball, f64::NAN).steps().is_empty());
}

/// A building with rows of bright windows and thin ribs in front of them, as one mesh each.
fn tower() -> [SceneMesh; 3] {
    let (w, h, bay) = (8.0, 14.0, 0.5);
    let cells = |f: &dyn Fn(f64, f64) -> (Vec3, Vec3, u32)| -> Vec<_> {
        (0..28).flat_map(|j| (0..16).map(move |i| (f64::from(i) * bay, f64::from(j) * bay))).map(|(x, z)| f(x, z)).collect()
    };
    let windows = cells(&|x, z| (v(x + 0.1, -0.02, z + 0.1), v(x + 0.45, 0.0, z + 0.4), 0));
    // Closer together than a cell of a copy, and as high as the building.
    let ribs: Vec<_> = (0..64).map(|i| f64::from(i) * 0.125).map(|x| (v(x, -0.12, 0.0), v(x + 0.02, 0.0, h), 4)).collect();
    [boxes(&[(v(0.0, 0.0, 0.0), v(w, w, h), 8)]), boxes(&windows), boxes(&ribs)]
}

/// Balls with towers among them, whose ribs are of a category.
fn quarter(ribs: Category3d) -> Scene {
    let mut s = balls(20);
    s.meshes.extend(tower().map(Arc::new));
    for i in 0..9u32 {
        let place = at(v(f64::from(i % 3) * 48.0 + 12.0, f64::from(i / 3) * 48.0 + 12.0, 0.0), -0.5, v(1.0, 1.0, 1.0));
        for (mesh, category) in [(1, Category3d::Wall), (2, Category3d::Window), (3, ribs)] {
            s.nodes.push(node(mesh, u64::from(i * 3 + mesh) + 1000, "a", category, place));
        }
    }
    let nodes = std::mem::take(&mut s.nodes);
    let meshes = s.meshes.iter().map(|m| SceneMesh::clone(m)).collect();
    Scene { materials: s.materials, ..scene_of(meshes, nodes) }
}

/// The largest difference between two pictures, as the average of a square of 12 pixels: something
/// that is missing in one of them shows, however small it is in the whole.
fn worst(a: &[u8], b: &[u8], w: u32) -> f64 {
    let mut sums: HashMap<(usize, usize), (u64, u64)> = HashMap::new();
    for (i, (p, q)) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).enumerate() {
        let s = sums.entry((i % w as usize / 12, i / w as usize / 12)).or_default();
        *s = (s.0 + p.iter().zip(q).map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>(), s.1 + 3);
    }
    sums.values().map(|(d, n)| *d as f64 / *n as f64).fold(0.0, f64::max)
}

/// The picture of a quarter with its copies beside the picture without.
#[test]
fn view3d_a_large_scene_looks_as_it_does_whole() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let (w, h) = (900u32, 600u32);
    for (name, scene) in [("balls", balls(20)), ("walls", quarter(Category3d::Wall)), ("loose", quarter(Category3d::Generic))] {
        let mut view = view_of(scene.clone(), f64::from(w), f64::from(h));
        let (small, stats) = gpu.shoot(&mut view, 1, w, h);
        keep(&format!("quarter-{name}"), &small, w, h);
        let mut whole = view_of(scene, f64::from(w), f64::from(h));
        whole.large = false;
        let (full, all) = gpu.shoot(&mut whole, 1, w, h);
        keep(&format!("quarter-{name}-whole"), &full, w, h);
        let off = worst(&small, &full, w);
        println!("{name}: {} of {} triangles, {off:.1} of 255 in the worst place", stats.triangles, all.triangles);
        assert!(stats.triangles * 10 < all.triangles, "{name}: {} of {}", stats.triangles, all.triangles);
        assert!(off < 6.0, "{name}: {off}");
    }
}

#[test]
fn view3d_only_what_stands_free_loses_detail() {
    for (ribs, copies) in [(Category3d::Wall, false), (Category3d::Vehicle, true)] {
        let mut scene = balls(20);
        scene.nodes.iter_mut().for_each(|n| n.category = ribs);
        let mut view = view_of(scene, 900.0, 600.0);
        view.choose_details();
        assert_eq!(view.lists().solid.iter().any(|d| d.copy > 0), copies, "{ribs:?}");
    }
    // Ribs that would grow together have no copies, even where they could.
    let mut view = view_of(quarter(Category3d::Generic), 900.0, 600.0);
    view.choose_details();
    assert!(view.meshes[3].details.as_ref().is_none_or(|d| d.steps().is_empty()));
}

#[test]
fn view3d_a_copy_for_the_picture_leaves_the_shadows() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let picture = gpu.target(900, 600);
    let mut view = view_of(balls(20), 900.0, 600.0);
    let first = view.draw_to(&picture.of(&gpu, 1));
    assert!(first.shadows && first.waiting == 0);
    // Nearer, the balls need finer copies than before.
    let pose = view.camera().pose();
    view.camera_mut().set_pose(Pose3d { distance: pose.distance * 0.5, ..pose });
    let next = view.draw_to(&picture.of(&gpu, 1));
    assert!(next.uploaded > 0 && !next.shadows, "{next:?}");
}

/// While a scene is being made, copies that are missing do not make the view draw again and again: that took
/// the time for making it. When it is complete they follow, and all of them.
#[test]
fn view3d_missing_copies_wait_for_the_scene() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    thread_local!(static TIME: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) });
    fn clock() -> f64 {
        TIME.set(TIME.get() + 5.0);
        TIME.get()
    }
    let picture = gpu.target(300, 200);
    // Forty meshes (the same one again would be kept once), and time for the copies of one in a frame. Some
    // frames follow the first one in any case, as the pipelines are made.
    let mut scene = balls(20);
    scene.meshes = (0..40).map(|_| Arc::new(ball())).collect();
    (0u32..).zip(&mut scene.nodes).for_each(|(i, n)| n.mesh = i % 40);
    let mut view = view_of(scene, 300.0, 200.0);
    view.clock = clock;
    view.pace(true, 0.0);
    let mut frames = 0;
    while view.needs_redraw() {
        view.draw_to(&picture.of(&gpu, 1));
        frames += 1;
        assert!(frames < 20, "it draws on and on");
    }
    assert!(view.unmade > 0, "all copies were made at once: this says nothing");
    view.pace(false, 0.0);
    assert!(view.needs_redraw(), "the last copies would never come");
    while view.needs_redraw() {
        view.draw_to(&picture.of(&gpu, 1));
        frames += 1;
        assert!(frames < 100, "it draws on and on");
    }
    assert_eq!(view.unmade, 0);
    assert!(view.meshes.iter().all(|m| m.details.is_some()));
}

#[test]
fn view3d_many_small_meshes_share_few_buffers() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let windows: Vec<SceneMesh> = (0..2000).map(|i| boxes(&[(v(0.0, 0.0, 0.0), v(1.0 + f64::from(i) * 1e-3, 0.1, 1.5), 3 + i % 2 * 2)])).collect();
    let nodes = (0..2000)
        .map(|i| {
            node(i, u64::from(i) + 1, "a", Category3d::Window, at(v(f64::from(i % 50) * 2.0, 0.0, f64::from(i / 50) * 2.0), 0.0, v(1.0, 1.0, 1.0)))
        })
        .collect();
    let mut view = view_of(Scene { materials: house().materials, ..scene_of(windows, nodes) }, 900.0, 600.0);
    let (_, stats) = gpu.shoot(&mut view, 1, 900, 600);
    assert_eq!((stats.nodes, stats.waiting), (2000, 0));
    let pages = |v: &View3d| v.gpu.as_ref().map_or(0, |g| g.pages.made);
    assert!(pages(&view) <= 5, "{} buffers", pages(&view));
    // One of them made again takes a place beside the others.
    let mut next = Scene::clone(view.scene());
    next.meshes[7] = Arc::new(boxes(&[(v(0.0, 0.0, 0.0), v(3.0, 0.1, 1.5), 0)]));
    let before = pages(&view);
    view.set_scene(Arc::new(next));
    let (_, stats) = gpu.shoot(&mut view, 1, 900, 600);
    assert!(stats.nodes == 2000 && pages(&view) <= before + 1);
}
