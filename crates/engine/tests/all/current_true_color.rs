//! W7: the true colour new objects get is always readable. `getvar CECOLOR_RGB` answers `null` while
//! CECOLOR alone is the colour and 0xRRGGBB while a true colour is set (never "unknown variable"), and
//! `properties` with nothing selected reports the true colour as "r,g,b".

use bidcad_engine::Session;
use serde_json::{Value, json};

fn getvar(s: &mut Session, name: &str) -> Value {
    s.execute("getvar", &json!({ "name": name })).unwrap()["value"].clone()
}

fn current_color(s: &mut Session) -> Value {
    s.execute("properties", &json!({})).unwrap()["color"].clone()
}

#[test]
fn cecolor_rgb_is_null_until_a_true_colour_is_set() {
    let mut s = Session::new();
    assert_eq!(getvar(&mut s, "CECOLOR_RGB"), Value::Null);
    assert_eq!(getvar(&mut s, "cecolor_rgb"), Value::Null, "any case");
    let r = s.execute("getvar", &json!({ "name": "CECOLOR_RGB" })).unwrap();
    assert_eq!(r["message"], "CECOLOR_RGB = none");
    assert_eq!(current_color(&mut s), "ByLayer");

    s.execute("color", &json!({ "color": "51,102,153" })).unwrap();
    assert_eq!(getvar(&mut s, "CECOLOR_RGB"), json!(0x336699));
    assert_eq!(current_color(&mut s), "51,102,153");

    // Black is a true colour too (0, not null).
    s.execute("color", &json!({ "color": "0,0,0" })).unwrap();
    assert_eq!(getvar(&mut s, "CECOLOR_RGB"), json!(0));
    assert_eq!(current_color(&mut s), "0,0,0");

    s.execute("color", &json!({ "color": "red" })).unwrap();
    assert_eq!(getvar(&mut s, "CECOLOR_RGB"), Value::Null);
    assert_eq!(current_color(&mut s), "Red");
}

#[test]
fn setting_cecolor_directly_replaces_the_true_colour() {
    let mut s = Session::new();
    s.execute("color", &json!({ "color": "10,20,30" })).unwrap();
    s.execute("setvar", &json!({ "name": "CECOLOR", "value": 3 })).unwrap();
    assert_eq!(getvar(&mut s, "CECOLOR"), json!(3));
    assert_eq!(getvar(&mut s, "CECOLOR_RGB"), Value::Null);
    assert_eq!(current_color(&mut s), "Green");
    // ByBlock as text, as SETVAR typed at the command line gives it.
    s.execute("setvar", &json!({ "name": "CECOLOR", "value": "0" })).unwrap();
    assert_eq!(current_color(&mut s), "ByBlock");
    assert!(s.execute("setvar", &json!({ "name": "CECOLOR", "value": 257 })).is_err());
    assert!(s.execute("setvar", &json!({ "name": "CECOLOR", "value": "red" })).is_err());
    assert_eq!(getvar(&mut s, "CECOLOR"), json!(0), "a refused value changes nothing");
}

#[test]
fn a_hostile_cecolor_rgb_in_the_header_reads_as_no_true_colour() {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("CECOLOR_RGB", -5);
    assert_eq!(getvar(&mut s, "CECOLOR_RGB"), Value::Null);
    assert_eq!(current_color(&mut s), "ByLayer");
    s.doc_mut().unwrap().header.set_i64("CECOLOR_RGB", 0x1_000_000);
    assert_eq!(getvar(&mut s, "CECOLOR_RGB"), Value::Null);
}
