//! JSON forms the workbench dialogs call: UNITS with every field, LAYER.APPLY (the Layer
//! Properties dialog's changes as one all-or-nothing step), layer tools by layer name, LINETYPE
//! loading several names, the profile variables OPTIONS takes, and the current layer reported as
//! a table change.

use bidcad_engine::{ChangeTracker, Session};
use serde_json::{Value, json};

fn undo_steps(s: &Session) -> usize {
    s.state().unwrap().undo.len()
}

fn header_i(s: &Session, k: &str) -> i64 {
    s.doc().unwrap().header.i64(k, -99)
}

// ---------------- UNITS ----------------

#[test]
fn units_takes_every_dialog_field_in_one_undo_step() {
    let mut s = Session::new();
    let steps = undo_steps(&s);
    let r = s.execute("units", &json!({"lunits": 4, "luprec": 3, "aunits": 1, "auprec": 2, "angbase": 90, "angdir": 1, "insunits": 4})).unwrap();
    assert_eq!(r, json!({"lunits": 4, "luprec": 3, "aunits": 1, "auprec": 2, "angbase": 90.0, "angdir": 1, "insunits": 4}));
    assert_eq!(undo_steps(&s), steps + 1, "one undo step");
    assert!((s.doc().unwrap().header.f64("ANGBASE", 0.0) - std::f64::consts::FRAC_PI_2).abs() < 1e-12, "held in radians");
    // GETVAR sees the same values.
    assert_eq!(s.execute("getvar", &json!({"name": "ANGDIR"})).unwrap()["value"], json!(1));
    s.undo().unwrap();
    assert_eq!((header_i(&s, "LUNITS"), header_i(&s, "ANGDIR")), (2, 0));
    // Booleans for the clockwise box, whole numbers written as reals, angles typed in AUNITS.
    s.execute("units", &json!({"angdir": true, "luprec": 2.0, "angbase": "45"})).unwrap();
    assert_eq!((header_i(&s, "ANGDIR"), header_i(&s, "LUPREC")), (1, 2));
}

#[test]
fn units_reports_without_changing_and_refuses_bad_values_whole() {
    let mut s = Session::new();
    let steps = undo_steps(&s);
    let now = s.execute("units", &json!({})).unwrap();
    assert_eq!(now["lunits"], json!(2));
    assert!(s.execute("units", &Value::Null).is_ok());
    s.cmdline("units").unwrap();
    s.execute("units", &json!({"lunits": 2})).unwrap();
    assert_eq!(undo_steps(&s), steps, "nothing changed, no undo step");
    for bad in [
        json!({"lunits": 9}),
        json!({"lunits": 0}),
        json!({"luprec": -1}),
        json!({"aunits": 5}),
        json!({"auprec": 1.5}),
        json!({"angdir": 2}),
        json!({"insunits": 99}),
        json!({"lunits": "4"}),
        json!({"angbase": "east-ish"}),
        json!({"angbase": [1]}),
        json!({"lunits": 3, "insunits": 1e300}),
        json!([1, 2]),
        json!("units"),
    ] {
        assert!(s.execute("units", &bad).is_err(), "{bad}");
    }
    assert_eq!(s.execute("units", &json!({})).unwrap(), now, "a refused call set nothing");
    assert_eq!(undo_steps(&s), steps);
}

// ---------------- LAYER.APPLY ----------------

fn layer<'a>(s: &'a Session, name: &str) -> Option<&'a bidcad_engine::doc::Layer> {
    s.doc().unwrap().layer(name)
}

#[test]
fn layer_apply_creates_sets_deletes_and_makes_current_in_one_step() {
    let mut s = Session::new();
    s.execute("layer.new", &json!({"name": "Old"})).unwrap();
    s.execute("layer.new", &json!({"name": "Keep"})).unwrap();
    let steps = undo_steps(&s);
    let r = s
        .execute(
            "layer.apply",
            &json!({
                "create": [{"name": "Walls", "color": 1, "lineweight": 0.5}, {"name": "Doors", "color": "3", "on": false}],
                "set": [{"name": "Keep", "locked": true, "newName": "Kept", "transparency": 40}, {"name": "Walls", "description": "outer"}],
                "delete": ["Old"],
                "current": "Walls",
            }),
        )
        .unwrap();
    assert_eq!(undo_steps(&s), steps + 1, "one undo step");
    assert_eq!(r["created"], json!(["Walls", "Doors"]));
    assert_eq!(r["changed"], json!(["Kept", "Walls"]));
    assert_eq!(r["deleted"], json!(["Old"]));
    assert_eq!(r["current"], json!("Walls"));
    assert!(r["layers"].as_array().unwrap().iter().any(|l| l["name"] == "Walls" && l["current"] == true));
    assert!(layer(&s, "Old").is_none() && layer(&s, "Keep").is_none());
    assert!(layer(&s, "Kept").unwrap().locked);
    assert_eq!(layer(&s, "Walls").unwrap().description, "outer");
    assert!(!layer(&s, "Doors").unwrap().on);
    assert_eq!(s.doc().unwrap().header.str("CLAYER", "0"), "Walls");
    // One undo takes the whole dialog back.
    s.undo().unwrap();
    assert!(layer(&s, "Walls").is_none() && layer(&s, "Old").is_some() && layer(&s, "Keep").is_some());
    assert_eq!(s.doc().unwrap().header.str("CLAYER", "0"), "0");
}

#[test]
fn layer_apply_is_all_or_nothing() {
    let mut s = Session::new();
    s.execute("layer.new", &json!({"name": "A"})).unwrap();
    s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap();
    s.execute("laymch", &json!({"handles": [s.doc().unwrap().model.last().unwrap().handle.hex()], "layer": "A"})).unwrap();
    let before = s.doc().unwrap().layers.clone();
    let steps = undo_steps(&s);
    for (bad, says) in [
        (json!({"create": [{"name": "B"}, {"name": "B"}]}), "create[1]"),
        (json!({"create": [{"name": "C"}], "set": [{"name": "Nope", "on": false}]}), "set[0]"),
        (json!({"create": [{"name": "C"}], "delete": ["A"]}), "delete[0]"),
        (json!({"delete": ["0"]}), "delete[0]"),
        (json!({"delete": ["Missing"]}), "delete[0]"),
        (json!({"create": [{"name": "C"}], "current": "Missing"}), "current"),
        (json!({"create": [{"name": "bad/name"}]}), "create[0]"),
        (json!({"create": [{"name": "D", "linetype": "NOTLOADED"}]}), "create[0]"),
        (json!({"set": [{"name": "A", "color": "nonsense"}]}), "set[0]"),
        (json!({"set": [{"name": "0", "newName": "Zero"}]}), "set[0]"),
        (json!({"create": "C"}), "create"),
        (json!({"create": [5]}), "create[0]"),
        (json!({"delete": [{"nam": "A"}]}), "delete[0]"),
        (json!({"current": 7}), "current"),
        (json!([]), "expected"),
    ] {
        let e = s.execute("layer.apply", &bad).unwrap_err().to_string();
        assert!(e.contains(says), "{bad} → {e}");
        assert_eq!(s.doc().unwrap().layers, before, "{bad} changed nothing");
    }
    assert_eq!(undo_steps(&s), steps, "refused calls record no undo step");
    // Huge lists are refused before anything runs.
    let many: Vec<Value> = (0..10_001).map(|i| json!({"name": format!("L{i}")})).collect();
    assert!(s.execute("layer.apply", &json!({"create": many})).is_err());
    // Nothing to do: the list, no undo step.
    let r = s.execute("layer.apply", &json!({})).unwrap();
    assert!(r["layers"].is_array());
    assert_eq!(undo_steps(&s), steps);
}

#[test]
fn layer_apply_renamed_layer_can_be_made_current_and_deleted_layers_checked_after_sets() {
    let mut s = Session::new();
    s.execute("layer.new", &json!({"name": "A"})).unwrap();
    let r =
        s.execute("layer.apply", &json!({"set": [{"name": "A", "newName": "B"}], "current": "B", "create": [{"name": "Tmp"}], "delete": ["Tmp"]}));
    let r = r.unwrap();
    assert_eq!(r["current"], "B");
    assert!(layer(&s, "Tmp").is_none());
    // LAYERP goes back to the layers before the dialog.
    s.execute("layerp", &json!({})).unwrap();
    assert!(layer(&s, "A").is_some());
}

// ---------------- layer tools by name ----------------

#[test]
fn layer_tools_take_layer_names() {
    let mut s = Session::new();
    for n in ["A", "B", "C"] {
        s.execute("layer.new", &json!({"name": n})).unwrap();
    }
    s.execute("layoff", &json!({"layers": ["a", "B"]})).unwrap();
    assert!(!layer(&s, "A").unwrap().on && !layer(&s, "B").unwrap().on && layer(&s, "C").unwrap().on);
    s.execute("layfrz", &json!({"layers": "C"})).unwrap();
    assert!(layer(&s, "C").unwrap().frozen);
    s.execute("laylck", &json!({"layers": ["A"]})).unwrap();
    assert!(layer(&s, "A").unwrap().locked);
    s.execute("layulk", &json!({"layers": ["A"]})).unwrap();
    assert!(!layer(&s, "A").unwrap().locked);
    s.execute("layon", &json!({})).unwrap();
    s.execute("layiso", &json!({"layers": ["B"]})).unwrap();
    assert!(layer(&s, "B").unwrap().on && !layer(&s, "A").unwrap().on && !layer(&s, "0").unwrap().on);
    assert_eq!(s.doc().unwrap().header.str("CLAYER", "0"), "B");
    s.execute("layuniso", &json!({})).unwrap();
    assert!(layer(&s, "A").unwrap().on);
    // The current layer is never frozen.
    s.execute("layfrz", &json!({"layers": ["B"]})).unwrap();
    assert!(!layer(&s, "B").unwrap().frozen);
    // Unknown names, wrong types and empty lists are refused and change nothing.
    let before = s.doc().unwrap().layers.clone();
    for id in ["layoff", "layfrz", "laylck", "layulk", "layiso", "laymcur"] {
        for bad in [
            json!({"layers": ["Nope"]}),
            json!({"layers": [1]}),
            json!({"layers": []}),
            json!({"layers": {"a": 1}}),
            json!({"layers": ["A", "Nope"]}),
        ] {
            assert!(s.execute(id, &bad).is_err(), "{id} {bad}");
        }
    }
    assert_eq!(s.doc().unwrap().layers, before);
    // Object picks still work.
    s.execute("line", &json!({"points": [[0, 0], [1, 0]]})).unwrap();
    let h = s.doc().unwrap().model.last().unwrap().handle.hex();
    s.execute("layoff", &json!({"handles": [h]})).unwrap();
    assert!(!layer(&s, "B").unwrap().on);
}

// ---------------- LINETYPE names ----------------

#[test]
fn linetype_loads_several_names_in_one_step_and_reports_the_missing() {
    let mut s = Session::new();
    let steps = undo_steps(&s);
    let r = s.execute("linetype", &json!({"names": ["DASHED", "hidden", "NOPE", "ALSO_NOT"]})).unwrap();
    assert_eq!(r["notFound"], json!(["NOPE", "ALSO_NOT"]));
    let added: Vec<String> = r["added"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_ascii_uppercase()).collect();
    assert_eq!(added, vec!["DASHED", "HIDDEN"]);
    assert_eq!(undo_steps(&s), steps + 1, "one undo step");
    assert!(s.doc().unwrap().linetype("DASHED").is_some() && s.doc().unwrap().linetype("HIDDEN").is_some());
    // Already loaded and unknown names: reported, nothing changes, no undo step.
    let r = s.execute("linetype", &json!({"names": ["DASHED", "NOPE"]})).unwrap();
    assert_eq!((r["added"].clone(), r["notFound"].clone()), (json!([]), json!(["NOPE"])));
    assert_eq!(undo_steps(&s), steps + 1);
    // Wildcards, a comma-separated text, and setting the current one in the same call.
    let r = s.execute("linetype", &json!({"names": "CENTER*, PHANTOM", "current": "PHANTOM"})).unwrap();
    assert!(r["added"].as_array().unwrap().len() >= 2, "{r}");
    assert_eq!(s.doc().unwrap().header.str("CELTYPE", ""), "PHANTOM");
    s.undo().unwrap();
    assert!(s.doc().unwrap().linetype("PHANTOM").is_none(), "one undo takes the load and the current setting back");
    // Bad shapes are refused; a bad `current` refuses the whole call (nothing loaded).
    for bad in [json!({"names": 5}), json!({"names": [1, 2]}), json!({"names": []}), json!({"names": ""})] {
        assert!(s.execute("linetype", &bad).is_err(), "{bad}");
    }
    assert!(s.execute("linetype", &json!({"names": ["DOT"], "current": "NOT_LOADED"})).is_err());
    assert!(s.doc().unwrap().linetype("DOT").is_none());
    let many: Vec<String> = (0..1001).map(|i| format!("N{i}")).collect();
    assert!(s.execute("linetype", &json!({ "names": many })).is_err());
}

#[test]
fn linetype_names_from_a_lin_text() {
    let mut s = Session::new();
    let text = "*MINE,My dashes\nA,.5,-.25\n*OTHER,Other\nA,.1,-.1\n";
    let r = s.execute("linetype", &json!({"text": text, "names": ["MINE", "ABSENT"]})).unwrap();
    assert_eq!(r["notFound"], json!(["ABSENT"]));
    assert!(s.doc().unwrap().linetype("MINE").is_some() && s.doc().unwrap().linetype("OTHER").is_none());
}

// ---------------- profile variables ----------------

#[test]
fn options_takes_snaptype_polardist_snapstyl_and_savetime() {
    let mut s = Session::new();
    let r = s.execute("options", &json!({"SNAPTYPE": 1, "POLARDIST": 2.5, "SNAPSTYL": 1, "SAVETIME": 20})).unwrap();
    assert_eq!(
        (r["SNAPTYPE"].clone(), r["POLARDIST"].clone(), r["SNAPSTYL"].clone(), r["SAVETIME"].clone()),
        (json!(1), json!(2.5), json!(1), json!(20))
    );
    assert!(s.settings.polarsnap && s.settings.isodraft && (s.settings.polardist - 2.5).abs() < 1e-12);
    // A bad value later in the call puts SAVETIME back too.
    assert!(s.execute("options", &json!({"SAVETIME": 30, "SNAPTYPE": 7})).is_err());
    assert_eq!(s.execute("getvar", &json!({"name": "SAVETIME"})).unwrap()["value"], json!(20));
    for bad in [json!({"POLARDIST": -1}), json!({"SNAPSTYL": 2}), json!({"SAVETIME": 601}), json!({"SAVETIME": "soon"})] {
        assert!(s.execute("options", &bad).is_err(), "{bad}");
    }
    let r = s.execute("options", &json!({"reset": true})).unwrap();
    assert_eq!(
        (r["SNAPTYPE"].clone(), r["POLARDIST"].clone(), r["SNAPSTYL"].clone(), r["SAVETIME"].clone()),
        (json!(0), json!(0.0), json!(0), json!(10))
    );
}

#[test]
fn polar_distance_snapping_follows_snaptype_and_polardist() {
    use bidcad_engine::geom::Vec2;
    use bidcad_engine::snap::tracking::CursorQuery;
    let mut s = Session::new();
    s.execute("options", &json!({"SNAPTYPE": 1, "POLARDIST": 2, "OSMODE": 0})).unwrap();
    s.settings.snapmode = true;
    s.settings.polarmode = true;
    s.start("line").unwrap();
    s.input(bidcad_engine::Input::Point(Vec2::ZERO)).unwrap();
    let q = CursorQuery { base: Some(Vec2::ZERO), deferred: false, corner: false, aperture: 0.1, tol: 0.1, now: 0.0, shift: false };
    let r = s.snap_cursor(Vec2::new(4.9, 0.01), &q);
    assert!((r.point.x - 4.0).abs() < 1e-9 && r.point.y.abs() < 1e-9, "snapped to a multiple of POLARDIST along the polar ray: {:?}", r.point);
    s.cancel();
}

// ---------------- current layer as a table change ----------------

#[test]
fn making_a_layer_current_reports_the_layer_table_as_changed() {
    let mut s = Session::new();
    s.execute("layer.new", &json!({"name": "A"})).unwrap();
    let mut t = ChangeTracker::new();
    let _ = t.collect(&mut s);
    s.execute("layer.current", &json!({"name": "A"})).unwrap();
    let c = t.collect(&mut s);
    assert!(c.tables.layers, "{:?}", c.tables);
    s.execute("linetype", &json!({"names": ["DASHED"]})).unwrap();
    let _ = t.collect(&mut s);
    s.execute("linetype", &json!({"current": "DASHED"})).unwrap();
    let c = t.collect(&mut s);
    assert!(c.tables.styles && !c.tables.layers, "{:?}", c.tables);
}

// ---------------- hostile parameters ----------------

#[test]
fn the_new_json_forms_never_fail_internally() {
    let mut s = Session::new();
    s.execute("layer.new", &json!({"name": "A"})).unwrap();
    let ids = [
        "units",
        "layer.apply",
        "layoff",
        "layfrz",
        "laylck",
        "layulk",
        "layiso",
        "laymcur",
        "linetype",
        "-linetype",
        "options",
        "help.about",
        "help.commands",
        "help.shortcuts",
        "fonts.list",
        "layer.new",
        "layer.set",
        "layer.delete",
        "layer.current",
    ];
    let long = "x".repeat(100_000);
    for id in ids {
        for p in [
            json!(null),
            json!([]),
            json!("x"),
            json!({"lunits": 1e308, "luprec": -1e308, "aunits": "x", "angbase": "1e400", "angdir": [], "insunits": {}}),
            json!({"angbase": 1e308}),
            json!({"layers": [null, 5, {"a": 1}]}),
            json!({"layers": long.clone()}),
            json!({"create": [{"name": long.clone()}], "set": [{"name": "A", "newName": "0"}], "delete": ["A"], "current": "A"}),
            json!({"create": [{"name": "Z", "lineweight": 1e308, "transparency": -5, "color": 1e308}]}),
            json!({"set": [{"name": "A", "lineweight": "-1e308mm", "plotStyle": "", "color": "r,g,b"}]}),
            json!({"names": [long.clone()], "current": long.clone()}),
            json!({"names": "*", "load": "*"}),
            json!({"filter": long.clone(), "limit": 1e308}),
            json!({"SAVETIME": 1e308, "POLARDIST": 1e308, "SNAPTYPE": -1, "SNAPSTYL": "1"}),
        ] {
            let r = s.execute(id, &p);
            assert!(!matches!(r, Err(bidcad_engine::EngineError::Internal(..))), "{id} {p}: {r:?}");
        }
    }
}
