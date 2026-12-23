//! Elevations, sections and axonometric views as lines.

use std::sync::Arc;

use bidcad_doc::*;
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_mesh::{Bvh, TriMesh};
use bidcad_scene::hidden_line::{LineDrawing, LineKind, ViewLine, ViewSpec, hidden_line};
use bidcad_scene::{BuildOptions, Scene, build};

use crate::help::*;

const NORTH: Vec3 = Vec3::new(0.0, 1.0, 0.0);
const DOWN: Vec3 = Vec3::new(0.0, 0.0, -1.0);

fn cube(d: &mut Drawing, p: (f64, f64, f64), s: (f64, f64, f64)) -> Handle {
    let mut m = model(Shape3d::Box { size: Vec3::new(s.0, s.1, s.2) });
    m.placement = at(p.0, p.1, p.2);
    put(d, m)
}

fn scene(d: &Drawing) -> Scene {
    let s = build(d, &BuildOptions::default());
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    s
}

fn length(l: &LineDrawing, kind: LineKind) -> f64 {
    l.lines.iter().filter(|l| l.kind == kind).map(|l| l.a.dist(l.b)).sum()
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 2e-3, "{a} is not {b}");
}

#[test]
fn one_box_from_the_front() {
    let mut d = metres();
    let h = cube(&mut d, (1.0, 5.0, 0.0), (2.0, 1.0, 3.0));
    let s = scene(&d);
    let l = hidden_line(&s, &ViewSpec { hidden: true, ..ViewSpec::along(NORTH) });
    assert_eq!(l.lines.len(), 4, "lines behind visible ones are not repeated: {:?}", l.lines);
    assert!(l.lines.iter().all(|l| l.handle == h && l.kind == LineKind::Visible));
    // Looking north, east is on the right.
    let (lo, hi) = l.lines.iter().flat_map(|l| [l.a, l.b]).fold((Vec2::new(9.0, 9.0), Vec2::ZERO), |a, p| (a.0.min(p), a.1.max(p)));
    assert!(lo.dist(Vec2::new(1.0, 0.0)) < 1e-6 && hi.dist(Vec2::new(3.0, 3.0)) < 1e-6, "{lo:?} {hi:?}");
}

#[test]
fn a_box_partly_behind_another() {
    let mut d = metres();
    cube(&mut d, (0.0, 0.0, 0.0), (2.0, 1.0, 2.0));
    let h = cube(&mut d, (1.0, 5.0, 1.0), (2.0, 1.0, 2.0));
    let l = hidden_line(&scene(&d), &ViewSpec { hidden: true, ..ViewSpec::along(NORTH) });
    let own = |kind| l.lines.iter().filter(|l| l.handle == h && l.kind == kind).map(|l| l.a.dist(l.b)).sum::<f64>();
    near(own(LineKind::Visible), 6.0);
    near(own(LineKind::Hidden), 2.0);
}

#[test]
fn round_things_have_an_outline() {
    let mut d = metres();
    put(&mut d, model(Shape3d::Cylinder { radius: 0.5, top_radius: 0.5, height: 2.0 }));
    let l = hidden_line(&scene(&d), &ViewSpec::along(NORTH));
    // Two sides and the rims seen edge-on.
    assert!((length(&l, LineKind::Visible) - 6.0).abs() < 0.02, "{}", length(&l, LineKind::Visible));
    assert!(l.lines.iter().filter(|l| (l.a - l.b).x.abs() < 1e-6).count() == 2, "{:?}", l.lines);
    let mut d = metres();
    put(&mut d, model(Shape3d::Sphere { radius: 1.0 }));
    let l = hidden_line(&scene(&d), &ViewSpec::along(Vec3::new(1.0, 2.0, -0.7)));
    assert!((length(&l, LineKind::Visible) - std::f64::consts::TAU).abs() < 0.1, "{}", length(&l, LineKind::Visible));
}

#[test]
fn a_section_cuts_and_shows_what_is_behind() {
    let mut d = metres();
    let w = Opening3d { kind: OpeningKind::Hole, offset: 2.0, width: 1.0, height: 1.0, sill: 1.0, ..Default::default() };
    let wall = |p: &[(f64, f64)], openings: Vec<Opening3d>| {
        model(Shape3d::Wall { path: line(p), closed: false, thickness: 0.2, height: 3.0, side: WallSide::Center, openings })
    };
    put(&mut d, wall(&[(0., 0.), (5., 0.)], vec![w]));
    let s = scene(&d);
    // Across the wall, through the hole.
    let v = ViewSpec::section(Vec3::new(2.5, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
    let l = hidden_line(&s, &v);
    let area: f64 = l.areas.iter().map(|a| area_of(&a.loops)).sum();
    near(area, 0.2 * 2.0);
    near(length(&l, LineKind::Cut), 2.0 * 1.2 + 2.0 * 1.2);
    // The jamb of the hole: only its two sides, the rest is on cut lines.
    near(length(&l, LineKind::Visible), 2.0);
    // A plan at 1.2 m: the wall is cut on both sides of the hole.
    let l = hidden_line(&s, &ViewSpec::section(Vec3::new(0.0, 0.0, 1.2), DOWN));
    near(l.areas.iter().map(|a| area_of(&a.loops)).sum(), 0.2 * 4.0);
    near(length(&l, LineKind::Visible), 2.0);
}

fn area_of(loops: &[Vec<Vec2>]) -> f64 {
    loops.iter().map(|l| l.iter().zip(l.iter().cycle().skip(1)).map(|(a, b)| a.cross(*b)).sum::<f64>() / 2.0).sum()
}

#[test]
fn joints_of_walls_do_not_show() {
    let mut d = metres();
    for p in [[(0., 0.), (3., 0.)], [(3., 0.), (6., 0.)], [(6., 0.), (6., 3.)], [(4., 0.), (4., 3.)]] {
        put(
            &mut d,
            model(Shape3d::Wall { path: line(&p), closed: false, thickness: 0.2, height: 3.0, side: WallSide::Center, openings: Vec::new() }),
        );
    }
    let mut e = d.clone();
    for h in d.model.iter().map(|e| e.handle).collect::<Vec<_>>() {
        e.modify_entity(h, |e| {
            if let EntityKind::Model3d(m) = &mut e.kind {
                m.category = Category3d::Wall;
            }
        })
        .unwrap();
    }
    let s = scene(&e);
    let l = hidden_line(&s, &ViewSpec::along(NORTH));
    // One rectangle of 6.1 m by 3 m, although three walls make it.
    near(length(&l, LineKind::Visible), 2.0 * (6.1 + 3.0));
    // From above: the outline of all the walls together.
    let top = 6.1 + 3.1 + 0.2 + 2.9 + (2.0 - 0.2) + 2.9 + 0.2 + 2.9 + 3.9 + 0.2;
    near(length(&hidden_line(&s, &ViewSpec::along(DOWN)), LineKind::Visible), top);
    // Cut, the walls are one area too.
    near(length(&hidden_line(&s, &ViewSpec::section(Vec3::new(0.0, 0.0, 1.0), DOWN)), LineKind::Cut), top);
}

#[test]
fn a_chimney_meets_the_roof_in_a_line() {
    let mut d = metres();
    let outline = line(&[(0., 0.), (8., 0.), (8., 6.), (0., 6.)]);
    put(&mut d, model(Shape3d::Roof { outline, kind: RoofKind::Gable, angle: 0.5, overhang: 0.0, thickness: 0.2, ridge: 0.0 }));
    // It starts inside the roof.
    let h = cube(&mut d, (3.0, 1.0, 0.4), (0.6, 0.6, 4.0));
    let l = hidden_line(&scene(&d), &ViewSpec::along(DOWN));
    // From above the lines where it goes through the roof lie under its outline.
    near(l.lines.iter().filter(|l| l.handle == h).map(|l| l.a.dist(l.b)).sum(), 2.4);
    let l = hidden_line(&scene(&d), &ViewSpec::along(Vec3::new(0.0, 1.0, 0.0)));
    let low = l.lines.iter().filter(|l| l.handle == h).flat_map(|l| [l.a.y, l.b.y]).fold(9.0, f64::min);
    near(low, 0.5f64.tan());
    assert!(l.lines.iter().any(|l| l.handle == h && (l.a.y - low).abs() < 1e-3 && (l.b.y - low).abs() < 1e-3), "the line at its foot");
}

#[test]
fn glass_can_be_looked_through() {
    let mut d = metres();
    let mut pane = model(Shape3d::Box { size: Vec3::new(2.0, 0.01, 2.0) });
    pane.material = "glass".into();
    put(&mut d, pane);
    let h = cube(&mut d, (0.5, 3.0, 0.5), (1.0, 1.0, 1.0));
    let s = scene(&d);
    let seen = |through_glass| hidden_line(&s, &ViewSpec { through_glass, ..ViewSpec::along(NORTH) }).lines.iter().any(|l| l.handle == h);
    assert!(seen(true) && !seen(false));
}

/// Compares every line with rays through its middle.
#[test]
fn every_line_agrees_with_a_ray() {
    let mut seed = 7u64;
    let mut next = |lo: f64, hi: f64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        lo + (hi - lo) * (seed % 1_000_003) as f64 / 1_000_003.0
    };
    let mut d = metres();
    for i in 0..60 {
        let shape = match i % 4 {
            0 | 1 => Shape3d::Box { size: Vec3::new(next(0.3, 2.0), next(0.3, 2.0), next(0.3, 2.0)) },
            2 => Shape3d::Cylinder { radius: next(0.2, 0.8), top_radius: next(0.0, 0.8), height: next(0.3, 2.0) },
            _ => Shape3d::Wedge { size: Vec3::new(next(0.3, 2.0), next(0.3, 2.0), next(0.3, 2.0)) },
        };
        let mut m = model(shape);
        let (s, c) = next(0.0, 6.0).sin_cos();
        m.placement.m = [[c, -s, 0., next(0.0, 6.0)], [s, c, 0., next(0.0, 6.0)], [0., 0., 1., next(0.0, 4.0)], [0., 0., 0., 1.]];
        put(&mut d, m);
    }
    let s = scene(&d);
    let mut all = TriMesh::default();
    for n in &s.nodes {
        all.append(&solid(&s.meshes[n.mesh as usize]).transformed(&n.transform).unwrap()).unwrap();
    }
    let tree = Bvh::new(&all).unwrap();
    for direction in [Vec3::new(0.3, 1.0, -0.4), Vec3::new(-1.0, 0.2, 0.3), Vec3::new(0.1, 0.2, -1.0)] {
        let v = ViewSpec { hidden: true, ..ViewSpec::along(direction) };
        let (right, up, back) = v.axes().unwrap();
        let l = hidden_line(&s, &v);
        let (mut seen, mut wrong) = (0, 0);
        for l in l.lines.iter().filter(|l| l.a.dist(l.b) > 0.01) {
            let p = l.a.lerp(l.b, 0.437);
            // The line is somewhere along this ray: visible when the first thing hit is near the
            // surface of its own object.
            let from = right * p.x + up * p.y + back * 50.0;
            let side = (l.b - l.a).normalized().perp() * 2e-4;
            let own = solid(&s.meshes[s.nodes[l.node as usize].mesh as usize]).transformed(&s.nodes[l.node as usize].transform).unwrap();
            let own = Bvh::new(&own).unwrap();
            // Beside the line, on one side or the other, its own object is hit.
            let hits: Vec<bool> = [side, -side]
                .into_iter()
                .filter_map(|o| {
                    let q = from + right * o.x + up * o.y;
                    let mine = own.ray(q, -back, 200.0)?.t;
                    Some(tree.ray(q, -back, 200.0).is_none_or(|h| h.t > mine - 2e-3))
                })
                .collect();
            if hits.is_empty() {
                continue;
            }
            seen += 1;
            // An edge on the far side of its own object is hidden although the object shows.
            if l.kind == LineKind::Visible && !hits.contains(&true) {
                wrong += 1;
            }
        }
        assert!(seen > 200 && wrong == 0, "{wrong} of {seen} wrong for {direction:?}");
        // Along each row of a grid: where the thing that is seen changes, a visible line passes.
        let visible: Vec<_> = l.lines.iter().filter(|l| l.kind == LineKind::Visible).collect();
        let (mut changes, mut missing) = (0, 0);
        for row in 0..60 {
            let y = -4.0 + 0.1531 * f64::from(row);
            let hit = |x: f64| tree.ray(right * x + up * y + back * 50.0, -back, 200.0).map(|h| (h.normal, h.point));
            for i in 0..900 {
                let (x0, x1) = (-9.0 + 0.02 * f64::from(i), -9.0 + 0.02 * f64::from(i + 1));
                // The same face, or the next piece of a round surface.
                let same = match (hit(x0), hit(x1)) {
                    (None, None) => true,
                    (Some((n, p)), Some((m, q))) => {
                        let step = if n.dot(m) > 0.99999 { 1e-4 } else { 0.04 };
                        n.dot(m) > 0.8 && (q - p).dot(n).abs().min((q - p).dot(m).abs()) < step
                    }

                    _ => false,
                };
                if same {
                    continue;
                }
                changes += 1;
                let passes = visible.iter().any(|l| {
                    let (a, b) = if l.a.y < l.b.y { (l.a, l.b) } else { (l.b, l.a) };
                    if y < a.y - 1e-3 || y > b.y + 1e-3 {
                        return false;
                    }
                    let x = if b.y - a.y < 1e-6 {
                        (a.x.min(b.x), a.x.max(b.x))
                    } else {
                        (a.x + (b.x - a.x) * ((y - a.y) / (b.y - a.y)).clamp(0.0, 1.0), 0.0)
                    };
                    if b.y - a.y < 1e-6 { x.0 < x1 && x.1 > x0 } else { x.0 > x0 - 2e-3 && x.0 < x1 + 2e-3 }
                });
                missing += usize::from(!passes);
            }
        }
        assert!(changes > 300 && missing == 0, "{missing} of {changes} changes without a line for {direction:?}");
    }
}

#[test]
fn hostile_views_and_scenes_give_something() {
    let mut d = metres();
    cube(&mut d, (0.0, 0.0, 0.0), (1.0, 1.0, 1.0));
    let mut s = scene(&d);
    for v in [Vec3::ZERO, Vec3::new(f64::NAN, 0.0, 1.0), Vec3::new(1e300, 1e300, 0.0)] {
        hidden_line(&s, &ViewSpec::along(v));
        hidden_line(&s, &ViewSpec { origin: v, ..ViewSpec::section(Vec3::ZERO, NORTH) });
        hidden_line(&s, &ViewSpec { up: v, depth: f64::NAN, ..ViewSpec::along(NORTH) });
    }
    assert!(hidden_line(&s, &ViewSpec::along(Vec3::ZERO)).problems.len() == 1);
    s.nodes[0].mesh = 77;
    assert!(hidden_line(&s, &ViewSpec::along(NORTH)).lines.is_empty());
}

/// A mesh that its place mirrors and stretches gives the lines and the cuts of the object as it stands there.
#[test]
fn a_mirrored_and_stretched_mesh_is_drawn_as_it_stands() {
    let mut d = metres();
    let person = Shape3d::Component { id: "person".into(), params: [("bag".to_string(), 2.0)].into() };
    put(&mut d, model(person));
    put(&mut d, model(Shape3d::Wedge { size: Vec3::new(0.4, 1.0, 1.8) }));
    let mut placed = scene(&d);
    let (s, c) = 0.4f64.sin_cos();
    let place = Mat4 { m: [[-c * 1.2, -s, 0.0, 3.0], [-s * 1.2, c, 0.0, 1.0], [0.0, 0.0, 0.9, 0.2], [0.0, 0.0, 0.0, 1.0]] };
    placed.nodes.iter_mut().for_each(|n| n.transform = place.mul(&n.transform));
    let mut formed = placed.clone();
    for n in &mut formed.nodes {
        let mut m = placed.meshes[n.mesh as usize].as_ref().clone();
        for p in m.positions.iter_mut().chain(m.edges.iter_mut().flatten()) {
            let q = n.transform.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
            *p = [q.x as f32, q.y as f32, q.z as f32];
        }
        m.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
        n.transform = Mat4::IDENTITY;
        formed.meshes[n.mesh as usize] = Arc::new(m);
    }
    for view in [ViewSpec::along(NORTH), ViewSpec::section(Vec3::new(3.0, 1.2, 0.0), NORTH), ViewSpec::along(DOWN)] {
        let (a, b) = (hidden_line(&placed, &view), hidden_line(&formed, &view));
        let long = |l: &[ViewLine]| l.iter().map(|l| l.a.dist(l.b)).sum::<f64>();
        assert!(!a.lines.is_empty() && a.problems.is_empty(), "{:?}", a.problems);
        assert!((long(&a.lines) - long(&b.lines)).abs() < 0.02 * long(&b.lines), "{} m of lines, {} m expected", long(&a.lines), long(&b.lines));
        assert_eq!(a.areas.len(), b.areas.len());
        assert_eq!(a.areas.is_empty(), !view.section);
    }
}
