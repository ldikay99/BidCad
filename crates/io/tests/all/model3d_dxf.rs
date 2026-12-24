//! 3D objects in DXF (ADR-0007): the definition survives every version, small in xdata and large
//! in an XRECORD, beside a mesh other programs read; and other programs' meshes come in.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_color::{Color, Rgb};
use bidcad_doc::*;
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_io::{MeshDetail, SaveOptions, Version, read, read_dxf, write_with, write_with_detail, write_with_meshes};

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
        Shape3d::Text {
            text: "Caf\u{e9} \u{4e2d}\n%%d {\\P}".into(),
            font: "Liberation Serif".into(),
            bold: true,
            italic: false,
            height: 300.0,
            depth: 60.0,
            spacing: 1.1,
            align: TextAlign3d::Left,
            radius: -8000.0,
        },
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
                Opening3d {
                    kind: OpeningKind::DoubleDoor,
                    offset: 4200.0,
                    width: 1600.0,
                    height: 2100.0,
                    hinge_end: true,
                    each: vec![1.0, 0.1 + 0.2],
                    ..Opening3d::default()
                },
                Opening3d { kind: OpeningKind::SwingDoor, offset: 5900.0, width: 700.0, height: 2000.0, open: -0.35, ..Opening3d::default() },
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
    let mut d = drawing(vec![Shape3d::Mesh { mesh: Arc::new(sheet(30)) }, Shape3d::Mesh { mesh: Arc::new(sheet(190)) }]);
    d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::ZERO, b: v(1.0, 1.0, 0.0) })).unwrap();
    let before = models(&d);
    for version in [Version::R2000, Version::R2018] {
        let bytes = save_detail(&d, version, version == Version::R2018, MeshDetail::Full);
        // Each mesh once, for three and two objects; 190×190 flat quads, 32 000 per polyface mesh.
        if version == Version::R2000 {
            assert_eq!((records(&bytes, "POLYLINE"), records(&bytes, "INSERT")), (1 + 2, 3 + 2));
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
        // A steady sign: an amount of nothing is not the usual amount.
        Material3d { layers: vec![Layer3d { amount: Some(0.0), ..Layer3d::new(LayerKind3d::Glow) }], ..Material3d::default() },
    ];
    d.scene3d = Scene3d { sun_azimuth: 1.0 / 7.0, exposure: -0.5, camera: "2A".into(), width: 800, ..Scene3d::default() };
    for (version, binary) in [(Version::R2000, false), (Version::R2018, true)] {
        let back = read(&save(&d, version, binary), "x.dxf").unwrap();
        assert_eq!((&back.materials3d, &back.scene3d), (&d.materials3d, &d.scene3d), "{version}");
    }
}

#[test]
fn pictures_come_back_and_each_file_is_kept_once() {
    let file = |seed: u32, n: usize| {
        let mut x = seed;
        let mut next = || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        };
        Arc::new(PictureFile3d::new((0..n).map(|_| next()).collect()))
    };
    let pair = |name: &str, file: &Arc<PictureFile3d>| Picture3d { name: name.into(), file: file.clone() };
    let mut d = Drawing::new_metric();
    let (big, small, none) = (file(1, 20_000), file(2, 7), file(3, 0));
    d.pictures3d = vec![pair("Cartel \"uno\" 图", &big), pair("small", &small), pair("again", &big), pair("empty", &none)];
    let mut sizes = Vec::new();
    for (version, binary) in [(Version::R2000, false), (Version::R2018, false), (Version::R2018, true)] {
        let bytes = save(&d, version, binary);
        let back = read(&bytes, "x.dxf").unwrap();
        assert_eq!(back.pictures3d, d.pictures3d, "{version}");
        assert!(back.pictures3d.iter().zip(&d.pictures3d).all(|(a, b)| a.file.bytes() == b.file.bytes()));
        assert!(Arc::ptr_eq(&back.pictures3d[0].file, &back.pictures3d[2].file), "one file for two names");
        sizes.push(bytes.len());
    }
    d.pictures3d.remove(2);
    let one = save(&d, Version::R2018, false).len();
    assert!(sizes[1] - one < 100, "the second name costs {} bytes", sizes[1] - one);
}

#[test]
fn damaged_pictures_cost_only_themselves() {
    let mut d = Drawing::new_metric();
    let file = |b: u8| Arc::new(PictureFile3d::new(vec![b; 600]));
    d.pictures3d = vec![Picture3d { name: "a".into(), file: file(1) }, Picture3d { name: "b".into(), file: file(2) }];
    d.materials3d = vec![Material3d { name: "Wall".into(), ..Material3d::default() }];
    let good = String::from_utf8(save(&d, Version::R2018, false)).unwrap();
    let count = |t: &str| {
        let back = read_dxf(t.as_bytes()).unwrap();
        assert_eq!(back.materials3d, d.materials3d);
        back.pictures3d.iter().map(|p| (p.name.clone(), p.file.bytes().len())).collect::<Vec<_>>()
    };
    let both = |a: usize, b: usize| vec![("a".to_string(), a), ("b".to_string(), b)];
    assert_eq!(count(&good), both(600, 600));
    // A letter that is none in the bytes of the first: it is empty, the second is whole.
    assert_eq!(count(&good.replacen("AQEBAQEB", "AQEB!QEB", 1)), both(0, 600));
    // Sizes that are not true, or far too large, give no more than there is.
    for sizes in ["[600,99999999999]", "[18446744073709551615,600]", "[600]", "[]", "[0,0]", "[8388609,1]"] {
        let back = count(&good.replacen("[600,600]", sizes, 1));
        assert!(back.iter().all(|(_, n)| *n <= 1200), "{sizes}: {back:?}");
    }
    for (from, to) in
        [("\"version\":1,\"files\"", "\"version\":2,\"files\""), ("[[\"a\",0],[\"b\",1]]", "[[\"a\",0],[\"b\",7]]"), ("\"files\"", "\"files")]
    {
        assert!(good.contains(from), "{from}");
        assert!(count(&good.replacen(from, to, 1)).len() < 2, "{from}");
    }
    let many: Vec<String> = (0..500).map(|i| format!("[\"n{i}\",0]")).collect();
    let back = read_dxf(good.replacen("[[\"a\",0],[\"b\",1]]", &format!("[{}]", many.join(",")), 1).as_bytes()).unwrap();
    assert!(back.pictures3d.len() <= MAX_PICTURES);
}

/// The link to the floor plan of everything in model space: the second object was changed by hand
/// since, the third erased.
fn from_plan(d: &mut Drawing) {
    let of = |h: Handle, m: Model3d| PlanMade3d {
        handle: h,
        sources: vec![Handle(0x2A), Handle(0x2B)],
        called: "Object".into(),
        layer: "A-WALL-3D".into(),
        base: Some(Arc::new(m)),
        ..PlanMade3d::default()
    };
    let mut made: Vec<PlanMade3d> =
        d.model.iter().filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some(of(e.handle, m.as_ref().clone())) } else { None }).collect();
    let (changed, erased) = (made[1].handle, made[2].handle);
    made[2].gone = d.model.get(erased).cloned();
    d.modify_entity(changed, |e| {
        if let EntityKind::Model3d(m) = &mut e.kind {
            m.material = "Walnut".into();
        }
    })
    .unwrap();
    d.remove_entity(erased).unwrap();
    let run = PlanRun3d {
        options: serde_json::json!({ "wallHeight": 2.7, "ceilings": true }),
        scene: PlanGave3d { north: Some(1.0 / 3.0), sun: true, ..PlanGave3d::default() },
        made,
        ..PlanRun3d::default()
    };
    d.scene3d.from_plan = Some(Arc::new(FromPlan3d { follow: true, runs: vec![run] }));
}

#[test]
fn what_the_model_comes_from_comes_back() {
    let mut d = drawing(shapes());
    let without = save(&d, Version::R2018, false).len();
    from_plan(&mut d);
    for (version, binary) in [(Version::R2000, false), (Version::R2007, false), (Version::R2018, false), (Version::R2018, true)] {
        let bytes = save(&d, version, binary);
        let back = read(&bytes, "x.dxf").unwrap();
        assert_eq!(back.scene3d, d.scene3d, "{version} binary={binary}");
        assert!(back.read_notes.is_empty());
    }
    // Little more than the handles for what nobody changed.
    let more = save(&d, Version::R2018, false).len() - without;
    assert!(more < 300 * d.model.iter().count() + 2000, "{more} bytes");
}

#[test]
fn a_damaged_link_to_the_plan_costs_only_the_link() {
    let mut d = drawing(shapes());
    d.scene3d.exposure = -0.5;
    from_plan(&mut d);
    let bytes = save(&d, Version::R2018, false);
    let text = String::from_utf8(bytes).unwrap();
    let with = |a: &str, b: &str| {
        assert!(text.contains(a), "{a}");
        read(text.replace(a, b).as_bytes(), "x.dxf").unwrap()
    };
    // Of another type, or nonsense where a handle should be: the settings and the objects stay.
    for (a, b) in [("\"runs\":[", "\"runs\":7,\"x\":["), ("\"sources\":[", "\"sources\":[[],")] {
        let back = with(a, b);
        assert_eq!((back.scene3d.exposure, back.scene3d.from_plan.is_none()), (-0.5, true), "{b}");
        assert_eq!(models(&back), models(&d));
    }
    // Values out of range are bounded or harmless.
    for (a, b) in [("\"check\":", "\"check\":1"), ("\"follow\":true", "\"follow\":false"), ("\"place\":[", "\"place\":[1,2,3,4,")] {
        let back = with(a, b);
        assert_eq!(models(&back), models(&d), "{b}");
        let again = read(&save(&back, Version::R2018, false), "x.dxf").unwrap();
        assert_eq!(again.scene3d, back.scene3d, "{b}");
    }
}

/// Storeys somebody decided: every value of a kind.
fn storeys(d: &mut Drawing) {
    let one = |id: u32, name: &str, floor: f64| Storey3d {
        id,
        name: Stated3d::decided(name.into(), "set"),
        order: Stated3d::read(id as i32 - 1, 0.95, "its title says it"),
        floor: Stated3d::decided(floor, "set"),
        height: Stated3d {
            value: 3200.0,
            by: StatedBy::Accepted,
            sure: 0.4,
            why: "as \"Planta típica\"".into(),
            reasons: vec![Worded3d::new("height-like", serde_json::json!({ "name": "Planta típica" }))],
        },
        area: Stated3d::read(Some([Vec2::new(1.0 / 3.0, -2.0), Vec2::new(9e5, 8e5)]), 1.0, "its walls"),
        align: Stated3d::decided(Some([Vec2::new(14_000.0, 0.0), Vec2::ZERO]), "set"),
        used: Stated3d::read(true, 1.0, ""),
        repeat: Stated3d::decided(id, "set"),
        parts: Stated3d::decided(vec![StoreyPart3d { floor: floor + 900.0, rooms: vec![Vec2::new(5.0, 6.0)] }], "set"),
        marks: vec![PlanMark3d { handle: Handle(0x2A), at: Vec2::new(0.1, 0.2) }],
    };
    let dismissed = Dismissed3d { finding: "stair:2B".into(), cause: "2.95".into(), reason: "It leads to the garden \u{2014} no floor there".into() };
    d.scene3d.storeys = Some(Arc::new(Storeys3d {
        list: vec![one(1, "GROUND FLOOR", 0.0), one(2, "Planta típica", 3200.0)],
        dismissed: vec![dismissed],
        last: 2,
        chosen: true,
        options: Some(serde_json::json!({ "maxGap": 2.5 })),
    }));
}

#[test]
fn storeys_come_back_as_they_were_decided() {
    let mut d = drawing(shapes());
    storeys(&mut d);
    from_plan(&mut d);
    for (version, binary) in [(Version::R2000, false), (Version::R2007, false), (Version::R2018, false), (Version::R2018, true)] {
        let back = read(&save(&d, version, binary), "x.dxf").unwrap();
        assert_eq!(back.scene3d, d.scene3d, "{version} binary={binary}");
    }
    // A number that is none is not written: that value is read from the plan again.
    let mut l = d.scene3d.storeys.as_deref().cloned().unwrap();
    l.list[0].floor.value = f64::NAN;
    d.scene3d.storeys = Some(Arc::new(l));
    let back = read(&save(&d, Version::R2018, false), "x.dxf").unwrap().scene3d.storeys.unwrap();
    assert_eq!((back.list.len(), back.list[0].floor.by, back.list[0].name.by), (2, StatedBy::Plan, StatedBy::Decided));
}

#[test]
fn damaged_storeys_cost_only_what_is_damaged() {
    let mut d = drawing(shapes());
    d.scene3d.exposure = -0.5;
    from_plan(&mut d);
    let without = String::from_utf8(save(&d, Version::R2018, false)).unwrap();
    storeys(&mut d);
    let text = String::from_utf8(save(&d, Version::R2018, false)).unwrap();
    let with = |a: &str, b: &str| {
        assert!(text.contains(a), "{a}");
        read(text.replacen(a, b, 1).as_bytes(), "x.dxf").unwrap().scene3d
    };
    // One storey that cannot be read.
    let s = with("\"id\":1,", "\"id\":\"one\",");
    assert_eq!(s.storeys.unwrap().list.iter().map(|s| s.id).collect::<Vec<_>>(), [2]);
    assert!(s.from_plan.is_some());
    // The whole of them.
    let s = with("\"storeys\":{", "\"storeys\":[],\"x\":{");
    assert_eq!((s.exposure, s.from_plan.is_some(), s.storeys.is_none_or(|s| s.list.is_empty())), (-0.5, true, true));
    let s = with("\"last\":2", "\"last\":\"many\"");
    assert_eq!((s.exposure, s.from_plan.is_some(), s.storeys.is_none()), (-0.5, true, true));
    // The link to the plan, and not the storeys.
    let s = with("\"runs\":[", "\"runs\":7,\"x\":[");
    assert_eq!((s.exposure, s.from_plan.is_none(), s.storeys.is_some()), (-0.5, true, true));
    // Drawings from before have none.
    assert!(read(without.as_bytes(), "x.dxf").unwrap().scene3d.storeys.is_none());
}

#[test]
fn an_object_another_program_changed_counts_as_changed_by_hand() {
    let mut d = drawing(shapes());
    from_plan(&mut d);
    let first = d.model.iter().next().unwrap().handle;
    let bytes = save(&d, Version::R2018, false);
    // Moved with everything on it: what the plan gave is still known, where it was.
    let text = String::from_utf8(bytes).unwrap();
    let back = read(text.as_bytes(), "x.dxf").unwrap();
    let made = |d: &Drawing| d.scene3d.from_plan.as_ref().unwrap().made().find(|m| m.handle == first).cloned().unwrap();
    assert_eq!(made(&back), made(&d));
    // Its definition is another now: only that it is from the plan is known.
    let mut other = back.clone();
    other
        .modify_entity(first, |e| {
            if let EntityKind::Model3d(m) = &mut e.kind {
                m.shape = Shape3d::Sphere { radius: 2.0 };
            }
        })
        .unwrap();
    let packed = back.scene3d.from_plan.as_ref().unwrap().packed(&back).unpacked(&other);
    let one = packed.made().find(|m| m.handle == first).unwrap();
    assert!(one.base.is_none() && one.sources.len() == 2);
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

/// A ball of `n` by `2n` faces: what evaluating a rounded component gives.
fn ball(n: u32, r: f64) -> MeshData3d {
    let mut m = MeshData3d::default();
    let turn = |i: u32| (f64::from(i) / f64::from(n) * std::f64::consts::PI).sin_cos();
    for j in 0..=n {
        let (s, c) = turn(j);
        m.points.extend((0..2 * n).map(|i| [(s * turn(i).1 * r) as f32, (s * turn(i).0 * r) as f32, (r - c * r) as f32]));
    }
    for (j, i) in (0..n).flat_map(|j| (0..2 * n).map(move |i| (j, i))) {
        let (a, b) = (j * 2 * n + i, j * 2 * n + (i + 1) % (2 * n));
        m.triangles.extend([[a, b, b + 2 * n], [a, b + 2 * n, a + 2 * n]]);
    }
    m
}

/// A furnished house: 200 components of 12 kinds, turned and mirrored about, on two layers and in
/// groups.
fn house() -> Drawing {
    let mut d = Drawing::new_metric();
    d.layers.push(Layer { name: "A-WALL-3D".into(), ..Layer::default() });
    let mut handles = Vec::new();
    for i in 0..200usize {
        let kind = format!("chair.{}", i % 12);
        let mut m = model(i, Shape3d::Component { id: kind, params: BTreeMap::from([("w".into(), 400.0 + (i % 12) as f64)]) });
        m.category = [Category3d::Furniture, Category3d::Vegetation, Category3d::Lighting, Category3d::Appliance][i % 12 % 4];
        if i % 5 == 0 {
            m.placement = m.placement.mul(&Mat4 { m: [[-1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] });
        }
        if i % 7 == 0 {
            // Lying on its side.
            m.placement = m.placement.mul(&Mat4 { m: [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]] });
        }
        let common = if i % 2 == 0 { common_of() } else { Common { visible: i % 3 != 0, ..Common::default() } };
        handles.push(d.add(&Space::Model, common, EntityKind::Model3d(Box::new(m))).unwrap());
    }
    d.groups.push(Group { name: "DINING".into(), description: String::new(), selectable: true, members: handles[10..20].to_vec() });
    d
}

fn balls(m: &Model3d) -> Option<MeshData3d> {
    match &m.shape {
        Shape3d::Component { params, .. } => Some(ball(24, params.get("w")? / 2.0)),
        _ => None,
    }
}

fn save_detail(d: &Drawing, version: Version, binary: bool, detail: MeshDetail) -> Vec<u8> {
    write_with_detail(d, "x.dxf", &SaveOptions { version: Some(version), binary }, detail, Some(&balls)).unwrap()
}

/// Changes an ASCII file as another program would, tag by tag.
fn changed(bytes: &[u8], mut f: impl FnMut(&str, &mut Vec<bidcad_dxf::Tag>)) -> Vec<u8> {
    let tags = bidcad_dxf::parse(bytes).unwrap();
    let mut out: Vec<bidcad_dxf::Tag> = Vec::new();
    let mut one: Vec<bidcad_dxf::Tag> = Vec::new();
    for t in tags.into_iter().chain([bidcad_dxf::Tag::s(0, "")]) {
        if t.code == 0 && !one.is_empty() {
            let kind = one[0].str().to_string();
            f(&kind, &mut one);
            out.append(&mut one);
        }
        one.push(t);
    }
    bidcad_dxf::write_ascii_as(&out, true).into_bytes()
}

#[test]
fn repeated_objects_are_written_once_and_come_back_exactly() {
    let d = house();
    let before = models(&d);
    let ids = |d: &Drawing| d.model.iter().map(|e| e.handle).collect::<Vec<_>>();
    for version in [Version::R2000, Version::R2004, Version::R2007, Version::R2010, Version::R2013, Version::R2018] {
        for (detail, limit) in [
            (MeshDetail::Boxes, if version < Version::R2010 { 720_000 } else { 400_000 }),
            (MeshDetail::Light, if version < Version::R2010 { 1_600_000 } else { 800_000 }),
            (MeshDetail::Full, 8_000_000),
        ] {
            for binary in [false, true] {
                let what = format!("{version} {detail:?} binary={binary}");
                let bytes = save_detail(&d, version, binary, detail);
                assert!(bytes.len() < limit, "{what}: {} bytes", bytes.len());
                assert_eq!(records(&bytes, "INSERT"), if detail == MeshDetail::Boxes { 0 } else { 200 }, "{what}");
                let back = read(&bytes, "x.dxf").unwrap();
                assert!(models(&back) == before, "{what}");
                assert_eq!((ids(&back), &back.groups, back.blocks.len()), (ids(&d), &d.groups, d.blocks.len()), "{what}");
                assert!(back.skipped_records.is_empty() && back.read_notes.is_empty(), "{what}: {:?}", back.read_notes);
                assert!(
                    save_detail(&back, version, binary, detail) == save_detail(&read(&bytes, "x.dxf").unwrap(), version, binary, detail),
                    "{what}"
                );
            }
        }
    }
}

#[test]
fn boxes_never_ask_for_the_triangles() {
    let asked = |_: &Model3d| -> Option<MeshData3d> { panic!("evaluated") };
    let d = house();
    let o = SaveOptions { version: None, binary: false };
    let bytes = write_with_detail(&d, "x.dxf", &o, MeshDetail::Boxes, Some(&asked)).unwrap();
    assert!(models(&read(&bytes, "x.dxf").unwrap()) == models(&d));
}

/// Another program moves, turns and mirrors a block reference by its own fields.
#[test]
fn a_repeated_object_moved_elsewhere_is_where_it_was_put() {
    let d = house();
    let before = models(&d);
    for version in [Version::R2000, Version::R2018] {
        let moved = changed(&save_detail(&d, version, false, MeshDetail::Light), |kind, t| {
            if kind == "INSERT" {
                for t in t.iter_mut().filter(|t| t.code < 1000) {
                    match t.code {
                        10 => *t = bidcad_dxf::Tag::f(10, t.f64() + 5000.0),
                        41 => *t = bidcad_dxf::Tag::f(41, t.f64() * 2.0),
                        _ => {}
                    }
                }
            }
        });
        let back = models(&read_dxf(&moved).unwrap());
        for (i, ((_, a), (_, b))) in back.iter().zip(&before).enumerate() {
            assert_eq!((&a.shape, &a.name, &a.info), (&b.shape, &b.name, &b.info));
            if i % 7 == 0 {
                // Its own plane is another one: only that it moved is certain here.
                assert!((a.origin() - b.origin()).len() > 4999.0);
                continue;
            }
            assert!((a.origin() - b.origin() - v(5000.0, 0.0, 0.0)).len() < 1e-6, "{i}");
            let wide = |m: &Model3d, p: Vec3| (m.placement.apply(p) - m.origin()).len();
            assert!((wide(a, v(1.0, 0.0, 0.0)) - 2.0).abs() < 1e-9 && (wide(a, v(0.0, 1.0, 0.0)) - 1.0).abs() < 1e-9, "{i}");
        }
        assert_eq!(back.len(), 200);
    }
}

/// Another program keeps only what it knows: the objects are plain meshes that share triangles.
#[test]
fn a_repeated_object_without_its_definition_is_a_mesh() {
    let d = house();
    for version in [Version::R2000, Version::R2018] {
        let bytes = changed(&save_detail(&d, version, false, MeshDetail::Light), |_, t| {
            if let Some(i) = t.iter().position(|t| t.code == 1001) {
                t.truncate(i);
            }
        });
        let back = read_dxf(&bytes).unwrap();
        assert_eq!(back.blocks.len(), d.blocks.len());
        assert_eq!(back.read_notes, ["200 3D objects lost their definition in another program: they were read as plain meshes."]);
        let mut shared = std::collections::HashSet::new();
        for ((e, (c, m)), (o, old)) in back.model.iter().zip(models(&back)).zip(models(&d)) {
            assert_eq!((&c, e.handle), (&o, e.handle));
            let Shape3d::Mesh { mesh } = &m.shape else { panic!("{m:?}") };
            shared.insert(Arc::as_ptr(mesh));
            // The middle of the ball is where it was.
            let Shape3d::Component { params, .. } = &old.shape else { panic!() };
            let r = params["w"] / 2.0;
            let c = old.placement.apply(v(0.0, 0.0, r));
            for p in &mesh.points {
                let p = m.placement.apply(v(p[0].into(), p[1].into(), p[2].into()));
                assert!(((p - c).len() - r).abs() < 0.05, "{version}: {p:?}");
            }
        }
        assert_eq!(shared.len(), 12);
        // The next save writes them once again.
        let again = save_detail(&back, version, false, MeshDetail::Light);
        assert!(again.len() < 3_000_000, "{}", again.len());
        assert!(models(&read_dxf(&again).unwrap()) == models(&back));
    }
}

/// Imported meshes are written once however many copies there are, definition included.
#[test]
fn copies_of_a_large_mesh_share_it_in_the_file() {
    let mesh = Arc::new(sheet(40));
    let mut d = Drawing::new_metric();
    for i in 0..20 {
        d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(model(i, Shape3d::Mesh { mesh: mesh.clone() })))).unwrap();
    }
    let one = {
        let mut d = Drawing::new_metric();
        d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(model(0, Shape3d::Mesh { mesh })))).unwrap();
        save(&d, Version::R2018, false).len()
    };
    let bytes = save(&d, Version::R2018, false);
    assert!(bytes.len() < one + 40_000, "{} against {one} for one", bytes.len());
    let back = read(&bytes, "x.dxf").unwrap();
    assert!(models(&back) == models(&d));
    let shared: std::collections::HashSet<_> =
        models(&back).iter().filter_map(|(_, m)| if let Shape3d::Mesh { mesh } = &m.shape { Some(Arc::as_ptr(mesh)) } else { None }).collect();
    assert_eq!(shared.len(), 1, "one copy in memory");
    // A program that drops the record of large definitions leaves the meshes.
    let lost = changed(&bytes, |kind, t| {
        if kind == "XRECORD" {
            t.retain(|t| t.code != 1)
        }
    });
    let lost = read_dxf(&lost).unwrap();
    assert_eq!(lost.read_notes, ["The definitions of 20 3D objects are damaged: they were read as plain meshes."]);
    assert!(models(&lost).iter().all(|(_, m)| matches!(&m.shape, Shape3d::Mesh { mesh } if mesh.triangles.len() > 60)));
}

/// A name of ours in the user's drawing is respected.
#[test]
fn blocks_of_the_user_keep_their_names() {
    let mut d = house();
    let mut b = Block::new("BIDCAD_3D_1");
    b.entities.push(Entity {
        handle: d.new_handle(),
        common: Common::default(),
        kind: EntityKind::Line(Line { a: Vec3::ZERO, b: v(1.0, 1.0, 0.0) }),
    });
    d.blocks.insert("BIDCAD_3D_1".into(), Arc::new(b));
    let i = Insert {
        block: "BIDCAD_3D_1".into(),
        insert: v(3.0, 4.0, 0.0),
        scale: v(1.0, 1.0, 1.0),
        rotation: 0.5,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    };
    d.add(&Space::Model, Common::default(), EntityKind::Insert(i)).unwrap();
    let back = read(&save_detail(&d, Version::R2018, false, MeshDetail::Light), "x.dxf").unwrap();
    assert_eq!((back.blocks.keys().collect::<Vec<_>>(), models(&back)), (d.blocks.keys().collect(), models(&d)));
    assert_eq!(back.model.iter().last().unwrap().kind, d.model.iter().last().unwrap().kind);
}

#[test]
fn hostile_references_to_repeated_meshes_never_panic() {
    let block =
        |body: &str| format!("0 SECTION 2 BLOCKS 0 BLOCK 2 BIDCAD_3D_1 70 0 10 1e300 20 0 30 0 {body} 0 ENDBLK 0 ENDSEC 0 SECTION 2 ENTITIES");
    let tri = "0 MESH 92 3 10 0 20 0 30 0 10 1 20 0 30 0 10 0 20 1 30 0 93 4 90 3 90 0 90 1 90 2";
    let refs = [
        "0 INSERT 100 AcDbBlockReference 2 BIDCAD_3D_1",
        "0 INSERT 5 10 100 AcDbBlockReference 2 bidcad_3d_1 10 1e308 20 nan 30 -1e308 41 1e300 42 0 43 -1e-300 50 1e300",
        "0 INSERT 5 10 100 AcDbBlockReference 2 BIDCAD_3D_1 210 0 220 0 230 0",
        "0 INSERT 5 10 100 AcDbBlockReference 2 BIDCAD_3D_1 70 32767 71 32767 44 1 45 1",
        "0 INSERT 5 10 100 AcDbBlockReference 2 BIDCAD_3D_1 1001 BIDCAD 1000 MODEL3D 1002 { 1000 {} 1002 }",
        "0 INSERT 5 10 100 AcDbBlockReference 2 BIDCAD_3D_9 1001 BIDCAD 1000 MODEL3DREF 1002 { 1000 10 1000 {} 1002 }",
        "0 INSERT 5 10 100 AcDbBlockReference 2 BIDCAD_3D_1 66 1 0 ATTRIB 2 A 1 B 0 SEQEND",
    ];
    for body in [tri, "", "0 INSERT 2 BIDCAD_3D_1", &format!("{tri} {tri}"), "0 MESH 92 0 93 0 1001 BIDCAD 1000 MODEL3DSHOWN"] {
        for r in refs {
            let text = format!("{} {r} 0 ENDSEC 0 EOF", block(body)).split_whitespace().collect::<Vec<_>>().join("\n");
            let Ok(d) = read_dxf(text.as_bytes()) else { continue };
            let _ = bidcad_render::build(&d, &Space::Model, &bidcad_render::Options::default());
            let _ = d.extents(&Space::Model);
            assert!(models(&d).iter().all(|(_, m)| m.placement.m.iter().flatten().all(|v| v.is_finite())));
            let _ = save(&d, Version::R2018, false);
        }
    }
    // A whole file cut short anywhere, and with single damaged characters.
    let text = save_detail(&house(), Version::R2018, false, MeshDetail::Light);
    for n in 0..120usize {
        let at = text.len() / 121 * (n + 1);
        let _ = read_dxf(&text[..at]);
        let mut bad = text.clone();
        bad[at] = b'9';
        if let Ok(d) = read_dxf(&bad) {
            assert!(models(&d).iter().all(|(_, m)| m.placement.m.iter().flatten().all(|v| v.is_finite())));
        }
    }
}

/// The DWG converter carries the shared blocks and the references with their definitions.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dwg_keeps_repeated_objects() {
    let d = house();
    for version in [Version::R2004, Version::R2010, Version::R2018] {
        let o = SaveOptions { version: Some(version), binary: false };
        let bytes = write_with_detail(&d, "x.dwg", &o, MeshDetail::Light, Some(&balls)).unwrap();
        let back = read(&bytes, "x.dwg").unwrap();
        assert!(models(&back) == models(&d), "{version}: {} of {}, {:?}", models(&back).len(), models(&d).len(), back.read_notes);
    }
}

/// Twenty people of one figure, in five sizes and on both sides, and four who stand scaled.
fn crowd() -> Drawing {
    let mut d = Drawing::new_metric();
    for i in 0..24usize {
        let params = [("h", 1550.0 + 80.0 * (i % 5) as f64), ("w", 470.0), ("mirror", (i % 2) as f64)].map(|(n, v)| (n.to_string(), v)).into();
        let mut m = model(i, Shape3d::Component { id: "person.walking".into(), params });
        m.category = Category3d::Generic;
        if i >= 20 {
            m.placement = m.placement.mul(&Mat4 { m: [[1.2, 0.0, 0.0, 0.0], [0.0, 1.2, 0.0, 0.0], [0.0, 0.0, 1.2, 0.0], [0.0, 0.0, 0.0, 1.0]] });
        }
        d.add(&Space::Model, common_of(), EntityKind::Model3d(Box::new(m))).unwrap();
    }
    d
}

fn save_crowd(d: &Drawing, version: Version, detail: MeshDetail) -> Vec<u8> {
    let mesh = |m: &Model3d| bidcad_scene::evaluate(d, m).ok();
    write_with_detail(d, "x.dxf", &SaveOptions { version: Some(version), binary: false }, detail, Some(&mesh)).unwrap()
}

/// The box around the triangles, and what they enclose: less than nothing when they look inside.
fn measure(points: &[Vec3], tris: &[[u32; 3]]) -> ([f64; 6], f64) {
    let b = points.iter().fold([f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN], |b, p| {
        [b[0].min(p.x), b[1].min(p.y), b[2].min(p.z), b[3].max(p.x), b[4].max(p.y), b[5].max(p.z)]
    });
    let at = v((b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0, (b[2] + b[5]) / 2.0);
    let volume = tris.iter().map(|t| t.map(|i| points[i as usize] - at)).map(|[a, b, c]| a.dot(b.cross(c)) / 6.0).sum();
    (b, volume)
}

#[test]
fn people_of_every_size_share_their_triangles_in_the_file() {
    let d = crowd();
    for version in [Version::R2000, Version::R2018] {
        for detail in [MeshDetail::Light, MeshDetail::Full] {
            let bytes = save_crowd(&d, version, detail);
            // Two figures, as the scaled ones need finer triangles; ten forms of the first, four of the other.
            let meshes = records(&bytes, "MESH") + records(&bytes, "POLYLINE");
            assert_eq!((meshes, records(&bytes, "INSERT")), (2, 24 + 10 + 4), "{version} {detail:?}");
            let back = read_dxf(&bytes).unwrap();
            assert!(models(&back) == models(&d), "{version} {detail:?}");
            assert!(back.blocks.len() == d.blocks.len() && back.read_notes.is_empty() && back.skipped_records.is_empty(), "{:?}", back.read_notes);
        }
    }
    // One who is changed is only another one.
    let mut d = read_dxf(&save_crowd(&d, Version::R2018, MeshDetail::Light)).unwrap();
    let first = d.model.iter().next().unwrap().handle;
    d.model.modify(first, |e| {
        let EntityKind::Model3d(m) = &mut e.kind else { panic!() };
        let Shape3d::Component { params, .. } = &mut m.shape else { panic!() };
        params.insert("hair".into(), 3.0);
    });
    let bytes = save_crowd(&d, Version::R2018, MeshDetail::Light);
    assert_eq!(records(&bytes, "MESH"), 3);
    assert!(models(&read_dxf(&bytes).unwrap()) == models(&d));
}

/// What another program shows is everyone in the right size and place, facing out: read back without the
/// definitions, moved ones where they were moved to.
#[test]
fn people_without_their_definition_keep_size_side_and_place() {
    let d = crowd();
    for version in [Version::R2000, Version::R2018] {
        for by in [0.0, 5000.0] {
            let bytes = changed(&save_crowd(&d, version, MeshDetail::Light), |kind, t| {
                if let Some(i) = t.iter().position(|t| t.code == 1001) {
                    t.truncate(i);
                    // Only those of the drawing: the forms in the blocks stay.
                    if kind == "INSERT" {
                        t.iter_mut().filter(|t| t.code == 10).for_each(|t| *t = bidcad_dxf::Tag::f(10, t.f64() + by));
                    }
                }
            });
            let back = read_dxf(&bytes).unwrap();
            assert_eq!(back.blocks.len(), d.blocks.len(), "{version}");
            let mut shared = std::collections::HashSet::new();
            for (e, old) in back.model.iter().zip(d.model.iter()) {
                let (EntityKind::Model3d(m), EntityKind::Model3d(old)) = (&e.kind, &old.kind) else { panic!("{:?}", e.kind) };
                let Shape3d::Mesh { mesh } = &m.shape else { panic!("{m:?}") };
                shared.insert(Arc::as_ptr(mesh));
                let own = bidcad_scene::evaluate(&d, old).unwrap();
                let points =
                    |m: &Mat4, p: &[[f32; 3]]| -> Vec<Vec3> { p.iter().map(|p| m.apply(v(p[0].into(), p[1].into(), p[2].into()))).collect() };
                let side = |m: &Mat4| if m.m[0][0] * m.m[1][1] - m.m[0][1] * m.m[1][0] < 0.0 { -1.0 } else { 1.0 };
                let (a, inside) = measure(&points(&m.placement, &mesh.points), &mesh.triangles);
                let (b, real) = measure(&points(&old.placement, &own.points), &own.triangles);
                let (inside, real) = (inside * side(&m.placement), real * side(&old.placement));
                assert!(inside > 0.0 && (inside - real).abs() < 0.1 * real, "{version}: {inside} of {real}");
                for (i, (a, b)) in a.iter().zip(b).enumerate() {
                    let b = if i % 3 == 0 { b + by } else { b };
                    assert!((a - b).abs() < 12.0, "{version}: side {i} at {a} and not {b}");
                }
            }
            assert_eq!(shared.len(), 2);
        }
    }
}

/// Widths and bulges of 0 are left out of the definition, and nothing else: not even a name that looks the same.
#[test]
fn definitions_without_zeros_come_back_exactly() {
    let mut p = profile();
    p.outer[1] = PolyVertex { p: Vec2::new(400.0, 0.0), bulge: 0.0, start_width: 0.05, end_width: -0.0 };
    let mut m = model(0, Shape3d::Extrude { profile: p, height: 100.0, taper: 0.0 });
    m.name = r#"a,"bulge":0.0,"end_width":0.0}"#.into();
    let mut d = Drawing::new_metric();
    d.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    let bytes = save(&d, Version::R2018, false);
    assert!(models(&read_dxf(&bytes).unwrap()) == models(&d));
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.matches(r#""start_width":"#).count(), 1, "only the one that has a width");
}
