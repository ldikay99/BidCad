//! Walls: junctions by volume, openings, joinery and the roof above.

use bidcad_doc::*;
use bidcad_geom::{PolyVertex, Vec2};
use bidcad_mesh::{Op, TriMesh};
use bidcad_scene::{BuildOptions, Scene, build};

use crate::help::*;

const H: f64 = 3.0;

fn wall(p: &[(f64, f64)], t: f64, h: f64) -> Shape3d {
    Shape3d::Wall { path: line(p), closed: false, thickness: t, height: h, side: WallSide::Center, openings: Vec::new() }
}

fn with(mut s: Shape3d, o: Vec<Opening3d>) -> Shape3d {
    if let Shape3d::Wall { openings, .. } = &mut s {
        *openings = o;
    }
    s
}

fn opening(kind: OpeningKind, offset: f64, width: f64, height: f64, sill: f64) -> Opening3d {
    Opening3d { kind, offset, width, height, sill, ..Opening3d::default() }
}

fn scene(walls: Vec<Shape3d>) -> Scene {
    let mut d = metres();
    for w in walls {
        put(&mut d, model(w));
    }
    build(&d, &BuildOptions::default())
}

/// Volume of the walls one by one, volume of all together, and the number of separate pieces.
fn measure(s: &Scene) -> (f64, f64, usize) {
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    let sum = check(s);
    let all: Vec<TriMesh> = s.nodes.iter().map(|n| solid(&s.meshes[n.mesh as usize]).transformed(&n.transform).unwrap()).collect();
    for m in &all {
        assert!(m.check().is_closed(), "{:?}", m.check());
    }
    // Single precision moves faces by a few micrometres at most.
    let u = bidcad_mesh::boolean_with(Op::Union, &all[0], &all[1..], 1e-5).unwrap();
    (sum, u.volume(), u.pieces().len())
}

#[track_caller]
fn joined(walls: Vec<Shape3d>, area: f64) {
    let (sum, union, pieces) = measure(&scene(walls));
    assert!((union - area * H).abs() < 2e-3, "together {union}, expected {}", area * H);
    assert!((sum - union).abs() < 2e-3, "they share space: {sum} and {union}");
    assert_eq!(pieces, 1, "there is a gap");
}

#[test]
fn a_plain_wall() {
    joined(vec![wall(&[(0., 0.), (5., 0.)], 0.2, H)], 1.0);
    for (side, y) in [(WallSide::Left, (-0.2, 0.0)), (WallSide::Center, (-0.1, 0.1)), (WallSide::Right, (0.0, 0.2))] {
        let s = Shape3d::Wall { path: line(&[(0., 0.), (5., 0.)]), closed: false, thickness: 0.2, height: H, side, openings: Vec::new() };
        let s = scene(vec![s]);
        let (lo, hi) = s.bounds.unwrap();
        assert!((lo.y - y.0).abs() < 1e-6 && (hi.y - y.1).abs() < 1e-6, "{side:?} {lo:?} {hi:?}");
        assert!((part_area(&s, "left") - 15.0).abs() < 1e-3 && (part_area(&s, "right") - 15.0).abs() < 1e-3);
    }
}

#[test]
fn corners_of_one_path() {
    joined(vec![wall(&[(0., 0.), (4., 0.), (4., 3.)], 0.2, H)], 1.4);
    let ring = |side| Shape3d::Wall {
        path: line(&[(0., 0.), (6., 0.), (6., 4.), (0., 4.)]),
        closed: true,
        thickness: 0.2,
        height: H,
        side,
        openings: Vec::new(),
    };
    joined(vec![ring(WallSide::Center)], 4.0);
    // The path runs counter-clockwise, so its left is inside.
    joined(vec![ring(WallSide::Left)], 6.4 * 4.4 - 24.0);
    joined(vec![ring(WallSide::Right)], 24.0 - 5.6 * 3.6);
    // A sharp and a blunt corner.
    let (sum, union, pieces) = measure(&scene(vec![wall(&[(0., 0.), (4., 0.), (0.5, 0.8), (3.0, 4.0)], 0.2, H)]));
    assert!((sum - union).abs() < 1e-3 && pieces == 1);
}

#[test]
fn round_walls() {
    let half = |bulge: f64| Shape3d::Wall {
        path: vec![
            PolyVertex::new(Vec2::new(-3.0, 0.0)),
            PolyVertex::with_bulge(Vec2::ZERO, bulge),
            PolyVertex::new(Vec2::new(4.0, 0.0)),
            PolyVertex::new(Vec2::new(7.0, 0.0)),
        ],
        closed: false,
        thickness: 0.3,
        height: H,
        side: WallSide::Center,
        openings: vec![opening(OpeningKind::Window, 3.0 + 2.5, 1.2, 1.2, 0.9)],
    };
    for bulge in [1.0, -1.0, 0.3] {
        let s = scene(vec![half(bulge)]);
        check(&s);
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        assert!(part_area(&s, "glass") > 1.5, "the window is in the round part");
        // The hole is as wide as asked on the axis.
        let arc = 4.0 * f64::atan(bulge.abs()) * 2.0 * (1.0 + bulge * bulge) / (2.0 * bulge.abs());
        let want = (3.0 + arc + 3.0) * 0.3 * H - 1.2 * 1.2 * 0.3;
        assert!((masonry(&s) - want).abs() < 0.06, "{} {want}", masonry(&s));
    }
    let circle = Shape3d::Wall {
        path: vec![PolyVertex::with_bulge(Vec2::new(-2.0, 0.0), 1.0), PolyVertex::with_bulge(Vec2::new(2.0, 0.0), 1.0)],
        closed: true,
        thickness: 0.2,
        height: H,
        side: WallSide::Center,
        openings: Vec::new(),
    };
    let v = check(&scene(vec![circle]));
    assert!((v - std::f64::consts::PI * 4.0 * 0.2 * H).abs() < 0.03, "{v}");
}

#[test]
fn junctions_of_separate_walls() {
    // L, with ends on the axis, on the inner face and on the outer face.
    for y in [0.0, 0.1, -0.1] {
        joined(vec![wall(&[(0., 0.), (4., 0.)], 0.2, H), wall(&[(4., y), (4., 3.)], 0.2, H)], 1.4);
    }
    // Past the outer face: the first wall stops at the side of the second.
    joined(vec![wall(&[(0., 0.), (4., 0.)], 0.2, H), wall(&[(4., -0.13), (4., 3.)], 0.2, H)], 3.9 * 0.2 + 3.13 * 0.2);
    // Thicknesses of their own.
    joined(vec![wall(&[(0., 0.), (4., 0.)], 0.2, H), wall(&[(4., 0.), (4., 3.)], 0.4, H)], 4.2 * 0.2 + 2.9 * 0.4);
    // T, drawn to the axis, to the face, and missing it by three centimetres.
    for y in [0.0, 0.1, 0.13] {
        joined(vec![wall(&[(0., 0.), (6., 0.)], 0.2, H), wall(&[(3., y), (3., 3.)], 0.1, H)], 1.2 + 0.29);
    }
    // T whose through wall was drawn in two pieces.
    joined(vec![wall(&[(0., 0.), (3., 0.)], 0.2, H), wall(&[(3., 0.), (6., 0.)], 0.2, H), wall(&[(3., 0.), (3., 3.)], 0.1, H)], 1.2 + 0.29);
    // X, and X drawn in four pieces.
    joined(vec![wall(&[(0., 0.), (6., 0.)], 0.2, H), wall(&[(3., -3.), (3., 3.)], 0.1, H)], 1.2 + 0.58);
    joined(
        vec![
            wall(&[(3., 0.), (0., 0.)], 0.2, H),
            wall(&[(3., 0.), (6., 0.)], 0.2, H),
            wall(&[(3., -3.), (3., 0.)], 0.1, H),
            wall(&[(3., 0.), (3., 3.)], 0.1, H),
        ],
        1.2 + 0.58,
    );
    // An end in the corner of another wall.
    joined(vec![wall(&[(0., 0.), (4., 0.), (4., 3.)], 0.2, H), wall(&[(4., 0.), (7., 0.)], 0.2, H)], 1.4 + 0.58);
    // Slanted.
    let s = scene(vec![wall(&[(0., 0.), (6., 0.)], 0.2, H), wall(&[(3., 0.), (5., 3.)], 0.1, H), wall(&[(1., -2.), (2.5, 2.)], 0.15, H)]);
    let (sum, union, pieces) = measure(&s);
    assert!((sum - union).abs() < 2e-3 && pieces == 1, "{sum} {union} {pieces}");
}

#[test]
fn a_star_of_walls_shares_no_space() {
    let p = |a: f64| (3.0 * a.to_radians().cos(), 3.0 * a.to_radians().sin());
    for angles in [&[90., 210., 330.][..], &[0., 50., 130.], &[0., 72., 144., 216., 288.]] {
        let (sum, union, pieces) = measure(&scene(angles.iter().map(|a| wall(&[(0., 0.), p(*a)], 0.2, H)).collect()));
        assert!((sum - union).abs() < 2e-3 && pieces == 1, "{angles:?} {sum} {union} {pieces}");
    }
}

#[test]
fn walls_of_different_heights() {
    let total = |walls: Vec<Shape3d>, want: f64| {
        let (sum, union, pieces) = measure(&scene(walls));
        assert!((union - want).abs() < 2e-3 && (sum - union).abs() < 2e-3 && pieces == 1, "{sum} {union}, expected {want}; {pieces}");
    };
    // L: the taller wall goes on over the lower one to the outer face.
    total(vec![wall(&[(0., 0.), (4., 0.)], 0.2, 3.0), wall(&[(4., 0.), (4., 3.)], 0.2, 2.0)], 4.1 * 0.2 * 3.0 + 2.9 * 0.2 * 2.0);
    // T: a tall wall over a low one, and a low one against a tall one.
    total(vec![wall(&[(0., 0.), (6., 0.)], 0.2, 1.0), wall(&[(3., 0.), (3., 3.)], 0.2, 3.0)], 1.2 + 0.2 * (3.1 * 3.0 - 0.2));
    total(vec![wall(&[(0., 0.), (6., 0.)], 0.2, 3.0), wall(&[(3., 0.), (3., 3.)], 0.2, 1.0)], 3.6 + 0.58);
    // X.
    total(vec![wall(&[(0., 0.), (6., 0.)], 0.2, 1.0), wall(&[(3., -3.), (3., 3.)], 0.2, 3.0)], 1.2 + 3.6 - 0.04);
}

#[test]
fn walls_on_different_storeys_do_not_join() {
    let mut d = metres();
    put(&mut d, model(wall(&[(0., 0.), (4., 0.)], 0.2, 3.0)));
    let mut up = model(wall(&[(2., 0.), (2., 3.)], 0.2, 3.0));
    up.placement = at(0.0, 0.0, 3.0);
    put(&mut d, up);
    let s = build(&d, &BuildOptions::default());
    assert!((check(&s) - 2.4 - 1.8).abs() < 1e-3);
    assert!(s.bounds.unwrap().0.y < -0.09 && solid(&s.meshes[1]).bounds().unwrap().0.y.abs() < 1e-6);
}

#[test]
fn rooms_that_share_a_wall_drawn_twice() {
    let room = |x: f64| Shape3d::Wall {
        path: line(&[(x, 0.), (x + 4., 0.), (x + 4., 3.), (x, 3.)]),
        closed: true,
        thickness: 0.2,
        height: H,
        side: WallSide::Center,
        openings: Vec::new(),
    };
    joined(vec![room(0.0), room(4.0)], 8.2 * 3.2 - 2.0 * 3.8 * 2.8);
}

#[test]
fn a_wall_joins_the_same_way_turned_and_mirrored() {
    for (turn, mirror) in [(0.7, 1.0), (2.0, -1.0), (0.0, -1.0)] {
        let mut d = metres();
        for w in [wall(&[(0., 0.), (4., 0.)], 0.2, 3.0), wall(&[(4., 0.), (4., 3.)], 0.3, 2.0), wall(&[(2., 0.), (2., 2.)], 0.1, H)] {
            let mut m = model(w);
            let (s, c): (f64, f64) = f64::sin_cos(turn);
            m.placement.m = [[c, -s * mirror, 0., 5.], [s, c * mirror, 0., 6.], [0., 0., 1., 0.], [0., 0., 0., 1.]];
            put(&mut d, m);
        }
        let (sum, union, pieces) = measure(&build(&d, &BuildOptions::default()));
        let want = 4.15 * 0.2 * 3.0 + 2.9 * 0.3 * 2.0 + 1.9 * 0.1 * 3.0;
        assert!((union - want).abs() < 2e-3 && (sum - union).abs() < 2e-3 && pieces == 1, "{sum} {union} {want}");
    }
}

#[test]
fn only_a_part_of_the_drawing_still_joins() {
    let mut d = metres();
    let a = put(&mut d, model(wall(&[(0., 0.), (4., 0.)], 0.2, H)));
    put(&mut d, model(wall(&[(4., 0.), (4., 3.)], 0.2, H)));
    let s = build(&d, &BuildOptions { only: Some([a].into()), ..BuildOptions::default() });
    assert_eq!(s.nodes.len(), 1);
    assert!((s.bounds.unwrap().1.x - 4.1).abs() < 1e-6);
}

/// Volume of the wall itself, without what fills its openings.
fn masonry(s: &Scene) -> f64 {
    let mut v = 0.0;
    for m in &s.meshes {
        let mut t = solid(m);
        let keep: Vec<_> = m.parts.iter().filter(|p| ["left", "right", "core"].contains(&p.name.as_str())).collect();
        t.tris =
            (0..t.tris.len()).filter(|i| keep.iter().any(|p| (p.start..p.start + p.count).contains(&(*i as u32 * 3)))).map(|i| t.tris[i]).collect();
        t.part = vec![0; t.tris.len()];
        assert!(t.check().is_closed());
        v += t.volume();
    }
    v
}

#[test]
fn openings_are_cut_exactly() {
    let base = || wall(&[(0., 0.), (6., 0.)], 0.2, H);
    let volume = |o: Vec<Opening3d>| masonry(&scene(vec![with(base(), o)]));
    let hole = |x, w, h, z| opening(OpeningKind::Hole, x, w, h, z);
    for (o, hole_area) in [
        (vec![hole(1.0, 0.9, 2.1, 0.0)], 1.89),
        // At the very ends, full height, over each other, side by side.
        (vec![hole(0.0, 0.9, 2.1, 0.0)], 1.89),
        (vec![hole(5.0, 1.0, 1.0, 1.0)], 1.0),
        (vec![hole(2.0, 1.0, 3.0, 0.0)], 3.0),
        (vec![hole(2.0, 1.0, 2.0, 0.0), hole(2.0, 1.0, 0.5, 2.3)], 2.5),
        (vec![hole(2.0, 1.0, 2.0, 0.0), hole(3.0, 1.0, 1.0, 1.0)], 3.0),
        (vec![hole(1.0, 1.0, 1.0, 1.0), hole(2.5, 1.0, 1.0, 1.5), hole(4.0, 1.5, 2.0, 0.5)], 5.0),
    ] {
        let v = volume(o.clone());
        assert!((v - (18.0 - hole_area) * 0.2).abs() < 1e-3, "{v} for {o:?}");
    }
}

#[test]
fn every_kind_of_opening_is_filled() {
    use OpeningKind::*;
    for (kind, parts) in [
        (Door, &["frame", "leaf", "handle"][..]),
        (DoubleDoor, &["frame", "leaf", "handle"]),
        (SlidingDoor, &["frame", "leaf", "handle"]),
        (GlassSlider, &["frame", "glass", "handle"]),
        (GarageDoor, &["frame", "leaf", "handle", "track"]),
        (Window, &["frame", "glass", "sill", "handle"]),
        (SlidingWindow, &["frame", "glass", "sill"]),
        (AwningWindow, &["frame", "glass", "sill", "handle"]),
        (FixedWindow, &["frame", "glass", "sill"]),
    ] {
        let window = matches!(kind, Window | SlidingWindow | AwningWindow | FixedWindow);
        let o = if window { opening(kind, 1.0, 1.6, 1.2, 0.9) } else { opening(kind, 1.0, 1.8, 2.1, 0.0) };
        let s = scene(vec![with(wall(&[(0., 0.), (6., 0.)], 0.2, H), vec![Opening3d { open: 0.3, ..o }])]);
        check(&s);
        assert!(s.problems.is_empty());
        for p in parts {
            assert!(s.meshes[0].parts.iter().any(|q| q.name == *p), "{kind:?} has no {p}");
        }
        let name = |p: &str| s.meshes[0].parts.iter().find(|q| q.name == p).map(|q| s.materials[q.material as usize].name.clone());
        if parts.contains(&"glass") {
            assert_eq!(name("glass").as_deref(), Some("glass"));
        }
    }
}

#[test]
fn openings_that_do_not_fit_are_moved_or_reported() {
    let base = || wall(&[(0., 0.), (6., 0.), (6., 4.)], 0.2, H);
    for (o, text) in [
        (opening(OpeningKind::Door, 5.5, 0.9, 2.1, 0.0), "moved"),
        (opening(OpeningKind::Door, 1.0, 0.9, 9.0, 0.0), "moved"),
        (opening(OpeningKind::Door, 20.0, 0.9, 2.1, 0.0), "left out"),
        (opening(OpeningKind::Door, 1.0, 0.9, 2.1, 5.0), "left out"),
        (opening(OpeningKind::Door, 1.0, -0.9, 2.1, 0.0), "positive"),
        (opening(OpeningKind::Door, f64::NAN, 0.9, 2.1, 0.0), "positive"),
    ] {
        let s = scene(vec![with(base(), vec![o.clone()])]);
        check(&s);
        assert!(s.problems.len() == 1 && s.problems[0].1.contains(text), "{o:?}: {:?}", s.problems);
    }
    // A door over the place where another wall lands on this one moves aside.
    let s = scene(vec![
        with(wall(&[(0., 0.), (6., 0.)], 0.1, H), vec![opening(OpeningKind::Hole, 2.8, 0.9, 2.1, 0.0)]),
        wall(&[(3., -2.), (3., 2.)], 0.2, H),
    ]);
    assert!((masonry(&s) - (0.6 + 0.8 - 0.02) * H + 0.9 * 2.1 * 0.1).abs() < 1e-3);
}

#[test]
fn ten_thousand_openings_and_a_thousand_corners() {
    let many = (0..10_000).map(|i| opening(OpeningKind::Hole, f64::from(i) * 0.06, 0.03, 1.0, 1.0)).collect();
    let s = scene(vec![with(wall(&[(0., 0.), (600., 0.)], 0.2, H), many)]);
    check(&s);
    assert!(s.problems[0].1.contains("10000 openings"), "{:?}", s.problems);
    let zigzag: Vec<(f64, f64)> = (0..1000).map(|i| (f64::from(i), f64::from(i % 2))).collect();
    let (sum, union, pieces) = measure(&scene(vec![wall(&zigzag, 0.2, H)]));
    assert!((sum - union).abs() < 0.01 && pieces == 1);
}

#[test]
fn pieces_shorter_than_the_wall_is_thick() {
    let s = scene(vec![with(
        wall(&[(0., 0.), (3., 0.), (3.05, 0.05), (3.05, 0.1), (3., 3.)], 0.3, H),
        vec![opening(OpeningKind::Hole, 1.0, 1.0, 2.0, 0.0)],
    )]);
    let v = check(&s);
    assert!(s.problems.is_empty() && v > 4.0 && v < 5.5, "{v} {:?}", s.problems);
    // A path that crosses itself.
    let s = scene(vec![wall(&[(0., 0.), (4., 0.), (4., 3.), (2., 3.), (2., -3.)], 0.2, H)]);
    assert!(check(&s) > 0.0 && s.nodes.len() == 1);
}

#[test]
fn walls_under_a_roof_are_cut_to_it() {
    let mut d = metres();
    let ring = |h: f64| Shape3d::Wall {
        path: line(&[(0., 0.), (8., 0.), (8., 5.), (0., 5.)]),
        closed: true,
        thickness: 0.2,
        height: h,
        side: WallSide::Right,
        openings: Vec::new(),
    };
    let outline = line(&[(0., 0.), (8., 0.), (8., 5.), (0., 5.)]);
    let mut roof = model(Shape3d::Roof { outline, kind: RoofKind::Gable, angle: 0.6, overhang: 0.5, thickness: 0.2, ridge: 0.0 });
    roof.placement = at(0.0, 0.0, 2.7);
    let h = put(&mut d, model(ring(4.9)));
    put(&mut d, roof);
    let s = build(&d, &BuildOptions::default());
    check(&s);
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    let wall = s.nodes.iter().find(|n| n.handle == h).unwrap();
    let top = solid(&s.meshes[wall.mesh as usize]).bounds().unwrap().1.z;
    // Under the ridge: 3 m up the slope from the eaves, less the thickness of the roof.
    let want = 2.7 + 3.0 * 0.6f64.tan() - 0.2 / 0.6f64.cos();
    assert!((top - want).abs() < 1e-3, "{top} {want}");
    assert_eq!(part_area(&s, "gable"), 0.0, "the walls are the gables");
    // Low walls: the roof brings gables that stand on them.
    let mut d2 = metres();
    put(&mut d2, model(ring(2.7)));
    let mut roof = s.nodes.len();
    for e in d.model.iter().skip(1) {
        d2.add(&Space::Model, e.common.clone(), e.kind.clone()).unwrap();
        roof -= 1;
    }
    assert_eq!(roof, 1);
    let s = build(&d2, &BuildOptions::default());
    check(&s);
    assert!(part_area(&s, "gable") > 10.0);
}

#[test]
fn wall_patterns_run_round_the_corners() {
    let s = scene(vec![wall(&[(0., 0.), (4., 0.), (4., 3.)], 0.2, H)]);
    let m = &s.meshes[0];
    let p = m.parts.iter().find(|p| p.name == "right").unwrap();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for i in &m.indices[p.start as usize..(p.start + p.count) as usize] {
        let [u, v] = m.uvs[*i as usize];
        (lo, hi) = (lo.min(u), hi.max(u));
        assert!((v - m.positions[*i as usize][2]).abs() < 1e-5, "upright");
    }
    assert!((hi - lo - 7.2).abs() < 1e-3, "one length from end to end: {lo} {hi}");
}

/// What a drawing recogniser gives: holes as high as the wall and at its ends, also where the wall
/// joins others there.
#[test]
fn full_height_holes_at_the_ends() {
    let hole = |x, w| opening(OpeningKind::Hole, x, w, H, 0.0);
    let base = || wall(&[(0., 0.), (6., 0.)], 0.2, H);
    for (o, left) in
        [(vec![hole(0.0, 1.0)], 5.0), (vec![hole(5.0, 1.0)], 5.0), (vec![hole(0.0, 1.0), hole(5.0, 1.0)], 4.0), (vec![hole(0.0, 6.0)], 0.0)]
    {
        let s = scene(vec![with(base(), o)]);
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        assert!((check(&s) - left * 0.2 * H).abs() < 1e-3);
    }
    // At a corner with another wall, the corner belongs to the other wall and nothing is left over.
    let s = scene(vec![with(base(), vec![hole(5.0, 1.0)]), wall(&[(6., 0.), (6., 4.)], 0.2, H)]);
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    let (v, (_, hi)) = (check(&s), s.bounds.unwrap());
    // The corner itself stays with the second wall: 5 m of the first, 4.1 m of the second.
    assert!((v - (5.0 + 4.1) * 0.2 * H).abs() < 1e-3 && (hi.x - 6.1).abs() < 1e-6, "{v} {hi:?}");
}

/// The seat of a roof put on top of the walls is closed for any overhang and thickness.
#[test]
fn a_roof_on_top_of_the_walls_leaves_no_gap() {
    for kind in [RoofKind::Gable, RoofKind::Hip, RoofKind::Shed] {
        for (overhang, thickness) in [(0.0, 0.2), (0.3, 0.3), (0.5, 0.2), (0.9, 0.15)] {
            let mut d = metres();
            let ring = [(0., 0.), (8., 0.), (8., 5.), (0., 5.)];
            put(
                &mut d,
                model(Shape3d::Wall { path: line(&ring), closed: true, thickness: 0.2, height: 2.7, side: WallSide::Right, openings: Vec::new() }),
            );
            let mut roof = model(Shape3d::Roof { outline: line(&ring), kind, angle: 0.5, overhang, thickness, ridge: 0.0 });
            roof.placement = at(0.0, 0.0, 2.7);
            put(&mut d, roof);
            let s = build(&d, &BuildOptions::default());
            check(&s);
            assert!(s.problems.is_empty(), "{:?}", s.problems);
            assert!((s.bounds.unwrap().0.z).abs() < 1e-6);
            let all: Vec<TriMesh> =
                s.nodes.iter().flat_map(|n| solid(&s.meshes[n.mesh as usize]).transformed(&n.transform).unwrap().pieces()).collect();
            let u = bidcad_mesh::boolean_with(Op::Union, &all[0], &all[1..], 1e-5).unwrap();
            let sum: f64 = all.iter().map(TriMesh::volume).sum();
            assert_eq!(u.pieces().len(), 1, "{kind:?} {overhang} {thickness}");
            assert!((sum - u.volume()).abs() < 5e-3, "{kind:?} {overhang} {thickness}: they share {}", sum - u.volume());
            // Straight up from the middle of the walls there is no air before the roof ends.
            let b = bidcad_mesh::Bvh::new(&u).unwrap();
            for (x, y) in [(4.013, 0.093), (3.971, 4.907), (0.091, 1.017), (0.093, 2.483), (7.907, 2.519), (7.911, 4.023)] {
                let mut z = 2.0137;
                while b.contains(bidcad_geom::Vec3::new(x, y, z)) {
                    z += 0.01;
                }
                assert!(
                    b.ray(bidcad_geom::Vec3::new(x, y, z + 1e-4), bidcad_geom::Vec3::Z, 20.0).is_none(),
                    "{kind:?} {overhang} {thickness}: open at {x} {y} {z}"
                );
            }
        }
    }
}
