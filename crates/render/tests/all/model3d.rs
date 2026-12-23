//! 3D objects in the display list of the plan.

use std::sync::Arc;

use bidcad_color::{Color, Rgb};
use bidcad_doc::{
    Block, Category3d, Common, Drawing, Entity, EntityKind, Handle, Insert, LightKind, Line, Lineweight, Model3d, Opening3d, OpeningKind, Shape3d,
    Space, Viewport, WallSide,
};
use bidcad_geom::{Bounds2, Mat4, PolyVertex, Vec2, Vec3};
use bidcad_render::{ContextChange, DPrim, DisplayList, Kind, Options, SpaceBuild, build, build_entities, context_change, layer_deps};

fn metres() -> Drawing {
    let mut d = Drawing::new_metric();
    d.header.set_i64("INSUNITS", 6);
    d
}

fn object(c: Category3d, shape: Shape3d) -> Model3d {
    Model3d::new("Thing", c, shape)
}

fn wall(a: (f64, f64), b: (f64, f64), openings: Vec<Opening3d>) -> Model3d {
    let path = [a, b].map(|(x, y)| PolyVertex::new(Vec2::new(x, y))).to_vec();
    object(Category3d::Wall, Shape3d::Wall { path, closed: false, thickness: 0.2, height: 2.8, side: WallSide::Center, openings })
}

fn put(d: &mut Drawing, layer: &str, m: Model3d) -> Handle {
    d.ensure_layer(layer);
    d.add(&Space::Model, Common { layer: layer.into(), ..Common::default() }, EntityKind::Model3d(Box::new(m))).unwrap()
}

fn plan(d: &Drawing) -> DisplayList {
    build(d, &Space::Model, &Options { lineweights: true, ..Options::default() })
}

fn fill_area(l: &DisplayList) -> f64 {
    let tris = l.prims.iter().filter(|p| p.kind == Kind::Tris).flat_map(|p| l.tris[p.start as usize..(p.start + p.len) as usize].as_chunks::<3>().0);
    tris.map(|t| {
        let [a, b, c] = *t;
        ((b - a).cross(c - a) / 2.0).abs()
    })
    .sum()
}

/// Everything that is drawn, so that lists can be compared whatever their order in memory.
fn content(l: &DisplayList) -> Vec<String> {
    let one = |p: &DPrim| {
        let r = p.start as usize..(p.start + p.len) as usize;
        let points = if p.kind == Kind::Tris { &l.tris[r] } else { &l.verts[r] };
        format!("{:?} {:?} {:?} {} {} {points:?}", p.handle, p.kind, p.color, p.lw, p.transparency)
    };
    l.prims.iter().map(one).collect()
}

#[test]
fn walls_take_the_colour_and_lineweight_of_their_layer() {
    let mut d = metres();
    let h = put(&mut d, "WALLS", wall((0.0, 0.0), (5.0, 0.0), vec![]));
    let l = d.layer_mut("WALLS").unwrap();
    (l.color, l.lineweight) = (Color::Index(1), Lineweight::from_dxf(50));
    let l = plan(&d);
    assert!(!l.prims.is_empty() && l.prims.iter().all(|p| p.handle == h && p.color == Rgb(255, 0, 0)));
    assert!((fill_area(&l) - 1.0).abs() < 1e-6);
    let (fill, lines): (Vec<&DPrim>, Vec<&DPrim>) = l.prims.iter().partition(|p| p.kind == Kind::Tris);
    assert!(fill.iter().all(|p| p.transparency > 40), "walls look grey");
    assert!(lines.iter().all(|p| (p.lw - 0.5).abs() < 1e-6 && p.transparency == 0));
    assert!((l.bounds.width() - 5.0).abs() < 1e-6 && (l.bounds.height() - 0.2).abs() < 1e-6);
    // FILLMODE off, as for hatches and wide polylines.
    d.header.set_i64("FILLMODE", 0);
    assert_eq!(fill_area(&plan(&d)), 0.0);
    // A layer that is off.
    d.layer_mut("WALLS").unwrap().on = false;
    assert!(plan(&d).prims.is_empty());
}

#[test]
fn doors_are_thinner_and_overhead_things_dashed() {
    let mut d = metres();
    let door = Opening3d { kind: OpeningKind::Door, offset: 1.0, width: 0.9, height: 2.1, ..Opening3d::default() };
    put(&mut d, "0", wall((0.0, 0.0), (5.0, 0.0), vec![door]));
    d.layer_mut("0").unwrap().lineweight = Lineweight::from_dxf(50);
    let l = plan(&d);
    assert!(l.prims.iter().any(|p| (p.lw - 0.25).abs() < 1e-6) && l.prims.iter().any(|p| (p.lw - 0.5).abs() < 1e-6));
    let mut d = metres();
    let mut m = object(Category3d::Furniture, Shape3d::Box { size: Vec3::new(1.8, 0.3, 0.7) });
    let whole = {
        put(&mut d, "0", m.clone());
        plan(&d).prims.len()
    };
    m.placement.m[2][3] = 1.4;
    let mut d = metres();
    let h = put(&mut d, "0", m);
    // Dashes of 12 cm and gaps of 6 cm.
    let dashes = plan(&d).prims.len();
    assert!(whole == 1 && dashes > 15, "{dashes}");
    // With a linetype of its own there are no dashes on top.
    d.linetypes.extend(bidcad_doc::library::standard_linetypes());
    d.modify_entity(h, |e| e.common.linetype = "DASHED".into()).unwrap();
    assert!(plan(&d).prims.len() < dashes);
}

#[test]
fn lights_are_not_plotted() {
    let mut d = metres();
    let light = Shape3d::Light { kind: LightKind::Point, power: 9.0, color: [1.0; 3], size: Vec2::ZERO, angle: 0.0, blend: 0.0 };
    put(&mut d, "0", object(Category3d::Lighting, light));
    assert!(!plan(&d).prims.is_empty());
    let paper = bidcad_render::build_plot(&d, &Space::Model, &Options::default());
    assert!(paper.prims.is_empty());
}

#[test]
fn objects_in_blocks_follow_their_reference() {
    let mut d = metres();
    let mut blk = Block::new("ROOM");
    for m in [wall((0.0, 0.0), (4.0, 0.0), vec![]), wall((4.0, 0.0), (4.0, 3.0), vec![])] {
        blk.entities.push(Entity::new(d.new_handle(), EntityKind::Model3d(Box::new(m))));
    }
    d.blocks.insert("ROOM".into(), Arc::new(blk));
    let ins = Insert {
        block: "ROOM".into(),
        insert: Vec3::new(10.0, 0.0, 0.0),
        scale: Vec3::new(1.0, 1.0, 1.0),
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 2,
        rows: 1,
        col_spacing: 6.0,
        row_spacing: 0.0,
    };
    let h = d.add(&Space::Model, Common { color: Color::Index(3), ..Common::default() }, EntityKind::Insert(ins)).unwrap();
    let l = plan(&d);
    // Joined inside the block: the corner is there once.
    assert!((fill_area(&l) - 2.0 * (4.0 + 3.0) * 0.2).abs() < 1e-3, "{}", fill_area(&l));
    assert!(l.prims.iter().all(|p| p.handle == h));
    assert!((l.bounds.min.x - 10.0).abs() < 1e-3 && (l.bounds.max.x - 20.1).abs() < 1e-3, "{:?}", l.bounds);
}

#[test]
fn a_preview_is_drawn_by_itself() {
    let mut d = metres();
    put(&mut d, "0", wall((0.0, 0.0), (5.0, 0.0), vec![]));
    let mut e = Entity::new(Handle(0), EntityKind::Model3d(Box::new(wall((2.0, 0.0), (2.0, 3.0), vec![]))));
    e.common.layer = "0".into();
    let l = build_entities(&d, &[e], &Options::default());
    assert!((fill_area(&l) - 0.6).abs() < 1e-6);
}

/// Parts that are kept after an edit are what they would be if they were made again.
#[test]
fn kept_parts_are_exact_when_neighbours_change() {
    let mut d = metres();
    let first = put(&mut d, "A", wall((0.0, 0.0), (5.0, 0.0), vec![]));
    for i in 0..3000 {
        let y = 10.0 + f64::from(i);
        let p = |x: f64| Vec3::new(x, y, 0.0);
        d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: p(0.0), b: p(1.0) })).unwrap();
    }
    let last = put(&mut d, "B", wall((2.0, 0.0), (2.0, 3.0), vec![]));
    let opts = Options::default();
    let parts = |d: &Drawing| -> Vec<(usize, Vec<String>, bidcad_render::LayerDeps)> {
        let b = SpaceBuild::new(d, &Space::Model, &opts);
        d.model.chunk_slices().map(|(k, ents)| (k, content(&b.part(ents, 0, 0)), layer_deps(ents))).collect()
    };
    let old = parts(&d);
    assert!(old.len() > 2);
    let check = |name: &str, e: &Drawing, stale: usize| {
        let change = context_change(&d, e, &Space::Model);
        let mut touched = 0;
        for (k, now, deps) in parts(e) {
            let Some((_, before, _)) = old.iter().find(|o| o.0 == k) else { continue };
            let again = match &change {
                ContextChange::Same => false,
                ContextChange::Layers(ch) => ch.touches(&deps),
                ContextChange::Other => true,
            };
            touched += usize::from(again);
            assert!(again || *before == now, "{name}: a stale part was kept");
        }
        assert_eq!(touched, stale, "{name}");
    };
    // The other wall moves, goes, or its layer is turned off.
    let mut e = d.clone();
    e.modify_entity(last, |e| e.kind = EntityKind::Model3d(Box::new(wall((3.0, 0.0), (3.0, 3.0), vec![])))).unwrap();
    check("moved", &e, 1);
    let mut e = d.clone();
    e.remove_entity(last);
    check("removed", &e, 1);
    let mut e = d.clone();
    e.layer_mut("B").unwrap().on = false;
    check("off", &e, 2);
    // Something else changes: the walls stay.
    let mut e = d.clone();
    e.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::Z })).unwrap();
    check("a line", &e, 0);
    let mut e = d.clone();
    e.scene3d.sun_strength *= 0.5;
    check("the sun", &e, 0);
    assert_ne!(first, last);
}

#[test]
fn viewports_show_what_reaches_into_them() {
    let mut d = metres();
    // Its outline is a point, its symbol is not.
    let id = "nothing.like.this".into();
    let mut m = object(Category3d::Furniture, Shape3d::Component { id, params: Default::default() });
    m.placement = Mat4 { m: [[1., 0., 0., 3.], [0., 1., 0., 3.], [0., 0., 1., 0.], [0., 0., 0., 1.]] };
    put(&mut d, "0", m);
    put(&mut d, "0", wall((0.0, 0.0), (5.0, 0.0), vec![]));
    put(&mut d, "0", wall((500.0, 0.0), (505.0, 0.0), vec![]));
    let paper = d.layouts.first().map(|l| Space::Paper(l.name.clone())).unwrap();
    let vp = Viewport {
        center: Vec3::new(50.0, 50.0, 0.0),
        width: 80.0,
        height: 80.0,
        view_center: Vec2::new(2.5, 1.5),
        view_height: 8.0,
        id: 2,
        locked: false,
        frozen_layers: Vec::new(),
        layer_colors: Vec::new(),
        clip: None,
        on: true,
    };
    d.add(&paper, Common::default(), EntityKind::Viewport(vp)).unwrap();
    let l = build(&d, &paper, &Options::default());
    let inside: Vec<_> = l.prims.iter().filter(|p| p.handle == bidcad_render::VIEWPORT_CONTENT).collect();
    let mut b = Bounds2::EMPTY;
    for p in &inside {
        let list = if p.kind == Kind::Tris { &l.tris } else { &l.verts };
        list[p.start as usize..(p.start + p.len) as usize].iter().for_each(|v| b.add(*v));
    }
    // 10 mm of paper for every metre: the wall, and something for the object at (3, 3).
    assert!((b.width() - 50.0).abs() < 0.1 && b.height() > 30.0, "{b:?}");
}

/// Leaning back by `turn` about its lower edge, at a point of the plan.
fn tilted(x: f64, y: f64, turn: f64) -> Mat4 {
    let (s, c) = turn.sin_cos();
    Mat4 { m: [[1.0, 0.0, 0.0, x], [0.0, c, -s, y], [0.0, s, c, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}

/// Plates that lean, each of its own size: their symbols take time. 100 m apart.
fn leaning(n: usize) -> Drawing {
    let mut d = metres();
    for i in 0..n {
        let mut m = object(Category3d::Decoration, Shape3d::Box { size: Vec3::new(2.0 + i as f64 * 0.01, 1.0, 0.1) });
        m.placement = tilted(i as f64 * 100.0, 0.0, 0.7);
        put(&mut d, "0", m);
    }
    d
}

#[test]
fn symbols_are_only_worked_out_where_they_show() {
    let d = leaning(20);
    let window = Some(Bounds2::new(Vec2::new(-10.0, -10.0), Vec2::new(410.0, 10.0)));
    let wanted = |pixel: f64, view: Option<Bounds2>| {
        let o = Options { tolerance: pixel / 2.0, min_dash: pixel * 2.0, view, ..Options::default() };
        let (l, later) = bidcad_scene::outlines_first(|| SpaceBuild::new(&d, &Space::Model, &o).part(d.model.iter(), 0, 0));
        // Nothing is ever missing.
        let drawn: std::collections::HashSet<Handle> = l.prims.iter().map(|p| p.handle).collect();
        assert_eq!(drawn.len(), 20);
        (later.len(), l.windowed)
    };
    assert_eq!(wanted(0.01, None), (20, false));
    assert_eq!(wanted(0.01, window), (5, true), "the others are outside the view");
    assert_eq!(wanted(4.0, None), (0, false), "all of them are dots");
    // Plots and exports show everything.
    let (_, later) = bidcad_scene::outlines_first(|| bidcad_render::build_plot(&d, &Space::Model, &Options::default()));
    assert_eq!(later.len(), 20);
}
