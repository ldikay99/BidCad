use std::sync::Arc;

use bidcad_doc::Scene3d;

use super::*;
use crate::{MeshPart, Node};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A scene of boxes.
fn scene(list: &[(Category3d, Vec3, Vec3)]) -> Scene {
    let mut s = Scene { settings: Scene3d::default(), ..Scene::default() };
    for (i, (category, lo, hi)) in list.iter().enumerate() {
        let f = |p: Vec3| [p.x as f32, p.y as f32, p.z as f32];
        let positions = vec![f(*lo), f(v(hi.x, lo.y, lo.z)), f(*hi)];
        let parts = vec![MeshPart { count: 3, ..MeshPart::default() }];
        s.meshes.push(Arc::new(SceneMesh { positions: positions.into(), indices: vec![0, 1, 2].into(), parts, ..SceneMesh::default() }));
        s.nodes.push(Node {
            name: String::new(),
            handle: Handle(i as u64 + 1),
            layer: String::new(),
            category: *category,
            mesh: i as u32,
            transform: Mat4::IDENTITY,
        });
    }
    s
}

/// A room of 6 x 4 m at a height: floor, four walls, a table with a vase, a lamp under the ceiling, a ceiling.
fn storey(z: f64) -> Vec<(Category3d, Vec3, Vec3)> {
    use Category3d as C;
    vec![
        (C::Floor, v(0.0, 0.0, z - 0.2), v(6.0, 4.0, z)),
        (C::Wall, v(0.0, 0.0, z), v(6.0, 0.2, z + 2.7)),
        (C::Wall, v(0.0, 3.8, z), v(6.0, 4.0, z + 2.7)),
        (C::Wall, v(0.0, 0.0, z), v(0.2, 4.0, z + 2.7)),
        (C::Wall, v(5.8, 0.0, z), v(6.0, 4.0, z + 2.7)),
        (C::Furniture, v(1.0, 1.0, z), v(2.0, 2.0, z + 0.75)),
        (C::Decoration, v(1.4, 1.4, z + 0.75), v(1.6, 1.6, z + 1.0)),
        (C::Lighting, v(1.4, 1.4, z + 2.3), v(1.6, 1.6, z + 2.7)),
        (C::Furniture, v(4.0, 1.0, z), v(5.0, 2.0, z + 0.5)),
        (C::Ceiling, v(0.0, 0.0, z + 2.7), v(6.0, 4.0, z + 2.8)),
    ]
}

fn at(build: f64) -> Stage {
    Stage { plan: 0.0, build }
}

/// The first and the last moment (of 1000) at which it is on its way.
fn span(a: &Assembly, i: usize) -> (usize, usize) {
    let on: Vec<usize> = (0..=1000).filter(|t| !matches!(a.stand(i, at(*t as f64 / 1000.0)), Stand::Gone | Stand::There)).collect();
    (on[0], *on.last().unwrap())
}

#[test]
fn a_storey_comes_in_the_order_of_a_building_site() {
    use Category3d as C;
    let mut list = storey(0.0);
    list.push((C::Roof, v(-0.5, -0.5, 2.8), v(6.5, 4.5, 4.5)));
    list.push((C::Vegetation, v(9.0, 1.0, 0.0), v(11.0, 3.0, 4.0)));
    let a = Assembly::new(&scene(&list));
    assert_eq!((a.storeys(), a.len()), (1, 12));
    let s: Vec<(usize, usize)> = (0..a.len()).map(|i| span(&a, i)).collect();
    let (floor, walls, table, vase, lamp, chair, ceiling, roof, tree) = (s[0], &s[1..5], s[5], s[6], s[7], s[8], s[9], s[10], s[11]);
    assert!(floor.0 < walls[0].1 && walls.iter().all(|w| w == &walls[0]), "walls keep in step");
    assert!(table.0 > walls[0].1 - 100 && table.0 < chair.0, "furniture in a wave after them");
    assert!(ceiling.0 >= chair.1 - 100 && roof.0 > ceiling.0 && roof.1 >= ceiling.1 && roof.1 >= 998, "the roof last");
    assert!(tree.0 > walls[0].1 && tree.1 < roof.1);
    // What belongs together comes together.
    assert_eq!((vase, lamp), (table, ceiling));
    for t in 0..=100 {
        let of = |i| a.stand(i, at(t as f64 / 100.0));
        assert_eq!((of(6), of(7)), (of(5), of(9)), "{t}");
    }
}

#[test]
fn nothing_of_an_upper_storey_is_there_before_what_carries_it() {
    let mut list = storey(0.0);
    list.extend(storey(3.0));
    list.extend(storey(6.0));
    let a = Assembly::new(&scene(&list));
    assert_eq!(a.storeys(), 3);
    let one = storey(0.0).len();
    let s: Vec<(usize, usize)> = (0..a.len()).map(|i| span(&a, i)).collect();
    for k in 1..3 {
        let (below, own) = (&s[(k - 1) * one..k * one], &s[k * one..(k + 1) * one]);
        let slab = own[0];
        assert!(slab.0 > below[1].1, "the floor waits for the walls below");
        assert!(slab.0 >= below[9].0, "and does not come before the ceiling under it");
        assert!(own[1..].iter().all(|p| p.0 >= slab.1), "{own:?}");
    }
    // Everything is there in the end, and nothing at the beginning.
    assert!(a.stands(at(1.0)).iter().all(|s| *s == Stand::There) && a.stands(at(0.0)).iter().all(|s| *s == Stand::Gone));
}

#[test]
fn walls_are_cut_at_one_height_and_only_ever_grow() {
    let mut list = storey(0.0);
    list.extend(storey(3.0));
    let a = Assembly::new(&scene(&list));
    let mut last = 0.0;
    for t in 0..=500 {
        let stands = a.stands(at(t as f64 / 500.0));
        let heights: Vec<f64> = stands.iter().filter_map(|s| if let Stand::UpTo(h) = s { Some(*h) } else { None }).collect();
        assert!(heights.windows(2).all(|w| w[0] == w[1]), "{heights:?}");
        if let Some(h) = heights.first() {
            assert!(*h >= last);
            last = *h;
        }
    }
}

#[test]
fn a_terrace_on_a_flat_roof_waits_for_it() {
    use Category3d as C;
    let mut list = storey(0.0);
    list.pop();
    list.push((C::Roof, v(-0.2, -0.2, 2.7), v(6.2, 4.2, 3.0)));
    // A parapet and a bench on it.
    list.push((C::Wall, v(-0.2, -0.2, 3.0), v(6.2, 0.0, 4.0)));
    list.push((C::Furniture, v(3.0, 2.0, 3.0), v(4.5, 2.5, 3.5)));
    let a = Assembly::new(&scene(&list));
    let n = a.len();
    let (roof, wall, bench) = (span(&a, n - 3), span(&a, n - 2), span(&a, n - 1));
    assert!(a.storeys() == 2 && roof.0 >= span(&a, 1).1 && wall.0 >= roof.1 && bench.0 >= roof.1, "{roof:?} {wall:?} {bench:?}");
}

/// A box with all of its sides.
fn solid(lo: Vec3, hi: Vec3) -> ([[f32; 3]; 8], [u32; 36]) {
    let at = |i: usize| [[lo.x, hi.x][i & 1] as f32, [lo.y, hi.y][i >> 1 & 1] as f32, [lo.z, hi.z][i >> 2 & 1] as f32];
    let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let of: Vec<u32> = quads.iter().flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d]).collect();
    (std::array::from_fn(at), std::array::from_fn(|i| of[i]))
}

/// One object of several boxes.
fn made_of(list: &[(Vec3, Vec3)]) -> SceneMesh {
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    for (lo, hi) in list {
        let (p, i) = solid(*lo, *hi);
        indices.extend(i.map(|k| k + positions.len() as u32));
        positions.extend(p);
    }
    let parts = vec![MeshPart { count: indices.len() as u32, ..MeshPart::default() }];
    SceneMesh { positions: positions.into(), indices: indices.into(), parts, ..SceneMesh::default() }
}

#[test]
fn a_roof_on_posts_comes_down_over_what_stands_under_it() {
    use Category3d as C;
    let posts = [(8.0, 0.0), (10.9, 0.0), (8.0, 4.9), (10.9, 4.9)].map(|(x, y)| (v(x, y, 0.0), v(x + 0.1, y + 0.1, 2.4)));
    let mut carport = posts.to_vec();
    carport.push((v(7.9, -0.1, 2.4), v(11.1, 5.1, 2.5)));
    let mut list = storey(0.0);
    let n = list.len();
    list.push((C::Structure, v(7.9, -0.1, 0.0), v(11.1, 5.1, 2.5)));
    list.push((C::Vehicle, v(8.5, 0.5, 0.0), v(10.3, 4.5, 1.4)));
    list.push((C::Lighting, v(9.4, 2.4, 2.2), v(9.6, 2.6, 2.4)));
    let mut s = scene(&list);
    s.meshes[n] = Arc::new(made_of(&carport));
    let a = Assembly::new(&s);
    let (cover, car, lamp) = (span(&a, n), span(&a, n + 1), span(&a, n + 2));
    assert_eq!((a.storeys(), lamp), (1, cover), "what hangs from it comes with it");
    assert!((0..1000).all(|t| !matches!(a.stand(n, at(t as f64 / 1000.0)), Stand::UpTo(_))), "it is not cut");
    // While the car is still on its way, the roof is higher than that begins.
    for t in car.0..=car.1 {
        let up = match a.stand(n, at(t as f64 / 1000.0)) {
            Stand::Gone => f64::INFINITY,
            Stand::At(m) => m.m[2][3],
            _ => 0.0,
        };
        assert!(up > 2.0, "{t} {up}");
    }
    // The same with walls instead of posts is a house, that rises.
    let walls = [(v(7.9, -0.1, 0.0), v(11.1, 0.1, 2.4)), (v(7.9, 4.9, 0.0), v(11.1, 5.1, 2.4)), (v(7.9, 0.1, 0.0), v(8.1, 4.9, 2.4)), carport[4]];
    s.meshes[n] = Arc::new(made_of(&walls));
    let a = Assembly::new(&s);
    assert!((0..1000).any(|t| matches!(a.stand(n, at(t as f64 / 1000.0)), Stand::UpTo(_))));
}

#[test]
fn plates_and_roofs_are_whole_as_soon_as_they_can_be_seen() {
    use Category3d as C;
    let mut list = storey(0.0);
    list.push((C::Roof, v(-0.5, -0.5, 2.8), v(6.5, 4.5, 4.5)));
    let a = Assembly::new(&scene(&list));
    for (i, foot) in [(9, 2.7), (10, 2.8)] {
        for t in 0..1000 {
            let Stand::At(m) = a.stand(i, at(f64::from(t) / 1000.0)) else { continue };
            let (size, z) = (m.m[0][0], m.apply(v(3.0, 2.0, foot)).z);
            assert!(size > 0.999 || z > foot + 7.0, "{i} {t}: {size} at {z}");
        }
    }
}

#[test]
fn any_model_can_be_built() {
    use Category3d as C;
    assert!(Assembly::new(&Scene::default()).is_empty());
    // A model without a building; the ground, and a pool in it, stay.
    let s = scene(&[
        (C::Generic, v(0.0, 0.0, 0.0), v(1.0, 1.0, 3.0)),
        (C::Generic, v(4.0, 0.0, 0.0), v(4.3, 0.3, 0.2)),
        (C::Site, v(-20.0, -20.0, -0.1), v(20.0, 20.0, 0.0)),
        (C::Fixture, v(6.0, 0.0, -1.5), v(9.0, 4.0, 0.05)),
    ]);
    let a = Assembly::new(&s);
    let half = a.stands(at(0.1));
    assert!(matches!(half[0], Stand::UpTo(_)) && half[2] == Stand::There && half[3] == Stand::There, "{half:?}");
    // Numbers that are none.
    for t in [f64::NAN, f64::INFINITY, 7.0] {
        assert!(a.stands(at(t)).iter().all(|s| *s == Stand::There));
    }
    assert_eq!(a.stand(99, at(0.5)), Stand::There);
    let mut broken = s;
    broken.nodes[0].transform.m[0][3] = f64::NAN;
    broken.nodes[1].mesh = 99;
    let a = Assembly::new(&broken);
    for t in 0..20 {
        for s in a.stands(at(t as f64 / 19.0)) {
            assert!(!matches!(s, Stand::At(m) if !m.m.iter().flatten().all(|v| v.is_finite())));
        }
    }
}
