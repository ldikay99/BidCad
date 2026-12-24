//! GLB and glTF: files checked by a strict reader of their own structure, and read back by
//! BidCad.

use std::collections::{BTreeMap, HashSet};
use std::f64::consts::FRAC_1_SQRT_2;
use std::sync::Arc;

use bidcad_doc::{Category3d, LightKind, Model3d, Shape3d};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_io::MeshDetail;
use bidcad_io::model3d::{
    BakedTextures, GlbOptions, Image, ImportOptions, ObjOptions, PicturePlace, UpAxis, read_3d, read_gltf, write_glb, write_glb_with, write_obj,
};
use bidcad_scene::{Node, Scene, SceneMesh};
use serde_json::{Value, json};

use crate::model3d_scene::{at, boxed, check_people, people, scene, textures};

const METRES: f64 = 1.0;

fn metres() -> ImportOptions {
    ImportOptions { drawing_unit: METRES, ..ImportOptions::default() }
}

pub(super) fn u(v: &Value) -> usize {
    v.as_u64().unwrap_or_else(|| panic!("not a whole number: {v}")) as usize
}

pub(super) fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    match v.get(key) {
        None => &[],
        Some(Value::Array(a)) => {
            assert!(!a.is_empty(), "{key}: empty lists are not allowed");
            a
        }
        Some(v) => panic!("{key}: {v}"),
    }
}

/// Checks the GLB container and every rule of the glTF 2.0 specification the writer could break,
/// and gives the document and its binary chunk.
pub(super) fn strict(glb: &[u8]) -> (Value, Vec<u8>) {
    let word = |i: usize| u32::from_le_bytes(glb[i..i + 4].try_into().unwrap()) as usize;
    assert_eq!((&glb[..4], word(4), word(8)), (b"glTF".as_slice(), 2, glb.len()));
    assert_eq!((word(12) % 4, &glb[16..20]), (0, b"JSON".as_slice()));
    let doc: Value = serde_json::from_slice(&glb[20..20 + word(12)]).unwrap();
    let next = 20 + word(12);
    let bin = if next == glb.len() {
        Vec::new()
    } else {
        assert_eq!((word(next) % 4, &glb[next + 4..next + 8], next + 8 + word(next)), (0, b"BIN\0".as_slice(), glb.len()));
        glb[next + 8..].to_vec()
    };
    assert_eq!(doc["asset"]["version"], "2.0");
    let (nodes, meshes, accessors, views) = (list(&doc, "nodes"), list(&doc, "meshes"), list(&doc, "accessors"), list(&doc, "bufferViews"));
    let (materials, tex, images) = (list(&doc, "materials"), list(&doc, "textures"), list(&doc, "images"));
    if !bin.is_empty() {
        assert_eq!(u(&doc["buffers"][0]["byteLength"]), bin.len());
    }
    for v in views {
        assert!(u(&v["byteOffset"]).is_multiple_of(4) && u(&v["byteOffset"]) + u(&v["byteLength"]) <= bin.len());
    }
    let numbers = |i: usize| -> Vec<f32> {
        let a = &accessors[i];
        let v = &views[u(&a["bufferView"])];
        let width = match a["type"].as_str().unwrap() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            t => panic!("{t}"),
        };
        let from = u(&v["byteOffset"]) + a.get("byteOffset").map_or(0, u);
        let count = u(&a["count"]);
        let size = if u(&a["componentType"]) == 5123 { 2 } else { 4 };
        assert!(
            count > 0 && from.is_multiple_of(size) && from + count * width * size <= u(&v["byteOffset"]) + u(&v["byteLength"]),
            "accessor {i} leaves its view"
        );
        if size == 2 {
            assert_eq!((width, u(&v["target"])), (1, 34963));
            let two = bin[from..from + count * 2].as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b));
            return two.inspect(|i| assert!(*i < u16::MAX, "a primitive restart")).map(f32::from).collect();
        }
        let four = bin[from..from + count * width * 4].as_chunks::<4>().0.iter().copied();
        if width == 1 {
            assert_eq!((u(&a["componentType"]), u(&v["target"])), (5125, 34963));
            four.map(|b| u32::from_le_bytes(b) as f32).collect()
        } else {
            assert_eq!((u(&a["componentType"]), u(&v["target"])), (5126, 34962));
            four.map(f32::from_le_bytes).collect()
        }
    };
    for p in meshes.iter().flat_map(|m| list(m, "primitives")) {
        let pos = u(&p["attributes"]["POSITION"]);
        let points = numbers(pos);
        assert!(points.iter().all(|v| v.is_finite()));
        for (key, pick) in [("min", f32::min as fn(f32, f32) -> f32), ("max", f32::max)] {
            for (k, limit) in accessors[pos][key].as_array().unwrap().iter().enumerate() {
                let want = points.iter().skip(k).step_by(3).copied().reduce(pick).unwrap();
                assert_eq!(limit.as_f64().unwrap() as f32, want, "{key}");
            }
        }
        for (name, i) in p["attributes"].as_object().unwrap() {
            assert_eq!(accessors[u(i)]["count"], accessors[pos]["count"], "{name}");
        }
        let normals = numbers(u(&p["attributes"]["NORMAL"]));
        assert!(normals.as_chunks::<3>().0.iter().all(|[x, y, z]| ((x * x + y * y + z * z).sqrt() - 1.0).abs() < 1e-3), "unit normals");
        let index = numbers(u(&p["indices"]));
        assert!(index.len() % 3 == 0 && index.iter().all(|i| (*i as usize) < points.len() / 3));
        assert!(p.get("material").is_none_or(|m| u(m) < materials.len()));
    }
    // A forest: every node has at most one parent and is reached once.
    let mut seen = HashSet::new();
    let mut stack: Vec<usize> = doc["scenes"][0]["nodes"].as_array().unwrap().iter().map(u).collect();
    while let Some(n) = stack.pop() {
        assert!(seen.insert(n), "node {n} has two parents");
        let n = &nodes[n];
        stack.extend(list(n, "children").iter().map(u));
        assert!(n.get("mesh").is_none_or(|m| u(m) < meshes.len()) && n.get("camera").is_none_or(|c| u(c) < list(&doc, "cameras").len()));
        if let Some(m) = n.get("matrix") {
            let m: Vec<f64> = m.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            assert_eq!([m[3], m[7], m[11], m[15]], [0.0, 0.0, 0.0, 1.0]);
            let c = |i: usize| Vec3::new(m[i * 4], m[i * 4 + 1], m[i * 4 + 2]);
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                assert!(c(a).dot(c(b)).abs() < 1e-4 * c(a).len() * c(b).len(), "a matrix must be a move, a turn and a scale");
            }
        }
        if let Some(l) = n.pointer("/extensions/KHR_lights_punctual/light") {
            assert!(u(l) < list(&doc["extensions"]["KHR_lights_punctual"], "lights").len());
        }
    }
    assert_eq!(seen.len(), nodes.len(), "nodes outside the scene");
    for l in doc.pointer("/extensions/KHR_lights_punctual/lights").and_then(Value::as_array).into_iter().flatten() {
        assert!(["point", "spot", "directional"].contains(&l["type"].as_str().unwrap()));
        assert!(l["color"].as_array().unwrap().iter().all(|c| (0.0..=1.0).contains(&c.as_f64().unwrap())));
        if let Some(s) = l.get("spot") {
            let (a, b) = (s["innerConeAngle"].as_f64().unwrap(), s["outerConeAngle"].as_f64().unwrap());
            assert!(0.0 <= a && a < b && b <= std::f64::consts::FRAC_PI_2);
        }
    }
    let mut used: HashSet<String> = HashSet::new();
    extensions(&doc, &mut used);
    let named: HashSet<String> = list(&doc, "extensionsUsed").iter().map(|e| e.as_str().unwrap().to_string()).collect();
    assert_eq!(used, named, "extensionsUsed");
    assert!(doc.get("extensionsRequired").is_none());
    for m in materials {
        let slots = [
            m.pointer("/pbrMetallicRoughness/baseColorTexture"),
            m.pointer("/pbrMetallicRoughness/metallicRoughnessTexture"),
            m.get("normalTexture"),
        ];
        assert!(slots.into_iter().flatten().all(|t| u(&t["index"]) < tex.len()));
        let f = m["pbrMetallicRoughness"]["baseColorFactor"].as_array().unwrap();
        assert!(
            f.iter()
                .chain(m.get("emissiveFactor").and_then(Value::as_array).into_iter().flatten())
                .all(|c| (0.0..=1.0).contains(&c.as_f64().unwrap()))
        );
    }
    assert!(tex.iter().all(|t| u(&t["source"]) < images.len()));
    for i in images {
        let v = &views[u(&i["bufferView"])];
        let start = &bin[u(&v["byteOffset"])..][..4];
        match i["mimeType"].as_str() {
            Some("image/png") => assert_eq!(start, b"\x89PNG"),
            Some("image/jpeg") => assert_eq!(start, b"\xFF\xD8\xFF\xE0"),
            m => panic!("{m:?}"),
        }
        assert!(v.get("target").is_none());
    }
    (doc, bin)
}

fn extensions(v: &Value, out: &mut HashSet<String>) {
    if let Some(e) = v.get("extensions").and_then(Value::as_object) {
        out.extend(e.keys().cloned());
    }
    match v {
        Value::Array(a) => a.iter().for_each(|v| extensions(v, out)),
        Value::Object(o) => o.iter().filter(|(k, _)| *k != "extras").for_each(|(_, v)| extensions(v, out)),
        _ => {}
    }
}

fn glb(s: &Scene) -> Vec<u8> {
    write_glb(s, &GlbOptions { name: "House", ..GlbOptions::default() }).unwrap()
}

#[test]
fn a_scene_is_a_valid_glb_with_shared_meshes_and_a_hierarchy() {
    let s = scene();
    let info = |h: bidcad_doc::Handle| if h.0 == 0x13 { BTreeMap::from([("mark".to_string(), "S-1".to_string())]) } else { BTreeMap::new() };
    let bytes = write_glb(&s, &GlbOptions { name: "House", textures: Some(&textures), info: Some(&info), sun: true, ground: true }).unwrap();
    let (doc, _) = strict(&bytes);
    let nodes = list(&doc, "nodes");
    // The two stools share a mesh, and so do the walls; the ground is one more.
    assert_eq!((list(&doc, "meshes").len(), nodes.iter().filter(|n| n.get("mesh").is_some()).count()), (7, 9));
    let node = |name: &str| nodes.iter().position(|n| n["name"] == name).unwrap_or_else(|| panic!("{name}"));
    let parent = |i: usize| nodes.iter().position(|n| list(n, "children").iter().any(|c| u(c) == i)).unwrap();
    let ball = node("Ball");
    assert_eq!([nodes[parent(ball)]["name"].as_str(), nodes[parent(parent(ball))]["name"].as_str()], [Some("decoration"), Some("A-FURN")]);
    assert_eq!(nodes[parent(parent(parent(ball)))]["name"], "House");
    assert_eq!(
        nodes[node("Stool")]["extras"],
        json!({"bidcad_handle": "13", "bidcad_layer": "A-FURN", "bidcad_category": "furniture", "bidcad_info": {"mark": "S-1"}})
    );
    assert_eq!(list(&doc["meshes"][u(&nodes[node("Stool")]["mesh"])], "primitives").len(), 2);
    // Colour and roughness for the only material with a pattern; its relief is flat.
    assert_eq!((list(&doc, "images").len(), doc["samplers"][0]["wrapS"].as_u64()), (2, Some(10497)));
    let m = &doc["materials"];
    assert_eq!(m[0].pointer("/pbrMetallicRoughness/baseColorTexture/extensions/KHR_texture_transform/scale"), Some(&json!([2.0, 2.0])));
    assert_eq!(m[4]["extensions"]["KHR_materials_transmission"]["transmissionFactor"], 1.0);
    assert!(m[4]["extensions"]["KHR_materials_ior"]["ior"].as_f64().is_some_and(|v| (v - 1.52).abs() < 1e-6));
    assert!(m[2]["extensions"].get("KHR_materials_clearcoat").is_some());
    assert_eq!(m[5]["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"], 6.0);
    assert_eq!([&m[6]["alphaMode"], &m[4]["alphaMode"]], ["BLEND", "OPAQUE"]);
    // Linear colours: sRGB 0.9 is 0.787.
    assert!((m[1]["pbrMetallicRoughness"]["baseColorFactor"][0].as_f64().unwrap() - 0.7874).abs() < 1e-3);
}

/// The ground is a flat square with a hole where a pool or a basement is open to the sky.
#[test]
fn the_ground_is_open_where_the_scene_says() {
    let area = |s: &Scene| {
        let bytes = write_glb(s, &GlbOptions { name: "House", ground: true, ..GlbOptions::default() }).unwrap();
        let (doc, bin) = strict(&bytes);
        let node = list(&doc, "nodes").iter().find(|n| n["name"] == "Ground").unwrap();
        let part = &doc["meshes"][u(&node["mesh"])]["primitives"][0];
        let start = |a: &Value| u(&doc["bufferViews"][u(&a["bufferView"])]["byteOffset"]) + a.get("byteOffset").map_or(0, u);
        let (p, i) = (&doc["accessors"][u(&part["attributes"]["POSITION"])], &doc["accessors"][u(&part["indices"])]);
        let float = |k: usize| f64::from(f32::from_le_bytes(bin[start(p) + k * 4..][..4].try_into().unwrap()));
        let index = |k: usize| match u(&i["componentType"]) {
            5123 => usize::from(u16::from_le_bytes(bin[start(i) + k * 2..][..2].try_into().unwrap())),
            _ => u32::from_le_bytes(bin[start(i) + k * 4..][..4].try_into().unwrap()) as usize,
        };
        let corner = |k: usize| Vec3::new(float(index(k) * 3), float(index(k) * 3 + 1), float(index(k) * 3 + 2));
        (0..u(&i["count"]) / 3).map(|t| (corner(3 * t + 1) - corner(3 * t)).cross(corner(3 * t + 2) - corner(3 * t)).len() / 2.0).sum::<f64>()
    };
    let mut s = scene();
    let whole = area(&s);
    s.ground_openings = vec![[(8.0, 1.0), (13.0, 1.0), (13.0, 4.0), (8.0, 4.0)].map(|(x, y)| Vec2::new(x, y)).to_vec()];
    let open = area(&s);
    assert!((whole - open - 15.0).abs() < 0.05, "{whole} {open}");
}

#[test]
fn lights_are_photometric_and_cameras_vertical() {
    let (doc, _) = strict(&write_glb(&scene(), &GlbOptions { sun: true, ..GlbOptions::default() }).unwrap());
    let l = &doc["extensions"]["KHR_lights_punctual"]["lights"];
    let close = |v: &Value, want: f64| assert!((v.as_f64().unwrap() / want - 1.0).abs() < 1e-9, "{v} is not {want}");
    let pi = std::f64::consts::PI;
    // 683 lm per watt over the sphere; a flat panel sends a π-th of its flux ahead; the sun in lux.
    close(&l[0]["intensity"], 15.0 * 683.0 / (4.0 * pi));
    // All the light of a spot goes into its cone, fading from 0.3 to 0.5 radians.
    let share = (1.0 - (0.3f64.cos() + 0.5f64.cos()) / 2.0) / 2.0;
    close(&l[1]["intensity"], 40.0 * 683.0 / (4.0 * pi * share));
    close(&l[1]["spot"]["outerConeAngle"], 0.5);
    close(&l[1]["spot"]["innerConeAngle"], 0.3);
    close(&l[2]["intensity"], 30.0 * 683.0 / pi);
    let sun = l[3]["intensity"].as_f64().unwrap() / 683.0;
    assert!((3.0..4.5).contains(&sun), "{sun}");
    let nodes = list(&doc, "nodes");
    let area = nodes.iter().find(|n| n["name"] == "Ceiling").unwrap();
    assert_eq!((&area["extras"]["bidcad_light"]["kind"], &area["extras"]["bidcad_light"]["size"]), (&json!("area"), &json!([1.2, 0.6])));
    let c = &doc["cameras"];
    let (h, w) = (1.1f64, 320.0 / 180.0);
    close(&c[0]["perspective"]["yfov"], 2.0 * ((h / 2.0).tan() / w).atan());
    close(&c[0]["perspective"]["aspectRatio"], w);
    close(&c[1]["orthographic"]["xmag"], 4.0);
}

/// The cameras of a file for upright pictures see the middle of their view, and come back as they are.
#[test]
fn upright_pictures_do_not_see_more_above_and_below() {
    let of = |width, height| {
        let mut s = scene();
        (s.settings.width, s.settings.height) = (width, height);
        write_glb(&s, &GlbOptions::default()).unwrap()
    };
    let (flat, upright) = (of(1600, 1200), of(1080, 1920));
    let yfov = |b: &[u8]| strict(b).0["cameras"][0]["perspective"]["yfov"].as_f64().unwrap();
    assert!((yfov(&upright) - yfov(&flat)).abs() < 1e-6);
    let seen = |b: &[u8]| -> Vec<Shape3d> {
        let got = read_gltf(b, &Default::default()).unwrap();
        got.objects.into_iter().map(|o| o.shape.clone()).filter(|s| matches!(s, Shape3d::Camera { .. })).collect()
    };
    assert_eq!(seen(&upright), seen(&flat));
}

/// The corners of an object's triangles in the world.
fn corners(m: &Model3d) -> Vec<[Vec3; 3]> {
    let Shape3d::Mesh { mesh } = &m.shape else { panic!("{:?}", m.shape) };
    let p = |i: u32| mesh.points[i as usize].map(f64::from);
    mesh.triangles.iter().map(|t| t.map(p).map(|[x, y, z]| m.placement.apply(Vec3::new(x, y, z)))).collect()
}

/// What the scene draws: for each node and part, name, material and corners in metres.
fn expected(s: &Scene) -> Vec<(String, String, Vec<[Vec3; 3]>)> {
    let mut out = Vec::new();
    for n in &s.nodes {
        let m = &s.meshes[n.mesh as usize];
        for p in &m.parts {
            let tris = m.indices[p.start as usize..(p.start + p.count) as usize].as_chunks::<3>().0;
            let at = |i: u32| {
                let [x, y, z] = m.positions[i as usize].map(f64::from);
                n.transform.apply(Vec3::new(x, y, z))
            };
            let material = s.materials[p.material as usize].name.clone();
            // Objects of several materials come apart, each part named after its part or material.
            let part = if p.name.is_empty() { &material } else { &p.name };
            let name = if m.parts.len() > 1 { format!("{} ({part})", n.name) } else { n.name.clone() };
            out.push((name, material, tris.iter().map(|t| t.map(at)).collect()));
        }
    }
    out
}

fn same(a: &[[Vec3; 3]], b: &[[Vec3; 3]], unit: f64) {
    assert_eq!(a.len(), b.len());
    for (p, q) in a.iter().flatten().zip(b.iter().flatten()) {
        assert!((*p * unit - *q).len() < 1e-5, "{p:?} is not {q:?}");
    }
}

#[test]
fn a_glb_read_back_is_the_same_model() {
    let s = scene();
    let o = GlbOptions { name: "House", textures: Some(&textures), info: None, sun: true, ground: true };
    let bytes = write_glb_with(&s, &o, MeshDetail::Full).unwrap();
    for unit in [1.0, 0.001, 0.3048] {
        let got = read_3d(&bytes, "house.glb", None, &ImportOptions { drawing_unit: unit, ..ImportOptions::default() }).unwrap();
        assert!(got.notes.is_empty(), "{:?}", got.notes);
        let mut want = expected(&s);
        want.sort_by(|a, b| a.0.cmp(&b.0).then(a.2[0][0].x.total_cmp(&b.2[0][0].x)));
        let mut meshes: Vec<&Model3d> = got.objects.iter().filter(|o| matches!(o.shape, Shape3d::Mesh { .. })).collect();
        meshes.sort_by(|a, b| a.name.cmp(&b.name).then(corners(a)[0][0].x.total_cmp(&corners(b)[0][0].x)));
        assert_eq!(meshes.len(), want.len());
        for (m, (name, material, tris)) in meshes.iter().zip(&want) {
            assert_eq!((&m.name, &m.material), (name, material));
            same(&corners(m), tris, unit);
        }
        // Placements, not only corners: the same as in the scene, positions in drawing units.
        let stool = meshes.iter().find(|m| m.name == "Stool (top)" && m.placement.m[2][2] == 2.0).unwrap();
        assert!((stool.placement.m[0][3] * unit - 3.6).abs() < 1e-9 && (stool.placement.m[1][0] - 0.5).abs() < 1e-12);
        assert_eq!(stool.category, Category3d::Furniture);
        let i = got.objects.iter().position(|o| o.name == "Ball").unwrap();
        assert_eq!((got.layers[i].as_str(), got.layers.len()), ("A-FURN", got.objects.len()));
        // Instances share their triangles.
        let shared: Vec<_> = got
            .objects
            .iter()
            .filter(|o| o.name == "Stool (top)")
            .filter_map(|o| if let Shape3d::Mesh { mesh } = &o.shape { Some(mesh) } else { None })
            .collect();
        assert!(std::sync::Arc::ptr_eq(shared[0], shared[1]));
        // Materials exactly; the unused grass is not brought.
        assert_eq!(got.materials, s.materials[..7]);
        let lights: Vec<&Shape3d> = got.objects.iter().map(|o| &o.shape).filter(|s| matches!(s, Shape3d::Light { .. })).collect();
        assert_eq!(lights.len(), 3, "the daylight sun is a setting, not an object");
        assert!(
            matches!(lights[2], Shape3d::Light { kind: LightKind::Area, power, size, .. } if *power == 30.0 && (size.x * unit - 1.2).abs() < 1e-9)
        );
        assert!(got.objects.iter().any(|o| matches!(o.shape, Shape3d::Camera { fov, .. } if fov == 1.1) && o.name == "Entrance"));
        assert!(
            got.objects
                .iter()
                .any(|o| matches!(o.shape, Shape3d::Camera { ortho, exposure, .. } if (ortho * unit - 8.0).abs() < 1e-9 && exposure == 2.0))
        );
    }
}

/// Without BidCad's extras the same comes from the standard fields.
#[test]
fn standard_fields_alone_give_materials_lights_and_cameras() {
    let s = scene();
    let bytes = glb(&s);
    let at = bytes.windows(6).position(|w| w == b"BidCad").unwrap();
    let mut other = bytes.clone();
    other[at..at + 6].copy_from_slice(b"Others");
    let got = read_gltf(&other, &metres()).unwrap();
    assert_eq!(got.materials.len(), 7);
    for (m, w) in got.materials.iter().zip(&s.materials) {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(
            m.color.iter().zip(w.color).all(|(a, b)| near(*a, b)) && near(m.roughness, w.roughness) && near(m.metallic, w.metallic),
            "{m:?} {w:?}"
        );
        assert!(
            near(m.opacity, w.opacity)
                && near(m.transmission, w.transmission)
                && near(m.ior, w.ior)
                && near(m.clearcoat, w.clearcoat)
                && near(m.emission_strength, w.emission_strength)
        );
    }
    let lamp = |k| {
        got.objects
            .iter()
            .find_map(|o| match &o.shape {
                Shape3d::Light { kind, power, angle, blend, .. } if *kind == k => Some((*power, *angle, *blend)),
                _ => None,
            })
            .unwrap()
    };
    let (power, angle, blend) = lamp(LightKind::Spot);
    assert!((power - 40.0).abs() < 1e-9 && (angle - 1.0).abs() < 1e-9 && (blend - 0.4).abs() < 1e-9);
    assert!((lamp(LightKind::Point).0 - 15.0).abs() < 1e-9);
    assert!(got.objects.iter().any(|o| matches!(o.shape, Shape3d::Camera { fov, .. } if (fov - 1.1).abs() < 1e-9)));
}

/// People of several sizes and sides, the figure once.
#[test]
fn mirrored_people_stand_right_in_a_glb() {
    let s = people();
    let o = GlbOptions { name: "People", textures: None, info: None, sun: false, ground: false };
    check_people(&write_glb_with(&s, &o, MeshDetail::Full).unwrap(), &s);
}

/// A shape in other materials names the same triangles, unless only one of them needs texture coordinates.
#[test]
fn a_shape_in_several_materials_is_in_a_glb_once() {
    let mut s = scene();
    s.lights.clear();
    s.cameras.clear();
    let mut dressed = |mesh: &SceneMesh, materials: [u32; 2]| {
        let mut m = mesh.clone();
        m.parts.iter_mut().zip(materials).for_each(|(p, to)| p.material = to);
        s.meshes.push(Arc::new(m));
        s.meshes.len() as u32 - 1
    };
    let stool = boxed(0.5, 0.5, 0.5, &[2, 3]);
    let meshes = [[2, 3], [1, 2], [0, 3]].map(|m| dressed(&stool, m));
    let node = s.nodes[0].clone();
    s.nodes = meshes.map(|mesh| Node { mesh, transform: at(f64::from(mesh), 0.0, 0.0), ..node.clone() }).to_vec();
    let (doc, _) = strict(&write_glb(&s, &GlbOptions { name: "House", textures: Some(&textures), ..GlbOptions::default() }).unwrap());
    let parts: Vec<&Value> = list(&doc, "meshes").iter().flat_map(|m| list(m, "primitives")).collect();
    let points = |i: usize| u(&parts[i]["attributes"]["POSITION"]);
    assert_eq!((parts.len(), parts.iter().map(|p| u(&p["material"])).collect::<Vec<_>>()), (6, vec![2, 3, 1, 2, 0, 3]));
    assert_eq!([points(0), points(1), points(1)], [points(2), points(3), points(5)]);
    assert!(points(4) != points(0) && parts[4]["attributes"].get("TEXCOORD_0").is_some());
}

/// Sheared, mirrored, flattened and damaged placements stay valid files with the same surface.
#[test]
fn awkward_placements_and_meshes() {
    let mut s = scene();
    s.lights.clear();
    s.cameras.clear();
    let mut shear = at(1.0, 0.0, 0.0);
    shear.m[0][1] = 0.5;
    let mut mirror = at(5.0, 0.0, 0.0);
    mirror.m[0][0] = -1.0;
    let mut both = shear.mul(&mirror);
    both.m[2][2] = -3.0;
    for (n, m) in s.nodes.iter_mut().zip([shear, mirror, both]) {
        n.transform = m;
    }
    s.nodes.truncate(3);
    let (doc, _) = strict(&glb(&s));
    assert_eq!(list(&doc, "meshes").len(), 3, "sheared objects have a mesh of their own");
    let got = read_gltf(&glb(&s), &metres()).unwrap();
    let want = expected(&s);
    for o in &got.objects {
        let (_, _, tris) = want.iter().find(|w| w.0 == o.name).unwrap();
        // Closed boxes that face out: a mirroring placement turns the winding, as programs expect.
        let volume: f64 = corners(o).iter().map(|[a, b, c]| a.dot(b.cross(*c))).sum();
        let m = &o.placement.m;
        let [x, y, z] = [0, 1, 2].map(|k| Vec3::new(m[0][k], m[1][k], m[2][k]));
        assert!(volume * x.cross(y).dot(z) > 0.0, "{} is inside out", o.name);
        assert_eq!(corners(o).len(), tris.len());
        for (g, w) in corners(o).iter().zip(tris) {
            // The same corners, whatever the winding.
            assert!(w.iter().all(|p| g.iter().any(|q| (*p - *q).len() < 1e-5)));
        }
    }
    // Broken parts, indices and numbers.
    let mut broken = boxed(1.0, 1.0, 1.0, &[99]);
    broken.positions[0] = [f32::NAN, f32::INFINITY, 0.0];
    broken.normals[1] = [0.0; 3];
    broken.indices[4] = 5000;
    broken.parts[0].count = u32::MAX;
    let mut empty = boxed(1.0, 1.0, 1.0, &[0]);
    empty.parts[0].start = 4000;
    s.meshes = vec![std::sync::Arc::new(broken), std::sync::Arc::new(empty)];
    s.nodes[1].transform = Mat4 { m: [[f64::NAN; 4]; 4] };
    s.nodes[2].mesh = 7;
    let (doc, _) = strict(&glb(&s));
    assert_eq!(list(&doc, "meshes").len(), 1);
    strict(&glb(&Scene::default()));
}

/// A square of another program: +Y up, an unaligned interleaved buffer, 8-bit indices, nested
/// nodes, embedded as text.
fn foreign() -> Value {
    let mut b: Vec<u8> = vec![0, 1, 2, 0, 2, 3, 9, 9];
    for (x, z) in [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        for v in [x, 0.0, z, 0.0, 1.0, 0.0] {
            b.extend(v.to_le_bytes());
        }
    }
    json!({
        "asset": {"version": "2.0", "generator": "Some program"},
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {"children": [1], "translation": [1.0, 2.0, 3.0], "extras": 5},
            {"name": "Lid", "mesh": 0, "rotation": [0.0, FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2], "scale": [2.0, 1.0, 1.0]},
        ],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 1, "NORMAL": 2}, "indices": 0, "material": 0}, {"mode": 1, "attributes": {"POSITION": 1}}]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [0.5, 0.0, 1.0, 1.0]}}],
        "accessors": [
            {"bufferView": 0, "componentType": 5121, "count": 6, "type": "SCALAR"},
            {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3"},
            {"bufferView": 1, "byteOffset": 12, "componentType": 5126, "count": 4, "type": "VEC3"},
        ],
        "bufferViews": [{"buffer": 0, "byteLength": 6}, {"buffer": 0, "byteOffset": 8, "byteLength": 96, "byteStride": 24}],
        "buffers": [{"byteLength": b.len(), "uri": format!("data:application/octet-stream;base64,{}", base64(&b))}],
    })
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let v = c.iter().fold(0u32, |a, b| (a << 8) | u32::from(*b)) << (8 * (3 - c.len()));
        (0..4).for_each(|i| out.push(if i <= c.len() { T[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' }));
    }
    out
}

fn read_json(v: &Value) -> Result<bidcad_io::model3d::Imported, String> {
    read_gltf(v.to_string().as_bytes(), &metres()).map_err(|e| e.to_string())
}

#[test]
fn files_of_other_programs() {
    let got = read_json(&foreign()).unwrap();
    assert_eq!((got.objects.len(), got.objects[0].name.as_str(), got.materials[0].name.as_str()), (1, "Lid", "Material 1"));
    assert_eq!(got.notes, ["1 sets of points, lines or triangle strips were not imported."]);
    let m = &got.materials[0];
    assert!((m.color[0] - 0.7354).abs() < 1e-3 && m.metallic == 1.0 && m.roughness == 1.0);
    // (1, 0, 0) doubled in x, turned a quarter around +Y to -Z, moved, then +Y up to +Z up.
    let c = corners(&got.objects[0]);
    assert!((c[0][0] - Vec3::new(1.0, -3.0, 2.0)).len() < 1e-6, "{c:?}");
    assert!((c[0][1] - Vec3::new(1.0, -1.0, 2.0)).len() < 1e-6, "{c:?}");
    // The same file taken as +Z up already, in inches.
    let opts = ImportOptions { up: Some(UpAxis::Z), file_unit: Some(0.0254), ..metres() };
    let c = corners(&read_gltf(foreign().to_string().as_bytes(), &opts).unwrap().objects[0]);
    assert!((c[0][0] - Vec3::new(0.0254, 0.0508, 0.0762)).len() < 1e-6, "{c:?}");
}

#[test]
fn what_cannot_be_read_is_refused_clearly() {
    let edit = |f: &dyn Fn(&mut Value)| {
        let mut v = foreign();
        f(&mut v);
        read_json(&v)
    };
    let refuse = |what: &str, f: &dyn Fn(&mut Value)| {
        let e = edit(f).unwrap_err();
        assert!(e.contains(what), "{e:?} does not say {what:?}");
    };
    refuse("sparse", &|v| v["accessors"][1]["sparse"] = json!({"count": 1}));
    refuse("compressed", &|v| v["meshes"][0]["primitives"][0]["extensions"] = json!({"KHR_draco_mesh_compression": {}}));
    refuse("compressed", &|v| v["extensionsRequired"] = json!(["EXT_meshopt_compression"]));
    refuse("ACME_thing", &|v| v["extensionsRequired"] = json!(["ACME_thing"]));
    refuse("separate file", &|v| v["buffers"][0]["uri"] = json!("../../etc/passwd"));
    refuse("base64", &|v| v["buffers"][0]["uri"] = json!("data:x;base64,!!!!"));
    refuse("version 2", &|v| v["asset"]["version"] = json!("1.0"));
    refuse("loop", &|v| v["nodes"][1]["children"] = json!([0]));
    refuse("loop", &|v| v["nodes"][1]["children"] = json!([1]));
    refuse("loop", &|v| v["nodes"][0]["children"] = json!([1, 1, 1, 1]));
    refuse("does not exist", &|v| v["nodes"][0]["children"] = json!([77]));
    refuse("does not exist", &|v| v["nodes"][1]["mesh"] = json!(3));
    refuse("does not exist", &|v| v["accessors"][1]["count"] = json!(2));
    refuse("out of range", &|v| v["accessors"][0]["count"] = json!(u64::MAX));
    refuse("out of range", &|v| v["accessors"][1]["count"] = json!(4_000_000_000u64));
    refuse("out of range", &|v| v["accessors"][1]["byteOffset"] = json!(u64::MAX));
    refuse("out of range", &|v| v["bufferViews"][1]["byteOffset"] = json!(u64::MAX - 5));
    refuse("out of range", &|v| v["bufferViews"][1]["byteStride"] = json!(2));
    refuse("type", &|v| v["accessors"][1]["type"] = json!("VEC2"));
    refuse("type", &|v| v["meshes"][0]["primitives"][0]["indices"] = json!(1));
    refuse("has no data", &|v| v["accessors"][1]["bufferView"] = json!(null));
    refuse("shorter", &|v| v["buffers"][0]["byteLength"] = json!(1_000_000));
    // Placements beyond the drawing's range are left out with a note.
    let far = edit(&|v| v["nodes"][0]["translation"] = json!([1e300, 0, 0])).unwrap();
    assert!(far.objects.is_empty() && far.notes.iter().any(|n| n.contains("too far")));
    // Thousands of nested nodes.
    let deep = edit(&|v| {
        let nodes: Vec<Value> = (0..5000).map(|i| if i < 4999 { json!({"children": [i + 1]}) } else { json!({}) }).collect();
        v["nodes"] = json!(nodes);
    });
    assert!(deep.unwrap_err().contains("nested too deeply"));
}

#[test]
fn hostile_bytes_never_panic() {
    let bytes = glb(&scene());
    for n in (0..2000).chain((2000..bytes.len()).step_by(997)) {
        assert!(read_gltf(&bytes[..n], &metres()).is_err(), "{n}");
    }
    // A repeatable walk of changed bytes, most in the JSON.
    let json = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let mut x = 0x2545_F491u32;
    for i in 0..1500 {
        let mut b = bytes.clone();
        for _ in 0..3 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let at = x as usize % if i % 4 == 0 { b.len() } else { json };
            b[at] = (x >> 11) as u8;
        }
        if let Ok(m) = read_gltf(&b, &metres()) {
            assert!(m.objects.iter().all(|o| o.placement.m.iter().flatten().all(|v| v.is_finite())));
        }
    }
    for b in [b"".as_slice(), b"g", b"glTF", b"{", b"{}", b"[]", b"null", &[0u8; 1000], &[b'{'; 1000], b"glTF\x02\0\0\0\xff\xff\xff\xff"] {
        assert!(read_gltf(b, &metres()).is_err());
    }
    assert!(read_gltf(foreign().to_string().as_bytes(), &ImportOptions { drawing_unit: 0.0, ..ImportOptions::default() }).is_err());
    assert!(read_3d(b"abcdef", "x.3ds", None, &metres()).unwrap_err().to_string().contains(".3ds"));
}

/// Reduced meshes keep their shape, normals, parts and texture coordinates.
#[test]
fn light_meshes_look_like_the_original() {
    let mut s = scene();
    let o = GlbOptions { name: "House", textures: Some(&textures), ..GlbOptions::default() };
    let size = |s: &Scene, detail| write_glb_with(s, &o, detail).unwrap().len();
    // A ball with texture coordinates in two materials, the lower half of the first one.
    let n = 96u32;
    let mut ball = bidcad_scene::SceneMesh::default();
    for j in 0..=n {
        for i in 0..=2 * n {
            let (a, b) = (i as f32 / n as f32 * std::f32::consts::PI, j as f32 / n as f32 * std::f32::consts::PI);
            let v = [b.sin() * a.cos(), b.sin() * a.sin(), -b.cos()];
            ball.positions.push(v.map(|c| c * 0.4));
            ball.normals.push(v);
            // Seen from above.
            ball.uvs.push([v[0] * 0.4, v[1] * 0.4]);
        }
    }
    for (j, i) in (0..n).flat_map(|j| (0..2 * n).map(move |i| (j, i))) {
        let a = j * (2 * n + 1) + i;
        ball.indices.extend([a, a + 1, a + 2 * n + 2, a, a + 2 * n + 2, a + 2 * n + 1]);
    }
    let half = ball.indices.len() as u32 / 2;
    let part = |start, material| bidcad_scene::MeshPart { name: String::new(), start, count: half, material };
    ball.parts = vec![part(0, 0), part(half, 1)];
    s.meshes[3] = std::sync::Arc::new(ball);
    let (full, light) = (size(&s, MeshDetail::Full), size(&s, MeshDetail::Light));
    assert!(light * 3 < full, "{light} of {full}");
    let bytes = write_glb(&s, &o).unwrap();
    let (doc, bin) = strict(&bytes);
    let ball = list(&doc, "nodes").iter().find(|n| n["name"] == "Ball").unwrap();
    let parts = list(&doc["meshes"][u(&ball["mesh"])], "primitives");
    assert_eq!(parts.iter().map(|p| u(&p["material"])).collect::<Vec<_>>(), [0, 1]);
    let read = |a: &Value, width: usize| -> Vec<Vec<f64>> {
        let a = &doc["accessors"][u(a)];
        let from = u(&doc["bufferViews"][u(&a["bufferView"])]["byteOffset"]);
        let four = bin[from..from + u(&a["count"]) * width * 4].as_chunks::<4>().0;
        four.chunks(width).map(|c| c.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect()).collect()
    };
    let a = &parts[0]["attributes"];
    let (p, n, t) = (read(&a["POSITION"], 3), read(&a["NORMAL"], 3), read(&a["TEXCOORD_0"], 2));
    for ((p, n), t) in p.iter().zip(&n).zip(&t) {
        assert!((0..3).all(|k| (p[k] - n[k] * 0.4).abs() < 1e-3), "{p:?} {n:?}");
        assert!((t[0] - p[0]).abs() < 0.012 && (t[1] + p[1]).abs() < 0.012, "{p:?} {t:?}");
    }
    let got = read_gltf(&bytes, &metres()).unwrap();
    let mut volume = 0.0;
    for o in got.objects.iter().filter(|o| o.name.starts_with("Ball")) {
        let c = corners(o);
        // The border between the materials stays where it was.
        let z: Vec<f64> = c.iter().flatten().map(|p| p.z - 0.4).collect();
        let edge = if o.material == "Tiles" { z.iter().copied().fold(f64::MIN, f64::max) } else { z.iter().copied().fold(f64::MAX, f64::min) };
        assert!(edge.abs() < 2e-3, "{edge}");
        volume += c.iter().map(|t| t.map(|p| p - Vec3::new(2.6, 1.6, 0.4))).map(|[a, b, c]| a.cross(b).dot(c) / 6.0).sum::<f64>();
    }
    assert!((volume / (4.0 / 3.0 * std::f64::consts::PI * 0.064) - 1.0).abs() < 0.015, "{volume}");
}

/// Images say what they must and no more: few colours as PNG, noise as JPEG, one colour as a
/// number.
#[test]
fn images_take_the_shortest_form() {
    let s = scene();
    let noise = |k: u32| {
        let mut x = k;
        let mut next = move || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 26) as u8
        };
        Image { width: 512, height: 512, rgba: (0..512 * 512).flat_map(|_| [90 + next(), 80 + next(), 70 + next(), 128]).collect() }
    };
    let flat = |c: [u8; 4]| Image { width: 512, height: 512, rgba: c.repeat(512 * 512) };
    let two = Image {
        width: 512,
        height: 512,
        rgba: (0..512 * 512).flat_map(|i| if i % 64 < 3 { [90, 90, 90, 255] } else { [220, 210, 200, 255] }).collect(),
    };
    let write = |color: &Image, normal: &Image, surface: &Image| {
        let bake = |m: &bidcad_doc::Material3d| {
            (m.name == "Tiles").then(|| BakedTextures {
                color: Some(color.clone()),
                normal: Some(normal.clone()),
                surface: Some(surface.clone()),
                size: [1.0, 1.0],
                ..BakedTextures::default()
            })
        };
        strict(&write_glb(&s, &GlbOptions { textures: Some(&bake), ..GlbOptions::default() }).unwrap()).0
    };
    let doc = write(&noise(1), &two, &noise(3));
    let kinds: Vec<_> = list(&doc, "images").iter().map(|i| i["mimeType"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["image/jpeg", "image/jpeg", "image/png"]);
    let long = |i: usize| u(&doc["bufferViews"][u(&doc["images"][i]["bufferView"])]["byteLength"]);
    assert!(long(0) < 200_000 && long(1) < 70_000 && long(2) < 3000, "{} {} {}", long(0), long(1), long(2));
    let doc = write(&flat([255, 0, 0, 90]), &flat([128, 128, 255, 255]), &flat([255, 51, 255, 255]));
    assert!(doc.get("images").is_none());
    let pbr = &doc["materials"][0]["pbrMetallicRoughness"];
    assert_eq!(pbr["baseColorFactor"], json!([1.0, 0.0, 0.0, 1.0]));
    assert!((pbr["roughnessFactor"].as_f64().unwrap() - 0.2).abs() < 1e-6 && pbr["metallicFactor"] == 1.0);
    // Nothing with an image: no texture coordinates either.
    assert!(list(&doc, "meshes").iter().flat_map(|m| list(m, "primitives")).all(|p| p["attributes"].get("TEXCOORD_0").is_none()));
}

/// A picture lies where it is told, once, with its light: in GLB and in OBJ.
#[test]
fn a_picture_is_an_image_with_a_place_and_light() {
    let s = scene();
    let image =
        |c: [u8; 4]| Image { width: 16, height: 8, rgba: (0..16 * 8).flat_map(|i| if i % 16 < 8 { c } else { [20, 60, 220, 255] }).collect() };
    let place = PicturePlace { map: [[0.5, 0.0, 0.25], [0.0, 2.0, -1.0]], repeat: false };
    let bake = |place: PicturePlace| {
        move |m: &bidcad_doc::Material3d| {
            (m.name == "Tiles").then(|| BakedTextures {
                color: Some(image([230, 30, 30, 255])),
                glow: Some((image([250, 0, 0, 255]), 4.0)),
                picture: Some(place),
                ..BakedTextures::default()
            })
        }
    };
    let once = bake(place);
    let doc = strict(&write_glb(&s, &GlbOptions { textures: Some(&once), ..GlbOptions::default() }).unwrap()).0;
    let m = list(&doc, "materials").iter().find(|m| m["name"] == "Tiles").unwrap();
    let color = &m["pbrMetallicRoughness"]["baseColorTexture"];
    assert!(color["index"].is_number() && color.get("extensions").is_none(), "{m}");
    assert!(m["emissiveTexture"]["index"].is_number(), "{m}");
    assert_eq!(
        (&m["emissiveFactor"], &m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"]),
        (&json!([1.0, 1.0, 1.0]), &json!(4.0))
    );
    let wrap = |doc: &Value, m: &Value| {
        let t = &doc["textures"][u(&m["pbrMetallicRoughness"]["baseColorTexture"]["index"])];
        doc["samplers"][u(&t["sampler"])]["wrapS"].as_u64()
    };
    assert_eq!(wrap(&doc, m), Some(33071), "its edge goes on, it does not come again");
    let again = bake(PicturePlace { repeat: true, ..place });
    let doc = strict(&write_glb(&s, &GlbOptions { textures: Some(&again), ..GlbOptions::default() }).unwrap()).0;
    assert_eq!(wrap(&doc, list(&doc, "materials").iter().find(|m| m["name"] == "Tiles").unwrap()), Some(10497));

    let files = write_obj(&s, &ObjOptions { name: "house", textures: Some(&once), ..ObjOptions::default() }).unwrap();
    let text = |end: &str| String::from_utf8(files.iter().find(|f| f.0.ends_with(end)).unwrap().1.clone()).unwrap();
    let mtl = text(".mtl");
    assert!(mtl.contains("map_Kd -clamp on ") && mtl.contains("map_Ke -clamp on ") && mtl.contains("Ke 4"), "{mtl}");
    assert_eq!(files.iter().filter(|f| f.0.ends_with(".png")).count(), 2);
}
