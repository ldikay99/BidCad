//! Steps of somebody who walks: with keys and sticks, or on the way to a place pointed at.
//!
//! Where one can walk is found out bit by bit in the frames after the start
//! ([`bidcad_scene::walk`]); until then rays tell what is in the way.

use std::f64::consts::{PI, TAU};
use std::sync::{Arc, Weak};

use bidcad_engine::doc::{Drawing, EntityKind};
use bidcad_engine::geom::Vec3;
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo};
use bidcad_render_gpu::view3d::{EYE_HEIGHT, Pose3d, Ray, WALK_SPEED, WalkInput};
use bidcad_scene::Scene;
use bidcad_scene::walk::{self, Floors, Survey};

use super::plan::{Storey, storey_at, storeys};
use crate::view3d::{Host3d, finite3, keys};

/// Shift is this much faster.
const RUN: f64 = 2.5;
/// Turning with keys or a stick, and looking up and down with it, radians a second.
const TURN: f64 = 1.7;
const NOD: f64 = 1.1;
/// How quickly the eye follows the floor on stairs, per second.
const RISE: f64 = 11.0;
/// On the way to a place one goes a bit faster than by hand, and a long way in this many seconds
/// if that is not faster than the second number, metres a second.
const BRISK: f64 = 1.25;
const LONG: (f64, f64) = (7.0, 6.0);
/// The head follows the way this far ahead, metres, and turns at most so fast, radians a second.
const AHEAD: f64 = 1.2;
const HEAD: f64 = 2.0;
/// Nobody waits longer for a leaf that is in the way, seconds.
const PATIENCE: f64 = 2.0;

/// On the way one looks down a little, radians: the floor to click next stays in the picture.
const REST: f64 = 0.12;

/// A way that is being walked.
struct Trip {
    line: Vec<Vec3>,
    /// Metres from the beginning to each point.
    run: Vec<f64>,
    at: f64,
    speed: f64,
    /// Where to look in the end: azimuth and elevation.
    look: Option<(f64, f64)>,
    /// The person looks around: the head is theirs.
    own: bool,
    /// Seconds spent before something in the way.
    waited: f64,
}

impl Trip {
    fn new(line: Vec<Vec3>, look: Option<(f64, f64)>) -> Trip {
        let mut far = 0.0;
        let run = line
            .iter()
            .scan(None, |last: &mut Option<Vec3>, p| {
                far += last.map_or(0.0, |l| (*p - l).xy().len().max((p.z - l.z).abs() * 0.5));
                *last = Some(*p);
                Some(far)
            })
            .collect();
        Trip { line, run, at: 0.0, speed: 0.0, look, own: false, waited: 0.0 }
    }

    fn length(&self) -> f64 {
        self.run.last().copied().unwrap_or(0.0)
    }

    fn point(&self, at: f64) -> Option<Vec3> {
        let i = self.run.partition_point(|r| *r < at);
        let (Some(b), Some(rb)) = (self.line.get(i), self.run.get(i)) else { return self.line.last().copied() };
        let Some((a, ra)) = i.checked_sub(1).and_then(|i| self.line.get(i).zip(self.run.get(i))) else { return Some(*b) };
        Some(*a + (*b - *a) * ((at - ra) / (rb - ra).max(1e-9)).clamp(0.0, 1.0))
    }
}

/// How somebody walks, and what is known about the floor.
pub(crate) struct Walk {
    pub fly: bool,
    /// Metres a second.
    pub pace: f64,
    /// Eyes over the floor, metres.
    pub eyes: f64,
    /// Forward and right, and the head right and up, of sticks: -1 to 1.
    pub stick: [f64; 2],
    pub gaze: [f64; 2],
    pub(super) floors: Option<Floors>,
    survey: Option<Survey>,
    /// Where all around was looked at last: not again before one is somewhere else.
    looked: Option<Vec3>,
    trip: Option<Trip>,
    /// A click from before it was known where one can walk, the view it was made in, and whether
    /// it was a double one.
    wish: Option<([f64; 2], Pose3d, bool)>,
    /// A click on something farther off than what is known of the floor: the way goes on when more is.
    pub(super) beyond: Option<Ray>,
    /// What was found out in an earlier walk, and for which scene.
    known: Option<(Weak<Scene>, Floors)>,
    pub(super) storeys: Vec<Storey>,
    pub(super) feet: Option<Vec3>,
    /// Where the last step went and how fast, metres a second.
    going: (Vec3, f64),
}

impl Default for Walk {
    fn default() -> Self {
        Walk {
            fly: false,
            pace: WALK_SPEED,
            eyes: EYE_HEIGHT,
            stick: [0.0; 2],
            gaze: [0.0; 2],
            floors: None,
            survey: None,
            looked: None,
            trip: None,
            wish: None,
            beyond: None,
            known: None,
            storeys: Vec::new(),
            feet: None,
            going: (Vec3::ZERO, 0.0),
        }
    }
}

impl Walk {
    /// Nobody is on the way anywhere any more.
    fn stay(&mut self) {
        (self.trip, self.beyond) = (None, None);
    }

    /// Somebody is put elsewhere: nothing goes on.
    pub(super) fn stop(&mut self) {
        self.stay();
        (self.wish, self.feet, self.stick, self.gaze) = (None, None, [0.0; 2], [0.0; 2]);
        self.going = (Vec3::ZERO, 0.0);
    }
}

fn wrap(a: f64) -> f64 {
    let a = a.rem_euclid(TAU);
    if a > PI { a - TAU } else { a }
}

fn refused(m: &str) -> ErrorInfo {
    ErrorInfo::new(ErrorCode::BadParams, m)
}

impl Host3d {
    /// Nobody walks any more: doors close. What was found out about the floor stays for the next
    /// walk in the same model.
    pub(crate) fn end_walk(&mut self) {
        let scene = self.hands.base().map(Arc::downgrade);
        self.hands.end_walk(&mut self.view, &self.wishes);
        self.wishes.forget();
        let w = std::mem::take(&mut self.walk);
        let known = scene.zip(w.floors).or(w.known);
        self.walk = Walk { fly: w.fly, pace: w.pace, eyes: w.eyes, known, ..Walk::default() };
    }

    /// Find out more about where one can walk, for about `ms`.
    pub(crate) fn prepare_walk(&mut self, ms: f64) {
        if !self.walking || self.making.building() {
            return;
        }
        let begun = crate::render::now();
        let eye = self.view.camera().eye();
        let feet = eye - Vec3::Z * self.walk.eyes;
        self.hands.follow(&mut self.view);
        if !self.hands.walked() {
            let known = self.walk.known.take();
            let Some((d, base)) = self.document().zip(self.hands.base()) else { return };
            let doors = walk::doors(d);
            // Opening a cupboard changes no floor.
            if !self.wishes.only || (self.walk.floors.is_none() && self.walk.survey.is_none()) {
                let known = known.filter(|(s, f)| Weak::as_ptr(s) == Arc::as_ptr(base) && !f.ends_near(feet)).map(|k| k.1);
                let survey = if known.is_some() { None } else { Survey::new(d, Arc::clone(base), feet, true) };
                let floors = storeys(d, self.metres);
                let w = &mut self.walk;
                (w.survey, w.storeys, w.floors) = (survey, floors, known);
                w.stay();
            }
            self.hands.walk(doors, eye.xy());
            if self.walk.floors.is_some() {
                self.grant_wish();
            }
        }
        // Soon at the end of what is known of a large model.
        let again = !self.walk.fly && self.walk.looked.is_none_or(|p| (p - feet).len() > 2.0);
        if again && self.walk.survey.is_none() && self.walk.floors.as_ref().is_some_and(|f| f.ends_near(feet)) {
            self.walk.looked = Some(feet);
            self.survey_around(feet, false);
        }
        loop {
            let w = &mut self.walk;
            if let Some(mut s) = w.survey.take() {
                if s.step() {
                    // Where nobody can stand rays go on telling what is in the way.
                    w.floors = s.finish().or(w.floors.take());
                    if w.wish.is_some() { self.grant_wish() } else { self.go_on() }
                } else {
                    w.survey = Some(s);
                }
            } else if !self.hands.hang(&mut self.view) {
                return;
            }
            if crate::render::now() - begun >= ms {
                return;
            }
        }
    }

    /// The click made before the floor was known, unless the view is another one by now.
    fn grant_wish(&mut self) {
        if let Some((px, _, twice)) = self.walk.wish.take().filter(|(_, pose, _)| *pose == self.view.camera().pose()) {
            self.click_walk(px, twice);
        }
    }

    /// More of the floor is known: a way that ended too soon goes on to what was pointed at.
    fn go_on(&mut self) {
        let Some(r) = self.walk.beyond.take() else { return };
        let (before, feet) = (self.walk.trip.take(), self.feet());
        let end = before.as_ref().and_then(|t| t.line.last().copied()).or(feet);
        if !self.walk_to(r) {
            self.walk.trip = before;
            return;
        }
        let Some(t) = &mut self.walk.trip else { return };
        if t.line.last().zip(end).is_some_and(|(a, b)| (*a - b).len() < 0.3) {
            self.walk.trip = before;
        } else if let Some(b) = before {
            (t.speed, t.own) = (b.speed, b.own);
        }
    }

    /// A click of somebody on foot: go where it leads, `twice` to look at the thing there.
    pub(crate) fn click_walk(&mut self, px: [f64; 2], twice: bool) {
        if self.walk.floors.is_none() && self.preparing_walk() {
            self.walk.wish = Some((px, self.view.camera().pose(), twice));
        } else if !(twice && self.walk_before(px)) {
            self.walk_to(self.view.ray(px));
        }
    }

    /// `first`: only the nearest part, which is there soon.
    fn survey_around(&mut self, at: Vec3, first: bool) {
        let Some((d, base)) = self.document().zip(self.hands.base()) else { return };
        let survey = Survey::new(d, Arc::clone(base), at, first);
        self.walk.survey = survey;
        self.hands.come_near(at.xy());
    }

    /// All that is needed to answer a request about places.
    fn finish_walk_survey(&mut self) {
        self.prepare_walk(f64::INFINITY);
        if self.walk.floors.as_ref().is_some_and(Floors::is_part) {
            let feet = self.view.camera().eye() - Vec3::Z * self.walk.eyes;
            self.walk.looked = Some(feet);
            self.survey_around(feet, false);
            self.prepare_walk(f64::INFINITY);
        }
    }

    /// How long a frame may work for that, ms: somebody who clicked waits for it.
    pub(crate) fn walk_slice(&self, moving: bool) -> f64 {
        match (self.walk.wish.is_some(), moving || self.walk.floors.is_some()) {
            (true, _) => 60.0,
            _ if self.short_of_floor() => 30.0,
            _ if self.walk.beyond.is_some() || self.walk.floors.as_ref().is_some_and(Floors::is_part) => 10.0,
            (false, true) => 5.0,
            (false, false) => 16.0,
        }
    }

    /// Somebody stands at the end of what is known of the floor, or is there in a second: no wall must
    /// be felt where there is none.
    fn short_of_floor(&self) -> bool {
        let (going, speed) = self.walk.going;
        let soon = self.feet().map(|f| f + going * speed);
        (self.walk.beyond.is_some() && self.walk.trip.is_none())
            || self.walk.floors.as_ref().zip(soon).is_some_and(|(f, at)| f.is_part() && !f.knows(at))
    }

    pub(crate) fn preparing_walk(&self) -> bool {
        self.walking && !self.making.building() && (self.walk.survey.is_some() || self.hands.working() || !self.hands.walked())
    }

    /// The point of the floor somebody stands on, when it is one to walk on.
    pub(super) fn feet(&self) -> Option<Vec3> {
        let f = self.walk.floors.as_ref()?;
        let eye = self.view.camera().eye();
        let same = |p: &Vec3| (p.xy() - eye.xy()).len() < 1e-3 && (p.z + self.walk.eyes - eye.z).abs() < 3.0;
        self.walk.feet.filter(same).or_else(|| f.under(eye - Vec3::Z * self.walk.eyes, 4.0))
    }

    /// The eye is not yet as high over the floor as it should be.
    fn settling(&self) -> bool {
        !self.walk.fly
            && !self.view.camera().moving()
            && self.feet().is_some_and(|f| (f.z + self.walk.eyes - self.view.camera().eye().z).abs() > 2e-3)
    }

    /// Something moves whoever walks.
    pub(crate) fn walks_on(&self) -> bool {
        self.walking && (self.held != 0 || self.walk.stick != [0.0; 2] || self.walk.gaze != [0.0; 2] || self.walk.trip.is_some() || self.settling())
    }

    /// Open or close something within reach, for as long as one walks.
    pub(crate) fn take_in_hand(&mut self, u: crate::hands3d::Under, all: bool) {
        let feet = self.view.camera().eye() - Vec3::Z * self.walk.eyes;
        let alone = self.document().is_some_and(|d| matches!(d.entity(u.handle).map(|e| &e.kind), Some(EntityKind::Model3d(_))));
        self.hands.take(&mut self.view, u, all, feet, &mut self.wishes, alone);
    }

    #[cfg(test)]
    pub(crate) fn on_a_trip(&self) -> bool {
        self.walk.trip.is_some()
    }

    /// The person turned the head: it does not follow the way any more.
    pub(crate) fn look_around(&mut self, right: f64, up: f64) {
        if let Some(t) = &mut self.walk.trip {
            t.own = true;
        }
        self.view.camera_mut().look(right, up);
    }

    fn put_eye(&mut self, eye: Vec3) {
        let pose = self.view.camera().pose();
        let by = eye - self.view.camera().eye();
        if by.is_finite() {
            self.view.camera_mut().set_pose(Pose3d { target: pose.target + by, ..pose });
        }
    }

    /// Stand at a place of the floor; the eye gets to its height bit by bit.
    fn stand_at(&mut self, feet: Vec3, seconds: f64) {
        let eye = self.view.camera().eye();
        let gap = feet.z + self.walk.eyes - eye.z;
        let up = if gap.abs() < 1e-3 { gap } else { gap * (1.0 - (-RISE * seconds).exp()) };
        self.walk.feet = Some(feet);
        self.put_eye(feet.xy().to3(eye.z + up));
    }

    /// Move for `ms` with the keys held and the sticks.
    pub(crate) fn step(&mut self, ms: f64) {
        let seconds = (ms / 1000.0).clamp(0.0, 0.25);
        let on = |k: u8| f64::from(u8::from(self.held & k != 0));
        let axis = |a: u8, b: u8| on(a) - on(b);
        let k = self.movement.look;
        let input = WalkInput {
            forward: (axis(keys::FORWARD, keys::BACK) + self.walk.stick[0]).clamp(-1.0, 1.0),
            right: (axis(keys::RIGHT, keys::LEFT) + self.walk.stick[1]).clamp(-1.0, 1.0),
            up: axis(keys::UP, keys::DOWN),
            turn: (axis(keys::TURN_RIGHT, keys::TURN_LEFT) + self.walk.gaze[0]) * TURN * k,
            look: self.walk.gaze[1] * NOD * k,
            speed: if self.running { RUN } else { 1.0 },
        };
        if input.turn != 0.0 || input.look != 0.0 {
            self.look_around(input.turn * seconds, input.look * seconds);
        }
        if input.forward != 0.0 || input.right != 0.0 || input.up != 0.0 {
            self.walk.stay();
        }
        if self.walk.trip.is_some() {
            return self.follow_way(seconds);
        }
        self.stride(WalkInput { turn: 0.0, look: 0.0, ..input }, seconds);
    }

    /// What opens and closes goes on for `ms`.
    pub(crate) fn step_hands(&mut self, ms: f64) {
        let mut ahead: Vec<Vec3> = Vec::new();
        if self.walking
            && !self.walk.fly
            && let Some(feet) = self.feet()
        {
            ahead.push(feet);
            let far = |speed: f64| (speed * 0.75).max(1.5);
            match &self.walk.trip {
                Some(t) => {
                    let n = (far(t.speed) / 0.25).ceil().clamp(1.0, 80.0) as usize;
                    ahead.extend((1..=n).filter_map(|i| t.point(t.at + i as f64 * 0.25)));
                }
                None if self.walk.going.1 > 0.0 => ahead.push(feet + self.walk.going.0 * far(self.walk.going.1)),
                None => {}
            }
        }
        self.hands.step(&mut self.view, ms / 1000.0, &ahead, self.walk.trip.is_some());
    }

    /// Walk for `seconds`.
    pub fn stride(&mut self, input: WalkInput, seconds: f64) {
        let seconds = if seconds.is_finite() { seconds.clamp(0.0, 0.25) } else { 0.0 };
        if input.turn != 0.0 || input.look != 0.0 {
            self.look_around(input.turn * seconds, input.look * seconds);
        }
        let b = self.view.camera().basis();
        let fly = self.walk.fly;
        let ahead = if fly { b.forward } else { Vec3::Z.cross(b.right) };
        let mut v = ahead * input.forward + b.right * input.right + Vec3::Z * if fly { input.up } else { 0.0 };
        let l = v.len();
        if l > 1.0 {
            v = v * (1.0 / l);
        }
        let speed = self.walk.pace * if input.speed > 0.0 { input.speed } else { 1.0 };
        let step = v * (speed * seconds);
        let eye = self.view.camera().eye();
        self.walk.going = if l > 1e-6 { (v.normalized(), speed * l.min(1.0)) } else { (Vec3::ZERO, 0.0) };
        if fly {
            return self.put_eye(eye + step);
        }
        if let (Some(feet), Some(f)) = (self.feet(), &self.walk.floors) {
            let mut next = f.slide(feet, step.xy());
            // Along a leaf that stands open; whoever is in one gets out of it. Touching it is not being in it:
            // from there one would walk on through.
            let inside = |at: Vec3| self.hands.push(at).is_some_and(|by| by.len() > 0.01);
            if !inside(feet)
                && let Some(by) = self.hands.push(next)
            {
                let out = f.slide(next, by);
                next = f.slide(feet, walk::worth((out - feet).xy(), step.xy()));
                next = if inside(next) { feet } else { next };
            }
            return self.stand_at(next, seconds);
        }
        // Not known yet, or somewhere nobody can stand: out of there one gets anyway.
        let mut to = eye + self.allowed(eye, step);
        let down = Ray { origin: to, dir: -Vec3::Z };
        if let Some(z) = self.view.pick_ray(down).map(|h| h.point.z + self.walk.eyes).filter(|z| (z - to.z).abs() < 0.6) {
            to.z += (z - to.z) * (1.0 - (-RISE * seconds).exp());
        }
        self.put_eye(to);
    }

    /// Go on along the way for `seconds`.
    fn follow_way(&mut self, seconds: f64) {
        let Some(mut t) = self.walk.trip.take() else { return };
        let (all, pace) = (t.length(), self.walk.pace * if self.running { RUN } else { 1.0 });
        let top = (pace * BRISK).max((all / LONG.0).min(LONG.1));
        let left = all - t.at;
        // Softly off, and softly to a stop.
        t.speed = (t.speed + top / 0.35 * seconds).min(top).min((2.0 * top / 0.45 * left).sqrt() + 0.04);
        let on = (t.at + t.speed * seconds).min(all);
        // A door that opens on the way, or a leaf that somebody left open across it.
        let soon = (t.point(t.at), t.point(on + 0.35), t.point(on));
        let closed = matches!(soon, (Some(a), Some(b), Some(c)) if self.hands.waits_for(a, b) || (self.hands.push(c).is_some() && self.hands.push(a).is_none()));
        if closed && t.waited < PATIENCE {
            t.waited += seconds;
            t.speed = 0.0;
        } else {
            t.waited = if closed { t.waited } else { 0.0 };
            t.at = on;
        }
        let here = t.point(t.at).unwrap_or_default();
        self.stand_at(here, seconds);
        let left = all - t.at;
        let pose = self.view.camera().pose();
        let ahead = t.point(t.at + AHEAD).map(|q| q - here).filter(|d| d.xy().len() > 0.25);
        let look = match (t.look, ahead) {
            (Some(l), None) => Some(l),
            // The last steps are taken with the eyes on it already.
            (Some(l), Some(_)) if left < 1.6 => Some(l),
            (_, Some(d)) => Some((d.x.atan2(d.y), REST + (-d.z / AHEAD * 0.35).clamp(-0.3, 0.3))),
            (None, None) => None,
        };
        let mut facing = true;
        if let Some((azimuth, elevation)) = look.filter(|_| !t.own) {
            let ease = 1.0 - (-4.5 * seconds).exp();
            let most = HEAD * (t.speed / WALK_SPEED).max(1.0) * seconds;
            let (a, e) = (wrap(azimuth - pose.azimuth), elevation - pose.elevation);
            let turn = (a * ease).clamp(-most, most);
            facing = a.abs() < 0.01 && e.abs() < 0.01;
            self.view.camera_mut().look(turn, -(e * ease).clamp(-most, most));
        }
        if left > 1e-3 || (t.look.is_some() && !facing) {
            self.walk.trip = Some(t);
        } else {
            self.clear_mark();
        }
    }

    /// Walk to a place of the floor and look a certain way there. False when no way leads there.
    pub(super) fn walk_way(&mut self, line: Option<Vec<Vec3>>, look: Option<(f64, f64)>) -> bool {
        let Some(line) = line.filter(|l| !l.is_empty()) else { return false };
        (self.walk.trip, self.walk.beyond) = (Some(Trip::new(line, look)), None);
        true
    }

    /// Be somewhere else at once: the view glides there.
    fn jump(&mut self, feet: Vec3) {
        let pose = self.view.camera().pose();
        let by = feet + Vec3::Z * self.walk.eyes - self.view.camera().eye();
        self.walk.stay();
        self.walk.feet = Some(feet);
        self.go(Pose3d { target: pose.target + by, ..pose });
        self.clear_mark();
    }

    /// The number of the storey whoever walks is in, or on the way to.
    fn storey(&self) -> usize {
        storey_at(&self.walk.storeys, self.eye_soon().z - self.walk.eyes)
    }

    /// Where the eye is once a glide of the view has ended.
    pub(super) fn eye_soon(&self) -> Vec3 {
        let c = self.view.camera();
        if !c.moving() {
            return c.eye();
        }
        let mut c = c.clone();
        c.set_pose(c.goal());
        c.eye()
    }

    /// End a glide of the view: what comes next begins where it leads.
    fn land(&mut self) {
        if self.view.camera().moving() {
            let goal = self.view.camera().goal();
            self.view.camera_mut().set_pose(goal);
        }
    }

    fn change_storey(&mut self, by: i32) -> Result<(), ErrorInfo> {
        self.land();
        self.finish_walk_survey();
        let none = || refused(if by > 0 { "There is no storey above." } else { "There is no storey below." });
        let i = i64::try_from(self.storey()).unwrap_or(0) + i64::from(by);
        let z = usize::try_from(i).ok().and_then(|i| self.walk.storeys.get(i)).ok_or_else(none)?.1;
        let here = self.view.camera().eye().xy().to3(z);
        // Where the storey is smaller: its best room.
        let place = self.walk.floors.as_ref().and_then(|f| f.near_level(here, 12.0)).or_else(|| {
            let rooms = super::rooms(self.document()?, self.metres);
            rooms.iter().filter(|r| (r.z - z).abs() < 0.6).find_map(|r| self.spot(r)).map(|s| s.at)
        });
        self.jump(place.ok_or_else(|| refused("There is no free place to stand in that storey."))?);
        Ok(())
    }

    /// Go a storey up or down when there is one.
    pub(crate) fn take_stairs(&mut self, by: i32) {
        // At the top there is nowhere to go: no news.
        let _ = self.change_storey(by);
    }

    /// A few metres forward or back at once (a pinch).
    pub(crate) fn stride_by(&mut self, metres: f64) {
        self.walk.stay();
        let seconds = 0.05;
        let speed = metres.abs().min(2.0) / (seconds * self.walk.pace);
        self.stride(WalkInput { forward: metres.signum(), speed, ..WalkInput::default() }, seconds);
        self.walk.going.1 = 0.0;
    }

    fn go_to_place(&mut self, at: Vec3, jump: bool) -> Result<(), ErrorInfo> {
        self.land();
        self.finish_walk_survey();
        if jump {
            let near = |h: &Host3d| h.walk.floors.as_ref().and_then(|f| f.near(at, 4.0, None));
            let mut place = near(self);
            if place.is_none() {
                // Outside of what is known in a large model.
                self.survey_around(at, true);
                self.finish_walk_survey();
                place = near(self);
            }
            self.jump(place.ok_or_else(|| refused("There is no free place to stand there."))?);
            return Ok(());
        }
        let feet = self.feet().ok_or_else(|| refused("There is no floor to walk on here: `jump` goes there at once."))?;
        let way = self.walk.floors.as_ref().and_then(|f| f.way(feet, f.near(at, 2.0, Some(feet))?));
        if self.walk_way(way, None) { Ok(()) } else { Err(refused("No way leads there on foot: `jump` goes there at once.")) }
    }

    /// `view3d.walk`.
    pub fn set_walk(&mut self, d: &Drawing, q: &p::Walk3dParams) -> Result<(), ErrorInfo> {
        if !q.on {
            self.walk_back();
            return Ok(());
        }
        let number = |v: Option<f64>, what: &str, (lo, hi): (f64, f64)| match v {
            Some(v) if v.is_finite() => Ok(Some(v.clamp(lo, hi))),
            Some(_) => Err(refused(&format!("`{what}` must be a number of metres."))),
            None => Ok(None),
        };
        let (pace, eyes) = (number(q.pace, "pace", p::PACE_3D)?, number(q.eyes, "eyes", p::EYES_3D)?);
        let to = q.to.map(|t| finite3(t, "to")).transpose()?.map(|t| t * self.metres);
        self.walk.eyes = eyes.unwrap_or(self.walk.eyes);
        self.walk.pace = pace.unwrap_or(self.walk.pace);
        self.start_walking(d, q.room.as_deref())?;
        if let Some(fly) = q.fly {
            self.set_flying(fly);
        }
        if let Some(by) = q.storey.filter(|n| *n != 0) {
            self.change_storey(by)?;
        }
        match to {
            Some(at) => self.go_to_place(at, q.jump.unwrap_or(false)),
            None => Ok(()),
        }
    }

    pub(crate) fn set_flying(&mut self, fly: bool) {
        if self.walk.fly && !fly {
            // Down to the floor, or to the nearest place to stand.
            let feet = self.view.camera().eye() - Vec3::Z * self.walk.eyes;
            self.walk.feet = None;
            let found = self.walk.floors.as_ref().and_then(|f| f.under(feet, 200.0).or_else(|| f.near(feet, 8.0, None)));
            if let Some(at) = found {
                self.jump(at);
            }
        }
        self.walk.fly = fly;
        self.walk.stay();
    }

    /// `view3d.steer`.
    pub fn steer(&mut self, q: &p::Steer3dParams) -> Result<(), ErrorInfo> {
        let pair = |v: Option<[f64; 2]>, what: &str| match v {
            Some(v) if v.iter().all(|c| c.is_finite()) => Ok(Some(v)),
            Some(_) => Err(refused(&format!("`{what}` must be two numbers."))),
            None => Ok(None),
        };
        let (stick, gaze, mouse) = (pair(q.walk, "walk")?, pair(q.look, "look")?, pair(q.mouse, "mouse")?);
        if !self.walking {
            return Ok(());
        }
        let whole = |v: [f64; 2]| v.map(|c| c.clamp(-1.0, 1.0));
        self.walk.stick = stick.map_or(self.walk.stick, whole);
        self.walk.gaze = gaze.map_or(self.walk.gaze, whole);
        if let Some([x, y]) = mouse.map(|m| m.map(|c| c.clamp(-2000.0, 2000.0) * 0.0023 * self.movement.look)) {
            self.look_around(x, -y);
        }
        Ok(())
    }

    /// The wheel makes one faster or slower.
    pub(crate) fn change_pace(&mut self, factor: f64) {
        let pace = self.walk.pace * factor;
        if pace.is_finite() {
            self.walk.pace = pace.clamp(p::PACE_3D.0.max(0.4), p::PACE_3D.1);
        }
    }

    pub(crate) fn walk_info(&self) -> Option<p::Walk3dInfo> {
        let (w, i) = (&self.walk, self.storey());
        self.walking.then(|| p::Walk3dInfo {
            fly: w.fly,
            pace: (w.pace * 1000.0).round() / 1000.0,
            eyes: w.eyes,
            going: w.trip.is_some(),
            storey: w.storeys.get(i).map(|s| s.0.clone()).unwrap_or_default(),
            above: i + 1 < w.storeys.len(),
            below: i > 0,
        })
    }
}
