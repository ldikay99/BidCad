//! A table's cell shows what the file says it shows: newer files keep a number, a date or a format in a value
//! block, and BidCad left such cells empty. A cell somebody changes loses its block, the others keep theirs.

use bidcad_doc::{Drawing, EntityKind};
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

fn saved_as(d: &Drawing, v: Version) -> String {
    String::from_utf8(write_with(d, "x.dxf", &SaveOptions { version: Some(v), binary: false }).unwrap()).unwrap()
}

fn saved(d: &Drawing) -> String {
    saved_as(d, Version::R2018)
}

fn groups(dxf: &str) -> Vec<(i32, &str)> {
    let lines: Vec<&str> = dxf.lines().map(str::trim).collect();
    lines.as_chunks::<2>().0.iter().map(|c| (c[0].parse().unwrap(), c[1])).collect()
}

/// A table of one column with a cell for each value block.
fn table(cells: &[&str]) -> String {
    let mut t =
        format!("0|ACAD_TABLE;5|A1;100|AcDbEntity;8|0;100|AcDbBlockReference;2|*T1;10|0;20|0;30|0;100|AcDbTable;90|0;91|{};92|1", cells.len());
    t.push_str(&";141|1".repeat(cells.len()));
    t.push_str(";142|10");
    for c in cells {
        t.push_str(&format!(";171|1;172|0;173|0;174|0;175|1;176|1;91|262144;92|0;178|0;145|0.0;301|CELL_VALUE;{c};304|ACVALUE_END"));
    }
    dxf(&[("ENTITIES", &t)])
}

fn cells(d: &Drawing) -> Vec<String> {
    let t = d.model.iter().find_map(|e| if let EntityKind::Table(t) = &e.kind { Some(t) } else { None }).unwrap();
    t.cells.iter().flatten().map(|c| c.text.clone()).collect()
}

/// The groups inside each value block.
fn blocks(dxf: &str) -> Vec<Vec<(i32, &str)>> {
    let all = groups(dxf);
    let starts = all.iter().enumerate().filter(|(_, g)| **g == (301, "CELL_VALUE")).map(|(i, _)| i + 1);
    starts.map(|i| all[i..].iter().take_while(|g| g.0 != 304).copied().collect()).collect()
}

const CELLS: [&str; 11] = [
    "93|6;90|4;1|door;94|0;300|;302|door",
    "93|4;90|4;1|door;94|0;300|%tc1;302|DOOR",
    "93|6;90|2;140|0.5;94|0;300|;302|0.500000",
    "93|4;90|2;140|1.5;94|2;300|%au0;302|60",
    "93|6;90|8;92|16;94|0;300|;302|11/15/2024",
    "93|6;90|1;91|5;94|0;300|;302|5",
    // Nothing says how it is written.
    "93|6;90|2;140|2.5;94|0;300|",
    "93|6;90|1;91|7;94|0;300|;302|",
    "93|5;90|1;94|0;300|;302|",
    "93|7;90|0;94|0;300|;302|",
    // Cut short there.
    "93|6;90|4;1|a long text;94|0;300|;302|a long",
];
const SHOWN: [&str; 11] = ["door", "DOOR", "0.500000", "60", "11/15/2024", "5", "2.5", "7", "", "", "a long text"];

#[test]
fn a_cell_shows_its_number_the_way_the_file_writes_it() {
    let d = read(table(&CELLS).as_bytes(), "x.dxf").unwrap();
    assert_eq!(cells(&d), SHOWN);
    // In the picture for programs that show no tables, too.
    let text = saved(&d);
    for w in ["0.500000", "60", "11/15/2024", "2.5"] {
        assert!(groups(&text).contains(&(1, w)), "{w} in the picture");
    }
    assert_eq!(cells(&read(text.as_bytes(), "x.dxf").unwrap()), SHOWN);
}

#[test]
fn a_changed_cell_loses_its_value_and_the_others_keep_theirs() {
    let mut d = read(table(&CELLS).as_bytes(), "x.dxf").unwrap();
    let h = d.model.iter().next().unwrap().handle;
    d.modify_entity(h, |e| {
        if let EntityKind::Table(t) = &mut e.kind {
            t.cells[2][0].text = "0.75".into();
        }
    })
    .unwrap();
    let text = saved(&d);
    let again = read(text.as_bytes(), "x.dxf").unwrap();
    let mut want = SHOWN;
    want[2] = "0.75";
    assert_eq!(cells(&again), want);
    // Value, format and shown text of the others, group by group, the second time too.
    let numbers = |b: &Vec<(i32, &str)>| b.iter().map(|(c, v)| (*c, v.parse::<f64>().map_or(v.to_string(), |n| n.to_string()))).collect::<Vec<_>>();
    for (t, when) in [(&text, "saved"), (&saved(&again), "saved again")] {
        let b: Vec<_> = blocks(t).iter().map(numbers).collect();
        for want in [
            &[(93, "4"), (90, "4"), (1, "door"), (94, "0"), (300, "%tc1"), (302, "DOOR")][..],
            &[(93, "4"), (90, "2"), (140, "1.5"), (94, "2"), (300, "%au0"), (302, "60")],
            &[(93, "6"), (90, "8"), (92, "16"), (94, "0"), (300, ""), (302, "11/15/2024")],
            &[(93, "6"), (90, "1"), (91, "5"), (94, "0"), (300, ""), (302, "5")],
        ] {
            let want: Vec<(i32, String)> = want.iter().map(|(c, v)| (*c, v.to_string())).collect();
            assert!(b.contains(&want), "{want:?} {when}: {b:?}");
        }
        assert!(!groups(t).iter().any(|g| g.1 == "0.500000"), "the old text, {when}");
        assert!(!b.iter().any(|b| b.contains(&(140, "0.5".into()))), "the old number, {when}");
    }
}

#[test]
fn versions_without_value_blocks_say_the_shown_text() {
    let d = read(table(&CELLS).as_bytes(), "x.dxf").unwrap();
    let text = saved_as(&d, Version::R2004);
    assert!(blocks(&text).is_empty());
    assert_eq!(cells(&read(text.as_bytes(), "x.dxf").unwrap()), SHOWN);
}
