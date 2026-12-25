//! The arithmetic of the handle, seen from above, from the side, along an axis and from below.

use bidcad_engine::geom::Vec3;

use super::*;
use crate::view::Canvas;
use crate::view3d::Pose3d;

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Looking at `target` from `distance` metres, turned and tipped by degrees.
fn eye(target: Vec3, distance: f64, azimuth: f64, elevation: f64, parallel: bool) -> Camera3d {
    let mut c = Camera3d::new(Pose3d { target, distance, azimuth: azimuth.to_radians(), elevation: elevation.to_radians(), fov: 0.9, parallel });
    c.resize(Canvas::new(1280.0, 720.0, 1.0));
    c
}

const WORLD: [Vec3; 3] = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Z];

fn all() -> Parts {
    Parts { moves: [true; 3], planes: [true; 3], free: true, turns: [true; 3], whole_rings: false }
}

fn handle(at: Vec3) -> Handle {
    Handle { at, axes: WORLD, about: WORLD, parts: all(), scale: 1.0, level: Axis::Z, ends: None }
}

/// Every view there is trouble with, and ordinary ones.
fn views(at: Vec3) -> Vec<Camera3d> {
    let mut out = Vec::new();
    for (azimuth, elevation) in [(45.0, 35.0), (0.0, 5.0), (90.0, 2.0), (30.0, 89.0), (200.0, -30.0), (10.0, -80.0), (0.0, 0.0), (1.0, 12.0)] {
        for distance in [0.8, 6.0, 300.0] {
            for parallel in [false, true] {
                out.push(eye(at + v(0.1, -0.2, 0.3) * distance, distance, azimuth, elevation, parallel));
            }
        }
    }
    out
}

const PARTS: [Part; 10] = [
    Part::Move(Axis::X),
    Part::Move(Axis::Y),
    Part::Move(Axis::Z),
    Part::Plane(Axis::X),
    Part::Plane(Axis::Y),
    Part::Plane(Axis::Z),
    Part::Free,
    Part::Turn(Axis::X),
    Part::Turn(Axis::Y),
    Part::Turn(Axis::Z),
];

#[test]
fn it_has_the_same_size_from_everywhere_and_each_part_is_taken_where_it_is() {
    let h = handle(v(3.0, 4.0, 0.0));
    for c in views(h.at) {
        let o = c.show(h.seat(&c).unwrap()).unwrap();
        for part in PARTS {
            let Some(q) = h.place(&c, part) else { continue };
            assert!(away(o, q) < RING * 1.35, "{part:?} {q:?} {o:?}");
            // Where two lie on one another any of them will do, but there is always one.
            assert!(h.hit(&c, q, false).is_some(), "{part:?}");
        }
    }
    let c = eye(h.at, 6.0, 45.0, 35.0, false);
    for part in PARTS {
        let q = h.place(&c, part).unwrap_or_else(|| panic!("{part:?} is not there"));
        assert_eq!((h.hit(&c, q, false), h.hit(&c, q, true)), (Some(part), Some(part)), "{part:?}");
    }
    // Beside it there is nothing, but a finger is wider than a mouse.
    let tip = h.place(&c, Part::Move(Axis::Z)).unwrap();
    assert_eq!((h.hit(&c, [tip[0], tip[1] - 14.0], false), h.hit(&c, [tip[0], tip[1] - 14.0], true)), (None, Some(Part::Move(Axis::Z))));
    assert_eq!(h.hit(&c, [5.0, 5.0], true), None);
}

#[test]
fn an_arrow_is_taken_where_it_is_drawn_also_where_an_arc_crosses_it() {
    let h = handle(v(0.0, -3.0, 1.6));
    let mut crossed = 0;
    for azimuth in (0..360).step_by(15) {
        for elevation in [10.0, 25.0, 40.0, 60.0] {
            let c = eye(v(0.5, 0.3, 0.9), 14.0, f64::from(azimuth), elevation, false);
            let shapes = h.shapes(&c);
            for a in Axis::ALL {
                let Some((_, Shape::Arrow(from, to))) = shapes.iter().find(|s| s.0 == Part::Move(a)) else { continue };
                let q = add(*from, sub(*to, *from), 0.9);
                // Another arrow or a square may lie on it; an arc never does.
                let hit = h.hit(&c, q, false);
                assert!(hit.is_some_and(|p| !matches!(p, Part::Turn(_))), "{a:?} from {azimuth} and {elevation}: {hit:?}");
                crossed += usize::from(
                    shapes.iter().any(|s| matches!(&s.1, Shape::Ring(r) if r.len() < PIECES && r.windows(2).any(|w| beside(q, w[0], w[1]) < ON_IT))),
                );
            }
        }
    }
    assert!(crossed > 3, "the test sees none that is crossed");
}

#[test]
fn what_would_do_anything_is_not_there() {
    let h = handle(Vec3::ZERO);
    let has = |c: &Camera3d, p: Part| h.place(c, p).is_some();
    // Along Y: its arrow would be a dot, and what lies in its planes a line.
    let along = eye(Vec3::ZERO, 6.0, 0.0, 3.0, false);
    assert!(!has(&along, Part::Move(Axis::Y)) && has(&along, Part::Move(Axis::X)) && has(&along, Part::Move(Axis::Z)));
    assert!(!has(&along, Part::Plane(Axis::X)) && has(&along, Part::Plane(Axis::Y)));
    // The ring furniture turns on is always there.
    let above = eye(Vec3::ZERO, 6.0, 20.0, 90.0, false);
    assert!(!has(&above, Part::Move(Axis::Z)) && has(&above, Part::Turn(Axis::Z)) && has(&along, Part::Turn(Axis::Z)));
    assert!(has(&eye(Vec3::ZERO, 6.0, 20.0, 0.0, true), Part::Turn(Axis::Z)));
    // Nothing behind the eye.
    let mut behind = eye(v(0.0, 50.0, 0.0), 6.0, 0.0, 10.0, false);
    assert_eq!((h.place(&behind, Part::Free), h.seat(&behind)), (None, None));
    behind.set_pose(Pose3d { target: v(f64::NAN, 0.0, 0.0), ..behind.pose() });
    assert_eq!(h.hit(&behind, [f64::NAN, 1.0], false), None);
}

/// Pull a part from where it is to a pixel, in some steps.
fn pull(h: &Handle, c: &Camera3d, part: Part, to: Px) -> Pull {
    let from = h.place(c, part).unwrap_or_else(|| panic!("{part:?}"));
    let mut p = Pull::new(h, c, part, from).unwrap();
    for i in 1..=8 {
        p.go(c, add(from, sub(to, from), f64::from(i) / 8.0), false);
    }
    p
}

fn moved(p: &Pull) -> Vec3 {
    match p.change(p.raw()) {
        Change::Move(v) => v,
        c => panic!("{c:?}"),
    }
}

#[test]
fn an_arrow_follows_the_pointer_along_its_axis_from_everywhere() {
    let h = handle(v(3.0, 4.0, 1.0));
    for c in views(h.at) {
        for (part, axis) in Axis::ALL.map(|a| (Part::Move(a), a.of(&h.axes))) {
            let Some(from) = h.place(&c, part) else { continue };
            for by in [-0.4, 0.3, 1.0] {
                // As far as so much of what one sees.
                let by = by * c.pose().distance * 0.4;
                let (Some(a), Some(b)) = (c.show(h.seat(&c).unwrap()), c.show(h.seat(&c).unwrap() + axis * by)) else { continue };
                let p = pull(&h, &c, part, add(from, sub(b, a), 1.0));
                let d = moved(&p);
                assert!((d - axis * d.dot(axis)).len() < 1e-9, "only along the axis");
                assert_eq!(d.dot(axis) > 0.0, by > 0.0, "{part:?} {by} {d:?} {:?}", c.pose());
                assert!(d.len() < by.abs() * 60.0 && d.len() > by.abs() * 0.05, "{part:?} {by} {d:?} {:?}", c.pose());
            }
        }
    }
    // Taken at its place it goes exactly there.
    let c = eye(h.at, 6.0, 45.0, 35.0, false);
    let mut p = Pull::new(&h, &c, Part::Move(Axis::X), c.show(h.at).unwrap()).unwrap();
    p.go(&c, c.show(h.at + v(1.25, 0.0, 0.0)).unwrap(), false);
    assert!((moved(&p) - v(1.25, 0.0, 0.0)).len() < 1e-9);
    // Beside the line it is what is nearest on it.
    let (a, b) = (c.show(h.at + v(1.25, 0.0, 0.0)).unwrap(), c.show(h.at).unwrap());
    let side = [b[1] - a[1], a[0] - b[0]];
    p.go(&c, add(a, side, 0.4), false);
    assert!((moved(&p) - v(1.25, 0.0, 0.0)).len() < 1e-9);
}

#[test]
fn nearly_along_an_axis_and_over_the_horizon_nothing_flies_away() {
    let h = handle(Vec3::ZERO);
    for c in views(h.at) {
        for part in PARTS {
            let Some(from) = h.place(&c, part) else { continue };
            for to in [[0.0, 0.0], [1280.0, 0.0], [640.0, -4000.0], [1e7, 720.0], [640.0, 360.0], [-900.0, 5000.0]] {
                let p = pull(&h, &c, part, to);
                let far = p.raw()[0].hypot(p.raw()[1]);
                let most = if matches!(part, Part::Turn(_)) { 1e6 } else { c.pose().distance.max(1.0) * 1e6 };
                assert!(far.is_finite() && far < most, "{part:?} {from:?} {to:?} {far} {:?}", c.pose());
            }
        }
    }
    // One looks nearly along it, over the floor: the pointer over the horizon is a place far away on the floor.
    let c = eye(Vec3::ZERO, 5.0, 0.0, 6.0, false);
    let p = pull(&h, &c, Part::Free, [640.0, 0.0]);
    assert!(moved(&p).y > 20.0 && moved(&p).y <= 5.0 * 41.0, "{:?}", moved(&p));
    assert!(moved(&p).z.abs() < 1e-9);
    // An arrow that goes away ends before the point where all lines meet.
    let c = eye(Vec3::ZERO, 5.0, 0.0, 25.0, false);
    let p = pull(&h, &c, Part::Move(Axis::Y), [640.0, -3000.0]);
    assert!(moved(&p).y > 50.0 && moved(&p).y < 5.0 * 60.0, "{:?}", moved(&p));
    // Taken where nothing of it shows any more, it is only not exact.
    let c = eye(Vec3::ZERO, 5.0, 0.0, 0.0, true);
    let mut p = Pull::new(&h, &c, Part::Move(Axis::Y), [640.0, 360.0]).unwrap();
    p.go(&c, [640.0, 260.0], false);
    let up = moved(&p);
    assert!(up.y > 0.1 && up.y < 5.0, "up is away: {up:?}");
}

#[test]
fn a_square_and_the_middle_stay_in_their_plane() {
    let h = handle(v(1.0, 2.0, 0.5));
    for c in views(h.at) {
        for (part, n) in [(Part::Free, Vec3::Z), (Part::Plane(Axis::X), v(1.0, 0.0, 0.0)), (Part::Plane(Axis::Y), v(0.0, 1.0, 0.0))] {
            if h.place(&c, part).is_none() {
                continue;
            }
            let p = pull(&h, &c, part, [700.0, 500.0]);
            assert!(moved(&p).dot(n).abs() < 1e-9 * c.pose().distance.max(1.0));
        }
    }
    // What was taken stays under the pointer, from above and from below.
    for elevation in [40.0, -40.0] {
        let c = eye(h.at, 6.0, 30.0, elevation, false);
        let to = h.at + v(0.7, -0.4, 0.0);
        let mut p = Pull::new(&h, &c, Part::Free, c.show(h.at).unwrap()).unwrap();
        p.go(&c, c.show(to).unwrap(), false);
        assert!((moved(&p) - v(0.7, -0.4, 0.0)).len() < 1e-6, "{:?}", moved(&p));
    }
}

#[test]
fn a_ring_turns_with_the_pointer_and_further_than_once() {
    let h = handle(v(1.0, 2.0, 0.0));
    let spin = |c: &Camera3d, axis: Axis, to: f64| {
        let [u, w] = axis.others().map(|a| a.of(&h.axes));
        let unit = c.pixel(h.at);
        let on = |a: f64| c.show(h.at + (u * a.cos() + w * a.sin()) * (RING * unit)).unwrap();
        let mut p = Pull::new(&h, c, Part::Turn(axis), on(0.3)).unwrap();
        let n = 40;
        for i in 1..=n {
            p.go(c, on(0.3 + to * f64::from(i) / f64::from(n)), false);
        }
        p
    };
    for (azimuth, elevation) in [(45.0, 35.0), (45.0, -35.0), (190.0, 80.0), (100.0, -88.0)] {
        let c = eye(h.at, 6.0, azimuth, elevation, false);
        for to in [1.0, -2.0, 7.5, -13.0] {
            let p = spin(&c, Axis::Z, to);
            assert!((p.raw()[0] - to).abs() < 0.09, "{azimuth} {elevation} {to} {:?}", p.raw());
            assert!((p.from - 0.3).abs() < 1e-6);
            assert_eq!(p.change([1.5, 0.0]), Change::Turn { axis: Vec3::Z, angle: 1.5 });
        }
    }
    let c = eye(h.at, 6.0, 45.0, 30.0, true);
    for a in [Axis::X, Axis::Y] {
        assert!((spin(&c, a, 1.2).raw()[0] - 1.2).abs() < 0.02);
    }
    // From the side: the part next to one goes with the pointer. From the south, the right is towards +X,
    // which is anticlockwise from above.
    for elevation in [0.0, 3.0, -3.0] {
        let c = eye(h.at, 6.0, 0.0, elevation, false);
        let o = c.show(h.at).unwrap();
        let mut p = Pull::new(&h, &c, Part::Turn(Axis::Z), o).unwrap();
        p.go(&c, [o[0] + RING, o[1]], false);
        assert!((0.7..1.3).contains(&p.raw()[0]), "{elevation} {:?}", p.raw());
    }
}

#[test]
fn fine_is_slower_and_nothing_jumps_when_it_begins() {
    let h = handle(Vec3::ZERO);
    let c = eye(Vec3::ZERO, 6.0, 45.0, 35.0, true);
    let at = |x: f64| c.show(v(x, 0.0, 0.0)).unwrap();
    let mut p = Pull::new(&h, &c, Part::Move(Axis::X), at(0.0)).unwrap();
    p.go(&c, at(1.0), false);
    p.go(&c, at(1.0), true);
    assert!((p.raw()[0] - 1.0).abs() < 1e-9);
    p.go(&c, at(2.0), true);
    assert!((p.raw()[0] - 1.2).abs() < 1e-9);
}

#[test]
fn off_the_canvas_it_comes_to_the_edge_and_does_the_same() {
    let c = eye(Vec3::ZERO, 6.0, 45.0, 35.0, false);
    let h = handle(v(4.0, -4.0, 0.0));
    let q = c.show(h.at).unwrap();
    assert!(!(0.0..1280.0).contains(&q[0]));
    let o = c.show(h.seat(&c).unwrap()).unwrap();
    assert!((MARGIN - 1e-6..=1280.0 - MARGIN + 1e-6).contains(&o[0]) && (MARGIN - 1e-6..=720.0 - MARGIN - TOOLS + 1e-6).contains(&o[1]), "{o:?}");
    let p = pull(&h, &c, Part::Move(Axis::Z), [o[0], o[1] - 200.0]);
    assert!(moved(&p).z > 0.2 && moved(&p).x == 0.0);
    // A canvas smaller than the handle.
    let mut small = c.clone();
    small.resize(Canvas::new(60.0, 40.0, 1.0));
    assert_eq!(small.show(h.seat(&small).unwrap()).map(|q| q.map(f64::round)), Some([30.0, 20.0]));
}

#[test]
fn the_figure_shows_what_is_under_the_pointer_and_only_what_is_in_the_hand() {
    let h = handle(Vec3::ZERO);
    let c = eye(Vec3::ZERO, 6.0, 45.0, 35.0, false);
    let plain = Figure::of(&h, &c, None);
    assert!(!plain.is_empty() && plain != Figure::of(&h, &c, Some(Part::Turn(Axis::Z))));
    for part in PARTS {
        assert!(!Figure::held(&h, &c, part, Some((0.2, 9.0))).is_empty(), "{part:?}");
    }
    let mut m = crate::mesh::MeshData::default();
    plain.draw(&mut m, 2.0);
    assert!(m.tri_vertices() > 20 && m.quad_instances() > 100);
    assert!(Figure::of(&Handle { parts: Parts::default(), ..h }, &c, None).is_empty());
}

/// A box of 2 x 1 x 1 on the floor, as its sides.
fn ends(alone: bool) -> Ends {
    let at = [[v(-1.0, 0.0, 0.5), v(1.0, 0.0, 0.5)], [v(0.0, -0.5, 0.5), v(0.0, 0.5, 0.5)], [v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0)]];
    Ends { axes: WORLD, at, has: [[true; 2], [true; 2], [false, true]], alone }
}

#[test]
fn the_sides_are_pulled_out_from_everywhere() {
    let h = Handle { ends: Some(ends(true)), parts: Parts::default(), ..handle(Vec3::ZERO) };
    for c in views(h.at) {
        for (a, far) in [(Axis::X, true), (Axis::X, false), (Axis::Y, true), (Axis::Z, true)] {
            let part = Part::Size(a, far);
            let (at, out) = ends(true).side(a, far);
            // Along the look there is nothing to see of it, and nothing behind who looks.
            if out.dot(c.towards(at)).abs() > 0.97 || c.show(at).is_none() || c.show(at + out * 0.75).is_none() {
                continue;
            }
            let from = h.place(&c, part).unwrap();
            assert_eq!(h.hit(&c, from, false), Some(part));
            let mut p = Pull::new(&h, &c, part, from).unwrap();
            p.go(&c, c.show(at + out * 0.75).unwrap(), false);
            assert!((p.raw()[0] - 0.75).abs() < 1e-6, "{part:?} {:?}", p.raw());
            assert_eq!(p.change([0.5, 0.0]), Change::Size { axis: a, far, by: 0.5 });
        }
    }
    assert_eq!(h.place(&eye(Vec3::ZERO, 6.0, 45.0, 35.0, false), Part::Size(Axis::Z, false)), None, "it stands on that side");
}

#[test]
fn sides_among_the_arrows_are_only_there_when_nothing_else_is() {
    let near = eye(Vec3::ZERO, 3.0, 45.0, 35.0, false);
    let far = eye(Vec3::ZERO, 60.0, 45.0, 35.0, false);
    let part = Part::Size(Axis::X, true);
    for (alone, c, there) in [(false, &near, true), (false, &far, false), (true, &far, true)] {
        let h = Handle { ends: Some(ends(alone)), ..handle(Vec3::ZERO) };
        assert_eq!(h.place(c, part).is_some(), there, "{alone}");
    }
    let e = ends(true).pulled(Axis::X, false, 0.5);
    assert_eq!((e.side(Axis::X, false).0, e.side(Axis::X, true).0), (v(-1.5, 0.0, 0.5), v(1.0, 0.0, 0.5)));
}
