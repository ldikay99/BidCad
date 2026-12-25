//! Videos of tours without a window: the 3D view draws the images on the graphics card, an encoder
//! writes them to an MP4 file, and all of it is a job that can be watched and stopped.
//!
//! [`install`] makes the command `model3d.tour.video` work in a program.

#[cfg(feature = "openh264")]
mod built_in;
mod jobs;
#[cfg(feature = "openh264")]
mod mp4;
#[cfg(test)]
mod opens_tests;
mod sheet;
mod shoot;
mod write;

pub use jobs::stop_all;
pub use write::PROGRAM;

/// Make videos with `model3d.tour.video` in this program.
pub fn install() {
    bidcad_engine::cmd::set_video3d(&jobs::VIDEOS);
}
