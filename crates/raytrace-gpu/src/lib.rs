//! The BidCad path tracer on the graphics card (ADR-0008): the scene packed into buffers, and the
//! kernels in WGSL that make pictures of it on the card of any maker.
//!
//! This crate has no graphics library: whoever drives the card (the render worker in the browser)
//! gets the buffers of a [`Pack`], the settings of each step and the [`shader`] sources, and
//! hands back what the card measured. The pictures are those of `bidcad-raytrace` on the
//! processor, within noise: same scene, materials, patterns, lamps, sky and development.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod accel;
mod energy;
mod grade;
mod lights;
mod pack;
mod session;
mod tree;
mod view;
mod windows;

// The same source as on the processor, so that both agree to the last digit.
#[cfg(test)]
#[path = "../../raytrace/src/balance.rs"]
mod balance;
#[allow(dead_code)]
#[path = "../../raytrace/src/material.rs"]
mod material;
#[allow(dead_code)]
#[path = "../../raytrace/src/math.rs"]
mod math;
#[allow(dead_code)]
#[path = "../../raytrace/src/sky.rs"]
mod sky;
#[path = "../../raytrace/src/tonemap.rs"]
#[allow(dead_code)]
mod tonemap;

pub use pack::{MAX_TRIANGLES, Part, SETTINGS};
pub use session::{Error, MAX_SIDE, Session, View};

const COMMON: &str = include_str!("shaders/common.wgsl");
const BVH: &str = include_str!("shaders/bvh.wgsl");
const CACHE: &str = include_str!("shaders/cache.wgsl");
const GUIDE: &str = include_str!("shaders/guide.wgsl");
const LIGHTS: &str = include_str!("shaders/lights.wgsl");

/// The kernels, by file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    Cells,
    Flow,
    Trace,
    Shade,
    Args,
    Denoise,
    Grade,
    Reuse,
}

impl Kernel {
    pub const ALL: [Kernel; 8] =
        [Kernel::Cells, Kernel::Flow, Kernel::Trace, Kernel::Shade, Kernel::Args, Kernel::Denoise, Kernel::Grade, Kernel::Reuse];
}

/// The WGSL of a kernel: the same for every scene, so it can be compiled while the scene is packed.
/// `living`: with layers and what else only [`Session::living`] scenes have. Leaving it out keeps the
/// others as fast as if it did not exist; it matters to [`Kernel::Shade`] alone.
pub fn shader(k: Kernel, living: bool) -> String {
    let living = format!("const LIVING = {living};\n");
    let stack = format!("const STACK = {}u;\n", tree::MOST_WAITING);
    let parts: &[&str] = match k {
        Kernel::Cells => &[&stack, COMMON, BVH, LIGHTS, include_str!("shaders/cells.wgsl")],
        Kernel::Flow => &[COMMON, CACHE, GUIDE, include_str!("shaders/flow.wgsl")],
        Kernel::Trace => &[&stack, COMMON, BVH, include_str!("shaders/trace.wgsl")],
        Kernel::Shade => &[
            &living,
            COMMON,
            CACHE,
            bidcad_scene::layer::WGSL,
            include_str!("shaders/pattern.wgsl"),
            include_str!("shaders/bsdf.wgsl"),
            LIGHTS,
            include_str!("shaders/shade.wgsl"),
        ],
        Kernel::Args => &[include_str!("shaders/args.wgsl")],
        Kernel::Denoise => &[COMMON, GUIDE, include_str!("shaders/denoise.wgsl")],
        Kernel::Grade => &[COMMON, GUIDE, include_str!("shaders/grade.wgsl")],
        Kernel::Reuse => &[COMMON, GUIDE, include_str!("shaders/reuse.wgsl")],
    };
    parts.concat()
}
