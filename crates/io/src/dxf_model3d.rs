//! 3D objects in DXF (ADR-0007, decision 4). The record other programs show is a standard mesh:
//! MESH (`AcDbSubDMesh`, from R2010) or a polyface mesh POLYLINE before it. Beside it, in `BIDCAD`
//! xdata, goes the definition BidCad edits:
//!
//! - `1000 MODEL3D`, `1002 {`, the [`Model3d`] as JSON in `1000` strings, `1002 }`; or, when that
//!   does not fit the 16 KB of xdata an object may carry, `1000 MODEL3DREF`, `1002 {`, `1000 key`,
//!   `1002 }`, with the JSON under that key in the `BIDCAD_MODEL3D` XRECORD (group 3 key,
//!   then group 1 text);
//! - `1000 PLACED`, `1002 {`, four world points (1011), `1002 }`: the object's origin and the ends
//!   of its unit axes. Programs move such points together with the object, so an object moved
//!   elsewhere is found where it was put.
//!
//! A polyface mesh numbers its vertices with 16 bits: larger objects continue in more
//! polylines, marked `1000 MODEL3DPART`, `1005 handle of the first`.

use std::collections::HashMap;

use bidcad_doc::{
    Category3d, Drawing, Entity, Handle, MAX_MESH_TRIANGLES, MAX_SHAPE_DEPTH, Material3d, MeshData3d, Model3d, Placed3d, Scene3d, Shape3d,
};
use bidcad_dxf::{Section, Tag};
use bidcad_geom::{Bounds2, Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::dxf_ext::{APP, json_chunks, xdata, xdata_list};
use crate::model3d::{Triangulator, clean_material, mesh_is_sound, mirrors};

/// The triangles of a 3D object for the programs that show them: local coordinates in drawing
/// units, before its placement. Normals and texture coordinates are not used.
pub type MeshOf<'a> = &'a dyn Fn(&Model3d) -> Option<MeshData3d>;

const LIST: &str = "MODEL3D";
const REF: &str = "MODEL3DREF";
const PART: &str = "MODEL3DPART";
const PLACED: &str = "PLACED";
/// Named object dictionary keys of the XRECORDs.
pub(crate) const MODELS_KEY: &str = "BIDCAD_MODEL3D";
pub(crate) const MATERIALS_KEY: &str = "BIDCAD_MATERIALS3D";
pub(crate) const SCENE_KEY: &str = "BIDCAD_SCENE3D";

/// Most bytes of definition kept in xdata: an object holds 16 383 bytes from all applications,
/// and each string and group has some overhead.
const MAX_INLINE: usize = 12_000;
/// Longest string of an xdata group is 255 bytes.
const MAX_STRING: usize = 240;
/// Most bytes of one definition read back.
const MAX_DEFINITION: usize = 512 << 20;
/// Most vertices, and faces, in one polyface mesh.
const MAX_POLYFACE: usize = 32_000;
/// Most corners of one face of another program's mesh.
const MAX_FACE: usize = 100_000;
const MAX_MATERIALS: usize = 100_000;

/// The definition as JSON; `None` for one that could not be read back.
fn to_json(m: &Model3d) -> Option<String> {
    usable(m).then(|| serde_json::to_string(m).ok()).flatten()
}

/// Bytes `c` takes in an old file, where text that is not ASCII is written as escapes.
fn cost(c: char) -> usize {
    if c.is_ascii() { 1 } else { 7 * c.len_utf16() }
}

/// Whether an object's definition goes to the `BIDCAD_MODEL3D` XRECORD.
fn is_large(json: &str) -> bool {
    json.len() > MAX_INLINE || json.chars().map(cost).sum::<usize>() > MAX_INLINE
}

/// Depth of nested booleans, stopping at the limit.
fn depth(s: &Shape3d, at: usize) -> usize {
    match s {
        Shape3d::Boolean { base, tools, .. } if at <= MAX_SHAPE_DEPTH => {
            std::iter::once(base.as_ref()).chain(tools).map(|p| depth(&p.shape, at + 1)).max().unwrap_or(at)
        }
        _ => at,
    }
}

/// Whether a definition is safe to hand to the rest of BidCad: numbers finite, placement in
/// range, nesting bounded, meshes consistent.
fn usable(m: &Model3d) -> bool {
    fn shape(s: &Shape3d) -> bool {
        match s {
            Shape3d::Mesh { mesh } => mesh_is_sound(mesh),
            Shape3d::Light { color, .. } => color.iter().all(|c| c.is_finite()),
            Shape3d::Boolean { base, tools, .. } => std::iter::once(base.as_ref()).chain(tools).all(|p| placed(&p.placement) && shape(&p.shape)),
            _ => true,
        }
    }
    depth(&m.shape, 0) <= MAX_SHAPE_DEPTH && placed(&m.placement) && shape(&m.shape)
}

fn placed(m: &Mat4) -> bool {
    m.m.iter().flatten().all(|v| bidcad_geom::in_range(*v))
}

/// The XRECORD groups of the definitions too large for xdata, or `None` without any.
pub(crate) fn stored(every: &[&Entity]) -> Option<Vec<Tag>> {
    let mut out = Vec::new();
    for e in every {
        if let bidcad_doc::EntityKind::Model3d(m) = &e.kind
            && let Some(json) = to_json(m).filter(|j| is_large(j))
        {
            out.push(Tag::s(3, e.handle.hex()));
            out.extend(json_chunks(&json).into_iter().map(|c| Tag::s(1, c)));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The definitions of the `BIDCAD_MODEL3D` XRECORD by key, read ahead of the entities that name
/// them.
pub(crate) fn read_stored(secs: &[Section]) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    let Some(objects) = secs.iter().find(|s| s.name == "OBJECTS") else { return out };
    // The dictionary entry gives the record's handle.
    let entry = objects.tags.windows(2).find(|w| matches!(w, [k, h] if k.code == 3 && matches!(h.code, 350 | 360) && k.str() == MODELS_KEY));
    let Some([_, wanted]) = entry else { return out };
    let wanted = wanted.str().trim().to_ascii_uppercase();
    let starts = objects.tags.iter().enumerate().filter(|(_, t)| t.code == 0 && t.str() == "XRECORD").map(|(i, _)| i + 1);
    for start in starts {
        let rest = objects.tags.get(start..).unwrap_or(&[]);
        if !rest.iter().take_while(|t| t.code != 0 && t.code != 100).any(|t| t.code == 5 && t.str().trim().eq_ignore_ascii_case(&wanted)) {
            continue;
        }
        let mut key = String::new();
        for t in rest.iter().take_while(|t| t.code != 0) {
            match t.code {
                3 => key = t.str(),
                1 if !key.is_empty() => {
                    let text = out.entry(key.clone()).or_default();
                    if text.len() <= MAX_DEFINITION {
                        text.push_str(&t.str());
                    }
                }
                _ => {}
            }
        }
        break;
    }
    out
}

/// Xdata of a 3D object. `inline` keeps large definitions in the xdata too (for groups that
/// stay in memory, where there is no other record to hold them).
pub(crate) fn definition_xdata(m: &Model3d, h: Handle, inline: bool) -> Vec<Tag> {
    let Some(json) = to_json(m) else { return Vec::new() };
    let mut v = vec![Tag::s(1001, APP)];
    if is_large(&json) && !inline {
        v.extend([Tag::s(1000, REF), Tag::s(1002, "{"), Tag::s(1000, h.hex()), Tag::s(1002, "}")]);
    } else {
        v.extend([Tag::s(1000, LIST), Tag::s(1002, "{")]);
        let (mut cur, mut used) = (String::new(), 0usize);
        for c in json_chunks(&json).iter().flat_map(|c| c.chars()) {
            if used + cost(c) > MAX_STRING {
                v.push(Tag::s(1000, std::mem::take(&mut cur)));
                used = 0;
            }
            cur.push(c);
            used += cost(c);
        }
        v.extend([Tag::s(1000, cur), Tag::s(1002, "}")]);
    }
    v.extend([Tag::s(1000, PLACED), Tag::s(1002, "{")]);
    for p in anchors(&m.placement) {
        v.extend([Tag::f(1011, p.x), Tag::f(1021, p.y), Tag::f(1031, p.z)]);
    }
    v.push(Tag::s(1002, "}"));
    v
}

/// The origin and the ends of the unit axes of a placement, in the world.
fn anchors(m: &Mat4) -> [Vec3; 4] {
    [Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Z].map(|p| m.apply(p))
}

/// The placement after another program may have moved the object: `m` itself while its anchor
/// points are where it puts them.
fn moved(m: &Mat4, x: &[Tag]) -> Mat4 {
    let list = xdata_list(x, PLACED);
    let nums: Vec<f64> = list.iter().take(12).filter(|t| matches!(t.code, 1011 | 1021 | 1031)).filter_map(Tag::finite).collect();
    let [now_o, now_x, now_y, now_z] = match nums.as_chunks::<3>().0 {
        [o, x, y, z] => [o, x, y, z].map(|[a, b, c]| Vec3::new(*a, *b, *c)),
        _ => return *m,
    };
    let was = anchors(m);
    let size = was.iter().map(|p| p.len()).fold(1.0, f64::max);
    if was.iter().zip([now_o, now_x, now_y, now_z]).all(|(a, b)| (*a - b).len() <= size * 1e-9) {
        return *m;
    }
    let (i, j, k) = (now_x - now_o, now_y - now_o, now_z - now_o);
    let out = Mat4 { m: [[i.x, j.x, k.x, now_o.x], [i.y, j.y, k.y, now_o.y], [i.z, j.z, k.z, now_o.z], [0.0, 0.0, 0.0, 1.0]] };
    // Points a program scaled to nothing say nothing about the placement.
    if placed(&out) && i.cross(j).dot(k) != 0.0 { out } else { *m }
}

/// What the xdata of a mesh record says about its definition.
pub(crate) enum Definition {
    /// Another program's mesh.
    None,
    Read(Box<Model3d>),
    Damaged,
}

/// The definition beside a MESH or polyface mesh; `stored` are the ones kept outside xdata.
pub(crate) fn definition(tags: &[Tag], stored: &HashMap<String, String>) -> Definition {
    let x = xdata(tags, APP);
    let list = xdata_list(x, LIST);
    let own;
    let text: &str = if list.is_empty() {
        let Some(key) = xdata_list(x, REF).iter().find(|t| t.code == 1000).map(Tag::str) else {
            return if x.iter().any(|t| t.code == 1000 && t.str() == LIST) { Definition::Damaged } else { Definition::None };
        };
        match stored.get(key.trim()) {
            Some(t) => t,
            None => return Definition::Damaged,
        }
    } else {
        own = list.iter().filter(|t| t.code == 1000).map(Tag::str).collect::<String>();
        &own
    };
    match serde_json::from_str::<Model3d>(text) {
        Ok(mut m) => {
            m.placement = moved(&m.placement, x);
            if usable(&m) { Definition::Read(Box::new(m)) } else { Definition::Damaged }
        }
        Err(_) => Definition::Damaged,
    }
}

/// The first polyline a polyface mesh continues, for the parts of a large object.
pub(crate) fn part_of(tags: &[Tag]) -> Option<Handle> {
    let x = xdata(tags, APP);
    x.first().filter(|t| t.code == 1000 && t.str() == PART)?;
    x.get(1).filter(|t| t.code == 1005).and_then(|t| Handle::parse_hex(&t.str()))
}

pub(crate) fn part_xdata(first: Handle) -> Vec<Tag> {
    vec![Tag::s(1001, APP), Tag::s(1000, PART), Tag::s(1005, first.hex())]
}

/// Triangles of a 3D object in the world, as its record shows them.
pub(crate) struct WorldMesh {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

/// The triangles to write for `m`: the evaluated ones, its own for a mesh, else a box of about
/// its size.
pub(crate) fn world_mesh(m: &Model3d, mesh_of: Option<MeshOf>, unit: f64) -> WorldMesh {
    let given = mesh_of.and_then(|f| f(m)).filter(|g| !g.triangles.is_empty() && mesh_is_sound(g));
    let own = || match &m.shape {
        Shape3d::Mesh { mesh } if mesh_is_sound(mesh) && !mesh.triangles.is_empty() => Some(mesh.as_ref().clone()),
        _ => None,
    };
    let data = given.or_else(own).unwrap_or_else(|| rough_box(&m.shape, unit));
    let flip = mirrors(&m.placement);
    let fix = |p: Vec3| Vec3::new(finite(p.x), finite(p.y), finite(p.z));
    WorldMesh {
        points: data.points.iter().map(|p| fix(m.placement.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))))).collect(),
        triangles: data.triangles.iter().map(|[a, b, c]| if flip { [*a, *c, *b] } else { [*a, *b, *c] }).collect(),
    }
}

fn finite(v: f64) -> f64 {
    if v.is_finite() { v.clamp(-bidcad_geom::MAX_COORD, bidcad_geom::MAX_COORD) } else { 0.0 }
}

/// A box about the size of the shape in local coordinates. `unit` is the drawing unit in metres.
fn rough_box(s: &Shape3d, unit: f64) -> MeshData3d {
    let (lo, hi) = extent(s, unit, 0).unwrap_or((Vec3::ZERO, Vec3::ZERO));
    // Never flat: some programs discard meshes without a volume.
    let least = 0.05 / unit;
    let side = |a: f64, b: f64| {
        let (a, b) = (finite(a.min(b)), finite(a.max(b)));
        if b - a < least { ((a + b - least) / 2.0, (a + b + least) / 2.0) } else { (a, b) }
    };
    let ((x0, x1), (y0, y1), (z0, z1)) = (side(lo.x, hi.x), side(lo.y, hi.y), side(lo.z, hi.z));
    let points = [(x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0), (x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)];
    MeshData3d {
        points: points.map(|(x, y, z)| [x as f32, y as f32, z as f32]).to_vec(),
        triangles: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ],
        ..MeshData3d::default()
    }
}

fn around(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.fold(None, |b: Option<(Vec3, Vec3)>, p| {
        let (lo, hi) = b.unwrap_or((p, p));
        Some((Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)), Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z))))
    })
}

/// The corners of a box moved by `m`.
fn moved_box(m: &Mat4, (lo, hi): (Vec3, Vec3)) -> Option<(Vec3, Vec3)> {
    around((0..8u8).map(|i| {
        let pick = |bit: u8, a: f64, b: f64| if i & bit == 0 { a } else { b };
        m.apply(Vec3::new(pick(1, lo.x, hi.x), pick(2, lo.y, hi.y), pick(4, lo.z, hi.z)))
    }))
}

/// Lowest and highest corner of a shape, near enough for a stand-in.
fn extent(s: &Shape3d, unit: f64, level: usize) -> Option<(Vec3, Vec3)> {
    let round = |r: f64, z0: f64, z1: f64| Some((Vec3::new(-r, -r, z0), Vec3::new(r, r, z1)));
    let plan = |z0: f64, z1: f64, grow: f64| {
        let b = Bounds2::from_points(s.plan_outline().into_iter().flat_map(|(v, _)| v).map(|v| v.p));
        (!b.is_empty()).then(|| (Vec3::new(b.min.x - grow, b.min.y - grow, z0), Vec3::new(b.max.x + grow, b.max.y + grow, z1)))
    };
    let along =
        |path: &[Vec3], grow: f64| around(path.iter().copied()).map(|(a, b)| (a - Vec3::new(grow, grow, grow), b + Vec3::new(grow, grow, grow)));
    let reach = |p: &bidcad_doc::Profile3d| p.outer.iter().map(|v| v.p.len()).fold(0.0, f64::max);
    match s {
        Shape3d::Box { size } | Shape3d::Wedge { size } => Some((Vec3::ZERO, *size)),
        Shape3d::Cylinder { radius, top_radius, height } | Shape3d::Pyramid { radius, top_radius, height, .. } => {
            round(radius.max(*top_radius), 0.0, *height)
        }
        Shape3d::Sphere { radius } => round(*radius, -radius, *radius),
        Shape3d::Torus { radius, tube } => round(radius + tube, -tube, *tube),
        Shape3d::Extrude { height, .. } => plan(0.0, *height, 0.0),
        Shape3d::Revolve { profile, .. } => {
            let z = Bounds2::from_points(profile.outer.iter().map(|v| v.p));
            if z.is_empty() { None } else { round(z.min.x.abs().max(z.max.x.abs()), z.min.y, z.max.y) }
        }
        Shape3d::Sweep { profile, path, .. } => along(path, reach(profile)),
        Shape3d::Loft { sections, .. } => around(sections.iter().flat_map(|c| c.outline.iter().map(|v| c.placement.apply(v.p.to3(0.0))))),
        Shape3d::Mesh { .. } => None,
        Shape3d::Boolean { base, .. } if level < MAX_SHAPE_DEPTH => {
            let Placed3d { shape, placement } = base.as_ref();
            moved_box(placement, extent(shape, unit, level + 1)?)
        }
        Shape3d::Boolean { .. } => None,
        Shape3d::Wall { thickness, height, .. } => plan(0.0, *height, thickness / 2.0),
        Shape3d::Slab { thickness, .. } => plan(-thickness, 0.0, 0.0),
        Shape3d::Roof { thickness, overhang, .. } => plan(0.0, *thickness, *overhang),
        Shape3d::Stair { width, height, run, .. } => Some((Vec3::ZERO, Vec3::new(*width, *run, *height))),
        Shape3d::Railing { path, height, .. } => around(path.iter().copied()).map(|(a, b)| (a, b + Vec3::Z * *height)),
        Shape3d::Run { path, size, .. } => along(path, size.x.max(size.y) / 2.0),
        Shape3d::Component { params, .. } => {
            let half = 0.5 / unit;
            let get = |names: [&str; 2]| names.iter().find_map(|n| params.get(*n)).copied().filter(|v| *v > 0.0).unwrap_or(half);
            let (w, d, h) = (get(["width", "w"]), get(["depth", "d"]), get(["height", "h"]));
            Some((Vec3::new(-w / 2.0, 0.0, 0.0), Vec3::new(w / 2.0, d, h)))
        }
        // A small marker.
        Shape3d::Light { .. } | Shape3d::Camera { .. } => round(0.05 / unit, 0.0, 0.1 / unit),
    }
}

/// Metres in a unit of the drawing (`$INSUNITS`, DXF Reference); millimetres when it names none.
pub(crate) fn unit_metres(d: &Drawing) -> f64 {
    match d.header.i64("INSUNITS", 0) {
        1 => 0.0254,
        2 => 0.3048,
        3 => 1609.344,
        5 => 0.01,
        6 => 1.0,
        7 => 1000.0,
        10 => 0.9144,
        14 => 0.1,
        21 => 1200.0 / 3937.0,
        _ => 0.001,
    }
}

/// The `AcDbSubDMesh` groups of a mesh (DXF Reference, MESH): version 2, no smoothing, every
/// face a list of its corner count and 0-based corners, no creases and no overrides.
pub(crate) fn mesh_tags(m: &WorldMesh) -> Vec<Tag> {
    let n = |v: usize| i64::try_from(v).unwrap_or(0);
    let mut t = vec![Tag::i(71, 2), Tag::i(72, 0), Tag::i(91, 0), Tag::i(92, n(m.points.len()))];
    for p in &m.points {
        t.extend([Tag::f(10, p.x), Tag::f(20, p.y), Tag::f(30, p.z)]);
    }
    t.push(Tag::i(93, n(m.triangles.len() * 4)));
    for f in &m.triangles {
        t.push(Tag::i(90, 3));
        t.extend(f.iter().map(|i| Tag::i(90, i64::from(*i))));
    }
    t.extend([Tag::i(94, 0), Tag::i(95, 0), Tag::i(90, 0)]);
    t
}

/// The mesh in pieces a polyface mesh can number.
pub(crate) fn polyface_parts(m: WorldMesh) -> Vec<WorldMesh> {
    if m.points.len() <= MAX_POLYFACE && m.triangles.len() <= MAX_POLYFACE {
        return vec![m];
    }
    let mut out = Vec::new();
    let mut part = WorldMesh { points: Vec::new(), triangles: Vec::new() };
    let mut seen: HashMap<u32, u32> = HashMap::new();
    for t in &m.triangles {
        if part.points.len() + 3 > MAX_POLYFACE || part.triangles.len() >= MAX_POLYFACE {
            out.push(std::mem::replace(&mut part, WorldMesh { points: Vec::new(), triangles: Vec::new() }));
            seen.clear();
        }
        let f = t.map(|i| {
            *seen.entry(i).or_insert_with(|| {
                part.points.push(usize::try_from(i).ok().and_then(|i| m.points.get(i)).copied().unwrap_or(Vec3::ZERO));
                u32::try_from(part.points.len() - 1).unwrap_or(0)
            })
        });
        part.triangles.push(f);
    }
    out.push(part);
    out
}

/// A mesh of another program as an object: points relative to its lowest corner, so that far
/// coordinates keep their precision. `None` without a triangle.
pub(crate) fn from_triangles(points: &[Vec3], triangles: Vec<[u32; 3]>) -> Option<Model3d> {
    if triangles.is_empty() || triangles.len() > MAX_MESH_TRIANGLES {
        return None;
    }
    let (lo, _) = around(points.iter().copied())?;
    let mesh = MeshData3d {
        points: points.iter().map(|p| *p - lo).map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect(),
        triangles,
        ..MeshData3d::default()
    };
    let mut placement = Mat4::IDENTITY;
    (placement.m[0][3], placement.m[1][3], placement.m[2][3]) = (lo.x, lo.y, lo.z);
    let m = Model3d { placement, ..Model3d::new("", Category3d::Generic, Shape3d::Mesh { mesh: std::sync::Arc::new(mesh) }) };
    usable(&m).then_some(m)
}

/// Triangles of faces given as corner lists; faces that name missing corners are left out.
pub(crate) struct Faces<'a> {
    points: &'a [Vec3],
    cutter: Triangulator,
    pub triangles: Vec<[u32; 3]>,
}

impl<'a> Faces<'a> {
    pub(crate) fn new(points: &'a [Vec3]) -> Self {
        Faces { points, cutter: Triangulator::default(), triangles: Vec::new() }
    }
    pub(crate) fn add(&mut self, corners: &[usize]) {
        let poly: Vec<Vec3> = corners.iter().filter_map(|i| self.points.get(*i).copied()).collect();
        if poly.len() != corners.len() || self.triangles.len() > MAX_MESH_TRIANGLES {
            return;
        }
        let out = &mut self.triangles;
        self.cutter.split(&poly, |t| {
            if let [Some(a), Some(b), Some(c)] = t.map(|i| corners.get(i).and_then(|i| u32::try_from(*i).ok())) {
                out.push([a, b, c]);
            }
        });
    }
}

/// The unsmoothed surface of another program's MESH, and whether it asks for smoothing.
pub(crate) fn read_mesh(tags: &[Tag]) -> Option<(Model3d, bool)> {
    let start = tags.iter().position(|t| t.code == 92)?;
    let smooth = tags.iter().take(start).any(|t| t.code == 91 && t.i64() > 0);
    let body = tags.get(start + 1..)?;
    // Lists end where their groups do: the counts of the file are not believed.
    let points: Vec<Vec3> = {
        let run = body.iter().position(|t| !matches!(t.code, 10 | 20 | 30)).unwrap_or(body.len());
        body.get(..run)?.as_chunks::<3>().0.iter().map(|[x, y, z]| Vec3::new(x.f64(), y.f64(), z.f64())).collect()
    };
    let at = body.iter().position(|t| t.code == 93)?;
    let mut list = body.get(at + 1..)?.iter().take_while(|t| t.code == 90).map(Tag::i64);
    let mut faces = Faces::new(&points);
    let mut corners: Vec<usize> = Vec::new();
    while let Some(n) = list.next() {
        let n = usize::try_from(n).ok().filter(|n| *n <= MAX_FACE)?;
        corners.clear();
        corners.extend(list.by_ref().take(n).map(|i| usize::try_from(i).unwrap_or(usize::MAX)));
        if corners.len() < n {
            break;
        }
        faces.add(&corners);
    }
    let triangles = std::mem::take(&mut faces.triangles);
    Some((from_triangles(&points, triangles)?, smooth))
}

#[derive(Serialize, Deserialize)]
struct MaterialsPayload {
    version: u32,
    #[serde(default)]
    materials: Vec<Material3d>,
}

#[derive(Serialize, Deserialize)]
struct ScenePayload {
    version: u32,
    #[serde(default)]
    scene: Scene3d,
}

/// JSON chunks of the drawing's 3D materials, or `None` without any.
pub(crate) fn material_chunks(m: &[Material3d]) -> Option<Vec<String>> {
    if m.is_empty() {
        return None;
    }
    let p = MaterialsPayload { version: 1, materials: m.iter().cloned().map(clean_material).collect() };
    Some(json_chunks(&serde_json::to_string(&p).ok()?))
}

pub(crate) fn parse_materials(text: &str) -> Option<Vec<Material3d>> {
    let p: MaterialsPayload = serde_json::from_str(text).ok()?;
    (p.version == 1 && p.materials.len() <= MAX_MATERIALS).then(|| p.materials.into_iter().map(clean_material).collect())
}

/// JSON chunks of the drawing's sun, sky and render settings, or `None` when they are those of
/// a new drawing.
pub(crate) fn scene_chunks(s: &Scene3d) -> Option<Vec<String>> {
    if *s == Scene3d::default() {
        return None;
    }
    Some(json_chunks(&serde_json::to_string(&ScenePayload { version: 1, scene: s.clone() }).ok()?))
}

pub(crate) fn parse_scene(text: &str) -> Option<Scene3d> {
    let p: ScenePayload = serde_json::from_str(text).ok()?;
    (p.version == 1).then_some(p.scene)
}
