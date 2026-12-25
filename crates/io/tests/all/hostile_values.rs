//! Hostile values in files (QA1-014, QA1-015, QA1-023): objects with numbers that are not finite,
//! a zero or negative radius, or coordinates beyond the safe range are left out with a count per
//! reason in the read notes; unreadable files fail with a stable code and a plain sentence.
//! Synthetic DXF only, written here line by line.

use bidcad_doc::{EntityKind, Space};
use bidcad_geom::MAX_COORD;
use bidcad_io::{IoError, ReadError, read};

/// A DXF of `entities` (each a flat list of code/value lines) in one ENTITIES section.
fn dxf(entities: &[&[&str]]) -> Vec<u8> {
    let mut lines: Vec<&str> = vec!["0", "SECTION", "2", "ENTITIES"];
    for e in entities {
        lines.extend_from_slice(e);
    }
    lines.extend_from_slice(&["0", "ENDSEC", "0", "EOF", ""]);
    lines.join("\n").into_bytes()
}

const GOOD_CIRCLE: &[&str] = &["0", "CIRCLE", "8", "0", "10", "1", "20", "2", "30", "0", "40", "5"];
const GOOD_LINE: &[&str] = &["0", "LINE", "8", "0", "10", "0", "20", "0", "30", "0", "11", "10", "21", "0", "31", "0"];

fn after_read_everything_works(d: &bidcad_doc::Drawing) {
    let b = d.extents(&Space::Model);
    assert!(b.is_empty() || (b.is_finite() && b.reach() <= MAX_COORD), "{b:?}");
    let _ = bidcad_render::build(d, &Space::Model, &bidcad_render::Options::default());
    // And it saves without NaN or infinity.
    let text = bidcad_io::write_dxf(d);
    let low = text.to_ascii_lowercase();
    assert!(!low.contains("nan") && !low.contains("inf\r"), "non-finite number written");
}

#[test]
fn the_qa_circle_with_nan_centre_and_negative_radius_is_dropped_with_a_note() {
    // The exact file of the QA1-015 spec.
    let bytes = dxf(&[&["0", "CIRCLE", "8", "0", "10", "NaN", "20", "inf", "30", "0", "40", "-5"]]);
    let d = read(&bytes, "invalid.dxf").unwrap();
    assert_eq!(d.entity_count(), 0);
    assert_eq!(d.read_notes, vec!["1 object was not loaded: it has a coordinate, size or angle that is not a finite number.".to_string()]);
    after_read_everything_works(&d);
}

#[test]
fn every_reason_is_counted_and_valid_objects_stay() {
    let bytes = dxf(&[
        GOOD_CIRCLE,
        &["0", "LINE", "8", "0", "10", "nan", "20", "0", "30", "0", "11", "1", "21", "1", "31", "0"],
        &["0", "LINE", "8", "0", "10", "0", "20", "1e999", "30", "0", "11", "1", "21", "1", "31", "0"],
        &["0", "POINT", "8", "0", "10", "not a number", "20", "0", "30", "0"],
        &["0", "CIRCLE", "8", "0", "10", "0", "20", "0", "30", "0", "40", "-5"],
        &["0", "ARC", "8", "0", "10", "0", "20", "0", "30", "0", "40", "0", "50", "0", "51", "90"],
        &["0", "LINE", "8", "0", "10", "0", "20", "0", "30", "0", "11", "1e300", "21", "1e300", "31", "0"],
        &["0", "CIRCLE", "8", "0", "10", "0", "20", "0", "30", "0", "40", "1e308"],
        GOOD_LINE,
    ]);
    let d = read(&bytes, "mixed.dxf").unwrap();
    assert_eq!(d.entity_count(), 2, "the valid circle and line stay");
    assert!(d.model.iter().any(|e| matches!(&e.kind, EntityKind::Circle(c) if c.radius == 5.0)));
    assert_eq!(
        d.read_notes,
        vec![
            "3 objects were not loaded: they have a coordinate, size or angle that is not a finite number.".to_string(),
            "2 circles or arcs were not loaded: they have a zero or negative radius.".to_string(),
            "2 objects were not loaded: they lie beyond ±1e12 drawing units, the largest coordinates BidCad works with.".to_string(),
        ]
    );
    after_read_everything_works(&d);
}

#[test]
fn a_coordinate_at_the_limit_loads_and_one_past_it_does_not() {
    let at = format!("{MAX_COORD}");
    let past = format!("{}", MAX_COORD * 1.01);
    let bytes = dxf(&[
        &["0", "LINE", "8", "0", "10", "0", "20", "0", "30", "0", "11", &at, "21", "0", "31", "0"],
        &["0", "LINE", "8", "0", "10", "0", "20", "0", "30", "0", "11", &past, "21", "0", "31", "0"],
    ]);
    let d = read(&bytes, "limit.dxf").unwrap();
    assert_eq!(d.entity_count(), 1);
    assert_eq!(d.read_notes.len(), 1);
    after_read_everything_works(&d);
}

#[test]
fn polylines_blocks_and_attributes_are_checked_too() {
    let polyline: &[&str] = &[
        "0", "POLYLINE", "8", "0", "66", "1", "70", "0", "0", "VERTEX", "8", "0", "10", "0", "20", "0", "0", "VERTEX", "8", "0", "10", "inf", "20",
        "5", "0", "SEQEND",
    ];
    let insert: &[&str] = &[
        "0", "INSERT", "8", "0", "66", "1", "2", "B", "10", "0", "20", "0", "30", "0", "0", "ATTRIB", "8", "0", "10", "nan", "20", "0", "40", "1",
        "1", "BAD", "2", "T1", "0", "ATTRIB", "8", "0", "10", "1", "20", "0", "40", "1", "1", "GOOD", "2", "T2", "0", "SEQEND",
    ];
    let text = [
        "0", "SECTION", "2", "BLOCKS", "0", "BLOCK", "8", "0", "2", "B", "70", "0", "10", "0", "20", "0", "30", "0", "0", "CIRCLE", "8", "0", "10",
        "0", "20", "0", "30", "0", "40", "-1", "0", "LINE", "8", "0", "10", "0", "20", "0", "30", "0", "11", "1", "21", "1", "31", "0", "0",
        "ENDBLK", "0", "ENDSEC",
    ]
    .join("\n");
    let mut bytes = text.into_bytes();
    bytes.push(b'\n');
    bytes.extend(dxf(&[polyline, insert, GOOD_LINE]));
    let d = read(&bytes, "nested.dxf").unwrap();
    // The polyline goes; the insert stays with its valid attribute; the block keeps its line.
    assert_eq!(d.model.len(), 2, "{:?}", d.model.iter().map(|e| e.kind.type_name()).collect::<Vec<_>>());
    let ins = d.model.iter().find_map(|e| if let EntityKind::Insert(i) = &e.kind { Some(i.clone()) } else { None }).unwrap();
    assert_eq!(ins.attribs.len(), 1);
    assert_eq!(ins.attribs[0].text.value, "GOOD");
    assert_eq!(d.block("B").unwrap().entities.len(), 1);
    assert_eq!(
        d.read_notes,
        vec![
            "2 objects were not loaded: they have a coordinate, size or angle that is not a finite number.".to_string(),
            "1 circle or arc was not loaded: it has a zero or negative radius.".to_string(),
        ]
    );
    after_read_everything_works(&d);
}

#[test]
fn binary_dxf_nan_is_dropped_like_ascii() {
    // An ASCII file turned binary keeps a NaN as a stored NaN real.
    let ascii = dxf(&[GOOD_LINE]);
    let mut tags = bidcad_dxf::parse(&ascii).unwrap();
    let bad = tags.iter().position(|t| t.code == 11).unwrap();
    tags[bad] = bidcad_dxf::Tag::new(11, bidcad_dxf::Value::Real(f64::NAN));
    let d = read(&bidcad_dxf::write_binary(&tags, true), "bin.dxf");
    // Writers sanitise non-finite values to 0, so the binary file holds a 0 and loads.
    assert_eq!(d.unwrap().entity_count(), 1);
    // A binary file another program wrote with a raw NaN is dropped.
    let mut b = bidcad_dxf::BINARY_SENTINEL.to_vec();
    let code = |b: &mut Vec<u8>, c: i16| b.extend_from_slice(&c.to_le_bytes());
    let s = |b: &mut Vec<u8>, t: &str| {
        b.extend_from_slice(t.as_bytes());
        b.push(0);
    };
    for (c, t) in [(0, "SECTION"), (2, "ENTITIES"), (0, "CIRCLE"), (8, "0")] {
        code(&mut b, c);
        s(&mut b, t);
    }
    for (c, v) in [(10, f64::NAN), (20, 0.0), (30, 0.0), (40, 1.0)] {
        code(&mut b, c);
        b.extend_from_slice(&v.to_le_bytes());
    }
    for (c, t) in [(0, "ENDSEC"), (0, "EOF")] {
        code(&mut b, c);
        s(&mut b, t);
    }
    let d = read(&b, "raw.dxf").unwrap();
    assert_eq!(d.entity_count(), 0);
    assert_eq!(d.read_notes.len(), 1);
}

#[test]
fn header_values_that_are_not_numbers_keep_their_defaults() {
    let bytes = b"0\nSECTION\n2\nHEADER\n9\n$LTSCALE\n40\nNaN\n9\n$TEXTSIZE\n40\ninf\n0\nENDSEC\n0\nEOF\n";
    let d = read(bytes, "h.dxf").unwrap();
    let fresh = bidcad_doc::Drawing::new_imperial();
    for name in ["LTSCALE", "TEXTSIZE"] {
        assert_eq!(d.header.f64(name, -7.0), fresh.header.f64(name, -7.0), "{name}");
    }
}

#[test]
fn unknown_object_types_with_bad_numbers_are_kept_for_saving() {
    let bytes = dxf(&[&["0", "ACME_WIDGET", "8", "0", "10", "nan", "20", "0"]]);
    let d = read(&bytes, "acme.dxf").unwrap();
    assert!(d.read_notes.is_empty(), "{:?}", d.read_notes);
}

fn code_of(bytes: &[u8], name: &str) -> (ReadError, String) {
    match read(bytes, name) {
        Err(e @ IoError::Read { .. }) => (e.read_code().unwrap(), e.to_string()),
        other => panic!("{name}: expected a read error, got {other:?}"),
    }
}

#[test]
fn unreadable_files_have_stable_codes_and_plain_messages() {
    let cases: Vec<(&[u8], &str, ReadError, &str)> = vec![
        (b"", "empty.dxf", ReadError::Empty, "The file is empty."),
        (b"   \n\r\n", "blank.dxf", ReadError::Empty, "The file is empty."),
        (b"\x00%Jo\x01\x02\x7f\x1b[31m garbage", "garbage.dxf", ReadError::NotDrawing, "The file is not a DXF drawing."),
        (b"hello world\nthis is text\n", "notes.dxf", ReadError::NotDrawing, "The file is not a DXF drawing."),
        (b"0\nLINE\n8\n0\n", "nosec.dxf", ReadError::NotDrawing, "The file has no DXF sections: it is not a DXF drawing."),
        (b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n", "cut.dxf", ReadError::Truncated, "The DXF data ends unexpectedly: the file may be incomplete."),
        (
            b"0\nSECTION\n2\nENTITIES\n\x01\x02garbage\nLINE\n",
            "broken.dxf",
            ReadError::Damaged,
            "The DXF data is damaged at line 5: a group code number was expected there.",
        ),
        (b"\x00\x01\x02\x03\x04\x05", "photo.xyz", ReadError::UnsupportedType, "Files of type .xyz cannot be opened: open a DXF, DWG or SVG file."),
        (b"<svg><g></svg>", "bad.svg", ReadError::SvgInvalid, ""),
    ];
    for (bytes, name, want, msg) in cases {
        let (code, text) = code_of(bytes, name);
        assert_eq!(code, want, "{name}: {text}");
        if !msg.is_empty() {
            assert_eq!(text, msg, "{name}");
        }
        assert!(text.chars().all(|c| !c.is_control()), "{name}: control characters in {text:?}");
        assert!(!text.contains("invalid parameters"), "{name}");
    }
    // Every code is distinct and namespaced.
    let codes: std::collections::BTreeSet<&str> = ReadError::ALL.iter().map(|c| c.code()).collect();
    assert_eq!(codes.len(), ReadError::ALL.len());
    assert!(codes.iter().all(|c| c.starts_with("file.")));
    // Writing errors carry no read code.
    assert!(bidcad_io::write(&bidcad_doc::Drawing::new_metric(), "x.weird").unwrap_err().read_code().is_none());
}

/// A handle no program gives out would leave no room for the next ones, and could not be kept in the
/// history of the drawing: the object gets a new one.
#[test]
fn handles_beyond_any_real_one_are_given_anew() {
    let line = |h: &'static str| ["0", "LINE", "5", h, "8", "0", "10", "0", "20", "0", "11", "1", "21", "1"];
    let (a, b, c) = (line("FFFFFFFFFFFFFFFF"), line("0"), line("2F"));
    let d = read(&dxf(&[&a, &b, &c]), "handles.dxf").unwrap();
    let mut handles: Vec<u64> = d.model.iter().map(|e| e.handle.0).collect();
    assert!(handles.contains(&0x2F) && handles.iter().all(|h| *h > 0 && *h < d.handseed) && d.handseed < 1 << 48);
    handles.sort_unstable();
    handles.dedup();
    assert_eq!(handles.len(), 3);
}
