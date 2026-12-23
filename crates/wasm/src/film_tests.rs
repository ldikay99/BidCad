use bidcad_engine::doc::{Drawing, EntityKind, Model3d, Shape3d, Space};
use bidcad_scene::{BuildOptions, build};

use super::*;

fn scene() -> Vec<u8> {
    let mut d = Drawing::default();
    let m = Model3d { shape: Shape3d::Sphere { radius: 1.0 }, ..Default::default() };
    d.add(&Space::Model, Default::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    bidcad_raytrace::scene_to_bytes(&build(&d, &BuildOptions::default()))
}

/// A camera of a video: where it is, and the light of noon.
fn camera(q: [f64; 7]) -> Vec<f64> {
    q.into_iter().chain([0.0, q[5], 0.0, 0.0, 0.9, 2.0, 0.0, 0.0]).collect()
}

fn look() -> Look {
    let json = serde_json::to_value(p::View3dInfo { metres_per_unit: 0.001, ..Default::default() }).unwrap();
    serde_json::from_value(serde_json::json!({ "view": json, "layers": [["0", [255, 0, 0]]] })).unwrap()
}

#[test]
fn film_shows_each_camera_with_the_angle_across_the_picture() {
    let place = |w, h| {
        let mut f = Filming::new(&scene(), &look(), w, h).unwrap();
        f.place(&camera([1.0, -5.0, 1.6, 0.0, 0.1, 4.0, 1.0]), 0.0).unwrap();
        f.view.camera().clone()
    };
    for (w, h) in [(1920, 1080), (1080, 1920), (400, 400)] {
        let c = place(w, h);
        let eye = c.eye();
        assert!((eye.x - 1.0).abs() < 1e-9 && (eye.y + 5.0).abs() < 1e-9 && (eye.z - 1.6).abs() < 1e-9, "{eye:?}");
        let (across, _) = c.half_tangents();
        assert!((across - 0.5f64.tan()).abs() < 1e-9, "{w} x {h}: {across}");
    }
}

#[test]
fn film_of_a_sunny_house_has_a_sky_and_no_grid() {
    let of = |style: &str| {
        let mut l = look();
        l.view.style = serde_json::from_value(style.into()).unwrap();
        l.view.options.grid = true;
        Filming::new(&scene(), &l, 640, 360).unwrap().view
    };
    let sunny = of("shaded");
    assert_eq!((sunny.look().top, sunny.look().bottom), SKY);
    assert!(!sunny.options().grid);
    let lines = of("hiddenLine");
    assert!(lines.look().top != SKY.0 && lines.options().grid);
}

#[test]
fn film_of_nonsense_is_refused() {
    assert!(Filming::new(b"nothing", &look(), 100, 100).is_err());
    let mut f = Filming::new(&scene(), &look(), 100, 100).unwrap();
    assert!(f.place(&[1.0; 7], 0.1).is_err());
    assert!(f.place(&camera([1.0, 2.0, f64::NAN, 0.0, 0.0, 1.0, 1.0]), 0.1).is_err());
}

#[test]
fn film_makes_the_images_of_the_materials_before_it_draws() {
    let mut f = Filming::new(&scene(), &look(), 100, 100).unwrap();
    f.place(&camera([0.0, -5.0, 0.0, 0.0, 0.0, 5.0, 1.0]), 0.0).unwrap();
    let mut turns = 0;
    while !f.prepare() {
        turns += 1;
        assert!(turns < 1000);
    }
    assert!(f.view.missing_textures().is_empty());
}

#[test]
fn film_takes_the_light_and_the_lean_of_each_image() {
    let mut f = Filming::new(&scene(), &look(), 100, 100).unwrap();
    let mut q = camera([0.0, -5.0, 0.0, 0.0, 0.0, 5.0, 1.0]);
    (q[7], q[10], q[11], q[12]) = (0.2, 1.5, 0.3, -1.0);
    f.place(&q, 0.0).unwrap();
    let s = &f.view.scene().settings;
    assert_eq!((s.exposure, s.sun_altitude, s.sun_azimuth, f.view.camera().roll()), (1.5, 0.3, -1.0, 0.2));
}

#[test]
fn film_leaves_out_what_is_not_wanted_and_follows_the_shutter() {
    let mut q = camera([0.0, -5.0, 0.0, 0.0, 0.0, 5.0, 1.0]);
    // Sharp at 3 metres, with a lens at f/2.
    (q[8], q[9]) = (3.0, 2.0);
    let of = |parts: serde_json::Value| {
        let l = Look { parts: serde_json::from_value(parts).unwrap(), ..look() };
        let mut f = Filming::new(&scene(), &l, 960, 540).unwrap();
        f.place(&q, 0.0).unwrap();
        f
    };
    let mut f = of(serde_json::json!({}));
    let o = f.view.options();
    assert!(o.shadows && o.contact_shading && o.living && f.view.film().unwrap().glow);
    assert_eq!((f.view.lens().unwrap().focus, f.view.film().unwrap().shots.len()), (3.0, 1));
    let mut to = q.clone();
    to[0] += 0.1;
    f.sweep(&q, &to).unwrap();
    let x = f.view.camera().pose().target.x;
    let shots = f.view.film().unwrap().shots.clone();
    let (at, until) = (shots[0].0.0.target.x - x, shots[0].1.unwrap().0.target.x - x);
    assert!(at.abs() < 1e-9 && (until - 0.1).abs() < 1e-9, "{at} {until}");
    assert!(f.sweep(&q, &q[..3]).is_err());

    let mut f = of(serde_json::json!({ "shadows": false, "contact": false, "living": false, "glow": false, "lens": false, "pictures": 4 }));
    let o = f.view.options();
    assert!(!o.shadows && !o.contact_shading && !o.living && !f.view.film().unwrap().glow && f.view.lens().is_none());
    // Four pictures one after the other, spread evenly round the place of the image.
    f.sweep(&q, &to).unwrap();
    let shots = f.view.film().unwrap().shots.clone();
    let xs: Vec<f64> = shots.iter().flat_map(|s| [s.0.0.target.x - x, s.1.unwrap().0.target.x - x]).collect();
    let want = [-0.075, -0.05, -0.025, 0.0, 0.025, 0.05, 0.075, 0.1];
    assert!(xs.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9), "{xs:?}");
    // An image of nothing but lines has no light to add up.
    let mut l = look();
    l.view.style = serde_json::from_value("hiddenLine".into()).unwrap();
    let mut f = Filming::new(&scene(), &l, 960, 540).unwrap();
    f.place(&q, 0.0).unwrap();
    assert!(f.view.film().is_none());
}

#[test]
fn film_without_patterns_waits_for_none() {
    let mut l = look();
    l.parts = serde_json::from_value(serde_json::json!({ "patterns": false, "shadows": false })).unwrap();
    assert!(l.parts.living && !l.parts.patterns);
    let mut f = Filming::new(&scene(), &l, 100, 100).unwrap();
    f.place(&camera([1.0, -5.0, 1.6, 0.0, 0.1, 4.0, 1.0]), 0.0).unwrap();
    assert!(f.prepare());
}
