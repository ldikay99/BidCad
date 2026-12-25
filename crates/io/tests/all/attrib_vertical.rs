//! An attribute stands where it is aligned. For attributes the vertical alignment is group 74, and 73 is the length
//! of a field: BidCad took 73, which is always there, and put attributes a line too high or too low.

use bidcad_doc::{Drawing, EntityKind, VAlign};
use bidcad_geom::Vec2;
use bidcad_io::{SaveOptions, Version, read, write_with};

/// A DXF from sections, a `code|value` for each group, groups parted by `;`.
fn dxf(parts: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (name, body) in parts {
        for g in format!("0|SECTION;2|{name};{body};0|ENDSEC").split(';').filter(|g| !g.is_empty()) {
            let (code, value) = g.split_once('|').unwrap();
            out.push_str(&format!("{code}\n{value}\n"));
        }
    }
    out + "0\nEOF\n"
}

fn saved(d: &Drawing) -> String {
    String::from_utf8(write_with(d, "x.dxf", &SaveOptions { version: Some(Version::R2018), binary: false }).unwrap()).unwrap()
}

/// A block with a definition and a reference with two attributes.
fn drawing() -> String {
    let text = |kind: &str, h: &str, x: &str, own: &str| {
        format!(
            "0|{kind};5|{h};330|A1;100|AcDbEntity;8|0;100|AcDbText;10|5;20|3;30|0;40|2;1|{x};72|0;11|5;21|5;31|0;100|AcDbAttribute;2|{x};70|0;{own}"
        )
    };
    let entities = format!(
        "0|INSERT;5|A1;100|AcDbEntity;8|0;100|AcDbBlockReference;66|1;2|DOOR;10|0;20|0;30|0;{};{};0|SEQEND;5|A4;100|AcDbEntity;8|0",
        text("ATTRIB", "A2", "TOP", "73|0;74|3"),
        text("ATTRIB", "A3", "BASE", "73|2;74|0"),
    );
    let blocks = format!(
        "0|BLOCK;5|C1;100|AcDbEntity;8|0;100|AcDbBlockBegin;2|DOOR;70|2;10|0;20|0;30|0;{};0|ENDBLK;5|C3;100|AcDbEntity;8|0;100|AcDbBlockEnd",
        text("ATTDEF", "C2", "TOP", "73|0;74|3")
    );
    dxf(&[("BLOCKS", &blocks), ("ENTITIES", &entities)])
}

#[test]
fn an_attribute_stands_where_it_is_aligned() {
    let d = read(drawing().as_bytes(), "x.dxf").unwrap();
    for (when, d) in [("read", &d), ("saved", &read(saved(&d).as_bytes(), "x.dxf").unwrap())] {
        let ins = d.model.iter().find_map(|e| if let EntityKind::Insert(i) = &e.kind { Some(i) } else { None }).unwrap();
        let [top, base] = &ins.attribs[..] else { panic!("{when}: {:?}", ins.attribs) };
        assert_eq!((top.text.valign, top.text.align_pt.map(|p| p.xy())), (VAlign::Top, Some(Vec2::new(5.0, 5.0))), "{when}");
        assert_eq!((base.text.valign, base.text.insert.xy()), (VAlign::Baseline, Vec2::new(5.0, 3.0)), "{when}");
        let def = d.block("DOOR").unwrap().entities.iter().find_map(|e| if let EntityKind::AttDef(a) = &e.kind { Some(a) } else { None }).unwrap();
        assert_eq!(def.text.valign, VAlign::Top, "{when}");
    }
}
