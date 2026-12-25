use bidcad_doc::{Opening3d, Space};

use super::*;
use crate::{BuildOptions, Cache, build_with};

/// Two walls with a door each, one opened so far, and a table.
fn drawing(open: f64) -> Drawing {
    let mut d = Drawing::new_metric();
    d.header.set_i64("INSUNITS", 6);
    let mut put = |category, shape, y: f64| {
        let mut m = Model3d::new("", category, shape);
        m.placement.m = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        d.add(&Space::Model, Default::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    };
    for (y, open) in [(0.0, open), (3.0, 0.0)] {
        let door = Opening3d { kind: OpeningKind::Door, offset: 1.0, width: 0.9, height: 2.1, open, ..Opening3d::default() };
        let path = [Vec2::ZERO, Vec2::new(4.0, 0.0)].map(PolyVertex::new).to_vec();
        let wall = Shape3d::Wall { path, closed: false, thickness: 0.2, height: 2.7, side: WallSide::Center, openings: vec![door] };
        put(Category3d::Wall, wall, y);
    }
    put(Category3d::Furniture, Shape3d::Box { size: Vec3::new(1.0, 0.5, 0.7) }, 1.5);
    d
}

#[test]
fn a_door_that_was_opened_changes_its_wall_alone_and_all_else_is_kept() {
    let (mut cache, o) = (Cache::default(), BuildOptions::default());
    let (shut, open) = (drawing(0.0), drawing(1.0));
    let (before, after) = (build_with(&shut, &o, Some(&mut cache)), build_with(&open, &o, Some(&mut cache)));
    let was = Solids::new(&shut, &before, None);
    let (now, new) = (was.again(&before, &open, &after), Solids::new(&open, &after, None));
    assert_eq!((now.bodies.len(), now.doors.clone()), (new.bodies.len(), new.doors.clone()));
    let kept: Vec<bool> = now.bodies.iter().map(|b| was.bodies.iter().any(|a| Arc::ptr_eq(&a.bvh, &b.bvh))).collect();
    assert_eq!(kept, now.bodies.iter().map(|b| now.names[b.node].1 != now.doors[0].wall).collect::<Vec<_>>());
    // The leaf stands in the room now, and nothing else is seen elsewhere than before.
    let mut other = 0;
    for i in 0..2000 {
        let a = f64::from(i) * 2.399_963;
        let (from, dir) = (Vec3::new(1.0 + a.sin(), 1.4 + a.cos() * 0.4, 0.3 + f64::from(i % 20) * 0.1), Vec3::new(a.cos(), a.sin(), 0.05));
        let look = |s: &Solids| s.sight(from, dir.normalized(), 50.0);
        assert_eq!(look(&now), look(&new));
        assert_eq!(now.between(from, from + dir * 3.0), new.between(from, from + dir * 3.0));
        other += usize::from(look(&was) != look(&now));
    }
    assert!(other > 20, "{other}");
}
