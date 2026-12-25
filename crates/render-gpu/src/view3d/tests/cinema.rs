//! The lens and the film of the view (`super::super::cinema`), with small pictures.

use super::super::cinema;
use super::*;

const W: u32 = 320;
const H: u32 = 180;

/// A dark plate in the left half of the picture, 3 metres away, before stripes 12 metres away, and a sign.
fn stage() -> View3d {
    let paint = |color: [f32; 3]| Material3d { color, roughness: 1.0, ..Material3d::default() };
    let materials = vec![
        paint([0.02; 3]),
        paint([0.9; 3]),
        paint([0.05, 0.05, 0.3]),
        Material3d { emission: [1.0, 0.3, 0.1], emission_strength: 12.0, ..paint([0.0; 3]) },
    ];
    let plate = boxes(&[(v(-3.0, 3.0, -3.0), v(0.0, 3.02, 3.0), 0)]);
    let mut stripes: Vec<_> = (0..40).map(|i| (v(-10.0 + f64::from(i) * 0.5, 12.0, -6.0), v(-9.75 + f64::from(i) * 0.5, 12.1, 6.0), 1)).collect();
    stripes.push((v(-12.0, 12.15, -8.0), v(12.0, 12.2, 8.0), 2));
    let sign = boxes(&[(v(1.6, 7.9, 1.0), v(1.7, 8.0, 1.1), 3)]);
    let one = |m, h| node(m, h, "0", Category3d::Wall, Mat4::IDENTITY);
    let scene = Scene {
        materials,
        settings: Scene3d { ground: false, ..Scene3d::default() },
        ..scene_of(vec![plate, boxes(&stripes), sign], vec![one(0, 1), one(1, 2), one(2, 3)])
    };
    let mut view = view_of(scene, f64::from(W), f64::from(H));
    view.set_options(Options3d { grid: false, ..view.options() });
    view.camera_mut().set_pose(ahead(0.0));
    view
}

/// From the middle, moved to the right, looking along y.
fn ahead(x: f64) -> Pose3d {
    Pose3d { target: v(x, 3.0, 0.0), distance: 3.0, azimuth: 0.0, elevation: 0.0, fov: 0.8, parallel: false }
}

fn film(view: &mut View3d, n: usize, way: f64) {
    let at = |i: usize| (ahead((i as f64 / n as f64 - 1.0) * way), 0.0);
    let shots = (0..n).map(|i| (at(2 * i + 1), (way != 0.0).then(|| at(2 * i + 2)))).collect();
    view.set_film(Some(Film3d { shots, glow: true }));
}

/// How much neighbours of a row differ within `x`: small where it is blurred.
fn contrast(px: &[u8], y: u32, x: std::ops::Range<u32>) -> i32 {
    let at = |x| i32::from(px[((y * W + x) * 4 + 1) as usize]);
    let len = (x.end - x.start) as i32;
    x.map(|x| (at(x + 1) - at(x)).abs()).sum::<i32>() * 10 / len
}

fn apart(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.len() as f64
}

#[test]
fn view3d_lens_shader_is_valid_for_webgpu_and_webgl2() {
    let source = cinema::SHADER;
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    for ep in &module.entry_points {
        let options = naga::back::glsl::Options { version: naga::back::glsl::Version::new_gles(300), ..Default::default() };
        let pipeline = naga::back::glsl::PipelineOptions { shader_stage: ep.stage, entry_point: ep.name.clone(), multiview: None };
        let mut out = String::new();
        naga::back::glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default())
            .and_then(|mut w| w.write())
            .unwrap_or_else(|e| panic!("{}: {e}", ep.name));
    }
}

#[test]
fn view3d_blur_grows_with_the_distance_from_the_focus_and_leaves_no_halo() {
    let Some(gpu) = Offscreen::new() else { return };
    for filmed in [false, true] {
        let shoot = |focus: f64, opening: f64| {
            let mut view = stage();
            if filmed {
                film(&mut view, 4, 0.0);
            }
            view.set_lens(Some(Lens3d { focus, opening }));
            gpu.shoot(&mut view, 1, W, H).0
        };
        let sharp = shoot(12.0, 0.0);
        // The stripes behind, with the plate in focus, and the lens open wider and wider.
        let behind: Vec<i32> = [0.02, 0.05, 0.12].iter().map(|o| contrast(&shoot(3.0, *o), 100, 180..300)).collect();
        let first = contrast(&sharp, 100, 180..300);
        assert!(first > behind[0] && behind[0] > behind[1] && behind[1] > behind[2], "{filmed}: {first} {behind:?}");
        assert!(behind[2] * 4 < first, "{filmed}: {first} {behind:?}");
        // What is in focus is the same picture, up to its edge: nothing of what is behind runs over it.
        let near = shoot(3.0, 0.12);
        keep(&format!("lens-near-{filmed}"), &near, W, H);
        for x in [100, 140, 154, 157] {
            let (a, b) = (pixel(&near, W, [f64::from(x), 100.0]), pixel(&sharp, W, [f64::from(x), 100.0]));
            assert!((0..3).all(|i| (a[i] - b[i]).abs() <= 6), "{filmed} {x}: {a:?} {b:?}");
        }
        // And what is behind has no dark seam along that edge.
        let row = |x: u32| pixel(&near, W, [f64::from(x), 100.0])[1];
        let far = (190..300).map(row).sum::<i32>() / 110;
        assert!((164..175).all(|x| row(x) > far * 6 / 10), "{filmed}: {far} {:?}", (158..176).map(row).collect::<Vec<_>>());
        // The other way round the plate runs softly over what is sharp behind it.
        let far = shoot(12.0, 0.12);
        keep(&format!("lens-far-{filmed}"), &far, W, H);
        assert!(contrast(&far, 100, 220..300) * 10 > first * 8, "{filmed}: {} {first}", contrast(&far, 100, 220..300));
        let edge = |px: &[u8]| (130..160).filter(|x| pixel(px, W, [f64::from(*x), 100.0])[1] > 45).count();
        assert!(edge(&far) > edge(&sharp) + 1, "{filmed}: {} {}", edge(&far), edge(&sharp));
    }
}

#[test]
fn view3d_images_of_a_film_are_the_same_each_time_and_look_like_the_view() {
    let Some(gpu) = Offscreen::new() else { return };
    let mut plain = view_of(house(), f64::from(W), f64::from(H));
    plain.set_options(Options3d { grid: false, ..plain.options() });
    let (screen, _) = gpu.shoot(&mut plain, 1, W, H);
    let shot = |n: usize| {
        let mut view = view_of(house(), f64::from(W), f64::from(H));
        view.set_options(Options3d { grid: false, ..view.options() });
        let at = ((view.camera().pose(), 0.0), None);
        view.set_film(Some(Film3d { shots: vec![at; n], glow: false }));
        gpu.shoot(&mut view, 1, W, H)
    };
    let still = |n: usize| shot(n).0;
    let a = still(4);
    keep("film-house", &a, W, H);
    keep("screen-house", &screen, W, H);
    assert_eq!(a, still(4));
    let d = apart(&a, &screen);
    assert!(d < 3.0, "{d}");
    // Many pictures give no other brightness than one.
    let (one, many) = (shot(1), shot(16));
    let d = apart(&one.0, &many.0);
    if d >= 2.0 {
        // Seen once, and never again: the next time the message tells which of the two is off, and what was drawn.
        keep("film-one-picture", &one.0, W, H);
        keep("film-many-pictures", &many.0, W, H);
        let (one_again, many_again) = (apart(&one.0, &still(1)), apart(&many.0, &still(16)));
        panic!("{d}; off from a second try: one picture {one_again}, 16 pictures {many_again}; {:?}; {:?}", one.1, many.1);
    }
}

#[test]
fn view3d_what_the_camera_passes_is_blurred_and_signs_glow() {
    let Some(gpu) = Offscreen::new() else { return };
    let shoot = |n: usize, way: f64| {
        let mut view = stage();
        film(&mut view, n, way);
        gpu.shoot(&mut view, 1, W, H).0
    };
    let (still, moved) = (shoot(1, 0.0), shoot(1, 0.15));
    // One picture blurred by its depth is about what many pictures along the way are.
    let many = shoot(24, 0.15);
    keep("film-many", &many, W, H);
    let (d, off) = (apart(&moved, &many), apart(&still, &many));
    assert!(d < 0.5 * off, "{d} of {off}");
    keep("film-still", &still, W, H);
    keep("film-moved", &moved, W, H);
    // Twelve metres away it moves by less than a stripe is wide: softer, not gone.
    assert!(contrast(&moved, 100, 220..300) < contrast(&still, 100, 220..300));
    let edge = |px: &[u8]| (130..160).filter(|x| pixel(px, W, [f64::from(*x), 100.0])[1] > 45).count();
    assert!(edge(&moved) > edge(&still) + 2, "{} {}", edge(&moved), edge(&still));
    // Beside the sign (8 metres away) the dark stripe is redder than on the screen, which has no glow.
    let mut plain = stage();
    let (screen, _) = gpu.shoot(&mut plain, 1, W, H);
    let c = plain.camera().project(v(1.65, 7.9, 1.05)).unwrap().0;
    let red = |px: &[u8]| (-3..=3).map(|y| pixel(px, W, [c[0] - 5.0, c[1] + f64::from(y)])[0]).sum::<i32>();
    assert!(red(&still) > red(&screen) + 12, "{} {}", red(&still), red(&screen));
}

/// The first picture of a new device had holes now and then, about one of ten: see `offscreen::first`.
#[test]
fn view3d_first_picture_of_a_new_device_is_whole() {
    for i in 0..24 {
        let Some(gpu) = Offscreen::new() else { return };
        let mut view = stage();
        let mut take = || {
            film(&mut view, 1, 0.0);
            gpu.shoot(&mut view, 1, W, H).0
        };
        let (first, second) = (take(), take());
        assert!(first == second, "device {i}: {} apart", apart(&first, &second));
    }
}
