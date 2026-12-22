//! Input that nobody should send: it gives an error or a sound result, never a panic, a hang or a
//! mesh that lies.

use std::f64::consts::TAU;

use bidcad_geom::{Mat3, Mat4, PolyVertex, Vec2, Vec3};
use bidcad_mesh::*;

use crate::{block, v2, v3};

const ODD: [f64; 16] = [
    f64::NAN,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::MAX,
    f64::MIN,
    f64::MIN_POSITIVE,
    5e-324,
    0.0,
    -0.0,
    -1.0,
    1.0,
    1e-9,
    1e-160,
    1e11,
    1e13,
    1e160,
];

/// Either refused or a closed solid with a volume.
#[track_caller]
fn sound(r: Result<TriMesh>) {
    if let Ok(m) = r {
        m.validate().unwrap();
        assert!(m.check().is_closed(), "{:?}", m.check());
        assert!(m.volume().is_finite() && m.volume() >= 0.0, "{}", m.volume());
        assert!(m.tris.len() <= MAX_TRIANGLES);
    }
}

#[test]
fn odd_sizes() {
    for a in ODD {
        for b in ODD {
            sound(cuboid(v3(a, b, 1.0)));
            sound(cuboid(v3(1.0, a, b)));
            sound(wedge(v3(a, b, 1.0)));
            sound(cylinder(a, b, 1.0, 0.01));
            sound(cylinder(1.0, a, b, 0.01));
            sound(pyramid(5, a, b, 1.0));
            sound(pyramid(5, 1.0, a, b));
            sound(torus(a, b, 1.0));
        }
        sound(cylinder(a, 1.0, 1.0, 0.01));
        sound(cylinder(1.0, 1.0, 1.0, a));
        sound(sphere(a, 1.0));
        sound(torus(2.0, a, 1.0));
    }
    // The finest there is stays far below the limit.
    let finest = sphere(1.0, 5e-324).unwrap();
    assert_eq!(finest.tris.len(), 1024 * 2 * 511);
    sound(Ok(finest));
    sound(torus(2.0, 1.0, 1e-160));
    for n in [0, 1, 2, 3, 100_000, u32::MAX] {
        sound(pyramid(n, 1.0, 0.5, 1.0));
    }
    assert!(cuboid(v3(1.0, 0.0, 1.0)).is_err() && cuboid(v3(1.0, -1.0, 1.0)).is_err());
    assert!(cylinder(0.0, 0.0, 1.0, 0.1).is_err());
    assert!(sphere(1.0, 0.0).is_err() && sphere(1.0, -1.0).is_err() && sphere(1.0, f64::NAN).is_err());
}

#[test]
fn odd_outlines_and_extrusions() {
    let good = Outline::rectangle(v2(0., 0.), v2(3., 2.)).unwrap();
    for a in ODD {
        for b in ODD {
            let _ = Outline::polygon(&[v2(0., 0.), v2(a, 0.), v2(1., b)]).map(|o| {
                assert!(o.area() > 0.0 && o.area().is_finite());
                sound(extrude(&o, 1.0, 0.0));
                sound(extrude(&o, 1.0, 0.3));
                let _ = o.offset(b);
                let _ = o.triangulate().unwrap();
            });
            let _ =
                Outline::new(&[PolyVertex::with_bulge(v2(0., 0.), a), PolyVertex::with_bulge(v2(1., 0.), b), PolyVertex::new(v2(1., 1.))], &[], 0.01);
            let _ = Outline::circle(v2(a, 0.0), b, 0.01);
            let _ = Outline::circle(v2(0.0, 0.0), a, b);
            let _ = Outline::rectangle(v2(a, 0.0), v2(b, 1.0));
            sound(extrude(&good, a, b));
            sound(extrude_to_ridge(&good, a));
            sound(revolve(&good, a, b));
            let _ = good.transformed(&Mat3 { a, d: b, ..Mat3::translate(v2(1., 1.)) });
        }
        assert!(Outline::new(&[], &[], a).is_err());
        let _ = good.offset(a);
        let _ = good.contains(v2(a, 1.0));
    }
    let huge = vec![v2(0.0, 0.0); MAX_OUTLINE_POINTS + 1];
    assert!(Outline::polygon(&huge).is_err());
    // A legal number of points with absurd arcs asks for too many pieces.
    let arcs: Vec<PolyVertex> = (0..150_000).map(|i| PolyVertex::with_bulge(v2(f64::from(i % 2) * 1e6, f64::from(i) * 1e3), 1.0)).collect();
    assert!(Outline::new(&arcs, &[], 1e-9).is_err());
}

#[test]
fn odd_sweeps_and_lofts() {
    let o = Outline::circle(Vec2::ZERO, 1.0, 0.1).unwrap();
    for a in ODD {
        for b in ODD {
            let path = SweepPath::new([v3(0., 0., 0.), v3(a, 5., 0.), v3(9., b, 5.)]);
            sound(sweep(&o, &path, 0.1));
            sound(tube(&path.clone().closed(), 0.1, 0.1));
            sound(tube(&SweepPath::new([v3(0., 0., 0.), v3(50., 5., 0.), v3(9., 60., 5.)]).rounded(a), b, 0.1));
            sound(duct(&SweepPath::new([v3(0., 0., 0.), v3(50., 5., 0.)]), a, b, 0.1));
            let mut m = Mat4::IDENTITY;
            (m.m[2][3], m.m[0][0]) = (a, b);
            sound(loft(
                &[LoftSection { outline: o.clone(), placement: Mat4::IDENTITY }, LoftSection { outline: o.clone(), placement: m }],
                false,
                0.1,
            ));
            sound(loft(
                &[LoftSection { outline: o.clone(), placement: Mat4::IDENTITY }, LoftSection { outline: o.clone(), placement: m }],
                true,
                0.1,
            ));
        }
        sound(sweep(&o, &SweepPath::new([v3(0., 0., 0.), v3(5., 0., 0.)]), a));
    }
    assert!(sweep(&o, &SweepPath::new([]), 0.1).is_err());
    assert!(sweep(&o, &SweepPath::new([Vec3::ZERO]), 0.1).is_err());
    assert!(loft(&[], false, 0.1).is_err());
    assert!(loft(&[LoftSection { outline: o.clone(), placement: Mat4::IDENTITY }], false, 0.1).is_err());
    // Too much of everything is refused before it is made.
    let long: Vec<Vec3> = (0..200_000).map(|i| v3(f64::from(i), f64::from(i % 2), 0.0)).collect();
    assert_eq!(tube(&SweepPath::new(long), 0.1, 1e-9).unwrap_err(), MeshError::TooLarge);
}

#[test]
fn odd_meshes() {
    let b = block(v3(0., 0., 0.), v3(1., 1., 1.));
    // Indices that lead nowhere, missing parts, numbers that are none.
    let mut out_of_range = b.clone();
    out_of_range.tris[3] = [0, 1, 99];
    let mut no_parts = b.clone();
    no_parts.part.clear();
    let mut nan = b.clone();
    nan.points[2].y = f64::NAN;
    let mut far = b.clone();
    far.points[2].y = 1e300;
    for bad in [out_of_range, no_parts, nan, far] {
        assert!(bad.validate().is_err());
        assert!(union(&b, &bad).is_err() && subtract(&bad, &b).is_err() && intersect(&b, &bad).is_err());
        assert!(cut_by_plane(&bad, &Plane::horizontal(0.5)).is_err());
        assert!(section(&bad, &Plane::horizontal(0.5)).is_err());
        assert!(shade(&bad, 0.5).is_err());
        assert!(Bvh::new(&bad).is_err());
        assert!(bad.clone().weld(0.1).is_err());
        assert!(bad.clone().remove_degenerate(0.1).is_err());
        // These have no error to give.
        let _ = (
            bad.check(),
            bad.volume(),
            bad.area(),
            bad.centroid(),
            bad.bounds(),
            bad.pieces(),
            bad.parts(),
            bad.only_part(0),
            bad.triangle(3),
            bad.triangle(usize::MAX),
        );
        let _ = b.clone().append(&bad);
        let mut c = bad.clone();
        c.flip();
    }
    for t in ODD {
        let _ = b.clone().weld(t);
        let _ = b.clone().remove_degenerate(t);
        let _ = boolean_with(Op::Union, &b, std::slice::from_ref(&b), t);
        sound(cut_by_plane(&b, &Plane::horizontal(t)));
        sound(cut_by_plane(&b, &Plane::new(v3(0.5, 0.5, 0.5), v3(t, 1.0, 0.0))));
        for u in ODD {
            sound(clip_to_box(&b, v3(t, 0., 0.), v3(u, 0.5, 0.5)));
            let mut m = Mat4::IDENTITY;
            (m.m[0][0], m.m[1][1]) = (t, u);
            sound(b.transformed(&m));
            m = Mat4::IDENTITY;
            (m.m[0][3], m.m[2][0]) = (t, u);
            sound(b.transformed(&m));
        }
    }
    assert!(cut_by_plane(&b, &Plane::new(Vec3::ZERO, Vec3::ZERO)).is_err());
    assert!(section(&b, &Plane::new(v3(f64::NAN, 0., 0.), Vec3::Z)).is_err());
}

#[test]
fn tiny_and_huge_solids_combine() {
    for scale in [1e-6, 1e-3, 1.0, 1e3, 1e8] {
        let a = block(Vec3::ZERO, v3(4.0, 3.0, 2.0) * scale);
        let b = block(v3(1.0, 0.0, 0.0) * scale, v3(2.0, 3.0, 1.0) * scale);
        let m = subtract(&a, &b).unwrap();
        crate::solid(&m);
        crate::near(m.volume(), 21.0 * scale * scale * scale, 1e-9);
    }
    // A pinhole in a big slab.
    let slab = block(Vec3::ZERO, v3(1e5, 1e5, 300.0));
    let pin = cylinder(1.0, 1.0, 300.0, 0.01).unwrap().transformed(&crate::shift(5e4, 5e4, 0.0)).unwrap();
    let m = subtract(&slab, &pin).unwrap();
    crate::solid(&m);
    crate::near(slab.volume() - m.volume(), pin.volume(), 1e-3);
}

/// Everything against everything, with tangled soups that happen to be closed.
#[test]
fn closed_nonsense() {
    // Boxes that run through themselves: the same box twice, moved a little, as one operand.
    let mut twice = block(v3(0., 0., 0.), v3(2., 2., 2.));
    twice.append(&block(v3(1., 1., 1.), v3(3., 3., 3.))).unwrap();
    let c = block(v3(0.5, 0.5, -1.), v3(1.5, 1.5, 4.));
    for op in [Op::Union, Op::Subtract, Op::Intersect] {
        sound(boolean(op, &twice, std::slice::from_ref(&c)));
        sound(boolean(op, &c, std::slice::from_ref(&twice)));
    }
    // A box with one corner pulled through the opposite face.
    let mut star = block(v3(0., 0., 0.), v3(2., 2., 2.));
    if let Some(p) = star.points.iter_mut().find(|p| **p == v3(2., 2., 2.)) {
        *p = v3(-1., -1., -1.);
    }
    for op in [Op::Union, Op::Subtract, Op::Intersect] {
        sound(boolean(op, &star, std::slice::from_ref(&c)));
        sound(boolean(op, &c, std::slice::from_ref(&star)));
    }
    let _ = shade(&star, 0.5).unwrap();
    let _ = section(&star, &Plane::horizontal(0.5));
    let _ = cut_by_plane(&star, &Plane::horizontal(0.5));
}

#[test]
fn a_taper_that_collapses_is_explained() {
    let o = Outline::rectangle(v2(0., 0.), v2(4., 2.)).unwrap();
    let e = extrude(&o, 10.0, 0.5).unwrap_err().to_string();
    assert!(e.contains("closes at a height of"), "{e}");
    assert!(extrude(&o, 1.0, TAU / 4.0).is_err());
    assert!(extrude(&o, 1.0, -TAU / 4.0).is_err());
}
