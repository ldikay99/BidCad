//! LEADER as written: every group of the AcDbLeader subclass that readers need to draw the
//! arrowhead (DXF reference: 71 arrowhead flag, 72 path type, 73 creation flag, 40/41
//! annotation size, 76 vertex count matching the 10 groups), at every version, ASCII and
//! binary, and through a read-back (regression: Q.16 item 6b, 73/40/41 were missing).

use bidcad_doc::{Common, Drawing, EntityKind, Leader, Space};
use bidcad_dxf::{Tag, Version};
use bidcad_geom::Vec3;
use bidcad_io::{SaveOptions, read, write_with};

fn drawing(arrow: bool, vertices: usize) -> Drawing {
    let mut d = Drawing::new_metric();
    let vertices = (0..vertices).map(|i| Vec3::new(10.0 * i as f64, 5.0 * (i % 2) as f64, 0.0)).collect();
    let style = d.dim_styles.first().map(|s| s.name.clone()).unwrap_or_else(|| "Standard".into());
    d.add(&Space::Model, Common::default(), EntityKind::Leader(Leader { vertices, arrow, spline: false, style })).unwrap();
    d
}

/// The groups of the first LEADER record of a written file.
fn leader_tags(bytes: &[u8]) -> Vec<Tag> {
    let tags = bidcad_dxf::parse(bytes).unwrap();
    bidcad_dxf::records(&tags).into_iter().find(|(name, _)| name == "LEADER").map(|(_, t)| t.to_vec()).expect("a LEADER is written")
}

fn int(t: &[Tag], code: i32) -> Option<i64> {
    t.iter().find(|g| g.code == code).map(Tag::i64)
}
fn real(t: &[Tag], code: i32) -> Option<f64> {
    t.iter().find(|g| g.code == code).map(Tag::f64)
}

#[test]
fn leader_carries_creation_flag_annotation_size_and_vertex_count() {
    for v in Version::ALL {
        for binary in [false, true] {
            let d = drawing(true, 3);
            let bytes = write_with(&d, "l.dxf", &SaveOptions { version: Some(v), binary }).unwrap();
            let t = leader_tags(&bytes);
            let at = format!("{v:?} binary={binary}");
            assert_eq!(int(&t, 71), Some(1), "{at}: arrowhead flag");
            assert_eq!(int(&t, 72), Some(0), "{at}: straight path");
            assert_eq!(int(&t, 73), Some(3), "{at}: created without annotation");
            assert!(real(&t, 40).is_some_and(|h| h > 0.0), "{at}: annotation height 40");
            assert!(real(&t, 41).is_some(), "{at}: annotation width 41");
            let tens = t.iter().filter(|g| g.code == 10).count();
            assert_eq!(int(&t, 76), Some(3), "{at}: vertex count");
            assert_eq!(tens, 3, "{at}: one 10 group per vertex");
            // The groups come in the reference's order: 76 right before the vertices, the
            // annotation size before 76.
            let pos = |code: i32| t.iter().position(|g| g.code == code).unwrap();
            assert!(pos(73) < pos(40) && pos(40) < pos(41) && pos(41) < pos(76) && pos(76) < pos(10), "{at}: group order");

            let back = read(&bytes, "l.dxf").unwrap();
            let l = back.model.iter().find_map(|e| if let EntityKind::Leader(l) = &e.kind { Some(l.clone()) } else { None }).unwrap();
            let orig = d.model.iter().find_map(|e| if let EntityKind::Leader(l) = &e.kind { Some(l.clone()) } else { None }).unwrap();
            assert_eq!(l, orig, "{at}: the leader reads back the same");
        }
    }
}

#[test]
fn leader_without_arrowhead_keeps_its_flag() {
    let bytes = write_with(&drawing(false, 2), "l.dxf", &SaveOptions::default()).unwrap();
    let t = leader_tags(&bytes);
    assert_eq!(int(&t, 71), Some(0));
    assert_eq!(int(&t, 76), Some(2));
    assert_eq!(int(&t, 73), Some(3));
}

#[test]
fn rewriting_a_read_leader_is_idempotent() {
    let first = write_with(&drawing(true, 4), "l.dxf", &SaveOptions::default()).unwrap();
    let second = write_with(&read(&first, "l.dxf").unwrap(), "l.dxf", &SaveOptions::default()).unwrap();
    assert_eq!(leader_tags(&first), leader_tags(&second));
}
