//! Units, sharing, blocks, layers, colours, materials, lights and the cache.

use std::sync::Arc;

use bidcad_color::Color;
use bidcad_doc::*;
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_scene::{BuildOptions, Cache, Scene, build, build_with};

use crate::help::*;

fn cube(s: f64) -> Shape3d {
    Shape3d::Box { size: Vec3::new(s, s, s) }
}

fn all(d: &Drawing) -> Scene {
    let s = build(d, &BuildOptions::default());
    check(&s);
    s
}

fn block(d: &mut Drawing, name: &str, items: Vec<(Common, EntityKind)>) {
    let mut b = Block::new(name);
    for (common, kind) in items {
        let handle = d.new_handle();
        b.entities.push(Entity { handle, common, kind });
    }
    d.blocks.insert(name.into(), Arc::new(b));
}

fn insert(name: &str, x: f64, y: f64, scale: Vec3, rotation: f64) -> EntityKind {
    EntityKind::Insert(Insert {
        block: name.into(),
        insert: Vec3::new(x, y, 0.0),
        scale,
        rotation,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    })
}

const ONE: Vec3 = Vec3::new(1.0, 1.0, 1.0);

#[test]
fn units_and_far_coordinates() {
    for (unit, metre) in [(4, 1000.0), (1, 1.0 / 0.0254), (6, 1.0)] {
        let mut d = metres();
        d.header.set_i64("INSUNITS", unit);
        let mut m = model(cube(metre));
        m.placement = at(5.0e5 * metre, 4.0e6 * metre, 0.0);
        put(&mut d, m);
        // The same object given in world coordinates.
        let (x, y) = (5.0e5 * metre, 4.0e6 * metre);
        let p = profile(&[(x, y), (x + metre, y), (x + metre, y + metre), (x, y + metre)]);
        put(&mut d, model(Shape3d::Extrude { profile: p, height: metre, taper: 0.0 }));
        let s = all(&d);
        for n in &s.nodes {
            let m = solid(&s.meshes[n.mesh as usize]);
            assert!((m.volume() - 1.0).abs() < 1e-5, "{}", m.volume());
            assert!(m.points.iter().all(|p| p.len() < 3.0), "coordinates stay small");
        }
        let (lo, hi) = s.bounds.unwrap();
        assert!((lo.x - 5.0e5).abs() < 1e-6 && (hi.y - 4.0e6 - 1.0).abs() < 1e-6);
    }
}

#[test]
fn equal_definitions_share_a_mesh_and_mirrored_ones_stay_outward() {
    let mut d = metres();
    for i in 0..6 {
        let mut m = model(Shape3d::Wedge { size: Vec3::new(1.0, 2.0, 3.0) });
        let (s, c) = f64::from(i).sin_cos();
        let f = if i % 2 == 0 { 1.0 } else { -1.0 };
        m.placement = Mat4 { m: [[c * f, -s, 0.0, 9.0], [s * f, c, 0.0, 7.0], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]] };
        put(&mut d, m);
    }
    let s = build(&d, &BuildOptions::default());
    assert!((check(&s) - 18.0).abs() < 1e-4, "volumes add up, so none is inside out");
    assert_eq!((s.nodes.len(), s.meshes.len()), (6, 2));
}

/// People of any height, mirrored or not, are one figure: evaluated once, one mesh, each standing where and as
/// large as it is.
#[test]
fn people_of_every_height_share_a_mesh() {
    let mut d = metres();
    d.header.set_i64("INSUNITS", 4);
    let person = |h: f64, mirror: f64| Shape3d::Component {
        id: "person.walking".into(),
        params: [("h", h), ("w", 500.0), ("mirror", mirror), ("hair", 1.0)].map(|(n, v)| (n.to_string(), v)).into(),
    };
    for (i, (h, mirror)) in [(1580.0, 0.0), (1700.0, 0.0), (1860.0, 1.0), (1700.0, 1.0)].into_iter().enumerate() {
        let mut m = model(person(h, mirror));
        let (s, c) = (i as f64).sin_cos();
        m.placement = Mat4 { m: [[c, -s, 0.0, 3000.0 * i as f64], [s, c, 0.0, 700.0], [0.0, 0.0, 1.0, 150.0], [0.0, 0.0, 0.0, 1.0]] };
        put(&mut d, m);
    }
    let s = build(&d, &BuildOptions::default());
    assert_eq!((s.nodes.len(), s.meshes.len(), s.problems.len()), (4, 1, 0));
    for n in &s.nodes {
        let Some(EntityKind::Model3d(m)) = d.model.get(n.handle).map(|e| &e.kind) else { panic!("no object") };
        let own = bidcad_scene::evaluate(&d, m).unwrap();
        let bounds = |points: &mut dyn Iterator<Item = Vec3>| {
            points.fold([[f64::MAX, f64::MIN]; 3], |b, p| {
                let p = [p.x, p.y, p.z];
                std::array::from_fn(|a| [b[a][0].min(p[a]), b[a][1].max(p[a])])
            })
        };
        let at = |m: &Mat4, p: &[f32; 3], k: f64| m.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))) * k;
        let whole = bounds(&mut own.points.iter().map(|p| at(&m.placement, p, 0.001)));
        let shown = bounds(&mut s.meshes[n.mesh as usize].positions.iter().map(|p| at(&n.transform, p, 1.0)));
        for (a, b) in whole.iter().flatten().zip(shown.iter().flatten()) {
            assert!((a - b).abs() < 1e-4, "{whole:?} is shown as {shown:?}");
        }
    }
}

#[test]
fn blocks_nested_arrayed_mirrored_and_stretched() {
    let mut d = metres();
    block(&mut d, "PART", vec![(Common::default(), EntityKind::Model3d(Box::new(model(cube(1.0)))))]);
    block(
        &mut d,
        "PAIR",
        vec![(Common::default(), insert("PART", 0.0, 0.0, ONE, 0.0)), (Common::default(), insert("part", 3.0, 0.0, Vec3::new(-1.0, 1.0, 1.0), 0.3))],
    );
    let mut grid = insert("PAIR", 10.0, 0.0, Vec3::new(2.0, 2.0, 2.0), 0.5);
    if let EntityKind::Insert(i) = &mut grid {
        (i.cols, i.rows, i.col_spacing, i.row_spacing) = (3, 2, 20.0, 30.0);
    }
    let h = d.add(&Space::Model, Common::default(), grid).unwrap();
    let s = build(&d, &BuildOptions::default());
    assert!((check(&s) - 12.0 * 8.0).abs() < 1e-3);
    assert_eq!((s.nodes.len(), s.meshes.len()), (12, 2));
    assert!(s.nodes.iter().all(|n| n.handle == h), "contents answer to the block reference");
    let mut d2 = d.clone();
    d2.add(&Space::Model, Common::default(), insert("PART", 0.0, 0.0, Vec3::new(3.0, 1.0, 0.5), 0.7)).unwrap();
    assert!((check(&build(&d2, &BuildOptions::default())) - 96.0 - 1.5).abs() < 1e-3);
}

#[test]
fn a_block_that_contains_itself_ends() {
    let mut d = metres();
    let thing = EntityKind::Model3d(Box::new(model(cube(1.0))));
    block(
        &mut d,
        "A",
        vec![(Common::default(), insert("A", 2.0, 0.0, ONE, 0.0)), (Common::default(), insert("A", 0.0, 2.0, ONE, 0.0)), (Common::default(), thing)],
    );
    d.add(&Space::Model, Common::default(), insert("A", 0.0, 0.0, ONE, 0.0)).unwrap();
    let s = build(&d, &BuildOptions::default());
    assert!(!s.nodes.is_empty() && !s.problems.is_empty());
}

#[test]
fn missing_references_draw_nothing() {
    let mut d = metres();
    block(&mut d, "X", vec![(Common::default(), EntityKind::Model3d(Box::new(model(cube(1.0)))))]);
    let mut x = (**d.block("X").unwrap()).clone();
    x.xref_path = Some("x.dxf".into());
    x.xref_status = XrefStatus::NotFound;
    d.blocks.insert("X".into(), Arc::new(x));
    d.add(&Space::Model, Common::default(), insert("X", 0.0, 0.0, ONE, 0.0)).unwrap();
    d.add(&Space::Model, Common::default(), insert("NOWHERE", 0.0, 0.0, ONE, 0.0)).unwrap();
    let s = all(&d);
    assert!(s.nodes.is_empty() && s.problems.is_empty() && s.bounds.is_none());
}

#[test]
fn layers_and_colours() {
    let mut d = metres();
    for (n, color) in [("RED", 1), ("BLUE", 5), ("OFF", 3), ("COLD", 4)] {
        d.ensure_layer(n);
        d.layer_mut(n).unwrap().color = Color::Index(color);
    }
    d.layer_mut("OFF").unwrap().on = false;
    d.layer_mut("COLD").unwrap().frozen = true;
    let on = |layer: &str, color: Color| Common { layer: layer.into(), color, ..Common::default() };
    let thing = || EntityKind::Model3d(Box::new(model(cube(1.0))));
    block(
        &mut d,
        "B",
        vec![
            (on("0", Color::ByLayer), thing()),
            (on("BLUE", Color::ByLayer), thing()),
            (on("BLUE", Color::ByBlock), thing()),
            (on("OFF", Color::ByLayer), thing()),
        ],
    );
    for l in ["OFF", "COLD"] {
        d.add(&Space::Model, on(l, Color::ByLayer), thing()).unwrap();
        d.add(&Space::Model, on(l, Color::ByLayer), insert("B", 0.0, 0.0, ONE, 0.0)).unwrap();
    }
    let s = all(&d);
    assert_eq!(s.nodes.len(), 2, "a layer that is off hides only what is on it");
    d.add(&Space::Model, on("RED", Color::ByLayer), insert("B", 0.0, 0.0, ONE, 0.0)).unwrap();
    let s = all(&d);
    let shown: Vec<(String, String)> =
        s.nodes[2..].iter().map(|n| (n.layer.clone(), s.materials[s.meshes[n.mesh as usize].parts[0].material as usize].name.clone())).collect();
    let want = [("RED", "Colour #ff0000"), ("BLUE", "Colour #0000ff"), ("BLUE", "Colour #ff0000")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    assert_eq!(shown, want);
}

#[test]
fn materials_by_name_part_and_colour() {
    let mut d = metres();
    d.materials3d.push(Material3d { name: "Mine".into(), roughness: 0.123, ..Material3d::default() });
    let mut w = model(Shape3d::Wall {
        path: line(&[(0., 0.), (4., 0.)]),
        closed: false,
        thickness: 0.2,
        height: 3.0,
        side: WallSide::Center,
        openings: vec![Opening3d { kind: OpeningKind::Window, offset: 1.0, width: 1.0, height: 1.0, sill: 1.0, ..Default::default() }],
    });
    w.material = "Mine".into();
    w.parts.insert("left".into(), "brick".into());
    w.parts.insert("glass".into(), "Nothing".into());
    let h = put(&mut d, w);
    let s = all(&d);
    let of = |p: &str| s.meshes[0].parts.iter().find(|q| q.name == p).map(|q| s.materials[q.material as usize].name.clone()).unwrap();
    assert_eq!((of("left").as_str(), of("right").as_str(), of("core").as_str()), ("brick", "Mine", "Mine"));
    assert!(of("glass").starts_with("Colour"));
    assert_eq!(s.problems.len(), 1);
    assert!(s.problems[0].0 == h && s.problems[0].1.contains("\"Nothing\""), "{:?}", s.problems);
}

/// 4 x 2 pixels, black on the left and bright on the right.
fn picture() -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, 4, 2);
    e.set_color(png::ColorType::Grayscale);
    e.write_header().unwrap().write_image_data(&[0, 80, 160, 240, 0, 80, 160, 240]).unwrap();
    out
}

#[test]
fn a_picture_fills_the_board_it_is_on() {
    let mut d = metres();
    for (name, bytes) in [("poster", picture()), ("torn", picture()[..40].to_vec())] {
        d.pictures3d.push(Picture3d { name: name.into(), file: Arc::new(PictureFile3d::new(bytes)) });
    }
    for (name, picture) in [("Poster", "poster"), ("Torn", "TORN"), ("Gone", "nowhere")] {
        let l = Layer3d { picture: picture.into(), ..Layer3d::new(LayerKind3d::Picture) };
        d.materials3d.push(Material3d { name: name.into(), layers: vec![l], ..Material3d::default() });
    }
    let mut board = |x: f64, w: f64, material: &str| {
        // The last one is a deep box.
        let deep = if x > 15.0 { 1.0 } else { 0.03 };
        let params = [("w", w), ("d", deep), ("h", 1.0), ("frame", 0.0)].map(|(k, v)| (k.to_string(), v)).into();
        let mut m = Model3d::new("board", Category3d::Decoration, Shape3d::Component { id: "picture".into(), params });
        (m.placement, m.material) = (at(x, 0.0, 0.0), material.into());
        put(&mut d, m)
    };
    for (x, w) in [(0.0, 2.0), (4.0, 2.0), (8.0, 3.0)] {
        board(x, w, "Poster");
    }
    let (torn, gone) = (board(12.0, 1.0, "Torn"), board(14.0, 1.0, "Gone"));
    board(16.0, 1.0, "Poster");
    let s = all(&d);
    let shown = |i: usize| {
        let mesh = &s.meshes[s.nodes[i].mesh as usize];
        (mesh.clone(), mesh.parts.iter().find(|p| p.name == "picture").unwrap().clone())
    };
    let layer = |i: usize| s.materials[shown(i).1.material as usize].layers[0].clone();
    for (i, w) in [(0, 2.0), (2, 3.0)] {
        let size = layer(i).size.unwrap();
        assert!((size[0] - w).abs() < 3e-3 && (size[1] - 1.0).abs() < 3e-3, "{i}: {size:?}");
    }
    assert_eq!(shown(0).1.material, shown(1).1.material, "boards of one size share it");
    assert_ne!(shown(0).1.material, shown(2).1.material);
    // Upright and not mirrored for who stands in front of it, on the +y side.
    let (mesh, part) = shown(0);
    let l = layer(0);
    let (at, size) = (l.at.unwrap(), l.size.unwrap());
    for i in &mesh.indices[part.start as usize..(part.start + part.count) as usize] {
        let i = *i as usize;
        if mesh.normals[i][1] > 0.99 {
            let ([x, _, z], [u, v]) = (mesh.positions[i], mesh.uvs[i]);
            let (along, up) = ((u - at[0]) / size[0], (v - at[1]) / size[1]);
            // Its left is where x is largest.
            assert!((along - (1.0 - x) / 2.0).abs() < 3e-3 && (up - z).abs() < 3e-3, "{x} {z}: {along} {up}");
        }
    }
    // Its narrow sides are plain: what one sees of them is another part, also of a deep box.
    for i in [0, 5] {
        let (mesh, part) = shown(i);
        let far = |name: &str, axis: usize| {
            let p = mesh.parts.iter().find(|p| p.name == name).unwrap();
            let of = &mesh.indices[p.start as usize..(p.start + p.count) as usize];
            let (lo, hi) = of.iter().map(|i| mesh.positions[*i as usize][axis]).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
            hi - lo
        };
        for axis in 0..3 {
            let gap = far("frame", axis) - far("picture", axis);
            assert!(gap > 1e-4 && gap < 4e-3, "{i}, axis {axis}: {gap}");
        }
        let frame = mesh.parts.iter().find(|p| p.name == "frame").unwrap();
        assert!(s.materials[frame.material as usize].layers.is_empty() && !s.materials[part.material as usize].layers.is_empty());
    }
    let said = |h: Handle| s.problems.iter().find(|p| p.0 == h).map(|p| p.1.as_str()).unwrap_or_default();
    assert_eq!(s.problems.len(), 2, "{:?}", s.problems);
    assert!(said(torn).contains("\"TORN\"") && said(torn).contains("damaged"), "{}", said(torn));
    assert!(said(gone).contains("no such picture"), "{}", said(gone));
    assert!(layer(3).pixels.is_none(), "it is plain");
}

#[test]
fn lights_and_cameras() {
    let mut d = metres();
    d.header.set_i64("INSUNITS", 4);
    // Shining along +X: local -Z is turned to +X.
    let mut l =
        model(Shape3d::Light { kind: LightKind::Area, power: 60.0, color: [1.0, 0.9, 0.8], size: Vec2::new(600.0, 300.0), angle: 0.0, blend: 0.0 });
    l.placement = Mat4 { m: [[0.0, 0.0, -2.0, 3000.0], [2.0, 0.0, 0.0, 0.0], [0.0, -2.0, 0.0, 2500.0], [0.0, 0.0, 0.0, 1.0]] };
    put(&mut d, l);
    put(&mut d, model(Shape3d::Camera { fov: 1.2, ortho: 0.0, exposure: 1.5 }));
    let s = all(&d);
    let l = &s.lights[0];
    assert!((l.size[0] - 1.2).abs() < 1e-9 && (l.size[1] - 0.6).abs() < 1e-9 && l.power == 60.0);
    let m = l.transform.m;
    assert!((m[0][3] - 3.0).abs() < 1e-9 && (m[2][3] - 2.5).abs() < 1e-9 && (m[0][2] + 1.0).abs() < 1e-9);
    assert_eq!((s.cameras[0].fov, s.cameras[0].exposure), (1.2, 1.5));
    assert!(s.nodes.is_empty() && s.meshes.is_empty() && s.materials.is_empty());
}

#[test]
fn two_dimensional_objects_with_thickness_and_fills() {
    let mut d = metres();
    let thick = Common { thickness: 2.0, ..Common::default() };
    let v = |x: f64, y: f64| Vec3::new(x, y, 0.0);
    let area = |d: &Drawing| {
        let s = build(d, &BuildOptions::default());
        check(&s);
        s.meshes.iter().map(|m| solid(m).area()).sum::<f64>()
    };
    let one = |c: &Common, k: EntityKind| {
        let mut d = metres();
        d.add(&Space::Model, c.clone(), k).unwrap();
        area(&d)
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.02 * b, "{a} is not {b}");
    near(one(&thick, EntityKind::Line(Line { a: v(0., 0.), b: v(3., 4.) })), 10.0);
    near(one(&thick, EntityKind::Circle(Circle { center: v(1., 1.), radius: 0.5 })), 2.0 * std::f64::consts::PI + std::f64::consts::PI * 0.5);
    let poly =
        |w: f64| LwPolyline { vertices: line(&[(0., 0.), (4., 0.), (4., 3.)]), closed: false, const_width: w, elevation: 1.0, plinegen: false };
    near(one(&thick, EntityKind::LwPolyline(poly(0.0))), 14.0);
    near(one(&Common::default(), EntityKind::LwPolyline(poly(0.2))), 1.4);
    let square = [v(0., 0.), v(2., 0.), v(0., 2.), v(2., 2.)];
    near(one(&Common::default(), EntityKind::Solid(Solid { corners: square })), 4.0);
    near(one(&thick, EntityKind::Solid(Solid { corners: square })), 24.0);
    near(
        one(
            &Common::default(),
            EntityKind::Face3d(Face3d { corners: [v(0., 0.), v(2., 0.), Vec3::new(2., 0., 2.), Vec3::new(0., 0., 2.)], hidden_edges: 0 }),
        ),
        4.0,
    );
    // Plain lines are not surfaces, and nothing is when they are not wanted.
    let l = EntityKind::Line(Line { a: v(0., 0.), b: v(3., 4.) });
    d.add(&Space::Model, Common::default(), l.clone()).unwrap();
    assert!(all(&d).nodes.is_empty());
    d.add(&Space::Model, thick, l).unwrap();
    assert_eq!(all(&d).nodes.len(), 1);
    assert!(build(&d, &BuildOptions { plan_objects: false, ..BuildOptions::default() }).nodes.is_empty());
}

/// Filled areas are surfaces, but on the plan a building was made from they are ink: the bars of a
/// scale lay as white strips above the grass. What is drawn elsewhere, or has a height, stays.
#[test]
fn the_ink_of_a_plan_is_no_surface_beside_its_building() {
    let bar = |x0: f64, z: f64| EntityKind::Solid(Solid { corners: [(0., 0.), (2., 0.), (0., 1.), (2., 1.)].map(|(x, y)| Vec3::new(x0 + x, y, z)) });
    let v = |x: f64, y: f64| Vec3::new(x, y, 0.0);
    let on = |layer: &str| Common { layer: layer.into(), ..Common::default() };
    let thick = Common { thickness: 0.1, ..Common::default() };
    for sheet in [false, true] {
        let mut d = metres();
        for l in ["PDF Black 0.18 mm", "PDF Legends", "Lawn"] {
            d.layers.push(Layer::new(l));
        }
        let house = put(&mut d, model(cube(3.0)));
        let mut add = |c: Common, k: EntityKind| d.add(&Space::Model, c, k).unwrap();
        let source = if sheet { "PDF Black 0.18 mm" } else { "0" };
        let from = |x: f64, y: f64| EntityKind::Line(Line { a: v(0., 0.), b: v(x, y) });
        let lines = [add(on(source), from(8., 0.)), add(on(source), from(0., 6.))];
        // On the plan, over its edge and beside it, with a height, a thickness, and in a block.
        let inside = add(Common::default(), bar(1.0, 0.0));
        let lawn = add(on("Lawn"), bar(7.0, 0.0));
        let beside = add(Common::default(), bar(20.0, 0.0));
        let legend = add(on("PDF Legends"), bar(30.0, 0.0));
        let raised = add(Common::default(), bar(1.0, 0.4));
        let thick = add(thick.clone(), bar(1.0, 0.0));
        let slab = put(&mut d, model(Shape3d::Box { size: Vec3::new(1.0, 1.0, 0.05) }));
        block(&mut d, "ARROW", vec![(Common::default(), bar(0.0, 0.0))]);
        let near = d.add(&Space::Model, Common::default(), insert("ARROW", 4.0, 4.0, ONE, 0.3)).unwrap();
        let far = d.add(&Space::Model, Common::default(), insert("ARROW", 40.0, 4.0, ONE, 0.3)).unwrap();
        let shown = |d: &Drawing| all(d).nodes.iter().map(|n| n.handle).collect::<Vec<_>>();
        assert_eq!(shown(&d), [house, inside, lawn, beside, legend, raised, thick, slab, near, far]);
        let made = vec![PlanMade3d { handle: house, sources: lines.to_vec(), ..PlanMade3d::default() }];
        d.scene3d.from_plan = Some(Arc::new(FromPlan3d { follow: false, runs: vec![PlanRun3d { made, ..PlanRun3d::default() }] }));
        let mut left = vec![house, lawn, beside, legend, raised, thick, slab, far];
        left.retain(|h| !sheet || *h != legend);
        assert_eq!(shown(&d), left, "from a PDF: {sheet}");
        // Without the building it is a drawing like any other.
        d.remove_entity(house);
        assert_eq!(shown(&d), [inside, lawn, beside, legend, raised, thick, slab, near, far]);
    }
}

#[test]
fn moving_one_object_keeps_the_other_meshes() {
    let mut d = metres();
    let wall = |a: (f64, f64), b: (f64, f64)| {
        model(Shape3d::Wall { path: line(&[a, b]), closed: false, thickness: 0.2, height: 3.0, side: WallSide::Center, openings: Vec::new() })
    };
    put(&mut d, wall((0., 0.), (4., 0.)));
    put(&mut d, wall((4., 0.), (4., 3.)));
    let chair = put(&mut d, model(cube(0.5)));
    let mut cache = Cache::default();
    let o = BuildOptions::default();
    let a = build_with(&d, &o, Some(&mut cache));
    assert_eq!(a, build(&d, &o), "a cache changes nothing");
    let held = cache.len();
    let mut moved = d.clone();
    moved
        .modify_entity(chair, |e| {
            if let EntityKind::Model3d(m) = &mut e.kind {
                m.placement = at(2.0, 1.0, 0.0);
            }
        })
        .unwrap();
    let b = build_with(&moved, &o, Some(&mut cache));
    assert_eq!(cache.len(), held);
    assert_eq!(b.nodes[2].transform.m[0][3], 2.0);
    for (x, y) in a.meshes.iter().zip(&b.meshes) {
        assert!(Arc::ptr_eq(x, y));
    }
    for _ in 0..6 {
        build_with(&metres(), &o, Some(&mut cache));
    }
    assert!(cache.is_empty(), "what is not used is forgotten");
}

#[test]
fn a_large_house_is_quick() {
    let mut d = metres();
    let mut n = 0;
    for room in 0..60 {
        let (x, y) = (f64::from(room % 10) * 4.0, f64::from(room / 10) * 4.0);
        for (a, b) in [((x, y), (x + 4.0, y)), ((x, y), (x, y + 4.0))] {
            let openings = vec![
                Opening3d { kind: OpeningKind::Door, offset: 0.5, width: 0.9, height: 2.1, ..Default::default() },
                Opening3d { kind: OpeningKind::Window, offset: 2.0, width: 1.4, height: 1.2, sill: 0.9, ..Default::default() },
            ];
            put(&mut d, model(Shape3d::Wall { path: line(&[a, b]), closed: false, thickness: 0.15, height: 2.8, side: WallSide::Center, openings }));
            n += 1;
        }
        for i in 0..22 {
            let mut m = model(Shape3d::Cylinder { radius: 0.2 + 0.01 * f64::from(i % 7), top_radius: 0.2, height: 0.8 });
            m.placement = at(x + 0.15 * f64::from(i), y + 1.0, 0.0);
            put(&mut d, m);
            n += 1;
        }
    }
    let mut cache = Cache::default();
    let start = std::time::Instant::now();
    let s = build_with(&d, &BuildOptions::default(), Some(&mut cache));
    let first = start.elapsed();
    let start = std::time::Instant::now();
    build_with(&d, &BuildOptions::default(), Some(&mut cache));
    let again = start.elapsed();
    let tris: usize = s.nodes.iter().map(|n| s.meshes[n.mesh as usize].indices.len() / 3).sum();
    println!("{n} objects, {} meshes, {tris} triangles: {first:?}, then {again:?}", s.meshes.len());
    assert_eq!(s.nodes.len(), n);
    assert!(s.problems.is_empty(), "{:?}", &s.problems[..3.min(s.problems.len())]);
    // Generous: the machine that runs the tests does other work too.
    assert!(first.as_secs_f64() < 5.0 && again.as_secs_f64() < 1.5, "{first:?} {again:?}");
}

#[test]
fn floors_have_their_planks_along_the_room() {
    let slab = |p: &[(f64, f64)]| {
        let mut m = model(Shape3d::Slab { profile: profile(p), thickness: 0.1 });
        m.material = "floor.oak".into();
        m
    };
    // v runs along the long side: its span on the top face is the length of the room.
    let span = |m: Model3d| {
        let mut d = metres();
        put(&mut d, m);
        let s = all(&d);
        let m = &s.meshes[0];
        let v: Vec<f32> = m.positions.iter().zip(&m.normals).zip(&m.uvs).filter(|((_, n), _)| n[2] > 0.9).map(|(_, uv)| uv[1]).collect();
        v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
    };
    assert!((span(slab(&[(0., 0.), (6., 0.), (6., 3.), (0., 3.)])) - 6.0).abs() < 1e-4);
    assert!((span(slab(&[(0., 0.), (3., 0.), (3., 6.), (0., 6.)])) - 6.0).abs() < 1e-4);
    let mut across = slab(&[(0., 0.), (6., 0.), (6., 3.), (0., 3.)]);
    across.info.insert("patternAngle".into(), "90".into());
    assert!((span(across) - 3.0).abs() < 1e-4);
    let _ = PolyVertex::default();
}

/// The same shape in other materials is another mesh whose triangles are there once.
#[test]
fn a_shape_in_several_materials_has_its_triangles_once() {
    let mut d = metres();
    for (i, material) in ["floor.oak", "metal.black", "floor.oak"].into_iter().enumerate() {
        let mut m = model(cube(1000.0));
        m.material = material.into();
        m.placement = at(3000.0 * i as f64, 0.0, 0.0);
        put(&mut d, m);
    }
    put(&mut d, model(cube(1100.0)));
    let s = all(&d);
    // The ground has a material too.
    assert_eq!((s.nodes.len(), s.meshes.len(), s.materials.len()), (4, 3, 4), "{:?}", s.problems);
    let mesh = |i: usize| &s.meshes[s.nodes[i].mesh as usize];
    assert!(Arc::ptr_eq(mesh(0), mesh(2)) && mesh(0) != mesh(1));
    assert_eq!(mesh(0).form(), mesh(1).form());
    assert!(std::ptr::eq(mesh(0).positions.as_ptr(), mesh(1).positions.as_ptr()));
    assert_ne!(mesh(0).form(), mesh(3).form());
    // One that is changed leaves the other as it was.
    let mut own = bidcad_scene::SceneMesh::clone(mesh(0));
    own.positions[0] = [9.0; 3];
    assert!(own.form() != mesh(0).form() && mesh(0).positions == mesh(1).positions && mesh(0).positions[0] != [9.0; 3]);
}
