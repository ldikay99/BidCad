//! `model3d.apply`: makes or changes a building from one document.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::{EntityKind, Handle, Level3d, Model3d, Shape3d};
use bidcad_geom::Vec3;
use serde_json::{Map, Value, json};

use super::super::measure::{Unit, closest};
use super::super::{Extras, building, catalogue, check, complete, flag, in_model_space, layers3d, per_metre, plan, replace, unlocked, xf};
use super::build::{self, Fault, Piece, Site, fault};
use super::entry::{self, Entry, Storeys};
use super::fields::{self, Kind, Note, join};
use super::overlay::{clean, mark_old, overlay};
use super::parse::{Item, document, ordered, parse, text};
use super::{AT, Ids, Index, advice, all, raw, slug};
use crate::cmd::{CommandSpec, bad, find_command, refused};
use crate::{Result, Session};

const CMD: &str = "model3d.apply";
/// Most entries of one document.
pub const MAX_ENTRIES: usize = 20_000;
/// Most problems told at once.
const MAX_PROBLEMS: usize = 200;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Unchanged,
    Updated,
    Added,
}

struct Run<'a> {
    s: &'a mut Session,
    unit: Unit,
    ids: Ids,
    index: Index,
    problems: Vec<Note>,
    notes: Vec<Note>,
    /// What happened to each entry, by the id the caller will know it by.
    done: BTreeMap<String, (State, Vec<Handle>)>,
    /// Objects of this document and the entry they come from.
    touched: BTreeMap<Handle, String>,
    /// Where identical objects without an id are looked for; made when it is first needed.
    places: Option<BTreeMap<String, Handle>>,
    /// Walls by the ids of their openings, as they were.
    marks: BTreeMap<String, Vec<Handle>>,
    /// Ids the document has entries for.
    given: BTreeSet<String>,
    /// Pieces that moved or changed size: what stands around them follows.
    moved: Vec<String>,
    removed: usize,
}

fn note_of(path: &str, f: Fault) -> Note {
    let at = if f.field.is_empty() { path.to_string() } else { join(path, &f.field) };
    Note::new(at, f.message, f.suggestion)
}

fn as_fault(e: &crate::EngineError) -> Fault {
    let m = crate::as_sentence(&e.reprompt_message());
    // The commands name the field between backticks.
    let field = m.split('`').nth(1).filter(|f| !f.is_empty() && f.chars().all(char::is_alphanumeric)).unwrap_or_default().to_string();
    Fault { field, message: m, suggestion: "Correct the value and send the document again.".into() }
}

impl Run<'_> {
    fn say(&mut self, n: Note) {
        self.problems.push(n);
    }

    /// The document has an entry with this id. Two entries with one id are one object, and the last
    /// one wins: whoever did not mean that has lost a piece. Openings of several walls may share
    /// their mark.
    fn gives(&mut self, id: &str, path: &str, mark: bool) {
        if !self.given.insert(id.to_lowercase()) && !mark {
            self.notes.push(Note::new(
                path,
                format!("The document has another entry with the id \"{id}\": both are the same object, and the last one counts."),
                "Give every piece an id of its own.",
            ));
        }
    }

    fn model(&self, h: Handle) -> Option<Model3d> {
        match &self.s.doc().ok()?.entity(h)?.kind {
            EntityKind::Model3d(m) => Some((**m).clone()),
            _ => None,
        }
    }

    fn levels(&self) -> Vec<Level3d> {
        self.s.doc().map(|d| d.scene3d.levels.clone()).unwrap_or_default()
    }

    // ---------- levels, materials, settings ----------

    fn level_entries(&mut self, list: &[(String, Entry)]) {
        let u = self.unit.per_metre;
        let old = self.levels();
        let mut new: Vec<(Option<usize>, Level3d)> = old.iter().cloned().enumerate().map(|(i, l)| (Some(i), l)).collect();
        for (path, e) in list {
            let Some(name) = text(e, "name") else {
                self.say(Note::new(join(path, "name"), "A level needs a `name`.", "For example \"Ground floor\"."));
                continue;
            };
            if name.chars().count() > 255 {
                self.say(Note::new(join(path, "name"), "The name is too long.", "Use at most 255 characters."));
                continue;
            }
            let (elevation, height) = (e.get("elevation").and_then(Value::as_f64), e.get("height").and_then(Value::as_f64));
            if let Some(n) = text(e, "rename")
                && new.iter().any(|(_, l)| l.name.eq_ignore_ascii_case(n) && !l.name.eq_ignore_ascii_case(name))
            {
                self.say(Note::new(join(path, "rename"), format!("There is already a level called \"{n}\"."), "Choose another name."));
                continue;
            }
            let at = new.iter().position(|(_, l)| l.name.eq_ignore_ascii_case(name));
            let full = new.len() >= 1000;
            match at.and_then(|i| new.get_mut(i)) {
                Some((_, l)) => {
                    // What only differs by its rounding stays.
                    l.elevation = elevation.filter(|v| (v - l.elevation).abs() > self.unit.noise()).unwrap_or(l.elevation);
                    l.height = height.filter(|v| (v - l.height).abs() > self.unit.noise()).unwrap_or(l.height);
                    if let Some(n) = text(e, "rename") {
                        l.name = n.into();
                    }
                }
                None if full => self.say(Note::new(path.clone(), "A drawing can have at most 1000 levels.", "Remove some.")),
                None => {
                    // On top of the highest one.
                    let top = new.iter().map(|(_, l)| l.elevation + l.height).max_by(f64::total_cmp);
                    let l = Level3d {
                        name: text(e, "rename").unwrap_or(name).into(),
                        elevation: elevation.or(top).unwrap_or(0.0),
                        height: height.unwrap_or(3.0 * u),
                    };
                    new.push((None, l));
                }
            }
        }
        // What stands on a level moves with it, all at once.
        let by: Vec<(f64, f64, f64)> = old
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let next = old.get(i + 1).map_or(f64::INFINITY, |n| n.elevation);
                let to = new.iter().find(|(k, _)| *k == Some(i)).map_or(l.elevation, |(_, n)| n.elevation);
                (l.elevation, next, to - l.elevation)
            })
            .collect();
        if by.iter().any(|b| b.2 != 0.0) {
            let edge = 1e-4 * u;
            let list: Vec<(Handle, Model3d)> = all(self.s).map(|(h, m)| (h, m.clone())).collect();
            for (h, mut m) in list {
                let (lo, hi) = plan::box_of(&m);
                // A floor is level with its level and goes down from there.
                let z = if matches!(&m.shape, Shape3d::Slab { .. }) { hi.z } else { lo.z };
                let Some(d) = by.iter().rfind(|(e, n, _)| z >= e - edge && z < n - edge).map(|b| b.2).filter(|d| *d != 0.0) else { continue };
                m.placement = xf::translate(Vec3::new(0.0, 0.0, d)).mul(&m.placement);
                if let Err(e) = replace(self.s, CMD, h, m) {
                    self.say(note_of("levels", as_fault(&e)));
                }
            }
        }
        let mut new: Vec<Level3d> = new.into_iter().map(|(_, l)| l).collect();
        new.sort_by(|a, b| a.elevation.total_cmp(&b.elevation));
        if let Ok(d) = self.s.doc_mut() {
            if !new.iter().any(|l| l.name.eq_ignore_ascii_case(&d.scene3d.current_level)) {
                d.scene3d.current_level =
                    new.iter().min_by(|a, b| a.elevation.abs().total_cmp(&b.elevation.abs())).map(|l| l.name.clone()).unwrap_or_default();
            }
            d.scene3d.levels = new;
        }
    }

    /// The entries of a list of things with names, which may also be an object by name.
    fn named(&mut self, list: &str, v: &Value, how: &str) -> Vec<(String, Value)> {
        match v {
            Value::Array(a) => a.iter().enumerate().map(|(i, v)| (format!("{list}[{i}]"), v.clone())).collect(),
            Value::Object(o) => o.iter().map(|(k, v)| (format!("{list}.{k}"), super::super::with(v, "name", json!(k)))).collect(),
            Value::Null => Vec::new(),
            _ => {
                self.say(Note::new(list, format!("`{list}` must be a list."), how));
                Vec::new()
            }
        }
    }

    /// Run a command for an entry; when it fails nothing of it stays.
    fn try_command(&mut self, cmd: &str, path: &str, p: &Value) {
        let before = self.s.state().ok().map(|st| st.doc.clone());
        if let Some(c) = find_command(cmd)
            && let Err(e) = (c.run)(self.s, p)
        {
            if let (Some(d), Ok(st)) = (before, self.s.state_mut()) {
                st.doc = d;
            }
            self.say(note_of(path, as_fault(&e)));
        }
    }

    fn picture_entries(&mut self, v: &Value) {
        for (path, p) in self.named("pictures", v, "For example [{\"name\": \"poster\", \"path\": \"poster.png\"}].") {
            let has = |k: &str| p.get(k).and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty());
            let name = p.get("name").and_then(Value::as_str).unwrap_or_default();
            // model3d.read gives the names: the drawing has the pictures.
            if !has("path") && !has("data") && self.s.doc().is_ok_and(|d| d.picture3d(name).is_some()) {
                continue;
            }
            self.try_command("picture.add", &path, &p);
        }
    }

    fn material_entries(&mut self, v: &Value) {
        let how = "For example [{\"name\": \"wall blue\", \"like\": \"paint.white\", \"color\": \"#8fb0c8\"}].";
        for (path, p) in self.named("materials", v, how) {
            let name = p.get("name").and_then(Value::as_str).unwrap_or_default().trim().to_string();
            let own = self.s.doc().is_ok_and(|d| d.materials3d.iter().any(|m| m.name.eq_ignore_ascii_case(&name)));
            let mut p = p;
            if let Some(o) = p.as_object_mut() {
                if own {
                    o.remove("like");
                } else if o.get("like").is_none_or(Value::is_null)
                    && catalogue::library_materials().iter().any(|m| m.name.eq_ignore_ascii_case(&name))
                {
                    // One of the library, changed for this drawing.
                    o.insert("like".into(), json!(name));
                }
            }
            let cmd = if own { "material.edit" } else { "material.new" };
            self.try_command(cmd, &path, &p);
        }
    }

    fn settings(&mut self, k: &'static Kind, e: &Entry) {
        let mut p = clean(e);
        let cmd = if k.list == "sun" { "sun" } else { "scene.settings" };
        if let Some(v) = p.get("groundLevel").and_then(Value::as_f64) {
            p.insert("groundLevel".into(), json!(v / self.unit.per_metre));
        }
        if let Some(id) = text(&p, "camera").map(str::to_string) {
            match self.index.find(&id).first() {
                Some((_, h)) => {
                    p.insert("camera".into(), json!(h.hex()));
                }
                None => {
                    self.say(Note::new("render.camera", format!("There is no camera \"{id}\"."), "Give the id of an entry of `cameras`."));
                    p.remove("camera");
                }
            }
        }
        if p.is_empty() {
            return;
        }
        let r = find_command(cmd).map(|c| (c.run)(self.s, &Value::Object(p)));
        match r {
            Some(Err(e)) => self.say(note_of(k.list, as_fault(&e))),
            Some(Ok(v)) => {
                if let Some(m) = v.get("message").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    self.notes.push(Note::new(k.list, m, ""));
                }
            }
            None => {}
        }
    }

    // ---------- objects ----------

    fn erase(&mut self, h: Handle) -> std::result::Result<(), Fault> {
        unlocked(CMD, self.s, h).map_err(|e| Fault { field: String::new(), ..as_fault(&e) })?;
        let shown = self.index.shown(h);
        if let Ok(d) = self.s.doc_mut() {
            d.remove_entity(h);
            if d.scene3d.camera.eq_ignore_ascii_case(&h.hex()) {
                d.scene3d.camera.clear();
            }
        }
        self.index.remove(h);
        self.touched.remove(&h);
        self.done.remove(&shown);
        self.removed += 1;
        Ok(())
    }

    fn removals(&mut self, v: &Value) {
        let one = [v.clone()];
        let list = match v {
            Value::Null => return,
            Value::Array(a) => a.as_slice(),
            _ => &one,
        };
        for (i, v) in list.iter().enumerate() {
            let path = format!("remove[{i}]");
            let Some(id) = v.as_str() else {
                self.say(Note::new(path, "Each entry of `remove` must be an id.", "For example \"remove\": [\"sofa\", \"D1\"]."));
                continue;
            };
            let found = self.index.find(id);
            if !found.is_empty() {
                for (_, h) in found {
                    if let Err(f) = self.erase(h) {
                        self.say(note_of(&path, f));
                    }
                }
                continue;
            }
            // A door or a window, by its mark.
            let key = id.trim().to_lowercase();
            let walls = self.marks.remove(&key).unwrap_or_default();
            if walls.is_empty() {
                let near = closest(id, self.index.name.values().map(String::as_str)).map(|n| format!("Did you mean \"{n}\"? "));
                self.say(Note::new(
                    path,
                    format!("There is no object \"{id}\" to remove."),
                    format!("{}model3d.read shows the ids.", near.unwrap_or_default()),
                ));
                continue;
            }
            for h in walls {
                if let Err(f) = self.drop_opening(h, &key) {
                    self.say(note_of(&path, f));
                }
            }
        }
    }

    fn drop_opening(&mut self, h: Handle, mark: &str) -> std::result::Result<(), Fault> {
        let Some(mut m) = self.model(h) else { return Ok(()) };
        if let Shape3d::Wall { openings, .. } = &mut m.shape {
            let n = openings.len();
            openings.retain(|o| o.mark.to_lowercase() != mark);
            self.removed += n - openings.len();
        }
        replace(self.s, CMD, h, m).map_err(|e| Fault { field: String::new(), ..as_fault(&e) })
    }

    /// Do something with the drawing as the entries see it.
    fn site<T>(&self, levels: &[Level3d], f: impl FnOnce(&Site) -> T) -> T {
        let find = |id: &str| self.index.find(id).first().and_then(|(_, h)| Some((*h, self.model(*h)?)));
        f(&Site { s: self.s, st: Storeys { levels, per_metre: self.unit.per_metre }, find: &find })
    }

    /// The entry that describes the objects of an id as they are.
    fn old_entry(&self, k: &'static Kind, id: &str, family: &[(String, Handle)], levels: &[Level3d]) -> std::result::Result<Entry, Fault> {
        let list: Vec<(&str, Handle, Model3d)> = family.iter().filter_map(|(p, h)| Some((p.as_str(), *h, self.model(*h)?))).collect();
        let other =
            |what: &str| fault("id", format!("\"{id}\" is already {what} in the drawing."), "Use another id, or put this one in `remove` first.");
        self.site(levels, |site| {
            let d = site.s.doc().map_err(|e| fault("", e.to_string(), ""))?;
            if let [(_, h, m)] = list.as_slice()
                && k.list != "rooms"
            {
                let (kind, e) = entry::entry_of(d, *h, id, m, &site.st).ok_or_else(|| {
                    fault(
                        "id",
                        format!("\"{id}\" was made in a way this list cannot describe."),
                        "Change it in `objects`, with its whole definition, or remove it and describe it here.",
                    )
                })?;
                if kind.list != k.list {
                    return Err(other(&format!("a {}", kind.one)));
                }
                return Ok(e);
            }
            let first = list.first().map(|(_, h, m)| (*h, m));
            if k.list == "rooms" {
                let of = |c| list.iter().find(|(_, _, m)| matches!(m.shape, Shape3d::Slab { .. }) && m.category == c).map(|(_, _, m)| m);
                let (floor, ceiling) = (of(bidcad_doc::Category3d::Floor), of(bidcad_doc::Category3d::Ceiling));
                return entry::room_entry(id, floor, ceiling, &site.st).ok_or_else(|| other("another kind of object"));
            }
            match first {
                Some((h, m)) if k.list == "furniture" && m.info.contains_key(entry::AROUND) => entry::around_entry(d, h, id, m, list.len(), &site.st),
                _ => None,
            }
            .ok_or_else(|| other("a group of other objects"))
        })
    }

    /// Make or change what an entry describes.
    fn item(&mut self, k: &'static Kind, path: &str, patch: &Entry) -> std::result::Result<(), Fault> {
        let levels = self.levels();
        let id = text(patch, "id").map(str::to_string);
        if let Some(i) = id.as_deref().filter(|i| i.starts_with('#') || i.chars().count() > 200) {
            if i.chars().count() > 200 {
                return Err(fault("id", "The id is too long.", "Use at most 200 characters."));
            }
            if self.index.find(i).is_empty() {
                return Err(fault(
                    "id",
                    format!("There is no object {i} in the drawing."),
                    "Ids that begin with # are handles of objects that exist; choose another id for a new one.",
                ));
            }
        }
        let mut family = id.as_deref().map(|i| self.index.find(i)).unwrap_or_default();
        // A room by the handle of its floor is the whole room.
        if let ("rooms", [(_, h)]) = (k.list, family.as_slice())
            && let Some(of) = self.model(*h).and_then(|m| m.info.get(entry::OF).cloned())
        {
            let whole = self.index.find(&of);
            if whole.iter().any(|(_, x)| x == h) {
                family = whole;
            }
        }
        if family.is_empty() {
            let e = clean(patch);
            let pieces = self.site(&levels, |site| site.build(k, &e))?;
            // The same thing again without an id is the one that is there.
            if id.is_none()
                && let Some(h) = pieces.first().and_then(|(_, m)| self.twin(m))
            {
                let shown = self.index.shown(h);
                let of = self.model(h).and_then(|m| m.info.get(entry::OF).cloned()).filter(|o| !self.index.find(o).is_empty());
                let mut e = patch.clone();
                e.insert("id".into(), json!(if matches!(k.list, "rooms") || pieces.len() > 1 { of.unwrap_or(shown) } else { shown }));
                return self.item(k, path, &e);
            }
            return self.commit(k, path, id, &e, pieces, &[]);
        }
        let id = id.unwrap_or_default();
        let mut old = self.old_entry(k, &id, &family, &levels)?;
        mark_old(&mut old);
        let e = overlay(k, &old, patch, &self.unit);
        let pieces = self.site(&levels, |site| site.build(k, &e))?;
        self.commit(k, path, Some(id), &e, pieces, &family)
    }

    fn twin(&mut self, m: &Model3d) -> Option<Handle> {
        let u = self.unit.per_metre;
        if self.places.is_none() {
            let mut places = BTreeMap::new();
            for (h, m) in all(self.s) {
                places.entry(entry::place_key(m, u)).or_insert(h);
            }
            self.places = Some(places);
        }
        let h = self.places.as_ref()?.get(&entry::place_key(m, u)).copied()?;
        (self.index.name.contains_key(&h) && !self.touched.contains_key(&h)).then_some(h)
    }

    fn commit(
        &mut self,
        k: &'static Kind,
        path: &str,
        id: Option<String>,
        e: &Entry,
        pieces: Vec<Piece>,
        family: &[(String, Handle)],
    ) -> std::result::Result<(), Fault> {
        let u = self.unit.per_metre;
        let several = pieces.len() > 1 || pieces.first().is_some_and(|(p, _)| p.is_some());
        let id = match id {
            // By its handle: it keeps having no id, unless it becomes several objects.
            Some(i) if !(i.starts_with('#') && several && pieces.len() > family.len()) => i,
            _ => {
                let base = match k.list {
                    "rooms" => slug(text(e, "name").unwrap_or("room")),
                    "furniture" => slug(text(e, "component").unwrap_or("object")),
                    _ => slug(k.one),
                };
                self.ids.fresh(&base)
            }
        };
        let nameless = id.starts_with('#');
        let mut state = State::Unchanged;
        let mut handles = Vec::with_capacity(pieces.len());
        let mut left: Vec<(String, Handle)> = family.to_vec();
        for (part, mut m) in pieces {
            complete(self.s, &mut m);
            let at = left.iter().position(|(p, h)| match &part {
                None => true,
                Some(want) if !p.is_empty() => p == want,
                // A floor or a ceiling on its own.
                Some(_) => self.model(*h).is_some_and(|o| o.category == m.category),
            });
            let old = at.map(|i| left.remove(i)).and_then(|(_, h)| Some((h, self.model(h)?)));
            if nameless {
                for key in [entry::ID, entry::OF] {
                    m.info.extend(old.as_ref().and_then(|(_, o)| o.info.get(key)).map(|v| (key.to_string(), v.clone())));
                }
            } else if let Some(p) = &part {
                m.info.insert(entry::ID.into(), format!("{id}.{p}"));
                m.info.insert(entry::OF.into(), id.clone());
            } else {
                m.info.insert(entry::ID.into(), id.clone());
            }
            if let Some((_, o)) = &old {
                // One of several, changed by itself, stays one of them.
                let keep = |key: &str, m: &mut Model3d| {
                    if !m.info.contains_key(key)
                        && let Some(v) = o.info.get(key)
                    {
                        m.info.insert(key.into(), v.clone());
                    }
                };
                keep(super::super::from_plan::FROM, &mut m);
                if part.is_none() {
                    for key in [entry::OF, entry::AROUND, entry::GAP] {
                        keep(key, &mut m);
                    }
                }
                if entry::place_key(&m, u) == entry::place_key(o, u) {
                    keep(entry::AREA, &mut m);
                } else if k.list == "furniture" {
                    self.moved.push(id.to_lowercase());
                }
            }
            check::model(&m).map_err(|p| {
                let field = p.path.rsplit('.').next().unwrap_or_default();
                let known = k.field(field).map(|f| f.key).unwrap_or_default();
                fault(known, crate::as_sentence(&p.message), "Correct the value and send the entry again.")
            })?;
            let (layer, color) = (build::layer(e, &m), e.get("color").cloned());
            let h = match old {
                Some((h, o)) => {
                    let same = entry::same(&m, &o, 2e-6 * u) && m.info.get(entry::ID) == o.info.get(entry::ID);
                    if !same || self.look(h, &layer, color.as_ref())? {
                        self.write(h, m.clone(), &layer, color.as_ref(), !same)?;
                        state = state.max(State::Updated);
                    }
                    h
                }
                None => {
                    let h = self.s.add_entity(EntityKind::Model3d(Box::new(m.clone()))).map_err(|e| as_fault(&e))?;
                    self.dress(h, &layer, color.as_ref())?;
                    self.index.add(h, &m);
                    state = state.max(if family.is_empty() { State::Added } else { State::Updated });
                    h
                }
            };
            self.touched.insert(h, path.to_string());
            handles.push(h);
            self.active(k, e, h);
        }
        let gone = !left.is_empty();
        for (_, h) in left {
            let n = self.removed;
            self.erase(h)?;
            self.removed = n;
        }
        self.done.insert(id, (if gone { state.max(State::Updated) } else { state }, handles));
        Ok(())
    }

    /// Whether the layer or the colour of an object would change.
    fn look(&self, h: Handle, layer: &str, color: Option<&Value>) -> std::result::Result<bool, Fault> {
        let want = color.map_or(Ok(bidcad_color::Color::ByLayer), |c| super::super::color_value("", c)).map_err(|e| as_fault(&e))?;
        let c = self.s.doc().ok().and_then(|d| d.entity(h)).map(|e| (e.common.layer.clone(), e.common.color));
        Ok(c.is_some_and(|(l, c)| !l.eq_ignore_ascii_case(layer) || c != want))
    }

    fn write(&mut self, h: Handle, m: Model3d, layer: &str, color: Option<&Value>, shape: bool) -> std::result::Result<(), Fault> {
        let plain = |e: crate::EngineError| Fault { field: String::new(), ..as_fault(&e) };
        unlocked(CMD, self.s, h).map_err(plain)?;
        if shape {
            replace(self.s, CMD, h, m).map_err(plain)?;
        }
        self.dress(h, layer, color)
    }

    fn dress(&mut self, h: Handle, layer: &str, color: Option<&Value>) -> std::result::Result<(), Fault> {
        if layer.chars().count() > 255 || layer.chars().any(|c| c.is_control() || "<>/\\\":;?*|=`".contains(c)) {
            return Err(fault("layer", format!("\"{layer}\" cannot be the name of a layer."), "Use letters, digits, spaces, - and _."));
        }
        layers3d::put(self.s, h, layer).map_err(|e| as_fault(&e))?;
        if let Some(c) = color {
            let x = Extras::read("", &json!({ "color": c })).map_err(|e| as_fault(&e))?;
            x.on_entity(self.s, h).map_err(|e| as_fault(&e))?;
        }
        Ok(())
    }

    fn active(&mut self, k: &Kind, e: &Entry, h: Handle) {
        let Ok(d) = self.s.doc() else { return };
        if k.list != "cameras" {
            return;
        }
        let now = &d.scene3d.camera;
        let is = now.eq_ignore_ascii_case(&h.hex());
        let to = match e.get("active").and_then(Value::as_bool) {
            Some(true) if !is => h.hex(),
            Some(false) if is => String::new(),
            // The first camera of the drawing.
            None if now.is_empty() => h.hex(),
            _ => return,
        };
        if let Ok(d) = self.s.doc_mut() {
            d.scene3d.camera = to;
        }
    }

    /// Run an entry; one that fails half way leaves nothing behind.
    fn attempt(&mut self, path: &str, f: impl FnOnce(&mut Self) -> std::result::Result<(), Fault>) {
        let before = self.s.state().ok().map(|st| st.doc.clone());
        if let Err(e) = f(self) {
            if let (Some(d), Ok(st)) = (before, self.s.state_mut())
                && !std::sync::Arc::ptr_eq(&d, &st.doc)
            {
                st.doc = d;
                self.index = Index::of(self.s);
            }
            self.say(note_of(path, e));
        }
    }

    /// The wall an opening of the top of the document goes in, and its entry for that wall.
    fn opening(&mut self, k: &'static Kind, path: &str, e: &Entry) -> std::result::Result<(), Fault> {
        let levels = self.levels();
        let mark = text(e, "id").map(str::to_lowercase);
        let wall = if let Some(w) = text(e, "wall") {
            let found = self.index.find(w).first().map(|(_, h)| *h);
            found.ok_or_else(|| {
                fault("wall", format!("There is no wall \"{w}\"."), "Give the id of an entry of `walls`, or of a wall of the drawing.")
            })?
        } else if let Some(at) = e.get("at").and_then(super::super::super::point_value) {
            let near = self.site(&levels, |site| {
                let floor = site.level(e)?.map_or(0.0, |l| l.elevation);
                let walls = site.walls(floor);
                Ok(walls.iter().filter_map(|(h, m)| Some((*h, building::against(m, at)?.2))).min_by(|a, b| a.1.total_cmp(&b.1)))
            })?;
            near.filter(|(_, d)| *d <= self.unit.per_metre)
                .map(|(h, _)| h)
                .ok_or_else(|| fault("at", "There is no wall within a metre of this point.", "Give a point on a wall, or name the wall in `wall`."))?
        } else {
            match mark.as_ref().and_then(|m| self.marks.get(m)).map(Vec::as_slice) {
                Some([h]) => *h,
                Some([]) | None => {
                    return Err(fault(
                        "wall",
                        "Say which wall it goes in.",
                        "Give `wall` (the id of the wall) with `middle`, or a point `at` on the wall.",
                    ));
                }
                Some(l) => return Err(fault("wall", format!("{} walls have an opening with this id.", l.len()), "Say which one in `wall`.")),
            }
        };
        let mut o = e.clone();
        o.remove("wall");
        o.remove("level");
        o.insert(AT.into(), json!(path));
        let list = if k.list == "openings" { "openings" } else { k.list };
        let mut w = Entry::new();
        w.insert("id".into(), json!(self.index.shown(wall)));
        w.insert(list.into(), json!([Value::Object(o)]));
        self.wall(&w, "", &[])
    }

    /// A wall, taking along the openings that come from other walls.
    fn wall(&mut self, e: &Entry, path: &str, listed: &[Handle]) -> std::result::Result<(), Fault> {
        self.item(&fields::WALLS, path, e)?;
        let own: BTreeSet<Handle> = text(e, "id").map(|i| self.index.find(i).into_iter().map(|(_, h)| h).collect()).unwrap_or_default();
        for list in ["doors", "windows", "openings"] {
            for o in e.get(list).and_then(Value::as_array).into_iter().flatten() {
                let Some(id) = o.get("id").and_then(Value::as_str) else { continue };
                let key = id.trim().to_lowercase();
                // Several openings may share a mark: only a mark that was the only one moves.
                let from = match self.marks.get(&key).map(Vec::as_slice) {
                    Some([h]) if !own.contains(h) && !listed.contains(h) => *h,
                    _ => continue,
                };
                self.drop_opening(from, &key)?;
                self.removed = self.removed.saturating_sub(1);
                self.marks.insert(key, own.iter().copied().collect());
                self.notes.push(Note::new(path, format!("\"{id}\" was moved here from the wall \"{}\".", self.index.shown(from)), ""));
            }
        }
        Ok(())
    }

    fn object(&mut self, path: &str, item: &Value) {
        let Some(o) = item.as_object() else {
            return self.say(Note::new(
                path,
                "Each entry of `objects` must be an object with a `shape`.",
                "model3d.help {\"topic\": \"document\"} shows the shapes.",
            ));
        };
        let id = o.get("id").and_then(Value::as_str).map(str::to_string);
        let found = id.as_deref().map(|i| self.index.find(i)).unwrap_or_default();
        let old = found.first().and_then(|(_, h)| Some((*h, self.model(*h)?)));
        let read = raw::read(self.s, o, old.as_ref().map(|(_, m)| m), &self.unit);
        let (mut m, x) = match read {
            Ok(v) => v,
            Err(list) => {
                for p in list.into_iter().take(20) {
                    self.say(Note::new(join(path, &p.path), p.message, "model3d.help {\"topic\": \"document\"} shows an example of every shape."));
                }
                return;
            }
        };
        let twin = if id.is_none() { self.twin(&m) } else { None };
        if let Some(h) = twin {
            let shown = self.index.shown(h);
            self.touched.insert(h, path.into());
            self.done.insert(shown, (State::Unchanged, vec![h]));
            return;
        }
        self.attempt(path, |r| {
            let id = id.unwrap_or_else(|| r.ids.fresh(&slug(if m.name.is_empty() { m.shape.type_name() } else { &m.name })));
            if id.starts_with('#') && old.is_none() {
                return Err(fault("id", format!("There is no object {id} in the drawing."), "Choose an id without # for a new one."));
            }
            if !id.starts_with('#') && old.as_ref().is_none_or(|(_, o)| !o.info.contains_key(entry::OF)) {
                m.info.insert(entry::ID.into(), id.clone());
            }
            let (h, state) = match old {
                Some((h, o)) => {
                    let same = entry::same(&m, &o, 2e-6 * r.unit.per_metre);
                    if !same {
                        replace(r.s, CMD, h, m.clone()).map_err(|e| as_fault(&e))?;
                    }
                    (h, if same { State::Unchanged } else { State::Updated })
                }
                None => {
                    let h = r.s.add_entity(EntityKind::Model3d(Box::new(m.clone()))).map_err(|e| as_fault(&e))?;
                    layers3d::put(r.s, h, layers3d::of(&m)).map_err(|e| as_fault(&e))?;
                    r.index.add(h, &m);
                    (h, State::Added)
                }
            };
            x.on_entity(r.s, h).map_err(|e| as_fault(&e))?;
            r.touched.insert(h, path.into());
            r.done.insert(id, (state, vec![h]));
            Ok(())
        });
    }
}

/// Rough count of the entries, without going into them more than needed.
fn entries(d: &Map<String, Value>) -> usize {
    d.values().map(|v| v.as_array().map_or(1, Vec::len)).sum()
}

fn apply(s: &mut Session, p: &Value) -> Result<Value> {
    in_model_space(CMD, s)?;
    let doc = document(p)?;
    let (dry, all_or_none) = (flag(CMD, p, "dryRun", false)?, flag(CMD, p, "allOrNone", false)?);
    let scope = match p.get("advice") {
        None | Some(Value::Null | Value::Bool(true)) => Some(false),
        Some(Value::Bool(false)) => None,
        Some(Value::String(t)) if t.eq_ignore_ascii_case("all") => Some(true),
        Some(_) => return Err(bad(CMD, "`advice` must be true, false or \"all\" (about the whole model)")),
    };
    if entries(&doc) > MAX_ENTRIES {
        return Err(refused(CMD, format!("A document can have at most {MAX_ENTRIES} entries: send it in parts, they add up in the drawing.")));
    }
    let u = per_metre(s);
    let mut notes = Vec::new();
    let unit = match doc.get("units") {
        None | Some(Value::Null) => {
            notes.push(Note::new(
                "units",
                "The document has no `units`: its lengths were read as metres.",
                "Write \"units\": \"m\", or cm, mm, ft or in.",
            ));
            Unit::named("m", u)
        }
        Some(v) => v.as_str().and_then(|t| Unit::named(t, u)),
    };
    let unit = unit.ok_or_else(|| bad(CMD, "`units` must be one of: m, cm, mm, ft, in, drawing"))?;
    let before = s.state().map(|st| st.doc.clone())?;

    let index = Index::of(s);
    let mut marks: BTreeMap<String, Vec<Handle>> = BTreeMap::new();
    for (h, m) in all(s) {
        if let Shape3d::Wall { openings, .. } = &m.shape {
            for o in openings.iter().filter(|o| !o.mark.is_empty()) {
                let l = marks.entry(o.mark.to_lowercase()).or_default();
                if !l.contains(&h) {
                    l.push(h);
                }
            }
        }
    }
    let ids = Ids::of(s);
    let mut r = Run {
        s,
        unit,
        ids,
        index,
        problems: Vec::new(),
        notes,
        done: BTreeMap::new(),
        touched: BTreeMap::new(),
        places: None,
        marks,
        given: BTreeSet::new(),
        moved: Vec::new(),
        removed: 0,
    };
    r.picture_entries(doc.get("pictures").unwrap_or(&Value::Null));
    r.material_entries(doc.get("materials").unwrap_or(&Value::Null));
    let names: BTreeSet<String> = {
        let own = r.s.doc()?.materials3d.iter().map(|m| m.name.to_lowercase());
        own.chain(catalogue::library_materials().iter().map(|m| m.name.to_lowercase())).collect()
    };
    let known = |t: &str| t.trim().is_empty() || names.contains(&t.trim().to_lowercase());
    let parsed = {
        let lamp = |id: &str| {
            let h = r.index.find(id).first().map(|(_, h)| *h);
            h.and_then(|h| r.model(h)).is_some_and(|m| matches!(m.shape, Shape3d::Component { .. }))
        };
        parse(&doc, unit, &known, &lamp)
    };
    r.problems.extend(parsed.problems);
    r.removals(doc.get("remove").unwrap_or(&Value::Null));
    if !parsed.levels.is_empty() {
        r.level_entries(&parsed.levels);
    }
    for i in &parsed.items {
        if let Some(id) = text(&i.entry, "id") {
            // New ids given by the program keep clear of the ones the caller chose.
            r.ids.take(id);
            r.gives(id, &i.path, matches!(i.kind.list, "doors" | "windows" | "openings"));
        }
    }
    let listed: Vec<Handle> = {
        let walls = parsed.items.iter().filter(|i| i.kind.list == "walls");
        walls.filter_map(|i| text(&i.entry, "id")).flat_map(|id| r.index.find(id)).map(|(_, h)| h).collect()
    };
    let (furniture, first): (Vec<Item>, Vec<Item>) = parsed.items.into_iter().partition(|i| i.kind.list == "furniture");
    let (last, first): (Vec<Item>, Vec<Item>) = first.into_iter().partition(|i| matches!(i.kind.list, "services" | "lights" | "cameras"));
    for i in first.into_iter().chain(ordered(furniture)).chain(last) {
        r.attempt(&i.path.clone(), |r| match i.kind.list {
            "walls" => r.wall(&i.entry, &i.path, &listed),
            "doors" | "windows" | "openings" => {
                // The path is in the entry: what goes wrong may be about the wall too.
                r.opening(i.kind, &i.path, &i.entry).map_err(|mut f| {
                    f.field = f.field.strip_prefix(&i.path).map(|t| t.trim_start_matches('.').to_string()).unwrap_or(f.field);
                    f
                })
            }
            _ => r.item(i.kind, &i.path, &i.entry),
        });
    }
    follow(&mut r);
    if let Some(v) = doc.get("objects").filter(|v| !v.is_null()) {
        match v.as_array() {
            Some(a) => {
                for (i, v) in a.iter().enumerate() {
                    let path = format!("objects[{i}]");
                    if let Some(id) = v.as_object().and_then(|o| text(o, "id")) {
                        r.gives(id, &path, false);
                    }
                    r.object(&path, v);
                }
            }
            None => r.say(Note::new("objects", "`objects` must be a list.", "Use the other lists for walls, rooms and furniture.")),
        }
    }
    for (k, e) in &parsed.settings {
        r.settings(k, e);
    }

    let failed = !r.problems.is_empty();
    let nothing = failed && all_or_none;
    let advice = match scope {
        Some(whole) if !nothing => {
            let shown = |h: Handle| r.index.shown(h);
            advice::about(r.s, &r.unit, if whole { None } else { Some(&r.touched) }, &shown)
        }
        _ => Vec::new(),
    };
    let count = |s: State| r.done.values().filter(|(x, _)| *x == s).count();
    let (added, updated, unchanged) = (count(State::Added), count(State::Updated), count(State::Unchanged));
    let handles = |l: &[Handle]| match l {
        [h] => json!(h.hex()),
        l => json!(l.iter().map(|h| h.hex()).collect::<Vec<_>>()),
    };
    let ids: Map<String, Value> = if nothing || dry {
        r.done.keys().map(|k| (k.clone(), Value::Null)).collect()
    } else {
        r.done.iter().map(|(k, (_, l))| (k.clone(), handles(l))).collect()
    };
    let removed = r.removed;
    let (problems, notes) = (std::mem::take(&mut r.problems), std::mem::take(&mut r.notes));
    if (dry || nothing)
        && let Ok(st) = s.state_mut()
    {
        st.doc = before;
    }
    let what = |n: usize, w: &str| if n > 0 { Some(format!("{n} {w}")) } else { None };
    let list: Vec<String> =
        [what(added, "added"), what(updated, "changed"), what(unchanged, "already so"), what(removed, "removed")].into_iter().flatten().collect();
    let told = if list.is_empty() { "nothing to change".to_string() } else { list.join(", ") };
    let left = match problems.len() {
        0 => String::new(),
        1 => " 1 problem: see `problems`.".into(),
        n => format!(" {n} problems: see `problems`."),
    };
    let look = if advice.is_empty() { String::new() } else { format!(" {} to look at: see `advice`.", advice.len()) };
    let message = if nothing {
        format!("Nothing was changed, because all or nothing was asked for.{left}")
    } else {
        format!(
            "{}{}{}.{left}{look}",
            if dry { "It would be: " } else { "" },
            told.get(..1).unwrap_or_default().to_uppercase(),
            told.get(1..).unwrap_or_default()
        )
    };
    let more = problems.len().saturating_sub(MAX_PROBLEMS);
    let json = |l: Vec<Note>| l.iter().take(MAX_PROBLEMS).map(Note::json).collect::<Vec<_>>();
    let mut out = json!({
        "ok": !failed, "dryRun": dry, "added": if nothing { 0 } else { added }, "updated": if nothing { 0 } else { updated },
        "unchanged": unchanged, "removed": if nothing { 0 } else { removed },
        "ids": ids, "problems": json(problems), "advice": advice, "notes": json(notes), "message": message,
    });
    if more > 0
        && let Some(o) = out.as_object_mut()
    {
        o.insert("problemsMore".into(), json!(more));
    }
    Ok(out)
}

/// Chairs whose table moved go with it.
fn follow(r: &mut Run) {
    let moved: BTreeSet<String> = std::mem::take(&mut r.moved).into_iter().collect();
    if moved.is_empty() {
        return;
    }
    let mut groups: BTreeSet<String> = BTreeSet::new();
    for (_, m) in all(r.s) {
        if let (Some(t), Some(of)) = (m.info.get(entry::AROUND), m.info.get(entry::OF))
            && moved.contains(&t.to_lowercase())
            && !r.given.contains(&of.to_lowercase())
        {
            groups.insert(of.clone());
        }
    }
    for id in groups {
        let mut e = Entry::new();
        e.insert("id".into(), json!(id));
        r.notes.push(Note::new("furniture", format!("\"{id}\" went with the table it stands around."), ""));
        r.attempt("furniture", |r| r.item(&fields::FURNITURE, "furniture", &e));
    }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Building from a Document", apply).params(
        "{document: {units: m|cm|mm|ft|in, levels?, pictures?: [{name, path | data, glow}], materials?, walls?: [{id, points, doors: [{id, middle}], windows}], rooms?: [{id, name, at}], roof?, stairs?, furniture?: [{id, component, at|center|wall + along|around + count|on, facing}], slabs?, columns?, beams?, railings?, footings?, services?, lights?, cameras?, sun?, site?, render?, objects?, remove?: [id]} (or its JSON text, or the same fields here), dryRun? (true: only tell), allOrNone?, advice? (true | false | \"all\")} \u{2192} {ok, added, updated, unchanged, removed, ids: {id: handle}, problems: [{path, message, suggestion}], advice: [{id, message, suggestion}], notes, message}. Entries with an id that exists change it; everything else stays. model3d.help explains the document with examples",
    )]
}
