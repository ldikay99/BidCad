//! Fingerprints of definitions, to find what has been built before. A fingerprint only narrows
//! the search: whoever uses it compares the definitions as well.

use bidcad_doc::{Placed3d, Profile3d, Shape3d};
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};

#[derive(Clone, Copy)]
pub(crate) struct Hash(u64);

/// For maps whose keys are numbers of our own making, never text from outside.
pub(crate) type Fast = std::hash::BuildHasherDefault<Hash>;

impl Default for Hash {
    fn default() -> Hash {
        Hash::new()
    }
}

impl std::hash::Hasher for Hash {
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.n(u64::from(*b)));
    }
    #[inline]
    fn write_u32(&mut self, v: u32) {
        self.n(u64::from(v));
    }
    #[inline]
    fn write_usize(&mut self, v: usize) {
        self.n(v as u64);
    }
    fn finish(&self) -> u64 {
        // Maps look at the highest and the lowest bits.
        self.done().wrapping_mul(0xD6E8_FEB8_6659_FD93)
    }
}

impl Hash {
    pub fn new() -> Hash {
        Hash(0x51_7C_C1_B7_27_22_0A_95)
    }
    pub fn done(self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    pub fn n(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(23) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    pub fn f(&mut self, v: f64) {
        // Zero has two bit patterns but is one number.
        self.n((v + 0.0).to_bits());
    }
    pub fn fs(&mut self, v: impl IntoIterator<Item = f64>) {
        v.into_iter().for_each(|v| self.f(v));
    }
    pub fn text(&mut self, s: &str) {
        self.n(s.len() as u64);
        s.bytes().for_each(|b| self.n(u64::from(b)));
    }
    pub fn v2(&mut self, v: Vec2) {
        self.fs([v.x, v.y]);
    }
    pub fn v3(&mut self, v: Vec3) {
        self.fs([v.x, v.y, v.z]);
    }
    pub fn mat(&mut self, m: &Mat4) {
        self.fs(m.m.iter().flatten().copied());
    }
    fn vertices(&mut self, v: &[PolyVertex]) {
        self.n(v.len() as u64);
        for v in v {
            self.fs([v.p.x, v.p.y, v.bulge]);
        }
    }
    fn profile(&mut self, p: &Profile3d) {
        self.vertices(&p.outer);
        self.n(p.holes.len() as u64);
        p.holes.iter().for_each(|h| self.vertices(h));
    }
    fn points(&mut self, p: &[Vec3]) {
        self.n(p.len() as u64);
        p.iter().for_each(|p| self.v3(*p));
    }
    fn placed(&mut self, p: &Placed3d, depth: usize) {
        self.mat(&p.placement);
        self.shape_at(&p.shape, depth + 1);
    }

    pub fn shape(&mut self, s: &Shape3d) {
        self.shape_at(s, 0);
    }

    fn shape_at(&mut self, s: &Shape3d, depth: usize) {
        if depth > bidcad_doc::MAX_SHAPE_DEPTH {
            return;
        }
        let kind = |h: &mut Hash, k: u64, v: &[f64]| {
            h.n(k);
            h.fs(v.iter().copied());
        };
        match s {
            Shape3d::Box { size } => kind(self, 1, &[size.x, size.y, size.z]),
            Shape3d::Wedge { size } => kind(self, 2, &[size.x, size.y, size.z]),
            Shape3d::Cylinder { radius, top_radius, height } => kind(self, 3, &[*radius, *top_radius, *height]),
            Shape3d::Pyramid { sides, radius, top_radius, height } => kind(self, 4, &[f64::from(*sides), *radius, *top_radius, *height]),
            Shape3d::Sphere { radius } => kind(self, 5, &[*radius]),
            Shape3d::Torus { radius, tube } => kind(self, 6, &[*radius, *tube]),
            Shape3d::Extrude { profile, height, taper } => {
                kind(self, 7, &[*height, *taper]);
                self.profile(profile);
            }
            Shape3d::Revolve { profile, angle } => {
                kind(self, 8, &[*angle]);
                self.profile(profile);
            }
            Shape3d::Sweep { profile, path, closed, corner } => {
                kind(self, 9, &[f64::from(u8::from(*closed)), *corner]);
                self.profile(profile);
                self.points(path);
            }
            Shape3d::Loft { sections, ruled } => {
                kind(self, 10, &[f64::from(u8::from(*ruled))]);
                for s in sections {
                    self.mat(&s.placement);
                    self.vertices(&s.outline);
                }
            }
            Shape3d::Mesh { mesh } => {
                kind(self, 11, &[]);
                self.n(mesh.points.len() as u64);
                self.n(mesh.triangles.len() as u64);
                // A sample is enough to tell meshes apart; equality is checked afterwards.
                let step = mesh.points.len().div_ceil(64).max(1);
                for p in mesh.points.iter().step_by(step) {
                    self.fs(p.map(f64::from));
                }
            }
            Shape3d::Boolean { op, base, tools } => {
                kind(self, 12, &[f64::from(*op as u8)]);
                self.placed(base, depth);
                tools.iter().for_each(|t| self.placed(t, depth));
            }
            Shape3d::Wall { path, closed, thickness, height, side, openings } => {
                kind(self, 13, &[f64::from(u8::from(*closed)), *thickness, *height, f64::from(*side as u8)]);
                self.vertices(path);
                for o in openings {
                    let flags = u8::from(o.hinge_end) | u8::from(o.swing_right) << 1;
                    self.fs([f64::from(o.kind as u8), o.offset, o.width, o.height, o.sill, o.open, f64::from(o.panels), f64::from(flags)]);
                    self.fs(o.each.iter().copied());
                }
            }
            Shape3d::Slab { profile, thickness } => {
                kind(self, 14, &[*thickness]);
                self.profile(profile);
            }
            Shape3d::Roof { outline, kind: roof, angle, overhang, thickness, ridge } => {
                kind(self, 15, &[f64::from(*roof as u8), *angle, *overhang, *thickness, *ridge]);
                self.vertices(outline);
            }
            Shape3d::Stair { kind: stair, width, height, run, steps, railing } => {
                kind(self, 16, &[f64::from(*stair as u8), *width, *height, *run, f64::from(*steps), f64::from(u8::from(*railing))]);
            }
            Shape3d::Railing { path, height, glass } => {
                kind(self, 17, &[*height, f64::from(u8::from(*glass))]);
                self.points(path);
            }
            Shape3d::Run { path, size, corner } => {
                kind(self, 18, &[size.x, size.y, *corner]);
                self.points(path);
            }
            Shape3d::Component { id, params } => {
                kind(self, 19, &[]);
                self.text(id);
                for (n, v) in params {
                    self.text(n);
                    self.f(*v);
                }
            }
            Shape3d::Light { .. } => self.n(20),
            Shape3d::Camera { .. } => self.n(21),
            Shape3d::Tour { .. } => self.n(22),
            Shape3d::Building { rule: b } => {
                let form = (b.front as u8 | (b.ground as u8) << 2 | (b.bands as u8) << 4) | u8::from(b.plant) << 6 | u8::from(b.simple) << 7;
                kind(
                    self,
                    24,
                    &[
                        b.floor_height,
                        b.ground_height,
                        b.bay,
                        b.window_width,
                        b.window_height,
                        b.sill,
                        b.parapet,
                        b.lit,
                        b.seed,
                        b.awnings,
                        b.age,
                        f64::from(form),
                    ],
                );
                self.profile(&b.profile);
                self.n(b.tiers.len() as u64);
                for t in &b.tiers {
                    self.n(u64::from(t.floors) << 3 | t.front.map_or(0, |f| f as u64 + 1));
                    self.f(t.inset);
                    if let Some(o) = &t.outline {
                        self.vertices(o);
                    }
                }
                self.text(&b.names);
                b.blind.iter().for_each(|p| [p.x, p.y].iter().for_each(|v| self.f(*v)));
            }
            Shape3d::Text { text, font, bold, italic, height, depth, spacing, align, radius } => {
                let flags = u8::from(*bold) | u8::from(*italic) << 1 | (*align as u8) << 2;
                kind(self, 23, &[*height, *depth, *spacing, *radius, f64::from(flags)]);
                self.text(text);
                self.text(font);
            }
        }
    }
}
