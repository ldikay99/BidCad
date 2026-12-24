//! A [`Scene`] as bytes, to hand it from the engine's worker to the workers that render.
//!
//! Little-endian, versioned, no padding. Feature edges and evaluation problems are left out: only
//! the 3D view and the commands use them.

mod moves;

use std::sync::Arc;

use bidcad_doc::{
    Blend3d, Category3d, Grade3d, Handle, LAYER_KINDS, Layer3d, LayerMask3d, LayerSpace3d, LightKind, MAX_LAYERS, MaskBy3d, Material3d, Pattern3d,
    Pixels3d, Scene3d,
};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_scene::picture::{MAX_SIDE, from_texels};
use bidcad_scene::{MeshPart, Node, Scene, SceneCamera, SceneLight, SceneMesh};

use crate::Error;

const MAGIC: [u8; 4] = *b"BCRS";
const VERSION: u32 = 6;

const CATEGORIES: [Category3d; 29] = [
    Category3d::Generic,
    Category3d::Wall,
    Category3d::Floor,
    Category3d::Ceiling,
    Category3d::Roof,
    Category3d::Door,
    Category3d::Window,
    Category3d::Stair,
    Category3d::Railing,
    Category3d::Structure,
    Category3d::Foundation,
    Category3d::Furniture,
    Category3d::Fixture,
    Category3d::Appliance,
    Category3d::Lighting,
    Category3d::ColdWater,
    Category3d::HotWater,
    Category3d::Drainage,
    Category3d::Vent,
    Category3d::Gas,
    Category3d::SupplyAir,
    Category3d::ReturnAir,
    Category3d::ExhaustAir,
    Category3d::Electrical,
    Category3d::Data,
    Category3d::Site,
    Category3d::Vegetation,
    Category3d::Vehicle,
    Category3d::Decoration,
];
const PATTERNS: [Pattern3d; 13] = [
    Pattern3d::None,
    Pattern3d::WoodPlanks,
    Pattern3d::WoodGrain,
    Pattern3d::Tiles,
    Pattern3d::Bricks,
    Pattern3d::Marble,
    Pattern3d::Concrete,
    Pattern3d::Plaster,
    Pattern3d::Fabric,
    Pattern3d::Grass,
    Pattern3d::Gravel,
    Pattern3d::Water,
    Pattern3d::Brushed,
];
const LIGHTS: [LightKind; 4] = [LightKind::Point, LightKind::Spot, LightKind::Area, LightKind::Sun];

/// Place of `v` in `all`; `all.len()` when it is missing, which reads back as the default.
fn code<T: PartialEq>(all: &[T], v: &T) -> u8 {
    all.iter().position(|x| x == v).unwrap_or(all.len()) as u8
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn count(&mut self, n: usize) {
        self.u32(u32::try_from(n).unwrap_or(u32::MAX));
    }
    fn f32s(&mut self, v: &[f32]) {
        v.iter().for_each(|x| self.0.extend(x.to_le_bytes()));
    }
    fn f64s(&mut self, v: &[f64]) {
        v.iter().for_each(|x| self.0.extend(x.to_le_bytes()));
    }
    fn text(&mut self, s: &str) {
        self.count(s.len());
        self.0.extend(s.as_bytes());
    }
    fn handle(&mut self, h: Handle) {
        self.0.extend(h.0.to_le_bytes());
    }
    fn matrix(&mut self, m: &Mat4) {
        m.m.iter().for_each(|r| self.f64s(r));
    }
}

const BLENDS: [Blend3d; 4] = [Blend3d::Mix, Blend3d::Multiply, Blend3d::Screen, Blend3d::Add];

/// A layer of a material. A number that is not said is not a number here either.
fn layer(w: &mut Writer, l: &Layer3d, pictures: &[&Arc<Pixels3d>]) {
    w.u8(l.kind as u8);
    w.u8(u8::from(l.on)
        | u8::from(l.color.is_some()) << 1
        | u8::from(l.space.is_some()) << 2
        | u8::from(l.space == Some(LayerSpace3d::World)) << 3
        | u8::from(l.repeat) << 4);
    w.u8(l.blend.map_or(u8::MAX, |b| code(&BLENDS, &b)));
    w.u8(l.mask.by as u8);
    w.u32(l.seed);
    w.f32s(&l.color.unwrap_or_default());
    w.f32s(&[l.amount, l.scale, l.roughness, l.metallic, l.height, l.speed, l.mask.from, l.mask.to].map(|v| v.unwrap_or(f32::NAN)));
    w.text(&l.picture);
    let [a, b] = [l.size, l.at].map(|v| v.unwrap_or([f32::NAN; 2]));
    w.f32s(&[a[0], a[1], b[0], b[1], l.turn.unwrap_or(f32::NAN), l.glow.unwrap_or(f32::NAN)]);
    w.u32(l.pixels.as_ref().and_then(|p| pictures.iter().position(|q| *q == p)).map_or(u32::MAX, |i| i as u32));
}

fn read_layer(r: &mut Reader, pictures: &[Arc<Pixels3d>]) -> Result<Layer3d, Error> {
    let (kind, flags, blend, by, seed, color) = (r.u8()?, r.u8()?, r.u8()?, r.u8()?, r.u32()?, r.f32s()?);
    let [amount, scale, roughness, metallic, height, speed, from, to] = r.f32s::<8>()?.map(|v| Some(v).filter(|v| !v.is_nan()));
    let picture = r.text()?;
    let [a, b, c, d, turn, glow] = r.f32s::<6>()?;
    let pair = |v: [f32; 2]| Some(v).filter(|v| !v.iter().any(|v| v.is_nan()));
    let known = |v: f32| Some(v).filter(|v| !v.is_nan());
    let pixels = pictures.get(r.u32()? as usize).cloned();
    let space = if flags & 8 != 0 { LayerSpace3d::World } else { LayerSpace3d::Object };
    Ok(Layer3d {
        kind: LAYER_KINDS.get(usize::from(kind)).map(|i| i.kind).unwrap_or_default(),
        on: flags & 1 != 0,
        amount,
        scale,
        seed,
        color: (flags & 2 != 0).then_some(color),
        roughness,
        metallic,
        height,
        mask: LayerMask3d { by: MaskBy3d::ALL.get(usize::from(by)).map(|b| b.0).unwrap_or_default(), from, to },
        blend: BLENDS.get(usize::from(blend)).copied(),
        space: (flags & 4 != 0).then_some(space),
        speed,
        picture,
        size: pair([a, b]),
        at: pair([c, d]),
        turn: known(turn),
        repeat: flags & 16 != 0,
        glow: known(glow),
        pixels,
    })
}

/// The scene in the form [`scene_from_bytes`] reads.
pub fn scene_to_bytes(s: &Scene) -> Vec<u8> {
    let size: usize = s.meshes.iter().map(|m| m.positions.len() * 32 + m.indices.len() * 4 + 64).sum();
    let mut w = Writer(Vec::with_capacity(size + s.nodes.len() * 200 + 4096));
    w.0.extend(MAGIC);
    w.u32(VERSION);
    w.count(s.meshes.len());
    for m in &s.meshes {
        w.count(m.positions.len());
        m.positions.iter().for_each(|p| w.f32s(p));
        w.count(m.normals.len());
        m.normals.iter().for_each(|p| w.f32s(p));
        w.count(m.uvs.len());
        m.uvs.iter().for_each(|p| w.f32s(p));
        w.count(m.indices.len());
        m.indices.iter().for_each(|i| w.u32(*i));
        w.count(m.parts.len());
        for p in &m.parts {
            w.text(&p.name);
            [p.start, p.count, p.material].into_iter().for_each(|v| w.u32(v));
        }
        moves::write(&mut w, m);
    }
    w.count(s.nodes.len());
    for n in &s.nodes {
        w.text(&n.name);
        w.handle(n.handle);
        w.text(&n.layer);
        w.u8(code(&CATEGORIES, &n.category));
        w.u32(n.mesh);
        w.matrix(&n.transform);
    }
    // Every picture once, in its largest size.
    let mut pictures: Vec<&Arc<Pixels3d>> = Vec::new();
    for p in s.materials.iter().flat_map(|m| m.layers.iter().take(MAX_LAYERS)).filter_map(|l| l.pixels.as_ref()) {
        if !pictures.contains(&p) {
            pictures.push(p);
        }
    }
    w.count(pictures.len());
    for p in &pictures {
        w.0.extend(p.key.to_le_bytes());
        [p.width(), p.height()].into_iter().for_each(|v| w.u32(v));
        w.0.extend(p.levels.first().map_or(&[][..], |l| l.texels.as_flattened()));
    }
    w.count(s.materials.len());
    for m in &s.materials {
        w.text(&m.name);
        w.f32s(&m.color);
        w.f32s(&m.color2);
        w.f32s(&[m.roughness, m.metallic, m.opacity, m.transmission, m.ior, m.clearcoat]);
        w.f32s(&m.emission);
        w.f32s(&[m.emission_strength, m.bump]);
        w.f32s(&m.pattern_size);
        w.u8(code(&PATTERNS, &m.pattern));
        w.f32s(&[m.sheen, m.anisotropy, m.thin, m.coat_roughness, m.iridescence]);
        w.count(m.layers.len().min(MAX_LAYERS));
        for l in m.layers.iter().take(MAX_LAYERS) {
            layer(&mut w, l, &pictures);
        }
    }
    w.count(s.lights.len());
    for l in &s.lights {
        w.text(&l.name);
        w.handle(l.handle);
        w.u8(code(&LIGHTS, &l.kind));
        w.matrix(&l.transform);
        w.f64s(&[l.power, l.size[0], l.size[1], l.angle, l.blend]);
        w.f32s(&l.color);
    }
    w.count(s.cameras.len());
    for c in &s.cameras {
        w.text(&c.name);
        w.handle(c.handle);
        w.matrix(&c.transform);
        w.f64s(&[c.fov, c.ortho, c.exposure, c.focus, c.opening]);
    }
    let t = &s.settings;
    w.u8(u8::from(t.sun) | u8::from(t.ground) << 1 | u8::from(s.bounds.is_some()) << 2);
    w.f64s(&[t.sun_azimuth, t.sun_altitude, t.sun_strength, t.sky_strength, t.north, t.ground_level, t.exposure]);
    w.text(&t.ground_material);
    w.text(&t.camera);
    w.text(&t.grade.text());
    [t.width, t.height, t.samples].into_iter().for_each(|v| w.u32(v));
    w.f64s(&[s.time]);
    if let Some((a, b)) = s.bounds {
        w.f64s(&[a.x, a.y, a.z, b.x, b.y, b.z]);
    }
    w.count(s.ground_openings.len());
    for o in &s.ground_openings {
        w.count(o.len());
        o.iter().for_each(|p| w.f64s(&[p.x, p.y]));
    }
    w.0
}

struct Reader<'a>(&'a [u8]);

const SHORT: Error = Error::Bytes("the scene data ends early");

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (a, b) = self.0.split_at_checked(n).ok_or(SHORT)?;
        self.0 = b;
        Ok(a)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (a, b) = self.0.split_first_chunk::<N>().ok_or(SHORT)?;
        self.0 = b;
        Ok(*a)
    }
    fn u8(&mut self) -> Result<u8, Error> {
        Ok(u8::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn f32s<const N: usize>(&mut self) -> Result<[f32; N], Error> {
        let mut out = [0.0; N];
        for x in &mut out {
            *x = f32::from_le_bytes(self.array()?);
        }
        Ok(out)
    }
    fn f64s<const N: usize>(&mut self) -> Result<[f64; N], Error> {
        let mut out = [0.0; N];
        for x in &mut out {
            *x = f64::from_le_bytes(self.array()?);
        }
        Ok(out)
    }
    fn text(&mut self) -> Result<String, Error> {
        let n = self.u32()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn handle(&mut self) -> Result<Handle, Error> {
        Ok(Handle(u64::from_le_bytes(self.array()?)))
    }
    fn matrix(&mut self) -> Result<Mat4, Error> {
        Ok(Mat4 { m: [self.f64s()?, self.f64s()?, self.f64s()?, self.f64s()?] })
    }
    /// `n` rows of `N` numbers of 4 bytes; nothing is reserved that the data does not hold.
    fn rows<const N: usize, T>(&mut self, f: impl Fn([u8; 4]) -> T) -> Result<Vec<[T; N]>, Error> {
        let n = self.u32()? as usize;
        let bytes = self.take(n.checked_mul(N * 4).ok_or(SHORT)?)?;
        let words = bytes.as_chunks::<4>().0;
        Ok(words.as_chunks::<N>().0.iter().map(|r| r.map(&f)).collect())
    }
    /// A list whose items take at least `least` bytes each.
    fn list<T>(&mut self, least: usize, mut f: impl FnMut(&mut Self) -> Result<T, Error>) -> Result<Vec<T>, Error> {
        let n = self.u32()? as usize;
        if n > self.0.len() / least {
            return Err(SHORT);
        }
        (0..n).map(|_| f(self)).collect()
    }
}

/// Read what [`scene_to_bytes`] wrote. Any other bytes are an error; numbers inside are not
/// judged here, the renderer skips what it cannot draw.
pub fn scene_from_bytes(bytes: &[u8]) -> Result<Scene, Error> {
    let mut r = Reader(bytes);
    if r.array::<4>()? != MAGIC {
        return Err(Error::Bytes("not a scene"));
    }
    if r.u32()? != VERSION {
        return Err(Error::Bytes("the scene comes from another version of BidCad"));
    }
    let meshes = r.list(28, |r| {
        let mut m = SceneMesh {
            positions: r.rows(f32::from_le_bytes)?.into(),
            normals: r.rows(f32::from_le_bytes)?.into(),
            uvs: r.rows(f32::from_le_bytes)?.into(),
            indices: r.rows::<1, _>(u32::from_le_bytes)?.into_iter().map(|[i]| i).collect(),
            parts: r.list(16, |r| Ok(MeshPart { name: r.text()?, start: r.u32()?, count: r.u32()?, material: r.u32()? }))?,
            ..SceneMesh::default()
        };
        let (movers, pieces) = moves::read(r)?;
        (m.movers, m.pieces) = (movers.into(), pieces.into());
        Ok(Arc::new(m))
    })?;
    let nodes = r.list(149, |r| {
        Ok(Node {
            name: r.text()?,
            handle: r.handle()?,
            layer: r.text()?,
            category: CATEGORIES.get(r.u8()? as usize).copied().unwrap_or_default(),
            mesh: r.u32()?,
            transform: r.matrix()?,
        })
    })?;
    let pictures = r.list(20, |r| {
        let (key, width, height) = (r.handle()?.0, r.u32()?, r.u32()?);
        if width.max(height) > MAX_SIDE || width.min(height) == 0 {
            return Err(Error::Bytes("a picture has no size"));
        }
        let texels = r.take(width as usize * height as usize * 4)?.as_chunks::<4>().0.to_vec();
        Ok(Arc::new(from_texels(key, width, height, texels)))
    })?;
    let materials = r.list(105, |r| {
        let name = r.text()?;
        let (color, color2) = (r.f32s()?, r.f32s()?);
        let [roughness, metallic, opacity, transmission, ior, clearcoat] = r.f32s()?;
        let emission = r.f32s()?;
        let [emission_strength, bump] = r.f32s()?;
        let pattern_size = r.f32s()?;
        let pattern = PATTERNS.get(r.u8()? as usize).copied().unwrap_or_default();
        let [sheen, anisotropy, thin, coat_roughness, iridescence] = r.f32s()?;
        let layers = r.list(84, |r| read_layer(r, &pictures))?;
        Ok(Material3d {
            name,
            color,
            color2,
            roughness,
            metallic,
            opacity,
            transmission,
            ior,
            clearcoat,
            emission,
            emission_strength,
            pattern,
            pattern_size,
            bump,
            sheen,
            anisotropy,
            thin,
            coat_roughness,
            iridescence,
            layers,
        })
    })?;
    let lights = r.list(193, |r| {
        let (name, handle, kind, transform) = (r.text()?, r.handle()?, LIGHTS.get(r.u8()? as usize).copied().unwrap_or_default(), r.matrix()?);
        let [power, sx, sy, angle, blend] = r.f64s()?;
        Ok(SceneLight { name, handle, kind, transform, power, color: r.f32s()?, size: [sx, sy], angle, blend })
    })?;
    let cameras = r.list(180, |r| {
        let (name, handle, transform) = (r.text()?, r.handle()?, r.matrix()?);
        let [fov, ortho, exposure, focus, opening] = r.f64s()?;
        Ok(SceneCamera { name, handle, transform, fov, ortho, exposure, focus, opening })
    })?;
    let flags = r.u8()?;
    let [sun_azimuth, sun_altitude, sun_strength, sky_strength, north, ground_level, exposure] = r.f64s()?;
    let settings = Scene3d {
        sun: flags & 1 != 0,
        sun_azimuth,
        sun_altitude,
        sun_strength,
        sky_strength,
        north,
        ground: flags & 2 != 0,
        ground_level,
        ground_material: r.text()?,
        exposure,
        camera: r.text()?,
        grade: Grade3d::read(&r.text()?),
        width: r.u32()?,
        height: r.u32()?,
        samples: r.u32()?,
        // Levels and the plan are for drawing, not for the picture: they are not sent.
        levels: Vec::new(),
        current_level: String::new(),
        from_plan: None,
        storeys: None,
    };
    let [time] = r.f64s()?;
    let bounds = if flags & 4 != 0 {
        let [a, b, c, d, e, f] = r.f64s()?;
        Some((Vec3::new(a, b, c), Vec3::new(d, e, f)))
    } else {
        None
    };
    let ground_openings = r.list(4, |r| r.list(16, |r| r.f64s().map(|[x, y]| Vec2::new(x, y))))?;
    if r.0.is_empty() {
        Ok(Scene { meshes, nodes, materials, lights, cameras, settings, bounds, ground_openings, tours: Vec::new(), problems: Vec::new(), time })
    } else {
        Err(Error::Bytes("extra data after the scene"))
    }
}
