//! How 3D objects look in the plan.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_doc::*;
use bidcad_geom::{Mat3, Mat4, PolyVertex, Vec2, Vec3};
use bidcad_scene::{PlanPen, PlanSymbol, PlanSymbols, Shows, joins_changed, plan_symbol};

use crate::help::*;

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

/// Total length of the lines of a pen.
fn length(s: &PlanSymbol, pen: PlanPen) -> f64 {
    s.lines.iter().filter(|l| l.pen == pen).flat_map(|l| l.points.windows(2)).map(|p| p[0].dist(p[1])).sum()
}

fn area(s: &PlanSymbol) -> f64 {
    s.fills.as_chunks::<3>().0.iter().map(|[a, b, c]| ((*b - *a).cross(*c - *a) / 2.0).abs()).sum()
}

fn bounds(s: &PlanSymbol) -> (Vec2, Vec2) {
    let all = s.lines.iter().flat_map(|l| &l.points).chain(&s.fills);
    all.fold((v(1e9, 1e9), v(-1e9, -1e9)), |(a, b), p| (a.min(*p), b.max(*p)))
}

#[track_caller]
fn spans(s: &PlanSymbol, lo: Vec2, hi: Vec2) {
    let (a, b) = bounds(s);
    assert!(a.dist(lo) < 2e-3 && b.dist(hi) < 2e-3, "{a:?} {b:?}");
}

/// Whether a line passes through a point.
fn covers(s: &PlanSymbol, p: Vec2) -> bool {
    s.lines.iter().flat_map(|l| l.points.windows(2)).any(|w| {
        let d = w[1] - w[0];
        let t = ((p - w[0]).dot(d) / d.len2().max(1e-30)).clamp(0.0, 1.0);
        w[0].lerp(w[1], t).dist(p) < 1e-3
    })
}

fn wall(p: &[(f64, f64)], t: f64, h: f64, openings: Vec<Opening3d>) -> Shape3d {
    Shape3d::Wall { path: line(p), closed: false, thickness: t, height: h, side: WallSide::Center, openings }
}

fn opening(kind: OpeningKind, offset: f64, width: f64, sill: f64) -> Opening3d {
    Opening3d { kind, offset, width, height: 2.1 - sill, sill, open: 0.6, ..Opening3d::default() }
}

/// The symbols of objects that stand together.
fn together(shapes: Vec<Shape3d>) -> Vec<PlanSymbol> {
    let mut d = metres();
    for s in shapes {
        put(&mut d, model(s));
    }
    symbols(&d)
}

fn symbols(d: &Drawing) -> Vec<PlanSymbol> {
    let all = PlanSymbols::new(d);
    let symbol = |e: &Arc<Entity>| match &e.kind {
        EntityKind::Model3d(m) => (*all.symbol(m, Some(&d.model))).clone(),
        _ => panic!("a 3D object"),
    };
    d.model.iter().map(symbol).collect()
}

fn alone(s: Shape3d) -> PlanSymbol {
    plan_symbol(&metres(), &model(s))
}

#[test]
fn walls_that_meet_have_no_line_between_them() {
    // A corner, and a wall that ends at the middle of another.
    let s = together(vec![
        wall(&[(0., 0.), (5., 0.)], 0.2, 2.8, vec![]),
        wall(&[(5., 0.), (5., 4.)], 0.2, 2.8, vec![]),
        wall(&[(2., 0.), (2., 3.)], 0.1, 2.8, vec![]),
    ]);
    // Plan of the union: an L of 0.2 with a leg of 0.1.
    let all = 5.0 * 0.2 + 4.0 * 0.2 + 2.9 * 0.1;
    assert!((s.iter().map(area).sum::<f64>() - all).abs() < 1e-3);
    // Outline of the L, plus the two sides of the leg: its end replaces the gap in the wall.
    let round = 2.0 * (5.1 + 4.1) + 2.0 * 2.9;
    let lines: f64 = s.iter().map(|s| length(s, PlanPen::Cut)).sum();
    assert!((lines - round).abs() < 1e-2, "{lines} {round}");
    for p in [v(5.0, 0.05), v(4.9, 0.0), v(4.95, 0.05), v(2.0, 0.1), v(2.0, 0.0)] {
        assert!(!s.iter().any(|s| covers(s, p)), "a line at {p:?}");
    }
    // A preview of the same wall knows no neighbours.
    let own = alone(wall(&[(2., 0.), (2., 3.)], 0.1, 2.8, vec![]));
    assert!((area(&own) - 0.3).abs() < 1e-4 && covers(&own, v(2.0, 0.0)));
}

#[test]
fn walls_on_hidden_layers_leave_the_others_whole() {
    let mut d = metres();
    put(&mut d, model(wall(&[(0., 0.), (5., 0.)], 0.2, 2.8, vec![])));
    let h = put(&mut d, model(wall(&[(2., 0.), (2., 3.)], 0.1, 2.8, vec![])));
    assert!(!covers(&symbols(&d)[0], v(2.0, 0.1)));
    let before = d.clone();
    d.modify_entity(h, |e| e.common.visible = false).unwrap();
    assert!(covers(&symbols(&d)[0], v(2.0, 0.1)));
    // And back, from what is remembered.
    assert!(!covers(&symbols(&before)[0], v(2.0, 0.1)));
}

#[test]
fn doors_have_a_leaf_and_a_swing() {
    let s = alone(wall(&[(0., 0.), (4., 0.)], 0.1, 2.8, vec![opening(OpeningKind::Door, 1.0, 0.9, 0.0)]));
    // The wall is cut at the door.
    assert!((area(&s) - 0.31).abs() < 5e-3, "{}", area(&s));
    let arc = s.lines.iter().filter(|l| l.pen == PlanPen::Fine).max_by_key(|l| l.points.len()).unwrap();
    assert!(arc.points.len() > 8);
    let (a, b) = (arc.points[0], *arc.points.last().unwrap());
    // A quarter of a circle around the hinge, on the left of the path.
    let hinge = [v(a.x, b.y), v(b.x, a.y)].into_iter().find(|c| (c.dist(a) - c.dist(b)).abs() < 0.03 && c.y.abs() < 0.06).unwrap();
    assert!(hinge.x < 1.1 && (hinge.dist(a) - 0.85).abs() < 0.06, "{hinge:?} {a:?} {b:?}");
    let (_, hi) = bounds(&s);
    assert!(hi.y > 0.75 && hi.y < 1.0);
    // On the other side, with the hinge at the end.
    let o = Opening3d { swing_right: true, hinge_end: true, ..opening(OpeningKind::Door, 1.0, 0.9, 0.0) };
    let (lo, hi) = bounds(&alone(wall(&[(0., 0.), (4., 0.)], 0.1, 2.8, vec![o])));
    assert!(lo.y < -0.75 && hi.y < 0.06);
}

#[test]
fn windows_show_their_glass_and_the_wall_below() {
    let kinds = [OpeningKind::Window, OpeningKind::FixedWindow, OpeningKind::SlidingWindow, OpeningKind::AwningWindow, OpeningKind::GlassSlider];
    for kind in kinds {
        let s = alone(wall(&[(0., 0.), (4., 0.)], 0.2, 2.8, vec![opening(kind, 1.0, 1.5, 0.9)]));
        assert!((area(&s) - 2.5 * 0.2).abs() < 1e-3, "{kind:?}");
        // Seen from above the sill closes the opening on both faces.
        assert!(covers(&s, v(1.75, 0.1)) && covers(&s, v(1.75, -0.1)), "{kind:?}");
        let inside = s.lines.iter().filter(|l| l.points.iter().all(|p| p.y.abs() < 0.099 && p.x > 0.99 && p.x < 2.51)).count();
        assert!(inside > 1, "{kind:?}: {inside}");
    }
}

#[test]
fn low_walls_are_not_cut() {
    let s = alone(wall(&[(0., 0.), (3., 0.)], 0.1, 0.9, vec![]));
    assert!(s.fills.is_empty() && length(&s, PlanPen::Cut) == 0.0);
    assert!((length(&s, PlanPen::Main) - 6.2).abs() < 1e-3);
}

#[test]
fn columns_are_filled_and_slabs_are_not() {
    let d = metres();
    let column = |h: f64| Model3d::new("C", Category3d::Structure, Shape3d::Box { size: Vec3::new(0.3, 0.4, h) });
    let s = plan_symbol(&d, &column(2.8));
    assert!((area(&s) - 0.12).abs() < 1e-9 && (length(&s, PlanPen::Cut) - 1.4).abs() < 1e-9);
    assert!(plan_symbol(&d, &column(0.4)).fills.is_empty());
    let slab = Shape3d::Slab {
        profile: Profile3d { outer: line(&[(0., 0.), (4., 0.), (4., 3.), (0., 3.)]), holes: vec![line(&[(1., 1.), (2., 1.), (2., 2.), (1., 2.)])] },
        thickness: 0.2,
    };
    let s = plan_symbol(&d, &Model3d::new("Floor", Category3d::Floor, slab.clone()));
    assert!(s.fills.is_empty() && (length(&s, PlanPen::Main) - 18.0).abs() < 1e-9);
    let s = plan_symbol(&d, &Model3d::new("Ceiling", Category3d::Ceiling, slab));
    assert!((length(&s, PlanPen::Dashed) - 18.0).abs() < 1e-9 && s.lines.len() == 2);
}

#[test]
fn stairs_point_up_and_break_at_the_cut() {
    let stair = |kind, height: f64| alone(Shape3d::Stair { kind, width: 1.0, height, run: 4.0, steps: 16, railing: true });
    let s = stair(StairKind::Straight, 2.8);
    let (lo, hi) = bounds(&s);
    assert!(lo.x > -0.1 && lo.y > -0.05 && hi.x < 1.1 && (hi.y - 4.0).abs() < 0.3, "{lo:?} {hi:?}");
    // The arrow climbs along +Y in the middle.
    let way = s.lines.iter().find(|l| l.points.len() == 2 && l.points.iter().all(|p| (p.x - 0.5).abs() < 1e-9)).unwrap();
    assert!(way.points[1].y > way.points[0].y + 3.0);
    // Everything beyond the cut is dashed, except the arrow.
    let dashed = s.lines.iter().filter(|l| l.pen == PlanPen::Dashed);
    let from = dashed.flat_map(|l| &l.points).map(|p| p.y).fold(9.0, f64::min);
    assert!((from - 4.0 * 1.2 / 2.8).abs() < 0.45, "{from}");
    // A few steps to a terrace are not cut.
    let s = stair(StairKind::Straight, 1.0);
    assert!(length(&s, PlanPen::Dashed) == 0.0);
    for kind in [StairKind::LShaped, StairKind::UShaped, StairKind::Spiral] {
        let s = stair(kind, 2.8);
        assert!(s.lines.len() > 15 && length(&s, PlanPen::Dashed) > 1.0, "{kind:?}");
    }
}

fn run(p: &[(f64, f64, f64)], size: Vec2) -> Shape3d {
    Shape3d::Run { path: p.iter().map(|(x, y, z)| Vec3::new(*x, *y, *z)).collect(), size, corner: 0.0 }
}

#[test]
fn thin_runs_are_one_line_and_wide_ones_two() {
    let s = alone(run(&[(0., 0., 1.), (3., 0., 1.)], v(0.02, 0.0)));
    assert_eq!(s.lines.len(), 1);
    assert!((length(&s, PlanPen::Main) - 3.0).abs() < 1e-9);
    let s = alone(run(&[(0., 0., 1.), (3., 0., 1.)], v(0.11, 0.0)));
    assert!((length(&s, PlanPen::Main) - 6.22).abs() < 1e-6);
    spans(&s, v(0.0, -0.055), v(3.0, 0.055));
    // A duct on edge is as wide in the plan as its cross-section lies.
    let s = alone(run(&[(0., 0., 1.), (3., 0., 1.)], v(0.4, 0.2)));
    spans(&s, v(0.0, -0.2), v(3.0, 0.2));
    // One that goes up shows its section.
    let s = alone(run(&[(1., 1., 0.), (1., 1., 3.)], v(0.4, 0.2)));
    let (lo, hi) = bounds(&s);
    assert!(((hi - lo).x * (hi - lo).y - 0.08).abs() < 1e-6 && s.lines.len() == 3);
    let s = alone(run(&[(1., 1., 0.), (1., 1., 3.)], v(0.02, 0.0)));
    spans(&s, v(0.98, 0.98), v(1.02, 1.02));
}

#[test]
fn ducts_that_meet_run_into_each_other() {
    let duct = |p: &[(f64, f64, f64)]| run(p, v(0.4, 0.2));
    // A tee.
    let s = together(vec![duct(&[(0., 0., 2.), (4., 0., 2.)]), duct(&[(2., 0., 2.), (2., 3., 2.)])]);
    let lines: f64 = s.iter().map(|s| length(s, PlanPen::Main)).sum();
    assert!((lines - (2.0 * 4.4 - 0.4 + 2.0 * 2.8 + 0.4)).abs() < 1e-2, "{lines}");
    // Two that make a corner: it is whole.
    let s = together(vec![duct(&[(0., 0., 2.), (4., 0., 2.)]), duct(&[(4., 0., 2.), (4., 3., 2.)])]);
    let lines: f64 = s.iter().map(|s| length(s, PlanPen::Main)).sum();
    assert!((lines - 2.0 * (4.2 + 3.2)).abs() < 1e-2, "{lines}");
    // One above the other: both are whole.
    let s = together(vec![duct(&[(0., 0., 2.), (4., 0., 2.)]), duct(&[(2., -2., 3.), (2., 3., 3.)])]);
    let lines: f64 = s.iter().map(|s| length(s, PlanPen::Main)).sum();
    assert!((lines - 2.0 * (4.4 + 5.4)).abs() < 1e-6, "{lines}");
}

#[test]
fn what_hangs_overhead_is_dashed() {
    let mut d = metres();
    let mut m = Model3d::new("Wall cabinet", Category3d::Furniture, Shape3d::Box { size: Vec3::new(0.8, 0.35, 0.7) });
    let pens = |d: &Drawing, m: &Model3d| plan_symbol(d, m).lines.iter().map(|l| l.pen).max().unwrap();
    assert_eq!(pens(&d, &m), PlanPen::Main);
    m.placement = at(1.0, 0.0, 1.4);
    assert_eq!(pens(&d, &m), PlanPen::Dashed);
    // On the floor of the next storey it stands.
    m.placement = at(1.0, 0.0, 3.0);
    d.scene3d.levels = vec![Level3d { name: "0".into(), elevation: 0.0, height: 3.0 }, Level3d { name: "1".into(), elevation: 3.0, height: 3.0 }];
    assert_eq!(pens(&d, &m), PlanPen::Main);
    m.placement = at(1.0, 0.0, 4.4);
    assert_eq!(pens(&d, &m), PlanPen::Dashed);
    let roof = |kind| {
        let s =
            Shape3d::Roof { outline: line(&[(0., 0.), (8., 0.), (8., 5.), (0., 5.)]), kind, angle: 0.5, overhang: 0.5, thickness: 0.2, ridge: 0.0 };
        alone(s)
    };
    let s = roof(RoofKind::Gable);
    assert!(s.lines.iter().all(|l| l.pen == PlanPen::Dashed));
    assert!(covers(&s, v(4.0, 2.5)), "the ridge");
    let s = roof(RoofKind::Hip);
    // Ridge and four hips at 45 degrees.
    assert!(covers(&s, v(4.0, 2.5)) && covers(&s, v(1.0, 1.0)) && covers(&s, v(7.0, 4.0)), "{:?}", s.lines);
}

#[test]
fn lights_and_cameras_are_only_for_the_screen() {
    let light = |kind| Shape3d::Light { kind, power: 10.0, color: [1.0; 3], size: v(0.6, 0.3), angle: 1.0, blend: 0.0 };
    let mut shapes: Vec<Shape3d> = [LightKind::Point, LightKind::Spot, LightKind::Area, LightKind::Sun].map(light).to_vec();
    shapes.push(Shape3d::Camera { fov: 1.0, ortho: 0.0, exposure: 1.0 });
    for s in shapes {
        let s = alone(s);
        assert!(s.screen_only && s.lines.len() > 1);
    }
    assert!(!alone(Shape3d::Sphere { radius: 1.0 }).screen_only);
    // Looks along +X: its cone opens there.
    let mut m = model(Shape3d::Camera { fov: 1.0, ortho: 0.0, exposure: 1.0 });
    m.placement = Mat4 { m: [[0., 0., -1., 5.], [-1., 0., 0., 1.], [0., 1., 0., 1.6], [0., 0., 0., 1.]] };
    let (lo, hi) = bounds(&plan_symbol(&metres(), &m));
    assert!(hi.x > 5.7 && lo.x > 4.7 && (hi.y + lo.y - 2.0).abs() < 1e-9);
}

/// A table with four legs that stand out below its top.
fn table() -> Shape3d {
    let cube = |x: f64, y: f64, z: f64, at: Mat4| Placed3d { shape: Shape3d::Box { size: Vec3::new(x, y, z) }, placement: at };
    let legs = [(-0.1, 0.0), (1.0, 0.0), (-0.1, 0.6), (1.0, 0.6)].map(|(x, y)| cube(0.2, 0.1, 0.7, at(x, y, 0.0)));
    Shape3d::Boolean { op: BoolOp::Union, base: Box::new(cube(1.1, 0.7, 0.05, at(0.0, 0.0, 0.65))), tools: legs.to_vec() }
}

#[test]
fn furniture_is_drawn_as_it_looks_from_above() {
    let s = alone(table());
    spans(&s, v(-0.1, 0.0), v(1.2, 0.7));
    assert!(s.fills.is_empty());
    // The outline is whole and strong: top and legs together. The edges of the top go on over
    // the legs as part of the same lines.
    assert!((length(&s, PlanPen::Main) - (2.0 * (1.1 + 0.7) + 8.0 * 0.1 + 4.0 * 0.1)).abs() < 1e-5, "{:?}", s.lines);
    assert!(length(&s, PlanPen::Fine) == 0.0);
    // Turned: the same lines, turned.
    let mut m = model(table());
    m.placement = Mat4::from_mat3(&Mat3::rotate(0.7));
    let t = plan_symbol(&metres(), &m);
    assert_eq!(t.lines.len(), s.lines.len());
    for (a, b) in t.lines.iter().zip(&s.lines) {
        assert!(a.points.iter().zip(&b.points).all(|(p, q)| p.dist(q.rotate(0.7)) < 1e-6));
    }
    // Lying on its side: height and depth are swapped.
    m.placement = Mat4 { m: [[1., 0., 0., 0.], [0., 0., -1., 0.], [0., 1., 0., 0.], [0., 0., 0., 1.]] };
    spans(&plan_symbol(&metres(), &m), v(-0.1, -0.7), v(1.2, 0.0));
    // A plant has a crown wider than its trunk, wherever it stands.
    let tree = Model3d::new("Tree", Category3d::Vegetation, Shape3d::Sphere { radius: 1.0 });
    let (lo, hi) = bounds(&plan_symbol(&metres(), &tree));
    assert!(lo.x < -1.0 && hi.x > 1.0 && hi.y < 1.3 && lo.y > -1.3);
}

#[test]
fn units_and_placement_only_move_the_symbol() {
    let mm = |mut s: Shape3d| {
        let k = 1000.0;
        match &mut s {
            Shape3d::Wall { path, thickness, height, openings, .. } => {
                path.iter_mut().for_each(|p| p.p = p.p * k);
                (*thickness, *height) = (*thickness * k, *height * k);
                for o in openings {
                    (o.offset, o.width, o.height, o.sill) = (o.offset * k, o.width * k, o.height * k, o.sill * k);
                }
            }
            Shape3d::Run { path, size, .. } => {
                path.iter_mut().for_each(|p| *p = *p * k);
                *size = *size * k;
            }
            Shape3d::Stair { width, height, run, .. } => (*width, *height, *run) = (*width * k, *height * k, *run * k),
            _ => panic!("not in this test"),
        }
        s
    };
    let mut big = Drawing::new_metric();
    big.header.set_i64("INSUNITS", 4);
    for s in [
        wall(&[(0., 0.), (4., 0.), (4., 2.)], 0.1, 2.8, vec![opening(OpeningKind::Door, 1.0, 0.9, 0.0), opening(OpeningKind::Window, 2.2, 1.0, 0.9)]),
        run(&[(0., 0., 1.), (3., 0., 1.), (3., 2., 1.), (3., 2., 3.)], v(0.11, 0.0)),
        Shape3d::Stair { kind: StairKind::UShaped, width: 1.0, height: 2.8, run: 2.4, steps: 16, railing: true },
    ] {
        let a = alone(s.clone());
        let b = plan_symbol(&big, &model(mm(s.clone())));
        assert_eq!(a.lines.len(), b.lines.len());
        for (x, y) in a.lines.iter().zip(&b.lines) {
            assert!(x.pen == y.pen && x.points.iter().zip(&y.points).all(|(p, q)| (*p * 1000.0).dist(*q) < 1e-3), "{x:?} {y:?}");
        }
        // Moved, turned and seen in a mirror.
        let place = Mat4 { m: [[0., 1., 0., 50.], [1., 0., 0., -20.], [0., 0., 1., 0.], [0., 0., 0., 1.]] };
        let mut m = model(s);
        m.placement = place;
        let c = plan_symbol(&metres(), &m);
        let turn = Mat3 { a: 0.0, b: 1.0, c: 1.0, d: 0.0, e: 50.0, f: -20.0 };
        assert!((area(&c) - area(&a)).abs() < 1e-6);
        for pen in [PlanPen::Cut, PlanPen::Main, PlanPen::Fine, PlanPen::Dashed] {
            assert!((length(&c, pen) - length(&a, pen)).abs() < 1e-6, "{pen:?}");
        }
        for l in &a.lines {
            assert!(l.points.iter().all(|p| covers(&c, turn.apply(*p))), "{l:?}");
        }
    }
}

#[test]
fn symbols_are_remembered() {
    let mut d = metres();
    put(&mut d, model(wall(&[(0., 0.), (5., 0.)], 0.2, 2.8, vec![])));
    let store = d.model.clone();
    let get = |d: &Drawing| {
        let Some(EntityKind::Model3d(m)) = d.model.iter().next().map(|e| e.kind.clone()) else { panic!() };
        // A clone is not in the drawing, the original is.
        let e = d.model.iter().next().unwrap().clone();
        let EntityKind::Model3d(own) = &e.kind else { panic!() };
        let all = PlanSymbols::new(d);
        (all.symbol(own, Some(&d.model)), all.symbol(&m, Some(&d.model)))
    };
    let (a, b) = get(&d);
    assert_eq!(a, b);
    // An edit of something else keeps the walls.
    d.add(&Space::Model, Common::default(), EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 1.0 })).unwrap();
    assert!(Arc::ptr_eq(&a, &get(&d).0));
    assert!(!joins_changed(&store, &d.model) && !joins_changed(&d.model, &store));
    let before = d.model.clone();
    put(&mut d, model(wall(&[(2., 0.), (2., 3.)], 0.1, 2.8, vec![])));
    assert!(joins_changed(&before, &d.model) && joins_changed(&d.model, &before));
    assert!(!Arc::ptr_eq(&a, &get(&d).0));
    let before = d.model.clone();
    put(&mut d, model(table()));
    assert!(!joins_changed(&before, &d.model));
}

#[test]
fn everything_has_a_finite_symbol() {
    let d = metres();
    let far = [
        Mat4::IDENTITY,
        at(f64::NAN, 0.0, 0.0),
        at(1e9, -1e9, 1e9),
        Mat4 { m: [[0.0; 4]; 4] },
        Mat4 { m: [[1e-9, 0., 0., 0.], [0., 3., 0., 0.], [0., 0., -1., 0.], [0., 0., 0., 1.]] },
    ];
    let mut together = metres();
    let mut all = hostile();
    all.push(table());
    all.push(Shape3d::Component { id: "chair.dining".into(), params: BTreeMap::new() });
    all.push(wall(&[(0., 0.), (5., 0.)], 0.2, 2.8, vec![opening(OpeningKind::Door, f64::NAN, 0.9, 0.0); 3]));
    all.push(Shape3d::Wall {
        path: vec![PolyVertex::new(Vec2::ZERO); 5],
        closed: true,
        thickness: 0.1,
        height: 2.0,
        side: WallSide::Left,
        openings: vec![],
    });
    for s in all {
        for p in far {
            let mut m = model(s.clone());
            m.placement = p;
            let sym = plan_symbol(&d, &m);
            assert!(sym.lines.iter().flat_map(|l| &l.points).chain(&sym.fills).all(|p| p.is_finite()), "{s:?}");
            let _ = together.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m)));
        }
    }
    symbols(&together);
    // Whatever can be seen from its definition can be seen in the plan.
    assert!(!alone(Shape3d::Component { id: "nothing".into(), params: BTreeMap::new() }).lines.is_empty());
}

#[test]
fn every_component_has_a_tidy_symbol() {
    let d = metres();
    let all = PlanSymbols::new(&d);
    for c in bidcad_scene::components::catalogue() {
        let m = Model3d::new(c.name, c.category, Shape3d::Component { id: c.id.into(), params: BTreeMap::new() });
        let s = all.symbol(&m, None);
        let points = s.lines.iter().map(|l| l.points.len()).sum::<usize>();
        assert!(points > 1 && points < 3000, "{}: {points}", c.id);
        assert!(s.fills.is_empty() && s.lines.iter().flat_map(|l| &l.points).all(|p| p.is_finite() && p.len() < 20.0), "{}", c.id);
    }
}

#[test]
fn outlines_come_first_when_asked_for() {
    let mut d = metres();
    // Sizes nothing else in these tests has, as symbols are remembered for all.
    for w in [0.4711, 0.4712, 0.4711] {
        put(&mut d, model(Shape3d::Component { id: "chair.dining".into(), params: BTreeMap::from([("w".into(), w)]) }));
    }
    put(&mut d, model(wall(&[(0., 0.), (5., 0.)], 0.2, 2.8, vec![])));
    let (quick, later) = bidcad_scene::outlines_first(|| symbols(&d));
    assert_eq!(later.len(), 3);
    assert!(quick.iter().all(|s| !s.lines.is_empty()), "something shows meanwhile");
    later.iter().for_each(bidcad_scene::SymbolLater::make);
    let (ready, later) = bidcad_scene::outlines_first(|| symbols(&d));
    assert!(later.is_empty());
    assert_eq!(ready, symbols(&d));
    assert_eq!(quick[3], ready[3], "walls never wait");
}

/// Leaning back by `turn` about its lower edge, at a point of the plan.
fn tilted(x: f64, y: f64, turn: f64) -> Mat4 {
    let (s, c) = turn.sin_cos();
    Mat4 { m: [[1.0, 0.0, 0.0, x], [0.0, c, -s, y], [0.0, s, c, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}

/// A plate that leans, each of its own size, so its symbol is worked out from its surface.
fn leaning(i: usize) -> Model3d {
    let mut m = model(Shape3d::Box { size: Vec3::new(1.0 + i as f64 * 1e-4, 0.5, 0.1) });
    m.placement = tilted(i as f64 * 2.0, 0.0, 0.3);
    m
}

#[test]
fn a_site_with_thousands_of_its_own_objects_is_worked_out_once() {
    let mut d = metres();
    for i in 0..3000 {
        put(&mut d, leaning(i));
    }
    let (_, later) = bidcad_scene::outlines_first(|| symbols(&d));
    assert_eq!(later.len(), 3000);
    later.iter().for_each(bidcad_scene::SymbolLater::make);
    let (_, later) = bidcad_scene::outlines_first(|| symbols(&d));
    assert_eq!(later.len(), 0, "all of them are remembered while the drawing is on screen");
}

#[test]
fn only_what_can_be_told_apart_is_worked_out() {
    let d = metres();
    let all = PlanSymbols::new(&d);
    let mut m = leaning(100_000);
    m.name = "Seen as an outline".into();
    let areas = std::cell::RefCell::new(Vec::new());
    for shows in [Shows::Dot, Shows::Outline] {
        let ((s, how), later) = bidcad_scene::outlines_first(|| {
            all.symbol_as(&m, None, &|b| {
                areas.borrow_mut().push(*b);
                shows
            })
        });
        assert!(how == shows && later.is_empty() && s.lines.len() == 1, "{s:?}");
        // As large as the object is.
        let (lo, hi) = bounds(&s);
        let b = areas.borrow()[0];
        assert!(lo.dist(b.min) < 1e-6 && hi.dist(b.max) < 1e-6 && (hi.x - lo.x - 11.0).abs() < 1e-6, "{b:?}");
    }
    // Walls and what has a symbol of its own cost nothing: they are drawn as they are.
    let (s, how) = all.symbol_as(&model(Shape3d::Box { size: Vec3::new(1.0, 1.0, 1.0) }), None, &|_| Shows::Dot);
    assert!(how == Shows::All && !s.lines.is_empty());
}
