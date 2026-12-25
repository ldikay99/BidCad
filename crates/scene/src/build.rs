//! From a drawing to its [`Scene`].
//!
//! Every object is evaluated in its own coordinates, in metres, once per definition: chairs,
//! windows of the same size and repeated blocks share one mesh. Where an object stands only
//! decides the transform of its node, so meshes stay small and precise however far from the
//! origin the drawing is. [`Cache`] keeps the meshes between builds.

pub(crate) mod body;
pub(crate) mod cells;
pub(crate) mod context;
pub(crate) mod fittings;
mod front;
pub(crate) mod hash;
mod ink;
pub(crate) mod joints;
mod letters;
pub(crate) mod mat;
pub(crate) mod opening;
pub(crate) mod path;
pub(crate) mod plan_objects;
pub(crate) mod railing;
pub(crate) mod roof;
pub(crate) mod run;
pub(crate) mod shape;
pub(crate) mod stair;
mod steps;
pub(crate) mod walk;
pub(crate) mod wall;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use bidcad_doc::{Drawing, Entity, Handle, MeshData3d, Model3d, Shape3d};
use bidcad_geom::{Mat4, Vec3, work};
use bidcad_mesh::TriMesh;

use crate::components::BuiltLight;
use crate::moving::ByHand;
use crate::{Scene, SceneMesh};
use body::{Baked, Baking, Body, bake};
use context::Around;
use hash::Hash;

pub use front::building_plan;
pub use letters::letter_plan;
pub use shape::alike;
pub use steps::{OnScreen, Steps};

/// Evaluators report problems as sentences for the user.
pub(crate) type Res<T> = Result<T, String>;

/// What to evaluate and how finely.
#[derive(Clone, Debug)]
pub struct BuildOptions {
    /// Largest distance in metres between a curved surface and its triangles.
    pub tolerance: f64,
    /// Only these objects; `None`: everything visible in model space.
    pub only: Option<BTreeSet<Handle>>,
    /// Also turn 2D objects with thickness, 3D faces and filled areas into surfaces.
    pub plan_objects: bool,
    /// What somebody opened or switched in the view only.
    pub by_hand: BTreeMap<Handle, ByHand>,
}

impl Default for BuildOptions {
    fn default() -> Self {
        BuildOptions { tolerance: 0.002, only: None, plan_objects: true, by_hand: BTreeMap::new() }
    }
}

impl BuildOptions {
    fn tolerance(&self) -> f64 {
        if self.tolerance.is_finite() { self.tolerance.clamp(1e-5, 1.0) } else { 0.002 }
    }
}

/// Evaluate the drawing's model space. Never fails as a whole: an object that cannot be built is
/// left out and reported in [`Scene::problems`].
pub fn build(d: &Drawing, options: &BuildOptions) -> Scene {
    build_with(d, options, None)
}

/// [`build`] that remembers what it made: with the same cache, only objects that changed (and the
/// walls next to a changed wall) are evaluated again, and unchanged objects keep their
/// `Arc<SceneMesh>`, so a renderer can tell what it already has. The cache may be used with
/// different drawings and options.
pub fn build_with(d: &Drawing, options: &BuildOptions, cache: Option<&mut Cache>) -> Scene {
    let mut own = Cache::default();
    let cache = cache.unwrap_or(&mut own);
    cache.begin();
    let (mut scene, _) = walk::scene(d, options, cache, None);
    scene.ground_openings = crate::ground::openings(&scene);
    cache.sweep();
    scene
}

/// [`build_with`] for somebody who may stop it ([`work`]): then it is `None`, and the cache keeps what was made.
pub fn build_watched(d: &Arc<Drawing>, options: &BuildOptions, cache: &mut Cache) -> Option<Scene> {
    if work::waited_for() {
        let (mut steps, _) = Steps::new(d.clone(), options.clone(), cache, &|_, _| 0.0);
        while steps.step(cache) {
            let (done, all) = steps.progress();
            if work::stop(done as f64 / all.max(1) as f64) {
                return None;
            }
        }
    }
    Some(build_with(d, options, Some(cache)))
}

/// One object's triangles in its local coordinates and drawing units (DXF, volumes, selection).
/// Lights and cameras have none.
pub fn evaluate(d: &Drawing, m: &Model3d) -> Result<MeshData3d, String> {
    let s = solid(d, m)?;
    let mut out = MeshData3d { points: Vec::with_capacity(s.points.len()), triangles: s.tris, ..MeshData3d::default() };
    out.points.extend(s.points.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]));
    Ok(out)
}

/// [`evaluate`] in double precision, with a part number for every triangle. An object of several
/// solids (a stair, a wall with its doors) gives them side by side, each of them closed, so its
/// volume is that of the material in it.
pub fn solid(d: &Drawing, m: &Model3d) -> Result<TriMesh, String> {
    crate::alive::alive();
    // Joinery and profiles have real sizes, so the scale of the object counts.
    let s = even_scale(&m.placement).unwrap_or(1.0);
    let k = metres_per_unit(d) * s;
    let body = shape::evaluate(&m.shape, &Around::default().eval(k, BuildOptions::default().tolerance, None))?;
    let mut out = TriMesh::default();
    for s in &body.solids {
        out.append(s).map_err(body::text)?;
    }
    out.points.iter_mut().for_each(|p| *p = *p * (1.0 / k));
    Ok(out)
}

/// Metres per drawing unit (INSUNITS; a unitless drawing counts as millimetres when metric and
/// inches otherwise).
pub fn metres_per_unit(d: &Drawing) -> f64 {
    const METRIC: i64 = 1;
    match d.header.i64("INSUNITS", 0) {
        1 => 0.0254,
        2 => 0.3048,
        3 => 1609.344,
        4 => 0.001,
        5 => 0.01,
        6 => 1.0,
        7 => 1000.0,
        10 => 0.9144,
        14 => 0.1,
        _ if d.header.i64("MEASUREMENT", 0) == METRIC => 0.001,
        _ => 0.0254,
    }
}

/// Mean scale of a placement, with rounding noise removed.
pub(crate) fn even_scale(m: &Mat4) -> Option<f64> {
    if !mat::is_usable(m) {
        return None;
    }
    let s = tidy(mat::det(m).abs().cbrt());
    (s.is_finite() && s > 0.0).then_some(s)
}

/// A number without the noise that turning an object leaves in its last digits.
pub(crate) fn tidy(v: f64) -> f64 {
    if v.abs() < 1e-10 {
        return 0.0;
    }
    let unit = 10f64.powi(9 - v.abs().log10().floor() as i32);
    (v * unit).round() / unit
}

/// Everything that decides what a mesh looks like, apart from materials.
#[derive(Clone)]
pub(crate) struct Key {
    pub shape: Shape3d,
    pub k: f64,
    pub tol: f64,
    pattern: Option<f64>,
    ends: Option<joints::Ends>,
    over: Vec<(Shape3d, Mat4)>,
    gables: Option<Vec<roof::Gable>>,
    fittings: Vec<fittings::Fitting>,
    /// Applied to the finished object: mirroring and uneven scale.
    pub warp: Option<Mat4>,
}

impl Key {
    /// An object by itself.
    pub fn alone(shape: Shape3d, k: f64, tol: f64, warp: Option<Mat4>) -> Key {
        Key { shape, k, tol, pattern: None, ends: None, over: Vec::new(), gables: None, fittings: Vec::new(), warp }
    }

    pub fn hash(&self) -> u64 {
        let mut h = Hash::new();
        h.shape(&self.shape);
        h.fs([self.k, self.tol, self.pattern.unwrap_or(-1.0)]);
        for c in self.ends.iter().flat_map(|e| &e.caps).flatten() {
            h.v2(c.left);
            h.v2(c.right);
        }
        for c in self.ends.iter().flat_map(|e| &e.cuts) {
            h.v2(c.left.0);
            h.fs([c.void.0, c.void.1]);
        }
        for (s, m) in &self.over {
            h.shape(s);
            h.mat(m);
        }
        for g in self.gables.iter().flatten() {
            h.fs([g.side as f64, g.top, g.thickness]);
        }
        for a in self.fittings.iter().flat_map(|f| f.arms.iter().chain(&f.host)) {
            h.v3(a.p);
            h.v3(a.d);
        }
        if let Some(m) = &self.warp {
            h.mat(m);
        }
        h.done()
    }

    pub fn is(&self, o: &Key) -> bool {
        self.k == o.k
            && self.tol == o.tol
            && self.pattern == o.pattern
            && self.warp == o.warp
            && self.ends == o.ends
            && self.gables == o.gables
            && self.fittings == o.fittings
            && self.over == o.over
            && same(&self.shape, &o.shape)
    }
}

/// Equality that does not read two copies of a large mesh when they are the same one.
fn same(a: &Shape3d, b: &Shape3d) -> bool {
    match (a, b) {
        (Shape3d::Mesh { mesh: a }, Shape3d::Mesh { mesh: b }) => Arc::ptr_eq(a, b) || a == b,
        _ => a == b,
    }
}

/// A finished object without materials.
pub(crate) struct Made {
    pub baked: Baked,
    /// Corners of the box around it.
    corners: [Vec3; 8],
    lamps: Vec<BuiltLight>,
    notes: Vec<String>,
}

impl Made {
    fn new(baked: Baked, lamps: Vec<BuiltLight>, notes: Vec<String>) -> Made {
        Made { corners: corners(&baked.mesh.positions), baked, lamps, notes }
    }
}

struct Entry {
    key: Key,
    made: Result<Arc<Made>, String>,
    dress: Dress,
    used: u64,
}

impl Entry {
    fn new(key: Key, made: Res<Made>, now: u64) -> Entry {
        Entry { key, made: made.map(Arc::new), dress: Dress::default(), used: now }
    }
}

/// A mesh with materials: one for every set of material numbers in use.
#[derive(Default)]
struct Dress(Vec<(Vec<u32>, Arc<SceneMesh>, u64)>);

impl Dress {
    fn get(&mut self, baked: &Baked, materials: &[u32], now: u64) -> Arc<SceneMesh> {
        if let Some(m) = self.0.iter_mut().find(|m| m.0 == materials) {
            m.2 = now;
            return m.1.clone();
        }
        let mut mesh = baked.mesh.clone();
        for (p, m) in mesh.parts.iter_mut().zip(materials) {
            p.material = *m;
        }
        let mesh = Arc::new(mesh);
        self.0.push((materials.to_vec(), mesh.clone(), now));
        mesh
    }
}

struct FormEntry {
    shape: Shape3d,
    k: f64,
    tol: f64,
    form: Result<Arc<roof::Form>, String>,
    used: u64,
}

struct FlatEntry {
    entity: Arc<Entity>,
    key: (f64, f64, Option<Mat4>),
    made: Option<Arc<Made>>,
    dress: Dress,
    used: u64,
}

/// Meshes of earlier builds, for [`build_with`].
#[derive(Default)]
pub struct Cache {
    now: u64,
    shapes: HashMap<u64, Vec<Entry>>,
    forms: HashMap<u64, Vec<FormEntry>>,
    /// 2D objects, by address: the entry keeps the object, so the address stays its own.
    flats: HashMap<usize, Vec<FlatEntry>>,
    joinery: opening::Store,
    /// Plain boxes for what is not evaluated yet, by size.
    boxes: HashMap<[u64; 6], Arc<SceneMesh>>,
    numbers: steps::Numbers,
    /// State of the fonts the letters were made with.
    fonts: u64,
    /// Bounds of placed objects, by the address of the object and the bits of its transform. Every
    /// scene of one [`Steps`] asks for the same ones, and until the last nothing is forgotten.
    reach: HashMap<(usize, [[u64; 4]; 4]), Option<(Vec3, Vec3)>>,
}

/// Builds after which an unused mesh is forgotten.
const KEEP: u64 = 4;

impl Cache {
    fn begin(&mut self) {
        self.reach.clear();
        self.now += 1;
        let fonts = bidcad_fonts::ttf::generation();
        if self.fonts != fonts {
            self.fonts = fonts;
            // The same words may have other letters now.
            for v in self.shapes.values_mut() {
                v.retain(|e| {
                    let mut letters = false;
                    e.key.shape.each(&mut |s| letters |= matches!(s, Shape3d::Text { .. }));
                    !letters
                });
            }
        }
    }

    fn sweep(&mut self) {
        self.joinery.sweep();
        self.boxes.clear();
        self.reach.clear();
        let old = self.now.saturating_sub(KEEP);
        self.shapes.retain(|_, v| {
            v.retain_mut(|e| {
                e.dress.0.retain(|d| d.2 > old);
                e.used > old
            });
            !v.is_empty()
        });
        self.forms.retain(|_, v| {
            v.retain(|e| e.used > old);
            !v.is_empty()
        });
        self.flats.retain(|_, v| {
            v.retain_mut(|e| {
                e.dress.0.retain(|d| d.2 > old);
                e.used > old
            });
            !v.is_empty()
        });
    }

    /// Number of different meshes it holds.
    pub fn len(&self) -> usize {
        self.shapes.values().map(Vec::len).sum::<usize>() + self.flats.values().map(Vec::len).sum::<usize>()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn form(&mut self, shape: &Shape3d, k: f64, tol: f64) -> Result<Arc<roof::Form>, String> {
        let mut h = Hash::new();
        h.shape(shape);
        h.fs([k, tol]);
        let list = self.forms.entry(h.done()).or_default();
        if let Some(e) = list.iter_mut().find(|e| e.k == k && e.tol == tol && e.shape == *shape) {
            e.used = self.now;
            return e.form.clone();
        }
        let form = roof::form(shape, k, tol).map(Arc::new);
        list.push(FormEntry { shape: shape.clone(), k, tol, form: form.clone(), used: self.now });
        form
    }

    /// Whether the finished object for a key is here already.
    fn has(&self, key: &Key) -> bool {
        self.shapes.get(&key.hash()).is_some_and(|l| l.iter().any(|e| e.key.is(key)))
    }

    fn boxed(&mut self, size: (Vec3, Vec3)) -> Arc<SceneMesh> {
        let (a, b) = size;
        let key = [a.x, a.y, a.z, b.x, b.y, b.z].map(f64::to_bits);
        self.boxes.entry(key).or_insert_with(|| Arc::new(steps::plain_box(size))).clone()
    }

    fn reach(&mut self, made: &Made, at: &Mat4) -> Option<(Vec3, Vec3)> {
        let key = (std::ptr::from_ref(made).addr(), at.m.map(|r| r.map(f64::to_bits)));
        *self.reach.entry(key).or_insert_with(|| moved_bounds(&made.baked.mesh.positions, at))
    }

    /// The finished object for a key, made now if needed.
    fn made(&mut self, key: Key, around: &Around) -> Option<&mut Entry> {
        let now = self.now;
        let list = self.shapes.entry(key.hash()).or_default();
        let i = match list.iter().position(|e| e.key.is(&key)) {
            Some(i) => i,
            None => {
                let made = make(&key, around, &self.joinery);
                list.push(Entry::new(key, made, now));
                list.len() - 1
            }
        };
        let e = list.get_mut(i)?;
        e.used = now;
        Some(e)
    }

    /// Keeps an object that is not here yet.
    fn keep(&mut self, key: Key, made: Res<Made>) {
        let entry = Entry::new(key, made, self.now);
        self.shapes.entry(entry.key.hash()).or_default().push(entry);
    }

    /// The surface of a 2D object, or `None` when it has none.
    fn flat(&mut self, entity: &Arc<Entity>, k: f64, tol: f64, warp: Option<Mat4>) -> Option<&mut FlatEntry> {
        let now = self.now;
        let list = self.flats.entry(Arc::as_ptr(entity).addr()).or_default();
        let key = (k, tol, warp);
        let i = match list.iter().position(|e| Arc::ptr_eq(&e.entity, entity) && e.key == key) {
            Some(i) => i,
            None => {
                let made = plan_objects::surface(entity, k, tol).and_then(|mut b| {
                    if let Some(m) = &key.2 {
                        b.transform(m).ok()?;
                    }
                    let notes = std::mem::take(&mut b.notes);
                    Some(Arc::new(Made::new(bake(b).ok()?, Vec::new(), notes)))
                });
                list.push(FlatEntry { entity: entity.clone(), key, made, dress: Dress::default(), used: now });
                list.len() - 1
            }
        };
        let e = list.get_mut(i)?;
        e.used = now;
        Some(e)
    }
}

/// The points of an object by itself, without what a mesh to look at needs.
pub(crate) fn points(key: &Key) -> Res<Vec<Vec3>> {
    let mut body = shape::evaluate(&key.shape, &Around::default().eval(key.k, key.tol, None))?;
    if let Some(m) = &key.warp {
        body.transform(m)?;
    }
    Ok(body.solids.into_iter().flat_map(|s| s.points).collect())
}

pub(crate) fn make(key: &Key, around: &Around, joinery: &opening::Store) -> Res<Made> {
    let mut m = Making::new(key, around, joinery)?;
    while m.step()? {}
    Ok(m.finish())
}

/// An object being made: its shape is there, its parts get what a mesh to look at needs.
pub(crate) struct Making {
    baking: Baking,
    /// An imported mesh that needs nothing.
    given: Option<Baked>,
    lamps: Vec<BuiltLight>,
    notes: Vec<String>,
}

impl Making {
    pub fn new(key: &Key, around: &Around, joinery: &opening::Store) -> Res<Making> {
        let whole = around.over.is_empty() && key.warp.is_none();
        let e = shape::Eval { pieces: whole.then_some(joinery), ..around.eval(key.k, key.tol, key.pattern) };
        // A mesh that brings its own normals or texture coordinates keeps them.
        if let Shape3d::Mesh { mesh } = &key.shape
            && let Some(baked) = body::given(mesh, key.k, key.warp.as_ref())
        {
            return Ok(Making { baking: Baking::new(Body::default())?, given: Some(baked?), lamps: Vec::new(), notes: Vec::new() });
        }
        let mut lamps = Vec::new();
        let mut body = match &key.shape {
            Shape3d::Component { id, params } => {
                let mut built = shape::built(id, params, key.k)?;
                lamps = std::mem::take(&mut built.lights);
                shape::assembled(built)?
            }
            s => shape::evaluate(s, &e)?,
        };
        for o in &around.over {
            let mut tool = o.form.above()?;
            tool.transform(&o.place).map_err(body::text)?;
            shape::cut(&mut body, &[tool])?;
        }
        if let Some(m) = &key.warp {
            body.transform(m)?;
        }
        let notes = std::mem::take(&mut body.notes);
        Ok(Making { baking: Baking::new(body)?, given: None, lamps, notes })
    }

    /// The next part. False when there was none.
    pub fn step(&mut self) -> Res<bool> {
        crate::alive::alive();
        self.baking.step()
    }

    pub fn finish(self) -> Made {
        Made::new(self.given.unwrap_or_else(|| self.baking.finish()), self.lamps, self.notes)
    }
}

/// Corners of the box around the points of a mesh. Not finite when there are none.
pub(crate) fn corners(points: &[[f32; 3]]) -> [Vec3; 8] {
    let none = Vec3::new(f64::NAN, f64::NAN, f64::NAN);
    let (a, b) = moved_bounds(points, &Mat4::IDENTITY).unwrap_or((none, none));
    let v = Vec3::new;
    [a, v(b.x, a.y, a.z), v(a.x, b.y, a.z), v(b.x, b.y, a.z), v(a.x, a.y, b.z), v(b.x, a.y, b.z), v(a.x, b.y, b.z), b]
}

/// Bounds of points moved by a transform.
fn moved_bounds(points: &[[f32; 3]], m: &Mat4) -> Option<(Vec3, Vec3)> {
    let at = |[x, y, z]: [f32; 3]| m.apply(Vec3::new(f64::from(x), f64::from(y), f64::from(z)));
    points.iter().map(|p| at(*p)).map(|p| (p, p)).reduce(body::join)
}

/// Named materials of a model's parts, without empty names.
fn overrides(m: &Model3d) -> BTreeMap<&str, &str> {
    m.parts.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.as_str(), v.as_str())).collect()
}
