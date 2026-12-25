//! An angular dimension between two lines: the one of their four angles that its arc is in.

use bidcad_doc::{DimKind, DimStyle, Dimension};
use bidcad_geom::{Vec2, Vec3};
use bidcad_render::{LineRole, dimension_geometry};

/// Between the lines `a` and `b`, the arc through `at`.
fn dim(a: (Vec2, Vec2), b: (Vec2, Vec2), at: Vec2) -> Dimension {
    Dimension {
        kind: DimKind::Angular,
        defpt: b.0.to3(0.0),
        text_mid: Vec3::ZERO,
        p13: a.0.to3(0.0),
        p14: a.1.to3(0.0),
        p15: b.1.to3(0.0),
        p16: at.to3(0.0),
        text: String::new(),
        style: "Standard".into(),
        measurement: 0.0,
        text_rotation: 0.0,
        user_text_pos: false,
        block: None,
        overrides: Default::default(),
        assoc: Vec::new(),
        marks: Default::default(),
    }
}

fn at(deg: f64, r: f64) -> Vec2 {
    Vec2::from_angle(deg.to_radians()) * r
}

fn degrees(d: &Dimension) -> f64 {
    let g = dimension_geometry(d, &DimStyle::default(), 1.0);
    assert!(g.lines.iter().flatten().all(|p| p.is_finite()) && g.text_pos.is_finite(), "{d:?}");
    g.measurement.to_degrees()
}

/// The extension lines, each as its two ends.
fn ext(d: &Dimension) -> Vec<(Vec2, Vec2)> {
    dimension_geometry(d, &DimStyle::default(), 1.0).lines_of(LineRole::Ext).map(|l| (l[0], l[1])).collect()
}

#[test]
fn each_of_the_four_angles_whichever_way_the_lines_run() {
    for second in [90.0, 40.0] {
        let o = Vec2::new(3.0, -2.0);
        // Lines through the vertex, ending in it, and with a gap to it.
        for inner in [-10.0, 0.0, 2.0] {
            let (a, b) = ((o + at(0.0, inner), o + at(0.0, 10.0)), (o + at(second, inner), o + at(second, 10.0)));
            for (from, to) in [(0.0, second), (second, 180.0), (180.0, 180.0 + second), (180.0 + second, 360.0)] {
                for share in [0.1, 0.5, 0.9] {
                    let p = o + at(from + (to - from) * share, 5.0);
                    for a in [a, (a.1, a.0)] {
                        for b in [b, (b.1, b.0)] {
                            for (a, b) in [(a, b), (b, a)] {
                                let got = degrees(&dim(a, b, p));
                                assert!((got - (to - from)).abs() < 1e-9, "{second}, {inner}: {got} instead of {}", to - from);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn an_extension_line_starts_at_the_end_nearest_to_the_arc() {
    let st = DimStyle::default();
    let near = |a: Vec2, b: Vec2| a.dist(b) < 1e-9;
    // The first line reaches the arc: none. The second lies on the other side of the vertex: from
    // its nearest end over the vertex to the arc.
    let d = dim((Vec2::new(1.0, 0.0), Vec2::new(10.0, 0.0)), (Vec2::new(0.0, -8.0), Vec2::new(0.0, -2.0)), at(45.0, 5.0));
    let l = ext(&d);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(near(l[0].0, Vec2::new(0.0, -2.0 + st.ext_offset)) && near(l[0].1, Vec2::new(0.0, 5.0 + st.ext_extend)), "{l:?}");
    // Both lines end before the arc, or begin after it.
    let d = dim((Vec2::ZERO, Vec2::new(3.0, 0.0)), (Vec2::new(0.0, 7.0), Vec2::new(0.0, 9.0)), at(45.0, 5.0));
    let l = ext(&d);
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(near(l[0].0, Vec2::new(3.0 + st.ext_offset, 0.0)) && near(l[1].0, Vec2::new(0.0, 7.0 - st.ext_offset)), "{l:?}");
    // The one left out with DIMSE1 is the first line's.
    let g = dimension_geometry(&d, &DimStyle { suppress_ext1: true, ..st }, 1.0);
    assert_eq!(g.lines_of(LineRole::Ext).count(), 1);
    assert!(g.lines_of(LineRole::Ext).all(|l| l[0].x.abs() < 1e-9));
}

#[test]
fn lines_and_arcs_without_an_angle_do_no_harm() {
    let (x, y) = ((Vec2::ZERO, Vec2::new(10.0, 0.0)), (Vec2::ZERO, Vec2::new(0.0, 10.0)));
    // Side by side, the same line, a line that is a point: 0, and no arc.
    for b in [(Vec2::new(0.0, 5.0), Vec2::new(10.0, 5.0)), x, (Vec2::new(4.0, 4.0), Vec2::new(4.0, 4.0))] {
        let d = dim(x, b, Vec2::new(3.0, 3.0));
        assert_eq!(degrees(&d), 0.0, "{b:?}");
        let g = dimension_geometry(&d, &DimStyle::default(), 1.0);
        assert!(g.lines.is_empty() && g.value == "0°" && g.text_pos == Vec2::new(3.0, 3.0), "{b:?}: {}", g.value);
    }
    // The arc's point on the vertex, and exactly on each side of each line.
    assert!((degrees(&dim(x, y, Vec2::ZERO)) - 90.0).abs() < 1e-9);
    for deg in [0.0, 90.0, 180.0, 270.0] {
        assert!((degrees(&dim(x, y, at(deg, 5.0))) - 90.0).abs() < 1e-9, "{deg}");
    }
    // On one line: the angle to where the other line is, whichever way it is named.
    let v = Vec2::new(5219.0, 0.0);
    for up in [(Vec2::new(2925.0, 1100.0), v), (v, Vec2::new(2925.0, 1100.0))] {
        let got = degrees(&dim(up, (Vec2::new(3462.0, 0.0), v), Vec2::new(4804.0, 0.0)));
        assert!((got - (1100f64 / 2294.0).atan().to_degrees()).abs() < 1e-9, "{got}");
    }
    // Numbers no drawing has.
    for v in [f64::NAN, f64::INFINITY, 1e300] {
        let d = dim((Vec2::new(v, 0.0), Vec2::new(10.0, v)), y, Vec2::new(1.0, v));
        let _ = dimension_geometry(&d, &DimStyle::default(), 1.0);
    }
}

#[test]
fn ends_and_arcs_far_out_never_stop_the_program() {
    let ends = [0.0, 1.0, -3.0, 1e154, -1e155, 1e300, -1.7e308, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    for a in ends {
        for b in ends {
            for c in ends {
                for e in ends {
                    let d = dim((Vec2::new(a, 0.0), Vec2::new(b, c)), (Vec2::new(0.0, e), Vec2::new(c, a)), Vec2::new(e, b));
                    let _ = dimension_geometry(&d, &DimStyle::default(), 1.0);
                }
            }
        }
    }
}
