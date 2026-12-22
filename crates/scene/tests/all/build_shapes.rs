//! Every kind of shape: closed, outward, of the right size.

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use bidcad_doc::*;
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_scene::{BuildOptions, build, evaluate, solid as exact};

use crate::help::*;

/// Builds one object alone; returns its volume and bounds.
fn one(shape: Shape3d) -> (f64, Vec3, Vec3) {
    let mut d = metres();
    let m = model(shape);
    let own = exact(&d, &m).unwrap();
    put(&mut d, m);
    let s = build(&d, &BuildOptions::default());
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    let v = check(&s);
    assert!((v - own.volume()).abs() < 1e-3 * v.abs().max(1e-3), "scene {v}, exact {}", own.volume());
    let (lo, hi) = s.bounds.unwrap();
    (v, lo, hi)
}

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol * b.abs().max(1e-9), "{a} is not {b}");
}

fn size(lo: Vec3, hi: Vec3, x: f64, y: f64, z: f64) {
    let s = hi - lo;
    assert!((s.x - x).abs() < 1e-3 && (s.y - y).abs() < 1e-3 && (s.z - z).abs() < 1e-3, "{s:?} is not {x} {y} {z}");
}

#[test]
fn primitives() {
    let (v, lo, hi) = one(Shape3d::Box { size: Vec3::new(1.0, 2.0, 3.0) });
    close(v, 6.0, 1e-6);
    size(lo, hi, 1.0, 2.0, 3.0);
    assert!(lo.len() < 1e-9);
    close(one(Shape3d::Wedge { size: Vec3::new(1.0, 2.0, 3.0) }).0, 3.0, 1e-6);
    close(one(Shape3d::Cylinder { radius: 0.5, top_radius: 0.5, height: 2.0 }).0, PI * 0.5, 0.02);
    close(one(Shape3d::Cylinder { radius: 0.5, top_radius: 0.0, height: 2.0 }).0, PI * 0.5 / 3.0, 0.02);
    close(one(Shape3d::Pyramid { sides: 4, radius: 2f64.sqrt(), top_radius: 0.0, height: 3.0 }).0, 4.0, 1e-5);
    close(one(Shape3d::Sphere { radius: 1.0 }).0, 4.0 / 3.0 * PI, 0.02);
    close(one(Shape3d::Torus { radius: 1.0, tube: 0.2 }).0, TAU * PI * 0.04, 0.03);
}

#[test]
fn profiles() {
    let mut p = profile(&[(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (0.0, 1.0)]);
    p.holes.push(line(&[(0.5, 0.25), (1.5, 0.25), (1.5, 0.75), (0.5, 0.75)]));
    close(one(Shape3d::Extrude { profile: p.clone(), height: 3.0, taper: 0.0 }).0, 4.5, 1e-6);
    close(one(Shape3d::Extrude { profile: p.clone(), height: -3.0, taper: 0.0 }).0, 4.5, 1e-6);
    let square = profile(&[(1.0, 0.0), (2.0, 0.0), (2.0, 1.0), (1.0, 1.0)]);
    close(one(Shape3d::Revolve { profile: square.clone(), angle: TAU }).0, 3.0 * PI, 0.01);
    close(one(Shape3d::Revolve { profile: square, angle: PI / 2.0 }).0, 0.75 * PI, 0.01);
    let rod = profile(&[(-0.1, -0.1), (0.1, -0.1), (0.1, 0.1), (-0.1, 0.1)]);
    let path = vec![Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 2.0, 0.0)];
    close(one(Shape3d::Sweep { profile: rod.clone(), path: path.clone(), closed: false, corner: 0.0 }).0, 0.16, 1e-5);
    one(Shape3d::Sweep { profile: rod, path, closed: true, corner: 0.2 });
    let ring = |z: f64, s: f64| LoftSection3d { outline: line(&[(-s, -s), (s, -s), (s, s), (-s, s)]), placement: at(0.0, 0.0, z) };
    close(one(Shape3d::Loft { sections: vec![ring(0.0, 1.0), ring(3.0, 0.5)], ruled: true }).0, 7.0, 1e-5);
    let (v, lo, hi) = one(Shape3d::Slab { profile: p, thickness: 0.2 });
    close(v, 0.3, 1e-6);
    assert!((lo.z + 0.2).abs() < 1e-6 && hi.z.abs() < 1e-6, "a slab hangs below its level");
}

#[test]
fn booleans() {
    let cube = |x: f64, s: f64| Placed3d { shape: Shape3d::Box { size: Vec3::new(s, s, s) }, placement: at(x, x, x) };
    let make = |op| Shape3d::Boolean { op, base: Box::new(cube(0.0, 2.0)), tools: vec![cube(1.0, 2.0), cube(1.5, 1.5)] };
    close(one(make(BoolOp::Subtract)).0, 7.0, 1e-5);
    close(one(make(BoolOp::Union)).0, 15.0, 1e-5);
    close(one(make(BoolOp::Intersect)).0, 0.125, 1e-5);
    // Nested to the limit, and one more.
    let nest = |n: usize| {
        let mut s = cube(0.0, 1.0).shape;
        for i in 0..n {
            let tool = Placed3d { shape: Shape3d::Box { size: Vec3::new(0.01, 2.0, 2.0) }, placement: at(0.02 * i as f64, -0.5, -0.5) };
            s = Shape3d::Boolean { op: BoolOp::Subtract, base: Box::new(Placed3d { shape: s, placement: Mat4::IDENTITY }), tools: vec![tool] };
        }
        s
    };
    close(one(nest(MAX_SHAPE_DEPTH)).0, 1.0 - 0.01 * MAX_SHAPE_DEPTH as f64, 1e-4);
    let mut d = metres();
    put(&mut d, model(nest(MAX_SHAPE_DEPTH + 1)));
    let s = build(&d, &BuildOptions::default());
    assert!(s.nodes.is_empty() && s.problems[0].1.contains("nested"), "{:?}", s.problems);
}

#[test]
fn a_stair_with_a_hole_keeps_its_parts() {
    let stair = Shape3d::Stair { kind: StairKind::Straight, width: 1.0, height: 3.0, run: 4.0, steps: 16, railing: false };
    let tool = Placed3d { shape: Shape3d::Box { size: Vec3::new(0.2, 9.0, 9.0) }, placement: at(0.4, -1.0, -1.0) };
    let mut d = metres();
    put(
        &mut d,
        model(Shape3d::Boolean { op: BoolOp::Subtract, base: Box::new(Placed3d { shape: stair, placement: Mat4::IDENTITY }), tools: vec![tool] }),
    );
    let s = build(&d, &BuildOptions::default());
    check(&s);
    let names: Vec<&str> = s.meshes[0].parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["tread", "riser", "stringer"]);
}

#[test]
fn meshes_with_and_without_normals() {
    let cube = MeshData3d {
        points: (0..8u8).map(|i| [f32::from(i & 1), f32::from(i >> 1 & 1), f32::from(i >> 2)]).collect(),
        triangles: vec![
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ],
        ..MeshData3d::default()
    };
    close(one(Shape3d::Mesh { mesh: Arc::new(cube.clone()) }).0, 1.0, 1e-6);
    let smooth = MeshData3d { normals: cube.points.iter().map(|p| p.map(|v| (v - 0.5) * 1.154_700_5)).collect(), ..cube.clone() };
    close(one(Shape3d::Mesh { mesh: Arc::new(smooth) }).0, 1.0, 1e-6);
    let uvs: Vec<[f32; 2]> = cube.points.iter().map(|p| [p[0] * 7.0, p[1] * 7.0]).collect();
    let mut d = metres();
    put(&mut d, model(Shape3d::Mesh { mesh: Arc::new(MeshData3d { uvs, ..cube.clone() }) }));
    let mut mirrored = model(Shape3d::Mesh { mesh: Arc::new(cube) });
    mirrored.placement.m[0][0] = -1.0;
    put(&mut d, mirrored);
    let s = build(&d, &BuildOptions::default());
    close(check(&s), 2.0, 1e-6);
    assert!(s.meshes[0].uvs.iter().any(|u| u[0] == 7.0), "given coordinates stay");
}

#[test]
fn roofs() {
    let l = [(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (6.0, 6.0), (6.0, 12.0), (0.0, 12.0)];
    let t = [(0.0, 0.0), (12.0, 0.0), (12.0, 5.0), (8.0, 5.0), (8.0, 10.0), (4.0, 10.0), (4.0, 5.0), (0.0, 5.0)];
    let bay = [(0.0, 0.0), (8.0, 0.0), (9.5, 2.0), (8.0, 4.0), (0.0, 4.0)];
    for shape in [&[(0.0, 0.0), (8.0, 0.0), (8.0, 5.0), (0.0, 5.0)][..], &l, &t, &bay] {
        for kind in [RoofKind::Flat, RoofKind::Shed, RoofKind::Gable, RoofKind::Hip] {
            for ridge in [0.0, PI / 2.0] {
                let angle: f64 = 0.5;
                let roof = |thickness: f64| Shape3d::Roof { outline: line(shape), kind, angle, overhang: 0.4, thickness, ridge };
                let (_, lo, hi) = one(roof(0.2));
                let plain = kind == RoofKind::Flat;
                let drop = if plain { 0.2 } else { 0.2 / angle.cos() };
                assert!((lo.z + drop).abs() < 1e-3, "{kind:?} {ridge} {lo:?}");
                assert!(if plain { hi.z.abs() < 1e-6 } else { hi.z > 0.8 }, "{kind:?} {ridge} {hi:?}");
                let b = shape.iter().fold((0f64, 0f64), |b, p| (b.0.max(p.0), b.1.max(p.1)));
                assert!((hi.x - b.0 - 0.4).abs() < 0.35 && (hi.y - b.1 - 0.4).abs() < 1e-3, "{hi:?}");
                // The covering has the area of the plan over the cosine of the slope.
                let mut d = metres();
                put(&mut d, model(roof(0.2)));
                let s = build(&d, &BuildOptions::default());
                let sheet = bidcad_mesh::Outline::new(&line(shape), &[], 0.01).unwrap().offset(0.4).unwrap()[0].area();
                let top: f64 = part_area(&s, "roof");
                let want = if plain { sheet } else { sheet / angle.cos() };
                close(top, want, if kind == RoofKind::Gable { 0.04 } else { 1e-3 });
            }
        }
    }
}

#[test]
fn a_gable_roof_closes_its_ends() {
    let roof = |overhang: f64| {
        let mut d = metres();
        let outline = line(&[(0.0, 0.0), (8.0, 0.0), (8.0, 5.0), (0.0, 5.0)]);
        put(&mut d, model(Shape3d::Roof { outline, kind: RoofKind::Gable, angle: PI / 4.0, overhang, thickness: 0.2, ridge: 0.0 }));
        build(&d, &BuildOptions::default())
    };
    let s = roof(0.5);
    check(&s);
    // Two triangles of 5 m by 2.5 m seen from both sides with their edges (28.6), and over the long
    // walls the wedges between a level top and the slope (8.2), mitred in the corners.
    let a = part_area(&s, "gable");
    assert!((a - 36.8).abs() < 0.5, "{a}");
}

#[test]
fn pipes_ducts_and_railings() {
    let path = vec![Vec3::ZERO, Vec3::new(3.0, 0.0, 0.0), Vec3::new(3.0, 2.0, 0.0), Vec3::new(3.0, 2.0, 2.0)];
    let (_, lo, hi) = one(Shape3d::Run { path: path.clone(), size: Vec2::new(0.1, 0.0), corner: 0.0 });
    // Fittings are 8.5 mm thicker than the pipe.
    size(lo, hi, 3.0585, 2.117, 2.0585);
    one(Shape3d::Run { path: path.clone(), size: Vec2::new(0.4, 0.25), corner: 0.0 });
    one(Shape3d::Run { path: path.clone(), size: Vec2::new(0.4, 0.25), corner: 0.4 });
    one(Shape3d::Railing { path: path.clone(), height: 1.0, glass: false });
    one(Shape3d::Railing { path, height: 1.0, glass: true });
}

#[test]
fn hostile_definitions_are_reported_and_nothing_fails() {
    let nan = f64::NAN;
    let bad = [nan, f64::INFINITY, 0.0, -1.0, 1e300, 1e-300];
    let p = |x: f64| vec![PolyVertex::new(Vec2::new(x, x)), PolyVertex::with_bulge(Vec2::new(1.0, 0.0), x), PolyVertex::new(Vec2::new(0.0, 2.0))];
    let v = |x: f64| vec![Vec3::ZERO, Vec3::new(x, x, x), Vec3::new(1.0, 0.0, 0.0)];
    let mut d = metres();
    for b in bad {
        let profile = Profile3d { outer: p(b), holes: vec![p(b)] };
        for s in [
            Shape3d::Box { size: Vec3::new(b, 1.0, 1.0) },
            Shape3d::Wedge { size: Vec3::new(1.0, b, 1.0) },
            Shape3d::Cylinder { radius: b, top_radius: 1.0, height: 1.0 },
            Shape3d::Cylinder { radius: 1.0, top_radius: 1.0, height: b },
            Shape3d::Pyramid { sides: 0, radius: b, top_radius: b, height: b },
            Shape3d::Pyramid { sides: u32::MAX, radius: 1.0, top_radius: b, height: 1.0 },
            Shape3d::Sphere { radius: b },
            Shape3d::Torus { radius: b, tube: 1.0 },
            Shape3d::Torus { radius: 1.0, tube: b },
            Shape3d::Extrude { profile: profile.clone(), height: b, taper: b },
            Shape3d::Revolve { profile: profile.clone(), angle: b },
            Shape3d::Sweep { profile: profile.clone(), path: v(b), closed: true, corner: b },
            Shape3d::Loft { sections: vec![LoftSection3d { outline: p(b), placement: Mat4::IDENTITY }; 3], ruled: false },
            Shape3d::Mesh {
                mesh: Arc::new(MeshData3d { points: vec![[b as f32; 3]; 3], triangles: vec![[0, 1, 2], [0, 9, 1]], ..Default::default() }),
            },
            Shape3d::Wall { path: p(b), closed: true, thickness: b, height: 1.0, side: WallSide::Left, openings: Vec::new() },
            Shape3d::Wall { path: p(b), closed: false, thickness: 0.1, height: 1.0, side: WallSide::Left, openings: Vec::new() },
            Shape3d::Slab { profile, thickness: b },
            Shape3d::Roof { outline: p(b), kind: RoofKind::Hip, angle: b, overhang: b, thickness: b, ridge: b },
            Shape3d::Roof { outline: p(1.0), kind: RoofKind::Gable, angle: 0.5, overhang: b, thickness: 0.1, ridge: b },
            Shape3d::Stair { kind: StairKind::Spiral, width: b, height: 1.0, run: b, steps: u32::MAX, railing: true },
            Shape3d::Stair { kind: StairKind::UShaped, width: 1.0, height: b, run: 1.0, steps: 0, railing: true },
            Shape3d::Railing { path: v(b), height: b, glass: false },
            Shape3d::Run { path: v(b), size: Vec2::new(b, b), corner: b },
            Shape3d::Component { id: "no such thing".into(), params: BTreeMap::from([("w".into(), b)]) },
            Shape3d::Light { kind: LightKind::Spot, power: b, color: [b as f32; 3], size: Vec2::new(b, b), angle: b, blend: b },
            Shape3d::Camera { fov: b, ortho: b, exposure: b },
        ] {
            let m = model(s);
            let _ = evaluate(&d, &m);
            // Some are so far out that the drawing itself refuses them.
            let _ = d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m)));
        }
    }
    let mut far = model(Shape3d::Box { size: Vec3::new(1.0, 1.0, 1.0) });
    far.placement.m[0][3] = nan;
    let _ = d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(far.clone())));
    far.placement.m[0] = [0.0; 4];
    put(&mut d, far);
    let s = build(&d, &BuildOptions::default());
    check(&s);
    assert!(s.problems.len() > 100, "{}", s.problems.len());
    for (_, p) in &s.problems {
        assert!(p.ends_with('.') && !p.contains("NaN"), "{p}");
    }
    build(&d, &BuildOptions { tolerance: nan, ..BuildOptions::default() });
}
