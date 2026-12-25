//! The BidCad path tracer (ADR-0007): photographic renders of a [`bidcad_scene::Scene`] on the
//! CPU, the same in the browser, the CLI and the server.
//!
//! - Whole image, native: [`render`] with a thread limit, progress and cancel.
//! - Progressive, in workers: one worker makes a [`Renderer`] from the scene (sent with
//!   [`scene_to_bytes`]) and [`Options`] and writes it out with [`Renderer::write`]; the others
//!   [`Renderer::open`] that and do [`Task`]s; a [`Conductor`] says which, merges what comes back
//!   and makes the picture. To cancel, stop asking for tasks.
//! - By hand, sample by sample: [`Renderer::render_tile`], [`Film`] and [`Renderer::finish`].
//!
//! The result depends only on the scene, the options and the seed, bit for bit: not on the
//! platform, the number of workers, or how tiles were split.
//!
//! **Units.** Light is in watts, watts per square metre and radiance, on the photographic scale
//! where a room lamp has tens of watts and clear noon sun gives [`SUN_IRRADIANCE`]. A light's
//! power is what it emits: a spot sends all of it into its cone.
//!
//! **Conventions.** Rectangular area lights shine from one side and are not seen directly by the
//! camera, only in reflections. Glowing materials do not hide lamps placed inside them. Glass up
//! to a few centimetres thick, or modelled as one surface, passes light straight; thicker glass
//! and water bend it.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod accel;
mod balance;
mod bsdf;
mod bvh;
mod bytes;
mod camera;
mod cells;
mod conduct;
mod denoise;
mod film;
pub mod finish;
mod flat;
mod ground;
#[doc(hidden)]
pub mod lean;
mod lights;
mod material;
mod math;
mod memory;
mod preview;
mod render;
mod sampler;
mod simd;
mod sky;
mod tonemap;
mod tracer;

use bidcad_scene::SceneCamera;

pub use bytes::{scene_from_bytes, scene_to_bytes};
pub use camera::{exterior_camera, interior_camera, look_at};
pub use conduct::{Conductor, Part, Round, Task};
pub use denoise::Noisy;
pub use film::{Film, MAX_PIXELS, MAX_SAMPLES, MAX_SIDE, Tile, TileSamples};
pub use finish::{Darkroom, Light, Recipe, Shrink, Strips};
pub use flat::Source;
pub use preview::{MAX_PREVIEW, Shape, preview};
pub use render::{Developer, Job, RAW, Renderer, TILE, active_camera, render, render_light};
pub use sky::{Daylight, SKY_IRRADIANCE, SUN_IRRADIANCE};
pub use tonemap::FIXED as FIXED_EXPOSURE;

#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error(
        "the image must be between 1 and {MAX_SIDE} pixels on each side, and {MAX_PIXELS} in total when it is made in one piece, not {width} x {height}"
    )]
    Size { width: u32, height: u32 },
    #[error("the number of samples must be between 1 and {MAX_SAMPLES}, not {0}")]
    Samples(u32),
    #[error("the tile does not belong to this image")]
    Tile,
    #[error("the camera has no usable position")]
    Camera,
    #[error("the scene has too many triangles to render")]
    TooLarge,
    #[error("the scene could not be read: {0}")]
    Bytes(&'static str),
    #[error("the render threads could not be started")]
    Threads,
    #[error("the render was cancelled")]
    Cancelled,
}

/// How light becomes brightness. Either way the scene's exposure in stops and the camera's factor
/// are applied on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Exposure {
    /// Measured from the picture.
    #[default]
    Automatic,
    /// The same for every picture: right for sunlit exteriors.
    Fixed,
}

/// How bright lamps and glowing surfaces are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lamps {
    /// As a photographer sets them: by day dimmed to [`LAMPS_BY_DAY`] of their watts, so that the
    /// light of the windows still shapes the room; from dusk on in full.
    #[default]
    Balanced,
    /// Always their watts.
    Exact,
}

/// Share of their light that [`Lamps::Balanced`] leaves the lamps under a bright sky.
pub const LAMPS_BY_DAY: f32 = 0.4;

/// What surrounds the scene.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Environment {
    /// Sun and sky of the scene's settings.
    #[default]
    Daylight,
    /// The same linear light from everywhere, as in a photo studio; no sun.
    Uniform([f32; 3]),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub width: u32,
    pub height: u32,
    /// Per pixel: 64 to 128 for a clean picture with the denoiser.
    pub samples: u32,
    pub seed: u32,
    /// Times light may scatter on its way.
    pub max_bounces: u32,
    /// Instead of the scene's active camera.
    pub camera: Option<SceneCamera>,
    pub exposure: Exposure,
    pub environment: Environment,
    pub lamps: Lamps,
    /// White balance: the share of the light's colour that is taken away, 0 (none) to 1 (white
    /// walls are exactly white). Outdoors much less of it is used. Measured from the picture.
    pub white_balance: f32,
    /// Bring the brightness of what is seen through windows closer to that of the room, keeping
    /// its contrast. Never with a fixed exposure.
    pub even_light: bool,
    pub denoise: bool,
    /// Take no more samples where the picture is already clean: see [`Renderer::needed`].
    pub adaptive: bool,
    /// Light the surroundings first and let the paths of the picture end there, when it has enough
    /// of them: many times less noise for the same time. Exact but for shadows finer than a
    /// hand's breadth in light that was scattered twice.
    pub remember: bool,
    /// Limit what a single path may add, against bright specks; costs a little energy.
    pub clamp: bool,
    /// Cores that [`render`] uses on native targets.
    pub threads: usize,
}

/// A finished picture: sRGB, rows from the top, opaque.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
