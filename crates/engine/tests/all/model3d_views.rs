//! Drawings of a furnished house: what repeats is a block, and what is too small to see is left out.

use bidcad_doc::{EntityKind, Insert};
use bidcad_geom::{Bounds2, Vec2};
use serde_json::{Value, json};

use crate::model3d::{Rig, close};

/// The house of the guide with a hall: rows of chairs that look two ways, cars and trees outside.
fn house() -> Rig {
    let mut r = Rig::new();
    let doc: Value = serde_json::from_str(include_str!("../../src/cmd/model3d/document/examples/house.json")).unwrap();
    r.run("model3d.apply", json!({ "document": doc }));
    for i in 0..12 {
        let turn = if i % 2 == 0 { 0.0 } else { 90.0 };
        r.run("component", json!({ "id": "chair.office", "at": [30_000 + 1500 * i, 0], "rotation": turn }));
    }
    for i in 0..3 {
        r.run("component", json!({ "id": "car", "at": [30_000 + 4000 * i, -8000] }));
        r.run("component", json!({ "id": "tree", "at": [30_000 + 8000 * i, 12_000] }));
    }
    r
}

fn count(v: &Value) -> usize {
    v["views"].as_array().unwrap().iter().map(|v| v["objects"].as_u64().unwrap() as usize).sum()
}

fn inserts(r: &Rig) -> Vec<Insert> {
    r.0.doc().unwrap().model.iter().filter_map(|e| if let EntityKind::Insert(i) = &e.kind { Some(i.clone()) } else { None }).collect()
}

#[test]
fn every_view_of_a_furnished_house_is_drawn() {
    let mut r = house();
    let v = r.run("model3d.views", json!({ "views": "all" }));
    assert_eq!(v["views"].as_array().unwrap().len(), 7, "{v:#}");
    let n = count(&v) + r.0.doc().unwrap().blocks.values().map(|b| b.entities.len()).sum::<usize>();
    assert!(n < 20_000, "{n}");
    // Less than everything there is, and less again at a smaller scale.
    let mut plan = |more: Value| {
        let mut p = json!({ "views": "plan" });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        count(&r.run("model3d.views", p))
    };
    let (full, usual, small) = (plan(json!({ "detail": true })), plan(json!({})), plan(json!({ "scale": 200 })));
    assert!(small * 5 < usual * 4 && usual * 5 < full * 4, "{small} {usual} {full}");
}

#[test]
fn what_repeats_in_a_view_is_one_block() {
    let mut r = house();
    let before = r.0.doc().unwrap().blocks.len();
    let v = r.run("model3d.views", json!({ "views": "plan", "at": [0, 100_000] }));
    let chairs: Vec<Insert> = inserts(&r).into_iter().filter(|i| i.block.contains("OFFICE-CHAIR")).collect();
    assert_eq!(chairs.len(), 12, "{v:#}");
    assert!(chairs.iter().all(|c| c.block == chairs[0].block));
    // Each is where its chair is, and turned as it is.
    for w in chairs.windows(2) {
        close(w[1].insert.x - w[0].insert.x, 1500.0);
        close((w[1].rotation - w[0].rotation).abs().to_degrees(), 90.0);
    }
    let blocks = r.0.doc().unwrap().blocks.len();
    assert!(blocks > before);
    // Drawn again: the blocks of the old drawing are not left behind.
    r.run("model3d.views", json!({ "views": "plan" }));
    assert_eq!(r.0.doc().unwrap().blocks.len(), blocks);
    assert_eq!(inserts(&r).iter().filter(|i| i.block.contains("OFFICE-CHAIR")).count(), 12);
    // Kept beside the old one: blocks of its own.
    r.run("model3d.views", json!({ "views": "plan", "keep": true }));
    assert!(r.0.doc().unwrap().blocks.len() > blocks);
    r.0.undo().unwrap();
    assert_eq!(r.0.doc().unwrap().blocks.len(), blocks);
    let bytes = bidcad_io::write(r.0.doc().unwrap(), "views.dxf").unwrap();
    let d = bidcad_io::read(&bytes, "views.dxf").unwrap();
    assert_eq!(d.model.len(), r.0.doc().unwrap().model.len());
}

/// The box of the lines on `layer`, those in blocks too.
fn extent(r: &Rig, group: &str) -> Bounds2 {
    let d = r.0.doc().unwrap();
    let g = d.groups.iter().find(|g| g.name == group).unwrap();
    let mut out: Vec<Vec2> = Vec::new();
    for e in g.members.iter().filter_map(|h| d.entity(*h)) {
        match &e.kind {
            EntityKind::Line(l) => out.extend([l.a.xy(), l.b.xy()]),
            EntityKind::Insert(i) => {
                let at = i.transform(Vec2::ZERO);
                for e in d.block(&i.block).unwrap().entities.iter() {
                    let EntityKind::Line(l) = &e.kind else { panic!("{e:?}") };
                    out.extend([at.apply(l.a.xy()), at.apply(l.b.xy())]);
                }
            }
            _ => {}
        }
    }
    Bounds2::from_points(out)
}

#[test]
fn a_plain_drawing_is_as_large_as_a_full_one() {
    let mut r = house();
    for (view, group) in
        [("ceiling", "3D-VIEW-CEILING-GROUND-FLOOR"), ("axonometric", "3D-VIEW-AXONOMETRIC-SOUTHEAST"), ("south", "3D-VIEW-ELEVATION-SOUTH")]
    {
        let of = |r: &mut Rig, detail: bool| {
            r.run("model3d.views", json!({ "views": view, "detail": detail, "without": "vegetation" }));
            extent(r, group)
        };
        let (full, plain) = (of(&mut r, true), of(&mut r, false));
        assert!((full.width() - plain.width()).abs() < 16.0 && (full.height() - plain.height()).abs() < 16.0, "{view}: {full:?} {plain:?}");
    }
}
