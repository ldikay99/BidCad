//! A floor plan drawn in code becomes a furnished model, in metric and in imperial drawings.

use bidcad_doc::{Arc, Block, Common, Entity, EntityKind, Handle, Insert, Layer, Line, LwPolyline, Shape3d, Space, Text};
use bidcad_geom::{PolyVertex, Vec2, Vec3};
use serde_json::{Value, json};

use crate::model3d::{Rig, at, text};

/// Draws in metres into a drawing of any unit.
pub struct Pen<'a> {
    pub r: &'a mut Rig,
    pub k: f64,
}

impl Pen<'_> {
    pub fn add(&mut self, layer: &str, kind: EntityKind) {
        let d = self.r.0.doc_mut().unwrap();
        if d.layer(layer).is_none() {
            d.layers.push(Layer::new(layer));
        }
        d.add(&Space::Model, Common { layer: layer.into(), ..Common::default() }, kind).unwrap();
    }
    pub fn line(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) {
        let p = |p: (f64, f64)| Vec3::new(p.0 * self.k, p.1 * self.k, 0.0);
        let l = EntityKind::Line(Line { a: p(a), b: p(b) });
        self.add(layer, l);
    }
    pub fn text(&mut self, at: (f64, f64), t: &str) {
        let k = self.k;
        let t = Text {
            insert: Vec3::new(at.0 * k, at.1 * k, 0.0),
            align_pt: None,
            height: 0.2 * k,
            value: t.into(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            style: "Standard".into(),
            halign: Default::default(),
            valign: Default::default(),
        };
        self.add("A-TEXT", EntityKind::Text(t));
    }
    pub fn block(&mut self, layer: &str, name: &str, w: f64, d: f64, at: (f64, f64)) {
        let k = self.k;
        let v = |x: f64, y: f64| PolyVertex::new(Vec2::new(x * k, y * k));
        let mut b = Block::new(name);
        let kind = EntityKind::LwPolyline(LwPolyline {
            vertices: vec![v(0.0, 0.0), v(w, 0.0), v(w, d), v(0.0, d)],
            closed: true,
            elevation: 0.0,
            const_width: 0.0,
            plinegen: false,
        });
        b.entities.push(Entity { handle: Handle(0x90_0000 + (w * 100.0) as u64), common: Common { layer: "0".into(), ..Common::default() }, kind });
        self.r.0.doc_mut().unwrap().blocks.insert(name.to_uppercase(), std::sync::Arc::new(b));
        let i = Insert {
            block: name.into(),
            insert: Vec3::new(at.0 * k, at.1 * k, 0.0),
            scale: Vec3::new(1.0, 1.0, 1.0),
            rotation: 0.0,
            attribs: Vec::new(),
            cols: 1,
            rows: 1,
            col_spacing: 0.0,
            row_spacing: 0.0,
        };
        self.add(layer, EntityKind::Insert(i));
    }
}

/// Two rooms of 5 by 4 and 3 by 4 metres, with doors, a window, names and a bed.
pub fn plan(units: &str) -> Rig {
    let mut r = Rig::new();
    r.run("new", json!({ "units": units }));
    let k = if units == "metric" { 1000.0 } else { 1.0 / 0.0254 };
    let mut p = Pen { r: &mut r, k };
    // Outside faces, with a gap for the entrance and for a window.
    for (a, b) in [
        ((-0.15, -0.15), (1.0, -0.15)),
        ((1.9, -0.15), (8.3, -0.15)),
        ((8.3, -0.15), (8.3, 4.15)),
        ((8.3, 4.15), (-0.15, 4.15)),
        ((-0.15, 4.15), (-0.15, -0.15)),
        // The big room and the small one.
        ((0.0, 0.0), (1.0, 0.0)),
        ((1.9, 0.0), (5.0, 0.0)),
        ((5.0, 0.0), (5.0, 1.0)),
        ((5.0, 1.9), (5.0, 4.0)),
        ((5.0, 4.0), (0.0, 4.0)),
        ((0.0, 4.0), (0.0, 0.0)),
        ((5.15, 0.0), (8.15, 0.0)),
        ((8.15, 0.0), (8.15, 4.0)),
        ((8.15, 4.0), (5.15, 4.0)),
        ((5.15, 4.0), (5.15, 1.9)),
        ((5.15, 1.0), (5.15, 0.0)),
        // Jambs.
        ((1.0, -0.15), (1.0, 0.0)),
        ((1.9, -0.15), (1.9, 0.0)),
        ((5.0, 1.0), (5.15, 1.0)),
        ((5.0, 1.9), (5.15, 1.9)),
    ] {
        p.line("A-WALL", a, b);
    }
    let arc = |c: (f64, f64), start: f64, end: f64| EntityKind::Arc(Arc { center: Vec3::new(c.0 * k, c.1 * k, 0.0), radius: 0.9 * k, start, end });
    p.line("A-DOOR", (1.0, 0.0), (1.0, 0.9));
    p.add("A-DOOR", arc((1.0, 0.0), 0.0, std::f64::consts::FRAC_PI_2));
    p.line("A-DOOR", (5.0, 1.0), (4.1, 1.0));
    p.add("A-DOOR", arc((5.0, 1.0), std::f64::consts::FRAC_PI_2, std::f64::consts::PI));
    p.text((2.5, 2.5), "LIVING");
    p.text((6.6, 0.8), "BEDROOM");
    p.block("A-FURN", "BED DOUBLE", 1.6, 2.0, (5.8, 2.0));
    r
}

#[test]
fn a_plan_becomes_a_house_in_one_step() {
    for units in ["metric", "imperial"] {
        let mut r = plan(units);
        let u = if units == "metric" { 1000.0 } else { 1.0 / 0.0254 };
        let flat = r.0.doc().unwrap().model.iter().count();
        // Only a report first.
        let before = r.0.state().unwrap().doc.clone();
        let v = r.run("model3d.fromPlan", json!({ "preview": true }));
        assert!(std::sync::Arc::ptr_eq(&before, &r.0.state().unwrap().doc));
        assert!(v["preview"] == true && v["made"] == 0 && v["message"].as_str().unwrap().contains("would become"), "{v:#}");
        let v = r.run("model3d.fromPlan", json!({}));
        assert_eq!(v["rooms"].as_array().unwrap().len(), 2, "{units} {v:#}");
        assert_eq!(v["counts"]["doors"], 2, "{units} {v:#}");
        let made = v["made"].as_u64().unwrap() as usize;
        assert_eq!(r.models().len(), made);
        let list = r.models();
        let of = |f: &dyn Fn(&Shape3d) -> bool| list.iter().filter(|(_, m)| f(&m.shape)).count();
        assert!(of(&|s| matches!(s, Shape3d::Wall { .. })) >= 2);
        assert!(of(&|s| matches!(s, Shape3d::Component { id, .. } if id == "bed.double")) == 1, "{v:#}");
        // Walls inside end at the ceiling; those of the facade go on to the edge of the flat roof.
        let tall: Vec<f64> =
            list.iter().filter_map(|(_, m)| if let Shape3d::Wall { height, .. } = &m.shape { Some(*height) } else { None }).collect();
        let of_height = |h: f64| tall.iter().filter(|t| (**t - h * u).abs() < 1e-6 * u).count();
        assert_eq!((of_height(2.7), of_height(3.35)), (1, 4), "{units} {tall:?}");
        // The plan is still there, on its layers; the model has its own, in colour.
        let d = r.0.doc().unwrap();
        assert_eq!(d.model.iter().count(), flat + made);
        let walls = d.layer("3D-Walls").unwrap();
        assert!(matches!(walls.color, bidcad_color::Color::True(_)));
        assert!(!d.scene3d.levels.is_empty() && !d.scene3d.camera.is_empty());
        // One step back.
        r.0.undo().unwrap();
        assert!(r.models().is_empty());
        r.0.redo().unwrap();
        assert_eq!(r.models().len(), made);
        // Again: it takes the place of the first; kept when asked.
        let v = r.run("model3d.fromPlan", json!({ "wallHeight": "3 m", "roof": "gable", "roofAngle": 30 }));
        assert_eq!(v["replaced"].as_u64().unwrap() as usize, made);
        assert_eq!(r.models().len(), v["made"].as_u64().unwrap() as usize);
        assert!(r.models().iter().any(|(_, m)| matches!(&m.shape, Shape3d::Wall { height, .. } if (*height - 3.0 * u).abs() < 1e-3 * u)));
        let n = r.models().len();
        let v = r.run("model3d.fromPlan", json!({ "keep": true, "roof": "none" }));
        assert_eq!(r.models().len(), n + v["made"].as_u64().unwrap() as usize);
    }
}

#[test]
fn the_model_of_a_plan_reads_as_a_document() {
    let mut r = plan("metric");
    r.run("model3d.fromPlan", json!({}));
    let d = r.read_doc();
    let ids: Vec<&str> = d["rooms"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["living", "bedroom"], "{d:#}");
    let v = r.good(d);
    assert_eq!((v["added"].as_u64(), v["updated"].as_u64()), (Some(0), Some(0)), "{v:#}");
}

#[test]
fn prompts_of_the_plan() {
    let mut r = plan("metric");
    r.answer("model3d.fromplan", &[text("Whole"), text("3000"), text("None")]);
    assert!(r.0.running.is_none(), "{}", r.0.prompt_text());
    assert!(r.models().iter().any(|(_, m)| matches!(m.shape, Shape3d::Wall { height, .. } if height == 3000.0)));
    assert!(!r.models().iter().any(|(_, m)| matches!(m.shape, Shape3d::Roof { .. })));
    let mut r = plan("metric");
    r.answer("model3d.fromplan", &[text("wIndow"), at(-1000.0, -1000.0), at(9000.0, 5000.0), bidcad_engine::Input::Enter, text("Hip")]);
    assert!(r.0.running.is_none(), "{}", r.0.prompt_text());
    assert!(!r.models().is_empty());
}

#[test]
fn what_cannot_be_done_is_said() {
    let mut r = plan("metric");
    for (p, says) in [
        (json!({ "wallHigh": 3 }), "Did you mean `wallHeight`"),
        (json!({ "wallHeight": "tall" }), "length"),
        (json!({ "wallHeight": 2700 }), "from 1 to 20"),
        (json!({ "roof": "dome" }), "one of"),
        (json!({ "roof": { "kind": "gable", "pitch": 3 } }), "roof.pitch"),
        (json!({ "layers": { "A-WALL": "wal" } }), "must be one of"),
        (json!({ "openings": { "door": { "head": -1 } } }), "openings.door.head"),
        (json!({ "materials": { "wall": "plastr" } }), "plaster"),
        (json!({ "plans": [] }), "plans"),
        (json!({ "window": [[0, 0], [0, 5]] }), "apart"),
        (json!({ "window": [[90000, 90000], [99000, 99000]] }), "layers"),
        (json!({ "units": "yards" }), "units"),
    ] {
        let m = r.refused("model3d.fromPlan", p.clone());
        assert!(m.contains(says), "{p}: {m}");
    }
    let mut empty = Rig::new();
    empty.refused("model3d.fromPlan", json!({}));
    for v in [json!(null), json!([]), json!(-1), json!("x"), json!(1e300), json!([[1e308, 1]])] {
        for k in [
            "units",
            "handles",
            "window",
            "p1",
            "layers",
            "plans",
            "wallHeight",
            "wallThickness",
            "openings",
            "roof",
            "materials",
            "doorOpen",
            "metresPerUnit",
            "maxGap",
        ] {
            let _: Result<Value, _> = r.0.execute("model3d.fromPlan", &json!({ k: v, "preview": true }));
        }
    }
}
