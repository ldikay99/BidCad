//! A scene as a binary glTF 2.0 file (Khronos glTF 2.0 specification, GLB container).
//!
//! The scene stays in metres and +Z up below one root node that turns it to glTF's +Y up.
//! Objects hang from a node per layer and, inside it, one per category; objects that share a mesh
//! share it in the file. Texture coordinates stay in metres: `KHR_texture_transform` divides them
//! by the size of a pattern repeat. glTF measures v downwards, so v is written negated.
//!
//! What glTF has no field for goes in `extras`, all keys starting with `bidcad_`: on objects the
//! handle, layer, category and schedule data; on lights and cameras their exact definition; on
//! materials the BidCad material; on tours (cameras with an animation) their stops; on doors,
//! drawers and all else that opens, which are nodes of their own ([`super::opens`]), how they move.

use std::collections::{BTreeMap, HashMap};

use bidcad_doc::{Category3d, Handle, LightKind, Material3d};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_scene::pattern::{Baked, Baking};
use bidcad_scene::{Form, Node, Scene, SceneCamera, SceneLight, SceneMesh, SceneTour};
use serde_json::{Map, Value, json};

use super::jpeg::{self, Keep};
use super::opens::{self, Course, Part};
use super::simplify::Fast;
use super::tours;
use super::{
    BakedTextures, GROUND_GAP, Image, InfoOf, NormalMap, PicturePlace, TexturesOf, UpAxis, clean_material, diagonal, fits_node, is_finite,
    mesh_parts, mirrors, to_linear, unit, vec3,
};
use crate::{IoError, MeshDetail, Result};

/// Lumens in a watt of light (the photopic peak, what `KHR_lights_punctual` readers assume).
pub const LUMENS_PER_WATT: f64 = 683.0;

/// Accessor component types and buffer view targets (glTF 2.0, 5.1.3 and 5.11.4).
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
const UNSIGNED_SHORT: u32 = 5123;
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

/// Attributes and indices of a primitive, and what its texture coordinates are for.
#[derive(Clone)]
struct Triangles {
    attributes: Map<String, Value>,
    indices: usize,
    how: Images,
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
    animations: Vec<Value>,
    /// The triangles of parts that are in the file, for the same shape in other materials.
    forms: HashMap<Form, Vec<Option<Triangles>>>,
    extensions: std::collections::BTreeSet<&'static str>,
    /// A picture is shown once.
    once: bool,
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
        let mut bytes = Vec::with_capacity(data.len() * N * 4);
        for v in data.iter().flatten() {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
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
    /// `images` tells for each material what it has: only those with images need texture
    /// coordinates. `place` moves the vertices themselves.
    fn mesh(&mut self, mesh: &SceneMesh, name: &str, images: &[Images], place: Option<&Mat4>) -> Option<usize> {
        let parts = mesh_parts(mesh);
        if parts.is_empty() {
            return None;
        }
        let mut known = place.is_none().then(|| self.forms.remove(&mesh.form()).unwrap_or_default());
        let mut primitives = Vec::new();
        for (k, (part, material, tris)) in parts.iter().enumerate() {
            let material = material.and_then(|m| usize::try_from(m).ok()).filter(|m| *m < images.len());
            let how = material.and_then(|m| images.get(m)).copied().filter(|_| mesh.uvs.len() == mesh.positions.len()).unwrap_or(Images::None);
            let have = known.as_ref().and_then(|l| l.get(k)?.clone()).filter(|t| t.how == how);
            let t = have.unwrap_or_else(|| self.triangles(mesh, tris, how, place));
            let mut p = json!({"attributes": t.attributes, "indices": t.indices, "mode": 4});
            if let Some(l) = &mut known {
                l.resize(l.len().max(k + 1), None);
                if let Some(slot) = l.get_mut(k) {
                    *slot = Some(t);
                }
            }
            if let Some(o) = p.as_object_mut() {
                if let Some(m) = material {
                    o.insert("material".into(), json!(m));
                }
                if !part.is_empty() {
                    o.insert("extras".into(), json!({"bidcad_part": part}));
                }
            }
            primitives.push(p);
        }
        if let Some(l) = known {
            self.forms.insert(mesh.form(), l);
        }
        self.meshes.push(json!({"name": name, "primitives": primitives}));
        Some(self.meshes.len() - 1)
    }

    /// The vertices and indices of a part, in the file.
    fn triangles(&mut self, mesh: &SceneMesh, tris: &[[u32; 3]], how: Images, place: Option<&Mat4>) -> Triangles {
        let n = mesh.positions.len();
        let fix = |p: [f32; 3]| p.map(|v| if v.is_finite() { v } else { 0.0 });
        let turn = place.map(NormalMap::new);
        let flip = place.is_some_and(mirrors);
        // The vertices this part needs, each once.
        let (mut positions, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
        let mut seen: HashMap<[u32; 8], u32, Fast> = HashMap::with_capacity_and_hasher(tris.len(), Fast);
        let mut index: Vec<u32> = Vec::with_capacity(tris.len() * 3);
        for i in tris.iter().flat_map(|t| if flip { [t[0], t[2], t[1]] } else { *t }) {
            let i = usize::try_from(i).unwrap_or(usize::MAX);
            let [x, y, z] = fix(mesh.positions.get(i).copied().unwrap_or_default());
            let normal = mesh.normals.get(i).filter(|_| mesh.normals.len() == n);
            let [a, b, c] = normal.map_or([0.0; 3], |v| fix(*v));
            let uv = mesh.uvs.get(i).and_then(|t| how.uv(*t)).map(|t| t.map(|v| if v.is_finite() { v } else { 0.0 }));
            let [u, v] = uv.unwrap_or_default();
            let next = u32::try_from(positions.len()).unwrap_or(u32::MAX);
            let k = *seen.entry([x, y, z, a, b, c, u, v].map(|v| (v + 0.0).to_bits())).or_insert(next);
            if k == next {
                let p = [x, y, z];
                positions.push(place.map_or(p, |m| to_f32(m.apply(vec3(p)))));
                if normal.is_some() {
                    let v = unit(vec3([a, b, c]));
                    normals.push(turn.as_ref().map_or(v, |t| t.apply(v)));
                }
                uvs.extend(uv);
            }
            index.push(k);
        }
        let mut attributes = Map::new();
        attributes.insert("POSITION".into(), json!(self.floats(&positions, true)));
        if !normals.is_empty() {
            attributes.insert("NORMAL".into(), json!(self.floats(&normals, false)));
        }
        if !uvs.is_empty() {
            attributes.insert("TEXCOORD_0".into(), json!(self.floats(&uvs, false)));
        }
        // 65535 itself has another meaning in some programs.
        let (kind, bytes): (u32, Vec<u8>) = if positions.len() <= 65_535 {
            (UNSIGNED_SHORT, index.iter().filter_map(|i| u16::try_from(*i).ok()).flat_map(u16::to_le_bytes).collect())
        } else {
            (UNSIGNED_INT, index.iter().flat_map(|i| i.to_le_bytes()).collect())
        };
        let view = self.view(&bytes, Some(ELEMENT_ARRAY_BUFFER));
        let indices = self.accessor(json!({"bufferView": view, "componentType": kind, "count": index.len(), "type": "SCALAR"}));
        Triangles { attributes, indices, how }
    }

    /// A texture reference to an image of a material; `None` when it is plain.
    fn texture(&mut self, picture: &Option<Picture>, name: &str, look: &Look) -> Option<Value> {
        let Some(Picture::File(mime, bytes)) = picture else { return None };
        let view = self.view(bytes, None);
        self.images.push(json!({"name": name, "bufferView": view, "mimeType": mime}));
        let once = look.place.is_some_and(|p| !p.repeat);
        self.once |= once;
        self.textures.push(json!({"sampler": u8::from(once), "source": self.images.len() - 1}));
        if look.place.is_some() {
            return Some(json!({"index": self.textures.len() - 1}));
        }
        let scale = look.size.map(|s| if s.is_finite() && s > 1e-6 { 1.0 / s } else { 1.0 });
        self.extensions.insert("KHR_texture_transform");
        Some(json!({"index": self.textures.len() - 1, "extensions": {"KHR_texture_transform": {"scale": scale}}}))
    }

    /// A material as metallic-roughness with the extensions its values need.
    fn material(&mut self, m: &Material3d, look: &Look) {
        let m = &clean_material(m.clone());
        let mut pbr = Map::new();
        let linear = |c: [f32; 3]| c.map(to_linear);
        let color = self.texture(&look.color, &format!("{} color", m.name), look);
        let surface = self.texture(&look.surface, &format!("{} surface", m.name), look);
        let normal = self.texture(&look.normal, &format!("{} normal", m.name), look);
        let glow = look.glow.as_ref().map(|(p, k)| (self.texture(p, &format!("{} light", m.name), look), *k));
        let of = |b: u8| f32::from(b) / 255.0;
        let [r, g, b] = match look.color {
            Some(Picture::File(..)) => [1.0; 3],
            Some(Picture::Plain([r, g, b, _])) => linear([r, g, b].map(of)),
            None => linear(m.color),
        };
        let [roughness, metallic] = match look.surface {
            Some(Picture::File(..)) => [1.0; 2],
            Some(Picture::Plain([_, g, b, _])) => [g, b].map(of),
            None => [m.roughness, m.metallic],
        };
        pbr.insert("baseColorFactor".into(), json!([r, g, b, m.opacity]));
        pbr.insert("metallicFactor".into(), json!(metallic));
        pbr.insert("roughnessFactor".into(), json!(roughness));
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
        let strength = glow.as_ref().map_or(m.emission_strength, |g| g.1);
        let glows = strength > 0.0 && (glow.is_some() || m.emission.iter().any(|v| *v > 0.0));
        if glows {
            add("KHR_materials_emissive_strength", json!({"emissiveStrength": strength}));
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
                let plain = look.glow.as_ref().and_then(|(p, _)| match p {
                    Some(Picture::Plain([r, g, b, _])) => Some(linear([*r, *g, *b].map(of))),
                    _ => None,
                });
                let color = if glow.is_some() { plain.unwrap_or([1.0; 3]) } else { linear(m.emission) };
                o.insert("emissiveFactor".into(), json!(color));
            }
            if let Some(t) = glow.and_then(|g| g.0) {
                o.insert("emissiveTexture".into(), t);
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
                let inner = outer * (1.0 - soft);
                ("spot", candela / cone_share(inner, outer), Some((inner, outer)))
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
        // A picture narrower than the view is the middle of it; `extras` keep what the camera sees.
        let own = json!({"fov": c.fov, "ortho": c.ortho, "exposure": c.exposure});
        let mut c = c.clone();
        c.narrow(aspect, bidcad_scene::SAVED_SHAPE);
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
                "bidcad_camera": own,
            },
        });
        put_matrix(&mut n, &c.transform);
        self.node(n)
    }

    /// Numbers of an animation, `N` for each moment.
    fn track<const N: usize>(&mut self, data: &[[f32; N]], kind: &str) -> usize {
        let bytes: Vec<u8> = data.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes, None);
        let mut a = json!({"bufferView": view, "componentType": FLOAT, "count": data.len(), "type": kind});
        // The specification wants to know when it begins and ends.
        if let (1, Some(o), Some(first), Some(last)) = (N, a.as_object_mut(), data.first(), data.last()) {
            o.insert("min".into(), json!(first.as_slice()));
            o.insert("max".into(), json!(last.as_slice()));
        }
        self.accessor(a)
    }

    /// The parts of an object that open, each with its node in it. `images` as for [`Self::mesh`].
    fn parts<'a, 'p>(
        &mut self,
        parts: &'p [Part],
        light: &dyn Fn(u32) -> Option<&'a SceneMesh>,
        n: &Node,
        images: &[Images],
        known: &mut HashMap<u32, Option<usize>>,
    ) -> Vec<(usize, &'p Part)> {
        let mut out = Vec::with_capacity(parts.len());
        for p in parts {
            let name = format!("{} {}", named(&n.name, "Object"), p.name());
            let mesh = *known.entry(p.mesh).or_insert_with(|| light(p.mesh).and_then(|m| self.mesh(m, &name, images, None)));
            let (Some(mesh), Some(place)) = (mesh, p.drawn()) else { continue };
            let extras = json!({
                "bidcad_handle": n.handle.hex(), "bidcad_layer": n.layer, "bidcad_category": category_key(n.category), "bidcad_opens": p.json(),
            });
            let mut v = json!({"name": name, "mesh": mesh, "extras": extras});
            if let Some(o) = v.as_object_mut() {
                place.put(o);
            }
            out.push((self.node(v), p));
        }
        out
    }

    /// What a tour opens: samplers and channels for its animation.
    fn open(&mut self, t: &SceneTour, leaves: &[(usize, Handle, &Part)], samplers: &mut Vec<Value>, channels: &mut Vec<Value>) {
        let tracks = bidcad_scene::tour::Tracks::new(&t.tracks);
        let end = t.motion().map_or(0.0, |m| m.duration());
        for (node, object, part) in leaves {
            let Some(c) = Course::new(part, *object, &tracks, end) else { continue };
            let times: Vec<[f32; 1]> = c.times.iter().map(|t| [*t]).collect();
            let input = self.track(&times, "SCALAR");
            let mut add = |output: usize, path: &str| {
                channels.push(json!({"sampler": samplers.len(), "target": {"node": node, "path": path}}));
                samplers.push(json!({"input": input, "output": output, "interpolation": "LINEAR"}));
            };
            add(self.track(&c.places, "VEC3"), "translation");
            if !c.turns.is_empty() {
                add(self.track(&c.turns, "VEC4"), "rotation");
            }
            if !c.sizes.is_empty() {
                add(self.track(&c.sizes, "VEC3"), "scale");
            }
        }
    }

    /// A tour: a group with its stops, and in it a camera with an animation of the tour's name.
    /// `leaves`: the nodes of what opens, with their objects.
    fn tour(&mut self, t: &SceneTour, settings: &bidcad_doc::Scene3d, aspect: f64, far: f64, leaves: &[(usize, Handle, &Part)]) -> Option<usize> {
        let p = tours::Path::new(t, settings)?;
        let name = named(&t.name, "Tour");
        let (place, turn, angle) = (*p.places.first()?, *p.turns.first()?, *p.angles.first()?);
        let across = (f64::from(angle) / 2.0).tan() * bidcad_scene::share_across(aspect, bidcad_scene::SAVED_SHAPE);
        let yfov = 2.0 * (across / aspect).atan();
        self.cameras
            .push(json!({"name": name, "type": "perspective", "perspective": {"yfov": yfov, "aspectRatio": aspect, "znear": 0.05, "zfar": far}}));
        // glTF has no lens that changes: who can use it finds it here.
        let mut extras = json!({"bidcad_role": "tour", "bidcad_handle": t.handle.hex(), "bidcad_angles": p.angles});
        if let Some(o) = extras.as_object_mut() {
            // Nor focus, nor light that changes.
            for (key, v, used) in [
                ("bidcad_focus", json!(p.focus), !p.focus.is_empty()),
                ("bidcad_exposure", json!(p.exposure), !p.exposure.is_empty()),
                ("bidcad_sun", json!(p.sun), !p.sun.is_empty()),
            ] {
                if used {
                    o.insert(key.into(), v);
                }
            }
        }
        let camera = self.node(json!({
            "name": name, "camera": self.cameras.len() - 1, "translation": place, "rotation": turn, "extras": extras,
        }));
        let times: Vec<[f32; 1]> = p.times.iter().map(|t| [*t]).collect();
        let input = self.track(&times, "SCALAR");
        let (places, turns) = (self.track(&p.places, "VEC3"), self.track(&p.turns, "VEC4"));
        let sampler = |output: usize| json!({"input": input, "output": output, "interpolation": "LINEAR"});
        let channel = |i: usize, path: &str| json!({"sampler": i, "target": {"node": camera, "path": path}});
        let (mut samplers, mut channels) = (vec![sampler(places), sampler(turns)], vec![channel(0, "translation"), channel(1, "rotation")]);
        self.open(t, leaves, &mut samplers, &mut channels);
        self.animations.push(json!({"name": name, "samplers": samplers, "channels": channels}));
        Some(self.node(json!({
            "name": name, "children": [camera],
            "extras": {"bidcad_group": "tour", "bidcad_handle": t.handle.hex(), "bidcad_tour": tours::stops_json(t)},
        })))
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
            // Linear filters with mipmaps, repeated both ways; and for pictures shown once.
            let sampler = |wrap: u32| json!({"magFilter": 9729, "minFilter": 9987, "wrapS": wrap, "wrapT": wrap});
            let kinds = if self.once { vec![sampler(10497), sampler(33071)] } else { vec![sampler(10497)] };
            doc.insert("samplers".into(), json!(kinds));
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
            ("animations", self.animations),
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

/// Part of the light in all directions that a spot with these half angles sends into its cone:
/// all of a lamp's power goes there, evenly inside and fading towards the edge.
pub(super) fn cone_share(inner: f64, outer: f64) -> f64 {
    ((1.0 - 0.5 * (inner.cos() + outer.cos())) * 0.5).max(1e-6)
}

/// An image of a material's pattern, ready for the file.
enum Picture {
    /// Its type and bytes.
    File(&'static str, Vec<u8>),
    /// Every pixel is this one: a number says as much.
    Plain([u8; 4]),
}

/// The images of a material.
#[derive(Default)]
struct Look {
    color: Option<Picture>,
    normal: Option<Picture>,
    surface: Option<Picture>,
    size: [f32; 2],
    /// Its light and how strong.
    glow: Option<(Option<Picture>, f32)>,
    place: Option<PicturePlace>,
}

/// What images a material has.
#[derive(Clone, Copy, PartialEq)]
enum Images {
    None,
    /// They repeat every so many metres.
    Pattern,
    Picture(PicturePlace),
}

impl Images {
    /// Texture coordinates of a place in metres: glTF counts from the upper left corner.
    fn uv(self, t: [f32; 2]) -> Option<[f32; 2]> {
        match self {
            Images::None => None,
            Images::Pattern => Some([t[0], -t[1]]),
            Images::Picture(p) => Some(p.apply(t)).map(|[x, y]| [x as f32, (1.0 - y) as f32]),
        }
    }
}

/// Quality of the JPEG images: differences are not seen at it, only measured.
const QUALITY: u32 = 88;
const NOISY: u32 = 70;

impl Look {
    fn new(t: &BakedTextures) -> Look {
        Look {
            // How much shows through is a number of the material, not of its image.
            color: t.color.clone().and_then(|mut i| {
                i.rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
                Picture::new(&i, Keep::Look)
            }),
            // A normal straight up everywhere is no relief at all.
            normal: t.normal.as_ref().and_then(|i| Picture::new(i, Keep::Numbers)).filter(|p| matches!(p, Picture::File(..))),
            // How rough a grain is: half the detail is enough.
            surface: t.surface.as_ref().and_then(|i| Picture::new(i.halved().as_ref().unwrap_or(i), Keep::Numbers)),
            size: t.size,
            glow: t.glow.as_ref().map(|(i, k)| (Picture::new(i, Keep::Look), *k)),
            place: t.picture,
        }
    }

    fn images(&self) -> Images {
        let glow = self.glow.as_ref().and_then(|g| g.0.as_ref());
        let any = [self.color.as_ref(), self.normal.as_ref(), self.surface.as_ref(), glow].iter().any(|p| matches!(p, Some(Picture::File(..))));
        match self.place {
            Some(p) if any => Images::Picture(p),
            None if any => Images::Pattern,
            _ => Images::None,
        }
    }
}

/// The images of a pattern. This crate is compiled for speed in the browser, that of the patterns for size:
/// what runs for every pixel is compiled where it is called (`#[inline]`), so it is called here.
pub fn bake_pattern(m: &Material3d, pixels: u32) -> Baked {
    let mut b = Baking::new(m, pixels);
    while !b.rows(64) {
        bidcad_scene::alive::alive();
    }
    b.finish()
}

impl Picture {
    /// The smaller of PNG, for images of few colours, and JPEG, for grain and noise.
    fn new(img: &Image, keep: Keep) -> Option<Picture> {
        if !img.is_valid() {
            return None;
        }
        let pixels = img.rgba.as_chunks::<4>().0;
        let first = pixels.first()?;
        if pixels.iter().all(|p| p == first) {
            return Some(Picture::Plain(*first));
        }
        // Grain of few colours is far smaller as JPEG: a part of it says so, and saves the whole PNG.
        let few = super::png::palette(img).is_some();
        let guess = if few { super::png::guess(img) } else { usize::MAX };
        let mut png = if few && guess < pixels.len() / 8 { img.to_png() } else { None };
        let small = png.as_ref().is_some_and(|p| p.len() < pixels.len() / 16);
        let jpeg = if small { None } else { jpeg::encode(img, keep, QUALITY) };
        if few && png.is_none() && jpeg.as_ref().is_none_or(|j| guess / 2 < j.len()) {
            png = img.to_png();
        }
        // Rough ground and gravel are noise in every pixel: nobody sees finer steps of it.
        let jpeg = match jpeg {
            Some(j) if j.len() > pixels.len() * 3 / 4 => jpeg::encode(img, keep, NOISY),
            j => j,
        };
        match (png, jpeg) {
            (Some(p), Some(j)) if p.len() > j.len() => Some(Picture::File("image/jpeg", j)),
            (Some(p), _) => Some(Picture::File("image/png", p)),
            (None, Some(j)) => Some(Picture::File("image/jpeg", j)),
            // Too large a side for JPEG.
            (None, None) => img.to_png().map(|p| Picture::File("image/png", p)),
        }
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
        materials.push(Material3d { name: named(&s.ground_material, "ground").to_string(), ..bidcad_scene::ground::material(scene) });
        materials.len() - 1
    });
    let (lo, hi) = scene.bounds.unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let c = (lo + hi) * 0.5;
    let half = (diagonal(scene) * 12.0).clamp(60.0, 1.0e5);
    let z = if s.ground_level.is_finite() { s.ground_level } else { 0.0 } - GROUND_GAP;
    let reach = Vec2::new(half, half);
    let (points, tris) = bidcad_scene::ground::plate(&scene.ground_openings, c.xy() - reach, c.xy() + reach);
    let positions: Vec<[f32; 3]> = points.iter().map(|p| to_f32(p.to3(z))).collect();
    let indices = tris.concat();
    SceneMesh {
        uvs: positions.iter().map(|p| [p[0], p[1]]).collect(),
        normals: vec![[0.0, 0.0, 1.0]; positions.len()].into(),
        positions: positions.into(),
        parts: vec![bidcad_scene::MeshPart {
            name: String::new(),
            start: 0,
            count: u32::try_from(indices.len()).unwrap_or(0),
            material: u32::try_from(material).unwrap_or(u32::MAX),
        }],
        indices: indices.into(),
        ..SceneMesh::default()
    }
}

/// The daylight sun of the scene settings, shining from its direction.
fn sun(scene: &Scene, light: [f64; 3]) -> SceneLight {
    let to = super::sun_direction(&scene.settings);
    let (lo, hi) = scene.bounds.unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let at = (lo + hi) * 0.5 + to * diagonal(scene);
    let power = light.into_iter().fold(1e-9, f64::max);
    SceneLight {
        name: "Sun".into(),
        handle: Handle(0),
        kind: LightKind::Sun,
        transform: looking(at, to),
        power,
        color: light.map(|c| (c / power) as f32),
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

/// The scene as a GLB file, with meshes in [`MeshDetail::Light`]. Objects whose placement is not
/// finite, and meshes without triangles, are left out.
pub fn write_glb(scene: &Scene, opts: &GlbOptions) -> Result<Vec<u8>> {
    write_glb_with(scene, opts, MeshDetail::default())
}

/// Like [`write_glb`], choosing whether meshes keep every triangle ([`MeshDetail::Full`]) or
/// are reduced where nobody sees it.
pub fn write_glb_with(scene: &Scene, opts: &GlbOptions, detail: MeshDetail) -> Result<Vec<u8>> {
    let mut g = Glb::default();
    let name = named(opts.name, "Model");
    let mut materials = scene.materials.clone();
    let ground = (opts.ground && scene.settings.ground).then(|| ground(scene, &mut materials));
    // Images only for materials something is drawn with.
    let mut used = super::used_materials(scene);
    used.resize(materials.len(), false);
    if let Some(u) = ground.as_ref().and_then(|m| m.parts.first()).and_then(|p| usize::try_from(p.material).ok()).and_then(|i| used.get_mut(i)) {
        *u = true;
    }
    let jobs: Vec<(&Material3d, bool)> = materials.iter().zip(used).collect();
    let bake = opts.textures;
    let looks = crate::parallel::map(&jobs, |(m, used)| bake.filter(|_| *used).and_then(|f| f(m)).map(|t| Look::new(&t)).unwrap_or_default());
    for (m, look) in materials.iter().zip(&looks) {
        g.material(m, look);
    }
    let materials: Vec<Images> = looks.iter().map(Look::images).collect();
    let materials = materials.as_slice();
    let opened = opens::apart(scene);
    // The same scene, with what opens in it as meshes of their own.
    let (scene, objects) = opened.as_ref().map_or((scene, scene.nodes.len()), |o| (&o.scene, o.objects));
    let light = if detail == MeshDetail::Full { Vec::new() } else { super::lighten::meshes(scene) };
    let mesh_of = |m: u32| usize::try_from(m).ok().and_then(|i| light.get(i).or(scene.meshes.get(i).map(AsRef::as_ref)));
    let mut leaves: Vec<(usize, Handle, &Part)> = Vec::new();
    let mut shared: HashMap<u32, Option<usize>> = HashMap::new();
    let mut tree: BTreeMap<&str, BTreeMap<Category3d, Vec<usize>>> = BTreeMap::new();
    for n in scene.nodes.iter().take(objects).filter(|n| is_finite(&n.transform)) {
        let Some(mesh) = mesh_of(n.mesh) else { continue };
        let own_name = named(&n.name, "Object");
        let fits = fits_node(&n.transform);
        let at = if fits {
            *shared.entry(n.mesh).or_insert_with(|| g.mesh(mesh, own_name, materials, None))
        } else {
            g.mesh(mesh, own_name, materials, Some(&n.transform))
        };
        let parts = opened.as_ref().map_or(&[][..], |o| o.parts(n.mesh));
        let inside = g.parts(parts, &mesh_of, n, materials, &mut shared);
        leaves.extend(inside.iter().map(|(i, p)| (*i, n.handle, *p)));
        // A curtain is nothing but what moves.
        if at.is_none() && inside.is_empty() {
            continue;
        }
        let mut extras = json!({"bidcad_handle": n.handle.hex(), "bidcad_layer": n.layer, "bidcad_category": category_key(n.category)});
        let info = opts.info.map(|f| f(n.handle)).unwrap_or_default();
        if let (false, Some(o)) = (info.is_empty(), extras.as_object_mut()) {
            o.insert("bidcad_info".into(), json!(info));
        }
        let mut v = json!({"name": own_name, "extras": extras});
        if let Some(o) = v.as_object_mut() {
            at.into_iter().for_each(|at| drop(o.insert("mesh".into(), json!(at))));
            if !inside.is_empty() {
                o.insert("children".into(), inside.iter().map(|p| p.0).collect());
            }
        }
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
    if let Some(light) = opts.sun.then(|| super::daylight::daylight(&scene.settings)).and_then(|d| d.sun) {
        let at = g.light(&sun(scene, light));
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
    let tours: Vec<usize> = scene.tours.iter().filter_map(|t| g.tour(t, &scene.settings, aspect(&scene.settings), far, &leaves)).collect();
    if !tours.is_empty() {
        top.push(g.group("Tours", "tours", tours));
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
