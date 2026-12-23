//! Faces of two objects in one plane: found, and always with the same winner.

use std::sync::Arc;

use bidcad_doc::Category3d::{self, *};
use bidcad_doc::{Material3d, Pattern3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::coplanar::{MOST, Pair, SAME, pairs, ranks, seen, settled};
use bidcad_scene::{MeshPart, Node, Scene, SceneMesh};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn quad(m: &mut SceneMesh, q: [Vec3; 4], n: Vec3) {
    let f = |p: Vec3| [p.x as f32, p.y as f32, p.z as f32];
    let at = m.positions.len() as u32;
    m.positions.extend(q.map(f));
    m.normals.extend([f(n); 4]);
    m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| at + i));
}

fn block(lo: Vec3, hi: Vec3) -> SceneMesh {
    let mut m = SceneMesh::default();
    let c: Vec<Vec3> =
        (0..8).map(|i| v(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z })).collect();
    for (q, n) in [
        ([0, 4, 6, 2], v(-1.0, 0.0, 0.0)),
        ([1, 3, 7, 5], v(1.0, 0.0, 0.0)),
        ([0, 1, 5, 4], v(0.0, -1.0, 0.0)),
        ([2, 6, 7, 3], v(0.0, 1.0, 0.0)),
        ([0, 2, 3, 1], v(0.0, 0.0, -1.0)),
        ([4, 5, 7, 6], v(0.0, 0.0, 1.0)),
    ] {
        quad(&mut m, q.map(|i: usize| c[i]), n);
    }
    m
}

/// A sheet lying at height `z`, its face up or down.
fn sheet(a: (f64, f64), b: (f64, f64), z: f64, up: bool) -> SceneMesh {
    let mut m = SceneMesh::default();
    quad(&mut m, [v(a.0, a.1, z), v(b.0, a.1, z), v(b.0, b.1, z), v(a.0, b.1, z)], v(0.0, 0.0, if up { 1.0 } else { -1.0 }));
    m
}

fn turned(turn: f64, x: f64, y: f64) -> Mat4 {
    let (s, c) = turn.sin_cos();
    Mat4 { m: [[c, -s, 0.0, x], [s, c, 0.0, y], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}

fn scene(items: Vec<(SceneMesh, Category3d)>, whole: Mat4) -> Scene {
    let nodes = (0u32..)
        .zip(&items)
        .map(|(mesh, i)| Node { name: String::new(), handle: Default::default(), layer: String::new(), category: i.1, mesh, transform: whole })
        .collect();
    let mut meshes: Vec<SceneMesh> = items.into_iter().map(|i| i.0).collect();
    // Each in its own colour.
    (0u32..).zip(&mut meshes).for_each(|(i, m)| m.parts.push(MeshPart { count: m.indices.len() as u32, material: i, ..Default::default() }));
    let paint = |i: usize| Material3d { name: format!("paint {i}"), color: [i as f32 / 100.0, 0.5, 0.5], ..Default::default() };
    Scene {
        materials: (0..meshes.len()).map(paint).collect(),
        meshes: meshes.into_iter().map(Arc::new).collect(),
        nodes,
        bounds: Some((v(-500.0, -500.0, -1.0), v(500.0, 500.0, 60.0))),
        ..Scene::default()
    }
}

fn two(a: (SceneMesh, Category3d), b: (SceneMesh, Category3d), within: f64) -> Vec<Pair> {
    pairs(&scene(vec![a, b], Mat4::IDENTITY), within, true)
}

#[test]
fn a_rug_in_the_plane_of_the_floor_is_over_it_wherever_the_house_stands() {
    let floor = || (block(v(0.0, 0.0, -0.2), v(8.0, 6.0, 0.0)), Floor);
    let rug = || (block(v(2.0, 1.0, -0.01), v(4.0, 2.5, 0.0)), Decoration);
    for at in [Mat4::IDENTITY, turned(0.52, 431.0, -377.0)] {
        for (items, under) in [(vec![floor(), rug()], 0), (vec![rug(), floor()], 1)] {
            let l = pairs(&scene(items, at), 1e-3, true);
            assert_eq!(l.len(), 1, "{l:?}");
            assert_eq!((l[0].under, l[0].over), (under, 1 - under));
            assert!((l[0].area - 3.0).abs() < 1e-3 && l[0].gap < SAME && l[0].normal.z > 0.999, "{l:?}");
        }
    }
}

#[test]
fn what_nobody_sees_or_only_touches_is_no_pair() {
    let floor = || (block(v(0.0, 0.0, -0.2), v(8.0, 6.0, 0.0)), Floor);
    // A box on it, a slab beside it, one a centimetre higher.
    assert_eq!(two(floor(), (block(v(1.0, 1.0, 0.0), v(2.0, 2.0, 1.0)), Furniture), 1e-3), []);
    assert_eq!(two(floor(), (block(v(8.0, 0.0, -0.2), v(12.0, 6.0, 0.0)), Floor), 1e-3), []);
    assert_eq!(two(floor(), (block(v(1.0, 1.0, -0.1), v(2.0, 2.0, 0.01)), Decoration), 1e-3), []);
    // A sheet has no body: it shows whichever way it looks.
    for up in [true, false] {
        let l = two(floor(), (sheet((1.0, 1.0), (2.0, 3.0), 0.0, up), Generic), 1e-3);
        assert_eq!(l.iter().map(|p| (p.under, p.over, p.normal.z > 0.0)).collect::<Vec<_>>(), [(0, 1, true)]);
    }
}

#[test]
fn a_pair_under_a_slab_or_behind_a_board_is_not_seen() {
    // The heads of a wall and of the column in it, in one plane; what covers them comes last.
    let up = |more: Vec<SceneMesh>| {
        let mut items = vec![(block(v(0.0, 0.0, 0.0), v(5.0, 0.2, 2.8)), Wall), (block(v(1.0, 0.0, 0.0), v(1.4, 0.2, 2.8)), Structure)];
        items.extend(more.into_iter().map(|m| (m, Floor)));
        let s = scene(items, Mat4::IDENTITY);
        let l = pairs(&s, 1e-3, true);
        let heads: Vec<bool> = l.iter().zip(seen(&s, &l)).filter(|(p, _)| p.normal.z > 0.9 && p.over == 1).map(|p| p.1).collect();
        assert_eq!(heads.len(), 1, "{l:?}");
        heads[0]
    };
    assert!(up(vec![]));
    // A slab on them, one they reach into, a board just over them, a roof high above, half of a slab.
    assert!(!up(vec![block(v(-1.0, -1.0, 2.8), v(6.0, 1.0, 3.0))]));
    assert!(!up(vec![block(v(-1.0, -1.0, 2.7), v(6.0, 1.0, 3.2))]));
    assert!(!up(vec![sheet((-1.0, -1.0), (6.0, 1.0), 2.81, true)]));
    assert!(up(vec![block(v(-1.0, -1.0, 5.0), v(6.0, 1.0, 5.2))]));
    assert!(up(vec![block(v(-1.0, -1.0, 2.8), v(1.15, 1.0, 3.0))]));
    // A wall on them, with a window sill on it, and with a box built into it.
    let wall = || block(v(0.0, 0.0, 2.8), v(5.0, 0.2, 3.7));
    assert!(!up(vec![wall(), block(v(0.5, -0.1, 3.7), v(2.0, 0.2, 3.75))]));
    assert!(!up(vec![block(v(0.5, 0.05, 3.2), v(2.0, 0.15, 3.4)), wall()]));
}

#[test]
fn the_head_of_a_wall_under_the_next_one_is_not_seen_at_its_edge() {
    // Walls with mitred ends over each other, and the floor between them, which reaches to their middle: of
    // the triangles of both, two share only a sliver at the edge of the upper wall.
    let wall = |lo: f64, hi: f64| {
        let ring = [(5.0, 0.0), (4.8, 0.2), (0.2, 0.2), (0.0, 0.0)];
        let mut m = SceneMesh::default();
        quad(&mut m, ring.map(|p| v(p.0, p.1, lo)), v(0.0, 0.0, -1.0));
        quad(&mut m, ring.map(|p| v(p.0, p.1, hi)), v(0.0, 0.0, 1.0));
        m
    };
    let mut floor = SceneMesh::default();
    for (z, up) in [(3.18, -1.0), (3.2, 1.0)] {
        quad(&mut floor, [v(0.1, 0.1, z), v(4.9, 0.1, z), v(4.9, 3.9, z), v(0.1, 3.9, z)], v(0.0, 0.0, up));
    }
    let heads = |walls: Vec<SceneMesh>| {
        let s = scene(walls.into_iter().map(|w| (w, Wall)).chain([(floor.clone(), Floor)]).collect(), Mat4::IDENTITY);
        let l = pairs(&s, 1e-3, true);
        assert_eq!(l.len(), 1, "{l:?}");
        seen(&s, &l)
    };
    assert_eq!(heads(vec![wall(0.0, 3.2), wall(3.2, 6.55)]), [false]);
    assert_eq!(heads(vec![wall(0.0, 3.2)]), [true]);
}

#[test]
fn a_little_apart_the_one_in_front_wins_however_large() {
    let (small, large) = ((block(v(1.0, 1.0, -0.1), v(2.0, 2.0, 0.0)), Decoration), (block(v(0.0, 0.0, -0.2), v(9.0, 9.0, 0.004)), Floor));
    let l = two(small.clone(), large.clone(), 0.01);
    assert_eq!((l.len(), l[0].under, l[0].over), (1, 0, 1));
    assert!((l[0].gap - 0.004).abs() < 1e-6);
    assert_eq!(two(small, large, 1e-3), []);
}

#[test]
fn ranks_grow_from_what_carries_to_what_lies_on_top() {
    let p =
        |under, over| Pair { under, over, at: vec![Vec3::ZERO], normal: Vec3::Z, gap: 0.0, area: 1.0, materials: [0, 0], alike: false, open: false };
    assert_eq!(ranks(5, &[p(0, 1), p(1, 2), p(0, 2), p(4, 1)]), [0, 1, 2, 0, 0]);
    // In a ring each is still over one of the others.
    let ring = ranks(3, &[p(0, 1), p(1, 2), p(2, 0)]);
    assert_eq!(ring, [0, 1, 2]);
    let long: Vec<Pair> = (0..40).map(|i| p(i, i + 1)).collect();
    assert_eq!(ranks(41, &long)[40], MOST);
    assert_eq!(ranks(1, &[p(5, 9)]), [0]);
}

#[test]
fn for_rays_the_winner_stands_out_on_every_side_that_meets() {
    // A door as thick as its wall, in one plane with it on both sides, and with its head.
    let wall = (block(v(0.0, 0.0, 0.0), v(5.0, 0.2, 2.8)), Wall);
    let door = (block(v(1.0, 0.0, 0.0), v(2.0, 0.2, 2.8)), Door);
    let s = scene(vec![wall, door], Mat4::IDENTITY);
    let l = settled(&s);
    assert_eq!(l.iter().map(|n| n.0).collect::<Vec<_>>(), [1]);
    let m = &l[0].1;
    let (a, b) = (m.apply(v(1.0, 0.0, 0.0)), m.apply(v(2.0, 0.2, 2.8)));
    for out in [-a.y, b.y - 0.2, b.z - 2.8] {
        assert!((1.5e-4..2e-3).contains(&out), "{a:?} {b:?}");
    }
    assert!((a.x - 1.0).abs() < 1e-9 && (b.x - 2.0).abs() < 1e-9);
}

#[test]
fn an_object_that_its_place_stretches_is_measured_as_it_stands() {
    // A cube of 10 cm made a floor and one of 10 m made a rug: only so is the rug the smaller one.
    let cube = |s: f64| block(v(0.0, 0.0, -s), v(s, s, 0.0));
    let mut s = scene(vec![(cube(0.1), Generic), (cube(10.0), Generic)], Mat4::IDENTITY);
    let place = |x: f64, y: f64, z: f64, at: f64| Mat4 { m: [[x, 0.0, 0.0, at], [0.0, y, 0.0, at], [0.0, 0.0, z, 0.0], [0.0, 0.0, 0.0, 1.0]] };
    s.nodes[0].transform = place(80.0, 60.0, 2.0, 0.0);
    s.nodes[1].transform = place(0.2, 0.1, 0.001, 1.0);
    let l = pairs(&s, 1e-3, true);
    assert_eq!(l.iter().map(|p| (p.under, p.over)).collect::<Vec<_>>(), [(0, 1)]);
    assert!((l[0].area - 2.0).abs() < 1e-3 && l[0].normal.z > 0.999 && !l[0].open, "{l:?}");
}

#[test]
fn two_that_look_the_same_are_alike_unless_they_have_a_pattern() {
    let mut s = scene(vec![(block(v(0.0, 0.0, -0.2), v(8.0, 6.0, 0.0)), Floor), (block(v(2.0, 1.0, -0.1), v(4.0, 2.5, 0.0)), Floor)], Mat4::IDENTITY);
    assert!(!pairs(&s, 1e-3, true)[0].alike);
    s.materials[1].color = s.materials[0].color;
    assert!(pairs(&s, 1e-3, true)[0].alike);
    assert_eq!(settled(&s), []);
    s.materials.iter_mut().for_each(|m| m.pattern = Pattern3d::WoodPlanks);
    assert!(!pairs(&s, 1e-3, true)[0].alike);
}

#[test]
fn broken_scenes_are_harmless() {
    let mut s = scene(vec![(block(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0)), Wall), (sheet((0.0, 0.0), (1.0, 1.0), 1.0, true), Generic)], Mat4::IDENTITY);
    assert_eq!(pairs(&s, f64::NAN, true).len(), 1);
    let mut broken = SceneMesh {
        positions: vec![[f32::NAN; 3], [f32::INFINITY; 3], [0.0; 3]].into(),
        indices: vec![0, 1, 2, 9, 9, 9, 1].into(),
        ..Default::default()
    };
    broken.parts.push(bidcad_scene::MeshPart { start: 7, count: u32::MAX, ..Default::default() });
    s.meshes.push(Arc::new(broken));
    s.nodes.push(Node { mesh: 2, ..s.nodes[0].clone() });
    s.nodes.push(Node { mesh: 77, ..s.nodes[0].clone() });
    s.nodes[0].transform.m[1][1] = f64::NAN;
    s.nodes[1].transform.m[0][0] = 0.0;
    assert_eq!(pairs(&s, 1.0, true), []);
    assert_eq!(settled(&s), []);
    assert_eq!(settled(&Scene::default()), []);
}
