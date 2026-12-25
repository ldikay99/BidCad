//! 3D interchange (ADR-0007): a [`Scene`](bidcad_scene::Scene) out as GLB, OBJ, STL or a package
//! for Blender, and GLB, glTF, OBJ and STL meshes in as [`Model3d`] objects.
//!
//! Scenes are in metres with +Z up. The writers take one that is already evaluated; texture
//! images and schedule data, which a scene does not hold, come from callbacks.

pub mod blender;
mod daylight;
pub mod glb;
mod glb_read;
mod jpeg;
mod lighten;
pub mod obj;
mod opens;
pub(crate) mod png;
pub(crate) mod simplify;
pub mod stl;
mod tours;
mod triangulate;

use std::collections::BTreeMap;

use bidcad_doc::{Handle, MAX_MESH_TRIANGLES, Material3d, Model3d, Shape3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::{Scene, SceneMesh};

pub use blender::{BlenderOptions, write_blender};
pub use glb::{GlbOptions, bake_pattern, write_glb, write_glb_with};
pub use glb_read::read_gltf;
pub use obj::{ObjOptions, read_obj, write_obj};
pub use stl::{StlOptions, read_stl, write_stl};
pub(crate) use triangulate::Triangulator;

use crate::{IoError, ReadError, Result};

/// Largest file the 3D readers take.
pub const MAX_IMPORT_BYTES: usize = 512 << 20;
/// Most objects one import may create.
pub const MAX_IMPORT_OBJECTS: usize = 200_000;

/// An image of 8-bit RGBA pixels, row by row from the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    /// Whether the image has pixels, and as many as its size says.
    pub fn is_valid(&self) -> bool {
        let n = u64::from(self.width).checked_mul(u64::from(self.height)).and_then(|n| n.checked_mul(4));
        n.is_some_and(|n| n > 0 && n == self.rgba.len() as u64)
    }
    /// Half as large each way, every pixel the mean of four; `None` when it is small already.
    fn halved(&self) -> Option<Image> {
        if !self.is_valid() || self.width < 256 || self.height < 256 || !self.width.is_multiple_of(2) || !self.height.is_multiple_of(2) {
            return None;
        }
        let row = usize::try_from(self.width).ok()?.checked_mul(4)?;
        let mut rgba = Vec::with_capacity(self.rgba.len() / 4);
        for two in self.rgba.chunks_exact(row * 2) {
            let (a, b) = two.split_at_checked(row)?;
            for (a, b) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0) {
                let [a0, a1, a2, a3, a4, a5, a6, a7] = a.map(u16::from);
                let [b0, b1, b2, b3, b4, b5, b6, b7] = b.map(u16::from);
                let sums = [a0 + a4 + b0 + b4, a1 + a5 + b1 + b5, a2 + a6 + b2 + b6, a3 + a7 + b3 + b7];
                rgba.extend(sums.map(|s| ((s + 2) / 4) as u8));
            }
        }
        Some(Image { width: self.width / 2, height: self.height / 2, rgba })
    }
    /// The image as a PNG file; `None` when it is not valid.
    pub fn to_png(&self) -> Option<Vec<u8>> {
        png::encode(self)
    }
}

/// A material's procedural pattern baked to images of one repeat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BakedTextures {
    /// Colour, sRGB.
    pub color: Option<Image>,
    /// Tangent-space normals, +Y up.
    pub normal: Option<Image>,
    /// Roughness in green and metalness in blue, multiplied by nothing else.
    pub surface: Option<Image>,
    /// Metres one repeat covers (u, v).
    pub size: [f32; 2],
    /// Light it gives, sRGB, and how strong; the material's own colour of light does not count then.
    pub glow: Option<(Image, f32)>,
    /// The images are a picture that lies somewhere: `size` does not count then.
    pub picture: Option<PicturePlace>,
}

/// Where a picture lies on a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PicturePlace {
    /// Rows that take metres along the surface (and 1) to parts of the image from its lower left corner.
    pub map: [[f32; 3]; 2],
    /// Over and over; if not, its outermost pixels go on for ever.
    pub repeat: bool,
}

impl PicturePlace {
    fn apply(&self, [u, v]: [f32; 2]) -> [f64; 2] {
        self.map.map(|[a, b, c]| f64::from(a) * f64::from(u) + f64::from(b) * f64::from(v) + f64::from(c))
    }
}

/// Supplies the baked images of a material; `None` for a plain one.
/// Asked from several threads at once where there are threads.
pub type TexturesOf<'a> = &'a (dyn Fn(&Material3d) -> Option<BakedTextures> + Sync);
/// Supplies the schedule data ([`Model3d::info`]) of a drawing object.
pub type InfoOf<'a> = &'a dyn Fn(Handle) -> BTreeMap<String, String>;

/// Which axis points up in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpAxis {
    Y,
    Z,
}

impl UpAxis {
    /// From the file's axes to BidCad's (+Z up).
    fn into_bidcad(self) -> Mat4 {
        match self {
            UpAxis::Z => Mat4::IDENTITY,
            UpAxis::Y => Mat4 { m: [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]] },
        }
    }
    /// From BidCad's axes (+Z up) to the file's.
    fn into_file(self) -> Mat4 {
        match self {
            UpAxis::Z => Mat4::IDENTITY,
            UpAxis::Y => Mat4 { m: [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, -1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]] },
        }
    }
}

/// How a mesh file is brought into a drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportOptions {
    /// Metres in one unit of the drawing (0.001 for a drawing in millimetres).
    pub drawing_unit: f64,
    /// Metres in one unit of the file. `None`: metres for glTF and OBJ, millimetres for STL.
    pub file_unit: Option<f64>,
    /// `None`: +Y for glTF and OBJ, +Z for STL.
    pub up: Option<UpAxis>,
    /// Name of objects the file does not name.
    pub name: String,
}

impl Default for ImportOptions {
    fn default() -> Self {
        ImportOptions { drawing_unit: 0.001, file_unit: None, up: None, name: "Mesh".into() }
    }
}

/// What a mesh file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imported {
    pub objects: Vec<Model3d>,
    /// The layer each object had in BidCad, empty for other files. As many as `objects`.
    pub layers: Vec<String>,
    /// The materials the objects name.
    pub materials: Vec<Material3d>,
    /// What was left out, in plain English.
    pub notes: Vec<String>,
}

/// Read a GLB, glTF, OBJ or STL file, chosen by the name's extension. `mtl` is the text of the
/// material file an OBJ names, if the caller has it.
pub fn read_3d(bytes: &[u8], name: &str, mtl: Option<&str>, opts: &ImportOptions) -> Result<Imported> {
    match crate::ext(name).as_str() {
        "glb" | "gltf" => read_gltf(bytes, opts),
        "obj" => read_obj(bytes, mtl, opts),
        "stl" => read_stl(bytes, opts),
        e => Err(IoError::read(
            ReadError::UnsupportedType,
            format!("Files of type .{} cannot be imported as 3D: choose a GLB, glTF, OBJ or STL file.", crate::plain_detail(e)),
        )),
    }
}

/// Whether `name` is a 3D mesh file [`read_3d`] opens.
pub fn is_3d_import(name: &str) -> bool {
    matches!(crate::ext(name).as_str(), "glb" | "gltf" | "obj" | "stl")
}

/// Checked scale of an import: drawing units in one unit of the file.
fn import_scale(opts: &ImportOptions, file_default: f64) -> Result<f64> {
    let file = opts.file_unit.unwrap_or(file_default);
    let s = file / opts.drawing_unit;
    if file.is_finite() && file > 0.0 && opts.drawing_unit.is_finite() && opts.drawing_unit > 0.0 && s.is_finite() && s > 0.0 {
        Ok(s)
    } else {
        Err(IoError::Format("the units of a 3D import must be positive lengths in metres".into()))
    }
}

/// Checks shared by the readers before they look at the bytes.
fn check_import(bytes: &[u8]) -> Result<()> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(IoError::read(ReadError::Empty, "The file is empty."));
    }
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(IoError::read(ReadError::TooLarge, format!("The file is larger than the {} MB BidCad imports.", MAX_IMPORT_BYTES >> 20)));
    }
    Ok(())
}

fn too_many_triangles() -> IoError {
    IoError::read(ReadError::TooLarge, format!("The file has more than the {MAX_MESH_TRIANGLES} triangles BidCad imports."))
}

fn too_many_objects() -> IoError {
    IoError::read(ReadError::TooLarge, format!("The file has more than the {MAX_IMPORT_OBJECTS} objects BidCad imports."))
}

/// sRGB (0..1) to linear light.
pub(crate) fn to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear light to sRGB (0..1).
pub(crate) fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// A material with every number finite and in range.
pub(crate) fn clean_material(mut m: Material3d) -> Material3d {
    let unit = |v: &mut f32, d: f32| *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { d };
    let d = Material3d::default();
    for (v, d) in m.color.iter_mut().zip(d.color).chain(m.color2.iter_mut().zip(d.color2)).chain(m.emission.iter_mut().zip(d.emission)) {
        unit(v, d);
    }
    unit(&mut m.roughness, d.roughness);
    unit(&mut m.metallic, d.metallic);
    unit(&mut m.opacity, d.opacity);
    unit(&mut m.transmission, d.transmission);
    unit(&mut m.clearcoat, d.clearcoat);
    let positive = |v: &mut f32, d: f32| {
        if !(v.is_finite() && *v >= 0.0) {
            *v = d;
        }
    };
    positive(&mut m.ior, d.ior);
    positive(&mut m.emission_strength, d.emission_strength);
    for v in &mut m.pattern_size {
        positive(v, 1.0);
    }
    if !m.bump.is_finite() {
        m.bump = d.bump;
    }
    for (v, d) in [(&mut m.sheen, d.sheen), (&mut m.thin, d.thin), (&mut m.coat_roughness, d.coat_roughness), (&mut m.iridescence, d.iridescence)] {
        unit(v, d);
    }
    m.anisotropy = if m.anisotropy.is_finite() { m.anisotropy.clamp(-1.0, 1.0) } else { 0.0 };
    m.layers.truncate(bidcad_doc::MAX_LAYERS);
    m.layers.iter_mut().for_each(bidcad_doc::Layer3d::clean);
    m
}

/// `name` without control characters (`fallback` when nothing is left), numbered until it is
/// unique among `taken`, whatever the case.
fn unique_name(name: &str, fallback: &str, taken: &mut std::collections::HashSet<String>) -> String {
    let base: String = name.trim().chars().filter(|c| !c.is_control()).take(120).collect();
    let base = if base.is_empty() { fallback.to_string() } else { base };
    let mut out = base.clone();
    let mut n = 1usize;
    while !taken.insert(out.to_lowercase()) {
        n += 1;
        out = format!("{base} {n}");
    }
    out
}

/// Text of a file shown in a list or a name: no control characters, at most 120 characters.
fn clean_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(120).collect::<String>().trim().to_string()
}

/// The direction part of `m` as three columns.
fn columns(m: &Mat4) -> [Vec3; 3] {
    let m = &m.m;
    [Vec3::new(m[0][0], m[1][0], m[2][0]), Vec3::new(m[0][1], m[1][1], m[2][1]), Vec3::new(m[0][2], m[1][2], m[2][2])]
}

fn is_finite(m: &Mat4) -> bool {
    m.m.iter().flatten().all(|v| v.is_finite())
}

/// Whether `m` turns things inside out.
pub(crate) fn mirrors(m: &Mat4) -> bool {
    let [x, y, z] = columns(m);
    x.cross(y).dot(z) < 0.0
}

/// Whether a node can carry `m`: glTF matrices are a move, a turn and a scale, never a shear or
/// a collapse to a plane.
fn fits_node(m: &Mat4) -> bool {
    let [x, y, z] = columns(m);
    let (a, b, c) = (x.len(), y.len(), z.len());
    let square = |u: Vec3, v: Vec3, s: f64| u.dot(v).abs() <= 1e-5 * s;
    a.min(b).min(c) > 0.0 && square(x, y, a * b) && square(y, z, b * c) && square(z, x, c * a)
}

/// Turns normals by the inverse transpose of `m` (its cofactors), whatever its scale.
struct NormalMap([Vec3; 3]);

impl NormalMap {
    fn new(m: &Mat4) -> Self {
        let [x, y, z] = columns(m);
        let s = if mirrors(m) { -1.0 } else { 1.0 };
        NormalMap([y.cross(z) * s, z.cross(x) * s, x.cross(y) * s])
    }
    fn apply(&self, n: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = &self.0;
        unit(*x * f64::from(n[0]) + *y * f64::from(n[1]) + *z * f64::from(n[2]))
    }
}

/// `v` as a unit vector; straight up when it has no direction.
fn unit(v: Vec3) -> [f32; 3] {
    let l = v.len();
    if l.is_finite() && l > 0.0 { [(v.x / l) as f32, (v.y / l) as f32, (v.z / l) as f32] } else { [0.0, 0.0, 1.0] }
}

fn vec3(p: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

/// The material of a mesh part and its triangles, checked against the mesh: runs that leave the
/// index list are cut and triangles that name missing vertices are left out.
fn mesh_parts(mesh: &SceneMesh) -> Vec<(String, Option<u32>, Vec<[u32; 3]>)> {
    let n = mesh.positions.len();
    let tris = |ix: &[u32]| -> Vec<[u32; 3]> {
        ix.as_chunks::<3>().0.iter().filter(|t| t.iter().all(|i| usize::try_from(*i).is_ok_and(|i| i < n))).copied().collect()
    };
    if mesh.parts.is_empty() {
        let t = tris(&mesh.indices);
        return if t.is_empty() { Vec::new() } else { vec![(String::new(), None, t)] };
    }
    let mut out = Vec::new();
    for p in &mesh.parts {
        let start = usize::try_from(p.start).unwrap_or(usize::MAX).min(mesh.indices.len());
        let end = start.saturating_add(usize::try_from(p.count).unwrap_or(usize::MAX)).min(mesh.indices.len());
        let t = tris(mesh.indices.get(start..end).unwrap_or(&[]));
        if !t.is_empty() {
            out.push((p.name.clone(), Some(p.material), t));
        }
    }
    out
}

/// Models with fewer different triangles are written with all of them, whatever the detail.
pub(crate) const SMALL_MODEL: usize = 10_000;

/// Which materials of the scene something is drawn with.
fn used_materials(scene: &Scene) -> Vec<bool> {
    let mut used = vec![false; scene.materials.len()];
    for n in &scene.nodes {
        for p in usize::try_from(n.mesh).ok().and_then(|i| scene.meshes.get(i)).into_iter().flat_map(|m| &m.parts) {
            if let Some(u) = usize::try_from(p.material).ok().and_then(|i| used.get_mut(i)) {
                *u = true;
            }
        }
    }
    used
}

/// A file name made from a model's name: letters, digits, `-`, `_` and `.`.
pub(crate) fn file_stem(name: &str) -> String {
    let s: String = name.trim().chars().take(80).map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
    let s = s.trim_matches(|c| c == '.' || c == '_').to_string();
    if s.is_empty() { "model".into() } else { s }
}

/// The direction towards the sun of a scene (unit, +Z up).
pub fn sun_direction(s: &bidcad_doc::Scene3d) -> Vec3 {
    let a = s.north - s.sun_azimuth;
    let (sa, ca) = a.sin_cos();
    let (sh, ch) = s.sun_altitude.sin_cos();
    let v = Vec3::new(ca * ch, sa * ch, sh);
    if v.is_finite() { v.normalized() } else { Vec3::Z }
}

/// Size of the scene's box, metres; 10 for an empty one.
fn diagonal(scene: &Scene) -> f64 {
    scene.bounds.map(|(a, b)| (b - a).len()).filter(|d| d.is_finite() && *d > 0.0).unwrap_or(10.0)
}

/// Metres the ground lies under its level, so that it does not coincide with floors at that level.
const GROUND_GAP: f64 = 0.005;

/// Whether a mesh is safe to use: right counts, indices inside the points, finite numbers.
pub(crate) fn mesh_is_sound(m: &bidcad_doc::MeshData3d) -> bool {
    let n = m.points.len();
    let count = |len: usize| len == 0 || len == n;
    m.triangles.len() <= MAX_MESH_TRIANGLES
        && count(m.normals.len())
        && count(m.uvs.len())
        && m.points.iter().chain(&m.normals).flatten().chain(m.uvs.iter().flatten()).all(|v| v.is_finite())
        && m.triangles.iter().flatten().all(|i| usize::try_from(*i).is_ok_and(|i| i < n))
}

/// A mesh object of an import.
fn mesh_object(name: String, mesh: std::sync::Arc<bidcad_doc::MeshData3d>, placement: Mat4, material: String) -> Model3d {
    Model3d { placement, material, ..Model3d::new(name, bidcad_doc::Category3d::Generic, Shape3d::Mesh { mesh }) }
}
