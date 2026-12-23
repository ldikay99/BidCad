//! The drawing list kept per entity-store chunk: incremental edits and background rebuilds give
//! exactly what a full rebuild gives, and do only the work they should.

use std::cell::Cell;
use std::sync::Arc;

use bidcad_engine::doc::color::{Color, Rgb};
use bidcad_engine::doc::{self as d, Block, Common, Drawing, Entity, EntityKind, Handle, Space};
use bidcad_engine::geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_engine::render::DisplayList;
use bidcad_engine::{Session, View};
use serde_json::json;

use crate::drawing::{MAX_PIECE_PARTS, global_breaks, merge_groups, partition};
use crate::mesh::{MeshData, build_highlight_mesh, build_mesh};
use crate::scene::*;
use crate::view::{Canvas, band};

fn v3(x: f64, y: f64) -> Vec3 {
    Vec3::new(x, y, 0.0)
}

fn square(x: f64, y: f64, s: f64) -> Vec<Vec2> {
    vec![Vec2::new(x, y), Vec2::new(x + s, y), Vec2::new(x + s, y + s), Vec2::new(x, y + s)]
}

/// `n` objects of many kinds on a grid (several entity-store chunks), with block references to
/// "B", wipeouts, solid hatches, text, points and one infinite line.
fn big_drawing(n: usize) -> Drawing {
    let mut dr = Drawing::new_imperial();
    let mut blk = Block::new("B");
    blk.entities.push(Entity::new(dr.new_handle(), EntityKind::Circle(d::Circle { center: v3(0.0, 0.0), radius: 0.8 })));
    dr.blocks.insert("B".into(), Arc::new(blk));
    dr.ensure_layer("RED");
    if let Some(l) = dr.layer_mut("RED") {
        l.color = Color::Index(1);
    }
    for i in 0..n {
        let (x, y) = ((i % 80) as f64 * 4.0, (i / 80) as f64 * 4.0);
        let kind = match i % 8 {
            0 => EntityKind::Line(d::Line { a: v3(x, y), b: v3(x + 3.0, y + 2.0) }),
            1 => EntityKind::Circle(d::Circle { center: v3(x + 1.0, y + 1.0), radius: 1.2 }),
            2 => EntityKind::Text(d::Text {
                insert: v3(x, y),
                align_pt: None,
                height: 0.8,
                value: format!("N{i}"),
                rotation: 0.0,
                width_factor: 1.0,
                oblique: 0.0,
                style: "Standard".into(),
                halign: Default::default(),
                valign: Default::default(),
            }),
            3 => EntityKind::Hatch(d::Hatch {
                pattern: "SOLID".into(),
                solid: true,
                loops: vec![d::HatchLoop {
                    vertices: square(x, y, 2.0).into_iter().map(PolyVertex::new).collect(),
                    outer: true,
                    sources: Vec::new(),
                }],
                scale: 1.0,
                angle: 0.0,
                associative: false,
                style: 0,
                elevation: 0.0,
                gradient: None,
                origin: Vec2::ZERO,
                background: None,
                pattern_lines: Vec::new(),
            }),
            4 if i % 64 == 4 => EntityKind::Wipeout(d::Wipeout { boundary: square(x, y, 3.0) }),
            5 => EntityKind::Insert(d::Insert {
                block: "B".into(),
                insert: v3(x + 2.0, y + 2.0),
                scale: Vec3::new(1.0, 1.0, 1.0),
                rotation: 0.0,
                attribs: Vec::new(),
                cols: 1,
                rows: 1,
                col_spacing: 0.0,
                row_spacing: 0.0,
            }),
            6 => EntityKind::Point(d::Point { p: v3(x, y), angle: 0.0 }),
            _ => EntityKind::Line(d::Line { a: v3(x, y + 3.0), b: v3(x + 3.0, y + 3.0) }),
        };
        let common = if i % 3 == 0 { Common { layer: "RED".into(), ..Default::default() } } else { Common::default() };
        dr.add(&Space::Model, common, kind).unwrap();
    }
    dr.add(&Space::Model, Common::default(), EntityKind::XLine(d::RayLine { base: v3(0.0, 0.0), dir: v3(1.0, 1.0) })).unwrap();
    dr
}

fn open(n: usize) -> Session {
    let mut s = Session::new();
    s.viewport_px = (800.0, 600.0);
    s.open_drawing(big_drawing(n), "big", None);
    set_view(&mut s, Vec2::new(160.0, 100.0), 220.0);
    s
}

fn set_view(s: &mut Session, center: Vec2, height: f64) {
    s.state_mut().unwrap().set_view_quiet(View { center, height });
}

fn new_scene() -> Scene {
    let mut sc = Scene::new();
    sc.resize(Canvas::new(800.0, 600.0, 1.0), (800, 600));
    sc
}

fn still() -> f64 {
    0.0
}

/// A frame; the drawing's pieces keep their CPU meshes (nothing marks them uploaded) so the
/// test can read the whole drawing mesh; every other layer is taken.
fn frame(sc: &mut Scene, s: &Session, now: f64) {
    assert!(sc.prepare(s, now, &still));
    for i in 0..LAYERS {
        if sc.pending[i] && !PIECE_LAYERS.contains(&i) {
            sc.uploaded(i);
        }
    }
}

/// The drawing layer's mesh: its shown pieces laid end to end.
fn drawing_mesh(sc: &Scene) -> MeshData {
    let mut m = MeshData::default();
    for k in &sc.drawing.order {
        m.append(&sc.drawing.pieces[k].mesh);
    }
    m
}

fn bg(sc: &Scene) -> Rgb {
    if sc.sheet().is_some() { sc.theme.paper.to_rgb() } else { sc.theme.background.to_rgb() }
}

fn assert_lists_equal(a: &DisplayList, b: &DisplayList) {
    assert_eq!(a.prims.len(), b.prims.len());
    assert!(a.prims == b.prims, "primitives differ");
    assert!(a.verts == b.verts, "vertices differ");
    assert!(a.tris == b.tris, "triangles differ");
    assert_eq!(a.bounds, b.bounds);
    assert_eq!(a.sheet, b.sheet);
}

/// The scene's list and mesh are exactly a full rebuild's: the list a fresh scene builds for the
/// same drawing and view, and that list meshed as one at the scene's origin.
fn assert_matches_full(sc: &Scene, s: &Session) {
    let mut fresh = new_scene();
    frame(&mut fresh, s, 0.0);
    let ours = sc.drawing_list().unwrap();
    assert_lists_equal(&ours, &fresh.drawing_list().unwrap());
    let origin = sc.drawing_origin().unwrap();
    let whole = build_mesh(&ours, origin, bg(sc), s.settings.lwdisplay);
    let pieces = drawing_mesh(sc);
    assert!(pieces == whole, "the pieces laid end to end are the whole list's mesh");
}

#[test]
fn pieces_draw_exactly_the_whole_list_mesh() {
    // More than MAX_PIECE_PARTS chunks of 1024 entities, so there are always several pieces: with fewer, piece
    // boundaries hash chunk identities (addresses) and the whole drawing could land in one piece.
    let s = open(10_000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    assert!(sc.drawing.order.len() > 1, "several pieces: {}", sc.drawing.order.len());
    assert_matches_full(&sc, &s);
    // Wipeouts split draw-order groups: the merged breaks are the whole mesh's.
    let whole = build_mesh(&sc.drawing_list().unwrap(), sc.drawing_origin().unwrap(), bg(&sc), false);
    assert!(whole.breaks.len() > 3);
    let merged = global_breaks(sc.drawing.order.iter().map(|k| {
        let m = &sc.drawing.pieces[k].mesh;
        (m.breaks.as_slice(), m.totals())
    }));
    assert_eq!(merged, whole.breaks);
}

#[test]
fn an_edit_rebuilds_only_its_chunk() {
    let mut s = open(20_000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let (parts, lists, pieces) = (sc.stats.part_builds, sc.stats.list_builds, sc.stats.piece_meshes);
    assert!(parts >= 20, "one part per chunk: {parts}");
    // A new line (appended to the last chunk).
    s.execute("line", &json!({"points": [[0, 0], [300, 300]]})).unwrap();
    frame(&mut sc, &s, 16.0);
    assert_eq!(sc.stats.part_builds - parts, 1, "one chunk tessellated");
    assert_eq!(sc.stats.list_builds - lists, 1);
    assert!(sc.stats.piece_meshes - pieces <= 2, "one or two pieces meshed: {}", sc.stats.piece_meshes - pieces);
    assert_matches_full(&sc, &s);
    // Moving one object in the middle of the drawing.
    let h = s.doc().unwrap().model.iter().nth(9_000).unwrap().handle;
    let parts = sc.stats.part_builds;
    s.execute("move", &json!({"handles": [h.hex()], "from": [0, 0], "to": [1, 1]})).unwrap();
    frame(&mut sc, &s, 32.0);
    assert_eq!(sc.stats.part_builds - parts, 1);
    assert_matches_full(&sc, &s);
    // Remembering the circle radius (a header variable) is not a reason to rebuild everything.
    let parts = sc.stats.part_builds;
    s.execute("circle", &json!({"center": [5, 5], "radius": 2.5})).unwrap();
    frame(&mut sc, &s, 48.0);
    assert_eq!(sc.stats.part_builds - parts, 1);
    assert_matches_full(&sc, &s);
}

#[test]
fn erase_undo_and_redo_match_a_full_rebuild() {
    let mut s = open(5000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let hs: Vec<String> = s.doc().unwrap().model.iter().skip(100).step_by(7).take(600).map(|e| e.handle.hex()).collect();
    s.execute("erase", &json!({ "handles": hs })).unwrap();
    frame(&mut sc, &s, 16.0);
    assert_matches_full(&sc, &s);
    s.undo().unwrap();
    frame(&mut sc, &s, 32.0);
    assert_matches_full(&sc, &s);
    s.redo().unwrap();
    frame(&mut sc, &s, 48.0);
    assert_matches_full(&sc, &s);
    // Everything erased, then back.
    let all: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    s.execute("erase", &json!({ "handles": all })).unwrap();
    frame(&mut sc, &s, 64.0);
    assert_eq!(sc.list_prims(), 0);
    s.undo().unwrap();
    frame(&mut sc, &s, 80.0);
    assert_matches_full(&sc, &s);
}

#[test]
fn layer_changes_reach_every_chunk() {
    let mut s = open(5000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let red = |sc: &Scene| sc.drawing_list().unwrap().prims.iter().filter(|p| p.color == Rgb(255, 0, 0)).count();
    assert!(red(&sc) > 1000);
    s.execute("layer.set", &json!({"name": "RED", "color": 3})).unwrap();
    frame(&mut sc, &s, 16.0);
    assert_eq!(red(&sc), 0, "the colour changed in every chunk");
    assert_matches_full(&sc, &s);
    s.execute("layer.set", &json!({"name": "RED", "frozen": true})).unwrap();
    frame(&mut sc, &s, 32.0);
    assert_matches_full(&sc, &s);
    s.execute("layer.set", &json!({"name": "RED", "frozen": false, "on": false})).unwrap();
    frame(&mut sc, &s, 48.0);
    assert_matches_full(&sc, &s);
    s.execute("layer.set", &json!({"name": "RED", "on": true})).unwrap();
    frame(&mut sc, &s, 64.0);
    assert_matches_full(&sc, &s);
}

#[test]
fn draw_order_changes_match_a_full_rebuild() {
    let mut s = open(5000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let first: Vec<String> = s.doc().unwrap().model.iter().take(40).map(|e| e.handle.hex()).collect();
    s.execute("draworder", &json!({"handles": first, "order": "front"})).unwrap();
    frame(&mut sc, &s, 16.0);
    assert_matches_full(&sc, &s);
    let last: Vec<String> = s.doc().unwrap().model.iter().skip(4900).map(|e| e.handle.hex()).collect();
    s.execute("draworder", &json!({"handles": last, "order": "back"})).unwrap();
    frame(&mut sc, &s, 32.0);
    assert_matches_full(&sc, &s);
}

#[test]
fn block_redefinition_and_hidden_objects_rebuild_everything_they_touch() {
    let mut s = open(3000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    {
        let st = s.state_mut().unwrap();
        let doc = Arc::make_mut(&mut st.doc);
        let mut blk = (**doc.blocks.get("B").unwrap()).clone();
        let h = doc.new_handle();
        blk.entities.push(Entity::new(h, EntityKind::Line(d::Line { a: v3(-1.0, -1.0), b: v3(1.0, 1.0) })));
        doc.blocks.insert("B".into(), Arc::new(blk));
        st.revision += 1;
    }
    frame(&mut sc, &s, 16.0);
    assert_matches_full(&sc, &s);
    let h = s.doc().unwrap().model.iter().nth(1500).unwrap().handle;
    s.execute("hideobjects", &json!({"handles": [h.hex()]})).unwrap();
    frame(&mut sc, &s, 32.0);
    assert_matches_full(&sc, &s);
}

#[test]
fn layouts_with_viewports_match_a_full_rebuild() {
    let mut s = open(3000);
    s.execute("layout.set", &json!({"name": "Layout1"})).unwrap();
    s.execute("mview", &json!({"p1": [20, 20], "p2": [120, 90]})).unwrap();
    s.execute("line", &json!({"points": [[0, 0], [50, 5]]})).unwrap();
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    assert!(sc.sheet().is_some());
    assert_matches_full(&sc, &s);
    // A paper-space edit; then a model-space edit seen through the viewport.
    s.execute("circle", &json!({"center": [30, 30], "radius": 4})).unwrap();
    frame(&mut sc, &s, 16.0);
    assert_matches_full(&sc, &s);
    {
        let st = s.state_mut().unwrap();
        let doc = Arc::make_mut(&mut st.doc);
        doc.add(&Space::Model, Common::default(), EntityKind::Line(d::Line { a: v3(0.0, 0.0), b: v3(400.0, 300.0) })).unwrap();
        st.revision += 1;
    }
    frame(&mut sc, &s, 32.0);
    assert_matches_full(&sc, &s);
}

/// A clock moving `step` ms per reading: a background rebuild then runs out of its slice.
struct Ticking(Cell<f64>, f64);

impl Ticking {
    fn read(&self) -> f64 {
        let t = self.0.get() + self.1;
        self.0.set(t);
        t
    }
}

#[test]
fn a_new_zoom_band_is_built_in_slices_while_the_old_list_stays_on_screen() {
    let mut s = open(20_000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let mut order = sc.drawing.order.clone();
    // Zoom in two bands and rest.
    set_view(&mut s, Vec2::new(100.0, 60.0), 50.0);
    let clock = Ticking(Cell::new(0.0), 1.0);
    let clock = || clock.read();
    // Still moving: the old list is drawn, scaled, and nothing is built.
    assert!(sc.prepare(&s, 1000.0, &clock));
    assert!(!sc.rebuilding() && sc.wants_frame());
    let mut frames = 0;
    let mut now = 1000.0 + VIEW_SETTLE_MS + 1.0;
    let prims = sc.list_prims();
    loop {
        assert!(sc.prepare(&s, now, &clock));
        frames += 1;
        if !sc.rebuilding() {
            break;
        }
        assert!(sc.wants_frame());
        if frames == 4 {
            // The edit made after frame 3 is on screen at once (in the old list).
            assert_eq!(sc.list_prims(), prims + 1);
            order = sc.drawing.order.clone();
        }
        // Meanwhile the old list is drawn, moved and scaled by the uniform.
        assert_eq!(sc.drawing.order, order, "the old pieces stay on screen");
        // An edit meanwhile is drawn at once and followed by the rebuild.
        if frames == 3 {
            s.execute("line", &json!({"points": [[90, 50], [110, 70]]})).unwrap();
        }
        now += 16.0;
        assert!(frames < 500, "the rebuild finishes");
    }
    assert!(frames > 3, "built over several frames: {frames}");
    assert!(!sc.rebuilding());
    assert_matches_full(&sc, &s);
}

#[test]
fn zooming_back_cancels_a_background_rebuild() {
    let mut s = open(3000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    set_view(&mut s, Vec2::new(100.0, 60.0), 50.0);
    let clock = Ticking(Cell::new(0.0), 5.0);
    let clock = || clock.read();
    assert!(sc.prepare(&s, 1000.0, &clock));
    assert!(sc.prepare(&s, 1000.0 + VIEW_SETTLE_MS + 1.0, &clock));
    assert!(sc.rebuilding());
    set_view(&mut s, Vec2::new(160.0, 100.0), 220.0);
    assert!(sc.prepare(&s, 1200.0, &clock));
    assert!(!sc.rebuilding(), "back at the shown list's band and window");
    let live: usize = sc.drawing.pieces.len();
    assert_eq!(live, sc.drawing.order.len(), "the cancelled rebuild's pieces are freed");
}

#[test]
fn highlights_from_parts_are_the_whole_lists() {
    let mut s = open(5000);
    let hs: Vec<Handle> = s.doc().unwrap().model.iter().skip(10).step_by(97).map(|e| e.handle).collect();
    s.set_selection(hs.clone());
    s.settings.selectioneffect = 0;
    let mut sc = new_scene();
    let check = |sc: &Scene, s: &Session| {
        let hs = &s.state().unwrap().selection;
        let list = sc.drawing_list().unwrap();
        let prims: Vec<usize> = list.prims.iter().enumerate().filter(|(_, p)| hs.contains(&p.handle)).map(|(i, _)| i).collect();
        let whole = build_highlight_mesh(&list, &prims, sc.drawing_origin().unwrap(), sc.theme.selection.premul(), 1.5, true);
        assert!(!whole.quads.is_empty());
        assert!(sc.meshes[LAYER_HIGHLIGHT] == whole);
    };
    frame(&mut sc, &s, 0.0);
    check(&sc, &s);
    // After an edit that moves a selected object (its chunk is rebuilt) ...
    s.execute("move", &json!({"handles": [hs[3].hex()], "from": [0, 0], "to": [2, 0]})).unwrap();
    s.set_selection(hs.clone());
    frame(&mut sc, &s, 16.0);
    check(&sc, &s);
    // ... and after a background rebuild for another zoom band.
    set_view(&mut s, Vec2::new(100.0, 60.0), 50.0);
    frame(&mut sc, &s, 1000.0);
    frame(&mut sc, &s, 1000.0 + VIEW_SETTLE_MS + 1.0);
    assert!(!sc.rebuilding());
    check(&sc, &s);
}

#[test]
fn a_lost_device_meshes_the_shown_pieces_again() {
    let s = open(3000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    sc.uploaded(LAYER_DRAWING);
    assert!(sc.drawing.pieces.values().all(|p| p.mesh.is_empty() && !p.pending));
    sc.invalidate_gpu();
    frame(&mut sc, &s, 16.0);
    assert!(sc.pending[LAYER_DRAWING]);
    assert!(sc.drawing.pieces.values().all(|p| p.pending));
    assert_matches_full(&sc, &s);
}

/// `open(n)` plus, in the last chunk, a few objects on layer "FEW": lines, and a reference to a
/// block whose contents are on "FEWB".
fn open_with_few(n: usize) -> Session {
    let mut s = open(n);
    s.execute("layer.new", &json!({"name": "FEW"})).unwrap();
    s.execute("layer.new", &json!({"name": "FEWB"})).unwrap();
    let st = s.state_mut().unwrap();
    let doc = Arc::make_mut(&mut st.doc);
    doc.linetypes.extend(bidcad_engine::doc::library::standard_linetypes());
    let mut blk = Block::new("FB");
    let mut line = Entity::new(doc.new_handle(), EntityKind::Line(d::Line { a: v3(0.0, 0.0), b: v3(2.0, 2.0) }));
    line.common.layer = "FEWB".into();
    blk.entities.push(line);
    doc.blocks.insert("FB".into(), Arc::new(blk));
    for k in 0..5 {
        let x = f64::from(k) * 10.0;
        doc.add(
            &Space::Model,
            Common { layer: "FEW".into(), ..Default::default() },
            EntityKind::Line(d::Line { a: v3(x, 0.0), b: v3(x + 5.0, 9.0) }),
        )
        .unwrap();
    }
    let ins = d::Insert {
        block: "FB".into(),
        insert: v3(50.0, 50.0),
        scale: Vec3::new(1.0, 1.0, 1.0),
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    };
    doc.add(&Space::Model, Common::default(), EntityKind::Insert(ins)).unwrap();
    st.revision += 1;
    s
}

#[test]
fn a_layer_change_rebuilds_only_the_chunks_drawing_on_it() {
    let mut s = open_with_few(20_000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let mut now = 16.0;
    for (layer, change) in [
        ("FEW", json!({"color": 1})),
        ("FEW", json!({"on": false})),
        ("FEW", json!({"on": true, "frozen": true})),
        ("FEW", json!({"frozen": false, "linetype": "DASHED"})),
        ("FEW", json!({"lineweight": 0.5})),
        ("FEW", json!({"transparency": 50})),
        ("FEWB", json!({"color": 5})),
        ("FEWB", json!({"on": false})),
    ] {
        let mut p = change.clone();
        p["name"] = json!(layer);
        let (parts, lists) = (sc.stats.part_builds, sc.stats.list_builds);
        if let Err(e) = s.execute("layer.set", &p) {
            panic!("{p}: {e}");
        }
        frame(&mut sc, &s, now);
        now += 16.0;
        assert!(!sc.rebuilding(), "{layer} {change}: at once");
        assert_eq!(sc.stats.part_builds - parts, 1, "{layer} {change}: one chunk rebuilt");
        assert_eq!(sc.stats.list_builds - lists, 1);
        assert_matches_full(&sc, &s);
    }
    // Locking a layer or a new layer draws nothing differently: nothing is rebuilt.
    let parts = sc.stats.part_builds;
    s.execute("layer.set", &json!({"name": "FEW", "locked": true})).unwrap();
    s.execute("layer.new", &json!({"name": "EMPTY", "color": 4})).unwrap();
    frame(&mut sc, &s, now);
    assert_eq!(sc.stats.part_builds, parts);
    assert_matches_full(&sc, &s);
}

/// Frames of a progressive build until it is done, with a clock moving `step` ms per reading;
/// `each` runs after every frame. Returns the frames drawn.
fn until_built(sc: &mut Scene, s: &mut Session, step: f64, each: &mut dyn FnMut(&Scene, &mut Session, usize)) -> usize {
    let clock = Ticking(Cell::new(0.0), step);
    let mut frames = 0;
    let mut now = 5000.0;
    loop {
        assert!(sc.prepare(s, now, &|| clock.read()));
        frames += 1;
        each(sc, s, frames);
        if !sc.rebuilding() {
            return frames;
        }
        assert!(sc.wants_frame());
        now += 16.0;
        assert!(frames < 2000, "the build finishes");
    }
}

#[test]
fn an_open_is_drawn_piece_by_piece() {
    let mut s = open(30_000);
    let mut sc = new_scene();
    let mut shown = Vec::new();
    // The clock is read for every 64 objects.
    let frames = until_built(&mut sc, &mut s, 0.25, &mut |sc, _, _| {
        shown.push(sc.drawing.order.len());
        if sc.rebuilding() {
            assert!(sc.progressive());
            assert!(sc.draws[LAYER_DRAWING].visible, "what is built is drawn");
        }
    });
    assert!(frames > 1, "built over several frames: {frames}");
    assert!(shown.iter().take(3).any(|&n| n > 0), "the first frames draw something: {shown:?}");
    assert!(shown.windows(2).all(|w| w[0] <= w[1]), "pieces only get added: {shown:?}");
    assert_eq!(sc.stats.list_builds, 1);
    assert_matches_full(&sc, &s);
}

#[test]
fn edits_during_a_progressive_open_are_followed() {
    let mut s = open(20_000);
    let mut sc = new_scene();
    let h = s.doc().unwrap().model.iter().nth(3_000).unwrap().handle;
    let frames = until_built(&mut sc, &mut s, 5.0, &mut |_, s, frame| match frame {
        2 => {
            s.execute("line", &json!({"points": [[0, 0], [300, 300]]})).unwrap();
        }
        3 => {
            s.execute("move", &json!({"handles": [h.hex()], "from": [0, 0], "to": [1, 1]})).unwrap();
        }
        4 => {
            s.execute("layer.set", &json!({"name": "RED", "color": 4})).unwrap();
        }
        _ => {}
    });
    assert!(frames > 5, "the edits came while building: {frames}");
    assert_matches_full(&sc, &s);
    // A change beyond layers while building starts over, and still ends exact.
    let mut s = open(20_000);
    let mut sc = new_scene();
    let frames = until_built(&mut sc, &mut s, 5.0, &mut |_, s, frame| {
        if frame == 2 {
            s.execute("setvar", &json!({"name": "LTSCALE", "value": 3})).unwrap();
        }
    });
    assert!(frames > 2, "{frames}");
    assert_matches_full(&sc, &s);
}

#[test]
fn a_change_every_part_draws_keeps_the_old_pieces_until_replaced() {
    let mut s = open(20_000);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let pieces = sc.drawing.order.len();
    let builds = sc.stats.list_builds;
    // Lineweight display: every part draws differently; the old pieces stay until replaced.
    s.settings.lwdisplay = true;
    let frames = until_built(&mut sc, &mut s, 5.0, &mut |sc, _, _| {
        assert_eq!(sc.drawing.order.len(), pieces, "no piece goes blank");
    });
    assert!(frames > 3, "{frames}");
    assert_eq!(sc.stats.list_builds, builds + 1);
    assert_matches_full(&sc, &s);
    // A layer on every chunk: built progressively too, the parts of other layers kept.
    let parts = sc.stats.part_builds;
    s.execute("layer.set", &json!({"name": "RED", "color": 3})).unwrap();
    until_built(&mut sc, &mut s, 5.0, &mut |sc, _, _| {
        assert_eq!(sc.drawing.order.len(), pieces, "no piece goes blank");
    });
    assert!(sc.stats.part_builds - parts > SYNC_LAYER_PARTS as u64);
    assert_matches_full(&sc, &s);
    // Undoing the change while it is being built: the shown list is current again.
    s.execute("layer.set", &json!({"name": "RED", "color": 1})).unwrap();
    let clock = Ticking(Cell::new(0.0), 5.0);
    assert!(sc.prepare(&s, 9000.0, &|| clock.read()));
    assert!(sc.progressive());
    s.undo().unwrap();
    frame(&mut sc, &s, 9016.0);
    assert!(!sc.rebuilding());
    assert_matches_full(&sc, &s);
}

#[test]
fn a_lost_device_during_a_progressive_build_meshes_again() {
    let mut s = open(20_000);
    let mut sc = new_scene();
    let clock = Ticking(Cell::new(0.0), 10.0);
    assert!(sc.prepare(&s, 0.0, &|| clock.read()));
    assert!(sc.progressive());
    sc.invalidate_gpu();
    assert!(sc.progressive(), "the parts built so far are kept");
    until_built(&mut sc, &mut s, 5.0, &mut |_, _, _| {});
    assert_matches_full(&sc, &s);
}

/// The working viewport's contents are exactly a fresh scene's, and its pieces their mesh.
fn assert_viewport_matches_full(sc: &Scene, s: &Session) {
    let mut fresh = new_scene();
    frame(&mut fresh, s, 0.0);
    let (ours, origin) = sc.viewport_list().unwrap();
    let (theirs, _) = fresh.viewport_list().unwrap();
    assert!(!ours.prims.is_empty());
    assert_lists_equal(&ours, &theirs);
    let mut m = MeshData::default();
    for k in &sc.drawing.vp_order {
        m.append(&sc.drawing.pieces[k].mesh);
    }
    assert!(m == build_mesh(&ours, origin, bg(sc), s.settings.lwdisplay), "the viewport's pieces are its list's mesh");
}

#[test]
fn an_edit_seen_through_the_working_viewport_rebuilds_only_its_chunk() {
    let mut s = open_with_few(12_000);
    s.execute("layout.set", &json!({"name": "Layout1"})).unwrap();
    const L: [[f64; 2]; 6] = [[10.0, 10.0], [200.0, 10.0], [200.0, 80.0], [120.0, 80.0], [120.0, 150.0], [10.0, 150.0]];
    s.execute("mview", &json!({"option": "polygonal", "points": L})).unwrap();
    s.execute("mspace", &json!({"at": [30, 100]})).unwrap();
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    assert!(sc.draws[LAYER_VIEWPORT].visible);
    assert!(sc.drawing.vp_order.len() > 1, "pieces: {}", sc.drawing.vp_order.len());
    assert_viewport_matches_full(&sc, &s);
    // A model-space edit made in the viewport.
    let vp = sc.stats.vp_part_builds;
    s.execute("line", &json!({"points": [[0, 0], [300, 300]]})).unwrap();
    frame(&mut sc, &s, 16.0);
    assert_eq!(sc.stats.vp_part_builds - vp, 1, "one chunk");
    assert_viewport_matches_full(&sc, &s);
    let h = s.doc().unwrap().model.iter().nth(2_000).unwrap().handle;
    let vp = sc.stats.vp_part_builds;
    s.execute("move", &json!({"handles": [h.hex()], "from": [0, 0], "to": [3, 1]})).unwrap();
    frame(&mut sc, &s, 32.0);
    assert_eq!(sc.stats.vp_part_builds - vp, 1);
    assert_viewport_matches_full(&sc, &s);
    // A layer change: the chunks drawing on it.
    let vp = sc.stats.vp_part_builds;
    s.execute("layer.set", &json!({"name": "FEW", "color": 2})).unwrap();
    frame(&mut sc, &s, 48.0);
    assert_eq!(sc.stats.vp_part_builds - vp, 1);
    assert_viewport_matches_full(&sc, &s);
    // Anything else every part reads: all of them.
    let vp = sc.stats.vp_part_builds;
    s.execute("setvar", &json!({"name": "LTSCALE", "value": 2})).unwrap();
    frame(&mut sc, &s, 64.0);
    assert!(sc.stats.vp_part_builds - vp > 3);
    assert_viewport_matches_full(&sc, &s);
    // Back on paper the viewport layer is empty and its pieces are freed.
    s.execute("pspace", &json!({})).unwrap();
    frame(&mut sc, &s, 80.0);
    frame(&mut sc, &s, 96.0);
    assert!(sc.drawing.vp_order.is_empty() && !sc.draws[LAYER_VIEWPORT].visible);
    assert_eq!(sc.drawing.pieces.len(), sc.drawing.order.len());
}

#[test]
fn piece_boundaries_follow_the_chunks() {
    let keys: Vec<usize> = (0..400).map(|i| 0x1000 + i * 64).collect();
    let pieces = partition(keys.iter().copied());
    assert_eq!(pieces.first().map(|r| r.start), Some(0));
    assert_eq!(pieces.last().map(|r| r.end), Some(400));
    assert!(pieces.windows(2).all(|w| w[0].end == w[1].start));
    assert!(pieces.iter().all(|r| !r.is_empty() && r.len() <= MAX_PIECE_PARTS));
    // Replacing one chunk moves at most the boundaries next to it.
    let mut edited = keys.clone();
    edited[200] = 0xDEAD_BEEF;
    let after = partition(edited.iter().copied());
    let changed = pieces.iter().filter(|r| !after.contains(r)).count();
    assert!(changed <= 3, "{changed} pieces changed");
    assert!(partition(std::iter::empty()).is_empty());
}

#[test]
fn merged_groups_continue_across_pieces() {
    assert_eq!(merge_groups([(1, 1), (2, 3), (3, 1)]), vec![vec![(1, 0), (2, 0)], vec![(2, 1)], vec![(2, 2), (3, 0)]]);
    assert_eq!(merge_groups(std::iter::empty()), vec![Vec::<(u64, usize)>::new()]);
    assert_eq!(global_breaks([(&[[1, 2, 0]][..], [3, 4, 1]), (&[][..], [3, 0, 0]), (&[[0, 1, 1]][..], [6, 6, 6])]), vec![[1, 2, 0], [6, 5, 2]]);
}

#[test]
fn hostile_parts_never_panic() {
    let mut s = Session::new();
    s.viewport_px = (800.0, 600.0);
    let mut dr = Drawing::new_imperial();
    for i in 0..3000 {
        let x = if i % 2 == 0 { 1e300 } else { -1e300 };
        dr.add(&Space::Model, Common::default(), EntityKind::Line(d::Line { a: v3(x, 0.0), b: v3(0.0, x) })).ok();
    }
    s.open_drawing(dr, "hostile", None);
    let mut sc = new_scene();
    for (i, h) in [1e-300, 1e300, f64::NAN, 10.0].into_iter().enumerate() {
        set_view(&mut s, Vec2::new(1e300, -1e300), h);
        let clock = Ticking(Cell::new(0.0), 3.0);
        let _ = sc.prepare(&s, 1000.0 * i as f64, &|| clock.read());
        let _ = sc.prepare(&s, 1000.0 * i as f64 + 500.0, &|| clock.read());
    }
    assert_eq!(bidcad_engine::render::font_fingerprint(), bidcad_engine::render::font_fingerprint());
}

/// Leaning back by `turn` about its lower edge, at a point of the plan.
fn tilted(x: f64, y: f64, turn: f64) -> Mat4 {
    let (s, c) = turn.sin_cos();
    Mat4 { m: [[1.0, 0.0, 0.0, x], [0.0, c, -s, y], [0.0, s, c, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}

/// `n` plates that lean, each of its own size (their symbols take time to work out), 10 apart.
fn leaning(n: usize) -> Session {
    use bidcad_engine::doc::{Category3d, Model3d, Shape3d};
    let mut dr = Drawing::new_metric();
    dr.header.set_i64("INSUNITS", 6);
    for i in 0..n {
        let mut m = Model3d::new("Plate", Category3d::Decoration, Shape3d::Box { size: Vec3::new(4.0 + i as f64 * 1e-3, 3.0, 0.1) });
        m.placement = tilted((i % 80) as f64 * 10.0, (i / 80) as f64 * 10.0, 0.4);
        dr.add(&Space::Model, Common::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    }
    let mut s = Session::new();
    s.viewport_px = (800.0, 600.0);
    s.open_drawing(dr, "plates", None);
    set_view(&mut s, Vec2::new(400.0, 200.0), 600.0);
    s
}

/// Frames until nothing is left to do.
fn until_still(sc: &mut Scene, s: &Session, clock: &dyn Fn() -> f64, now: &mut f64) -> usize {
    let mut frames = 0;
    while sc.wants_frame() || frames == 0 {
        assert!(sc.prepare(s, *now, clock));
        *now += 16.0;
        frames += 1;
        assert!(frames < 20_000, "it comes to rest");
    }
    frames
}

#[test]
fn symbols_of_3d_objects_are_made_once_and_drawn_once() {
    let mut s = leaning(4000);
    let mut sc = new_scene();
    let clock = Ticking(Cell::new(0.0), 0.5);
    let clock = || clock.read();
    let mut now = 5000.0;
    until_still(&mut sc, &s, &clock, &mut now);
    let chunks = s.doc().unwrap().model.chunk_slices().count() as u64;
    assert!(sc.stats.part_builds <= 2 * chunks, "each part as outlines and once more: {} of {chunks}", sc.stats.part_builds);
    // The list is what a host draws that waits for every symbol.
    let mut fresh = new_scene();
    frame(&mut fresh, &s, 0.0);
    assert_lists_equal(&sc.drawing_list().unwrap(), &fresh.drawing_list().unwrap());
    // Other zooms need them again, and they are there: one build of each part.
    for height in [300.0, 100.0, 600.0] {
        let before = sc.stats.part_builds;
        set_view(&mut s, Vec2::new(400.0, 200.0), height);
        sc.mark_dirty();
        until_still(&mut sc, &s, &clock, &mut now);
        assert_eq!(sc.stats.part_builds - before, chunks, "at {height}");
    }
}

#[test]
fn nothing_is_worked_out_while_the_view_moves() {
    let mut s = leaning(3000);
    let mut sc = new_scene();
    let clock = Ticking(Cell::new(0.0), 0.5);
    let clock = || clock.read();
    let mut now = 5000.0;
    while !sc.wants_frame() || sc.rebuilding() || sc.stats.frames == 0 {
        assert!(sc.prepare(&s, now, &clock));
        now += 16.0;
    }
    let before = sc.stats.part_builds;
    for i in 0..50 {
        set_view(&mut s, Vec2::new(400.0 + f64::from(i), 200.0), 600.0);
        assert!(sc.prepare(&s, now, &clock));
        assert!(sc.wants_frame(), "it goes on when the view rests");
        now += 16.0;
    }
    assert_eq!(sc.stats.part_builds, before);
}

#[test]
fn a_pan_keeps_the_parts_that_do_not_depend_on_the_area() {
    let mut dr = Drawing::new_imperial();
    for i in 0..5000 {
        let (x, y) = (f64::from(i % 80) * 4.0, f64::from(i / 80) * 4.0);
        dr.add(&Space::Model, Common::default(), EntityKind::Line(d::Line { a: v3(x, y), b: v3(x + 3.0, y + 2.0) })).unwrap();
    }
    let mut s = Session::new();
    s.viewport_px = (800.0, 600.0);
    s.open_drawing(dr, "lines", None);
    set_view(&mut s, Vec2::new(100.0, 60.0), 40.0);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let before = sc.stats.part_builds;
    set_view(&mut s, Vec2::new(250.0, 200.0), 40.0);
    frame(&mut sc, &s, 1000.0);
    frame(&mut sc, &s, 1000.0 + VIEW_SETTLE_MS + 1.0);
    assert!(!sc.rebuilding());
    assert_eq!(sc.stats.part_builds, before);
    assert_matches_full(&sc, &s);
}

#[test]
fn what_is_outside_the_view_is_drawn_with_less_detail() {
    let mut dr = Drawing::new_imperial();
    for i in 0..2000 {
        let (x, y) = (f64::from(i % 80) * 40.0, f64::from(i / 80) * 40.0);
        dr.add(&Space::Model, Common::default(), EntityKind::Circle(d::Circle { center: v3(x, y), radius: 15.0 })).unwrap();
    }
    let mut s = Session::new();
    s.viewport_px = (800.0, 600.0);
    s.open_drawing(dr, "circles", None);
    set_view(&mut s, Vec2::new(0.0, 0.0), 40.0);
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let l = sc.drawing_list().unwrap();
    assert_eq!(l.prims.len(), 2000, "nothing is missing");
    let first = l.prims[0].len;
    let last = l.prims[1999].len;
    assert!(last * 3 < first * 2, "{last} points against {first}");
    // Inside the view a circle is as smooth as it is in a list for everywhere.
    let whole = bidcad_engine::render::build(
        s.doc().unwrap(),
        &Space::Model,
        &bidcad_engine::render::Options { tolerance: 2f64.powi(band(40.0 / 600.0)) * 0.5, ..Default::default() },
    );
    assert_eq!(whole.prims[0].len, first);
}
