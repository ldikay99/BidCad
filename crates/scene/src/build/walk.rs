//! Goes through the drawing: objects, block references, layers, colours and materials.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use bidcad_color::{Color, Rgb};
use bidcad_doc::{Category3d, Drawing, Entity, EntityKind, EntityStore, Handle, Insert, MAX_BLOCK_DEPTH, Material3d, Model3d, Shape3d, XrefStatus};
use bidcad_geom::{Mat4, Vec2, Vec3};

use super::body::{Baked, Finish};
use super::context::{Around, Context, study};
use super::steps::{self, Later};
use super::{BuildOptions, Cache, Key, Made, even_scale, ink, mat, metres_per_unit, overrides, shape, tidy};
use crate::{MeshPart, Node, Scene, SceneCamera, SceneLight, SceneMesh, SceneTour, library, moving, picture};

/// Most objects of a scene, copies in block references included.
const MAX_NODES: usize = 500_000;
/// Most copies of blocks that are looked into, also when they show nothing.
const MAX_COPIES: usize = 1_000_000;
/// Most problems reported.
const MAX_PROBLEMS: usize = 1000;
/// Colour of objects drawn in the colour that is black on paper and white on a screen.
const WHITE: [f32; 3] = [0.82, 0.82, 0.8];

struct Walk<'a> {
    d: &'a Drawing,
    options: &'a BuildOptions,
    tol: f64,
    cache: &'a mut Cache,
    out: Scene,
    /// Numbers of the meshes in the scene, by address.
    meshes: HashMap<usize, u32>,
    materials: BTreeMap<String, u32>,
    /// Those whose picture takes the size of what it is on: each size is a material of its own.
    fitted: BTreeMap<String, Material3d>,
    colors: BTreeMap<[u8; 3], u32>,
    contexts: BTreeMap<(String, u64), Arc<Context>>,
    said: BTreeSet<(Handle, String)>,
    copies: usize,
    /// The plans that buildings were made from, when they were asked for.
    plans: Option<Vec<ink::Plan>>,
    /// Objects the cache does not have are not evaluated now but listed here.
    later: Option<Later<'a>>,
}

/// The place of a container in the drawing.
#[derive(Clone)]
struct Place {
    /// Container to world, drawing units.
    at: Mat4,
    /// The outermost block reference.
    handle: Option<Handle>,
    /// Layer and colour of the block reference, for its contents on layer 0 and BYBLOCK.
    layer: Option<String>,
    color: Color,
    depth: usize,
}

/// With `later`, only what the cache has is in the scene; it comes back with what was missing.
pub(super) fn scene<'a>(d: &'a Drawing, options: &'a BuildOptions, cache: &'a mut Cache, later: Option<Later<'a>>) -> (Scene, Option<Later<'a>>) {
    let mut w = Walk {
        d,
        options,
        tol: options.tolerance(),
        cache,
        out: Scene { settings: d.scene3d.clone(), ..Scene::default() },
        meshes: HashMap::new(),
        materials: BTreeMap::new(),
        fitted: BTreeMap::new(),
        colors: BTreeMap::new(),
        contexts: BTreeMap::new(),
        said: BTreeSet::new(),
        copies: 0,
        plans: None,
        later,
    };
    let top = Place { at: Mat4::IDENTITY, handle: None, layer: None, color: Color::Index(7), depth: 0 };
    let context = w.context("", &d.model, &top.at);
    w.container(&d.model, &top, &context);
    w.ground();
    (w.out, w.later)
}

/// The transform of a block reference: contents to container, drawing units.
pub(crate) fn insert_matrix(i: &Insert, base: Vec3, col: u32, row: u32) -> Mat4 {
    let off = Vec2::new(i.col_spacing * f64::from(col), i.row_spacing * f64::from(row)).rotate(i.rotation);
    // A block drawn with height scale 0 in an old file is not flat on purpose.
    let sz = if i.scale.z == 0.0 { 1.0 } else { i.scale.z };
    mat::translate(i.insert + off.to3(0.0))
        .mul(&mat::turn_z(i.rotation, Vec3::ZERO))
        .mul(&mat::scale(Vec3::new(i.scale.x, i.scale.y, sz)))
        .mul(&mat::translate(-base))
}

impl Walk<'_> {
    fn problem(&mut self, h: Handle, text: String) {
        if self.out.problems.len() < MAX_PROBLEMS && self.said.insert((h, text.clone())) {
            self.out.problems.push((h, text));
        }
    }

    /// The material of the ground around the objects is one of the scene, so that a view asks for its
    /// pattern as for any other.
    fn ground(&mut self) {
        let name = self.d.scene3d.ground_material.trim();
        if self.d.scene3d.ground && !self.out.nodes.is_empty() && library::material(self.d, name).is_some() {
            self.material(Handle(0), "", name, Rgb(128, 128, 128), None);
        }
    }

    fn context(&mut self, name: &str, store: &EntityStore, at: &Mat4) -> Arc<Context> {
        let k = metres_per_unit(self.d) * even_scale(at).unwrap_or(1.0);
        let key = (name.to_ascii_lowercase(), k.to_bits());
        if let Some(c) = self.contexts.get(&key) {
            return c.clone();
        }
        let c = Arc::new(study(self.d, store, k, self.tol, self.cache));
        self.contexts.insert(key, c.clone());
        c
    }

    fn container(&mut self, store: &EntityStore, place: &Place, context: &Context) {
        for e in store.iter() {
            if self.out.nodes.len() >= MAX_NODES || self.copies >= MAX_COPIES {
                self.problem(place.handle.unwrap_or(e.handle), "The drawing has too many objects; the rest is left out.".into());
                return;
            }
            if place.depth == 0 && self.options.only.as_ref().is_some_and(|o| !o.contains(&e.handle)) {
                continue;
            }
            self.entity(e, place, context);
        }
    }

    fn entity(&mut self, e: &Arc<Entity>, place: &Place, context: &Context) {
        let d = self.d;
        // Layer 0 inside a block is the layer of the block reference.
        let layer = match &place.layer {
            Some(l) if e.common.layer == "0" => l.as_str(),
            _ => e.common.layer.as_str(),
        };
        let row = d.layer(layer);
        if !e.common.visible || d.is_hidden_object(e.handle) || row.is_some_and(|l| l.frozen) {
            return;
        }
        let shown = row.is_none_or(|l| l.visible());
        let layer_color = row.map_or(Color::Index(7), |l| l.color);
        match &e.kind {
            EntityKind::Insert(i) => {
                // A block reference on a layer that is off still shows its contents on others.
                let color = match e.common.color {
                    Color::ByLayer => layer_color,
                    Color::ByBlock => place.color,
                    c => c,
                };
                self.insert(e, i, place, layer.to_owned(), color);
            }
            EntityKind::Model3d(m) if shown => {
                let rgb = e.common.color.resolve(layer_color, place.color);
                self.model(e.handle, m, place, layer, rgb, context.get(&e.handle));
            }
            _ if shown && self.options.plan_objects && !self.is_ink(e, place, layer) => {
                let rgb = e.common.color.resolve(layer_color, place.color);
                self.plan_object(e, place, layer, rgb);
            }
            _ => {}
        }
    }

    /// Whether a filled area is only the ink of a plan that a building was made from.
    fn is_ink(&mut self, e: &Entity, place: &Place, layer: &str) -> bool {
        let d = self.d;
        d.scene3d.from_plan.is_some()
            && ink::is_flat(e, &place.at)
            && ink::on_a_plan(self.plans.get_or_insert_with(|| ink::plans(d)), d, e, layer, &place.at, place.depth)
    }

    fn insert(&mut self, e: &Entity, i: &Insert, place: &Place, layer: String, color: Color) {
        let d = self.d;
        let Some(block) = d.block(&i.block) else { return };
        let missing = block.xref_path.is_some() && !matches!(block.xref_status, XrefStatus::Loaded);
        if missing || block.entities.is_empty() {
            return;
        }
        let handle = place.handle.unwrap_or(e.handle);
        if place.depth >= MAX_BLOCK_DEPTH {
            self.problem(handle, format!("Block \"{}\" is nested too deeply or contains itself.", i.block));
            return;
        }
        let mut context = None;
        for row in 0..i.rows.clamp(1, 10_000) {
            for col in 0..i.cols.clamp(1, 10_000) {
                self.copies += 1;
                if self.copies > MAX_COPIES || self.out.nodes.len() >= MAX_NODES {
                    self.problem(handle, "The drawing has too many objects; the rest is left out.".into());
                    return;
                }
                let at = place.at.mul(&insert_matrix(i, block.base, col, row));
                if !mat::is_usable(&at) {
                    self.problem(handle, format!("The reference to block \"{}\" has a scale of zero or a position that is not a number.", i.block));
                    return;
                }
                let c = context.get_or_insert_with(|| self.context(&i.block, &block.entities, &at)).clone();
                let place = Place { at, handle: Some(handle), layer: Some(layer.clone()), color, depth: place.depth + 1 };
                self.container(&block.entities, &place, &c);
            }
        }
    }

    fn model(&mut self, own: Handle, m: &Model3d, place: &Place, layer: &str, rgb: Rgb, around: Option<&Around>) {
        let handle = place.handle.unwrap_or(own);
        let left;
        let m = match self.options.by_hand.get(&own).filter(|_| place.depth == 0) {
            Some(h) => {
                left = moving::by_hand(m, metres_per_unit(self.d), h);
                &left
            }
            None => m,
        };
        let name = if m.name.is_empty() { m.shape.type_name().to_owned() } else { m.name.clone() };
        let full = place.at.mul(&m.placement);
        let unit = metres_per_unit(self.d);
        let Some(p) = split(&full, unit) else {
            self.problem(handle, format!("{name}: its placement flattens it or is not made of finite numbers."));
            return;
        };
        match &m.shape {
            Shape3d::Light { kind, power, color, size, angle, blend } => {
                if !(power.is_finite()
                    && *power >= 0.0
                    && color.iter().all(|c| c.is_finite())
                    && size.is_finite()
                    && angle.is_finite()
                    && blend.is_finite())
                {
                    self.problem(handle, format!("{name}: a light needs finite numbers and a power that is not negative."));
                    return;
                }
                let size = *size * p.k;
                self.out.lights.push(SceneLight {
                    name,
                    handle,
                    kind: *kind,
                    transform: aim(&full, unit),
                    power: *power,
                    color: color.map(|c| c.max(0.0)),
                    size: [size.x.abs(), size.y.abs()],
                    angle: angle.clamp(0.0, std::f64::consts::PI),
                    blend: blend.clamp(0.0, 1.0),
                });
                return;
            }
            Shape3d::Camera { fov, ortho, exposure } => {
                if !(fov.is_finite() && ortho.is_finite() && exposure.is_finite()) {
                    self.problem(handle, format!("{name}: a camera needs finite numbers."));
                    return;
                }
                self.out.cameras.push(SceneCamera {
                    name,
                    handle,
                    transform: aim(&full, unit),
                    fov: fov.clamp(0.01, 3.1),
                    ortho: (ortho * p.k).max(0.0),
                    exposure: exposure.max(0.0),
                    focus: 0.0,
                    opening: 0.0,
                });
                return;
            }
            Shape3d::Tour { stops, closed, tracks, .. } => {
                let stops = crate::tour::placed(stops, &full, unit);
                if stops.len() > bidcad_doc::MAX_TOUR_STOPS || !stops.iter().all(crate::tour::usable) {
                    self.problem(handle, format!("{name}: a tour needs stops made of finite numbers."));
                    return;
                }
                self.out.tours.push(SceneTour { name, handle, stops, closed: *closed, tracks: tracks.clone() });
                return;
            }
            _ => {}
        }
        let nothing = Around::default();
        let around = around.unwrap_or(&nothing);
        let pattern = m.info.get("patternAngle").and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).map(f64::to_radians);
        // One that is only larger, smaller or mirrored is the same object standing differently.
        let like = if p.warp.is_none() { shape::alike(&m.shape, p.k) } else { None };
        let (shape, world) = like.map_or_else(|| (m.shape.clone(), p.world), |(s, by)| (s, p.world.mul(&by)));
        let key = Key {
            shape,
            k: p.k,
            tol: self.tol,
            pattern,
            // Joints are worked out for walls that stand upright and keep their shape.
            ends: around.ends.clone().filter(|_| p.even),
            over: if p.even { around.over.iter().map(|o| (o.shape.clone(), o.place)).collect() } else { Vec::new() },
            gables: around.gables.clone().filter(|_| p.even),
            fittings: if p.even { around.fittings.clone() } else { Vec::new() },
            warp: p.warp,
        };
        let alone;
        let context = if p.even {
            around
        } else {
            alone = Around::default();
            &alone
        };
        if self.later.is_some() && !self.cache.has(&key) {
            return self.wait(key, context, m, Node { name, handle, layer: layer.to_owned(), category: m.category, mesh: 0, transform: world });
        }
        let made = match self.cache.made(key.clone(), context).map(|e| e.made.clone()) {
            Some(Ok(m)) => m,
            Some(Err(e)) => return self.problem(handle, format!("{name}: {e}")),
            None => return,
        };
        for n in &made.notes {
            self.problem(handle, format!("{name}: {n}"));
        }
        let materials = self.finishes(handle, &name, m, &made.baked, rgb, &around.gable_material);
        for l in &made.lamps {
            let at = world.mul(&p.warp.unwrap_or(Mat4::IDENTITY)).mul(&l.transform);
            self.out.lights.push(SceneLight {
                name: name.clone(),
                handle,
                kind: l.kind,
                transform: aim(&at, 1.0),
                power: l.power,
                color: l.color,
                size: l.size,
                angle: l.angle,
                blend: l.blend,
            });
        }
        if made.baked.mesh.indices.is_empty() {
            return;
        }
        let now = self.cache.now;
        let Some(mesh) = self.cache.made(key, context).map(|e| e.dress.get(&made.baked, &materials, now)) else { return };
        self.node(Node { name, handle, layer: layer.to_owned(), category: m.category, mesh: 0, transform: world }, mesh, &made);
    }

    /// An object that is not evaluated yet, `n` with its place: a box may stand for it.
    fn wait(&mut self, key: Key, around: &Around, m: &Model3d, n: Node) {
        let size = steps::size(&key.shape, key.k).filter(|_| key.warp.is_none());
        let about = size.and_then(|s| steps::about(s, &n.transform));
        if let (Some(size), Some((bounds, _))) = (size, about) {
            // The camera, the ground and the sun do not move when the object comes.
            steps::grow(&mut self.out.bounds, bounds);
            if steps::boxy(m) {
                let mesh = self.cache.boxed(size);
                self.place(n, mesh);
            }
        }
        if let Some(l) = &mut self.later {
            l.add(key, around, m, about.map(|a| a.1));
        }
    }

    fn node(&mut self, mut n: Node, mesh: Arc<SceneMesh>, made: &Made) {
        n.transform = n.transform.mul(&mat::translate(made.baked.origin));
        // Only what stands out of the scene so far changes its bounds: the box around the object
        // tells without a look at every point.
        let within = self.out.bounds.is_some_and(|(lo, hi)| {
            made.corners
                .iter()
                .map(|p| n.transform.apply(*p))
                .all(|p| p.x >= lo.x && p.y >= lo.y && p.z >= lo.z && p.x <= hi.x && p.y <= hi.y && p.z <= hi.z)
        });
        if !within && let Some(b) = self.cache.reach(made, &n.transform) {
            steps::grow(&mut self.out.bounds, b);
        }
        self.place(n, mesh);
    }

    fn place(&mut self, mut n: Node, mesh: Arc<SceneMesh>) {
        let list = &mut self.out.meshes;
        n.mesh = *self.meshes.entry(Arc::as_ptr(&mesh).addr()).or_insert_with(|| {
            list.push(mesh);
            list.len() as u32 - 1
        });
        self.out.nodes.push(n);
    }

    fn plan_object(&mut self, e: &Arc<Entity>, place: &Place, layer: &str, rgb: Rgb) {
        let unit = metres_per_unit(self.d);
        let Some(p) = split(&place.at, unit) else { return };
        let (tol, now) = (self.tol, self.cache.now);
        let Some(made) = self.cache.flat(e, p.k, tol, p.warp).and_then(|f| f.made.clone()) else { return };
        if made.baked.mesh.indices.is_empty() {
            return;
        }
        let material = self.color(rgb);
        let materials = vec![material; made.baked.finish.len()];
        let Some(mesh) = self.cache.flat(e, p.k, tol, p.warp).map(|f| f.dress.get(&made.baked, &materials, now)) else { return };
        let handle = place.handle.unwrap_or(e.handle);
        let node =
            Node { name: e.kind.type_name().to_owned(), handle, layer: layer.to_owned(), category: Category3d::Generic, mesh: 0, transform: p.world };
        self.node(node, mesh, &made);
    }

    /// Material numbers of the parts of an object.
    fn finishes(&mut self, h: Handle, name: &str, m: &Model3d, baked: &Baked, rgb: Rgb, gable: &str) -> Vec<u32> {
        let own = overrides(m);
        let component = matches!(m.shape, Shape3d::Component { .. });
        let mut out = Vec::with_capacity(baked.finish.len());
        for (i, (f, p)) in baked.finish.iter().zip(&baked.mesh.parts).enumerate() {
            let whole = m.material.as_str();
            let wanted = match (own.get(p.name.as_str()), f) {
                (Some(n), _) => n,
                (None, Finish::Named(n)) => {
                    if component && i == baked.main && !whole.is_empty() {
                        whole
                    } else if p.name == "gable" && !gable.is_empty() {
                        gable
                    } else {
                        n
                    }
                }
                (None, Finish::Or(n)) if whole.is_empty() => n,
                (None, _) => whole,
            };
            out.push(self.material(h, name, wanted, rgb, Some((&baked.mesh, p))));
        }
        out
    }

    /// The number of a material as the part `on` shows it: a picture without a size fills the part.
    fn material(&mut self, h: Handle, object: &str, name: &str, rgb: Rgb, on: Option<(&SceneMesh, &MeshPart)>) -> u32 {
        if name.is_empty() {
            return self.color(rgb);
        }
        if let Some(i) = self.materials.get(name) {
            return *i;
        }
        if !self.fitted.contains_key(name) {
            let Some(mut m) = library::material(self.d, name) else {
                self.problem(h, format!("{object}: there is no material named \"{name}\"; the object's colour is used."));
                return self.color(rgb);
            };
            if let Some(e) = picture::show(self.d, &mut m) {
                self.problem(h, format!("{object}: {e}"));
            }
            if !picture::fits(&m) {
                return self.named(name.to_owned(), m);
            }
            self.fitted.insert(name.to_owned(), m);
        }
        let space = on.and_then(|(mesh, part)| picture::extent(mesh, part));
        // To the millimetre: the same surface elsewhere has the same material.
        let size = space.map(|(lo, hi)| [lo[0], lo[1], hi[0], hi[1]].map(|v| (v * 1000.0).round() as i64));
        let key = format!("{name}\u{0}{size:?}");
        if let Some(i) = self.materials.get(&key) {
            return *i;
        }
        let Some(mut m) = self.fitted.get(name).cloned() else { return self.color(rgb) };
        if let Some((lo, hi)) = space {
            picture::fit(&mut m, lo, hi);
        }
        self.named(key, m)
    }

    fn named(&mut self, key: String, m: Material3d) -> u32 {
        let number = self.later.is_some().then(|| self.cache.numbers.name(&key));
        let i = self.add(m, number);
        self.materials.insert(key, i);
        i
    }

    /// `number`: the place it has had in the scenes before.
    fn add(&mut self, m: Material3d, number: Option<u32>) -> u32 {
        let list = &mut self.out.materials;
        let i = number.unwrap_or(list.len() as u32);
        if list.len() <= i as usize {
            list.resize(i as usize + 1, Material3d { name: String::new(), ..Material3d::default() });
        }
        if let Some(place) = list.get_mut(i as usize) {
            *place = m;
        }
        i
    }

    /// A plain material of an object's drawing colour.
    fn color(&mut self, c: Rgb) -> u32 {
        let key = [c.0, c.1, c.2];
        if let Some(i) = self.colors.get(&key) {
            return *i;
        }
        let color = if key == [255; 3] { WHITE } else { key.map(|v| f32::from(v) / 255.0 * 0.9) };
        let number = self.later.is_some().then(|| self.cache.numbers.color(key));
        let i = self.add(Material3d { name: format!("Colour {}", c.hex()), color, ..Material3d::default() }, number);
        self.colors.insert(key, i);
        i
    }
}

/// A full transform taken apart: how the object is evaluated, and where it stands.
pub(crate) struct Parted {
    /// Metres per unit of the definition.
    pub k: f64,
    /// Mirroring or uneven scale, applied to the finished object.
    pub warp: Option<Mat4>,
    /// Rigid, metres.
    pub world: Mat4,
    even: bool,
}

/// `unit`: metres per drawing unit. `None` when the object would be flat or out of range.
pub(crate) fn split(full: &Mat4, unit: f64) -> Option<Parted> {
    let s = even_scale(full)?;
    let [x, y, z] = mat::columns(full);
    let mirrored = mat::det(full) < 0.0;
    let o = mat::origin(full) * unit;
    let eps = s * 1e-6;
    let square = x.dot(y).abs() < eps * s && y.dot(z).abs() < eps * s && z.dot(x).abs() < eps * s;
    let even = square && [x, y, z].iter().all(|v| (v.len() - s).abs() < eps);
    // The turning part: z stays exact, so upright things stay upright.
    let c = mat::unit(z);
    let a = mat::unit(x - c * c.dot(x));
    let b = c.cross(a);
    if even {
        let k = unit * s;
        return Some(if mirrored {
            let flip = mat::scale(Vec3::new(1.0, -1.0, 1.0));
            Parted { k, warp: Some(flip), world: mat::basis(a, b, c, o), even }
        } else {
            Parted { k, warp: None, world: mat::basis(a, b, c, o), even }
        });
    }
    // What remains after turning back, without the noise of the turn.
    let left = |v: Vec3| Vec3::new(tidy(a.dot(v)), tidy(b.dot(v)), tidy(c.dot(v)));
    let warp = mat::basis(left(x), left(y), left(z), Vec3::ZERO);
    let world = mat::basis(a, b, c, o);
    mat::is_usable(&warp).then_some(Parted { k: unit, warp: Some(warp), world, even })
}

/// Rigid transform of something that shines or looks along local -Z with +Y up.
pub(crate) fn aim(full: &Mat4, unit: f64) -> Mat4 {
    let [x, y, z] = mat::columns(full);
    let c = mat::unit(z);
    let up = mat::unit(y - c * c.dot(y));
    let (a, b) = if up == Vec3::ZERO {
        let a = mat::unit(x - c * c.dot(x));
        (a, c.cross(a))
    } else {
        (up.cross(c), up)
    };
    mat::basis(a, b, c, mat::origin(full) * unit)
}
