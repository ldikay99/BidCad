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
//!
//! **Repeated objects.** The triangles of an object that comes several times are written once, in
//! a block named `BIDCAD_3D_n`, and every object is a block reference (INSERT) of it with its own
//! definition in xdata. The reference is where the object stands: one moved, turned or mirrored
//! by another program is found there, so it needs no `PLACED` points. A reference that lost its
//! definition is read as a plain mesh, sharing its triangles with the others.
//!
//! **Objects that are only larger, smaller or mirrored** ([`bidcad_scene::alike`]: people) share
//! triangles too. Every such form is a block of its own with one scaled reference to the block of the
//! triangles, and the object refers to that. So the reference of an object is where the object stands
//! in every case, which is what tells one that was moved elsewhere.
//!
//! **Large definitions** that several objects share are also written once: `MODEL3DREF` then names
//! the shape and goes on with the rest of the object as JSON.
//!
//! **What came from the floor plan** ([`bidcad_doc::FromPlan3d`]) is part of the scene settings
//! (the `BIDCAD_SCENE3D` XRECORD). What the plan gave is written only for the objects that were
//! changed since; for the others the object itself says it.
//!
//! **Triangles are only for other programs**: they are lighter than the object BidCad draws
//! ([`MeshDetail`]) and their numbers are as long as their size deserves.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasher, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use bidcad_doc::{
    Block, Category3d, Drawing, Entity, EntityKind, EntityStore, Handle, Insert, MAX_MESH_TRIANGLES, MAX_PICTURE_BYTES, MAX_PICTURES,
    MAX_PICTURES_BYTES, MAX_SHAPE_DEPTH, Material3d, MeshData3d, Model3d, Picture3d, PictureFile3d, Placed3d, Scene3d, Shape3d,
};
use bidcad_dxf::{Section, Tag};
use bidcad_geom::{Bounds2, Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::dxf_ext::{APP, json_chunks, xdata, xdata_list};
use crate::model3d::simplify::{self, Budget, Fast, Surface};
use crate::model3d::{Triangulator, clean_material, mesh_is_sound, mirrors};

/// The triangles of a 3D object for the programs that show them: local coordinates in drawing
/// units, before its placement. Normals and texture coordinates are not used.
pub type MeshOf<'a> = &'a dyn Fn(&Model3d) -> Option<MeshData3d>;

/// How much of its 3D objects a DXF or DWG file shows to other programs. The definitions BidCad
/// reads back are complete in every case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeshDetail {
    /// A box about the size of each object, without evaluating it: small and quick, for files only
    /// BidCad reads (autosave, recovery, snapshots between workers).
    Boxes,
    /// Reduced meshes: within a few millimetres of the object, plants more freely.
    #[default]
    Light,
    /// Every triangle of the evaluated object.
    Full,
}

const LIST: &str = "MODEL3D";
const REF: &str = "MODEL3DREF";
const PART: &str = "MODEL3DPART";
const PLACED: &str = "PLACED";
/// Marks the meshes inside the blocks of repeated objects.
const SHOWN: &str = "MODEL3DSHOWN";
/// Names of those blocks start with this.
const BLOCK_PREFIX: &str = "BIDCAD_3D_";
/// Named object dictionary keys of the XRECORDs.
pub(crate) const MODELS_KEY: &str = "BIDCAD_MODEL3D";
pub(crate) const MATERIALS_KEY: &str = "BIDCAD_MATERIALS3D";
/// Pictures that materials show.
pub(crate) const PICTURES_KEY: &str = "BIDCAD_PICTURES3D";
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
    is_sound_model(m).then(|| serde_json::to_string(m).ok()).flatten().map(|t| without_zeros(&t))
}

/// The points of outlines without the widths and bulges that are 0: reading them gives 0 for what is
/// missing. A quarter of a drawing of extruded outlines is this. Text in the definition has its quotes
/// escaped, so it never looks like one of these.
fn without_zeros(json: &str) -> String {
    let mut out = json.to_string();
    for zero in [",\"bulge\":0.0", ",\"start_width\":0.0", ",\"end_width\":0.0"] {
        if !out.contains(zero) {
            continue;
        }
        let mut rest = out.as_str();
        let mut less = String::with_capacity(out.len());
        while let Some((before, after)) = rest.split_once(zero) {
            less.push_str(before);
            if !after.starts_with([',', '}']) {
                less.push_str(zero);
            }
            rest = after;
        }
        less.push_str(rest);
        out = less;
    }
    out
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
pub fn is_sound_model(m: &Model3d) -> bool {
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

/// The definitions too large for xdata, by the object they belong to.
#[derive(Default)]
pub(crate) struct Large {
    /// What the xdata of each object says: the key, and the object without its shape when only
    /// the shape is under that key.
    refs: HashMap<Handle, (String, Option<String>)>,
    /// Groups of the XRECORD.
    tags: Vec<Tag>,
}

impl Large {
    pub(crate) fn new(every: &[&Entity]) -> Large {
        let mut out = Large::default();
        let mut shapes: Kinds<String> = Kinds::default();
        for e in every {
            let EntityKind::Model3d(m) = &e.kind else { continue };
            // Only these can be large without a mesh being large: the others cost nothing to try.
            let Some(json) = to_json(m).filter(|j| is_large(j)) else { continue };
            let rest = Model3d { shape: Shape3d::default(), ..m.as_ref().clone() };
            let rest = to_json(&rest).filter(|r| !is_large(r));
            let own = e.handle.hex();
            let Some(rest) = rest else {
                out.keep(&own, &json);
                out.refs.insert(e.handle, (own, None));
                continue;
            };
            let key = match shapes.get(&m.shape, 0) {
                Some(k) => k.clone(),
                None => {
                    let Ok(shape) = serde_json::to_string(&m.shape) else { continue };
                    out.keep(&own, &shape);
                    shapes.put(&m.shape, 0, own.clone());
                    own
                }
            };
            out.refs.insert(e.handle, (key, Some(rest)));
        }
        out
    }

    fn keep(&mut self, key: &str, json: &str) {
        self.tags.push(Tag::s(3, key));
        self.tags.extend(json_chunks(json).into_iter().map(|c| Tag::s(1, c)));
    }

    /// The groups of the `BIDCAD_MODEL3D` XRECORD, or `None` when there is nothing to keep.
    pub(crate) fn record(&self) -> Option<&[Tag]> {
        (!self.tags.is_empty()).then_some(&self.tags)
    }
}

/// Values by shape; `also` tells apart what a shape alone does not.
struct Kinds<'a, T>(HashMap<(u64, u64), Vec<(&'a Shape3d, T)>>);

impl<T> Default for Kinds<'_, T> {
    fn default() -> Self {
        Kinds(HashMap::new())
    }
}

impl<'a, T> Kinds<'a, T> {
    fn get(&self, s: &Shape3d, also: u64) -> Option<&T> {
        self.0.get(&(shape_hash(s), also))?.iter().find(|(o, _)| same_shape(o, s)).map(|(_, v)| v)
    }
    fn put(&mut self, s: &'a Shape3d, also: u64, v: T) {
        self.0.entry((shape_hash(s), also)).or_default().push((s, v));
    }
}

/// Equality that does not read two copies of a large mesh when they are the same one.
fn same_shape(a: &Shape3d, b: &Shape3d) -> bool {
    match (a, b) {
        (Shape3d::Mesh { mesh: a }, Shape3d::Mesh { mesh: b }) => std::sync::Arc::ptr_eq(a, b) || a == b,
        _ => a == b,
    }
}

/// A number that equal shapes share.
fn shape_hash(s: &Shape3d) -> u64 {
    let mut h = Fast.build_hasher();
    if let Shape3d::Mesh { mesh } = s {
        h.write_u64(mesh.points.len() as u64);
        h.write_u64(mesh.triangles.len() as u64);
        for v in mesh.points.iter().step_by(1 + mesh.points.len() / 64).flatten() {
            // -0 equals 0.
            h.write_u32((v + 0.0).to_bits());
        }
    } else {
        // Text of small definitions, where -0 is written "-0.0": such twins are kept apart.
        h.write(serde_json::to_string(s).unwrap_or_default().as_bytes());
    }
    h.finish()
}

/// The definitions kept outside xdata, by key.
#[derive(Default)]
pub(crate) struct Stored {
    texts: HashMap<String, String>,
    /// Shapes several objects share, read once.
    shapes: RefCell<HashMap<String, Option<Shape3d>>>,
}

impl Stored {
    pub(crate) fn read(secs: &[Section]) -> Stored {
        Stored { texts: stored_texts(secs), ..Stored::default() }
    }

    fn shape(&self, key: &str) -> Option<Shape3d> {
        let read = || serde_json::from_str::<Shape3d>(self.texts.get(key)?).ok();
        self.shapes.borrow_mut().entry(key.to_string()).or_insert_with(read).clone()
    }
}

/// The definitions of the `BIDCAD_MODEL3D` XRECORD by key, read ahead of the entities that name
/// them.
fn stored_texts(secs: &[Section]) -> HashMap<String, String> {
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

/// Xdata of a 3D object. Without `large` (groups that stay in memory, with no other record
/// beside them) large definitions are in the xdata too. `anchored` adds the points that follow
/// the object when another program moves it.
pub(crate) fn definition_xdata(m: &Model3d, h: Handle, large: Option<&Large>, anchored: bool) -> Vec<Tag> {
    let mut v = vec![Tag::s(1001, APP)];
    if let Some((key, rest)) = large.and_then(|l| l.refs.get(&h)) {
        v.extend([Tag::s(1000, REF), Tag::s(1002, "{"), Tag::s(1000, key)]);
        if let Some(rest) = rest {
            xdata_text(rest, &mut v);
        }
    } else {
        let Some(json) = to_json(m) else { return Vec::new() };
        v.extend([Tag::s(1000, LIST), Tag::s(1002, "{")]);
        xdata_text(&json, &mut v);
    }
    v.push(Tag::s(1002, "}"));
    if anchored {
        v.extend([Tag::s(1000, PLACED), Tag::s(1002, "{")]);
        for p in anchors(&m.placement) {
            v.extend([Tag::f(1011, p.x), Tag::f(1021, p.y), Tag::f(1031, p.z)]);
        }
        v.push(Tag::s(1002, "}"));
    }
    v
}

/// JSON as xdata strings short enough in any file.
fn xdata_text(json: &str, out: &mut Vec<Tag>) {
    let (mut cur, mut used) = (String::new(), 0usize);
    for c in json_chunks(json).iter().flat_map(|c| c.chars()) {
        if used + cost(c) > MAX_STRING {
            out.push(Tag::s(1000, std::mem::take(&mut cur)));
            used = 0;
        }
        cur.push(c);
        used += cost(c);
    }
    out.push(Tag::s(1000, cur));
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

/// The definition beside a MESH, polyface mesh or block reference; `stored` are the ones kept
/// outside xdata.
pub(crate) fn definition(tags: &[Tag], stored: &Stored) -> Definition {
    let x = xdata(tags, APP);
    if x.is_empty() {
        return Definition::None;
    }
    match read_definition(x, stored) {
        None => Definition::None,
        Some(Some(mut m)) => {
            m.placement = if tags.iter().take_while(|t| t.code < 1000).any(|t| t.code == 100 && t.str() == INSERT_CLASS) {
                stands(tags, &m.placement)
            } else {
                moved(&m.placement, x)
            };
            if is_sound_model(&m) { Definition::Read(Box::new(m)) } else { Definition::Damaged }
        }
        Some(None) => Definition::Damaged,
    }
}

/// `None` when the xdata has no definition, `Some(None)` when it cannot be read.
fn read_definition(x: &[Tag], stored: &Stored) -> Option<Option<Model3d>> {
    let text = |list: &[Tag]| list.iter().filter(|t| t.code == 1000).map(Tag::str).collect::<String>();
    let list = xdata_list(x, LIST);
    if !list.is_empty() {
        return Some(serde_json::from_str(&text(list)).ok());
    }
    let list = xdata_list(x, REF);
    let Some(at) = list.iter().position(|t| t.code == 1000) else {
        return x.iter().any(|t| t.code == 1000 && t.str() == LIST).then_some(None);
    };
    let key = list.get(at).map(Tag::str).unwrap_or_default();
    let rest = text(list.get(at + 1..).unwrap_or(&[]));
    if rest.is_empty() {
        return Some(stored.texts.get(key.trim()).and_then(|t| serde_json::from_str(t).ok()));
    }
    let whole = || {
        let mut m: Model3d = serde_json::from_str(&rest).ok()?;
        m.shape = stored.shape(key.trim())?;
        Some(m)
    };
    Some(whole())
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

/// Subclass marker of block references (DXF Reference, INSERT).
const INSERT_CLASS: &str = "AcDbBlockReference";

/// How a block reference stands (DXF Reference, INSERT): its point in the coordinates of its
/// plane, scales, rotation about the plane's normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stand {
    pub at: Vec3,
    pub scale: Vec3,
    /// Degrees.
    pub turn: f64,
    pub normal: Vec3,
}

impl Stand {
    /// The block reference that puts a block where `m` puts an object; `None` when none does
    /// (a slanted or flat placement).
    pub(crate) fn of(m: &Mat4) -> Option<Stand> {
        let c = |k: usize| Vec3::new(m.m[0][k], m.m[1][k], m.m[2][k]);
        let (x, y, z) = (c(0), c(1), c(2));
        let (sx, sy, sz) = (x.len(), y.len(), z.len());
        if !(sx.min(sy).min(sz) > 1e-9 && sx.max(sy).max(sz) < 1e9) {
            return None;
        }
        let clean = |v: f64| if v.abs() < 1e-15 { 0.0 } else { v };
        let mut normal = z * (1.0 / sz);
        normal = Vec3::new(clean(normal.x), clean(normal.y), clean(normal.z));
        let plane = Mat4::ocs(normal);
        let p = |k: usize| Vec3::new(plane.m[0][k], plane.m[1][k], plane.m[2][k]);
        let turn = x.dot(p(1)).atan2(x.dot(p(0))).to_degrees();
        let at = Vec3::new(c(3).dot(p(0)), c(3).dot(p(1)), c(3).dot(p(2)));
        // Turned inside out: mirrored across its own depth.
        let sy = if x.cross(y).dot(z) < 0.0 { -sy } else { sy };
        let s = Stand { at, scale: Vec3::new(sx, sy, sz), turn, normal };
        near(&s.matrix(), m).then_some(s)
    }

    pub(crate) fn matrix(&self) -> Mat4 {
        let (s, c) = self.turn.to_radians().sin_cos();
        let (k, p) = (self.scale, self.at);
        Mat4::ocs(self.normal)
            .mul(&Mat4 { m: [[c * k.x, -s * k.y, 0.0, p.x], [s * k.x, c * k.y, 0.0, p.y], [0.0, 0.0, k.z, p.z], [0.0, 0.0, 0.0, 1.0]] })
    }

    /// Of an INSERT record.
    fn read(tags: &[Tag]) -> Stand {
        let f = |code: i32, d: f64| {
            tags.iter()
                .take_while(|t| t.code < 1000)
                .find(|t| t.code == code)
                .and_then(Tag::finite)
                .filter(|v| bidcad_geom::in_range(*v))
                .unwrap_or(d)
        };
        // A scale of 0 is taken as 1, as programs do.
        let k = |code| Some(f(code, 1.0)).filter(|v| *v != 0.0).unwrap_or(1.0);
        let n = Vec3::new(f(210, 0.0), f(220, 0.0), f(230, 1.0));
        Stand {
            at: Vec3::new(f(10, 0.0), f(20, 0.0), f(30, 0.0)),
            scale: Vec3::new(k(41), k(42), k(43)),
            turn: f(50, 0.0),
            normal: if n.len() > 1e-9 { n } else { Vec3::Z },
        }
    }
}

/// Whether two placements are the same to the last digits that survive writing and reading.
fn near(a: &Mat4, b: &Mat4) -> bool {
    let size = |m: &Mat4, cols: std::ops::Range<usize>| m.m.iter().flat_map(|r| r.get(cols.clone())).flatten().fold(0.0f64, |s, v| s.max(v.abs()));
    let (turn, far) = (size(b, 0..3), size(b, 3..4).max(1.0));
    let apart = |cols: std::ops::Range<usize>, by: f64| {
        a.m.iter().zip(&b.m).flat_map(|(x, y)| x.iter().zip(y).skip(cols.start).take(cols.len())).any(|(x, y)| (x - y).abs() > by)
    };
    !apart(0..3, turn * 1e-9) && !apart(3..4, far * 1e-9)
}

/// Where the block reference of an object stands now: `m` itself unless another program moved it.
fn stands(tags: &[Tag], m: &Mat4) -> Mat4 {
    let now = Stand::read(tags).matrix();
    let was = Stand::of(m).map(|s| s.matrix());
    if was.is_some_and(|w| near(&now, &w)) || !placed(&now) { *m } else { now }
}

/// Triangles in the coordinates they are written in, faces as quads where they can be.
pub(crate) struct WorldMesh {
    pub points: Vec<Vec3>,
    pub faces: Vec<([u32; 4], usize)>,
}

/// How an object is written.
#[derive(Clone)]
pub(crate) enum Shown {
    /// The mesh itself, in the world.
    Mesh(Rc<Surface>),
    /// A reference to a block with its mesh.
    Reference(String, Stand),
    /// The mesh inside such a block.
    Inside(Rc<Surface>),
}

/// What other programs see of the 3D objects of a drawing.
#[derive(Default)]
pub(crate) struct Display {
    shown: HashMap<Handle, Shown>,
    /// The blocks of repeated objects: name, handle of the record, contents.
    pub blocks: Vec<(String, String, Vec<Entity>)>,
}

/// Triangles that come with an object and are not reduced below this many: an imported mesh
/// that lost its definition elsewhere is still itself.
const KEEP_OWN: usize = 2000;

/// Repeated meshes with fewer points and triangles are written in place: a box is as short as a
/// reference, and simpler for every program.
const FEWEST_SHARED: usize = 100;

/// How far an object's triangles are reduced, for a unit of `k` metres.
fn budget(m: &Model3d, detail: MeshDetail, k: f64, own: usize) -> Option<Budget> {
    // A person is of no category of its own, and is no building.
    let person = matches!(&m.shape, Shape3d::Component { id, .. } if bidcad_scene::components::find(id).is_some_and(|c| c.group == "people"));
    let all = Budget { error: 0.0, most: usize::MAX, loose: 0.0, thin_out: false };
    let metres = |error: f64, most: usize, loose: f64| Budget { error: error / k, most, loose: loose / k, thin_out: false };
    match detail {
        _ if !(k.is_finite() && k > 0.0) => None,
        MeshDetail::Boxes | MeshDetail::Full => None,
        MeshDetail::Light if own > 0 && own <= KEEP_OWN => None,
        MeshDetail::Light => Some(match m.category {
            _ if person => metres(0.004, 900, 0.015),
            // Leaves are impressions.
            Category3d::Vegetation => Budget { thin_out: true, ..metres(0.006, 500, 0.12) },
            Category3d::Furniture | Category3d::Decoration | Category3d::Vehicle | Category3d::Lighting => metres(0.004, 900, 0.015),
            Category3d::Appliance | Category3d::Fixture | Category3d::Electrical | Category3d::Site => metres(0.003, 900, 0.008),
            // Buildings: only what is flat or nearly.
            _ if own == 0 => metres(0.001, 8000, 0.004),
            _ => Budget { most: own / 4, ..metres(0.001, 0, 0.01) },
        })
        .filter(|b| *b != all),
    }
}

/// Mean scale of a placement, with rounding noise removed: components keep real joints and
/// profiles, so their triangles depend on it.
fn even_scale(m: &Mat4) -> f64 {
    let c = |k: usize| Vec3::new(m.m[0][k], m.m[1][k], m.m[2][k]);
    let s = c(0).cross(c(1)).dot(c(2)).abs().cbrt();
    if s.is_finite() && s > 0.0 { (s * 1e8).round() / 1e8 } else { 1.0 }
}

fn surface(m: &MeshData3d) -> Surface {
    Surface::new(m.points.iter().map(|[x, y, z]| Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z))).collect(), m.triangles.clone())
}

/// Significant digits of coordinates, after the first of the object's size: 1 part in 100 000 of
/// a chair is a hundredth of a millimetre.
fn precision(detail: MeshDetail) -> i32 {
    if detail == MeshDetail::Full { 7 } else { 5 }
}

/// About how many bytes a mesh takes: a point or face line by line in a MESH, or a whole record
/// each in a polyface mesh.
fn weight(s: &Surface, mesh_entity: bool) -> usize {
    (s.points.len() + s.triangles.len()).saturating_mul(if mesh_entity { 32 } else { 160 })
}

impl Display {
    /// `new_handle` numbers the blocks; `taken` tells the block names in use.
    pub(crate) fn new(
        every: &[&Entity],
        mesh_of: Option<MeshOf>,
        detail: MeshDetail,
        unit: f64,
        mesh_entity: bool,
        new_handle: &mut dyn FnMut() -> String,
        taken: &dyn Fn(&str) -> bool,
    ) -> Display {
        struct Group<'a> {
            /// The object whose triangles all of them show.
            first: Cow<'a, Model3d>,
            /// With what turns those into its own.
            who: Vec<(Handle, &'a Model3d, Mat4)>,
        }
        let mut out = Display::default();
        // What is one object in several sizes, where the triangles of that one can be asked for.
        let models: Vec<(Handle, &Model3d, Option<(Shape3d, Mat4)>)> = every
            .iter()
            .filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some((e.handle, m.as_ref())) } else { None })
            .map(|(h, m)| {
                let like = if detail == MeshDetail::Boxes || mesh_of.is_none() {
                    None
                } else {
                    bidcad_scene::alike(&m.shape, unit * even_scale(&m.placement))
                };
                (h, m, like)
            })
            .collect();
        let mut groups: Vec<Group> = Vec::new();
        let mut kinds: Kinds<usize> = Kinds::default();
        for (h, m, like) in &models {
            let (shape, by) = like.as_ref().map_or((&m.shape, Mat4::IDENTITY), |(s, by)| (s, *by));
            let also = even_scale(&m.placement).to_bits() ^ u64::from(m.category == Category3d::Vegetation);
            if let Some(g) = kinds.get(shape, also).copied().and_then(|g| groups.get_mut(g)) {
                g.who.push((*h, m, by));
            } else {
                kinds.put(shape, also, groups.len());
                let first = if like.is_some() { Cow::Owned(Model3d { shape: shape.clone(), ..(*m).clone() }) } else { Cow::Borrowed(*m) };
                groups.push(Group { first, who: vec![(*h, m, by)] });
            }
        }
        // The caller's evaluator is asked one object at a time; reducing goes on every core.
        let raw: Vec<(Surface, Option<Budget>)> = groups
            .iter()
            .map(|g| {
                let own = match &g.first.shape {
                    Shape3d::Mesh { mesh } if detail != MeshDetail::Boxes && mesh_is_sound(mesh) && !mesh.triangles.is_empty() => Some(mesh.as_ref()),
                    _ => None,
                };
                let given = || if detail == MeshDetail::Boxes { None } else { mesh_of.and_then(|f| f(&g.first)) };
                let given = if own.is_some() { None } else { given().filter(|g| !g.triangles.is_empty() && mesh_is_sound(g)) };
                let mesh = own.map(surface).or_else(|| given.as_ref().map(surface));
                // As fine as the largest of them needs.
                let largest = g.who.iter().flat_map(|w| (0..3).map(|i| w.2.m[i][i].abs())).fold(1.0, f64::max);
                let k = unit * even_scale(&g.first.placement) * largest;
                let b = mesh.as_ref().and_then(|_| budget(&g.first, detail, k, own.map_or(0, |m| m.triangles.len())));
                (mesh.unwrap_or_else(|| surface(&rough_box(&g.first.shape, unit))), b)
            })
            .collect();
        // Small models are small files as they are.
        let few = raw.iter().map(|(s, _)| s.triangles.len()).sum::<usize>() < crate::model3d::SMALL_MODEL;
        let digits = precision(if few { MeshDetail::Full } else { detail });
        let light: Vec<Surface> = crate::parallel::map(&raw, |(s, b)| match b.as_ref().filter(|_| !few) {
            Some(b) => simplify::simplify(s, b, &[]),
            None => s.welded(),
        });
        drop(raw);
        let mut number = 0usize;
        for (g, s) in groups.iter().zip(light) {
            let fits = simplify::digits(simplify::extent(&s.points), digits);
            let s = Rc::new(s);
            let stands: Vec<Option<Stand>> = g.who.iter().map(|(_, m, _)| Stand::of(&m.placement)).collect();
            let many = stands.iter().flatten().count();
            // The forms that are not that of the triangles themselves: each one is a block more.
            let mut forms: Vec<(Mat4, String)> = Vec::new();
            for (_, _, by) in g.who.iter().filter(|w| w.2 != Mat4::IDENTITY) {
                if !forms.iter().any(|f| f.0 == *by) {
                    forms.push((*by, String::new()));
                }
            }
            // A reference and its share of the block's own records.
            let share = many > 1
                && s.points.len() + s.triangles.len() >= FEWEST_SHARED
                && weight(&s, mesh_entity).saturating_mul(many - 1) > 180 * many + 900 * (1 + forms.len());
            let mut next_name = || loop {
                number += 1;
                let name = format!("{BLOCK_PREFIX}{number}");
                if !taken(&name) {
                    break name;
                }
            };
            let block = share.then(|| {
                let name = next_name();
                let record = new_handle();
                let inside = Handle::parse_hex(&new_handle()).unwrap_or(Handle(0));
                out.shown.insert(inside, Shown::Inside(Rc::new(s.rounded(fits))));
                let common = of_block();
                let mark = Model3d { shape: Shape3d::default(), ..Model3d::default() };
                out.blocks.push((name.clone(), record, vec![Entity { handle: inside, common, kind: EntityKind::Model3d(Box::new(mark)) }]));
                for (by, form) in &mut forms {
                    *form = next_name();
                    let record = new_handle();
                    let handle = Handle::parse_hex(&new_handle()).unwrap_or(Handle(0));
                    out.blocks.push((form.clone(), record, vec![Entity { handle, common: of_block(), kind: EntityKind::Insert(scaled(&name, by)) }]));
                }
                name
            });
            for ((h, m, by), stand) in g.who.iter().zip(stands) {
                let how = match (&block, stand) {
                    (Some(b), Some(s)) => Shown::Reference(forms.iter().find(|f| f.0 == *by).map_or(b, |f| &f.1).clone(), s),
                    _ => Shown::Mesh(Rc::new(in_world(&s, &m.placement.mul(by), digits))),
                };
                out.shown.insert(*h, how);
            }
        }
        out
    }

    pub(crate) fn of(&self, h: Handle) -> Option<&Shown> {
        self.shown.get(&h)
    }
}

/// Properties of what is in a block of repeated objects: those of the reference.
fn of_block() -> bidcad_doc::Common {
    bidcad_doc::Common {
        layer: "0".into(),
        color: bidcad_color::Color::ByBlock,
        linetype: "ByBlock".into(),
        lineweight: bidcad_doc::Lineweight::ByBlock,
        ..bidcad_doc::Common::default()
    }
}

/// A reference to `block` in the sizes along the axes that `by` gives.
fn scaled(block: &str, by: &Mat4) -> Insert {
    Insert {
        block: block.to_string(),
        insert: Vec3::ZERO,
        scale: Vec3::new(by.m[0][0], by.m[1][1], by.m[2][2]),
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    }
}

/// A surface where `m` puts it, facing out also when mirrored.
fn in_world(s: &Surface, m: &Mat4, digits: i32) -> Surface {
    let flip = mirrors(m);
    let points: Vec<Vec3> = s
        .points
        .iter()
        .map(|p| {
            let p = m.apply(*p);
            Vec3::new(finite(p.x), finite(p.y), finite(p.z))
        })
        .collect();
    let digits = simplify::digits(simplify::extent(&points), digits);
    Surface::new(points, s.triangles.iter().map(|[a, b, c]| if flip { [*a, *c, *b] } else { [*a, *b, *c] }).collect()).rounded(digits)
}

/// The mesh of one object by itself, in the world.
pub(crate) fn lone(m: &Model3d, unit: f64) -> Surface {
    let own = match &m.shape {
        Shape3d::Mesh { mesh } if mesh_is_sound(mesh) && !mesh.triangles.is_empty() => surface(mesh),
        _ => surface(&rough_box(&m.shape, unit)),
    };
    in_world(&own, &m.placement, precision(MeshDetail::Full))
}

/// The faces to write for a surface.
pub(crate) fn world_mesh(s: &Surface) -> WorldMesh {
    WorldMesh { points: s.points.clone(), faces: simplify::faces(s) }
}

/// Marks a mesh as the contents of a block of repeated objects.
pub(crate) fn inside_xdata() -> Vec<Tag> {
    vec![Tag::s(1001, APP), Tag::s(1000, SHOWN)]
}

/// Whether a block of the file has only the meshes of repeated objects.
pub(crate) fn is_shown_block(name: &str) -> bool {
    name.get(..BLOCK_PREFIX.len()).is_some_and(|p| p.eq_ignore_ascii_case(BLOCK_PREFIX))
}

/// Whether an INSERT record may be one of a repeated object, and where it stands.
pub(crate) fn stand_of(tags: &[Tag]) -> Mat4 {
    Stand::read(tags).matrix()
}

/// The blocks of repeated objects and where the references that lost their definition stand.
#[derive(Default)]
pub(crate) struct Repeated {
    /// By upper-case name.
    pub blocks: BTreeMap<String, Block>,
    pub stands: HashMap<Handle, Mat4>,
}

impl Repeated {
    /// The mesh of a block, and where it is from the point the block is inserted by. `within`: the block
    /// is itself in one, and no further one is looked into.
    fn inside(&self, name: &str, within: bool) -> Option<(&Model3d, Mat4)> {
        let b = self.blocks.get(name).filter(|b| b.entities.len() == 1)?;
        let back = Mat4 { m: [[1.0, 0.0, 0.0, -b.base.x], [0.0, 1.0, 0.0, -b.base.y], [0.0, 0.0, 1.0, -b.base.z], [0.0, 0.0, 0.0, 1.0]] };
        let e = b.entities.iter().next()?;
        match &e.kind {
            EntityKind::Model3d(m) => matches!(m.shape, Shape3d::Mesh { .. }).then_some((m.as_ref(), back)),
            EntityKind::Insert(i) if !within => {
                let (m, at) = self.inside(&i.block.to_ascii_uppercase(), true)?;
                Some((m, back.mul(self.stands.get(&e.handle)?).mul(&at)))
            }
            _ => None,
        }
    }

    /// Turns the references without a definition into meshes and gives back the blocks something
    /// still refers to. The number of objects turned.
    pub(crate) fn resolve(self, d: &mut Drawing) -> usize {
        if self.blocks.is_empty() {
            return 0;
        }
        let mut wanted = std::collections::BTreeSet::new();
        let mut turned = 0usize;
        let mut each = |store: &mut EntityStore| {
            let found: Vec<(Handle, String)> = store
                .iter()
                .filter_map(|e| if let EntityKind::Insert(i) = &e.kind { Some((e.handle, i)) } else { None })
                .filter(|(_, i)| is_shown_block(&i.block))
                .map(|(h, i)| (h, i.block.to_ascii_uppercase()))
                .collect();
            for (h, name) in found {
                let found = self.inside(&name, false);
                let mesh = found.map(|f| f.0);
                let place = self.stands.get(&h).zip(found).map(|(at, f)| at.mul(&f.1));
                let whole = |i: &Insert| i.attribs.is_empty() && i.cols <= 1 && i.rows <= 1;
                let new = mesh.zip(place).map(|(m, p)| Model3d { placement: p.mul(&m.placement), ..m.clone() }).filter(|m| placed(&m.placement));
                let mut done = false;
                store.modify(h, |e| {
                    if let (Some(new), EntityKind::Insert(i)) = (new, &e.kind)
                        && whole(i)
                    {
                        e.kind = EntityKind::Model3d(Box::new(new));
                        e.common.extrusion = Vec3::Z;
                        done = true;
                    }
                });
                if done {
                    turned = turned.saturating_add(1);
                } else {
                    wanted.insert(name);
                }
            }
        };
        each(&mut d.model);
        d.layouts.iter_mut().for_each(|l| each(&mut l.entities));
        for b in d.blocks.values_mut() {
            if b.entities.iter().any(|e| matches!(&e.kind, EntityKind::Insert(i) if is_shown_block(&i.block))) {
                each(&mut std::sync::Arc::make_mut(b).entities);
            }
        }
        // A block that is kept refers to another one, perhaps.
        for name in wanted.clone() {
            let inner = self.blocks.get(&name).into_iter().flat_map(|b| b.entities.iter());
            wanted.extend(inner.filter_map(|e| if let EntityKind::Insert(i) = &e.kind { Some(i.block.to_ascii_uppercase()) } else { None }));
        }
        for (name, b) in self.blocks {
            if wanted.contains(&name) {
                d.blocks.insert(b.name.clone(), std::sync::Arc::new(b));
            }
        }
        turned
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
        Shape3d::Mesh { mesh } => {
            around(mesh.points.iter().map(|[x, y, z]| Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z))).filter(|p| p.is_finite()))
        }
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
        Shape3d::Text { .. } | Shape3d::Building { .. } => s.about(),
        // A small marker.
        Shape3d::Light { .. } | Shape3d::Camera { .. } | Shape3d::Tour { .. } => round(0.05 / unit, 0.0, 0.1 / unit),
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
    t.push(Tag::i(93, n(m.faces.iter().map(|f| f.1 + 1).sum())));
    for (f, corners) in &m.faces {
        t.push(Tag::i(90, n(*corners)));
        t.extend(f.iter().take(*corners).map(|i| Tag::i(90, i64::from(*i))));
    }
    t.extend([Tag::i(94, 0), Tag::i(95, 0), Tag::i(90, 0)]);
    t
}

/// The mesh in pieces a polyface mesh can number.
pub(crate) fn polyface_parts(m: WorldMesh) -> Vec<WorldMesh> {
    if m.points.len() <= MAX_POLYFACE && m.faces.len() <= MAX_POLYFACE {
        return vec![m];
    }
    let empty = || WorldMesh { points: Vec::new(), faces: Vec::new() };
    let mut out = Vec::new();
    let mut part = empty();
    let mut seen: HashMap<u32, u32> = HashMap::new();
    for (f, corners) in &m.faces {
        if part.points.len() + 4 > MAX_POLYFACE || part.faces.len() >= MAX_POLYFACE {
            out.push(std::mem::replace(&mut part, empty()));
            seen.clear();
        }
        let f = f.map(|i| {
            *seen.entry(i).or_insert_with(|| {
                part.points.push(usize::try_from(i).ok().and_then(|i| m.points.get(i)).copied().unwrap_or(Vec3::ZERO));
                u32::try_from(part.points.len() - 1).unwrap_or(0)
            })
        });
        part.faces.push((f, *corners));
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
    is_sound_model(&m).then_some(m)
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

/// What the text of the pictures begins with; the bytes of the files follow in base64, one after another.
#[derive(Serialize, Deserialize)]
struct PicturesHead {
    version: u32,
    /// Bytes of each file.
    #[serde(default)]
    files: Vec<usize>,
    /// Names, and which file each shows.
    #[serde(default)]
    pictures: Vec<(String, usize)>,
}

/// Text of the drawing's pictures, or `None` without any: every file once, whoever shows it.
pub(crate) fn picture_chunks(list: &[Picture3d]) -> Option<Vec<String>> {
    let mut files: Vec<&PictureFile3d> = Vec::new();
    let mut pictures = Vec::with_capacity(list.len());
    for p in list {
        let at = files.iter().position(|f| **f == *p.file).unwrap_or_else(|| {
            files.push(&p.file);
            files.len() - 1
        });
        pictures.push((p.name.clone(), at));
    }
    let head = PicturesHead { version: 1, files: files.iter().map(|f| f.bytes().len()).collect(), pictures };
    let mut chunks = (!list.is_empty()).then(|| serde_json::to_string(&head).ok()).flatten().map(|t| json_chunks(&t))?;
    for f in files {
        // Whole groups of three bytes are whole groups of four letters.
        chunks.extend(f.bytes().chunks(180).map(crate::base64::encode));
    }
    Some(chunks)
}

/// The pictures of such a text. What is damaged or missing in one stays with it, and is told when it is shown.
pub(crate) fn parse_pictures(text: &str) -> Option<Vec<Picture3d>> {
    let mut start = serde_json::Deserializer::from_str(text).into_iter::<PicturesHead>();
    let head = start.next()?.ok().filter(|h| h.version == 1)?;
    let mut rest = text.get(start.byte_offset()..)?;
    let (mut files, mut total) = (Vec::new(), 0usize);
    for n in head.files.into_iter().take(MAX_PICTURES) {
        let letters = n.div_ceil(3).saturating_mul(4).min(rest.len());
        let (mine, others) = rest.split_at_checked(letters)?;
        rest = others;
        total = total.saturating_add(n);
        let fits = n <= MAX_PICTURE_BYTES && total <= MAX_PICTURES_BYTES;
        files.push(Arc::new(PictureFile3d::new(if fits { crate::base64::decode(mine).unwrap_or_default() } else { Vec::new() })));
    }
    let mut out: Vec<Picture3d> = Vec::new();
    for (name, file) in head.pictures.into_iter().take(MAX_PICTURES) {
        let name = name.trim();
        if let (Some(f), false) = (files.get(file), name.is_empty() || out.iter().any(|p| p.name.eq_ignore_ascii_case(name))) {
            out.push(Picture3d { name: name.to_string(), file: f.clone() });
        }
    }
    Some(out)
}

/// JSON chunks of the drawing's sun, sky and render settings, or `None` when they are those of
/// a new drawing.
pub(crate) fn scene_chunks(d: &Drawing) -> Option<Vec<String>> {
    let s = &d.scene3d;
    if *s == Scene3d::default() {
        return None;
    }
    let mut scene = s.clone();
    scene.from_plan = s.from_plan.as_ref().map(|l| Arc::new(l.packed(d)));
    scene.storeys = s.storeys.as_ref().map(|l| Arc::new((**l).clone().sane()));
    Some(json_chunks(&serde_json::to_string(&ScenePayload { version: 1, scene }).ok()?))
}

/// The settings of a file; `d` has its objects already.
pub(crate) fn parse_scene(text: &str, d: &Drawing) -> Option<Scene3d> {
    let mut p: ScenePayload = serde_json::from_str(text).ok().or_else(|| {
        // What the model comes from, or its storeys, cannot be read: the rest is worth keeping.
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        [&["fromPlan"][..], &["storeys"], &["fromPlan", "storeys"]].iter().find_map(|gone| {
            let mut v = v.clone();
            let scene = v.get_mut("scene")?.as_object_mut()?;
            gone.iter().for_each(|k| {
                scene.remove(*k);
            });
            serde_json::from_value(v).ok()
        })
    })?;
    p.scene.storeys = p.scene.storeys.take().map(|l| Arc::new(Arc::unwrap_or_clone(l).sane()));
    if let Some(l) = p.scene.from_plan.take() {
        p.scene.from_plan = Some(Arc::new(Arc::unwrap_or_clone(l).unpacked(d)));
    }
    (p.version == 1).then_some(p.scene)
}
