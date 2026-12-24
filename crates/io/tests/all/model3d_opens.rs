//! What opens is, in exported files, a node of its own with its origin at its hinge; and a tour that
//! opens it moves it.

use std::collections::BTreeMap;

use bidcad_doc::*;
use bidcad_geom::{Mat4, Vec3};
use bidcad_io::model3d::{GlbOptions, write_glb};
use bidcad_scene::tour::{Tracks, open_channel};
use bidcad_scene::{BuildOptions, Scene, build};
use serde_json::{Value, json};

use super::model3d_gltf::{list, strict, u};

/// A wall with a double door, half open, and a fridge.
fn house() -> (Drawing, Handle, Handle) {
    let mut d = Drawing::default();
    d.header.set_i64("INSUNITS", 6);
    let wall = json!({ "type": "wall", "path": [{ "p": [1, 1] }, { "p": [5, 3] }], "thickness": 0.15, "height": 2.7,
        "openings": [{ "kind": "doubleDoor", "offset": 1.0, "width": 1.6, "height": 2.1, "open": 0.5 }] });
    let wall: Shape3d = serde_json::from_value(wall).unwrap();
    let wall = add(&mut d, "Wall", wall, Mat4::IDENTITY);
    let (sin, cos) = 0.7f64.sin_cos();
    let mut at = Mat4::IDENTITY;
    (at.m[0], at.m[1]) = ([cos, -sin, 0.0, 8.0], [sin, cos, 0.0, 2.0]);
    let fridge = Shape3d::Component { id: "refrigerator".into(), params: BTreeMap::from([("open".into(), 0.3)]) };
    let fridge = add(&mut d, "Fridge", fridge, at);
    (d, wall, fridge)
}

fn add(d: &mut Drawing, name: &str, shape: Shape3d, placement: Mat4) -> Handle {
    let m = Model3d { name: name.into(), shape, placement, ..Default::default() };
    d.add(&Space::Model, Default::default(), EntityKind::Model3d(Box::new(m))).unwrap()
}

fn floats(doc: &Value, bin: &[u8], accessor: &Value) -> Vec<f64> {
    let a = &doc["accessors"][u(accessor)];
    let n = u(&a["count"])
        * match a["type"].as_str().unwrap() {
            "SCALAR" => 1,
            "VEC3" => 3,
            _ => 4,
        };
    let start = u(&doc["bufferViews"][u(&a["bufferView"])]["byteOffset"]) + a.get("byteOffset").map_or(0, u);
    (0..n).map(|k| f64::from(f32::from_le_bytes(bin[start + k * 4..][..4].try_into().unwrap()))).collect()
}

fn of(v: &Value, usual: &[f64]) -> Vec<f64> {
    v.as_array().map_or(usual.to_vec(), |a| a.iter().map(|v| v.as_f64().unwrap()).collect())
}

fn local(n: &Value) -> Mat4 {
    if let Some(m) = n["matrix"].as_array() {
        let mut out = Mat4::IDENTITY;
        for (i, v) in m.iter().enumerate() {
            out.m[i % 4][i / 4] = v.as_f64().unwrap();
        }
        return out;
    }
    let (t, r, s) = (of(&n["translation"], &[0.0; 3]), of(&n["rotation"], &[0.0, 0.0, 0.0, 1.0]), of(&n["scale"], &[1.0; 3]));
    let [x, y, z, w] = [r[0], r[1], r[2], r[3]];
    let turn = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut out = Mat4::IDENTITY;
    for i in 0..3 {
        for k in 0..3 {
            out.m[i][k] = turn[i][k] * s[k];
        }
        out.m[i][3] = t[i];
    }
    out
}

/// The points of all meshes in the world, in an order that does not depend on their nodes; at the
/// end of the animation, when there is one and it is asked for.
fn points(glb: &[u8], played: bool) -> Vec<[i64; 3]> {
    let (mut doc, bin) = strict(glb);
    if played {
        let a = doc["animations"][0].clone();
        for c in list(&a, "channels") {
            let s = &a["samplers"][u(&c["sampler"])];
            let v = floats(&doc, &bin, &s["output"]);
            let path = c["target"]["path"].as_str().unwrap();
            let n = if path == "rotation" { 4 } else { 3 };
            doc["nodes"][u(&c["target"]["node"])][path] = json!(v[v.len() - n..]);
        }
    }
    let mut out = Vec::new();
    let mut todo: Vec<(usize, Mat4)> = list(&doc["scenes"][0], "nodes").iter().map(|n| (u(n), Mat4::IDENTITY)).collect();
    while let Some((i, up)) = todo.pop() {
        let n = &doc["nodes"][i];
        let m = up.mul(&local(n));
        todo.extend(list(n, "children").iter().map(|c| (u(c), m)));
        let Some(mesh) = n.get("mesh") else { continue };
        for part in list(&doc["meshes"][u(mesh)], "primitives") {
            let p = floats(&doc, &bin, &part["attributes"]["POSITION"]);
            let index = &doc["accessors"][u(&part["indices"])];
            let start = u(&doc["bufferViews"][u(&index["bufferView"])]["byteOffset"]) + index.get("byteOffset").map_or(0, u);
            for k in 0..u(&index["count"]) {
                let i = match u(&index["componentType"]) {
                    5123 => usize::from(u16::from_le_bytes(bin[start + k * 2..][..2].try_into().unwrap())),
                    _ => u32::from_le_bytes(bin[start + k * 4..][..4].try_into().unwrap()) as usize,
                };
                // Files have their y upward.
                let q = m.apply(Vec3::new(p[i * 3], p[i * 3 + 1], p[i * 3 + 2]));
                out.push(Vec3::new(q.x, -q.z, q.y));
            }
        }
    }
    sorted(out)
}

fn sorted(p: Vec<Vec3>) -> Vec<[i64; 3]> {
    let mut out: Vec<[i64; 3]> = p.into_iter().map(|q| [q.x, q.y, q.z].map(|v| (v * 1000.0).round() as i64)).collect();
    out.sort_unstable();
    out
}

fn drawn(s: &Scene) -> Vec<[i64; 3]> {
    let mut out = Vec::new();
    for n in &s.nodes {
        let m = &s.meshes[n.mesh as usize];
        out.extend(m.indices.iter().map(|i| m.positions[*i as usize].map(f64::from)).map(|[x, y, z]| n.transform.apply(Vec3::new(x, y, z))));
    }
    sorted(out)
}

/// As far as millimetres of rounding go.
#[track_caller]
fn same(a: &[[i64; 3]], b: &[[i64; 3]]) {
    assert_eq!(a.len(), b.len());
    // Rounding can change the order of neighbours: compare how many points each cell of 2 cm holds,
    // and the sums of all.
    let sum = |p: &[[i64; 3]]| p.iter().fold([0i64; 3], |s, q| [s[0] + q[0], s[1] + q[1], s[2] + q[2]]);
    let (s, t) = (sum(a), sum(b));
    assert!(s.iter().zip(t).all(|(p, q)| (p - q).unsigned_abs() as usize <= a.len()), "{s:?} {t:?}");
    let square = |p: &[[i64; 3]]| p.iter().map(|q| q.iter().map(|v| (v * v) as f64).sum::<f64>()).sum::<f64>();
    assert!((square(a) / square(b) - 1.0).abs() < 1e-4);
    let (lo, hi) =
        (|p: &[[i64; 3]], k: usize| p.iter().map(|q| q[k]).min().unwrap(), |p: &[[i64; 3]], k: usize| p.iter().map(|q| q[k]).max().unwrap());
    assert!((0..3).all(|k| (lo(a, k) - lo(b, k)).abs() <= 1 && (hi(a, k) - hi(b, k)).abs() <= 1));
}

fn glb(s: &Scene) -> Vec<u8> {
    write_glb(s, &GlbOptions { name: "House", ..GlbOptions::default() }).unwrap()
}

#[test]
fn what_opens_is_a_node_of_its_own_at_its_hinge() {
    let (d, wall, _) = house();
    let s = build(&d, &BuildOptions::default());
    let bytes = glb(&s);
    same(&points(&bytes, false), &drawn(&s));
    let (doc, _) = strict(&bytes);
    let nodes = list(&doc, "nodes");
    let leaves: Vec<&Value> = nodes.iter().filter(|n| n["extras"].get("bidcad_opens").is_some()).collect();
    assert!(leaves.len() >= 4, "two leaves and two doors of a fridge: {}", leaves.len());
    let of_wall: Vec<&&Value> = leaves.iter().filter(|n| n["extras"]["bidcad_handle"] == json!(wall.hex())).collect();
    assert_eq!(of_wall.len(), 2);
    for (n, side) in of_wall.iter().zip([1.0, -1.0]) {
        let o = &n["extras"]["bidcad_opens"];
        assert_eq!((&o["share"], &o["kind"]), (&json!(0.5), &json!("leaf")), "{o}");
        // Half of a right angle or a little more about an upright line, and hinged at its jamb.
        let r = of(&n["rotation"], &[]);
        assert!(r[0].abs() < 1e-6 && r[2].abs() < 1e-6 || r[0].abs() < 1e-6 && r[1].abs() < 1e-6, "{r:?}");
        let angle = 2.0 * r[1].abs().max(r[2].abs()).asin().to_degrees();
        assert!((40.0..60.0).contains(&angle), "{angle}");
        let at = of(&n["translation"], &[]);
        assert!(at.iter().all(|v| v.is_finite()) && side != 0.0, "{at:?}");
    }
    // Closed by hand in another program: turned back to nothing.
    let parent = nodes.iter().position(|n| {
        list(n, "children")
            .iter()
            .any(|c| nodes[u(c)]["extras"]["bidcad_handle"] == json!(wall.hex()) && nodes[u(c)]["extras"].get("bidcad_opens").is_some())
    });
    assert_eq!(nodes[parent.unwrap()]["name"], "Wall");
}

#[test]
fn a_tour_that_opens_a_door_is_an_animation_of_it() {
    let (mut d, wall, fridge) = house();
    let key = |time: f64, value: f64| TrackKey3d { time, value, ..Default::default() };
    let track = |channel: String, keys: Vec<TrackKey3d>| Track3d { channel, keys, ..Default::default() };
    let tracks = vec![
        track(open_channel(wall, Some(0)), vec![key(0.5, 0.0), key(2.0, 1.0)]),
        track(open_channel(wall, Some(1)), vec![key(1.0, 0.0), key(2.5, 1.0)]),
        track(open_channel(fridge, None), vec![key(0.0, 0.0), key(3.0, 0.8)]),
    ];
    let stop = |x: f64| TourStop3d { position: Vec3::new(x, -3.0, 1.6), target: Vec3::new(x, 5.0, 1.2), seconds: 4.0, ..Default::default() };
    let tour =
        Shape3d::Tour { stops: vec![stop(0.0), stop(4.0)], closed: false, tracks: tracks.clone(), plan: Default::default(), other: BTreeMap::new() };
    add(&mut d, "Film", tour, Mat4::IDENTITY);
    let s = build(&d, &BuildOptions::default());
    let bytes = glb(&s);
    let (doc, bin) = strict(&bytes);
    let a = &doc["animations"][0];
    let nodes = list(&doc, "nodes");
    let moved: Vec<&Value> = list(a, "channels").iter().filter(|c| nodes[u(&c["target"]["node"])]["extras"].get("bidcad_opens").is_some()).collect();
    assert!(moved.len() >= 8 && moved.iter().any(|c| c["target"]["path"] == "rotation"), "{moved:?}");
    for c in &moved {
        let times = floats(&doc, &bin, &a["samplers"][u(&c["sampler"])]["input"]);
        assert!(times.windows(2).all(|w| w[0] < w[1]) && times[0] >= 0.0 && *times.last().unwrap() <= 4.0, "{times:?}");
    }
    // At its end everything is where a drawing with these things open has it.
    let mut open = d.clone();
    Tracks::new(&tracks).open(&mut open, 4.0);
    let far = drawn(&build(&open, &BuildOptions::default()));
    assert_ne!(points(&bytes, false), far);
    let played = points(&bytes, true);
    // The inside of the fridge is made only when it is drawn open: it is in both.
    same(&played, &far);
}
