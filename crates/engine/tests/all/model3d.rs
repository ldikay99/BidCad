//! 3D object commands in their three forms: JSON, prompts and typed lines; undo, saving, and
//! what the 2D commands do to 3D objects.

use bidcad_doc::{EntityKind, Handle, Model3d, Shape3d};
use bidcad_engine::{EngineError, Input, Session};
use bidcad_geom::{Vec2, Vec3};
use serde_json::{Value, json};

/// A metric drawing and short names for what tests do most.
pub struct Rig(pub Session);

impl Rig {
    pub fn new() -> Rig {
        let mut s = Session::new();
        s.execute("new", &json!({ "units": "metric" })).unwrap();
        Rig(s)
    }
    pub fn run(&mut self, id: &str, p: Value) -> Value {
        self.0.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
    }
    /// Runs a command that makes one object; its handle.
    pub fn make(&mut self, id: &str, p: Value) -> String {
        let v = self.run(id, p);
        v["handle"].as_str().or(v["handles"][0].as_str()).unwrap_or_else(|| panic!("{id}: {v}")).to_string()
    }
    /// The plain message of a refusal; raw errors fail the test.
    pub fn refused(&mut self, id: &str, p: Value) -> String {
        let before = self.0.state().unwrap().doc.clone();
        let e = self.0.execute(id, &p).err().unwrap_or_else(|| panic!("{id} accepted {p}"));
        assert!(!matches!(e, EngineError::Internal(..)), "{id}: {e}");
        assert!(std::sync::Arc::ptr_eq(&before, &self.0.state().unwrap().doc), "{id}: a refusal leaves no trace");
        e.to_string()
    }
    pub fn models(&self) -> Vec<(Handle, Model3d)> {
        let one = |e: &std::sync::Arc<bidcad_doc::Entity>| if let EntityKind::Model3d(m) = &e.kind { Some((e.handle, (**m).clone())) } else { None };
        self.0.doc().unwrap().model.iter().filter_map(one).collect()
    }
    pub fn model(&self, h: &str) -> Model3d {
        self.models().into_iter().find(|(x, _)| x.hex() == h).unwrap_or_else(|| panic!("no 3D object {h}")).1
    }
    pub fn last(&self) -> Model3d {
        self.models().pop().expect("a 3D object").1
    }
    pub fn line(&mut self, t: &str) {
        self.0.cmdline(t).unwrap_or_else(|e| panic!("{t}: {e}"));
    }
    /// Starts a command and answers its prompts.
    pub fn answer(&mut self, id: &str, answers: &[Input]) {
        self.0.start(id).unwrap();
        for a in answers {
            assert!(self.0.running.is_some(), "{id} ended before {a:?}: {:?}", self.0.log);
            self.0.preview(Vec2::new(10.0, 10.0));
            self.0.input(a.clone()).unwrap_or_else(|e| panic!("{id} {a:?}: {e}"));
        }
    }
    pub fn box_of(&mut self, h: &str) -> (Vec3, Vec3) {
        let v = self.run("model3d.measure", json!({ "handles": [h] }));
        let p = |k: &str| {
            let a = &v["objects"][0][k];
            Vec3::new(a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap())
        };
        (p("min"), p("max"))
    }
    pub fn volume(&mut self, h: &str) -> f64 {
        self.run("model3d.measure", json!({ "handles": [h] }))["volume"].as_f64().unwrap()
    }
}

pub fn at(x: f64, y: f64) -> Input {
    Input::Point(Vec2::new(x, y))
}
pub fn text(t: &str) -> Input {
    Input::Text(t.into())
}
#[track_caller]
pub fn near(a: Vec3, b: (f64, f64, f64)) {
    assert!((a - Vec3::new(b.0, b.1, b.2)).len() < 1e-6, "{a:?} is not {b:?}");
}
#[track_caller]
pub fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

#[test]
fn a_box_in_all_three_forms() {
    let mut r = Rig::new();
    let h = r.make("box", json!({ "at": [100, 200], "size": [1000, 500, 300], "name": "Crate", "layer": "Furniture" }));
    let (lo, hi) = r.box_of(&h);
    near(lo, (100.0, 200.0, 0.0));
    near(hi, (1100.0, 700.0, 300.0));
    assert_eq!(r.model(&h).name, "Crate");
    // Prompts, with a preview at every step; the second corner may be anywhere.
    r.answer("box", &[at(0.0, 0.0), at(-400.0, 300.0), text("250")]);
    assert!(r.0.running.is_none(), "{}", r.0.prompt_text());
    let h = r.models().last().unwrap().0.hex();
    let (lo, hi) = r.box_of(&h);
    near(lo, (-400.0, 0.0, 0.0));
    near(hi, (0.0, 300.0, 250.0));
    // Typed, with the last height as the default.
    r.line("box 0,0 @100,100");
    r.line("");
    let Shape3d::Box { size } = r.last().shape else { panic!("no box") };
    near(size, (100.0, 100.0, 250.0));
    // One step each back and forward.
    assert_eq!(r.models().len(), 3);
    r.0.undo().unwrap();
    assert_eq!(r.models().len(), 2);
    r.0.redo().unwrap();
    assert_eq!(r.models().len(), 3);
}

#[test]
fn every_solid_has_its_volume() {
    use std::f64::consts::PI;
    let mut r = Rig::new();
    for (id, p, v) in [
        ("wedge", json!({ "at": [0, 0], "size": [10, 6, 4] }), 120.0),
        ("cylinder", json!({ "at": [0, 0], "radius": 2, "height": 5 }), 20.0 * PI),
        ("cylinder", json!({ "at": [0, 0], "diameter": 4, "height": 5 }), 20.0 * PI),
        ("cylinder", json!({ "at": [0, 0, 0], "radius": 2, "axisTo": [5, 0, 0] }), 20.0 * PI),
        ("cone", json!({ "at": [0, 0], "radius": 3, "height": 4 }), 12.0 * PI),
        ("pyramid", json!({ "at": [0, 0], "sides": 4, "radius": 2f64.sqrt(), "height": 3 }), 4.0),
        ("sphere", json!({ "at": [0, 0, 5], "radius": 3 }), 36.0 * PI),
        ("torus", json!({ "at": [0, 0], "radius": 5, "tube": 1 }), 10.0 * PI * PI),
    ] {
        let h = r.make(id, p.clone());
        close(r.volume(&h), v);
        let (lo, hi) = r.box_of(&h);
        assert!(lo.is_finite() && hi.is_finite() && (hi - lo).x > 0.0, "{id} {p}");
    }
}

#[test]
fn extrude_takes_objects_boundaries_and_outlines() {
    let mut r = Rig::new();
    let rect = r.make("rectang", json!({ "p1": [0, 0], "p2": [100, 50] }));
    let h = r.make("extrude", json!({ "handles": [rect], "height": 10 }));
    close(r.volume(&h), 50_000.0);
    assert_eq!(r.0.doc().unwrap().model.len(), 2, "the outline is kept");
    // By a point inside, downwards.
    let h = r.make("extrude", json!({ "at": [50, 25], "height": -10 }));
    near(r.box_of(&h).0, (0.0, 0.0, -10.0));
    // A circle, deleted afterwards when asked.
    let c = r.make("circle", json!({ "center": [500, 0], "radius": 10 }));
    let h = r.make("extrude", json!({ "handles": [c.clone()], "height": 10, "keep": false }));
    close(r.volume(&h), 1000.0 * std::f64::consts::PI);
    assert!(!r.0.doc().unwrap().model.iter().any(|e| e.handle.hex() == c));
    // An outline with a hole.
    let h = r.make("extrude", json!({ "outline": [[0, 0], [10, 0], [10, 10], [0, 10]], "holes": [[[4, 4], [6, 4], [6, 6], [4, 6]]], "height": 1 }));
    close(r.volume(&h), 96.0);
    // Typed: select, Enter, height.
    r.0.set_selection(vec![Handle::parse_hex(&rect).unwrap()]);
    r.line("extrude 75");
    let Shape3d::Extrude { height, .. } = r.last().shape else { panic!("{:?}", r.0.log) };
    close(height, 75.0);
    let line = r.make("line", json!({ "points": [[0, 900], [10, 900]] }));
    let e = r.refused("extrude", json!({ "handles": [line], "height": 5 }));
    assert!(e.contains("closed"), "{e}");
}

#[test]
fn revolve_sweep_loft_and_thickness() {
    let mut r = Rig::new();
    let rect = r.make("rectang", json!({ "p1": [10, 0], "p2": [12, 5] }));
    let h = r.make("revolve", json!({ "handles": [rect.clone()], "axis": [[0, 0], [0, 10]] }));
    close(r.volume(&h), 2.0 * std::f64::consts::PI * 11.0 * 10.0);
    let e = r.refused("revolve", json!({ "handles": [rect.clone()], "axis": [[11, 0], [11, 10]] }));
    assert!(e.contains("axis"), "{e}");
    let path = r.make("pline", json!({ "points": [[0, 100], [100, 100], [100, 200]] }));
    let c = r.make("circle", json!({ "center": [0, 0], "radius": 2 }));
    let h = r.make("sweep", json!({ "handles": [c], "path": path }));
    assert_eq!(r.run("model3d.measure", json!({ "handles": [h] }))["objects"][0]["length"], json!(200.0));
    let a = r.make("circle", json!({ "center": [0, 0], "radius": 5 }));
    let h = r.make("loft", json!({ "handles": [rect.clone(), a], "elevations": [0, 40] }));
    close(r.box_of(&h).1.z, 40.0);
    r.run("properties.set", json!({ "handles": [rect.clone()], "layer": "0" }));
    r.0.doc_mut().unwrap().modify_entity(Handle::parse_hex(&rect).unwrap(), |e| e.common.thickness = 7.0).unwrap();
    let h = r.make("convtosolid", json!({ "handles": [rect] }));
    close(r.volume(&h), 70.0);
}

#[test]
fn union_subtract_and_intersect_keep_the_parts() {
    let mut r = Rig::new();
    let b = |r: &mut Rig, x: f64| r.make("box", json!({ "at": [x, 0], "size": [10, 10, 10] }));
    let (a, c) = (b(&mut r, 0.0), b(&mut r, 5.0));
    r.run("material.new", json!({ "name": "Clay", "color": "#aa5533" }));
    r.run("material.assign", json!({ "handles": [a.clone()], "material": "clay" }));
    let v = r.run("union", json!({ "handles": [a.clone(), c] }));
    assert_eq!(v["handle"], json!(a));
    let m = r.model(&a);
    assert_eq!((m.shape.type_name(), m.material.as_str(), r.models().len()), (Shape3d::type_name(&m.shape), "Clay", 1));
    assert!(matches!(m.shape, Shape3d::Boolean { op: bidcad_doc::BoolOp::Union, .. }));
    let (lo, hi) = r.box_of(&a);
    near(lo, (0.0, 0.0, 0.0));
    near(hi, (15.0, 10.0, 10.0));
    r.run("explode", json!({ "handles": [a] }));
    assert_eq!(r.models().len(), 2);
    r.0.undo().unwrap();
    // By prompts: subtract asks twice.
    let d = b(&mut r, 12.0);
    let sel = |h: &str| vec![Handle::parse_hex(h).unwrap()];
    r.0.start("subtract").unwrap();
    r.0.input(at(0.0, 5.0)).unwrap();
    r.0.input(Input::Enter).unwrap();
    r.0.input(at(22.0, 5.0)).unwrap();
    r.0.input(Input::Enter).unwrap();
    assert!(r.0.running.is_none());
    assert_eq!(r.models().len(), 1, "{:?} {d}", r.0.log);
    r.0.undo().unwrap();
    assert_eq!(r.models().len(), 2);
    // A region with a solid is refused in words.
    let rect = r.make("rectang", json!({ "p1": [100, 0], "p2": [110, 10] }));
    r.run("region", json!({ "handles": [rect] }));
    let all: Vec<String> = r.0.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    assert!(r.refused("union", json!({ "handles": all })).contains("regions or 3D solids"));
    r.0.set_selection(sel(&a));
    assert!(r.refused("union", json!({})).contains("at least two"));
}

#[test]
fn slices_and_clashes() {
    let mut r = Rig::new();
    let h = r.make("box", json!({ "at": [0, 0], "size": [10, 10, 10] }));
    let v = r.run("slice", json!({ "handles": [h.clone()], "from": [4, -5], "to": [4, 20] }));
    assert_eq!(v["handles"].as_array().unwrap().len(), 2);
    let boxes: Vec<(Vec3, Vec3)> = r.models().iter().map(|(h, _)| h.hex()).collect::<Vec<_>>().iter().map(|h| r.box_of(h)).collect();
    assert!(boxes.iter().any(|b| (b.1.x - 4.0).abs() < 1e-6 && b.0.x.abs() < 1e-6), "{boxes:?}");
    assert!(boxes.iter().any(|b| (b.0.x - 4.0).abs() < 1e-6 && (b.1.x - 10.0).abs() < 1e-6), "{boxes:?}");
    r.0.undo().unwrap();
    let e = r.refused("slice", json!({ "handles": [h.clone()], "from": [40, -5], "to": [40, 20] }));
    assert!(e.contains("does not pass"), "{e}");
    r.make("box", json!({ "at": [5, 5], "size": [10, 10, 10] }));
    let v = r.run("interfere", json!({}));
    assert_eq!(v["count"], json!(1), "{v}");
}

#[test]
fn moving_turning_and_standing_in_space() {
    let mut r = Rig::new();
    let h = r.make("box", json!({ "at": [0, 0], "size": [10, 20, 30] }));
    let one = json!([h]);
    r.run("3dmove", json!({ "handles": one, "from": [0, 0, 0], "to": [5, 5, 5] }));
    near(r.box_of(&h).0, (5.0, 5.0, 5.0));
    r.run("3drotate", json!({ "handles": one, "angle": 90, "axis": "x", "at": [5, 5, 5] }));
    let (lo, hi) = r.box_of(&h);
    near(lo, (5.0, -25.0, 5.0));
    near(hi, (15.0, 5.0, 25.0));
    r.0.undo().unwrap();
    r.run("raise", json!({ "handles": one, "by": 10 }));
    r.run("lower", json!({ "handles": one, "by": 3 }));
    close(r.box_of(&h).0.z, 12.0);
    r.run("elevate", json!({ "handles": one, "to": 0 }));
    close(r.box_of(&h).0.z, 0.0);
    let t = r.make("cylinder", json!({ "at": [100, 100], "radius": 30, "height": 72 }));
    r.run("placeon", json!({ "handles": one, "on": t }));
    close(r.box_of(&h).0.z, 72.0);
    r.run("3dscale", json!({ "handles": one, "factor": 2, "at": [0, 0, 0] }));
    close(r.volume(&h), 48_000.0);
    r.run("3darray", json!({ "handles": one, "columns": 2, "rows": 2, "levels": 2, "columnSpacing": 100, "rowSpacing": 100, "levelSpacing": 100 }));
    assert_eq!(r.models().len(), 9);
    r.0.undo().unwrap();
    assert_eq!(r.models().len(), 2);
    r.run("mirror3d", json!({ "handles": one, "from": [0, 0], "to": [0, 10] }));
    assert_eq!(r.models().len(), 3);
    // Prompts: preselected, base point, second point, height.
    r.0.set_selection(vec![Handle::parse_hex(&h).unwrap()]);
    let before = r.box_of(&h).0;
    r.answer("3dmove", &[at(0.0, 0.0), at(7.0, 0.0), text("3")]);
    let after = r.box_of(&h).0 - before;
    near(after, (7.0, 0.0, 3.0));
    // Typed.
    r.0.set_selection(Vec::new());
    r.line("raise all");
    r.line("");
    r.line("50");
    assert!(r.0.running.is_none(), "{:?}", r.0.log);
    close((r.box_of(&h).0 - before).z, 53.0);
}

#[test]
fn the_2d_commands_work_on_3d_objects() {
    let mut r = Rig::new();
    let h = r.make("wall", json!({ "points": [[0, 0], [4000, 0]], "thickness": 100, "height": 2500 }));
    r.run("door", json!({ "wall": h, "offset": 1000, "width": 900, "height": 2100 }));
    let one = json!([h]);
    r.run("move", json!({ "handles": one, "from": [0, 0], "to": [100, 100] }));
    r.run("copy", json!({ "handles": one, "from": [0, 0], "to": [0, 5000] }));
    assert_eq!(r.models().len(), 2);
    r.run("rotate", json!({ "handles": one, "base": [100, 100], "angle": 90 }));
    let (lo, hi) = r.box_of(&h);
    close((hi - lo).y, 4000.0);
    close(hi.z, 2500.0);
    r.run("scale", json!({ "handles": one, "base": [100, 100], "factor": 2 }));
    close((r.box_of(&h).1 - r.box_of(&h).0).z, 5000.0);
    r.0.undo().unwrap();
    r.run("mirror", json!({ "handles": one, "p1": [0, 0], "p2": [0, 10], "erase": false }));
    assert_eq!(r.models().len(), 3);
    assert!(r.models().iter().all(|(_, m)| matches!(&m.shape, Shape3d::Wall { openings, .. } if openings.len() == 1)));
    r.run("arrayrect", json!({ "handles": one, "rows": 1, "cols": 3, "colSpacing": 5000, "associative": false }));
    assert_eq!(r.models().len(), 5);
    r.run("erase", json!({ "handles": one }));
    assert_eq!(r.models().len(), 4);
    r.0.undo().unwrap();
    // Copy and paste, a block, a group, properties, similar objects.
    r.0.set_selection(vec![Handle::parse_hex(&h).unwrap()]);
    r.run("copyclip", json!({}));
    r.run("pasteclip", json!({ "at": [20000, 0] }));
    assert_eq!(r.models().len(), 6);
    r.run("block", json!({ "name": "W", "base": [0, 0], "handles": one, "keep": "retain" }));
    let i = r.make("insert", json!({ "name": "W", "at": [0, 90000] }));
    r.run("explode", json!({ "handles": [i] }));
    assert_eq!(r.models().len(), 7);
    r.run("-group", json!({ "option": "create", "name": "G", "handles": one }));
    r.run("properties.set", json!({ "handles": one, "color": "red", "layer": "Walls" }));
    let p = r.run("properties", json!({ "handles": one }));
    assert!(p.to_string().contains("\"thickness\":100"), "{p}");
    r.run("list", json!({ "handles": one }));
    // Nothing to come apart; a combined solid gives its parts back.
    assert_eq!(r.run("explode", json!({ "handles": one }))["handles"], json!([]));
    let v = r.run("area", json!({ "handle": h }));
    close(v["area"].as_f64().unwrap(), 400_000.0);
    r.0.set_selection(vec![Handle::parse_hex(&h).unwrap()]);
    let v = r.run("massprop", json!({}));
    close(v["solids"][0]["volume"].as_f64().unwrap(), (4000.0 * 2500.0 - 900.0 * 2100.0) * 100.0);
}

#[test]
fn similar_quick_select_and_match_properties() {
    let mut r = Rig::new();
    let a = r.make("box", json!({ "at": [0, 0], "size": [1, 1, 1] }));
    let b = r.make("box", json!({ "at": [5, 0], "size": [2, 2, 2] }));
    let c = r.make("sphere", json!({ "at": [9, 0, 0], "radius": 1 }));
    r.run("selectsimilar", json!({ "handles": [a.clone()] }));
    assert_eq!(r.0.selection().len(), 2, "both boxes, not the sphere");
    r.run("material.new", json!({ "name": "Clay", "color": "#aa5533" }));
    r.run("material.assign", json!({ "handles": [a.clone()], "material": "Clay" }));
    r.run("matchprop", json!({ "source": a, "targets": [b.clone(), c] }));
    assert_eq!(r.model(&b).material, "Clay");
    r.run("qselect", json!({ "type": "Sphere" }));
    assert_eq!(r.0.selection().len(), 1);
}

#[test]
fn picking_snapping_and_window_selection_in_plan() {
    use bidcad_engine::{select, snap};
    let mut r = Rig::new();
    let h = r.make("wall", json!({ "points": [[0, 0], [4000, 0]], "thickness": 200, "height": 2500, "side": "center" }));
    let d = r.0.doc().unwrap();
    let space = bidcad_doc::Space::Model;
    let pick = |x: f64, y: f64| select::pick(d, &space, Vec2::new(x, y), 5.0).map(|h| h.hex());
    assert_eq!(pick(2000.0, 50.0), Some(h.clone()), "inside its band");
    assert_eq!(pick(2000.0, -98.0), Some(h.clone()));
    assert_eq!(pick(2000.0, 150.0), None);
    let end = snap::osnap(d, &space, Vec2::new(3998.0, 98.0), 5.0, 1, None, false).expect("a corner").point;
    assert!(end.near(Vec2::new(4000.0, 100.0), 1e-6), "{end:?}");
    let wide = bidcad_geom::Bounds2::new(Vec2::new(-10.0, -110.0), Vec2::new(4010.0, 110.0));
    assert_eq!(select::select_window(d, &space, wide, false).len(), 1);
    let inner = bidcad_geom::Bounds2::new(Vec2::new(100.0, -10.0), Vec2::new(110.0, 10.0));
    assert_eq!((select::select_window(d, &space, inner, false).len(), select::select_window(d, &space, inner, true).len()), (0, 1));
}

#[test]
fn grips_change_walls_openings_and_slabs() {
    use bidcad_engine::grips::GripMode;
    let mut r = Rig::new();
    let w = r.make("wall", json!({ "points": [[0, 0], [4000, 0]], "thickness": 200, "height": 2500, "side": "center" }));
    r.run("window", json!({ "wall": w, "offset": 1000, "width": 1000 }));
    let id = Handle::parse_hex(&w).unwrap();
    let grip = |r: &Rig, p: (f64, f64)| {
        r.0.grips_of(id).unwrap().iter().position(|g| g.near(Vec2::new(p.0, p.1), 1e-6)).unwrap_or_else(|| panic!("{:?}", r.0.grips_of(id)))
    };
    let offset = |r: &Rig| if let Shape3d::Wall { openings, .. } = &r.model(&w).shape { (openings[0].offset, openings[0].width) } else { panic!() };
    // The end of the wall, the middle of the window, its edge.
    let i = grip(&r, (4000.0, 0.0));
    r.0.grip_edit(id, i, Vec2::new(5000.0, 0.0), GripMode::Stretch).unwrap();
    close(r.box_of(&w).1.x, 5000.0);
    let i = grip(&r, (1500.0, 0.0));
    r.0.grip_edit(id, i, Vec2::new(3000.0, 40.0), GripMode::Stretch).unwrap();
    assert_eq!(offset(&r), (2500.0, 1000.0));
    let i = grip(&r, (3500.0, 0.0));
    r.0.grip_edit(id, i, Vec2::new(3200.0, 0.0), GripMode::Stretch).unwrap();
    assert_eq!(offset(&r), (2500.0, 700.0));
    // A window wider than its wall is refused in words, and nothing changes.
    let i = grip(&r, (5000.0, 0.0));
    let e = r.0.grip_edit(id, i, Vec2::new(300.0, 0.0), GripMode::Stretch).unwrap_err().to_string();
    assert!(e.contains("fit"), "{e}");
    assert_eq!(offset(&r), (2500.0, 700.0));
    // The first grip moves it all.
    r.0.grip_edit(id, 0, Vec2::new(2500.0, 1000.0), GripMode::Stretch).unwrap();
    close(r.box_of(&w).1.y, 1100.0);
    let f = r.make("floor", json!({ "outline": [[0, 0], [100, 0], [100, 100], [0, 100]] }));
    let fid = Handle::parse_hex(&f).unwrap();
    let i = r.0.grips_of(fid).unwrap().iter().position(|g| g.near(Vec2::new(100.0, 100.0), 1e-9)).unwrap();
    r.0.grip_edit(fid, i, Vec2::new(200.0, 200.0), GripMode::Stretch).unwrap();
    close(r.box_of(&f).1.x, 200.0);
    // STRETCH moves the vertices inside its window.
    r.run("stretch", json!({ "handles": [f.clone()], "window": [[150, 150], [250, 250]], "from": [0, 0], "to": [100, 0] }));
    close(r.box_of(&f).1.x, 300.0);
}

#[test]
fn everything_survives_saving() {
    let mut r = Rig::new();
    r.run("level.new", json!({ "name": "Ground", "elevation": 0, "height": 2700 }));
    let w = r.make("wall", json!({ "points": [[0, 0], [4000, 0], [4000, 3000]], "close": true, "thickness": 150 }));
    r.run("door", json!({ "at": [2000, 0] }));
    r.make("camera", json!({ "from": [0, 0, 1600], "to": [3000, 2000, 1200] }));
    let b = r.make("box", json!({ "at": [500, 500], "size": [10, 10, 10] }));
    let c = r.make("box", json!({ "at": [505, 505], "size": [10, 10, 10] }));
    r.run("subtract", json!({ "from": [b], "remove": [c] }));
    r.run("sun", json!({ "azimuth": 200, "altitude": 35 }));
    for ext in ["dxf", "dwt"] {
        let d = r.0.doc().unwrap();
        let bytes =
            bidcad_io::write_with_meshes(d, "a.dxf", &bidcad_io::SaveOptions::default(), Some(&|m| bidcad_scene::evaluate(d, m).ok())).unwrap();
        let back = bidcad_io::read(&bytes, "a.dxf").unwrap();
        let of = |d: &bidcad_doc::Drawing| -> Vec<Model3d> {
            d.model.iter().filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some((**m).clone()) } else { None }).collect()
        };
        assert_eq!(of(d), of(&back), "{ext}");
        assert_eq!(d.scene3d, back.scene3d);
    }
    let Shape3d::Wall { openings, .. } = r.model(&w).shape else { panic!() };
    assert_eq!(openings.len(), 1);
}

#[test]
fn hostile_parameters_are_refused_in_words() {
    let mut r = Rig::new();
    let h = r.make("wall", json!({ "points": [[0, 0], [1000, 0]] }));
    for (id, p) in [
        ("box", json!({ "at": [0, 0], "size": [0, 1, 1] })),
        ("box", json!({ "at": [0, 0], "size": [1, 1, -1e308] })),
        ("box", json!({ "at": [1e308, 1e308], "size": [1e308, 1e308, 1e308] })),
        ("box", json!({ "at": "here", "size": [1, 1, 1] })),
        ("sphere", json!({ "at": [0, 0], "radius": 0 })),
        ("pyramid", json!({ "at": [0, 0], "sides": 2, "radius": 1, "height": 1 })),
        ("pyramid", json!({ "at": [0, 0], "sides": 1_000_000_000, "radius": 1, "height": 1 })),
        ("torus", json!({ "at": [0, 0], "radius": 1, "tube": 5 })),
        ("building", json!({ "outline": [[0, 0], [9000, 0]] })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "floors": 0 })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "floors": 1e9 })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "tiers": [] })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "tiers": [{ "floors": 2 }, { "inset": 8000 }] })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "front": "gold" })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "lit": 7 })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "bay": -1 })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "awnings": 2 })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "height": -5000 })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "height": 1e300 })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "simple": "far" })),
        ("building", json!({ "outline": [[0, 0], [9000, 0], [9000, 9000]], "blind": "south" })),
        ("text3d", json!({ "at": [0, 0] })),
        ("text3d", json!({ "at": [0, 0], "text": " \u{7} " })),
        ("text3d", json!({ "at": [0, 0], "text": "A".repeat(5000) })),
        ("text3d", json!({ "at": [0, 0], "text": "A", "height": 0 })),
        ("text3d", json!({ "at": [0, 0], "text": "A", "depth": -1 })),
        ("text3d", json!({ "at": [0, 0], "text": "A", "spacing": 0 })),
        ("text3d", json!({ "at": [0, 0], "text": "A", "align": "up" })),
        ("text3d", json!({ "at": [0, 0], "text": "ROUND AND ROUND", "height": 300, "radius": 200 })),
        ("text3d", json!({ "at": [0, 0], "text": "A", "font": "x".repeat(5000) })),
        ("wall", json!({ "points": [[0, 0]] })),
        ("wall", json!({ "points": [[0, 0], [0, 0]] })),
        ("wall", json!({ "points": [[0, 0], [10, 0]], "thickness": -5 })),
        ("door", json!({ "wall": h, "offset": 5000 })),
        ("door", json!({ "wall": h, "offset": 0, "width": 5000 })),
        ("door", json!({ "at": [99_999, 99_999] })),
        ("floor", json!({ "outline": [[0, 0], [1, 1]] })),
        ("floor", json!({ "at": [5000, 5000] })),
        ("stair", json!({ "at": [0, 0], "height": 1e9 })),
        ("3darray", json!({ "handles": [h], "columns": 1_000_000, "rows": 1_000_000, "columnSpacing": 1, "rowSpacing": 1 })),
        ("3dscale", json!({ "handles": [h], "factor": 0 })),
        ("component", json!({ "id": "chair.that.is.not", "at": [0, 0] })),
        ("camera", json!({ "from": [0, 0, 0], "to": [0, 0, 0] })),
        ("light", json!({ "kind": "laser", "at": [0, 0, 1] })),
        ("material.assign", json!({ "handles": [h], "material": "unobtainium" })),
        ("model3d.schedule", json!({ "kind": "windows", "insert": [0, 0] })),
        ("sun", json!({ "date": "2026-02-30", "latitude": 0, "longitude": 0 })),
        ("export3d", json!({ "format": "exe" })),
        ("import3d", json!({ "data": "AAAA", "name": "x.glb" })),
        ("import3d", json!({ "path": "nothing.glb" })),
        ("level", json!({ "name": "Attic" })),
        ("view3d.style", json!({ "style": "crayon" })),
    ] {
        let e = r.refused(id, p.clone());
        assert!(e.len() > 15 && !e.contains("Err(") && !e.contains("None"), "{id} {p}: {e}");
    }
}
