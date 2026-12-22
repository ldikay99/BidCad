//! The seam to the GPU renderer.
//!
//! The renderer lives in the worker next to the engine so the hot path (pointer, snap, preview,
//! overlays, present) never crosses a thread. The facade tells it what changed through
//! [`Renderer`]; nothing is drawn there. The worker's `requestAnimationFrame` loop then calls
//! [`Renderer::frame`] while [`Renderer::wants_frame`] says something changed, so a burst of
//! wheel or pointer events costs one frame, and an idle canvas costs nothing.
//!
//! [`GpuRenderer`] (wasm32) draws with `bidcad-render-gpu` into the transferred
//! `OffscreenCanvas`: WebGPU when the browser offers it, else WebGL2, reconnecting after a lost
//! device; a worker that gives neither (WebKit without WebGL in workers, Safari before 17) draws
//! with the canvas's 2D context instead of leaving it blank. Until a canvas arrives it draws
//! nothing. [`NoopRenderer`] counts calls (native tests).

use bidcad_engine::doc::Entity;
use bidcad_engine::geom::Vec2;
use bidcad_engine::snap::SnapHit;
use bidcad_engine::{Drag, Session};
use bidcad_protocol::CanvasTheme;
use bidcad_render_gpu::view3d::{Stats3d, View3d};
use bidcad_render_gpu::{CursorOverlay, Theme};

/// What the cursor shows right now: crosshair position, snap marker and the running command's
/// rubber band (as entities) or drag transform.
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    /// The (snapped) cursor in drawing units; `None` when the pointer left the canvas.
    pub cursor: Option<Vec2>,
    pub snap: Option<SnapHit>,
    pub preview: Vec<Entity>,
    pub drag: Option<(Drag, Vec<Entity>)>,
    /// The cursor picks objects (draw the pick box).
    pub pickbox: bool,
}

impl Overlay {
    /// The renderer's form: the crosshair follows the raw pointer (`Session::cursor`, set by
    /// the pointer handling before snapping), the rubber band the snapped point.
    pub fn to_cursor(&self, session: &Session) -> CursorOverlay {
        CursorOverlay {
            cursor: self.cursor,
            pointer: self.cursor.map(|_| session.cursor),
            snap: self.snap,
            preview: self.preview.clone(),
            drag: self.drag.clone(),
            pickbox: self.pickbox,
        }
    }
}

pub trait Renderer {
    /// The canvas to draw into arrived from the main thread (it can be sent only once; a
    /// respawned worker gets a new one).
    #[cfg(target_arch = "wasm32")]
    fn attach_canvas(&mut self, canvas: web_sys::OffscreenCanvas);
    /// The canvas is `width` x `height` CSS pixels at `dpr` device pixels per CSS pixel.
    fn resize(&mut self, width: f64, height: f64, dpr: f64);
    /// The drawing, the view, the selection, the settings or the documents changed.
    fn scene_changed(&mut self, session: &Session);
    /// The cursor overlay changed (a pointer move).
    fn overlay(&mut self, session: &Session, overlay: &Overlay);
    /// Overlay colours from the UI's design tokens.
    fn set_theme(&mut self, theme: &CanvasTheme);
    /// Whether the next animation frame should call [`Renderer::frame`].
    fn wants_frame(&self) -> bool {
        false
    }
    /// Draw a frame (`now`: the animation frame's time in ms). Returns whether another frame is
    /// wanted.
    fn frame(&mut self, _session: &Session, _now: f64) -> bool {
        false
    }
    /// Draw the 3D view into the same canvas, if it changed. `None`: nothing was drawn (no canvas,
    /// no GPU yet, no change).
    fn frame3d(&mut self, _view: &mut View3d, _now: f64) -> Option<Stats3d> {
        None
    }
    /// It can draw now.
    fn ready(&self) -> bool {
        false
    }
    /// A connection is on its way or was lost: call for frames whatever changed.
    fn wants_poll(&self) -> bool {
        false
    }
    /// It uses the images of material patterns.
    fn textures(&self) -> bool {
        false
    }
    /// Drawn without a GPU: the 3D view is only an approximation.
    fn approximate(&self) -> bool {
        false
    }
    /// Destroy the device (test hook).
    fn lose_device(&self) {}
    /// Changes with every new device.
    fn device(&self) -> u64 {
        0
    }
}

/// The worker's clock, milliseconds (0 where nothing measures: native tests).
pub(crate) fn now() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        now_ms()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}

/// The renderer theme from the UI's tokens: every token that parses replaces the built-in
/// colour; the rest stay. A light background also switches the built-in defaults to light.
pub fn theme_from(t: &CanvasTheme) -> Theme {
    let mut theme = match bidcad_render_gpu::parse_css_color(&t.background) {
        Some(bg) if bg.luminance() > 0.5 => Theme::light(),
        _ => Theme::dark(),
    };
    for (name, css) in [
        ("background", &t.background),
        ("gridMinor", &t.grid_minor),
        ("gridMajor", &t.grid_major),
        ("axisX", &t.axis_x),
        ("axisY", &t.axis_y),
        ("selection", &t.selection),
        ("hover", &t.hover),
        ("grip", &t.grip),
        ("gripHot", &t.grip_hot),
        ("snap", &t.snap),
        ("crosshair", &t.crosshair),
    ] {
        theme.set(name, css);
    }
    for (name, css) in [
        ("paper", &t.paper),
        ("paperSurround", &t.paper_surround),
        ("windowStroke", &t.window_stroke),
        ("crossingStroke", &t.crossing_stroke),
        ("gripHover", &t.grip_hover),
    ] {
        if let Some(css) = css {
            theme.set(name, css);
        }
    }
    theme
}

/// The backend a `canvas` message asks for: `"webgl"` (or `"webgl2"`) forces WebGL2; `"canvas2d"`
/// (or `"2d"`) the Canvas 2D fallback; `"webgpu"`, `"auto"` or nothing prefer WebGPU and fall back
/// to WebGL2, then to the 2D canvas (the renderer has no WebGPU-only mode: a browser without it
/// still gets a canvas).
pub fn backend_choice(gpu: Option<&str>) -> bidcad_render_gpu::BackendChoice {
    match gpu.map(|g| g.trim().to_ascii_lowercase()) {
        Some(g) if g == "webgl" || g == "webgl2" => bidcad_render_gpu::BackendChoice::WebGl,
        Some(g) if g == "canvas2d" || g == "2d" => bidcad_render_gpu::BackendChoice::Canvas2d,
        _ => bidcad_render_gpu::BackendChoice::Auto,
    }
}

/// Whether a `canvas` message asks for multisampling: `msaa: 1` (or `false`) turns it off;
/// `4`, `true` or nothing keep it on (when the adapter supports it).
pub fn msaa_wanted(samples: Option<f64>, flag: Option<bool>) -> bool {
    match (samples, flag) {
        (Some(n), _) => n != 1.0,
        (None, Some(f)) => f,
        (None, None) => true,
    }
}

/// The renderer's statistics as the `frame` event carries them.
pub fn frame_stats(s: &bidcad_render_gpu::FrameStats, heap_bytes: f64) -> bidcad_protocol::FrameStats {
    // Counters reach JS as numbers: exact up to 2^53, far beyond any session.
    let n = |v: u64| v as f64;
    bidcad_protocol::FrameStats {
        frames: n(s.frames),
        list_builds: n(s.list_builds),
        build_ms: s.build_ms,
        mesh_builds: n(s.mesh_builds),
        mesh_ms: s.mesh_ms,
        prepare_ms: s.prepare_ms,
        upload_ms: s.upload_ms,
        encode_ms: s.encode_ms,
        upload_bytes: n(s.upload_bytes),
        prims: n(s.prims),
        verts: n(s.verts),
        heap_bytes: if heap_bytes.is_finite() { heap_bytes.max(0.0) } else { 0.0 },
        view3d: None,
    }
}

/// A renderer that draws nothing: keeps the canvas and counts what it was told.
#[derive(Debug, Default)]
pub struct NoopRenderer {
    #[cfg(target_arch = "wasm32")]
    pub canvas: Option<web_sys::OffscreenCanvas>,
    pub size: Option<(f64, f64, f64)>,
    pub scene_changes: u32,
    pub overlays: u32,
    /// Entities in the last rubber band (preview plus drag extras).
    pub last_preview: usize,
    pub last_cursor: Option<Vec2>,
    pub theme: Option<CanvasTheme>,
    /// Pretend to draw the 3D view, and how often it was.
    pub draws3d: bool,
    pub frames3d: u32,
}

impl Renderer for NoopRenderer {
    fn ready(&self) -> bool {
        self.draws3d
    }
    fn frame3d(&mut self, view: &mut View3d, now: f64) -> Option<Stats3d> {
        if !self.draws3d || !view.needs_redraw() {
            return None;
        }
        self.frames3d = self.frames3d.saturating_add(1);
        view.camera_mut().tick(now);
        view.drawn_elsewhere();
        Some(Stats3d::default())
    }
    #[cfg(target_arch = "wasm32")]
    fn attach_canvas(&mut self, canvas: web_sys::OffscreenCanvas) {
        self.canvas = Some(canvas);
    }
    fn resize(&mut self, width: f64, height: f64, dpr: f64) {
        self.size = Some((width, height, dpr));
    }
    fn scene_changed(&mut self, _session: &Session) {
        self.scene_changes = self.scene_changes.saturating_add(1);
    }
    fn overlay(&mut self, _session: &Session, overlay: &Overlay) {
        self.overlays = self.overlays.saturating_add(1);
        self.last_preview = overlay.preview.len() + overlay.drag.as_ref().map_or(0, |(_, extra)| extra.len());
        self.last_cursor = overlay.cursor;
    }
    fn set_theme(&mut self, theme: &CanvasTheme) {
        self.theme = Some(theme.clone());
    }
}

#[cfg(target_arch = "wasm32")]
pub use gpu::{GpuRenderer, now_ms};

#[cfg(target_arch = "wasm32")]
mod gpu {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use bidcad_engine::Session;
    use bidcad_protocol::{CanvasTheme, GpuState, GpuStatus};
    use bidcad_render_gpu::canvas2d::Canvas2d;
    use bidcad_render_gpu::recovery::{Plan, Recovery};
    use bidcad_render_gpu::view3d::{Stats3d, View3d};
    use bidcad_render_gpu::{BackendChoice, Canvas, Gpu, GpuInfo, Presented, RenderError, Scene};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::Closure;

    use super::{Overlay, Renderer, theme_from};

    /// The worker's millisecond clock (`performance.now()`), 0 when unavailable.
    pub fn now_ms() -> f64 {
        js_sys::global().dyn_into::<web_sys::WorkerGlobalScope>().ok().and_then(|s| s.performance()).map_or(0.0, |p| p.now())
    }

    type Slot = Rc<RefCell<Option<Result<Gpu, RenderError>>>>;

    /// Draws the session with wgpu into the transferred canvas (or, without a GPU context, with
    /// its 2D context).
    pub struct GpuRenderer {
        pub scene: Scene,
        canvas: Option<web_sys::OffscreenCanvas>,
        gpu: Option<Gpu>,
        /// The Canvas 2D fallback, once the canvas could give no GPU context.
        soft: Option<Canvas2d>,
        /// Where the connection task leaves its result.
        connecting: Slot,
        in_flight: bool,
        /// Devices connected so far.
        devices: u64,
        recovery: Recovery,
        msaa: bool,
        /// Set by the canvas's `webglcontextlost` event.
        context_lost: Rc<Cell<bool>>,
        _listeners: Vec<Closure<dyn FnMut(web_sys::Event)>>,
        pub info: Option<GpuInfo>,
        pub last_error: Option<String>,
        /// Messages for the main thread's log (connections, losses).
        pub notes: Vec<String>,
        /// Connection changes for the main thread's `gpu` events, oldest first.
        pub events: Vec<GpuStatus>,
    }

    impl Default for GpuRenderer {
        fn default() -> Self {
            GpuRenderer {
                scene: Scene::new(),
                canvas: None,
                gpu: None,
                soft: None,
                connecting: Rc::new(RefCell::new(None)),
                in_flight: false,
                devices: 0,
                recovery: Recovery::new(BackendChoice::Auto),
                msaa: true,
                context_lost: Rc::new(Cell::new(false)),
                _listeners: Vec::new(),
                info: None,
                last_error: None,
                notes: Vec::new(),
                events: Vec::new(),
            }
        }
    }

    impl GpuRenderer {
        pub fn has_canvas(&self) -> bool {
            self.canvas.is_some()
        }

        /// Something draws: a GPU device or the 2D fallback.
        pub fn gpu_ready(&self) -> bool {
            self.gpu.is_some() || self.soft.is_some()
        }

        /// `"ready"`, `"connecting"`, `"waiting"` (for a canvas, a size or a retry).
        pub fn state(&self) -> &'static str {
            if self.gpu_ready() {
                "ready"
            } else if self.in_flight {
                "connecting"
            } else {
                "waiting"
            }
        }

        /// The device was lost and the renderer has not noticed yet (it does on its next frame).
        pub fn lost_pending(&self) -> bool {
            if let Some(g) = &self.gpu {
                g.maintain();
            }
            self.context_lost.get() || self.gpu.as_ref().is_some_and(|g| g.faults.is_lost())
        }

        /// The canvas waits for a GPU (a connection is due or retrying): the worker's slow timer
        /// calls [`Renderer::frame`] to move it on.
        pub fn needs_poll(&self) -> bool {
            self.canvas.is_some() && !self.gpu_ready() && !self.in_flight && self.device_size().is_some()
        }

        /// The backend to prefer (`gpu: "webgl"` in the canvas message forces WebGL2) and
        /// whether to multisample.
        pub fn configure(&mut self, choice: BackendChoice, msaa: bool) {
            self.recovery = Recovery::new(choice);
            self.msaa = msaa;
        }

        /// The connection as the `gpu` event reports it.
        pub fn status(&self, state: GpuState, message: Option<String>) -> GpuStatus {
            let info = self.info.as_ref().filter(|_| state == GpuState::Ready);
            GpuStatus {
                state,
                backend: info.map(|i| i.backend.to_string()),
                adapter: info.map(|i| i.adapter.clone()),
                format: info.map(|i| i.format.clone()),
                samples: info.map(|i| i.samples),
                message,
            }
        }

        fn event(&mut self, state: GpuState, message: Option<String>) {
            /// Most events kept until the worker posts them.
            const MAX_EVENTS: usize = 64;
            if self.events.len() >= MAX_EVENTS {
                self.events.remove(0);
            }
            let e = self.status(state, message);
            self.events.push(e);
        }

        /// Destroy the device (test hook): the next frames recover.
        pub fn lose_device(&self) {
            if let Some(g) = &self.gpu {
                g.lose_device();
            }
        }

        fn device_size(&self) -> Option<(u32, u32)> {
            let max = self.gpu.as_ref().map_or(bidcad_render_gpu::view::MAX_DEVICE_PX, |g| g.max_side());
            self.scene.canvas().device_size(max)
        }

        fn apply_size(&mut self) {
            let Some((w, h)) = self.device_size() else { return };
            if let Some(c) = &self.canvas
                && (c.width() != w || c.height() != h)
            {
                c.set_width(w);
                c.set_height(h);
            }
            if let Some(g) = &mut self.gpu {
                g.resize((w, h));
            }
            let canvas = self.scene.canvas();
            self.scene.resize(canvas, (w, h));
        }

        /// The last fallback: draw with the canvas's 2D context. False when the canvas cannot
        /// give one (it already holds a GPU context, or the browser offers none).
        fn fall_back_to_2d(&mut self, why: Option<&str>) -> bool {
            let Some(canvas) = &self.canvas else { return false };
            match Canvas2d::new(canvas) {
                Ok(c) => {
                    self.notes.push(match why {
                        Some(w) => format!("No GPU context for the canvas ({w}); drawing with the 2D canvas"),
                        None => "Drawing with the 2D canvas".to_string(),
                    });
                    self.info = Some(c.info.clone());
                    self.soft = Some(c);
                    self.devices += 1;
                    self.scene.set_linear_out(false);
                    self.scene.invalidate_gpu();
                    self.apply_size();
                    self.event(GpuState::Ready, None);
                    true
                }
                Err(e) => {
                    self.notes.push(format!("The 2D canvas is not available either: {e}"));
                    false
                }
            }
        }

        fn connect(&mut self, choice: BackendChoice, now: f64) {
            if choice == BackendChoice::Canvas2d {
                if !self.fall_back_to_2d(None) {
                    let why = "the canvas gives no 2D context".to_string();
                    self.last_error = Some(why.clone());
                    self.event(GpuState::Failed, Some(why));
                    self.recovery.failed(now);
                }
                return;
            }
            let Some(canvas) = self.canvas.clone() else { return };
            let size = self.device_size().unwrap_or((1, 1));
            let slot = Rc::clone(&self.connecting);
            let msaa = self.msaa;
            self.in_flight = true;
            self.event(GpuState::Connecting, None);
            wasm_bindgen_futures::spawn_local(async move {
                let target = move || bidcad_render_gpu::wgpu::SurfaceTarget::OffscreenCanvas(canvas.clone());
                let r = bidcad_render_gpu::connect(&target, choice, size, msaa).await;
                if let Ok(mut s) = slot.try_borrow_mut() {
                    *s = Some(r);
                }
            });
        }

        fn lost(&mut self, now: f64, why: &str) {
            if self.gpu.take().is_some() {
                self.notes.push(format!("GPU device lost ({why}); reconnecting"));
                self.event(GpuState::Lost, Some(why.to_string()));
                self.recovery.lost(now);
                self.scene.invalidate_gpu();
            }
        }

        /// Take a finished connection, notice a lost device, start a connection when due.
        fn poll(&mut self, now: f64) {
            let done = self.connecting.try_borrow_mut().ok().and_then(|mut s| s.take());
            if let Some(r) = done {
                self.in_flight = false;
                match r {
                    Ok(g) => {
                        self.recovery.connected(g.info.backend);
                        self.notes.push(format!("GPU: {} on {} ({}, {}x MSAA)", g.info.backend, g.info.adapter, g.info.format, g.info.samples));
                        self.scene.set_linear_out(g.linear_out());
                        self.devices += 1;
                        self.info = Some(g.info.clone());
                        self.gpu = Some(g);
                        self.context_lost.set(false);
                        self.scene.invalidate_gpu();
                        self.apply_size();
                        self.event(GpuState::Ready, None);
                    }
                    Err(e) => {
                        self.last_error = Some(e.to_string());
                        // A canvas that holds no context yet can still draw in 2D (QA1-001: a
                        // worker without WebGL left it blank).
                        if !self.fall_back_to_2d(Some(&e.to_string())) {
                            self.notes.push(format!("GPU connection failed: {e}"));
                            self.event(GpuState::Failed, Some(e.to_string()));
                            self.recovery.failed(now);
                        }
                    }
                }
            }
            if self.context_lost.get() {
                self.lost(now, "WebGL context lost");
            }
            if let Some(g) = &self.gpu {
                g.maintain();
            }
            if let Some(f) = self.gpu.as_ref().and_then(|g| g.faults.take()) {
                if f.lost {
                    self.lost(now, &f.message);
                } else {
                    self.last_error = Some(f.message);
                }
            }
            if !self.gpu_ready()
                && self.canvas.is_some()
                && !self.in_flight
                && self.device_size().is_some()
                && let Plan::Connect(choice) = self.recovery.plan(now)
            {
                self.connect(choice, now);
            }
        }
    }

    impl Renderer for GpuRenderer {
        fn attach_canvas(&mut self, canvas: web_sys::OffscreenCanvas) {
            // The WebGL2 path: keep the context restorable and notice its loss.
            let flag = Rc::clone(&self.context_lost);
            let on_lost = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
                e.prevent_default();
                flag.set(true);
            });
            let _ = canvas.add_event_listener_with_callback("webglcontextlost", on_lost.as_ref().unchecked_ref());
            self._listeners = vec![on_lost];
            self.canvas = Some(canvas);
            self.gpu = None;
            self.soft = None;
            self.scene.mark_dirty();
            self.poll(now_ms());
        }

        fn resize(&mut self, width: f64, height: f64, dpr: f64) {
            let canvas = Canvas::new(width, height, dpr);
            let target = canvas.device_size(bidcad_render_gpu::view::MAX_DEVICE_PX).unwrap_or((1, 1));
            self.scene.resize(canvas, target);
            self.apply_size();
            self.poll(now_ms());
        }

        fn scene_changed(&mut self, _session: &Session) {
            self.scene.mark_dirty();
        }

        fn overlay(&mut self, session: &Session, overlay: &Overlay) {
            self.scene.set_overlay(overlay.to_cursor(session));
        }

        fn set_theme(&mut self, theme: &CanvasTheme) {
            self.scene.set_theme(theme_from(theme));
        }

        fn wants_frame(&self) -> bool {
            // A hidden (zero-size) canvas draws nothing until it is resized.
            self.canvas.is_some()
                && (self.in_flight || self.context_lost.get() || (self.gpu_ready() && self.scene.wants_frame() && self.device_size().is_some()))
        }

        fn frame(&mut self, session: &Session, now: f64) -> bool {
            self.poll(now);
            if !self.gpu_ready() || !self.scene.wants_frame() || self.device_size().is_none() {
                return self.wants_frame();
            }
            self.scene.prepare(session, now, &now_ms);
            let drawn = match (self.gpu.as_mut(), self.soft.as_mut()) {
                (Some(gpu), _) => gpu.render(&mut self.scene, &now_ms),
                (None, Some(soft)) => soft.render(&mut self.scene, &now_ms),
                (None, None) => return self.wants_frame(),
            };
            match drawn {
                Ok(Presented::Frame) => {}
                // No texture this time: draw again next frame.
                Ok(Presented::Skipped) => self.scene.mark_dirty(),
                Err(e) => {
                    self.lost(now, &e.to_string());
                    self.scene.mark_dirty();
                }
            }
            self.wants_frame()
        }

        fn frame3d(&mut self, view: &mut View3d, now: f64) -> Option<Stats3d> {
            let before = self.devices;
            self.poll(now);
            if self.devices != before {
                view.mark_dirty();
            }
            if self.device_size().is_none() || !view.needs_redraw() {
                return None;
            }
            let drawn = match (self.gpu.as_mut(), self.soft.as_mut()) {
                (Some(gpu), _) => view.draw(gpu, now),
                (None, Some(soft)) => Ok(view.draw_2d(soft, now)),
                (None, None) => return None,
            };
            match drawn {
                Ok(s) => (s.presented == Presented::Frame).then_some(s),
                Err(e) => {
                    self.lost(now, &e.to_string());
                    None
                }
            }
        }

        fn ready(&self) -> bool {
            self.gpu_ready() && self.device_size().is_some()
        }

        fn wants_poll(&self) -> bool {
            self.canvas.is_some() && (self.in_flight || self.context_lost.get())
        }

        fn textures(&self) -> bool {
            self.gpu.is_some()
        }

        fn approximate(&self) -> bool {
            self.soft.is_some()
        }

        fn lose_device(&self) {
            GpuRenderer::lose_device(self);
        }

        fn device(&self) -> u64 {
            self.devices
        }
    }
}
