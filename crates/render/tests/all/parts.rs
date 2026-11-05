//! A space built one entity-store chunk at a time (`SpaceBuild::part`, what the canvas caches per
//! chunk) is exactly the list `build` returns, and `same_context` says when a part stays valid.

use std::sync::Arc;

use bidcad_color::Color;
use bidcad_doc::{Block, Common, Drawing, Entity, EntityKind, Handle, Hatch, HatchLoop, Insert, Line, Space, Viewport, Wipeout};
use bidcad_geom::{PolyVertex, Vec2, Vec3};
use bidcad_render::{DisplayList, Options, SpaceBuild, build, same_context, viewports_in};

fn v3(x: f64, y: f64) -> Vec3 {
    Vec3::new(x, y, 0.0)
}

fn square(x: f64, y: f64, s: f64) -> Vec<PolyVertex> {
    [(0.0, 0.0), (s, 0.0), (s, s), (0.0, s)].iter().map(|&(dx, dy)| PolyVertex::new(Vec2::new(x + dx, y + dy))).collect()
}

fn hatch(x: f64, y: f64, solid: bool) -> EntityKind {
    EntityKind::Hatch(Hatch {
        pattern: if solid { "SOLID".into() } else { "ANSI31".into() },
        solid,
        loops: vec![HatchLoop { vertices: square(x, y, 3.0), outer: true, sources: Vec::new() }],
        scale: 1.0,
        angle: 0.0,
        associative: false,
        style: 0,
        elevation: 0.0,
        gradient: None,
        origin: Vec2::ZERO,
        background: None,
        pattern_lines: Vec::new(),
    })
}

/// `n` objects of many kinds (lines on a dashed layer, circles, text, hatches, wipeouts, block
/// references, points) spread over a grid: several entity-store chunks.
fn varied(n: usize) -> Drawing {
    let mut d = Drawing::new_imperial();
    d.linetypes.extend(bidcad_doc::library::standard_linetypes());
    d.ensure_layer("DASH");
    if let Some(l) = d.layer_mut("DASH") {
        l.linetype = "DASHED".into();
        l.color = Color::Index(3);
    }
    let mut blk = Block::new("CROSS");
    blk.entities.push(Entity::new(d.new_handle(), EntityKind::Line(Line { a: v3(-1.0, 0.0), b: v3(1.0, 0.0) })));
    blk.entities.push(Entity::new(d.new_handle(), EntityKind::Line(Line { a: v3(0.0, -1.0), b: v3(0.0, 1.0) })));
    d.blocks.insert("CROSS".into(), Arc::new(blk));
    for i in 0..n {
        let (x, y) = ((i % 60) as f64 * 5.0, (i / 60) as f64 * 5.0);
        let kind = match i % 9 {
            0 => EntityKind::Line(Line { a: v3(x, y), b: v3(x + 4.0, y + 3.0) }),
            1 => EntityKind::Circle(bidcad_doc::Circle { center: v3(x, y), radius: 1.5 }),
            2 => EntityKind::Text(bidcad_doc::Text {
                insert: v3(x, y),
                align_pt: None,
                height: 1.0,
                value: format!("T{i}"),
                rotation: 0.0,
                width_factor: 1.0,
                oblique: 0.0,
                style: "Standard".into(),
                halign: Default::default(),
                valign: Default::default(),
            }),
            3 => hatch(x, y, i % 2 == 0),
            4 => EntityKind::Wipeout(Wipeout { boundary: square(x, y, 2.0).iter().map(|v| v.p).collect() }),
            5 => EntityKind::Insert(Insert {
                block: "CROSS".into(),
                insert: v3(x, y),
                scale: Vec3::new(1.0, 1.0, 1.0),
                rotation: 0.3,
                attribs: Vec::new(),
                cols: 1,
                rows: 1,
                col_spacing: 0.0,
                row_spacing: 0.0,
            }),
            6 => EntityKind::Point(bidcad_doc::Point { p: v3(x, y), angle: 0.0 }),
            _ => EntityKind::Line(Line { a: v3(x, y + 1.0), b: v3(x + 4.0, y + 1.0) }),
        };
        let common = if i % 4 == 0 { Common { layer: "DASH".into(), ..Default::default() } } else { Common::default() };
        d.add(&Space::Model, common, kind).unwrap();
    }
    d
}

/// The parts of `space` built chunk by chunk and laid end to end.
fn by_parts(d: &Drawing, space: &Space, opts: &Options) -> (DisplayList, usize) {
    let sb = SpaceBuild::new(d, space, opts);
    let mut out = DisplayList { sheet: sb.sheet(), ..Default::default() };
    let (mut expanded, mut viewports, mut parts) = (0usize, 0usize, 0usize);
    for (_, ents) in d.space(space).unwrap().chunk_slices() {
        let p = sb.part(ents, expanded, viewports);
        expanded += p.expanded;
        viewports += viewports_in(ents);
        out.append(p);
        parts += 1;
    }
    (out, parts)
}

fn assert_same(a: &DisplayList, b: &DisplayList) {
    assert_eq!(a.prims, b.prims);
    assert_eq!(a.verts, b.verts);
    assert_eq!(a.tris, b.tris);
    assert_eq!(a.bounds, b.bounds);
    assert_eq!(a.expanded, b.expanded);
    assert_eq!(a.sheet, b.sheet);
    assert_eq!(a.pens, b.pens);
}

#[test]
fn chunk_parts_laid_end_to_end_are_the_whole_list() {
    let d = varied(3000);
    let opts = Options {
        tolerance: 0.05,
        min_dash: 0.1,
        view_height: 200.0,
        view: Some(bidcad_geom::Bounds2::new(v3(0.0, 0.0).xy(), v3(150.0, 150.0).xy())),
        ..Default::default()
    };
    let whole = build(&d, &Space::Model, &opts);
    let (parts, n) = by_parts(&d, &Space::Model, &opts);
    assert!(n >= 3, "several chunks: {n}");
    assert!(whole.prims.len() > 3000);
    assert_same(&whole, &parts);
}

#[test]
fn layout_parts_with_viewports_are_the_whole_list() {
    let mut d = varied(200);
    let paper = Space::Paper("Layout1".into());
    for k in 0..3 {
        let vp = Viewport {
            center: v3(3.0 + f64::from(k) * 3.0, 4.0),
            width: 2.5,
            height: 3.0,
            view_center: Vec2::new(40.0, 10.0),
            view_height: 30.0,
            id: 2 + k,
            locked: false,
            frozen_layers: Vec::new(),
            layer_colors: Vec::new(),
            clip: None,
            on: true,
        };
        d.add(&paper, Common::default(), EntityKind::Viewport(vp)).unwrap();
        d.add(&paper, Common::default(), EntityKind::Line(Line { a: v3(0.0, f64::from(k)), b: v3(9.0, f64::from(k)) })).unwrap();
    }
    let opts = Options { tolerance: 0.01, view_height: 8.0, ..Default::default() };
    let whole = build(&d, &paper, &opts);
    let (parts, _) = by_parts(&d, &paper, &opts);
    assert!(whole.sheet.is_some());
    assert!(whole.prims.iter().any(|p| p.handle == bidcad_render::VIEWPORT_CONTENT));
    assert_same(&whole, &parts);
}

#[test]
fn context_ignores_input_memory_but_not_what_draws() {
    let d = varied(20);
    let mut e = d.clone();
    // A command remembering its last radius, or a new current layer, draws nothing differently.
    e.header.set_f64("CIRCLERAD", 7.5);
    e.header.set_str("CLAYER", "DASH");
    assert!(same_context(&d, &e, &Space::Model));
    // An entity edit is not context either (the part of its chunk changes instead).
    e.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: v3(0.0, 0.0), b: v3(1.0, 1.0) })).unwrap();
    assert!(same_context(&d, &e, &Space::Model));
    // A layer's colour, freezing it, the linetype scale, a block redefinition, hiding objects: context.
    let mut c = d.clone();
    c.layer_mut("0").unwrap().color = Color::Index(1);
    assert!(!same_context(&d, &c, &Space::Model));
    let mut c = d.clone();
    c.layer_mut("DASH").unwrap().frozen = true;
    assert!(!same_context(&d, &c, &Space::Model));
    let mut c = d.clone();
    c.header.set_f64("LTSCALE", 2.0);
    assert!(!same_context(&d, &c, &Space::Model));
    let mut c = d.clone();
    let mut blk = (**c.blocks.get("CROSS").unwrap()).clone();
    blk.entities.push(Entity::new(Handle(0xFFFF), EntityKind::Line(Line { a: v3(0.0, 0.0), b: v3(2.0, 2.0) })));
    c.blocks.insert("CROSS".into(), Arc::new(blk));
    assert!(!same_context(&d, &c, &Space::Model));
    let mut c = d.clone();
    c.hidden_objects.insert(Handle(1));
    assert!(!same_context(&d, &c, &Space::Model));
    // Entity stores are never context, in a layout either (its viewport parts are rebuilt on
    // any change by the caller instead).
    let paper = Space::Paper("Layout1".into());
    assert!(same_context(&d, &e, &paper));
    let mut c = d.clone();
    c.layouts[0].page.show_plot_styles = !c.layouts[0].page.show_plot_styles;
    assert!(!same_context(&d, &c, &paper));
}

#[test]
fn page_setups_are_not_context_and_layout_pages_only_in_paper_space() {
    let d = varied(20);
    let paper = Space::Paper("Layout1".into());
    // Named page setups and model space's page setup only change plots.
    let mut c = d.clone();
    c.page_setups.push(bidcad_doc::NamedPageSetup::new("A3 check", false, bidcad_doc::PageSetup::default()));
    c.model_page = Some(bidcad_doc::PageSetup { paper: "ISO A3".into(), ..bidcad_doc::PageSetup::default() });
    assert!(same_context(&d, &c, &Space::Model));
    assert!(same_context(&d, &c, &paper));
    // A layout's paper draws its sheet: context for that layout, not for model space.
    let mut c = d.clone();
    c.layouts[0].page.width_mm = 420.0;
    assert!(same_context(&d, &c, &Space::Model));
    assert!(!same_context(&d, &c, &paper));
    let mut c = d.clone();
    c.layouts.push(bidcad_doc::Layout::new("Sheet 9", 9));
    assert!(same_context(&d, &c, &Space::Model));
    assert!(!same_context(&d, &c, &paper));
}
