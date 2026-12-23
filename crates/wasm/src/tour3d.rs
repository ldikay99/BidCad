//! Tours in the 3D view: playing and scrubbing one, its way drawn over the model, recording how
//! the view moves, and the cameras of a video. How a camera moves between the stops is in
//! [`bidcad_scene::tour`]; making and changing tours are commands of the engine.

use std::sync::Arc;

use bidcad_engine::Session;
use bidcad_engine::doc::color::Color;
use bidcad_engine::doc::{Drawing, EntityKind, Handle, Shape3d};
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, map};
use bidcad_render_gpu::view3d::{Path3d, Pose3d, View3d};
use bidcad_scene::tour::{Motion, Pose, placed};

use crate::view3d::{Host3d, SAVED_SHAPE, narrow, showing};

/// Points of the way drawn between two stops.
const LINE: usize = 16;
/// Most moments remembered of a recording: about half an hour.
const MAX_MOMENTS: usize = 100_000;
/// Pauses longer than this in a recording are pauses, not slow moves, ms.
const HELD_MS: f64 = 60.0;

/// A tour of the drawing in the view.
struct Play {
    handle: Handle,
    /// What the motion was made from (kept, so its address is not used again).
    doc: Arc<Drawing>,
    motion: Motion,
    time: f64,
    playing: bool,
    speed: f64,
    repeat: bool,
    /// Where it put the camera last: when it is elsewhere, the person moved it.
    posed: Option<Pose3d>,
}

struct Moment {
    now: f64,
    pose: Pose3d,
}

#[derive(Default)]
pub(crate) struct Tours3d {
    play: Option<Play>,
    record: Option<Vec<Moment>>,
}

fn refused(m: impl Into<String>) -> ErrorInfo {
    ErrorInfo::new(ErrorCode::BadParams, m)
}

/// The motion of a tour (metres) and its name.
fn motion_of(d: &Drawing, h: Handle) -> Option<(Motion, String)> {
    let EntityKind::Model3d(m) = &d.entity(h)?.kind else { return None };
    let Shape3d::Tour { stops, closed, .. } = &m.shape else { return None };
    Some((Motion::new(&placed(stops, &m.placement, bidcad_scene::metres_per_unit(d)), *closed)?, m.name.clone()))
}

fn tour_named(d: &Drawing, handle: &str) -> Result<(Handle, Motion, String), ErrorInfo> {
    let h = map::handle(handle).map_err(refused)?;
    let (m, name) = motion_of(d, h).ok_or_else(|| refused("There is no such tour."))?;
    Ok((h, m, name))
}

impl Tours3d {
    pub fn running(&self) -> bool {
        self.play.as_ref().is_some_and(|q| q.playing)
    }
    pub fn recording(&self) -> bool {
        self.record.is_some()
    }
    pub fn time(&self) -> Option<f64> {
        self.play.as_ref().map(|q| q.time)
    }
    pub fn shown(&self) -> Option<p::Shown3dTour> {
        self.play.as_ref().map(|q| p::Shown3dTour { handle: map::hex(q.handle), playing: q.playing, duration: q.motion.duration() })
    }
    pub fn pause(&mut self) {
        if let Some(q) = &mut self.play {
            q.playing = false;
        }
    }
}

/// The camera of a view at a moment of a tour.
pub(crate) fn view_pose(view: &View3d, q: &Pose) -> Pose3d {
    let c = view.camera().canvas();
    // The view counts its angle across the larger side, a tour across the width.
    let fov = if c.css_height > c.css_width && c.css_width > 0.0 { 2.0 * ((q.fov / 2.0).tan() * c.css_height / c.css_width).atan() } else { q.fov };
    Pose3d { target: q.target(), distance: q.distance, azimuth: q.azimuth, elevation: q.elevation, fov, parallel: false }
}

impl Host3d {
    pub(crate) fn pose_tour(&mut self) {
        let Some(at) = self.tours.play.as_ref().map(|q| q.motion.at(q.time)) else { return };
        let pose = view_pose(&self.view, &at);
        self.view.camera_mut().set_pose(pose);
        let posed = self.view.camera().pose();
        if let Some(q) = &mut self.tours.play {
            q.posed = Some(posed);
        }
    }

    /// The way of the tour over the model; not while it plays.
    fn draw_tour(&mut self) {
        let path = self.tours.play.as_ref().filter(|q| !q.playing).map(|q| {
            let line = q.motion.line(LINE);
            let stops = q.motion.arrivals().into_iter().map(|t| q.motion.at(t).eye).collect();
            Path3d { line, stops }
        });
        self.view.set_path(path.unwrap_or_default());
    }

    /// Follow the drawing: the tour in the view may have changed or gone.
    pub(crate) fn follow_tour(&mut self, s: &Session) {
        let Some(q) = &mut self.tours.play else { return };
        let Ok(st) = s.state() else { return };
        if Arc::ptr_eq(&q.doc, &st.doc) {
            return;
        }
        match motion_of(&st.doc, q.handle) {
            Some((m, _)) => {
                q.time = q.time.min(m.duration());
                (q.motion, q.doc) = (m, Arc::clone(&st.doc));
            }
            None => self.tours.play = None,
        }
        self.draw_tour();
    }

    /// The camera is where the tour in the view has it.
    pub(crate) fn on_tour(&self) -> bool {
        let camera = self.view.camera();
        !camera.moving() && self.tours.play.as_ref().is_some_and(|q| q.posed == Some(camera.pose()))
    }

    /// One frame of `ms`: the camera goes on, and the recording remembers where it is.
    pub(crate) fn step_tour(&mut self, now: f64, ms: f64) {
        let pose = self.view.camera().pose();
        let moved = self.view.camera().moving();
        if let Some(q) = self.tours.play.as_mut().filter(|q| q.playing) {
            if moved || q.posed.is_some_and(|w| w != pose) {
                // The person took the camera.
                q.playing = false;
                self.draw_tour();
            } else {
                let end = q.motion.duration();
                q.time += ms / 1000.0 * q.speed;
                let over = q.time >= end;
                if over {
                    q.time = if q.repeat && end > 0.0 { q.time % end } else { end };
                    q.playing = q.repeat;
                }
                self.pose_tour();
                if over {
                    self.draw_tour();
                }
            }
        }
        let pose = self.view.camera().pose();
        if let Some(list) = &mut self.tours.record
            && list.len() < MAX_MOMENTS
        {
            match list.last().map(|l| (l.now, l.pose)) {
                Some((_, last)) if last == pose => {}
                Some((then, last)) => {
                    if now - then > HELD_MS {
                        list.push(Moment { now: now - HELD_MS / 4.0, pose: last });
                    }
                    list.push(Moment { now, pose });
                }
                None => list.push(Moment { now, pose }),
            }
        }
    }

    /// `view3d.tour`.
    pub(crate) fn tour(&mut self, s: &Session, q: &p::Tour3dParams, now: f64) -> Result<p::Tour3dStatus, ErrorInfo> {
        use p::Tour3dAction as A;
        for (v, what) in [(q.time, "time"), (q.speed, "speed")] {
            if v.is_some_and(|v| !(v.is_finite() && v >= 0.0)) {
                return Err(refused(format!("`{what}` must be a number from 0")));
            }
        }
        if matches!(q.action, A::Play | A::Seek | A::Record) && !showing(s) {
            return Err(refused("Turn on the 3D view first."));
        }
        let mut samples = Vec::new();
        match q.action {
            A::Close => self.tours.play = None,
            A::Record => {
                self.tours.pause();
                // The next frame says when it begins: the last one may be long ago.
                self.tours.record = Some(Vec::new());
            }
            A::Keep => {
                let list = self.tours.record.take().ok_or_else(|| refused("Nothing is being recorded."))?;
                samples = self.recorded(&list, now);
            }
            action => {
                if let Some(h) = &q.tour {
                    let doc = Arc::clone(&s.state().map_err(|e| map::error(&e))?.doc);
                    let (handle, motion, _) = tour_named(&doc, h)?;
                    if self.tours.play.as_ref().is_none_or(|w| w.handle != handle) {
                        self.tours.play = Some(Play { handle, doc, motion, time: 0.0, playing: false, speed: 1.0, repeat: false, posed: None });
                    }
                }
                let w = self.tours.play.as_mut().ok_or_else(|| refused("Say which tour (`tour`)."))?;
                w.speed = q.speed.unwrap_or(w.speed).clamp(0.05, 20.0);
                w.repeat = q.repeat.unwrap_or(w.repeat);
                let end = w.motion.duration();
                if let Some(t) = q.time {
                    w.time = t.min(end);
                }
                match action {
                    A::Play => {
                        if q.time.is_none() && w.time >= end - 1e-6 {
                            w.time = 0.0;
                        }
                        w.playing = end > 0.0;
                    }
                    A::Pause | A::Seek => w.playing = false,
                    _ => {}
                }
                if matches!(action, A::Play | A::Seek) {
                    self.stop_walking();
                    self.pose_tour();
                }
            }
        }
        self.draw_tour();
        Ok(p::Tour3dStatus { tour: self.tours.shown(), time: self.tours.time().unwrap_or(0.0), recording: self.tours.recording(), samples })
    }

    /// A recording as `model3d.tour.record` takes it.
    fn recorded(&self, list: &[Moment], now: f64) -> Vec<[f64; 7]> {
        let begin = list.first().map_or(0.0, |m| m.now);
        let c = self.view.camera().canvas();
        let tall = if c.css_height > c.css_width && c.css_height > 0.0 { c.css_width / c.css_height } else { 1.0 };
        let row = |at: f64, q: &Pose3d| {
            let back = Pose {
                eye: q.target,
                azimuth: q.azimuth,
                elevation: q.elevation,
                distance: q.distance,
                fov: q.fov,
                roll: 0.0,
                focus: 0.0,
                blur: 0.0,
            };
            let eye = q.target - back.forward() * q.distance;
            let fov = 2.0 * ((q.fov / 2.0).tan() * tall).atan();
            [(at - begin) / 1000.0, eye.x, eye.y, eye.z, q.azimuth.to_degrees(), q.elevation.to_degrees(), fov.to_degrees()]
        };
        let mut out: Vec<[f64; 7]> = list.iter().map(|m| row(m.now, &m.pose)).collect();
        // It stood still at the end.
        if let Some(l) = list.last().filter(|l| now - l.now > HELD_MS) {
            out.push(row(now, &l.pose));
        }
        out.retain(|r| r.iter().all(|v| v.is_finite()));
        out
    }

    /// `view3d.film`.
    pub(crate) fn film(&self, d: &Drawing, q: &p::Film3dParams) -> Result<(p::Film3dFile, Vec<u8>), ErrorInfo> {
        if !(q.fps.is_finite() && (1.0..=240.0).contains(&q.fps) && q.shape.is_finite() && (0.05..=20.0).contains(&q.shape)) {
            return Err(refused("`fps` must be from 1 to 240 and `shape` a picture's width over its height"));
        }
        let (_, motion, name) = tour_named(d, &q.tour)?;
        let frames = motion.frames(q.fps);
        if frames > u64::from(p::MAX_FILM_FRAMES) {
            return Err(ErrorInfo::new(
                ErrorCode::TooLarge,
                "This video would have too many images: make the tour shorter or use fewer images a second.",
            ));
        }
        let mut bytes = Vec::with_capacity(frames as usize * 56);
        for i in 0..frames {
            let at = motion.at(i as f64 / q.fps);
            let mut c = at.camera(&name);
            narrow(&mut c, Some(q.shape), SAVED_SHAPE);
            for v in [at.eye.x, at.eye.y, at.eye.z, at.azimuth, at.elevation, at.distance, c.fov] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let layers = d
            .layers
            .iter()
            .map(|l| {
                let c = l.color.resolve(l.color, Color::Index(7));
                (l.name.clone(), [c.0, c.1, c.2])
            })
            .collect();
        let file =
            p::Film3dFile { name, seconds: motion.duration(), frames: map::to_u32(frames as usize), byte_length: map::to_u32(bytes.len()), layers };
        Ok((file, bytes))
    }
}

/// The camera of a tour at a moment, for a picture `shape` wide over its height.
pub(crate) fn moment(d: &Drawing, q: &p::Tour3dMoment) -> Result<bidcad_scene::SceneCamera, ErrorInfo> {
    if !q.time.is_finite() {
        return Err(refused("`time` must be a number"));
    }
    let (_, motion, name) = tour_named(d, &q.tour)?;
    Ok(motion.at(q.time).camera(&name))
}

#[cfg(test)]
#[path = "tour3d_tests.rs"]
mod tests;
