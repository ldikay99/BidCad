//! An angle between two lines read from a file is the one the file says (group 42), whichever ends of
//! the lines it names, and is written with it.

use bidcad_doc::EntityKind;

/// Two lines that cross at 23.15 degrees; the arc in the narrow angle on the side given.
fn file(swap: (bool, bool), side: f64) -> String {
    let t = 23.15f64.to_radians();
    let on = |angle: f64, r: f64| (1200.0 + r * angle.cos(), -350.0 + r * angle.sin());
    let pair = |angle: f64, swap: bool| {
        let (a, b) = (on(angle, 400.0), on(angle, 2900.0));
        if swap { (b, a) } else { (a, b) }
    };
    let ((a, b), (c, e)) = (pair(0.0, swap.0), pair(t, swap.1));
    let p = on(t / 2.0, 1500.0 * side);
    let xy = |code: i32, p: (f64, f64)| format!("{code}\n{}\n{}\n{}\n", p.0, code + 10, p.1);
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nDIMENSION\n5\n2A\n100\nAcDbEntity\n8\n0\n100\nAcDbDimension\n{}70\n2\n42\n{t}\n3\nStandard\n100\nAcDb2LineAngularDimension\n{}{}{}{}0\nENDSEC\n0\nEOF\n",
        xy(10, c),
        xy(13, a),
        xy(14, b),
        xy(15, e),
        xy(16, p),
    )
}

#[test]
fn the_angle_of_the_file_is_the_angle_shown_and_written() {
    for swap in [(false, false), (true, false), (false, true), (true, true)] {
        for side in [1.0, -1.0] {
            let d = bidcad_io::read_dxf(file(swap, side).as_bytes()).unwrap();
            let EntityKind::Dimension(dm) = &d.model.iter().next().unwrap().kind else { panic!("not a dimension") };
            let g = bidcad_render::dimension_in(&d, dm);
            assert!(dm.measurement > 0.4 && (g.measurement - dm.measurement).abs() < 1e-9, "{swap:?} {side}: {}", g.measurement.to_degrees());
            assert_eq!(g.value, "23°");
            let back = bidcad_io::read_dxf(bidcad_io::write_dxf(&d).as_bytes()).unwrap();
            let EntityKind::Dimension(b) = &back.model.iter().next().unwrap().kind else { panic!("not a dimension") };
            assert!((b.measurement - dm.measurement).abs() < 1e-9, "written: {}", b.measurement.to_degrees());
        }
    }
}
