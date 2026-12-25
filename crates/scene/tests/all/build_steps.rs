//! Scenes made one object at a time.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use bidcad_doc::*;
use bidcad_geom::{Vec3, work};
use bidcad_scene::{BuildOptions, Cache, Scene, Steps, build, build_watched};

use crate::help::*;

fn component(category: Category3d, id: &str, x: f64, y: f64) -> Model3d {
    let mut m = Model3d::new(id, category, Shape3d::Component { id: id.into(), params: BTreeMap::new() });
    m.placement = at(x, y, 0.0);
    m
}

fn wall(a: (f64, f64), b: (f64, f64)) -> Model3d {
    let openings = vec![Opening3d { kind: OpeningKind::Window, offset: 1.0, width: 1.4, height: 1.2, sill: 0.9, ..Default::default() }];
    model(Shape3d::Wall { path: line(&[a, b]), closed: false, thickness: 0.2, height: 2.8, side: WallSide::Center, openings })
}

/// Furniture and a plant come before the walls and the floor.
fn room() -> Drawing {
    let mut d = metres();
    put(&mut d, component(Category3d::Vegetation, "plant.indoor", 1.0, 1.0));
    put(&mut d, component(Category3d::Furniture, "chair.dining", 2.0, 1.0));
    put(&mut d, component(Category3d::Furniture, "bed.double", 3.0, 2.0));
    put(&mut d, component(Category3d::Furniture, "chair.dining", 2.0, 2.5));
    put(&mut d, wall((0., 0.), (6., 0.)));
    put(&mut d, wall((6., 0.), (6., 5.)));
    let mut floor = model(Shape3d::Slab { profile: profile(&[(0., 0.), (6., 0.), (6., 5.), (0., 5.)]), thickness: 0.1 });
    floor.material = "floor.oak".into();
    put(&mut d, floor);
    // Something that cannot be made.
    put(&mut d, model(Shape3d::Sphere { radius: -1.0 }));
    d
}

/// The same objects with the same materials, whatever numbers those have.
#[track_caller]
fn same(a: &Scene, b: &Scene) {
    assert_eq!((&a.nodes, a.bounds, &a.lights, &a.cameras, &a.ground_openings), (&b.nodes, b.bounds, &b.lights, &b.cameras, &b.ground_openings));
    assert_eq!(a.problems, b.problems);
    assert_eq!(a.meshes.len(), b.meshes.len());
    for (x, y) in a.meshes.iter().zip(&b.meshes) {
        assert_eq!((&x.positions, &x.normals, &x.uvs, &x.indices, &x.edges), (&y.positions, &y.normals, &y.uvs, &y.indices, &y.edges));
        assert_eq!(x.parts.len(), y.parts.len());
        for (p, q) in x.parts.iter().zip(&y.parts) {
            assert_eq!((&p.name, p.start, p.count), (&q.name, q.start, q.count));
            assert_eq!(a.materials[p.material as usize], b.materials[q.material as usize]);
        }
    }
}

/// As far as the browser sees it: [`build`] when nothing waits any more.
fn run(d: &Drawing, cache: &mut Cache) -> (Vec<Scene>, usize) {
    let size = |_: Vec3, r: f64| r;
    let (mut s, first) = Steps::new(Arc::new(d.clone()), BuildOptions::default(), cache, &size);
    let mut scenes = vec![first];
    while s.step(cache) {
        // An object that is half made is not in the scene.
        let (scene, before) = (s.scene(cache, &size), scenes.len());
        if s.progress().0 == before {
            scenes.push(scene);
        } else {
            assert_eq!(scene.nodes, scenes[before - 1].nodes);
        }
    }
    assert!(!s.building_waits());
    (scenes, s.progress().0)
}

#[test]
fn steps_end_in_the_same_scene() {
    let d = room();
    let mut cache = Cache::default();
    let (scenes, made) = run(&d, &mut cache);
    // Two chairs are one definition.
    assert_eq!(made, 7);
    let whole = build(&d, &BuildOptions::default());
    let last = scenes.last().unwrap();
    same(last, &whole);
    check(last);
    // A second time everything is there at once.
    let (again, made) = run(&d, &mut cache);
    assert_eq!((again.len(), made), (1, 0));
    assert_eq!(again[0], *last);
    // A finished mesh stays itself from scene to scene.
    for (a, b) in scenes.iter().zip(scenes.iter().skip(1)) {
        for m in a.meshes.iter().filter(|m| !m.parts.is_empty()) {
            assert!(b.meshes.iter().any(|n| Arc::ptr_eq(m, n)));
        }
    }
}

#[test]
fn a_scene_somebody_waits_for_is_the_same_and_can_be_stopped() {
    let d = Arc::new(room());
    let made = |cache: &mut Cache, most: usize| {
        let told = Rc::new(RefCell::new(Vec::new()));
        let to = Rc::clone(&told);
        let tell = move |share: f64| {
            to.borrow_mut().push(share);
            to.borrow().len() >= most
        };
        let scene = work::watched(Rc::new(tell), || work::within(true, || build_watched(&d, &BuildOptions::default(), cache)));
        (scene, told.take())
    };
    let mut cache = Cache::default();
    let (scene, told) = made(&mut cache, 5);
    assert!(scene.is_none() && told.len() == 5);
    let kept = cache.len();
    assert!(kept > 0, "what was made is not lost");
    let (scene, told) = made(&mut cache, usize::MAX);
    same(&scene.unwrap(), &build(&d, &BuildOptions::default()));
    assert!(told.windows(2).all(|w| w[0] <= w[1]) && told.last() == Some(&1.0) && cache.len() > kept, "{told:?}");
    // Nobody waits.
    same(&build_watched(&d, &BuildOptions::default(), &mut Cache::default()).unwrap(), &build(&d, &BuildOptions::default()));
}

#[test]
fn steps_begin_with_the_building() {
    let (scenes, _) = run(&room(), &mut Cache::default());
    let real = |s: &Scene, c: &str| s.nodes.iter().any(|n| n.name == c && !s.meshes[n.mesh as usize].parts.is_empty());
    let shown = |s: &Scene, c: &str| s.nodes.iter().any(|n| n.name == c);
    // Boxes stand for furniture, nothing for a plant.
    let first = &scenes[0];
    assert!(shown(first, "chair.dining") && shown(first, "bed.double") && !shown(first, "plant.indoor") && !real(first, "bed.double"));
    let walls = |s: &Scene| s.nodes.iter().filter(|n| n.name == "Thing").count();
    assert_eq!((walls(first), walls(&scenes[3])), (0, 3), "walls and floor before all others");
    assert!(!real(&scenes[3], "bed.double"));
    // Then what is largest, and the plant last.
    assert!(real(&scenes[4], "bed.double") && !real(&scenes[4], "chair.dining"));
    let n = scenes.len();
    assert!(!shown(&scenes[n - 2], "plant.indoor") && shown(&scenes[n - 1], "plant.indoor"));
    // The camera, the ground and the sun hardly move meanwhile.
    let (a, b) = (scenes[3].bounds.unwrap(), scenes[n - 1].bounds.unwrap());
    assert!((a.0 - b.0).len() < 0.5 && (a.1 - b.1).len() < 0.5, "{a:?} {b:?}");
}

/// Boxes have about the size and the place of what they stand for (a lamp may stand on it).
#[test]
fn steps_boxes_fit_their_objects() {
    use Category3d::{Appliance, Fixture, Furniture, Vehicle};
    let mut bad = Vec::new();
    for c in bidcad_scene::components::catalogue() {
        if !matches!(c.category, Appliance | Fixture | Furniture | Vehicle) {
            continue;
        }
        let mut d = metres();
        put(&mut d, component(c.category, c.id, 0.0, 0.0));
        let (scenes, _) = run(&d, &mut Cache::default());
        let (Some(a), Some(b)) = (scenes[0].bounds, scenes[scenes.len() - 1].bounds) else { continue };
        let off = (a.0 - b.0).len().max((a.1 - b.1).xy().len());
        if off > 0.2 * (b.1 - b.0).len().max(0.5) || a.1.z > b.1.z + 0.1 {
            bad.push(format!("{}: {a:?} for {b:?}", c.id));
        }
        let Some(m) = scenes[0].meshes.first() else { continue };
        // Its sides look outwards.
        let s = a.1 - a.0;
        assert!((solid(m).volume() - s.x * s.y * s.z).abs() < 1e-3);
        assert_eq!(m.edges.len(), 12);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn steps_keep_what_an_edit_does_not_change() {
    let mut d = room();
    let mut cache = Cache::default();
    let (before, _) = run(&d, &mut cache);
    let chair = d.model.iter().nth(1).unwrap().handle;
    let resize = |d: &mut Drawing, handle, w: f64| {
        d.modify_entity(handle, |e| {
            if let EntityKind::Model3d(m) = &mut e.kind {
                m.placement = at(4.0, 1.0, 0.0);
                if w > 0.0 {
                    m.shape = Shape3d::Component { id: "chair.dining".into(), params: BTreeMap::from([("w".into(), w)]) };
                }
            }
        })
        .unwrap();
    };
    resize(&mut d, chair, 0.0);
    let (moved, made) = run(&d, &mut cache);
    assert_eq!((moved.len(), made), (1, 0), "moving evaluates nothing");
    assert_eq!(moved[0].nodes[1].transform.m[0][3], 4.0);
    assert_eq!(moved[0].materials, before.last().unwrap().materials);
    resize(&mut d, chair, 0.6);
    let (sized, made) = run(&d, &mut cache);
    assert_eq!(made, 1);
    same(sized.last().unwrap(), &build(&d, &BuildOptions::default()));
    // What nobody uses is forgotten in the end.
    for _ in 0..6 {
        run(&metres(), &mut cache);
    }
    assert!(cache.is_empty());
}
