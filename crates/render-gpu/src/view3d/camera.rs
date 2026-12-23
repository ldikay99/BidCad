//! The 3D camera: pure maths, no GPU. Metres, +Z up.
//!
//! The camera keeps a target, a distance and two angles, so the view never rolls. `azimuth` is
//! the compass heading of the view direction (0 looks along +Y, growing clockwise seen from
//! above); `elevation` is how far the camera looks down (+90° is the plan). A parallel view keeps
//! the size it has at the target, so switching between perspective and parallel does not jump.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use bidcad_engine::geom::{Mat4, Vec3};
use bidcad_scene::SceneCamera;

use crate::view::Canvas;

/// Closest and farthest distance to the target, metres.
pub const DISTANCE_RANGE: (f64, f64) = (0.02, 1e7);
/// Height of the eyes of a person walking, metres.
pub const EYE_HEIGHT: f64 = 1.6;
/// Walking speed, metres per second.
pub const WALK_SPEED: f64 = 1.8;
const FOV_RANGE: (f64, f64) = (0.02, 2.8);
/// The closest near plane, metres.
const MIN_NEAR: f64 = 0.04;

/// The standard views. `Front` looks along +Y; the isometric ones are named after the corner the
/// viewer stands at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardView {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    IsoSouthWest,
    IsoSouthEast,
    IsoNorthEast,
    IsoNorthWest,
}

impl StandardView {
    /// Azimuth and elevation, radians.
    pub fn angles(self) -> (f64, f64) {
        // The elevation that shows the three axes equally long.
        let iso = (1.0 / 2f64.sqrt()).atan();
        let q = PI / 4.0;
        match self {
            StandardView::Top => (0.0, FRAC_PI_2),
            StandardView::Bottom => (0.0, -FRAC_PI_2),
            StandardView::Front => (0.0, 0.0),
            StandardView::Back => (PI, 0.0),
            StandardView::Left => (FRAC_PI_2, 0.0),
            StandardView::Right => (-FRAC_PI_2, 0.0),
            StandardView::IsoSouthWest => (q, iso),
            StandardView::IsoSouthEast => (-q, iso),
            StandardView::IsoNorthEast => (-3.0 * q, iso),
            StandardView::IsoNorthWest => (3.0 * q, iso),
        }
    }
}

/// Where the camera is and how it looks: everything a saved view needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose3d {
    pub target: Vec3,
    pub distance: f64,
    pub azimuth: f64,
    pub elevation: f64,
    /// Field of view across the larger side of the canvas, radians.
    pub fov: f64,
    pub parallel: bool,
}

impl Default for Pose3d {
    fn default() -> Self {
        let (azimuth, elevation) = StandardView::IsoSouthWest.angles();
        Pose3d { target: Vec3::ZERO, distance: 20.0, azimuth, elevation, fov: 0.9, parallel: false }
    }
}

/// The camera's axes in the scene (unit vectors). The view cube shows the scene axes turned by
/// this: its CSS matrix has these vectors as rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basis {
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
}

impl Basis {
    fn of(azimuth: f64, elevation: f64) -> Basis {
        let ((sa, ca), (se, ce)) = (azimuth.sin_cos(), elevation.sin_cos());
        let right = Vec3::new(ca, -sa, 0.0);
        let forward = Vec3::new(sa * ce, ca * ce, -se);
        Basis { right, up: right.cross(forward), forward }
    }
    /// A scene vector in camera axes (right, up, forward).
    pub fn to_camera(&self, v: Vec3) -> Vec3 {
        Vec3::new(v.dot(self.right), v.dot(self.up), v.dot(self.forward))
    }
    pub fn to_scene(&self, v: Vec3) -> Vec3 {
        self.right * v.x + self.up * v.y + self.forward * v.z
    }
}

/// A half-line in the scene; `dir` has unit length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

/// What moves a walking camera: each value -1..=1 (forward, right, up) or radians (turn, look up).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WalkInput {
    pub forward: f64,
    pub right: f64,
    pub up: f64,
    pub turn: f64,
    pub look: f64,
    /// Multiplies the walking speed (0 counts as 1).
    pub speed: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Move {
    from: Pose3d,
    to: Pose3d,
    start: f64,
    duration: f64,
}

/// The camera controller.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera3d {
    pose: Pose3d,
    canvas: Canvas,
    /// The camera walks: its eye stays at eye height and the target is just ahead.
    pub walking: bool,
    going: Option<Move>,
    /// How far the picture leans, radians: only a camera of an animation does, until somebody moves the view.
    roll: f64,
}

impl Default for Camera3d {
    fn default() -> Self {
        Camera3d { pose: Pose3d::default(), canvas: Canvas::new(1.0, 1.0, 1.0), walking: false, going: None, roll: 0.0 }
    }
}

fn wrap(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r > PI { r - TAU } else { r }
}

/// The eight corners of a box.
pub fn corners(lo: Vec3, hi: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|i| {
        let pick = |bit: usize, a: f64, b: f64| if i & bit == 0 { a } else { b };
        Vec3::new(pick(1, lo.x, hi.x), pick(2, lo.y, hi.y), pick(4, lo.z, hi.z))
    })
}

impl Camera3d {
    pub fn new(pose: Pose3d) -> Camera3d {
        let mut c = Camera3d::default();
        c.set_pose(pose);
        c
    }

    pub fn pose(&self) -> Pose3d {
        self.pose
    }

    /// Jump to `pose` (ends a running transition). Values out of range are clamped, a pose that is
    /// not finite is ignored.
    pub fn set_pose(&mut self, pose: Pose3d) {
        self.going = None;
        self.put(pose);
    }

    /// Lean the picture to the right by an angle; it ends with the next pose.
    pub fn lean(&mut self, roll: f64) {
        self.roll = if roll.is_finite() { wrap(roll) } else { 0.0 };
    }
    pub fn roll(&self) -> f64 {
        self.roll
    }

    fn put(&mut self, p: Pose3d) {
        self.roll = 0.0;
        if !(p.target.is_finite() && p.distance.is_finite() && p.azimuth.is_finite() && p.elevation.is_finite() && p.fov.is_finite()) {
            return;
        }
        self.pose = Pose3d {
            distance: p.distance.clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1),
            azimuth: wrap(p.azimuth),
            elevation: p.elevation.clamp(-FRAC_PI_2, FRAC_PI_2),
            fov: p.fov.clamp(FOV_RANGE.0, FOV_RANGE.1),
            ..p
        };
    }

    pub fn resize(&mut self, canvas: Canvas) {
        self.canvas = canvas;
    }

    pub fn canvas(&self) -> Canvas {
        self.canvas
    }

    fn size(&self) -> (f64, f64) {
        (self.canvas.css_width.max(1.0), self.canvas.css_height.max(1.0))
    }

    pub fn basis(&self) -> Basis {
        let b = self.level();
        if self.roll == 0.0 {
            return b;
        }
        let (s, c) = self.roll.sin_cos();
        Basis { right: b.right * c - b.up * s, up: b.up * c + b.right * s, forward: b.forward }
    }

    fn level(&self) -> Basis {
        Basis::of(self.pose.azimuth, self.pose.elevation)
    }

    pub fn eye(&self) -> Vec3 {
        self.pose.target - self.basis().forward * self.pose.distance
    }

    /// Tangents of half the horizontal and vertical field of view.
    pub fn half_tangents(&self) -> (f64, f64) {
        let (w, h) = self.size();
        let t = (self.pose.fov / 2.0).tan();
        if w >= h { (t, t * h / w) } else { (t * w / h, t) }
    }

    /// Metres per CSS pixel at `depth` metres in front of the eye.
    pub fn pixel_size(&self, depth: f64) -> f64 {
        let d = if self.pose.parallel { self.pose.distance } else { depth.max(1e-6) };
        2.0 * self.half_tangents().1 * d / self.size().1
    }

    /// Distance of `p` in front of the eye, along the view direction.
    pub fn depth(&self, p: Vec3) -> f64 {
        (p - self.eye()).dot(self.basis().forward)
    }

    /// Where `p` shows, in CSS pixels from the top left, with its depth. `None` behind the eye of
    /// a perspective view.
    pub fn project(&self, p: Vec3) -> Option<([f64; 2], f64)> {
        let c = self.basis().to_camera(p - self.eye());
        if !self.pose.parallel && c.z < 1e-6 {
            return None;
        }
        let s = 1.0 / self.pixel_size(c.z);
        let (w, h) = self.size();
        Some(([w / 2.0 + c.x * s, h / 2.0 - c.y * s], c.z))
    }

    /// The ray through a CSS pixel. A parallel view starts it `back` metres behind the eye plane.
    pub fn ray_from(&self, px: [f64; 2], back: f64) -> Ray {
        let (b, (w, h)) = (self.basis(), self.size());
        let (x, y) = (px[0] - w / 2.0, h / 2.0 - px[1]);
        let s = self.pixel_size(1.0);
        if self.pose.parallel {
            Ray { origin: self.eye() + b.right * (x * s) + b.up * (y * s) - b.forward * back, dir: b.forward }
        } else {
            Ray { origin: self.eye(), dir: (b.forward + b.right * (x * s) + b.up * (y * s)).normalized() }
        }
    }

    /// The point under `px` in the plane of `at` facing the camera (the target without `at`).
    pub fn point_at(&self, px: [f64; 2], at: Option<Vec3>) -> Vec3 {
        let r = self.ray_from(px, 0.0);
        let f = self.basis().forward;
        let d = self.depth(at.unwrap_or(self.pose.target));
        r.origin + r.dir * (d / r.dir.dot(f).max(1e-9))
    }

    /// Turn the camera around `pivot` (the target without one), which keeps its place on screen.
    /// `right` and `up` are how far the camera travels, radians.
    pub fn orbit(&mut self, right: f64, up: f64, pivot: Option<Vec3>) {
        let old = self.level();
        let pivot = pivot.unwrap_or(self.pose.target);
        let held = old.to_camera(self.pose.target - pivot);
        let mut p = self.pose;
        p.azimuth -= right;
        p.elevation = (p.elevation + up).clamp(-FRAC_PI_2, FRAC_PI_2);
        p.target = pivot + Basis::of(p.azimuth, p.elevation).to_scene(held);
        self.set_pose(p);
    }

    /// Turn the head: the eye stays, the view direction moves right and up by radians.
    pub fn look(&mut self, right: f64, up: f64) {
        let eye = self.eye();
        let mut p = self.pose;
        p.azimuth += right;
        p.elevation = (p.elevation - up).clamp(-FRAC_PI_2, FRAC_PI_2);
        p.target = eye + Basis::of(p.azimuth, p.elevation).forward * p.distance;
        self.set_pose(p);
    }

    /// Slide the view by `dx`, `dy` CSS pixels so that the point `at` (the target without one)
    /// follows the cursor.
    pub fn pan(&mut self, dx: f64, dy: f64, at: Option<Vec3>) {
        let s = self.pixel_size(self.depth(at.unwrap_or(self.pose.target)));
        let b = self.basis();
        let mut p = self.pose;
        p.target = p.target - b.right * (dx * s) + b.up * (dy * s);
        self.set_pose(p);
    }

    /// Bring everything `factor` times closer to the point `at` under cursor `px` (the point
    /// at the target's depth without one); it keeps its place on screen.
    pub fn zoom(&mut self, factor: f64, px: [f64; 2], at: Option<Vec3>) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let at = at.unwrap_or_else(|| self.point_at(px, None));
        let mut p = self.pose;
        let d = (p.distance / factor).clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1);
        p.target = at + (p.target - at) * (d / p.distance);
        p.distance = d;
        self.set_pose(p);
    }

    /// [`Camera3d::zoom`] to a point of the model. It never comes closer to it than `closest`
    /// metres, so nobody goes through what they point at, and it always comes there however far
    /// the last target was: the target moves to the depth of `at`, which changes nothing on
    /// screen.
    pub fn approach(&mut self, factor: f64, px: [f64; 2], at: Vec3, closest: f64) {
        if !(factor.is_finite() && factor > 0.0 && at.is_finite()) {
            return;
        }
        let (eye, depth) = (self.eye(), self.depth(at));
        if !self.pose.parallel && depth > DISTANCE_RANGE.0 {
            self.set_pose(Pose3d { target: eye + self.basis().forward * depth, distance: depth, ..self.pose });
        }
        let d = if self.pose.parallel { self.pose.distance } else { (at - eye).len() };
        let factor = if factor > 1.0 { factor.min((d / closest.max(DISTANCE_RANGE.0)).max(1.0)) } else { factor };
        self.zoom(factor, px, Some(at));
    }

    /// Move the eye and the target `metres` along the view direction (through things).
    pub fn dolly(&mut self, metres: f64) {
        let mut p = self.pose;
        p.target = p.target + self.basis().forward * metres;
        self.set_pose(p);
    }

    pub fn set_parallel(&mut self, parallel: bool) {
        self.pose.parallel = parallel;
    }

    pub fn set_fov(&mut self, fov: f64) {
        self.set_pose(Pose3d { fov, ..self.pose });
    }

    /// Stand at `floor` (a point on a floor) looking level in the current direction.
    pub fn stand(&mut self, floor: Vec3) {
        let mut p = self.pose;
        (p.elevation, p.distance, p.parallel) = (0.0, 2.0, false);
        p.target = floor + Vec3::Z * EYE_HEIGHT + Basis::of(p.azimuth, 0.0).forward * p.distance;
        self.walking = true;
        self.set_pose(p);
    }

    /// Walk for `dt` seconds. Forward stays level wherever the camera looks. With `floor` (the
    /// height of the floor below) the eye settles at eye height above it, so stairs work.
    pub fn walk(&mut self, input: WalkInput, dt: f64, floor: Option<f64>) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        if input.turn != 0.0 || input.look != 0.0 {
            self.look(input.turn * dt, input.look * dt);
        }
        let b = self.basis();
        let ahead = Vec3::Z.cross(b.right);
        let mut v = ahead * input.forward + b.right * input.right;
        let l = v.len();
        if l > 1.0 {
            v = v * (1.0 / l);
        }
        let speed = WALK_SPEED * if input.speed > 0.0 { input.speed } else { 1.0 };
        let mut step = (v + Vec3::Z * input.up) * (speed * dt);
        if let Some(z) = floor
            && input.up == 0.0
        {
            // Close the height difference quickly but smoothly.
            step.z += (z + EYE_HEIGHT - self.eye().z) * (1.0 - (-10.0 * dt).exp());
        }
        let mut p = self.pose;
        p.target = p.target + step;
        self.set_pose(p);
    }

    /// The pose looking in direction (`azimuth`, `elevation`) that shows the whole box with
    /// `margin` (a share of the canvas, 0..0.9) left free around it.
    pub fn fitted(&self, lo: Vec3, hi: Vec3, margin: f64, azimuth: f64, elevation: f64) -> Pose3d {
        self.fitted_to(&corners(lo, hi), margin, azimuth, elevation)
    }

    /// The same for some points: closer than their box where they do not fill it.
    pub fn fitted_to(&self, points: &[Vec3], margin: f64, azimuth: f64, elevation: f64) -> Pose3d {
        let Some(first) = points.first().filter(|_| points.iter().all(|p| p.is_finite())) else { return self.pose };
        let b = Basis::of(azimuth, elevation);
        let (lo, hi) = points.iter().fold((*first, *first), |(lo, hi), v| {
            (Vec3::new(lo.x.min(v.x), lo.y.min(v.y), lo.z.min(v.z)), Vec3::new(hi.x.max(v.x), hi.y.max(v.y), hi.z.max(v.z)))
        });
        let mid = (lo + hi) * 0.5;
        let free = 1.0 - if margin.is_finite() { margin.clamp(0.0, 0.9) } else { 0.05 };
        let (tx, ty) = self.half_tangents();
        let (tx, ty) = (tx * free, ty * free);
        let c: Vec<Vec3> = points.iter().map(|p| b.to_camera(*p - mid)).collect();
        let most = |f: &dyn Fn(&Vec3) -> f64| c.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
        let (at, distance) = if self.pose.parallel {
            let (x0, x1, y0, y1) = (-most(&|p| -p.x), most(&|p| p.x), -most(&|p| -p.y), most(&|p| p.y));
            (Vec3::new((x0 + x1) / 2.0, (y0 + y1) / 2.0, 0.0), ((x1 - x0) / (2.0 * tx)).max((y1 - y0) / (2.0 * ty)))
        } else {
            // The eye (x, y, z) in camera axes such that every corner is inside the four planes:
            // x - tx z >= a, -x - tx z >= b, and the same for y.
            let axis = |v: &dyn Fn(&Vec3) -> f64, t: f64| {
                let (a, b) = (most(&|p| v(p) - t * p.z), most(&|p| -v(p) - t * p.z));
                ((a - b) / 2.0, -(a + b) / (2.0 * t))
            };
            let ((x, zx), (y, zy)) = (axis(&|p| p.x, tx), axis(&|p| p.y, ty));
            (Vec3::new(x, y, 0.0), -zx.min(zy))
        };
        let distance = distance.clamp(0.1, DISTANCE_RANGE.1);
        Pose3d { target: mid + b.to_scene(at), distance, azimuth, elevation, ..self.pose }
    }

    /// Show the whole box, looking in the current direction.
    pub fn fit(&mut self, lo: Vec3, hi: Vec3, margin: f64) {
        self.set_pose(self.fitted(lo, hi, margin, self.pose.azimuth, self.pose.elevation));
    }

    /// Go to `to` in `seconds`, starting at `now` (seconds of any clock; [`Camera3d::tick`]
    /// moves it on).
    pub fn go(&mut self, to: Pose3d, now: f64, seconds: f64) {
        if !(seconds > 0.0 && seconds.is_finite() && now.is_finite()) {
            return self.set_pose(to);
        }
        let from = self.pose;
        self.set_pose(to);
        let to = self.pose;
        self.pose = Pose3d { parallel: from.parallel && to.parallel, ..from };
        self.going = Some(Move { from, to, start: now, duration: seconds });
    }

    /// Move a transition on to time `now`. True while it runs (draw another frame).
    pub fn tick(&mut self, now: f64) -> bool {
        let Some(m) = self.going else { return false };
        let t = ((now - m.start) / m.duration).clamp(0.0, 1.0);
        if t >= 1.0 || t.is_nan() {
            self.set_pose(m.to);
            return false;
        }
        let k = t * t * (3.0 - 2.0 * t);
        let mix = |a: f64, b: f64| a + (b - a) * k;
        let distance = m.from.distance * (m.to.distance / m.from.distance).powf(k);
        self.put(Pose3d {
            target: m.from.target + (m.to.target - m.from.target) * k,
            distance,
            azimuth: m.from.azimuth + wrap(m.to.azimuth - m.from.azimuth) * k,
            elevation: mix(m.from.elevation, m.to.elevation),
            fov: mix(m.from.fov, m.to.fov),
            parallel: self.pose.parallel,
        });
        true
    }

    pub fn moving(&self) -> bool {
        self.going.is_some()
    }

    /// The pose it is on its way to, or has.
    pub fn goal(&self) -> Pose3d {
        self.going.as_ref().map_or(self.pose, |m| m.to)
    }

    /// The pose of a camera of the drawing; `distance` is how far ahead its target is put. `None`
    /// when its transform is degenerate. A rolled camera is shown level.
    pub fn from_scene(&self, c: &SceneCamera, distance: f64) -> Option<Pose3d> {
        let m = &c.transform.m;
        let col = |i: usize| Vec3::new(*m[0].get(i).unwrap_or(&0.0), *m[1].get(i).unwrap_or(&0.0), *m[2].get(i).unwrap_or(&0.0));
        let (forward, up, eye) = (-col(2).normalized(), col(1).normalized(), col(3));
        if !(eye.is_finite() && forward.is_finite() && forward.len() > 0.5) {
            return None;
        }
        let elevation = (-forward.z).clamp(-1.0, 1.0).asin();
        // Looking straight down or up, the heading is where the top of the picture points.
        let azimuth = if forward.x.hypot(forward.y) > 1e-6 {
            forward.x.atan2(forward.y)
        } else {
            let s = -forward.z.signum();
            (up.x * s).atan2(up.y * s)
        };
        let (w, h) = self.size();
        // Tangent of half the view across the larger side from the horizontal one.
        let (wide, parallel) = ((h / w).max(1.0), c.ortho > 0.0);
        let fov = 2.0 * ((c.fov.clamp(FOV_RANGE.0, FOV_RANGE.1) / 2.0).tan() * wide).atan();
        let distance = if parallel { c.ortho * wide / (2.0 * (fov / 2.0).tan()) } else { distance };
        let distance = if distance.is_finite() { distance.clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1) } else { 5.0 };
        let target = eye + Basis::of(azimuth, elevation).forward * distance;
        Some(Pose3d { target, distance, azimuth, elevation, fov, parallel })
    }

    /// This view as a camera of the drawing: its transform (looking along local -Z, +Y up), its
    /// horizontal field of view and its parallel width in metres (0 for perspective).
    pub fn to_scene(&self) -> (Mat4, f64, f64) {
        let (b, e) = (self.basis(), self.eye());
        let row = |f: &dyn Fn(Vec3) -> f64| [f(b.right), f(b.up), -f(b.forward), f(e)];
        let m = [row(&|v| v.x), row(&|v| v.y), row(&|v| v.z), [0.0, 0.0, 0.0, 1.0]];
        let tx = self.half_tangents().0;
        (Mat4 { m }, 2.0 * tx.atan(), if self.pose.parallel { 2.0 * tx * self.pose.distance } else { 0.0 })
    }

    /// Near and far depth for a scene with these bounds. The near plane is as far away as the
    /// scene allows, which is what keeps distant surfaces apart in the depth buffer. A
    /// parallel view may have a negative near depth (things behind the eye plane still show).
    pub fn clip_range(&self, lo: Vec3, hi: Vec3) -> (f64, f64) {
        let depths = corners(lo, hi).map(|p| self.depth(p));
        let (d0, d1) = depths.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &d| (a.min(d), b.max(d)));
        if !(d0.is_finite() && d1.is_finite()) {
            return if self.pose.parallel { (-1e3, 1e3) } else { (MIN_NEAR, 1e3) };
        }
        let pad = (d1 - d0) * 0.02 + 0.1;
        if self.pose.parallel {
            return (d0 - pad, d1 + pad);
        }
        // How far the box is from the eye, whatever the direction, seen at the corner of the view.
        let e = self.eye();
        let gap = |v: f64, a: f64, b: f64| (a - v).max(v - b).max(0.0);
        let away = Vec3::new(gap(e.x, lo.x, hi.x), gap(e.y, lo.y, hi.y), gap(e.z, lo.z, hi.z)).len();
        let near = self.nearest(away);
        (near, (d1 + pad).max(near * 2.0))
    }

    /// Near depth for the ground at a level: it goes on under the eye, closer than a scene seen from
    /// far away.
    pub fn ground_near(&self, level: f64) -> f64 {
        self.nearest((self.eye().z - level).abs())
    }

    /// The least depth of what is `away` metres from the eye or farther, up to the corners of the view.
    pub(super) fn nearest(&self, away: f64) -> f64 {
        let (tx, ty) = self.half_tangents();
        (away * 0.9 / (1.0 + tx * tx + ty * ty).sqrt()).max(MIN_NEAR)
    }
}
