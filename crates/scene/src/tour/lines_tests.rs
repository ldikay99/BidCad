use bidcad_doc::{Model3d, Shape3d, Space};
use bidcad_geom::Vec3;

use super::*;
use crate::tour::{Assembly, Stage, Stand};
use crate::{BuildOptions, build};

/// A drawing in metres with boxes on the ground.
fn boxes_of(list: &[(Category3d, [f64; 3], [f64; 3])]) -> Drawing {
    let mut d = Drawing::new_metric();
    d.header.set_i64("INSUNITS", 6);
    for (category, [x, y, z], size) in list {
        let shape = Shape3d::Box { size: Vec3::new(size[0], size[1], size[2]) };
        let mut m = Model3d::new("", *category, shape);
        m.placement.m = [[1.0, 0.0, 0.0, *x], [0.0, 1.0, 0.0, *y], [0.0, 0.0, 1.0, *z], [0.0, 0.0, 0.0, 1.0]];
        d.add(&Space::Model, Default::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    }
    d
}

fn house() -> Drawing {
    use Category3d as C;
    boxes_of(&[
        (C::Wall, [0.0, 0.0, 0.0], [6.0, 0.2, 2.7]),
        (C::Wall, [0.0, 4.0, 0.0], [6.0, 0.2, 2.7]),
        (C::Furniture, [2.0, 1.0, 0.0], [1.6, 0.8, 0.75]),
        (C::Roof, [0.0, 0.0, 2.7], [6.0, 4.2, 0.4]),
    ])
}

#[test]
fn the_plan_is_drawn_before_the_model_and_fades_as_it_comes() {
    let d = house();
    let mut s = build(&d, &BuildOptions::default());
    let own = s.nodes.len();
    let n = draw_plan(&d, &mut s);
    // Four sides each, and none of the roof.
    assert_eq!((n, s.nodes.len()), (12, own + 12));
    assert!(s.nodes.iter().skip(own).all(|n| n.category != Category3d::Roof && is_line(&s, n)));
    let a = Assembly::new(&s);
    assert_eq!(a.storeys(), 1, "lines are no storey");
    let shown = |plan: f64, build: f64| (own..own + n).filter(|i| a.stand(*i, Stage { plan, build }) != Stand::Gone).count();
    assert_eq!((shown(0.0, 0.0), shown(1.0, 0.0), shown(1.0, 1.0), shown(0.0, 0.5)), (0, 12, 0, 0));
    assert!((1..12).contains(&shown(0.1, 0.0)) && (1..12).contains(&shown(0.4, 0.0)));
    assert!((0..own).all(|i| a.stand(i, Stage { plan: 1.0, build: 0.0 }) == Stand::Gone));
    // The model without lines is built in the same order.
    let bare = Assembly::new(&build(&d, &BuildOptions::default()));
    for t in 0..=50 {
        let stage = Stage { plan: 1.0, build: t as f64 / 50.0 };
        assert!((0..own).all(|i| a.stand(i, stage) == bare.stand(i, stage)));
    }
}

#[test]
fn a_plan_of_one_outline_begins_at_once_too() {
    let d = boxes_of(&[(Category3d::Generic, [0.0, 5.0, 0.0], [2.0, 2.0, 5.0])]);
    let mut s = build(&d, &BuildOptions::default());
    assert_eq!(draw_plan(&d, &mut s), 4);
    let a = Assembly::new(&s);
    let shown = |plan: f64| (1..5).filter(|i| a.stand(*i, Stage { plan, build: 0.0 }) != Stand::Gone).count();
    assert_eq!((shown(0.0), shown(1.0)), (0, 4));
    assert!(shown(0.1) >= 1, "{}", shown(0.1));
}

#[test]
fn a_line_is_drawn_from_its_beginning_on() {
    let d = house();
    let mut s = build(&d, &BuildOptions::default());
    let own = s.nodes.len();
    let n = draw_plan(&d, &mut s);
    let a = Assembly::new(&s);
    let mut on_the_way = 0;
    for i in own..own + n {
        let node = &s.nodes[i];
        let (from, to) = (node.transform.apply(Vec3::ZERO), node.transform.apply(Vec3::new(1.0, 0.0, 0.0)));
        let mut last = 0.0;
        for t in 0..=200 {
            let Stand::At(m) = a.stand(i, Stage { plan: t as f64 / 200.0, build: 0.0 }) else { continue };
            let (p, q) = (m.apply(from), m.apply(to));
            let long = (q - p).len();
            assert!((p - from).len() < 1e-9 && long >= last && long <= (to - from).len() + 1e-9);
            assert!(((q - from).normalized() - (to - from).normalized()).len() < 1e-6);
            (last, on_the_way) = (long, on_the_way + 1);
        }
    }
    assert!(on_the_way > n);
}

#[test]
fn many_points_become_few_pieces_that_keep_the_shape() {
    let straight = (0..=1000).map(|i| Vec2::new(f64::from(i) * 0.01, 0.0));
    assert_eq!(simple(straight).len(), 2);
    let round: Vec<Vec2> = (0..=3600).map(|i| Vec2::from_angle(f64::from(i).to_radians() / 10.0) * 10.0).collect();
    let few = simple(round.iter().copied());
    assert!(few.len() < 1000 && few.first() == round.first() && few.last() == round.last());
    let off = few.windows(2).map(|w| 10.0 - ((w[0] + w[1]) * 0.5).len()).fold(0.0, f64::max);
    assert!(off < 0.01, "{off}");
}

#[test]
fn a_drawing_without_a_plan_has_no_lines() {
    let d = boxes_of(&[]);
    let mut s = build(&d, &BuildOptions::default());
    assert_eq!((draw_plan(&d, &mut s), s.nodes.len(), s.meshes.len()), (0, 0, 0));
}
