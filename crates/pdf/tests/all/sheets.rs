use std::fmt::Write as _;

use bidcad_pdf::{Document, PdfError, PdfSheetKind, PdfStage};

use crate::make::{self, words};

fn open(b: Vec<u8>) -> Document {
    Document::open(b, None).unwrap()
}

/// A plan: many slanted lines, a view title with its scale, a title block.
fn plan(number: &str, title: &str) -> String {
    let mut c = String::from("0 G 1 w\n");
    for i in 0..60 {
        writeln!(c, "{} 300 m {} 900 l S", 200 + 20 * i, 260 + 20 * i).unwrap();
    }
    c += &words(200.0, 200.0, 14.0, "SCALE: 1/4\" = 1'-0\"");
    c += &words(2300.0, 420.0, 8.0, "SHEET TITLE");
    c += &words(2310.0, 370.0, 20.0, title);
    c += &words(2300.0, 300.0, 8.0, "SHEET NUMBER");
    c += &words(2310.0, 220.0, 60.0, number);
    c += &words(300.0, 1000.0, 10.0, "SEE 3/A-501");
    c
}

#[test]
fn lists_the_sheets_with_number_title_scale_and_kind() {
    let spec: String = (0..40).map(|i| words(72.0, 1600.0 - 20.0 * f64::from(i), 11.0, "Paint two coats on all interior walls.")).collect();
    let cover = words(300.0, 900.0, 60.0, "LAKE HOUSE");
    let (a, b) = (plan("A-101", "FLOOR PLAN"), plan("A-102", "ROOF PLAN"));
    let labels = "/PageLabels << /Nums [0 << /S /r >> 2 << /P (G-) /S /D /St 7 >>] >>";
    let d = open(make::sheets((2592.0, 1728.0), &[&a, &b, &spec, &cover, ""], "", labels, &[]));
    let mut seen = Vec::new();
    let list = d
        .sheets(&mut |p| {
            assert_eq!((p.stage, p.of), (PdfStage::Looking, 5));
            seen.push(p.sheet);
            true
        })
        .unwrap();
    assert_eq!(list.count, 5);
    seen.dedup();
    assert_eq!(seen, [1, 2, 3, 4, 5]);
    let s = &list.sheets;
    assert_eq!((s[0].number.as_deref(), s[0].title.as_deref(), s[0].kind), (Some("A-101"), Some("FLOOR PLAN"), PdfSheetKind::Lines));
    assert_eq!((s[1].number.as_deref(), s[1].title.as_deref()), (Some("A-102"), Some("ROOF PLAN")));
    assert_eq!(s[0].scales, ["1/4\" = 1'-0\""]);
    assert_eq!((s[0].width, s[0].height, s[0].paper.as_deref()), (36.0, 24.0, Some("ARCH D")));
    assert_eq!((s[0].lines, s[0].texts, s[0].pictures, s[0].objects), (60, 6, 0, 66));
    assert_eq!(s[2].kind, PdfSheetKind::Text);
    assert_eq!((s[3].title.as_deref(), s[3].kind), (Some("LAKE HOUSE"), PdfSheetKind::Text));
    assert_eq!(s[4].kind, PdfSheetKind::Empty);
    assert_eq!(s.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["i", "ii", "G-7", "G-8", "G-9"]);
    // Stopped by the person.
    assert_eq!(d.sheets(&mut |p| p.sheet < 2).unwrap_err(), PdfError::Stopped);
}

#[test]
fn draws_a_small_picture() {
    // A black square in the lower left quarter of a sheet that is turned.
    let mut o = make::sheet("0 g 0 0 1296 864 re f");
    let at = o.windows(9).position(|w| w == b"/MediaBox").unwrap();
    o.splice(at..at, b"/Rotate 90 ".iter().copied());
    let d = open(o);
    let p = d.picture(1, 300).unwrap();
    assert_eq!((p.width, p.height, p.rgba.len()), (200, 300, 200 * 300 * 4));
    let dark = |x: u32, y: u32| p.rgba[((y * p.width + x) * 4) as usize] < 128;
    // Turned to the right: the lower left goes up.
    assert_eq!([dark(50, 75), dark(150, 75), dark(50, 225), dark(150, 225)], [true, false, false, false]);
    assert_eq!(d.picture(2, 300).unwrap_err(), PdfError::NoSheet { sheet: 2, count: 1 });
    assert_eq!(d.picture(0, 300).unwrap_err().code(), "no-sheet");
}

#[test]
fn a_scan_is_a_picture() {
    let image = make::stream("/Type /XObject /Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray", &[0, 255, 255, 0]);
    let d = open(make::sheets((612.0, 792.0), &["612 0 0 792 0 0 cm /Im Do"], "/XObject << /Im 4 0 R >>", "", &[image]));
    let s = d.sheet(1, &mut |_| true).unwrap();
    assert_eq!((s.kind, s.pictures, s.paper.as_deref()), (PdfSheetKind::Picture, 1, Some("Letter")));
}

#[test]
fn files_that_are_no_pdf_or_are_cut_give_an_error() {
    let code = |b: &[u8]| Document::open(b.to_vec(), None).err().map(|e| e.code());
    assert_eq!(code(b""), Some("not-pdf"));
    assert_eq!(code(b"AC1032 a drawing"), Some("not-pdf"));
    assert_eq!(code(b"%PDF-1.7\nnothing else"), Some("damaged"));
    let whole = make::sheet(&plan("A-101", "FLOOR PLAN"));
    // Cut anywhere, it is an error or a poorer list, never a fault.
    for n in (0..whole.len()).step_by(97) {
        if let Ok(d) = Document::open(whole[..n].to_vec(), None) {
            let _ = d.sheets(&mut |_| true).unwrap();
        }
    }
    // Bytes changed here and there.
    for k in 0..200usize {
        let mut b = whole.clone();
        for j in 0..6 {
            let i = (k * 7919 + j * 104_729) % b.len();
            b[i] = (k * 31 + j * 17) as u8;
        }
        if let Ok(d) = Document::open(b, None) {
            let _ = d.sheets(&mut |_| true).unwrap();
            let _ = d.picture(1, 64);
        }
    }
}

#[test]
fn endless_work_is_refused() {
    // Ten forms that each draw the next one ten times.
    let more: Vec<Vec<u8>> = (0..12)
        .map(|i| {
            let next = format!("/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources << /XObject << /X {} 0 R >> >>", 5 + i);
            make::stream(&next, "/X Do ".repeat(10).as_bytes())
        })
        .chain([make::stream("/Type /XObject /Subtype /Form /BBox [0 0 100 100]", b"0 0 m 9 9 l S")])
        .collect();
    let d = open(make::sheets((612.0, 792.0), &["/X Do"], "/XObject << /X 4 0 R >>", "", &more));
    let s = d.sheet(1, &mut |_| true).unwrap();
    assert!(s.problem.as_deref().unwrap().contains("more drawing"), "{s:?}");
    assert_eq!(d.picture(1, 100).unwrap_err().code(), "sheet");
    // One that draws itself, twice: it is refused, or the loop is not followed.
    let own = make::stream("/Type /XObject /Subtype /Form /BBox [0 0 9 9] /Resources << /XObject << /X 4 0 R >> >>", b"/X Do /X Do");
    let d = open(make::sheets((612.0, 792.0), &["/X Do"], "/XObject << /X 4 0 R >>", "", &[own]));
    assert!(d.sheet(1, &mut |_| true).unwrap().problem.is_none_or(|p| p.contains("contains itself")));
    // A stream that unpacks to a gigabyte.
    let z = miniz(&vec![b' '; 1 << 30]);
    let bomb = make::stream("/Type /XObject /Subtype /Form /BBox [0 0 9 9] /Filter /FlateDecode", &z);
    let d = open(make::sheets((612.0, 792.0), &["/X Do"], "/XObject << /X 4 0 R >>", "", &[bomb]));
    assert!(d.sheet(1, &mut |_| true).unwrap().problem.unwrap().contains("unpacks"));
    // A picture of a trillion pixels.
    let huge = make::stream("/Type /XObject /Subtype /Image /Width 1000000 /Height 1000000 /BitsPerComponent 1 /ColorSpace /DeviceGray", b"");
    let d = open(make::sheets((612.0, 792.0), &["/X Do"], "/XObject << /X 4 0 R >>", "", &[huge]));
    assert!(d.sheet(1, &mut |_| true).unwrap().problem.unwrap().contains("larger"));
}

fn miniz(b: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(b, 6)
}

#[test]
fn absurd_sizes_of_paper() {
    for size in [(1e12, 1e12), (0.0, 0.0), (-5.0, 100.0), (1.0, 900_000.0)] {
        let d = open(make::sheets(size, &["0 0 m 9 9 l S"], "", "", &[]));
        let s = d.sheet(1, &mut |_| true).unwrap();
        assert!(s.width.is_finite() && s.height.is_finite());
        if let Ok(p) = d.picture(1, 100) {
            assert!(p.width >= 1 && p.height >= 1 && p.rgba.len() == (p.width * p.height * 4) as usize);
        }
    }
}

#[test]
fn a_list_of_sheets_and_a_page_of_text_do_not_give_the_title() {
    let mut c = String::from("0 0 m 9 9 l S\n") + &make::words(300.0, 1500.0, 12.0, "SHEET TITLE");
    for (i, t) in ["Site plan", "Floor plan", "Roof plan", "Wall details"].into_iter().enumerate() {
        c += &make::words(300.0, 1482.0 - 18.0 * i as f64, 12.0, t);
    }
    c += &(make::words(2300.0, 420.0, 8.0, "SHEET TITLE") + &make::words(2300.0, 390.0, 20.0, "GENERAL NOTES"));
    c += &(make::words(2300.0, 300.0, 8.0, "SHEET NUMBER") + &make::words(2300.0, 240.0, 50.0, "G-001"));
    let s = open(make::sheet(&c)).sheet(1, &mut |_| true).unwrap();
    assert_eq!((s.number.as_deref(), s.title.as_deref()), (Some("G-001"), Some("GENERAL NOTES")));
    let rows: String = (0..20).map(|i| make::words(100.0, 1500.0 - 20.0 * f64::from(i), 10.0, "Ceiling framing")).collect();
    assert_eq!(open(make::sheet(&rows)).sheet(1, &mut |_| true).unwrap().title, None);
}
