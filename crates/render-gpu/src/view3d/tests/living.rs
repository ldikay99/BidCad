//! Materials with layers in the view.

use bidcad_engine::doc::{Layer3d, LayerKind3d, Material3d};

use super::super::living;
use super::*;

fn with(kinds: &[LayerKind3d]) -> Material3d {
    let layers = kinds.iter().map(|k| Layer3d { amount: Some(0.9), ..Layer3d::new(*k) }).collect();
    Material3d { color: [0.3, 0.2, 0.15], layers, ..Material3d::default() }
}

/// A box of 2 m on the ground, and a small one beside it with a plain material.
fn two(material: Material3d) -> Scene {
    let plain = Material3d { color: [0.7, 0.7, 0.7], ..Material3d::default() };
    let mesh = boxes(&[(v(0.0, 0.0, 0.0), v(2.0, 2.0, 2.0), 0), (v(3.0, 0.0, 0.0), v(4.0, 1.0, 1.0), 1)]);
    let mut s = scene_of(vec![mesh], vec![node(0, 1, "0", Category3d::Generic, Mat4::IDENTITY)]);
    s.materials = vec![material, plain];
    s
}

fn view(material: Material3d) -> View3d {
    let mut view = view_of(two(material), 480.0, 360.0);
    view.camera_mut().set_pose(Pose3d { azimuth: 0.5, elevation: 0.5, ..Pose3d::default() });
    view.camera_mut().fit(v(0.0, 0.0, 0.0), v(4.0, 2.0, 2.0), 0.05);
    view
}

#[test]
fn only_what_a_plain_surface_has_not_is_sent() {
    assert!(living::bytes(&Material3d::default()).is_none());
    // The coat of a surface without one changes nothing.
    assert!(living::bytes(&Material3d { coat_roughness: 0.5, ..Material3d::default() }).is_none());
    let all = living::bytes(&with(&[LayerKind3d::Moss; 9])).unwrap();
    assert_eq!(all.len(), 32 * 16);
    // A room behind a window is for pictures; what else lies on the pane shows.
    assert!(living::bytes(&with(&[LayerKind3d::Room])).is_none());
    assert_eq!(living::bytes(&with(&[LayerKind3d::Room, LayerKind3d::Dust])), living::bytes(&with(&[LayerKind3d::Dust])));
    let hostile = Material3d { sheen: f32::NAN, anisotropy: f32::INFINITY, thin: 9.0, iridescence: -3.0, coat_roughness: f32::NAN, ..with(&[]) };
    let sent = living::bytes(&hostile).unwrap();
    assert!(sent.as_chunks::<4>().0.iter().all(|b| (-1.0..=1.0).contains(&f32::from_le_bytes(*b))));
}

#[test]
fn corners_that_know_their_edges_are_found_by_their_indices() {
    let s = two(with(&[LayerKind3d::Wear]));
    let mesh = &s.meshes[0];
    let (bytes, runs) = living::worn(mesh, |m| m == 1);
    let p = mesh.parts.iter().find(|p| p.material == 1).unwrap();
    assert_eq!(bytes.len() as u64, u64::from(p.count) * living::WORN_VERTEX);
    assert_eq!(living::find(&runs, p.start, p.count), Some(0));
    assert_eq!(living::find(&runs, p.start + 3, 3), Some(3));
    assert_eq!(living::find(&runs, p.start, p.count + 3), None);
    assert_eq!(living::find(&runs, 0, 3), None);
    assert_eq!(living::worn(mesh, |_| false), (Vec::new(), Vec::new()));
}

#[test]
fn moving_materials_follow_the_moment_and_nothing_else_redraws() {
    let mut still = view(with(&[LayerKind3d::Moss]));
    still.drawn_elsewhere();
    still.set_time(4.0);
    assert!(!still.moves() && !still.needs_redraw());
    let mut water = view(with(&[LayerKind3d::Ripples]));
    water.drawn_elsewhere();
    water.set_time(f64::NAN);
    assert!(water.moves() && !water.needs_redraw());
    water.set_time(4.0);
    assert!(water.needs_redraw());
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let mut at = |t: f64| {
        water.set_time(t);
        gpu.shoot(&mut water, 1, 480, 360).0
    };
    let (first, later, again) = (at(1.0), at(2.5), at(1.0));
    assert!(first == again, "the same moment is the same picture");
    assert!(first != later, "water moves");
}

#[test]
fn layers_show_and_leave_the_others_as_they_were() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let shot = |m: Material3d, name: &str| {
        let mut view = view(m);
        let (px, stats) = gpu.shoot(&mut view, 1, 480, 360);
        keep(name, &px, 480, 360);
        let at = |p: Vec3| pixel(&px, 480, view.camera().project(p).unwrap().0);
        (at(v(1.0, 0.0, 1.0)), at(v(1.0, 0.02, 2.0)), at(v(3.5, 0.0, 0.5)), stats)
    };
    let bare = shot(Material3d { layers: Vec::new(), ..with(&[]) }, "layers-none");
    let snow = shot(with(&[LayerKind3d::Snow]), "layers-snow");
    let worn = shot(with(&[LayerKind3d::Wear]), "layers-wear");
    assert_eq!(bare.2, snow.2, "a plain neighbour");
    assert!((bare.0[0] - snow.0[0]).abs() < 25, "no snow on a wall: {:?} {:?}", bare.0, snow.0);
    assert!(snow.1[2] > bare.1[2] + 40, "snow above: {:?} {:?}", bare.1, snow.1);
    assert_eq!(worn.3.waiting, 0);
    // A surface that is dressed with nothing to see is the plain one, but for rounding.
    let nothing = Material3d { coat_roughness: 0.2, sheen: 1e-4, ..with(&[]) };
    let same = shot(nothing, "layers-same");
    for k in 0..3 {
        assert!((same.0[k] - bare.0[k]).abs() <= 6, "{:?} {:?}", same.0, bare.0);
    }
}

/// Layers cost the card time for every pixel, so depths come first and what is hidden gets none.
#[test]
fn hidden_layers_are_left_out_and_nothing_is_missing() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    // Four walls one behind the other, a hand apart; wear needs corners of its own.
    let shot = |material: &Material3d, back_first: bool| {
        let mesh = boxes(&[(v(0.0, 0.0, 0.0), v(3.0, 0.1, 2.0), 0)]);
        let mut order: Vec<u64> = (0..4).collect();
        if back_first {
            order.reverse();
        }
        let walls = order.iter().map(|i| node(0, i + 1, "0", Category3d::Generic, at(v(0.0, *i as f64 * 0.2, 0.0), 0.0, v(1.0, 1.0, 1.0))));
        let mut s = scene_of(vec![mesh], walls.collect());
        s.materials = vec![material.clone()];
        let mut view = view_of(s, 480.0, 360.0);
        view.camera_mut().set_pose(Pose3d { azimuth: 0.4, elevation: 0.35, ..Pose3d::default() });
        view.camera_mut().fit(v(0.0, 0.0, 0.0), v(3.0, 0.7, 2.0), 0.05);
        let (px, stats) = gpu.shoot(&mut view, 1, 480, 360);
        let front: Vec<_> = (0..200)
            .map(|k| v(0.1 + f64::from(k % 20) * 0.145, 0.0, 0.1 + f64::from(k / 20) * 0.195))
            .map(|p| pixel(&px, 480, view.camera().project(p).unwrap().0))
            .collect();
        (px, stats, front)
    };
    let plain = shot(&with(&[]), false);
    for kinds in [&[LayerKind3d::Stains][..], &[LayerKind3d::Wear, LayerKind3d::Stains]] {
        let m = with(kinds);
        let (first, last) = (shot(&m, false), shot(&m, true));
        assert!(first.0 == last.0, "{kinds:?}: the same picture in any order");
        assert_eq!(first.1.triangles, plain.1.triangles + 4 * 12, "{kinds:?}: depths of the walls once more");
        for (a, b) in first.2.iter().zip(&plain.2) {
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 90), "{kinds:?}: a hole? {a:?} {b:?}");
        }
    }
}

/// The images of a pattern as the browser makes them.
fn images(m: &Material3d, side: u32) -> Textures3d {
    let b = bidcad_scene::pattern::bake(m, side);
    Textures3d {
        width: b.width,
        height: b.height,
        color: b.base_color,
        roughness: b.roughness_metallic.as_chunks::<4>().0.iter().map(|c| c[1]).collect(),
        normal: b.normal,
        size: b.size.map(|v| v as f32),
    }
}

#[test]
fn an_undone_edit_gives_the_same_picture_and_only_better_images_change_it() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let grass = bidcad_scene::library::builtin("grass").unwrap();
    let scene = || {
        let mut s = two(Material3d::default());
        s.settings.ground_material = "grass".into();
        s.materials.push(grass.clone());
        s
    };
    let mut view = view_of(scene(), 480.0, 360.0);
    view.camera_mut().fit(v(0.0, 0.0, 0.0), v(4.0, 2.0, 2.0), 0.05);
    let shoot = |view: &mut View3d| gpu.shoot(view, 1, 480, 360).0;
    assert!(view.set_textures(2, images(&grass, 512)));
    let best = shoot(&mut view);

    let mut moved = scene();
    moved.nodes[0].transform = at(v(0.0, 1.0, 0.0), 0.0, v(1.0, 1.0, 1.0));
    view.set_scene(Arc::new(moved));
    assert!(shoot(&mut view) != best, "the edit shows");
    view.set_scene(Arc::new(scene()));
    assert_eq!(view.pattern_uses()[0].side, 512, "its images are kept");
    assert!(shoot(&mut view) == best, "undone, it is the same picture");

    let grain = |px: &[u8]| {
        let row = |y: usize| (20..460).map(move |x| i32::from(px[(y * 480 + x) * 4 + 1]) - i32::from(px[(y * 480 + x - 1) * 4 + 1]));
        (320..350).flat_map(row).map(|d| f64::from(d.abs())).sum::<f64>() / (30.0 * 440.0)
    };
    // Over a house and its garden a pixel shows more than one point of the images: with half of their detail the
    // grain is stronger. So the picture changes once more when the best images come, after the "loading".
    view.camera_mut().fit(v(-8.0, -8.0, 0.0), v(8.0, 8.0, 3.0), 0.05);
    let best = grain(&shoot(&mut view));
    assert!(view.set_textures(2, images(&grass, 256)));
    let fair = grain(&shoot(&mut view));
    assert!(fair > best * 1.2, "{fair} {best}");
}
