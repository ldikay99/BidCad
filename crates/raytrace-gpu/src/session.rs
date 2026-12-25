//! A scene on the card and the pictures made of it: everything a driver of the card asks for.

use bidcad_doc::Track3d;
use bidcad_geom::{Mat4, Vec3};
use bidcad_raytrace::{Options, active_camera, exterior_camera, interior_camera, look_at, scene_from_bytes};
use bidcad_scene::pattern::det;
use bidcad_scene::tour::{Assembly, Opens, Stand, Tracks};
use bidcad_scene::{Scene, SceneCamera};

use crate::accel::Spot;
use crate::grade::{Grading, grade};
use crate::math::v3;
use crate::pack::{CELL_ROWS, COMMON_ROOM, Change, Limits, Pack, Part, SETTINGS, most_triangles};
use crate::view::Lens;

/// Most pixels along one side of a picture.
pub const MAX_SIDE: u32 = 16_384;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the scene could not be read: {0}")]
    Scene(#[from] bidcad_raytrace::Error),
    #[error("{0}")]
    Pack(#[from] crate::pack::Error),
    #[error("the image must be between 1 and {MAX_SIDE} pixels on each side")]
    Size,
    #[error("the tracks of the film could not be read: {0}")]
    Tracks(String),
    #[error("a camera takes fourteen numbers")]
    Pose,
}

pub struct Session {
    scene: Scene,
    pack: Pack,
    room: u64,
    film: Option<Film>,
}

/// What moves in the film a scene is for.
struct Film {
    tracks: Tracks,
    opens: Opens,
    /// The order in which it is built, where it is.
    built: Option<Assembly>,
    /// The nodes that may move, in order, and where they are at rest.
    rest: Vec<(u32, Mat4)>,
    /// Where they are on the card.
    spots: Vec<Spot>,
    /// The sun on the card, radians: height and direction.
    sun: [f64; 2],
}

/// What the card has to be told of another moment ([`Session::at`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment {
    pub changes: Vec<Change>,
    /// The sun is somewhere else: what was found of the light is of another scene.
    pub relit: bool,
}

/// The sun is taken to be where it was until it has moved this far, radians (a third of a degree).
const SUN_STEP: f64 = 0.006;

impl Session {
    /// For any card.
    pub fn new(scene: &[u8]) -> Result<Session, Error> {
        Session::for_room(scene, COMMON_ROOM)
    }

    /// For a card whose kernels may see `room` bytes of a buffer.
    pub fn for_room(scene: &[u8], room: u64) -> Result<Session, Error> {
        let scene = scene_from_bytes(scene)?;
        let pack = Pack::new(&scene, &Options::from_scene(&scene), most_triangles(room), None)?;
        Ok(Session { scene, pack, room, film: None })
    }

    /// For the film of a tour, in which doors and drawers open, the sun moves or the model is built: [`Session::at`] puts
    /// that in place while the scene stays on the card. `scene`: with all that can move in it, the lines of its plan
    /// too; `tracks`: those of the tour, as JSON. Nothing that moves is there before the first [`Session::at`].
    pub fn for_film(scene: &[u8], room: u64, tracks: &str) -> Result<Session, Error> {
        let mut scene = scene_from_bytes(scene)?;
        let tracks: Vec<Track3d> = serde_json::from_str(tracks).map_err(|e| Error::Tracks(e.to_string()))?;
        let tracks = Tracks::new(&tracks);
        let opens = Opens::new(&mut scene, &tracks);
        let built = tracks.builds().then(|| Assembly::new(&scene));
        let of = |n: usize| Some((u32::try_from(n).ok()?, scene.nodes.get(n)?.transform));
        let rest: Vec<(u32, Mat4)> = match &built {
            Some(a) => a.moving().filter_map(of).collect(),
            None => opens.nodes().into_iter().filter_map(of).collect(),
        };
        let loose: Vec<u32> = rest.iter().map(|r| r.0).collect();
        let pack = Pack::new(&scene, &Options::from_scene(&scene), most_triangles(room), Some(&loose))?;
        let sun = sun_of(&scene);
        Ok(Session { scene, pack, room, film: Some(Film { tracks, opens, built, rest, spots: Vec::new(), sun }) })
    }

    /// The film at a moment, seconds. `None`: it has to be packed anew for that. Nothing changes where the scene is
    /// not for a film.
    pub fn at(&mut self, time: f64) -> Option<Moment> {
        let Some(f) = &mut self.film else { return Some(Moment::default()) };
        let mut out = Moment::default();
        // The brightness of the picture is that of its camera.
        let light = f.tracks.at(time);
        let set = &mut self.scene.settings;
        let was = (set.sun_altitude, set.sun_azimuth);
        set.sun_altitude = light.sun_altitude.unwrap_or(set.sun_altitude);
        set.sun_azimuth = light.sun_azimuth.unwrap_or(set.sun_azimuth);
        let sun = sun_of(&self.scene);
        if sun.iter().zip(f.sun).any(|(a, b)| (a - b).abs() > SUN_STEP) {
            out.changes = self.pack.relight(&self.scene, &Options::from_scene(&self.scene), most_triangles(self.room))?;
            (out.relit, f.sun) = (true, sun);
            f.spots.clear();
        } else {
            (self.scene.settings.sun_altitude, self.scene.settings.sun_azimuth) = was;
        }
        let mut spots: Vec<Spot> = f.rest.iter().map(|(node, m)| Spot { node: *node, at: Some(*m), top: f64::INFINITY }).collect();
        for (n, m) in f.opens.at(&f.tracks, time) {
            let i = spots.binary_search_by(|s| (s.node as usize).cmp(&n));
            if let Some(s) = i.ok().and_then(|i| spots.get_mut(i)) {
                s.at = Some(m);
            }
        }
        if let Some(a) = &f.built {
            let stage = f.tracks.stage(time);
            for s in &mut spots {
                match a.stand(s.node as usize, stage) {
                    Stand::There => {}
                    Stand::Gone => s.at = None,
                    Stand::At(m) => s.at = s.at.map(|own| m.mul(&own)),
                    Stand::UpTo(h) => s.top = h,
                }
            }
        }
        let others: Vec<Spot> = spots.iter().enumerate().filter(|(i, s)| f.spots.get(*i) != Some(s)).map(|(_, s)| *s).collect();
        out.changes.extend(self.pack.put(&others));
        f.spots = spots;
        Some(out)
    }

    /// Cells to look around in, the row of the table where they go, the rows of each, triangles.
    pub fn counts(&self) -> [u32; 4] {
        [self.pack.cells, self.pack.cells_at, CELL_ROWS as u32, self.pack.accel.tris.len() as u32]
    }

    /// The scene needs the kernels for living materials: see [`crate::shader`].
    pub fn living(&self) -> bool {
        self.pack.living
    }

    /// The scene has forms that are stored once for many objects, and needs the kernels for that.
    pub fn copies(&self) -> bool {
        !self.pack.accel.copies.is_empty()
    }

    /// The bytes of a buffer, which is forgotten here: 0 table, 1 nodes, 2 triangles, 3 skins.
    pub fn take_buffer(&mut self, which: u32) -> Vec<u8> {
        // Of a large scene this is hundreds of megabytes: they are reserved once.
        fn bytes<const N: usize>(rows: Vec<[u32; N]>) -> Vec<u8> {
            let mut out = Vec::with_capacity(rows.len() * N * 4);
            rows.iter().flatten().for_each(|w| out.extend_from_slice(&w.to_le_bytes()));
            out
        }
        let p = &mut self.pack;
        match which {
            0 => bytes(std::mem::take(&mut p.table).into_iter().map(|r| r.map(f32::to_bits)).collect()),
            1 => bytes(std::mem::take(&mut p.nodes)),
            2 => bytes(std::mem::take(&mut p.tris)),
            3 => bytes(std::mem::take(&mut p.skins)),
            _ => Vec::new(),
        }
    }

    pub fn cameras(&self) -> Vec<String> {
        self.scene.cameras.iter().map(|c| c.name.clone()).collect()
    }

    /// Take the cameras of `scene` when nothing else in it differs from what is packed: pictures
    /// from them then need no other packing. `false`: it is another world, and nothing changed.
    pub fn retake(&mut self, scene: &[u8]) -> Result<bool, Error> {
        let new = scene_from_bytes(scene)?;
        // What moves in a film is not where the scene has it.
        let same = self.film.is_none() && same_world(&self.scene, &new);
        if same {
            self.scene.cameras = new.cameras;
            self.scene.settings = new.settings;
            self.scene.time = new.time;
        }
        Ok(same)
    }
}

/// Height and direction of the sun of a scene, radians.
fn sun_of(s: &Scene) -> [f64; 2] {
    [s.settings.sun_altitude, s.settings.sun_azimuth].map(|a| if a.is_finite() { a } else { 0.0 })
}

/// Whether two scenes differ in nothing but their moment, their cameras, which one is active, what is done
/// with the finished light and the size and samples asked for: none of these is part of what is packed.
fn same_world(a: &Scene, b: &Scene) -> bool {
    let mut settings = b.settings.clone();
    settings.camera.clone_from(&a.settings.camera);
    settings.grade.clone_from(&a.settings.grade);
    (settings.width, settings.height, settings.samples) = (a.settings.width, a.settings.height, a.settings.samples);
    settings == a.settings
        && a.bounds == b.bounds
        && a.ground_openings == b.ground_openings
        && a.lights == b.lights
        && a.materials == b.materials
        && a.nodes == b.nodes
        && a.meshes == b.meshes
}

/// One picture of a scene.
pub struct View {
    camera: SceneCamera,
    lens: Lens,
    size: (u32, u32),
    limits: Limits,
    indoors: bool,
    fixed: bool,
    /// Correction in stops of the scene and factor of the camera, together.
    exposure: f32,
    /// The moment, seconds.
    time: f64,
    /// Where the camera is when the shutter closes.
    until: Option<Lens>,
    /// Where in a pixel all rays go through; none: spread over it.
    aim: Option<[f32; 2]>,
}

impl View {
    /// `camera`: 0 the active one, 1 from outside, 2 inside a room, from 3 on those of the scene.
    pub fn new(s: &Session, camera: u32, width: u32, height: u32, fixed: bool) -> Result<View, Error> {
        let aspect = f64::from(width.max(1)) / f64::from(height.max(1));
        let wanted = match camera {
            0 => None,
            1 => Some(exterior_camera(&s.scene, aspect)),
            2 => interior_camera(&s.scene),
            n => s.scene.cameras.get(n as usize - 3).cloned(),
        };
        View::with(s, wanted, width, height, fixed)
    }

    /// From anywhere: where the camera stands, what it looks at, what is up (three numbers each, in
    /// metres), the horizontal field of view in radians, the width of a parallel projection (0 for
    /// none), the factor of its exposure, metres to what is sharp and radius of the opening (0: all is).
    pub fn look(s: &Session, pose: &[f64], width: u32, height: u32, fixed: bool) -> Result<View, Error> {
        View::with(s, Some(camera_at(pose)?), width, height, fixed)
    }

    /// The camera is at `pose` ([`View::look`]) when the shutter closes, and was as far on the other side when it
    /// opened: what it passes is blurred along its way.
    pub fn set_until(&mut self, s: &Session, pose: &[f64]) -> Result<(), Error> {
        self.until = Some(s.pack.lens(&camera_at(pose)?, self.size.0, self.size.1)?);
        Ok(())
    }

    /// All rays of a picture go through the same place in their pixels, `x` and `y` from 0 to 1: for videos whose
    /// frames make each other smooth.
    pub fn set_aim(&mut self, x: f64, y: f64) {
        let in_it = |v: f64| if v.is_finite() { v.clamp(1e-3, 1.0) as f32 } else { 0.5 };
        self.aim = Some([in_it(x), in_it(y)]);
    }
}

/// The camera of [`View::look`].
fn camera_at(pose: &[f64]) -> Result<SceneCamera, Error> {
    let &[ex, ey, ez, tx, ty, tz, ux, uy, uz, fov, ortho, exposure, focus, opening] = pose else { return Err(Error::Pose) };
    let eye = Vec3::new(ex, ey, ez);
    let mut c = look_at("", eye, Vec3::new(tx, ty, tz), fov);
    let m = &c.transform.m;
    let back = Vec3::new(m[0][2], m[1][2], m[2][2]);
    let right = Vec3::new(ux, uy, uz).cross(back);
    let long = right.dot(right).sqrt();
    // Up along the view says nothing: what `look_at` found stays.
    if long > 1e-9 && long.is_finite() {
        let r = right * (1.0 / long);
        let up = back.cross(r);
        c.transform = Mat4 { m: [[r.x, up.x, back.x, eye.x], [r.y, up.y, back.y, eye.y], [r.z, up.z, back.z, eye.z], [0.0, 0.0, 0.0, 1.0]] };
    }
    (c.ortho, c.exposure, c.focus, c.opening) = (ortho, exposure, focus, opening);
    Ok(c)
}

impl View {
    fn with(s: &Session, wanted: Option<SceneCamera>, width: u32, height: u32, fixed: bool) -> Result<View, Error> {
        if width == 0 || height == 0 || width.max(height) > MAX_SIDE {
            return Err(Error::Size);
        }
        let aspect = f64::from(width) / f64::from(height);
        let camera = wanted.unwrap_or_else(|| active_camera(&s.scene, aspect));
        // A camera squashed flat or beyond reach shows nothing: use an automatic one.
        let first = s.pack.lens(&camera, width, height).map(|l| (l, camera));
        let (lens, camera) = match first {
            Ok(x) => x,
            Err(_) => {
                let c = exterior_camera(&s.scene, aspect);
                (s.pack.lens(&c, width, height)?, c)
            }
        };
        let stops = s.scene.settings.exposure;
        let stops = if stops.is_finite() { stops.clamp(-20.0, 20.0) as f32 } else { 0.0 };
        let factor = if camera.exposure.is_finite() && camera.exposure > 0.0 { camera.exposure.clamp(1e-6, 1e6) as f32 } else { 1.0 };
        Ok(View {
            indoors: s.pack.indoors(&camera),
            camera,
            lens,
            size: (width, height),
            limits: Limits::NONE,
            fixed,
            time: s.scene.time,
            until: None,
            aim: None,
            exposure: det::exp(stops * std::f32::consts::LN_2) * factor,
        })
    }

    /// Show another moment than that of the scene, seconds: water, rain and signs move.
    pub fn set_time(&mut self, time: f64) {
        self.time = time;
    }

    pub fn camera(&self) -> &SceneCamera {
        &self.camera
    }

    /// The settings block of the kernels for a part of the picture.
    pub fn settings(&self, s: &Session, seed: u32, part: &Part) -> [u32; SETTINGS] {
        let mut out = s.pack.settings(&self.lens, self.size, seed, Options::default().max_bounces, &self.limits, part);
        // What is outside matters to those inside.
        out[15] = f32::from(u8::from(self.indoors)).to_bits();
        out[43] = (if self.time.is_finite() { self.time as f32 } else { 0.0 }).to_bits();
        if let Some(a) = self.aim {
            (out[74], out[75]) = (a[0].to_bits(), a[1].to_bits());
        }
        if let Some(u) = self.until.filter(|_| !self.lens.ortho) {
            let l = &self.lens;
            let way = [(u.o - l.o, 1.0), (u.x - l.x, 0.0), (u.y - l.y, 0.0), (u.z - l.z, 0.0)];
            for (to, (v, w)) in out[76..92].as_chunks_mut::<4>().0.iter_mut().zip(way) {
                *to = [v.x, v.y, v.z, w].map(f32::to_bits);
            }
        }
        out
    }

    /// The numbers to develop the picture with, from every `step`-th pixel of it as the card
    /// measured them.
    pub fn grade(&self, measured: &[f32], step: u32) -> Vec<f32> {
        let o = Options::default();
        let g = Grading {
            white: o.white_balance,
            even: o.even_light,
            indoors: self.indoors,
            fixed: self.fixed,
            exposure: self.exposure,
            level: self.limits.unit,
        };
        grade(measured, self.size.0, step, &g)
    }

    /// What light is counted in: a view of the same scene may share it, so that what was
    /// remembered of the light stays right.
    pub fn share_level(&mut self, of: &View) {
        self.limits = of.limits;
    }

    /// As bright as what `of` has learnt, or nearly: in another light of the scene what was found with its limits
    /// stays right.
    pub fn agrees(&self, of: &View) -> bool {
        let (a, b) = (self.limits.level, of.limits.level);
        a > 0.0 && b > 0.0 && (0.6..=1.7).contains(&(a / b))
    }

    /// The light of one unit of the film.
    pub fn unit(&self) -> f32 {
        self.limits.unit
    }

    /// Learn how bright the scene is from the light of a small trial picture, four numbers a
    /// pixel as `shaders/flow.wgsl` leaves them: single paths may then not exceed it by orders of
    /// magnitude.
    pub fn set_level(&mut self, light: &[f32]) {
        let (mut mean, mut log, mut count) = (0f64, 0f64, 0f64);
        for p in light.as_chunks::<4>().0 {
            let l = v3(p[0], p[1], p[2]).lum();
            if l > 0.0 && l.is_finite() {
                mean += f64::from(l.min(50.0));
                log += f64::from(det::ln(l));
                count += 1.0;
            }
        }
        if count == 0.0 {
            return;
        }
        let middle = det::exp((log / count) as f32);
        let level = (0.5 * middle + 0.5 * (mean / count) as f32).clamp(1e-6, 1e6);
        // A power of two, so that dividing by it is exact.
        let unit = f32::from_bits(level.to_bits() & 0x7f80_0000).max(1e-6);
        self.limits = Limits { unit, direct: 80.0 * level, bounced: 14.0 * level, level };
    }
}
