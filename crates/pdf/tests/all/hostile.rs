//! Conversion of files that were damaged or made to hurt: an error or a poorer plan, never a fault or endless work.

use std::fmt::Write as _;

use bidcad_geom::Vec2;
use bidcad_pdf::plan::{self, Plan, Shape};
use bidcad_pdf::{Document, PdfImportOptions, PdfPart};

use crate::make::{self, words};

fn convert(file: Vec<u8>) -> Option<Plan> {
    Document::open(file, None).ok()?.plan(1, &PdfImportOptions::default(), &mut |_| true).ok()
}

/// Every number of a plan can be drawn, and the plan can be handed over.
fn sound(p: &Plan) {
    let ok = |v: Vec2| assert!(v.is_finite() && v.x.abs() < 1e9 && v.y.abs() < 1e9, "{v:?}");
    for o in &p.objects {
        match &o.shape {
            Shape::Line(a, b) => [*a, *b].into_iter().for_each(ok),
            Shape::Poly { corners, .. } => corners.iter().for_each(|c| ok(c.0)),
            Shape::Curve(c) => c.iter().copied().for_each(ok),
            Shape::Circle(c, r) | Shape::Arc(c, r, ..) => ok(*c + Vec2::new(*r, 0.0)),
            Shape::Fill(r) => r.iter().flatten().for_each(|c| ok(c.0)),
            Shape::Text { at, height, .. } => ok(*at + Vec2::new(*height, 0.0)),
            _ => {}
        }
    }
    for v in &p.views {
        assert!(v.ratio.is_finite() && v.ratio > 0.0 && v.area.is_finite(), "{v:?}");
    }
    let packed = plan::pack(std::slice::from_ref(p)).unwrap();
    assert_eq!(plan::unpack(&packed).unwrap()[0].objects.len(), p.objects.len());
}

/// A bit of everything.
fn sheet() -> Vec<u8> {
    let mut c = String::from("q 100 100 2000 1400 re W n 0.5 w\n300 700 720 480 re S\n1 0 0 RG [6 3] 0 d 300 600 m 1500 600 l S [] 0 d\n");
    for i in 0..40 {
        let _ = writeln!(c, "{} 900 m {} 930 l S", 400 + 6 * i, 403 + 6 * i);
    }
    c += "0 g 300 700 m 1020 700 l 1020 710 l f 300 700 m 300 710 l 1020 710 l f\n650 800 m 650 850 600 850 550 800 c S Q\n";
    c += &(words(300.0, 640.0, 16.0, "FLOOR PLAN") + &words(300.0, 622.0, 10.0, "SCALE: 1/4\" = 1'-0\"") + &words(600.0, 1190.0, 10.0, "40'-0\""));
    c += &(words(2300.0, 300.0, 8.0, "SHEET NUMBER") + &words(2300.0, 240.0, 50.0, "A-101"));
    make::sheet(&c)
}

#[test]
fn cut_and_changed_files() {
    let whole = sheet();
    sound(&convert(whole.clone()).unwrap());
    for n in (0..whole.len()).step_by(61) {
        if let Some(p) = convert(whole[..n].to_vec()) {
            sound(&p);
        }
    }
    for k in 0..400usize {
        let mut b = whole.clone();
        for j in 0..1 + k % 9 {
            let i = (k * 7919 + j * 104_729) % b.len();
            b[i] = if k % 2 == 0 { b"0123456789.-"[(k + j) % 12] } else { (k * 31 + j * 17) as u8 };
        }
        if let Some(p) = convert(b) {
            sound(&p);
        }
    }
}

#[test]
fn numbers_out_of_all_measure() {
    let odd = ["1e30", "-99999999999999999999", "3.4e38", "0.0000000000001", "0", "-7", "2147483648", "nan", "."];
    for (i, a) in odd.iter().enumerate() {
        for b in &odd {
            let c = format!(
                "q {a} w [{b} {a}] {b} d {a} {b} m 50 60 l {b} {a} l S Q\n{a} {b} {b} {a} re f\n{a} 0 0 {b} {b} {a} re B*\n\
                 1 1 m {a} {b} {b} {a} 9 9 c S\nq {a} 0 0 {b} {a} {b} cm 0 0 m 10 10 l 0 10 l h B Q\nq {b} {b} {b} {b} 0 0 cm 0 0 9 9 re S Q\n\
                 BT /F1 {a} Tf {b} Tz {a} Tc {b} 0 0 {a} {a} {b} Tm (12'-6\") Tj ET\nq {a} {b} {b} {a} re W n 0 0 99 99 re f Q\n10 10 m 90 90 l S\n"
            );
            for size in [(612.0, 792.0), (1.0 + 1e5 * i as f64, 3.0)] {
                if let Some(p) = convert(make::sheets(size, &[&c], "", "", &[])) {
                    sound(&p);
                }
            }
        }
    }
}

/// Lines over each other, in a row, and all through one point: what is compared with its neighbours.
#[test]
fn many_pieces_in_a_row() {
    let mut c = String::from("0.5 w\n");
    for i in 0..30_000 {
        let _ = writeln!(c, "{} 100 m {} 100 l S", 100.0 + 0.05 * f64::from(i), 100.02 + 0.05 * f64::from(i));
    }
    sound(&convert(make::sheet(&c)).unwrap());
}

#[test]
fn many_lines_through_one_point() {
    let mut c = String::from("0.5 w\n");
    for i in 0..30_000 {
        let t = f64::from(i) * 0.000_2;
        let _ = writeln!(c, "800 800 m {:.3} {:.3} l S", 800.0 + 500.0 * t.cos(), 800.0 + 500.0 * t.sin());
    }
    sound(&convert(make::sheet(&c)).unwrap());
}

#[test]
fn one_line_many_times() {
    let p = convert(make::sheet(&("0.5 w\n".to_string() + &"900 300 m 1100 300 l S\n".repeat(30_000)))).unwrap();
    sound(&p);
    assert!(p.repeated == 29_999 && p.objects.len() == 1, "{} {}", p.repeated, p.objects.len());
}

/// A fan of triangles, each of them an area of its own.
#[test]
fn many_areas_side_by_side() {
    let mut c = String::new();
    for i in 0..20_000 {
        let (a, b) = (f64::from(i) * 0.000_3, f64::from(i + 1) * 0.000_3);
        let at = |t: f64| format!("{:.3} {:.3} l", 1500.0 + 300.0 * t.cos(), 800.0 + 300.0 * t.sin());
        let _ = writeln!(c, "1500 800 m {} {} f", at(a), at(b));
    }
    sound(&convert(make::sheet(&c)).unwrap());
}

#[test]
fn one_area_many_times() {
    let p = convert(make::sheet(&"100 100 300 200 re f\n".repeat(30_000))).unwrap();
    sound(&p);
    assert_eq!(p.objects.len(), 1);
}

/// The same with white ones on a dark one, and with each a little beside the last.
#[test]
fn areas_in_piles() {
    let white = format!("0 g 50 50 900 900 re f 1 g {}", "100 100 300 200 re f\n".repeat(30_000));
    sound(&convert(make::sheet(&white)).unwrap());
    let mut moved = String::new();
    for i in 0..30_000 {
        let _ = writeln!(moved, "{:.3} {:.3} 300 200 re f", 100.0 + 0.005 * f64::from(i), 100.0 + 0.003 * f64::from(i));
    }
    sound(&convert(make::sheet(&moved)).unwrap());
}

/// Long lines, each a little further than the last: every one lies on nearly all others.
#[test]
fn stairs_of_long_lines() {
    let mut c = String::from("0.5 w\n");
    for i in 0..30_000 {
        let (x, y) = (100.0 + 0.01 * f64::from(i), 100.0 + 0.000_1 * f64::from(i));
        let _ = writeln!(c, "{x} {y} m {} {y} l S", x + 800.0);
    }
    sound(&convert(make::sheet(&c)).unwrap());
}

#[test]
fn many_texts_on_one_place() {
    sound(&convert(make::sheet(&words(300.0, 500.0, 10.0, "12'-6\"").repeat(3_000))).unwrap());
}

/// Every one could be the heading of what stands under it.
#[test]
fn a_sheet_full_of_headings() {
    let mut c = String::new();
    for i in 0..6_000 {
        let (x, y) = (60.0 + 60.0 * f64::from(i % 40), 1650.0 - 10.0 * f64::from(i / 40));
        c += &words(x, y, 8.0, if i % 3 == 0 { "NOTES" } else { "1. A" });
    }
    sound(&convert(make::sheet(&c)).unwrap());
}

/// One dash after the other on a long way: the pattern is kept, it is not drawn dash by dash.
#[test]
fn endless_dashes() {
    let p = convert(make::sheet("[0.0001 0.0001] 0 d 0 100 m 2500 100 l S")).unwrap();
    sound(&p);
    assert!(p.objects.len() < 5, "{}", p.objects.len());
}

#[test]
fn it_can_be_stopped_at_any_moment() {
    let d = Document::open(sheet(), None).unwrap();
    let all = PdfImportOptions { leave_out: vec![PdfPart::Pictures], ..PdfImportOptions::default() };
    let mut asked = 0;
    d.plan(1, &all, &mut |_| {
        asked += 1;
        true
    })
    .unwrap();
    assert!(asked > 2);
    for n in 0..asked {
        let mut left = n;
        let e = d
            .plan(1, &all, &mut |_| {
                left -= 1;
                left >= 0
            })
            .unwrap_err();
        assert_eq!(e.code(), "stopped", "after {n} of {asked}");
    }
    assert_eq!(d.plan(2, &all, &mut |_| true).unwrap_err().code(), d.plan(0, &all, &mut |_| true).unwrap_err().code());
}
