//! Tours in GLB files and in the Blender package. Set `BIDCAD_BLENDER_OUT` to a folder to have
//! the package written there, to open it with a real Blender.

use bidcad_doc::{Handle, Shape3d, TourStop3d};
use bidcad_geom::Vec3;
use bidcad_io::model3d::{BlenderOptions, GlbOptions, ImportOptions, read_3d, write_blender, write_glb};
use bidcad_scene::{Scene, SceneTour};
use serde_json::Value;

use crate::model3d_scene::scene;

fn stop(at: [f64; 3], to: [f64; 3], lens: f64, seconds: f64) -> TourStop3d {
    TourStop3d { position: Vec3::new(at[0], at[1], at[2]), target: Vec3::new(to[0], to[1], to[2]), lens, seconds, ..TourStop3d::default() }
}

fn with_tours() -> Scene {
    let mut s = scene();
    let look = [2.0, 2.0, 1.0];
    s.tours = vec![
        SceneTour {
            name: "Around «A»".into(),
            handle: Handle(0x70),
            stops: vec![
                stop([-6.0, -6.0, 3.0], look, 24.0, 2.0),
                TourStop3d { pause: 0.5, ..stop([9.0, -6.0, 3.0], look, 35.0, 1.5) },
                stop([9.0, 9.0, 5.0], look, 24.0, 2.0),
            ],
            closed: true,
        },
        SceneTour {
            name: "In".into(),
            handle: Handle(0x71),
            stops: vec![stop([0.0, 0.0, 1.6], [0.0, 5.0, 1.6], 20.0, 1.0), stop([0.0, 4.0, 1.6], [0.0, 9.0, 1.6], 20.0, 1.0)],
            closed: false,
        },
        // One stop does not move: it is no animation.
        SceneTour { name: "Still".into(), handle: Handle(0x72), stops: vec![stop([0.0; 3], [1.0, 0.0, 0.0], 20.0, 1.0)], closed: false },
    ];
    s
}

struct File {
    doc: Value,
    bin: Vec<u8>,
}

impl File {
    fn new(glb: &[u8]) -> File {
        let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        File { doc: serde_json::from_slice(&glb[20..20 + n]).unwrap(), bin: glb[28 + n..].to_vec() }
    }
    fn numbers(&self, accessor: &Value) -> Vec<f32> {
        let a = &self.doc["accessors"][accessor.as_u64().unwrap() as usize];
        let v = &self.doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let (at, len) = (v["byteOffset"].as_u64().unwrap() as usize, v["byteLength"].as_u64().unwrap() as usize);
        self.bin[at..at + len].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
    }
}

/// What a quaternion makes of a direction.
fn turned(q: &[f32], v: Vec3) -> Vec3 {
    let u = Vec3::new(q[0].into(), q[1].into(), q[2].into());
    let t = u.cross(v) * 2.0;
    v + t * f64::from(q[3]) + u.cross(t)
}

#[test]
fn every_tour_is_a_camera_that_moves_as_the_tour_does() {
    let s = with_tours();
    let f = File::new(&write_glb(&s, &GlbOptions { name: "House", ..GlbOptions::default() }).unwrap());
    let list = f.doc["animations"].as_array().unwrap();
    assert_eq!(list.iter().map(|a| a["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Around «A»", "In"]);
    for (a, t) in list.iter().zip(&s.tours) {
        let m = t.motion().unwrap();
        let node = &f.doc["nodes"][a["channels"][0]["target"]["node"].as_u64().unwrap() as usize];
        assert!(node["camera"].is_u64() && node.get("matrix").is_none());
        assert_eq!((&a["channels"][0]["target"]["path"], &a["channels"][1]["target"]["path"]), (&"translation".into(), &"rotation".into()));
        let input = &a["samplers"][0]["input"];
        let times = f.numbers(input);
        let (places, turns) = (f.numbers(&a["samplers"][0]["output"]), f.numbers(&a["samplers"][1]["output"]));
        assert_eq!((places.len(), turns.len()), (times.len() * 3, times.len() * 4));
        assert_eq!(times[0], 0.0);
        assert!((f64::from(*times.last().unwrap()) - m.duration()).abs() < 1e-5 && times.windows(2).all(|w| w[0] < w[1]));
        let bounds = &f.doc["accessors"][input.as_u64().unwrap() as usize];
        assert_eq!((bounds["min"][0].as_f64(), bounds["max"][0].as_f64()), (Some(0.0), Some(f64::from(*times.last().unwrap()))));
        let mut last: Option<&[f32]> = None;
        for (i, time) in times.iter().enumerate() {
            let at = m.at(f64::from(*time));
            let (p, q) = (&places[i * 3..i * 3 + 3], &turns[i * 4..i * 4 + 4]);
            assert!((Vec3::new(p[0].into(), p[1].into(), p[2].into()) - at.eye).len() < 1e-5);
            assert!((turned(q, -Vec3::Z) - at.forward()).len() < 1e-5, "it looks along its -Z");
            assert!(turned(q, Vec3::new(1.0, 0.0, 0.0)).z.abs() < 1e-5, "and never leans");
            if let Some(l) = last {
                assert!(l.iter().zip(q).map(|(a, b)| a * b).sum::<f32>() > 0.99, "no turn the long way");
            }
            last = Some(q);
        }
        // The lens changes in the first one only.
        let angles = node["extras"]["bidcad_angles"].as_array().unwrap().len();
        assert_eq!(angles, if t.name == "In" { 1 } else { times.len() });
    }
}

#[test]
fn a_tour_comes_back_with_its_stops() {
    let s = with_tours();
    let bytes = write_glb(&s, &GlbOptions::default()).unwrap();
    for unit in [1.0, 0.001] {
        let got = read_3d(&bytes, "house.glb", None, &ImportOptions { drawing_unit: unit, ..ImportOptions::default() }).unwrap();
        assert!(got.notes.is_empty(), "{:?}", got.notes);
        let tours: Vec<_> = got
            .objects
            .iter()
            .zip(&got.layers)
            .filter_map(|(o, layer)| if let Shape3d::Tour { stops, closed } = &o.shape { Some((o, stops, *closed, layer)) } else { None })
            .collect();
        assert_eq!(tours.len(), 2);
        for ((o, stops, closed, layer), t) in tours.into_iter().zip(&s.tours) {
            assert_eq!((&o.name, closed, layer.as_str()), (&t.name, t.closed, "3D-Cameras"));
            let back = bidcad_scene::tour::placed(stops, &o.placement, unit);
            assert_eq!(back.len(), t.stops.len());
            for (a, b) in back.iter().zip(&t.stops) {
                assert!((a.position - b.position).len() < 1e-6 && (a.target - b.target).len() < 1e-6);
                assert_eq!((a.lens, a.seconds, a.pause, a.flow), (b.lens, b.seconds, b.pause, b.flow));
            }
        }
        // Their cameras are not cameras of the drawing.
        assert_eq!(got.objects.iter().filter(|o| matches!(o.shape, Shape3d::Camera { .. })).count(), s.cameras.len());
    }
}

#[test]
fn hostile_tours_in_a_file_do_no_harm() {
    let good = write_glb(&with_tours(), &GlbOptions::default()).unwrap();
    let n = u32::from_le_bytes(good[12..16].try_into().unwrap()) as usize;
    let text = std::str::from_utf8(&good[20..20 + n]).unwrap();
    for (from, to) in [
        ("\"stops\":[", "\"stops\":[null,7,{\"position\":\"x\"},{\"position\":[1e308,0,0]},"),
        ("\"closed\":true", "\"closed\":[1]"),
        ("\"bidcad_tour\":{", "\"bidcad_tour\":{\"stops\":5,\"x\":{"),
    ] {
        let mut json = text.replacen(from, to, 1);
        if to.ends_with("\"x\":{") {
            json = json.replacen("]}},", "]}}},", 1);
        }
        let mut b = json.into_bytes();
        b.resize(b.len().next_multiple_of(4), b' ');
        let mut file = good[..12].to_vec();
        file.extend((b.len() as u32).to_le_bytes());
        file.extend(b"JSON");
        file.extend(&b);
        file.extend(&good[20 + n..]);
        let size = (file.len() as u32).to_le_bytes();
        file[8..12].copy_from_slice(&size);
        let _ = read_3d(&file, "house.glb", None, &ImportOptions::default());
    }
    // A tour whose numbers are no numbers is not written.
    let mut s = with_tours();
    s.tours[0].stops[1].position = Vec3::new(f64::NAN, 0.0, 0.0);
    s.tours[1].stops.clear();
    let f = File::new(&write_glb(&s, &GlbOptions::default()).unwrap());
    assert_eq!(f.doc["animations"].as_array().unwrap().len(), 1);
}

#[test]
fn the_blender_package_says_how_to_play_them() {
    let files = write_blender(&with_tours(), &BlenderOptions { name: "Tours", ..BlenderOptions::default() }).unwrap();
    let script = std::str::from_utf8(&files[1].1).unwrap();
    assert!(script.contains("CAMERA TOURS") && script.contains("--tour"));
    if let Some(dir) = std::env::var_os("BIDCAD_BLENDER_OUT") {
        for (name, bytes) in files {
            std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
        }
    }
}
