//! 3D objects in DXF (ADR-0007): the definition survives every version, small in xdata and large
//! in an XRECORD, beside a mesh other programs read; and other programs' meshes come in.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_color::{Color, Rgb};
use bidcad_doc::*;
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_io::{SaveOptions, Version, read, read_dxf, write_with, write_with_meshes};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn pv(x: f64, y: f64, bulge: f64) -> PolyVertex {
    PolyVertex { p: Vec2::new(x, y), bulge, start_width: 0.0, end_width: 0.0 }
}

fn profile() -> Profile3d {
    Profile3d {
        outer: vec![pv(0.0, 0.0, 0.0), pv(400.0, 0.0, 0.25), pv(400.0, 300.0, 0.0), pv(0.0, 300.0, 0.0)],
        holes: vec![vec![pv(100.0, 100.0, 1.0), pv(200.0, 100.0, 1.0)]],
    }
}

fn place(x: f64, y: f64, z: f64, turn: f64) -> Mat4 {
    let (s, c) = turn.sin_cos();
    Mat4 { m: [[c, -s, 0.0, x], [s, c, 0.0, y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]] }
}

/// A bumpy sheet of `n`×`n` squares with normals and texture coordinates.
fn sheet(n: u32) -> MeshData3d {
    let mut m = MeshData3d::default();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f32 * 10.1, j as f32 * 9.7);
            m.points.push([x, y, (x * 0.13).sin() * 7.0]);
            m.normals.push([0.0, 0.0, 1.0]);
            m.uvs.push([x / 3.0, y / 3.0]);
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            m.triangles.extend([[a, a + 1, a + n + 2], [a, a + n + 2, a + n + 1]]);
        }
    }
    m
}

/// One of every shape.
fn shapes() -> Vec<Shape3d> {
    let path = vec![v(0.0, 0.0, 0.0), v(1000.0, 0.0, 0.0), v(1000.0, 500.0, 250.0)];
    let boxed = |s: f64| Shape3d::Box { size: v(s, s, s) };
    vec![
        Shape3d::Box { size: v(600.0, 400.0, 900.0) },
        Shape3d::Wedge { size: v(1.0, 2.0, 3.0) },
        Shape3d::Cylinder { radius: 50.0, top_radius: 20.0, height: 1.0 / 3.0 },
        Shape3d::Pyramid { sides: 5, radius: 100.0, top_radius: 0.0, height: 80.0 },
        Shape3d::Sphere { radius: 0.1 + 0.2 },
        Shape3d::Torus { radius: 100.0, tube: 12.5 },
        Shape3d::Extrude { profile: profile(), height: 2700.0, taper: 0.05 },
        Shape3d::Revolve { profile: profile(), angle: 4.0 },
        Shape3d::Sweep { profile: profile(), path: path.clone(), closed: true, corner: 30.0 },
        Shape3d::Loft {
            sections: vec![
                LoftSection3d { outline: profile().outer, placement: Mat4::IDENTITY },
                LoftSection3d { outline: vec![pv(0.0, 0.0, 1.0), pv(50.0, 0.0, 1.0)], placement: place(0.0, 0.0, 900.0, 0.3) },
            ],
            ruled: true,
        },
        Shape3d::Mesh { mesh: Arc::new(sheet(2)) },
        Shape3d::Boolean {
            op: BoolOp::Subtract,
            base: Box::new(Placed3d { shape: boxed(500.0), placement: place(1.0, 2.0, 3.0, 0.7) }),
            tools: vec![
                Placed3d { shape: Shape3d::Sphere { radius: 90.0 }, placement: Mat4::IDENTITY },
                Placed3d {
                    shape: Shape3d::Boolean {
                        op: BoolOp::Intersect,
                        base: Box::new(Placed3d { shape: boxed(9.0), ..Placed3d::default() }),
                        tools: vec![Placed3d { shape: boxed(4.0), ..Placed3d::default() }],
                    },
                    placement: place(5.0, 5.0, 5.0, 1.0),
                },
            ],
        },
        Shape3d::Wall {
            path: vec![pv(0.0, 0.0, 0.0), pv(4000.0, 0.0, 0.3), pv(4000.0, 3000.0, 0.0)],
            closed: false,
            thickness: 150.0,
            height: 2700.0,
            side: WallSide::Left,
            openings: vec![
                Opening3d {
                    kind: OpeningKind::Door,
                    offset: 500.0,
                    width: 900.0,
                    height: 2100.0,
                    open: 0.4,
                    mark: "D-01".into(),
                    ..Opening3d::default()
                },
                Opening3d {
                    kind: OpeningKind::SlidingWindow,
                    offset: 2000.0,
                    width: 1500.0,
                    height: 1200.0,
                    sill: 900.0,
                    panels: 2,
                    ..Opening3d::default()
                },
            ],
        },
        Shape3d::Slab { profile: profile(), thickness: 120.0 },
        Shape3d::Roof { outline: profile().outer, kind: RoofKind::Hip, angle: 0.4, overhang: 600.0, thickness: 200.0, ridge: 0.0 },
        Shape3d::Stair { kind: StairKind::UShaped, width: 1000.0, height: 2900.0, run: 3000.0, steps: 17, railing: true },
        Shape3d::Railing { path: path.clone(), height: 1100.0, glass: true },
        Shape3d::Run { path, size: Vec2::new(300.0, 150.0), corner: 100.0 },
        Shape3d::Component { id: "chair.dining".into(), params: BTreeMap::from([("width".into(), 450.0), ("legs".into(), 4.0)]) },
        Shape3d::Light { kind: LightKind::Area, power: 12.5, color: [1.0, 0.82, 0.61], size: Vec2::new(600.0, 300.0), angle: 0.0, blend: 0.0 },
        Shape3d::Camera { fov: 1.2, ortho: 0.0, exposure: 1.5 },
    ]
}

fn model(i: usize, shape: Shape3d) -> Model3d {
    Model3d {
        name: format!("Object {i} · “café”  \\U+0041 {{}}\t\"q\" 图 😀 {}", "long name with spaces ".repeat(i % 4 * 6)),
        category: [Category3d::Wall, Category3d::ColdWater, Category3d::Generic][i % 3],
        placement: place(100.0 * i as f64, -30.0 / 7.0, 2.0, i as f64 * 0.37),
        material: "Oak ^ floor".into(),
        parts: BTreeMap::from([("glass".into(), "Clear glass".into())]),
        info: BTreeMap::from([("mark".into(), "M-1\nsecond line".into())]),
        shape,
    }
}

fn models(d: &Drawing) -> Vec<(Common, Model3d)> {
    let blocks = d.blocks.values().flat_map(|b| b.entities.iter());
    d.model
        .iter()
        .chain(d.layouts.iter().flat_map(|l| l.entities.iter()))
        .chain(blocks)
        .filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some((e.common.clone(), m.as_ref().clone())) } else { None })
        .collect()
}

fn common_of() -> Common {
    Common { layer: "A-WALL-3D".into(), color: Color::True(Rgb(10, 200, 30)), transparency: Transparency::Percent(30), ..Common::default() }
}

/// Every shape in model space and in a block, one on a layout.
fn drawing(shapes: Vec<Shape3d>) -> Drawing {
    let mut d = Drawing::new_metric();
    d.layers.push(Layer { name: "A-WALL-3D".into(), ..Layer::default() });
    let mut b = Block::new("FURNITURE");
    for (i, s) in shapes.iter().enumerate() {
        d.add(&Space::Model, common_of(), EntityKind::Model3d(Box::new(model(i, s.clone())))).unwrap();
        let handle = d.new_handle();
        b.entities.push(Entity { handle, common: Common::default(), kind: EntityKind::Model3d(Box::new(model(i + 50, s.clone()))) });
    }
    d.blocks.insert("FURNITURE".into(), Arc::new(b));
    let paper = d.layouts[0].name.clone();
    d.add(&Space::Paper(paper), Common::default(), EntityKind::Model3d(Box::new(model(7, shapes[0].clone())))).unwrap();
    d
}

fn save(d: &Drawing, version: Version, binary: bool) -> Vec<u8> {
    write_with(d, "x.dxf", &SaveOptions { version: Some(version), binary }).unwrap()
}

fn records(bytes: &[u8], kind: &str) -> usize {
    bidcad_dxf::parse(bytes).unwrap().iter().filter(|t| t.code == 0 && t.str() == kind).count()
}

#[test]
fn every_shape_comes_back_exactly_at_every_version() {
    let d = drawing(shapes());
    let before = models(&d);
    for version in [Version::R2000, Version::R2007, Version::R2010, Version::R2018] {
        for binary in [false, true] {
            let bytes = save(&d, version, binary);
            let what = format!("{version} binary={binary}");
            let modern = version >= Version::R2010;
            assert_eq!(records(&bytes, "MESH"), if modern { before.len() } else { 0 }, "{what}");
            assert_eq!(records(&bytes, "POLYLINE"), if modern { 0 } else { before.len() }, "{what}");
            let back = read(&bytes, "x.dxf").unwrap();
            assert_eq!(models(&back), before, "{what}");
            assert!(back.skipped_records.is_empty() && back.read_notes.is_empty(), "{what}: {:?}", back.read_notes);
            assert_eq!(back.model.iter().map(|e| e.handle).collect::<Vec<_>>(), d.model.iter().map(|e| e.handle).collect::<Vec<_>>());
            // Saving again changes nothing.
            assert!(save(&back, version, binary) == save(&read(&save(&back, version, binary), "x.dxf").unwrap(), version, binary), "{what}");
        }
    }
}

/// Definitions beyond the 16 KB of xdata an object may hold go to the XRECORD, and meshes beyond
/// the 16-bit indices of a polyface mesh to more polylines.
#[test]
fn large_definitions_come_back_exactly() {
    let mut d = drawing(vec![Shape3d::Mesh { mesh: Arc::new(sheet(30)) }, Shape3d::Mesh { mesh: Arc::new(sheet(130)) }]);
    d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::ZERO, b: v(1.0, 1.0, 0.0) })).unwrap();
    let before = models(&d);
    for version in [Version::R2000, Version::R2018] {
        let bytes = save(&d, version, version == Version::R2018);
        // 130×130×2 triangles at each of two places, 32 000 per polyface mesh.
        if version == Version::R2000 {
            assert_eq!(records(&bytes, "POLYLINE"), 3 + 2 * 2);
        }
        let tags = bidcad_dxf::parse(&bytes).unwrap();
        let mut size = 0usize;
        for t in &tags {
            size = if t.code >= 1000 { size + t.str().len() + 4 } else { 0 };
            assert!(size < 16_383, "xdata over the limit");
        }
        let back = read(&bytes, "x.dxf").unwrap();
        assert_eq!(models(&back), before, "{version}");
        assert_eq!(back.model.iter().count(), 3, "{version}: the pieces of a large mesh are not objects");
        assert!(back.skipped_records.is_empty() && back.read_notes.is_empty());
        assert_eq!(models(&read(&save(&back, version, false), "x.dxf").unwrap()), before, "{version} again");
    }
}

#[test]
fn materials_and_scene_settings_come_back() {
    let mut d = Drawing::new_metric();
    let plain = save(&d, Version::R2018, false);
    assert!(
        !["MODEL3D", "MATERIALS3D", "SCENE3D"].iter().any(|k| String::from_utf8_lossy(&plain).contains(k)),
        "nothing is written for a drawing without 3D data"
    );
    d.materials3d = vec![
        Material3d {
            name: "Roble \\ \"claro\" 图".into(),
            color: [0.1, 1.0 / 3.0, 0.7],
            pattern: Pattern3d::WoodPlanks,
            bump: 0.2,
            ..Material3d::default()
        },
        Material3d { name: "Glass".into(), transmission: 1.0, ior: 1.52, ..Material3d::default() },
    ];
    d.scene3d = Scene3d { sun_azimuth: 1.0 / 7.0, exposure: -0.5, camera: "2A".into(), width: 800, ..Scene3d::default() };
    for (version, binary) in [(Version::R2000, false), (Version::R2018, true)] {
        let back = read(&save(&d, version, binary), "x.dxf").unwrap();
        assert_eq!((&back.materials3d, &back.scene3d), (&d.materials3d, &d.scene3d), "{version}");
    }
}

/// Other programs get the evaluated triangles, placed in the world and facing out.
#[test]
fn evaluated_triangles_are_what_other_programs_read() {
    let mut d = Drawing::new_metric();
    let mut m = model(0, Shape3d::Sphere { radius: 10.0 });
    // Mirrored in x and moved.
    m.placement = Mat4 { m: [[-1.0, 0.0, 0.0, 1000.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 5.0], [0.0, 0.0, 0.0, 1.0]] };
    d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    let mesh_of = |m: &Model3d| {
        assert!(matches!(m.shape, Shape3d::Sphere { .. }));
        Some(MeshData3d { points: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]], triangles: vec![[0, 1, 2]], ..MeshData3d::default() })
    };
    for version in [Version::R2000, Version::R2018] {
        let bytes = write_with_meshes(&d, "x.dxf", &SaveOptions { version: Some(version), binary: false }, Some(&mesh_of)).unwrap();
        // Another program: it ignores BidCad's data.
        let text = String::from_utf8(bytes).unwrap().replace("\r\nBIDCAD\r\n", "\r\nOTHER\r\n");
        let other = read_dxf(text.as_bytes()).unwrap();
        let (_, m) = models(&other).remove(0);
        let Shape3d::Mesh { mesh } = &m.shape else { panic!("{m:?}") };
        let p: Vec<Vec3> =
            mesh.triangles[0].map(|i| mesh.points[i as usize]).map(|p| m.placement.apply(v(p[0].into(), p[1].into(), p[2].into()))).to_vec();
        assert_eq!(p, [v(1000.0, 0.0, 5.0), v(1000.0, 10.0, 5.0), v(990.0, 0.0, 5.0)], "{version}: the mirrored triangle is turned to face up");
    }
}

/// An object another program moved is where that program put it.
#[test]
fn an_object_moved_elsewhere_keeps_its_definition() {
    let mut d = Drawing::new_metric();
    let m = model(3, Shape3d::Box { size: v(10.0, 20.0, 30.0) });
    d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m.clone()))).unwrap();
    let mut tags = bidcad_dxf::parse(&save(&d, Version::R2018, false)).unwrap();
    for t in tags.iter_mut().filter(|t| t.code == 1011) {
        *t = bidcad_dxf::Tag::f(1011, t.f64() + 500.0);
    }
    let back = read_dxf(bidcad_dxf::write_ascii_as(&tags, true).as_bytes()).unwrap();
    let (_, moved) = models(&back).remove(0);
    assert_eq!(moved.shape, m.shape);
    for p in [Vec3::ZERO, v(10.0, 20.0, 30.0)] {
        assert!((moved.placement.apply(p) - m.placement.apply(p) - v(500.0, 0.0, 0.0)).len() < 1e-9);
    }
}

#[test]
fn a_damaged_definition_falls_back_to_the_triangles() {
    for n in [3, 30] {
        let mut d = Drawing::new_metric();
        d.add(&Space::Model, common_of(), EntityKind::Model3d(Box::new(model(1, Shape3d::Mesh { mesh: Arc::new(sheet(n)) })))).unwrap();
        for version in [Version::R2000, Version::R2018] {
            for (good, bad) in [("\"placement\"", "\"placement"), ("\"type\":\"mesh\"", "\"type\":\"nothing\"")] {
                let text = String::from_utf8(save(&d, version, false)).unwrap();
                assert!(text.contains(good));
                let back = read_dxf(text.replace(good, bad).as_bytes()).unwrap();
                let (c, m) = models(&back).remove(0);
                let Shape3d::Mesh { mesh } = &m.shape else { panic!() };
                assert_eq!(mesh.triangles.len(), (n * n * 2) as usize);
                assert_eq!(c.color, common_of().color);
                assert_eq!(back.read_notes, ["The definition of 1 3D object is damaged: it was read as a plain mesh."]);
            }
        }
    }
    // A mesh whose definition names points it does not have.
    let bad = MeshData3d { points: vec![[0.0; 3]; 3], triangles: vec![[0, 1, 9]], ..MeshData3d::default() };
    let mut d = Drawing::new_metric();
    d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(model(1, Shape3d::Mesh { mesh: Arc::new(bad) })))).unwrap();
    assert_eq!(read(&save(&d, Version::R2018, false), "x.dxf").unwrap().model.iter().count(), 1);
}

fn entities(body: &str) -> Vec<u8> {
    let lines: Vec<&str> = body.split_whitespace().collect();
    format!("0\nSECTION\n2\nENTITIES\n{}\n0\nENDSEC\n0\nEOF\n", lines.join("\n")).into_bytes()
}

/// A MESH as another program writes it: a cube of quads with creases and smoothing, and an
/// L-shaped face.
#[test]
fn meshes_of_other_programs_open_as_3d_objects() {
    let cube = "0 MESH 5 A1 100 AcDbEntity 8 Site 62 3 100 AcDbSubDMesh 71 2 72 0 91 0 92 8 \
        10 5000000 20 0 30 0 10 5000002 20 0 30 0 10 5000002 20 2 30 0 10 5000000 20 2 30 0 \
        10 5000000 20 0 30 2 10 5000002 20 0 30 2 10 5000002 20 2 30 2 10 5000000 20 2 30 2 \
        93 30 90 4 90 0 90 3 90 2 90 1 90 4 90 4 90 5 90 6 90 7 90 4 90 0 90 1 90 5 90 4 \
        90 4 90 1 90 2 90 6 90 5 90 4 90 2 90 3 90 7 90 6 90 4 90 3 90 0 90 4 90 7 \
        94 1 90 0 90 1 95 1 140 0 90 0";
    let d = read_dxf(&entities(cube)).unwrap();
    let (c, m) = models(&d).remove(0);
    let Shape3d::Mesh { mesh } = &m.shape else { panic!() };
    assert_eq!((c.layer.as_str(), mesh.triangles.len(), mesh.points[2]), ("Site", 12, [2.0, 2.0, 0.0]));
    assert_eq!(m.origin(), v(5_000_000.0, 0.0, 0.0), "far coordinates stay exact");
    assert!(d.read_notes.is_empty());
    assert_eq!(models(&read(&save(&d, Version::R2018, false), "x.dxf").unwrap()), models(&d));

    let smooth = read_dxf(&entities(&cube.replacen("91 0", "91 2", 1))).unwrap();
    assert_eq!(smooth.read_notes, ["1 mesh asks to be drawn smoothed: it was read with its flat faces."]);

    let l = "0 MESH 8 0 100 AcDbSubDMesh 71 2 72 0 91 0 92 6 10 0 20 0 30 1 10 4 20 0 30 1 10 4 20 1 30 1 10 1 20 1 30 1 \
        10 1 20 3 30 1 10 0 20 3 30 1 93 7 90 6 90 3 90 4 90 5 90 0 90 1 90 2 94 0 95 0 90 0";
    let d = read_dxf(&entities(l)).unwrap();
    let (_, m) = models(&d).remove(0);
    let Shape3d::Mesh { mesh } = &m.shape else { panic!() };
    let area: f64 = mesh
        .triangles
        .iter()
        .map(|t| t.map(|i| mesh.points[i as usize]))
        .map(|[a, b, c]| f64::from((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0)
        .sum();
    assert_eq!((mesh.triangles.len(), area), (4, 6.0));
}

#[test]
fn hostile_meshes_never_panic() {
    let big = i64::MAX.to_string();
    let cases = [
        "0 MESH 8 0".to_string(),
        "0 MESH 92 999999999 93 999999999 90 3".to_string(),
        format!("0 MESH 92 3 10 0 20 0 30 0 10 1 20 0 30 0 10 0 20 1 30 0 93 4 90 {big} 90 0 90 1 90 2"),
        format!("0 MESH 92 3 10 0 20 0 30 0 10 1 20 0 30 0 10 0 20 1 30 0 93 4 90 3 90 -1 90 {big} 90 2"),
        "0 MESH 92 3 10 nan 20 0 30 0 10 1 20 0 30 0 10 0 20 1 30 0 93 4 90 3 90 0 90 1 90 2".to_string(),
        "0 MESH 92 3 10 1e300 20 0 30 0 10 1 20 0 30 0 10 0 20 1 30 0 93 4 90 3 90 0 90 1 90 2".to_string(),
        "0 MESH 92 1 10 0 20 0 30 0 93 0 1001 BIDCAD 1000 MODEL3D 1002 { 1000 {}".to_string(),
        "0 MESH 92 1 10 0 20 0 30 0 93 0 1001 BIDCAD 1000 MODEL3DREF 1002 { 1000 A 1002 }".to_string(),
        "0 MESH 1001 BIDCAD 1000 MODEL3D 1002 { 1000 {\"placement\":{\"m\":[[1e308,0,0,1e308],[0,1,0,0],[0,0,1,0],[0,0,0,1]]}} 1002 }".to_string(),
        "0 POLYLINE 70 64 1001 BIDCAD 1000 MODEL3DPART 1005 FFFFFFFFFFFFFFFF 0 SEQEND".to_string(),
        "0 POLYLINE 70 64 71 -5 0 VERTEX 70 192 10 1 20 1 30 1 0 VERTEX 70 128 71 -9223372036854775808 72 1 73 1 0 SEQEND".to_string(),
    ];
    let use_it = |d: &Drawing| {
        let _ = bidcad_render::build(d, &Space::Model, &bidcad_render::Options::default());
        let _ = d.extents(&Space::Model);
        assert!(models(d).iter().all(|(_, m)| m.placement.m.iter().flatten().all(|v| v.is_finite())));
    };
    for c in &cases {
        if let Ok(d) = read_dxf(&entities(c)) {
            use_it(&d);
        }
    }
    // Too deep to evaluate: written as a plain mesh.
    let mut s = Shape3d::Sphere { radius: 1.0 };
    for _ in 0..40 {
        s = Shape3d::Boolean { op: BoolOp::Union, base: Box::new(Placed3d { shape: s, placement: Mat4::IDENTITY }), tools: Vec::new() };
    }
    let mut d = Drawing::new_metric();
    d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(model(1, s)))).unwrap();
    assert!(matches!(models(&read(&save(&d, Version::R2018, false), "x.dxf").unwrap())[0].1.shape, Shape3d::Mesh { .. }));
    // Every definition cut short somewhere.
    let mut d = drawing(vec![Shape3d::Box { size: v(1.0, 2.0, 3.0) }]);
    d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(model(2, Shape3d::Mesh { mesh: Arc::new(sheet(30)) })))).unwrap();
    for version in [Version::R2000, Version::R2018] {
        let text = save(&d, version, true);
        for n in (0..text.len()).step_by(text.len() / 150) {
            if let Ok(d) = read_dxf(&text[..n]) {
                use_it(&d);
            }
        }
    }
}

/// The groups LISP works on hold the whole definition, however large.
#[test]
fn the_groups_of_one_entity_hold_its_definition() {
    for n in [2, 40] {
        let mut d = Drawing::new_metric();
        let m = model(1, Shape3d::Mesh { mesh: Arc::new(sheet(n)) });
        let h = d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m.clone()))).unwrap();
        let (kind, groups) = bidcad_io::entity_groups(&d, d.entity(h).unwrap());
        assert_eq!(kind, "MESH");
        assert_eq!(bidcad_io::entity_from_groups(&kind, &groups).unwrap().1, EntityKind::Model3d(Box::new(m)));
    }
}

/// The DWG converter carries the mesh, its xdata and the XRECORD.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dwg_keeps_3d_objects() {
    let mut all = shapes();
    all.push(Shape3d::Mesh { mesh: Arc::new(sheet(30)) });
    let d = drawing(all);
    for version in [Version::R2004, Version::R2010, Version::R2018] {
        let bytes = write_with(&d, "x.dwg", &SaveOptions { version: Some(version), binary: false }).unwrap();
        let back = read(&bytes, "x.dwg").unwrap();
        let (a, b) = (models(&back), models(&d));
        assert_eq!(a.len(), b.len(), "{version}: {:?}", back.read_notes);
        for ((_, a), (_, b)) in a.iter().zip(&b) {
            assert_eq!(a, b, "{version}");
        }
    }
}
