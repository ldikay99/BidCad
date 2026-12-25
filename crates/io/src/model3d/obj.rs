//! Wavefront OBJ meshes with their MTL materials (the published OBJ and MTL text formats).
//!
//! Colours are written and read as sRGB, the values most programs show. Roughness goes both as
//! `Pr` (physically based extension) and as the `Ns` shininess it corresponds to.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use bidcad_doc::{MAX_MESH_TRIANGLES, Material3d, MeshData3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::Scene;

use super::{
    ImportOptions, Imported, MAX_IMPORT_OBJECTS, NormalMap, PicturePlace, TexturesOf, Triangulator, UpAxis, check_import, clean_material, clean_text,
    file_stem, import_scale, is_finite, mesh_object, mesh_parts, mirrors, too_many_objects, too_many_triangles, unique_name, vec3,
};
use crate::{IoError, ReadError, Result};

/// How [`write_obj`] writes.
#[derive(Clone, Copy)]
pub struct ObjOptions<'a> {
    /// Name of the files; "model" when empty.
    pub name: &'a str,
    /// Metres in one unit of the file.
    pub unit: f64,
    pub up: UpAxis,
    /// Images of materials with a pattern (written as PNG files beside the OBJ).
    pub textures: Option<TexturesOf<'a>>,
}

impl Default for ObjOptions<'_> {
    fn default() -> Self {
        ObjOptions { name: "", unit: 1.0, up: UpAxis::Y, textures: None }
    }
}

/// A name as one word of an OBJ or MTL line.
fn word(s: &str) -> String {
    let w: String = s.trim().chars().map(|c| if c.is_whitespace() || c.is_control() || c == '#' { '_' } else { c }).collect();
    if w.is_empty() { "unnamed".into() } else { w }
}

/// A whole number with `width` digits at least.
fn digits(out: &mut String, mut n: u64, width: usize) {
    let mut text = [b'0'; 20];
    let mut from = text.len();
    for (i, d) in text.iter_mut().enumerate().rev() {
        *d = b'0' + (n % 10) as u8;
        n /= 10;
        from = i;
        if n == 0 && 20 - i >= width {
            break;
        }
    }
    out.extend(text.iter().skip(from).map(|d| char::from(*d)));
}

/// A number with six decimals at most.
fn num(out: &mut String, v: f64) {
    let v = if v.is_finite() { v } else { 0.0 };
    // Nearly every number of a model: its millionths fit a whole number, and are not so near a half
    // that only the exact digits tell which way to round.
    let millionths = v.abs() * 1e6;
    let floor = millionths.trunc();
    let rest = millionths - floor;
    if millionths < 1e13 && (rest - 0.5).abs() > 0.01 {
        let n = floor as u64 + u64::from(rest > 0.5);
        out.push(' ');
        if v < 0.0 && n > 0 {
            out.push('-');
        }
        digits(out, n / 1_000_000, 1);
        let (mut part, mut width) = (n % 1_000_000, 6);
        if part > 0 {
            while part % 10 == 0 {
                (part, width) = (part / 10, width - 1);
            }
            out.push('.');
            digits(out, part, width);
        }
        return;
    }
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let _ = write!(out, " {}", if s == "-0" { "0" } else { s });
}

fn line(out: &mut String, key: &str, values: &[f64]) {
    out.push_str(key);
    values.iter().for_each(|v| num(out, *v));
    out.push('\n');
}

/// The images of a material as PNG files: colour, normals and light.
#[derive(Default)]
struct Maps {
    files: [Option<Vec<u8>>; 3],
    /// How strong the light is.
    glow: Option<f32>,
    picture: Option<PicturePlace>,
}

/// The scene as `<name>.obj`, `<name>.mtl` and the images its materials use. Every object is
/// an `o` in the groups of its layer and category.
pub fn write_obj(scene: &Scene, opts: &ObjOptions) -> Result<Vec<(String, Vec<u8>)>> {
    if !(opts.unit.is_finite() && opts.unit > 0.0) {
        return Err(IoError::Format("the unit of an OBJ file must be a positive length in metres".into()));
    }
    let stem = file_stem(opts.name);
    let mut taken = HashSet::new();
    let names: Vec<String> =
        scene.materials.iter().enumerate().map(|(i, m)| word(&unique_name(&word(&m.name), &format!("material_{}", i + 1), &mut taken))).collect();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut mtl = String::new();
    let mut sizes: Vec<[f64; 2]> = Vec::new();
    let mut patterned: Vec<bool> = Vec::new();
    let mut places_of: Vec<Option<PicturePlace>> = Vec::new();
    let jobs: Vec<_> = scene.materials.iter().zip(super::used_materials(scene)).collect();
    // The images as PNG files, only of materials something is drawn with.
    let images = crate::parallel::map(&jobs, |(m, used)| {
        let baked = opts.textures.filter(|_| *used).and_then(|f| f(m))?;
        let file = |i: &Option<super::Image>| i.as_ref().and_then(super::Image::to_png);
        let light = baked.glow.as_ref().and_then(|g| g.0.to_png());
        let glow = baked.glow.as_ref().map(|g| g.1);
        Some((Maps { files: [file(&baked.color), file(&baked.normal), light], glow, picture: baked.picture }, baked.size))
    });
    for ((m, name), baked) in scene.materials.iter().zip(&names).zip(images) {
        let (maps, size) = baked.unwrap_or_default();
        patterned.push(opts.textures.is_none() || maps.files.iter().any(Option::is_some));
        places_of.push(maps.picture);
        sizes.push(size.map(|s| if s.is_finite() && s > 1e-6 { f64::from(s) } else { 1.0 }));
        write_material(&mut mtl, &clean_material(m.clone()), name, maps, &format!("{stem}_{}", file_stem(name)), &mut files);
    }
    let mut obj = String::new();
    let _ = writeln!(obj, "mtllib {stem}.mtl");
    let up = opts.up.into_file();
    let (mut nv, mut nt, mut nn) = (1usize, 1usize, 1usize);
    for n in scene.nodes.iter().filter(|n| is_finite(&n.transform)) {
        let Some(mesh) = usize::try_from(n.mesh).ok().and_then(|i| scene.meshes.get(i)) else { continue };
        let parts = mesh_parts(mesh);
        if parts.is_empty() {
            continue;
        }
        let _ = writeln!(obj, "o {}\ng {} {}", word(&n.name), word(&n.layer), super::glb::category_key(n.category));
        let to_file = up.mul(&n.transform);
        for p in &mesh.positions {
            let q = to_file.apply(vec3(*p)) * (1.0 / opts.unit);
            line(&mut obj, "v", &[q.x, q.y, q.z]);
        }
        let turn = NormalMap::new(&to_file);
        let normals = mesh.normals.len() == mesh.positions.len();
        for v in mesh.normals.iter().filter(|_| normals) {
            // A ten thousandth of a normal is not seen.
            line(&mut obj, "vn", &turn.apply(*v).map(|c| (f64::from(c) * 1e4).round() / 1e4));
        }
        let uvs = mesh.uvs.len() == mesh.positions.len();
        let flip = mirrors(&n.transform);
        for (_, material, tris) in parts {
            let material = material.and_then(|m| usize::try_from(m).ok());
            if let Some(m) = material.and_then(|m| names.get(m)) {
                let _ = writeln!(obj, "usemtl {m}");
            }
            // Texture coordinates in repeats of this part's pattern, where there is one.
            let uvs = uvs && material.and_then(|m| patterned.get(m)).copied().unwrap_or(true);
            let mut places: Vec<usize> = Vec::new();
            if uvs {
                let [su, sv] = material.and_then(|m| sizes.get(m)).copied().unwrap_or([1.0, 1.0]);
                let picture = material.and_then(|m| places_of.get(m)).copied().flatten();
                places.resize(mesh.uvs.len(), 0);
                for i in tris.iter().flatten().filter_map(|i| usize::try_from(*i).ok()) {
                    if let (Some(to), Some(t)) = (places.get_mut(i).filter(|p| **p == 0), mesh.uvs.get(i)) {
                        let at = picture.map_or([f64::from(t[0]) / su, f64::from(t[1]) / sv], |p| p.apply(*t));
                        line(&mut obj, "vt", &at);
                        *to = nt;
                        nt += 1;
                    }
                }
            }
            let place = |i: usize| places.get(i).copied().unwrap_or(1);
            for [a, b, c] in tris {
                obj.push('f');
                for i in if flip { [a, c, b] } else { [a, b, c] }.map(|i| usize::try_from(i).unwrap_or(0)) {
                    obj.push(' ');
                    digits(&mut obj, (nv + i) as u64, 1);
                    if uvs {
                        obj.push('/');
                        digits(&mut obj, place(i) as u64, 1);
                    }
                    if normals {
                        obj.push_str(if uvs { "/" } else { "//" });
                        digits(&mut obj, (nn + i) as u64, 1);
                    }
                }
                obj.push('\n');
            }
        }
        nv += mesh.positions.len();
        if normals {
            nn += mesh.normals.len();
        }
    }
    let mut out = vec![(format!("{stem}.obj"), obj.into_bytes()), (format!("{stem}.mtl"), mtl.into_bytes())];
    out.append(&mut files);
    Ok(out)
}

fn write_material(out: &mut String, m: &Material3d, name: &str, maps: Maps, image: &str, files: &mut Vec<(String, Vec<u8>)>) {
    let _ = writeln!(out, "newmtl {name}");
    let rgb = |c: [f32; 3]| c.map(f64::from);
    line(out, "Kd", &rgb(m.color));
    let shine = f64::from(0.04 + 0.96 * m.metallic);
    line(out, "Ks", &[shine; 3]);
    let a = f64::from(m.roughness).max(0.02);
    line(out, "Ns", &[(2.0 / (a * a) - 2.0).clamp(0.0, 1000.0)]);
    line(out, "Ni", &[f64::from(m.ior)]);
    // Glass without its own opacity would look solid in programs that only know `d`.
    line(out, "d", &[f64::from(m.opacity * (1.0 - 0.8 * m.transmission))]);
    line(out, "Pr", &[f64::from(m.roughness)]);
    line(out, "Pm", &[f64::from(m.metallic)]);
    if m.transmission > 0.0 {
        line(out, "Tf", &[f64::from(m.transmission); 3]);
    }
    if m.clearcoat > 0.0 {
        line(out, "Pc", &[f64::from(m.clearcoat)]);
    }
    if maps.glow.is_some() || m.emission_strength > 0.0 {
        line(out, "Ke", &rgb(maps.glow.map_or(m.emission.map(|c| c * m.emission_strength), |k| [k; 3])));
    }
    let once = if maps.picture.is_some_and(|p| !p.repeat) { "-clamp on " } else { "" };
    for ((key, what), png) in [("map_Kd", "color"), ("norm", "normal"), ("map_Ke", "light")].into_iter().zip(maps.files) {
        if let Some(png) = png {
            let file = format!("{image}_{what}.png");
            let _ = writeln!(out, "{key} {once}{file}");
            files.push((file, png));
        }
    }
    out.push_str("illum 2\n\n");
}

/// The finite numbers after a keyword.
fn numbers<const N: usize>(words: &mut std::str::SplitAsciiWhitespace) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = words.next()?.parse::<f64>().ok().filter(|v| v.is_finite())?;
    }
    Some(out)
}

fn read_materials(text: &str) -> Vec<Material3d> {
    let mut out: Vec<Material3d> = Vec::new();
    // Whether the material has said its roughness itself.
    let mut rough = false;
    for l in text.lines() {
        let l = l.trim();
        let mut w = l.split_ascii_whitespace();
        let Some(key) = w.next() else { continue };
        if key.eq_ignore_ascii_case("newmtl") {
            if out.len() >= MAX_IMPORT_OBJECTS {
                break;
            }
            out.push(Material3d { name: rest(l), ior: 1.5, ..Material3d::default() });
            rough = false;
            continue;
        }
        let Some(m) = out.last_mut() else { continue };
        match key {
            "Kd" => m.color = numbers::<3>(&mut w).map_or(m.color, |c| c.map(|v| v as f32)),
            "d" => m.opacity = numbers::<1>(&mut w).map_or(m.opacity, |[v]| v as f32),
            "Tr" => m.opacity = numbers::<1>(&mut w).map_or(m.opacity, |[v]| 1.0 - v as f32),
            "Tf" => m.transmission = numbers::<1>(&mut w).map_or(m.transmission, |[v]| v as f32),
            "Ni" => m.ior = numbers::<1>(&mut w).map_or(m.ior, |[v]| v as f32),
            "Pm" => m.metallic = numbers::<1>(&mut w).map_or(m.metallic, |[v]| v as f32),
            "Pc" => m.clearcoat = numbers::<1>(&mut w).map_or(m.clearcoat, |[v]| v as f32),
            "Pr" => {
                if let Some([v]) = numbers::<1>(&mut w) {
                    (m.roughness, rough) = (v as f32, true);
                }
            }
            "Ns" if !rough => {
                if let Some([v]) = numbers::<1>(&mut w) {
                    m.roughness = (2.0 / (v.max(0.0) + 2.0)).sqrt() as f32;
                }
            }
            "Ke" => {
                if let Some(c) = numbers::<3>(&mut w) {
                    let top = c.iter().copied().fold(0.0, f64::max);
                    if top > 0.0 {
                        let strength = top.max(1.0);
                        m.emission = c.map(|v| (v / strength) as f32);
                        m.emission_strength = strength as f32;
                    }
                }
            }
            _ => {}
        }
    }
    for m in &mut out {
        // The writer lowers `d` of glass for programs that know nothing else.
        if m.transmission > 0.0 {
            m.opacity = (m.opacity / (1.0 - 0.8 * m.transmission.clamp(0.0, 1.0))).min(1.0);
        }
        *m = clean_material(std::mem::take(m));
    }
    out
}

/// What follows the keyword of a line, spaces included.
fn rest(l: &str) -> String {
    clean_text(l.split_once(|c: char| c.is_ascii_whitespace()).map_or("", |(_, r)| r))
}

#[derive(Default)]
struct Group {
    object: String,
    material: String,
    mesh: MeshData3d,
    seen: HashMap<[u32; 3], u32>,
    bare_normal: bool,
    bare_uv: bool,
}

/// Index `i` of a list that has `len` entries so far: from 1, or back from the end when
/// negative.
fn index(word: Option<&str>, len: usize) -> Option<u32> {
    let i: i64 = word?.parse().ok()?;
    let len = i64::try_from(len).ok()?;
    let at = if i < 0 { len.checked_add(i)? } else { i.checked_sub(1)? };
    (0..len).contains(&at).then_some(at).and_then(|i| u32::try_from(i).ok())
}

/// Read an OBJ file: one object per named object (or group, without objects) and material.
/// `mtl` is the text of its material file, if any.
pub fn read_obj(bytes: &[u8], mtl: Option<&str>, opts: &ImportOptions) -> Result<Imported> {
    check_import(bytes)?;
    let scale = import_scale(opts, 1.0)?;
    let to_drawing = {
        let mut m = opts.up.unwrap_or(UpAxis::Y).into_bidcad();
        m.m.iter_mut().take(3).flatten().for_each(|v| *v *= scale);
        m
    };
    let turn = NormalMap::new(&to_drawing);
    let text = String::from_utf8_lossy(bytes);
    let (mut v, mut vt, mut vn): (Vec<Vec3>, Vec<[f32; 2]>, Vec<[f32; 3]>) = (Vec::new(), Vec::new(), Vec::new());
    let mut groups: Vec<Group> = Vec::new();
    let mut by_name: HashMap<(String, String), usize> = HashMap::new();
    let mut current: Option<usize> = None;
    let (mut object, mut group, mut material) = (String::new(), String::new(), String::new());
    let mut library = false;
    let mut left = MAX_MESH_TRIANGLES;
    let mut cutter = Triangulator::default();
    let (mut lost, mut known) = (0usize, 0usize);
    let mut joined = String::new();
    let mut corners: Vec<[u32; 3]> = Vec::new();
    let mut outline: Vec<Vec3> = Vec::new();
    const NONE: u32 = u32::MAX;
    for raw in text.lines() {
        // A backslash at the end carries on in the next line.
        if let Some(part) = raw.strip_suffix('\\') {
            joined.push_str(part);
            joined.push(' ');
            continue;
        }
        let whole;
        let l = if joined.is_empty() {
            raw
        } else {
            joined.push_str(raw);
            whole = std::mem::take(&mut joined);
            whole.as_str()
        };
        let l = l.trim();
        let mut w = l.split_ascii_whitespace();
        let Some(key) = w.next() else { continue };
        known += usize::from(matches!(key, "v" | "f"));
        match key {
            "v" => {
                let p = numbers::<3>(&mut w).map(|[x, y, z]| to_drawing.apply(Vec3::new(x, y, z)));
                let p = p.filter(|p| [p.x, p.y, p.z].iter().all(|c| bidcad_geom::in_range(*c)));
                v.push(
                    p.ok_or_else(|| IoError::read(ReadError::Damaged, format!("The OBJ file is damaged: vertex {} is not a point.", v.len() + 1)))?,
                );
            }
            "vt" => vt.push(numbers::<2>(&mut w).map_or([0.0; 2], |t| t.map(|c| c as f32)).map(|c| if c.is_finite() { c } else { 0.0 })),
            "vn" => vn.push(numbers::<3>(&mut w).map_or([0.0, 0.0, 1.0], |n| turn.apply(n.map(|c| c as f32)))),
            "o" => (object, current) = (rest(l), None),
            "g" => (group, current) = (rest(l), None),
            "usemtl" => (material, current) = (rest(l), None),
            "mtllib" => library = true,
            "f" => {
                corners.clear();
                for c in w {
                    let mut i = c.split('/');
                    let Some(p) = index(i.next(), v.len()) else {
                        corners.clear();
                        break;
                    };
                    corners.push([p, index(i.next(), vt.len()).unwrap_or(NONE), index(i.next(), vn.len()).unwrap_or(NONE)]);
                }
                if corners.len() < 3 {
                    lost += 1;
                    continue;
                }
                left = left.checked_sub(corners.len() - 2).ok_or_else(too_many_triangles)?;
                let at = match current {
                    Some(i) => i,
                    None => {
                        let name = if object.is_empty() { &group } else { &object };
                        *by_name.entry((name.clone(), material.clone())).or_insert_with(|| {
                            groups.push(Group { object: name.clone(), material: material.clone(), ..Group::default() });
                            groups.len() - 1
                        })
                    }
                };
                if groups.len() > MAX_IMPORT_OBJECTS {
                    return Err(too_many_objects());
                }
                current = Some(at);
                let Some(g) = groups.get_mut(at) else { continue };
                outline.clear();
                outline.extend(corners.iter().filter_map(|c| v.get(usize::try_from(c[0]).ok()?)));
                let ids: Vec<u32> = corners.iter().map(|c| g.vertex(*c, &vt, &vn)).collect();
                cutter.split(&outline, |t| {
                    if let [Some(a), Some(b), Some(c)] = t.map(|i| ids.get(i).copied()) {
                        g.mesh.triangles.push([a, b, c]);
                    }
                });
            }
            _ => {}
        }
    }
    if known == 0 {
        return Err(IoError::read(ReadError::NotDrawing, "The file is not an OBJ model."));
    }
    let mut out = Imported::default();
    let mut defined: Vec<Material3d> = mtl.map(read_materials).unwrap_or_default();
    let mut used: HashSet<String> = HashSet::new();
    let several: HashSet<String> = {
        let mut once = HashSet::new();
        groups.iter().filter(|g| !once.insert(g.object.clone())).map(|g| g.object.clone()).collect()
    };
    for mut g in groups.into_iter().filter(|g| !g.mesh.triangles.is_empty()) {
        // Points keep their distance to a corner of the object: far coordinates stay exact.
        let used_points: Vec<Vec3> = g.sources().filter_map(|i| v.get(i).copied()).collect();
        let origin = used_points.iter().copied().reduce(|a, b| Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z))).unwrap_or(Vec3::ZERO);
        g.mesh.points = used_points.iter().map(|p| *p - origin).map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect();
        if g.bare_normal {
            g.mesh.normals = Vec::new();
        }
        if g.bare_uv {
            g.mesh.uvs = Vec::new();
        }
        let base = if g.object.is_empty() { clean_text(&opts.name) } else { g.object.clone() };
        let name = if several.contains(&g.object) && !g.material.is_empty() { format!("{base} ({})", g.material) } else { base };
        used.insert(g.material.clone());
        let mut place = Mat4::IDENTITY;
        (place.m[0][3], place.m[1][3], place.m[2][3]) = (origin.x, origin.y, origin.z);
        out.objects.push(mesh_object(name, Arc::new(g.mesh), place, g.material));
        out.layers.push(String::new());
    }
    let mut missing: Vec<String> = Vec::new();
    for name in used.iter().filter(|n| !n.is_empty()) {
        if !defined.iter().any(|m| m.name == *name) {
            missing.push(name.clone());
        }
    }
    missing.sort();
    let mut once = HashSet::new();
    defined.retain(|m| used.contains(&m.name) && once.insert(m.name.clone()));
    out.materials = defined;
    if !missing.is_empty() {
        out.notes.push(if mtl.is_none() && library {
            "The materials of the OBJ were not imported: choose its .mtl file together with it.".into()
        } else {
            format!("{} materials of the OBJ have no definition and are plain.", missing.len())
        });
        out.materials.extend(missing.into_iter().map(|name| Material3d { name, ..Material3d::default() }));
    }
    if lost > 0 {
        out.notes.push(format!("{lost} faces were not imported: they have fewer than three corners or use vertices that do not exist."));
    }
    Ok(out)
}

impl Group {
    /// The mesh vertex for a corner's position, texture and normal indices.
    fn vertex(&mut self, c: [u32; 3], vt: &[[f32; 2]], vn: &[[f32; 3]]) -> u32 {
        if let Some(i) = self.seen.get(&c) {
            return *i;
        }
        let i = u32::try_from(self.seen.len()).unwrap_or(u32::MAX);
        self.seen.insert(c, i);
        let uv = usize::try_from(c[1]).ok().and_then(|i| vt.get(i));
        let normal = usize::try_from(c[2]).ok().and_then(|i| vn.get(i));
        self.bare_uv |= uv.is_none();
        self.bare_normal |= normal.is_none();
        self.mesh.uvs.push(uv.copied().unwrap_or_default());
        self.mesh.normals.push(normal.copied().unwrap_or_default());
        i
    }

    /// The file's vertex of every mesh vertex, in order.
    fn sources(&self) -> impl Iterator<Item = usize> {
        let mut by_place: Vec<(u32, u32)> = self.seen.iter().map(|(c, i)| (*i, c[0])).collect();
        by_place.sort_unstable();
        by_place.into_iter().filter_map(|(_, p)| usize::try_from(p).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The number by its exact digits.
    fn exact(v: f64) -> String {
        let s = format!("{v:.6}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        format!(" {}", if s == "-0" { "0" } else { s })
    }

    #[test]
    fn numbers_are_written_as_their_exact_digits_say() {
        let same = |v: f64| {
            let mut s = String::new();
            num(&mut s, v);
            assert_eq!(s, exact(v), "{v:e}");
        };
        let mut x = 1u64;
        for i in 0..200_000u32 {
            x = x.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
            let part = (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
            let v = part * 10f64.powi(i as i32 % 22 - 9);
            same(v);
            same(f64::from(v as f32));
            // Halves of a millionth, and what lies right beside them.
            let half = (f64::from(i) + 0.5) * 1e-6;
            [half, half.next_up(), half.next_down(), -half].into_iter().for_each(same);
        }
        [0.0, -0.0, 1.0, -1.0, 0.1, 1e-7, -1e-7, 4.999e-7, 123.456, 999_999.999_999_9, 1e13, -1e300, 0.000_001, 10.0, 100.5]
            .into_iter()
            .for_each(same);
        let mut s = String::new();
        [f64::NAN, f64::INFINITY].into_iter().for_each(|v| num(&mut s, v));
        assert_eq!(s, " 0 0");
        s.clear();
        for (n, width) in [(0, 1), (7, 1), (10, 1), (42, 6), (u64::MAX, 1)] {
            digits(&mut s, n, width);
            s.push(' ');
        }
        assert_eq!(s, "0 7 10 000042 18446744073709551615 ");
    }
}
