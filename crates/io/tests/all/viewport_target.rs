//! What a viewport shows: its centre counts from its target, along the axes of its view. Sheets of other
//! programs with a target of their own showed another part of the drawing, or nothing.

use bidcad_doc::EntityKind;
use bidcad_geom::Vec2;
use bidcad_io::read;

/// The point in the middle of a viewport with centre, direction, target and twist.
fn shows(groups: &[(i32, f64)]) -> Vec2 {
    let mut text = String::from(
        "0\nSECTION\n2\nENTITIES\n0\nVIEWPORT\n5\nE1\n100\nAcDbEntity\n67\n1\n410\nLayout1\n8\n0\n100\nAcDbViewport\n10\n5\n20\n5\n30\n0\n40\n4\n41\n4\n68\n2\n69\n2\n45\n100\n",
    );
    for (c, v) in groups {
        text.push_str(&format!("{c}\n{v}\n"));
    }
    text.push_str("0\nENDSEC\n0\nEOF\n");
    let d = read(text.as_bytes(), "x.dxf").unwrap();
    d.layouts
        .iter()
        .flat_map(|l| l.entities.iter())
        .find_map(|e| if let EntityKind::Viewport(v) = &e.kind { Some(v.view_center) } else { None })
        .unwrap()
}

#[test]
fn a_viewport_shows_what_its_target_and_centre_say() {
    let near = |a: Vec2, b: Vec2| assert!(a.dist(b) < 1e-9, "{a:?} and not {b:?}");
    let target = [(17, 700.0), (27, 1300.0), (37, 0.0)];
    let with = |more: &[(i32, f64)]| [&target[..], more].concat();
    let above = [(16, 0.0), (26, 0.0), (36, 1.0)];
    near(shows(&[(12, -200.0), (22, 3000.0)]), Vec2::new(-200.0, 3000.0));
    near(shows(&with(&[(12, -200.0), (22, 3000.0)])), Vec2::new(500.0, 4300.0));
    near(shows(&with(&[&above[..], &[(12, -200.0), (22, 3000.0)]].concat())), Vec2::new(500.0, 4300.0));
    // From the side it looks at its target.
    near(shows(&with(&[(12, 0.0), (22, 0.0), (16, 1.0), (26, -1.0), (36, 1.0), (51, 30.0)])), Vec2::new(700.0, 1300.0));
    // Turned by 90 degrees, what is to the right of the target in the drawing is above it in the view.
    near(shows(&with(&[&above[..], &[(12, 0.0), (22, 50.0), (51, 90.0)]].concat())), Vec2::new(750.0, 1300.0));
}
