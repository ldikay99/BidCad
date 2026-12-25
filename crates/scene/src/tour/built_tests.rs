use bidcad_doc::{EntityKind, Model3d, Shape3d, Space};

use super::*;
use crate::{BuildOptions, build};

fn put(d: &mut Drawing, category: Category3d, [x, y, z]: [f64; 3], size: [f64; 3]) {
    let mut m = Model3d::new("", category, Shape3d::Box { size: Vec3::new(size[0], size[1], size[2]) });
    m.placement.m = [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]];
    d.add(&Space::Model, Default::default(), EntityKind::Model3d(Box::new(m))).unwrap();
}

fn scene() -> Scene {
    let mut d = Drawing::new_metric();
    d.header.set_i64("INSUNITS", 6);
    put(&mut d, Category3d::Wall, [0.0, 0.0, 0.0], [6.0, 0.25, 2.7]);
    put(&mut d, Category3d::Furniture, [2.0, 1.0, 0.0], [1.6, 0.8, 0.75]);
    put(&mut d, Category3d::Roof, [0.0, 0.0, 2.7], [6.0, 4.2, 0.4]);
    build(&d, &BuildOptions::default())
}

/// Area of the triangles of a node that look up, and its highest point.
fn seen(s: &Scene, n: &Node) -> (f64, f64) {
    let m = &s.meshes[n.mesh as usize];
    let at = |i: u32| {
        let p = m.positions[i as usize];
        n.transform.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
    };
    let (mut area, mut top) = (0.0, f64::MIN);
    for t in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(at);
        area += (b - a).cross(c - a).z.max(0.0) / 2.0;
        top = top.max(a.z).max(b.z).max(c.z);
    }
    (area, top)
}

#[test]
fn a_wall_ends_where_it_is_built_to_and_is_closed_there() {
    let whole = scene();
    let a = Assembly::new(&whole);
    let mut cut = 0;
    for t in 1..100 {
        let stage = Stage { plan: 0.0, build: f64::from(t) / 100.0 };
        let Stand::UpTo(h) = a.stand(0, stage) else { continue };
        let mut s = whole.clone();
        a.apply(&mut s, stage);
        let walls: Vec<&Node> = s.nodes.iter().filter(|n| n.category == Category3d::Wall).collect();
        let (lid, wall) = (seen(&s, walls[0]), seen(&s, walls[1]));
        assert_eq!(walls.len(), 2);
        assert!((lid.0 - 1.5).abs() < 1e-3 && (lid.1 - h).abs() < 1e-5, "{lid:?} {h}");
        assert!(wall.0 < 1e-6 && (wall.1 - h).abs() < 1e-5, "{wall:?} {h}");
        assert!(s.nodes.iter().all(|n| s.meshes[n.mesh as usize].parts.iter().all(|p| (p.material as usize) < s.materials.len())));
        cut += 1;
    }
    assert!(cut > 5);
}

#[test]
fn the_first_and_the_last_stage() {
    let whole = scene();
    let a = Assembly::new(&whole);
    let (mut none, mut all) = (whole.clone(), whole.clone());
    a.apply(&mut none, Stage { plan: 1.0, build: 0.0 });
    a.apply(&mut all, Stage::BUILT);
    assert!(none.nodes.is_empty() && all == whole);
}
