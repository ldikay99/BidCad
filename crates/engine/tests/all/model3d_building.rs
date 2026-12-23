//! Building objects, levels, materials, lights, cameras, the general edit commands, schedules,
//! files and the 3D view.

use bidcad_doc::{OpeningKind, Shape3d};
use bidcad_geom::Vec3;
use serde_json::{Value, json};

use super::model3d::{Rig, at, close, near, text};

fn openings(r: &Rig, h: &str) -> Vec<bidcad_doc::Opening3d> {
    if let Shape3d::Wall { openings, .. } = r.model(h).shape { openings } else { panic!("no wall") }
}

/// The direction a camera looks in.
fn looks(m: &bidcad_doc::Model3d) -> Vec3 {
    m.placement.apply(Vec3::new(0.0, 0.0, -1.0)) - m.origin()
}

/// A room of 4 by 3 metres, its walls drawn along their inner faces.
fn room(r: &mut Rig) -> String {
    r.make("wall", json!({ "points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "close": true, "thickness": 100, "height": 2700, "side": "left" }))
}

#[test]
fn a_wall_by_prompts_and_typed() {
    let mut r = Rig::new();
    r.answer("wall", &[text("Thickness"), text("150"), at(0.0, 0.0), at(5000.0, 0.0), at(5000.0, 4000.0), bidcad_engine::Input::Enter]);
    let m = r.last();
    let Shape3d::Wall { path, thickness, height, closed, .. } = &m.shape else { panic!("{:?}", r.0.log) };
    assert_eq!((path.len(), *thickness, *closed), (3, 150.0, false));
    assert!(*height > 2000.0);
    assert_eq!(m.category, bidcad_doc::Category3d::Wall);
    // The thickness is remembered; Close joins the ends.
    r.line("polysolid 0,0 100,0 100,100 c");
    let Shape3d::Wall { thickness, closed, .. } = r.last().shape else { panic!("{:?}", r.0.log) };
    assert_eq!((thickness, closed), (150.0, true));
    // Along what is drawn already.
    let l = r.make("line", json!({ "points": [[0, 9000], [3000, 9000]] }));
    let h = r.make("wall", json!({ "handles": [l], "thickness": 200, "side": "center" }));
    let (lo, hi) = r.box_of(&h);
    close(lo.y, 8900.0);
    close(hi.y, 9100.0);
}

#[test]
fn doors_and_windows_go_into_the_wall_under_the_point() {
    let mut r = Rig::new();
    let w = room(&mut r);
    let v = r.run("door", json!({ "at": [2000, 30], "width": 900, "height": 2100, "toward": [2000, 500] }));
    assert_eq!((v["wall"].as_str(), v["index"].as_u64()), (Some(w.as_str()), Some(0)));
    close(openings(&r, &w)[0].offset, 1550.0);
    r.run("window", json!({ "at": [4000, 1500], "width": 1200, "height": 1200, "sill": 900 }));
    let o = &openings(&r, &w)[1];
    assert_eq!((o.kind, o.sill), (OpeningKind::Window, 900.0));
    close(o.offset, 4000.0 + 900.0);
    // Two in the same place, over the corner and above the top are explained.
    assert!(r.refused("door", json!({ "at": [2300, 0] })).contains("overlap"));
    let e = r.refused("window", json!({ "at": [2000, 3000], "sill": 2000, "height": 1200 }));
    assert!(e.contains("high") || e.contains("height") || e.contains("top"), "{e}");
    // Move, change, flip, remove.
    r.run("opening.edit", json!({ "at": [2000, 0], "to": [1000, 0], "width": 800, "flipSwing": true }));
    let o = openings(&r, &w)[0].clone();
    close(o.offset + o.width / 2.0, 1000.0);
    close(o.width, 800.0);
    let v = r.run("opening.list", json!({}));
    assert_eq!(v["openings"].as_array().map(Vec::len), Some(2), "{v}");
    r.run("opening.remove", json!({ "at": [1000, 0] }));
    assert_eq!(openings(&r, &w).len(), 1);
    r.0.undo().unwrap();
    assert_eq!(openings(&r, &w).len(), 2);
    // Prompts and typed.
    r.0.start("window").unwrap();
    r.0.input(at(500.0, 3000.0)).unwrap();
    r.0.cancel();
    assert_eq!(openings(&r, &w).len(), 3, "{:?}", r.0.log);
    r.line("door 0,1500 100,1500");
    r.0.cancel();
    assert_eq!(openings(&r, &w).len(), 4, "{:?}", r.0.log);
}

#[test]
fn floors_ceilings_and_roofs_from_a_point_in_the_room() {
    let mut r = Rig::new();
    room(&mut r);
    let f = r.make("floor", json!({ "at": [2000, 1500], "thickness": 200, "name": "Bedroom" }));
    let (lo, hi) = r.box_of(&f);
    close(hi.z, 0.0);
    close(lo.z, -200.0);
    close((hi - lo).x, 4000.0);
    let c = r.make("ceiling", json!({ "at": [2000, 1500], "height": 2700 }));
    close(r.box_of(&c).0.z, 2700.0);
    for kind in ["flat", "shed", "gable", "hip"] {
        let h = r.make("roof", json!({ "outline": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "kind": kind, "angle": 30, "overhang": 300 }));
        assert!(matches!(r.model(&h).shape, Shape3d::Roof { .. }));
    }
    r.answer("floor", &[at(2000.0, 1500.0), text("120")]);
    let Shape3d::Slab { thickness, .. } = r.last().shape else { panic!("{:?}", r.0.log) };
    close(thickness, 120.0);
}

#[test]
fn structure_and_services() {
    let mut r = Rig::new();
    for (id, p, ty) in [
        ("stair", json!({ "at": [0, 0], "width": 1000, "height": 2800 }), "stair"),
        ("stair", json!({ "at": [0, 0], "width": 1000, "height": 2800, "kind": "spiral" }), "stair"),
        ("railing", json!({ "points": [[0, 0], [2000, 0]] }), "railing"),
        ("column", json!({ "at": [0, 0], "width": 300, "height": 3000 }), "structure"),
        ("column", json!({ "at": [0, 0], "diameter": 300, "height": 3000 }), "structure"),
        ("beam", json!({ "from": [0, 0, 2700], "to": [4000, 0, 2700], "width": 200, "height": 400 }), "structure"),
        ("footing", json!({ "points": [[0, 0], [4000, 0]], "width": 600, "height": 300 }), "foundation"),
        ("pipe", json!({ "points": [[0, 0, 0], [1000, 0, 0], [1000, 0, 2000]], "diameter": 50 }), "coldWater"),
        ("duct", json!({ "points": [[0, 0, 2500], [3000, 0, 2500]], "width": 400, "height": 200 }), "supplyAir"),
        ("cable", json!({ "points": [[0, 0, 300], [3000, 0, 300]] }), "electrical"),
    ] {
        let h = r.make(id, p.clone());
        let c = serde_json::to_value(r.model(&h).category).unwrap();
        assert!(c.as_str().unwrap().eq_ignore_ascii_case(ty) || id == "cable" || id == "footing", "{id}: {c}");
        let (lo, hi) = r.box_of(&h);
        assert!(lo.is_finite() && (hi - lo).len() > 100.0, "{id} {p}: {lo:?} {hi:?}");
    }
    let v = r.run("model3d.schedule", json!({ "kind": "services" }));
    assert_eq!(v["rows"].as_array().unwrap().len(), 3, "{v}");
    // A riser typed as a height while drawing.
    r.line("pipe 0,0 1000,0 elevation 2000");
    r.line("2000,0");
    r.line("");
    let Shape3d::Run { path, .. } = r.last().shape else { panic!("{:?}", r.0.log) };
    // From the usual 2400 down to 2000, straight down where it was asked.
    assert_eq!((path.len(), path[2].x, path[3].z), (4, 1000.0, -400.0), "{path:?} {:?}", r.0.log);
}

#[test]
fn components_stand_against_the_wall() {
    let mut r = Rig::new();
    let all = r.run("model3d.components", json!({}));
    let list = all["components"].as_array().unwrap();
    assert!(list.len() > 20 && !all["groups"].as_array().unwrap().is_empty());
    let id = list[0]["id"].as_str().unwrap().to_string();
    let w = r.make("wall", json!({ "points": [[0, 0], [4000, 0]], "thickness": 100, "side": "center" }));
    let h = r.make("component", json!({ "id": id, "at": [2000, 300], "wall": w }));
    let (lo, _) = r.box_of(&h);
    close(lo.y, 50.0);
    // Free in the room, turned, as its catalogue says.
    let h = r.make("component", json!({ "id": id, "at": [2000, 2000], "rotation": 180 }));
    assert_eq!(r.run("model3d.list", json!({ "limit": 1 }))["limited"], json!(true));
    assert!(matches!(r.model(&h).shape, Shape3d::Component { .. }));
    let e = r.refused("component", json!({ "id": format!("{id}x"), "at": [0, 0] }));
    assert!(e.contains(&id), "suggests the near one: {e}");
}

#[test]
fn levels_carry_what_is_drawn() {
    let mut r = Rig::new();
    r.run("level.new", json!({ "name": "Ground", "height": 2700 }));
    r.run("level.new", json!({ "name": "Upper", "elevation": 3000, "height": 2600 }));
    let h = r.make("wall", json!({ "points": [[0, 0], [1000, 0]] }));
    let (lo, hi) = r.box_of(&h);
    assert_eq!((lo.z, hi.z), (3000.0, 5600.0));
    r.line("level Ground");
    let g = r.make("box", json!({ "at": [0, 0], "size": [1, 1, 1] }));
    close(r.box_of(&g).0.z, 0.0);
    let v = r.run("level.edit", json!({ "name": "upper", "elevation": 3200, "moveObjects": true }));
    assert_eq!(v["moved"], json!(1));
    close(r.box_of(&h).0.z, 3200.0);
    close(r.box_of(&g).0.z, 0.0);
    assert!(r.refused("level.new", json!({ "name": "ground" })).contains("already"));
    r.run("level.delete", json!({ "name": "Ground" }));
    assert_eq!(r.run("level", json!({}))["current"], json!(""));
}

#[test]
fn cameras_lights_and_the_sun() {
    let mut r = Rig::new();
    let c = r.make("camera", json!({ "from": [0, 0, 1600], "to": [0, 3000, 1600], "lens": 18 }));
    let m = r.model(&c);
    let Shape3d::Camera { fov, .. } = m.shape else { panic!() };
    close(fov, std::f64::consts::FRAC_PI_2);
    near(looks(&m), (0.0, 1.0, 0.0));
    assert_eq!(r.0.doc().unwrap().scene3d.camera, c);
    r.run("camera.edit", json!({ "handle": c, "to": [3000, 0, 1600] }));
    near(looks(&r.model(&c)), (1.0, 0.0, 0.0));
    for kind in ["point", "spot", "area"] {
        r.make("light", json!({ "kind": kind, "at": [0, 0, 2400], "power": 100 }));
    }
    r.answer("camera", &[at(0.0, 0.0), at(1000.0, 0.0), text("35"), bidcad_engine::Input::Enter]);
    assert_eq!(r.models().iter().filter(|(_, m)| matches!(m.shape, Shape3d::Camera { .. })).count(), 2, "{:?}", r.0.log);
    let v = r.run("sun", json!({ "date": "2024-06-20", "time": "12:00", "latitude": 51.5, "longitude": 0 }));
    assert!((v["altitude"].as_f64().unwrap() - 61.9).abs() < 0.3, "{v}");
    let v = r.run("sun", json!({ "date": "2024-06-20", "time": "00:00", "latitude": 51.5, "longitude": 0 }));
    // Night is the sun below the horizon, not a sun switched off (that is a grey day).
    assert!(v["on"] == json!(true) && v["altitude"].as_f64().unwrap() < -10.0 && v["message"].as_str().unwrap().contains("horizon"), "{v}");
    let v = r.run("sun", json!({ "altitude": -4 }));
    assert_eq!(v["on"], json!(true));
    r.run("scene.settings", json!({ "width": 800, "height": 600, "camera": c }));
    assert_eq!(r.0.doc().unwrap().scene3d.width, 800);
    r.0.undo().unwrap();
    assert_ne!(r.0.doc().unwrap().scene3d.width, 800);
}

#[test]
fn many_objects_at_once_with_the_problems_named() {
    let mut r = Rig::new();
    let v = r.run(
        "model3d.add",
        json!({ "objects": [
            { "name": "Slab", "category": "floor", "shape": { "type": "slab", "profile": { "outer": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]] }, "thickness": 200 } },
            { "command": "wall", "params": { "points": [[0, 0], [4000, 0]], "thickness": 100, "height": 2700 } },
            { "command": "door", "params": { "wall": "#1", "offset": 500 } },
            { "shape": { "type": "sphere", "radius": -4 }, "at": [0, 0] },
            { "shape": { "type": "sphera", "radius": 4 } },
            { "command": "erase", "params": {} },
            { "shape": { "type": "box", "size": [100, 100, 100] }, "at": [500, 500], "rotation": 90, "layer": "Boxes" },
        ] }),
    );
    assert_eq!(v["added"], json!(4), "{v}");
    assert_eq!(r.models().len(), 3);
    let p = v["problems"].as_array().unwrap();
    assert_eq!(p.iter().map(|p| p["index"].as_u64().unwrap()).collect::<Vec<_>>(), [3, 4, 5]);
    assert_eq!(p[0]["path"], json!("shape.radius"));
    assert_eq!(openings(&r, v["handles"][1].as_str().unwrap()).len(), 1);
    let b = v["handles"][6].as_str().unwrap().to_string();
    let e = r.0.doc().unwrap().model.iter().find(|e| e.handle.hex() == b).unwrap().clone();
    assert_eq!(e.common.layer, "Boxes");
    near(r.box_of(&b).0, (400.0, 500.0, 0.0));
    // One step.
    r.0.undo().unwrap();
    assert!(r.models().is_empty());
    let v = r.run("model3d.add", json!({ "objects": [{ "shape": { "type": "box", "size": [1, 1, 1] } }, {}], "allOrNone": true }));
    assert_eq!((v["added"].clone(), r.models().len()), (json!(0), 0));
}

#[test]
fn patches_change_only_what_they_name() {
    let mut r = Rig::new();
    let h = r.make("wall", json!({ "points": [[0, 0], [4000, 0]], "thickness": 100, "height": 2700, "name": "North" }));
    r.run("door", json!({ "wall": h, "offset": 500 }));
    r.run("model3d.set", json!({ "handle": h, "patch": { "shape": { "height": 3000 }, "elevation": 100, "info": { "fire": "60" } } }));
    let m = r.model(&h);
    let Shape3d::Wall { height, thickness, openings, .. } = &m.shape else { panic!() };
    assert_eq!((*height, *thickness, openings.len(), m.name.as_str(), m.origin().z), (3000.0, 100.0, 1, "North", 100.0));
    let e = r.refused("model3d.set", json!({ "handle": h, "patch": { "shape": { "height": 0 } } }));
    assert!(e.contains("height"), "{e}");
    let e = r.refused("model3d.set", json!({ "handle": h, "patch": { "shape": { "hieght": 5 } } }));
    assert!(e.contains("hieght"), "{e}");
    // Another kind of shape takes its place whole.
    r.run("model3d.set", json!({ "handle": h, "patch": { "shape": { "type": "sphere", "radius": 5 } } }));
    assert!(matches!(r.model(&h).shape, Shape3d::Sphere { .. }));
    let v = r.run("model3d.get", json!({ "handles": [h] }));
    assert_eq!(v["objects"][0]["shape"], json!({ "type": "sphere", "radius": 5.0 }));
    // What get returns, add takes.
    let o = v["objects"][0].clone();
    let keep: Value = json!({ "name": o["name"], "category": o["category"], "shape": o["shape"], "placement": o["placement"] });
    assert_eq!(r.run("model3d.add", json!({ "objects": [keep] }))["added"], json!(1));
}

#[test]
fn materials_are_made_used_renamed_and_removed() {
    let mut r = Rig::new();
    let h = r.make("box", json!({ "at": [0, 0], "size": [1, 1, 1] }));
    r.run("material.new", json!({ "name": "Oak", "color": "#b58a55", "roughness": 0.6 }));
    r.run("material.assign", json!({ "handles": [h], "material": "oak" }));
    r.run("material.assign", json!({ "handles": [h], "material": "Oak", "part": "legs" }));
    r.run("material.edit", json!({ "name": "Oak", "rename": "Light oak" }));
    let m = r.model(&h);
    assert_eq!((m.material.as_str(), m.parts["legs"].as_str()), ("Light oak", "Light oak"));
    let v = r.run("model3d.materials", json!({ "search": "oak" }));
    assert!(v["materials"].as_array().unwrap().iter().any(|m| m["name"] == json!("Light oak") && m["inDrawing"] == json!(true)));
    r.run("material.delete", json!({ "name": "Light oak" }));
    assert_eq!(r.model(&h).material, "");
    r.line("material.new Steel");
    r.0.cancel();
}

#[test]
fn schedules_as_rows_and_as_a_table() {
    let mut r = Rig::new();
    room(&mut r);
    r.run("door", json!({ "at": [1000, 0], "width": 900, "height": 2100, "mark": "D1" }));
    r.run("door", json!({ "at": [3000, 0], "width": 900, "height": 2100, "mark": "D1" }));
    r.run("window", json!({ "at": [2000, 3000], "width": 1500, "height": 1200 }));
    r.run("floor", json!({ "at": [2000, 1500], "name": "Living" }));
    let v = r.run("model3d.schedule", json!({ "kind": "doors" }));
    assert_eq!(v["rows"], json!([["D1", "Single door", 900.0, 2100.0, 2]]));
    let v = r.run("model3d.schedule", json!({ "kind": "rooms" }));
    assert_eq!((v["rows"][0][0].clone(), v["rows"][0][2].clone()), (json!("Living"), json!(12.0)), "{v}");
    let before = r.0.doc().unwrap().model.len();
    let v = r.run("model3d.schedule", json!({ "insert": [10000, 0] }));
    assert_eq!(r.0.doc().unwrap().model.len(), before + v["tables"].as_array().unwrap().len());
    assert!(v["tables"].as_array().unwrap().len() >= 3, "{v}");
    r.0.undo().unwrap();
    assert_eq!(r.0.doc().unwrap().model.len(), before);
    r.answer("model3d.schedule", &[text("Windows"), at(0.0, -5000.0)]);
    assert_eq!(r.0.doc().unwrap().model.len(), before + 1, "{:?}", r.0.log);
}

const TETRA: &str = "solid s\nfacet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 0 100 0\nvertex 100 0 0\nendloop\nendfacet\nfacet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 100 0 0\nvertex 0 0 100\nendloop\nendfacet\nfacet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 0 0 100\nvertex 0 100 0\nendloop\nendfacet\nfacet normal 0 0 0\nouter loop\nvertex 100 0 0\nvertex 0 100 0\nvertex 0 0 100\nendloop\nendfacet\nendsolid s\n";

#[test]
fn files_come_in_and_go_out() {
    let mut r = Rig::new();
    r.0.vfs.put("part.stl", TETRA.as_bytes().to_vec()).unwrap();
    let h = r.make("import3d", json!({ "path": "part.stl", "at": [1000, 1000, 50], "name": "part.stl" }));
    let (lo, hi) = r.box_of(&h);
    near(lo, (950.0, 950.0, 50.0));
    near(hi, (1050.0, 1050.0, 150.0));
    // In inches, flipped to another up axis.
    let h = r.make("import3d", json!({ "path": "part.stl", "unit": "in", "up": "y" }));
    close((r.box_of(&h).1 - r.box_of(&h).0).z, 2540.0);
    r.answer("import3d", &[text("part.stl"), at(0.0, 0.0)]);
    assert_eq!(r.models().len(), 3, "{:?}", r.0.log);
    for f in ["glb", "blender", "obj", "stl"] {
        let v = r.run("export3d", json!({ "format": f }));
        let files = v["files"].as_array().unwrap();
        assert!(!files.is_empty() && files.iter().all(|f| f["data"].is_string()), "{f}: {v}");
        assert!(f != "blender" || files.len() > 1, "the package has a script beside the model");
    }
    let mut empty = Rig::new();
    assert!(empty.refused("export3d", json!({ "format": "glb" })).contains("nothing to export"));
}

#[test]
fn the_view_says_what_to_show() {
    let mut r = Rig::new();
    r.make("box", json!({ "at": [0, 0], "size": [2000, 2000, 2000] }));
    let v = r.run("view3d", json!({ "on": true }));
    assert_eq!((v["on"].clone(), v["revision"].clone(), v["style"].clone()), (json!(true), json!(1), json!("shaded")));
    near(serde_json::from_value(v["target"].clone()).unwrap(), (1.0, 1.0, 1.0));
    let steps = r.0.state().unwrap().undo.len();
    r.line("3dorbit 90 0");
    r.run("view3d.style", json!({ "style": "hidden line" }));
    let v = r.run("view3d.standard", json!({ "view": "front" }));
    assert_eq!((v["azimuth"].clone(), v["style"].clone()), (json!(0.0), json!("hiddenLine")));
    // From the front the eye stands south.
    assert!(v["eye"]["y"].as_f64().unwrap() < -1.0, "{v}");
    let v = r.run("view3d.camera", json!({ "eye": [0, -5000, 1600], "target": [0, 0, 1600] }));
    close(v["distance"].as_f64().unwrap(), 5.0);
    let same = r.run("view3d.camera", json!({ "eye": [0, -5000, 1600], "target": [0, 0, 1600] }));
    assert_eq!(same["revision"], v["revision"], "nothing changed");
    assert_eq!(r.0.state().unwrap().undo.len(), steps, "looking is not an edit");
    let c = r.make("view3d.tocamera", json!({ "name": "South" }));
    near(r.model(&c).origin(), (0.0, -5000.0, 1600.0));
    r.run("view3d.standard", json!({ "view": "top" }));
    let v = r.run("view3d.fromcamera", json!({ "name": "south" }));
    near(serde_json::from_value(v["eye"].clone()).unwrap(), (0.0, -5.0, 1.6));
    r.line("view3d.standard sw");
    r.0.cancel();
}

#[test]
fn the_3d_view_has_four_modes_that_keep_their_style() {
    let mut r = Rig::new();
    r.make("box", json!({ "at": [0, 0], "size": [2000, 2000, 2000] }));
    let steps = r.0.state().unwrap().undo.len();
    let is = |v: &serde_json::Value, mode: &str, style: &str, on: bool| {
        assert_eq!((v["mode"].clone(), v["style"].clone(), v["on"].clone()), (json!(mode), json!(style), json!(on)), "{v}");
    };
    // What a host remembers is set without a 3D view, which then still starts with everything in view.
    is(&r.run("view3d.mode", json!({ "mode": "solid", "show": false })), "solid", "flat", false);
    let v = r.run("view3d", json!({ "on": true }));
    is(&v, "solid", "flat", true);
    near(serde_json::from_value(v["target"].clone()).unwrap(), (1.0, 1.0, 1.0));
    // A style brings its mode, and every mode comes back as it was left.
    is(&r.run("view3d.style", json!({ "style": "shadedEdges" })), "materials", "shadedEdges", true);
    is(&r.run("view3d.mode", json!({ "mode": "wireframe", "hiddenLines": "gone" })), "wireframe", "visibleLines", true);
    is(&r.run("view3d.mode", json!({ "mode": "rendered" })), "rendered", "shaded", true);
    is(&r.run("view3d.mode", json!({ "mode": "materials" })), "materials", "shadedEdges", true);
    is(&r.run("view3d.mode", json!({ "mode": "Wireframe" })), "wireframe", "visibleLines", true);
    is(&r.run("view3d.mode", json!({ "hiddenLines": "faint" })), "wireframe", "wireframe", true);
    is(&r.run("view3d.mode", json!({ "style": "xRay" })), "solid", "xRay", true);
    // It is the workspace's, not a drawing's, and no edit.
    assert_eq!(r.0.state().unwrap().undo.len(), steps, "looking is not an edit");
    for bad in
        [json!({}), json!({ "mode": "fast" }), json!({ "mode": 3 }), json!({ "mode": "solid", "style": "white" }), json!({ "hiddenLines": "dashed" })]
    {
        r.refused("view3d.mode", bad);
    }
    is(&r.run("view3d.get", json!({})), "solid", "xRay", true);
}

#[test]
fn the_plan_and_the_3d_view_side_by_side() {
    let mut r = Rig::new();
    r.make("box", json!({ "at": [0, 0], "size": [2000, 2000, 2000] }));
    let steps = r.0.state().unwrap().undo.len();
    let is = |v: &serde_json::Value, on: bool, split: bool| assert_eq!((v["on"].clone(), v["split"].clone()), (json!(on), json!(split)), "{v}");
    // How they share the canvas can be said before anything is split.
    let v = r.run("view3d.split", json!({ "ratio": 0.3, "swap": true, "direction": "rows" }));
    is(&v, false, false);
    assert_eq!(
        (v["ratio"].clone(), v["swap"].clone(), v["direction"].clone(), v["active"].clone()),
        (json!(0.3), json!(true), json!("rows"), json!("plan"))
    );
    // The first time everything shows, as with the 3D view alone.
    let v = r.run("view3d.split", json!({}));
    is(&v, true, true);
    assert_eq!((v["ratio"].clone(), v["swap"].clone()), (json!(0.3), json!(true)));
    near(serde_json::from_value(v["target"].clone()).unwrap(), (1.0, 1.0, 1.0));
    // Other commands of the 3D view leave it as it is; so does a change of the shares.
    is(&r.run("view3d.standard", json!({ "view": "front" })), true, true);
    is(&r.run("view3d.split", json!({ "ratio": 5e-3, "active": "model" })), true, true);
    assert_eq!(r.0.split_view.ratio, 0.1, "never nothing");
    assert_eq!(r.0.split_view.active, "model");
    // 2D or 3D alone, or the same command again, end it.
    is(&r.run("view3d", json!({ "on": true })), true, false);
    is(&r.run("view3d.split", json!({ "on": true })), true, true);
    is(&r.run("view3d", json!({ "on": false })), false, false);
    is(&r.run("view3d.split", json!({ "on": false })), false, false);
    is(&r.run("view3d.split", json!({})), true, true);
    is(&r.run("view3d.split", json!({})), false, false);
    for bad in [json!({ "ratio": 2 }), json!({ "direction": "diagonal" }), json!({ "active": 3 }), json!({ "on": "maybe" })] {
        r.refused("view3d.split", bad);
    }
    assert_eq!(r.0.state().unwrap().undo.len(), steps, "looking is not an edit");
    // In the middle of a command.
    r.line("line 0,0 'view3d.split y");
    assert!(r.0.state().unwrap().view3d.split && r.0.prompting());
    r.line("100,100");
    r.0.cancel();
    assert_eq!(r.0.state().unwrap().undo.len(), steps + 1, "{:?}", r.0.log);
}

#[test]
fn the_scene_report_counts_and_names_problems() {
    let mut r = Rig::new();
    let h = r.make("box", json!({ "at": [0, 0], "size": [1, 1, 1] }));
    r.run("model3d.set", json!({ "handle": h, "patch": { "material": "Not there" } }));
    let v = r.run("model3d.scene", json!({}));
    assert_eq!(v["count"], json!(1));
    assert!(v["problems"].as_array().unwrap().iter().any(|p| p["handle"] == json!(h) && p["path"] == json!("material")), "{v}");
    let v = r.run("model3d.list", json!({ "category": "wall", "name": "x" }));
    assert_eq!(v["count"], json!(0));
}
