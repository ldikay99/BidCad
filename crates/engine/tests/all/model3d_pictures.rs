//! What comes out of a model: drawings, sheets, pictures; and how large 3D objects are in the plan.

use bidcad_doc::{EntityKind, Model3d, Shape3d, Space};
use bidcad_engine::Input;
use bidcad_engine::cmd::{Render3d, Rendered3d, Shot, set_render3d};
use bidcad_geom::{Bounds2, Vec2, Vec3};
use serde_json::{Value, json};

use crate::model3d::{Rig, close};

/// The room of the guide.
fn room() -> Rig {
    let mut r = Rig::new();
    let doc: Value = serde_json::from_str(include_str!("../../src/cmd/model3d/document/examples/room.json")).unwrap();
    r.run("model3d.apply", json!({ "document": doc }));
    r
}

fn on_layer(r: &Rig, layer: &str) -> usize {
    r.0.doc().unwrap().model.iter().filter(|e| e.common.layer == layer).count()
}

/// Size of the lines of a view, without its title.
fn size(r: &Rig, group: &str) -> (f64, f64) {
    let d = r.0.doc().unwrap();
    let g = d
        .groups
        .iter()
        .find(|g| g.name == group)
        .unwrap_or_else(|| panic!("no group {group}: {:?}", d.groups.iter().map(|g| &g.name).collect::<Vec<_>>()));
    let b = Bounds2::from_points(g.members.iter().filter_map(|h| d.entity(*h)).flat_map(|e| match &e.kind {
        EntityKind::Line(l) => vec![l.a.xy(), l.b.xy()],
        _ => Vec::new(),
    }));
    (b.width(), b.height())
}

#[test]
fn a_model_becomes_plans_elevations_and_sections() {
    let mut r = room();
    let before = r.0.doc().unwrap().model.len();
    let v = r.run(
        "model3d.views",
        json!({ "views": ["plan", "ceiling", "elevations", "section", "axonometric"], "line": [[2500, -1000], [2500, 6000]], "side": [6000, 0] }),
    );
    assert_eq!(v["views"].as_array().unwrap().len(), 8, "{v:#}");
    assert_eq!(v["problems"], json!([]), "{v:#}");
    // The walls are 5 by 4 m to their middles, 0.15 thick, and 2.7 high with a flat roof on top.
    let (w, h) = size(&r, "3D-VIEW-PLAN-GROUND-FLOOR");
    assert!((w - 5150.0).abs() < 60.0 && (h - 4150.0).abs() < 60.0, "{w} {h}");
    let (w, h) = size(&r, "3D-VIEW-ELEVATION-SOUTH");
    assert!((w - 5150.0).abs() < 60.0 && (2700.0..3300.0).contains(&h), "{w} {h}");
    let (w, h) = size(&r, "3D-VIEW-SECTION-A");
    assert!((w - 4150.0).abs() < 60.0 && h >= 2700.0, "{w} {h}");
    assert!(on_layer(&r, "3D-View-Cut") > 8 && on_layer(&r, "3D-View-Fill") > 0 && on_layer(&r, "3D-View-Titles") == 8);
    // The drawings stand clear of the model and of each other.
    let boxes: Vec<Bounds2> = v["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let p = |i: usize| Vec2::new(v["box"][i][0].as_f64().unwrap(), v["box"][i][1].as_f64().unwrap());
            Bounds2::new(p(0), p(1))
        })
        .collect();
    for (i, a) in boxes.iter().enumerate() {
        assert!(a.min.x > 5000.0);
        assert!(boxes.iter().skip(i + 1).all(|b| !a.intersects(b)), "{i}: {boxes:?}");
    }
    // One step back takes all of it away.
    r.0.undo().unwrap();
    assert_eq!(r.0.doc().unwrap().model.len(), before);
    assert!(r.0.doc().unwrap().groups.is_empty());
    r.0.redo().unwrap();
    let after = r.0.doc().unwrap().model.len();
    // Drawn again: in the same place, and the old one is gone.
    let again = r.run("model3d.views", json!({ "views": "plan" }));
    assert_eq!(again["views"][0]["at"], v["views"][0]["at"]);
    assert_eq!(r.0.doc().unwrap().model.len(), after);
    let kept = r.run("model3d.views", json!({ "views": "plan", "keep": true }));
    assert_eq!(kept["views"][0]["group"], "3D-VIEW-PLAN-GROUND-FLOOR-2");
    assert!(r.0.doc().unwrap().model.len() > after);
    // A ceiling plan is not mirrored: the lamp is where it is in the plan.
    let bytes = bidcad_io::write(r.0.doc().unwrap(), "views.dxf").unwrap();
    let d = bidcad_io::read(&bytes, "views.dxf").unwrap();
    assert_eq!(d.model.len(), r.0.doc().unwrap().model.len());
}

#[test]
fn views_go_on_a_sheet_at_a_scale() {
    let mut r = room();
    let v = r.run("model3d.views", json!({ "sheet": "House", "scale": 100 }));
    assert_eq!(v["sheet"]["scale"], "1:100", "{v:#}");
    let ports = |r: &Rig| -> Vec<(f64, f64)> {
        let d = r.0.doc().unwrap();
        d.space(&Space::Paper("House".into()))
            .unwrap()
            .iter()
            .filter_map(|e| if let EntityKind::Viewport(v) = &e.kind { (v.id != 1).then_some((v.height, v.view_height)) } else { None })
            .collect()
    };
    assert_eq!(ports(&r).len(), 5);
    // A metre of the model is a centimetre of paper.
    ports(&r).iter().for_each(|(h, view)| close(view / h, 100.0));
    let auto = r.run("model3d.views", json!({ "sheet": "House" }));
    assert_eq!(ports(&r).len(), 5, "the old viewports are gone");
    assert_ne!(auto["sheet"]["scale"], Value::Null);
    assert!(r.refused("model3d.views", json!({ "sheet": "House", "scale": 5 })).contains("fit"));
}

#[test]
fn views_refuse_what_they_cannot_draw() {
    let mut r = Rig::new();
    assert!(r.refused("model3d.views", json!({})).contains("nothing to draw"));
    let mut r = room();
    for (p, says) in [
        (json!({ "views": "sideways" }), "`views`"),
        (json!({ "views": [] }), "`views`"),
        (json!({ "views": "section" }), "`line`"),
        (json!({ "line": [[1, 1], [1, 1]] }), "apart"),
        (json!({ "line": [[1, 1]] }), "`line`"),
        (json!({ "views": "plan", "level": "Attic" }), "Ground floor"),
        (json!({ "views": "plan", "cut": 5000 }), "`cut`"),
        (json!({ "views": "plan", "cut": -1 }), "`cut`"),
        (json!({ "without": ["dragons"] }), "dragons"),
        (json!({ "views": "axonometric", "from": "above" }), "`from`"),
        (json!({ "sheet": 5 }), "`sheet`"),
        (json!({ "at": "nowhere" }), "`at`"),
    ] {
        let m = r.refused("model3d.views", p);
        assert!(m.contains(says), "{says}: {m}");
    }
    r.answer(
        "model3d.views",
        &[
            Input::Keyword("Section".into()),
            Input::Point(Vec2::new(-1000.0, 2000.0)),
            Input::Point(Vec2::new(6000.0, 2000.0)),
            Input::Point(Vec2::new(0.0, 9000.0)),
            Input::Enter,
        ],
    );
    assert!(r.0.running.is_none());
    assert_eq!(r.0.doc().unwrap().groups.len(), 1);
}

#[test]
fn pictures_are_made_by_the_host() {
    let mut r = room();
    // Process-wide: the first renderer set stays, so everything about it is in this test.
    if std::env::var_os("NEXTEST").is_some() {
        assert!(r.refused("render3d", json!({})).contains("Blender"));
    }
    set_render3d(|d, what: &Render3d| {
        if what.samples == 7 {
            return Err("the sky fell".into());
        }
        assert!(!d.model.is_empty());
        let c = match &what.shot {
            Shot::Active => "active".to_string(),
            Shot::Exterior => "exterior".into(),
            Shot::Interior => "interior".into(),
            Shot::Camera(c) => {
                let (o, f) = (c.transform.apply(Vec3::ZERO), c.transform.apply(-Vec3::Z) - c.transform.apply(Vec3::ZERO));
                // Seldom asked for: 9 samples say how wide it sees.
                if what.samples == 9 {
                    format!("{:.4} {:.4}", (c.fov / 2.0).tan(), c.ortho)
                } else {
                    format!("{} {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}", c.name, o.x, o.y, o.z, f.x, f.y, f.z, c.ortho)
                }
            }
        };
        // As if the picture were a stop too dark.
        let mut grade = what.grade.clone();
        if what.automatic {
            grade.exposure += 1.0;
        }
        Ok(Rendered3d { bytes: format!("{}x{}x{} {c}", what.width, what.height, what.samples).into_bytes(), grade })
    });
    let mut said = |p: Value| -> String {
        let v = r.run("render3d", p);
        let data = bidcad_engine::cmd::file::base64_decode(v["data"].as_str().unwrap()).unwrap();
        assert_eq!(v["bytes"], data.len());
        String::from_utf8(data).unwrap()
    };
    assert_eq!(said(json!({})), "1600x900x128 active");
    assert_eq!(said(json!({ "view": "interior", "width": 800, "samples": 4 })), "800x450x4 interior");
    assert_eq!(said(json!({ "view": "exterior", "width": 80, "height": 60, "samples": 4 })), "80x60x4 exterior");
    // The camera of the document, in metres: by its name and by its id.
    let shot = said(json!({ "camera": "From the door", "width": 10, "height": 10, "samples": 1 }));
    assert!(shot.starts_with("10x10x1 From the door 0.40 3.70 1.60 "), "{shot}");
    assert_eq!(said(json!({ "camera": "view", "width": 10, "height": 10, "samples": 1 })), shot);
    let own = said(json!({ "camera": { "from": [0, 0, 1000], "to": [0, 5000, 1000] }, "width": 10, "height": 10, "samples": 1 }));
    assert_eq!(own, "10x10x1 Camera 0.00 0.00 1.00 0.00 1.00 0.00 0.00");
    let top = said(json!({ "view": "top", "width": 10, "height": 10, "samples": 1 }));
    assert!(top.contains(" 0.00 0.00 -1.00 "), "{top}");
    assert!(said(json!({ "view": "current", "width": 10, "height": 10, "samples": 1 })).contains("View"));
    // An upright picture is the middle of what the camera sees at 4:3; wider ones are as they were.
    for from in [json!({ "camera": "view" }), json!({ "camera": { "from": [0, 0, 1000], "to": [0, 5000, 1000] } }), json!({ "view": "current" })] {
        let mut across = |width: u32, height: u32| -> f64 {
            let mut p = json!({ "width": width, "height": height, "samples": 9 });
            p.as_object_mut().unwrap().extend(from.as_object().unwrap().clone());
            said(p).split(' ').nth(1).unwrap().parse().unwrap()
        };
        let whole = across(1600, 900);
        assert_eq!(across(1600, 1200), whole);
        for (w, h) in [(900, 1600), (1000, 1000), (1080, 1350)] {
            let want = whole * f64::from(w) / f64::from(h) * 0.75;
            assert!((across(w, h) - want).abs() < 2e-4, "{from} {w}x{h}");
        }
    }
    // The view from above stands where all is in the picture instead.
    let wide = |t: String| -> f64 { t.rsplit(' ').next().unwrap().parse().unwrap() };
    let top = |w: u32, h: u32| json!({ "view": "top", "width": w, "height": h, "samples": 9 });
    assert_eq!(wide(said(top(900, 1600))), wide(said(top(1000, 1000))));
    for (p, says) in [
        (json!({ "view": "sideways" }), "`view`"),
        (json!({ "camera": "nobody" }), "From the door"),
        (json!({ "camera": "view", "view": "top" }), "not both"),
        (json!({ "camera": { "from": [0, 0, 0] } }), "`to`"),
        (json!({ "camera": { "from": [0, 0, 0], "to": [0, 0, 0] } }), "away"),
        (json!({ "width": 1e9 }), "`width`"),
        (json!({ "width": 16_000, "height": 16_000 }), "too large"),
        // One side alone keeps the shape: the other is not cut off either.
        (json!({ "height": 16_000 }), "28444 x 16000 pixels is too large"),
        (json!({ "samples": 0 }), "`samples`"),
        (json!({ "format": "exe" }), "png"),
        (json!({ "path": "picture.jpg" }), ".png"),
        (json!({ "samples": 7 }), "sky fell"),
    ] {
        let m = r.refused("render3d", p);
        assert!(m.contains(says), "{says}: {m}");
    }
    let mut empty = Rig::new();
    assert!(empty.refused("render3d", json!({})).contains("nothing to see"));
    // The colour: of the drawing, of the camera, and asked for with the picture.
    let small = |more: Value| {
        let mut p = json!({ "width": 10, "height": 10, "samples": 1 });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        p
    };
    assert!(r.run("render3d", small(json!({}))).get("grade").is_none());
    r.run("render.grade", json!({ "contrast": 20 }));
    r.run("render.look", json!({ "target": "From the door", "look": "Winter" }));
    let mut of = |p: Value| r.run("render3d", small(p))["grade"].clone();
    assert_eq!(of(json!({ "view": "exterior" })), json!({ "contrast": 20.0 }));
    assert_eq!(of(json!({ "camera": "From the door" })), json!({ "look": "winter", "contrast": 20.0 }));
    assert_eq!(
        of(json!({ "view": "exterior", "grade": "warmer", "look": "magazine" })),
        json!({ "look": "magazine", "contrast": 20.0, "temperature": 16.0 })
    );
    assert_eq!(of(json!({ "view": "exterior", "automatic": true })), json!({ "contrast": 20.0, "exposure": 1.0 }));
    assert!(r.refused("render3d", json!({ "look": "nobody" })).contains("magazine"));
    r.run("render.grade", json!({ "reset": true, "copyTo": "all" }));
    let dir = crate::support::TempDir::new("render3d");
    let path = dir.path().join("a.png").to_string_lossy().into_owned();
    let v = r.run("render3d", json!({ "path": path, "width": 10, "height": 10 }));
    assert_eq!(v["path"].as_str(), Some(path.as_str()));
    assert!(std::fs::read(&path).unwrap().starts_with(b"10x10"));
}

#[test]
fn zoom_and_windows_reach_the_whole_object() {
    let mut r = Rig::new();
    let sofa = r.make("component", json!({ "id": "sofa", "at": [10000, 0], "width": 2000, "depth": 900 }));
    let b = bidcad_doc::entity_bounds(r.0.doc().unwrap(), r.0.doc().unwrap().entity(bidcad_doc::Handle::parse_hex(&sofa).unwrap()).unwrap(), 0);
    assert!((b.width() - 2000.0).abs() < 1.0 && (b.height() - 900.0).abs() < 1.0, "{b:?}");
    r.make("wall", json!({ "points": [[0, 0], [5000, 0]], "thickness": 300, "height": 2700 }));
    let all = r.0.doc().unwrap().extents(&Space::Model);
    assert!((all.min.y + 150.0).abs() < 1.0 && (all.max.x - 11000.0).abs() < 1.0, "{all:?}");
    r.run("zoom", json!({ "mode": "extents" }));
    let v = r.0.state().unwrap().view();
    assert!((v.center.x - all.center().x).abs() < 1.0, "{v:?} {all:?}");
}

/// A component without a stored size takes the one of the library, and the chairs of a set count.
#[test]
fn zoom_reaches_components_that_do_not_say_their_size() {
    let mut r = Rig::new();
    let one = |id: &str, x: f64| {
        let shape = Shape3d::Component { id: id.into(), params: Default::default() };
        let mut m = Model3d { shape, ..Model3d::default() };
        m.placement.m[0][3] = x;
        m
    };
    let (sofa, set) = (one("sofa", 0.0), one("set.dining", 10000.0));
    r.0.add_entity(EntityKind::Model3d(Box::new(sofa))).unwrap();
    r.0.add_entity(EntityKind::Model3d(Box::new(set))).unwrap();
    r.run("zoom", json!({ "mode": "extents" }));
    let v = r.0.state().unwrap().view();
    // From the left end of the sofa (1100 from its middle) to beyond the table (500 from its own).
    let (lo, hi) = (-1100.0, 2.0 * v.center.x + 1100.0);
    assert!(hi > 10500.0 + 100.0 && hi < 10500.0 + 700.0, "{lo} {hi}");
    let e = r.0.execute("getvar", &json!({ "name": "EXTMIN" })).unwrap().to_string();
    assert!(e.contains("-1100"), "{e}");
    // It is picked inside its outline, too.
    let hit = r.0.execute("select", &json!({ "at": [600, 500] }));
    assert!(hit.is_ok(), "{hit:?}");
    assert_eq!(r.0.state().unwrap().selection.len(), 1);
}
