//! Dimensions on a wall measure along the wall: their number is never the one of their shadow on the plan.

use bidcad_doc::{Dimension, Drawing, EntityKind, Handle};
use bidcad_geom::{Plane, Vec3};
use bidcad_io::{SaveOptions, Version, read, write_with};

/// A wall that faces south, one that leans and faces east, and the plan itself.
const WALLS: [Vec3; 3] = [Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.6, 0.0, 0.8), Vec3::new(0.0, 0.0, 1.0)];

fn g(code: i32, v: impl std::fmt::Display) -> String {
    format!("{code}\n{v}\n")
}

fn p(code: i32, v: Vec3) -> String {
    g(code, v.x) + &g(code + 10, v.y) + &g(code + 20, v.z)
}

/// The dimensions of one wall, from points in its own coordinates: aligned 5, turned (upright) 3, angle 40 degrees;
/// `n` numbers them, `old` is what the file says they measure. The first has its picture.
fn dims(wall: Vec3, n: u32, old: f64) -> String {
    let plane = Plane::tilted(wall);
    let w = |x: f64, y: f64| {
        let q = Vec3::new(1000.0 + x, 500.0 + y, 7.0);
        plane.map_or(q, |s| s.world(q))
    };
    let head = |i: u32, block: &str, ty: i64, def: Vec3, text: (f64, f64)| {
        g(0, "DIMENSION")
            + &g(5, format!("{n}{i}"))
            + &g(100, "AcDbEntity")
            + &g(8, 0)
            + &g(100, "AcDbDimension")
            + &g(2, block)
            + &p(10, def)
            + &p(11, Vec3::new(1000.0 + text.0, 500.0 + text.1, 7.0))
            + &g(70, ty)
            + &g(42, old)
            + &g(3, "Standard")
            + &p(210, wall)
    };
    let t = 40f64.to_radians();
    head(1, &format!("*D{n}"), 33, w(-0.8, 1.0), (1.4, 3.0))
        + &g(100, "AcDbAlignedDimension")
        + &p(13, w(0.0, 0.0))
        + &p(14, w(3.0, 4.0))
        + &head(2, "", 32, w(9.0, 3.0), (9.0, 1.5))
        + &g(100, "AcDbAlignedDimension")
        + &p(13, w(0.0, 0.0))
        + &p(14, w(4.0, 3.0))
        + &g(50, 90)
        + &g(100, "AcDbRotatedDimension")
        + &head(3, "", 34, w(1.0, 0.0), (3.0, 1.0))
        + &g(100, "AcDb2LineAngularDimension")
        + &p(13, w(t.cos(), t.sin()))
        + &p(14, w(8.0 * t.cos(), 8.0 * t.sin()))
        + &p(15, w(8.0, 0.0))
        + &p(16, Vec3::new(1000.0 + 4.0 * (t / 2.0).cos(), 500.0 + 4.0 * (t / 2.0).sin(), 7.0))
}

fn file(old: f64) -> String {
    let blocks: String = (1..=3)
        .map(|n| {
            g(0, "BLOCK")
                + &g(8, 0)
                + &g(100, "AcDbBlockBegin")
                + &g(2, format!("*D{n}"))
                + &g(70, 1)
                + &p(10, Vec3::ZERO)
                + &g(0, "CIRCLE")
                + &g(8, 0)
                + &g(100, "AcDbCircle")
                + &p(10, Vec3::new(1001.0, 502.0, 0.0))
                + &g(40, 0.25)
                + &g(0, "ENDBLK")
                + &g(8, 0)
                + &g(100, "AcDbBlockEnd")
        })
        .collect();
    let all: String = WALLS.iter().zip(1..).map(|(w, n)| dims(*w, n, old)).collect();
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{all}0\nENDSEC\n0\nEOF\n"
    )
}

fn dimension(d: &Drawing, h: &str) -> Dimension {
    match d.entity(Handle::parse_hex(h).unwrap()).map(|e| &e.kind) {
        Some(EntityKind::Dimension(d)) => d.clone(),
        other => panic!("{h}: {other:?}"),
    }
}

/// Number and text of the three dimensions of wall `n`.
fn says(d: &Drawing, n: usize) -> [(f64, String); 3] {
    [1, 2, 3].map(|i| {
        let dm = dimension(d, &format!("{n}{i}"));
        let v = bidcad_render::measured_in(d, &dm);
        (if i == 3 { v.to_degrees() } else { v }, bidcad_render::dimension_in(d, &dm).value)
    })
}

fn check(d: &Drawing, when: &str) {
    for n in 1..=3 {
        for ((v, text), want) in says(d, n).into_iter().zip([(5.0, "5"), (3.0, "3"), (40.0, "40")]) {
            assert!(
                (v - want.0).abs() < 1e-9 && text.trim_end_matches('°').trim_end_matches('0').trim_end_matches('.') == want.1.trim_end_matches('0'),
                "wall {n} {when}: {v}, {text}"
            );
        }
    }
}

fn save(d: &Drawing, name: &str, v: Version) -> Vec<u8> {
    write_with(d, name, &SaveOptions { version: Some(v), binary: false }).unwrap()
}

#[test]
fn the_number_is_the_length_along_the_wall() {
    // The number the file says may be old or missing: the points count.
    for old in [5.0, 77.0, 0.0] {
        let d = read(file(old).as_bytes(), "x.dxf").unwrap();
        check(&d, "opened");
        let dxf = read(&save(&d, "x.dxf", Version::R2018), "x.dxf").unwrap();
        check(&dxf, "from a DXF");
        for v in [Version::R2000, Version::R2007, Version::R2018] {
            check(&read(&save(&d, "x.dwg", v), "x.dwg").unwrap(), "from a DWG");
        }
    }
}

#[test]
fn an_untouched_one_shows_its_picture_and_goes_back_as_it_came() {
    let d = read(file(5.0).as_bytes(), "x.dxf").unwrap();
    assert_eq!(dimension(&d, "11").block.as_deref(), Some("*D1"));
    // The picture's circle is on the screen.
    let l = bidcad_render::build(&d, &bidcad_doc::Space::Model, &bidcad_render::Options::default());
    let h = Handle::parse_hex("11").unwrap();
    let near = |p: &bidcad_geom::Vec2| (p.dist(bidcad_geom::Vec2::new(1001.0, 502.0)) - 0.25).abs() < 0.02;
    assert!(l.prims.iter().filter(|p| p.handle == h).flat_map(|p| l.points(p)).any(near));
    // Its points are those of the file again.
    let text = String::from_utf8(save(&d, "x.dxf", Version::R2018)).unwrap();
    let back = read(text.as_bytes(), "x.dxf").unwrap();
    for n in ["11", "12", "13", "21", "22", "23"] {
        let (a, b) = (dimension(&d, n), dimension(&back, n));
        for (x, y) in [(a.p13, b.p13), (a.p14, b.p14), (a.defpt, b.defpt), (a.p15, b.p15), (a.p16, b.p16)] {
            assert!((x - y).len() < 1e-9, "{n}: {x:?} {y:?}");
        }
    }
}

#[test]
fn one_that_was_changed_stays_on_its_wall_with_the_right_number() {
    let mut d = read(file(5.0).as_bytes(), "x.dxf").unwrap();
    for n in ["11", "21"] {
        d.modify_entity(Handle::parse_hex(n).unwrap(), |e| {
            if let EntityKind::Dimension(dm) = &mut e.kind {
                // To (6,8) on the wall: ten.
                dm.p14 = dm.p13 + Vec3::new(6.0, 8.0, 0.0);
                dm.block = None;
            }
        })
        .unwrap();
    }
    for (name, v) in [("x.dxf", Version::R2018), ("x.dwg", Version::R2000), ("x.dwg", Version::R2018)] {
        let back = read(&save(&d, name, v), name).unwrap();
        for (n, wall) in [("11", WALLS[0]), ("21", WALLS[1])] {
            assert!((bidcad_render::measured_in(&back, &dimension(&back, n)) - 10.0).abs() < 1e-9, "{n} {name}");
            let c = &back.entity(Handle::parse_hex(n).unwrap()).unwrap().common;
            assert!((c.extrusion.normalized() - wall).len() < 1e-9, "{n} {name}: {:?}", c.extrusion);
        }
    }
}

#[test]
fn from_below_a_slanted_length_is_the_one_of_the_file() {
    // Turned by 30 degrees in the mirrored plane: from (0,0) to (-4,3) there is 4 cos 30 + 3 sin 30 along it.
    let text = "0\nSECTION\n2\nENTITIES\n".to_string()
        + &g(0, "DIMENSION")
        + &g(5, "31")
        + &g(100, "AcDbEntity")
        + &g(8, 0)
        + &g(100, "AcDbDimension")
        + &p(10, Vec3::new(-4.0, 3.0, 0.0))
        + &p(11, Vec3::new(2.0, 2.0, 0.0))
        + &g(70, 32)
        + &g(3, "Standard")
        + &p(210, Vec3::new(0.0, 0.0, -1.0))
        + &g(100, "AcDbAlignedDimension")
        + &p(13, Vec3::ZERO)
        + &p(14, Vec3::new(-4.0, 3.0, 0.0))
        + &g(50, 30)
        + &g(100, "AcDbRotatedDimension")
        + "0\nENDSEC\n0\nEOF\n";
    let d = read(text.as_bytes(), "x.dxf").unwrap();
    let want = 4.0 * 30f64.to_radians().cos() + 3.0 * 0.5;
    assert!((bidcad_render::measured_in(&d, &dimension(&d, "31")) - want).abs() < 1e-9);
    let back = read(&save(&d, "x.dxf", Version::R2018), "x.dxf").unwrap();
    assert!((bidcad_render::measured_in(&back, &dimension(&back, "31")) - want).abs() < 1e-9);
}

#[test]
fn directions_no_wall_has_do_no_harm() {
    for n in ["nan", "inf", "1e308", "-1e308", "0", "1e-320"] {
        for m in ["0", "-1", "nan", "1e308"] {
            let text = file(5.0).replace("210\n0\n220\n-1\n230\n0\n", &format!("210\n{n}\n220\n{m}\n230\n0\n"));
            if let Ok(d) = read(text.as_bytes(), "x.dxf") {
                let _ = save(&d, "x.dxf", Version::R2018);
                let _ = bidcad_render::build(&d, &bidcad_doc::Space::Model, &bidcad_render::Options::default());
            }
        }
    }
}
