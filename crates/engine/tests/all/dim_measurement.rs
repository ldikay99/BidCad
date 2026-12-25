//! The properties of a dimension and its DXF record say what it measures, the number people read on it. They
//! said 0 for a dimension drawn here, or the number of the file it came from, however old.

use bidcad_engine::Session;
use bidcad_engine::doc::EntityKind;
use serde_json::{Value, json};

fn said(s: &mut Session, h: &Value) -> f64 {
    let v = s.execute("properties", &json!({ "handles": [h] })).unwrap();
    fn find(v: &Value) -> Option<f64> {
        match v {
            Value::Object(o) => o.get("measurement").and_then(Value::as_f64).or_else(|| o.values().find_map(find)),
            Value::Array(a) => a.iter().find_map(find),
            _ => None,
        }
    }
    find(&v).unwrap_or_else(|| panic!("no measurement in {v}"))
}

#[test]
fn a_dimension_drawn_here_says_its_length() {
    let mut s = Session::new();
    let h = s.execute("dimlinear", &json!({ "p1": [0, 0], "p2": [30, 0], "at": [15, 5] })).unwrap()["handle"].clone();
    assert_eq!(said(&mut s, &h), 30.0);
    // In the unit of its style, as its text does.
    s.execute("dimstyle", &json!({ "name": "Standard", "DIMLFAC": 2 })).unwrap();
    assert_eq!(said(&mut s, &h), 60.0);
    // The number of a file does not count.
    let id = bidcad_engine::doc::Handle::parse_hex(h.as_str().unwrap()).unwrap();
    s.doc_mut()
        .unwrap()
        .modify_entity(id, |e| {
            if let EntityKind::Dimension(dm) = &mut e.kind {
                dm.measurement = 99.0;
            }
        })
        .unwrap();
    assert_eq!(said(&mut s, &h), 60.0);
    // Group 42 of its record.
    let dxf = String::from_utf8(bidcad_io::write(s.doc().unwrap(), "x.dxf").unwrap()).unwrap();
    let at = dxf.find("AcDbDimension").unwrap();
    let lines: Vec<&str> = dxf[at..].lines().map(str::trim).skip(1).take(40).collect();
    let v = lines.as_chunks::<2>().0.iter().find(|c| c[0] == "42").unwrap()[1];
    assert_eq!(v.parse::<f64>().unwrap(), 60.0);
}

#[test]
fn an_angle_says_radians() {
    let mut s = Session::new();
    s.script("line 0,0 10,0 \nline 0,0 0,10 \n").unwrap();
    let ls: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    s.execute("dimangular", &json!({ "lines": ls, "at": [3, 3] })).unwrap();
    let h = s.doc().unwrap().model.iter().find(|e| matches!(e.kind, EntityKind::Dimension(_))).unwrap().handle.hex();
    assert!((said(&mut s, &json!(h)) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
}
