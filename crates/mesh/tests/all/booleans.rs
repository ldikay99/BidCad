use std::f64::consts::{FRAC_PI_2, PI, TAU};

use bidcad_geom::{Mat4, PolyVertex, Vec3};
use bidcad_mesh::*;
use proptest::prelude::*;

use crate::{block, closed, near, shift, solid, turn, v2, v3};

/// A turn and a move that leave no coordinate exact.
pub fn crooked() -> Mat4 {
    shift(1234.5, -987.6, 33.3).mul(&turn(v3(0.0, 0.0, 1.0), 0.517)).mul(&turn(v3(1.0, 0.3, 0.2), 0.1234))
}

/// Runs a check on solids as they are and turned to odd angles.
fn both(solids: &[TriMesh], check: impl Fn(&[TriMesh])) {
    check(solids);
    check(&solids.iter().map(|m| m.transformed(&crooked()).unwrap()).collect::<Vec<_>>());
}

#[test]
fn a_window_through_a_wall() {
    // The window box is exactly as deep as the wall.
    let wall = block(v3(0., 0., 0.), v3(4000., 200., 2700.));
    let window = block(v3(1000., 0., 900.), v3(2200., 200., 2100.));
    both(&[wall, window], |s| {
        let m = subtract(&s[0], &s[1]).unwrap();
        solid(&m);
        near(m.volume(), 200.0 * (4000.0 * 2700.0 - 1200.0 * 1200.0), 1e-12);
        // Two faces with a hole (8 triangles each), 4 sides, 4 reveals.
        assert_eq!(m.tris.len(), 2 * 8 + 8 + 8);
    });
}

#[test]
fn a_door_flush_with_floor_and_faces() {
    let wall = block(v3(0., 0., 0.), v3(4000., 200., 2700.));
    let door = block(v3(500., 0., 0.), v3(1400., 200., 2100.));
    both(&[wall, door], |s| {
        let m = subtract(&s[0], &s[1]).unwrap();
        solid(&m);
        near(m.volume(), 200.0 * (4000.0 * 2700.0 - 900.0 * 2100.0), 1e-12);
        assert_eq!(m.points.len(), 16);
    });
}

#[test]
fn walls_that_share_a_face_become_one() {
    let a = block(v3(0., 0., 0.), v3(4000., 200., 2700.));
    let b = block(v3(4000., 0., 0.), v3(7000., 200., 2700.));
    both(&[a.clone(), b], |s| {
        let m = union(&s[0], &s[1]).unwrap();
        solid(&m);
        near(m.volume(), 7000.0 * 200.0 * 2700.0, 1e-12);
        assert_eq!(m.tris.len(), 12, "nothing is left of the joint");
        assert!(intersect(&s[0], &s[1]).unwrap().is_empty());
        let same = subtract(&s[0], &s[1]).unwrap();
        near(same.volume(), s[0].volume(), 1e-12);
    });
    // A corner of two walls, and a wall that ends against another.
    let c = block(v3(3800., 0., 0.), v3(4000., 3000., 2700.));
    let d = block(v3(1000., 200., 0.), v3(1200., 2500., 2700.));
    both(&[a, c, d], |s| {
        let m = boolean(Op::Union, &s[0], &s[1..]).unwrap();
        solid(&m);
        near(m.volume(), 2700.0 * (4000.0 * 200.0 + 200.0 * 2800.0 + 200.0 * 2300.0), 1e-12);
        assert_eq!(m.points.len(), 20);
    });
}

#[test]
fn a_wall_with_twenty_openings() {
    let wall = block(v3(0., 0., 0.), v3(12000., 200., 2700.));
    let mut cut = 0.0;
    let mut s = vec![wall];
    for i in 0..20 {
        let x = 100.0 + 590.0 * f64::from(i);
        // Every third is a door standing on the floor, some windows only recesses, one reaches the top.
        let (z0, z1) = if i % 3 == 0 { (0.0, 2100.0) } else { (900.0, if i == 7 { 2700.0 } else { 2100.0 }) };
        let (y0, y1) = if i % 5 == 4 { (0.0, 120.0) } else { (0.0, 200.0) };
        s.push(block(v3(x, y0, z0), v3(x + 400.0, y1, z1)));
        cut += 400.0 * (y1 - y0) * (z1 - z0);
    }
    both(&s, |s| {
        let m = boolean(Op::Subtract, &s[0], &s[1..]).unwrap();
        solid(&m);
        near(m.volume(), 12000.0 * 200.0 * 2700.0 - cut, 1e-12);
        // One at a time gives the same solid.
        let mut one = s[0].clone();
        for t in &s[1..] {
            one = subtract(&one, t).unwrap();
        }
        solid(&one);
        near(one.volume(), m.volume(), 1e-12);
        assert_eq!((one.points.len(), one.tris.len()), (m.points.len(), m.tris.len()));
    });
}

#[test]
fn openings_that_overlap_are_cut_once() {
    let wall = block(v3(0., 0., 0.), v3(10., 1., 5.));
    let s = [wall, block(v3(2., -1., 1.), v3(5., 2., 3.)), block(v3(4., 0., 2.), v3(7., 1., 4.)), block(v3(4., 0., 1.), v3(5., 1., 3.))];
    both(&s, |s| {
        let m = boolean(Op::Subtract, &s[0], &s[1..]).unwrap();
        solid(&m);
        near(m.volume(), 50.0 - 6.0 - 6.0 + 1.0, 1e-12);
    });
}

#[test]
fn contained_equal_and_distant_solids() {
    let big = block(v3(0., 0., 0.), v3(10., 10., 10.));
    let small = block(v3(3., 3., 3.), v3(5., 5., 5.));
    let far = block(v3(30., 3., 3.), v3(35., 5., 5.));
    both(&[big, small, far], |s| {
        let (big, small, far) = (&s[0], &s[1], &s[2]);
        near(union(big, small).unwrap().volume(), 1000.0, 1e-12);
        let hollow = subtract(big, small).unwrap();
        solid(&hollow);
        near(hollow.volume(), 992.0, 1e-12);
        assert_eq!(hollow.pieces().len(), 2);
        assert!(subtract(small, big).unwrap().is_empty());
        near(intersect(big, small).unwrap().volume(), 8.0, 1e-12);
        // The hollow is filled again.
        let full = union(&hollow, small).unwrap();
        solid(&full);
        assert_eq!(full.tris.len(), 12);
        // With itself.
        assert_eq!(union(big, big).unwrap().tris.len(), 12);
        assert_eq!(intersect(big, big).unwrap().tris.len(), 12);
        assert!(subtract(big, big).unwrap().is_empty());
        // Far away.
        near(union(big, far).unwrap().volume(), 1020.0, 1e-12);
        assert_eq!(subtract(big, far).unwrap().tris.len(), 12);
        assert!(intersect(big, far).unwrap().is_empty());
        let nothing = TriMesh::new();
        assert_eq!(union(&nothing, big).unwrap().tris.len(), 12);
        assert_eq!(union(big, &nothing).unwrap().tris.len(), 12);
        assert!(subtract(&nothing, big).unwrap().is_empty());
        assert!(intersect(big, &nothing).unwrap().is_empty());
        assert!(boolean(Op::Union, &nothing, &[]).unwrap().is_empty());
    });
}

#[test]
fn solids_that_only_touch() {
    let a = block(v3(0., 0., 0.), v3(1., 1., 1.));
    // Along an edge, in a corner, and with a part of a face.
    for (b, faces) in [
        (block(v3(1., 1., 0.), v3(2., 2., 1.)), 24),
        (block(v3(1., 1., 1.), v3(2., 2., 2.)), 24),
        (block(v3(1., 0.25, 0.25), v3(2., 0.75, 0.75)), 8 + 10 + 10),
    ] {
        both(&[a.clone(), b], |s| {
            let m = union(&s[0], &s[1]).unwrap();
            closed(&m);
            near(m.volume(), s[0].volume() + s[1].volume(), 1e-12);
            assert_eq!(m.tris.len(), faces);
            assert!(intersect(&s[0], &s[1]).unwrap().is_empty());
            near(subtract(&s[0], &s[1]).unwrap().volume(), 1.0, 1e-12);
        });
    }
}

#[test]
fn a_ball_that_touches_the_middle_of_a_face() {
    // The touching point is where the face would first be examined.
    let ball = sphere(0.5, 0.03).unwrap().transformed(&shift(-1.0, 0.0, 0.0)).unwrap();
    let tip = block(v3(-0.5, -1., -1.), v3(1., 1., 1.));
    both(&[ball, tip], |s| {
        laws(&s[0], &s[1]);
        near(union(&s[0], &s[1]).unwrap().volume(), 6.0 + s[0].volume(), 1e-12);
        assert!(intersect(&s[0], &s[1]).unwrap().is_empty());
    });
}

#[test]
fn a_cut_that_touches_a_face_in_a_line() {
    // The groove comes up to the face y = 2 along one edge only; later cuts of that face keep it.
    let base = block(v3(-4., 0., -4.), v3(4., 2., 4.));
    let groove = extrude(&Outline::polygon(&[v2(0., 2.), v2(-1., 1.), v2(1., 1.)]).unwrap(), 2.0, 0.0).unwrap();
    let hole = block(v3(1., 0., -3.), v3(2., 2., -2.));
    let notch = block(v3(-4., 0., 1.), v3(-3., 2., 2.));
    both(&[base, groove, hole, notch], |s| {
        let mut m = s[0].clone();
        for t in &s[1..] {
            m = subtract(&m, t).unwrap();
            closed(&m);
            assert_eq!(m.check().bad_edges, 1);
        }
        near(m.volume(), 128.0 - 2.0 - 2.0 - 2.0, 1e-12);
        near(boolean(Op::Subtract, &s[0], &s[1..]).unwrap().volume(), m.volume(), 1e-12);
    });
}

#[test]
fn a_leak_between_nearly_touching_surfaces_is_noticed() {
    // The poles of the ball miss the lower edges of the box by about the tolerance.
    let a = Placed { kind: 0, size: [5, 3, 4], at: [-3, 1, -1], axis: 0, turns: 0, sides: 4 };
    let b = Placed { kind: 6, size: [5, 1, 4], at: [-3, 2, -1], axis: 1, turns: 0, sides: 0 };
    let b = b.mesh().transformed(&shift(2.1982207348574155e-9, 2.320292065052228e-9, -7.418181567793632e-10)).unwrap();
    laws_when_nearly_flush(&a.mesh(), &b);
}

#[test]
fn a_hollow_that_touches_the_middle_of_a_face_from_behind() {
    // Left over from cutting a ball: its pole lies in the middle of the box's face.
    let p = [
        Placed { kind: 6, size: [5, 2, 4], at: [-3, -1, -1], axis: 1, turns: 6, sides: 0 },
        Placed { kind: 1, size: [1, 5, 1], at: [-3, 1, -3], axis: 0, turns: 23, sides: 2 },
        Placed { kind: 0, size: [2, 1, 3], at: [0, 0, 1], axis: 2, turns: 6, sides: 2 },
        Placed { kind: 6, size: [1, 5, 3], at: [-2, -1, 2], axis: 1, turns: 6, sides: 0 },
        Placed { kind: 0, size: [5, 4, 5], at: [0, 0, -2], axis: 2, turns: 6, sides: 1 },
    ];
    both(&p.map(|p| p.mesh()), |s| {
        let m = s[1..].iter().fold(s[0].clone(), |m, t| subtract(&m, t).unwrap());
        closed(&m);
        near(m.volume(), boolean(Op::Subtract, &s[0], &s[1..]).unwrap().volume(), 1e-10);
    });
}

#[test]
fn a_tip_that_pokes_through_a_face_by_next_to_nothing() {
    // The part outside is far larger than the coincidence tolerance (7e-9) and far smaller than
    // anything a ray through big triangles can tell apart easily.
    let cone = Placed { kind: 4, size: [5, 3, 4], at: [3, 1, -3], axis: 0, turns: 0, sides: 2 };
    let bar = Placed { kind: 1, size: [2, 1, 4], at: [-1, 0, -1], axis: 2, turns: 0, sides: 5 };
    let a = cone.mesh().transformed(&crooked()).unwrap();
    let b = bar.mesh().transformed(&crooked()).unwrap();
    for k in 0..12 {
        let d = 0.5f64.powi(k);
        laws_when_nearly_flush(&a, &b.transformed(&shift(1.0847066784051279e-6 * d, 1.0595587237628585e-6 * d, -2.2949850810850749e-7 * d)).unwrap());
    }
}

#[test]
fn round_holes_and_pipes() {
    let slab = block(v3(-5., -5., 0.), v3(5., 5., 1.));
    // Flush with both faces of the slab.
    let core = cylinder(2.0, 2.0, 1.0, 1e-3).unwrap();
    let base = Outline::circle(v2(0., 0.), 2.0, 1e-3).unwrap().area();
    both(&[slab, core], |s| {
        let m = subtract(&s[0], &s[1]).unwrap();
        solid(&m);
        near(m.volume(), 100.0 - base, 1e-12);
        let plug = union(&m, &s[1]).unwrap();
        solid(&plug);
        assert_eq!(plug.tris.len(), 12);
    });
    // Two equal pipes that cross at a right angle, and a tee of equal pipes.
    let tol = 1e-3;
    let x = tube(&SweepPath::new([v3(-5., 0., 0.), v3(5., 0., 0.)]), 1.0, tol).unwrap();
    let y = tube(&SweepPath::new([v3(0., -5., 0.), v3(0., 5., 0.)]), 1.0, tol).unwrap();
    let tee = tube(&SweepPath::new([v3(0., 0., 0.), v3(0., 0., 5.)]), 1.0, tol).unwrap();
    both(&[x, y, tee], |s| {
        let common = intersect(&s[0], &s[1]).unwrap();
        closed(&common);
        near(common.volume(), 16.0 / 3.0, 1e-2);
        let m = union(&s[0], &s[1]).unwrap();
        closed(&m);
        near(m.volume(), s[0].volume() + s[1].volume() - common.volume(), 1e-10);
        let m = union(&s[0], &s[2]).unwrap();
        closed(&m);
        near(m.volume(), PI * 15.0 - 8.0 / 3.0, 1e-2);
    });
}

#[test]
fn a_small_building() {
    let tol = 1.0;
    // A curved wall with windows whose boxes are deeper than the wall, a pipe through it.
    let arc = |r0: f64, r1: f64| {
        let v = |x: f64, y: f64, b: f64| PolyVertex::with_bulge(v2(x, y), b);
        Outline::new(&[v(r1, 0., 1.), v(-r1, 0., 0.), v(-r0, 0., -1.), v(r0, 0., 0.)], &[], tol).unwrap()
    };
    let curved = extrude(&arc(4800.0, 5000.0), 2700.0, 0.0).unwrap().with_part(1);
    let mut tools: Vec<TriMesh> = (1..6)
        .map(|i| block(v3(4500., -500., 900.), v3(5300., 500., 2100.)).transformed(&turn(Vec3::Z, PI * f64::from(i) / 6.0)).unwrap().with_part(2))
        .collect();
    tools.push(tube(&SweepPath::new([v3(0., 3000., 300.), v3(0., 7000., 350.)]), 60.0, tol).unwrap());
    both(&[vec![curved.clone()], tools.clone()].concat(), |s| {
        let m = boolean(Op::Subtract, &s[0], &s[1..]).unwrap();
        solid(&m);
        // Each opening takes a 1000 wide strip out of the ring.
        let strip = 2700.0 * arc(4800.0, 5000.0).area() - m.volume();
        near(strip, 5.0 * 1200.0 * 1000.0 * 200.6 + PI * 60.0 * 60.0 * 200.0, 2e-3);
    });
    // Walls under a sloping roof: cut by the roof, then joined with it.
    let room = extrude(
        &Outline::from_loops(
            &[v2(0., 0.), v2(8000., 0.), v2(8000., 6000.), v2(0., 6000.)],
            &[vec![v2(200., 200.), v2(7800., 200.), v2(7800., 5800.), v2(200., 5800.)]],
        )
        .unwrap(),
        6000.0,
        0.0,
    )
    .unwrap();
    let roof =
        extrude_to_ridge(&Outline::rectangle(v2(0., 0.), v2(8000., 6000.)).unwrap(), PI / 6.0).unwrap().transformed(&shift(0., 0., 2700.)).unwrap();
    both(&[room, roof], |s| {
        let under = subtract(&s[0], &s[1]).unwrap();
        // What is above the roof still touches what is below along the four eaves.
        closed(&under);
        assert_eq!(under.check().bad_edges, 4);
        let gable = intersect(&s[0], &s[1]).unwrap();
        closed(&gable);
        let house = union(&under, &s[1]).unwrap();
        closed(&house);
        near(house.volume(), s[0].volume() + s[1].volume() - gable.volume(), 1e-10);
    });
}

#[test]
fn part_numbers_survive() {
    let wall = block(v3(0., 0., 0.), v3(4., 1., 3.)).with_part(3);
    let mut window = block(v3(1., 0., 1.), v3(2., 1., 2.)).with_part(7);
    let m = subtract(&wall, &window).unwrap();
    let area = |m: &TriMesh, p: u16| m.only_part(p).area();
    assert_eq!(m.parts(), [3, 7]);
    near(area(&m, 7), 4.0, 1e-12);
    near(area(&m, 3), 2.0 * (12.0 - 1.0) + 2.0 * (4.0 + 3.0), 1e-12);
    // Where faces coincide the base's part wins.
    window = block(v3(1., 0., 0.), v3(2., 1., 1.)).with_part(7);
    let m = union(&wall, &window).unwrap();
    assert_eq!(m.parts(), [3]);
    // Two parts on one flat face stay apart.
    let mut left = block(v3(0., 0., 0.), v3(1., 1., 1.)).with_part(1);
    left = union(&left, &block(v3(1., 0., 0.), v3(2., 1., 1.)).with_part(2)).unwrap();
    solid(&left);
    near(area(&left, 1), 5.0, 1e-12);
    near(area(&left, 2), 5.0, 1e-12);
    let cut = subtract(&left, &block(v3(0.5, 0.25, 0.), v3(1.5, 0.75, 1.)).with_part(9)).unwrap();
    solid(&cut);
    assert_eq!(cut.parts(), [1, 2, 9]);
    near(cut.volume(), 1.5, 1e-12);
}

#[test]
fn open_and_inverted_operands() {
    let a = block(v3(0., 0., 0.), v3(2., 2., 2.));
    let mut open = block(v3(1., 1., 1.), v3(3., 3., 3.));
    open.tris.pop();
    open.part.pop();
    assert_eq!(union(&a, &open).unwrap_err().to_string(), "solid 2 is not closed (3 open edges), so it has no inside to combine");
    assert!(union(&open, &a).unwrap_err().to_string().starts_with("the first solid is not closed"));
    // Inside out is understood.
    let mut b = block(v3(1., 1., 1.), v3(3., 3., 3.));
    b.flip();
    near(union(&a, &b).unwrap().volume(), 15.0, 1e-12);
}

#[test]
fn nearly_flush_faces_with_a_given_tolerance() {
    let wall = block(v3(0., 0., 0.), v3(4., 1., 3.));
    let rough = block(v3(1., 0.0004, 0.0003), v3(2., 0.9997, 2.));
    let m = boolean_with(Op::Subtract, &wall, std::slice::from_ref(&rough), 1e-3).unwrap();
    let c = m.check();
    assert!(c.is_manifold(), "{c:?}");
    assert_eq!(m.points.len(), 16);
    near(m.volume(), 10.0, 1e-3);
}

#[test]
fn details_survive_a_coarse_tolerance() {
    let wall = block(v3(0., 0., 0.), v3(4000., 200., 2700.));
    for tol in [0.01, 0.1, 1.0] {
        for i in 0..40 {
            let e = tol * 0.05 * f64::from(i);
            let slot = block(v3(1000. + e, e * 0.7, 900. - e), v3(1000. + tol * 50.0, 200. + e, 2100.));
            if let Ok(m) = boolean_with(Op::Subtract, &wall, std::slice::from_ref(&slot), tol) {
                assert!(m.check().is_closed());
                for p in &slot.points {
                    assert!(m.points.iter().any(|q| (*q - *p).len() <= 4.0 * tol), "{tol}, {i}: {p:?} is gone");
                }
            }
        }
    }
}

/// A solid placed so that its faces often fall on those of others: sizes and places on a coarse
/// grid, turns by multiples of 15 or 90 degrees.
#[derive(Clone, Debug)]
pub struct Placed {
    kind: u8,
    size: [u8; 3],
    at: [i8; 3],
    axis: u8,
    turns: u8,
    sides: u8,
}

impl Placed {
    pub fn mesh(&self) -> TriMesh {
        let [x, y, z] = self.size.map(|s| 0.5 * f64::from(s));
        let m = match self.kind {
            0 | 1 => block(v3(-x, -y, 0.), v3(x, y, z)),
            2 => pyramid(3 + u32::from(self.sides), x, x, z).unwrap(),
            3 => cylinder(x, x, z, 0.02).unwrap(),
            4 => cylinder(x, 0.5 * y * f64::from(self.sides % 2), z, 0.02).unwrap(),
            5 => wedge(v3(x, y, z)).unwrap(),
            _ => sphere(x, 0.03).unwrap(),
        };
        let r = match self.axis {
            0 => Mat4::IDENTITY,
            1 => turn(v3(1., 0., 0.), FRAC_PI_2),
            _ => turn(v3(0., 1., 0.), FRAC_PI_2),
        };
        let [a, b, c] = self.at.map(|s| 0.5 * f64::from(s));
        let spin = turn(Vec3::Z, TAU / 24.0 * f64::from(self.turns));
        m.transformed(&shift(a, b, c).mul(&spin).mul(&r)).unwrap()
    }
}

pub fn placed() -> impl Strategy<Value = Placed> {
    (0u8..7, prop::array::uniform3(1u8..6), prop::array::uniform3(-3i8..4), 0u8..3, prop_oneof![Just(0u8), Just(6), 0u8..24], 0u8..6)
        .prop_map(|(kind, size, at, axis, turns, sides)| Placed { kind, size, at, axis, turns, sides })
}

/// What must hold for any two solids: every result is closed, without slivers, and the volumes
/// add up.
#[track_caller]
fn laws(a: &TriMesh, b: &TriMesh) {
    let [sum, common, rest] = combined(a, b, 1e-9 * (a.volume() + b.volume()));
    for m in [&sum, &common, &rest] {
        closed(m);
    }
}

#[track_caller]
fn combined(a: &TriMesh, b: &TriMesh, slack: f64) -> [TriMesh; 3] {
    let (va, vb) = (a.volume(), b.volume());
    let sum = union(a, b).unwrap();
    let common = intersect(a, b).unwrap();
    let rest = subtract(a, b).unwrap();
    assert!((va + vb - sum.volume() - common.volume()).abs() < slack, "{va} + {vb} = {} + {}", sum.volume(), common.volume());
    assert!((va - common.volume() - rest.volume()).abs() < slack, "{va} - {} = {}", common.volume(), rest.volume());
    [sum, common, rest]
}

/// The same for faces that miss each other by about the coincidence tolerance: a ledge that
/// narrow is real, and volumes are known up to a layer of that thickness.
#[track_caller]
fn laws_when_nearly_flush(a: &TriMesh, b: &TriMesh) {
    let layer = coincidence([a, b]) * (a.area() + b.area()) * 4.0;
    for m in combined(a, b, layer) {
        assert!(m.check().is_closed());
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn volumes_add_up(a in placed(), b in placed()) {
        let (a, b) = (a.mesh(), b.mesh());
        laws(&a, &b);
        laws(&a.transformed(&crooked()).unwrap(), &b.transformed(&crooked()).unwrap());
    }

    #[test]
    fn nearly_flush_faces(a in placed(), b in placed(), x in -1.0f64..1.0, y in -1.0f64..1.0, digits in 7.0f64..11.0) {
        let k = 10f64.powf(-digits);
        laws_when_nearly_flush(&a.mesh(), &b.mesh().transformed(&shift(x * k, y * k, x * y * k)).unwrap());
    }

    /// Faces miss each other by up to a tolerance that the caller chose. The result may be off by a
    /// layer of that thickness, never by more; the operation may also be refused.
    #[test]
    fn a_given_tolerance_is_never_exceeded(a in placed(), b in placed(), nudge in prop::array::uniform3(-1.0f64..1.0), digits in 3.0f64..6.0) {
        let tol = 10f64.powf(-digits);
        let (a, b) = (a.mesh(), b.mesh().transformed(&shift(nudge[0] * tol, nudge[1] * tol, nudge[2] * tol)).unwrap());
        let layer = tol * (a.area() + b.area()) * 4.0;
        let part = |op| boolean_with(op, &a, std::slice::from_ref(&b), tol);
        if let (Ok(sum), Ok(common), Ok(rest)) = (part(Op::Union), part(Op::Intersect), part(Op::Subtract)) {
            prop_assert!(sum.check().is_closed() && common.check().is_closed() && rest.check().is_closed());
            prop_assert!((a.volume() + b.volume() - sum.volume() - common.volume()).abs() < layer);
            prop_assert!((a.volume() - rest.volume() - common.volume()).abs() < layer);
        }
    }

    #[test]
    fn many_tools_at_once(base in placed(), tools in prop::collection::vec(placed(), 2..6)) {
        let base = base.mesh();
        let tools: Vec<TriMesh> = tools.iter().map(Placed::mesh).collect();
        let at_once = boolean(Op::Subtract, &base, &tools).unwrap();
        closed(&at_once);
        let all = boolean(Op::Union, &base, &tools).unwrap();
        closed(&all);
        let mut one = base.clone();
        let mut sum = base.clone();
        for t in &tools {
            one = subtract(&one, t).unwrap();
            sum = union(&sum, t).unwrap();
        }
        closed(&one);
        closed(&sum);
        let slack = 1e-8 * all.volume();
        prop_assert!((one.volume() - at_once.volume()).abs() < slack);
        prop_assert!((sum.volume() - all.volume()).abs() < slack);
    }
}

/// Puts extra points on some edges the way careless exporters do: one of the two triangles is
/// divided, and a triangle without area closes the gap.
fn with_slivers(m: &TriMesh, every: usize) -> TriMesh {
    let mut out = m.clone();
    for t in (0..m.tris.len()).step_by(every) {
        let [a, b, c] = out.tris[t];
        let (p, q) = (out.points[a as usize], out.points[b as usize]);
        let n = out.points.len() as u32;
        out.points.push(p + (q - p) * 0.375);
        out.tris[t] = [a, n, c];
        for v in [[n, b, c], [a, b, n]] {
            out.tris.push(v);
            out.part.push(m.part[t]);
        }
    }
    assert!(out.check().is_closed());
    out
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 60, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn slivers_in_the_input_do_no_harm(a in placed(), b in placed(), every in 1usize..5) {
        let (a, b) = (a.mesh(), b.mesh());
        laws(&with_slivers(&a, every), &with_slivers(&b, every));
        let m = crooked();
        laws(&with_slivers(&a.transformed(&m).unwrap(), every), &with_slivers(&b.transformed(&m).unwrap(), every));
        let mut clean = with_slivers(&a, every);
        clean.remove_degenerate(1e-9).unwrap();
        closed(&clean);
        prop_assert!((clean.volume() - a.volume()).abs() < 1e-9 * a.volume());
    }
}

/// Looks for failures far longer than the ordinary tests, in four ways. For example
/// `MESH_HUNT=100000 MESH_SEED=7 cargo nextest run -p bidcad-mesh --run-ignored only hunt`.
#[test]
#[ignore = "long search for failures"]
fn hunt() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
    let var = |name: &str, default: u64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default);
    let (count, seed) = (var("MESH_HUNT", 2000), var("MESH_SEED", 1) as u8);
    let mut runner = TestRunner::new_with_rng(Config::default(), TestRng::from_seed(RngAlgorithm::ChaCha, &[seed; 32]));
    let mut failed = [0; 4];
    let input = (prop::collection::vec(placed(), 2..6), prop::array::uniform3(-1.0f64..1.0), 5.0f64..13.0, 1usize..5);
    for i in 0..count {
        let (placed, nudge, digits, every) = input.new_tree(&mut runner).unwrap().current();
        let m = if i % 2 == 0 { Mat4::IDENTITY } else { crooked() };
        let solids: Vec<TriMesh> = placed.iter().map(|p| p.mesh().transformed(&m).unwrap()).collect();
        let (a, b) = (&solids[0], &solids[1]);
        let nudge = nudge.map(|x| x * 10f64.powf(-digits));
        let tests: [&(dyn Fn() + std::panic::RefUnwindSafe); 4] = [
            &|| laws(a, b),
            &|| laws(&with_slivers(a, every), &with_slivers(b, every)),
            // Faces that miss each other by very little.
            &|| laws_when_nearly_flush(a, &b.transformed(&shift(nudge[0], nudge[1], nudge[2])).unwrap()),
            &|| {
                let all = boolean(Op::Union, a, &solids[1..]).unwrap();
                closed(&all);
                let rest = boolean(Op::Subtract, a, &solids[1..]).unwrap();
                closed(&rest);
                let tools = boolean(Op::Union, b, &solids[2..]).unwrap();
                closed(&tools);
                near(rest.volume() + tools.volume(), all.volume(), 1e-8);
                let (mut one, mut sum) = (a.clone(), a.clone());
                for t in &solids[1..] {
                    one = subtract(&one, t).unwrap();
                    sum = union(&sum, t).unwrap();
                    closed(&one);
                    closed(&sum);
                }
                assert!((one.volume() - rest.volume()).abs() < 1e-8 * all.volume());
                near(sum.volume(), all.volume(), 1e-8);
            },
        ];
        for (k, test) in tests.into_iter().enumerate() {
            if std::panic::catch_unwind(test).is_err() {
                failed[k] += 1;
                if failed[k] < 4 {
                    eprintln!("--- {i} way {k}, nudge {nudge:?}, every {every}: {placed:?}");
                }
            }
        }
    }
    assert_eq!(failed, [0; 4], "of {count}");
}
