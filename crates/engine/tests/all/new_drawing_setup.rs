//! NEW sets up a blank drawing the way drafters work (QA1-007): units chosen explicitly or from
//! the locale's region, one unit system for geometry and annotation, two-decimal dimensions, and
//! annotation sized for the drawing scale. And typing with no drawing open, or Delete with
//! nothing selected, says one clear thing or nothing (QA1-017).

use bidcad_engine::doc::{DimStyle, Dimension, Drawing, EntityKind, Units};
use bidcad_engine::{EngineError, Session, cmd::file::units_for_locale};
use serde_json::{Value, json};

fn units_of(s: &Session) -> (i64, i64) {
    let d = s.doc().unwrap();
    (d.header.i64("INSUNITS", -1), d.header.i64("MEASUREMENT", -1))
}

fn current_style(d: &Drawing) -> DimStyle {
    d.dim_style(&d.header.str("DIMSTYLE", "Standard")).unwrap().clone()
}

fn only_dimension(s: &Session) -> Dimension {
    let dims: Vec<Dimension> =
        s.doc().unwrap().model.iter().filter_map(|e| if let EntityKind::Dimension(d) = &e.kind { Some(d.clone()) } else { None }).collect();
    assert_eq!(dims.len(), 1);
    dims.into_iter().next().unwrap()
}

/// The text height and arrow size a dimension is drawn with, in drawing units.
fn drawn_sizes(s: &Session, dim: &Dimension) -> (f64, f64) {
    let d = s.doc().unwrap();
    let st = current_style(d).with_overrides(&dim.overrides);
    let k = st.effective_scale(d.header.f64("DIMSCALE", 1.0));
    (st.text_height * k, st.arrow_size * k)
}

#[test]
fn locale_regions_pick_the_units() {
    for tag in ["es", "es-ES", "es_ES", "es-MX", "fr-FR", "de", "en-GB", "en-CA", "pt-BR", "zh-Hant-TW", "es-419", "en-US-u-ms-metric"] {
        assert_eq!(units_for_locale(tag), Some(Units::Metric), "{tag}");
    }
    for tag in ["en", "en-US", "en_us", "es-US", "en-LR", "my-MM", "en-PR", "fr-FR-u-ms-ussystem"] {
        assert_eq!(units_for_locale(tag), Some(Units::Imperial), "{tag}");
    }
    for tag in ["", " ", "-", "1234", "e", "es ES", "es;DROP", &"x".repeat(100), "español"] {
        assert_eq!(units_for_locale(tag), None, "{tag:?}");
    }
}

#[test]
fn new_takes_units_explicitly_or_from_the_locale() {
    let mut s = Session::empty();
    let r = s.execute("new", &json!({ "units": "metric" })).unwrap();
    assert_eq!(r["units"], "metric");
    assert_eq!(units_of(&s), (4, 1));
    s.execute("new", &json!({ "units": "imperial" })).unwrap();
    assert_eq!(units_of(&s), (1, 0));
    s.execute("new", &json!({ "locale": "es-ES" })).unwrap();
    assert_eq!(units_of(&s), (4, 1));
    s.execute("new", &json!({ "locale": "en-US" })).unwrap();
    assert_eq!(units_of(&s), (1, 0));
    // The explicit choice wins over the locale.
    s.execute("new", &json!({ "units": "imperial", "locale": "es-ES" })).unwrap();
    assert_eq!(units_of(&s), (1, 0));
    // The older boolean form still works.
    s.execute("new", &json!({ "metric": true })).unwrap();
    assert_eq!(units_of(&s), (4, 1));
    assert_eq!(s.docs.len(), 6);
}

#[test]
fn new_refuses_bad_setup_parameters_without_adding_a_drawing() {
    let mut s = Session::new();
    for p in [
        json!({ "units": "furlongs" }),
        json!({ "units": 4 }),
        json!({ "metric": "yes" }),
        json!({ "locale": "not a locale" }),
        json!({ "locale": 5 }),
        json!({ "scale": 0 }),
        json!({ "scale": -50 }),
        json!({ "scale": "1:0" }),
        json!({ "scale": "a:b" }),
        json!({ "scale": "1e400" }),
        json!({ "scale": 1e9 }),
        json!({ "scale": [1, 50] }),
        json!({ "startup": "yes" }),
    ] {
        let r = s.execute("new", &p);
        assert!(matches!(r, Err(EngineError::BadParams { .. })), "{p}: {r:?}");
        assert_eq!(s.docs.len(), 1, "{p}");
    }
}

#[test]
fn new_dimensions_show_two_decimals_in_both_unit_systems() {
    for units in ["imperial", "metric"] {
        let mut s = Session::empty();
        s.execute("new", &json!({ "units": units })).unwrap();
        assert_eq!(current_style(s.doc().unwrap()).decimals, 2, "{units}");
        s.cmdline("dimlinear 0,0 10.5,0 5,-2").unwrap();
        let line = s.log.iter().find(|l| l.contains("Dimension text =")).cloned().unwrap_or_default();
        assert!(line.ends_with("Dimension text = 10.50") || line.ends_with("Dimension text = 10.5"), "{units}: {line}");
    }
}

#[test]
fn the_startup_drawing_is_already_two_decimals() {
    let mut s = Session::new();
    s.cmdline("dimlinear 0,0 10.5,0 5,-2").unwrap();
    assert!(s.log.iter().any(|l| l.ends_with("Dimension text = 10.50")), "{:?}", s.log);
}

#[test]
fn metric_drawing_has_millimetre_annotation_only() {
    let mut s = Session::empty();
    s.execute("new", &json!({ "units": "metric" })).unwrap();
    let d = s.doc().unwrap();
    // Geometry in millimetres, and every annotation default in millimetres too.
    assert_eq!(d.header.i64("INSUNITS", 0), 4);
    for st in &d.dim_styles {
        assert_eq!((st.text_height, st.arrow_size), (2.5, 2.5), "{}", st.name);
    }
    assert_eq!(d.header.f64("TEXTSIZE", 0.0), 2.5);
}

#[test]
fn drawing_scale_sizes_the_first_dimension_text_and_hatch() {
    let mut s = Session::empty();
    let r = s.execute("new", &json!({ "units": "metric", "scale": "1:50" })).unwrap();
    assert_eq!(r["units"], "metric");
    // A 4 m by 3 m room drawn at real size in millimetres.
    s.execute("rectang", &json!({ "p1": [0, 0], "p2": [4000, 3000] })).unwrap();
    s.cmdline("dimlinear 0,0 4000,0 2000,-600").unwrap();
    let dim = only_dimension(&s);
    // 2.5 mm on paper at 1:50: 125 mm in the drawing (readable at Zoom Extents, not sub-pixel).
    assert_eq!(drawn_sizes(&s, &dim), (125.0, 125.0));
    assert!(s.log.iter().any(|l| l.ends_with("Dimension text = 4000.00") || l.ends_with("Dimension text = 4000")), "{:?}", s.log);

    let h = s.execute("hatch", &json!({ "points": [[2000, 1500]], "pattern": "ANSI31" })).unwrap();
    assert!(!h.is_null());
    let scale = s.doc().unwrap().model.iter().find_map(|e| if let EntityKind::Hatch(h) = &e.kind { Some(h.scale) } else { None });
    assert_eq!(scale, Some(50.0));

    // TEXT without a height takes the scaled TEXTSIZE.
    s.execute("text", &json!({ "at": [100, 100], "text": "Kitchen" })).unwrap();
    let height = s.doc().unwrap().model.iter().find_map(|e| if let EntityKind::Text(t) = &e.kind { Some(t.height) } else { None });
    assert_eq!(height, Some(125.0));

    // The first view shows the A3 sheet at 1:50.
    let v = s.state().unwrap().view();
    assert_eq!((v.center.x, v.center.y, v.height), (10_500.0, 7_425.0, 14_850.0));
}

#[test]
fn one_to_one_drawings_keep_plot_size_annotation() {
    let mut s = Session::empty();
    s.execute("new", &json!({ "units": "imperial" })).unwrap();
    s.cmdline("dimlinear 0,0 10,0 5,-2").unwrap();
    assert_eq!(drawn_sizes(&s, &only_dimension(&s)), (0.18, 0.18));
    let mut s = Session::empty();
    s.execute("new", &json!({ "units": "metric", "scale": 1 })).unwrap();
    s.cmdline("dimlinear 0,0 100,0 50,-20").unwrap();
    assert_eq!(drawn_sizes(&s, &only_dimension(&s)), (2.5, 2.5));
}

#[test]
fn startup_rebuilds_the_untouched_first_drawing_in_the_locale_units() {
    let mut s = Session::new();
    s.set_recording(true);
    let uid = s.state().unwrap().uid;
    let title = s.state().unwrap().title.clone();
    let r = s.execute("new", &json!({ "startup": true, "locale": "es-ES" })).unwrap();
    assert_eq!(r["units"], "metric");
    assert_eq!(s.docs.len(), 1, "no second drawing");
    assert_eq!((s.state().unwrap().uid, s.state().unwrap().title.clone()), (uid, title));
    assert_eq!(units_of(&s), (4, 1));
    assert!(s.state().unwrap().undo.is_empty(), "nothing to undo: it is still a fresh drawing");
    assert!(!s.state().unwrap().is_dirty(), "not modified: closing it asks nothing");
    // Journaled, so a recovered worker replays it.
    assert!(s.take_committed().iter().any(|c| matches!(c, bidcad_engine::Committed::Execute { id, .. } if id == "new")));
    // Later NEW calls that name no units follow the startup choice (MEASUREINIT).
    assert_eq!(s.settings.measureinit, 1);
    s.execute("new", &Value::Null).unwrap();
    assert_eq!(units_of(&s), (4, 1));
    assert_eq!(s.docs.len(), 2);
}

#[test]
fn startup_in_an_imperial_locale_changes_nothing() {
    let mut s = Session::new();
    s.set_recording(true);
    let before = s.state().unwrap().doc.clone();
    s.execute("new", &json!({ "startup": true, "locale": "en-US" })).unwrap();
    assert!(std::sync::Arc::ptr_eq(&before, &s.state().unwrap().doc));
    assert_eq!(s.docs.len(), 1);
    assert!(s.take_committed().is_empty(), "nothing changed, nothing journaled");
}

#[test]
fn startup_leaves_a_drawing_already_worked_on_alone() {
    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [5, 5]] })).unwrap();
    s.execute("new", &json!({ "startup": true, "locale": "es-ES" })).unwrap();
    assert_eq!(s.docs.len(), 1, "nothing added");
    assert_eq!(units_of(&s), (1, 0), "the person's drawing keeps its units");
    assert_eq!(s.doc().unwrap().model.len(), 1);

    // A command in progress is not pulled from under the person either.
    let mut s = Session::new();
    s.start("line").unwrap();
    s.execute("new", &json!({ "startup": true, "units": "metric" })).unwrap();
    assert_eq!(units_of(&s), (1, 0));

    // With no drawing open (the Start page), startup opens one.
    let mut s = Session::empty();
    s.execute("new", &json!({ "startup": true, "locale": "de-DE" })).unwrap();
    assert_eq!(s.docs.len(), 1);
    assert_eq!(units_of(&s), (4, 1));
}

#[test]
fn typing_with_no_drawing_open_gives_one_human_message() {
    let mut s = Session::empty();
    // The command line sends each space-separated value on its own, as typed.
    let mut errors = Vec::new();
    for tok in ["line", "0,0", "5,5", ""] {
        if let Err(e) = s.cmdline(tok) {
            errors.push(e.to_string());
        }
    }
    assert_eq!(errors.len(), 1, "{errors:?}");
    let msg = &errors[0];
    assert!(msg.contains("start a new drawing or open one"), "{msg}");
    assert!(!msg.contains('`') && !msg.contains("unknown command") && !msg.contains("not available"), "{msg}");
    // The whole line at once: still one message.
    let mut s = Session::empty();
    let e = s.cmdline("circle 0,0 5").unwrap_err().to_string();
    assert!(e.starts_with("Circle needs a drawing"), "{e}");
    assert!(s.cmdline("10,10").is_ok(), "already told");
    // A word that is not a command is still reported.
    assert!(matches!(s.cmdline("nosuchcommand"), Err(EngineError::UnknownCommand(_))));
    // Once a drawing is open, the coordinates go back to being answers or reported.
    s.execute("new", &Value::Null).unwrap();
    s.cmdline("line").unwrap();
    s.cmdline("0,0").unwrap();
    s.cmdline("5,5").unwrap();
    s.cmdline("").unwrap();
    assert_eq!(s.doc().unwrap().model.len(), 1);
}

#[test]
fn delete_with_nothing_selected_is_silent_and_changes_nothing() {
    let mut s = Session::new();
    s.set_recording(true);
    s.execute("line", &json!({ "points": [[0, 0], [5, 5]] })).unwrap();
    let _ = s.take_committed();
    let log = s.log.len();
    let undo = s.state().unwrap().undo.len();
    let r = s.execute("erase.selection", &json!({})).unwrap();
    assert_eq!(r["erased"], 0);
    assert_eq!(s.log.len(), log, "no message");
    assert_eq!(s.state().unwrap().undo.len(), undo, "no empty undo step");
    assert!(s.take_committed().is_empty());
    assert_eq!(s.doc().unwrap().model.len(), 1);
    // The registry no longer greys Clear out for an empty selection.
    let info = bidcad_engine::find_command("erase.selection").unwrap().info(&s);
    assert!(info.enabled, "{info:?}");
    // With a selection, Delete erases it.
    s.execute("selectall", &json!({})).unwrap();
    assert_eq!(s.execute("erase.selection", &json!({})).unwrap()["erased"], 1);
    assert!(s.doc().unwrap().model.is_empty());
}

#[test]
fn erase_with_nothing_selected_prompts_for_objects() {
    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [5, 5]] })).unwrap();
    for name in ["erase", "delete", "e"] {
        s.cmdline(name).unwrap();
        let prompt = s.current_prompt().map(|p| p.message).unwrap_or_default();
        assert!(prompt.starts_with("Select objects"), "{name}: {prompt}");
        s.cancel();
    }
}
