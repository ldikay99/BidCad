//! The history of a drawing: records of its steps, each of which stands alone.
//!
//! A **step** is what one undo takes back: a command, everything one call of an AI did
//! ([`Session::one_step`]), or everything between UNDO BEgin and End. Going back is a step too. Each
//! command that changed the drawing gives exactly one [`Record`]; those of an UNDO group carry the
//! same number of a step. A record holds what is different in the drawing afterwards
//! ([`bidcad_doc::change`]), not an order to work it out again. So a fresh engine that opened the
//! drawing as it was at any time before ([`Whole`]) comes to exactly the same drawing with
//! [`Session::replay_record`]: without the clipboard, files, settings, selection or undo steps of the
//! session that made it, on any processor, and without running anything somebody else wrote down.
//!
//! - **Head and body.** The [`Head`] is all that somebody needs who only keeps records: format,
//!   drawing, place in the row, step, and the digests before and after. The body is text for the
//!   engine alone.
//! - **Undo and redo** carry what they changed like every other step. They say how many steps they
//!   went, only so that a replay can rebuild the undo stack; the result never depends on it.
//! - **A replay** refuses a record that does not follow the drawing it has, whose result is not the
//!   one that was written down, or that holds what no file may hold ([`check`]); the drawing then
//!   stays as it was.
//! - **Nothing is missed.** A step is found by comparing the drawing with the one of the last
//!   record, not by trusting commands to report what they do. A change made outside a command (the
//!   view of a layout's viewport) goes with the next step, or with [`Session::finish_records`].
//! - **Nothing waits.** At the end of a command only the pointers to the drawing are kept. What
//!   changed is worked out when the host takes the records.
//! - Commands that change nothing a drawing keeps (zoom, settings, isolated objects) have no record.
//! - **The Block Editor** (BEDIT) is part of the state: work in it that is not saved into the block
//!   yet is recorded too, beside the drawing itself.
//!
//! [`crate::track`]'s records are something else: orders for the recovery after a crash in the same
//! browser tab, which replays them in the session they were made for.
//!
//! The format is described in `docs/architecture/drawing-records.md`. **A released format is read for
//! ever**: a change of it gets a new number, and the old one keeps its reader and its stored samples
//! (`tests/all/records`).

pub mod check;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Weak};

use bidcad_doc::change::patch::Ways;
use bidcad_doc::change::{Change, Hints, Writer, nothing};
use bidcad_doc::digest::combine;
use bidcad_doc::{Digest, DigestCache, Drawing, Handle};
use bidcad_geom::Mat3;
use serde::{Deserialize, Serialize};

use crate::{DocState, EngineError, Result, Session, Snapshot, find_command};

/// The format records are written in. Older ones stay readable ([`Body::read`]).
pub const FORMAT: u32 = 1;
/// A step that takes more than this is a head without a body: the whole drawing after it stands for
/// it (ADR-0009, 3.1). [`Session::set_record_limit`] sets another limit.
pub const LARGE_RECORD: usize = 256 << 10;
/// The largest text read as a record or a whole drawing: what one file on the web may have.
pub const MAX_TEXT: usize = 256 << 20;
/// Most steps kept as they are until the host asks for the records; more are written out at once.
const MAX_WAITING: usize = 256;
/// Most drawings kept for records without a body until the host asks for them; the oldest go first.
const MAX_OWED: usize = 32;
/// Most different matrices one record names.
const MAX_WAYS: usize = 16;
/// Of so many steps it is remembered how their objects moved, for the record of taking them back.
const MAX_WENT: usize = 256;
/// The bytes [`Session::whole_drawing`] writes at a time; any number gives the same.
const SLICE: usize = 1 << 20;

/// What a step was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Step,
    /// So many steps were taken back.
    Undo(u32),
    /// So many were done again.
    Redo(u32),
}

/// What a record says about its step. It can be read without knowing anything about drawings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    /// The format of the body, and of the digests.
    pub format: u32,
    /// The drawing, by the name the host gave it ([`Session::name_drawing`]).
    pub drawing: String,
    /// The number of the record: 1 for the first one of the drawing, then without gaps.
    pub seq: u64,
    /// The number of the step it belongs to: that of the record before it, or one more.
    pub step: u64,
    pub kind: Kind,
    /// The command's id, for the list of the history. Nothing runs it.
    pub command: String,
    /// The same for people; of an undo: what it took back.
    pub label: String,
    /// The digest of the drawing before: always the `after` of the record before.
    pub before: Digest,
    pub after: Digest,
    /// It has no body: the whole drawing after it ([`Session::whole_after`]) stands for it.
    pub snapshot: bool,
}

/// What a step did.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Body {
    #[serde(skip_serializing_if = "Change::is_empty")]
    pub change: Change,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<Editor>,
}

/// What happened to the Block Editor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum Editor {
    /// It is open with unsaved work, and was not in the record before. `change` starts from the
    /// drawing without the objects of model space ([`editor_base`]).
    Open(EditorChange),
    /// It was open before; `change` starts from what it held.
    Edited(EditorChange),
    Closed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorChange {
    /// The block.
    pub name: String,
    /// The editor is open on the drawing itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub current: bool,
    /// Everything in it is saved into the block.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub saved: bool,
    #[serde(default, skip_serializing_if = "Change::is_empty")]
    pub change: Change,
}

/// One record: its head, and what the step did as text that only the engine reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub head: Head,
    pub body: String,
}

/// A whole drawing as of a record, as a change that starts from nothing: unlike a drawing file it
/// gives back exactly the same drawing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Whole {
    pub format: u32,
    pub drawing: String,
    /// The record after which it was taken, and its step; 0 before the first.
    pub seq: u64,
    pub step: u64,
    pub digest: Digest,
    pub body: String,
}

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

impl Body {
    fn write(&self) -> Result<String> {
        serde_json::to_string(self).map_err(|e| other(format!("The step can't be written down: {e}.")))
    }
    /// The body of a record or whole drawing in `format`.
    pub fn read(format: u32, text: &str) -> Result<Body> {
        if text.len() > MAX_TEXT {
            return Err(other("The record is too large."));
        }
        match format {
            1 => serde_json::from_str(text).map_err(|e| other(format!("The record can't be read: {e}."))),
            0 => Err(other("The record has no format.")),
            _ => Err(other(format!("This was kept by a newer version of BidCad (format {format}); this one reads up to {FORMAT}."))),
        }
    }
    fn is_empty(&self) -> bool {
        self.editor.is_none() && self.change.is_empty()
    }
}

/// What a drawing is made of for its history.
#[derive(Clone, Debug)]
struct State {
    main: Arc<Drawing>,
    /// The Block Editor, once something in it was changed.
    editor: Option<EditorState>,
}

#[derive(Clone, Debug)]
struct EditorState {
    name: String,
    current: bool,
    saved: bool,
    doc: Arc<Drawing>,
}

/// What the editor's drawing is compared with when its first record is made: the drawing without
/// what the editor does not show of it, so that only the block's own objects are written.
fn editor_base(main: &Drawing, current: bool) -> Drawing {
    let mut d = main.clone();
    if !current {
        d.model = Default::default();
        d.groups.clear();
        d.constraints.clear();
    }
    d
}

impl State {
    /// The state of `st`. An editor nobody has changed anything in is not part of it, unless
    /// `before` had it already.
    fn of(st: &DocState, before: Option<&State>) -> State {
        let known = before.is_some_and(|b| b.editor.is_some());
        let editor = st.block_edit.as_ref().filter(|_| known || st.block_unsaved()).map(|be| EditorState {
            name: be.name.clone(),
            current: be.current,
            saved: !st.block_unsaved(),
            doc: st.doc.clone(),
        });
        State { main: st.drawing().clone(), editor }
    }
    fn same_as(&self, o: &State) -> bool {
        Arc::ptr_eq(&self.main, &o.main)
            && match (&self.editor, &o.editor) {
                (Some(a), Some(b)) => Arc::ptr_eq(&a.doc, &b.doc) && a.name == b.name && a.saved == b.saved,
                (None, None) => true,
                _ => false,
            }
    }
    fn change_to(&self, new: &State, hints: &Hints) -> Result<Body> {
        let between = |a: &Drawing, b: &Drawing| Change::between(a, b, hints).map_err(|e| other(e.to_string()));
        let edited = |base: &Drawing, e: &EditorState| -> Result<EditorChange> {
            Ok(EditorChange { name: e.name.clone(), current: e.current, saved: e.saved, change: between(base, &e.doc)? })
        };
        let editor = match (&self.editor, &new.editor) {
            (None, None) => None,
            (Some(_), None) => Some(Editor::Closed),
            (None, Some(n)) => Some(Editor::Open(edited(&editor_base(&new.main, n.current), n)?)),
            (Some(o), Some(n)) => {
                let c = edited(&o.doc, n)?;
                (!c.change.is_empty() || o.name != n.name || o.saved != n.saved).then_some(Editor::Edited(c))
            }
        };
        let change = if Arc::ptr_eq(&self.main, &new.main) { Change::default() } else { between(&self.main, &new.main)? };
        Ok(Body { change, editor })
    }
    /// What is on the screen: the Block Editor's drawing while it is open.
    fn shown(&self) -> &Arc<Drawing> {
        self.editor.as_ref().map_or(&self.main, |e| &e.doc)
    }
    /// This state after `body`; an error when it does not fit or is not what a drawing may hold.
    fn after(&self, body: &Body) -> Result<State> {
        let apply = |c: &Change, d: &Drawing| -> Result<Arc<Drawing>> {
            let new = c.apply(d).map_err(|e| other(format!("The record can't be used: {e}.")))?;
            check::step(d, &new).map_err(|e| other(format!("The record can't be used: {e}.")))?;
            Ok(Arc::new(new))
        };
        let main = if body.change.is_empty() { self.main.clone() } else { apply(&body.change, &self.main)? };
        let state = |c: &EditorChange, base: &Drawing| -> Result<Option<EditorState>> {
            Ok(Some(EditorState { name: c.name.clone(), current: c.current, saved: c.saved, doc: apply(&c.change, base)? }))
        };
        let editor = match (&body.editor, &self.editor) {
            (None, e) => e.clone(),
            (Some(Editor::Closed), Some(_)) => None,
            (Some(Editor::Open(c)), None) => state(c, &editor_base(&main, c.current))?,
            (Some(Editor::Edited(c)), Some(e)) => state(c, &e.doc)?,
            _ => return Err(other("The record can't be used: the Block Editor is not as it was.")),
        };
        Ok(State { main, editor })
    }
}

/// A whole drawing being written in slices ([`Session::start_whole`]). It holds the drawing as it was
/// at the start, and nothing of the session: whatever is done between two slices, the text is the
/// same. Dropping it is giving up.
#[derive(Debug)]
pub struct WholeWriter {
    state: State,
    drawing: String,
    seq: u64,
    step: u64,
    digest: Option<Digest>,
    /// The drawing, until all of it is written; then only the Block Editor is left.
    main: Option<Writer>,
    started: bool,
    done: bool,
}

impl WholeWriter {
    fn new(state: State, drawing: &str, (seq, step): (u64, u64), digest: Option<Digest>) -> WholeWriter {
        let main = Some(Writer::new(state.main.clone()));
        WholeWriter { state, drawing: drawing.into(), seq, step, digest, main, started: false, done: false }
    }

    /// The next piece of the body, about `bytes` long; `None` after the last one. An object or a table
    /// of the drawing is never cut, so a piece can be longer.
    pub fn next(&mut self, bytes: usize) -> Result<Option<String>> {
        if self.done {
            return Ok(None);
        }
        let mut out = String::new();
        if !std::mem::replace(&mut self.started, true) {
            out.push_str("{\"change\":");
        }
        if let Some(w) = &mut self.main {
            if w.write(&mut out, bytes).map_err(|e| other(e.to_string()))? {
                self.main = None;
            }
            return Ok(Some(out));
        }
        if self.state.editor.is_some() {
            // From the same drawing without an editor.
            let main = State { main: self.state.main.clone(), editor: None };
            let editor = main.change_to(&self.state, &Hints::default())?.editor;
            out.push_str(",\"editor\":");
            out.push_str(&serde_json::to_string(&editor).map_err(|e| other(e.to_string()))?);
        }
        out.push('}');
        self.done = true;
        Ok(Some(out))
    }

    /// The whole drawing, with the pieces put together as its `body` (or an empty one, for a host
    /// that packed them on the way). An error before the last piece is written.
    pub fn finish(self, body: String) -> Result<Whole> {
        if !self.done {
            return Err(other("The drawing is not written to its end."));
        }
        // The digests of the objects were worked out while they were written.
        let digest = self.digest.unwrap_or_else(|| digest(&self.state, &mut Default::default()));
        Ok(Whole { format: FORMAT, drawing: self.drawing, seq: self.seq, step: self.step, digest, body })
    }

    fn run(mut self) -> Result<Whole> {
        let mut body = String::new();
        while let Some(piece) = self.next(SLICE)? {
            body.push_str(&piece);
        }
        self.finish(body)
    }
}

/// How the objects of a step moved from one drawing to the next.
#[derive(Debug)]
struct Went {
    from: Weak<Drawing>,
    to: Weak<Drawing>,
    ways: Ways,
}

/// The same way back.
fn back(w: &Ways) -> Ways {
    Ways { matrices: w.matrices.iter().filter_map(Mat3::inverse).collect(), shifts: w.shifts.iter().map(|d| -d).collect() }
}

/// The history of one open drawing.
#[derive(Debug)]
struct DocLog {
    name: String,
    /// The numbers of its last record.
    seq: u64,
    step: u64,
    /// The drawing after it, and its digest once somebody needed it.
    seen: State,
    digest: Option<Digest>,
    /// For the digests of the drawing and of the editor's.
    caches: (DigestCache, DigestCache),
    /// The last state that was noted; `seen` or later.
    noted: State,
    /// The UNDO group that is open, and the one the last record belongs to.
    group: Option<u64>,
    recorded_group: Option<u64>,
    /// The step a replay has put on the undo stack last.
    replayed: Option<u64>,
    /// The drawing after each record without a body, with its numbers, until it is asked for.
    owed: Vec<(u64, u64, State)>,
    went: VecDeque<Went>,
}

/// A command that ended: what the drawing was afterwards. Its record is made when the host asks.
#[derive(Debug)]
struct Noted {
    uid: u64,
    now: State,
    kind: Kind,
    command: String,
    label: String,
    group: Option<u64>,
    hints: Arc<Hints>,
}

fn digest(state: &State, caches: &mut (DigestCache, DigestCache)) -> Digest {
    let main = state.main.digest(&mut caches.0);
    match &state.editor {
        None => main,
        Some(e) => Digest(combine([main.0, bidcad_doc::digest::digest_of(&(&e.name, e.current, e.saved)), e.doc.digest(&mut caches.1).0])),
    }
}

impl DocLog {
    fn new(name: String, (seq, step): (u64, u64), seen: State) -> DocLog {
        let noted = seen.clone();
        DocLog {
            name,
            seq,
            step,
            seen,
            digest: None,
            caches: Default::default(),
            noted,
            group: None,
            recorded_group: None,
            replayed: None,
            owed: Vec::new(),
            went: VecDeque::new(),
        }
    }
    fn digest(&mut self) -> Digest {
        match self.digest {
            Some(d) => d,
            None => *self.digest.insert(digest(&self.seen, &mut self.caches)),
        }
    }
    /// How the objects moved between the last noted state and `now`, which was reached with what the
    /// step knew (`hints`), or by going back or forward over earlier steps.
    fn ways(&mut self, now: &State, kind: Kind, hints: &Arc<Hints>) -> Arc<Hints> {
        let (from, to) = (self.noted.shown(), now.shown());
        if kind == Kind::Step {
            if self.went.len() >= MAX_WENT {
                self.went.pop_front();
            }
            self.went.push_back(Went { from: Arc::downgrade(from), to: Arc::downgrade(to), ways: hints.ways.clone() });
            return hints.clone();
        }
        let undo = matches!(kind, Kind::Undo(_));
        let (mut at, end) = (Arc::as_ptr(from), Arc::as_ptr(to));
        let mut ways = Ways::default();
        for _ in 0..self.went.len() {
            if at == end {
                break;
            }
            let found = self.went.iter().rev().find(|w| at == if undo { w.to.as_ptr() } else { w.from.as_ptr() });
            let Some(w) = found else { break };
            let its = if undo { back(&w.ways) } else { w.ways.clone() };
            ways.matrices.extend(its.matrices);
            ways.shifts.extend(its.shifts);
            at = if undo { w.from.as_ptr() } else { w.to.as_ptr() };
        }
        ways.matrices.truncate(MAX_WAYS);
        ways.shifts.truncate(MAX_WAYS);
        Arc::new(Hints { ways, copies: Vec::new() })
    }
    /// The record of what is different after `n`, if anything is, with a body up to `limit`.
    fn record(&mut self, n: Noted, limit: usize) -> Option<Record> {
        let before = self.digest();
        let body = self.seen.change_to(&n.now, &n.hints);
        if body.as_ref().is_ok_and(Body::is_empty) {
            self.seen = n.now;
            return None;
        }
        // What can't be written still is a step: the whole drawing stands for it.
        let body = body.and_then(|b| b.write()).ok().filter(|b| b.len() <= limit).unwrap_or_default();
        self.seen = n.now;
        let after = digest(&self.seen, &mut self.caches);
        self.digest = Some(after);
        self.seq = self.seq.saturating_add(1);
        if n.group.is_none() || n.group != self.recorded_group {
            self.step = self.step.saturating_add(1);
        }
        self.recorded_group = n.group;
        if body.is_empty() {
            if self.owed.len() >= MAX_OWED {
                self.owed.remove(0);
            }
            self.owed.push((self.seq, self.step, self.seen.clone()));
        }
        let head = Head {
            format: FORMAT,
            drawing: self.name.clone(),
            seq: self.seq,
            step: self.step,
            kind: n.kind,
            command: n.command,
            label: n.label,
            before,
            after,
            snapshot: body.is_empty(),
        };
        Some(Record { head, body })
    }
}

/// The records of a session ([`Session::set_records`]).
#[derive(Debug, Default)]
pub(crate) struct Recorder {
    on: bool,
    /// The longest body, when it is not [`LARGE_RECORD`].
    limit: Option<usize>,
    docs: BTreeMap<u64, DocLog>,
    waiting: Vec<Noted>,
    ready: Vec<Record>,
    hints: Hints,
    groups: u64,
    /// Steps taken back and done again since the last record, and the last one's name.
    pub(crate) undone: u32,
    pub(crate) redone: u32,
    pub(crate) moved: Option<String>,
    /// Inside [`Session::one_step`].
    holding: bool,
}

impl Recorder {
    /// Objects go through `m` now. This and [`Recorder::hint_copy`] only make the record shorter.
    pub(crate) fn hint_way(&mut self, m: &Mat3) {
        let ways = &mut self.hints.ways.matrices;
        if self.on && ways.len() < MAX_WAYS && !ways.contains(m) {
            ways.push(*m);
            // Places of 3D objects move by numbers.
            if (m.a, m.b, m.c, m.d) == (1.0, 0.0, 0.0, 1.0) {
                self.hint_shift([m.e, m.f, 0.0]);
            }
        }
    }
    /// Objects are shifted by these numbers now.
    pub(crate) fn hint_shift(&mut self, by: [f64; 3]) {
        let shifts = &mut self.hints.ways.shifts;
        for d in by {
            if self.on && d != 0.0 && shifts.len() < MAX_WAYS && !shifts.contains(&d) {
                shifts.push(d);
            }
        }
    }
    /// `new` is made from `old`.
    pub(crate) fn hint_copy(&mut self, new: Handle, old: Handle) {
        if self.on {
            self.hints.copies.push((new, old));
        }
    }
    /// Make the records of all commands that ended.
    fn settle(&mut self) {
        for n in std::mem::take(&mut self.waiting) {
            if let Some(log) = self.docs.get_mut(&n.uid) {
                self.ready.extend(log.record(n, self.limit.unwrap_or(LARGE_RECORD)));
            }
        }
    }
}

/// The name of a drawing the host gave none.
fn default_name(uid: u64) -> String {
    format!("session:{uid}")
}

impl Session {
    /// Make records from now on, or stop (off by default: a host that never takes them has no use
    /// for them).
    pub fn set_records(&mut self, on: bool) {
        self.recorder = Recorder { on, ..Default::default() };
        self.follow_drawings();
    }

    /// The longest body of a record from now on, in bytes, instead of [`LARGE_RECORD`].
    pub fn set_record_limit(&mut self, bytes: usize) {
        self.recorder.settle();
        self.recorder.limit = Some(bytes);
    }

    /// Give the open drawing `uid` the name its records carry, and the numbers of its last record
    /// (0 and 0 for a new one). The drawing as it is now is where they start from.
    pub fn name_drawing(&mut self, uid: u64, name: &str, seq: u64, step: u64) -> Result<()> {
        if name.is_empty() || name.len() > 256 {
            return Err(other("The name of a drawing's history has 1 to 256 characters."));
        }
        self.recorder.settle();
        if self.recorder.docs.iter().any(|(u, l)| *u != uid && l.name == name) {
            return Err(other("Another open drawing has that history already."));
        }
        let st = self.docs.iter().find(|d| d.uid == uid).ok_or(EngineError::NoDocument)?;
        self.recorder.docs.insert(uid, DocLog::new(name.into(), (seq, step), State::of(st, None)));
        Ok(())
    }

    /// The records of all commands since the last call, oldest first. Records of the same step
    /// belong to one UNDO group; when the group goes on, so does its step.
    pub fn take_records(&mut self) -> Vec<Record> {
        self.recorder.settle();
        self.follow_drawings();
        std::mem::take(&mut self.recorder.ready)
    }

    /// Before a drawing is closed or the page is left: also note what was changed outside a command
    /// (the view of a layout's viewport). A command still waiting for input is left alone; the host
    /// ends or cancels it first.
    pub fn finish_records(&mut self) {
        self.record_named("view", "View");
    }

    /// The open drawing `uid` as of its last record, whole.
    pub fn whole_drawing(&mut self, uid: u64) -> Result<Whole> {
        self.start_whole(uid)?.run()
    }

    /// The same in slices ([`WholeWriter::next`]), between which the person can go on drawing.
    pub fn start_whole(&mut self, uid: u64) -> Result<WholeWriter> {
        self.recorder.settle();
        let log = self.recorder.docs.get_mut(&uid).ok_or(EngineError::NoDocument)?;
        Ok(WholeWriter::new(log.seen.clone(), &log.name, (log.seq, log.step), log.digest))
    }

    /// The whole drawing that stands for the record `seq` without a body, also when the person has
    /// gone on since. It can be asked for once; the last [`MAX_OWED`] such drawings are kept.
    pub fn whole_after(&mut self, uid: u64, seq: u64) -> Result<Whole> {
        self.start_whole_after(uid, seq)?.run()
    }

    /// [`Session::whole_after`] in slices.
    pub fn start_whole_after(&mut self, uid: u64, seq: u64) -> Result<WholeWriter> {
        self.recorder.settle();
        let log = self.recorder.docs.get_mut(&uid).ok_or(EngineError::NoDocument)?;
        let i = log.owed.iter().position(|(s, ..)| *s == seq);
        let Some((seq, step, state)) = i.map(|i| log.owed.remove(i)) else {
            return Err(other(format!("The drawing after record {seq} is not kept any more.")));
        };
        Ok(WholeWriter::new(state, &log.name, (seq, step), None))
    }

    /// Open a drawing that was kept whole, as a new tab. Its history goes on where it was taken.
    /// Refused when it is not the drawing its digest says, or holds what no file may hold.
    pub fn open_whole(&mut self, w: &Whole, title: &str) -> Result<usize> {
        self.follow_drawings();
        if self.recorder.docs.values().any(|l| l.name == w.drawing) {
            return Err(other("This drawing is open already."));
        }
        let state = State { main: Arc::new(nothing()), editor: None }.after(&Body::read(w.format, &w.body)?)?;
        let mut log = DocLog::new(w.drawing.clone(), (w.seq, w.step), state.clone());
        if log.digest() != w.digest {
            return Err(other("The kept drawing is damaged."));
        }
        let i = self.open_drawing((*state.main).clone(), title, None);
        let st = self.docs.get_mut(i).ok_or(EngineError::NoDocument)?;
        st.doc = state.main.clone();
        st.saved = state.main.clone();
        if let Some(e) = &state.editor {
            st.show_block_editor(&e.name, e.current, e.doc.clone(), e.saved);
        }
        self.recorder.docs.insert(st.uid, log);
        Ok(i)
    }

    /// Play the next record of an open drawing. It must follow the drawing's last one and give
    /// exactly the drawing that was written down; otherwise nothing changes. The steps can be undone
    /// afterwards as if they had been made here.
    pub fn replay_record(&mut self, r: &Record) -> Result<()> {
        let h = &r.head;
        if self.is_busy() {
            self.cancel();
        }
        self.recorder.settle();
        let found = self.recorder.docs.iter().find(|(_, l)| l.name == h.drawing).map(|(uid, _)| *uid);
        let Some(uid) = found else { return Err(other("The record belongs to a drawing that is not open.")) };
        let (Some(log), Some(st)) = (self.recorder.docs.get_mut(&uid), self.docs.iter_mut().find(|d| d.uid == uid)) else {
            return Err(EngineError::NoDocument);
        };
        let follows = log.seq.checked_add(1) == Some(h.seq) && (h.step == log.step && log.seq > 0 || log.step.checked_add(1) == Some(h.step));
        if !follows || log.digest() != h.before {
            return Err(other(format!("Record {} does not follow record {} of the drawing.", h.seq, log.seq)));
        }
        if !State::of(st, Some(&log.seen)).same_as(&log.seen) {
            return Err(other("The drawing was changed since its last record."));
        }
        if h.snapshot {
            return Err(other(format!("Record {} has no body: the whole drawing after it stands for it.", h.seq)));
        }
        let now = log.seen.after(&Body::read(h.format, &r.body)?)?;
        if digest(&now, &mut log.caches) != h.after {
            return Err(other(format!("The result of record {} is not the one that was written down.", h.seq)));
        }
        let goes_on = log.replayed == Some(h.step);
        let pushed = st.follow_record(&now, h, goes_on, &mut log.caches);
        // The undo stack may hold the same drawing already: what is shown counts.
        let shown = State::of(st, now.editor.is_some().then_some(&now));
        (log.seq, log.step, log.digest) = (h.seq, h.step, Some(h.after));
        log.replayed = (pushed || goes_on).then_some(h.step);
        log.noted = shown.clone();
        log.seen = shown;
        Ok(())
    }

    /// The drawing a record would give, whatever its digest says, without showing it. For tests of
    /// what somebody may write into one.
    #[doc(hidden)]
    pub fn try_record(&self, r: &Record) -> Result<Arc<Drawing>> {
        let log = self.recorder.docs.values().find(|l| l.name == r.head.drawing).ok_or(EngineError::NoDocument)?;
        Ok(log.seen.after(&Body::read(r.head.format, &r.body)?)?.main)
    }

    /// Do everything `f` does as one step (a call of an AI): one undo takes it back, and it gives
    /// one record for each drawing it changed. When it fails, everything it did in the open drawings
    /// is taken back at once, and drawings it opened are closed. An UNDO group of the person goes on
    /// around it. Refused while a command waits for input.
    pub fn one_step<T>(&mut self, command: &str, label: &str, f: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        if self.recorder.holding {
            return f(self);
        }
        if self.is_busy() {
            return Err(other("A command is waiting for input; finish or cancel it first."));
        }
        let (docs, active, settings) = (self.docs.clone(), self.active, self.settings.clone());
        self.recorder.holding = true;
        let result = f(self);
        if self.is_busy() {
            self.cancel();
        }
        self.recorder.holding = false;
        match &result {
            Err(_) => {
                let newest = self.docs.iter().map(|d| (d.uid, d.revision)).collect::<BTreeMap<_, _>>();
                self.docs = docs;
                for st in &mut self.docs {
                    st.revision = st.revision.max(newest.get(&st.uid).copied().unwrap_or(0)).saturating_add(1);
                }
                self.active = active;
                self.settings = settings;
                (self.recorder.undone, self.recorder.redone) = (0, 0);
            }
            Ok(_) => {
                for before in docs {
                    if let Some(st) = self.docs.iter_mut().find(|d| d.uid == before.uid) {
                        st.join_steps(before, label);
                    }
                }
                self.record_named(command, label);
            }
        }
        result
    }

    /// Something is under way that is not a step yet.
    fn is_busy(&self) -> bool {
        self.running.is_some() || self.suspended.is_some() || self.lisp_groups_undo()
    }

    /// Start the history of drawings that were opened, forget those that were closed.
    fn follow_drawings(&mut self) {
        let Session { docs, recorder, .. } = self;
        if !recorder.on {
            return;
        }
        if recorder.docs.keys().any(|uid| !docs.iter().any(|d| d.uid == *uid)) {
            recorder.settle();
            recorder.docs.retain(|uid, _| docs.iter().any(|d| d.uid == *uid));
        }
        for st in docs.iter() {
            recorder.docs.entry(st.uid).or_insert_with(|| DocLog::new(default_name(st.uid), (0, 0), State::of(st, None)));
        }
    }

    /// Command `id` ended: when nothing is under way any more, note what changed.
    pub(crate) fn record_step(&mut self, id: &str) {
        let label = find_command(id).map_or(id, |c| c.label);
        self.record_named(id, label);
    }

    fn record_named(&mut self, id: &str, label: &str) {
        if !self.recorder.on || self.rec_depth > 0 || self.recorder.holding || self.is_busy() {
            return;
        }
        self.follow_drawings();
        let Session { docs, recorder, .. } = self;
        let kind = match (std::mem::take(&mut recorder.undone), std::mem::take(&mut recorder.redone)) {
            (n, 0) if n > 0 && matches!(id, "u" | "undo") => Kind::Undo(n),
            (0, n) if n > 0 && matches!(id, "redo" | "mredo") => Kind::Redo(n),
            _ => Kind::Step,
        };
        let moved = recorder.moved.take();
        let label = moved.as_deref().filter(|_| kind != Kind::Step).unwrap_or(label);
        let hints = Arc::new(std::mem::take(&mut recorder.hints));
        for st in docs.iter() {
            let Some(log) = recorder.docs.get_mut(&st.uid) else { continue };
            let now = State::of(st, Some(&log.noted));
            if st.undo_ctl.group.is_none() {
                log.group = None;
            } else if log.group.is_none() {
                recorder.groups = recorder.groups.wrapping_add(1);
                log.group = Some(recorder.groups);
            }
            if now.same_as(&log.noted) {
                continue;
            }
            let hints = log.ways(&now, kind, &hints);
            log.noted = now.clone();
            recorder.waiting.push(Noted { uid: st.uid, now, kind, command: id.into(), label: label.into(), group: log.group, hints });
        }
        if recorder.waiting.len() > MAX_WAITING {
            recorder.settle();
        }
    }
}

impl DocState {
    /// Show `now`, the state after a record, and keep the undo stack as the step did. `goes_on`: the
    /// newest undo step is that of this record's step. Whether a step was put on the stack.
    fn follow_record(&mut self, now: &State, h: &Head, goes_on: bool, caches: &mut (DigestCache, DigestCache)) -> bool {
        let before = State::of(self, None);
        let editor = self.block_edit.is_some();
        // The step may have been an undo of steps that are on the stack: go there. If that is not
        // the drawing of the record, it is a step like any other.
        let (Kind::Undo(n) | Kind::Redo(n)) = h.kind else {
            self.show_state(now, &before, &h.label, goes_on);
            return true;
        };
        let back = matches!(h.kind, Kind::Undo(_));
        let steps = usize::try_from(n).unwrap_or(usize::MAX);
        let there = if back { self.undo.len() >= steps } else { self.redo.len() >= steps };
        if there && editor == now.editor.is_some() {
            for _ in 0..steps {
                self.go_step(back);
            }
            let known = now.editor.is_some().then_some(now);
            if digest(&State::of(self, known), caches) == h.after {
                return false;
            }
            for _ in 0..steps {
                self.go_step(!back);
            }
        }
        self.show_state(now, &before, &h.label, goes_on);
        true
    }

    /// Put `now` in place of what is shown, as one step that can be undone.
    fn show_state(&mut self, now: &State, before: &State, label: &str, goes_on: bool) {
        let step =
            |doc: &Arc<Drawing>, selection: &[bidcad_doc::Handle]| Snapshot { label: label.into(), doc: doc.clone(), selection: selection.to_vec() };
        if now.editor.is_none() && self.block_edit.is_some() {
            // Nothing in it is unsaved any more.
            let _ = self.close_block_editor(false);
        }
        if !Arc::ptr_eq(&now.main, &before.main) {
            let shown = match &mut self.block_edit {
                Some(be) => &mut *be.host,
                None => &mut *self,
            };
            if goes_on {
                shown.redo.clear();
            } else {
                shown.push_undo(step(&before.main, &shown.selection.clone()));
            }
            shown.doc = now.main.clone();
            shown.follow_layout(&before.main);
            shown.selection.clear();
            shown.revision = shown.revision.saturating_add(1);
        }
        if let Some(e) = &now.editor {
            let was_open = self.block_edit.is_some();
            let old = self.doc.clone();
            self.show_block_editor(&e.name, e.current, e.doc.clone(), e.saved);
            if was_open && !Arc::ptr_eq(&old, &e.doc) {
                self.push_undo(step(&old, &self.selection.clone()));
                self.selection.clear();
            }
        }
        self.revision = self.revision.saturating_add(1);
    }

    /// One step back (or forward) on the stack.
    pub(crate) fn go_step(&mut self, back: bool) -> Option<String> {
        let snap = if back { self.undo.pop() } else { self.redo.pop() }?;
        let cur = Snapshot { label: snap.label.clone(), doc: self.doc.clone(), selection: self.selection.clone() };
        self.doc = snap.doc;
        self.follow_layout(&cur.doc);
        self.selection = Vec::new();
        if back {
            self.redo.push(cur)
        } else {
            self.undo.push(cur)
        }
        self.revision = self.revision.saturating_add(1);
        Some(snap.label)
    }
}
