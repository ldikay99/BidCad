//! Requests, responses and the messages the worker posts.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::delta::{CycleCandidate, ErrorInfo, StateDelta};
use crate::dto::*;
use crate::input::*;
use crate::view3d::Camera3dInfo;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocNewParams {
    /// Millimetre-based drawing (default: inches).
    #[serde(default)]
    pub metric: bool,
}

/// Open a drawing from the message's `bytes` (transferred).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocOpenParams {
    /// File name; its extension gives the format (`.dxf`, `.dwg`, `.svg`).
    pub name: String,
    /// Tab title, when it is not the file name (a recovered drawing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// A drawing restored from the recovery journal: it opens with unsaved changes.
    #[serde(default)]
    pub restore: bool,
    /// The drawing's path in the virtual filesystem, when it has one (a recovered drawing that was
    /// opened from a mounted file gets its path back).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
}

/// Save the active drawing to bytes (the drawing counts as saved once the host has them).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocSaveParams {
    /// File name (`.dxf`; `.dwg` is converted by the server). Default: the title as `.dxf`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// DXF version (default: the drawing's own).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub version: Option<DxfVersion>,
    /// Binary DXF.
    #[serde(default)]
    pub binary: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct DocIndexParams {
    pub index: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct DocCloseParams {
    /// Default: the active document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub index: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct CmdExecuteParams {
    pub id: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct CmdStartParams {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct TextParams {
    pub text: String,
}

/// The contents of the in-place MTEXT editor, as MTEXT contents (`\\P` between paragraphs).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct MTextContentsParams {
    pub contents: String,
}

/// Ends the in-place MTEXT edit: `contents` (default: the last `mtext.update`) become the text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct MTextCommitParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub contents: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct CmdInputParams {
    pub input: Input,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ViewSetParams {
    pub center: Point,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ViewZoomParams {
    /// Greater than 1 zooms in.
    pub factor: f64,
    /// The point that stays put (drawing units); default: the view centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub about: Option<Point>,
    /// The half to act on beside the 3D view; default: the one in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub half: Option<crate::Half3d>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ViewPanParams {
    /// CSS pixels the drawing moves (right and down are positive, as on screen).
    pub dx: f64,
    pub dy: f64,
    /// The half to act on beside the 3D view; default: the one in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub half: Option<crate::Half3d>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct HandlesParams {
    pub handles: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct QueryEntitiesParams {
    /// The objects to describe (default: the selection).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub handles: Option<Vec<String>>,
    /// Most objects described in detail (default 100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct SettingsSetParams {
    /// Settings to change, by the engine's names (keys of `SettingsInfo.all`).
    #[serde(default)]
    pub values: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    /// Boxed: the theme is large and rarely sent.
    pub theme: Option<Box<CanvasTheme>>,
}

/// A lasso drawn on the canvas (press, rest, then drag on empty space).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct LassoParams {
    /// The path in CSS pixels of the canvas. Empty: the lasso just began (the selection window
    /// the press opened is dropped; an error when the press opened none).
    pub points: Vec<Point>,
    /// Take what the lasso touches (drawn counter-clockwise), not only what it encloses.
    #[serde(default)]
    pub crossing: bool,
    /// Shift held: remove from the selection (PICKADD on) or add to it (PICKADD off).
    #[serde(default)]
    pub shift: bool,
}

/// Choose an object from a selection-cycling list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct PickCycledParams {
    pub handle: String,
    #[serde(default)]
    pub shift: bool,
}

/// Make an object's grip hot (a grip menu's choice), optionally answering the hot-grip prompt
/// with one of its options at once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct GripStartParams {
    pub handle: String,
    pub index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keyword: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ReplayParams {
    pub record: Committed,
}

/// A request to the engine worker: `{ method, params }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "method", content = "params")]
pub enum Request {
    /// Protocol handshake.
    #[serde(rename = "engine.hello")]
    EngineHello,
    #[serde(rename = "doc.new")]
    DocNew(DocNewParams),
    #[serde(rename = "doc.open")]
    DocOpen(DocOpenParams),
    #[serde(rename = "doc.save")]
    DocSave(DocSaveParams),
    /// Every open document as DXF without saving them (recovery journal).
    #[serde(rename = "doc.snapshot")]
    DocSnapshot,
    #[serde(rename = "doc.activate")]
    DocActivate(DocIndexParams),
    #[serde(rename = "doc.close")]
    DocClose(DocCloseParams),
    /// A command's JSON form (never prompts).
    #[serde(rename = "cmd.execute")]
    CmdExecute(CmdExecuteParams),
    /// Start a command by name or alias, as typed.
    #[serde(rename = "cmd.start")]
    CmdStart(CmdStartParams),
    /// One command line, as typed and Enter pressed.
    #[serde(rename = "cmd.line")]
    CmdLine(TextParams),
    #[serde(rename = "cmd.script")]
    CmdScript(TextParams),
    #[serde(rename = "cmd.input")]
    CmdInput(CmdInputParams),
    /// Esc.
    #[serde(rename = "cmd.cancel")]
    CmdCancel,
    /// The in-place MTEXT editor's text changed (kept as the draft the delta reports).
    #[serde(rename = "mtext.update")]
    MTextUpdate(MTextContentsParams),
    /// The in-place MTEXT editor is done: the text is created (one undo step with the command).
    #[serde(rename = "mtext.commit")]
    MTextCommit(MTextCommitParams),
    /// The in-place MTEXT editor was dismissed: the command ends without creating the text.
    #[serde(rename = "mtext.cancel")]
    MTextCancel,
    #[serde(rename = "input.pointer")]
    InputPointer(PointerEvent),
    #[serde(rename = "input.wheel")]
    InputWheel(WheelEvent),
    #[serde(rename = "input.key")]
    InputKey(KeyEvent),
    #[serde(rename = "input.resize")]
    InputResize(ResizeEvent),
    #[serde(rename = "view.get")]
    ViewGet,
    #[serde(rename = "view.set")]
    ViewSet(ViewSetParams),
    #[serde(rename = "view.zoomExtents")]
    ViewZoomExtents,
    #[serde(rename = "view.zoom")]
    ViewZoom(ViewZoomParams),
    #[serde(rename = "view.pan")]
    ViewPan(ViewPanParams),
    #[serde(rename = "selection.get")]
    SelectionGet,
    #[serde(rename = "selection.set")]
    SelectionSet(HandlesParams),
    #[serde(rename = "selection.lasso")]
    SelectionLasso(LassoParams),
    /// The objects under the cursor a click would choose between (Shift+Space).
    #[serde(rename = "selection.cycle")]
    SelectionCycle,
    #[serde(rename = "selection.pickCycled")]
    SelectionPickCycled(PickCycledParams),
    #[serde(rename = "grip.start")]
    GripStart(GripStartParams),
    #[serde(rename = "query.entities")]
    QueryEntities(QueryEntitiesParams),
    #[serde(rename = "query.tables")]
    QueryTables,
    #[serde(rename = "registry.commands")]
    RegistryCommands,
    #[serde(rename = "settings.get")]
    SettingsGet,
    #[serde(rename = "settings.set")]
    SettingsSet(SettingsSetParams),
    /// Apply a committed record (journal recovery).
    #[serde(rename = "journal.replay")]
    JournalReplay(ReplayParams),
    /// Test builds only: trap the worker (crash containment tests).
    #[serde(rename = "debug.crash")]
    DebugCrash,
    /// Test builds only: never answer (watchdog tests).
    #[serde(rename = "debug.hang")]
    DebugHang,
}

/// Every method with the kind of [`ResultValue`] it answers with.
pub const METHODS: &[(&str, &str)] = &[
    ("engine.hello", "hello"),
    ("doc.new", "none"),
    ("doc.open", "opened"),
    ("doc.save", "saved"),
    ("doc.snapshot", "snapshot"),
    ("doc.activate", "none"),
    ("doc.close", "none"),
    ("cmd.execute", "json"),
    ("cmd.start", "none"),
    ("cmd.line", "none"),
    ("cmd.script", "none"),
    ("cmd.input", "none"),
    ("cmd.cancel", "none"),
    ("mtext.update", "none"),
    ("mtext.commit", "none"),
    ("mtext.cancel", "none"),
    ("input.pointer", "none"),
    ("input.wheel", "none"),
    ("input.key", "none"),
    ("input.resize", "none"),
    ("view.get", "view"),
    ("view.set", "view"),
    ("view.zoomExtents", "view"),
    ("view.zoom", "view"),
    ("view.pan", "view"),
    ("selection.get", "handles"),
    ("selection.set", "none"),
    ("selection.lasso", "none"),
    ("selection.cycle", "candidates"),
    ("selection.pickCycled", "none"),
    ("grip.start", "none"),
    ("query.entities", "entities"),
    ("query.tables", "tables"),
    ("registry.commands", "commands"),
    ("settings.get", "settings"),
    ("settings.set", "settings"),
    ("journal.replay", "none"),
    ("debug.crash", "none"),
    ("debug.hang", "none"),
];

impl Request {
    /// The method name on the wire.
    pub fn method(&self) -> &'static str {
        match self {
            Request::EngineHello => "engine.hello",
            Request::DocNew(_) => "doc.new",
            Request::DocOpen(_) => "doc.open",
            Request::DocSave(_) => "doc.save",
            Request::DocSnapshot => "doc.snapshot",
            Request::DocActivate(_) => "doc.activate",
            Request::DocClose(_) => "doc.close",
            Request::CmdExecute(_) => "cmd.execute",
            Request::CmdStart(_) => "cmd.start",
            Request::CmdLine(_) => "cmd.line",
            Request::CmdScript(_) => "cmd.script",
            Request::CmdInput(_) => "cmd.input",
            Request::CmdCancel => "cmd.cancel",
            Request::MTextUpdate(_) => "mtext.update",
            Request::MTextCommit(_) => "mtext.commit",
            Request::MTextCancel => "mtext.cancel",
            Request::InputPointer(_) => "input.pointer",
            Request::InputWheel(_) => "input.wheel",
            Request::InputKey(_) => "input.key",
            Request::InputResize(_) => "input.resize",
            Request::ViewGet => "view.get",
            Request::ViewSet(_) => "view.set",
            Request::ViewZoomExtents => "view.zoomExtents",
            Request::ViewZoom(_) => "view.zoom",
            Request::ViewPan(_) => "view.pan",
            Request::SelectionGet => "selection.get",
            Request::SelectionSet(_) => "selection.set",
            Request::SelectionLasso(_) => "selection.lasso",
            Request::SelectionCycle => "selection.cycle",
            Request::SelectionPickCycled(_) => "selection.pickCycled",
            Request::GripStart(_) => "grip.start",
            Request::QueryEntities(_) => "query.entities",
            Request::QueryTables => "query.tables",
            Request::RegistryCommands => "registry.commands",
            Request::SettingsGet => "settings.get",
            Request::SettingsSet(_) => "settings.set",
            Request::JournalReplay(_) => "journal.replay",
            Request::DebugCrash => "debug.crash",
            Request::DebugHang => "debug.hang",
        }
    }
    /// The [`ResultValue`] kind this request answers with.
    pub fn result_kind(&self) -> &'static str {
        let m = self.method();
        METHODS.iter().find(|(name, _)| *name == m).map_or("none", |(_, k)| *k)
    }
}

/// A request with its id, as posted to the worker. File bytes travel next to it (`bytes`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Envelope {
    pub id: u32,
    #[serde(flatten)]
    pub request: Request,
}

/// What a request answers with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum ResultValue {
    None,
    Hello(Hello),
    Json(Value),
    Opened(Opened),
    Saved(Saved),
    Snapshot(Snapshot),
    View(View),
    Handles(Vec<String>),
    Entities(EntitiesSummary),
    Tables(TablesSummary),
    Commands(Vec<CommandInfo>),
    Settings(SettingsInfo),
    Candidates(Vec<CycleCandidate>),
}

impl ResultValue {
    pub fn kind(&self) -> &'static str {
        match self {
            ResultValue::None => "none",
            ResultValue::Hello(_) => "hello",
            ResultValue::Json(_) => "json",
            ResultValue::Opened(_) => "opened",
            ResultValue::Saved(_) => "saved",
            ResultValue::Snapshot(_) => "snapshot",
            ResultValue::View(_) => "view",
            ResultValue::Handles(_) => "handles",
            ResultValue::Entities(_) => "entities",
            ResultValue::Tables(_) => "tables",
            ResultValue::Commands(_) => "commands",
            ResultValue::Settings(_) => "settings",
            ResultValue::Candidates(_) => "candidates",
        }
    }
}

/// The answer to one request: `ok` or `err`, and always the delta.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Response {
    pub id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ok: Option<ResultValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub err: Option<ErrorInfo>,
    pub delta: StateDelta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

/// Work people wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum LoadingStage {
    /// A file is read and understood.
    Reading,
    /// Its drawing is put together.
    Building,
    /// The first picture of the plan is made.
    Drawing,
    /// The objects of the 3D view are made; what is there already can be used.
    Scene,
    /// The house stands, plants follow.
    Plants,
    /// Everything is there; textures follow.
    Details,
    /// A plan becomes a 3D model.
    FromPlan,
    /// A 3D file is put into the drawing.
    Importing,
    /// The best places of a camera are looked for: a shot or a film.
    Filming,
    /// The 3D model is written to a file.
    Exporting,
    /// The drawing is written to a file.
    Saving,
    /// Anything else that takes long.
    Working,
}

/// How far the work people wait for is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Loading {
    pub stage: LoadingStage,
    pub done: u32,
    /// 0: nobody knows how much there is.
    pub total: u32,
    /// The number that stops this work when it is written into the memory both threads see (`stop` of the engine's
    /// client does it). Absent: it goes on to its end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stop: Option<u32>,
}

/// Everything the worker posts to the main thread.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum WorkerMessage {
    /// The wasm module is loaded and the engine initialised.
    #[serde(rename_all = "camelCase")]
    Ready {
        protocol_version: u32,
        engine_version: String,
        test_hooks: bool,
    },
    Response(Box<Response>),
    /// State changed outside a request (timers, LISP).
    Delta {
        delta: Box<StateDelta>,
    },
    /// The engine produced a file (SAVE, PLOT): its bytes are the message's `bytes`.
    Deliver {
        name: String,
        mime: String,
    },
    /// The engine panicked; the worker is about to trap.
    Crash {
        message: String,
    },
    /// Renderer statistics, at most a few times a second while frames are drawn.
    Frame(FrameStats),
    /// The 3D view's camera moved: at most once per frame.
    Camera3d(Camera3dInfo),
    /// Something that may take long starts, gets on or is over (`null`). The first message is posted
    /// before the work, which keeps the worker from answering; then a few a second at most.
    Loading {
        loading: Option<Loading>,
    },
    /// The worker is in the middle of a picture or of long work and has not stopped: at most one a second.
    Working,
    /// The renderer's GPU connection changed (connected, lost, failed).
    Gpu(GpuStatus),
    Log {
        level: LogLevel,
        message: String,
    },
}
