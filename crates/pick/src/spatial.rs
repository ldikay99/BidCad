//! R-tree spatial index over entity bounds, used by picking, window/crossing/fence selection and
//! object snaps so they look only at entities near the query instead of scanning the space.
//!
//! The index is cached per drawing space and keyed by *content identity*, not by a revision
//! number: the cache holds a clone of the space's [`EntityStore`] (a cheap copy of chunk
//! pointers) and of the block table, and an entry is reused only while the live store still
//! shares every chunk with it ([`EntityStore::same_as`]). Because the cache holds a reference,
//! any edit copies the touched chunk, so a stale index can never be returned — whether the edit
//! came from a command, an interactive prompt mid-command, undo/redo or a script. Undoing back to
//! a cached state reuses its index.
//!
//! Each store chunk gets its own packed tree ([`crate::boxes`]), never mutated afterwards; an edit
//! rebuilds only the trees of the chunks it touched, plus a small top-level tree over the chunk
//! envelopes (one item per chunk) that is bulk-loaded on every build. Trees are never patched with incremental
//! inserts or removals: the tree library's bulk loader produces leaves at different depths, and
//! its R* insertion (forced reinsertion) assumes a balanced tree, so mixing the two panics
//! inside the library. Bounds that are not finite are never handed to the tree either (its
//! sorting compares coordinates with `partial_cmp(..).unwrap()`); those entities are kept in a
//! side list and offered as candidates to every query instead.
//!
//! Queries return candidates in draw order; callers then run exactly the same tests as the
//! brute-force scan, so results are identical (see the parity tests).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use bidcad_doc::{Block, DimStyle, Drawing, Entity, EntityKind, EntityStore, Space};
use bidcad_geom::{Bounds2, BoxTree};

use crate::boxes::Boxes;

/// Spaces with fewer entities than this are scanned directly (building an index costs more).
pub const MIN_INDEXED: usize = 256;
/// Indexes kept alive (open drawings × spaces, plus a few undo states).
const CACHE_SIZE: usize = 4;

/// Whether the tree may hold these bounds: non-empty, finite corners and a finite extent (so no
/// arithmetic inside the tree can produce NaN).
fn indexable(b: &Bounds2) -> bool {
    !b.is_empty() && b.min.is_finite() && b.max.is_finite() && b.width().is_finite() && b.height().is_finite()
}

/// One store chunk's entities, bounds and R-tree, shared between successive indexes while the
/// chunk is unchanged.
struct ChunkIx {
    key: usize,
    ents: Vec<Arc<Entity>>,
    bounds: Vec<Bounds2>,
    /// Made once; never mutated. Items carry the entity's index
    /// within its chunk; draw indices are derived at query time (chunk offset + local index) so
    /// editing one chunk never invalidates another chunk's tree. Its envelope is the union of the
    /// indexed bounds.
    tree: Boxes,
    /// Local indices of xlines and rays (unbounded; candidates for pick and crossing).
    infinite: Vec<u32>,
    /// Local indices of entities whose bounds are not empty but not finite either: never in the
    /// tree, always candidates (the callers' own tests decide, exactly as in a full scan).
    unindexed: Vec<u32>,
}

impl ChunkIx {
    fn build(d: &Drawing, key: usize, items: &[Arc<Entity>]) -> ChunkIx {
        let mut infinite = Vec::new();
        let mut unindexed = Vec::new();
        let mut tree_items = Vec::with_capacity(items.len());
        let mut bounds = Vec::with_capacity(items.len());
        for (i, e) in items.iter().enumerate() {
            let Ok(local) = u32::try_from(i) else { break };
            if matches!(e.kind, EntityKind::XLine(_) | EntityKind::Ray(_)) {
                infinite.push(local);
            }
            let b = crate::outline::entity_bounds(d, e);
            if indexable(&b) {
                tree_items.push(([b.min.x, b.min.y], [b.max.x, b.max.y], local));
            } else if !b.is_empty() {
                unindexed.push(local);
            }
            bounds.push(b);
        }
        let ents = items.get(..bounds.len()).unwrap_or(items).to_vec();
        ChunkIx { key, ents, bounds, tree: Boxes::new(tree_items), infinite, unindexed }
    }
}

/// An R-tree per store chunk over one space's entity bounds. Built incrementally from the
/// previous index: only store chunks that changed are re-measured and get a new tree.
pub struct SpatialIndex {
    store: EntityStore,
    blocks: BTreeMap<String, Arc<Block>>,
    dim_styles: Vec<DimStyle>,
    dimscale: f64,
    /// Annotation scale factor and ANNOALLVISIBLE: annotative objects measure at that scale.
    anno: (u64, bool),
    /// Layers turned off or frozen: block contents on them take no room in their inserts.
    hidden_layers: Vec<String>,
    /// (draw index of the chunk's first entity, chunk), in draw order.
    chunks: Vec<(u32, Arc<ChunkIx>)>,
    /// Chunk envelopes → position in `chunks`; bulk-loaded on every build (a few hundred items at
    /// most) and never mutated.
    top: BoxTree,
    /// Draw indices of xlines and rays.
    infinite: Vec<u32>,
    /// Draw indices of entities with non-finite bounds (always candidates).
    unindexed: Vec<u32>,
    len: usize,
}

/// What annotative objects' bounds depend on besides the objects themselves.
fn anno_key(d: &Drawing) -> (u64, bool) {
    (d.current_anno_scale().factor().to_bits(), d.anno_all_visible())
}

fn hidden_layers(d: &Drawing) -> impl Iterator<Item = &str> {
    d.layers.iter().filter(|l| !l.visible()).map(|l| l.name.as_str())
}

impl SpatialIndex {
    /// Build an index over a store (no caching).
    pub fn build(d: &Drawing, store: &EntityStore) -> SpatialIndex {
        Self::build_from(d, store, None)
    }

    /// Build, reusing `prev`'s per-chunk trees for chunks the two stores share (only when the
    /// bounds context — blocks, dimension styles, DIMSCALE, hidden layers — is the same).
    fn build_from(d: &Drawing, store: &EntityStore, prev: Option<&SpatialIndex>) -> SpatialIndex {
        let prev = prev.filter(|p| p.same_context(d));
        let old: std::collections::HashMap<usize, Arc<ChunkIx>> =
            prev.map(|p| p.chunks.iter().map(|(_, c)| (c.key, c.clone())).collect()).unwrap_or_default();
        Self::of_chunks(d, store, &old)
    }

    /// `old`: chunks of `store` that are measured already, by key.
    fn of_chunks(d: &Drawing, store: &EntityStore, old: &std::collections::HashMap<usize, Arc<ChunkIx>>) -> SpatialIndex {
        let mut chunks = Vec::new();
        let mut offset = 0u32;
        for (key, items) in store.chunk_slices() {
            let c = match old.get(&key) {
                Some(c) if c.ents.len() == items.len() => c.clone(),
                _ => Arc::new(ChunkIx::build(d, key, items)),
            };
            let n = u32::try_from(c.ents.len()).unwrap_or(u32::MAX);
            chunks.push((offset, c));
            offset = offset.saturating_add(n);
        }
        let shifted = |off: u32, local: &[u32]| local.iter().map(move |i| off.saturating_add(*i)).collect::<Vec<_>>();
        let infinite = chunks.iter().flat_map(|(off, c)| shifted(*off, &c.infinite)).collect();
        let unindexed = chunks.iter().flat_map(|(off, c)| shifted(*off, &c.unindexed)).collect();
        let top = BoxTree::bulk_load(
            chunks
                .iter()
                .enumerate()
                .filter_map(|(pos, (_, c))| {
                    let (lo, hi) = c.tree.envelope()?;
                    Some((lo, hi, u32::try_from(pos).ok()?))
                })
                .collect(),
        );
        SpatialIndex {
            store: store.clone(),
            blocks: d.blocks.clone(),
            dim_styles: d.dim_styles.clone(),
            dimscale: d.header.f64("DIMSCALE", 1.0),
            anno: anno_key(d),
            hidden_layers: hidden_layers(d).map(str::to_owned).collect(),
            chunks,
            top,
            infinite,
            unindexed,
            len: usize::try_from(offset).unwrap_or(usize::MAX),
        }
    }

    fn same_context(&self, d: &Drawing) -> bool {
        self.blocks.len() == d.blocks.len()
            && self.blocks.iter().zip(&d.blocks).all(|((ka, a), (kb, b))| ka == kb && Arc::ptr_eq(a, b))
            && self.dimscale.to_bits() == d.header.f64("DIMSCALE", 1.0).to_bits()
            && self.dim_styles == d.dim_styles
            && self.anno == anno_key(d)
            && self.hidden_layers.iter().map(String::as_str).eq(hidden_layers(d))
    }

    fn matches(&self, d: &Drawing, store: &EntityStore) -> bool {
        self.store.same_as(store) && self.same_context(d)
    }

    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    #[inline]
    fn locate(&self, i: u32) -> Option<(&ChunkIx, usize)> {
        let pos = self.chunks.partition_point(|(off, _)| *off <= i).checked_sub(1)?;
        let (off, c) = self.chunks.get(pos)?;
        let local = usize::try_from(i.checked_sub(*off)?).ok()?;
        Some((c, local))
    }
    /// The entity at draw index `i`.
    #[inline]
    pub fn entity(&self, i: u32) -> Option<&Arc<Entity>> {
        let (c, l) = self.locate(i)?;
        c.ents.get(l)
    }
    /// The bounds of the entity at draw index `i` (as `plan::entity_bounds` computes them).
    #[inline]
    pub fn bounds(&self, i: u32) -> Bounds2 {
        self.locate(i).and_then(|(c, l)| c.bounds.get(l).copied()).unwrap_or(Bounds2::EMPTY)
    }
    /// The entity at draw index `i` with its bounds: `(self.entity(i)?, self.bounds(i))` in one
    /// lookup. `hint` remembers the chunk of the previous lookup, so a run of ascending or
    /// descending draw indices (a query's candidates) costs no search.
    #[inline]
    pub fn entity_and_bounds(&self, i: u32, hint: &mut usize) -> Option<(&Arc<Entity>, Bounds2)> {
        let in_hint = self
            .chunks
            .get(*hint)
            .is_some_and(|(off, c)| i.checked_sub(*off).and_then(|l| usize::try_from(l).ok()).is_some_and(|l| l < c.ents.len()));
        // The chunk holding `i` is the last one starting at or before it (as in `locate`).
        let pos = if in_hint { *hint } else { self.chunks.partition_point(|(off, _)| *off <= i).checked_sub(1)? };
        *hint = pos;
        let (off, c) = self.chunks.get(pos)?;
        let l = usize::try_from(i.checked_sub(*off)?).ok()?;
        Some((c.ents.get(l)?, c.bounds.get(l).copied().unwrap_or(Bounds2::EMPTY)))
    }

    /// Draw indices (ascending) of entities whose bounds touch `b`, optionally with the infinite
    /// lines. Entities with non-finite bounds are always included. Returns `None` for a
    /// non-finite query box (callers fall back to a full scan).
    pub fn query(&self, b: &Bounds2, with_infinite: bool) -> Option<Vec<u32>> {
        let mut out: Vec<u32> = self.unindexed.clone();
        if with_infinite {
            out.extend_from_slice(&self.infinite);
        }
        if b.is_empty() {
            out.sort_unstable();
            out.dedup();
            return Some(out);
        }
        if !(b.min.is_finite() && b.max.is_finite()) {
            return None;
        }
        // Pad a little so rounding in the callers' own predicates never loses a candidate.
        let pad = (b.width() + b.height()) * 1e-9 + (b.min.x.abs() + b.min.y.abs() + b.max.x.abs() + b.max.y.abs()) * 1e-12 + 1e-300;
        let (lo, hi) = ([b.min.x - pad, b.min.y - pad], [b.max.x + pad, b.max.y + pad]);
        if !lo.iter().chain(&hi).all(|v| v.is_finite()) {
            return None;
        }
        self.top.for_each_in(lo, hi, &mut |pos| {
            if let Some((off, c)) = usize::try_from(pos).ok().and_then(|pos| self.chunks.get(pos)) {
                c.tree.query_into(lo, hi, *off, &mut out);
            }
        });
        out.sort_unstable();
        out.dedup();
        Some(out)
    }
}

static CACHE: Mutex<Vec<Arc<SpatialIndex>>> = Mutex::new(Vec::new());

/// The cached index for a space, building it when the space changed. `None` when the space
/// doesn't exist or is small enough to scan directly.
pub fn index(d: &Drawing, space: &Space) -> Option<Arc<SpatialIndex>> {
    let store = d.space(space)?;
    if store.len() < MIN_INDEXED {
        return None;
    }
    Some(index_store(d, store))
}

/// The cached index for a store regardless of its size.
pub fn index_store(d: &Drawing, store: &EntityStore) -> Arc<SpatialIndex> {
    {
        let mut cache = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(pos) = cache.iter().position(|ix| ix.matches(d, store)) {
            let ix = cache.remove(pos);
            cache.push(ix.clone());
            return ix;
        }
    }
    // The most recent index is the likeliest ancestor of this store (one edit ago): reuse its
    // unchanged chunks. Build outside the lock so other threads aren't blocked.
    let prev = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).last().cloned();
    keep(Arc::new(SpatialIndex::build_from(d, store, prev.as_deref())))
}

fn keep(ix: Arc<SpatialIndex>) -> Arc<SpatialIndex> {
    let mut cache = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Drop entries whose store this one supersedes cheaply: keep the most recent ones.
    while cache.len() >= CACHE_SIZE {
        cache.remove(0);
    }
    cache.push(ix.clone());
    ix
}

/// An index being made ahead of its first use, a chunk at a time ([`Warming::advance`]): measuring
/// everything at the first move of the cursor over a large drawing would hold that move up.
pub struct Warming {
    store: EntityStore,
    done: std::collections::HashMap<usize, Arc<ChunkIx>>,
}

impl Warming {
    /// Nothing to do (`None`) when `store` is scanned directly, or an index of it or of what it
    /// was an edit ago is there.
    pub fn of(d: &Drawing, store: &EntityStore) -> Option<Warming> {
        if store.len() < MIN_INDEXED {
            return None;
        }
        let cache = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let last = cache.last();
        let known: std::collections::HashSet<usize> =
            last.filter(|p| p.same_context(d)).map(|p| p.chunks.iter().map(|(_, c)| c.key).collect()).unwrap_or_default();
        let missing = store.chunk_slices().filter(|(k, _)| !known.contains(k)).count();
        if missing <= 2 || cache.iter().any(|ix| ix.matches(d, store)) {
            return None;
        }
        Some(Warming { store: store.clone(), done: std::collections::HashMap::new() })
    }

    /// Measure on while `more` says there is time (it is asked after every chunk); `d` must be
    /// the drawing given to [`Warming::of`], unchanged. True when the index is there.
    pub fn advance(&mut self, d: &Drawing, more: &mut dyn FnMut() -> bool) -> bool {
        for (key, items) in self.store.chunk_slices() {
            if let std::collections::hash_map::Entry::Vacant(v) = self.done.entry(key) {
                v.insert(Arc::new(ChunkIx::build(d, key, items)));
                if !more() {
                    return false;
                }
            }
        }
        keep(Arc::new(SpatialIndex::of_chunks(d, &self.store, &self.done)));
        true
    }
}

/// Drop every cached index (frees memory held by closed drawings).
pub fn clear_cache() {
    CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{select, snap};
    use bidcad_doc::{Common, Insert, Text};
    use bidcad_geom::{PolyVertex, Vec2, Vec3};

    struct Rng(u64);
    impl Rng {
        fn f(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
        fn r(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * self.f()
        }
    }

    fn v3(x: f64, y: f64) -> Vec3 {
        Vec3::new(x, y, 0.0)
    }

    /// A random drawing mixing every kind the selection code special-cases, overlapping heavily.
    fn drawing(seed: u64, n: usize) -> Drawing {
        let mut d = Drawing::new_imperial();
        let mut blk = Block {
            xref_overlay: false,
            xref_status: Default::default(),
            name: "B".into(),
            annotative: false,
            base: Vec3::default(),
            entities: EntityStore::new(),
            description: String::new(),
            anonymous: false,
            xref_path: None,
            explodable: true,
            units: 0,
            array: None,
        };
        blk.entities.push(Entity::new(bidcad_doc::Handle(1_000_000), EntityKind::Circle(bidcad_doc::Circle { center: v3(0.0, 0.0), radius: 1.0 })));
        d.blocks.insert("B".into(), Arc::new(blk));
        d.ensure_layer("OFF");
        if let Some(l) = d.layer_mut("OFF") {
            l.on = false;
        }
        let mut r = Rng(seed.max(1));
        for i in 0..n {
            let (x, y) = (r.r(0.0, 100.0), r.r(0.0, 100.0));
            let s = r.r(0.2, 6.0);
            let kind = match i % 10 {
                0 | 1 => EntityKind::Line(bidcad_doc::Line { a: v3(x, y), b: v3(x + r.r(-s, s), y + r.r(-s, s)) }),
                2 => EntityKind::Circle(bidcad_doc::Circle { center: v3(x, y), radius: s * 0.5 }),
                3 => EntityKind::Arc(bidcad_doc::Arc { center: v3(x, y), radius: s * 0.5, start: r.r(0.0, 3.0), end: r.r(3.2, 6.2) }),
                4 => EntityKind::LwPolyline(bidcad_doc::LwPolyline {
                    vertices: (0..5)
                        .map(|k| PolyVertex {
                            p: Vec2::new(x + f64::from(k) * s * 0.3, y + r.r(-s, s) * 0.3),
                            bulge: if k == 1 { 0.5 } else { 0.0 },
                            start_width: 0.0,
                            end_width: 0.0,
                        })
                        .collect(),
                    closed: i % 3 == 0,
                    const_width: 0.0,
                    elevation: 0.0,
                    plinegen: false,
                }),
                5 => EntityKind::Text(Text {
                    insert: v3(x, y),
                    align_pt: None,
                    height: s * 0.3,
                    value: format!("T{i}"),
                    rotation: r.r(0.0, 1.0),
                    width_factor: 1.0,
                    oblique: 0.0,
                    style: "Standard".into(),
                    halign: Default::default(),
                    valign: Default::default(),
                }),
                6 => EntityKind::Point(bidcad_doc::Point { p: v3(x, y), angle: 0.0 }),
                7 => EntityKind::Insert(Insert {
                    block: "B".into(),
                    insert: v3(x, y),
                    scale: Vec3::new(s * 0.3, s * 0.3, 1.0),
                    rotation: 0.0,
                    attribs: Vec::new(),
                    cols: 1,
                    rows: 1,
                    col_spacing: 0.0,
                    row_spacing: 0.0,
                }),
                8 if i % 40 == 8 => EntityKind::XLine(bidcad_doc::RayLine { base: v3(x, y), dir: v3(r.r(-1.0, 1.0), 1.0) }),
                8 if i % 40 == 18 => EntityKind::Ray(bidcad_doc::RayLine { base: v3(x, y), dir: v3(1.0, r.r(-1.0, 1.0)) }),
                _ => EntityKind::Circle(bidcad_doc::Circle { center: v3(x, y), radius: s * 0.1 }),
            };
            let common = if i % 17 == 0 { Common { layer: "OFF".into(), ..Common::default() } } else { Common::default() };
            d.add(&Space::Model, common, kind).unwrap();
        }
        d
    }

    fn forced(d: &Drawing) -> Option<Arc<SpatialIndex>> {
        Some(Arc::new(SpatialIndex::build(d, &d.model)))
    }

    #[test]
    fn pick_parity_with_scan() {
        for seed in [3, 11, 97] {
            let d = drawing(seed, 600);
            let ix = forced(&d);
            let mut r = Rng(seed * 7 + 1);
            let mut hits = 0;
            for k in 0..400 {
                let p = Vec2::new(r.r(-5.0, 105.0), r.r(-5.0, 105.0));
                let ap = [0.05, 0.3, 1.5][k % 3];
                let a = select::pick_with(&d, &Space::Model, &ix, p, ap);
                let b = select::pick_with(&d, &Space::Model, &None, p, ap);
                assert_eq!(a, b, "seed {seed} p {p:?} ap {ap}");
                hits += usize::from(a.is_some());
            }
            assert!(hits > 20, "test should exercise hits ({hits})");
        }
    }

    #[test]
    fn window_and_fence_parity_with_scan() {
        for seed in [5, 23] {
            let d = drawing(seed, 500);
            let ix = forced(&d);
            let mut r = Rng(seed + 100);
            for k in 0..60 {
                let a = Vec2::new(r.r(-10.0, 110.0), r.r(-10.0, 110.0));
                let b = a + Vec2::new(r.r(-40.0, 40.0), r.r(-40.0, 40.0));
                let bx = Bounds2::new(a, b);
                for crossing in [false, true] {
                    let x = select::select_window_with(&d, &Space::Model, &ix, bx, crossing);
                    let y = select::select_window_with(&d, &Space::Model, &None, bx, crossing);
                    assert_eq!(x, y, "seed {seed} box {bx:?} crossing {crossing}");
                }
                let fence: Vec<Vec2> = (0..(2 + k % 3)).map(|_| Vec2::new(r.r(0.0, 100.0), r.r(0.0, 100.0))).collect();
                assert_eq!(select::select_fence_with(&d, &Space::Model, &ix, &fence), select::select_fence_with(&d, &Space::Model, &None, &fence));
            }
        }
    }

    #[test]
    fn osnap_parity_with_scan() {
        let d = drawing(41, 500);
        let ix = forced(&d);
        let mut r = Rng(9);
        let modes = [
            snap::mode::END | snap::mode::MID | snap::mode::CEN | snap::mode::INT,
            snap::mode::QUA | snap::mode::NEA | snap::mode::INS | snap::mode::NOD,
            0x3fff,
        ];
        let mut hits = 0;
        for k in 0..300 {
            let p = Vec2::new(r.r(0.0, 100.0), r.r(0.0, 100.0));
            let base = if k % 2 == 0 { Some(Vec2::new(r.r(0.0, 100.0), r.r(0.0, 100.0))) } else { None };
            let m = modes[k % 3];
            let a = snap::osnap_with(&d, &Space::Model, &ix, p, 1.0, m, base, false);
            let b = snap::osnap_with(&d, &Space::Model, &None, p, 1.0, m, base, false);
            assert_eq!(a, b, "p {p:?} mode {m}");
            hits += usize::from(a.is_some());
        }
        assert!(hits > 20);
    }

    #[test]
    fn hostile_queries_match_scan() {
        let d = drawing(77, 300);
        let ix = forced(&d);
        for (p, ap) in
            [(Vec2::new(f64::NAN, 1.0), 1.0), (Vec2::new(1.0, 1.0), f64::NAN), (Vec2::new(f64::INFINITY, 0.0), 1.0), (Vec2::new(50.0, 50.0), 1e300)]
        {
            assert_eq!(select::pick_with(&d, &Space::Model, &ix, p, ap), select::pick_with(&d, &Space::Model, &None, p, ap));
        }
        let bx = Bounds2 { min: Vec2::new(f64::NEG_INFINITY, 0.0), max: Vec2::new(f64::INFINITY, 50.0) };
        assert_eq!(select::select_window_with(&d, &Space::Model, &ix, bx, true), select::select_window_with(&d, &Space::Model, &None, bx, true));
    }

    #[test]
    fn cached_index_follows_edits() {
        let mut d = drawing(13, 400);
        let first = index(&d, &Space::Model).unwrap();
        assert!(Arc::ptr_eq(&first, &index(&d, &Space::Model).unwrap()), "unchanged drawing reuses its index");
        // Move a line far away: the cached index must not be reused.
        let h = d.model.iter().find(|e| matches!(e.kind, EntityKind::Line(_)) && d.is_visible(e)).unwrap().handle;
        d.modify_entity(h, |e| {
            if let EntityKind::Line(l) = &mut e.kind {
                l.a = v3(500.0, 500.0);
                l.b = v3(501.0, 500.0);
            }
        })
        .unwrap();
        let second = index(&d, &Space::Model).unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(select::pick(&d, &Space::Model, Vec2::new(500.5, 500.0), 0.1), Some(h));
        // A new entity is found too.
        let nh = d.add(&Space::Model, Common::default(), EntityKind::Circle(bidcad_doc::Circle { center: v3(-300.0, 0.0), radius: 1.0 })).unwrap();
        assert_eq!(select::pick(&d, &Space::Model, Vec2::new(-299.0, 0.0), 0.1), Some(nh));
        // Redefining the block changes insert bounds: the index is rebuilt.
        let before = index(&d, &Space::Model).unwrap();
        let mut blk = (**d.blocks.get("B").unwrap()).clone();
        blk.entities.push(Entity::new(bidcad_doc::Handle(2_000_000), EntityKind::Circle(bidcad_doc::Circle { center: v3(0.0, 0.0), radius: 50.0 })));
        d.blocks.insert("B".into(), Arc::new(blk));
        assert!(!Arc::ptr_eq(&before, &index(&d, &Space::Model).unwrap()));
    }

    /// Hiding a layer used inside a block shrinks its inserts' bounds without touching the
    /// space or the block table: the index must not be reused.
    #[test]
    fn index_follows_layer_visibility_inside_blocks() {
        let mut d = Drawing::new_imperial();
        let mut blk = (**drawing(1, 0).blocks.get("B").unwrap()).clone();
        let big = Common { layer: "HID".into(), ..Common::default() };
        blk.entities.push(Entity {
            handle: bidcad_doc::Handle(2_000_000),
            common: big,
            kind: EntityKind::Circle(bidcad_doc::Circle { center: v3(0.0, 0.0), radius: 50.0 }),
        });
        d.blocks.insert("B".into(), Arc::new(blk));
        d.ensure_layer("HID");
        for i in 0..MIN_INDEXED {
            let x = 1000.0 + i as f64;
            d.add(&Space::Model, Common::default(), EntityKind::Line(bidcad_doc::Line { a: v3(x, 0.0), b: v3(x, 1.0) })).unwrap();
        }
        let insert = Insert {
            block: "B".into(),
            insert: v3(0.0, 0.0),
            scale: Vec3::new(1.0, 1.0, 1.0),
            rotation: 0.0,
            attribs: Vec::new(),
            cols: 1,
            rows: 1,
            col_spacing: 0.0,
            row_spacing: 0.0,
        };
        let h = d.add(&Space::Model, Common::default(), EntityKind::Insert(insert)).unwrap();
        let small = Bounds2::new(Vec2::new(-2.0, -2.0), Vec2::new(2.0, 2.0));
        let shown = SpatialIndex::build(&d, &d.model);
        assert!(select::select_window(&d, &Space::Model, small, false).is_empty());

        d.layer_mut("HID").unwrap().on = false;
        assert!(!shown.matches(&d, &d.model));
        let reused = SpatialIndex::build_from(&d, &d.model, Some(&shown));
        let fresh = SpatialIndex::build(&d, &d.model);
        let last = u32::try_from(MIN_INDEXED).unwrap();
        assert_eq!(reused.bounds(last), fresh.bounds(last));
        assert_eq!(select::select_window(&d, &Space::Model, small, false), vec![h]);
    }

    /// Entities whose bounds are not finite never reach the tree (its sorting would panic on
    /// NaN) but are still offered to every query, so picking matches a full scan.
    #[test]
    fn non_finite_bounds_are_kept_out_of_the_tree() {
        let mut d = drawing(19, 600);
        let hs = d.model.handles();
        for (k, h) in hs.iter().take(40).enumerate() {
            let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX][k % 4];
            d.modify_entity(*h, |e| e.kind = EntityKind::Line(bidcad_doc::Line { a: v3(bad, 0.0), b: v3(-bad, 1e308) })).unwrap();
        }
        let ix = forced(&d);
        for p in [Vec2::new(0.0, 0.0), Vec2::new(50.0, 50.0), Vec2::new(1e300, 1e308)] {
            assert_eq!(select::pick_with(&d, &Space::Model, &ix, p, 1.0), select::pick_with(&d, &Space::Model, &None, p, 1.0));
        }
        let bx = Bounds2::new(Vec2::new(-1.0, -1.0), Vec2::new(60.0, 60.0));
        assert_eq!(select::select_window_with(&d, &Space::Model, &ix, bx, true), select::select_window_with(&d, &Space::Model, &None, bx, true));
    }

    #[derive(Debug, Clone)]
    enum Op {
        Add(f64, f64, f64),
        Move(usize, f64, f64),
        Remove(usize),
        ToBack(usize),
        Hostile(usize, u8),
    }

    fn op() -> impl proptest::strategy::Strategy<Value = Op> {
        use proptest::prelude::*;
        prop_oneof![
            (-50.0..150.0f64, -50.0..150.0f64, 0.01..10.0f64).prop_map(|(x, y, r)| Op::Add(x, y, r)),
            (any::<usize>(), -40.0..40.0f64, -40.0..40.0f64).prop_map(|(i, dx, dy)| Op::Move(i, dx, dy)),
            any::<usize>().prop_map(Op::Remove),
            any::<usize>().prop_map(Op::ToBack),
            (any::<usize>(), any::<u8>()).prop_map(|(i, k)| Op::Hostile(i, k)),
        ]
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig { cases: 32, ..proptest::prelude::ProptestConfig::default() })]

        /// Chains of incremental rebuilds after arbitrary edits (including hostile coordinates)
        /// never panic and always answer like a fresh build and like a full scan.
        #[test]
        fn incremental_rebuilds_match_fresh_build_and_scan(
            ops in proptest::collection::vec(op(), 1..40),
            probes in proptest::collection::vec((-60.0..160.0f64, -60.0..160.0f64, 0.05..20.0f64), 1..12),
        ) {
            let mut d = drawing(29, 2500);
            let mut prev = Arc::new(SpatialIndex::build(&d, &d.model));
            for o in ops {
                let hs = d.model.handles();
                let pick = |i: usize| hs.get(i % hs.len().max(1)).copied();
                match o {
                    Op::Add(x, y, r) => {
                        d.add(&Space::Model, Common::default(), EntityKind::Circle(bidcad_doc::Circle { center: v3(x, y), radius: r })).unwrap();
                    }
                    Op::Move(i, dx, dy) => {
                        if let Some(h) = pick(i) {
                            let _ = d.modify_entity(h, |e| e.kind.transform(&bidcad_geom::Mat3::translate(Vec2::new(dx, dy))));
                        }
                    }
                    Op::Remove(i) => {
                        if let Some(h) = pick(i) {
                            d.model.remove(h);
                        }
                    }
                    Op::ToBack(i) => {
                        if let Some(h) = pick(i) {
                            d.model.send_to_back(h);
                        }
                    }
                    Op::Hostile(i, k) => {
                        let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN, 1e308][usize::from(k) % 6];
                        if let Some(h) = pick(i) {
                            let _ = d.modify_entity(h, |e| e.kind = EntityKind::Circle(bidcad_doc::Circle { center: v3(bad, 1.0), radius: 1e308 }));
                        }
                    }
                }
                let inc = Arc::new(SpatialIndex::build_from(&d, &d.model, Some(&prev)));
                let fresh = SpatialIndex::build(&d, &d.model);
                proptest::prop_assert_eq!(inc.len(), fresh.len());
                let some = Some(inc.clone());
                for &(x, y, w) in &probes {
                    let b = Bounds2::new(Vec2::new(x, y), Vec2::new(x + w, y + w));
                    proptest::prop_assert_eq!(inc.query(&b, true), fresh.query(&b, true));
                    let p = Vec2::new(x, y);
                    proptest::prop_assert_eq!(select::pick_with(&d, &Space::Model, &some, p, w / 10.0), select::pick_with(&d, &Space::Model, &None, p, w / 10.0));
                    proptest::prop_assert_eq!(
                        select::select_window_with(&d, &Space::Model, &some, b, true),
                        select::select_window_with(&d, &Space::Model, &None, b, true)
                    );
                }
                prev = inc;
            }
        }
    }

    #[test]
    fn small_spaces_are_scanned() {
        let d = drawing(1, MIN_INDEXED - 1);
        assert!(index(&d, &Space::Model).is_none());
        assert!(index(&d, &Space::Paper("nope".into())).is_none());
    }

    #[test]
    fn incremental_index_matches_fresh_build() {
        let mut d = drawing(7, 3000);
        let mut r = Rng(99);
        let mut prev = SpatialIndex::build(&d, &d.model);
        for step in 0..60 {
            let hs = d.model.handles();
            let h = hs[(r.f() * hs.len() as f64) as usize % hs.len()];
            match step % 4 {
                0 => {
                    d.model.remove(h);
                }
                1 => {
                    let c = v3(r.r(-50.0, 150.0), r.r(-50.0, 150.0));
                    d.add(&Space::Model, Common::default(), EntityKind::Circle(bidcad_doc::Circle { center: c, radius: r.r(0.1, 5.0) })).unwrap();
                }
                2 => {
                    d.model.send_to_back(h);
                }
                _ => {
                    let (dx, dy) = (r.r(-20.0, 20.0), r.r(-20.0, 20.0));
                    d.modify_entity(h, |e| e.kind.transform(&bidcad_geom::Mat3::translate(Vec2::new(dx, dy)))).unwrap();
                }
            }
            let inc = SpatialIndex::build_from(&d, &d.model, Some(&prev));
            let fresh = SpatialIndex::build(&d, &d.model);
            assert_eq!(inc.len(), fresh.len());
            for _ in 0..20 {
                let c = Vec2::new(r.r(-50.0, 150.0), r.r(-50.0, 150.0));
                let w = r.r(0.1, 30.0);
                let b = Bounds2::new(c, c + Vec2::new(w, w));
                let (a, f) = (inc.query(&b, true).unwrap(), fresh.query(&b, true).unwrap());
                assert_eq!(a, f, "step {step}");
                for i in a {
                    assert_eq!(inc.entity(i).map(|e| e.handle), fresh.entity(i).map(|e| e.handle));
                }
            }
            prev = inc;
        }
    }

    /// The hinted lookup answers exactly what `entity` + `bounds` answer, whatever the order of
    /// the indices and the hint left by the previous lookup (several store chunks).
    #[test]
    fn hinted_lookup_matches_entity_and_bounds() {
        let d = drawing(5, 3000);
        let ix = SpatialIndex::build(&d, &d.model);
        assert!(ix.chunks.len() > 2, "the test needs several chunks ({})", ix.chunks.len());
        let n = u32::try_from(ix.len()).unwrap();
        let mut r = Rng(42);
        let random: Vec<u32> = (0..2000).map(|_| (r.f() * f64::from(n + 20)) as u32).collect();
        let orders: [Vec<u32>; 3] = [(0..n + 5).collect(), (0..n + 5).rev().collect(), random];
        for order in orders {
            let mut hint = 0;
            for i in order {
                let got = ix.entity_and_bounds(i, &mut hint);
                let want = ix.entity(i).map(|e| (e, ix.bounds(i)));
                assert_eq!(got.map(|(e, b)| (Arc::as_ptr(e), b)), want.map(|(e, b)| (Arc::as_ptr(e), b)), "index {i}");
            }
        }
        // A stale hint past the end is ignored.
        let mut hint = usize::MAX;
        assert_eq!(ix.entity_and_bounds(0, &mut hint).map(|(e, _)| Arc::as_ptr(e)), ix.entity(0).map(Arc::as_ptr));
    }

    #[test]
    fn an_index_made_ahead_is_the_one_that_is_used() {
        let mut d = drawing(77, 5000);
        let chunks = d.model.chunk_slices().count();
        assert!(chunks > 3);
        let mut w = Warming::of(&d, &d.model).unwrap();
        let mut steps = 0;
        while !w.advance(&d, &mut || false) {
            steps += 1;
        }
        assert_eq!(steps, chunks, "a chunk at a time");
        // It is there now, and nothing is left to do.
        assert!(Warming::of(&d, &d.model).is_none());
        let (made, fresh) = (index_store(&d, &d.model), SpatialIndex::build(&d, &d.model));
        let b = Bounds2::new(Vec2::new(20.0, 20.0), Vec2::new(60.0, 40.0));
        assert_eq!(made.query(&b, true), fresh.query(&b, true));
        // After an edit only its chunk is measured, when it is needed.
        d.add(&Space::Model, Common::default(), EntityKind::Circle(bidcad_doc::Circle { center: v3(1.0, 1.0), radius: 1.0 })).unwrap();
        assert!(Warming::of(&d, &d.model).is_none());
        // Small drawings are looked through as they are.
        let small = drawing(78, 100);
        assert!(Warming::of(&small, &small.model).is_none());
    }
}
