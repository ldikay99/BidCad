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
//! device. Until a canvas arrives it draws nothing. [`NoopRenderer`] counts calls (native tests).

use bidcad_engine::doc::Entity;
use bidcad_engine::geom::Vec2;
use bidcad_engine::snap::SnapHit;
use bidcad_engine::{Drag, Session};
use bidcad_protocol::CanvasTheme;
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
    theme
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
}

impl Renderer for NoopRenderer {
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
    use bidcad_protocol::CanvasTheme;
    use bidcad_render_gpu::recovery::{Plan, Recovery};
    use bidcad_render_gpu::{BackendChoice, Canvas, Gpu, GpuInfo, Presented, RenderError, Scene};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::Closure;

    use super::{Overlay, Renderer, theme_from};

    /// The worker's millisecond clock (`performance.now()`), 0 when unavailable.
    pub fn now_ms() -> f64 {
        js_sys::global().dyn_into::<web_sys::WorkerGlobalScope>().ok().and_then(|s| s.performance()).map_or(0.0, |p| p.now())
    }

    type Slot = Rc<RefCell<Option<Result<Gpu, RenderError>>>>;

    /// Draws the session with wgpu into the transferred canvas.
    pub struct GpuRenderer {
        pub scene: Scene,
        canvas: Option<web_sys::OffscreenCanvas>,
        gpu: Option<Gpu>,
        /// Where the connection task leaves its result.
        connecting: Slot,
        in_flight: bool,
        recovery: Recovery,
        msaa: bool,
        /// Set by the canvas's `webglcontextlost` event.
        context_lost: Rc<Cell<bool>>,
        _listeners: Vec<Closure<dyn FnMut(web_sys::Event)>>,
        pub info: Option<GpuInfo>,
        pub last_error: Option<String>,
        /// Messages for the main thread's log (connections, losses).
        pub notes: Vec<String>,
    }

    impl Default for GpuRenderer {
        fn default() -> Self {
            GpuRenderer {
                scene: Scene::new(),
                canvas: None,
                gpu: None,
                connecting: Rc::new(RefCell::new(None)),
                in_flight: false,
                recovery: Recovery::new(BackendChoice::Auto),
                msaa: true,
                context_lost: Rc::new(Cell::new(false)),
                _listeners: Vec::new(),
                info: None,
                last_error: None,
                notes: Vec::new(),
            }
        }
    }

    impl GpuRenderer {
        pub fn has_canvas(&self) -> bool {
            self.canvas.is_some()
        }

        pub fn gpu_ready(&self) -> bool {
            self.gpu.is_some()
        }

        /// `"ready"`, `"connecting"`, `"waiting"` (for a canvas, a size or a retry).
        pub fn state(&self) -> &'static str {
            if self.gpu.is_some() {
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
            self.canvas.is_some() && self.gpu.is_none() && !self.in_flight && self.device_size().is_some()
        }

        /// Force WebGL2 (`gpu: "webgl"` in the canvas message) and/or turn MSAA off.
        pub fn configure(&mut self, webgl: bool, msaa: bool) {
            if webgl {
                self.recovery = Recovery::new(BackendChoice::WebGl);
            }
            self.msaa = msaa;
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

        fn connect(&mut self, choice: BackendChoice) {
            let Some(canvas) = self.canvas.clone() else { return };
            let size = self.device_size().unwrap_or((1, 1));
            let slot = Rc::clone(&self.connecting);
            let msaa = self.msaa;
            self.in_flight = true;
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
                        self.info = Some(g.info.clone());
                        self.gpu = Some(g);
                        self.context_lost.set(false);
                        self.scene.invalidate_gpu();
                        self.apply_size();
                    }
                    Err(e) => {
                        self.last_error = Some(e.to_string());
                        self.notes.push(format!("GPU connection failed: {e}"));
                        self.recovery.failed(now);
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
            if self.gpu.is_none()
                && self.canvas.is_some()
                && !self.in_flight
                && self.device_size().is_some()
                && let Plan::Connect(choice) = self.recovery.plan(now)
            {
                self.connect(choice);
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
                && (self.in_flight || self.context_lost.get() || (self.gpu.is_some() && self.scene.wants_frame() && self.device_size().is_some()))
        }

        fn frame(&mut self, session: &Session, now: f64) -> bool {
            self.poll(now);
            let Some(gpu) = self.gpu.as_mut() else { return self.wants_frame() };
            if !self.scene.wants_frame() || self.scene.canvas().device_size(gpu.max_side()).is_none() {
                return self.wants_frame();
            }
            self.scene.prepare(session, now, &now_ms);
            match gpu.render(&mut self.scene, &now_ms) {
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
    }
}
