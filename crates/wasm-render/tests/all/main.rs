//! The worker's session, tested natively.

use bidcad_doc::{Category3d, Handle, Material3d, Scene3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_raytrace::{Error, Options, Tile, exterior_camera, look_at, render, scene_to_bytes};
use bidcad_scene::{MeshPart, Node, Scene, SceneMesh};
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

/// A box and the floor under it, seen from above the corner.
fn boxed() -> Scene {
    let at = |i: usize| [i & 1, i >> 1 & 1, i >> 2 & 1].map(|b| b as f32);
    let mut mesh = SceneMesh::default();
    for (corners, normal) in [
        ([0, 4, 6, 2], [-1.0, 0.0, 0.0]),
        ([1, 3, 7, 5], [1.0, 0.0, 0.0]),
        ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
        ([2, 6, 7, 3], [0.0, 1.0, 0.0]),
        ([4, 5, 7, 6], [0.0, 0.0, 1.0f32]),
    ] {
        let first = mesh.positions.len() as u32;
        mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        mesh.positions.extend(corners.map(at));
        mesh.normals.extend([normal; 4]);
        mesh.uvs.extend([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    mesh.parts.push(MeshPart { count: mesh.indices.len() as u32, ..MeshPart::default() });
    let node =
        Node { name: "Box".into(), handle: Handle(0x1A), layer: "0".into(), category: Category3d::Generic, mesh: 0, transform: Mat4::IDENTITY };
    Scene {
        nodes: vec![node],
        meshes: vec![mesh.into()],
        materials: vec![Material3d::default()],
        cameras: vec![look_at("Corner", Vec3::new(3.0, -4.0, 3.0), Vec3::new(0.5, 0.5, 0.4), 0.7)],
        settings: Scene3d { width: 48, height: 32, samples: 4, ..Scene3d::default() },
        ..Scene::default()
    }
}

fn hash(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193))
}

/// The browser test of the engine client renders the scene of this file and expects the same
/// pictures, bit for bit. `BLESS=1` writes it again.
#[test]
fn the_picture_the_browser_must_make() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny.json");
    let bytes = scene_to_bytes(&boxed());
    let native = |denoise| {
        let mut s = Session::new(&bytes, &Settings::default()).unwrap();
        for j in s.jobs().chunks(6) {
            let part = s.render_tile(Tile { x: j[0], y: j[1], width: j[2], height: j[3] }, j[4], j[5]).unwrap();
            s.merge(&part).unwrap();
        }
        s.image(denoise).unwrap()
    };
    let (plain, clean) = (native(false), native(true));
    let lit = plain.chunks(4).filter(|p| p[0] > 40).count();
    assert!(lit > 300 && plain != clean, "there is something to see: {lit}");
    let scene: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let text = format!(
        "{{\n  \"scene\": \"{scene}\",\n  \"width\": 48,\n  \"height\": 32,\n  \"samples\": 4,\n  \"plain\": {},\n  \"denoised\": {}\n}}\n",
        hash(&plain),
        hash(&clean)
    );
    if std::env::var_os("BLESS").is_some() {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &text).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap_or_default(), text, "run with BLESS=1 if the tracer changed on purpose");
}
