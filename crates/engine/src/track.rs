//! Change tracking for hosts.
//!
//! A host that mirrors the session somewhere else (the browser worker facade, a collaboration
//! hub) needs to know what changed after each call without polling the whole session every
//! frame. This module gives it the pieces, all host-agnostic:
//!
//! - **committed records** ([`Committed`]): every state-changing command that completed at the
//!   top level, in order, either in its JSON form (`{id, params}`) or, for an interactive
//!   command, with the inputs it was resolved to (`{name, pickfirst, inputs}`). Replaying them in
//!   order on the same starting drawing ([`Session::replay`]) gives the same drawing, because
//!   the engine is deterministic. Recording is off by default ([`Session::set_recording`]).
//! - a **log cursor** ([`Session::log_seq`], [`Session::log_since`]): the command history is
//!   capped, so hosts keep a monotonic line count instead of an index.
//! - a [`ChangeTracker`] that compares the prompt, the running command, the selection, the
//!   documents and their tables with what it saw last ([`ChangeTracker::collect`]). Tables are
//!   compared only when a drawing's `Arc` changed, so an idle call costs a few pointer compares.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_doc::{Drawing, Handle, Space};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Input, Prompt, Result, Session, Settings, find_command};

/// Most records kept between two [`Session::take_committed`] calls; older ones are dropped and
/// counted ([`Session::committed_dropped`]), so a host that never drains them cannot grow memory
/// without bound.
pub const MAX_PENDING_COMMITTED: usize = 10_000;

/// Most inputs one interactive record keeps. A longer command is recorded truncated and marked
/// [`Committed::snapshot`], so the host takes a full snapshot right after it.
pub const MAX_RECORD_INPUTS: usize = 100_000;

/// How an interactive command was started, so a record can start it again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Origin {
    /// [`Session::start`] with the record's name.
    #[default]
    Command,
    /// [`Session::start_grip_edit`] with these hot grips (object, grip index).
    Grip { hot: Vec<(Handle, usize)> },
    /// [`Session::start_dyn_grip`] on a dynamic block reference's parameter.
    DynGrip { handle: Handle, node: i32, part: DynGripPart },
}

/// Which point of a dynamic block parameter a dynamic grip drags (mirrors
/// [`bidcad_doc::dynblock::GripPart`], which has no `Deserialize`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DynGripPart {
    Base,
    End,
    At,
}

impl From<bidcad_doc::dynblock::GripPart> for DynGripPart {
    fn from(p: bidcad_doc::dynblock::GripPart) -> Self {
        match p {
            bidcad_doc::dynblock::GripPart::Base => DynGripPart::Base,
            bidcad_doc::dynblock::GripPart::End => DynGripPart::End,
            bidcad_doc::dynblock::GripPart::At => DynGripPart::At,
        }
    }
}

impl From<DynGripPart> for bidcad_doc::dynblock::GripPart {
    fn from(p: DynGripPart) -> Self {
        match p {
            DynGripPart::Base => bidcad_doc::dynblock::GripPart::Base,
            DynGripPart::End => bidcad_doc::dynblock::GripPart::End,
            DynGripPart::At => bidcad_doc::dynblock::GripPart::At,
        }
    }
}

/// A completed state-changing command, in a form that can be replayed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Committed {
    /// A JSON-form command ([`Session::execute`]).
    #[serde(rename_all = "camelCase")]
    Execute {
        id: String,
        params: Value,
        /// The selection when it ran (commands may act on it).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pickfirst: Vec<Handle>,
        /// Replaying this record depends on more than the drawing (undo history): the host
        /// should take a snapshot right after it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        snapshot: bool,
    },
    /// An interactive command with the inputs it received, as resolved by the session
    /// (selections as picked objects, snaps as points).
    #[serde(rename_all = "camelCase")]
    Interactive {
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pickfirst: Vec<Handle>,
        inputs: Vec<Input>,
        #[serde(default, skip_serializing_if = "is_command_origin")]
        origin: Origin,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        snapshot: bool,
    },
}

fn is_command_origin(o: &Origin) -> bool {
    *o == Origin::Command
}

impl Committed {
    /// The command id (JSON form) or name (interactive).
    pub fn name(&self) -> &str {
        match self {
            Committed::Execute { id, .. } => id,
            Committed::Interactive { name, .. } => name,
        }
    }
    /// The host should snapshot the drawing right after this record (see the field docs).
    pub fn wants_snapshot(&self) -> bool {
        match self {
            Committed::Execute { snapshot, .. } | Committed::Interactive { snapshot, .. } => *snapshot,
        }
    }
}

/// What a record compares against to decide whether a command changed anything.
#[derive(Clone, Debug)]
pub(crate) struct Mark {
    uid: Option<u64>,
    doc: Option<Arc<Drawing>>,
    settings: Settings,
    docs: usize,
    active: usize,
    pickfirst: Vec<Handle>,
}

/// The recording state of a running interactive command ([`crate::Running::record`]).
#[derive(Clone, Debug, Default)]
pub struct RunRecord {
    pub origin: Origin,
    pub inputs: Vec<Input>,
    /// More inputs arrived than [`MAX_RECORD_INPUTS`].
    pub truncated: bool,
    /// The command started at the top level with recording on; `None` = not recorded.
    pub(crate) mark: Option<Mark>,
}

impl RunRecord {
    pub fn new(origin: Origin) -> Self {
        RunRecord { origin, ..RunRecord::default() }
    }
    pub(crate) fn push(&mut self, i: &Input) {
        if self.mark.is_none() {
            return;
        }
        if self.inputs.len() >= MAX_RECORD_INPUTS {
            self.truncated = true;
        } else {
            self.inputs.push(i.clone());
        }
    }
}

impl Mark {
    /// Did the session change since the mark (the drawing of the document the command started
    /// in, the settings, the documents open or the current one)?
    fn changed(&self, s: &Session) -> bool {
        let doc_changed = match (self.uid, &self.doc) {
            (Some(uid), Some(before)) => match s.docs.iter().find(|d| d.uid == uid) {
                Some(st) => !Arc::ptr_eq(&st.doc, before),
                None => true,
            },
            _ => false,
        };
        doc_changed || s.settings != self.settings || s.docs.len() != self.docs || s.active != self.active
    }
    /// The command changed the drawing it started in without an undo step of its own (UNDO,
    /// REDO): replaying it needs the undo history, which a snapshot does not carry.
    fn history_dependent(&self, s: &Session, undoable: bool) -> bool {
        if undoable {
            return false;
        }
        match (self.uid, &self.doc) {
            (Some(uid), Some(before)) => s.docs.iter().find(|d| d.uid == uid).is_some_and(|st| !Arc::ptr_eq(&st.doc, before)),
            _ => false,
        }
    }
}

impl Session {
    /// Turn committed-record keeping on or off (off by default: the CLI and tests never drain
    /// it). Turning it off drops the pending records.
    pub fn set_recording(&mut self, on: bool) {
        self.recording = on;
        if !on {
            self.committed.clear();
        }
    }
    pub fn recording(&self) -> bool {
        self.recording
    }
    /// The records of state-changing commands completed since the last call, oldest first.
    pub fn take_committed(&mut self) -> Vec<Committed> {
        std::mem::take(&mut self.committed)
    }
    /// How many records were dropped because more than [`MAX_PENDING_COMMITTED`] were pending.
    pub fn committed_dropped(&self) -> u64 {
        self.committed_dropped
    }

    /// Total lines ever added to the command history (monotonic, unlike `log.len()`).
    pub fn log_seq(&self) -> u64 {
        self.log_seq
    }
    /// The history lines added after `cursor` (a previous [`Self::log_seq`]) that are still kept,
    /// and the new cursor.
    pub fn log_since(&self, cursor: u64) -> (&[String], u64) {
        let new = usize::try_from(self.log_seq.saturating_sub(cursor)).unwrap_or(usize::MAX).min(self.log.len());
        let start = self.log.len().saturating_sub(new);
        (self.log.get(start..).unwrap_or(&[]), self.log_seq)
    }

    /// A mark for a command starting now, when its record is kept: recording on and not nested
    /// inside another recorded unit (a command running a command, a replay).
    pub(crate) fn record_mark(&self) -> Option<Mark> {
        if !self.recording || self.rec_depth > 0 {
            return None;
        }
        let st = self.state().ok();
        Some(Mark {
            uid: st.map(|s| s.uid),
            doc: st.map(|s| s.doc.clone()),
            settings: self.settings.clone(),
            docs: self.docs.len(),
            active: self.active,
            pickfirst: st.map(|s| s.selection.clone()).unwrap_or_default(),
        })
    }

    fn push_committed(&mut self, c: Committed) {
        if self.committed.len() >= MAX_PENDING_COMMITTED {
            self.committed.remove(0);
            self.committed_dropped = self.committed_dropped.saturating_add(1);
        }
        self.committed.push(c);
    }

    /// Record a finished JSON-form command if it changed anything.
    pub(crate) fn record_execute(&mut self, mark: Option<Mark>, id: &str, params: &Value) {
        let Some(mark) = mark else { return };
        if !mark.changed(self) {
            return;
        }
        let undoable = find_command(id).is_some_and(|c| c.undoable);
        let snapshot = mark.history_dependent(self, undoable);
        let id = find_command(id).map_or_else(|| id.to_string(), |c| c.id.to_string());
        self.push_committed(Committed::Execute { id, params: params.clone(), pickfirst: mark.pickfirst, snapshot });
    }

    /// Record a finished interactive command if it changed anything. A transparent command that
    /// finishes inside another one (the outer command is suspended) is recorded on its own, and
    /// the outer command's mark moves past what it changed, so the outer command is recorded
    /// only for its own changes.
    pub(crate) fn record_interactive(&mut self, name: &str, rec: RunRecord) {
        let RunRecord { origin, inputs, truncated, mark } = rec;
        let Some(mark) = mark else { return };
        if !mark.changed(self) {
            return;
        }
        let undoable = find_command(name).is_some_and(|c| c.undoable);
        let snapshot = truncated || mark.history_dependent(self, undoable);
        self.rebase_suspended(&mark);
        self.push_committed(Committed::Interactive { name: name.to_string(), pickfirst: mark.pickfirst, inputs, origin, snapshot });
    }

    /// The suspended (outer) command's mark, where it still equals `nested`'s starting state,
    /// takes the current state: the nested command's record carries that change.
    fn rebase_suspended(&mut self, nested: &Mark) {
        let settings = self.settings.clone();
        let doc = nested.uid.and_then(|uid| self.docs.iter().find(|d| d.uid == uid)).map(|st| st.doc.clone());
        let Some(outer) = self.suspended.as_mut().and_then(|r| r.record.mark.as_mut()) else { return };
        if outer.settings == nested.settings {
            outer.settings = settings;
        }
        let same_doc = matches!((&outer.doc, &nested.doc), (Some(a), Some(b)) if Arc::ptr_eq(a, b));
        if same_doc && outer.uid == nested.uid {
            outer.doc = doc;
        }
    }

    /// Apply a committed record (journal recovery, a collaboration op). Nothing it does is
    /// recorded again. A command running now is cancelled first. The record's own error (it
    /// failed the same way when it was recorded) is returned for the host to log.
    pub fn replay(&mut self, rec: &Committed) -> Result<()> {
        self.rec_depth = self.rec_depth.saturating_add(1);
        let r = self.replay_inner(rec);
        self.rec_depth = self.rec_depth.saturating_sub(1);
        r
    }

    fn replay_inner(&mut self, rec: &Committed) -> Result<()> {
        if self.running.is_some() {
            self.cancel();
        }
        match rec {
            Committed::Execute { id, params, pickfirst, .. } => {
                self.set_selection(pickfirst.clone());
                self.execute(id, params).map(|_| ())
            }
            Committed::Interactive { name, pickfirst, inputs, origin, .. } => {
                self.set_selection(pickfirst.clone());
                match origin {
                    Origin::Command => self.start(name)?,
                    Origin::Grip { hot } => self.start_grip_edit(hot)?,
                    Origin::DynGrip { handle, node, part } => self.start_dyn_grip(*handle, *node, (*part).into())?,
                }
                let mut result = Ok(());
                for i in inputs {
                    if self.running.is_none() {
                        break;
                    }
                    // The inputs are already resolved (picks, snaps, typed modifiers): they go to
                    // the command as it received them.
                    if let Err(e) = self.feed(Some(i.clone())) {
                        result = Err(e);
                        break;
                    }
                }
                if self.running.is_some() {
                    self.cancel();
                }
                result
            }
        }
    }
}

/// Which tables of a drawing differ between two versions of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableFlags {
    pub layers: bool,
    /// Linetypes and text, dimension, multileader, table and multiline styles.
    pub styles: bool,
    pub blocks: bool,
    pub layouts: bool,
}

impl TableFlags {
    pub fn any(&self) -> bool {
        self.layers || self.styles || self.blocks || self.layouts
    }
    fn or(self, o: TableFlags) -> TableFlags {
        TableFlags {
            layers: self.layers || o.layers,
            styles: self.styles || o.styles,
            blocks: self.blocks || o.blocks,
            layouts: self.layouts || o.layouts,
        }
    }
    fn all() -> TableFlags {
        TableFlags { layers: true, styles: true, blocks: true, layouts: true }
    }
}

/// Compare the tables of two versions of a drawing. Cheap: tables are small, blocks are compared
/// by pointer (they are `Arc`s shared between versions until edited).
pub fn table_changes(old: &Drawing, new: &Drawing) -> TableFlags {
    let blocks =
        old.blocks.len() != new.blocks.len() || old.blocks.iter().zip(new.blocks.iter()).any(|((ka, a), (kb, b))| ka != kb || !Arc::ptr_eq(a, b));
    // The current layer, linetype and styles are listed with the tables (the Layers palette marks
    // the current layer): a change of them is a change of the table.
    let header = |names: &[&str]| names.iter().any(|n| old.header.get(n) != new.header.get(n));
    TableFlags {
        layers: old.layers != new.layers || header(&["CLAYER"]),
        styles: header(&["CELTYPE", "TEXTSTYLE", "DIMSTYLE", "CMLEADERSTYLE", "CTABLESTYLE", "CMLSTYLE"])
            || old.linetypes != new.linetypes
            || old.text_styles != new.text_styles
            || old.dim_styles != new.dim_styles
            || old.mleader_styles != new.mleader_styles
            || old.table_styles != new.table_styles
            || old.mline_styles != new.mline_styles,
        blocks,
        layouts: old.layouts != new.layouts,
    }
}

/// Counters a host can use as cache keys for table queries: each bumps when that table changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRevisions {
    pub layers: u64,
    pub styles: u64,
    pub blocks: u64,
    pub layouts: u64,
}

impl TableRevisions {
    fn bump(&mut self, f: TableFlags) {
        let up = |n: &mut u64, b: bool| {
            if b {
                *n = n.saturating_add(1);
            }
        };
        up(&mut self.layers, f.layers);
        up(&mut self.styles, f.styles);
        up(&mut self.blocks, f.blocks);
        up(&mut self.layouts, f.layouts);
    }
}

/// A summary of one open document, as a host shows it (file tabs).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocSummary {
    pub index: usize,
    pub uid: u64,
    pub title: String,
    pub path: Option<String>,
    pub dirty: bool,
    pub revision: u64,
    pub space: Space,
    pub block_editor: Option<String>,
    pub entities: usize,
    pub tables: TableRevisions,
}

impl DocSummary {
    fn new(index: usize, st: &crate::DocState, tables: TableRevisions) -> DocSummary {
        DocSummary {
            index,
            uid: st.uid,
            title: st.title.clone(),
            path: st.path.clone(),
            dirty: st.is_dirty(),
            revision: st.revision,
            space: st.space.clone(),
            block_editor: st.block_editor().map(str::to_string),
            entities: st.doc.entity_count(),
            tables,
        }
    }

    /// Whether [`Self::new`] would give the same again at this place.
    fn is_of(&self, st: &crate::DocState, tables: TableRevisions) -> bool {
        self.uid == st.uid
            && self.revision == st.revision
            && self.dirty == st.is_dirty()
            && self.tables == tables
            && self.entities == st.doc.entity_count()
            && self.title == st.title
            && self.path == st.path
            && self.space == st.space
            && self.block_editor.as_deref() == st.block_editor()
    }
}

/// What changed since the tracker's previous [`ChangeTracker::collect`]. `None` fields did not
/// change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// New command-history lines.
    pub log: Vec<String>,
    /// History lines that scrolled out of the capped log before they could be collected.
    pub log_lost: u64,
    /// The prompt (`Some(None)`: no command prompt any more) and its display text.
    pub prompt: Option<(Option<Prompt>, String)>,
    /// The running command's id (`Some(None)`: none).
    pub running: Option<Option<String>>,
    pub selection: Option<Vec<Handle>>,
    /// The active document's index (`Some(None)`: no document open).
    pub active: Option<Option<usize>>,
    /// All document summaries, when any of them changed.
    pub docs: Option<Vec<DocSummary>>,
    /// Tables changed in the active document (or the active document is another one).
    pub tables: TableFlags,
    /// The session settings changed.
    pub settings: bool,
    /// Something observable changed in a drawing (any document's revision).
    pub drawing: bool,
    pub committed: Vec<Committed>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        *self == Changes::default()
    }
}

#[derive(Clone, Debug)]
struct DocSeen {
    doc: Arc<Drawing>,
    revision: u64,
    tables: TableRevisions,
}

/// Remembers what a host last saw of a session; [`Self::collect`] reports the differences.
/// Create it after the session (its first `collect` reports everything as changed).
#[derive(Clone, Debug, Default)]
pub struct ChangeTracker {
    started: bool,
    log_seq: u64,
    prompt: Option<Prompt>,
    prompt_text: String,
    running: Option<String>,
    selection: Vec<Handle>,
    active: Option<usize>,
    docs: Vec<DocSummary>,
    seen: BTreeMap<u64, DocSeen>,
    settings: Option<Settings>,
}

impl ChangeTracker {
    pub fn new() -> Self {
        ChangeTracker::default()
    }

    /// The table revision counters of the document `uid` as last collected.
    pub fn table_revisions(&self, uid: u64) -> Option<TableRevisions> {
        self.seen.get(&uid).map(|d| d.tables)
    }

    /// Compare the session with what this tracker saw last, update it, and take the session's
    /// committed records.
    pub fn collect(&mut self, s: &mut Session) -> Changes {
        let mut c = Changes { committed: s.take_committed(), ..Changes::default() };
        let first = !self.started;
        self.started = true;

        let (lines, seq) = s.log_since(self.log_seq);
        let expected = seq.saturating_sub(self.log_seq);
        c.log = lines.to_vec();
        c.log_lost = expected.saturating_sub(c.log.len() as u64);
        self.log_seq = seq;

        let (prompt, text) = s.prompt_and_text();
        if first || prompt != self.prompt || text != self.prompt_text {
            c.prompt = Some((prompt.clone(), text.clone()));
            self.prompt = prompt;
            self.prompt_text = text;
        }
        let running = s.running.as_ref().map(|r| r.id.as_str());
        if first || running != self.running.as_deref() {
            self.running = running.map(str::to_string);
            c.running = Some(self.running.clone());
        }
        let selection = s.state().map(|st| st.selection.as_slice()).unwrap_or_default();
        if first || selection != self.selection {
            self.selection = selection.to_vec();
            c.selection = Some(self.selection.clone());
        }
        let active = s.state().ok().map(|_| s.active);
        let active_changed = first || active != self.active;
        if active_changed {
            c.active = Some(active);
            self.active = active;
        }
        if first || self.settings.as_ref() != Some(&s.settings) {
            c.settings = true;
            self.settings = Some(s.settings.clone());
        }

        // Documents: compare tables only for drawings whose Arc changed.
        let mut tables_active = TableFlags::default();
        // This runs after every move of the cursor, and mostly nothing changed: the summaries are
        // made only when one is different.
        let mut same = !first && self.docs.len() == s.docs.len();
        for (index, st) in s.docs.iter().enumerate() {
            let tables = match self.seen.get_mut(&st.uid) {
                Some(seen) => {
                    if !Arc::ptr_eq(&seen.doc, &st.doc) {
                        let f = table_changes(&seen.doc, &st.doc);
                        seen.tables.bump(f);
                        if index == s.active {
                            tables_active = tables_active.or(f);
                        }
                        seen.doc = st.doc.clone();
                    }
                    if seen.revision != st.revision {
                        c.drawing = true;
                        seen.revision = st.revision;
                    }
                    seen.tables
                }
                None => {
                    c.drawing = true;
                    let seen = DocSeen { doc: st.doc.clone(), revision: st.revision, tables: TableRevisions::default() };
                    let t = seen.tables;
                    self.seen.insert(st.uid, seen);
                    t
                }
            };
            same = same && self.docs.get(index).is_some_and(|d| d.is_of(st, tables));
        }
        // Forget closed documents.
        if self.seen.len() > s.docs.len() {
            self.seen.retain(|uid, _| s.docs.iter().any(|d| d.uid == *uid));
        }
        if active_changed && active.is_some() {
            // Another document is shown: every table list the host holds is stale.
            tables_active = TableFlags::all();
        }
        c.tables = tables_active;
        if !same {
            let tables = |uid: u64| self.seen.get(&uid).map(|d| d.tables).unwrap_or_default();
            self.docs = s.docs.iter().enumerate().map(|(index, st)| DocSummary::new(index, st, tables(st.uid))).collect();
            c.docs = Some(self.docs.clone());
        }
        c
    }
}
