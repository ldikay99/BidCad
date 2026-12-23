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
    q.into_iter().chain([0.0, q[5], 0.0, 0.0, 0.9, 2.0, 0.0]).collect()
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
