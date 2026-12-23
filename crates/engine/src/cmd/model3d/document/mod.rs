//! The whole model as one JSON document: written with [`apply`], read back with [`write`],
//! explained by [`help`]. Programs that can write JSON make and change a building in one call.

mod advice;
mod apply;
mod build;
mod entry;
mod fields;
mod furnish;
mod help;
mod overlay;
mod parse;
mod raw;
mod write;

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::{Category3d, EntityKind, Handle, Model3d, Shape3d, Space};
use bidcad_geom::Vec2;

use super::plan;
use crate::Session;
use crate::cmd::CommandSpec;

/// Marks inside entries of openings: it is one the wall had, and where the document says it.
const OLD: &str = "\u{1}old";
const AT: &str = "\u{1}at";

pub fn specs() -> Vec<CommandSpec> {
    let mut v = apply::specs();
    v.extend(write::specs());
    v.extend(help::specs());
    v
}

/// Every 3D object of the model, seen or not.
fn all(s: &Session) -> impl Iterator<Item = (Handle, &Model3d)> {
    let store = s.doc().ok().and_then(|d| d.space(&Space::Model));
    store.into_iter().flat_map(|st| st.iter()).filter_map(|e| match &e.kind {
        EntityKind::Model3d(m) => Some((e.handle, &**m)),
        _ => None,
    })
}

/// A word for an id: letters, digits and dashes.
fn slug(t: &str) -> String {
    let mut out = String::new();
    for c in t.trim().chars().take(60) {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

struct Room {
    name: String,
    base: String,
    middle: Vec2,
    ceiling: bool,
}

/// Ids that are taken, to give new ones.
#[derive(Default)]
pub struct Ids {
    taken: BTreeSet<String>,
    next: BTreeMap<String, usize>,
    rooms: Vec<Room>,
}

impl Ids {
    pub fn of(s: &Session) -> Ids {
        let mut ids = Ids::default();
        for (_, m) in all(s) {
            for key in [entry::ID, entry::OF] {
                if let Some(t) = m.info.get(key) {
                    ids.take(t);
                }
            }
        }
        ids
    }

    pub fn take(&mut self, id: &str) {
        self.taken.insert(id.to_lowercase());
    }

    /// `base`, or `base2`, `base3`: the first that is free.
    pub fn fresh(&mut self, base: &str) -> String {
        let base = if base.is_empty() { "object" } else { base };
        if self.taken.insert(base.to_lowercase()) {
            return base.to_string();
        }
        let n = self.next.entry(base.to_lowercase()).or_insert(1);
        loop {
            *n += 1;
            let id = format!("{base}{n}");
            if self.taken.insert(id.to_lowercase()) {
                return id;
            }
        }
    }

    /// Give an object the plan was turned into an id: the floor and the ceiling of a room share
    /// theirs.
    pub fn name(&mut self, m: &mut Model3d) {
        let room = m.info.get("room").cloned();
        let slab = matches!(m.shape, Shape3d::Slab { .. });
        if let (Some(room), true, Category3d::Floor | Category3d::Ceiling) = (room, slab, m.category) {
            let b = plan::bounds2(m);
            let middle = (b.min + b.max) * 0.5;
            let near = b.width().max(b.height()) * 0.01;
            let ceiling = m.category == Category3d::Ceiling;
            let own = self.rooms.iter_mut().rfind(|r| ceiling && !r.ceiling && r.name == room && r.middle.dist(middle) <= near);
            let base = match own {
                Some(r) => {
                    r.ceiling = true;
                    r.base.clone()
                }
                None => {
                    let base = self.fresh(&slug(&room));
                    self.rooms.push(Room { name: room, base: base.clone(), middle, ceiling });
                    base
                }
            };
            let id = format!("{base}.{}", if ceiling { "ceiling" } else { "floor" });
            self.take(&id);
            m.info.insert(entry::ID.into(), id);
            m.info.insert(entry::OF.into(), base);
            return;
        }
        let base = match &m.shape {
            Shape3d::Component { id, .. } => id.replace('.', "-"),
            Shape3d::Wall { .. } => "wall".into(),
            Shape3d::Stair { .. } => "stair".into(),
            Shape3d::Roof { .. } => "roof".into(),
            Shape3d::Camera { .. } => "camera".into(),
            Shape3d::Tour { .. } => "tour".into(),
            s => slug(if m.name.is_empty() { s.type_name() } else { &m.name }),
        };
        let id = self.fresh(&base);
        m.info.insert(entry::ID.into(), id);
    }
}

/// Which objects an id stands for, and the id each object is shown with. A copy of an object has
/// the id of the original in its information: the original keeps it, the copy goes by its handle.
#[derive(Default)]
struct Index {
    by_id: BTreeMap<String, Vec<(String, Handle)>>,
    name: BTreeMap<Handle, String>,
}

impl Index {
    fn of(s: &Session) -> Index {
        let mut ix = Index::default();
        for (h, m) in all(s) {
            ix.add(h, m);
        }
        ix
    }

    fn add(&mut self, h: Handle, m: &Model3d) {
        let own = m.info.get(entry::ID).map(String::as_str).unwrap_or_default();
        if own.is_empty() || self.by_id.contains_key(&own.to_lowercase()) {
            self.name.insert(h, format!("#{}", h.hex()));
            return;
        }
        self.name.insert(h, own.to_string());
        self.by_id.insert(own.to_lowercase(), vec![(String::new(), h)]);
        let of = m.info.get(entry::OF).map(String::as_str).unwrap_or_default();
        if let Some(part) = own.strip_prefix(of).and_then(|t| t.strip_prefix('.')).filter(|_| !of.is_empty()) {
            let list = self.by_id.entry(of.to_lowercase()).or_default();
            if !list.iter().any(|(p, _)| p == part) {
                list.push((part.to_string(), h));
            }
        }
    }

    fn remove(&mut self, h: Handle) {
        self.name.remove(&h);
        self.by_id.retain(|_, l| {
            l.retain(|(_, x)| *x != h);
            !l.is_empty()
        });
    }

    /// The objects an id stands for, with their part of it.
    fn find(&self, id: &str) -> Vec<(String, Handle)> {
        let id = id.trim();
        if let Some(h) = id.strip_prefix('#').and_then(Handle::parse_hex) {
            return if self.name.contains_key(&h) { vec![(String::new(), h)] } else { Vec::new() };
        }
        self.by_id.get(&id.to_lowercase()).cloned().unwrap_or_default()
    }

    fn shown(&self, h: Handle) -> String {
        self.name.get(&h).cloned().unwrap_or_else(|| format!("#{}", h.hex()))
    }
}
