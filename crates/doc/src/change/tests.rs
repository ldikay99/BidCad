use bidcad_geom::{PolyVertex, Vec2, Vec3};
use serde_json::json;

use super::patch::{Budget, Ways, apply, diff};
use super::*;

fn line(d: &mut Drawing, x: f64) -> Handle {
    let kind = EntityKind::Line(Line { a: Vec3::new(x, 0.1, 0.0), b: Vec3::new(x + 0.3, 7.7, 0.0) });
    d.add(&Space::Model, Common::default(), kind).unwrap()
}

/// The change as text and back, applied: the same drawing to the bit. Returns the text.
fn there(old: &Drawing, new: &Drawing, hints: &Hints) -> String {
    let c = Change::between(old, new, hints).unwrap();
    let text = serde_json::to_string(&c).unwrap();
    let back: Change = serde_json::from_str(&text).unwrap();
    let got = back.apply(old).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(got.digest(&mut Default::default()), new.digest(&mut Default::default()), "{text}");
    for (a, b) in [(&got, new), (new, &got)] {
        assert!(Change::between(a, b, &Hints::default()).unwrap().is_empty(), "{text}");
    }
    text
}

/// There, and back again (undo).
fn both(old: &Drawing, new: &Drawing, hints: &Hints) -> usize {
    there(new, old, hints);
    there(old, new, hints).len()
}

#[test]
fn nothing_changed_is_nothing() {
    let mut d = Drawing::new_metric();
    line(&mut d, 1.0);
    let c = Change::between(&d, &d.clone(), &Hints::default()).unwrap();
    assert!(c.is_empty());
    assert_eq!(serde_json::to_string(&c).unwrap(), "{}");
}

#[test]
fn a_thousand_moved_turned_or_copied_objects_are_written_once() {
    let mut d = Drawing::new_metric();
    let hs: Vec<Handle> = (0..1000).map(|i| line(&mut d, f64::from(i) * 0.37)).collect();
    for m in [Mat3::translate(Vec2::new(0.1, 1.0 / 3.0)), Mat3::rotate_about(Vec2::new(3.0, 4.0), 0.7), Mat3::scale_about(Vec2::new(1.0, 1.0), 1.1)] {
        let hints = Hints { ways: Ways { matrices: vec![m], shifts: vec![] }, copies: vec![] };
        let mut n = d.clone();
        for h in &hs {
            n.modify_entity(*h, |e| e.kind.transform(&m)).unwrap();
        }
        let size = there(&d, &n, &hints).len();
        assert!(size < 400, "{size}");
        // Without knowing the way, only the numbers are written.
        assert!(there(&d, &n, &Hints::default()).len() < 200_000);

        let mut n = d.clone();
        let mut copies = vec![];
        for h in &hs {
            let mut kind = n.entity(*h).unwrap().kind.clone();
            kind.transform(&m);
            copies.push((n.add(&Space::Model, Common::default(), kind).unwrap(), *h));
        }
        let size = both(&d, &n, &Hints { copies, ..hints });
        assert!(size < 400, "{size}");
    }
    let mut n = d.clone();
    for h in &hs {
        n.modify_entity(*h, |e| e.common.layer = "WALLS".into()).unwrap();
    }
    assert!(both(&d, &n, &Hints::default()) < 200);
    let mut n = d.clone();
    for h in &hs {
        n.remove_entity(*h);
    }
    assert!(there(&d, &n, &Hints::default()).len() < 200);
}

#[test]
fn polylines_circles_and_arcs_go_through_a_matrix_exactly() {
    let mut d = Drawing::new_metric();
    let v = |x: f64, y: f64, bulge: f64| PolyVertex { bulge, ..PolyVertex::new(Vec2::new(x, y)) };
    let kinds = [
        EntityKind::LwPolyline(LwPolyline {
            vertices: vec![v(0.1, 0.2, 0.5), v(4.4, 0.2, 0.0), v(4.4, 9.1, -0.3)],
            closed: true,
            const_width: 0.0,
            elevation: 0.0,
            plinegen: false,
        }),
        EntityKind::Circle(Circle { center: Vec3::new(3.3, 1.1, 0.0), radius: 0.7 }),
        EntityKind::Arc(crate::Arc { center: Vec3::new(3.3, 1.1, 0.0), radius: 0.7, start: 0.4, end: 2.2 }),
    ];
    for k in kinds {
        d.add(&Space::Model, Common::default(), k).unwrap();
    }
    for m in [
        Mat3::translate(Vec2::new(12.34, -0.1)),
        Mat3::rotate(1.0),
        Mat3::scale_about(Vec2::new(2.0, 2.0), 0.3),
        Mat3::mirror(Vec2::ZERO, Vec2::new(1.0, 2.0)),
    ] {
        let mut n = d.clone();
        for h in d.model.iter().map(|e| e.handle) {
            n.modify_entity(h, |e| e.kind.transform(&m)).unwrap();
        }
        both(&d, &n, &Hints { ways: Ways { matrices: vec![m], shifts: vec![] }, copies: vec![] });
    }
}

/// Going back by the way something came is off by the last bit here and there. A long outline is not
/// written again for that: the way, and the points that are different.
#[test]
fn a_large_fill_moved_there_and_back_is_the_way_and_the_exceptions() {
    let mut d = Drawing::new_metric();
    let vertices: Vec<PolyVertex> = (0..5000)
        .map(|i| {
            let a = f64::from(i) * 0.001_256_637;
            // Without sines: the same on every processor.
            PolyVertex::new(Vec2::new(a * 731.7 - 1000.0 / 3.0, a * a * 97.3 + 0.1))
        })
        .collect();
    let fill = |vertices| {
        serde_json::from_value::<EntityKind>(
            json!({ "type": "hatch", "pattern": "SOLID", "solid": true, "loops": [{ "vertices": vertices, "outer": true }] }),
        )
        .unwrap()
    };
    let h = d.add(&Space::Model, Common::default(), fill(vertices)).unwrap();
    for m in [Mat3::translate(Vec2::new(0.1, 1234.567)), Mat3::rotate_about(Vec2::new(3.0, 4.0), 0.7), Mat3::scale_about(Vec2::new(1.0, 1.0), 1.1)] {
        let mut n = d.clone();
        n.modify_entity(h, |e| e.kind.transform(&m)).unwrap();
        let ways = |m: Mat3| Hints { ways: Ways { matrices: vec![m], shifts: vec![] }, copies: vec![] };
        let on = there(&d, &n, &ways(m)).len();
        assert!(on < 400, "{on}");
        let whole = serde_json::to_string(d.entity(h).unwrap()).unwrap().len();
        let back = there(&n, &d, &ways(m.inverse().unwrap())).len();
        assert!(back < whole / 3 && back > 1000, "{back} of {whole}");
    }
    // A few points of the outline went elsewhere on the way.
    let m = Mat3::translate(Vec2::new(0.1, 1.0 / 3.0));
    let mut n = d.clone();
    n.modify_entity(h, |e| {
        e.kind.transform(&m);
        if let EntityKind::Hatch(f) = &mut e.kind {
            for i in (0..5000).step_by(500) {
                f.loops[0].vertices[i].p.x += 0.7;
            }
        }
    })
    .unwrap();
    let size = there(&d, &n, &Hints { ways: Ways { matrices: vec![m], shifts: vec![] }, copies: vec![] }).len();
    assert!(size < 900, "{size}");
}

#[test]
fn numbers_count_their_neighbours() {
    for (a, b) in [
        (1.0, f64::from_bits(1f64.to_bits() + 1)),
        (-2.5, f64::from_bits((-2.5f64).to_bits() - 7)),
        (0.0, f64::from_bits(3)),
        (0.0, -0.0),
        (f64::MIN_POSITIVE, -f64::MIN_POSITIVE),
        (1.0, 2.0),
    ] {
        let p = diff(&json!(a), &json!(b), &Ways::default()).unwrap();
        let mut v = json!(a);
        apply(&p, &mut v, &[], &mut Budget::new()).unwrap();
        assert_eq!(v.as_f64().unwrap().to_bits(), b.to_bits(), "{p}");
    }
    for (v, p) in [
        (json!(f64::MAX), "+1"),
        (json!(0.0), "-1"),
        (json!(1.0), "+99999999"),
        (json!(1.0), "+"),
        (json!(1.0), "+é"),
        (json!("a"), "+1"),
        (json!(1), "+1"),
    ] {
        assert!(apply(&json!(p), &mut v.clone(), &[], &mut Budget::new()).is_err(), "{v} {p}");
    }
}

#[test]
fn the_draw_order_tables_blocks_and_layouts_come_along() {
    let mut d = Drawing::new_metric();
    let hs: Vec<Handle> = (0..50).map(|i| line(&mut d, f64::from(i))).collect();
    let mut n = d.clone();
    // The first to the top, one in the middle elsewhere, one gone, one new, one changed.
    let top = n.model.remove(hs[0]).unwrap();
    n.model.push((*top).clone());
    let mid = n.model.remove(hs[20]).unwrap();
    assert!(n.model.insert_run(Some(hs[5]), vec![mid]));
    n.remove_entity(hs[30]);
    line(&mut n, 99.0);
    n.modify_entity(hs[40], |e| e.common.ltscale = 2.0).unwrap();
    n.layers.push(Layer { name: "NEW".into(), ..Default::default() });
    n.layers[0].locked = true;
    let sheet = n.layouts[0].clone();
    n.layouts.insert(0, Layout { name: "Other".into(), ..sheet });
    n.layouts[1].name = "Renamed".into();
    let mut b = Block::new("DOOR");
    b.entities.push(Entity {
        handle: Handle(n.handseed),
        common: Common::default(),
        kind: EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 1.0 }),
    });
    n.handseed += 1;
    n.blocks.insert("DOOR".into(), Arc::new(b));
    both(&d, &n, &Hints::default());
    let mut r = n.clone();
    let mut b = (*r.blocks.remove("DOOR").unwrap()).clone();
    b.name = "GATE".into();
    r.blocks.insert("GATE".into(), Arc::new(b));
    assert!(both(&n, &r, &Hints::default()) < 200);
}

#[test]
fn a_whole_drawing_comes_from_nothing() {
    let mut d = Drawing::new_metric();
    for i in 0..3000 {
        line(&mut d, f64::from(i) / 3.0);
    }
    there(&nothing(), &d, &Hints::default());
}

#[test]
fn random_values_survive_the_difference() {
    // A small generator of its own: the same values in every run.
    let mut seed = 7u64;
    let mut next = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    fn make(next: &mut dyn FnMut(u64) -> u64, depth: u64) -> Value {
        match next(if depth > 3 { 5 } else { 8 }) {
            0 => Value::Null,
            1 => json!(next(5)),
            2 => json!([0.1, -0.0, 0.0, 1e300, 3.5][next(5) as usize]),
            3 => json!(["a", "b", "@0", "~"][next(4) as usize]),
            4 => json!({"x": next(3) as f64 * 0.1, "y": 0.7}),
            5 => Value::Array((0..next(6)).map(|_| make(next, depth + 1)).collect()),
            6 => Value::Array((0..next(6)).map(|i| json!({"name": format!("n{}", next(4) * 5 + i), "v": make(next, depth + 1)})).collect()),
            _ => Value::Object((0..next(6)).map(|i| (["x", "y", "*", "~", "k", "="][i as usize].to_string(), make(next, depth + 1))).collect()),
        }
    }
    let ways = Ways { matrices: vec![Mat3::translate(Vec2::new(0.1, 0.0)), Mat3::rotate(0.3)], shifts: vec![0.1] };
    for _ in 0..20_000 {
        let (a, b) = (make(&mut next, 0), make(&mut next, 0));
        match diff(&a, &b, &ways) {
            None => assert_eq!(a.to_string(), b.to_string()),
            Some(p) => {
                let p: Value = serde_json::from_str(&p.to_string()).unwrap();
                let mut got = a.clone();
                apply(&p, &mut got, &ways.matrices, &mut Budget::new()).unwrap_or_else(|e| panic!("{e}: {a} -> {b}: {p}"));
                assert_eq!(got.to_string(), b.to_string(), "{a}: {p}");
            }
        }
    }
}

#[test]
fn hostile_changes_are_refused_and_stay_small() {
    let mut d = Drawing::new_metric();
    let h = line(&mut d, 1.0).0;
    let was = d.digest(&mut Default::default());
    let big = "x".repeat(10_000);
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    let texts = [
        r#"{"model":{"gone":[999999,1]}}"#.to_string(),
        r#"{"model":{"gone":[1,4503599627370000]}}"#.into(),
        r#"{"model":{"gone":[-5,1]}}"#.into(),
        r#"{"model":{"gone":[1]}}"#.into(),
        r#"{"model":{"gone":[9223372036854775807,9223372036854775807]}}"#.into(),
        format!(r#"{{"model":{{"gone":[{h},1,-1,1]}}}}"#),
        format!(r#"{{"model":{{"alike":[{{"h":[{h},1],"p":{{"k":{{"a":"@7"}}}}}}]}}}}"#),
        format!(r#"{{"model":{{"alike":[{{"h":[{h},1],"p":{{"k":{{"b":null}}}}}}]}}}}"#),
        format!(r#"{{"model":{{"alike":[{{"h":[{h},1],"p":{{"k":[{{"nonsense":1}}]}}}}]}}}}"#),
        format!(
            r#"{{"model":{{"placed":[{{"items":[{{"h":{h},"c":{{}},"k":{{"type":"line","a":{{"x":0,"y":0,"z":0}},"b":{{"x":0,"y":0,"z":0}}}}}}]}}]}}}}"#
        ),
        r#"{"model":{"placed":[{"items":[{"h":0,"c":{},"k":{"type":"line","a":{"x":0,"y":0,"z":0},"b":{"x":0,"y":0,"z":0}}}]}]}}"#.into(),
        r#"{"model":{"placed":[{"after":77777,"items":[]}]}}"#.into(),
        format!(
            r#"{{"model":{{"placed":[{{"items":[{{"h":1000,"of":[{h},1,-1,1,-1,1],"p":{{"c":{{"layer":["{big}"]}}}}}}]}}]}},"tables":{{"handseed":[99999999999999999]}}}}"#
        ),
        // Billions of copies in a few bytes, of one object and of each other.
        format!(r#"{{"model":{{"placed":[{{"items":[{{"h":1000,"of":[{h},4503599627370000]}}]}}]}}}}"#),
        format!(r#"{{"model":{{"placed":[{{"items":[{{"h":{0},"of":[{h},4503599627370000]}}]}}]}}}}"#, h + 1),
        format!(r#"{{"model":{{"placed":[{{"items":[{{"h":4503599627370497,"of":[{h},1]}}]}}]}}}}"#),
        r#"{"blocks":{"NONE":null}}"#.into(),
        r#"{"blocks":{"A":{"was":"B"}}}"#.into(),
        r#"{"blocks":{"A":{}}}"#.into(),
        r#"{"layouts":[{"was":99}]}"#.into(),
        r#"{"tables":{"future":[1]}}"#.into(),
        r#"{"tables":{"layers":{"~":[-1000000]}}}"#.into(),
        r#"{"tables":{"layers":{"~":[-9223372036854775808]}}}"#.into(),
        r#"{"tables":{"layers":5}}"#.into(),
        r#"{"tables":{"layers":{"*":["a","b"]}}}"#.into(),
        r#"{"future":1}"#.into(),
        format!(r#"{{"tables":{{"layers":[{deep}]}}}}"#),
    ];
    for t in &texts {
        let r = serde_json::from_str::<Change>(t).map_err(|e| Misfit(e.to_string())).and_then(|c| c.apply(&d));
        assert!(r.is_err(), "{}", t.chars().take(200).collect::<String>());
        assert_eq!(d.digest(&mut Default::default()), was);
    }
    // A short record that makes a long one: every copy of a copy doubles it.
    let grow = format!(r#"{{"tables":{{"layers":{{"*":{{"name":["{}"]}}}}}}}}"#, "x".repeat(1 << 20));
    let mut many = Drawing::new_metric();
    many.layers = (0..2000).map(|i| Layer { name: format!("L{i}"), ..Default::default() }).collect();
    assert!(serde_json::from_str::<Change>(&grow).unwrap().apply(&many).is_err());
}

#[test]
fn pictures_are_written_as_base64() {
    for n in 0..5 {
        let mut d = Drawing::new_metric();
        d.pictures3d.push(Picture3d { name: "p".into(), file: Arc::new(PictureFile3d::new((0..n).map(|i| 250 + i).collect())) });
        both(&Drawing::new_metric(), &d, &Hints::default());
    }
    for bad in ["A", "AAAAA", "A?==", "é"] {
        assert!(serde_json::from_value::<Base64>(json!(bad)).is_err());
    }
}

/// Whatever is in it, a drawing can be written and read again.
/// Written in slices of any size it is the text of the change from nothing, and what happens to the
/// drawing between two slices is not in it.
#[test]
fn a_whole_drawing_is_written_in_slices() {
    let mut d = Drawing::new_metric();
    let hs: Vec<Handle> = (0..3000).map(|i| line(&mut d, f64::from(i))).collect();
    for name in ["A", "B", "C"] {
        let mut b = Block::new(name);
        if name != "B" {
            b.entities.push(Entity {
                handle: d.new_handle(),
                common: Common::default(),
                kind: EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 1.0 }),
            });
        }
        d.blocks.insert(name.into(), Arc::new(b));
    }
    let sheet = Layout { name: "Other".into(), ..d.layouts[0].clone() };
    d.layouts.push(sheet);
    let circle = EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 1.0 });
    let space = Space::Paper(d.layouts[0].name.clone());
    d.add(&space, Common::default(), circle).unwrap();
    let mut whole = String::new();
    assert!(Writer::new(Arc::new(d.clone())).write(&mut whole, usize::MAX).unwrap());
    let same: Value = serde_json::from_str(&whole).unwrap();
    assert_eq!(same, serde_json::to_value(Change::between(&nothing(), &d, &Hints::default()).unwrap()).unwrap());
    for most in [1, 700, 50_000, usize::MAX] {
        let mut now = Arc::new(d.clone());
        let mut w = Writer::new(now.clone());
        let (mut out, mut slices) = (String::new(), 0);
        while !w.write(&mut out, most).unwrap() {
            slices += 1;
            // Somebody goes on drawing.
            let d = Arc::make_mut(&mut now);
            d.remove_entity(hs[slices % hs.len()]);
            line(d, 0.5);
            d.blocks.remove("A");
            d.layers[0].locked = true;
        }
        assert!(out == whole, "slices of {most}");
        assert!(slices >= whole.len() / most.max(300) / 2, "{slices} slices of {most}");
        assert!(w.write(&mut out, most).unwrap() && out == whole);
    }
    let mut bare = nothing();
    bare.handseed = 7;
    let (mut out, bare) = (String::new(), Arc::new(bare));
    assert!(Writer::new(bare.clone()).write(&mut out, usize::MAX).unwrap());
    assert_eq!(
        serde_json::from_str::<Value>(&out).unwrap(),
        serde_json::to_value(Change::between(&nothing(), &bare, &Hints::default()).unwrap()).unwrap()
    );
}

#[test]
fn undefined_numbers_count_as_zero() {
    let mut d = Drawing::new_metric();
    let h = line(&mut d, f64::NAN);
    d.scales.push(AnnoScale { name: "odd".into(), paper_units: f64::INFINITY, drawing_units: f64::NAN });
    let text = serde_json::to_string(&Change::between(&nothing(), &d, &Hints::default()).unwrap()).unwrap();
    let back = serde_json::from_str::<Change>(&text).unwrap().apply(&nothing()).unwrap();
    assert_eq!(back.digest(&mut Default::default()), d.digest(&mut Default::default()));
    assert!(matches!(&back.entity(h).unwrap().kind, EntityKind::Line(l) if l.a.x == 0.0));
    assert_eq!(back.scales.last().unwrap().paper_units, 0.0);
}
