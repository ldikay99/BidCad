//! Furniture that opens, as it stands in a scene: its parts never run into each other, and what the
//! view opens alone is as if the drawing had it so.

use std::collections::BTreeMap;

use bidcad_doc::*;
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::components::catalogue;
use bidcad_scene::moving::{ByHand, Slab, allowed};
use bidcad_scene::{BuildOptions, Scene, build};

use crate::help::*;

fn furniture(id: &str, params: &[(&str, f64)]) -> (Drawing, Handle) {
    let mut d = Drawing::default();
    let params = params.iter().map(|(n, v)| ((*n).to_string(), *v)).collect();
    let shape = Shape3d::Component { id: id.into(), params };
    let m = Model3d { shape, ..Default::default() };
    let h = d.add(&Space::Model, Default::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    (d, h)
}

fn scene(d: &Drawing, options: &BuildOptions) -> Scene {
    let s = build(d, options);
    check(&s);
    s
}

#[test]
fn furniture_opens_without_running_into_itself() {
    let mut wrong = Vec::new();
    for c in catalogue().iter().filter(|c| c.opens()) {
        let s = scene(&furniture(c.id, &[]).0, &BuildOptions::default());
        let m = &s.meshes[s.nodes[0].mesh as usize];
        let slabs: Vec<_> = m.pieces.iter().filter_map(|p| Slab::of(m, p).map(|s| (p.steps[0].mover, s))).collect();
        assert!(!slabs.is_empty() || m.movers.iter().all(|m| m.kind.is_switch()), "{}", c.id);
        let mut looks = vec![0.0, 0.25, 0.5, 0.75, 1.0].into_iter().map(|v| vec![v; m.movers.len()]).collect::<Vec<_>>();
        // And each of them alone.
        looks.extend((0..m.movers.len()).map(|i| (0..m.movers.len()).map(|k| f64::from(u8::from(i == k))).collect()));
        for shares in looks {
            let shares = allowed(&m.movers, &shares);
            let all: Vec<_> = slabs.iter().map(|(of, s)| (*of, s.at(&Mat4::IDENTITY, &shares))).collect();
            for (i, (a, p)) in all.iter().enumerate() {
                for (b, q) in all.iter().skip(i + 1).filter(|(b, _)| a != b) {
                    if p.meets(q) {
                        wrong.push(format!("{}: {} {a} and {} {b} at {shares:.2?}", c.id, m.movers[*a as usize].name, m.movers[*b as usize].name));
                    }
                }
            }
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{} times:\n{}", wrong.len(), wrong.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn what_is_opened_in_the_view_is_as_if_it_were_drawn() {
    for (id, name) in [("wardrobe", "open"), ("cabinet.base", "open"), ("refrigerator", "open"), ("lamp.floor", "on"), ("tv.unit", "on")] {
        for share in [0.0, 1.0] {
            let (d, h) = furniture(id, &[]);
            let n = build(&d, &BuildOptions::default()).meshes[0].movers.len();
            let wanted = {
                let s = build(&furniture(id, &[(name, share)]).0, &BuildOptions::default());
                s.meshes[0].movers.iter().map(|m| m.share).collect::<Vec<_>>()
            };
            assert_eq!(wanted.len(), n, "{id}");
            let by_hand = BTreeMap::from([(h, ByHand { shares: Some(wanted), inside: false })]);
            let (a, b) = (
                scene(&d, &BuildOptions { by_hand, ..BuildOptions::default() }),
                scene(&furniture(id, &[(name, share)]).0, &BuildOptions::default()),
            );
            assert_eq!(a.meshes[0].positions, b.meshes[0].positions, "{id} {name} {share}");
            assert_eq!(a.lights.len(), b.lights.len(), "{id}");
        }
    }
    // Shares for another number of parts, and numbers that are none, change nothing.
    let (d, h) = furniture("wardrobe", &[]);
    let usual = scene(&d, &BuildOptions::default());
    for shares in [vec![], vec![1.0; 99], vec![f64::NAN; 2]] {
        let by_hand = BTreeMap::from([(h, ByHand { shares: Some(shares), inside: false })]);
        assert_eq!(scene(&d, &BuildOptions { by_hand, ..BuildOptions::default() }).meshes[0].indices.len(), usual.meshes[0].indices.len());
    }
}

#[test]
fn a_closet_that_closes_keeps_its_inside_until_it_is_closed() {
    let (d, h) = furniture("wardrobe", &[]);
    let of = |inside: bool, open: Option<f64>| {
        let n = build(&d, &BuildOptions::default()).meshes[0].movers.len();
        let by_hand = BTreeMap::from([(h, ByHand { shares: open.map(|v| vec![v; n]), inside })]);
        scene(&d, &BuildOptions { by_hand, ..BuildOptions::default() }).meshes[0].indices.len()
    };
    assert!(of(true, None) > of(false, None), "shelves behind closed doors");
    assert_eq!(of(true, Some(1.0)), of(false, Some(1.0)));
}

#[test]
fn cupboards_in_blocks_open_where_the_block_stands() {
    let (mut d, h) = furniture("cabinet.base", &[("open", 1.0)]);
    let e = Entity::clone(d.entity(h).unwrap());
    let mut b = Block::new("kitchen");
    b.entities.push(e);
    d.blocks.insert("kitchen".into(), std::sync::Arc::new(b));
    let i = Insert {
        block: "kitchen".into(),
        insert: Vec3::new(4000.0, 0.0, 0.0),
        scale: Vec3::new(1.0, 1.0, 1.0),
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    };
    d.add(&Space::Model, Default::default(), EntityKind::Insert(i)).unwrap();
    let s = scene(&d, &BuildOptions::default());
    assert_eq!((s.nodes.len(), s.meshes.len()), (2, 1), "one shape, with all its parts, twice");
}
