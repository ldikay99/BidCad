//! Pipes and ducts drawn as separate runs join where they meet.

use bidcad_doc::*;
use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::{Bvh, Op, TriMesh};
use bidcad_scene::{BuildOptions, Scene, build};

use crate::help::*;

type P = (f64, f64, f64);

fn v(p: P) -> Vec3 {
    Vec3::new(p.0, p.1, p.2)
}

fn scene(runs: &[(&[P], (f64, f64))]) -> Scene {
    let mut d = metres();
    for (path, size) in runs {
        let mut m = model(Shape3d::Run { path: path.iter().map(|p| v(*p)).collect(), size: Vec2::new(size.0, size.1), corner: 0.0 });
        m.category = Category3d::Drainage;
        put(&mut d, m);
    }
    let s = build(&d, &BuildOptions::default());
    check(&s);
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    s
}

fn count(s: &Scene, part: &str) -> usize {
    s.meshes.iter().flat_map(|m| &m.parts).filter(|p| p.name == part).count()
}

/// Everything as one solid, which must be in one piece.
#[track_caller]
fn joined(s: &Scene) -> Bvh {
    let mut parts: Vec<TriMesh> = Vec::new();
    for n in &s.nodes {
        parts.extend(solid(&s.meshes[n.mesh as usize]).transformed(&n.transform).unwrap().pieces());
    }
    let u = bidcad_mesh::boolean_with(Op::Union, &parts[0], &parts[1..], 1e-5).unwrap();
    assert_eq!(u.pieces().len(), 1, "there is a gap");
    Bvh::new(&u).unwrap()
}

const PIPE: (f64, f64) = (0.1, 0.0);
const DUCT: (f64, f64) = (0.4, 0.2);

#[test]
fn a_corner_of_two_runs_is_closed() {
    for size in [PIPE, DUCT] {
        // Drawn exactly, and 5 mm wrong.
        for miss in [0.0, 0.005] {
            let s = scene(&[(&[(0., 0., 0.), (2., 0., 0.)], size), (&[(2. + miss, 0., 0.), (2. + miss, 2., 0.)], size)]);
            assert_eq!(count(&s, "fitting"), 1, "one of them carries the fitting");
            let whole = joined(&s);
            // The outer corner, which neither of the runs reaches.
            let r = size.0 / 2.0 * 0.6;
            assert!(whole.contains(v((2. + r, -r, 0.0))), "the corner is open");
        }
    }
}

#[test]
fn branches_and_splits_are_closed() {
    for size in [PIPE, DUCT] {
        let small = (size.0 / 2.0, size.1 / 2.0);
        let main: &[P] = &[(0., 0., 0.), (4., 0., 0.)];
        // A branch on a run that passes by, drawn to its axis, to its side, and a little short.
        for y in [0.0, size.0 / 2.0, size.0 / 2.0 + 0.01] {
            let s = scene(&[(main, size), (&[(2., y, 0.), (2., 2., 0.)], small)]);
            assert_eq!(count(&s, "fitting") + count(&s, "flange"), if size == PIPE { 1 } else { 2 + usize::from(y > 0.0) }, "{y}");
            joined(&s);
        }
        // The same with the main split there, and a cross.
        let (a, b): (&[P], &[P]) = (&[(0., 0., 0.), (2., 0., 0.)], &[(2., 0., 0.), (4., 0., 0.)]);
        joined(&scene(&[(a, size), (b, size), (&[(2., 0., 0.), (2., 2., 0.)], small)]));
        joined(&scene(&[
            (a, size),
            (b, size),
            (&[(2., 0., 0.), (2., 2., 0.)], size),
            (&[(2., 0., 0.), (2., -2., 0.)], size),
            (&[(2., 0., 0.), (2., 0., 2.)], small),
        ]));
        // End to end, also with different sizes.
        joined(&scene(&[(a, size), (b, small)]));
    }
}

#[test]
fn four_hundred_short_runs_are_quick() {
    let mut runs: Vec<(Vec<P>, (f64, f64))> = Vec::new();
    for i in 0..10 {
        let z = f64::from(i);
        for j in 0..20 {
            let x = f64::from(j) * 0.3;
            runs.push((vec![(x, 0., z), (x + 0.3, 0., z)], PIPE));
            runs.push((vec![(x, 0., z), (x, 0.4, z)], (0.05, 0.0)));
        }
    }
    let list: Vec<(&[P], (f64, f64))> = runs.iter().map(|(p, s)| (p.as_slice(), *s)).collect();
    let start = std::time::Instant::now();
    let s = scene(&list);
    println!(
        "{} runs in {:?}, {} triangles",
        s.nodes.len(),
        start.elapsed(),
        s.nodes.iter().map(|n| s.meshes[n.mesh as usize].indices.len() / 3).sum::<usize>()
    );
    assert_eq!(s.nodes.len(), 400);
    assert!(start.elapsed().as_secs_f64() < 5.0);
}
