//! What somebody who walks points at: a place on the floor, a door to go through, a stair to
//! climb, or a thing to stand in front of.

use bidcad_engine::doc::{Category3d, EntityKind, Shape3d};
use bidcad_engine::geom::{Vec2, Vec3};
use bidcad_render_gpu::view3d::{Hit, Over3d, Ray, View3d};

use crate::view3d::Host3d;

/// Radius of the ring on the floor, metres.
const RING: f64 = 0.24;
/// How near to a floor clicked one has to be able to stand, metres.
const BESIDE: f64 = 0.55;
/// How near to the line of sight one stands in front of a thing, metres, and the steps along it.
const IN_FRONT: f64 = 0.45;
const NEARER: f64 = 0.25;
/// To what is farther off one goes only a part of the way, metres.
const FAR: f64 = 80.0;

/// Where a click leads.
pub(crate) struct Aim3d {
    /// The middle of the ring.
    ring: Vec3,
    /// An arrow from there.
    arrow: Option<Vec3>,
    goal: Goal,
    /// What was pointed at, when one goes all the way there.
    asked: Option<Vec3>,
}

enum Goal {
    Place(Vec3),
    /// The other end of a stair: a part of the plan, and between which heights.
    Stair((Vec2, Vec2), (f64, f64)),
}

/// Parts of the building: a click on them leads to the floor there, and one does not look at them
/// as a whole.
fn shell(c: Category3d) -> bool {
    use Category3d as C;
    matches!(c, C::Wall | C::Window | C::Floor | C::Ceiling | C::Roof | C::Structure | C::Foundation | C::Site | C::Railing | C::Door)
}

impl Host3d {
    /// Where a click leads somebody on foot: every one leads somewhere, to a wall or a
    /// thing as near as one gets to it. `None` for the sky, or when it is not known yet.
    fn aim_walk(&self, r: Ray) -> Option<Aim3d> {
        let (f, feet) = (self.walk.floors.as_ref()?, self.feet()?);
        let from = Some(feet);
        let place = |p: Vec3, reach: f64| f.near(p, reach, from);
        let to = |at: Vec3, asked: Vec3| Aim3d { ring: at, arrow: None, goal: Goal::Place(at), asked: Some(asked) };
        let Some(hit) = self.view.pick_ray(r) else {
            // The ground goes on where nothing is drawn.
            let t = (feet.z - r.origin.z) / r.dir.z;
            let at = (r.dir.z < -1e-3 && t < FAR).then(|| r.origin + r.dir * t)?;
            return place(at, BESIDE).or_else(|| self.in_front(at)).map(|p| to(p, at));
        };
        if hit.distance > FAR {
            return self.in_front(hit.point).map(|p| Aim3d { asked: None, ..to(p, p) });
        }
        let what = self.view.scene().nodes.get(hit.node).map(|n| n.category)?;
        if what == Category3d::Stair
            && let Some(a) = self.stair(&hit, feet)
        {
            return Some(a);
        }
        if let Some(d) = self.hands.door_at(hit.handle, hit.point) {
            let across = d.along.perp();
            let away = if (feet.xy() - d.at.xy()).dot(across) > 0.0 { -across } else { across };
            let beyond = d.at + (away * (d.thickness / 2.0 + 0.8)).to3(0.0);
            if let Some(at) = place(beyond, 0.7) {
                return Some(Aim3d { ring: d.at, arrow: Some(away.to3(0.0)), ..to(at, hit.point) });
            }
        }
        // A rug is floor, the seat of a chair is not.
        if hit.normal.z > 0.7
            && let Some(at) = place(hit.point, BESIDE).filter(|p| shell(what) || (p.z - hit.point.z).abs() < 0.2)
        {
            return Some(to(at, hit.point));
        }
        // The floor before a wall, or under a ceiling.
        let before = hit.point + hit.normal * 0.45;
        let there = shell(what).then(|| f.under(before, 6.0)).flatten().and_then(|p| place(p, 0.9));
        there.or_else(|| self.in_front(hit.point)).map(|p| to(p, hit.point))
    }

    /// The place nearest to `at` on the line from there to whoever walks, where they can walk to
    /// as far as that is known.
    fn in_front(&self, at: Vec3) -> Option<Vec3> {
        let (f, feet) = (self.walk.floors.as_ref()?, self.feet()?);
        let back = feet.xy() - at.xy();
        let n = (back.len() / NEARER).ceil().clamp(1.0, FAR / NEARER) as usize;
        (0..=n).find_map(|i| f.near((at.xy() + back * (i as f64 / n as f64)).to3(feet.z), IN_FRONT, Some(feet)))
    }

    /// The other end of the stair hit.
    fn stair(&self, hit: &Hit, feet: Vec3) -> Option<Aim3d> {
        let (lo, hi) = self.view.bounds_of(&[hit.handle])?;
        let (low, high) = match self.document()?.entity(hit.handle).map(|e| &e.kind) {
            Some(EntityKind::Model3d(m)) => match &m.shape {
                Shape3d::Stair { height, .. } => {
                    let foot = m.placement.apply(Vec3::ZERO).z * self.metres;
                    (foot, foot + height * self.metres)
                }
                _ => (lo.z, hi.z),
            },
            _ => (lo.z, hi.z),
        };
        let up = feet.z < (low + high) * 0.5;
        let r = Vec2::new(1.3, 1.3);
        let heights = if up { (high - 0.12, high + 0.4) } else { (low - 0.4, low + 0.12) };
        let arrow = Vec3::Z * if up { 1.0 } else { -1.0 };
        Some(Aim3d { ring: hit.point, arrow: Some(arrow), goal: Goal::Stair((lo.xy() - r, hi.xy() + r), heights), asked: Some(hit.point) })
    }

    /// Go where a click leads. False when it leads nowhere.
    pub(crate) fn walk_to(&mut self, r: Ray) -> bool {
        let Some(mut aim) = self.aim_walk(r) else { return false };
        let (Some(f), Some(feet)) = (&self.walk.floors, self.feet()) else { return false };
        let mut way = match aim.goal {
            Goal::Place(at) => f.way(feet, at),
            Goal::Stair(area, (lo, hi)) => f.climb(feet, area, |z| (lo..=hi).contains(&z)),
        };
        // No way up or down: to the foot of it.
        if way.is_none()
            && let Some(at) = self.in_front(aim.ring)
        {
            aim = Aim3d { ring: at, arrow: None, goal: Goal::Place(at), asked: aim.asked };
            way = f.way(feet, at);
        }
        let unseen = aim.asked.is_some_and(|p| !f.knows(p));
        let goes = self.walk_way(way, None);
        if goes {
            self.walk.beyond = unseen.then_some(r);
            let mut over = Over3d::default();
            mark(&aim, &mut over);
            self.view.set_over(over);
        }
        goes
    }

    /// Stand in front of the thing at a pixel, far enough to see it. False when that is not possible.
    pub(crate) fn walk_before(&mut self, px: [f64; 2]) -> bool {
        let Some(hit) = self.view.pick(px) else { return false };
        let (Some(f), Some(feet)) = (&self.walk.floors, self.feet()) else { return false };
        let (Some(what), Some((lo, hi))) = (self.view.scene().nodes.get(hit.node).map(|n| n.category), self.view.bounds_of(&[hit.handle])) else {
            return false;
        };
        let large = shell(what);
        if what == Category3d::Stair || (large && hit.normal.z > 0.7) {
            return false;
        }
        let middle = if large { hit.point } else { (lo + hi) * 0.5 };
        let half = (hi - lo) * 0.5;
        let (tx, ty) = self.view.camera().half_tangents();
        let wide = half.x.hypot(half.y);
        let away = if large { 2.2 } else { ((wide / tx).max(half.z / ty) * 1.2 + wide * 0.6).clamp(0.9, 14.0) };
        let level = if large { feet.z } else { lo.z };
        let towards = feet - middle;
        let front = if large && hit.normal.xy().len() > 0.3 { hit.normal.xy() } else { towards.xy() };
        let front = if front.len() > 1e-6 { front.normalized() } else { Vec2::new(0.0, -1.0) };
        let mut found = None;
        'all: for near in [1.0, 0.75, 0.55] {
            for i in 0..16 {
                // To the front first, then more and more to the sides.
                let a = f64::from((i + 1) / 2) * std::f64::consts::PI / 8.0 * if i % 2 == 0 { 1.0 } else { -1.0 };
                let dir = Vec2::new(front.x * a.cos() - front.y * a.sin(), front.x * a.sin() + front.y * a.cos());
                let p = (middle.xy() + dir * (away * near)).to3(level);
                let Some(at) = f.under(p + Vec3::Z * 0.3, 3.5).and_then(|p| f.near(p, 0.4, Some(feet))) else { continue };
                let eye = at + Vec3::Z * self.walk.eyes;
                let look = middle - eye;
                let sees =
                    self.view.pick_ray(Ray { origin: eye, dir: look.normalized() }).is_none_or(|h| h.handle == hit.handle || h.distance > look.len());
                if sees && let Some(way) = f.way(feet, at) {
                    found = Some((way, (look.x.atan2(look.y), (-look.z).atan2(look.xy().len()).clamp(-0.6, 0.7))));
                    break 'all;
                }
            }
        }
        let Some((way, look)) = found else { return false };
        self.walk_way(Some(way), Some(look))
    }

    /// Show where a click leads.
    pub(crate) fn mark_walk(&self, px: [f64; 2], over: &mut Over3d) {
        if let Some(a) = self.aim_walk(self.view.ray(px)) {
            mark(&a, over);
        }
    }

    /// The ring goes when one is there.
    pub(crate) fn clear_mark(&mut self) {
        let over = Over3d { lines: Vec::new(), fill: Vec::new(), ..self.view.over().clone() };
        self.view.set_over(over);
    }
}

fn mark(aim: &Aim3d, over: &mut Over3d) {
    let lift = Vec3::Z * 0.015;
    let (lines, fill) = View3d::ring(aim.ring + lift, RING);
    over.lines.extend(lines);
    over.fill.extend(fill);
    let Some(dir) = aim.arrow else { return };
    let side = if dir.z.abs() > 0.5 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::Z.cross(dir) };
    let (from, long) = (aim.ring + lift, if dir.z.abs() > 0.5 { 0.6 } else { 0.55 });
    let tip = from + dir * long * if dir.z < -0.5 { 0.0 } else { 1.0 };
    let tail = tip - dir * long;
    let head = |s: f64, across: Vec3| [tip, tip - dir * 0.18 + across * (0.14 * s)];
    over.lines.push([tail, tip]);
    over.lines.extend([head(1.0, side), head(-1.0, side)]);
    if dir.z.abs() > 0.5 {
        // Seen from any side.
        let other = Vec3::new(0.0, 1.0, 0.0);
        over.lines.extend([head(1.0, other), head(-1.0, other)]);
    }
}
