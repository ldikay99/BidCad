//! The handle over the plan, seen from straight above: two arrows, a square and one ring.

use bidcad_engine::Session;
use bidcad_engine::doc::Space;
use bidcad_engine::geom::{Vec2, Vec3};

use super::{Eye, Figure, Handle, Part, Px};
use crate::view3d::{Camera3d, Ray};

/// How high over the plan it is looked at from, metres.
const HIGH: f64 = 1e4;

/// Who looks at the plan, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatEye {
    pub center: Vec2,
    /// Metres in a pixel.
    pub pixel: f64,
    pub size: Px,
}

impl FlatEye {
    /// The plan as it is seen now; `metres` are in a drawing unit. Sheets have none.
    pub fn of(s: &Session, metres: f64) -> Option<FlatEye> {
        if s.layout_space() != Space::Model {
            return None;
        }
        let (view, (w, h)) = (s.state().ok()?.view(), s.viewport_px);
        let e = FlatEye { center: view.center * metres, pixel: s.pixel_size() * metres, size: [w, h] };
        (e.center.is_finite() && e.pixel.is_finite() && e.pixel > 0.0).then_some(e)
    }
}

impl Eye for FlatEye {
    fn show(&self, p: Vec3) -> Option<Px> {
        let q = [self.size[0] / 2.0 + (p.x - self.center.x) / self.pixel, self.size[1] / 2.0 - (p.y - self.center.y) / self.pixel];
        q.iter().all(|v| v.is_finite()).then_some(q)
    }
    fn ray(&self, px: Px) -> Ray {
        let (x, y) = ((px[0] - self.size[0] / 2.0) * self.pixel, (self.size[1] / 2.0 - px[1]) * self.pixel);
        Ray { origin: Vec3::new(self.center.x + x, self.center.y + y, HIGH), dir: -Vec3::Z }
    }
    fn pixel(&self, _: Vec3) -> f64 {
        self.pixel
    }
    fn towards(&self, _: Vec3) -> Vec3 {
        Vec3::Z
    }
    fn vanish(&self, _: Vec3) -> Option<Px> {
        None
    }
    fn canvas(&self) -> Px {
        self.size
    }
}

/// Who looks: the camera of the 3D view, or at the plan.
#[derive(Clone, Copy, Debug)]
pub enum Sight<'a> {
    Space(&'a Camera3d),
    Flat(FlatEye),
}

impl Eye for Sight<'_> {
    fn show(&self, p: Vec3) -> Option<Px> {
        match self {
            Sight::Space(c) => c.show(p),
            Sight::Flat(e) => e.show(p),
        }
    }
    fn ray(&self, px: Px) -> Ray {
        match self {
            Sight::Space(c) => Eye::ray(*c, px),
            Sight::Flat(e) => e.ray(px),
        }
    }
    fn pixel(&self, p: Vec3) -> f64 {
        match self {
            Sight::Space(c) => c.pixel(p),
            Sight::Flat(e) => e.pixel(p),
        }
    }
    fn towards(&self, p: Vec3) -> Vec3 {
        match self {
            Sight::Space(c) => c.towards(p),
            Sight::Flat(e) => e.towards(p),
        }
    }
    fn vanish(&self, dir: Vec3) -> Option<Px> {
        match self {
            Sight::Space(c) => c.vanish(dir),
            Sight::Flat(e) => e.vanish(dir),
        }
    }
    fn canvas(&self) -> Px {
        match self {
            Sight::Space(c) => Eye::canvas(*c),
            Sight::Flat(e) => e.canvas(),
        }
    }
    fn covered(&self) -> f64 {
        match self {
            Sight::Space(c) => c.covered(),
            Sight::Flat(e) => e.covered(),
        }
    }
}

/// What of the handle is over the plan: it is worked out for the view each time that is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    /// Metres in a drawing unit.
    pub metres: f64,
    /// With the part under the pointer.
    pub grips: Vec<(Handle, Option<Part>)>,
    /// The part in the hand, and from where and how far it turned.
    pub held: Option<(Handle, Part, Option<(f64, f64)>)>,
    /// The edges it came to.
    pub caught: Vec<[Vec3; 2]>,
}

impl Flat {
    pub(crate) fn figure(&self, s: &Session) -> Figure {
        let mut f = Figure::default();
        let Some(eye) = FlatEye::of(s, self.metres) else { return f };
        if let Some((h, part, turned)) = &self.held {
            f = Figure::held(h, &eye, *part, *turned);
        }
        for (h, lit) in &self.grips {
            f.join(Figure::of(h, &eye, *lit));
        }
        for [a, b] in &self.caught {
            if let (Some(a), Some(b)) = (eye.show(*a), eye.show(*b)) {
                f.catch(a, b);
            }
        }
        f
    }
}
