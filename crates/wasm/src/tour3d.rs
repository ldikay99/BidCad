//! Tours in the 3D view: playing and scrubbing one, looking at it before it is changed, recording
//! how the view moves, and the cameras of a video. How a camera moves between the stops is in
//! [`bidcad_scene::tour`]; making and changing tours are commands of the engine; the cameras one
//! sees are in [`crate::cameras3d`].

use std::sync::Arc;

use bidcad_engine::Session;
use bidcad_engine::doc::color::Color;
use bidcad_engine::doc::{Drawing, EntityKind, Handle, Model3d, Shape3d, TourStop3d, Track3d};
use bidcad_engine::geom::Vec3;
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, map};
use bidcad_render_gpu::view3d::{Lens3d, Pose3d, View3d, corners};
use bidcad_scene::Scene;
use bidcad_scene::moving::{self, Mover};
use bidcad_scene::tour::{Assembly, Motion, Pose, Stage, Stand, Tracks, opens, placed};
use serde_json::Value;

use crate::view3d::{Host3d, SAVED_SHAPE, narrow, showing};

/// Most moments remembered of a recording: about half an hour.
const MAX_MOMENTS: usize = 100_000;
/// Pauses longer than this in a recording are pauses, not slow moves, ms.
const HELD_MS: f64 = 60.0;
/// Most changes looked at before they are made.
const MAX_CHANGES: usize = 4000;
/// Places of a way that are looked for in the picture when somebody steps out of its camera.
const WAY_POINTS: usize = 64;
/// Nearer than this to the eye nothing is seen as a way, metres.
const NEAR: f64 = 0.5;
/// Left free around the way seen from outside (the tools lie over the lower edge), and the least it is
/// looked down at, radians.
const OUTSIDE_MARGIN: f64 = 0.3;
const OUTSIDE_ELEVATION: f64 = 0.45;
/// From this far off a way is seen from beside it, as a share of how far the way goes.
const BESIDE: f64 = 0.25;

/// A tour in metres, ready to be shown.
#[derive(Clone)]
pub(crate) struct Moving {
    pub name: String,
    pub stops: Vec<TourStop3d>,
    pub motion: Motion,
    pub tracks: Tracks,
}

impl Moving {
    fn of(m: &Model3d, metres: f64) -> Option<Moving> {
        let Shape3d::Tour { stops, closed, tracks, .. } = &m.shape else { return None };
        let stops = placed(stops, &m.placement, metres);
        Some(Moving { name: m.name.clone(), motion: Motion::new(&stops, *closed)?, stops, tracks: Tracks::new(tracks) })
    }

    pub fn found(d: &Drawing, h: Handle) -> Option<Moving> {
        let EntityKind::Model3d(m) = &d.entity(h)?.kind else { return None };
        Moving::of(m, bidcad_scene::metres_per_unit(d))
    }

    fn named(d: &Drawing, handle: &str) -> Result<(Handle, Moving), ErrorInfo> {
        let h = map::handle(handle).map_err(refused)?;
        Ok((h, Moving::found(d, h).ok_or_else(|| refused("There is no such tour."))?))
    }
}

/// A tour of the drawing in the view.
pub(crate) struct Play {
    pub handle: Handle,
    /// What it was made from (kept, so its address is not used again).
    doc: Arc<Drawing>,
    pub tour: Moving,
    /// Another one for each `tour`: what is drawn of it follows.
    pub version: u64,
    /// The drawing it is in.
    uid: u64,
    /// It is not the one of the drawing but how it would be.
    preview: bool,
    pub time: f64,
    pub playing: bool,
    speed: f64,
    repeat: bool,
    part: Option<(f64, f64)>,
    pub look: p::TourLook,
    /// Numbers of the keys that are chosen, from 0.
    pub keys: Vec<usize>,
    /// Where it put the camera last: when it is elsewhere, the person moved it.
    posed: Option<Pose3d>,
}

impl Play {
    /// The part that plays.
    fn range(&self) -> (f64, f64) {
        let end = self.tour.motion.duration();
        let (a, b) = self.part.unwrap_or((0.0, end));
        let a = a.clamp(0.0, end);
        (a, b.clamp(a, end))
    }

    pub fn free(&self) -> bool {
        self.look == p::TourLook::Free
    }
}

struct Moment {
    now: f64,
    pose: Pose3d,
}

#[derive(Default)]
pub(crate) struct Tours3d {
    pub play: Option<Play>,
    record: Option<Vec<Moment>>,
    versions: u64,
    /// Things in the view are as open as a tour has them.
    open: bool,
    /// The model in the view is as far built as a tour has it.
    built: Option<Building>,
}

/// The order in which the scene of the view is built, and what it shows of it.
struct Building {
    scene: Arc<Scene>,
    order: Assembly,
    stage: Option<Stage>,
}

fn refused(m: impl Into<String>) -> ErrorInfo {
    ErrorInfo::new(ErrorCode::BadParams, m)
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
        self.play.as_ref().map(|q| p::Shown3dTour {
            handle: map::hex(q.handle),
            playing: q.playing,
            duration: q.tour.motion.duration(),
            look: q.look,
            keys: q.keys.iter().map(|k| map::to_u32(k + 1)).collect(),
        })
    }
    pub fn pause(&mut self) {
        if let Some(q) = &mut self.play {
            q.playing = false;
        }
    }

    /// Show `tour` from now on, at the same moment.
    fn take(&mut self, tour: Moving, preview: bool) {
        self.versions = self.versions.wrapping_add(1);
        if let Some(q) = &mut self.play {
            q.time = q.time.min(tour.motion.duration());
            q.keys.retain(|k| *k < tour.stops.len());
            (q.tour, q.preview, q.version) = (tour, preview, self.versions);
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

/// The changes of `model3d.tour.change`.
fn changes_of(v: &Value) -> Result<(), ErrorInfo> {
    match v.as_array() {
        Some(l) if l.len() <= MAX_CHANGES => Ok(()),
        Some(_) => Err(refused(format!("At most {MAX_CHANGES} changes at once."))),
        None => Err(refused("`preview` must be {changes: [...]} or null")),
    }
}

impl Host3d {
    /// Put the camera where the tour has it, unless the person looks from elsewhere.
    pub(crate) fn pose_tour(&mut self) {
        let Some((at, free)) = self.tours.play.as_ref().map(|q| (q.tour.motion.at(q.time), q.free())) else { return };
        if !free {
            let pose = view_pose(&self.view, &at);
            let c = self.view.camera_mut();
            c.set_pose(pose);
            c.lean(at.roll);
            self.view.set_lens(Some(Lens3d { focus: at.sharp(), opening: at.opening() }));
        }
        let posed = self.view.camera().pose();
        if let Some(q) = &mut self.tours.play {
            q.posed = (!free).then_some(posed);
        }
        self.light_tour();
    }

    /// The sun and the exposure of the moment shown, or those of the drawing.
    pub(crate) fn light_tour(&mut self) {
        let Some(mut s) = self.document().map(|d| d.scene3d.clone()) else { return };
        if let Some(q) = &self.tours.play {
            q.tour.tracks.at(q.time).put(&mut s);
        }
        self.view.set_daylight(s.sun_altitude, s.sun_azimuth, s.exposure);
        self.open_tour();
        self.build_tour();
    }

    /// Doors and drawers are as open as the tour has them at the moment shown, and as they are drawn
    /// once no tour says otherwise.
    fn open_tour(&mut self) {
        match self.tours.play.as_ref().filter(|q| q.tour.tracks.opens()) {
            Some(q) => {
                self.tours.open = true;
                for h in self.hands.show(&mut self.view, &q.tour.tracks, q.time, !q.playing) {
                    self.wishes.inside(h);
                }
            }
            None if std::mem::take(&mut self.tours.open) && !self.hands.walked() => {
                self.hands.end_walk(&mut self.view, &crate::hands3d::Wishes::default());
                self.wishes.forget();
            }
            None => {}
        }
    }

    /// The model is as far built as the tour has it at the moment shown, and all there once no tour says otherwise.
    fn build_tour(&mut self) {
        let Tours3d { play, built, .. } = &mut self.tours;
        let play = play.as_ref().filter(|q| q.tour.tracks.builds());
        // The lines of the plan are part of the scene.
        let plan = play.is_some_and(|q| q.tour.tracks.draws_plan());
        if std::mem::replace(&mut self.making.plan, plan) != plan {
            self.wishes.remake = true;
        }
        let Some(q) = play else {
            if built.take().is_some() {
                self.view.build_up(|_| Stand::There);
            }
            return;
        };
        let scene = self.view.scene();
        if built.as_ref().is_none_or(|b| !Arc::ptr_eq(&b.scene, scene)) {
            *built = Some(Building { order: Assembly::new(scene), scene: Arc::clone(scene), stage: None });
        }
        let stage = q.tour.tracks.stage(q.time);
        if let Some(b) = built.as_mut().filter(|b| b.stage != Some(stage)) {
            b.stage = Some(stage);
            self.view.build_up(|i| b.order.stand(i, stage));
        }
    }

    /// Follow the drawing: the tour in the view may have changed or gone.
    pub(crate) fn follow_tour(&mut self, s: &Session) {
        let Some(q) = &mut self.tours.play else { return };
        let Ok(st) = s.state() else { return };
        if q.uid != st.uid {
            // Another drawing came to the front.
            self.tours.play = None;
            self.light_tour();
            return;
        }
        if Arc::ptr_eq(&q.doc, &st.doc) {
            return;
        }
        q.doc = Arc::clone(&st.doc);
        let through = self.on_tour();
        match self.tours.play.as_ref().and_then(|q| Moving::found(&st.doc, q.handle)) {
            Some(m) => {
                self.tours.take(m, false);
                // Whoever looks through the camera sees what was changed.
                if through {
                    self.pose_tour();
                }
            }
            None => self.tours.play = None,
        }
        self.light_tour();
    }

    /// Show the tour as it would be after some changes, `None`: as it is.
    pub(crate) fn preview_tour(&mut self, s: &Session, changes: Option<&Value>) -> Result<(), ErrorInfo> {
        let Some((h, had)) = self.tours.play.as_ref().map(|q| (q.handle, q.preview)) else { return Err(refused("Say which tour (`tour`).")) };
        let st = s.state().map_err(|e| map::error(&e))?;
        let metres = bidcad_scene::metres_per_unit(&st.doc);
        let tour = match changes {
            Some(v) => {
                changes_of(v)?;
                let m = bidcad_engine::tour_preview(s, h, v).map_err(|e| map::error(&e))?;
                Moving::of(&m, metres)
            }
            None if had => Moving::found(&st.doc, h),
            None => return Ok(()),
        };
        let through = self.on_tour();
        self.tours.take(tour.ok_or_else(|| refused("There would be no tour left."))?, changes.is_some());
        if through {
            self.pose_tour();
        } else {
            self.light_tour();
        }
        Ok(())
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
            if !q.free() && (moved || q.posed.is_some_and(|w| w != pose)) {
                // The person took the camera.
                q.playing = false;
            } else {
                let (from, to) = q.range();
                let was = q.time;
                q.time += ms / 1000.0 * q.speed;
                let over = q.time >= to;
                if over {
                    q.time = if q.repeat && to > from { from + (q.time - from) % (to - from) } else { to };
                    q.playing = q.repeat && to > from;
                }
                // The eye does not get used to the light of the next shot: it is another picture.
                let cut = (over && q.playing) || q.tour.motion.jumps().iter().any(|j| was < *j && *j <= q.time);
                self.pose_tour();
                if cut && !self.tours.play.as_ref().is_some_and(Play::free) {
                    self.view.adapt_by(1.0);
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
        for (v, what) in [(q.time, "time"), (q.speed, "speed"), (q.from, "from"), (q.to, "to")] {
            if v.is_some_and(|v| !(v.is_finite() && v >= 0.0)) {
                return Err(refused(format!("`{what}` must be a number from 0")));
            }
        }
        if q.keys.as_ref().is_some_and(|k| k.len() > bidcad_engine::doc::MAX_TOUR_STOPS) {
            return Err(refused("Too many keys"));
        }
        if matches!(q.action, A::Play | A::Record) && !showing(s) {
            return Err(refused("Turn on the 3D view first."));
        }
        let mut samples = Vec::new();
        match q.action {
            A::Close => {
                self.tours.play = None;
                self.light_tour();
            }
            A::Record => {
                self.tours.pause();
                // The next frame says when it begins: the last one may be long ago.
                self.tours.record = Some(Vec::new());
            }
            A::Keep => {
                let list = self.tours.record.take().ok_or_else(|| refused("Nothing is being recorded."))?;
                samples = self.recorded(&list, now);
            }
            action => self.play(s, q, action)?,
        }
        Ok(p::Tour3dStatus { tour: self.tours.shown(), time: self.tours.time().unwrap_or(0.0), recording: self.tours.recording(), samples })
    }

    fn play(&mut self, s: &Session, q: &p::Tour3dParams, action: p::Tour3dAction) -> Result<(), ErrorInfo> {
        use p::Tour3dAction as A;
        if let Some(h) = &q.tour {
            let st = s.state().map_err(|e| map::error(&e))?;
            let (doc, uid) = (Arc::clone(&st.doc), st.uid);
            let (handle, tour) = Moving::named(&doc, h)?;
            if self.tours.play.as_ref().is_none_or(|w| w.handle != handle) {
                self.tours.versions = self.tours.versions.wrapping_add(1);
                self.tours.play = Some(Play {
                    handle,
                    doc,
                    uid,
                    tour,
                    version: self.tours.versions,
                    preview: false,
                    time: 0.0,
                    playing: false,
                    speed: 1.0,
                    repeat: false,
                    part: None,
                    look: p::TourLook::Camera,
                    keys: Vec::new(),
                    posed: None,
                });
            }
        }
        if let Some(v) = &q.preview {
            self.preview_tour(s, v.as_ref().map(|v| &v.changes))?;
        }
        let w = self.tours.play.as_mut().ok_or_else(|| refused("Say which tour (`tour`)."))?;
        w.speed = q.speed.unwrap_or(w.speed).clamp(0.05, 20.0);
        w.repeat = q.repeat.unwrap_or(w.repeat);
        let end = w.tour.motion.duration();
        if action == A::Play || q.from.is_some() || q.to.is_some() {
            w.part = (q.from.is_some() || q.to.is_some()).then(|| (q.from.unwrap_or(0.0), q.to.unwrap_or(end)));
        }
        if let Some(keys) = &q.keys {
            let count = w.tour.stops.len();
            w.keys = keys.iter().filter_map(|k| usize::try_from(*k).ok()?.checked_sub(1)).filter(|k| *k < count).collect();
        }
        let looks = q.look.filter(|l| *l != w.look);
        w.look = q.look.unwrap_or(w.look);
        if let Some(t) = q.time {
            w.time = t.min(end);
        }
        let (from, to) = w.range();
        match action {
            A::Play => {
                if q.time.is_none() && (w.time >= to - 1e-6 || w.time < from) {
                    w.time = from;
                }
                w.playing = to > from;
            }
            A::Pause | A::Seek => w.playing = false,
            _ => {}
        }
        // In the plan alone there is no view to move: its camera is seen there.
        let through = looks == Some(p::TourLook::Camera);
        if (matches!(action, A::Play | A::Seek) || through) && showing(s) {
            self.stop_walking();
            self.pose_tour();
        } else if looks.is_some() || q.time.is_some() {
            w.posed = None;
            // Seen from outside, the picture stands straight.
            self.view.camera_mut().lean(0.0);
            self.view.mark_dirty();
            self.light_tour();
        }
        // What plays or is put at a moment leaves the view of who looks freely alone.
        if action == A::Show && looks == Some(p::TourLook::Free) && showing(s) && self.camera_options(s) != (p::Cameras3d::None, false) {
            self.step_out(q.still == Some(true));
        }
        Ok(())
    }

    /// Who steps out of the camera sees its way: from there when it is seen from beside it, else from as
    /// far back as it takes for all of it and the model. On the way itself the camera looks along it or
    /// through walls at it, whatever part of it lies in the picture.
    fn step_out(&mut self, still: bool) {
        let Some(q) = &self.tours.play else { return };
        let (m, c) = (&q.tour.motion, self.view.camera());
        let step = m.duration() / WAY_POINTS as f64;
        let way: Vec<Vec3> = (0..=WAY_POINTS).map(|i| m.at(step * i as f64).eye).filter(|v| v.is_finite()).collect();
        let canvas = c.canvas();
        let seen = |v: &&Vec3| {
            c.project(**v)
                .is_some_and(|(at, depth)| depth > NEAR && (0.0..=canvas.css_width).contains(&at[0]) && (0.0..=canvas.css_height).contains(&at[1]))
        };
        let eye = c.eye();
        let near = way.iter().map(|v| (*v - eye).len()).fold(f64::INFINITY, f64::min);
        let long = way.first().map_or(0.0, |a| way.iter().map(|v| (*v - *a).len()).fold(0.0, f64::max));
        if near > long * BESIDE && way.iter().filter(seen).count() * 2 > way.len() {
            return;
        }
        let mut all = way;
        if let Some((lo, hi)) = self.view.bounds() {
            all.extend(corners(lo, hi));
        }
        // Somewhat from above: along the ground the way would be one line with what it goes by.
        let pose = c.fitted_to(&all, OUTSIDE_MARGIN, c.pose().azimuth, c.pose().elevation.max(OUTSIDE_ELEVATION));
        self.stop_walking();
        if still { self.view.camera_mut().set_pose(pose) } else { self.go(pose) }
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
        let (handle, Moving { name, motion, tracks, .. }) = Moving::named(d, &q.tour)?;
        let frames = motion.frames(q.fps);
        if frames > u64::from(p::MAX_FILM_FRAMES) {
            return Err(ErrorInfo::new(
                ErrorCode::TooLarge,
                "This video would have too many images: make the tour shorter or use fewer images a second.",
            ));
        }
        let mut bytes = Vec::with_capacity(frames as usize * p::FILM_NUMBERS * 8);
        let (jumps, set) = (motion.jumps(), &d.scene3d);
        let (mut sun_moves, mut last) = (false, -1.0);
        // What opens in it, and how open it is.
        let metres = bidcad_scene::metres_per_unit(d);
        let movers = |h: Handle| match &d.entity(h)?.kind {
            EntityKind::Model3d(m) => Some((h, moving::movers(m, metres))),
            _ => None,
        };
        let things: Vec<(Handle, Vec<Mover>)> = tracks.objects().into_iter().filter_map(movers).collect();
        let mut stood: Vec<Option<Vec<f64>>> = Vec::new();
        let mut stage = tracks.stage(0.0);
        for i in 0..frames {
            let time = i as f64 / q.fps;
            let at = motion.at(time);
            let mut c = at.camera(&name);
            narrow(&mut c, Some(q.shape), SAVED_SHAPE);
            let light = tracks.at(time);
            sun_moves |= light.sun();
            let cut = i == 0 || jumps.iter().any(|j| last < *j && *j <= time);
            last = time;
            let stands: Vec<Option<Vec<f64>>> = things.iter().map(|(h, m)| tracks.shares(*h, m, time)).collect();
            let now = tracks.stage(time);
            let moved = i > 0 && (stands != stood || now != stage);
            let stands_now = i > 0 && tracks.built_from().is_some_and(|t| t <= time && time - 1.0 / q.fps < t);
            (stood, stage) = (stands, now);
            let numbers: [f64; p::FILM_NUMBERS] = [
                at.eye.x,
                at.eye.y,
                at.eye.z,
                at.azimuth,
                at.elevation,
                at.distance,
                c.fov,
                at.roll,
                at.sharp(),
                at.blur,
                light.exposure.unwrap_or(set.exposure),
                light.sun_altitude.unwrap_or(set.sun_altitude),
                light.sun_azimuth.unwrap_or(set.sun_azimuth),
                f64::from(u8::from(cut)),
                if stands_now { 2.0 } else { f64::from(u8::from(moved)) },
            ];
            for v in numbers {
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
        let file = p::Film3dFile {
            name,
            seconds: motion.duration(),
            frames: map::to_u32(frames as usize),
            numbers: map::to_u32(p::FILM_NUMBERS),
            sun_moves,
            opens: !things.is_empty() || tracks.builds(),
            tracks: moving_tracks(d, handle, true, &[]),
            byte_length: map::to_u32(bytes.len()),
            layers,
        };
        Ok((file, bytes))
    }
}

/// The tracks of what opens in a tour and, while it is `building`, of how it is built, with other channels, as text.
fn moving_tracks(d: &Drawing, tour: Handle, building: bool, more: &[&str]) -> String {
    let Some(EntityKind::Model3d(m)) = d.entity(tour).map(|e| &e.kind) else { return String::new() };
    let Shape3d::Tour { tracks, .. } = &m.shape else { return String::new() };
    let is = |t: &Track3d, list: &[&str]| list.contains(&t.channel.as_str());
    let moves = |t: &&Track3d| opens(&t.channel).is_some() || building && is(t, &[Track3d::BUILD, Track3d::PLAN]) || is(t, more);
    let own: Vec<_> = tracks.iter().filter(moves).collect();
    if own.is_empty() { String::new() } else { serde_json::to_string(&own).unwrap_or_default() }
}

/// The tracks of a tour for a scene that is made once for all images from a moment on: [`p::Scene3dFile::tracks`].
pub(crate) fn film_tracks(d: &Drawing, q: &p::Tour3dMoment) -> Result<String, ErrorInfo> {
    let (tour, m) = Moving::named(d, &q.tour)?;
    let built = m.tracks.built_from().is_some_and(|t| t <= q.time);
    Ok(moving_tracks(d, tour, !built, &[Track3d::SUN_ALTITUDE, Track3d::SUN_AZIMUTH]))
}

/// The camera of a tour at a moment, for a picture `shape` wide over its height, and what else moves.
pub(crate) fn moment(d: &Drawing, q: &p::Tour3dMoment) -> Result<(bidcad_scene::SceneCamera, Tracks), ErrorInfo> {
    if !q.time.is_finite() {
        return Err(refused("`time` must be a number"));
    }
    let (_, m) = Moving::named(d, &q.tour)?;
    Ok((m.motion.at(q.time).camera(&m.name), m.tracks))
}

#[cfg(test)]
#[path = "tour3d_tests.rs"]
mod tests;
