//! The history of a drawing: its records and whole drawings, as they are kept outside the engine
//! ([`bidcad_engine::record`], `docs/architecture/drawing-records.md`).
//!
//! Whoever keeps or checks records reads the head alone. The body is text for the engine: it is
//! passed on as it is, never parsed and written again (JavaScript loses numbers of it).

use bidcad_engine::record as engine;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::map::to_u32;

/// What a record's step was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "is", content = "steps", rename_all = "camelCase")]
pub enum StepKind {
    Step,
    /// So many steps were taken back.
    Undo(u32),
    /// So many were done again.
    Redo(u32),
}

/// What can be known of a record without the engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordHead {
    /// The format of the body and the digests; 1 today.
    pub format: u32,
    /// The drawing's name, as the host gave it.
    pub drawing: String,
    /// The number of the record: one more than that of the record before.
    pub seq: u32,
    /// The number of the step: that of the record before (an UNDO group), or one more.
    pub step: u32,
    pub kind: StepKind,
    /// The command's id, and its name for people.
    pub command: String,
    pub label: String,
    /// The digests of the drawing, 16 hexadecimal digits; `before` is the `after` of the record before.
    pub before: String,
    pub after: String,
    /// It has no body: the whole drawing after it stands for it.
    pub snapshot: bool,
}

/// One record of a drawing's history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct DrawingRecord {
    pub head: RecordHead,
    pub body: String,
}

/// A whole drawing after a record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct WholeDrawing {
    pub format: u32,
    pub drawing: String,
    /// The record after which it was taken, and its step; 0 before the first.
    pub seq: u32,
    pub step: u32,
    pub digest: String,
    pub body: String,
}

fn digest(s: String) -> Result<bidcad_engine::doc::Digest, String> {
    s.parse()
}

impl From<engine::Record> for DrawingRecord {
    fn from(r: engine::Record) -> Self {
        let h = r.head;
        let kind = match h.kind {
            engine::Kind::Step => StepKind::Step,
            engine::Kind::Undo(n) => StepKind::Undo(n),
            engine::Kind::Redo(n) => StepKind::Redo(n),
        };
        let head = RecordHead {
            format: h.format,
            drawing: h.drawing,
            seq: to_u32(h.seq),
            step: to_u32(h.step),
            kind,
            command: h.command,
            label: h.label,
            before: h.before.to_string(),
            after: h.after.to_string(),
            snapshot: h.snapshot,
        };
        DrawingRecord { head, body: r.body }
    }
}

impl TryFrom<DrawingRecord> for engine::Record {
    type Error = String;
    fn try_from(r: DrawingRecord) -> Result<Self, String> {
        let h = r.head;
        let kind = match h.kind {
            StepKind::Step => engine::Kind::Step,
            StepKind::Undo(n) => engine::Kind::Undo(n),
            StepKind::Redo(n) => engine::Kind::Redo(n),
        };
        let head = engine::Head {
            format: h.format,
            drawing: h.drawing,
            seq: h.seq.into(),
            step: h.step.into(),
            kind,
            command: h.command,
            label: h.label,
            before: digest(h.before)?,
            after: digest(h.after)?,
            snapshot: h.snapshot,
        };
        Ok(engine::Record { head, body: r.body })
    }
}

impl From<engine::Whole> for WholeDrawing {
    fn from(w: engine::Whole) -> Self {
        WholeDrawing { format: w.format, drawing: w.drawing, seq: to_u32(w.seq), step: to_u32(w.step), digest: w.digest.to_string(), body: w.body }
    }
}

impl TryFrom<WholeDrawing> for engine::Whole {
    type Error = String;
    fn try_from(w: WholeDrawing) -> Result<Self, String> {
        Ok(engine::Whole { format: w.format, drawing: w.drawing, seq: w.seq.into(), step: w.step.into(), digest: digest(w.digest)?, body: w.body })
    }
}
