//! The worker's session, tested natively.

use bidcad_doc::{Category3d, Handle, Material3d, Scene3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_raytrace::{Error, Options, exterior_camera, look_at, render, scene_to_bytes};
use bidcad_scene::{MeshPart, Node, Scene, SceneMesh};
use bidcad_wasm_render::{Measure, Picture, Prepared, Settings, Tracer, View, material_image};

fn scene() -> Scene {
    let mut s = Scene { settings: Scene3d { width: 70, height: 40, samples: 3, ..Scene3d::default() }, ..Scene::default() };
    let mut c = exterior_camera(&s, 1.0);
    c.handle = Handle(0x2A);
    s.cameras.push(c);
    s
}

fn prepared(scene: &Scene, s: &Settings) -> Result<(Vec<u8>, Settings), Error> {
    let mut heard = Vec::new();
    let p = Prepared::new(scene_to_bytes(scene), s, &mut |k| heard.push(k))?;
    assert!(heard.is_sorted() && heard.last() == Some(&1.0), "{heard:?}");
    let mut file = Vec::new();
    p.write(&mut |b| file.extend(b));
    assert_eq!(p.len(), file.len());
    Ok((file, p.settings))
}

/// Two workers by turns, out of order.
fn make(scene: &Scene, s: &Settings) -> Picture {
    let (file, s) = prepared(scene, s).unwrap();
    let mut workers = [0, 1].map(|_| Tracer::open(&mut &file[..], &s).unwrap());
    let mut picture = Picture::open(&mut &file[..], &s).unwrap();
    assert_eq!(picture.image(true).2.len(), (s.width * s.height * 4) as usize);
    let mut shares = 0.0;
    while let n @ 1.. = picture.next_round().unwrap() {
        if let Some(l) = picture.light() {
            workers.iter_mut().for_each(|w| w.remember(&l).unwrap());
        }
        if picture.last() {
            workers.iter_mut().for_each(Tracer::forget);
        }
        for i in (0..n).rev() {
            shares += picture.share(i);
            let part = workers[i % 2].work(picture.task(i)).unwrap();
            picture.merge(&part).unwrap();
        }
        assert_eq!(picture.brings(n), 0);
    }
    assert!(shares <= 1.001 && picture.progress() > 0.999, "{shares} {}", picture.progress());
    picture
}

#[test]
fn workers_make_the_picture_the_native_render_makes() {
    let native = |o: Options| render(scene().into(), o, &|_| true).unwrap();
    let own = Options::from_scene(&scene());
    assert_eq!(make(&scene(), &Settings::default()).image(true), (70, 40, native(own.clone()).rgba));
    // Large enough for a sketch and remembered light.
    let s = Settings { width: 160, height: 100, samples: 32, denoise: false, ..Settings::default() };
    let o = Options { width: 160, height: 100, samples: 32, denoise: false, ..own };
    assert!(make(&scene(), &s).image(false).2 == native(o).rgba);
}

#[test]
fn a_picture_in_parts_is_the_same_file() {
    let s = Settings { width: 90, height: 190, samples: 20, ..Settings::default() };
    for grade in ["{}", r#"{"glow": 70, "sharpness": 60, "vignette": 40}"#] {
        let mut whole = make(&scene(), &s);
        whole.set_grade(grade);
        let (file, s) = prepared(&scene(), &Settings { held: 1, ..s }).unwrap();
        let tracer = Tracer::open(&mut &file[..], &s).unwrap();
        let mut picture = Picture::open(&mut &file[..], &s).unwrap();
        picture.set_grade(grade);
        let (mut kept, mut begun) = (Vec::new(), Vec::new());
        loop {
            let n = picture.next_round().unwrap();
            kept.push(picture.finished());
            begun.push(picture.begun());
            for i in 0..n {
                assert_eq!(picture.large(), picture.brings(i) == 0 && picture.share(i) == 0.0);
                picture.merge(&tracer.work(picture.task(i)).unwrap()).unwrap();
            }
            if picture.last() {
                break;
            }
        }
        picture.settle();
        kept.push(picture.finished());
        assert!(begun.is_sorted() && begun.last() == Some(&190), "{begun:?}");
        let mut rows = 0;
        let firsts: Vec<u32> = kept
            .iter()
            .map(|b| {
                rows += (b.len() / 16 / 90) as u32;
                rows - (b.len() / 16 / 90) as u32
            })
            .collect();
        if picture.surveys() {
            kept.iter().zip(&firsts).for_each(|(b, y)| picture.survey(*y, b));
        }
        let made: Vec<u8> = kept.iter().zip(&firsts).flat_map(|(b, y)| picture.develop(*y, b)).collect();
        assert!(made == whole.image(true).2, "{grade}");
        let light: Vec<u8> = kept.iter().zip(&firsts).flat_map(|(b, y)| picture.rows(*y, b)).collect();
        assert!(light == whole.kept(true).2);
    }
}

#[test]
fn bad_input_is_an_error() {
    let start = |s: Settings| prepared(&scene(), &s).map(|_| ());
    assert!(matches!(Prepared::new(vec![1, 2, 3], &Settings::default(), &mut |_| ()).map(|_| ()), Err(Error::Bytes(_))));
    assert!(matches!(start(Settings { width: 1 << 30, ..Settings::default() }), Err(Error::Size { .. })));
    assert!(matches!(start(Settings { samples: u32::MAX, ..Settings::default() }), Err(Error::Samples(_))));
    for view in [View::Interior, View::Exterior] {
        assert!(start(Settings { view, fixed_exposure: true, ..Settings::default() }).is_ok());
    }
    let (file, s) = prepared(&scene(), &Settings::default()).unwrap();
    assert!(Tracer::open(&mut &file[..file.len() / 2], &s).is_err() && Picture::open(&mut &file[..20], &s).is_err());
    let mut t = Tracer::open(&mut &file[..], &s).unwrap();
    assert!(t.work(vec![9; 40]).is_err() && t.work(Vec::new()).is_err() && t.remember(&[1, 2]).is_err());
    let mut p = Picture::open(&mut &file[..], &s).unwrap();
    assert!(p.merge(&[7; 100]).is_err() && p.merge(&[]).is_err());
    assert!(p.task(5).is_empty() && p.share(5) == 0.0);
    // Without the scene nothing can be traced.
    p.next_round().unwrap();
    t.forget();
    assert!(t.work(p.task(0)).is_err() && t.remember(&[1, 2]).is_ok());
}

#[test]
fn speed_is_measured_in_small_steps() {
    let mut m = Measure::new().unwrap();
    assert_eq!((0..20).map(|_| m.step().unwrap()).sum::<u32>(), 20 * 512);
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
    let native = |denoise| make(&boxed(), &Settings { denoise, ..Settings::default() }).image(denoise).2;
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

#[test]
fn a_material_is_pictured_from_its_json() {
    let text = r##"{"name": "wall", "color": [0.6, 0.3, 0.2], "layers": [{"kind": "moss", "amount": 0.6}], "inDrawing": true}"##;
    let i = material_image(text, "wall", 32, 0.0).unwrap();
    assert_eq!((i.width, i.height, i.rgba.len()), (32, 32, 32 * 32 * 4));
    assert!(material_image("{", "ball", 32, 0.0).is_err());
    assert!(material_image("{}", "teapot", 32, 0.0).is_err());
}
