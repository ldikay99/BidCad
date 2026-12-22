//! The worker's session, tested natively.

use bidcad_doc::{Handle, Scene3d};
use bidcad_raytrace::{Error, Options, Tile, exterior_camera, render, scene_to_bytes};
use bidcad_scene::Scene;
use bidcad_wasm_render::{Session, Settings, View};

fn scene() -> Scene {
    let mut s = Scene { settings: Scene3d { width: 70, height: 40, samples: 3, ..Scene3d::default() }, ..Scene::default() };
    let mut c = exterior_camera(&s, 1.0);
    c.handle = Handle(0x2A);
    s.cameras.push(c);
    s
}

#[test]
fn workers_make_the_picture_the_native_render_makes() {
    let bytes = scene_to_bytes(&scene());
    let settings = Settings::default();
    let workers = [Session::new(&bytes, &settings).unwrap(), Session::new(&bytes, &settings).unwrap()];
    let mut merger = Session::new(&bytes, &settings).unwrap();
    assert_eq!((merger.width(), merger.height(), merger.samples()), (70, 40, 0));
    assert_eq!(merger.image(true).unwrap().len(), 70 * 40 * 4);
    let jobs = merger.jobs();
    // Out of order, by turns.
    for (i, j) in jobs.chunks(6).enumerate().rev() {
        let tile = Tile { x: j[0], y: j[1], width: j[2], height: j[3] };
        let part = workers[i % 2].render_tile(tile, j[4], j[5]).unwrap();
        merger.merge(&part).unwrap();
    }
    assert_eq!(merger.samples(), 3);
    let native = render(scene().into(), Options::from_scene(&scene()), &|_| true).unwrap();
    assert_eq!(merger.image(true).unwrap(), native.rgba);
    merger.clear();
    assert_eq!(merger.samples(), 0);
}

#[test]
fn bad_input_is_an_error() {
    let bytes = scene_to_bytes(&scene());
    let start = |s: Settings| Session::new(&bytes, &s).map(|_| ());
    assert!(matches!(Session::new(&[1, 2, 3], &Settings::default()).map(|_| ()), Err(Error::Bytes(_))));
    assert!(matches!(start(Settings { width: 1 << 30, ..Settings::default() }), Err(Error::Size { .. })));
    assert!(matches!(start(Settings { samples: u32::MAX, ..Settings::default() }), Err(Error::Samples(_))));
    for view in [View::Interior, View::Exterior] {
        assert!(start(Settings { view, fixed_exposure: true, ..Settings::default() }).is_ok());
    }
    let mut s = Session::new(&bytes, &Settings::default()).unwrap();
    assert!(s.render_tile(Tile { x: 60, y: 0, width: 32, height: 32 }, 0, 1).is_err());
    assert!(s.merge(&[0; 24]).is_ok(), "an empty part changes nothing");
    assert!(s.merge(&[7; 100]).is_err());
}
