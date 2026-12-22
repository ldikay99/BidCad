//! What needs the triangles of 3D objects: exact volumes of combined solids, results that would
//! be empty, clashes, files with something in them. They wait for `bidcad_scene::evaluate`.

use bidcad_doc::{EntityKind, Shape3d};
use serde_json::json;

use super::model3d::{Rig, close};

#[test]
fn combined_solids_have_exact_volumes() {
    let mut r = Rig::new();
    let mut b = |x: f64| r.make("box", json!({ "at": [x, 0], "size": [10, 10, 10] }));
    let (a, c) = (b(0.0), b(5.0));
    r.run("union", json!({ "handles": [a, c] }));
    assert!((r.volume(&a) - 1500.0).abs() < 1e-3);
    r.0.undo().unwrap();
    r.run("subtract", json!({ "from": [a], "remove": [c] }));
    assert!((r.volume(&a) - 500.0).abs() < 1e-3);
    let (lo, hi) = r.box_of(&a);
    assert!((hi.x - 5.0).abs() < 1e-4 && lo.x.abs() < 1e-4);
    r.0.undo().unwrap();
    r.run("intersect", json!({ "handles": [a, c] }));
    assert!((r.volume(&a) - 500.0).abs() < 1e-3);
}

#[test]
fn a_result_with_nothing_left_is_refused() {
    let mut r = Rig::new();
    let mut b = |x: f64| r.make("box", json!({ "at": [x, 0], "size": [10, 10, 10] }));
    let (a, c) = (b(0.0), b(50.0));
    assert!(r.refused("intersect", json!({ "handles": [a, c] })).contains("Nothing would be left"));
}

#[test]
fn exported_files_have_the_objects_and_come_back() {
    let mut r = Rig::new();
    let a = r.make("box", json!({ "at": [0, 0], "size": [1000, 2000, 3000], "name": "Crate" }));
    r.make("wall", json!({ "points": [[5000, 0], [9000, 0]], "thickness": 100, "height": 2700 }));
    for f in ["glb", "obj", "stl"] {
        let v = r.run("export3d", json!({ "format": f, "handles": [a] }));
        let mut other = Rig::new();
        let file = &v["files"][0];
        let got = other.run("import3d", json!({ "data": file["data"], "name": file["name"] }));
        let h = got["handles"][0].as_str().unwrap().to_string();
        let (lo, hi) = other.box_of(&h);
        close(((hi - lo).z).round(), 3000.0);
        close(((hi - lo).x).round(), 1000.0);
    }
}

#[test]
fn saved_drawings_carry_the_triangles() {
    let mut r = Rig::new();
    r.make("sphere", json!({ "at": [0, 0, 0], "radius": 100 }));
    let d = r.0.doc().unwrap();
    let with = bidcad_io::write_with_meshes(d, "a.dxf", &bidcad_io::SaveOptions::default(), Some(&|m| bidcad_scene::evaluate(d, m).ok())).unwrap();
    let without = bidcad_io::write(d, "a.dxf").unwrap();
    // The box that stands in without the evaluator has 8 corners; the ball has its own.
    let corners = |bytes: &[u8]| {
        let text = String::from_utf8_lossy(bytes);
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let start = lines.iter().position(|l| *l == "AcDbSubDMesh").unwrap();
        let at = lines[start..].iter().position(|l| *l == "92").unwrap();
        lines[start + at + 1].parse::<usize>().unwrap()
    };
    let ball = d.model.iter().find_map(|e| match &e.kind {
        EntityKind::Model3d(m) => bidcad_scene::evaluate(d, m).ok(),
        _ => None,
    });
    let ball = ball.unwrap();
    assert!(ball.points.len() > 100, "{} points", ball.points.len());
    assert_eq!((corners(&with), corners(&without)), (ball.points.len(), 8));
    let back = bidcad_io::read(&with, "a.dxf").unwrap();
    assert!(back.model.iter().any(|e| matches!(&e.kind, EntityKind::Model3d(m) if matches!(m.shape, Shape3d::Sphere { .. }))));
}

#[test]
fn a_snapshot_is_small_and_reads_back_the_same() {
    use bidcad_engine::cmd::file::{SaveAs, drawing_bytes, snapshot_bytes};
    super::change_tracking::io();
    let mut r = Rig::new();
    r.make("sphere", json!({ "at": [0, 0, 0], "radius": 100 }));
    r.make("wall", json!({ "points": [[5000, 0], [9000, 0]], "thickness": 100, "height": 2700 }));
    let saved = drawing_bytes(&r.0, "a.dxf", &SaveAs::default()).unwrap();
    let snap = snapshot_bytes(&r.0, "a.dxf").unwrap();
    assert!(snap.len() < saved.len(), "{} {}", snap.len(), saved.len());
    let models = |bytes: &[u8]| {
        let d = bidcad_io::read(bytes, "a.dxf").unwrap();
        d.model.iter().filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some((e.handle, m.clone())) } else { None }).collect::<Vec<_>>()
    };
    let want: Vec<_> = r.models().into_iter().collect();
    assert_eq!(models(&snap).len(), want.len());
    assert_eq!(format!("{:?}", models(&snap)), format!("{:?}", models(&saved)));
}
