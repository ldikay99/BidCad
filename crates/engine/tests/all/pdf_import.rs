//! PDF.IMPORT and PDF.SCALE: a converted sheet (a stand-in for the reader's) becomes objects of the drawing.

use std::f64::consts::FRAC_PI_2;

use bidcad_engine::Session;
use bidcad_engine::cmd::file::base64_encode;
use bidcad_engine::doc::geom::{Bounds2, Vec2};
use bidcad_engine::doc::{EntityKind, Handle};
use bidcad_pdf::plan::*;
use bidcad_pdf::{PdfDoubtCode, PdfPart, PdfSure};
use serde_json::{Value, json};

use super::pdf_plans::{call, install};
use crate::support::TempDir;

fn object(shape: Shape) -> PlanObject {
    PlanObject { layer: 0, view: 1, color: None, weight: None, dash: PlanStyle::Layer, clear: 0, shape }
}

/// A sheet of 36 x 24 inches with a plan at 1/4" = 1'-0" and a title block at the size of the paper.
pub fn plan(sheet: u32) -> Plan {
    let v = Vec2::new;
    let size = v(2592.0, 1728.0);
    let mut objects = vec![
        object(Shape::Line(v(100.0, 100.0), v(172.0, 100.0))),
        object(Shape::Poly { corners: vec![Corner(v(100.0, 200.0), 0.0), Corner(v(172.0, 200.0), 1.0)], closed: true }),
        object(Shape::Circle(v(300.0, 100.0), 18.0)),
        object(Shape::Arc(v(400.0, 100.0), 18.0, 0.0, FRAC_PI_2)),
        object(Shape::Curve(vec![v(0.0, 0.0), v(10.0, 30.0), v(20.0, 30.0), v(30.0, 0.0), v(40.0, -30.0), v(50.0, -30.0), v(60.0, 0.0)])),
        object(Shape::Fill(vec![vec![Corner(v(0.0, 0.0), 0.0), Corner(v(9.0, 0.0), 0.0), Corner(v(9.0, 9.0), 0.0)]])),
        object(Shape::Text { at: v(100.0, 300.0), text: "KITCHEN {1}".into(), height: 9.0, width: 80.0, turn: 0.0, font: 0 }),
        object(Shape::Words {
            at: v(100.0, 400.0),
            lines: vec!["ALL WALLS".into(), "ARE {OF} C:\\STONE".into()],
            height: 6.0,
            width: 90.0,
            spacing: 10.0,
            turn: 0.0,
            font: 1,
        }),
        object(Shape::Picture { at: v(500.0, 600.0), across: v(100.0, 0.0), down: v(0.0, -50.0), picture: 0 }),
    ];
    objects.push(PlanObject {
        layer: 1,
        view: 0,
        color: Some([255, 0, 0]),
        weight: Some(2.0),
        dash: PlanStyle::Dash(0),
        clear: 40,
        ..object(Shape::Line(v(2300.0, 40.0), v(2300.0, 1690.0)))
    });
    let paper = PlanView { title: None, ratio: 1.0, sure: PdfSure::Sure, area: Bounds2::new(Vec2::ZERO, size), ..PlanView::default() };
    let view = PlanView {
        title: Some("FLOOR PLAN".into()),
        scale: Some("1/4\" = 1'-0\"".into()),
        ratio: 48.0,
        sure: PdfSure::Sure,
        agree: 6,
        area: Bounds2::new(v(100.0, 100.0), v(1500.0, 1500.0)),
        from: v(100.0, 100.0),
        to: v(100.0, 0.0),
        ..PlanView::default()
    };
    Plan {
        sheet,
        name: format!("A-10{sheet} FLOOR/PLAN"),
        size,
        views: vec![paper, view],
        layers: vec![
            PlanLayer { name: "PDF Black 0.50 mm".into(), color: [0; 3], weight: Some(1.417), dash: None, part: None },
            PlanLayer { name: "PDF Title block".into(), color: [0, 90, 160], weight: None, dash: None, part: Some(PdfPart::TitleBlock) },
        ],
        dashes: vec![PlanDash { name: "Dashed 6-3".into(), lengths: vec![6.0, 3.0] }],
        fonts: vec![
            PlanFont { name: "Arial-BoldMT".into(), bold: true, ..PlanFont::default() },
            PlanFont { name: "TimesNewRoman".into(), serif: true, ..PlanFont::default() },
        ],
        objects,
        pictures: vec![PlanPicture { width: 4, height: 2, png: base64_encode(b"\x89PNG"), path: String::new() }],
        doubts: vec![PlanDoubt {
            objects: vec![1, 5, 999],
            ..PlanDoubt::new(PdfDoubtCode::LettersDrawn, "Some words are only shapes.").with("count", 3)
        }],
        ..Plan::default()
    }
}

fn name(dir: &TempDir) -> String {
    dir.join("house.pdf").to_string_lossy().to_string()
}
/// An import in a drawing of metric or imperial units, in a folder of its own for the pictures.
fn import(s: &mut Session, dir: &TempDir, more: Value) -> Result<Value, String> {
    install();
    let mut p = json!({ "data": base64_encode(b"%PDF-1.7"), "sheets": [1], "place": [0, 0], "name": name(dir) });
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call(s, "pdf.import", p)
}
fn session(units: &str) -> Session {
    let mut s = Session::new();
    s.execute("new", &json!({ "units": units })).unwrap();
    s
}
fn kinds(s: &Session) -> Vec<EntityKind> {
    s.doc().unwrap().model.iter().map(|e| e.kind.clone()).collect()
}

#[test]
fn a_sheet_comes_in_at_its_true_size() {
    let dir = TempDir::new("pdf-import");
    let mut s = session("imperial");
    let r = import(&mut s, &dir, json!({})).unwrap();
    let all = kinds(&s);
    assert_eq!(all.len(), 10, "{r}");
    // An inch of paper is 4 feet.
    let EntityKind::Line(l) = &all[0] else { panic!("{:?}", all[0]) };
    assert!((l.a.xy().dist(l.b.xy()) - 48.0).abs() < 1e-9 && l.a.xy().near(Vec2::new(100.0, 0.0), 1e-9), "{l:?}");
    let EntityKind::Circle(c) = &all[2] else { panic!() };
    assert!((c.radius - 12.0).abs() < 1e-9);
    let EntityKind::Spline(q) = &all[4] else { panic!() };
    assert_eq!((q.degree, q.control.len(), q.knots.len()), (3, 7, 11));
    // The curve goes through the joint of its two pieces.
    assert!(q.tessellate(1e-3).iter().any(|p| p.near(Vec2::new(100.0, 0.0) + Vec2::new(-70.0, -100.0) * (48.0 / 72.0), 0.05)));
    let EntityKind::Text(t) = &all[6] else { panic!() };
    assert_eq!((t.value.as_str(), t.style.as_str()), ("KITCHEN {1}", "PDF Sans bold"));
    assert!((t.height - 6.0).abs() < 1e-9);
    let EntityKind::MText(m) = &all[7] else { panic!() };
    assert!(m.contents.ends_with("ALL WALLS\\PARE \\{OF\\} C:\\\\STONE"), "{}", m.contents);
    let EntityKind::Image(i) = &all[8] else { panic!() };
    assert!((i.u.xy() * 4.0).near(Vec2::new(100.0 * 48.0 / 72.0, 0.0), 1e-9) && i.v.y > 0.0, "{i:?}");
    assert_eq!(std::fs::read(&i.path).unwrap(), b"\x89PNG");
    // The title block has the size of the paper.
    let EntityKind::Line(l) = &all[9] else { panic!() };
    assert!((l.a.xy().dist(l.b.xy()) - 1650.0 / 72.0).abs() < 1e-9);

    let sheet = &r["sheets"][0];
    assert_eq!(sheet["name"], "A-101 FLOOR PLAN");
    assert_eq!((sheet["objects"]["Line"].clone(), sheet["views"][1]["ratio"].clone()), (json!(2), json!(48.0)));
    assert_eq!(r["doubts"][0]["handles"].as_array().unwrap().len(), 2);
    assert_eq!((&r["doubts"][0]["code"], &r["doubts"][0]["values"]), (&json!("letters-drawn"), &json!({ "count": "3" })));
    let named = Handle::parse_hex(r["doubts"][0]["handles"][0].as_str().unwrap()).unwrap();
    assert!(matches!(s.doc().unwrap().entity(named).unwrap().kind, EntityKind::LwPolyline(_)));
    assert!(r["message"].as_str().unwrap().contains("6 dimensions agree"), "{}", r["message"]);
    let groups: Vec<_> = s.doc().unwrap().groups.iter().map(|g| (g.name.clone(), g.members.len(), g.selectable)).collect();
    assert_eq!(
        groups,
        [
            ("A-101 FLOOR PLAN".to_string(), 10, false),
            ("A-101 FLOOR PLAN - View".into(), 1, false),
            ("A-101 FLOOR PLAN - FLOOR PLAN".into(), 9, false)
        ]
    );
    // One undo takes all of it away.
    s.execute("undo", &json!({})).unwrap();
    assert!(kinds(&s).is_empty() && s.doc().unwrap().groups.is_empty() && !s.doc().unwrap().layers.iter().any(|l| l.name.starts_with("PDF")));
}

#[test]
fn a_metric_drawing_gets_metric_lengths() {
    let dir = TempDir::new("pdf-import-metric");
    let mut s = session("metric");
    import(&mut s, &dir, json!({})).unwrap();
    let EntityKind::Line(l) = &kinds(&s)[0] else { panic!() };
    let real = l.a.xy().dist(l.b.xy()) * bidcad_scene::metres_per_unit(s.doc().unwrap());
    assert!((real - 1.2192).abs() < 1e-9, "{real}");
}

#[test]
fn sheets_stand_side_by_side_and_use_the_same_layers() {
    let dir = TempDir::new("pdf-import-two");
    let mut s = session("imperial");
    let r = import(&mut s, &dir, json!({ "sheets": [1, 2] })).unwrap();
    let area = |n: usize| -> Vec<f64> {
        r["sheets"][n]["area"].as_array().unwrap().iter().flat_map(|p| p.as_array().unwrap()).map(|v| v.as_f64().unwrap()).collect()
    };
    assert!(area(1)[0] > area(0)[2], "{r}");
    assert_eq!(s.doc().unwrap().layers.iter().filter(|l| l.name.starts_with("PDF")).count(), 2);
    assert_eq!(s.doc().unwrap().linetypes.iter().filter(|l| l.name.starts_with("PDF")).count(), 1);
    // The same sheet again: beside the others, with a name of its own.
    let p = json!({ "data": base64_encode(b"%PDF-1.7"), "sheets": [1], "name": name(&dir) });
    let again = call(&mut s, "pdf.import", p).unwrap();
    assert_eq!(again["sheets"][0]["name"], "A-101 FLOOR PLAN (2)");
    assert!(again["sheets"][0]["area"][0][0].as_f64().unwrap() > area(1)[0], "beside what can be seen of the others");
}

#[test]
fn two_points_and_a_length_correct_the_scale_of_a_view() {
    let dir = TempDir::new("pdf-scale");
    let mut s = session("imperial");
    import(&mut s, &dir, json!({})).unwrap();
    let r = call(&mut s, "pdf.scale", json!({ "points": [[100, 0], [148, 0]], "length": "8'" })).unwrap();
    assert_eq!((r["name"].clone(), r["objects"].clone()), (json!("A-101 FLOOR PLAN - FLOOR PLAN"), json!(9)));
    assert!((r["factor"].as_f64().unwrap() - 2.0).abs() < 1e-9);
    let all = kinds(&s);
    let (EntityKind::Line(wall), EntityKind::Line(frame)) = (&all[0], &all[9]) else { panic!() };
    assert!((wall.b.x - 196.0).abs() < 1e-9 && (wall.a.x - 100.0).abs() < 1e-9);
    assert!((frame.a.xy().dist(frame.b.xy()) - 1650.0 / 72.0).abs() < 1e-9, "the title block stays");
    // The whole sheet by its name.
    let r = call(&mut s, "pdf.scale", json!({ "points": [[100, 0], [196, 0]], "length": 48, "name": "a-101 floor plan" })).unwrap();
    assert_eq!(r["objects"], json!(10));
    assert!((r["factor"].as_f64().unwrap() - 0.5).abs() < 1e-9);
    for (p, says) in [
        (json!({ "points": [[0, 0]], "length": 1 }), "`points`"),
        (json!({ "points": [[0, 0], [0, 0]], "length": 1 }), "`points`"),
        (json!({ "points": [[0, 0], [1, 0]] }), "`length`"),
        (json!({ "points": [[0, 0], [1, 0]], "length": -4 }), "`length`"),
        (json!({ "points": [[0, 0], [1, 0]], "length": 1, "name": "X" }), "A-101 FLOOR PLAN"),
        (json!({ "points": [[-9e6, 0], [-8e6, 0]], "length": 1 }), "A-101 FLOOR PLAN"),
    ] {
        let e = call(&mut s, "pdf.scale", p.clone()).unwrap_err();
        assert!(e.contains(says), "{p}: {e}");
    }
}

#[test]
fn a_plan_read_by_another_module_is_placed_and_a_damaged_one_refused() {
    let dir = TempDir::new("pdf-import-plan");
    let mut s = session("imperial");
    let put = |s: &Session, bytes: Vec<u8>| s.vfs.put("/imports/a.plan", bytes).unwrap();
    put(&s, pack(&[plan(1)]).unwrap());
    assert_eq!(call(&mut s, "pdf.import", json!({ "plan": "/imports/a.plan", "name": name(&dir) })).unwrap()["sheets"][0]["sheet"], 1);
    put(&s, b"rubbish".to_vec());
    assert!(call(&mut s, "pdf.import", json!({ "plan": "/imports/a.plan" })).unwrap_err().contains("damaged"));
    assert!(call(&mut s, "pdf.import", json!({ "plan": "/imports/none.plan" })).is_err());
    // Numbers that are none leave nothing behind.
    let mut bad = plan(1);
    bad.views[1].ratio = 1e300;
    let before = kinds(&s).len();
    put(&s, pack(&[bad]).unwrap());
    assert!(call(&mut s, "pdf.import", json!({ "plan": "/imports/a.plan", "name": name(&dir) })).is_err());
    assert_eq!(kinds(&s).len(), before);
}

#[test]
fn wrong_options_are_explained() {
    let dir = TempDir::new("pdf-import-options");
    let mut s = Session::new();
    for (p, says) in [
        (json!({ "sheets": [] }), "`sheets`"),
        (json!({ "scale": "large" }), "`scale`"),
        (json!({ "leaveOut": ["walls"] }), "options"),
        (json!({ "place": "nowhere" }), "`place`"),
    ] {
        let e = import(&mut s, &dir, p.clone()).unwrap_err();
        assert!(e.contains(says), "{p}: {e}");
    }
}
