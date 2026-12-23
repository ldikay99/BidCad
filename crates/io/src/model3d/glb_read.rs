//! glTF 2.0 files (Khronos glTF 2.0 specification) as 3D objects: GLB, and `.gltf` text whose
//! buffers are embedded as `data:` addresses.
//!
//! One object per node and primitive; nodes that share a mesh share its triangles. Textures,
//! skins, morph targets and animations are left out with a note. Sparse and compressed
//! accessors are refused. In files BidCad wrote, `extras` give back names, categories, layers,
//! schedule data, exact materials, lights and cameras.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use bidcad_doc::{Category3d, LightKind, MAX_MESH_TRIANGLES, Material3d, MeshData3d, Model3d, Shape3d};
use bidcad_geom::{Mat4, Vec2, Vec3};
use serde::Deserialize;
use serde_json::Value;

use super::tours::tour_of;
use super::{
    ImportOptions, Imported, MAX_IMPORT_OBJECTS, UpAxis, check_import, clean_material, clean_text, import_scale, is_finite, mesh_object, to_srgb,
    too_many_objects, too_many_triangles, unique_name,
};
use crate::{IoError, ReadError, Result};

/// `asset.generator` of the files BidCad writes.
pub(super) const GENERATOR: &str = "BidCad";
/// Longest chain of nested nodes.
const MAX_NODE_DEPTH: usize = 512;
/// Required extensions that change nothing BidCad reads, or that it reads (besides
/// `KHR_materials_*`).
const KNOWN_REQUIRED: &[&str] = &[
    "KHR_texture_transform",
    "KHR_lights_punctual",
    "KHR_mesh_quantization",
    "KHR_texture_basisu",
    "EXT_texture_webp",
    "EXT_texture_avif",
    "KHR_xmp_json_ld",
];

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Gltf {
    asset: Asset,
    scene: Option<usize>,
    scenes: Vec<Scenes>,
    nodes: Vec<Node>,
    meshes: Vec<Mesh>,
    accessors: Vec<Accessor>,
    buffer_views: Vec<View>,
    buffers: Vec<Buffer>,
    materials: Vec<Material>,
    cameras: Vec<Camera>,
    textures: Vec<serde::de::IgnoredAny>,
    skins: Vec<serde::de::IgnoredAny>,
    animations: Vec<serde::de::IgnoredAny>,
    extensions: DocExt,
    extensions_required: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Asset {
    version: String,
    generator: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Scenes {
    nodes: Vec<usize>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Node {
    name: String,
    children: Vec<usize>,
    mesh: Option<usize>,
    camera: Option<usize>,
    matrix: Option<[f64; 16]>,
    translation: Option<[f64; 3]>,
    rotation: Option<[f64; 4]>,
    scale: Option<[f64; 3]>,
    extensions: NodeExt,
    extras: Value,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct NodeExt {
    #[serde(rename = "KHR_lights_punctual")]
    light: Option<LightRef>,
    #[serde(rename = "EXT_mesh_gpu_instancing")]
    instancing: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct LightRef {
    light: usize,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Mesh {
    name: String,
    primitives: Vec<Primitive>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Primitive {
    attributes: Attributes,
    indices: Option<usize>,
    material: Option<usize>,
    mode: Option<u32>,
    targets: Vec<serde::de::IgnoredAny>,
    extensions: BTreeMap<String, serde::de::IgnoredAny>,
    extras: Value,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "UPPERCASE")]
struct Attributes {
    position: Option<usize>,
    normal: Option<usize>,
    texcoord_0: Option<usize>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Accessor {
    buffer_view: Option<usize>,
    byte_offset: usize,
    component_type: u32,
    normalized: bool,
    count: usize,
    #[serde(rename = "type")]
    kind: String,
    sparse: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct View {
    buffer: usize,
    byte_offset: usize,
    byte_length: usize,
    byte_stride: Option<usize>,
    extensions: BTreeMap<String, serde::de::IgnoredAny>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Buffer {
    uri: Option<String>,
    byte_length: usize,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Material {
    name: String,
    pbr_metallic_roughness: Pbr,
    emissive_factor: Option<[f32; 3]>,
    alpha_mode: String,
    extensions: MaterialExt,
    extras: Value,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Pbr {
    base_color_factor: [f32; 4],
    metallic_factor: f32,
    roughness_factor: f32,
}

impl Default for Pbr {
    fn default() -> Self {
        Pbr { base_color_factor: [1.0; 4], metallic_factor: 1.0, roughness_factor: 1.0 }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct MaterialExt {
    #[serde(rename = "KHR_materials_transmission")]
    transmission: Factor,
    #[serde(rename = "KHR_materials_ior")]
    ior: Factor,
    #[serde(rename = "KHR_materials_clearcoat")]
    clearcoat: Factor,
    #[serde(rename = "KHR_materials_emissive_strength")]
    emissive: Factor,
}

/// The number of a one-number material extension.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Factor {
    #[serde(alias = "transmissionFactor", alias = "ior", alias = "clearcoatFactor", alias = "emissiveStrength")]
    value: Option<f32>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Camera {
    perspective: Option<Perspective>,
    orthographic: Option<Orthographic>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Perspective {
    yfov: f64,
    aspect_ratio: Option<f64>,
}

#[derive(Deserialize)]
struct Orthographic {
    xmag: f64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DocExt {
    #[serde(rename = "KHR_lights_punctual")]
    lights: Lights,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Lights {
    lights: Vec<Light>,
}

#[derive(Deserialize)]
#[serde(default)]
struct Light {
    #[serde(rename = "type")]
    kind: String,
    color: [f32; 3],
    intensity: f64,
    spot: Spot,
}

impl Default for Light {
    fn default() -> Self {
        Light { kind: String::new(), color: [1.0; 3], intensity: 1.0, spot: Spot::default() }
    }
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Spot {
    inner_cone_angle: f64,
    outer_cone_angle: f64,
}

impl Default for Spot {
    fn default() -> Self {
        Spot { inner_cone_angle: 0.0, outer_cone_angle: std::f64::consts::FRAC_PI_4 }
    }
}

/// The definition of a BidCad light in `extras`.
#[derive(Deserialize)]
struct OwnLight {
    kind: LightKind,
    power: f64,
    color: [f32; 3],
    size: [f64; 2],
    angle: f64,
    blend: f64,
}

#[derive(Deserialize)]
struct OwnCamera {
    fov: f64,
    ortho: f64,
    exposure: f64,
}

fn damaged(what: impl std::fmt::Display) -> IoError {
    IoError::read(ReadError::Damaged, format!("The glTF file is damaged: {what}."))
}

fn refused(what: impl std::fmt::Display) -> IoError {
    IoError::read(ReadError::UnsupportedType, format!("BidCad cannot read this glTF file: {what}."))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_le_bytes)
}

/// The JSON and binary chunks of a GLB file.
fn chunks(bytes: &[u8]) -> Result<(&[u8], &[u8])> {
    if u32_at(bytes, 4) != Some(2) {
        return Err(refused("only glTF version 2 is supported"));
    }
    let cut = || IoError::read(ReadError::Truncated, "The GLB file stops before its end: it may be an incomplete copy.");
    let total = u32_at(bytes, 8).and_then(|n| usize::try_from(n).ok()).ok_or_else(cut)?;
    let bytes = bytes.get(..total).ok_or_else(cut)?;
    let (mut json, mut bin): (Option<&[u8]>, Option<&[u8]>) = (None, None);
    let mut at = 12usize;
    while let (Some(len), Some(kind)) = (u32_at(bytes, at), at.checked_add(4).and_then(|k| bytes.get(k..k.checked_add(4)?))) {
        let len = usize::try_from(len).map_err(|_| cut())?;
        let start = at.checked_add(8).ok_or_else(cut)?;
        let end = start.checked_add(len).ok_or_else(cut)?;
        let data = bytes.get(start..end).ok_or_else(cut)?;
        match kind {
            b"JSON" => json = json.or(Some(data)),
            b"BIN\0" => bin = bin.or(Some(data)),
            _ => {}
        }
        // Chunks are padded to multiples of four.
        at = end.checked_next_multiple_of(4).ok_or_else(cut)?;
    }
    Ok((json.ok_or_else(|| damaged("it has no JSON part"))?, bin.unwrap_or(&[])))
}

/// Bytes of base64 text (RFC 4648), padded or not.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The buffers of a document: the GLB's binary chunk or embedded data.
fn buffers<'a>(doc: &Gltf, bin: &'a [u8]) -> Result<Vec<std::borrow::Cow<'a, [u8]>>> {
    let mut out = Vec::new();
    for (i, b) in doc.buffers.iter().enumerate() {
        let data = match &b.uri {
            None if i == 0 => std::borrow::Cow::Borrowed(bin),
            None => return Err(damaged(format_args!("buffer {i} has no data"))),
            Some(uri) => {
                let Some(rest) = uri.strip_prefix("data:") else {
                    return Err(refused("its geometry is in a separate file; save it as GLB, or with embedded buffers"));
                };
                let text = rest.split_once(";base64,").map(|(_, t)| t).ok_or_else(|| damaged(format_args!("buffer {i} is not base64")))?;
                std::borrow::Cow::Owned(base64(text).ok_or_else(|| damaged(format_args!("buffer {i} is not base64")))?)
            }
        };
        if data.len() < b.byte_length {
            return Err(damaged(format_args!("buffer {i} is shorter than it says")));
        }
        out.push(data);
    }
    Ok(out)
}

/// The values of an accessor, checked to lie inside its buffer.
struct Data<'a> {
    bytes: &'a [u8],
    stride: usize,
    /// Bytes of one number.
    size: usize,
    component: u32,
    normalized: bool,
    count: usize,
}

impl<'a> Data<'a> {
    fn new(doc: &Gltf, buffers: &'a [std::borrow::Cow<'a, [u8]>], index: usize, kind: &str, components: usize) -> Result<Self> {
        let bad = |what: &str| damaged(format_args!("accessor {index} {what}"));
        let a = doc.accessors.get(index).ok_or_else(|| bad("does not exist"))?;
        if a.sparse.is_some() {
            return Err(refused("it uses sparse accessors; export it again without them"));
        }
        if a.kind != kind {
            return Err(bad("has the wrong type"));
        }
        let size = match a.component_type {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(bad("has an unknown number type")),
        };
        let view = a.buffer_view.and_then(|v| doc.buffer_views.get(v)).ok_or_else(|| bad("has no data"))?;
        if view.extensions.keys().any(|k| k.contains("compression")) {
            return Err(refused("its geometry is compressed; export it again without compression"));
        }
        let whole = buffers.get(view.buffer).ok_or_else(|| bad("has no buffer"))?;
        let end = view.byte_offset.checked_add(view.byte_length).ok_or_else(|| bad("is out of range"))?;
        let bytes = whole.get(view.byte_offset..end).and_then(|b| b.get(a.byte_offset..)).ok_or_else(|| bad("is out of range"))?;
        let element = size * components;
        let stride = view.byte_stride.filter(|s| *s > 0).unwrap_or(element);
        let need = a.count.checked_sub(1).and_then(|n| n.checked_mul(stride)).and_then(|n| n.checked_add(element));
        if stride < element || a.count > 0 && need.is_none_or(|n| n > bytes.len()) {
            return Err(bad("is out of range"));
        }
        Ok(Data { bytes, stride, size, component: a.component_type, normalized: a.normalized, count: a.count })
    }

    fn raw(&self, i: usize, k: usize) -> Option<&'a [u8]> {
        let at = i.checked_mul(self.stride)?.checked_add(k * self.size)?;
        self.bytes.get(at..at.checked_add(self.size)?)
    }

    fn index(&self, i: usize) -> Option<u32> {
        let b = self.raw(i, 0)?;
        match (self.component, b) {
            (5121, [a]) => Some(u32::from(*a)),
            (5123, [a, b]) => Some(u32::from(u16::from_le_bytes([*a, *b]))),
            (5125, [a, b, c, d]) => Some(u32::from_le_bytes([*a, *b, *c, *d])),
            _ => None,
        }
    }

    /// Element `i` as finite numbers (whole numbers are scaled to 0..1 or -1..1 when normalized).
    fn vector<const N: usize>(&self, i: usize) -> Option<[f32; N]> {
        let mut out = [0.0f32; N];
        for (k, v) in out.iter_mut().enumerate() {
            let (value, top) = match (self.component, self.raw(i, k)?) {
                (5126, [a, b, c, d]) => (f32::from_le_bytes([*a, *b, *c, *d]), 1.0),
                (5120, [a]) => (f32::from(i8::from_le_bytes([*a])), 127.0),
                (5121, [a]) => (f32::from(*a), 255.0),
                (5122, [a, b]) => (f32::from(i16::from_le_bytes([*a, *b])), 32767.0),
                (5123, [a, b]) => (f32::from(u16::from_le_bytes([*a, *b])), 65535.0),
                _ => return None,
            };
            *v = if self.normalized { (value / top).max(-1.0) } else { value };
        }
        out.iter().all(|v| v.is_finite()).then_some(out)
    }
}

/// The triangles of a primitive with only the vertices they use; `None` when it has none.
/// `left` counts down the triangles the file may still have.
fn primitive(doc: &Gltf, buffers: &[std::borrow::Cow<[u8]>], p: &Primitive, scale: f32, left: &mut usize) -> Result<Option<MeshData3d>> {
    if p.extensions.keys().any(|k| k.contains("compression")) {
        return Err(refused("its geometry is compressed; export it again without compression"));
    }
    let Some(position) = p.attributes.position else { return Ok(None) };
    let position = Data::new(doc, buffers, position, "VEC3", 3)?;
    let normal = p.attributes.normal.map(|a| Data::new(doc, buffers, a, "VEC3", 3)).transpose()?;
    let uv = p.attributes.texcoord_0.map(|a| Data::new(doc, buffers, a, "VEC2", 2)).transpose()?;
    let index = p.indices.map(|a| Data::new(doc, buffers, a, "SCALAR", 1)).transpose()?;
    let corners = index.as_ref().map_or(position.count, |i| i.count);
    *left = left.checked_sub(corners / 3).ok_or_else(too_many_triangles)?;
    let mut out = MeshData3d::default();
    let mut seen: HashMap<u32, u32> = HashMap::new();
    let (mut normals, mut uvs) = (normal.is_some(), uv.is_some());
    for t in 0..corners / 3 {
        let mut tri = [0u32; 3];
        for (k, corner) in tri.iter_mut().enumerate() {
            let at = t * 3 + k;
            let v = match &index {
                Some(i) => i.index(at),
                None => u32::try_from(at).ok(),
            };
            let v = v.ok_or_else(|| damaged("the triangles have an unknown number type"))?;
            *corner = match seen.get(&v) {
                Some(n) => *n,
                None => {
                    let i = usize::try_from(v)
                        .ok()
                        .filter(|i| *i < position.count)
                        .ok_or_else(|| damaged("a triangle uses a vertex that does not exist"))?;
                    let point = position.vector::<3>(i).map(|p| p.map(|c| c * scale)).filter(|p| p.iter().all(|c| c.is_finite()));
                    out.points.push(point.ok_or_else(|| damaged("a vertex is not a finite number"))?);
                    // Normals and texture coordinates are kept only when every vertex has one.
                    match normal.as_ref().and_then(|n| n.vector::<3>(i)) {
                        Some(n) if normals => out.normals.push(n),
                        _ => normals = false,
                    }
                    match uv.as_ref().and_then(|t| t.vector::<2>(i)) {
                        Some(t) if uvs => out.uvs.push([t[0], -t[1]]),
                        _ => uvs = false,
                    }
                    let n = u32::try_from(seen.len()).map_err(|_| too_many_triangles())?;
                    seen.insert(v, n);
                    n
                }
            };
        }
        out.triangles.push(tri);
    }
    if !normals {
        out.normals = Vec::new();
    }
    if !uvs {
        out.uvs = Vec::new();
    }
    Ok((!out.triangles.is_empty()).then_some(out))
}

/// A node's own transform.
fn local(n: &Node) -> Mat4 {
    if let Some(m) = n.matrix {
        let at = |r: usize, c: usize| m.get(c * 4 + r).copied().unwrap_or(0.0);
        return Mat4 { m: std::array::from_fn(|r| std::array::from_fn(|c| at(r, c))) };
    }
    let [tx, ty, tz] = n.translation.unwrap_or_default();
    let [x, y, z, w] = n.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let l = x.hypot(y).hypot(z).hypot(w);
    let [x, y, z, w] = if l.is_finite() && l > 0.0 { [x / l, y / l, z / l, w / l] } else { [0.0, 0.0, 0.0, 1.0] };
    let [sx, sy, sz] = n.scale.unwrap_or([1.0; 3]);
    // Rotation matrix of a unit quaternion, its columns scaled.
    Mat4 {
        m: [
            [(1.0 - 2.0 * (y * y + z * z)) * sx, 2.0 * (x * y - z * w) * sy, 2.0 * (x * z + y * w) * sz, tx],
            [2.0 * (x * y + z * w) * sx, (1.0 - 2.0 * (x * x + z * z)) * sy, 2.0 * (y * z - x * w) * sz, ty],
            [2.0 * (x * z - y * w) * sx, 2.0 * (y * z + x * w) * sy, (1.0 - 2.0 * (x * x + y * y)) * sz, tz],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

/// A material of the file. `own`: written by BidCad, which keeps the exact one in `extras`.
fn material(m: &Material, own: bool) -> Material3d {
    if own && let Some(exact) = m.extras.get("bidcad_material").and_then(|v| Material3d::deserialize(v).ok()) {
        return clean_material(exact);
    }
    let pbr = &m.pbr_metallic_roughness;
    let [r, g, b, a] = pbr.base_color_factor;
    let emission = m.emissive_factor.unwrap_or_default();
    let d = Material3d::default();
    clean_material(Material3d {
        color: [r, g, b].map(to_srgb),
        roughness: pbr.roughness_factor,
        metallic: pbr.metallic_factor,
        opacity: if m.alpha_mode == "BLEND" { a } else { 1.0 },
        transmission: m.extensions.transmission.value.unwrap_or(0.0),
        ior: m.extensions.ior.value.unwrap_or(1.5),
        clearcoat: m.extensions.clearcoat.value.unwrap_or(0.0),
        emission: emission.map(to_srgb),
        emission_strength: if emission.iter().any(|v| *v > 0.0) { m.extensions.emissive.value.unwrap_or(1.0) } else { 0.0 },
        ..d
    })
}

/// A light of the file, from its exact definition or from photometric units.
fn light(l: &Light, extras: Option<&Value>, unit: f64) -> Shape3d {
    let ok = |v: f64| v.is_finite();
    if let Some(o) = extras.and_then(|v| OwnLight::deserialize(v).ok())
        && [o.power, o.size[0], o.size[1], o.angle, o.blend].into_iter().all(ok)
        && o.color.iter().all(|c| c.is_finite())
    {
        return Shape3d::Light {
            kind: o.kind,
            power: o.power,
            color: o.color,
            size: Vec2::new(o.size[0], o.size[1]) * unit,
            angle: o.angle,
            blend: o.blend,
        };
    }
    let flux = l.intensity / super::glb::LUMENS_PER_WATT;
    let sphere = 4.0 * std::f64::consts::PI;
    let (kind, power) = match l.kind.as_str() {
        "directional" => (LightKind::Sun, flux),
        "spot" => {
            let outer = l.spot.outer_cone_angle.clamp(1e-3, std::f64::consts::FRAC_PI_2);
            (LightKind::Spot, flux * sphere * super::glb::cone_share(l.spot.inner_cone_angle.clamp(0.0, outer), outer))
        }
        _ => (LightKind::Point, flux * sphere),
    };
    let outer = l.spot.outer_cone_angle.clamp(1e-3, std::f64::consts::FRAC_PI_2);
    let spot = kind == LightKind::Spot;
    Shape3d::Light {
        kind,
        power: power.max(0.0),
        color: l.color.map(|c| if c.is_finite() { c.max(0.0) } else { 1.0 }),
        size: Vec2::ZERO,
        angle: if spot { outer * 2.0 } else { 0.0 },
        blend: if spot { (1.0 - l.spot.inner_cone_angle / outer).clamp(0.0, 1.0) } else { 0.0 },
    }
}

fn camera(c: &Camera, extras: Option<&Value>, unit: f64) -> Option<Shape3d> {
    if let Some(o) = extras.and_then(|v| OwnCamera::deserialize(v).ok())
        && [o.fov, o.ortho, o.exposure].iter().all(|v| v.is_finite())
    {
        return Some(Shape3d::Camera { fov: o.fov, ortho: o.ortho * unit, exposure: o.exposure });
    }
    if let Some(o) = &c.orthographic {
        return (o.xmag.is_finite() && o.xmag > 0.0).then_some(Shape3d::Camera { fov: 1.0, ortho: o.xmag * 2.0 * unit, exposure: 1.0 });
    }
    let p = c.perspective.as_ref()?;
    let aspect = p.aspect_ratio.filter(|a| a.is_finite() && *a > 0.0).unwrap_or(16.0 / 9.0);
    let fov = 2.0 * ((p.yfov / 2.0).tan() * aspect).atan();
    (fov.is_finite() && fov > 0.0).then_some(Shape3d::Camera { fov, ortho: 0.0, exposure: 1.0 })
}

/// What the reader keeps while it walks the nodes.
struct Reader<'a> {
    doc: &'a Gltf,
    buffers: Vec<std::borrow::Cow<'a, [u8]>>,
    own: bool,
    scale: f64,
    /// Material names by index, and the index of the names in use.
    names: Vec<String>,
    /// Primitives already read.
    meshes: HashMap<(usize, usize), Option<Arc<MeshData3d>>>,
    left: usize,
    lines: usize,
    far: usize,
    out: Imported,
}

impl Reader<'_> {
    fn push(&mut self, m: Model3d, layer: String) -> Result<()> {
        if self.out.objects.len() >= MAX_IMPORT_OBJECTS {
            return Err(too_many_objects());
        }
        self.out.objects.push(m);
        self.out.layers.push(layer);
        Ok(())
    }

    /// The objects of one node, placed by `world` (file axes and units already turned into the
    /// drawing's).
    fn node(&mut self, n: &Node, world: &Mat4, fallback: &str) -> Result<()> {
        let extras = n.extras.as_object().filter(|_| self.own);
        let text = |key: &str| extras.and_then(|e| e.get(key)).and_then(Value::as_str).map(str::to_string).unwrap_or_default();
        // The sun and ground of the scene settings are not objects.
        if !text("bidcad_role").is_empty() {
            return Ok(());
        }
        if let Some(t) = extras.and_then(|e| e.get("bidcad_tour")) {
            if let Some(m) = tour_of(t, &clean_text(&n.name), world, self.scale) {
                self.push(m, bidcad_scene::plan::CAMERA_LAYER.to_string())?;
            }
            return Ok(());
        }
        let light_ref = n.extensions.light.as_ref();
        if n.mesh.is_none() && n.camera.is_none() && light_ref.is_none() {
            return Ok(());
        }
        let origin = world.apply(Vec3::ZERO);
        if !is_finite(world) || [origin.x, origin.y, origin.z].iter().any(|v| v.abs() > bidcad_geom::MAX_COORD) {
            self.far += 1;
            return Ok(());
        }
        let layer = clean_text(&text("bidcad_layer"));
        let doc = self.doc;
        let name = clean_text(&n.name);
        if let Some(l) = light_ref {
            let l = doc.extensions.lights.lights.get(l.light).ok_or_else(|| damaged("a light does not exist"))?;
            let shape = light(l, extras.and_then(|e| e.get("bidcad_light")), self.scale);
            let name = if name.is_empty() { "Light".to_string() } else { name.clone() };
            self.push(Model3d { placement: *world, ..Model3d::new(name, Category3d::Lighting, shape) }, layer.clone())?;
        }
        if let Some(c) = n.camera {
            let c = doc.cameras.get(c).ok_or_else(|| damaged("a camera does not exist"))?;
            if let Some(shape) = camera(c, extras.and_then(|e| e.get("bidcad_camera")), self.scale) {
                let name = if name.is_empty() { "Camera".to_string() } else { name.clone() };
                self.push(Model3d { placement: *world, ..Model3d::new(name, Category3d::Generic, shape) }, layer.clone())?;
            }
        }
        let Some(mi) = n.mesh else { return Ok(()) };
        let mesh = doc.meshes.get(mi).ok_or_else(|| damaged("a mesh does not exist"))?;
        let category = extras.and_then(|e| e.get("bidcad_category")).and_then(|v| Category3d::deserialize(v).ok()).unwrap_or_default();
        let info = extras.and_then(|e| e.get("bidcad_info")).and_then(|v| BTreeMap::deserialize(v).ok()).unwrap_or_default();
        let base = [name, clean_text(&mesh.name)].into_iter().find(|n| !n.is_empty()).unwrap_or_else(|| fallback.to_string());
        let several = mesh.primitives.iter().filter(|p| p.mode.unwrap_or(4) == 4).count() > 1;
        for (pi, p) in mesh.primitives.iter().enumerate() {
            // Triangle lists only (mode 4, also the default).
            if p.mode.unwrap_or(4) != 4 {
                self.lines += 1;
                continue;
            }
            let data = match self.meshes.get(&(mi, pi)) {
                Some(d) => d.clone(),
                None => {
                    let d = primitive(doc, &self.buffers, p, self.scale as f32, &mut self.left)?.map(Arc::new);
                    self.meshes.insert((mi, pi), d.clone());
                    d
                }
            };
            let Some(data) = data else { continue };
            let material = p.material.and_then(|m| self.names.get(m)).cloned().unwrap_or_default();
            let part = p.extras.get("bidcad_part").and_then(Value::as_str).filter(|_| self.own).map(clean_text).filter(|s| !s.is_empty());
            let name = match part {
                Some(part) => format!("{base} ({part})"),
                None if several && !material.is_empty() => format!("{base} ({material})"),
                None => base.clone(),
            };
            let object = Model3d { category, info: BTreeMap::clone(&info), ..mesh_object(name, data, *world, material) };
            self.push(object, layer.clone())?;
        }
        Ok(())
    }
}

/// Read a GLB or glTF file (see the module comment).
pub fn read_gltf(bytes: &[u8], opts: &ImportOptions) -> Result<Imported> {
    check_import(bytes)?;
    let scale = import_scale(opts, 1.0)?;
    let (json, bin) = if bytes.starts_with(b"glTF") { chunks(bytes)? } else { (bytes, [].as_slice()) };
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json);
    if !json.trim_ascii_start().starts_with(b"{") {
        return Err(IoError::read(ReadError::NotDrawing, "The file is not a glTF model."));
    }
    let doc: Gltf = serde_json::from_slice(json).map_err(|e| {
        damaged(format_args!("{} at line {} of its description", if e.is_eof() { "it stops" } else { "there is an error" }, e.line()))
    })?;
    if !doc.asset.version.starts_with("2.") {
        return Err(refused("only glTF version 2 is supported"));
    }
    if let Some(e) = doc.extensions_required.iter().find(|e| !e.starts_with("KHR_materials_") && !KNOWN_REQUIRED.contains(&e.as_str())) {
        return Err(if e.contains("compression") {
            refused("its geometry is compressed; export it again without compression")
        } else {
            refused(format_args!("it needs the extension {}", clean_text(e)))
        });
    }
    let own = doc.asset.generator == GENERATOR;
    let mut taken = HashSet::new();
    let mut materials: Vec<Material3d> = Vec::new();
    for (i, m) in doc.materials.iter().enumerate() {
        let name = unique_name(&m.name, &format!("Material {}", i + 1), &mut taken);
        materials.push(Material3d { name, ..material(m, own) });
    }
    let mut r = Reader {
        buffers: buffers(&doc, bin)?,
        doc: &doc,
        own,
        scale,
        names: materials.iter().map(|m| m.name.clone()).collect(),
        meshes: HashMap::new(),
        left: MAX_MESH_TRIANGLES,
        lines: 0,
        far: 0,
        out: Imported::default(),
    };
    let roots: Vec<usize> = match doc.scenes.get(doc.scene.unwrap_or(0)) {
        Some(s) => s.nodes.clone(),
        None => {
            let children: HashSet<usize> = doc.nodes.iter().flat_map(|n| n.children.iter().copied()).collect();
            (0..doc.nodes.len()).filter(|i| !children.contains(i)).collect()
        }
    };
    let up = opts.up.unwrap_or(UpAxis::Y).into_bidcad();
    let fallback = clean_text(&opts.name);
    // Depth first, in file order. Every node has one parent: meeting one twice is a loop or a
    // shared child, and neither is allowed.
    let mut visited = vec![false; doc.nodes.len()];
    let mut stack: Vec<(usize, Mat4, usize)> = roots.into_iter().rev().map(|n| (n, up, 0)).collect();
    while let Some((i, parent, depth)) = stack.pop() {
        let (Some(n), Some(seen)) = (doc.nodes.get(i), visited.get_mut(i)) else { return Err(damaged("a node does not exist")) };
        if std::mem::replace(seen, true) {
            return Err(damaged("its nodes form a loop"));
        }
        if depth >= MAX_NODE_DEPTH {
            return Err(damaged("its nodes are nested too deeply"));
        }
        let turned = parent.mul(&local(n));
        // Points are stored in drawing units, so only the position is scaled.
        let mut world = turned;
        for row in world.m.iter_mut().take(3) {
            row[3] *= scale;
        }
        r.node(n, &world, &fallback)?;
        if stack.len() + n.children.len() > doc.nodes.len() {
            return Err(damaged("its nodes form a loop"));
        }
        stack.extend(n.children.iter().rev().map(|c| (*c, turned, depth + 1)));
    }
    let mut out = r.out;
    let used: HashSet<&str> = out.objects.iter().map(|o| o.material.as_str()).collect();
    materials.retain(|m| used.contains(m.name.as_str()));
    out.materials = materials;
    let mut note = |yes: bool, text: String| {
        if yes {
            out.notes.push(text);
        }
    };
    note(!own && !doc.textures.is_empty(), "Texture images were not imported: materials have their plain colours.".into());
    note(
        !own && (!doc.skins.is_empty() || !doc.animations.is_empty()),
        "Skeletons and animations were not imported: objects are in their resting position.".into(),
    );
    note(doc.meshes.iter().flat_map(|m| &m.primitives).any(|p| !p.targets.is_empty()), "Morph shapes were not imported.".into());
    note(doc.nodes.iter().any(|n| n.extensions.instancing.is_some()), "Only one copy of each instanced mesh was imported.".into());
    note(r.lines > 0, format!("{} sets of points, lines or triangle strips were not imported.", r.lines));
    note(r.far > 0, format!("{} objects were not imported: they lie too far away or have damaged positions.", r.far));
    Ok(out)
}
