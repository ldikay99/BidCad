//! The BidCad path tracer on the graphics card (ADR-0008): the scene packed into buffers, and the
//! kernels in WGSL that make pictures of it on the card of any maker.
//!
//! This crate has no graphics library: whoever drives the card (the render worker in the browser)
//! gets the buffers of a [`Pack`], the settings of each step and the [`shader`] sources, and
//! hands back what the card measured. The pictures are those of `bidcad-raytrace` on the
//! processor, within noise: same scene, materials, patterns, lamps, sky and development.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use bidcad_raytrace::lean;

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
#[allow(dead_code)]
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

pub use pack::{COMMON_ROOM, Change, MAX_TRIANGLES, Part, SETTINGS, most_triangles, room_of};
pub use session::{Error, MAX_SIDE, Moment, Session, View};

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
    Finish,
    Swift,
}

impl Kernel {
    pub const ALL: [Kernel; 10] = [
        Kernel::Cells,
        Kernel::Flow,
        Kernel::Trace,
        Kernel::Shade,
        Kernel::Args,
        Kernel::Denoise,
        Kernel::Grade,
        Kernel::Reuse,
        Kernel::Finish,
        Kernel::Swift,
    ];
}

/// The WGSL of a kernel: the same for every scene, so it can be compiled while the scene is packed.
/// `living`: with layers and what else only [`Session::living`] scenes have. Leaving it out keeps the
/// others as fast as if it did not exist; it matters to [`Kernel::Shade`] alone. `copies`: the same for
/// [`Session::copies`], which matters to [`Kernel::Cells`] and [`Kernel::Trace`] too.
pub fn shader(k: Kernel, living: bool, copies: bool) -> String {
    let living = format!("const LIVING = {living};\n");
    let copies = format!("const COPIES = {copies};\n{}", lean!(include_str!("shaders/copies.wgsl")));
    let stack = format!("const STACK = {}u;\n", tree::MOST_WAITING);
    let common = lean!(include_str!("shaders/common.wgsl"));
    let bvh = lean!(include_str!("shaders/bvh.wgsl"));
    let cache = lean!(include_str!("shaders/cache.wgsl"));
    let guide = lean!(include_str!("shaders/guide.wgsl"));
    let lights = lean!(include_str!("shaders/lights.wgsl"));
    let parts: &[&str] = match k {
        Kernel::Cells => &[&stack, &copies, common, bvh, lights, lean!(include_str!("shaders/cells.wgsl"))],
        Kernel::Flow => &[common, cache, guide, lean!(include_str!("shaders/flow.wgsl"))],
        Kernel::Trace => &[&stack, &copies, common, bvh, lean!(include_str!("shaders/trace.wgsl"))],
        Kernel::Shade => &[
            &living,
            &copies,
            common,
            cache,
            lean!(bidcad_scene::layer::WGSL),
            lean!(bidcad_scene::picture::WGSL),
            lean!(include_str!("shaders/pattern.wgsl")),
            lean!(include_str!("shaders/bsdf.wgsl")),
            lights,
            lean!(include_str!("shaders/shade.wgsl")),
        ],
        Kernel::Args => &[lean!(include_str!("shaders/args.wgsl"))],
        Kernel::Denoise => &[common, guide, lean!(include_str!("shaders/denoise.wgsl"))],
        Kernel::Grade => &[common, guide, lean!(include_str!("shaders/grade.wgsl"))],
        Kernel::Reuse => &[common, guide, lean!(include_str!("shaders/reuse.wgsl"))],
        Kernel::Swift => &[common, guide, lean!(include_str!("shaders/swift.wgsl"))],
        Kernel::Finish => &[&bidcad_raytrace::finish::card::shader()],
    };
    parts.concat()
}
