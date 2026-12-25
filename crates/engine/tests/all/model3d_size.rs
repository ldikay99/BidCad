//! One side of an object pulled out: `3dscale` with `side` and `length`.

use bidcad_doc::Shape3d;
use bidcad_geom::Vec3;
use serde_json::{Value, json};

use crate::model3d::{Rig, close};

fn pull(r: &mut Rig, h: &str, side: &str, length: f64) -> Value {
    r.run("3dscale", json!({ "handles": [h], "side": side, "length": length, "along": true }))
}

fn around(r: &mut Rig, h: &str) -> [[f64; 3]; 2] {
    let v = r.run("model3d.get", json!({ "handles": [h] }));
    let at = |k: &str| [0, 1, 2].map(|i| (v["objects"][0][k][i].as_f64().unwrap() * 1e6).round() / 1e6 + 0.0);
    [at("min"), at("max")]
}

#[test]
fn a_box_grows_on_one_side_and_stays_a_box() {
    let mut r = Rig::new();
    let b = r.make("box", json!({ "at": [0, 0], "to": [1000, 600], "height": 900 }));
    pull(&mut r, &b, "+x", 1234.5);
    assert_eq!(around(&mut r, &b), [[0.0; 3], [1234.5, 600.0, 900.0]]);
    pull(&mut r, &b, "-y", 700.0);
    assert_eq!(around(&mut r, &b), [[0.0, -100.0, 0.0], [1234.5, 600.0, 900.0]]);
    pull(&mut r, &b, "+z", 450.0);
    let m = r.model(&b);
    let Shape3d::Box { size } = m.shape else { panic!("{:?}", m.shape) };
    assert_eq!(size, Vec3::new(1234.5, 700.0, 450.0));
    // One step each.
    r.0.undo().unwrap();
    assert_eq!(around(&mut r, &b)[1], [1234.5, 600.0, 900.0]);
    // Turned, it is still its own side that goes.
    r.run("3drotate", json!({ "handles": [b], "angle": 90, "at": [0, 0, 0] }));
    pull(&mut r, &b, "+x", 2000.0);
    assert_eq!(around(&mut r, &b), [[-600.0, 0.0, 0.0], [100.0, 2000.0, 900.0]]);
}

#[test]
fn a_table_gets_another_width_and_takes_its_vase_up() {
    let mut r = Rig::new();
    let t = r.make("component", json!({ "id": "table.dining", "at": [0, 0] }));
    let [a, b] = around(&mut r, &t);
    let vase = r.make("cylinder", json!({ "at": [0, 0, b[2]], "radius": 50, "height": 200 }));
    pull(&mut r, &t, "+x", b[0] - a[0] + 100.0);
    let Shape3d::Component { params, .. } = r.model(&t).shape else { panic!() };
    close(params["w"], b[0] - a[0] + 100.0);
    let [c, d] = around(&mut r, &t);
    close(c[0], a[0]);
    close(d[0], b[0] + 100.0);
    let v = pull(&mut r, &t, "+z", b[2] + 50.0);
    assert_eq!(v["along"], json!([vase]));
    close(around(&mut r, &vase)[0][2], b[2] + 50.0);
    // Beyond what a drawing can hold it is refused, and nothing changes.
    let was = r.model(&t);
    assert!(r.0.execute("3dscale", &json!({ "handles": [t], "side": "+x", "length": 1e200 })).is_err());
    assert_eq!(r.model(&t), was);
}

#[test]
fn round_things_stay_round_and_anything_else_is_scaled() {
    let mut r = Rig::new();
    let c = r.make("cylinder", json!({ "at": [0, 0, 0], "radius": 100, "height": 500 }));
    pull(&mut r, &c, "+x", 300.0);
    assert_eq!(around(&mut r, &c), [[-100.0, -150.0, 0.0], [200.0, 150.0, 500.0]]);
    let t = r.make("torus", json!({ "at": [2000, 0, 0], "radius": 400, "tube": 100 }));
    let b = around(&mut r, &t)[1];
    pull(&mut r, &t, "-x", 1500.0);
    let [c, d] = around(&mut r, &t);
    close(d[0], b[0]);
    close(c[0], b[0] - 1500.0);
    // As deep as wide, and as thick as before.
    assert_eq!((c[1], d[1], c[2], d[2]), (-750.0, 750.0, -100.0, 100.0));
}

#[test]
fn a_wall_only_has_its_height() {
    let mut r = Rig::new();
    let w = r.make("wall", json!({ "points": [[0, 0], [4000, 0]], "thickness": 200, "height": 2700 }));
    r.run("door", json!({ "wall": w, "offset": 1000, "width": 900, "height": 2100 }));
    pull(&mut r, &w, "+z", 3000.0);
    let Shape3d::Wall { height, .. } = r.model(&w).shape else { panic!() };
    close(height, 3000.0);
    for (side, length) in [("+x", 5000.0), ("+z", 1000.0), ("+z", 0.0), ("+z", -5.0), ("up", 1.0)] {
        let e = r.0.execute("3dscale", &json!({ "handles": [w], "side": side, "length": length }));
        assert!(e.is_err(), "{side} {length}");
    }
}
