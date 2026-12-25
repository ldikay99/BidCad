//! What changed between two states of a drawing, as data: [`Change::between`] two of them gives
//! something small that [`Change::apply`] turns the first into the second with, bit by bit.
//!
//! It holds results (what is different afterwards), never an order to work them out again. So
//! whoever applies it needs nothing but the drawing: no clipboard, file, selection, setting or undo
//! step, and no version of BidCad that still behaves as it did. Objects that all changed in the same
//! way (moved, turned, put on another layer, copied) are written once with their handles
//! ([`patch`] says how that stays exact).
//!
//! Unchanged parts are found by their pointers ([`Arc`]), so the work follows the size of the
//! change, not that of the drawing. Everything a drawing keeps is in it, an edit in place (REFEDIT)
//! and loaded references included; what ends when the drawing is closed is not: isolated objects and
//! the notes of the file reader. [`Drawing::digest`] covers the same.
//!
//! A change read from outside is hostile input: [`Change::apply`] refuses what does not fit the
//! drawing, bounds what it makes, and the caller compares the digest afterwards. The drawing it is
//! given to stays untouched, whatever happens.

pub(crate) mod number;
pub mod patch;
#[cfg(test)]
mod tests;
mod writer;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bidcad_geom::Mat3;
use serde::de::DeserializeOwned;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::*;
use patch::{Budget, Ways};
pub use writer::Writer;

/// The largest handle a change may use: what a drawing file may use (2^48) and room above it. It is
/// also exact as a JavaScript number.
pub const MAX_HANDLE: u64 = 1 << 52;
/// Up to so many new objects of a step are compared with what they may be copies of.
const MAX_COMPARED: usize = 100_000;

/// Why a change does not fit a drawing.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the change does not fit the drawing: {0}")]
pub struct Misfit(pub String);

type Fit<T = ()> = std::result::Result<T, Misfit>;

fn misfit<T>(what: impl Into<String>) -> Fit<T> {
    Err(Misfit(what.into()))
}

fn value<T: Serialize + ?Sized>(v: &T) -> Fit<Value> {
    serde_json::to_value(number::Numbers(v)).map_err(|e| Misfit(e.to_string()))
}

fn typed<T: DeserializeOwned>(v: Value, what: &str) -> Fit<T> {
    serde_json::from_value(v).map_err(|e| Misfit(format!("{what}: {e}")))
}

/// What the maker of a step knows about it. It only makes the change shorter: what is wrong in it
/// has no effect.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hints {
    pub ways: Ways,
    /// New objects and those they were copied from.
    pub copies: Vec<(Handle, Handle)>,
}

/// Handles, as runs of consecutive ones: how far the first is from the end of the run before, and
/// how many follow each other.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Runs(Vec<i64>);

impl Runs {
    fn of(handles: impl IntoIterator<Item = Handle>) -> Runs {
        let (mut out, mut end): (Vec<i64>, i64) = (Vec::new(), 0);
        for h in handles {
            let h = i64::try_from(h.0).unwrap_or(i64::MAX);
            match out.last_mut() {
                Some(n) if h == end => *n = n.saturating_add(1),
                _ => out.extend([h.saturating_sub(end), 1]),
            }
            end = h.saturating_add(1);
        }
        Runs(out)
    }
    /// The handles, one at a time: whoever gives them out stops at the first that does not fit, and a
    /// short text that names millions makes no list of them.
    fn each(&self) -> impl Iterator<Item = Fit<Handle>> + '_ {
        let mut end = 0i64;
        self.0.chunks(2).flat_map(move |run| {
            let (range, bad) = match run {
                &[gap, n] => {
                    let first = end.checked_add(gap).filter(|f| *f > 0);
                    let last = first.and_then(|f| f.checked_add(n)).filter(|l| n > 0 && l.unsigned_abs() <= MAX_HANDLE);
                    match first.zip(last) {
                        Some((first, last)) => {
                            end = last;
                            (first..last, None)
                        }
                        None => (0..0, Some("an object has no usable handle")),
                    }
                }
                _ => (0..0, Some("a list of objects ends too early")),
            };
            bad.map(misfit).into_iter().chain(range.map(|h| Ok(Handle(h.unsigned_abs()))))
        })
    }
    /// All of them; an error when there are more than `most`.
    fn handles(&self, most: usize) -> Fit<Vec<Handle>> {
        let mut out = Vec::new();
        for h in self.each() {
            if out.len() >= most {
                return misfit("it names more objects than there are");
            }
            out.push(h?);
        }
        Ok(out)
    }
}

/// Objects that changed in the same way and stay where they are in the draw order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alike {
    pub h: Runs,
    pub p: Value,
}

/// Something that stands in a new place in the draw order.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// `{h, c, k}`: a new object: its handle, its common properties (only those that are not the
    /// usual ones) and what it is.
    New(Arc<Entity>),
    /// `{h, of, p}`: new objects, numbered from `h` on, made from those of `of` by the patch.
    Copies { h: Handle, of: Runs, p: Option<Value> },
    /// `{mv}`: objects that were somewhere else.
    Moved(Runs),
}

/// Where new or moved objects stand in the draw order: one after the other, directly above `after`
/// (`None`: at the bottom).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Handle>,
    pub items: Vec<Item>,
}

/// What changed among the objects of model space, a layout or a block.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Objects {
    #[serde(skip_serializing_if = "is_none")]
    pub gone: Runs,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alike: Vec<Alike>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placed: Vec<Placed>,
}

fn is_none(r: &Runs) -> bool {
    r.0.is_empty()
}

/// A layout after the change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutChange {
    /// Which one it was before; `None`: a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<usize>,
    /// The patch of its name and settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub def: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objects: Option<Objects>,
}

/// A block after the change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockChange {
    /// The block it was before under another name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// The patch of its name and settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub def: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objects: Option<Objects>,
}

/// Everything that changed in a drawing. What did not is left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Change {
    /// The matrices the patches of objects name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<[f64; 6]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Objects>,
    /// All layouts in their order, when anything about them changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layouts: Option<Vec<LayoutChange>>,
    /// Blocks by their key; `null`: gone.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<String, Option<BlockChange>>,
    /// The patches of everything else, by the names of [`Tables`].
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub tables: Map<String, Value>,
}

/// A drawing with nothing in it at all, not even the standard tables: what the change that stands
/// for a whole drawing starts from. It must stay as it is, whatever a new drawing holds.
pub fn nothing() -> Drawing {
    let mut d = Drawing::new_imperial();
    d.header = Header { vars: BTreeMap::new() };
    d.layers.clear();
    d.linetypes.clear();
    d.text_styles.clear();
    d.dim_styles.clear();
    d.mleader_styles.clear();
    d.table_styles.clear();
    d.mline_styles.clear();
    d.layouts.clear();
    d.scales.clear();
    d.parametric = Parametric::default();
    d.handseed = 0;
    d
}

/// A picture of the 3D model with its bytes.
#[derive(Serialize, Deserialize)]
struct PictureData {
    name: String,
    file: Base64,
}

/// The file of a picture, written as base64.
struct Base64(Arc<PictureFile3d>);

/// One part of a drawing besides its objects.
struct Table {
    name: &'static str,
    same: fn(&Drawing, &Drawing) -> bool,
    get: fn(&Drawing) -> Fit<Value>,
    set: fn(&mut Drawing, Value) -> Fit,
}

macro_rules! table {
    ($name:literal, $($field:tt).+) => {
        Table {
            name: $name,
            same: |a, b| a.$($field).+ == b.$($field).+,
            get: |d| value(&d.$($field).+),
            set: |d, v| {
                d.$($field).+ = typed(v, $name)?;
                Ok(())
            },
        }
    };
}

/// All of them. The order counts: the link to the plan is read with the objects there already.
const TABLES: &[Table] = &[
    table!("header", header.vars),
    table!("layers", layers),
    table!("linetypes", linetypes),
    table!("textStyles", text_styles),
    table!("dimStyles", dim_styles),
    table!("mleaderStyles", mleader_styles),
    table!("tableStyles", table_styles),
    table!("mlineStyles", mline_styles),
    table!("views", views),
    table!("vports", vports),
    table!("ucss", ucss),
    table!("layerStates", layer_states),
    table!("groups", groups),
    table!("plotStyleTables", plot_style_tables),
    Table {
        name: "pageSetups",
        same: |a, b| a.page_setups == b.page_setups,
        // With what a file had beside them, which they do not write themselves.
        get: |d| {
            value(&d.page_setups.iter().map(|p| SetupData { name: p.name.clone(), setup: p.clone(), extra: p.extra.clone() }).collect::<Vec<_>>())
        },
        set: |d, v| {
            let list: Vec<SetupData> = typed(v, "pageSetups")?;
            d.page_setups = list.into_iter().map(|s| NamedPageSetup { extra: s.extra, ..s.setup }).collect();
            Ok(())
        },
    },
    table!("modelPage", model_page),
    table!("constraints", constraints),
    table!("parametric", parametric),
    table!("scales", scales),
    table!("materials", materials3d),
    Table {
        name: "pictures",
        same: |a, b| a.pictures3d == b.pictures3d,
        get: |d| value(&d.pictures3d.iter().map(|p| PictureData { name: p.name.clone(), file: Base64(p.file.clone()) }).collect::<Vec<_>>()),
        set: |d, v| {
            let list: Vec<PictureData> = typed(v, "pictures")?;
            d.pictures3d = list.into_iter().map(|p| Picture3d { name: p.name, file: p.file.0 }).collect();
            Ok(())
        },
    },
    Table {
        name: "scene",
        same: |a, b| plain_scene(&a.scene3d) == plain_scene(&b.scene3d),
        get: |d| value(&plain_scene(&d.scene3d)),
        set: |d, v| {
            let (from_plan, storeys) = (d.scene3d.from_plan.take(), d.scene3d.storeys.take());
            d.scene3d = Scene3d { from_plan, storeys, ..typed(v, "scene")? };
            Ok(())
        },
    },
    Table {
        name: "fromPlan",
        same: |a, b| same_part(&a.scene3d.from_plan, &b.scene3d.from_plan),
        // Without what the objects say themselves, as in files.
        get: |d| value(&d.scene3d.from_plan.as_ref().map(|f| f.packed(d))),
        set: |d, v| {
            let f: Option<FromPlan3d> = typed(v, "fromPlan")?;
            d.scene3d.from_plan = f.map(|f| Arc::new(f.unpacked(d)));
            Ok(())
        },
    },
    Table {
        name: "storeys",
        same: |a, b| same_part(&a.scene3d.storeys, &b.scene3d.storeys),
        get: |d| value(&d.scene3d.storeys),
        set: |d, v| {
            d.scene3d.storeys = typed(v, "storeys")?;
            Ok(())
        },
    },
    Table {
        name: "foreign",
        same: |a, b| Arc::ptr_eq(&a.foreign, &b.foreign) || a.foreign == b.foreign,
        get: |d| value(&d.foreign),
        set: |d, v| {
            d.foreign = typed(v, "foreign")?;
            Ok(())
        },
    },
    table!("refedit", refedit),
    Table {
        name: "handseed",
        same: |a, b| a.handseed == b.handseed,
        get: |d| value(&d.handseed),
        set: |d, v| {
            d.handseed = typed::<u64>(v, "handseed")?;
            if d.handseed > MAX_HANDLE { misfit("its next handle is too large") } else { Ok(()) }
        },
    },
];

#[derive(Serialize, Deserialize)]
struct SetupData {
    /// Again, so that lists of them are compared by it.
    name: String,
    setup: NamedPageSetup,
    extra: Vec<RawTag>,
}

/// The names of the parts in [`Change::tables`].
#[derive(Debug)]
pub struct Tables;

impl Tables {
    pub fn names() -> impl Iterator<Item = &'static str> {
        TABLES.iter().map(|t| t.name)
    }
}

/// The scene without the two parts that are kept apart because they can be large.
fn plain_scene(s: &Scene3d) -> Scene3d {
    Scene3d { from_plan: None, storeys: None, ..s.clone() }
}

fn same_part<T: PartialEq>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        (None, None) => true,
        _ => false,
    }
}

/// What is needed to compare the objects of two drawings.
struct Look {
    ways: Ways,
    copies: HashMap<Handle, Handle>,
    /// Write new objects in full.
    whole: bool,
}

impl Change {
    /// What turns `old` into `new`; empty ([`Change::is_empty`]) when nothing that a drawing keeps
    /// is different. An undefined or infinite number counts as 0. An error is only a value that
    /// cannot be written at all.
    pub fn between(old: &Drawing, new: &Drawing, hints: &Hints) -> Fit<Change> {
        // Every field is named here, so a new one has to be decided on: put it into `TABLES`.
        let Drawing {
            header: _,
            foreign: _,
            layers: _,
            linetypes: _,
            text_styles: _,
            dim_styles: _,
            mleader_styles: _,
            table_styles: _,
            mline_styles: _,
            blocks,
            model,
            layouts,
            views: _,
            vports: _,
            ucss: _,
            layer_states: _,
            groups: _,
            plot_style_tables: _,
            page_setups: _,
            model_page: _,
            constraints: _,
            parametric: _,
            scales: _,
            materials3d: _,
            pictures3d: _,
            scene3d: _,
            handseed: _,
            hidden_objects: _,
            read_notes: _,
            refedit: _,
            skipped_records: _,
        } = new;
        let look =
            Look { ways: hints.ways.clone(), copies: hints.copies.iter().copied().collect(), whole: old.model.is_empty() && old.layouts.is_empty() };
        let mut tables = Map::new();
        for t in TABLES {
            if !(t.same)(old, new)
                && let Some(p) = patch::diff(&(t.get)(old)?, &(t.get)(new)?, &Ways::default())
            {
                tables.insert(t.name.into(), p);
            }
        }
        let mut out = Change {
            by: Vec::new(),
            model: look.objects(&old.model, model)?,
            layouts: look.layouts(&old.layouts, layouts)?,
            blocks: look.blocks(&old.blocks, blocks)?,
            tables,
        };
        if out.has_objects() {
            out.by = hints.ways.matrices.iter().map(|m| [m.a, m.b, m.c, m.d, m.e, m.f]).collect();
        }
        Ok(out)
    }

    pub fn is_empty(&self) -> bool {
        !self.has_objects() && self.tables.is_empty()
    }

    fn has_objects(&self) -> bool {
        self.model.is_some() || self.layouts.is_some() || !self.blocks.is_empty()
    }

    /// The drawing `d` was before the change, as it is after it.
    pub fn apply(&self, d: &Drawing) -> Fit<Drawing> {
        let (before, mut d) = (d, d.clone());
        let matrices: Vec<Mat3> = self.by.iter().map(|[a, b, c, d, e, f]| Mat3 { a: *a, b: *b, c: *c, d: *d, e: *e, f: *f }).collect();
        let mut on = Applying { matrices, budget: Budget::new() };
        if let Some(o) = &self.model {
            on.objects(o, &mut d.model)?;
        }
        if let Some(l) = &self.layouts {
            d.layouts = on.layouts(l, &d.layouts)?;
        }
        on.blocks(&self.blocks, &mut d.blocks)?;
        if let Some(k) = self.tables.keys().find(|k| Tables::names().all(|n| n != k.as_str())) {
            return misfit(format!("it has \"{k}\", which this version does not know"));
        }
        for t in TABLES {
            if let Some(p) = self.tables.get(t.name) {
                // As it was with the objects it was with.
                let mut v = (t.get)(before)?;
                patch::apply(p, &mut v, &[], &mut on.budget)?;
                (t.set)(&mut d, v)?;
            }
        }
        Ok(d)
    }
}

impl Look {
    fn objects(&self, old: &EntityStore, new: &EntityStore) -> Fit<Option<Objects>> {
        if old.same_as(new) {
            return Ok(None);
        }
        // Chunks the two share at the start and the end hold nothing to look at.
        let (a, b): (Vec<_>, Vec<_>) = (old.chunk_slices().collect(), new.chunk_slices().collect());
        let head = a.iter().zip(&b).take_while(|(x, y)| x.0 == y.0).count();
        let tail = a.iter().skip(head).rev().zip(b.iter().skip(head).rev()).take_while(|(x, y)| x.0 == y.0).count();
        let flat = |c: &[(usize, &[Arc<Entity>])]| -> Vec<Arc<Entity>> {
            let end = c.len().saturating_sub(tail);
            c.get(head..end).unwrap_or_default().iter().flat_map(|(_, items)| items.iter().cloned()).collect()
        };
        let mut last = head.checked_sub(1).and_then(|i| b.get(i)).and_then(|(_, items)| items.last()).map(|e| e.handle);
        let (a, b) = (flat(&a), flat(&b));

        let mut out = Found { look: self, old, gone: Vec::new(), alike: Vec::new(), groups: HashMap::new(), places: Vec::new() };
        let (mut i, mut j) = (0, 0);
        // Objects in the same order in both: walk along the two lists together.
        let to_the_end = loop {
            match (a.get(i), b.get(j)) {
                (None, None) => break true,
                (Some(x), Some(y)) if x.handle == y.handle => {
                    out.changed(x, y)?;
                    last = Some(y.handle);
                    (i, j) = (i + 1, j + 1);
                }
                (Some(x), _) if !new.contains(x.handle) => {
                    out.gone.push(x.handle);
                    i += 1;
                }
                (_, Some(y)) if !old.contains(y.handle) => {
                    out.place(&mut last, y, false);
                    j += 1;
                }
                // The draw order changed.
                _ => break false,
            }
        };
        if !to_the_end {
            out.reordered(a.get(i..).unwrap_or_default(), b.get(j..).unwrap_or_default(), new, last)?;
        }
        out.finish()
    }

    fn layouts(&self, old: &[Layout], new: &[Layout]) -> Fit<Option<Vec<LayoutChange>>> {
        let mut taken = vec![false; old.len()];
        let mut out = Vec::with_capacity(new.len());
        let mut changed = old.len() != new.len();
        for (i, l) in new.iter().enumerate() {
            let free = |f: &dyn Fn(&Layout) -> bool| old.iter().enumerate().position(|(k, o)| !taken.get(k).copied().unwrap_or(true) && f(o));
            // Its name, else (renamed) its objects.
            let was = free(&|o| o.name == l.name).or_else(|| free(&|o| !new.iter().any(|n| n.name == o.name) && o.entities.same_as(&l.entities)));
            if let Some(t) = was.and_then(|k| taken.get_mut(k)) {
                *t = true;
            }
            let c = match was.and_then(|k| old.get(k)) {
                Some(o) => {
                    LayoutChange { was, def: patch::diff(&value(o)?, &value(l)?, &Ways::default()), objects: self.objects(&o.entities, &l.entities)? }
                }
                None => LayoutChange { was, def: Some(value(&[l])?), objects: self.objects(&EntityStore::new(), &l.entities)? },
            };
            changed |= was != Some(i) || c.def.is_some() || c.objects.is_some();
            out.push(c);
        }
        Ok(changed.then_some(out))
    }

    fn blocks(&self, old: &Blocks, new: &Blocks) -> Fit<BTreeMap<String, Option<BlockChange>>> {
        let mut out: BTreeMap<String, Option<BlockChange>> = old.keys().filter(|k| !new.contains_key(*k)).map(|k| (k.clone(), None)).collect();
        let mut gone: Vec<&String> = old.keys().filter(|k| !new.contains_key(*k)).collect();
        for (key, b) in new {
            let mut was = None;
            let base = old.get(key).or_else(|| {
                // Renamed: the same objects under a name that is gone.
                let i = gone.iter().position(|k| old.get(*k).is_some_and(|o| !b.entities.is_empty() && o.entities.same_as(&b.entities)))?;
                let k = gone.swap_remove(i);
                was = Some(k.clone());
                old.get(k)
            });
            if base.is_some_and(|o| was.is_none() && Arc::ptr_eq(o, b)) {
                continue;
            }
            let c = match base {
                Some(o) => BlockChange {
                    was,
                    def: patch::diff(&block_value(o)?, &block_value(b)?, &Ways::default()),
                    objects: self.objects(&o.entities, &b.entities)?,
                },
                None => BlockChange { was, def: Some(Value::Array(vec![block_value(b)?])), objects: self.objects(&EntityStore::new(), &b.entities)? },
            };
            if c.was.is_some() || c.def.is_some() || c.objects.is_some() {
                out.insert(key.clone(), Some(c));
            }
        }
        Ok(out)
    }
}

/// What [`Look::objects`] found, on its way into [`Objects`].
struct Found<'a> {
    look: &'a Look,
    old: &'a EntityStore,
    gone: Vec<Handle>,
    alike: Vec<(Value, Vec<Handle>)>,
    /// Where a patch stands in `alike`, by its text.
    groups: HashMap<String, usize>,
    /// Objects one above the other, and whether they are only moved there.
    places: Vec<(Option<Handle>, Vec<(Arc<Entity>, bool)>)>,
}

/// An object as patches see it: `c` its common properties and `k` what it is.
fn tree(e: &Entity) -> Fit<Value> {
    let mut o = Map::new();
    o.insert("c".into(), value(&Unusual(&e.common))?);
    o.insert("k".into(), value(&e.kind)?);
    Ok(Value::Object(o))
}

fn from_tree(h: Handle, v: Value) -> Fit<Entity> {
    #[derive(Deserialize)]
    struct Tree {
        c: Common,
        k: EntityKind,
    }
    let t: Tree = typed(v, "an object")?;
    Ok(Entity { handle: h, common: t.c, kind: t.k })
}

impl Found<'_> {
    fn changed(&mut self, x: &Arc<Entity>, y: &Arc<Entity>) -> Fit {
        if Arc::ptr_eq(x, y) {
            return Ok(());
        }
        let Some(p) = patch::diff(&tree(x)?, &tree(y)?, &self.look.ways) else { return Ok(()) };
        let next = self.alike.len();
        let i = *self.groups.entry(p.to_string()).or_insert(next);
        match self.alike.get_mut(i) {
            Some((_, list)) => list.push(y.handle),
            None => self.alike.push((p, vec![y.handle])),
        }
        Ok(())
    }

    /// `e` stands directly above `last`; go on from it.
    fn place(&mut self, last: &mut Option<Handle>, e: &Arc<Entity>, moved: bool) {
        let goes_on = last.is_some() && self.places.last().and_then(|(_, l)| l.last()).map(|(e, _)| e.handle) == *last;
        match self.places.last_mut().filter(|_| goes_on) {
            Some((_, l)) => l.push((e.clone(), moved)),
            None => self.places.push((*last, vec![(e.clone(), moved)])),
        }
        *last = Some(e.handle);
    }

    /// The rest of two lists that hold the same objects in another order: as many as possible stay
    /// where they are (the longest run that kept its order), the others are placed anew.
    fn reordered(&mut self, a: &[Arc<Entity>], b: &[Arc<Entity>], new: &EntityStore, mut last: Option<Handle>) -> Fit {
        let was: HashMap<Handle, usize> = a.iter().enumerate().map(|(i, e)| (e.handle, i)).collect();
        self.gone.extend(a.iter().map(|e| e.handle).filter(|h| !new.contains(*h)));
        // Longest increasing subsequence of the old positions, by patience sorting.
        let seq: Vec<Option<usize>> = b.iter().map(|e| was.get(&e.handle).copied()).collect();
        let (mut tops, mut before): (Vec<(usize, usize)>, Vec<Option<usize>>) = (Vec::new(), vec![None; seq.len()]);
        for (j, p) in seq.iter().enumerate() {
            let Some(p) = *p else { continue };
            let k = tops.partition_point(|(q, _)| *q < p);
            if let Some(slot) = before.get_mut(j) {
                *slot = k.checked_sub(1).and_then(|k| tops.get(k)).map(|(_, j)| *j);
            }
            match tops.get_mut(k) {
                Some(t) => *t = (p, j),
                None => tops.push((p, j)),
            }
        }
        let mut stays = vec![false; seq.len()];
        let mut at = tops.last().map(|(_, j)| *j);
        while let Some(j) = at {
            if let Some(s) = stays.get_mut(j) {
                *s = true;
            }
            at = before.get(j).copied().flatten();
        }
        for ((e, p), stays) in b.iter().zip(seq).zip(stays) {
            match p.and_then(|p| a.get(p)) {
                None => self.place(&mut last, e, self.old.contains(e.handle)),
                Some(o) => {
                    self.changed(o, e)?;
                    if stays {
                        last = Some(e.handle);
                    } else {
                        self.place(&mut last, e, true);
                    }
                }
            }
        }
        Ok(())
    }

    /// The object a new one is to be compared with, and what it is.
    fn model_of(&self, h: Handle) -> Option<&Arc<Entity>> {
        self.old.get(*self.look.copies.get(&h)?)
    }

    fn finish(mut self) -> Fit<Option<Objects>> {
        let compare = !self.look.whole && self.places.iter().map(|(_, l)| l.len()).sum::<usize>() <= MAX_COMPARED;
        let mut placed = Vec::with_capacity(self.places.len());
        for (after, list) in std::mem::take(&mut self.places) {
            let mut items: Vec<Item> = Vec::new();
            // The run of copies at the end of `items`: the patch, the first new handle, the sources.
            let mut run: Option<(Option<Value>, Handle, Vec<Handle>)> = None;
            let close = |run: &mut Option<(Option<Value>, Handle, Vec<Handle>)>, items: &mut Vec<Item>| {
                if let Some((p, h, of)) = run.take() {
                    items.push(Item::Copies { h, of: Runs::of(of), p });
                }
            };
            let mut previous: Option<Arc<Entity>> = None;
            let mut moved: Vec<Handle> = Vec::new();
            for (e, is_moved) in list {
                if is_moved {
                    close(&mut run, &mut items);
                    moved.push(e.handle);
                    continue;
                }
                if !moved.is_empty() {
                    items.push(Item::Moved(Runs::of(std::mem::take(&mut moved))));
                }
                let known = compare.then(|| self.model_of(e.handle).cloned()).flatten();
                let source = known
                    .or_else(|| previous.clone().filter(|_| compare))
                    .filter(|s| std::mem::discriminant(&s.kind) == std::mem::discriminant(&e.kind));
                let copy = match source {
                    Some(s) => {
                        let p = patch::diff(&tree(&s)?, &tree(&e)?, &self.look.ways);
                        let full = || serde_json::to_string(&Item::New(e.clone())).map_or(usize::MAX, |t| t.len());
                        (p.as_ref().map_or(0, |p| p.to_string().len()) + 30 < full()).then_some((s.handle, p))
                    }
                    None => None,
                };
                match copy {
                    None => {
                        close(&mut run, &mut items);
                        items.push(Item::New(e.clone()));
                    }
                    Some((of, p)) => {
                        let goes_on = run.as_ref().is_some_and(|(q, h, list)| {
                            u64::try_from(list.len()).ok().and_then(|n| h.0.checked_add(n)) == Some(e.handle.0) && *q == p
                        });
                        if !goes_on {
                            close(&mut run, &mut items);
                        }
                        match &mut run {
                            Some((_, _, list)) => list.push(of),
                            None => run = Some((p, e.handle, vec![of])),
                        }
                    }
                }
                previous = Some(e);
            }
            close(&mut run, &mut items);
            if !moved.is_empty() {
                items.push(Item::Moved(Runs::of(moved)));
            }
            placed.push(Placed { after, items });
        }
        self.gone.sort_unstable();
        let alike = self.alike.into_iter().map(|(p, mut h)| {
            h.sort_unstable();
            Alike { h: Runs::of(h), p }
        });
        let out = Objects { gone: Runs::of(self.gone), alike: alike.collect(), placed };
        Ok((out != Objects::default()).then_some(out))
    }
}

/// A change on its way into a drawing.
struct Applying {
    matrices: Vec<Mat3>,
    budget: Budget,
}

impl Applying {
    fn patched(&mut self, e: &Entity, h: Handle, p: &Value) -> Fit<Entity> {
        let mut t = tree(e)?;
        patch::apply(p, &mut t, &self.matrices, &mut self.budget)?;
        from_tree(h, t)
    }

    fn objects(&mut self, c: &Objects, store: &mut EntityStore) -> Fit {
        let before = store.clone();
        let absent = |h: Handle| Misfit(format!("object {} is not there", h.hex()));
        for h in c.gone.handles(store.len())? {
            store.remove(h).ok_or_else(|| absent(h))?;
        }
        for a in &c.alike {
            for h in a.h.handles(store.len())? {
                let e = store.get(h).cloned().ok_or_else(|| absent(h))?;
                store.replace(self.patched(&e, h, &a.p)?);
            }
        }
        // Those that move leave their old places first: an object may stand above another moved one.
        let mut moved = HashMap::new();
        for item in c.placed.iter().flat_map(|p| &p.items) {
            let Item::Moved(runs) = item else { continue };
            for h in runs.handles(store.len())? {
                moved.insert(h, store.remove(h).ok_or_else(|| absent(h))?);
            }
        }
        let mut new: HashMap<Handle, Arc<Entity>> = HashMap::new();
        for p in &c.placed {
            let mut run = Vec::with_capacity(p.items.len());
            for item in &p.items {
                match item {
                    Item::Moved(runs) => {
                        for h in runs.handles(moved.len())? {
                            run.push(moved.remove(&h).ok_or_else(|| absent(h))?);
                        }
                    }
                    Item::New(e) => {
                        if e.handle.0 == 0 || e.handle.0 > MAX_HANDLE {
                            return misfit("an object has no usable handle");
                        }
                        new.insert(e.handle, e.clone());
                        run.push(e.clone());
                    }
                    Item::Copies { h, of, p } => {
                        // Every copy takes room: `patched` counts what a patch adds, this the rest.
                        for (h, source) in (h.0..).zip(of.each()) {
                            let source = source?;
                            let e = before.get(source).or_else(|| new.get(&source)).cloned().ok_or_else(|| absent(source))?;
                            self.budget.spend_on(&tree(&e)?)?;
                            if h == 0 || h > MAX_HANDLE {
                                return misfit("an object has no usable handle");
                            }
                            let e = match p {
                                Some(p) => self.patched(&e, Handle(h), p)?,
                                None => Entity { handle: Handle(h), ..(*e).clone() },
                            };
                            let e = Arc::new(e);
                            new.insert(e.handle, e.clone());
                            run.push(e);
                        }
                    }
                }
            }
            if !store.insert_run(p.after, run) {
                return misfit("the draw order is another one");
            }
        }
        Ok(())
    }

    fn layouts(&mut self, change: &[LayoutChange], old: &[Layout]) -> Fit<Vec<Layout>> {
        let mut out: Vec<Layout> = Vec::new();
        for c in change {
            let (mut v, entities) = match c.was {
                Some(i) => {
                    let o = old.get(i).ok_or_else(|| Misfit(format!("there is no layout {i}")))?;
                    (value(o)?, o.entities.clone())
                }
                None => (Value::Null, EntityStore::new()),
            };
            self.budget.spend_on(&v)?;
            if let Some(p) = &c.def {
                patch::apply(p, &mut v, &[], &mut self.budget)?;
            }
            let mut l = Layout { entities, ..typed(v, "a layout")? };
            if let Some(o) = &c.objects {
                self.objects(o, &mut l.entities)?;
            }
            out.push(l);
        }
        Ok(out)
    }

    fn blocks(&mut self, change: &BTreeMap<String, Option<BlockChange>>, blocks: &mut Blocks) -> Fit {
        // Blocks that are gone stay at hand for those that were renamed.
        let mut gone = Blocks::new();
        for key in change.iter().filter(|(_, c)| c.is_none()).map(|(k, _)| k) {
            match blocks.remove(key) {
                Some(b) => gone.insert(key.clone(), b),
                None => return misfit(format!("block \"{key}\" is not there")),
            };
        }
        for (key, c) in change {
            let Some(c) = c else { continue };
            let was = match &c.was {
                Some(w) => Some(gone.get(w).cloned().ok_or_else(|| Misfit(format!("block \"{w}\" is not there")))?),
                None => blocks.get(key).cloned(),
            };
            let (mut v, entities) = match was {
                Some(b) => (block_value(&b)?, b.entities.clone()),
                None => (Value::Null, EntityStore::new()),
            };
            self.budget.spend_on(&v)?;
            if let Some(p) = &c.def {
                patch::apply(p, &mut v, &[], &mut self.budget)?;
            }
            let mut b = block_from(v, entities)?;
            if let Some(o) = &c.objects {
                self.objects(o, &mut b.entities)?;
            }
            blocks.insert(key.clone(), Arc::new(b));
        }
        Ok(())
    }
}

type Blocks = BTreeMap<String, Arc<Block>>;

/// A block without its objects, with what it does not write itself: an array being edited.
fn block_value(b: &Block) -> Fit<Value> {
    let mut v = value(b)?;
    if let (Some(e), Some(o)) = (b.array.as_ref().and_then(|a| a.editing.as_ref()), v.as_object_mut()) {
        o.insert("editing".into(), value(e)?);
    }
    Ok(v)
}

fn block_from(mut v: Value, entities: EntityStore) -> Fit<Block> {
    let editing = v.as_object_mut().and_then(|o| o.remove("editing"));
    let mut b = Block { entities, ..typed(v, "a block")? };
    match (editing, &mut b.array) {
        (Some(e), Some(a)) => a.editing = Some(typed(e, "an array")?),
        (Some(_), None) => return misfit("what is edited is not an array"),
        _ => {}
    }
    Ok(b)
}

/// The common properties that are not the usual ones.
struct Unusual<'a>(&'a Common);

impl Serialize for Unusual<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        // Every field is named here, so none can be forgotten.
        let Common { layer, color, linetype, lineweight, ltscale, transparency, visible, thickness, extrusion, plot_style, anno_scales, xdata } =
            self.0;
        static USUAL: std::sync::OnceLock<Common> = std::sync::OnceLock::new();
        let u = USUAL.get_or_init(Common::default);
        let mut m = s.serialize_map(None)?;
        macro_rules! put {
            ($($name:literal $field:ident),*) => { $(if *$field != u.$field { m.serialize_entry($name, $field)?; })* };
        }
        put!("layer" layer, "color" color, "linetype" linetype, "lineweight" lineweight, "ltscale" ltscale, "transparency" transparency,
            "visible" visible, "thickness" thickness, "extrusion" extrusion, "plotStyle" plot_style, "annoScales" anno_scales, "xdata" xdata);
        m.end()
    }
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        match self {
            Item::New(e) => {
                m.serialize_entry("h", &e.handle)?;
                m.serialize_entry("c", &number::Numbers(&Unusual(&e.common)))?;
                m.serialize_entry("k", &number::Numbers(&e.kind))?;
            }
            Item::Copies { h, of, p } => {
                m.serialize_entry("h", h)?;
                m.serialize_entry("of", of)?;
                if let Some(p) = p {
                    m.serialize_entry("p", p)?;
                }
            }
            Item::Moved(runs) => m.serialize_entry("mv", runs)?,
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for Item {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Item, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            h: Option<Handle>,
            c: Option<Common>,
            k: Option<EntityKind>,
            of: Option<Runs>,
            p: Option<Value>,
            mv: Option<Runs>,
        }
        match Wire::deserialize(d)? {
            Wire { h: Some(handle), c: Some(common), k: Some(kind), of: None, p: None, mv: None } => {
                Ok(Item::New(Arc::new(Entity { handle, common, kind })))
            }
            Wire { h: Some(h), of: Some(of), p, c: None, k: None, mv: None } => Ok(Item::Copies { h, of, p }),
            Wire { mv: Some(runs), h: None, of: None, p: None, c: None, k: None } => Ok(Item::Moved(runs)),
            _ => Err(serde::de::Error::custom("neither a new object, nor copies, nor moved objects")),
        }
    }
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

impl Serialize for Base64 {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let bytes = self.0.bytes();
        let mut out = String::with_capacity(bytes.len().div_ceil(3).saturating_mul(4));
        for c in bytes.chunks(3) {
            let n = c.iter().fold(0u32, |a, b| a << 8 | u32::from(*b)) << (8 * (3 - c.len()));
            for i in 0..4 {
                let digit = DIGITS.get((n >> (18 - 6 * i)) as usize & 63).copied().unwrap_or(b'=');
                out.push(if i <= c.len() { digit as char } else { '=' });
            }
        }
        s.serialize_str(&out)
    }
}

impl<'de> Deserialize<'de> for Base64 {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Base64, D::Error> {
        let text = String::deserialize(d)?;
        let bad = || serde::de::Error::custom("not base64");
        if text.len() / 4 * 3 > MAX_PICTURES_BYTES + 3 {
            return Err(serde::de::Error::custom("the picture is too large"));
        }
        let digits = text.trim_end_matches('=');
        let mut out = Vec::with_capacity(digits.len() / 4 * 3 + 2);
        for c in digits.as_bytes().chunks(4) {
            let mut n = 0u32;
            for b in c {
                let v = DIGITS.iter().position(|d| d == b).ok_or_else(bad)?;
                n = n << 6 | u32::try_from(v).map_err(|_| bad())?;
            }
            if c.len() == 1 {
                return Err(bad());
            }
            let n = n << (6 * (4 - c.len()));
            out.extend(n.to_be_bytes().iter().skip(1).take(c.len() - 1));
        }
        Ok(Base64(Arc::new(PictureFile3d::new(out))))
    }
}
