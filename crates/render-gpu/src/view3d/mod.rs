//! The interactive 3D view (ADR-0007): a [`Scene`] drawn in the canvas of the 2D renderer.
//!
//! The host keeps one [`View3d`] per 3D view and gives it the scene, the style and the input:
//!
//! ```text
//! let mut view = View3d::new();
//! view.set_theme(&theme);
//! view.resize(canvas);                       // CSS size and pixel ratio, as the 2D scene
//! view.set_scene(scene);                     // Arc<bidcad_scene::Scene>; the first one is fitted
//! if let Some(hit) = view.pick(cursor) { view.camera_mut().orbit(dx, dy, Some(hit.point)) }
//! if view.needs_redraw() { let stats = view.draw(&mut gpu, None, now_ms)?; }
//! ```
//!
//! - Pixels are CSS pixels from the canvas's top left; angles radians; lengths metres, +Z up.
//! - Vertex data is uploaded once per shape ([`SceneMesh::form`]) and kept while a scene still uses
//!   it, so moving an object writes only its transform. Large scenes arrive over several frames
//!   ([`View3d::needs_redraw`] stays true meanwhile).
//! - What an object is like (place, colour, marks) and what its parts are made of is looked up in
//!   tables ([`table`]). In a large scene a shape in many colours is so drawn at once.
//! - After a device loss the host reconnects as it does for the 2D view; the next
//!   [`View3d::draw`] notices the new device and uploads everything again. Pattern textures
//!   are then listed by [`View3d::missing_textures`] once more.
//! - Without a GPU, `View3d::draw_2d` (wasm32) paints flat faces back to front with the 2D canvas.

mod camera;
mod carry;
mod cinema;
mod detail;
mod gpu;
mod light;
mod lists;
mod living;
mod moment;
mod moving;
mod near;
#[cfg(not(target_arch = "wasm32"))]
mod offscreen;
mod order;
mod over;
mod pages;
mod pick;
mod table;

use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use bidcad_engine::doc::{Category3d, Handle, Material3d, Pattern3d};
use bidcad_engine::geom::Vec3;
use bidcad_scene::{Form, MeshPart, Node, Scene, SceneMesh};

pub use camera::{Basis, Camera3d, EYE_HEIGHT, Pose3d, Ray, StandardView, WALK_SPEED, WalkInput, corners};
pub(crate) use cinema::deep;
pub use cinema::{Film3d, Lens3d, MOST_SHOTS, Place3d};
pub use gpu::SHADER as SHADER_3D;
pub(crate) use gpu::Target;
pub use lists::FlatFace;
#[cfg(not(target_arch = "wasm32"))]
pub use offscreen::{Device3d, Offscreen};
pub(crate) use over::DASH;
pub use over::{MAX_OVER_LINES, Over3d};
pub use pick::{Bvh, Hit, Placement, Snap3d, SnapKind, SnapModes};

use crate::RenderError;
use crate::gpu::{Gpu, Part, Presented};
use crate::marks::Marks;
use crate::theme::{Rgba, Theme};
use crate::view::Canvas;

/// How the model is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style3d {
    /// Materials, sun, sky, shadows.
    #[default]
    Shaded,
    ShadedEdges,
    /// Layer colours with edges, no lights.
    Flat,
    /// Everything in white plaster, lit.
    White,
    /// White faces, black edges.
    HiddenLine,
    /// Lines only, those behind something faint.
    Wireframe,
    /// Lines only, without those behind something.
    VisibleLines,
    XRay,
}

impl Style3d {
    pub const ALL: [Style3d; 8] = [
        Style3d::Shaded,
        Style3d::ShadedEdges,
        Style3d::Flat,
        Style3d::White,
        Style3d::HiddenLine,
        Style3d::Wireframe,
        Style3d::VisibleLines,
        Style3d::XRay,
    ];

    /// The number the shader knows it by.
    fn code(self) -> f32 {
        match self {
            Style3d::Shaded => 0.0,
            Style3d::ShadedEdges => 1.0,
            Style3d::White => 2.0,
            Style3d::HiddenLine => 3.0,
            Style3d::Flat => 4.0,
            Style3d::XRay => 5.0,
            Style3d::Wireframe | Style3d::VisibleLines => 6.0,
        }
    }
    /// Sun, sky, shadows and contact darkening apply.
    pub fn lit(self) -> bool {
        matches!(self, Style3d::Shaded | Style3d::ShadedEdges | Style3d::White)
    }
    /// Under the sky of the scene, down to the horizon: a preview of its picture.
    pub fn real(self) -> bool {
        matches!(self, Style3d::Shaded | Style3d::ShadedEdges)
    }
    pub fn edges(self) -> bool {
        self != Style3d::Shaded && self != Style3d::White
    }
    /// No faces: they only hide the lines behind them.
    pub fn bare(self) -> bool {
        matches!(self, Style3d::Wireframe | Style3d::VisibleLines)
    }
    /// Hidden parts of the model show.
    pub fn sees_through(self) -> bool {
        matches!(self, Style3d::Wireframe | Style3d::XRay)
    }
}

/// What the view shows besides the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options3d {
    /// CSS pixels.
    pub edge_width: f32,
    pub shadows: bool,
    /// Darkens corners and contacts.
    pub contact_shading: bool,
    /// The ground surface (lit styles), if the scene has one.
    pub ground: bool,
    /// Grid and axes on the ground level.
    pub grid: bool,
    /// Stops added to the scene's exposure.
    pub exposure: f32,
    /// Layers and movement of materials that have them; else they are plain ones.
    pub living: bool,
}

impl Default for Options3d {
    fn default() -> Self {
        Options3d { edge_width: 1.2, shadows: true, contact_shading: true, ground: true, grid: true, exposure: 0.0, living: true }
    }
}

/// Colours of the view, derived from the theme (sRGB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look3d {
    pub top: Rgba,
    pub bottom: Rgba,
    /// Grid and wireframe lines.
    pub ink: Rgba,
    /// Cut faces of a section.
    pub cut: Rgba,
    pub selection: Rgba,
    pub hover: Rgba,
}

impl Look3d {
    pub fn of(t: &Theme) -> Look3d {
        let mix = |c: Rgba, to: u8, k: f32| {
            let m = |v: u8| (f32::from(v) + (f32::from(to) - f32::from(v)) * k).round() as u8;
            Rgba::rgb(m(c.0), m(c.1), m(c.2))
        };
        let b = t.background;
        let (top, bottom, ink) = if t.light_background() {
            (Rgba::rgb(0xb4, 0xcb, 0xe2), mix(b, 255, 0.4), Rgba::rgb(0x24, 0x2b, 0x35))
        } else {
            (mix(b, 0, 0.12), mix(b, 0xff, 0.24), Rgba::rgb(0xdd, 0xe4, 0xee))
        };
        Look3d { top, bottom, ink, cut: Rgba::rgb(0x3c, 0x46, 0x55), selection: t.selection, hover: t.hover }
    }
}

/// Baked images of a material's pattern, all of the same size. They repeat every `size` metres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Textures3d {
    pub width: u32,
    pub height: u32,
    /// sRGB, four bytes per pixel.
    pub color: Vec<u8>,
    /// One byte per pixel, 255 rough. Empty: the material's roughness.
    pub roughness: Vec<u8>,
    /// Tangent-space normals (x right, y up in the texture), four bytes per pixel. Empty: flat.
    pub normal: Vec<u8>,
    /// Metres covered by the image.
    pub size: [f32; 2],
}

/// What [`View3d::draw`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats3d {
    pub presented: Presented,
    pub draws: u32,
    pub triangles: u64,
    /// Objects in view.
    pub nodes: u32,
    /// Meshes uploaded in this frame, and still waiting for the next ones.
    pub uploaded: u32,
    pub waiting: u32,
    pub upload_bytes: u64,
    /// Meshes too large for the device's buffers (not drawn).
    pub too_large: u32,
    /// The sun shadows were drawn again.
    pub shadows: bool,
}

impl Default for Stats3d {
    fn default() -> Self {
        Stats3d {
            presented: Presented::Skipped,
            draws: 0,
            triangles: 0,
            nodes: 0,
            uploaded: 0,
            waiting: 0,
            upload_bytes: 0,
            too_large: 0,
            shadows: false,
        }
    }
}

/// A shape of the scene as it is drawn. In a large scene one stands for all the colours of the shape that the table
/// of materials gives it.
struct MeshRec {
    data: Arc<SceneMesh>,
    /// Tells shapes apart; no other one gets it later.
    form: u64,
    bounds: Option<(Vec3, Vec3)>,
    bvh: Rc<OnceCell<Bvh>>,
    /// How each part is drawn.
    look: Vec<Look>,
    /// Its nodes: a run of [`View3d::nodes`].
    first: u32,
    count: u32,
    /// Small, there once and plain in a large scene: drawn with others of its kind at once.
    lone: bool,
    /// Index ranges with their material: opaque ones and the ones drawn with blending.
    solid: detail::Ranges,
    clear: detail::Ranges,
    /// Simpler copies, once something small shows it in a large scene, and the ranges of each.
    details: Option<Rc<detail::Details>>,
    copies: Vec<(detail::Ranges, detail::Ranges)>,
    /// Its simpler copies, if any are made, for all that have its shape.
    made: Rc<OnceCell<Rc<detail::Details>>>,
    /// Which of them (bits; the lowest: the mesh itself) nodes ask for, and which the card has.
    wanted: u8,
    ready: Cell<u8>,
    /// Which of them the shadow map and the map of roofs show.
    thrown: u8,
}

impl MeshRec {
    /// The mesh itself (0) or one of its copies, with the index ranges of its parts.
    fn copy(&self, number: u8) -> (&Arc<SceneMesh>, &detail::Ranges, &detail::Ranges) {
        let at = usize::from(number).checked_sub(1);
        match self.details.as_ref().and_then(|d| Some((d.step(number)?, self.copies.get(at?)?))) {
            Some((mesh, (solid, clear))) => (mesh, solid, clear),
            None => (&self.data, &self.solid, &self.clear),
        }
    }

    fn triangles(&self, number: u8) -> u32 {
        (self.copy(number).0.indices.len() / 3) as u32
    }

    /// Under what a copy is known on the card.
    fn key(&self, number: u8) -> u64 {
        const _: () = assert!(detail::LEVELS <= 8);
        self.form << 3 | u64::from(number)
    }

    /// The copy to draw for a level of detail: until the card has it, the nearest that it has.
    fn shown(&self, level: u8) -> u8 {
        let Some(d) = &self.details else { return 0 };
        let (want, ready) = (d.of(level), self.ready.get());
        let has = |n: &u8| ready >> n & 1 == 1;
        (want..=d.steps().len() as u8).find(has).or_else(|| (0..want).rev().find(has)).unwrap_or(want)
    }

    /// What the card needs of it: what it has stays.
    fn needed(&self) -> impl Iterator<Item = (u64, &Arc<SceneMesh>)> {
        let bits = self.wanted | self.ready.get();
        (0..detail::LEVELS as u8).filter(move |n| bits >> n & 1 == 1).map(|n| (self.key(n), self.copy(n).0))
    }

    /// Tells its opaque parts from the ones to blend, in the copies too.
    fn sort_parts(&mut self) {
        (self.solid, self.clear) = split_parts(&self.data, &self.look);
        let steps = self.details.iter().flat_map(|d| d.steps());
        self.copies = steps.map(|s| split_parts(s, &self.look)).collect();
    }
}

/// Stands for a material that is looked up for each object.
const TABLED: u32 = u32::MAX - 1;

/// How a part is drawn: with which material ([`TABLED`]: the object says it), and whether nothing shows through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Look {
    material: u32,
    opaque: bool,
}

/// The triangles of the opaque parts and of the others. A part without a `look` is opaque and has its own material.
fn split_parts(m: &SceneMesh, look: &[Look]) -> (detail::Ranges, detail::Ranges) {
    let (mut solid, mut clear): (detail::Ranges, _) = (Vec::new(), Vec::new());
    let total = u32::try_from(m.indices.len()).unwrap_or(u32::MAX);
    for (i, p) in m.parts.iter().enumerate() {
        let start = p.start.min(total);
        let count = p.count.min(total - start) / 3 * 3;
        if count == 0 {
            continue;
        }
        let Look { material, opaque } = look.get(i).copied().unwrap_or(Look { material: p.material, opaque: true });
        match solid.last_mut() {
            Some(l) if material == TABLED && l.2 == TABLED && l.0 + l.1 == start => l.1 += count,
            _ => if opaque { &mut solid } else { &mut clear }.push((start, count, material)),
        }
    }
    if m.parts.is_empty() && total >= 3 {
        solid.push((0, total / 3 * 3, u32::MAX));
    }
    (solid, clear)
}

/// A node of the scene ready to draw; nodes are sorted by mesh.
struct NodeRec {
    mesh: u32,
    /// Index in the scene's nodes.
    source: u32,
    handle: Handle,
    place: Placement,
    center: Vec3,
    radius: f64,
    visible: bool,
    /// 1 selected, 2 hovered, 4 mirrored.
    flags: u32,
    /// How many objects it is laid over: [`order`].
    rank: u8,
    color: [u8; 3],
    /// Where its materials begin in [`View3d::dresses`].
    dress: u32,
    /// Nothing is built onto it: a simpler copy may stand for it.
    free: bool,
    /// Level of detail in the picture and in the shadow map.
    level: u8,
    shade: u8,
    /// It shows below this height only, metres: [`View3d::build_up`].
    top: f64,
}

/// Time for simpler copies of meshes in one frame, ms: at least, and at most where a picture takes long.
const DETAILS_MS: f64 = 8.0;
const DETAILS_MOST_MS: f64 = 40.0;

/// Time in which the brightness goes most of the way from a room to the outside, ms: as in the videos of tours.
const ADAPTS_MS: f64 = 450.0;
/// How long the first frame of such a change is taken to be, and every one where no clock runs, ms.
const FIRST_MS: f64 = 16.0;
const NO_CLOCK_MS: f64 = 75.0;
/// A ceiling higher than this over the eye is the sky of a hall: one is used to the light outside, metres.
const CEILING: f64 = 12.0;

/// A 3D view of a scene.
pub struct View3d {
    scene: Arc<Scene>,
    meshes: Vec<MeshRec>,
    nodes: Vec<NodeRec>,
    /// The materials of the parts of objects, one after the other, in a large scene.
    dresses: Vec<u32>,
    /// How many shapes there have been.
    forms: u64,
    bounds: Option<(Vec3, Vec3)>,
    camera: Camera3d,
    /// Another camera, whose picture is seen small at a place of the canvas: x, y, width, height, CSS pixels.
    peek: Option<(Camera3d, [f64; 4])>,
    /// The camera has been placed (by the first scene or the host).
    placed: bool,
    style: Style3d,
    options: Options3d,
    look: Look3d,
    theme: Theme,
    over: Over3d,
    path: Marks,
    marks: Marks,
    /// The handle on what is selected, and what somebody has in the hand.
    handle: crate::handle::Figure,
    carried: carry::Carried,
    section_box: Option<(Vec3, Vec3)>,
    section_plane: Option<(Vec3, Vec3)>,
    /// Kept where `n.p + d >= 0`.
    planes: Vec<(Vec3, f64)>,
    hidden_categories: HashSet<Category3d>,
    hidden_layers: HashSet<String>,
    hidden_handles: HashSet<Handle>,
    layer_colors: HashMap<String, [u8; 3]>,
    selected: HashSet<Handle>,
    hovered: Option<Handle>,
    /// Where objects are while the model is built.
    built: moving::Built,
    /// Parts of objects a hand is on, by their numbers in the scene ([`Self::light`]).
    lit: Vec<usize>,
    /// Scene point the GPU's f32 positions are relative to.
    origin: Vec3,
    /// Changes when node data, what casts shadows, or materials must be written again.
    nodes_gen: u64,
    casters_gen: u64,
    materials_gen: u64,
    textures: Vec<(u64, Textures3d)>,
    dirty: bool,
    drawn: Option<Camera3d>,
    waiting: bool,
    /// Many triangles in all: small things are drawn with fewer.
    large: bool,
    /// Meshes whose simpler copies wait for the next frame.
    unmade: u32,
    /// More of the scene is on its way, so another picture follows anyway; and the time for copies, ms.
    more: bool,
    details_ms: f64,
    /// How much the eye is used to a roofed room, 0 to 1: the picture is made brighter there.
    adapted: f32,
    /// When it last came nearer to that, by [`View3d::clock`], while it still does.
    adapting: Option<f64>,
    /// The step the brightness takes with the next frame, when a video says so.
    pace: Option<f32>,
    /// Made when first needed, and again when the settings or the lamps of the scene change.
    light: OnceCell<light::Light>,
    /// What the light of a moving sun is made from.
    skies: light::Skies,
    light_gen: u64,
    /// Shows in place of the model, and which one it is.
    picture: Option<Picture3d>,
    picture_gen: u64,
    /// Changes with what a picture of the view shows besides where it is seen from.
    model_gen: u32,
    /// Changes with all of it, and what it was counted for.
    turn: u32,
    turned: Option<(Pose3d, Canvas, u32)>,
    /// Milliseconds from any start: a frame stops uploading when it took long enough. Without a
    /// clock (it stands still) only bytes count.
    pub clock: fn() -> f64,
    /// The moment shown, seconds, for materials that move, and whether any does.
    time: f64,
    moving: bool,
    lens: Option<Lens3d>,
    film: Option<Film3d>,
    /// The picture of an image that is drawn now, and whether it is one of light.
    shot: cinema::Shot,
    light_out: bool,
    order: order::Order,
    gpu: Option<gpu::Resources>,
    /// Another rounding of depth: the near plane times this, and whether it goes out to what shows.
    #[cfg(test)]
    shake: (f64, bool),
}

impl Default for View3d {
    fn default() -> Self {
        View3d::new()
    }
}

/// How much a material hides of what is behind it. Glass hides little. Water lets as much light through, but
/// its colour comes from its depth, which this view does not follow: it keeps a body, or a pool looks empty.
fn coverage(m: &Material3d) -> f32 {
    let k = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
    let through = if m.pattern == Pattern3d::Water { 0.3 } else { 0.86 };
    k(m.opacity) * (1.0 - through * k(m.transmission))
}

/// A picture of the view made by other means (the path tracer): it shows in place of the model.
pub enum Picture3d {
    /// Rows from the top, sRGB, four bytes per pixel.
    Pixels { width: u32, height: u32, rgba: Vec<u8> },
    /// The browser's own, closed when it is no longer shown.
    #[cfg(target_arch = "wasm32")]
    Bitmap(web_sys::ImageBitmap),
}

impl Picture3d {
    pub(crate) fn size(&self) -> (u32, u32) {
        match self {
            Picture3d::Pixels { width, height, .. } => (*width, *height),
            #[cfg(target_arch = "wasm32")]
            Picture3d::Bitmap(b) => (b.width(), b.height()),
        }
    }
}

impl Drop for Picture3d {
    fn drop(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if let Picture3d::Bitmap(b) = self {
            b.close();
        }
    }
}

/// The same settings but for what is done with finished pictures: that changes nothing here.
fn same_settings(a: &Scene, b: &Scene) -> bool {
    let mut other = b.settings.clone();
    other.grade.clone_from(&a.settings.grade);
    a.settings == other
}

/// The same meshes, by their `Arc`.
fn same_shapes(a: &Scene, b: &Scene) -> bool {
    a.meshes.len() == b.meshes.len() && a.meshes.iter().zip(&b.meshes).all(|(p, q)| Arc::ptr_eq(p, q))
}

/// The same objects, materials, light and shapes: they look the same.
fn same_look(a: &Scene, b: &Scene) -> bool {
    same_shapes(a, b)
        && a.nodes == b.nodes
        && a.materials == b.materials
        && a.lights == b.lights
        && same_settings(a, b)
        && a.ground_openings == b.ground_openings
}

/// What most of an object is made of: the material of its first opaque part, or of its first one.
fn main_material<'a>(scene: &'a Scene, n: &Node) -> Option<&'a Material3d> {
    let (parts, _) = split_parts(scene.meshes.get(n.mesh as usize)?, &[]);
    let mut own = parts.iter().map(|p| scene.materials.get(p.2 as usize));
    let first = own.next()?;
    let opaque = |m: &Option<&Material3d>| m.is_none_or(|m| coverage(m) > 0.995);
    if opaque(&first) { first } else { own.find(opaque).unwrap_or(first) }
}

/// Where a pattern shows, in the view as it is ([`View3d::pattern_uses`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternUse {
    /// [`pattern_key`] of its materials.
    pub key: u64,
    /// The first material that has it.
    pub material: usize,
    /// Pixels across of its images, 0 without any.
    pub side: u32,
    /// CSS pixels across of the largest object that has it, 0 out of view.
    pub pixels: f64,
    /// Device pixels per metre where such an object is nearest: finer images would not show.
    pub density: f64,
}

/// Identifies the images of a material: everything they are baked from.
pub fn pattern_key(m: &Material3d) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for v in m.color.iter().chain(&m.color2).chain(&m.pattern_size).chain([&m.roughness, &m.bump]) {
        v.to_bits().hash(&mut h);
    }
    (m.pattern as u32).hash(&mut h);
    h.finish()
}

impl View3d {
    pub fn new() -> View3d {
        View3d {
            scene: Arc::new(Scene::default()),
            meshes: Vec::new(),
            nodes: Vec::new(),
            dresses: Vec::new(),
            forms: 0,
            bounds: None,
            camera: Camera3d::default(),
            peek: None,
            placed: false,
            style: Style3d::default(),
            options: Options3d::default(),
            look: Look3d::of(&Theme::dark()),
            theme: Theme::dark(),
            over: Over3d::default(),
            path: Marks::default(),
            marks: Marks::default(),
            handle: crate::handle::Figure::default(),
            carried: carry::Carried::default(),
            built: moving::Built::default(),
            section_box: None,
            section_plane: None,
            planes: Vec::new(),
            hidden_categories: HashSet::new(),
            hidden_layers: HashSet::new(),
            hidden_handles: HashSet::new(),
            layer_colors: HashMap::new(),
            selected: HashSet::new(),
            hovered: None,
            lit: Vec::new(),
            origin: Vec3::ZERO,
            nodes_gen: 1,
            casters_gen: 1,
            materials_gen: 1,
            textures: Vec::new(),
            dirty: true,
            drawn: None,
            waiting: false,
            pace: None,
            picture: None,
            picture_gen: 0,
            model_gen: 1,
            turn: 1,
            turned: None,
            adapted: 0.0,
            adapting: None,
            light: OnceCell::new(),
            skies: light::Skies::default(),
            light_gen: 1,
            large: false,
            unmade: 0,
            more: false,
            details_ms: DETAILS_MS,
            clock: || 0.0,
            time: 0.0,
            moving: false,
            lens: None,
            film: None,
            shot: cinema::Shot::default(),
            light_out: false,
            order: order::Order::default(),
            gpu: None,
            #[cfg(test)]
            shake: (1.0, true),
        }
    }

    pub fn scene(&self) -> &Arc<Scene> {
        &self.scene
    }

    /// Show `scene`. Shapes it has in common with the last one keep their GPU buffers and picking
    /// trees. The first scene with something in it is fitted in the view.
    pub fn set_scene(&mut self, scene: Arc<Scene>) {
        let of = |n: &Node| scene.meshes.get(n.mesh as usize).map_or(0, |m| m.indices.len() as u64 / 3);
        let large = detail::large(scene.nodes.iter().map(of).sum());
        self.take_scene(scene, large);
    }

    fn take_scene(&mut self, scene: Arc<Scene>, large: bool) {
        if Arc::ptr_eq(&self.scene, &scene) {
            return;
        }
        self.lit.clear();
        self.carried = carry::Carried::default();
        // How a material is drawn: a plain one by its row in the table, in a large scene.
        let kinds: Vec<(bool, bool)> =
            scene.materials.iter().map(|m| (coverage(m) > 0.995, m.pattern == Pattern3d::None && living::bytes(m).is_none())).collect();
        let look = |(i, p): (usize, &MeshPart)| {
            let (opaque, plain) = kinds.get(p.material as usize).copied().unwrap_or((true, true));
            Look { material: if large && opaque && plain && i < table::MOST_PARTS { TABLED } else { p.material }, opaque }
        };
        let mut old: HashMap<Form, MeshRec> = self.meshes.drain(..).map(|m| (m.data.form(), m)).collect();
        // Scene mesh index -> index here: a mesh listed twice is kept once, and so is one in other colours.
        let mut index: HashMap<(Form, Vec<Look>), u32> = HashMap::new();
        let mut forms: HashMap<Form, u32> = HashMap::new();
        let mut slot: Vec<(u32, u32)> = Vec::with_capacity(scene.meshes.len());
        self.dresses.clear();
        for m in &scene.meshes {
            let form = m.form();
            let look: Vec<Look> = m.parts.iter().enumerate().map(look).collect();
            let dress = self.dresses.len() as u32;
            if look.iter().any(|l| l.material == TABLED) {
                // One that is not in the scene is the plain one, after the others.
                self.dresses.extend(m.parts.iter().map(|p| p.material.min(kinds.len() as u32)));
            }
            let key = (form, look);
            if let Some(at) = index.get(&key) {
                slot.push((*at, dress));
                continue;
            }
            let at = self.meshes.len() as u32;
            let same = forms.get(&key.0).and_then(|i| self.meshes.get(*i as usize));
            let mut rec = match (same, old.remove(&key.0)) {
                (Some(s), _) => MeshRec {
                    data: Arc::clone(m),
                    bvh: Rc::clone(&s.bvh),
                    made: Rc::clone(&s.made),
                    details: s.details.clone(),
                    look: Vec::new(),
                    solid: Vec::new(),
                    clear: Vec::new(),
                    copies: Vec::new(),
                    ready: s.ready.clone(),
                    ..*s
                },
                (None, Some(rec)) => MeshRec { data: Arc::clone(m), ..rec },
                (None, None) => {
                    self.forms += 1;
                    MeshRec {
                        data: Arc::clone(m),
                        form: self.forms,
                        bounds: pick::bounds_of(m.positions.iter().map(|p| pick::vec3(*p))),
                        bvh: Rc::default(),
                        look: Vec::new(),
                        first: 0,
                        count: 0,
                        lone: false,
                        solid: Vec::new(),
                        clear: Vec::new(),
                        details: None,
                        copies: Vec::new(),
                        made: Rc::default(),
                        wanted: 1,
                        ready: Cell::new(0),
                        thrown: 1,
                    }
                }
            };
            rec.look.clone_from(&key.1);
            rec.sort_parts();
            forms.entry(key.0.clone()).or_insert(at);
            index.insert(key, at);
            slot.push((at, dress));
            self.meshes.push(rec);
        }
        self.large = large;
        self.built = moving::Built::default();
        self.nodes.clear();
        for (i, n) in scene.nodes.iter().enumerate() {
            let Some(&(mesh, dress)) = slot.get(n.mesh as usize) else { continue };
            let (Some(place), Some((lo, hi))) = (Placement::new(&n.transform), self.meshes.get(mesh as usize).and_then(|m| m.bounds)) else {
                continue;
            };
            let center = place.point((lo + hi) * 0.5);
            let radius = camera::corners(lo, hi).iter().map(|c| (place.point(*c) - center).len()).fold(0.0, f64::max);
            self.nodes.push(NodeRec {
                mesh,
                source: i as u32,
                handle: n.handle,
                place,
                center,
                radius,
                visible: true,
                flags: 0,
                rank: 0,
                color: [200; 3],
                dress,
                free: detail::stands_free(n.category),
                level: 0,
                shade: 0,
                top: f64::INFINITY,
            });
        }
        // In a large scene neighbours follow each other: those in view are drawn together.
        self.nodes.sort_by_key(|n| (n.mesh, if large { detail::quarter(n.center) } else { 0 }));
        self.meshes.iter_mut().for_each(|m| (m.first, m.count) = (0, 0));
        for (i, n) in self.nodes.iter().enumerate() {
            if let Some(m) = self.meshes.get_mut(n.mesh as usize) {
                if m.count == 0 {
                    m.first = i as u32;
                }
                m.count += 1;
            }
        }
        for m in &mut self.meshes {
            // What moves by itself keeps its own draw.
            m.lone = large
                && m.count == 1
                && !m.data.loose()
                && !detail::worth(&m.data)
                && !m.look.is_empty()
                && m.look.iter().all(|l| l.material == TABLED);
        }
        if !large {
            self.meshes.iter_mut().for_each(|m| (m.details, m.wanted, m.ready, m.thrown) = (None, 1, Cell::new(0), 1));
        }
        self.bounds = scene.bounds.filter(|b| b.0.is_finite() && b.1.is_finite()).or_else(|| {
            let r = |n: &NodeRec, s: f64| n.center + Vec3::new(s, s, s) * n.radius;
            pick::bounds_of(self.nodes.iter().flat_map(|n| [r(n, -1.0), r(n, 1.0)]))
        });
        if !same_settings(&self.scene, &scene) || self.scene.lights != scene.lights {
            self.light = OnceCell::new();
            self.skies = light::Skies::default();
            self.light_gen += 1;
        }
        let same = same_shapes(&self.scene, &scene) && self.scene.nodes == scene.nodes;
        if !same_look(&self.scene, &scene) {
            self.model_gen = self.model_gen.wrapping_add(1);
        }
        self.scene = scene;
        self.moving = self.scene.materials.iter().any(living::moves);
        self.materials_gen += 1;
        self.casters_gen += 1;
        self.begin_order(same);
        self.refresh();
        if !self.placed
            && let Some((lo, hi)) = self.bounds
        {
            self.placed = true;
            self.camera.fit(lo, hi, 0.08);
        }
    }

    /// Work out again what each node shows, and write the node data in the next frame.
    fn refresh(&mut self) {
        for n in &mut self.nodes {
            let Some(s) = self.scene.nodes.get(n.source as usize) else { continue };
            n.visible = !(n.top == moving::GONE
                || self.hidden_categories.contains(&s.category)
                || self.hidden_layers.contains(&s.layer)
                || self.hidden_handles.contains(&n.handle));
            let hovered = self.hovered == Some(n.handle) || self.lit.contains(&(n.source as usize));
            n.flags = u32::from(self.selected.contains(&n.handle)) | u32::from(hovered) << 1 | u32::from(n.place.mirrored) << 2;
            n.color =
                self.layer_colors.get(&s.layer).copied().unwrap_or_else(|| {
                    main_material(&self.scene, s).map_or([200; 3], |m| m.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8))
                });
        }
        self.nodes_gen += 1;
        self.dirty = true;
    }

    /// The moment shown, seconds: moving water, glowing signs. The same moment is always the same picture.
    pub fn set_time(&mut self, time: f64) {
        if time.is_finite() && time != self.time {
            self.time = time;
            self.dirty |= self.moving && self.style.lit();
        }
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    /// Something in the view as it is changes with [`View3d::set_time`].
    pub fn moves(&self) -> bool {
        self.moving && self.style.lit() && self.picture.is_none()
    }

    fn light(&self) -> &light::Light {
        self.light.get_or_init(|| light::Light::of(&self.scene))
    }

    /// Lowest and highest corner of the scene, metres.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.bounds
    }

    /// Bounds of some objects (for "zoom to selection").
    pub fn bounds_of(&self, handles: &[Handle]) -> Option<(Vec3, Vec3)> {
        let set: HashSet<Handle> = handles.iter().copied().collect();
        pick::bounds_of(self.nodes.iter().filter(|n| set.contains(&n.handle)).flat_map(|n| {
            let b = self.meshes.get(n.mesh as usize).and_then(|m| m.bounds).unwrap_or_default();
            camera::corners(b.0, b.1).map(|c| n.place.point(c))
        }))
    }

    pub fn camera(&self) -> &Camera3d {
        &self.camera
    }

    pub fn camera_mut(&mut self) -> &mut Camera3d {
        self.placed = true;
        &mut self.camera
    }

    /// Turn to a standard view of the whole scene (or of `handles`), moving there from time `now`
    /// in `duration` (the clock's unit; 0 jumps).
    pub fn go_to(&mut self, view: StandardView, handles: Option<&[Handle]>, now: f64, duration: f64) {
        let Some((lo, hi)) = handles.and_then(|h| self.bounds_of(h)).or(self.bounds) else { return };
        let (azimuth, elevation) = view.angles();
        let pose = self.camera.fitted(lo, hi, 0.08, azimuth, elevation);
        self.camera_mut().go(pose, now, duration);
    }

    /// One step of walking: `dt` seconds of `input`, standing on whatever is under the eye.
    pub fn walk(&mut self, input: WalkInput, dt: f64) {
        let floor = self.floor_below(EYE_HEIGHT + 1.2);
        self.camera_mut().walk(input, dt, floor);
    }

    pub fn style(&self) -> Style3d {
        self.style
    }

    pub fn set_style(&mut self, style: Style3d) {
        self.dirty |= self.style != style;
        self.style = style;
    }

    pub fn options(&self) -> Options3d {
        self.options
    }

    pub fn set_options(&mut self, options: Options3d) {
        self.dirty |= self.options != options;
        self.options = options;
    }

    pub fn set_theme(&mut self, theme: &Theme) {
        self.dirty |= self.theme != *theme;
        self.theme = theme.clone();
        self.set_look(Look3d::of(theme));
    }

    pub fn look(&self) -> Look3d {
        self.look
    }

    pub fn set_look(&mut self, look: Look3d) {
        self.dirty |= self.look != look;
        self.look = look;
    }

    pub fn resize(&mut self, canvas: Canvas) {
        self.dirty |= self.camera.canvas() != canvas;
        self.camera.resize(canvas);
    }

    /// Keep only what is inside a box (scene coordinates, metres).
    pub fn set_section_box(&mut self, section: Option<(Vec3, Vec3)>) {
        self.section_box = section.filter(|b| b.0.is_finite() && b.1.is_finite()).map(|(a, b)| (pick::lower(a, b), pick::upper(a, b)));
        self.cut();
    }

    /// Cut the model at a plane through `point`; the side `normal` points to is removed.
    pub fn set_section_plane(&mut self, section: Option<(Vec3, Vec3)>) {
        self.section_plane = section.filter(|(p, n)| p.is_finite() && n.is_finite() && n.len() > 1e-9).map(|(p, n)| (p, n.normalized()));
        self.cut();
    }

    fn cut(&mut self) {
        self.planes.clear();
        if let Some((p, n)) = self.section_plane {
            self.planes.push((-n, n.dot(p)));
        }
        if let Some((lo, hi)) = self.section_box {
            for (n, a, b) in [(Vec3::new(1.0, 0.0, 0.0), lo.x, hi.x), (Vec3::new(0.0, 1.0, 0.0), lo.y, hi.y), (Vec3::Z, lo.z, hi.z)] {
                self.planes.extend([(n, -a), (-n, b)]);
            }
        }
        self.casters_gen += 1;
        self.model_gen = self.model_gen.wrapping_add(1);
        self.dirty = true;
    }

    /// Hide whole categories, layers and single objects (each list replaces the last one).
    pub fn set_hidden(&mut self, categories: &[Category3d], layers: &[String], handles: &[Handle]) {
        let now = (categories.iter().copied().collect(), layers.iter().cloned().collect(), handles.iter().copied().collect());
        let before = (std::mem::take(&mut self.hidden_categories), std::mem::take(&mut self.hidden_layers), std::mem::take(&mut self.hidden_handles));
        if before != now {
            self.model_gen = self.model_gen.wrapping_add(1);
        }
        (self.hidden_categories, self.hidden_layers, self.hidden_handles) = now;
        self.casters_gen += 1;
        self.refresh();
    }

    /// Colours of the layers, for the flat, X-ray and wireframe styles. A layer without one shows
    /// its objects' material colours.
    pub fn set_layer_colors(&mut self, colors: &[(String, Rgba)]) {
        self.layer_colors = colors.iter().map(|(l, c)| (l.clone(), [c.0, c.1, c.2])).collect();
        self.refresh();
    }

    /// Tint and outline the selected objects and the one under the cursor.
    pub fn highlight(&mut self, selected: &[Handle], hovered: Option<Handle>) {
        let set: HashSet<Handle> = selected.iter().copied().collect();
        if set != self.selected || hovered != self.hovered {
            (self.selected, self.hovered) = (set, hovered);
            self.refresh();
        }
    }

    /// Light up single nodes of the scene, by their numbers in it, like what the pointer is over: the
    /// leaf of a door and not its wall. A new scene has none lit.
    pub fn light_up(&mut self, nodes: Vec<usize>) {
        if nodes != self.lit {
            self.lit = nodes;
            self.refresh();
        }
    }

    /// The nodes that [`Self::light`] lit up.
    pub fn lit(&self) -> &[usize] {
        &self.lit
    }

    /// Materials (by index in the scene) whose pattern has no images yet: bake them and pass them to
    /// [`View3d::set_textures`]. The plain colour shows until then.
    pub fn missing_textures(&self) -> Vec<usize> {
        self.pattern_uses().into_iter().filter(|u| u.side == 0).map(|u| u.material).collect()
    }

    /// The patterns of the scene, those that take most of the picture first.
    pub fn pattern_uses(&self) -> Vec<PatternUse> {
        let mut out: Vec<PatternUse> = Vec::new();
        let mut at: Vec<Option<usize>> = Vec::with_capacity(self.scene.materials.len());
        for (material, m) in self.scene.materials.iter().enumerate() {
            let key = pattern_key(m);
            let known = out.iter().position(|u| u.key == key);
            at.push(if m.pattern == Pattern3d::None { None } else { known.or(Some(out.len())) });
            if m.pattern != Pattern3d::None && known.is_none() {
                let given = self.textures.iter().find(|t| t.0 == key).map(|t| t.1.width.max(t.1.height));
                let side = given.or_else(|| self.gpu.as_ref()?.texture_side(key)).unwrap_or(0);
                out.push(PatternUse { key, material, side, pixels: 0.0, density: 0.0 });
            }
        }
        let dpr = self.camera.canvas().dpr;
        let ground = &self.scene.settings.ground_material;
        for (u, m) in at.iter().zip(&self.scene.materials).filter_map(|(a, m)| Some(((*a)?, m))) {
            if let Some(u) = out.get_mut(u).filter(|_| self.scene.settings.ground && m.name.eq_ignore_ascii_case(ground)) {
                let above = (self.camera.eye().z - self.scene.settings.ground_level).abs();
                (u.pixels, u.density) = (f64::from(u16::MAX), dpr / self.camera.pixel_size(above));
            }
        }
        for n in self.nodes.iter().filter(|n| n.visible) {
            let (Some(pixels), Some(m)) = (self.seen(n.center, n.radius), self.meshes.get(n.mesh as usize)) else { continue };
            let density = dpr / self.camera.pixel_size(n.place.distance(self.camera.eye(), m.bounds.unwrap_or_default()));
            for (.., material) in m.solid.iter().chain(&m.clear) {
                if let Some(u) = at.get(*material as usize).copied().flatten().and_then(|i| out.get_mut(i)) {
                    (u.pixels, u.density) = (u.pixels.max(pixels), u.density.max(density));
                }
            }
        }
        out.sort_by(|a, b| b.pixels.total_cmp(&a.pixels));
        out
    }

    /// CSS pixels across that a ball of the scene takes on the screen now, 0 out of view.
    pub fn size_on_screen(&self, center: Vec3, radius: f64) -> f64 {
        self.seen(center, radius).unwrap_or(0.0)
    }

    /// The images of a material. False when their sizes do not match or are out of range.
    /// Materials that look the same share them, also in later scenes.
    pub fn set_textures(&mut self, material: usize, t: Textures3d) -> bool {
        let Some(m) = self.scene.materials.get(material) else { return false };
        let n = (t.width as usize).saturating_mul(t.height as usize);
        let fits = |v: &Vec<u8>, k: usize| v.is_empty() || v.len() == n.saturating_mul(k);
        if n == 0 || t.width.max(t.height) > 2048 || t.color.is_empty() || !fits(&t.color, 4) || !fits(&t.roughness, 1) || !fits(&t.normal, 4) {
            return false;
        }
        let key = pattern_key(m);
        self.textures.retain(|t| t.0 != key);
        self.textures.push((key, t));
        self.materials_gen += 1;
        self.dirty = true;
        true
    }

    /// Numbers for what the view shows: the first changes with everything but the selection, the second only with
    /// the model. A picture of anything else is forgotten.
    pub fn turn(&mut self) -> (u32, u32) {
        let now = (self.camera.pose(), self.camera.canvas(), self.model_gen);
        if self.turned != Some(now) {
            self.turned = Some(now);
            self.turn = self.turn.wrapping_add(1);
            self.drop_picture();
        }
        (self.turn, self.model_gen)
    }

    /// The numbers as they were in the last [`View3d::turn`].
    pub fn last_turn(&self) -> (u32, u32) {
        (self.turn, self.turned.map_or(self.model_gen, |t| t.2))
    }

    /// Show a picture in place of the model, with the selection outlined over it. False when it is not of what
    /// shows now (`turn`: the number then).
    pub fn show_picture(&mut self, picture: Picture3d, turn: u32) -> bool {
        let (w, h) = picture.size();
        if self.turn().0 != turn || w == 0 || h == 0 {
            return false;
        }
        if let Picture3d::Pixels { rgba, .. } = &picture
            && rgba.len() as u64 != u64::from(w) * u64::from(h) * 4
        {
            return false;
        }
        self.picture = Some(picture);
        self.picture_gen += 1;
        self.dirty = true;
        true
    }

    /// Show the model again.
    pub fn drop_picture(&mut self) {
        self.dirty |= self.picture.take().is_some();
    }

    pub fn has_picture(&self) -> bool {
        self.picture.is_some()
    }

    /// How the next frames are used. `more`: the scene is still being made, and nothing is drawn again only
    /// for the simpler copies of meshes that are missing: they come with the next part of it. `picture`:
    /// how long a picture takes, ms. Copies get as much time, or most of it would go into drawing.
    pub fn pace(&mut self, more: bool, picture: f64) {
        self.waiting |= self.more && !more && self.unmade > 0;
        self.more = more;
        self.details_ms = if self.camera.moving() { DETAILS_MS } else { picture.clamp(DETAILS_MS, DETAILS_MOST_MS) };
    }

    /// Something changed since the last frame drawn, a transition runs or meshes wait for upload.
    pub fn needs_redraw(&self) -> bool {
        self.dirty || self.waiting || self.camera.moving() || self.drawn.as_ref() != Some(&self.camera)
    }

    /// For the images of a video: the brightness goes `share` (0 to 1) of the way to what suits where
    /// the eye is, once, and not with every frame drawn. All of the way (a cut) is taken at once, and
    /// what comes after it goes by the clock again unless this is called again.
    pub fn adapt_by(&mut self, share: f32) {
        self.pace = Some(share.clamp(0.0, 1.0));
    }

    /// Draw another frame even if nothing changed (a new device, the canvas shown again).
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// The view as it is now was shown by other means (tests of hosts without a device).
    pub fn drawn_elsewhere(&mut self) {
        (self.dirty, self.waiting, self.drawn) = (false, false, Some(self.camera.clone()));
    }

    /// Draw into the canvas and present, or into a part of it for the next [`Gpu::compose`]. `now` is the host's clock (moves transitions on).
    /// [`RenderError::Lost`] means the device is gone: reconnect as for the 2D view, then draw
    /// again.
    pub fn draw(&mut self, gpu: &mut Gpu, part: Option<Part>, now: f64) -> Result<Stats3d, RenderError> {
        self.camera.tick(now);
        // Before the first pixel: an old picture is never seen.
        self.turn();
        // Until a frame is presented (no texture this time, a lost device) one is still due.
        self.dirty = true;
        let (view, screen) = match part {
            Some(p) => match gpu.half_view(p)? {
                Some(v) => (v, None),
                None => return Ok(Stats3d::default()),
            },
            None => match gpu.acquire()? {
                Some((t, suboptimal)) => (t.texture.create_view(&wgpu::TextureViewDescriptor::default()), Some((t, suboptimal))),
                None => return Ok(Stats3d::default()),
            },
        };
        let over = self.over_meshes();
        let marks = over.iter().any(|m| !m.is_empty());
        if marks && let Some(size) = gpu.target(part, &view, false).map(|t| t.size) {
            gpu.upload_over(&over, self.camera.canvas().dpr, size);
        }
        let Some(target) = gpu.target(part, &view, marks) else { return Ok(Stats3d::default()) };
        let mut stats = self.draw_to(&target);
        self.draw_peek(gpu, &view, part);
        if let Some((texture, suboptimal)) = screen {
            gpu.present(texture, suboptimal);
        }
        stats.presented = Presented::Frame;
        Ok(stats)
    }

    /// What another camera sees, small over the picture; none: nothing.
    pub fn set_peek(&mut self, peek: Option<(Pose3d, f64, [f64; 4])>) {
        let dpr = self.camera.canvas().dpr;
        let next = peek.map(|(pose, roll, at)| {
            let mut c = Camera3d::new(pose);
            c.resize(crate::view::Canvas::new(at[2], at[3], dpr));
            c.lean(roll);
            (c, at)
        });
        if self.peek != next {
            self.peek = next;
            self.dirty = true;
        }
    }

    /// The camera of the small picture, and where that is, CSS pixels.
    pub fn peek(&self) -> Option<(&Camera3d, [f64; 4])> {
        self.peek.as_ref().map(|p| (&p.0, p.1))
    }

    fn draw_peek(&mut self, gpu: &mut Gpu, view: &wgpu::TextureView, part: Option<Part>) {
        let dpr = self.camera.canvas().dpr;
        gpu.peek_at(self.peek.as_ref().map(|p| p.1.map(|v| (v * dpr).round().clamp(0.0, 1e5) as u32)));
        if self.peek.is_none() || self.film.is_some() {
            // A film is only what its camera sees.
            return;
        }
        if let Some(t) = gpu.peek_target() {
            self.peek_to(&t);
        }
        gpu.put_peek(part, view);
    }

    /// The same view with the eyes of the other camera, for a moment.
    fn peek_to(&mut self, t: &Target<'_>) {
        let (Some((camera, _)), Some(mut res)) = (self.peek.clone(), self.gpu.take()) else { return };
        let own = std::mem::replace(&mut self.camera, camera);
        res.small(t, self);
        self.camera = own;
        self.gpu = Some(res);
    }

    /// Draw with the 2D canvas (no GPU): flat faces back to front, the nearest
    /// `MAX_FLAT_FACES` of them.
    #[cfg(target_arch = "wasm32")]
    pub fn draw_2d(&mut self, canvas: &mut crate::canvas2d::Canvas2d, now: f64) -> Stats3d {
        /// More would take the 2D context too long per frame.
        const MAX_FLAT_FACES: usize = 40_000;
        self.camera.tick(now);
        self.turn();
        let faces = self.flat_faces(MAX_FLAT_FACES);
        let edge = (self.style.bare() || self.style.sees_through()).then_some("rgb(90,100,115)");
        let picture = self.picture.as_ref().and_then(|p| if let Picture3d::Bitmap(b) = p { Some(b) } else { None });
        canvas.render_faces(&faces, [self.look.top, self.look.bottom], picture, edge, self.camera.canvas().dpr);
        canvas.render_over(&self.over_meshes(), self.camera.canvas().dpr);
        self.drawn_elsewhere();
        Stats3d {
            presented: Presented::Frame,
            draws: faces.len() as u32,
            triangles: faces.len() as u64,
            nodes: self.nodes.len() as u32,
            ..Stats3d::default()
        }
    }

    /// What rooms are made of is over the eye: not a tree, a parasol or a lamp.
    fn roofed(&self, eye: Vec3) -> bool {
        let mut roofed = false;
        self.cast(Ray { origin: eye, dir: Vec3::Z }, |h| {
            roofed |= h.distance < CEILING && self.scene.nodes.get(h.node).is_some_and(|n| lists::covers(n.category));
            false
        });
        roofed
    }

    /// Move the brightness towards what suits where the eye is. True while it still changes.
    fn adapt(&mut self) -> bool {
        let eye = self.camera.eye();
        // Nobody is in a room from outside the model's bounds (and no picking tree is built).
        let within = self.bounds.is_some_and(|(lo, hi)| eye.x > lo.x && eye.y > lo.y && eye.x < hi.x && eye.y < hi.y && eye.z < hi.z);
        let look_up = within && self.style.lit() && !self.camera.pose().parallel;
        let to = if look_up && self.roofed(eye) { 1.0 } else { 0.0 };
        let now = (self.clock)();
        let paced = self.pace.is_some();
        let step = match &mut self.pace {
            // The images of a video take one step each, however often they are drawn until all is there.
            Some(share) => std::mem::take(share),
            // The first frame starts adapted.
            None if self.drawn.is_none() => 1.0,
            None => {
                let ms = self.adapting.map_or(FIRST_MS, |last| now - last);
                (1.0 - (-(if ms > 0.0 { ms } else { NO_CLOCK_MS }) / ADAPTS_MS).exp()) as f32
            }
        };
        self.adapted += (to - self.adapted) * step;
        if (to - self.adapted).abs() < 0.01 {
            self.adapted = to;
        }
        if step >= 1.0 {
            // After the cut of a tour in the view the eye gets used to the light by itself again.
            self.pace = None;
        }
        let adapting = self.adapted != to && !paced;
        self.adapting = adapting.then_some(now);
        adapting
    }

    /// In a large scene: how much detail each node needs for its size in the picture and in the shadow
    /// map. Copies of meshes that this asks for are made now, as long as there is time in this frame.
    fn choose_details(&mut self) {
        self.unmade = 0;
        if !self.large {
            return;
        }
        let start = (self.clock)();
        let dpr = self.camera.canvas().dpr;
        let texel = self.sun().map(|s| gpu::sun_texel(&s)).filter(|_| self.options.shadows && self.style.lit());
        for i in 0..self.meshes.len() {
            let Some(m) = self.meshes.get(i).filter(|m| detail::worth(&m.data)) else { continue };
            let all = m.first as usize..(m.first + m.count) as usize;
            let levels: Vec<(Option<u8>, Option<u8>)> = self
                .nodes
                .get(all.clone())
                .unwrap_or(&[])
                .iter()
                .map(|n| {
                    if !n.visible {
                        return (None, None);
                    }
                    if !n.free {
                        return (Some(0), Some(0));
                    }
                    // The edge of a shadow is soft over some pixels of the map: half as many do.
                    let shade = texel.map(|t| detail::level(n.radius / t, 0));
                    (self.seen(n.center, n.radius).map(|px| detail::level(px * dpr, n.level)), shade)
                })
                .collect();
            let Some(m) = self.meshes.get_mut(i) else { continue };
            if m.details.is_none() && levels.iter().any(|l| l.0.max(l.1) > Some(0)) {
                if m.made.get().is_none() && (self.unmade > 0 || (self.clock)() - start > self.details_ms) {
                    self.unmade += 1;
                    m.wanted = 0;
                    continue;
                }
                let size = m.bounds.map_or(0.0, |(lo, hi)| (hi - lo).len());
                m.details = Some(Rc::clone(m.made.get_or_init(|| Rc::new(detail::Details::new(&m.data, size)))));
                m.sort_parts();
            }
            (m.wanted, m.thrown) = (0, 0);
            for (n, (level, shade)) in self.nodes.get_mut(all).unwrap_or(&mut []).iter_mut().zip(levels) {
                let shade = shade.or(level);
                (n.level, n.shade) = (level.unwrap_or(n.level), shade.unwrap_or(n.shade));
                let bit = |l: Option<u8>| l.map_or(0, |l| 1 << m.details.as_ref().map_or(0, |d| d.of(l)));
                m.wanted |= bit(level) | bit(shade);
                m.thrown |= bit(shade);
            }
        }
    }

    /// Draw into a target (the canvas's texture, or any other one of the same kind).
    fn draw_to(&mut self, target: &Target<'_>) -> Stats3d {
        // A far-off origin would cost precision: move it with the camera.
        let eye = self.camera.eye();
        if (eye - self.origin).len() > 2000.0 {
            let snap = |v: f64| (v / 256.0).round() * 256.0;
            self.origin = Vec3::new(snap(eye.x), snap(eye.y), snap(eye.z));
            self.nodes_gen += 1;
            self.casters_gen += 1;
        }
        let adapting = self.adapt();
        self.choose_details();
        self.light_out = self.film.is_some() && target.deep > 0 && self.style.lit() && self.picture.is_none();
        let light = Target { format: cinema::LIGHT, samples: target.deep, msaa: None, over: None, ..*target };
        let scene = if self.light_out { light } else { *target };
        let ordering = self.find_order();
        let mut res = match self.gpu.take() {
            Some(r) if r.fits(&scene) => r,
            _ => gpu::Resources::new(&scene),
        };
        let stats = if self.light_out { self.takes(target, |v| res.draw(&scene, target, v)) } else { res.draw(&scene, target, self) };
        self.gpu = Some(res);
        self.textures.clear();
        self.dirty = false;
        self.waiting = stats.waiting > 0 || adapting || ordering;
        self.drawn = Some(self.camera.clone());
        stats
    }
}

#[cfg(test)]
mod layer_tests;
#[cfg(test)]
mod tests;
