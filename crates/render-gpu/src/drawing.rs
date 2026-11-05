//! The drawing's display list kept in parts, one per entity-store chunk, and its GPU pieces.
//!
//! The engine's [`EntityStore`](bidcad_engine::doc::EntityStore) keeps entities in chunks of up
//! to a thousand, copy-on-write: an edit gives the chunks it touched a new identity and leaves
//! every other chunk shared with the drawing the renderer holds. A [`ListSet`] is the display
//! list of a space as one [`Part`] per chunk, so
//!
//! - an edit rebuilds only the parts of the chunks it changed ([`ListSet::update`]), as long as
//!   nothing else the tessellation reads changed ([`bidcad_engine::render::same_context`]);
//! - a rebuild only the view asks for (a new zoom band, the view leaving the built area) is
//!   built part by part over several frames ([`Pending`]) while the old set stays on screen.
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
use bidcad_engine::render::{DisplayList, Kind, Options, Sheet, SpaceBuild};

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
    index: OnceLock<HashMap<Handle, Vec<usize>>>,
}

impl Part {
    /// Build chunk `key` holding `ents`; `expanded` and `viewports` count what the parts before
    /// it used (see [`SpaceBuild::part`]).
    pub fn build(sb: &SpaceBuild, key: usize, ents: &[Arc<Entity>], expanded: usize, viewports: usize, serial: u64) -> Part {
        let mut list = sb.part(ents, expanded, viewports);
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
            viewports: bidcad_engine::render::viewports_in(ents),
            index: OnceLock::new(),
        }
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

fn next_serial(serial: &mut u64) -> u64 {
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
            let p = Part::build(&sb, k, ents, expanded, viewports, next_serial(serial));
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

    /// Bring the set up to `src` (same space, same context): parts of unchanged chunks are
    /// kept, the others built now. Returns the parts built.
    pub fn update(&mut self, src: Source, serial: &mut u64) -> usize {
        let old: HashMap<usize, Arc<Part>> = self.parts.iter().map(|p| (p.key, Arc::clone(p))).collect();
        let sb = SpaceBuild::new(&src.doc, &self.key.space, &self.opts);
        let (mut expanded, mut viewports, mut built) = (0usize, 0usize, 0usize);
        let mut parts = Vec::with_capacity(self.parts.len() + 1);
        for (k, ents) in chunks(&src.doc, &self.key.space) {
            let p = match old.get(&k).filter(|p| p.viewports == 0) {
                Some(p) => Arc::clone(p),
                None => {
                    built += 1;
                    Arc::new(Part::build(&sb, k, ents, expanded, viewports, next_serial(serial)))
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

    /// The whole list as one [`DisplayList`] (tests and diagnostics: it copies every part).
    pub fn concat(&self) -> DisplayList {
        let mut out = DisplayList { sheet: self.sheet, ..Default::default() };
        for p in &self.parts {
            out.append(p.list.clone());
        }
        out
    }
}

/// A set being built a few parts per frame (a rebuild only the view asked for).
#[derive(Debug)]
pub struct Pending {
    pub set: ListSet,
    /// The chunks of `set.doc` in drawing order and the part of each built so far.
    chunks: Vec<usize>,
    built: Vec<Option<Arc<Part>>>,
    /// Pieces (ranges of `chunks`) and the keys of those already meshed.
    pub pieces: Vec<Range<usize>>,
    pub meshed: Vec<Option<u64>>,
}

impl Pending {
    /// Start building `set` (its `parts` are ignored); parts of `reuse` are taken over where its
    /// build options are the same (a set that only needs a new vertex origin re-meshes).
    pub fn new(set: ListSet, reuse: Option<&ListSet>) -> Pending {
        let mut p = Pending { set, chunks: Vec::new(), built: Vec::new(), pieces: Vec::new(), meshed: Vec::new() };
        let same = reuse.filter(|r| r.key == p.set.key && options_equal(&r.opts, &p.set.opts) && Arc::ptr_eq(&r.doc, &p.set.doc));
        let old: HashMap<usize, Arc<Part>> = same.map(|r| r.parts.iter().map(|q| (q.key, Arc::clone(q))).collect()).unwrap_or_default();
        p.plan(&old);
        p
    }

    fn plan(&mut self, old: &HashMap<usize, Arc<Part>>) {
        let keys: Vec<usize> = chunks(&self.set.doc, &self.set.key.space).into_iter().map(|(k, _)| k).collect();
        self.built = keys.iter().map(|k| old.get(k).cloned()).collect();
        self.pieces = partition(keys.iter().copied());
        self.meshed = vec![None; self.pieces.len()];
        self.chunks = keys;
    }

    /// The drawing changed while building: keep the parts of chunks that did not change (the
    /// context must be the same; the caller checks it). Parts holding viewports are rebuilt.
    pub fn follow(&mut self, src: Source) {
        let old: HashMap<usize, Arc<Part>> =
            self.chunks.iter().zip(&self.built).filter_map(|(k, p)| p.as_ref().filter(|p| p.viewports == 0).map(|p| (*k, Arc::clone(p)))).collect();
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

    /// Build the next part. False when there was none left.
    pub fn build_next(&mut self, serial: &mut u64) -> bool {
        let Some(i) = self.built.iter().position(Option::is_none) else { return false };
        let chunks = chunks(&self.set.doc, &self.set.key.space);
        let (Some(&(k, ents)), Some(&key)) = (chunks.get(i), self.chunks.get(i)) else { return false };
        if k != key {
            // The plan no longer matches the drawing (cannot happen: `follow` re-plans); start over.
            self.plan(&HashMap::new());
            return true;
        }
        let (mut expanded, mut viewports) = (0usize, 0usize);
        for p in self.built.iter().take(i).flatten() {
            expanded = expanded.saturating_add(p.list.expanded);
            viewports = viewports.saturating_add(p.viewports);
        }
        let sb = SpaceBuild::new(&self.set.doc, &self.set.key.space, &self.set.opts);
        let part = Part::build(&sb, k, ents, expanded, viewports, next_serial(serial));
        if let Some(slot) = self.built.get_mut(i) {
            *slot = Some(Arc::new(part));
        }
        true
    }

    /// The parts of piece `i`, when all are built.
    pub fn piece_parts(&self, i: usize) -> Option<Vec<Arc<Part>>> {
        let r = self.pieces.get(i)?;
        self.built.get(r.clone())?.iter().cloned().collect()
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
    let mut m = MeshData::default();
    mesh::reserve_for(&mut m, parts.iter().map(|p| &p.list));
    for p in parts {
        mesh::build_mesh_into(&mut m, &p.list, origin, bg, lwdisplay);
    }
    m
}

/// One piece of the drawing's mesh, waiting for upload (`pending`) or uploaded (its CPU copy is
/// then dropped).
#[derive(Clone, Debug, Default)]
pub struct Piece {
    pub mesh: MeshData,
    pub pending: bool,
}

/// The drawing layer's pieces: every live one (shown, or prepared for a set still being built)
/// and the order the shown ones are drawn in.
#[derive(Clone, Debug, Default)]
pub struct DrawingPieces {
    pub pieces: HashMap<u64, Piece>,
    /// The shown pieces, back to front.
    pub order: Vec<u64>,
    /// Changes whenever `order` does.
    pub generation: u64,
    /// A piece waits for upload or the order changed.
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

    /// Drop every piece neither shown nor in `also`.
    pub fn retain(&mut self, also: &[u64]) {
        let keep: HashSet<u64> = self.order.iter().chain(also).copied().collect();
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
        self.generation = self.generation.wrapping_add(1);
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
