//! A house with columns, drawn as such houses are: thin walls from column to column, filled boxes
//! on a grid, a window that runs past a column and a column that stands free in a room.

use bidcad_doc::{EntityKind, Hatch, HatchLoop, Shape3d};
use bidcad_geom::{PolyVertex, Vec2};
use bidcad_scene::plan::{PlanObject, PlanResult};

use super::plan::{Pen, is_window, opens, v, walls};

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
