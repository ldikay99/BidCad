//! BidCad's GPU renderer: turns the drawing's display list and the engine's interactive state
//! into pixels with wgpu, in the engine worker.
//!
//! - [`mesh`]: display list -> vertex data (12-byte vertices, 28-byte wide-line instances,
//!   premultiplied colours, positions as f32 relative to a per-build origin).
//! - [`view`]: the 80-byte view uniform and the world <-> device-pixel mapping.
//! - [`overlay`]: grid, axes, sheet, crosshair, pick box, snap markers, tracking, grips,
//!   selection window, infinite lines: geometry in device pixels.
//! - [`marks`]: the ways and bodies of cameras, over the plan and the 3D view alike.
//! - [`scene`]: what each frame draws and which layers need new vertex data (the rebuild
//!   policy: zoom bands, build window, rest timers; pan and zoom only change uniforms).
//! - [`gpu`]: the wgpu device on an `OffscreenCanvas` surface (WebGPU, else WebGL2), pipelines,
//!   stencil clipping, MSAA, and device-loss reporting; [`recovery`] decides how to reconnect.
//! - [`view3d`]: the interactive 3D view of a [`bidcad_scene::Scene`] in the same canvas.
//! - [`canvas2d`]: the last fallback, the same scene drawn with the Canvas 2D API when the worker
//!   can give neither a WebGPU nor a WebGL2 context (pan and zoom still only change transforms).
//!
//! The pure parts are tested natively; the shader is validated for WebGPU and for its GLSL ES
//! 3.0 translation (the WebGL2 path).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
#![warn(clippy::indexing_slicing)]

pub mod canvas2d;
pub mod drawing;
pub mod gpu;
pub mod handle;
pub mod marks;
pub mod mesh;
pub mod overlay;
pub mod recovery;
pub mod scene;
pub mod theme;
pub mod view;
pub mod view3d;

/// The wgpu version the renderer is built on (the host makes the surface target with it).
pub use wgpu;

pub use gpu::{BackendChoice, Gpu, GpuFault, GpuFaults, GpuInfo, Part, Presented, connect};
pub use mesh::{MeshData, build_highlight_mesh, build_mesh, choose_origin};
pub use scene::{CursorOverlay, FrameStats, Scene};
pub use theme::{Rgba, Theme, parse_css_color};
pub use view::{Camera, Canvas, Stencil, ViewUniform};
pub use view3d::View3d;

/// What can go wrong between the renderer and the GPU. None of it touches the drawing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    #[error("no GPU adapter: {0}")]
    Adapter(String),
    #[error("the GPU device could not be created: {0}")]
    Device(String),
    #[error("the canvas surface could not be created: {0}")]
    Surface(String),
    #[error("the GPU device was lost")]
    Lost,
}

#[cfg(test)]
#[path = "drawing_tests.rs"]
mod drawing_tests;
#[cfg(test)]
mod tests;
