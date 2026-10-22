//! The headless backend's `control.methods` lists the methods it answers, each with its parameters
//! and a description.

use std::collections::BTreeSet;

use bidcad_mcp::{Backend, Headless};
use serde_json::json;

#[test]
fn control_methods_lists_what_headless_answers() {
    let mut b = Headless::default();
    let methods = b.call("control.methods", json!({})).unwrap();
    let methods = methods.as_array().unwrap();
    let missing = std::env::temp_dir().join("bidcad-843-no-such-dir").join("x.dxf");
    let params = json!({"path": missing.to_string_lossy()});
    for m in methods {
        let name = m["method"].as_str().unwrap();
        assert!(m["params"].is_string() && m["description"].as_str().is_some_and(|d| !d.is_empty()), "{m}");
        if let Err(e) = b.call(name, params.clone()) {
            assert!(!e.starts_with("unknown method"), "{name}: {e}");
        }
    }
    let names: BTreeSet<&str> = methods.iter().filter_map(|m| m["method"].as_str()).collect();
    assert!(names.contains("control.methods") && names.contains("ping") && names.contains("engine.execute"), "{names:?}");
    assert!(!names.contains("ui.inspect"), "headless has no UI to inspect");
}

#[test]
fn ping_answers_and_unknown_method_points_to_control_methods() {
    let mut b = Headless::default();
    assert_eq!(b.call("ping", json!({})).unwrap(), json!("pong"));
    let e = b.call("help", json!({})).unwrap_err();
    assert!(e.starts_with("unknown method `help`") && e.contains("control.methods"), "{e}");
}
