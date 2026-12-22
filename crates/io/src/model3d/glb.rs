//! A scene as a binary glTF 2.0 file (Khronos glTF 2.0 specification, GLB container).
//!
//! The scene stays in metres and +Z up below one root node that turns it to glTF's +Y up.
//! Objects hang from a node per layer and, inside it, one per category; objects that share a mesh
//! share it in the file. Texture coordinates stay in metres: `KHR_texture_transform` divides them
//! by the size of a pattern repeat. glTF measures v downwards, so v is written negated.
//!
//! What glTF has no field for goes in `extras`, all keys starting with `bidcad_`: on objects the
//! handle, layer, category and schedule data; on lights and cameras their exact definition; on
//! materials the BidCad material.

use std::collections::{BTreeMap, HashMap};

use bidcad_doc::{Category3d, Handle, LightKind, Material3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::{Scene, SceneCamera, SceneLight, SceneMesh};
use serde_json::{Map, Value, json};

use super::{
    BakedTextures, GROUND_GAP, InfoOf, NormalMap, TexturesOf, UpAxis, clean_material, columns, diagonal, is_finite, mesh_parts, mirrors, to_linear,
    unit, vec3,
};
use crate::{IoError, Result};

/// Lumens in a watt of light (the photopic peak, what `KHR_lights_punctual` readers assume).
pub const LUMENS_PER_WATT: f64 = 683.0;
/// Light of a clear day's sun on a surface facing it, W/m², in the scale lamps of a scene are
/// given in. Much less than the real sun, as renderers expect: a sunlit room and its lamps are
/// both visible at one exposure.
pub const CLEAR_SUN: f64 = 4.0;

/// Accessor component types and buffer view targets (glTF 2.0, 5.1.3 and 5.11.4).
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// What [`write_glb`] adds to the scene.
#[derive(Clone, Copy, Default)]
pub struct GlbOptions<'a> {
    /// Name of the scene and its root node; "Model" when empty.
    pub name: &'a str,
    /// Images of materials with a pattern; without it they are plain.
    pub textures: Option<TexturesOf<'a>>,
    /// Schedule data of the objects.
    pub info: Option<InfoOf<'a>>,
    /// Also write the daylight sun of the scene settings as a light.
    pub sun: bool,
    /// Also write the ground of the scene settings, as a large flat square.
    pub ground: bool,
}

/// The JSON lists and the binary buffer of the file being written.
#[derive(Default)]
struct Glb {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    nodes: Vec<Value>,
    meshes: Vec<Value>,
    materials: Vec<Value>,
    textures: Vec<Value>,
    images: Vec<Value>,
    lights: Vec<Value>,
    cameras: Vec<Value>,
    extensions: std::collections::BTreeSet<&'static str>,
}

impl Glb {
    /// A buffer view of `bytes`, starting on a multiple of four.
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let mut v = json!({"buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len()});
        if let (Some(t), Some(o)) = (target, v.as_object_mut()) {
            o.insert("target".into(), json!(t));
        }
        self.bin.extend_from_slice(bytes);
        self.views.push(v);
        self.views.len() - 1
    }

    fn accessor(&mut self, v: Value) -> usize {
        self.accessors.push(v);
        self.accessors.len() - 1
    }

    /// Vertex data with `N` numbers per vertex; `bounds` adds the lowest and highest values.
    fn floats<const N: usize>(&mut self, data: &[[f32; N]], bounds: bool) -> usize {
        let bytes: Vec<u8> = data.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes, Some(ARRAY_BUFFER));
        let mut a = json!({"bufferView": view, "componentType": FLOAT, "count": data.len(), "type": format!("VEC{N}")});
        if bounds && let Some(o) = a.as_object_mut() {
            let pick = |f: fn(f32, f32) -> f32| -> Vec<f32> { (0..N).map(|k| data.iter().map(|v| v[k]).reduce(f).unwrap_or(0.0)).collect() };
            o.insert("min".into(), json!(pick(f32::min)));
            o.insert("max".into(), json!(pick(f32::max)));
        }
        self.accessor(a)
    }

    fn node(&mut self, v: Value) -> usize {
        self.nodes.push(v);
        self.nodes.len() - 1
    }

    /// A node of the hierarchy that holds others.
    fn group(&mut self, name: &str, what: &str, children: Vec<usize>) -> usize {
        self.node(json!({"name": name, "children": children, "extras": {"bidcad_group": what}}))
    }

    /// The mesh in the file, with one primitive per part; `None` when nothing of it can be drawn.
    /// `place` moves the vertices themselves.
    fn mesh(&mut self, mesh: &SceneMesh, name: &str, materials: usize, place: Option<&Mat4>) -> Option<usize> {
        let parts = mesh_parts(mesh);
        if parts.is_empty() {
            return None;
        }
        let n = mesh.positions.len();
        let fix = |p: [f32; 3]| p.map(|v| if v.is_finite() { v } else { 0.0 });
        let mut positions: Vec<[f32; 3]> = mesh.positions.iter().map(|p| fix(*p)).collect();
        let mut normals: Vec<[f32; 3]> =
            if mesh.normals.len() == n { mesh.normals.iter().map(|v| unit(vec3(fix(*v)))).collect() } else { Vec::new() };
        let mut flip = false;
        if let Some(m) = place {
            positions.iter_mut().for_each(|p| *p = to_f32(m.apply(vec3(*p))));
            let turn = NormalMap::new(m);
            normals.iter_mut().for_each(|v| *v = turn.apply(*v));
            flip = mirrors(m);
        }
        let mut attributes = Map::new();
        attributes.insert("POSITION".into(), json!(self.floats(&positions, true)));
        if !normals.is_empty() {
            attributes.insert("NORMAL".into(), json!(self.floats(&normals, false)));
        }
        if mesh.uvs.len() == n {
            let uvs: Vec<[f32; 2]> = mesh.uvs.iter().map(|t| [t[0], -t[1]].map(|v| if v.is_finite() { v } else { 0.0 })).collect();
            attributes.insert("TEXCOORD_0".into(), json!(self.floats(&uvs, false)));
        }
        let index: Vec<u8> =
            parts.iter().flat_map(|(_, _, t)| t).flat_map(|t| if flip { [t[0], t[2], t[1]] } else { *t }).flat_map(u32::to_le_bytes).collect();
        let view = self.view(&index, Some(ELEMENT_ARRAY_BUFFER));
        let mut offset = 0usize;
        let mut primitives = Vec::new();
        for (part, material, tris) in &parts {
            let count = tris.len() * 3;
            let a = self.accessor(json!({"bufferView": view, "byteOffset": offset, "componentType": UNSIGNED_INT, "count": count, "type": "SCALAR"}));
            offset += count * 4;
            let mut p = json!({"attributes": attributes, "indices": a, "mode": 4});
            if let Some(o) = p.as_object_mut() {
                if let Some(m) = material.and_then(|m| usize::try_from(m).ok()).filter(|m| *m < materials) {
                    o.insert("material".into(), json!(m));
                }
                if !part.is_empty() {
                    o.insert("extras".into(), json!({"bidcad_part": part}));
                }
            }
            primitives.push(p);
        }
        self.meshes.push(json!({"name": name, "primitives": primitives}));
        Some(self.meshes.len() - 1)
    }

    /// A texture reference to `img`, repeating every `size` metres.
    fn texture(&mut self, img: &super::Image, name: &str, size: [f32; 2]) -> Option<Value> {
        let png = img.to_png()?;
        let view = self.view(&png, None);
        self.images.push(json!({"name": name, "bufferView": view, "mimeType": "image/png"}));
        self.textures.push(json!({"sampler": 0, "source": self.images.len() - 1}));
        let scale = size.map(|s| if s.is_finite() && s > 1e-6 { 1.0 / s } else { 1.0 });
        self.extensions.insert("KHR_texture_transform");
        Some(json!({"index": self.textures.len() - 1, "extensions": {"KHR_texture_transform": {"scale": scale}}}))
    }

    /// A material as metallic-roughness with the extensions its values need.
    fn material(&mut self, m: &Material3d, baked: Option<&BakedTextures>) {
        let m = &clean_material(m.clone());
        let mut pbr = Map::new();
        let linear = |c: [f32; 3]| c.map(to_linear);
        let [r, g, b] = linear(m.color);
        let color = baked.and_then(|t| self.texture(t.color.as_ref()?, &format!("{} color", m.name), t.size));
        let surface = baked.and_then(|t| self.texture(t.surface.as_ref()?, &format!("{} surface", m.name), t.size));
        let normal = baked.and_then(|t| self.texture(t.normal.as_ref()?, &format!("{} normal", m.name), t.size));
        let factor = if color.is_some() { [1.0, 1.0, 1.0, m.opacity] } else { [r, g, b, m.opacity] };
        pbr.insert("baseColorFactor".into(), json!(factor));
        pbr.insert("metallicFactor".into(), json!(if surface.is_some() { 1.0 } else { m.metallic }));
        pbr.insert("roughnessFactor".into(), json!(if surface.is_some() { 1.0 } else { m.roughness }));
        if let Some(t) = color {
            pbr.insert("baseColorTexture".into(), t);
        }
        if let Some(t) = surface {
            pbr.insert("metallicRoughnessTexture".into(), t);
        }
        let mut ext = Map::new();
        let mut add = |name: &'static str, v: Value| {
            self.extensions.insert(name);
            ext.insert(name.into(), v);
        };
        if m.transmission > 0.0 {
            add("KHR_materials_transmission", json!({"transmissionFactor": m.transmission}));
        }
        // glTF's own index of refraction is 1.5.
        if (m.ior - 1.5).abs() > 1e-6 && m.ior >= 1.0 {
            add("KHR_materials_ior", json!({"ior": m.ior}));
        }
        if m.clearcoat > 0.0 {
            add("KHR_materials_clearcoat", json!({"clearcoatFactor": m.clearcoat, "clearcoatRoughnessFactor": 0.03}));
        }
        let glows = m.emission_strength > 0.0 && m.emission.iter().any(|v| *v > 0.0);
        if glows {
            add("KHR_materials_emissive_strength", json!({"emissiveStrength": m.emission_strength}));
        }
        let mut v = json!({
            "name": m.name,
            "pbrMetallicRoughness": pbr,
            "alphaMode": if m.opacity < 1.0 { "BLEND" } else { "OPAQUE" },
            "doubleSided": true,
            "extras": {"bidcad_material": m},
        });
        if let Some(o) = v.as_object_mut() {
            if glows {
                o.insert("emissiveFactor".into(), json!(linear(m.emission)));
            }
            if let Some(t) = normal {
                o.insert("normalTexture".into(), t);
            }
            if !ext.is_empty() {
                o.insert("extensions".into(), Value::Object(ext));
            }
        }
        self.materials.push(v);
    }

    /// A light node. Its intensity is photometric (candela, or lux for the sun); a rectangle, which
    /// `KHR_lights_punctual` does not have, becomes a wide spot of the same brightness ahead.
    fn light(&mut self, l: &SceneLight) -> usize {
        let power = Some(l.power).filter(|p| p.is_finite() && *p > 0.0).unwrap_or(0.0);
        let color = l.color.map(|c| if c.is_finite() { c.max(0.0) } else { 0.0 });
        // Colours of the extension stay within 0..1: a brighter one is more intensity.
        let peak = color.iter().copied().fold(0.0f32, f32::max);
        let over = if peak > 1.0 { peak } else { 1.0 };
        let lumens = power * LUMENS_PER_WATT * f64::from(over);
        let candela = lumens / (4.0 * std::f64::consts::PI);
        let half = std::f64::consts::FRAC_PI_2;
        let (kind, intensity, spot) = match l.kind {
            LightKind::Point => ("point", candela, None),
            LightKind::Sun => ("directional", lumens, None),
            LightKind::Spot => {
                let outer = Some(l.angle / 2.0).filter(|a| a.is_finite() && *a > 0.0).unwrap_or(half / 2.0).min(half);
                let soft = Some(l.blend).filter(|b| b.is_finite()).unwrap_or(0.0).clamp(0.001, 1.0);
                ("spot", candela, Some((outer * (1.0 - soft), outer)))
            }
            // A flat emitter gives power / π per steradian straight ahead.
            LightKind::Area => ("spot", lumens / std::f64::consts::PI, Some((0.0, half))),
        };
        let mut v = json!({"name": l.name, "type": kind, "color": color.map(|c| c / over), "intensity": intensity});
        if let (Some((inner, outer)), Some(o)) = (spot, v.as_object_mut()) {
            o.insert("spot".into(), json!({"innerConeAngle": inner, "outerConeAngle": outer}));
        }
        self.lights.push(v);
        self.extensions.insert("KHR_lights_punctual");
        let mut n = json!({
            "name": named(&l.name, "Light"),
            "extensions": {"KHR_lights_punctual": {"light": self.lights.len() - 1}},
            "extras": {
                "bidcad_handle": l.handle.hex(),
                "bidcad_light": {"kind": l.kind, "power": power, "color": color, "size": l.size, "angle": l.angle, "blend": l.blend},
            },
        });
        put_matrix(&mut n, &l.transform);
        self.node(n)
    }

    /// A camera node. glTF gives perspective cameras a vertical field of view: it follows from
    /// the horizontal one and the picture's shape.
    fn camera(&mut self, c: &SceneCamera, aspect: f64, far: f64) -> usize {
        let v = if c.ortho.is_finite() && c.ortho > 0.0 {
            json!({"name": c.name, "type": "orthographic", "orthographic": {"xmag": c.ortho / 2.0, "ymag": c.ortho / 2.0 / aspect, "znear": 0.01, "zfar": far}})
        } else {
            let fov = Some(c.fov).filter(|f| f.is_finite() && *f > 1e-3).unwrap_or(1.0).min(3.1);
            let yfov = 2.0 * ((fov / 2.0).tan() / aspect).atan();
            json!({"name": c.name, "type": "perspective", "perspective": {"yfov": yfov, "aspectRatio": aspect, "znear": 0.05, "zfar": far}})
        };
        self.cameras.push(v);
        let mut n = json!({
            "name": named(&c.name, "Camera"),
            "camera": self.cameras.len() - 1,
            "extras": {
                "bidcad_handle": c.handle.hex(),
                "bidcad_camera": {"fov": c.fov, "ortho": c.ortho, "exposure": c.exposure},
            },
        });
        put_matrix(&mut n, &c.transform);
        self.node(n)
    }

    /// The file: a header, the JSON chunk and the binary chunk (GLB container).
    fn finish(mut self, name: &str, root: usize) -> Result<Vec<u8>> {
        let mut doc = Map::new();
        doc.insert("asset".into(), json!({"version": "2.0", "generator": super::glb_read::GENERATOR}));
        doc.insert("scene".into(), json!(0));
        doc.insert("scenes".into(), json!([{"name": name, "nodes": [root]}]));
        if !self.extensions.is_empty() {
            doc.insert("extensionsUsed".into(), json!(self.extensions));
        }
        if !self.lights.is_empty() {
            doc.insert("extensions".into(), json!({"KHR_lights_punctual": {"lights": self.lights}}));
        }
        if !self.textures.is_empty() {
            // Linear filters with mipmaps, repeated both ways.
            doc.insert("samplers".into(), json!([{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]));
        }
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        if !self.bin.is_empty() {
            doc.insert("buffers".into(), json!([{"byteLength": self.bin.len()}]));
        }
        // Empty lists are not allowed.
        for (key, list) in [
            ("nodes", self.nodes),
            ("meshes", self.meshes),
            ("accessors", self.accessors),
            ("bufferViews", self.views),
            ("materials", self.materials),
            ("textures", self.textures),
            ("images", self.images),
            ("cameras", self.cameras),
        ] {
            if !list.is_empty() {
                doc.insert(key.into(), Value::Array(list));
            }
        }
        let mut json = serde_json::to_vec(&Value::Object(doc)).map_err(|e| IoError::Format(format!("GLB: {e}")))?;
        json.resize(json.len().next_multiple_of(4), b' ');
        let bin_chunk = if self.bin.is_empty() { 0 } else { 8 + self.bin.len() };
        let size = |n: usize| u32::try_from(n).map_err(|_| IoError::Format("the model is too large for a GLB file (4 GB)".into()));
        let mut out = Vec::with_capacity(20 + json.len() + bin_chunk);
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend(size(20 + json.len() + bin_chunk)?.to_le_bytes());
        out.extend(size(json.len())?.to_le_bytes());
        out.extend(b"JSON");
        out.extend(json);
        if bin_chunk > 0 {
            out.extend(size(self.bin.len())?.to_le_bytes());
            out.extend(b"BIN\0");
            out.extend(self.bin);
        }
        Ok(out)
    }
}

fn to_f32(p: Vec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32].map(|v| if v.is_finite() { v } else { 0.0 })
}

fn named<'a>(name: &'a str, fallback: &'a str) -> &'a str {
    if name.trim().is_empty() { fallback } else { name }
}

/// The node's matrix, column by column (left out for the identity).
fn put_matrix(node: &mut Value, m: &Mat4) {
    if *m == Mat4::IDENTITY || !is_finite(m) {
        return;
    }
    let m = &m.m;
    let columns: Vec<f64> = (0..4).flat_map(|c| (0..4).map(move |r| if r == 3 { f64::from(u8::from(c == 3)) } else { m[r][c] })).collect();
    if let Some(o) = node.as_object_mut() {
        o.insert("matrix".into(), json!(columns));
    }
}

/// Whether a node can carry `m`: glTF matrices are a move, a turn and a scale, never a shear or
/// a collapse to a plane.
fn fits_node(m: &Mat4) -> bool {
    let [x, y, z] = columns(m);
    let (a, b, c) = (x.len(), y.len(), z.len());
    let square = |u: Vec3, v: Vec3, s: f64| u.dot(v).abs() <= 1e-5 * s;
    a.min(b).min(c) > 0.0 && square(x, y, a * b) && square(y, z, b * c) && square(z, x, c * a)
}

/// The category as its name in files (`"coldWater"`).
pub(super) fn category_key(c: Category3d) -> String {
    serde_json::to_value(c).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "generic".into())
}

/// Width over height of the scene's pictures.
pub(super) fn aspect(s: &bidcad_doc::Scene3d) -> f64 {
    if s.width == 0 || s.height == 0 { 16.0 / 9.0 } else { f64::from(s.width) / f64::from(s.height) }
}

/// The ground of the scene settings: a flat square around the model, metres for texture
/// coordinates, with its material's index in `materials`.
fn ground(scene: &Scene, materials: &mut Vec<Material3d>) -> SceneMesh {
    let s = &scene.settings;
    let material = materials.iter().position(|m| m.name.eq_ignore_ascii_case(s.ground_material.trim())).unwrap_or_else(|| {
        materials.push(Material3d {
            name: named(&s.ground_material, "ground").to_string(),
            color: [0.36, 0.4, 0.27],
            roughness: 0.95,
            ..Material3d::default()
        });
        materials.len() - 1
    });
    let (lo, hi) = scene.bounds.unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let c = (lo + hi) * 0.5;
    let half = (diagonal(scene) * 12.0).clamp(60.0, 1.0e5);
    let z = if s.ground_level.is_finite() { s.ground_level } else { 0.0 } - GROUND_GAP;
    let corner = |u: f64, v: f64| to_f32(Vec3::new(c.x + u * half, c.y + v * half, z));
    let positions = vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
    SceneMesh {
        uvs: positions.iter().map(|p| [p[0], p[1]]).collect(),
        normals: vec![[0.0, 0.0, 1.0]; 4],
        positions,
        indices: vec![0, 1, 2, 0, 2, 3],
        parts: vec![bidcad_scene::MeshPart { name: String::new(), start: 0, count: 6, material: u32::try_from(material).unwrap_or(u32::MAX) }],
        edges: Vec::new(),
    }
}

/// The daylight sun of the scene settings, shining from its direction.
fn sun(scene: &Scene) -> SceneLight {
    let to = super::sun_direction(&scene.settings);
    let (lo, hi) = scene.bounds.unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let at = (lo + hi) * 0.5 + to * diagonal(scene);
    let strength = Some(scene.settings.sun_strength).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(0.0);
    let low = (1.0 - scene.settings.sun_altitude.sin().clamp(0.0, 1.0)).powi(3) as f32;
    SceneLight {
        name: "Sun".into(),
        handle: Handle(0),
        kind: LightKind::Sun,
        transform: looking(at, to),
        power: CLEAR_SUN * strength,
        color: [1.0, 0.95 - 0.25 * low, 0.88 - 0.45 * low],
        size: [0.0; 2],
        angle: 0.0093,
        blend: 0.0,
    }
}

/// A transform at `at` whose local +Z points along `back` (lights shine and cameras look along
/// -Z) and whose +Y leans up.
pub(super) fn looking(at: Vec3, back: Vec3) -> Mat4 {
    let z = back.normalized();
    let z = if z == Vec3::ZERO { Vec3::Z } else { z };
    let x = Vec3::Z.cross(z).normalized();
    let x = if x == Vec3::ZERO { Vec3::new(1.0, 0.0, 0.0) } else { x };
    let y = z.cross(x);
    Mat4 { m: [[x.x, y.x, z.x, at.x], [x.y, y.y, z.y, at.y], [x.z, y.z, z.z, at.z], [0.0, 0.0, 0.0, 1.0]] }
}

/// The scene as a GLB file. Objects whose placement is not finite, and meshes without
/// triangles, are left out.
pub fn write_glb(scene: &Scene, opts: &GlbOptions) -> Result<Vec<u8>> {
    let mut g = Glb::default();
    let name = named(opts.name, "Model");
    let mut materials = scene.materials.clone();
    let ground = (opts.ground && scene.settings.ground).then(|| ground(scene, &mut materials));
    // Images only for materials something is drawn with.
    let mut used = vec![false; materials.len()];
    for n in &scene.nodes {
        for p in usize::try_from(n.mesh).ok().and_then(|i| scene.meshes.get(i)).into_iter().flat_map(|m| &m.parts) {
            if let Some(u) = usize::try_from(p.material).ok().and_then(|i| used.get_mut(i)) {
                *u = true;
            }
        }
    }
    if let Some(u) = ground.as_ref().and_then(|m| m.parts.first()).and_then(|p| usize::try_from(p.material).ok()).and_then(|i| used.get_mut(i)) {
        *u = true;
    }
    for (m, used) in materials.iter().zip(used) {
        let baked = opts.textures.filter(|_| used).and_then(|f| f(m));
        g.material(m, baked.as_ref());
    }
    let materials = materials.len();
    let mut shared: HashMap<u32, Option<usize>> = HashMap::new();
    let mut tree: BTreeMap<&str, BTreeMap<Category3d, Vec<usize>>> = BTreeMap::new();
    for n in scene.nodes.iter().filter(|n| is_finite(&n.transform)) {
        let Some(mesh) = usize::try_from(n.mesh).ok().and_then(|i| scene.meshes.get(i)) else { continue };
        let own_name = named(&n.name, "Object");
        let fits = fits_node(&n.transform);
        let at = if fits {
            *shared.entry(n.mesh).or_insert_with(|| g.mesh(mesh, own_name, materials, None))
        } else {
            g.mesh(mesh, own_name, materials, Some(&n.transform))
        };
        let Some(at) = at else { continue };
        let mut extras = json!({"bidcad_handle": n.handle.hex(), "bidcad_layer": n.layer, "bidcad_category": category_key(n.category)});
        let info = opts.info.map(|f| f(n.handle)).unwrap_or_default();
        if let (false, Some(o)) = (info.is_empty(), extras.as_object_mut()) {
            o.insert("bidcad_info".into(), json!(info));
        }
        let mut v = json!({"name": own_name, "mesh": at, "extras": extras});
        if fits {
            put_matrix(&mut v, &n.transform);
        }
        let at = g.node(v);
        tree.entry(&n.layer).or_default().entry(n.category).or_default().push(at);
    }
    let mut top = Vec::new();
    for (layer, categories) in tree {
        let inside: Vec<usize> = categories.into_iter().map(|(c, objects)| g.group(&category_key(c), "category", objects)).collect();
        top.push(g.group(named(layer, "0"), "layer", inside));
    }
    let mut lights: Vec<usize> = scene.lights.iter().filter(|l| is_finite(&l.transform)).map(|l| g.light(l)).collect();
    if opts.sun && scene.settings.sun && scene.settings.sun_strength > 0.0 {
        let at = g.light(&sun(scene));
        if let Some(e) = g.nodes.get_mut(at).and_then(|n| n.get_mut("extras")).and_then(Value::as_object_mut) {
            e.insert("bidcad_role".into(), json!("sun"));
        }
        lights.push(at);
    }
    if !lights.is_empty() {
        top.push(g.group("Lights", "lights", lights));
    }
    let far = (diagonal(scene) * 20.0).max(1000.0);
    let cameras: Vec<usize> = scene.cameras.iter().filter(|c| is_finite(&c.transform)).map(|c| g.camera(c, aspect(&scene.settings), far)).collect();
    if !cameras.is_empty() {
        top.push(g.group("Cameras", "cameras", cameras));
    }
    if let Some(at) = ground.and_then(|m| g.mesh(&m, "Ground", materials, None)) {
        top.push(g.node(json!({"name": "Ground", "mesh": at, "extras": {"bidcad_role": "ground", "bidcad_category": "site"}})));
    }
    let mut root = json!({"name": name, "extras": {"bidcad_group": "model"}});
    if let (false, Some(o)) = (top.is_empty(), root.as_object_mut()) {
        o.insert("children".into(), json!(top));
    }
    put_matrix(&mut root, &UpAxis::Y.into_file());
    let root = g.node(root);
    g.finish(name, root)
}
