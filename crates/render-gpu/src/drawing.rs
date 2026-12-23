//! The drawing's display list kept in parts, one per entity-store chunk, and its GPU pieces.
//!
//! The engine's [`EntityStore`](bidcad_engine::doc::EntityStore) keeps entities in chunks of up
//! to a thousand, copy-on-write: an edit gives the chunks it touched a new identity and leaves
//! every other chunk shared with the drawing the renderer holds. A [`ListSet`] is the display
//! list of a space as one [`Part`] per chunk, so
//!
//! - an edit rebuilds only the parts of the chunks it changed ([`ListSet::update`]), as long as
//!   nothing else the tessellation reads changed ([`bidcad_engine::render::context_change`]);
//!   a change of how some layers draw also rebuilds the parts whose chunks draw on them,
//!   directly or through blocks ([`Part::deps`], [`ListSet::layer_stale`]);
//! - a rebuild only the view asks for (a new zoom band, the view leaving the built area) is
//!   built part by part over several frames ([`Pending::new`]) while the old set stays on screen;
//! - the first list after an open and a change every part draws are built the same way but
//!   drawn as they are built ([`Pending::progressive`]): each piece once meshed, the pieces
//!   most in view first, and until then the piece of the list on screen drawing the same chunks
//!   ([`Fallback`]), so nothing goes blank.
//!
//! The working layout viewport's contents (model space seen through it) are parts too, one per
//! model-space chunk, drawn from the same piece store ([`DrawingPieces::vp_order`]).
//!
//! Parts are grouped into pieces (runs of about [`PIECE_PARTS`] chunks whose boundaries depend
//! only on the chunks themselves, so an edit moves at most the boundaries next to it): a piece is
//! one mesh and one set of GPU buffers, keyed by its parts, the vertex origin, the background
//! and the lineweight display. The pieces of a set drawn in order, with the draw-order groups of
//! their wipeouts merged ([`global_breaks`]), are exactly the mesh of the whole list.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use bidcad_engine::doc::color::Rgb;
use bidcad_engine::doc::{Drawing, Entity, Handle, Space};
use bidcad_engine::geom::{Bounds2, Vec2};
use bidcad_engine::render::{DisplayList, Kind, LayerChange, LayerDeps, Options, Sheet, SpaceBuild};
use bidcad_scene::SymbolLater;

use crate::mesh::{self, MeshData};

/// Entity-store chunks per drawing piece on average.
pub const PIECE_PARTS: usize = 4;
/// Entity-store chunks per drawing piece at most.
pub const MAX_PIECE_PARTS: usize = 2 * PIECE_PARTS;

/// The display list of one entity-store chunk.
#[derive(Debug)]
pub struct Part {
    /// The chunk's identity (`EntityStore::chunk_slices`).
    pub key: usize,
    /// Unique per build: pieces are keyed by the serials of their parts.
    pub serial: u64,
    pub list: DisplayList,
    /// Infinite lines and rays among the primitives (clipped to the view every frame).
    pub infinite: Vec<usize>,
    /// The chunk's top-level entities.
    pub handles: Arc<[Handle]>,
    /// Layout viewports among them (they show model space and are clipped by other objects, so
    /// their part is rebuilt whenever the drawing changes).
    pub viewports: usize,
    /// Block expansions the parts before it had spent when it was built.
    pub expanded_at: usize,
    /// Symbols of 3D objects it shows as outlines until they are made.
    pub later: Vec<SymbolLater>,
    index: OnceLock<HashMap<Handle, Vec<usize>>>,
    /// The layers and blocks its chunk reads (per-layer invalidation), found on first need.
    deps: OnceLock<LayerDeps>,
}

impl Part {
    /// Build chunk `key` holding `ents`; `expanded` and `viewports` count what the parts before
    /// it used (see [`SpaceBuild::part`]). `outlines`: symbols that take time come later.
    pub fn build(sb: &SpaceBuild, key: usize, ents: &[Arc<Entity>], expanded: usize, viewports: usize, serial: u64, outlines: bool) -> Part {
        let list = || sb.part(ents, expanded, viewports);
        let (list, later) = if outlines { bidcad_scene::outlines_first(list) } else { (list(), Vec::new()) };
        Part { later, ..Part::of_list(key, list, ents, bidcad_engine::render::viewports_in(ents), expanded, serial) }
    }

    /// The part of chunk `key` holding `ents` whose list is `list`.
    pub fn of_list(key: usize, mut list: DisplayList, ents: &[Arc<Entity>], viewports: usize, expanded_at: usize, serial: u64) -> Part {
        // Parts live as long as their chunk does: give back the growth slack.
        list.prims.shrink_to_fit();
        list.verts.shrink_to_fit();
        list.tris.shrink_to_fit();
        let infinite = list.prims.iter().enumerate().filter(|(_, p)| matches!(p.kind, Kind::Infinite { .. })).map(|(i, _)| i).collect();
        Part {
            key,
            serial,
            list,
            infinite,
            handles: ents.iter().map(|e| e.handle).collect::<Vec<_>>().into(),
            viewports,
            expanded_at,
            later: Vec::new(),
            index: OnceLock::new(),
            deps: OnceLock::new(),
        }
    }

    /// The layers and blocks the part's chunk reads; `ents` is that chunk (the same identity).
    pub fn deps(&self, ents: &[Arc<Entity>]) -> &LayerDeps {
        self.deps.get_or_init(|| bidcad_engine::render::layer_deps(ents))
    }

    /// Whether the part is still exact after `start` block expansions (see
    /// [`bidcad_engine::render::reusable_at`]).
    pub fn reusable(&self, start: usize) -> bool {
        bidcad_engine::render::reusable_at(self.expanded_at, self.list.expanded, start)
    }

    /// The primitives drawing top-level entity `h` (ascending).
    pub fn prims_of(&self, h: Handle) -> &[usize] {
        let index = self.index.get_or_init(|| {
            let mut m: HashMap<Handle, Vec<usize>> = HashMap::new();
            for (i, p) in self.list.prims.iter().enumerate() {
                m.entry(p.handle).or_default().push(i);
            }
            m
        });
        index.get(&h).map_or(&[], Vec::as_slice)
    }
}

/// Entities built between two looks at the clock: a chunk full of hatches or 3D objects takes
/// longer than a frame has.
const RUN: usize = 64;

/// The part of a chunk being built, a run of its entities at a time. The runs laid end to end are
/// the part (as the parts are the list, see [`SpaceBuild::part`]).
#[derive(Debug)]
struct PartWork {
    /// Position of the chunk in its set, and the chunk.
    at: usize,
    key: usize,
    /// The first entity still to build.
    next: usize,
    list: DisplayList,
    later: Vec<SymbolLater>,
    /// What the parts before it used.
    expanded: usize,
    viewports: usize,
}

impl PartWork {
    fn new(at: usize, key: usize, expanded: usize, viewports: usize) -> PartWork {
        PartWork { at, key, next: 0, list: DisplayList::default(), later: Vec::new(), expanded, viewports }
    }

    /// Build on while `more` says there is time (it is asked after every run). True when the
    /// chunk is done.
    fn advance(&mut self, sb: &SpaceBuild, ents: &[Arc<Entity>], outlines: bool, more: &mut dyn FnMut() -> bool) -> bool {
        while let Some(rest) = ents.get(self.next..).filter(|r| !r.is_empty()) {
            let run = rest.get(..RUN).unwrap_or(rest);
            let list = || sb.part(run, self.expanded.saturating_add(self.list.expanded), self.viewports);
            let (list, later) = if outlines { bidcad_scene::outlines_first(list) } else { (list(), Vec::new()) };
            if self.next == 0 {
                // The runs of a chunk are much alike.
                let runs = ents.len().div_ceil(RUN).saturating_sub(1);
                self.list = list;
                self.list.prims.reserve(self.list.prims.len().saturating_mul(runs));
                self.list.verts.reserve(self.list.verts.len().saturating_mul(runs));
            } else {
                self.list.append(list);
            }
            self.later.extend(later);
            self.viewports = self.viewports.saturating_add(bidcad_engine::render::viewports_in(run));
            self.next = self.next.saturating_add(run.len());
            if self.next < ents.len() && !more() {
                return false;
            }
        }
        true
    }

    fn finish(self, ents: &[Arc<Entity>], serial: u64) -> Part {
        let viewports = bidcad_engine::render::viewports_in(ents);
        Part { later: self.later, ..Part::of_list(self.key, self.list, ents, viewports, self.expanded, serial) }
    }
}

/// The mesh of a piece being made, a part at a time.
#[derive(Debug)]
pub struct MeshWork {
    /// The key of the piece ([`piece_key`]).
    pub key: u64,
    pub mesh: MeshData,
    next: usize,
}

impl MeshWork {
    pub fn new(key: u64, parts: &[Arc<Part>]) -> MeshWork {
        let mut mesh = MeshData::default();
        mesh::reserve_for(&mut mesh, parts.iter().map(|p| &p.list));
        MeshWork { key, mesh, next: 0 }
    }

    /// Mesh on while `more` says there is time (it is asked after every part). True when it is
    /// done.
    pub fn advance(&mut self, parts: &[Arc<Part>], origin: Vec2, bg: Rgb, lwdisplay: bool, more: &mut dyn FnMut() -> bool) -> bool {
        while let Some(p) = parts.get(self.next) {
            mesh::build_mesh_into(&mut self.mesh, &p.list, origin, bg, lwdisplay);
            self.next = self.next.saturating_add(1);
            if self.next < parts.len() && !more() {
                return false;
            }
        }
        true
    }
}

/// What came of a try to build the next part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Built {
    /// A part is ready.
    Part,
    /// The time was over before it was.
    Started,
    /// There was none left.
    Nothing,
}

/// Symbols of 3D objects of a shown set that are still outlines: they are worked out piece by
/// piece, and each piece is drawn again once, when all of its symbols are ready.
#[derive(Debug, Default)]
pub struct Symbols {
    /// Pieces (ranges of the set's parts) with outlines, the next one last.
    pieces: Vec<Range<usize>>,
    /// Those of the last piece.
    wanted: Vec<SymbolLater>,
    work: Option<PartWork>,
    built: Vec<(usize, Arc<Part>)>,
    pub mesh: Option<MeshWork>,
}

impl Symbols {
    pub fn of(set: &ListSet) -> Symbols {
        let mut pieces = partition(set.parts.iter().map(|p| p.key));
        let wanted = |r: &Range<usize>| set.parts.get(r.clone()).unwrap_or(&[]).iter().map(|p| p.later.len()).sum::<usize>();
        pieces.retain(|r| wanted(r) > 0);
        // Those that are ready soonest first.
        pieces.sort_by_key(|r| std::cmp::Reverse(wanted(r)));
        let mut s = Symbols { pieces, ..Symbols::default() };
        s.start(set);
        s
    }

    fn start(&mut self, set: &ListSet) {
        self.built.clear();
        self.work = None;
        self.mesh = None;
        let parts = self.pieces.last().and_then(|r| set.parts.get(r.clone())).unwrap_or(&[]);
        self.wanted = parts.iter().flat_map(|p| &p.later).cloned().collect();
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Work on the next piece while `more` says there is time. Its parts once they are all as
    /// they should be: [`Symbols::show`] puts them into the set.
    pub fn advance(&mut self, set: &ListSet, serial: &mut u64, more: &mut dyn FnMut() -> bool) -> Option<Vec<Arc<Part>>> {
        let range = self.pieces.last()?.clone();
        while let Some(s) = self.wanted.last() {
            if s.step() {
                self.wanted.pop();
            }
            if !more() {
                return None;
            }
        }
        let missing = |i: &usize| set.parts.get(*i).is_some_and(|p| !p.later.is_empty()) && !self.built.iter().any(|(j, _)| j == i);
        let todo: Vec<usize> = range.clone().filter(missing).collect();
        if !todo.is_empty() {
            let slices = chunks(&set.doc, &set.key.space);
            let sb = SpaceBuild::new(&set.doc, &set.key.space, &set.opts);
            for i in todo {
                let (Some(old), Some((_, ents))) = (set.parts.get(i), slices.get(i)) else { continue };
                let before = set.parts.iter().take(i).map(|p| p.viewports).sum();
                let mut work = self.work.take().filter(|w| w.at == i).unwrap_or_else(|| PartWork::new(i, old.key, old.expanded_at, before));
                // Without outlines, whatever became of the symbols.
                if !work.advance(&sb, ents, false, more) {
                    self.work = Some(work);
                    return None;
                }
                self.built.push((i, Arc::new(work.finish(ents, next_serial(serial)))));
                if !more() {
                    return None;
                }
            }
        }
        let new = |i: usize| self.built.iter().find(|(j, _)| *j == i).map(|(_, p)| p).or_else(|| set.parts.get(i));
        Some(range.filter_map(new).cloned().collect())
    }

    /// Put the finished piece into the set. Returns how many parts are new.
    pub fn show(&mut self, set: &mut ListSet) -> usize {
        let n = self.built.len();
        for (i, p) in self.built.drain(..) {
            if let Some(slot) = set.parts.get_mut(i) {
                *slot = p;
            }
        }
        set.bounds = set.union_bounds();
        self.pieces.pop();
        self.start(set);
        n
    }
}

/// What a set's parts are built for besides the drawing: two sets with equal keys (and equal
/// build windows) have interchangeable parts.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildKey {
    pub band: i32,
    pub lod: i32,
    pub lwdisplay: bool,
    pub transparency: bool,
    pub space: Space,
    pub split: Option<Handle>,
}

impl BuildKey {
    /// The same drawing content (the keys may differ only in the view).
    pub fn same_content(&self, o: &BuildKey) -> bool {
        (self.lwdisplay, self.transparency, &self.space, self.split) == (o.lwdisplay, o.transparency, &o.space, o.split)
    }
}

/// The display list of a space, one part per entity-store chunk, built from `doc`.
#[derive(Debug)]
pub struct ListSet {
    pub uid: u64,
    pub revision: u64,
    /// The drawing the parts were built from. Holding it keeps every chunk identity in the
    /// parts alive, so a later chunk can never reuse one.
    pub doc: Arc<Drawing>,
    pub fonts: u64,
    pub key: BuildKey,
    pub opts: Options,
    pub sheet: Option<Sheet>,
    pub parts: Vec<Arc<Part>>,
    pub bounds: Bounds2,
    /// The vertex origin its pieces are meshed relative to.
    pub origin: Vec2,
}

/// What identifies the drawing a set is built from.
#[derive(Clone, Debug)]
pub struct Source {
    pub uid: u64,
    pub revision: u64,
    pub doc: Arc<Drawing>,
    pub fonts: u64,
}

fn chunks<'a>(doc: &'a Drawing, space: &Space) -> Vec<(usize, &'a [Arc<Entity>])> {
    doc.space(space).map(|s| s.chunk_slices().collect()).unwrap_or_default()
}

/// A new part serial.
pub(crate) fn next_serial(serial: &mut u64) -> u64 {
    *serial = serial.wrapping_add(1);
    *serial
}

impl ListSet {
    /// Build every part now.
    pub fn build(src: Source, key: BuildKey, opts: Options, serial: &mut u64) -> ListSet {
        let sb = SpaceBuild::new(&src.doc, &key.space, &opts);
        let sheet = sb.sheet();
        let (mut expanded, mut viewports) = (0usize, 0usize);
        let mut parts = Vec::new();
        for (k, ents) in chunks(&src.doc, &key.space) {
            let p = Part::build(&sb, k, ents, expanded, viewports, next_serial(serial), false);
            expanded = expanded.saturating_add(p.list.expanded);
            viewports = viewports.saturating_add(p.viewports);
            parts.push(Arc::new(p));
        }
        drop(sb);
        let mut set = ListSet {
            uid: src.uid,
            revision: src.revision,
            doc: src.doc,
            fonts: src.fonts,
            key,
            opts,
            sheet,
            parts,
            bounds: Bounds2::EMPTY,
            origin: Vec2::ZERO,
        };
        set.bounds = set.union_bounds();
        set
    }

    fn union_bounds(&self) -> Bounds2 {
        self.parts.iter().fold(Bounds2::EMPTY, |b, p| b.union(&p.list.bounds))
    }

    /// The area the parts were built for (`None`: everywhere).
    pub fn window(&self) -> Option<Bounds2> {
        self.opts.view
    }

    pub fn prims(&self) -> usize {
        self.parts.iter().map(|p| p.list.prims.len()).sum()
    }

    pub fn verts(&self) -> usize {
        self.parts.iter().map(|p| p.list.verts.len() + p.list.tris.len()).sum()
    }

    /// Bring the set up to `src` (same space, same context but for what `stale` says): parts of
    /// unchanged chunks are kept unless `stale` (given the part and its chunk) says otherwise,
    /// the others built now (`outlines` as in [`Part::build`]). Returns the parts built.
    pub fn update(&mut self, src: Source, serial: &mut u64, outlines: bool, stale: &dyn Fn(&Part, &[Arc<Entity>]) -> bool) -> usize {
        let old: HashMap<usize, Arc<Part>> = self.parts.iter().map(|p| (p.key, Arc::clone(p))).collect();
        let sb = SpaceBuild::new(&src.doc, &self.key.space, &self.opts);
        let (mut expanded, mut viewports, mut built) = (0usize, 0usize, 0usize);
        let mut parts = Vec::with_capacity(self.parts.len() + 1);
        for (k, ents) in chunks(&src.doc, &self.key.space) {
            let p = match old.get(&k).filter(|p| p.viewports == 0 && p.reusable(expanded) && !stale(p, ents)) {
                Some(p) => Arc::clone(p),
                None => {
                    built += 1;
                    Arc::new(Part::build(&sb, k, ents, expanded, viewports, next_serial(serial), outlines))
                }
            };
            expanded = expanded.saturating_add(p.list.expanded);
            viewports = viewports.saturating_add(p.viewports);
            parts.push(p);
        }
        self.sheet = sb.sheet();
        drop(sb);
        self.parts = parts;
        self.bounds = self.union_bounds();
        self.uid = src.uid;
        self.revision = src.revision;
        self.doc = src.doc;
        self.fonts = src.fonts;
        built
    }

    /// The chunks of `doc` (a later revision of this set's drawing) whose parts a change of
    /// layers `ch` makes stale, and how many chunks of `doc` have no part here (edited ones).
    pub fn layer_stale(&self, doc: &Drawing, ch: &LayerChange) -> (HashSet<usize>, usize) {
        let ours: HashMap<usize, &Arc<Part>> = self.parts.iter().map(|p| (p.key, p)).collect();
        let (mut stale, mut fresh) = (HashSet::new(), 0usize);
        for (k, ents) in chunks(doc, &self.key.space) {
            match ours.get(&k) {
                // The same identity while this set's drawing holds it: the same entities.
                Some(p) if ch.touches(p.deps(ents)) => {
                    stale.insert(k);
                }
                Some(_) => {}
                None => fresh += 1,
            }
        }
        (stale, fresh)
    }

    /// The whole list as one [`DisplayList`] (tests and diagnostics: it copies every part).
    pub fn concat(&self) -> DisplayList {
        let mut out = DisplayList { sheet: self.sheet, ..Default::default() };
        for p in &self.parts {
            out.append(p.list.clone());
        }
        out
    }
}

/// The pieces of the list on screen, by the chunks they draw: what a progressive build shows
/// for a piece until its own is meshed.
#[derive(Debug)]
pub struct Fallback {
    /// The drawing the chunk identities below belong to (held so none can be reused).
    _doc: Arc<Drawing>,
    by_chunks: HashMap<Vec<usize>, (u64, Vec<Arc<Part>>)>,
}

impl Fallback {
    /// The pieces of `set` as they are drawn: `pieces` gives each one's range of `set.parts`
    /// and its key.
    pub fn of(set: &ListSet, pieces: &[(Range<usize>, u64)]) -> Fallback {
        let mut by_chunks = HashMap::with_capacity(pieces.len());
        for (r, key) in pieces {
            if let Some(parts) = set.parts.get(r.clone()) {
                by_chunks.insert(parts.iter().map(|p| p.key).collect(), (*key, parts.to_vec()));
            }
        }
        Fallback { _doc: Arc::clone(&set.doc), by_chunks }
    }
}

/// A set being built a few parts per frame: a rebuild only the view asked for (the old set
/// stays on screen until it is complete), or a progressive build (an open, or a change every
/// part draws), whose pieces are drawn as they are meshed.
#[derive(Debug)]
pub struct Pending {
    pub set: ListSet,
    /// The chunks of `set.doc` in drawing order and the part of each built so far.
    chunks: Vec<usize>,
    built: Vec<Option<Arc<Part>>>,
    /// Layout viewports in each chunk (the parts before a part count against `MAX_VIEWPORTS`).
    viewports: Vec<usize>,
    /// Pieces (ranges of `chunks`) and the keys of those already meshed.
    pub pieces: Vec<Range<usize>>,
    pub meshed: Vec<Option<u64>>,
    /// The order pieces are built in (indices into `pieces`).
    pub order: Vec<usize>,
    /// Drawn while built.
    pub progressive: bool,
    /// What a progressive build shows for each piece until its own is meshed.
    fallback_from: Option<Fallback>,
    pub fallback: Vec<Option<u64>>,
    /// The view a progressive build serves first.
    pub visible: Bounds2,
    /// The part and the piece that a frame left half done.
    work: Option<PartWork>,
    pub mesh: Option<MeshWork>,
}

/// Entities of a chunk sampled to guess whether it shows in the view.
const SAMPLES: usize = 16;

/// A point of `e` cheap to find (no text shaping, no block walk), for the build order.
fn anchor(e: &Entity) -> Option<Vec2> {
    use bidcad_engine::doc::EntityKind as K;
    let p = match &e.kind {
        K::Line(l) => l.a.xy(),
        K::Circle(c) => c.center.xy(),
        K::Arc(a) => a.center.xy(),
        K::Text(t) => t.insert.xy(),
        K::MText(t) => t.insert.xy(),
        K::Insert(i) => i.insert.xy(),
        K::Point(p) => p.p.xy(),
        K::LwPolyline(p) => p.vertices.first()?.p,
        _ => return None,
    };
    p.is_finite().then_some(p)
}

impl Pending {
    /// Start a rebuild for the view of `set` (its `parts` are ignored); parts of `reuse` are
    /// taken over where its build options are the same (a set that only needs a new vertex
    /// origin re-meshes), and where only the area built for differs, those that are the same for
    /// any area (the view was panned).
    pub fn new(set: ListSet, reuse: Option<&ListSet>) -> Pending {
        let same = reuse.filter(|r| r.key == set.key && Arc::ptr_eq(&r.doc, &set.doc) && r.fonts == set.fonts);
        let all = same.is_some_and(|r| options_equal(&r.opts, &set.opts));
        let any = same.is_some_and(|r| r.opts.view.is_some() && options_equal(&Options { view: set.opts.view, ..r.opts.clone() }, &set.opts));
        let kept = same.iter().flat_map(|r| &r.parts).filter(|p| all || (any && !p.list.windowed));
        let old: HashMap<usize, Arc<Part>> = kept.map(|q| (q.key, Arc::clone(q))).collect();
        Pending::start(set, &old, false, None, Bounds2::EMPTY)
    }

    /// Start a progressive build of `set`: `reuse` holds parts still exact for it (by chunk),
    /// `fallback` the pieces on screen to show until each new piece is meshed; the pieces most
    /// in `visible` (and those with nothing to show) are built first.
    pub fn progressive(set: ListSet, reuse: &HashMap<usize, Arc<Part>>, fallback: Option<Fallback>, visible: Bounds2) -> Pending {
        Pending::start(set, reuse, true, fallback, visible)
    }

    fn start(set: ListSet, old: &HashMap<usize, Arc<Part>>, progressive: bool, fallback_from: Option<Fallback>, visible: Bounds2) -> Pending {
        let mut p = Pending {
            set,
            chunks: Vec::new(),
            built: Vec::new(),
            viewports: Vec::new(),
            pieces: Vec::new(),
            meshed: Vec::new(),
            order: Vec::new(),
            progressive,
            fallback_from,
            fallback: Vec::new(),
            visible,
            work: None,
            mesh: None,
        };
        p.plan(old);
        p
    }

    fn plan(&mut self, old: &HashMap<usize, Arc<Part>>) {
        self.work = None;
        self.mesh = None;
        let slices = chunks(&self.set.doc, &self.set.key.space);
        let keys: Vec<usize> = slices.iter().map(|(k, _)| *k).collect();
        let paper = matches!(self.set.key.space, Space::Paper(_));
        self.viewports = slices.iter().map(|(_, ents)| if paper { bidcad_engine::render::viewports_in(*ents) } else { 0 }).collect();
        self.built = keys.iter().map(|k| old.get(k).cloned()).collect();
        self.pieces = partition(keys.iter().copied());
        self.meshed = vec![None; self.pieces.len()];
        self.fallback = match &self.fallback_from {
            Some(f) => self.pieces.iter().map(|r| keys.get(r.clone()).and_then(|ks| f.by_chunks.get(ks)).map(|(k, _)| *k)).collect(),
            None => vec![None; self.pieces.len()],
        };
        self.order = (0..self.pieces.len()).collect();
        if self.progressive {
            // Pieces with nothing on screen first, then those most in the view.
            let score: Vec<(bool, usize)> = self
                .pieces
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let shown = self.fallback.get(i).copied().flatten().is_some();
                    let seen = slices.get(r.clone()).unwrap_or(&[]).iter().map(|(_, ents)| self.sample(ents)).sum::<usize>();
                    (shown, seen)
                })
                .collect();
            self.order.sort_by_key(|&i| score.get(i).map(|&(shown, seen)| (shown, std::cmp::Reverse(seen))));
        }
        self.chunks = keys;
    }

    /// How many of a few entities spread over `ents` lie in the view.
    fn sample(&self, ents: &[Arc<Entity>]) -> usize {
        if self.visible.is_empty() || ents.is_empty() {
            return 0;
        }
        let step = ents.len().div_ceil(SAMPLES).max(1);
        ents.iter().step_by(step).filter_map(|e| anchor(e)).filter(|p| self.visible.contains(*p)).count()
    }

    /// The drawing changed while building: keep the parts of chunks that did not change and
    /// that `keep` (given the part and its chunk) keeps; the context besides that must be the
    /// same (the caller checks it). Parts holding viewports are rebuilt.
    pub fn follow(&mut self, src: Source, keep: &dyn Fn(&Part, &[Arc<Entity>]) -> bool) {
        // Chunk identities of the old and the new drawing can be compared while both are held.
        let ents: HashMap<usize, &[Arc<Entity>]> = chunks(&src.doc, &self.set.key.space).into_iter().collect();
        let old: HashMap<usize, Arc<Part>> = self
            .chunks
            .iter()
            .zip(&self.built)
            .filter_map(|(k, p)| {
                let p = p.as_ref().filter(|p| p.viewports == 0)?;
                let e = ents.get(k)?;
                keep(p, e).then(|| (*k, Arc::clone(p)))
            })
            .collect();
        drop(ents);
        self.set.uid = src.uid;
        self.set.revision = src.revision;
        self.set.doc = src.doc;
        self.set.fonts = src.fonts;
        self.plan(&old);
    }

    /// Whether every part is built.
    pub fn parts_done(&self) -> bool {
        self.built.iter().all(Option::is_some)
    }

    /// The next chunk to build: the first unbuilt one of the first piece in build order that
    /// has one.
    fn next_chunk(&self) -> Option<usize> {
        self.order.iter().filter_map(|&i| self.pieces.get(i)).find_map(|r| r.clone().find(|&c| self.built.get(c).is_some_and(Option::is_none)))
    }

    /// Build the next part (`outlines` as in [`Part::build`]) while `more` says there is time;
    /// what is not ready by then goes on with the next call.
    pub fn build_next(&mut self, serial: &mut u64, outlines: bool, more: &mut dyn FnMut() -> bool) -> Built {
        let Some(i) = self.next_chunk() else { return if self.revalidate() { Built::Part } else { Built::Nothing } };
        let chunks = chunks(&self.set.doc, &self.set.key.space);
        let (Some(&(k, ents)), Some(&key)) = (chunks.get(i), self.chunks.get(i)) else { return Built::Nothing };
        if k != key {
            // The plan no longer matches the drawing (cannot happen: `follow` re-plans); start over.
            self.plan(&HashMap::new());
            return Built::Part;
        }
        let sb = SpaceBuild::new(&self.set.doc, &self.set.key.space, &self.set.opts);
        let mut work = self.work.take().filter(|w| (w.at, w.key) == (i, k)).unwrap_or_else(|| {
            // Out of drawing order the parts before it may not be built yet: their block expansions
            // count as none, which `revalidate` checks once every part is built.
            let expanded = self.built.iter().take(i).flatten().fold(0usize, |n, p| n.saturating_add(p.list.expanded));
            let viewports = self.viewports.iter().take(i).fold(0usize, |n, v| n.saturating_add(*v));
            PartWork::new(i, k, expanded, viewports)
        });
        if !work.advance(&sb, ents, outlines, more) {
            self.work = Some(work);
            return Built::Started;
        }
        if let Some(slot) = self.built.get_mut(i) {
            *slot = Some(Arc::new(work.finish(ents, next_serial(serial))));
        }
        Built::Part
    }

    /// Every part is built: drop the first one built with a block budget that turned out
    /// different (it is rebuilt next, now in drawing order). False when every part is exact.
    fn revalidate(&mut self) -> bool {
        let mut start = 0usize;
        for (i, p) in self.built.iter().enumerate() {
            let Some(p) = p else { return false };
            if !p.reusable(start) {
                if let Some(slot) = self.built.get_mut(i) {
                    *slot = None;
                }
                if let Some(j) = self.pieces.iter().position(|r| r.contains(&i))
                    && let Some(m) = self.meshed.get_mut(j)
                {
                    *m = None;
                }
                self.order = (0..self.pieces.len()).collect();
                return true;
            }
            start = start.saturating_add(p.list.expanded);
        }
        false
    }

    /// The parts of piece `i`, when all are built.
    pub fn piece_parts(&self, i: usize) -> Option<Vec<Arc<Part>>> {
        let r = self.pieces.get(i)?;
        self.built.get(r.clone())?.iter().cloned().collect()
    }

    /// The parts a progressive build draws now: each piece's own once meshed, else its
    /// fallback's (when `live` says that piece is still there).
    pub fn drawn_parts(&self, live: &dyn Fn(u64) -> bool) -> Vec<Arc<Part>> {
        let mut out = Vec::new();
        for (i, r) in self.pieces.iter().enumerate() {
            if self.meshed.get(i).copied().flatten().is_some() {
                out.extend(self.built.get(r.clone()).unwrap_or(&[]).iter().flatten().cloned());
            } else if let (Some(Some(key)), Some(f)) = (self.fallback.get(i), &self.fallback_from)
                && live(*key)
                && let Some((_, parts)) = self.chunks.get(r.clone()).and_then(|ks| f.by_chunks.get(ks))
            {
                out.extend(parts.iter().cloned());
            }
        }
        out
    }

    /// The pieces a progressive build draws now, in drawing order (see [`Pending::drawn_parts`]).
    pub fn drawn_order(&self, live: &dyn Fn(u64) -> bool) -> Vec<u64> {
        self.meshed.iter().zip(&self.fallback).filter_map(|(m, f)| m.or(f.filter(|k| live(*k)))).collect()
    }

    /// Forget every meshed piece and what the fallback showed (the GPU buffers are gone).
    pub fn forget_meshes(&mut self) {
        self.meshed.iter_mut().for_each(|m| *m = None);
        self.fallback_from = None;
        self.fallback.iter_mut().for_each(|f| *f = None);
    }

    /// The finished set (every part built).
    pub fn finish(mut self) -> Option<ListSet> {
        let parts: Option<Vec<Arc<Part>>> = std::mem::take(&mut self.built).into_iter().collect();
        self.set.parts = parts?;
        self.set.bounds = self.set.union_bounds();
        let sb = SpaceBuild::new(&self.set.doc, &self.set.key.space, &self.set.opts);
        self.set.sheet = sb.sheet();
        drop(sb);
        Some(self.set)
    }
}

/// Whether two option sets build the same parts.
pub fn options_equal(a: &Options, b: &Options) -> bool {
    let bits = |v: Option<Bounds2>| v.map(|w| [w.min.x.to_bits(), w.min.y.to_bits(), w.max.x.to_bits(), w.max.y.to_bits()]);
    a.tolerance.to_bits() == b.tolerance.to_bits()
        && a.min_dash.to_bits() == b.min_dash.to_bits()
        && (a.text, a.fill, a.lineweights, a.transparency) == (b.text, b.fill, b.lineweights, b.transparency)
        && a.view_height.to_bits() == b.view_height.to_bits()
        && bits(a.view) == bits(b.view)
        && a.skip_viewport == b.skip_viewport
        && a.plot_style_table.is_none()
        && b.plot_style_table.is_none()
}

fn hash_of(v: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// splitmix64: spreads chunk identities (addresses) over the piece boundaries.
fn mix(k: usize) -> u64 {
    let mut z = (k as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Split a run of chunks into pieces: a piece ends after a chunk whose identity hashes to a
/// boundary (one in [`PIECE_PARTS`]) or at [`MAX_PIECE_PARTS`] chunks. A changed chunk moves
/// only the boundaries around it, so an edit invalidates one or two pieces.
pub fn partition(keys: impl IntoIterator<Item = usize>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let (mut start, mut i) = (0usize, 0usize);
    for k in keys {
        i += 1;
        if i - start >= MAX_PIECE_PARTS || mix(k).is_multiple_of(PIECE_PARTS as u64) {
            out.push(start..i);
            start = i;
        }
    }
    if start < i {
        out.push(start..i);
    }
    out
}

/// The key of a piece made of `parts`, meshed relative to `origin` against `bg`.
pub fn piece_key(parts: &[Arc<Part>], origin: Vec2, bg: Rgb, lwdisplay: bool) -> u64 {
    let serials: Vec<u64> = parts.iter().map(|p| p.serial).collect();
    hash_of((serials, origin.x.to_bits(), origin.y.to_bits(), (bg.0, bg.1, bg.2), lwdisplay))
}

/// The mesh of a piece: its parts' meshes laid end to end.
pub fn mesh_piece(parts: &[Arc<Part>], origin: Vec2, bg: Rgb, lwdisplay: bool) -> MeshData {
    let mut w = MeshWork::new(0, parts);
    w.advance(parts, origin, bg, lwdisplay, &mut || true);
    w.mesh
}

/// One piece of the drawing's mesh, waiting for upload (`pending`) or uploaded (its CPU copy is
/// then dropped).
#[derive(Clone, Debug, Default)]
pub struct Piece {
    pub mesh: MeshData,
    pub pending: bool,
}

/// The pieces of the layers drawn from parts (the drawing and the working viewport's contents):
/// every live one (shown, or prepared for a set still being built) and the order each layer
/// draws its shown ones in.
#[derive(Clone, Debug, Default)]
pub struct DrawingPieces {
    pub pieces: HashMap<u64, Piece>,
    /// The drawing layer's shown pieces, back to front.
    pub order: Vec<u64>,
    /// Changes whenever `order` does.
    pub generation: u64,
    /// The working viewport's contents: its pieces, back to front, and their generation.
    pub vp_order: Vec<u64>,
    pub vp_generation: u64,
    /// A piece waits for upload or an order changed.
    pub dirty: bool,
}

impl DrawingPieces {
    pub fn insert(&mut self, key: u64, mesh: MeshData) {
        self.pieces.insert(key, Piece { mesh, pending: true });
        self.dirty = true;
    }

    pub fn set_order(&mut self, order: Vec<u64>) {
        if order != self.order {
            self.order = order;
            self.generation = self.generation.wrapping_add(1);
            self.dirty = true;
        }
    }

    pub fn set_vp_order(&mut self, order: Vec<u64>) {
        if order != self.vp_order {
            self.vp_order = order;
            self.vp_generation = self.vp_generation.wrapping_add(1);
            self.dirty = true;
        }
    }

    /// The shown pieces and their generation of piece layer `layer` (`None` for other layers).
    pub fn layer(&self, layer: usize) -> Option<(&[u64], u64)> {
        match layer {
            crate::scene::LAYER_DRAWING => Some((&self.order, self.generation)),
            crate::scene::LAYER_VIEWPORT => Some((&self.vp_order, self.vp_generation)),
            _ => None,
        }
    }

    /// Drop every piece neither shown nor in `also`.
    pub fn retain(&mut self, also: &[u64]) {
        let keep: HashSet<u64> = self.order.iter().chain(&self.vp_order).chain(also).copied().collect();
        self.pieces.retain(|k, _| keep.contains(k));
    }

    /// Every pending piece reached the renderer: drop the CPU copies.
    pub fn uploaded(&mut self) {
        for p in self.pieces.values_mut() {
            if p.pending {
                p.pending = false;
                p.mesh = MeshData::default();
            }
        }
        self.dirty = false;
    }

    /// Forget every piece (the renderer's buffers are gone).
    pub fn clear(&mut self) {
        self.pieces.clear();
        self.order.clear();
        self.vp_order.clear();
        self.generation = self.generation.wrapping_add(1);
        self.vp_generation = self.vp_generation.wrapping_add(1);
        self.dirty = true;
    }
}

/// The draw-order breaks of pieces drawn one after another, as one mesh's
/// [`MeshData::breaks`]: each piece's own breaks moved past the elements of the pieces before
/// it. `pieces` gives each piece's breaks and its element totals (fills, lines, quads).
pub fn global_breaks<'a>(pieces: impl IntoIterator<Item = (&'a [[usize; 3]], [usize; 3])>) -> Vec<[usize; 3]> {
    let mut out = Vec::new();
    let mut off = [0usize; 3];
    for (breaks, totals) in pieces {
        for b in breaks {
            out.push([off[0].saturating_add(b[0]), off[1].saturating_add(b[1]), off[2].saturating_add(b[2])]);
        }
        for (o, t) in off.iter_mut().zip(totals) {
            *o = o.saturating_add(t);
        }
    }
    out
}

/// The draw-order groups of pieces drawn one after another, for renderers that keep each
/// piece's groups apart (the 2D canvas): each piece's first group continues the group before
/// it, each later one (after a wipeout) starts a new one. `pieces` gives each piece's key and
/// its number of groups; the result lists, per merged group, its (piece key, group) members.
pub fn merge_groups(pieces: impl IntoIterator<Item = (u64, usize)>) -> Vec<Vec<(u64, usize)>> {
    let mut out: Vec<Vec<(u64, usize)>> = vec![Vec::new()];
    for (key, n) in pieces {
        for j in 0..n.max(1) {
            if j > 0 {
                out.push(Vec::new());
            }
            if let Some(g) = out.last_mut() {
                g.push((key, j));
            }
        }
    }
    out
}

/// Which chunk draws each top-level entity of the shown set, kept up to date as chunks come and
/// go (an edit touches a few chunks; rebuilding the index for a whole drawing would cost as much
/// as the edit saved).
#[derive(Debug, Default)]
pub struct HandleIndex {
    by_handle: HashMap<Handle, usize>,
    /// The handles of each chunk indexed (shared with its part, not the part: a list replaced
    /// by one for another zoom band must not stay alive here).
    chunks: HashMap<usize, Arc<[Handle]>>,
}

impl HandleIndex {
    /// Follow `parts` (the shown set's).
    pub fn sync(&mut self, parts: &[Arc<Part>]) {
        let now: HashMap<usize, &Arc<Part>> = parts.iter().map(|p| (p.key, p)).collect();
        let gone: Vec<usize> = self.chunks.keys().filter(|k| !now.contains_key(k)).copied().collect();
        for k in gone {
            if let Some(handles) = self.chunks.remove(&k) {
                for h in handles.iter() {
                    if self.by_handle.get(h) == Some(&k) {
                        self.by_handle.remove(h);
                    }
                }
            }
        }
        for (k, p) in now {
            if !self.chunks.contains_key(&k) {
                for h in p.handles.iter() {
                    self.by_handle.insert(*h, k);
                }
                self.chunks.insert(k, Arc::clone(&p.handles));
            }
        }
    }

    /// The chunk drawing `h`.
    pub fn chunk_of(&self, h: Handle) -> Option<usize> {
        self.by_handle.get(&h).copied()
    }

    pub fn clear(&mut self) {
        self.by_handle.clear();
        self.chunks.clear();
    }
}
