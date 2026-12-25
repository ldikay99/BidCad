//! What to draw: the CPU half of a frame, tested natively.
//!
//! [`Scene::prepare`] reads the engine session and decides, per layer, which vertex data must be
//! (re)built and uploaded and which view uniform it is drawn with. The drawing's display list
//! is rebuilt only when its key changes (drawing, revision, zoom band, lineweight display, the
//! working viewport) or when the view leaves the area it was built for; panning and zooming
//! inside a band only change uniforms. A rebuild only the view asks for waits until the view
//! has rested [`VIEW_SETTLE_MS`] (the old list keeps being drawn, scaled by the uniform), so a
//! wheel zoom through many bands builds once, where it stops, and is then built a few
//! entity-store chunks per frame ([`SLICE_MS`]) and swapped in when complete, so input and
//! frames go on meanwhile. An edit rebuilds at once, but only the chunks it changed, and so does
//! a layer change for the chunks drawing on that layer (many of them: progressively). The first
//! list after an open, and after a change every part draws, is built in [`OPEN_SLICE_MS`]
//! slices and drawn piece by piece as it is built ([`crate::drawing`]).

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use bidcad_engine::doc::color::Rgb;
use bidcad_engine::doc::{Drawing, Entity, EntityKind, Handle, Viewport};
use bidcad_engine::geom::{Bounds2, Vec2};
use bidcad_engine::render::clip::PolyClip;
use bidcad_engine::render::{ContextChange, DisplayList, Options, SpaceBuild, ViewportBuild, context_change};
use bidcad_engine::spatial::Warming;
use bidcad_engine::{DocState, Drag, Session};

use crate::drawing::{self, BuildKey, Built, DrawingPieces, Fallback, HandleIndex, ListSet, MeshWork, Part, Pending, Source, Symbols};
use crate::mesh::{self, MeshData};
use crate::overlay::{self, GridSpec, GripState};
use crate::theme::{Rgba, Theme};
use crate::view::{Camera, Canvas, Stencil, ViewUniform, band, build_window};

/// The layout viewport being worked in, drawn clipped with the stencil buffer.
pub const LAYER_MASK: usize = 0;
pub const LAYER_VIEWPORT: usize = 1;
/// Grid and axes (model space) or the paper sheet (layouts): under the drawing.
pub const LAYER_UNDER: usize = 2;
pub const LAYER_UNDER_DASHED: usize = 3;
/// The drawing's display list.
pub const LAYER_DRAWING: usize = 4;
/// Infinite lines and rays of the drawing, clipped to the view each frame.
pub const LAYER_INFINITE: usize = 5;
/// The selection highlight.
pub const LAYER_HIGHLIGHT: usize = 6;
/// The object under the cursor.
pub const LAYER_HOVER: usize = 7;
/// Objects a MOVE/COPY/ROTATE/SCALE preview drags: uploaded once, moved by the uniform.
pub const LAYER_DRAG: usize = 8;
/// The running command's rubber band.
pub const LAYER_PREVIEW: usize = 9;
/// Cursor, grips, snap markers, tracking, selection window.
pub const LAYER_OVER: usize = 10;
pub const LAYER_OVER_DASHED: usize = 11;
pub const LAYERS: usize = 12;

/// Back to front.
pub const DRAW_ORDER: [usize; LAYERS] = [
    LAYER_UNDER,
    LAYER_UNDER_DASHED,
    LAYER_MASK,
    LAYER_VIEWPORT,
    LAYER_DRAWING,
    LAYER_INFINITE,
    LAYER_HIGHLIGHT,
    LAYER_HOVER,
    LAYER_DRAG,
    LAYER_PREVIEW,
    LAYER_OVER,
    LAYER_OVER_DASHED,
];

/// Layers drawn from pieces ([`Scene::drawing`]): the drawing and the working viewport's
/// contents.
pub const PIECE_LAYERS: [usize; 2] = [LAYER_VIEWPORT, LAYER_DRAWING];

/// Layers rebuilt often and small: their GPU buffers are reused (`queue.write_buffer`).
pub const DYNAMIC: [bool; LAYERS] = {
    let mut d = [false; LAYERS];
    d[LAYER_UNDER] = true;
    d[LAYER_UNDER_DASHED] = true;
    d[LAYER_INFINITE] = true;
    d[LAYER_HIGHLIGHT] = true;
    d[LAYER_HOVER] = true;
    d[LAYER_PREVIEW] = true;
    d[LAYER_OVER] = true;
    d[LAYER_OVER_DASHED] = true;
    d
};

/// How long the view must rest before a rebuild that only the view asks for runs.
pub const VIEW_SETTLE_MS: f64 = 120.0;
/// How long the view inside the working viewport rests before its contents are rebuilt at the
/// exact zoom.
pub const VP_SETTLE_MS: f64 = 150.0;
/// Time a frame may spend on what can wait: a rebuild that only the view asked for (building
/// parts and meshing pieces), the symbols of 3D objects, the index for picking. In milliseconds;
/// the rest of the frame is left to input and drawing.
pub const SLICE_MS: f64 = 12.0;
/// Time a frame may spend on a progressive build (an open, a change every part draws): the
/// pieces built so far are drawn every frame, input is answered between frames, and the build
/// as a whole takes little longer than in one go (fewer frames, each with its own wait for the
/// display). Below the 50 ms a task may take without delaying input noticeably.
pub const OPEN_SLICE_MS: f64 = 40.0;
/// A vertex origin farther from the view centre than this many view heights is replaced (the
/// f32 positions around the view lose precision): by a rebuild once the view rests, and beyond
/// [`ORIGIN_HARD`] at once.
pub const ORIGIN_SOFT: f64 = 256.0;
pub const ORIGIN_HARD: f64 = 4096.0;
/// Dash period of the dashed overlay layers, in points (6 on, 4 off).
pub const OVERLAY_DASH: f32 = 8.0;
/// Dash period of a dashed selection highlight, in points.
pub const HIGHLIGHT_DASH: f32 = 10.0;

/// What the cursor shows right now (from the worker's pointer handling).
#[derive(Clone, Debug, Default)]
pub struct CursorOverlay {
    /// The snapped cursor in drawing units; `None` while the pointer is outside the canvas.
    pub cursor: Option<Vec2>,
    /// The raw pointer in drawing units (the crosshair).
    pub pointer: Option<Vec2>,
    pub snap: Option<bidcad_engine::snap::SnapHit>,
    pub preview: Vec<Entity>,
    pub drag: Option<(Drag, Vec<Entity>)>,
    /// The cursor picks objects (draw the pick box).
    pub pickbox: bool,
    /// What the pointer is over in the 3D view beside the plan, while it is there.
    pub hover: Option<Handle>,
}

/// One layer's draw this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerDraw {
    pub visible: bool,
    pub uniform: ViewUniform,
    pub stencil: Stencil,
    /// Device-pixel rectangle `x, y, w, h` the layer is clipped to.
    pub scissor: Option<[u32; 4]>,
}

/// Timings and counts of the work done for frames (milliseconds from the host clock).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    pub frames: u64,
    /// Display lists installed (a full build, an edit's update or a finished background
    /// rebuild) and the build time of the last frame that built any.
    pub list_builds: u64,
    pub build_ms: f64,
    /// Entity-store chunks tessellated, for the drawing and for the working viewport's contents.
    pub part_builds: u64,
    pub vp_part_builds: u64,
    /// Drawing mesh updates (frames that meshed pieces of the shown list) and the time of the
    /// last one; pieces meshed (shown or for a list being built).
    pub mesh_builds: u64,
    pub mesh_ms: f64,
    pub piece_meshes: u64,
    /// CPU time of the last prepared frame (overlays included), and of the last GPU encode,
    /// upload and submit.
    pub prepare_ms: f64,
    pub upload_ms: f64,
    pub encode_ms: f64,
    pub upload_bytes: u64,
    /// The drawing list's size.
    pub prims: u64,
    pub verts: u64,
}

/// Model space seen through the working layout viewport, built for an area around it at one
/// view and drawn clipped to it, moved and scaled to the current view (`vp_motion`), so panning
/// and zooming inside the viewport rebuild nothing. Kept as one part per model-space chunk, in
/// pieces like the drawing, so an edit rebuilds only the chunks it changed.
#[derive(Default)]
struct VpContent {
    parts: Vec<Arc<Part>>,
    /// The drawing the parts were built from (holding it keeps their chunk identities unique).
    doc: Option<Arc<Drawing>>,
    uid: u64,
    revision: u64,
    fonts: u64,
    /// What the parts are built for besides the drawing: viewport, zoom band, lineweight and
    /// transparency display.
    key: Option<(Handle, i32, bool, bool)>,
    /// The viewport object as it was when the parts were built (its view decides the frame).
    entity: Option<Arc<Entity>>,
    opts: Options,
    view: (Vec2, f64),
    area: Bounds2,
    /// The vertex origin of its pieces.
    origin: Vec2,
    last_view: (Vec2, f64),
    moved_at: f64,
    /// Changes whenever the parts do.
    builds: u64,
    /// What its pieces were last planned for (parts, origin, background, lineweights).
    planned: Option<u64>,
}

/// Whether viewport object `b` shows model space the way `a` did, its view aside (a pan or zoom
/// inside the viewport moves the built contents instead).
fn same_viewport_but_view(a: &Entity, b: &Entity) -> bool {
    match (&a.kind, &b.kind) {
        (EntityKind::Viewport(x), EntityKind::Viewport(y)) => {
            a.common == b.common && Viewport { view_center: y.view_center, view_height: y.view_height, locked: y.locked, ..x.clone() } == *y
        }
        _ => false,
    }
}

/// Above this many chunks a layer change is built progressively instead of at once.
pub const SYNC_LAYER_PARTS: usize = 16;

/// How a list built for view `built` (centre, height) of viewport `vp` maps to its current
/// view, as `p = k p0 + b` on paper.
pub fn vp_motion(vp: &Viewport, built: (Vec2, f64)) -> Option<(f64, Vec2)> {
    let (s, k) = (vp.height / vp.view_height, built.1 / vp.view_height);
    let b = Vec2::new(vp.center.x, vp.center.y) * (1.0 - k) + (built.0 - vp.view_center) * s;
    (k.is_finite() && k > 0.0 && b.is_finite()).then_some((k, b))
}

fn hash_of(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

fn bits(p: Vec2) -> (u64, u64) {
    (p.x.to_bits(), p.y.to_bits())
}

fn rgb_key(c: Rgb) -> (u8, u8, u8) {
    (c.0, c.1, c.2)
}

/// Build options for previews at `scale` pixels per drawing unit (opaque).
fn preview_options(scale: f64) -> Options {
    let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    Options { tolerance: 0.5 / s, min_dash: 2.0 / s, ..Default::default() }
}

/// How a highlight is drawn: lines `width` points wide, solid with fills filled or dashed with
/// fills outlined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub width: f32,
    pub dashed: bool,
}

impl Look {
    /// Selected objects (HIGHLIGHT, SELECTIONEFFECT); `None`: not highlighted.
    pub fn selection(s: &bidcad_engine::Settings) -> Option<Look> {
        s.highlight.then_some(Look { width: 1.5, dashed: s.selectioneffect == 0 })
    }
    /// The object under the cursor (PREVIEWEFFECT: 0 dashed, 1 thicker, 2 both).
    pub fn preview(s: &bidcad_engine::Settings) -> Look {
        Look { width: if s.previeweffect == 0 { 1.0 } else { 2.0 }, dashed: s.previeweffect != 1 }
    }
}

/// The renderer's CPU state: the drawing's display list, every layer's vertex data and what it
/// was built from, and the overlay inputs.
pub struct Scene {
    pub theme: Theme,
    theme_gen: u64,
    canvas: Canvas,
    /// The render target size (device pixels) and whether it is sRGB.
    target: (u32, u32),
    linear_out: bool,
    /// The drawing's display list on screen, one part per entity-store chunk; a list being built
    /// in the background to replace it.
    shown: Option<ListSet>,
    building: Option<Pending>,
    /// Changes whenever the shown list does.
    list_gen: u64,
    serial: u64,
    /// The chunk of each handle in the shown list (highlights).
    handles: HandleIndex,
    /// What the shown pieces were last planned for (list, origin, background, lineweights), and
    /// those pieces: their ranges of the shown list's parts and their keys.
    shown_pieces: Option<u64>,
    shown_layout: Vec<(Range<usize>, u64)>,
    /// Pieces may have lost their last user.
    gc: bool,
    /// The view rests: work on the list being built this frame.
    build_now: bool,
    /// What building a run of entities and meshing a part have recently cost (ms): a slice ends
    /// before a step that would not fit.
    costs: (f64, f64),
    /// The drawing layer: its pieces and the order they are drawn in.
    pub drawing: DrawingPieces,
    /// Symbols of the shown list that are still outlines, and the list they are of.
    symbols: (Symbols, u64),
    vp: VpContent,
    /// The paper view on the previous frame and when it last changed.
    last_view: Option<(Vec2, f64)>,
    view_moved_at: f64,
    /// The index that picking needs, made ahead while there is time; and the drawing (uid,
    /// revision) that has been seen to.
    warming: Option<Warming>,
    warmed: Option<(u64, u64)>,
    /// The hover pick: its inputs and result.
    hover: Option<((u64, u64, (u64, u64)), Option<Handle>)>,
    overlay: CursorOverlay,
    /// Cameras and their ways, drawing units (model space only).
    marks: crate::marks::Marks,
    handle: crate::handle::Flat,
    overlay_gen: u64,
    /// The origin each separately tessellated layer's positions are relative to.
    origins: [Vec2; LAYERS],
    /// Per-layer vertex data, the key it was built for, and whether it waits for upload.
    pub meshes: [MeshData; LAYERS],
    pub keys: [Option<u64>; LAYERS],
    pub pending: [bool; LAYERS],
    pub draws: [LayerDraw; LAYERS],
    pub clear: Rgba,
    pub stats: FrameStats,
    dirty: bool,
    /// A rebuild or rest timer needs another frame.
    again: bool,
}

impl Default for Scene {
    fn default() -> Self {
        Scene::new()
    }
}

const HIDDEN: LayerDraw = LayerDraw {
    visible: false,
    uniform: ViewUniform {
        offset: [0.0, 0.0],
        scale: 1.0,
        linear_out: false,
        center: [0.0, 0.0],
        target: [1.0, 1.0],
        ppp: 1.0,
        dash: 0.0,
        xform: crate::view::IDENTITY_XFORM,
    },
    stencil: Stencil::Off,
    scissor: None,
};

impl Scene {
    pub fn new() -> Scene {
        Scene {
            theme: Theme::default(),
            theme_gen: 0,
            canvas: Canvas::default(),
            target: (1, 1),
            linear_out: false,
            shown: None,
            building: None,
            list_gen: 0,
            serial: 0,
            handles: HandleIndex::default(),
            shown_pieces: None,
            shown_layout: Vec::new(),
            gc: false,
            build_now: false,
            symbols: (Symbols::default(), 0),
            costs: (0.0, 0.0),
            drawing: DrawingPieces::default(),
            vp: VpContent::default(),
            last_view: None,
            view_moved_at: 0.0,
            warming: None,
            warmed: None,
            hover: None,
            overlay: CursorOverlay::default(),
            marks: Default::default(),
            handle: Default::default(),
            overlay_gen: 0,
            origins: [Vec2::ZERO; LAYERS],
            meshes: Default::default(),
            keys: [None; LAYERS],
            pending: [false; LAYERS],
            draws: [HIDDEN; LAYERS],
            clear: Theme::default().background,
            stats: FrameStats::default(),
            dirty: true,
            again: false,
        }
    }

    /// Something changed: draw a frame.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Whether a frame should be drawn (something changed, or a deferred rebuild waits).
    pub fn wants_frame(&self) -> bool {
        self.dirty || self.again
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if theme != self.theme {
            self.theme = theme;
            self.theme_gen = self.theme_gen.wrapping_add(1);
            self.dirty = true;
        }
    }

    /// The colour between the plan and the 3D view.
    pub fn gap_color(&self) -> Rgba {
        self.theme.background
    }

    pub fn canvas(&self) -> Canvas {
        self.canvas
    }

    /// The canvas is `css` CSS pixels at `dpr`; `target` the drawing buffer (device pixels).
    pub fn resize(&mut self, canvas: Canvas, target: (u32, u32)) {
        if canvas != self.canvas || target != self.target {
            self.canvas = canvas;
            self.target = (target.0.max(1), target.1.max(1));
            self.dirty = true;
        }
    }

    /// Whether the render target is an sRGB format (colours are linearised in the shader).
    pub fn set_linear_out(&mut self, linear: bool) {
        if linear != self.linear_out {
            self.linear_out = linear;
            self.dirty = true;
        }
    }

    /// The cursor overlay changed.
    pub fn set_overlay(&mut self, o: CursorOverlay) {
        self.overlay = o;
        self.overlay_gen = self.overlay_gen.wrapping_add(1);
        self.dirty = true;
    }

    /// The handle on what is selected, over the plan.
    pub fn set_handle(&mut self, handle: &crate::handle::Flat) {
        if self.handle != *handle {
            self.handle = handle.clone();
            self.overlay_gen = self.overlay_gen.wrapping_add(1);
            self.dirty = true;
        }
    }

    /// Draw these over the drawing in model space.
    pub fn set_marks(&mut self, marks: &crate::marks::Marks) {
        if self.marks != *marks {
            self.marks = marks.clone();
            self.overlay_gen = self.overlay_gen.wrapping_add(1);
            self.dirty = true;
        }
    }

    /// The GPU's buffers are gone (a new device): every layer is rebuilt and uploaded again.
    pub fn invalidate_gpu(&mut self) {
        self.keys = [None; LAYERS];
        // The pieces' CPU copies are gone once uploaded: mesh the shown ones again, and start a
        // background rebuild over.
        self.drawing.clear();
        self.shown_pieces = None;
        self.shown_layout.clear();
        self.vp.planned = None;
        // A progressive build keeps its parts and meshes its pieces again; a rebuild for the
        // view starts over.
        match self.building.as_mut() {
            Some(p) if p.progressive => p.forget_meshes(),
            _ => self.building = None,
        }
        self.dirty = true;
    }

    /// Layer `i`'s data reached the GPU: a static layer lets its CPU copy go (the display list
    /// stays, so a lost device can rebuild it).
    pub fn uploaded(&mut self, i: usize) {
        if let Some(p) = self.pending.get_mut(i) {
            *p = false;
        }
        if PIECE_LAYERS.contains(&i) {
            self.drawing.uploaded();
        }
        if !DYNAMIC.get(i).copied().unwrap_or(false)
            && let Some(m) = self.meshes.get_mut(i)
        {
            *m = MeshData::default();
        }
    }

    /// Primitives in the drawing's display list on screen.
    pub fn list_prims(&self) -> usize {
        self.shown.as_ref().map_or(0, ListSet::prims)
    }

    /// The paper sheet of the layout on screen.
    pub fn sheet(&self) -> Option<bidcad_engine::render::Sheet> {
        self.shown.as_ref().and_then(|s| s.sheet)
    }

    /// The drawing's display list on screen as one list (a copy: tests and diagnostics).
    pub fn drawing_list(&self) -> Option<DisplayList> {
        self.shown.as_ref().map(ListSet::concat)
    }

    /// The vertex origin of the drawing layer's positions.
    pub fn drawing_origin(&self) -> Option<Vec2> {
        self.shown.as_ref().map(|s| s.origin)
    }

    /// Whether a list is being built over several frames (for the view, or progressively).
    pub fn rebuilding(&self) -> bool {
        self.building.is_some()
    }

    /// Whether the list being built is drawn as it is built (an open, or a change every part
    /// draws).
    pub fn progressive(&self) -> bool {
        self.building.as_ref().is_some_and(|p| p.progressive)
    }

    /// The working viewport's contents as one list (a copy: tests and diagnostics) and the
    /// vertex origin of its pieces.
    pub fn viewport_list(&self) -> Option<(DisplayList, Vec2)> {
        self.vp.key?;
        let mut out = DisplayList::default();
        for p in &self.vp.parts {
            out.append(p.list.clone());
        }
        Some((out, self.vp.origin))
    }

    fn set_mesh(&mut self, i: usize, key: u64, m: MeshData) {
        if let (Some(slot), Some(k), Some(p)) = (self.meshes.get_mut(i), self.keys.get_mut(i), self.pending.get_mut(i)) {
            *slot = m;
            *k = Some(key);
            *p = true;
        }
    }

    fn set_draw(&mut self, i: usize, d: LayerDraw) {
        if let Some(slot) = self.draws.get_mut(i) {
            *slot = d;
        }
    }

    fn world(&self, cam: &Camera, origin: Vec2) -> ViewUniform {
        ViewUniform::world(cam, origin, self.target, self.linear_out)
    }

    fn screen(&self) -> ViewUniform {
        ViewUniform::screen(self.target, self.canvas.dpr, self.linear_out)
    }

    /// Plan the next frame from `session`. `now` is the frame time in milliseconds (rest
    /// timers); `clock` reads a millisecond clock for statistics and for the time a background
    /// rebuild may take this frame ([`SLICE_MS`]). False when there is nothing to draw this frame.
    pub fn prepare(&mut self, session: &Session, now: f64, clock: &dyn Fn() -> f64) -> bool {
        let t0 = clock();
        self.dirty = false;
        self.again = false;
        self.draws = [HIDDEN; LAYERS];
        self.clear = self.theme.background;
        let Ok(st) = session.state() else {
            return true;
        };
        let pv = st.paper_view();
        let ev = st.view();
        let cam_paper = Camera { center: pv.center, height: pv.height, canvas: self.canvas };
        let cam_edit = Camera { center: ev.center, height: ev.height, canvas: self.canvas };
        if !(cam_paper.center.is_finite() && cam_paper.height.is_finite() && cam_paper.height > 0.0) {
            return true;
        }
        let view_now = (pv.center, pv.height);
        if self.last_view != Some(view_now) {
            self.last_view = Some(view_now);
            self.view_moved_at = now;
        }
        let split = split_viewport(st);
        self.ensure_list(session, st, &cam_paper, split.as_ref().map(|s| s.0), now, clock);
        // A progressive build draws for the sheet it is built for.
        let sheet = match self.building.as_ref().filter(|p| p.progressive) {
            Some(p) => p.set.sheet,
            None => self.shown.as_ref().and_then(|l| l.sheet),
        };
        let bg = if sheet.is_some() { self.theme.paper.to_rgb() } else { self.theme.background.to_rgb() };
        self.clear = if sheet.is_some() { self.theme.paper_surround } else { self.theme.background };
        let lwdisplay = session.settings.lwdisplay;
        self.advance_building(bg, lwdisplay, clock, t0);
        self.make_symbols(bg, lwdisplay, now, clock, t0);
        self.ensure_pieces(bg, lwdisplay, clock);
        self.warm_index(st, clock, t0);

        // The drawing: the shown list, or what a progressive build draws so far.
        let drawn = match self.building.as_ref().filter(|p| p.progressive) {
            Some(p) => {
                let live = |k: u64| self.drawing.pieces.contains_key(&k);
                Some((p.set.origin, p.drawn_parts(&live).into_iter().filter(|q| !q.infinite.is_empty()).collect::<Vec<_>>()))
            }
            None => self.shown.as_ref().map(|s| (s.origin, s.parts.iter().filter(|q| !q.infinite.is_empty()).cloned().collect())),
        };
        if let Some((origin, infinite)) = drawn {
            self.keys[LAYER_DRAWING] = Some(self.drawing.generation);
            if self.drawing.dirty {
                self.pending[LAYER_DRAWING] = true;
            }
            self.set_draw(LAYER_DRAWING, LayerDraw { visible: true, uniform: self.world(&cam_paper, origin), stencil: Stencil::Off, scissor: None });
            // Infinite lines, clipped to the view.
            let mut m = std::mem::take(&mut self.meshes[LAYER_INFINITE]);
            m.clear();
            for part in &infinite {
                overlay::infinite_lines(&mut m, &cam_paper, &part.list, &part.infinite, bg);
            }
            let key = hash_of((self.list_gen, self.drawing.generation, bits(cam_paper.center), cam_paper.height.to_bits(), rgb_key(bg), self.target));
            let changed = self.keys[LAYER_INFINITE] != Some(key);
            self.meshes[LAYER_INFINITE] = m;
            if changed {
                self.keys[LAYER_INFINITE] = Some(key);
                self.pending[LAYER_INFINITE] = true;
            }
            self.set_draw(LAYER_INFINITE, LayerDraw { visible: true, uniform: self.screen(), stencil: Stencil::Off, scissor: None });
        }

        // Grid and axes, or the sheet.
        self.under(session, st, &cam_paper, sheet.as_ref());

        // The working viewport's contents.
        let clip_mode = match &split {
            Some((h, vp, clip)) => self.viewport(st, *h, vp, clip.as_ref(), &cam_paper, bg, lwdisplay, session.settings.transparency_display, now),
            None => {
                if self.vp.key.is_some() || !self.drawing.vp_order.is_empty() {
                    self.vp = VpContent::default();
                    self.drawing.set_vp_order(Vec::new());
                    self.gc = true;
                }
                None
            }
        };
        if self.gc {
            self.gc = false;
            let also: Vec<u64> = self.building.as_ref().map(|b| b.meshed.iter().chain(&b.fallback).flatten().copied().collect()).unwrap_or_default();
            self.drawing.retain(&also);
        }

        // Selection and hover highlights.
        let sel = st.selection.clone();
        self.highlights(session, st, &sel, &cam_paper, &cam_edit, clip_mode, split.is_some());
        // Dragged objects and the rubber band.
        self.previews(session, st, &cam_edit, bg);
        // Cursor, grips, markers, the selection window.
        self.over(session, &sel, &cam_paper, &cam_edit, split.as_ref());

        self.stats.frames += 1;
        self.stats.prepare_ms = clock() - t0;
        true
    }

    /// The options the drawing's list is built with at zoom band `b`.
    fn list_options(key: &BuildKey, view_height: f64, window: Option<Bounds2>) -> Options {
        Options {
            tolerance: 2f64.powi(key.band) * 0.5,
            min_dash: 2f64.powi(key.lod) * 2.0,
            text: true,
            fill: true,
            lineweights: key.lwdisplay,
            view_height,
            plot_style_table: None,
            view: window,
            transparency: key.transparency,
            skip_viewport: key.split,
            cancel: None,
        }
    }

    /// A new list is on screen.
    fn install(&mut self, set: ListSet) {
        self.stats.list_builds += 1;
        self.stats.prims = set.prims() as u64;
        self.stats.verts = set.verts() as u64;
        self.shown = Some(set);
        self.list_gen = self.list_gen.wrapping_add(1);
        self.gc = true;
    }

    /// Start building the whole list for `key` progressively, drawn piece by piece as it is
    /// built: after an open, a switch to another drawing or space, or a change every part may
    /// draw. `reuse`: parts still exact. For the same drawing the shown pieces stay on screen
    /// until each new one is meshed.
    fn start_progressive(&mut self, st: &DocState, key: BuildKey, cam: &Camera, visible: Bounds2, reuse: HashMap<usize, Arc<Part>>) {
        let opts = Self::list_options(&key, cam.height, build_window(&[visible]));
        let shown = self.shown.as_ref().filter(|s| s.uid == st.uid && s.key.space == key.space);
        // The vertex origin is fixed before anything is built: the shown list's when it is near
        // the view (its pieces then stand in, drawn with the same uniform), else the view's.
        let origin = match shown {
            Some(s) if near(s.origin, cam, ORIGIN_SOFT) => s.origin,
            _ => mesh::choose_origin(&visible, cam.center, cam.height),
        };
        let fallback = shown.filter(|s| s.origin == origin && self.shown_pieces.is_some()).map(|s| Fallback::of(s, &self.shown_layout));
        if shown.is_none() {
            // Another drawing or space: nothing of the old one stays on screen.
            self.shown = None;
            self.shown_pieces = None;
            self.shown_layout.clear();
            self.handles.clear();
            self.list_gen = self.list_gen.wrapping_add(1);
        }
        let doc = Arc::clone(&st.doc);
        let sheet = SpaceBuild::new(&doc, &key.space, &opts).sheet();
        let set = ListSet {
            uid: st.uid,
            revision: st.revision,
            doc,
            fonts: bidcad_engine::render::font_fingerprint(),
            key,
            opts,
            sheet,
            parts: Vec::new(),
            bounds: Bounds2::EMPTY,
            origin,
        };
        self.building = Some(Pending::progressive(set, &reuse, fallback, visible));
        self.build_now = true;
        self.gc = true;
    }

    /// Keep the drawing's list up to date: an edit rebuilds the chunks it changed at once; a new
    /// zoom band, a view outside the built area or a vertex origin far from the view start a
    /// background rebuild once the view rests ([`Scene::advance_building`] works on it).
    fn ensure_list(&mut self, session: &Session, st: &DocState, cam: &Camera, split: Option<Handle>, now: f64, clock: &dyn Fn() -> f64) {
        let b = band(cam.pixel_size());
        let key = BuildKey {
            band: b,
            lod: b,
            lwdisplay: session.settings.lwdisplay,
            transparency: session.settings.transparency_display,
            space: st.space.clone(),
            split,
        };
        let visible = cam.world_bounds();
        let source = |fonts: u64| Source { uid: st.uid, revision: st.revision, doc: Arc::clone(&st.doc), fonts };

        // A list drawn while it is built (an open, or a change every part draws) follows edits:
        // the parts of chunks they did not change are kept, the others built (first) again.
        if let Some(p) = self.building.as_mut().filter(|p| p.progressive)
            && p.set.uid == st.uid
            && p.set.key.same_content(&key)
        {
            let mut restart = false;
            if !Arc::ptr_eq(&p.set.doc, &st.doc) || p.set.revision != st.revision {
                let fonts = bidcad_engine::render::font_fingerprint();
                if fonts != p.set.fonts {
                    restart = true;
                } else if Arc::ptr_eq(&p.set.doc, &st.doc) {
                    p.set.revision = st.revision;
                } else {
                    match context_change(&p.set.doc, &st.doc, &st.space) {
                        ContextChange::Same => p.follow(source(fonts), &|_, _| true),
                        ContextChange::Layers(ch) => p.follow(source(fonts), &|part, ents| !ch.touches(part.deps(ents))),
                        ContextChange::Other => restart = true,
                    }
                }
            }
            if !restart {
                p.visible = visible;
                self.build_now = true;
                return;
            }
        }

        // The drawing changed: what it changed is rebuilt now (an edit is never drawn late).
        let mut full = true;
        let mut reuse: HashMap<usize, Arc<Part>> = HashMap::new();
        if let Some(set) = self.shown.as_mut()
            && set.uid == st.uid
            && set.key.same_content(&key)
        {
            full = false;
            if !Arc::ptr_eq(&set.doc, &st.doc) || set.revision != st.revision {
                let fonts = bidcad_engine::render::font_fingerprint();
                let change = if fonts == set.fonts { context_change(&set.doc, &st.doc, &st.space) } else { ContextChange::Other };
                // A layer change rebuilds at once the chunks drawing on those layers, unless
                // there are many (then it is drawn progressively, the others kept).
                let (stale, layers) = match &change {
                    ContextChange::Layers(ch) => {
                        let (stale, fresh) = set.layer_stale(&st.doc, ch);
                        if stale.len().saturating_add(fresh) > SYNC_LAYER_PARTS {
                            reuse =
                                set.parts.iter().filter(|p| p.viewports == 0 && !stale.contains(&p.key)).map(|p| (p.key, Arc::clone(p))).collect();
                            full = true;
                        }
                        (stale, Some(ch))
                    }
                    ContextChange::Same => (HashSet::new(), None),
                    ContextChange::Other => {
                        full = true;
                        (HashSet::new(), None)
                    }
                };
                if full {
                    // Built progressively below.
                } else if Arc::ptr_eq(&set.doc, &st.doc) {
                    // A new revision of the same drawing (`Session::touch`): nothing to rebuild.
                    set.revision = st.revision;
                } else {
                    let t = clock();
                    let built = set.update(source(fonts), &mut self.serial, clock() > 0.0, &|p, _| stale.contains(&p.key));
                    self.stats.build_ms = clock() - t;
                    self.stats.part_builds += built as u64;
                    self.stats.list_builds += 1;
                    self.stats.prims = set.prims() as u64;
                    self.stats.verts = set.verts() as u64;
                    self.list_gen = self.list_gen.wrapping_add(1);
                    // A background rebuild keeps the parts of the chunks that did not change.
                    if let Some(p) = self.building.as_mut() {
                        match layers {
                            Some(ch) => p.follow(source(fonts), &|part, ents| !ch.touches(part.deps(ents))),
                            None => p.follow(source(fonts), &|_, _| true),
                        }
                    }
                }
            }
        }
        if full {
            self.start_progressive(st, key, cam, visible, reuse);
            return;
        }
        if self.building.as_ref().is_some_and(|p| p.progressive) {
            // The change a progressive build was for was undone: the shown list is current.
            self.building = None;
            self.shown_pieces = None;
            self.gc = true;
        }
        let Some(set) = self.shown.as_mut() else { return };

        // The view.
        let inside = set.window().is_none_or(|w| visible.is_empty() || w.contains_box(&visible));
        let fresh = mesh::choose_origin(&set.bounds, cam.center, cam.height);
        let far = |origin: Vec2, reach: f64| fresh != origin && !near(origin, cam, reach);
        if far(set.origin, ORIGIN_HARD) {
            // Too far for f32 positions around the view: re-mesh now (no tessellation).
            set.origin = fresh;
        }
        let origin_ok = !far(set.origin, ORIGIN_SOFT);
        if set.key == key && inside && origin_ok {
            if self.building.take().is_some() {
                self.gc = true;
            }
            return;
        }
        if now - self.view_moved_at < VIEW_SETTLE_MS {
            self.again = true;
            return;
        }
        let stale =
            self.building.as_ref().is_none_or(|p| p.set.key != key || !p.set.window().is_none_or(|w| visible.is_empty() || w.contains_box(&visible)));
        if stale {
            // Only the origin moved: the same parts, meshed again around the view.
            let reuse = set.key == key && inside;
            let opts = if reuse { set.opts.clone() } else { Self::list_options(&key, cam.height, build_window(&[visible])) };
            let skeleton = ListSet {
                uid: set.uid,
                revision: set.revision,
                doc: Arc::clone(&set.doc),
                fonts: set.fonts,
                key,
                opts,
                sheet: None,
                parts: Vec::new(),
                bounds: Bounds2::EMPTY,
                origin: fresh,
            };
            self.building = Some(Pending::new(skeleton, Some(&*set)));
            self.gc = true;
        }
        // `advance_building` works on it this frame.
        self.build_now = true;
    }

    /// Work on the list being built until `deadline` (only once the view rests): mesh each piece
    /// as soon as its parts are built, else build on. Parts are built a run of entities at a time
    /// and pieces meshed a part at a time, so a frame overruns its slice by one of those at most.
    /// The list goes on screen once every piece is meshed.
    fn advance_building(&mut self, bg: Rgb, lwdisplay: bool, clock: &dyn Fn() -> f64, t0: f64) {
        let Some(p) = self.building.as_mut() else { return };
        self.again = true;
        if !std::mem::take(&mut self.build_now) {
            return;
        }
        let deadline = t0 + if p.progressive { OPEN_SLICE_MS } else { SLICE_MS };
        let t = clock();
        let (mut built, mut meshed, mut mesh_ms) = (0u64, 0u64, 0.0);
        let order = p.order.clone();
        // Every frame does something, however little time is left.
        let mut worked = false;
        'work: loop {
            for &i in &order {
                if p.meshed.get(i).copied().flatten().is_some() {
                    continue;
                }
                let Some(parts) = p.piece_parts(i) else { continue };
                let key = drawing::piece_key(&parts, p.set.origin, bg, lwdisplay);
                // Pieces meshed before an edit re-planned the build are taken as they are.
                if !self.drawing.pieces.contains_key(&key) {
                    if worked && clock() + self.costs.1 >= deadline {
                        break 'work;
                    }
                    worked = true;
                    let tm = clock();
                    let mut work = p.mesh.take().filter(|w| w.key == key).unwrap_or_else(|| MeshWork::new(key, &parts));
                    let done = work.advance(&parts, p.set.origin, bg, lwdisplay, &mut in_time(clock, deadline, &mut self.costs.1));
                    mesh_ms += clock() - tm;
                    if !done {
                        p.mesh = Some(work);
                        break 'work;
                    }
                    self.drawing.insert(key, work.mesh);
                    meshed += 1;
                }
                if let Some(slot) = p.meshed.get_mut(i) {
                    *slot = Some(key);
                }
            }
            if worked && clock() + self.costs.0 >= deadline {
                break;
            }
            worked = true;
            match p.build_next(&mut self.serial, clock() > 0.0, &mut in_time(clock, deadline, &mut self.costs.0)) {
                Built::Part => built += 1,
                Built::Started | Built::Nothing => break,
            }
        }
        if built > 0 {
            self.stats.build_ms = clock() - t - mesh_ms;
            self.stats.part_builds += built;
        }
        if meshed > 0 {
            self.stats.mesh_ms = mesh_ms;
            self.stats.piece_meshes += meshed;
            if p.progressive {
                // The pieces just meshed go on screen now.
                self.stats.mesh_builds += 1;
            }
        }
        let done = p.parts_done() && p.meshed.iter().all(Option::is_some);
        if p.progressive && !done {
            let pieces = &self.drawing.pieces;
            let order = p.drawn_order(&|k| pieces.contains_key(&k));
            self.drawing.set_order(order);
        }
        if done {
            self.again = false;
            if let Some(set) = self.building.take().and_then(Pending::finish) {
                self.install(set);
            }
        }
    }

    /// Symbols of 3D objects that take time to work out show as outlines first: work on them for a
    /// moment while the view rests, and draw each piece again when all of its symbols are ready.
    /// (A host without a clock draws them at once.)
    fn make_symbols(&mut self, bg: Rgb, lwdisplay: bool, now: f64, clock: &dyn Fn() -> f64, t0: f64) {
        // A list on its way is made with the symbols there are: those of the old one can wait.
        if self.building.is_some() {
            return;
        }
        let Some(set) = self.shown.as_mut() else { return };
        if self.symbols.1 != self.list_gen {
            self.symbols = (Symbols::of(set), self.list_gen);
        }
        let symbols = &mut self.symbols.0;
        if symbols.is_empty() {
            return;
        }
        let again = std::mem::replace(&mut self.again, true);
        if now - self.view_moved_at < VIEW_SETTLE_MS {
            return;
        }
        let deadline = t0 + SLICE_MS;
        let Some(parts) = symbols.advance(set, &mut self.serial, &mut || clock() < deadline) else { return };
        let key = drawing::piece_key(&parts, set.origin, bg, lwdisplay);
        let mut work = symbols.mesh.take().filter(|w| w.key == key).unwrap_or_else(|| MeshWork::new(key, &parts));
        if !work.advance(&parts, set.origin, bg, lwdisplay, &mut in_time(clock, deadline, &mut self.costs.1)) {
            symbols.mesh = Some(work);
            return;
        }
        self.drawing.insert(key, work.mesh);
        let built = symbols.show(set);
        self.stats.part_builds += built as u64;
        self.stats.piece_meshes += 1;
        self.stats.list_builds += 1;
        self.stats.prims = set.prims() as u64;
        self.stats.verts = set.verts() as u64;
        self.list_gen = self.list_gen.wrapping_add(1);
        self.symbols.1 = self.list_gen;
        self.again = again || !self.symbols.0.is_empty();
    }

    /// Once the list is on screen, measure the drawing for picking and snapping: the first move of
    /// the cursor over a large drawing would wait for it. (A host without a clock does it when it
    /// is needed.)
    fn warm_index(&mut self, st: &DocState, clock: &dyn Fn() -> f64, t0: f64) {
        if self.building.is_some() || clock() <= 0.0 {
            return;
        }
        let Some(store) = st.doc.space(&st.edit_space()) else { return };
        let now = (st.uid, st.revision);
        if self.warmed != Some(now) {
            self.warmed = Some(now);
            // From the start after any edit: layers and blocks count too.
            self.warming = Warming::of(&st.doc, store);
        }
        let Some(w) = self.warming.as_mut() else { return };
        if w.advance(&st.doc, &mut || clock() - t0 < SLICE_MS) {
            self.warming = None;
        } else {
            self.again = true;
        }
    }

    /// Make sure every piece of the shown list is meshed for `bg` and `lwdisplay`, and the
    /// drawing layer draws them in order.
    fn ensure_pieces(&mut self, bg: Rgb, lwdisplay: bool, clock: &dyn Fn() -> f64) {
        if self.progressive() {
            // The progressive build decides what is drawn.
            return;
        }
        let Some(set) = self.shown.as_ref() else {
            if !self.drawing.order.is_empty() {
                self.drawing.set_order(Vec::new());
                self.gc = true;
            }
            return;
        };
        let plan = hash_of((self.list_gen, bits(set.origin), rgb_key(bg), lwdisplay));
        if self.shown_pieces == Some(plan) {
            return;
        }
        let t = clock();
        let mut meshed = 0u64;
        let mut order = Vec::new();
        let mut layout = Vec::new();
        for r in drawing::partition(set.parts.iter().map(|p| p.key)) {
            let parts = set.parts.get(r.clone()).unwrap_or(&[]);
            let key = drawing::piece_key(parts, set.origin, bg, lwdisplay);
            if !self.drawing.pieces.contains_key(&key) {
                self.drawing.insert(key, drawing::mesh_piece(parts, set.origin, bg, lwdisplay));
                meshed += 1;
            }
            order.push(key);
            layout.push((r, key));
        }
        self.drawing.set_order(order);
        self.shown_layout = layout;
        if meshed > 0 {
            self.stats.mesh_builds += 1;
            self.stats.mesh_ms = clock() - t;
            self.stats.piece_meshes += meshed;
        }
        self.shown_pieces = Some(plan);
        self.gc = true;
    }

    /// The highlight of `handles` built from the parts of the shown list that draw them, in
    /// drawing order (the same bytes as from one whole list).
    fn parts_highlight(&mut self, handles: &[Handle], origin: Vec2, color: [u8; 4], look: Look) -> MeshData {
        let mut m = MeshData::default();
        let Some(set) = self.shown.as_ref() else { return m };
        self.handles.sync(&set.parts);
        let pos: HashMap<usize, usize> = set.parts.iter().enumerate().map(|(i, p)| (p.key, i)).collect();
        let mut by_part: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &h in handles {
            if let Some(&i) = self.handles.chunk_of(h).and_then(|k| pos.get(&k))
                && let Some(part) = set.parts.get(i)
            {
                by_part.entry(i).or_default().extend_from_slice(part.prims_of(h));
            }
        }
        for (i, mut prims) in by_part {
            prims.sort_unstable();
            prims.dedup();
            if let Some(part) = set.parts.get(i) {
                m.append(&mesh::build_highlight_mesh(&part.list, &prims, origin, color, look.width, look.dashed));
            }
        }
        m
    }

    fn under(&mut self, session: &Session, st: &DocState, cam: &Camera, sheet: Option<&bidcad_engine::render::Sheet>) {
        let s = session.drafting_settings();
        let (origin, angle) = bidcad_engine::snap::grid_frame(&st.doc);
        let g = GridSpec { on: s.gridmode, iso: s.isodraft, unit: s.gridunit, major_every: s.gridmajor, origin, angle };
        let key = hash_of((
            bits(cam.center),
            cam.height.to_bits(),
            self.target,
            self.canvas.dpr.to_bits(),
            self.theme_gen,
            sheet.map(|sh| (bits(sh.size), bits(sh.printable.min), bits(sh.printable.max))),
            (g.on, g.iso, bits(g.unit), g.major_every, bits(g.origin), g.angle.to_bits()),
        ));
        if self.keys[LAYER_UNDER] != Some(key) || self.keys[LAYER_UNDER_DASHED] != Some(key) {
            let mut solid = std::mem::take(&mut self.meshes[LAYER_UNDER]);
            let mut dashed = std::mem::take(&mut self.meshes[LAYER_UNDER_DASHED]);
            solid.clear();
            dashed.clear();
            match sheet {
                Some(sh) => overlay::sheet(&mut solid, &mut dashed, cam, sh, &self.theme),
                None => overlay::grid(&mut solid, cam, &g, &self.theme),
            }
            self.set_mesh(LAYER_UNDER, key, solid);
            self.set_mesh(LAYER_UNDER_DASHED, key, dashed);
        }
        let u = self.screen();
        self.set_draw(LAYER_UNDER, LayerDraw { visible: true, uniform: u, stencil: Stencil::Off, scissor: None });
        self.set_draw(LAYER_UNDER_DASHED, LayerDraw { visible: true, uniform: u.with_dash(4.0 * 2.0), stencil: Stencil::Off, scissor: None });
    }

    /// The working viewport's contents and its stencil mask; returns how its highlights are
    /// clipped.
    #[allow(clippy::too_many_arguments)]
    fn viewport(
        &mut self,
        st: &DocState,
        h: Handle,
        vp: &Viewport,
        clip: Option<&PolyClip>,
        cam_paper: &Camera,
        bg: Rgb,
        lwdisplay: bool,
        transparency: bool,
        now: f64,
    ) -> Option<(Stencil, Option<[u32; 4]>)> {
        let rect = match clip {
            Some(p) => p.bounds(),
            None => overlay::viewport_rect(Vec2::new(vp.center.x, vp.center.y), vp.width, vp.height),
        };
        let b = band(cam_paper.pixel_size());
        let key = (h, b, lwdisplay, transparency);
        let c = &mut self.vp;
        let view = (vp.view_center, vp.view_height);
        if view != c.last_view {
            c.last_view = view;
            c.moved_at = now;
        }
        let built = c.key == Some(key) && c.uid == st.uid;
        let rebuild = match vp_motion(vp, c.view).filter(|_| built) {
            Some((k, off)) => {
                let visible = Bounds2::new((rect.min - off) / k, (rect.max - off) / k);
                let zoomed = (k - 1.0).abs() > 1e-9;
                let still = now - c.moved_at;
                if zoomed && still < VP_SETTLE_MS {
                    self.again = true;
                }
                !(0.5..2.0).contains(&k) || !c.area.contains_box(&visible) || (zoomed && still >= VP_SETTLE_MS)
            }
            None => true,
        };
        let entity = st.doc.space(&st.space).and_then(|s| s.get(h)).cloned();
        let mut rebuild = rebuild;
        if !rebuild && (c.doc.as_ref().is_none_or(|d| !Arc::ptr_eq(d, &st.doc)) || c.revision != st.revision) {
            // The drawing changed: rebuild the chunks it changed, or everything (at the current
            // view) when what the viewport shows or how every part draws changed.
            let fonts = bidcad_engine::render::font_fingerprint();
            let same_vp = match (&c.entity, &entity) {
                (Some(a), Some(e)) => same_viewport_but_view(a, e),
                (None, None) => true,
                _ => false,
            };
            let change = match &c.doc {
                Some(old) if same_vp && fonts == c.fonts => context_change(old, &st.doc, &st.space),
                _ => ContextChange::Other,
            };
            match change {
                ContextChange::Same => self.update_vp(st, &|_, _| false),
                ContextChange::Layers(ch) if !entity.as_ref().is_some_and(|e| ch.touches_layer(&e.common.layer)) => {
                    self.update_vp(st, &|p, ents| ch.touches(p.deps(ents)))
                }
                _ => rebuild = true,
            }
        }
        let c = &mut self.vp;
        if rebuild {
            let area = rect.expand(rect.width().max(rect.height()) * 0.5);
            let opts = Options {
                tolerance: 2f64.powi(b) * 0.5,
                min_dash: 2f64.powi(b) * 2.0,
                lineweights: lwdisplay,
                view_height: cam_paper.height,
                view: Some(area),
                transparency,
                ..Options::default()
            };
            c.key = Some(key);
            c.uid = st.uid;
            c.view = view;
            c.area = area;
            c.opts = opts;
            c.origin = if area.center().is_finite() { area.center() } else { Vec2::ZERO };
            c.entity = entity;
            c.parts.clear();
            self.update_vp(st, &|_, _| true);
        }
        let c = &self.vp;
        let (k, off) = vp_motion(vp, c.view)?;
        let origin = c.origin;
        let plan = hash_of((c.builds, bits(origin), rgb_key(bg), lwdisplay));
        if c.planned != Some(plan) {
            let mut order = Vec::new();
            for r in drawing::partition(c.parts.iter().map(|p| p.key)) {
                let parts = c.parts.get(r).unwrap_or(&[]);
                let key = drawing::piece_key(parts, origin, bg, lwdisplay);
                if !self.drawing.pieces.contains_key(&key) {
                    self.drawing.insert(key, drawing::mesh_piece(parts, origin, bg, lwdisplay));
                }
                order.push(key);
            }
            self.drawing.set_vp_order(order);
            self.vp.planned = Some(plan);
            self.gc = true;
        }
        self.keys[LAYER_VIEWPORT] = Some(self.drawing.vp_generation);
        if self.drawing.dirty {
            self.pending[LAYER_VIEWPORT] = true;
        }
        // Paper p = k p0 + off; positions are p0 - origin: p - origin = k (p0 - origin) + t.
        let t = origin * k + off - origin;
        let xform = [k as f32, 0.0, 0.0, k as f32, t.x as f32, t.y as f32];
        let mode = match clip {
            Some(p) => {
                let outline = p.polygon();
                let o = Bounds2::from_points(outline.iter().copied());
                let morigin = if o.is_empty() { Vec2::ZERO } else { o.center() };
                let key = hash_of(outline.iter().map(|q| bits(*q)).collect::<Vec<_>>());
                if self.keys[LAYER_MASK] != Some(key) {
                    let mut m = MeshData::default();
                    if let Some((&first, rest)) = outline.split_first() {
                        for w in rest.windows(2) {
                            if let [a, b] = w
                                && let (Some(p0), Some(p1), Some(p2)) = (mesh::rel(first, morigin), mesh::rel(*a, morigin), mesh::rel(*b, morigin))
                            {
                                m.tri(p0, p1, p2, [0, 0, 0, 255]);
                            }
                        }
                    }
                    self.set_mesh(LAYER_MASK, key, m);
                }
                self.set_draw(
                    LAYER_MASK,
                    LayerDraw { visible: true, uniform: self.world(cam_paper, morigin), stencil: Stencil::Mask, scissor: None },
                );
                (Stencil::Inside, None)
            }
            None => (Stencil::Off, Some(self.scissor_of(cam_paper, &rect)?)),
        };
        self.set_draw(
            LAYER_VIEWPORT,
            LayerDraw { visible: true, uniform: self.world(cam_paper, origin).with_xform(xform), stencil: mode.0, scissor: mode.1 },
        );
        Some(mode)
    }

    /// Bring the working viewport's parts up to `st` (built for the stored viewport object, area
    /// and options): parts of unchanged chunks are kept unless `stale` (given the part and its
    /// chunk) says otherwise, the others are built now.
    fn update_vp(&mut self, st: &DocState, stale: &dyn Fn(&Part, &[Arc<Entity>]) -> bool) {
        let c = &mut self.vp;
        // Chunk identities compare while the drawing the parts were built from is held (`c.doc`).
        let old: HashMap<usize, Arc<Part>> = c.parts.iter().map(|p| (p.key, Arc::clone(p))).collect();
        let mut parts = Vec::with_capacity(c.parts.len() + 1);
        let mut built = 0u64;
        if let Some(e) = &c.entity
            && let Some(vb) = ViewportBuild::of_entity(&st.doc, &st.space, e, c.area, &c.opts)
        {
            let mut expanded = 0usize;
            for (k, ents) in st.doc.model.chunk_slices() {
                let p = match old.get(&k).filter(|p| p.reusable(expanded) && !stale(p, ents)) {
                    Some(p) => Arc::clone(p),
                    None => {
                        built += 1;
                        let serial = drawing::next_serial(&mut self.serial);
                        Arc::new(Part::of_list(k, vb.part(ents, expanded), ents, 0, expanded, serial))
                    }
                };
                expanded = expanded.saturating_add(p.list.expanded);
                parts.push(p);
            }
        }
        if built > 0 || parts.iter().map(|p| p.key).ne(c.parts.iter().map(|p| p.key)) {
            c.builds = c.builds.wrapping_add(1);
        }
        c.parts = parts;
        c.doc = Some(Arc::clone(&st.doc));
        c.revision = st.revision;
        c.fonts = bidcad_engine::render::font_fingerprint();
        self.stats.vp_part_builds += built;
    }

    /// The device-pixel rectangle of a paper area, clamped to the target; `None` when empty.
    fn scissor_of(&self, cam: &Camera, r: &Bounds2) -> Option<[u32; 4]> {
        let a = cam.to_px(Vec2::new(r.min.x, r.max.y));
        let b = cam.to_px(Vec2::new(r.max.x, r.min.y));
        let (tw, th) = (f64::from(self.target.0), f64::from(self.target.1));
        let x0 = a[0].min(b[0]).floor().clamp(0.0, tw);
        let y0 = a[1].min(b[1]).floor().clamp(0.0, th);
        let x1 = a[0].max(b[0]).ceil().clamp(0.0, tw);
        let y1 = a[1].max(b[1]).ceil().clamp(0.0, th);
        (x1 > x0 && y1 > y0).then_some([x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32])
    }

    #[allow(clippy::too_many_arguments)]
    fn highlights(
        &mut self,
        session: &Session,
        st: &DocState,
        sel: &[Handle],
        cam_paper: &Camera,
        cam_edit: &Camera,
        clip: Option<(Stencil, Option<[u32; 4]>)>,
        in_viewport: bool,
    ) {
        let s = &session.settings;
        let (stencil, scissor) = clip.unwrap_or((Stencil::Off, None));
        // Selection.
        if let Some(look) = Look::selection(s)
            && !sel.is_empty()
        {
            let color = self.theme.selection.premul();
            if in_viewport {
                self.entity_highlight(LAYER_HIGHLIGHT, st, sel, cam_edit, color, look, stencil, scissor);
            } else {
                self.list_highlight(LAYER_HIGHLIGHT, sel, cam_paper, color, look);
            }
        }
        // The object under the cursor.
        let hover = self.hover_pick(session, st, cam_edit);
        if let Some(h) = hover.filter(|h| !sel.contains(h)) {
            let look = Look::preview(s);
            let color = self.theme.hover.premul();
            if in_viewport {
                self.entity_highlight(LAYER_HOVER, st, &[h], cam_edit, color, look, stencil, scissor);
            } else {
                self.list_highlight(LAYER_HOVER, &[h], cam_paper, color, look);
            }
        }
    }

    /// A highlight of `handles` from the drawing's own list, rebuilt only when the list, the
    /// handles, the vertex origin or the look change.
    fn list_highlight(&mut self, layer: usize, handles: &[Handle], cam: &Camera, color: [u8; 4], look: Look) {
        // Drawn with the drawing layer's origin (the same f32 positions under the highlight).
        let Some(origin) = self.shown.as_ref().map(|l| l.origin) else { return };
        let key = hash_of((self.list_gen, handles, bits(origin), color, look.width.to_bits(), look.dashed, layer));
        if self.keys.get(layer).copied().flatten() != Some(key) {
            let m = self.parts_highlight(handles, origin, color, look);
            self.set_mesh(layer, key, m);
        }
        let u = self.world(cam, origin).with_dash(if look.dashed { HIGHLIGHT_DASH } else { 0.0 });
        self.set_draw(layer, LayerDraw { visible: true, uniform: u, stencil: Stencil::Off, scissor: None });
    }

    /// A highlight of `handles` tessellated on its own (model space seen through a viewport,
    /// whose contents can't be looked up in the layout's list), cached per zoom band.
    #[allow(clippy::too_many_arguments)]
    fn entity_highlight(
        &mut self,
        layer: usize,
        st: &DocState,
        handles: &[Handle],
        cam: &Camera,
        color: [u8; 4],
        look: Look,
        stencil: Stencil,
        scissor: Option<[u32; 4]>,
    ) {
        let tolerance = 2f64.powi(band(cam.pixel_size())) * 0.5;
        let key =
            hash_of((st.uid, st.revision, Arc::as_ptr(&st.doc) as usize, tolerance.to_bits(), handles, color, look.width.to_bits(), look.dashed));
        if self.keys.get(layer).copied().flatten() != Some(key) {
            let ents = handles.iter().filter_map(|h| st.doc.model.get(*h)).map(|e| e.as_ref());
            let list = bidcad_engine::render::build_entities(&st.doc, ents, &Options { tolerance, ..Default::default() });
            let origin = if list.bounds.is_empty() { Vec2::ZERO } else { list.bounds.center() };
            let all: Vec<usize> = (0..list.prims.len()).collect();
            let m = mesh::build_highlight_mesh(&list, &all, origin, color, look.width, look.dashed);
            self.set_mesh(layer, key, m);
            if let Some(o) = self.origins.get_mut(layer) {
                *o = origin;
            }
        }
        let origin = self.origins.get(layer).copied().unwrap_or(Vec2::ZERO);
        let u = self.world(cam, origin).with_dash(if look.dashed { HIGHLIGHT_DASH } else { 0.0 });
        self.set_draw(layer, LayerDraw { visible: true, uniform: u, stencil, scissor });
    }

    fn hover_pick(&mut self, session: &Session, st: &DocState, cam: &Camera) -> Option<Handle> {
        let (Some(_), Some(p)) = (self.overlay.cursor, self.overlay.pointer) else {
            self.hover = None;
            return self.overlay.hover;
        };
        // It would wait for the whole index.
        if self.warming.is_some() || !session.previews_selection() || session.pending_window.is_some() {
            return None;
        }
        let k = (st.uid, st.revision, bits(p));
        if let Some((key, h)) = self.hover
            && key == k
        {
            return h;
        }
        let h = hovered(session, st, p, cam.pixel_size());
        self.hover = Some((k, h));
        h
    }

    fn previews(&mut self, session: &Session, st: &DocState, cam: &Camera, bg: Rgb) {
        let ov = std::mem::take(&mut self.overlay);
        self.previews_of(&ov, session, st, cam, bg);
        self.overlay = ov;
    }

    fn previews_of(&mut self, ov: &CursorOverlay, session: &Session, st: &DocState, cam: &Camera, bg: Rgb) {
        let css_scale = cam.css_scale();
        let mut extra: &[Entity] = &[];
        if let Some((drag, ex)) = &ov.drag {
            extra = ex;
            let b = css_scale.max(1e-300).log2().round().clamp(-1000.0, 1000.0) as i32;
            let transparency = session.settings.transparency_display;
            let serial = session.clipboard_source.as_ref().map_or(0, |c| c.serial);
            let key =
                hash_of((st.uid, st.revision, Arc::as_ptr(&st.doc) as usize, b, rgb_key(bg), &drag.handles, transparency, drag.clipboard, serial));
            if self.keys[LAYER_DRAG] != Some(key) {
                let opts = Options { transparency, ..preview_options(2f64.powi(b)) };
                let list = if drag.clipboard {
                    bidcad_engine::render::build_entities(&st.doc, session.clipboard.iter(), &opts)
                } else {
                    bidcad_engine::render::build_entities(&st.doc, drag.handles.iter().filter_map(|h| st.doc.entity(*h)).map(|e| e.as_ref()), &opts)
                };
                let origin = if list.bounds.is_empty() { Vec2::ZERO } else { list.bounds.center() };
                let m = mesh::build_mesh(&list, origin, bg, false);
                self.set_mesh(LAYER_DRAG, key, m);
                self.origins[LAYER_DRAG] = origin;
            }
            let o = self.origins[LAYER_DRAG];
            // Positions are relative to the origin o: M(o + p) = L p + (M(o) - o).
            let mtx = drag.matrix;
            let t = mtx.apply(o) - o;
            let xform = [mtx.a as f32, mtx.b as f32, mtx.c as f32, mtx.d as f32, t.x as f32, t.y as f32];
            self.set_draw(
                LAYER_DRAG,
                LayerDraw { visible: true, uniform: self.world(cam, o).with_xform(xform), stencil: Stencil::Off, scissor: None },
            );
        }
        // The rubber band (and a drag's extra geometry), rebuilt when the overlay changes.
        if ov.preview.is_empty() && extra.is_empty() {
            return;
        }
        let b = band(cam.pixel_size());
        let key = hash_of((self.overlay_gen, b, rgb_key(bg), st.uid, st.revision));
        if self.keys[LAYER_PREVIEW] != Some(key) {
            let list = bidcad_engine::render::build_entities(&st.doc, ov.preview.iter().chain(extra.iter()), &preview_options(css_scale));
            let origin = if list.bounds.is_empty() { Vec2::ZERO } else { list.bounds.center() };
            let m = mesh::build_mesh(&list, origin, bg, false);
            self.set_mesh(LAYER_PREVIEW, key, m);
            self.origins[LAYER_PREVIEW] = origin;
        }
        let o = self.origins[LAYER_PREVIEW];
        self.set_draw(LAYER_PREVIEW, LayerDraw { visible: true, uniform: self.world(cam, o), stencil: Stencil::Off, scissor: None });
    }

    fn over(&mut self, session: &Session, sel: &[Handle], cam_paper: &Camera, cam: &Camera, split: Option<&(Handle, Viewport, Option<PolyClip>)>) {
        let mut solid = std::mem::take(&mut self.meshes[LAYER_OVER]);
        let mut dashed = std::mem::take(&mut self.meshes[LAYER_OVER_DASHED]);
        solid.clear();
        dashed.clear();
        let s = &session.settings;
        let ppp = self.canvas.dpr as f32;
        let theme = self.theme.clone();

        // The border of the viewport being worked in.
        if let Some((_, vp, clip)) = split {
            let outline: Vec<Vec2> = match clip {
                Some(c) => c.polygon().to_vec(),
                None => overlay::viewport_rect(Vec2::new(vp.center.x, vp.center.y), vp.width, vp.height).corners().to_vec(),
            };
            overlay::viewport_border(&mut solid, cam_paper, &outline, theme.viewport_border);
        }
        self.marks.draw(
            &mut solid,
            &theme,
            ppp,
            |a, b| Some([cam.px(a.xy()), cam.px(b.xy())]).filter(|s| s.iter().flatten().all(|v| v.is_finite())),
            |p| Some(cam.px(p.xy())).filter(|q| q.iter().all(|v| v.is_finite())),
        );
        // Under the grips, that have the pointer first.
        self.handle.figure(session).draw(&mut solid, ppp);
        // Selected infinite lines (their highlight follows the view).
        if let (Some(look), false, Some(shown)) = (Look::selection(s), split.is_some(), &self.shown)
            && !sel.is_empty()
            && shown.parts.iter().any(|p| !p.infinite.is_empty())
        {
            let picked: HashSet<&Handle> = sel.iter().collect();
            let target = if look.dashed { &mut dashed } else { &mut solid };
            for part in shown.parts.iter().filter(|p| !p.infinite.is_empty()) {
                let prims: Vec<usize> =
                    part.infinite.iter().copied().filter(|&i| part.list.prims.get(i).is_some_and(|p| picked.contains(&p.handle))).collect();
                overlay::infinite_highlight(target, cam_paper, &part.list, &prims, theme.selection.premul(), look.width);
            }
        }
        // Grips of the selected objects (idle, or while editing grips).
        let grip_edit = session.running.as_ref().is_some_and(|r| r.id == "grip");
        if (!session.prompting() || grip_edit) && !sel.is_empty() && session.shows_grips(sel.len()) {
            let half = (s.gripsize as f32).clamp(1.0, 64.0);
            let pointer = self.overlay.pointer.map(|p| cam.px(p));
            let hot = if grip_edit { session.current_prompt().and_then(|p| p.base) } else { None };
            let (w, h) = (self.target.0 as f32, self.target.1 as f32);
            let mut drawn = 0usize;
            'outer: for hd in sel.iter().take(overlay::MAX_GRIP_OBJECTS) {
                for g in session.grips_of(*hd).unwrap_or_default() {
                    let sp = cam.px(g);
                    if !(0.0..=w).contains(&sp[0]) || !(0.0..=h).contains(&sp[1]) {
                        continue;
                    }
                    let near = pointer.is_some_and(|p| (p[0] - sp[0]).abs() <= (half + 2.0) * ppp && (p[1] - sp[1]).abs() <= (half + 2.0) * ppp);
                    let state = if hot.is_some_and(|b| b.dist(g) <= cam.pixel_size() * 0.5) {
                        GripState::Hot
                    } else if near {
                        GripState::Hover
                    } else {
                        GripState::Cold
                    };
                    overlay::grip(&mut solid, sp, half, ppp, state, &theme);
                    drawn += 1;
                    if drawn >= overlay::MAX_GRIPS {
                        break 'outer;
                    }
                }
            }
        }
        // The pending selection window.
        if let (Some(pw), Some(p)) = (session.pending_window, self.overlay.pointer) {
            let crossing = p.x < pw.corner.x;
            let fill = overlay::selection_area_fill(s, crossing);
            overlay::selection_window(&mut solid, &mut dashed, cam, pw.corner, p, fill, &theme);
        }
        if self.overlay.cursor.is_some() {
            // Tracking: acquired points and the paths under the cursor.
            overlay::tracking(&mut solid, &mut dashed, cam, &session.tracking.acquired, session.tracking.last.as_ref(), cam.height * 4.0, theme.snap);
            if let Some(hit) = &self.overlay.snap {
                overlay::snap_marker(&mut solid, cam.px(hit.point), hit.mode, ppp, theme.snap);
            }
            if let Some(p) = self.overlay.pointer {
                let len = ((self.canvas.css_height * s.cursorsize / 100.0) as f32).max(12.0);
                let pb = if self.overlay.pickbox { overlay::pickbox_half(s.pickbox) } else { None };
                overlay::crosshair(&mut solid, cam.px(p), ppp, len, bidcad_engine::snap::iso::cursor_axes(s), pb, theme.crosshair);
            }
        }
        let k = hash_of(self.stats.frames);
        self.set_mesh(LAYER_OVER, k, solid);
        self.set_mesh(LAYER_OVER_DASHED, k, dashed);
        let u = self.screen();
        self.set_draw(LAYER_OVER, LayerDraw { visible: true, uniform: u, stencil: Stencil::Off, scissor: None });
        self.set_draw(LAYER_OVER_DASHED, LayerDraw { visible: true, uniform: u.with_dash(OVERLAY_DASH), stencil: Stencil::Off, scissor: None });
    }
}

/// The object a click at `p` would choose, `pixel` being the size of a CSS pixel in drawing units: what
/// the plan marks under the cursor.
pub fn hovered(session: &Session, st: &DocState, p: Vec2, pixel: f64) -> Option<Handle> {
    let aperture = session.settings.pickbox.max(1.0) * 1.5 * pixel;
    let filter = session.settings.previewfilter;
    bidcad_engine::select::pick(&st.doc, &st.edit_space(), p, aperture)
        .filter(|h| st.doc.entity(*h).is_none_or(|e| !bidcad_engine::select::preview_filtered(&st.doc, e, filter)))
}

/// Asked between two steps of a kind: whether there is time for one more until `deadline`, going
/// by what they have cost (`cost`, which it keeps up to date).
fn in_time<'a>(clock: &'a dyn Fn() -> f64, deadline: f64, cost: &'a mut f64) -> impl FnMut() -> bool + 'a {
    let mut last = clock();
    move || {
        let now = clock();
        *cost = learn(*cost, now - last);
        last = now;
        now + *cost < deadline
    }
}

/// A running estimate (ms) of a step's cost after one that took `ms`: rises at once, falls
/// slowly, so a slice stops before a step that would overrun it.
fn learn(estimate: f64, ms: f64) -> f64 {
    if !ms.is_finite() || ms < 0.0 {
        return estimate;
    }
    if ms > estimate { ms } else { estimate * 0.75 + ms * 0.25 }
}

/// Whether `origin` is within `reach` view heights of the view centre.
fn near(origin: Vec2, cam: &Camera, reach: f64) -> bool {
    let d = cam.center - origin;
    let r = d.x.abs().max(d.y.abs());
    r.is_finite() && r <= reach * cam.height
}

/// The working layout viewport (MSPACE), drawn apart from the layout's list, with its clip
/// outline when it is clipped (always drawable: the renderer owns a stencil buffer).
fn split_viewport(st: &DocState) -> Option<(Handle, Viewport, Option<PolyClip>)> {
    let (h, vp) = st.active_viewport()?;
    let clip = bidcad_engine::render::viewport_clip(&st.doc, h, &vp);
    Some((h, vp, clip))
}
