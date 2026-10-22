//! The seam to the GPU renderer.
//!
//! The renderer lives in the worker next to the engine so the hot path (pointer, snap, preview,
//! overlays, present) never crosses a thread. The facade tells it what changed through
//! [`Renderer`]; the GPU implementation (`bidcad-render-gpu`, a later task) draws into the
//! transferred `OffscreenCanvas`. Until then [`NoopRenderer`] keeps the canvas and counts calls.

use bidcad_engine::doc::Entity;
use bidcad_engine::geom::Vec2;
use bidcad_engine::snap::SnapHit;
use bidcad_engine::{Drag, Session};
use bidcad_protocol::CanvasTheme;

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

pub trait Renderer {
    /// The canvas to draw into arrived from the main thread (it can be sent only once; a
    /// respawned worker gets a new one).
    #[cfg(target_arch = "wasm32")]
    fn attach_canvas(&mut self, canvas: web_sys::OffscreenCanvas);
    /// The canvas is `width` x `height` CSS pixels at `dpr` device pixels per CSS pixel.
    fn resize(&mut self, width: f64, height: f64, dpr: f64);
    /// The drawing, the view or the documents changed: redraw from the session.
    fn scene_changed(&mut self, session: &Session);
    /// The cursor overlay changed (a pointer move): redraw the overlay only.
    fn overlay(&mut self, session: &Session, overlay: &Overlay);
    /// Overlay colours from the UI's design tokens.
    fn set_theme(&mut self, theme: &CanvasTheme);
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
