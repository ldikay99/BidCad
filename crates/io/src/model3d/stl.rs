//! STL triangle files, binary and text (the published stereolithography format).
//!
//! STL has no units, names or colours: the writer takes the unit, +Z stays up.

use std::collections::HashMap;
use std::sync::Arc;

use bidcad_doc::{MAX_MESH_TRIANGLES, MeshData3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::Scene;

use super::{
    ImportOptions, Imported, UpAxis, check_import, clean_text, import_scale, is_finite, mesh_object, mesh_parts, mirrors, too_many_triangles, unit,
    vec3,
};
use crate::{IoError, ReadError, Result};

/// Bytes of a binary file before its triangles, and of each triangle.
const HEADER: usize = 84;
const FACET: usize = 50;

/// How [`write_stl`] writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StlOptions {
    /// Metres in one unit of the file: 0.001 (millimetres, what 3D printing programs expect).
    pub unit: f64,
}

impl Default for StlOptions {
    fn default() -> Self {
        StlOptions { unit: 0.001 }
    }
}

/// Every triangle of the scene as a binary STL file.
pub fn write_stl(scene: &Scene, opts: &StlOptions) -> Result<Vec<u8>> {
    if !(opts.unit.is_finite() && opts.unit > 0.0) {
        return Err(IoError::Format("the unit of an STL file must be a positive length in metres".into()));
    }
    // The header must not start with "solid": that marks a text file.
    let mut out = vec![b' '; 80];
    out.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    for n in scene.nodes.iter().filter(|n| is_finite(&n.transform)) {
        let Some(mesh) = usize::try_from(n.mesh).ok().and_then(|i| scene.meshes.get(i)) else { continue };
        let points: Vec<Vec3> = mesh.positions.iter().map(|p| n.transform.apply(vec3(*p)) * (1.0 / opts.unit)).collect();
        let flip = mirrors(&n.transform);
        for t in mesh_parts(mesh).iter().flat_map(|(_, _, t)| t) {
            let [Some(a), Some(b), Some(c)] = t.map(|i| usize::try_from(i).ok().and_then(|i| points.get(i)).copied()) else { continue };
            let (b, c) = if flip { (c, b) } else { (b, c) };
            let normal = (b - a).cross(c - a);
            if !normal.is_finite() || normal == Vec3::ZERO {
                continue;
            }
            for v in [unit(normal), to_f32(a), to_f32(b), to_f32(c)].as_flattened() {
                out.extend(v.to_le_bytes());
            }
            out.extend([0, 0]);
            count = count.checked_add(1).ok_or_else(|| IoError::Format("the model has too many triangles for an STL file".into()))?;
        }
    }
    if let Some(n) = out.get_mut(80..HEADER) {
        n.copy_from_slice(&count.to_le_bytes());
    }
    Ok(out)
}

fn to_f32(p: Vec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// Collects corners into a mesh that shares equal ones.
struct Weld {
    map: Mat4,
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    seen: HashMap<[u32; 3], u32>,
    lost: usize,
}

impl Weld {
    fn add(&mut self, corners: [[f32; 3]; 3]) -> Result<()> {
        if self.triangles.len() >= MAX_MESH_TRIANGLES {
            return Err(too_many_triangles());
        }
        let ok = corners.iter().flatten().all(|v| v.is_finite());
        if !ok || corners.iter().any(|c| !bidcad_geom::in_range(self.map.apply(vec3(*c)).len())) {
            self.lost += 1;
            return Ok(());
        }
        let mut t = [0u32; 3];
        for (k, c) in t.iter_mut().zip(corners) {
            // Zero and minus zero are one place.
            let key = c.map(|v| (v + 0.0).to_bits());
            let next = u32::try_from(self.points.len()).map_err(|_| too_many_triangles())?;
            *k = *self.seen.entry(key).or_insert(next);
            if *k == next {
                self.points.push(self.map.apply(vec3(c)));
            }
        }
        // Triangles that collapse to a line hold no surface.
        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
            self.triangles.push(t);
        }
        Ok(())
    }
}

fn text(bytes: &[u8], weld: &mut Weld) -> Result<Option<String>> {
    let text = String::from_utf8_lossy(bytes);
    let mut corners: Vec<[f32; 3]> = Vec::with_capacity(3);
    let mut name = None;
    let mut facets = 0usize;
    for l in text.lines() {
        let mut w = l.split_ascii_whitespace();
        match w.next().map(str::to_ascii_lowercase).as_deref() {
            Some("solid") if name.is_none() => name = Some(clean_text(l.trim().get(5..).unwrap_or(""))),
            Some("facet") => {
                corners.clear();
                facets += 1;
            }
            Some("vertex") => {
                let mut p = [f32::NAN; 3];
                for v in &mut p {
                    *v = w.next().and_then(|s| s.parse().ok()).unwrap_or(f32::NAN);
                }
                if corners.len() < 3 {
                    corners.push(p);
                }
            }
            Some("endfacet") => match corners.as_slice() {
                [a, b, c] => weld.add([*a, *b, *c])?,
                _ => weld.lost += 1,
            },
            _ => {}
        }
    }
    if facets == 0 {
        return Err(IoError::read(ReadError::NotDrawing, "The file is not an STL model."));
    }
    Ok(name.filter(|n| !n.is_empty()))
}

/// Read an STL file, binary or text, as one object.
pub fn read_stl(bytes: &[u8], opts: &ImportOptions) -> Result<Imported> {
    check_import(bytes)?;
    let scale = import_scale(opts, 0.001)?;
    let mut map = opts.up.unwrap_or(UpAxis::Z).into_bidcad();
    map.m.iter_mut().take(3).flatten().for_each(|v| *v *= scale);
    let mut weld = Weld { map, points: Vec::new(), triangles: Vec::new(), seen: HashMap::new(), lost: 0 };
    let declared = bytes.get(80..HEADER).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes).and_then(|n| usize::try_from(n).ok());
    let size = declared.and_then(|n| n.checked_mul(FACET)).and_then(|n| n.checked_add(HEADER));
    // Binary files may start with "solid" too: their length tells.
    let is_text = size != Some(bytes.len()) && bytes.trim_ascii_start().get(..5).is_some_and(|b| b.eq_ignore_ascii_case(b"solid"));
    let mut name = None;
    if is_text {
        name = text(bytes, &mut weld)?;
    } else {
        let size = size.ok_or_else(|| IoError::read(ReadError::NotDrawing, "The file is not an STL model."))?;
        if declared.is_some_and(|n| n > MAX_MESH_TRIANGLES) && size <= bytes.len() {
            return Err(too_many_triangles());
        }
        let body = bytes
            .get(HEADER..size)
            .ok_or_else(|| IoError::read(ReadError::Truncated, "The STL file has fewer triangles than it says: it may be an incomplete copy."))?;
        for f in body.as_chunks::<FACET>().0 {
            let v: Vec<f32> = f.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
            // Twelve numbers: the normal, which is computed again, and three corners.
            if let [_, _, _, ax, ay, az, bx, by, bz, cx, cy, cz] = v.as_slice() {
                weld.add([[*ax, *ay, *az], [*bx, *by, *bz], [*cx, *cy, *cz]])?;
            }
        }
    }
    let mut out = Imported::default();
    if weld.lost > 0 {
        out.notes.push(format!("{} triangles were not imported: their corners are damaged.", weld.lost));
    }
    if !weld.triangles.is_empty() {
        let origin = weld.points.iter().copied().reduce(|a, b| Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z))).unwrap_or(Vec3::ZERO);
        let mesh =
            MeshData3d { points: weld.points.iter().map(|p| to_f32(*p - origin)).collect(), triangles: weld.triangles, ..MeshData3d::default() };
        let mut place = Mat4::IDENTITY;
        (place.m[0][3], place.m[1][3], place.m[2][3]) = (origin.x, origin.y, origin.z);
        let name = name.unwrap_or_else(|| clean_text(&opts.name));
        out.objects.push(mesh_object(name, Arc::new(mesh), place, String::new()));
        out.layers.push(String::new());
    }
    Ok(out)
}
