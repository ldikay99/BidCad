//! A sheet that the test writes comes back as what was drawn.

use std::fmt::Write as _;

use bidcad_geom::Vec2;
use bidcad_pdf::plan::{Plan, PlanObject, PlanStyle, Shape};
use bidcad_pdf::{Document, PdfDoubtCode, PdfImportOptions, PdfLayers, PdfPart, PdfSure};

use crate::make::{self, words};

fn plan(file: Vec<u8>, o: &PdfImportOptions) -> Plan {
    Document::open(file, None).unwrap().plan(1, o, &mut |_| true).unwrap()
}
fn simple(content: &str) -> Plan {
    plan(make::sheet(content), &PdfImportOptions::default())
}
fn line(x: f64, y: f64, u: f64, v: f64) -> String {
    format!("{x} {y} m {u} {v} l S\n")
}
/// A dimension as programs draw it: line, two lines across, and the text over its middle.
fn dimension(x: f64, y: f64, long: f64, text: &str) -> String {
    let mut c = line(x, y, x + long, y) + &line(x, y - 12.0, x, y + 4.0) + &line(x + long, y - 12.0, x + long, y + 4.0);
    c += &words(x + long / 2.0 - 2.5 * text.len() as f64, y + 3.0, 10.0, text);
    c
}
fn texts(p: &Plan) -> Vec<&str> {
    p.objects.iter().filter_map(|o| if let Shape::Text { text, .. } = &o.shape { Some(text.as_str()) } else { None }).collect()
}
fn layer<'a>(p: &'a Plan, o: &PlanObject) -> &'a str {
    &p.layers[usize::from(o.layer)].name
}
fn of_text<'a>(p: &'a Plan, t: &str) -> &'a PlanObject {
    p.objects.iter().find(|o| matches!(&o.shape, Shape::Text { text, .. } if text == t)).unwrap_or_else(|| panic!("{t}: {:?}", texts(p)))
}

#[test]
fn lines_circles_dashes_and_areas() {
    let k = 0.552_284_75 * 50.0;
    let mut c = String::from("0 G 1.417 w\n400 400 300 200 re S\n");
    // A circle, of four curves.
    writeln!(
        c,
        "0.5 w 650 800 m 650 {} {} 850 600 850 c {} 850 550 {} 550 800 c 550 {} {} 750 600 750 c {} 750 650 {} 650 800 c S",
        800.0 + k,
        600.0 + k,
        600.0 - k,
        800.0 + k,
        800.0 - k,
        600.0 - k,
        600.0 + k,
        800.0 - k
    )
    .unwrap();
    // A line in three pieces, one of them twice; a line of dashes; one with a dash pattern.
    c += &(line(100.0, 100.0, 200.0, 100.0)
        + &line(200.0, 100.0, 300.0, 100.0)
        + &line(100.0, 100.0, 200.0, 100.0)
        + &line(300.0, 100.0, 350.0, 100.0));
    for i in 0..20 {
        c += &line(100.0 + 12.0 * f64::from(i), 60.0, 108.0 + 12.0 * f64::from(i), 60.0);
    }
    c += "[6 3] 0 d 100 20 m 400 20 l S [] 0 d\n";
    // A red wall, a line that is a narrow area, and a white cover over a line that is not seen.
    c += "1 0 0 rg 800 400 40 300 re f 0 g 900 400 300 1 re f\n 0 0 1 RG 1010 510 m 1050 550 l S 1 g 1000 500 100 100 re f\n";
    let p = simple(&c);
    let one = |f: &dyn Fn(&Shape) -> bool| {
        let all: Vec<&PlanObject> = p.objects.iter().filter(|o| f(&o.shape)).collect();
        assert_eq!(all.len(), 1, "{:#?}", p.objects);
        all[0]
    };
    let rect = one(&|s| matches!(s, Shape::Poly { corners, closed: true } if corners.len() == 4));
    assert_eq!(layer(&p, rect), "PDF Black 0.50 mm");
    one(&|s| matches!(s, Shape::Circle(c, r) if c.near(Vec2::new(600.0, 800.0), 0.05) && (r - 50.0).abs() < 0.05));
    let along = |y: f64, from: f64, to: f64| move |s: &Shape| matches!(s, Shape::Line(a, b) if (a.y - y).abs() < 0.01 && (a.x.min(b.x) - from).abs() < 0.01 && (a.x.max(b.x) - to).abs() < 0.01);
    one(&along(100.0, 100.0, 350.0));
    let dash = |o: &PlanObject| match o.dash {
        PlanStyle::Dash(n) => p.dashes[usize::from(n)].lengths.clone(),
        PlanStyle::Layer => p.layers[usize::from(o.layer)].dash.map(|n| p.dashes[usize::from(n)].lengths.clone()).unwrap_or_default(),
        PlanStyle::Solid => Vec::new(),
    };
    let near = |a: Vec<f64>, b: [f64; 2]| a.len() == 2 && (a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05;
    assert!(near(dash(one(&along(60.0, 100.0, 336.0))), [8.0, 4.0]));
    assert!(near(dash(one(&along(20.0, 100.0, 400.0))), [6.0, 3.0]));
    let wall = one(&|s| matches!(s, Shape::Fill(_)));
    assert_eq!(layer(&p, wall), "PDF Fill red");
    one(&along(400.5, 900.0, 1200.0));
    assert_eq!((p.covers, p.joined, p.repeated), (1, 2 + 19, 1), "the blue line is under the cover");
    assert!(!p.objects.iter().any(|o| o.color == Some([0, 0, 255])) && !p.layers.iter().any(|l| l.name.contains("Blue")));
}

#[test]
fn what_is_outside_a_window_does_not_come_in() {
    let p = simple("q 100 100 200 200 re W n 0 200 m 1000 200 l S 500 500 m 600 600 l S Q 700 700 m 800 800 l S");
    let lines: Vec<&Shape> = p.objects.iter().map(|o| &o.shape).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().any(|s| matches!(s, Shape::Line(a, b) if (a.dist(*b) - 200.0).abs() < 0.1)));
}

#[test]
fn texts_keep_their_place_height_turn_and_paragraphs() {
    let mut c = words(500.0, 500.0, 20.0, "KITCHEN");
    c += "BT /F1 10 Tf 0 1 -1 0 700 300 Tm (12'-6\") Tj ET\n";
    c += &(words(900.0, 640.0, 9.0, "All walls are of concrete")
        + &words(900.0, 628.0, 9.0, "blocks, plastered on")
        + &words(900.0, 616.0, 9.0, "both sides."));
    let p = simple(&c);
    let Shape::Text { at, height, turn, .. } = &of_text(&p, "KITCHEN").shape else { panic!() };
    assert!(at.near(Vec2::new(500.0, 500.0), 0.01) && (13.5..15.0).contains(height) && *turn == 0.0, "{height}");
    // The encoding of the font has a typographer's mark there.
    let Shape::Text { at, turn, .. } = &of_text(&p, "12\u{2019}-6\"").shape else { panic!() };
    assert!(at.near(Vec2::new(700.0, 300.0), 0.01) && (turn - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
    let words: Vec<&Vec<String>> =
        p.objects.iter().filter_map(|o| if let Shape::Words { lines, .. } = &o.shape { Some(lines) } else { None }).collect();
    assert_eq!(words, [&vec!["All walls are of concrete".to_string(), "blocks, plastered on".into(), "both sides.".into()]]);
}

/// Two views of different scale, each with dimensions, and a title block.
fn two_views() -> String {
    let mut c = String::from("0 G 0.7 w\n");
    // A plan at 1/4" = 1'-0": 40 feet are 720 points.
    c += "300 700 720 480 re S\n";
    c += &(dimension(300.0, 1220.0, 720.0, "40'-0\"") + &dimension(300.0, 1250.0, 360.0, "20'-0\"") + &dimension(660.0, 1250.0, 360.0, "20'-0\""));
    c += &(words(300.0, 640.0, 16.0, "FLOOR PLAN") + &words(300.0, 622.0, 10.0, "SCALE: 1/4\" = 1'-0\""));
    // A detail at 1" = 1'-0": 2 feet are 144 points.
    c += "1500 800 144 100 re S\n";
    c += &(dimension(1500.0, 930.0, 144.0, "2'-0\"") + &dimension(1500.0, 950.0, 72.0, "1'-0\"") + &dimension(1572.0, 950.0, 72.0, "12\""));
    c += &(words(1500.0, 740.0, 16.0, "WALL DETAIL") + &words(1500.0, 722.0, 10.0, "SCALE: 1\" = 1'-0\""));
    c += &(line(2250.0, 40.0, 2250.0, 1690.0) + "40 40 2510 1650 re S\n");
    c += &(words(2300.0, 420.0, 8.0, "SHEET TITLE") + &words(2300.0, 390.0, 20.0, "GROUND FLOOR"));
    c += &(words(2300.0, 300.0, 8.0, "SHEET NUMBER") + &words(2300.0, 240.0, 50.0, "A-101"));
    c
}

#[test]
fn every_view_has_its_own_scale_checked_with_its_dimensions() {
    let p = simple(&two_views());
    assert_eq!(p.name, "A-101 GROUND FLOOR");
    let v: Vec<_> = p.views.iter().map(|v| (v.title.as_deref(), v.ratio, v.sure, v.agree, v.disagree)).collect();
    assert_eq!(v, [(Some("FLOOR PLAN"), 48.0, PdfSure::Sure, 3, 0), (Some("WALL DETAIL"), 12.0, PdfSure::Sure, 3, 0)], "{:#?}", p.views);
    // The wall is 40 feet, the detail 2.
    let wide = |w: f64| {
        let o = p.objects.iter().find(|o| matches!(o.shape, Shape::Poly { .. }) && (o.shape.bounds().width() - w).abs() < 0.01).unwrap();
        o.shape.bounds().width() * p.views[usize::from(o.view)].factor()
    };
    assert!((wide(720.0) - 480.0).abs() < 1e-6 && (wide(144.0) - 24.0).abs() < 1e-6);
    assert_eq!(layer(&p, of_text(&p, "A-101")), "PDF Title block");
    assert_eq!(layer(&p, of_text(&p, "FLOOR PLAN")), "PDF Text");
    assert!(p.doubts.is_empty(), "{:?}", p.doubts);
}

/// A loose symbol and a letter at the edge of the plan, nearer to the caption of the detail behind the line.
#[test]
fn a_line_that_parts_the_sheet_keeps_its_views_apart() {
    let loose = "1340 760 20 20 re S\n".to_owned() + &words(1340.0, 860.0, 10.0, "SD");
    let view = |c: &str| {
        let p = simple(c);
        assert_eq!(p.views.iter().map(|v| v.ratio).collect::<Vec<_>>(), [48.0, 12.0]);
        let symbol = p.objects.iter().find(|o| matches!(o.shape, Shape::Poly { .. }) && (o.shape.bounds().width() - 20.0).abs() < 0.01).unwrap();
        [symbol.view, of_text(&p, "SD").view, of_text(&p, "WALL DETAIL").view]
    };
    assert_eq!(view(&(two_views() + &loose + &line(1400.0, 40.0, 1400.0, 1690.0))), [0, 0, 1]);
}

/// A thing in the middle of the plan that touches none of its lines, nearer to the caption of the detail.
#[test]
fn a_loose_thing_in_a_plan_is_of_the_plan() {
    let c = two_views().replace("300 700 720 480 re S\n", "300 700 1080 480 re S\n") + "1300 760 20 20 re S\n";
    let p = simple(&c);
    let symbol = p.objects.iter().find(|o| matches!(o.shape, Shape::Poly { .. }) && (o.shape.bounds().width() - 20.0).abs() < 0.01).unwrap();
    assert_eq!(p.views[usize::from(symbol.view)].ratio, 48.0, "{:#?}", p.views);
}

/// Two views 15 points apart, and a loose thing in the first that is nearer to the caption of the second.
#[test]
fn views_side_by_side_are_two() {
    let mut c = String::from("0 G 0.7 w\n300 700 720 480 re S\n990 760 20 20 re S\n1035 700 144 100 re S\n");
    c += &(words(300.0, 640.0, 16.0, "FLOOR PLAN") + &words(300.0, 622.0, 10.0, "SCALE: 1/4\" = 1'-0\""));
    c += &(words(1040.0, 640.0, 16.0, "WALL DETAIL") + &words(1040.0, 622.0, 10.0, "SCALE: 1\" = 1'-0\""));
    let p = simple(&c);
    let ratio = |w: f64| {
        let o = p.objects.iter().find(|o| matches!(o.shape, Shape::Poly { .. }) && (o.shape.bounds().width() - w).abs() < 0.01).unwrap();
        p.views[usize::from(o.view)].ratio
    };
    assert_eq!([ratio(720.0), ratio(20.0), ratio(144.0)], [48.0, 48.0, 12.0], "{:#?}", p.views);
    assert_eq!(["FLOOR PLAN", "WALL DETAIL"].map(|t| p.views[usize::from(of_text(&p, t).view)].ratio), [48.0, 12.0]);
}

/// A table of rooms right under the caption of a plan, with lengths in it.
fn plan_over_a_table(caption: &str) -> String {
    let mut c = String::from("0 G 0.7 w\n300 700 720 480 re S\n");
    c += &(words(300.0, 640.0, 16.0, "FLOOR PLAN") + &words(300.0, 622.0, 8.0, caption) + &words(520.0, 622.0, 8.0, "SEEN FROM ABOVE"));
    for row in 0..8 {
        let y = 600.0 - 20.0 * f64::from(row);
        c += &line(300.0, y, 700.0, y);
        if row < 7 {
            c += &(words(320.0, y - 14.0, 8.0, "BEDROOM") + &words(520.0, y - 14.0, 8.0, "9'-2\""));
        }
    }
    for x in [300.0, 480.0, 700.0] {
        c += &line(x, 460.0, x, 600.0);
    }
    c += &(line(2250.0, 40.0, 2250.0, 1690.0) + "40 40 2510 1650 re S\n");
    c += &(words(2300.0, 300.0, 8.0, "SHEET NUMBER") + &words(2300.0, 240.0, 50.0, "A-101"));
    c + &(words(2300.0, 180.0, 6.0, "SCALE") + &words(2300.0, 160.0, 10.0, "3/8\" = 1'-0\""))
}

#[test]
fn lengths_in_a_table_are_no_dimensions_and_a_caption_is_no_name_of_a_table() {
    let v = &simple(&plan_over_a_table("SCALE: 1/4\" = 1'-0\"")).views[0];
    assert_eq!((v.title.as_deref(), v.ratio, v.agree, v.disagree), (Some("FLOOR PLAN"), 48.0, 0, 0));
    // Room numbers in boxes of one size tell no scale, and a word near the table is not its name.
    let mut c = plan_over_a_table("SCALE: 1/4\" = 1'-0\"") + &words(560.0, 645.0, 12.0, "ENTRANCE");
    for (i, n) in ["101", "102", "103", "104"].into_iter().enumerate() {
        let x = 350.0 + 150.0 * i as f64;
        c += &(format!("{x} 900 30 14 re S\n") + &words(x + 5.0, 903.0, 10.0, n));
    }
    let v = &simple(&c).views[0];
    assert_eq!((v.title.as_deref(), v.ratio, v.sure), (Some("FLOOR PLAN"), 48.0, PdfSure::Likely));
    // Without a note of its own the scale in the title block counts.
    let v = &simple(&plan_over_a_table("NORTH IS UP")).views[0];
    assert_eq!((v.ratio, v.sure), (32.0, PdfSure::Likely));
}

#[test]
fn only_what_is_under_another_area_is_hidden() {
    let fills = |c: &str| simple(c).objects.iter().filter(|o| matches!(o.shape, Shape::Fill(_))).count();
    // The same area in another color over it, and a larger one.
    assert_eq!(fills("0 g 300 300 200 100 re f 1 0 0 rg 300 300 200 100 re f"), 1);
    assert_eq!(fills("0 g 300 300 200 100 re f 1 0 0 rg 290 290 220 120 re f"), 1);
    // A frame: a white area a little smaller on a black one.
    assert_eq!(fills("0 g 300 300 200 100 re f 1 g 300.5 300.5 199 99 re f"), 2);
    // White shows on the dark area that is right under it, not on a white one between them.
    assert_eq!(fills("0 g 300 300 200 100 re f 1 g 320 320 50 50 re f 330 330 9 9 re f"), 2);
    assert_eq!(fills("1 g 300 300 200 100 re f 0 g 320 320 50 50 re f 1 g 330 330 9 9 re f"), 2);
}

#[test]
fn parts_can_be_left_out_or_stay_together() {
    let without = plan(make::sheet(&two_views()), &PdfImportOptions { leave_out: vec![PdfPart::TitleBlock], ..PdfImportOptions::default() });
    assert!(!texts(&without).contains(&"A-101") && texts(&without).contains(&"FLOOR PLAN"));
    let together = plan(make::sheet(&two_views()), &PdfImportOptions { separate: false, layers: PdfLayers::One, ..PdfImportOptions::default() });
    assert_eq!(together.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["PDF"]);
    let given = plan(make::sheet(&two_views()), &PdfImportOptions { scale: Some("1:50".into()), ..PdfImportOptions::default() });
    assert!(given.views.iter().all(|v| v.ratio == 50.0 && v.sure == PdfSure::Sure));
}

#[test]
fn a_scale_that_the_dimensions_deny_and_one_that_is_missing() {
    let sheet = |note: &str, k: f64| {
        let mut c = String::from("300 700 720 480 re S\n");
        c += &(dimension(300.0, 1220.0, 720.0 * k, "40'-0\"")
            + &dimension(300.0, 1250.0, 360.0 * k, "20'-0\"")
            + &dimension(300.0, 1280.0, 180.0 * k, "10'-0\""));
        simple(&(c + &words(300.0, 640.0, 16.0, "FLOOR PLAN") + &words(300.0, 622.0, 10.0, note)))
    };
    let p = sheet("SCALE: 1/8\" = 1'-0\"", 1.0);
    assert_eq!((p.views[0].ratio, p.views[0].sure, p.views[0].disagree), (96.0, PdfSure::Doubtful, 3));
    assert!(p.doubts.iter().any(|d| d.about == "scale" && d.message.contains("1/4\" = 1'-0\"") && d.objects.len() == 3), "{:?}", p.doubts);
    let d = &p.doubts[0];
    let values: Vec<_> = d.values.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let said = [("count", "3"), ("of", "3"), ("other", "1/4\" = 1'-0\""), ("view", "FLOOR PLAN"), ("written", "1/8\" = 1'-0\"")];
    assert_eq!((d.code, values.as_slice()), (Some(PdfDoubtCode::ScaleDiffers), said.as_slice()));
    let p = sheet("SEE NOTES", 1.0);
    assert_eq!((p.views[0].ratio, p.views[0].sure, p.views[0].agree), (48.0, PdfSure::Likely, 3));
    let p = simple("300 700 720 480 re S");
    assert_eq!((p.views[0].ratio, p.views[0].sure), (1.0, PdfSure::Unknown));
    assert_eq!((p.doubts[0].about.as_str(), p.doubts[0].code, p.doubts[0].values.len()), ("scale", Some(PdfDoubtCode::ScaleMissing), 0));
}

#[test]
fn layers_of_the_file_are_kept() {
    let more = [b"<< /Type /OCG /Name (A-WALL) >>".to_vec(), b"<< /Type /OCG /Name (A-DOOR) >>".to_vec()];
    let c = "/OC /P1 BDC 100 100 m 400 100 l S EMC /OC /P2 BDC 1 0 0 RG 100 200 m 400 200 l S EMC";
    let file = |o: &PdfImportOptions| {
        let f =
            make::sheets((2592.0, 1728.0), &[c], "/Properties << /P1 4 0 R /P2 5 0 R >>", "/OCProperties << /OCGs [4 0 R 5 0 R] /D << >> >>", &more);
        assert_eq!(Document::open(f.clone(), None).unwrap().layers(), ["A-WALL", "A-DOOR"]);
        let p = plan(f, o);
        p.layers.iter().map(|l| (l.name.clone(), l.color)).collect::<Vec<_>>()
    };
    assert_eq!(file(&PdfImportOptions::default()), [("A-WALL".to_string(), [0; 3]), ("A-DOOR".into(), [255, 0, 0])]);
    let by_color = file(&PdfImportOptions { layers: PdfLayers::Color, ..PdfImportOptions::default() });
    assert_eq!(by_color[1].0, "PDF Red 0.35 mm");
}

#[test]
fn a_picture_comes_with_its_pixels() {
    let image = make::stream("/Type /XObject /Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray", &[0, 255, 255, 0]);
    let file = make::sheets((612.0, 792.0), &["200 0 0 100 50 60 cm /Im Do"], "/XObject << /Im 4 0 R >>", "", &[image]);
    let p = plan(file, &PdfImportOptions::default());
    let [PlanObject { shape: Shape::Picture { at, across, down, picture: 0 }, .. }] = &p.objects[..] else { panic!("{:?}", p.objects) };
    assert!(at.near(Vec2::new(50.0, 160.0), 1e-6) && across.near(Vec2::new(200.0, 0.0), 1e-6) && down.near(Vec2::new(0.0, -100.0), 1e-6));
    assert_eq!((p.pictures[0].width, p.pictures[0].height), (2, 2));
    assert!(p.pictures[0].png.starts_with("iVBORw0KGgo"));
}

#[test]
fn a_plan_can_be_packed_and_what_is_no_plan_is_refused() {
    let p = simple(&two_views());
    let packed = bidcad_pdf::plan::pack(std::slice::from_ref(&p)).unwrap();
    assert_eq!(bidcad_pdf::plan::unpack(&packed).unwrap(), [p]);
    assert!(bidcad_pdf::plan::unpack(b"nothing").is_err());
}
