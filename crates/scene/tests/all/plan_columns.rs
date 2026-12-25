//! A house with columns, drawn as such houses are: thin walls from column to column, filled boxes
//! on a grid, a window that runs past a column and a column that stands free in a room. And walls
//! that do not close: what stands behind them is indoors all the same.

use bidcad_doc::{EntityKind, Hatch, HatchLoop, Shape3d};
use bidcad_geom::{PolyVertex, Vec2};
use bidcad_scene::plan::{PlanObject, PlanResult, RoomKind};

use super::plan::{Pen, components, is_window, opens, v, walls};

const INK: &str = "PDF Black 0.18 mm";
/// Half a column, half an outer and half an inner wall.
const C: f64 = 0.15;
const W: f64 = 0.075;
const T: f64 = 0.05;

fn boxed(p: &mut Pen, x: [f64; 2], y: [f64; 2]) {
    p.rect(INK, v(x[0], y[0]), v(x[1], y[1]));
}

fn filled(p: &mut Pen, c: Vec2, h: Vec2) {
    let vertices = [v(-h.x, -h.y), v(h.x, -h.y), v(h.x, h.y), v(-h.x, h.y)].map(|q| PolyVertex::new(p.p(c + q))).to_vec();
    let hatch = Hatch {
        pattern: "SOLID".into(),
        solid: true,
        loops: vec![HatchLoop { vertices, outer: true, sources: Vec::new() }],
        scale: 1.0,
        angle: 0.0,
        associative: false,
        style: 0,
        elevation: 0.0,
        gradient: None,
        origin: Vec2::ZERO,
        background: None,
        pattern_lines: Vec::new(),
    };
    p.add(INK, EntityKind::Hatch(hatch));
}

/// A leaf standing open and the arc it turns on.
fn door(p: &mut Pen, hinge: Vec2, wide: f64, along: f64, into: f64) {
    p.line(INK, hinge, hinge + Vec2::from_angle(into) * wide);
    let (a, b) = (along.min(into), along.max(into));
    let (a, b) = if b - a > std::f64::consts::PI { (b, a + std::f64::consts::TAU) } else { (a, b) };
    p.arc(INK, hinge, wide, a, b);
}

/// 12.0 x 8.0 m on a grid of 4.0 m: two rooms in the west, a large one in the east.
fn house(unit: i64, turn: bool) -> Pen {
    drawn(unit, turn, &[(4.0 + C, 8.0 - C), (8.0 + C, 12.0 - C)])
}

/// The same with these boxes in the north wall, east of 4.0.
fn drawn(unit: i64, turn: bool, north: &[(f64, f64)]) -> Pen {
    let mut p = Pen::new(unit);
    // The outer walls end at the columns; the window from 2.8 to 5.2 passes the one at 4.0.
    for (a, b) in [(C, 2.8), (5.2, 8.0 - C), (10.0, 12.0 - C)] {
        boxed(&mut p, [a, b], [-W, W]);
    }
    for (a, b) in [(C, 1.0), (2.5, 4.0 - C)].iter().chain(north) {
        boxed(&mut p, [*a, *b], [8.0 - W, 8.0 + W]);
    }
    for (a, b) in [(C, 4.0 - C), (4.0 + C, 8.0 - C)] {
        boxed(&mut p, [-W, W], [a, b]);
    }
    for (a, b) in [(C, 2.0), (2.9, 4.0 - C), (4.0 + C, 8.0 - C)] {
        boxed(&mut p, [12.0 - W, 12.0 + W], [a, b]);
    }
    for (a, b, y) in [(2.8, 5.2, 0.0), (8.0 + C, 10.0, 0.0), (1.0, 2.5, 8.0)] {
        boxed(&mut p, [a, b], [y - W, y + W]);
        for o in [-0.02, 0.02] {
            p.line(INK, v(a, y + o), v(b, y + o));
        }
    }
    // The inner walls run on under the columns.
    for (a, b) in [(W, 1.0), (1.9, 6.0 - T)] {
        boxed(&mut p, [a, b], [4.0 - T, 4.0 + T]);
    }
    for (a, b) in [(W, 1.0), (1.9, 8.0 - W)] {
        boxed(&mut p, [6.0 - T, 6.0 + T], [a, b]);
    }
    let quarter = std::f64::consts::FRAC_PI_2;
    door(&mut p, v(1.0, 4.0 + T), 0.9, 0.0, quarter);
    door(&mut p, v(6.0 + T, 1.0), 0.9, quarter, 0.0);
    door(&mut p, v(12.0 - W, 2.0), 0.9, quarter, 2.0 * quarter);
    for i in 0..12 {
        let c = v(4.0 * f64::from(i % 4), 4.0 * f64::from(i / 4));
        filled(&mut p, c, v(C, C));
        if !turn {
            boxed(&mut p, [c.x - C, c.x + C], [c.y - C, c.y + C]);
        }
    }
    p
}

fn columns(r: &PlanResult) -> Vec<&PlanObject> {
    r.objects.iter().filter(|o| o.called == "Column").collect()
}

#[test]
fn columns_are_no_walls_and_windows_pass_them() {
    for (unit, bare) in [(4, false), (6, true), (2, false)] {
        let p = house(unit, bare);
        let r = p.run();
        let near = |a: f64, b: f64| (a - b).abs() < 0.03;
        let thick: Vec<f64> = walls(&r).iter().map(|w| w.t / p.k).collect();
        assert!(
            thick.iter().all(|t| near(*t, 2.0 * W) || near(*t, 2.0 * T)),
            "{:?}",
            walls(&r).iter().map(|w| (w.t / p.k, w.pts.iter().map(|q| *q / p.k).collect::<Vec<_>>())).collect::<Vec<_>>()
        );
        let mut wide: Vec<f64> = opens(&r).iter().filter(|o| is_window(o.kind)).map(|o| o.a.dist(o.b) / p.k).collect();
        wide.sort_by(f64::total_cmp);
        assert!(wide.len() == 3 && near(wide[0], 1.5) && near(wide[1], 1.85) && near(wide[2], 2.4), "{wide:?} {:?}", r.report.assumptions);
        assert_eq!(opens(&r).len(), 6, "{:?}", r.report.counts);
        let mut rooms: Vec<f64> = r.report.rooms.iter().map(|q| q.area).collect();
        rooms.sort_by(f64::total_cmp);
        assert!(rooms.len() == 3 && rooms[2] > 44.0, "{rooms:?} {:?}", r.report.warnings);
        let posts = columns(&r);
        assert_eq!(posts.len(), 12, "{:?}", r.report.counts);
        assert!(posts.iter().all(|o| matches!(&o.model.shape, Shape3d::Box { size } if near(size.x / p.k, 0.3) && size.z / p.k > 2.4)));
        assert!(r.report.assumptions.iter().any(|a| a.starts_with("12 filled boxes are columns")), "{:?}", r.report.assumptions);
    }
}

/// Glass from a column past the next one to the corner has no wall at either end of it. It is not
/// read yet, and the room behind it does not close; that is said with the place of the window
/// beside it, which leads nowhere. A house that is read whole says nothing.
#[test]
fn a_window_without_a_room_is_said() {
    let lost = |r: &PlanResult| r.report.warnings.iter().filter(|w| w.contains("no closed room on either side")).cloned().collect::<Vec<_>>();
    let r = house(4, false).run();
    assert!(r.report.rooms.len() == 3 && lost(&r).is_empty(), "{:?}", r.report.warnings);
    let mut p = drawn(4, false, &[(4.0 + C, 12.0 - C)]);
    for o in [-0.02, 0.02] {
        p.line(INK, v(4.0 + C, 8.0 + o), v(12.0 - C, 8.0 + o));
    }
    let r = p.run();
    assert!(r.report.rooms.len() < 3);
    assert!(matches!(&lost(&r)[..], [w] if w.contains("(1750, 8000)")), "{:?}", r.report.warnings);
}

/// A sofa with its back to the north, from `x`, `y` on.
fn sofa(p: &mut Pen, x: f64, y: f64) {
    for (a, b, c, d) in
        [(0.0, 0.0, 2.2, 0.9), (0.0, 0.7, 2.2, 0.9), (0.0, 0.0, 0.2, 0.7), (2.0, 0.0, 2.2, 0.7), (0.2, 0.0, 1.1, 0.7), (1.1, 0.0, 2.0, 0.7)]
    {
        p.rect("PDF Blue 0.18 mm", v(x + a, y + b), v(x + c, y + d));
    }
}

/// A gap of 2.4 m in an outer wall, where nothing is drawn: no room, but no garden either, and it
/// is said. The yard between two wings is outdoors as before.
#[test]
fn what_stands_behind_walls_that_do_not_close_is_indoors() {
    let mut p = Pen::new(4);
    p.rect("WALL", v(-0.2, 5.0), v(9.2, 5.2));
    p.rect("WALL", v(-0.2, -0.2), v(0.0, 5.0));
    p.rect("WALL", v(6.0, 0.0), v(6.1, 5.0));
    p.rect("WALL", v(9.0, 0.0), v(9.2, 5.0));
    p.rect("WALL", v(0.0, -0.2), v(1.6, 0.0));
    p.rect("WALL", v(4.0, -0.2), v(9.2, 0.0));
    sofa(&mut p, 1.0, 3.9);
    let r = p.run();
    assert_eq!(r.report.rooms.len(), 1, "the one in the east is closed");
    let sofas = components(&r, "sofa");
    assert!(matches!(&sofas[..], [o] if matches!(&o.model.shape, Shape3d::Component { id, .. } if id == "sofa")), "{:?}", r.report.counts);
    let said: Vec<&String> = r.report.warnings.iter().filter(|w| w.contains("do not close")).collect();
    assert!(
        said.len() == 1 && said[0].contains("a gap of 2.40 m") && said[0].contains("a room of 30 m2") && said[0].contains("(2800, -100)"),
        "{said:?}"
    );

    let mut p = Pen::new(4);
    let u = |o: f64| {
        vec![
            v(-o, -o),
            v(4.0 + o, -o),
            v(4.0 + o, 4.0 - o),
            v(8.0 - o, 4.0 - o),
            v(8.0 - o, -o),
            v(12.0 + o, -o),
            v(12.0 + o, 8.0 + o),
            v(-o, 8.0 + o),
        ]
    };
    p.poly("WALL", &u(0.2), true, 0.0);
    p.poly("WALL", &u(0.0), true, 0.0);
    sofa(&mut p, 5.0, 2.7);
    let r = p.run();
    assert_eq!(r.report.rooms.iter().filter(|q| q.kind == RoomKind::Other).count(), 1);
    assert_eq!(components(&r, "sofa.outdoor").len(), 1, "{:?} {:?}", r.report.counts, r.report.warnings);
    assert!(!r.report.warnings.iter().any(|w| w.contains("do not close")), "{:?}", r.report.warnings);
}
