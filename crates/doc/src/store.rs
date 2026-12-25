//! A copy-on-write entity store with draw order.
//!
//! Entities live in chunks (`Arc<Vec<Arc<Entity>>>`) in draw order, and a sharded handle index
//! maps each handle to the stable id of its chunk. Cloning a store (an undo snapshot) copies
//! only the chunk and shard pointers; an edit copies one chunk and one shard.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

use crate::digest::{Seq, digest_of};
use crate::{Entity, Handle};

const CHUNK_MAX: usize = 1024;
const SHARDS: usize = 64;

#[derive(Clone, Debug, Default)]
struct Chunk {
    id: u32,
    /// Changed only through the methods below, which keep `marks` in step.
    items: Vec<Arc<Entity>>,
    marks: Marks,
}

/// What a chunk knows of the digests of its objects. Nothing is kept until somebody asks for one.
#[derive(Debug, Default)]
struct Marks {
    /// One for each object of the chunk; 0: not worked out yet.
    each: OnceLock<Vec<AtomicU64>>,
    /// Of the chunk as a whole.
    all: OnceLock<Seq>,
}

impl Clone for Marks {
    fn clone(&self) -> Marks {
        let each = self.each.get().map(|v| OnceLock::from(v.iter().map(|m| AtomicU64::new(m.load(Relaxed))).collect::<Vec<_>>()));
        Marks { each: each.unwrap_or_default(), all: self.all.clone() }
    }
}

impl Chunk {
    /// The marks, to follow a change of the items; the digest of the whole is no longer right.
    fn marks_mut(&mut self) -> Option<&mut Vec<AtomicU64>> {
        self.marks.all = OnceLock::new();
        self.marks.each.get_mut()
    }
    fn push(&mut self, e: Arc<Entity>) {
        self.items.push(e);
        if let Some(m) = self.marks_mut() {
            m.push(AtomicU64::new(0));
        }
    }
    /// `i` may be the length at most.
    fn insert(&mut self, i: usize, e: Arc<Entity>) {
        let i = i.min(self.items.len());
        self.items.insert(i, e);
        if let Some(m) = self.marks_mut() {
            m.insert(i.min(m.len()), AtomicU64::new(0));
        }
    }
    fn remove(&mut self, h: Handle) -> Option<Arc<Entity>> {
        let i = self.items.iter().position(|x| x.handle == h)?;
        if let Some(m) = self.marks_mut()
            && i < m.len()
        {
            m.remove(i);
        }
        Some(self.items.remove(i))
    }
    /// The object `h`, to change or replace it.
    fn slot(&mut self, h: Handle) -> Option<&mut Arc<Entity>> {
        let i = self.items.iter().position(|x| x.handle == h)?;
        if let Some(m) = self.marks_mut().and_then(|m| m.get_mut(i)) {
            *m = AtomicU64::new(0);
        }
        self.items.get_mut(i)
    }
    /// The items from `i` on, taken out of this chunk.
    fn split_off(&mut self, i: usize) -> Chunk {
        let i = i.min(self.items.len());
        let items = self.items.split_off(i);
        let each = self.marks_mut().map(|m| OnceLock::from(m.split_off(i.min(m.len())))).unwrap_or_default();
        Chunk { id: self.id, items, marks: Marks { each, all: OnceLock::new() } }
    }
    fn sequence(&self) -> Seq {
        *self.marks.all.get_or_init(|| {
            let marks = self.marks.each.get_or_init(|| self.items.iter().map(|_| AtomicU64::new(0)).collect());
            let mut all = Seq::default();
            for (i, e) in self.items.iter().enumerate() {
                let known = marks.get(i).map_or(0, |m| m.load(Relaxed));
                let d = if known != 0 { known } else { digest_of(&**e).max(1) };
                if known == 0
                    && let Some(m) = marks.get(i)
                {
                    m.store(d, Relaxed);
                }
                all.push(d);
            }
            all
        })
    }
}

#[derive(Clone, Debug)]
pub struct EntityStore {
    chunks: Vec<Arc<Chunk>>,
    shards: Vec<Arc<HashMap<Handle, u32>>>,
    len: usize,
    next_chunk: u32,
}

impl Default for EntityStore {
    fn default() -> Self {
        EntityStore { chunks: Vec::new(), shards: (0..SHARDS).map(|_| Arc::new(HashMap::new())).collect(), len: 0, next_chunk: 0 }
    }
}

impl PartialEq for EntityStore {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().zip(other.iter()).all(|(a, b)| a == b)
    }
}

fn shard_of(h: Handle) -> usize {
    // Fibonacci hashing spreads sequential handles across shards.
    ((h.0.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize) % SHARDS
}

impl EntityStore {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// Iterate in draw order.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<Entity>> + '_ {
        self.chunks.iter().flat_map(|c| c.items.iter())
    }
    pub fn handles(&self) -> Vec<Handle> {
        self.iter().map(|e| e.handle).collect()
    }
    pub fn contains(&self, h: Handle) -> bool {
        self.chunk_id(h).is_some()
    }
    fn chunk_id(&self, h: Handle) -> Option<u32> {
        self.shards.get(shard_of(h)).and_then(|s| s.get(&h).copied())
    }
    fn chunk_pos(&self, id: u32) -> Option<usize> {
        self.chunks.iter().position(|c| c.id == id)
    }
    pub fn get(&self, h: Handle) -> Option<&Arc<Entity>> {
        let pos = self.chunk_pos(self.chunk_id(h)?)?;
        self.chunks.get(pos)?.items.iter().find(|e| e.handle == h)
    }
    fn set_index(&mut self, h: Handle, chunk: Option<u32>) {
        if let Some(shard) = self.shards.get_mut(shard_of(h)) {
            let m = Arc::make_mut(shard);
            match chunk {
                Some(c) => {
                    m.insert(h, c);
                }
                None => {
                    m.remove(&h);
                }
            }
        }
    }
    fn new_chunk(&mut self) -> Arc<Chunk> {
        let id = self.next_chunk;
        self.next_chunk = self.next_chunk.wrapping_add(1);
        Arc::new(Chunk { id, items: Vec::with_capacity(64), marks: Marks::default() })
    }
    /// Append on top of the draw order. Replaces an entity with the same handle in place.
    pub fn push(&mut self, e: Entity) {
        if self.contains(e.handle) {
            self.replace(e);
            return;
        }
        let needs_new = self.chunks.last().is_none_or(|c| c.items.len() >= CHUNK_MAX);
        if needs_new {
            let c = self.new_chunk();
            self.chunks.push(c);
        }
        let h = e.handle;
        let Some(last) = self.chunks.last_mut() else { return };
        let chunk = Arc::make_mut(last);
        chunk.push(Arc::new(e));
        let id = chunk.id;
        self.set_index(h, Some(id));
        self.len += 1;
    }
    /// Insert at the bottom of the draw order.
    pub fn push_front(&mut self, e: Entity) {
        if self.contains(e.handle) {
            self.replace(e);
            return;
        }
        let needs_new = self.chunks.first().is_none_or(|c| c.items.len() >= CHUNK_MAX);
        if needs_new {
            let c = self.new_chunk();
            self.chunks.insert(0, c);
        }
        let h = e.handle;
        let Some(first) = self.chunks.first_mut() else { return };
        let chunk = Arc::make_mut(first);
        chunk.insert(0, Arc::new(e));
        let id = chunk.id;
        self.set_index(h, Some(id));
        self.len += 1;
    }
    /// Replace the entity with the same handle, keeping its draw position. Returns false if absent.
    pub fn replace(&mut self, e: Entity) -> bool {
        let Some(id) = self.chunk_id(e.handle) else { return false };
        let Some(pos) = self.chunk_pos(id) else { return false };
        let Some(c) = self.chunks.get_mut(pos) else { return false };
        if let Some(slot) = Arc::make_mut(c).slot(e.handle) {
            *slot = Arc::new(e);
            true
        } else {
            false
        }
    }
    pub fn remove(&mut self, h: Handle) -> Option<Arc<Entity>> {
        let id = self.chunk_id(h)?;
        let pos = self.chunk_pos(id)?;
        let c = self.chunks.get_mut(pos)?;
        let chunk = Arc::make_mut(c);
        let e = chunk.remove(h)?;
        let empty = chunk.items.is_empty();
        if empty {
            self.chunks.remove(pos);
        }
        self.set_index(h, None);
        self.len = self.len.saturating_sub(1);
        Some(e)
    }
    /// Modify an entity in place through a closure (copy-on-write).
    pub fn modify<F: FnOnce(&mut Entity)>(&mut self, h: Handle, f: F) -> bool {
        let Some(id) = self.chunk_id(h) else { return false };
        let Some(pos) = self.chunk_pos(id) else { return false };
        let Some(c) = self.chunks.get_mut(pos) else { return false };
        match Arc::make_mut(c).slot(h) {
            Some(slot) => {
                f(Arc::make_mut(slot));
                true
            }
            None => false,
        }
    }
    pub fn bring_to_front(&mut self, h: Handle) -> bool {
        match self.remove(h) {
            Some(e) => {
                self.push(Arc::unwrap_or_clone(e));
                true
            }
            None => false,
        }
    }
    pub fn send_to_back(&mut self, h: Handle) -> bool {
        match self.remove(h) {
            Some(e) => {
                self.push_front(Arc::unwrap_or_clone(e));
                true
            }
            None => false,
        }
    }
    /// Move `h` directly above (`above`) or under `anchor` in the draw order. False (and nothing
    /// moves) when either is absent or they are the same object.
    pub fn move_next_to(&mut self, h: Handle, anchor: Handle, above: bool) -> bool {
        if h == anchor || !self.contains(anchor) {
            return false;
        }
        let Some(e) = self.remove(h) else { return false };
        let at = self.chunk_id(anchor).and_then(|id| Some((id, self.chunk_pos(id)?)));
        let Some((id, pos)) = at else {
            // Unreachable in practice (the anchor was present); keep the object on top.
            self.push(Arc::unwrap_or_clone(e));
            return false;
        };
        let Some(c) = self.chunks.get_mut(pos) else {
            // Unreachable in practice too; never lose the object.
            self.push(Arc::unwrap_or_clone(e));
            return false;
        };
        let chunk = Arc::make_mut(c);
        let i = chunk.items.iter().position(|x| x.handle == anchor).unwrap_or(chunk.items.len());
        let i = if above { (i + 1).min(chunk.items.len()) } else { i };
        chunk.insert(i, e);
        let split = chunk.items.len() > 2 * CHUNK_MAX;
        self.set_index(h, Some(id));
        self.len += 1;
        if split {
            self.split_chunk(pos);
        }
        true
    }
    /// Split an oversized chunk in two, keeping the order.
    fn split_chunk(&mut self, pos: usize) {
        let id = self.new_chunk().id;
        let Some(c) = self.chunks.get_mut(pos) else { return };
        let chunk = Arc::make_mut(c);
        let mut new = chunk.split_off(chunk.items.len() / 2);
        new.id = id;
        let moved: Vec<Handle> = new.items.iter().map(|e| e.handle).collect();
        self.chunks.insert(pos + 1, Arc::new(new));
        for h in moved {
            self.set_index(h, Some(id));
        }
    }
    /// Reorder the whole store by a key (stable: equal keys keep their order).
    pub fn sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&Entity) -> K) {
        let mut items: Vec<Arc<Entity>> = self.iter().cloned().collect();
        items.sort_by_cached_key(|e| key(e));
        *self = EntityStore::default();
        for e in items {
            let needs_new = self.chunks.last().is_none_or(|c| c.items.len() >= CHUNK_MAX);
            if needs_new {
                let c = self.new_chunk();
                self.chunks.push(c);
            }
            let h = e.handle;
            let Some(last) = self.chunks.last_mut() else { return };
            let chunk = Arc::make_mut(last);
            chunk.push(e);
            let id = chunk.id;
            self.set_index(h, Some(id));
            self.len += 1;
        }
    }
    /// True when `other` shares every chunk with `self` (same draw order, same entities). Holding
    /// a clone of a store makes this exact: any edit to the original copies the touched chunk.
    pub fn same_as(&self, other: &EntityStore) -> bool {
        self.len == other.len && self.chunks.len() == other.chunks.len() && self.chunks.iter().zip(&other.chunks).all(|(a, b)| Arc::ptr_eq(a, b))
    }
    /// The chunks in draw order as (identity key, entities). A key is stable for as long as any
    /// clone of this store is alive and changes whenever the chunk is edited (copy-on-write), so
    /// caches holding a clone can reuse per-chunk work.
    pub fn chunk_slices(&self) -> impl Iterator<Item = (usize, &[Arc<Entity>])> + '_ {
        self.chunks.iter().map(|c| (Arc::as_ptr(c) as usize, c.items.as_slice()))
    }
    /// Work out the digests of one chunk of [`EntityStore::chunk_slices`] now, so that
    /// [`EntityStore::digest`] need not.
    pub fn warm(&self, chunk: usize) {
        if let Some(c) = self.chunks.get(chunk) {
            c.sequence();
        }
    }
    /// The digests of the objects in draw order, put together ([`EntityStore::digest`]).
    pub(crate) fn sequence(&self) -> Seq {
        let mut all = Seq::default();
        for c in &self.chunks {
            all.append(c.sequence());
        }
        all
    }
    /// Put `items` directly above `after` in the draw order (`None`: at the bottom), in their
    /// order. False, and nothing changes, when `after` or one of them is not as it must be: `after`
    /// absent, or an object that is there already.
    pub fn insert_run(&mut self, after: Option<Handle>, items: Vec<Arc<Entity>>) -> bool {
        let mut new = std::collections::HashSet::new();
        if items.iter().any(|e| self.contains(e.handle) || !new.insert(e.handle)) {
            return false;
        }
        drop(new);
        let on_top = match after {
            Some(h) if !self.contains(h) => return false,
            Some(h) => self.last().is_some_and(|e| e.handle == h),
            None => self.is_empty(),
        };
        if on_top {
            for e in items {
                self.push_shared(e);
            }
            return true;
        }
        let (mut pos, mut at) = match after.and_then(|h| Some((h, self.chunk_pos(self.chunk_id(h)?)?))) {
            Some((h, pos)) => (pos, self.chunks.get(pos).and_then(|c| c.items.iter().position(|x| x.handle == h)).map_or(0, |i| i + 1)),
            None => (0, 0),
        };
        for e in items {
            let Some(c) = self.chunks.get_mut(pos) else { return false };
            let chunk = Arc::make_mut(c);
            let (h, id) = (e.handle, chunk.id);
            chunk.insert(at, e);
            let split = chunk.items.len() > 2 * CHUNK_MAX;
            self.set_index(h, Some(id));
            self.len += 1;
            at += 1;
            if split {
                self.split_chunk(pos);
                let first = self.chunks.get(pos).map_or(0, |c| c.items.len());
                if at > first {
                    at -= first;
                    pos += 1;
                }
            }
        }
        true
    }
    /// Append an object that is not in the store yet, without copying it.
    fn push_shared(&mut self, e: Arc<Entity>) {
        if self.chunks.last().is_none_or(|c| c.items.len() >= CHUNK_MAX) {
            let c = self.new_chunk();
            self.chunks.push(c);
        }
        let h = e.handle;
        let Some(last) = self.chunks.last_mut() else { return };
        let chunk = Arc::make_mut(last);
        chunk.push(e);
        let id = chunk.id;
        self.set_index(h, Some(id));
        self.len += 1;
    }
    /// The last entity in draw order (desktop CAD's "Last" selection).
    pub fn last(&self) -> Option<&Arc<Entity>> {
        self.chunks.last().and_then(|c| c.items.last())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntityKind, Point};
    use bidcad_geom::Vec2;

    fn ent(h: u64) -> Entity {
        Entity::new(Handle(h), EntityKind::Point(Point { p: Vec2::new(h as f64, 0.0).to3(0.0), angle: 0.0 }))
    }

    #[test]
    fn push_get_remove() {
        let mut s = EntityStore::new();
        for h in 1..=3000 {
            s.push(ent(h));
        }
        assert_eq!(s.len(), 3000);
        assert!(s.get(Handle(1500)).is_some());
        assert!(s.remove(Handle(1500)).is_some());
        assert!(s.get(Handle(1500)).is_none());
        assert_eq!(s.len(), 2999);
        assert_eq!(s.iter().count(), 2999);
    }

    #[test]
    fn snapshots_are_independent() {
        let mut s = EntityStore::new();
        for h in 1..=10 {
            s.push(ent(h));
        }
        let snap = s.clone();
        s.remove(Handle(3));
        s.modify(Handle(4), |e| e.common.layer = "X".into());
        assert!(snap.get(Handle(3)).is_some());
        assert_eq!(snap.get(Handle(4)).map(|e| e.common.layer.as_str()), Some("0"));
        assert_eq!(s.get(Handle(4)).map(|e| e.common.layer.as_str()), Some("X"));
    }

    #[test]
    fn draw_order_moves() {
        let mut s = EntityStore::new();
        for h in 1..=5 {
            s.push(ent(h));
        }
        s.bring_to_front(Handle(1));
        assert_eq!(s.last().map(|e| e.handle), Some(Handle(1)));
        s.send_to_back(Handle(5));
        assert_eq!(s.iter().next().map(|e| e.handle), Some(Handle(5)));
        assert_eq!(s.len(), 5);
    }

    fn order(s: &EntityStore) -> Vec<u64> {
        s.iter().map(|e| e.handle.0).collect()
    }

    #[test]
    fn move_next_to_and_sort() {
        let mut s = EntityStore::new();
        for h in 1..=5 {
            s.push(ent(h));
        }
        assert!(s.move_next_to(Handle(1), Handle(3), true));
        assert_eq!(order(&s), [2, 3, 1, 4, 5]);
        assert!(s.move_next_to(Handle(5), Handle(2), false));
        assert_eq!(order(&s), [5, 2, 3, 1, 4]);
        assert!(!s.move_next_to(Handle(5), Handle(5), true));
        assert!(!s.move_next_to(Handle(5), Handle(99), true));
        assert!(!s.move_next_to(Handle(99), Handle(5), true));
        assert_eq!(order(&s), [5, 2, 3, 1, 4]);
        assert_eq!(s.len(), 5);
        s.sort_by_key(|e| e.handle.0 % 2);
        assert_eq!(order(&s), [2, 4, 5, 3, 1]);
        assert!(s.get(Handle(3)).is_some());
    }

    #[test]
    fn move_next_to_splits_big_chunks() {
        let mut s = EntityStore::new();
        for h in 1..=3000 {
            s.push(ent(h));
        }
        // Pile everything into the first chunk, under handle 1.
        for h in 1500..=3000 {
            assert!(s.move_next_to(Handle(h), Handle(1), true));
        }
        assert_eq!(s.len(), 3000);
        assert!(s.chunks.iter().all(|c| c.items.len() <= 2 * CHUNK_MAX));
        let o = order(&s);
        assert_eq!(o.first(), Some(&1));
        assert_eq!(o.get(1), Some(&3000));
        for h in 1..=3000 {
            assert_eq!(s.get(Handle(h)).map(|e| e.handle.0), Some(h));
        }
    }
}
