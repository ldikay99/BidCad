//! Protocol requests against one engine session, and the state delta after each.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_engine::cmd::file::{self, SaveAs};
use bidcad_engine::doc::{Drawing, Handle};
use bidcad_engine::geom::{Vec2, work};
use bidcad_engine::snap::tracking::{CursorQuery, CursorSnap};
use bidcad_engine::{self as engine, ChangeTracker, Session};
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, Request, ResultValue, StateDelta, limits, map};
use serde_json::Value;

use crate::hooks::{self, Delivery};
use crate::render::{NoopRenderer, Overlay, Renderer};
use crate::split::Halves;
use crate::view3d::Host3d;

/// Pixels the pointer may move between press and release and still count as a click.
pub(crate) const CLICK_SLOP: f64 = 4.0;
/// Most CSS pixels on either side of the canvas.
const MAX_CANVAS_PX: f64 = 100_000.0;
/// Tracking tolerance in pixels (how close the cursor slides onto a tracking path).
const TRACK_TOL_PX: f64 = 6.0;
/// So many new objects may take long to draw.
const MANY: usize = 100;
/// Two middle-button presses this close in time (ms) make a double click.
pub(crate) const DOUBLE_CLICK_MS: f64 = 400.0;

pub(crate) type Fallible<T> = Result<T, ErrorInfo>;

/// The answer to one request: the protocol response and, for `doc.save`/`doc.snapshot`, the
/// file bytes to transfer with it.
#[derive(Debug)]
pub struct Outcome {
    pub response: p::Response,
    pub bytes: Option<Vec<u8>>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Press {
    x: f64,
    y: f64,
}

/// One engine session behind the worker protocol.
pub struct Facade<R: Renderer = NoopRenderer> {
    pub session: Session,
    pub renderer: R,
    tracker: ChangeTracker,
    revision: u32,
    /// Canvas size in CSS pixels and the device pixel ratio.
    pub(crate) dpr: f64,
    /// Where the primary button went down (a press-and-drag selection window).
    pub(crate) press: Option<Press>,
    /// Middle-button pan in progress: the last pointer position.
    pub(crate) pan: Option<(f64, f64)>,
    /// The last middle-button press (time, x, y): a second one soon after zooms to extents.
    middle_click: Option<(f64, f64, f64)>,
    /// The cursor to report in this request's delta.
    pub(crate) cursor: Option<p::Cursor>,
    /// Errors to report in the next delta.
    errors: Vec<ErrorInfo>,
    theme: Option<p::CanvasTheme>,
    /// The view the renderer last drew (document uid, view).
    drawn_view: Option<(u64, engine::View)>,
    /// The plan last drawn (document uid, objects in it).
    drawn_plan: Option<(u64, usize)>,
    /// The view (with the canvas size) the last delta reported.
    sent_view: Option<p::View>,
    /// Where the primary button went down on a grip (it turned hot): releasing after a drag
    /// places it there.
    pub(crate) grip_press: Option<Press>,
    /// A click on overlapping objects to report (selection cycling).
    cycling: Option<p::CyclingList>,
    /// The in-place MTEXT edit the last delta reported.
    sent_mtext: Option<p::MTextEdit>,
    pub(crate) view3d: Host3d,
    /// The canvas and how the plan and the 3D view share it.
    pub(crate) halves: Halves,
}

impl Default for Facade<NoopRenderer> {
    fn default() -> Self {
        Facade::new(NoopRenderer::default())
    }
}

fn err(code: ErrorCode, msg: impl Into<String>) -> ErrorInfo {
    ErrorInfo::new(code, msg)
}

fn bad(msg: impl Into<String>) -> ErrorInfo {
    err(ErrorCode::BadParams, msg)
}

fn engine_err(e: engine::EngineError) -> ErrorInfo {
    map::error(&e)
}

fn text_ok(t: &str, max: usize, what: &str) -> Fallible<()> {
    if t.len() > max { Err(err(ErrorCode::TooLarge, format!("{what} too long: {} bytes (at most {max})", t.len()))) } else { Ok(()) }
}

pub(crate) fn finite(v: f64, what: &str) -> Fallible<f64> {
    if v.is_finite() { Ok(v) } else { Err(err(ErrorCode::Protocol, format!("`{what}` must be a finite number"))) }
}

/// The file name a drawing is written under: its title when that names a drawing file, else the
/// title with `.dxf`.
fn dxf_name(title: &str) -> String {
    let lower = title.to_ascii_lowercase();
    if lower.ends_with(".dxf") {
        title.to_string()
    } else {
        let stem =
            title.rsplit_once('.').filter(|(_, ext)| matches!(ext.to_ascii_lowercase().as_str(), "dwg" | "dwt" | "svg")).map_or(title, |(s, _)| s);
        format!("{stem}.dxf")
    }
}

/// The fields of an object, a dimension's measurement as it is now and not as the file said it once.
fn fields(d: &bidcad_engine::doc::Drawing, k: &bidcad_engine::doc::EntityKind) -> Value {
    let mut v = serde_json::to_value(k).unwrap_or(Value::Null);
    if let (bidcad_engine::doc::EntityKind::Dimension(dm), Some(o)) = (k, v.as_object_mut()) {
        o.insert("measurement".into(), bidcad_engine::render::measured_in(d, dm).into());
    }
    v
}

fn mime(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".dwg") { "image/vnd.dwg" } else { "image/vnd.dxf" }
}

impl<R: Renderer> Facade<R> {
    /// A session with one empty drawing. Installs the host hooks first.
    pub fn new(renderer: R) -> Self {
        hooks::install();
        let mut session = Session::new();
        session.set_recording(true);
        Facade {
            session,
            renderer,
            tracker: ChangeTracker::new(),
            revision: 0,
            dpr: 1.0,
            press: None,
            pan: None,
            middle_click: None,
            cursor: None,
            errors: Vec::new(),
            theme: None,
            drawn_view: None,
            drawn_plan: None,
            sent_view: None,
            grip_press: None,
            cycling: None,
            sent_mtext: None,
            view3d: Host3d::default(),
            halves: Halves::default(),
        }
    }

    pub fn hello() -> p::Hello {
        p::Hello { protocol_version: p::PROTOCOL_VERSION, engine_version: crate::ENGINE_VERSION.into(), test_hooks: crate::TEST_HOOKS }
    }

    /// Answer one request. `bytes` are the file bytes sent with it (`doc.open`).
    pub fn handle(&mut self, id: u32, request: Request, bytes: Option<&[u8]>) -> Outcome {
        let mut out_bytes = None;
        let long = crate::loading::stage_of(&request, self.session.running.as_ref().map(|r| r.id.as_str()));
        if let Some(stage) = long {
            self.view3d.loading.say(stage, 0, 0);
        }
        let result = work::watched(self.view3d.loading.watch(long), || self.dispatch(request, bytes, &mut out_bytes));
        if long.is_some() || self.view3d.loading.stage() == Some(p::LoadingStage::Working) {
            self.answered();
        }
        let delta = self.delta();
        let (ok, err) = match result {
            Ok(v) => (Some(v), None),
            Err(e) => {
                out_bytes = None;
                (None, Some(e))
            }
        };
        Outcome { response: p::Response { id, ok, err, delta }, bytes: out_bytes }
    }

    /// Long work ended with its answer. After opening a file the picture is still to come.
    pub(crate) fn answered(&mut self) {
        let draws = self.renderer.ready() || self.renderer.wants_poll();
        if self.view3d.loading.stage() == Some(p::LoadingStage::Building) && draws {
            self.view3d.loading.say(p::LoadingStage::Drawing, 0, 0);
        } else if !self.view3d.loading.in_frames() {
            self.view3d.loading.done();
        }
    }

    /// A delta of what changed since the last one (unsolicited events: timers, LISP).
    pub fn delta(&mut self) -> StateDelta {
        self.arrange();
        let c = self.tracker.collect(&mut self.session);
        let observable = c.drawing
            || c.prompt.is_some()
            || c.selection.is_some()
            || c.docs.is_some()
            || c.active.is_some()
            || c.running.is_some()
            || c.settings
            || !c.log.is_empty();
        if observable {
            self.revision = self.revision.saturating_add(1);
        }
        if let Some(running) = &c.running {
            self.view3d.input.command_changed(running.as_deref());
        }
        let view = self.session.state().ok().map(|st| (st.uid, st.view()));
        let view_changed = view.is_some_and(|v| self.drawn_view.is_none_or(|d| d.0 != v.0 || d.1 != v.1));
        // Selection (highlight, grips), prompt (grips, pick box) and settings (grid, lineweights)
        // are drawn too.
        if observable || view_changed {
            self.renderer.scene_changed(&self.session);
            self.drawn_view = view;
        }
        let mut log = c.log;
        if c.log_lost > 0 {
            log.insert(0, format!("({} earlier lines not shown)", c.log_lost));
        }
        // The view as the UI maps drawing points to the canvas: only when it changed.
        let now_view = self.view().ok();
        let view_out = if now_view != self.sent_view {
            self.sent_view.clone_from(&now_view);
            now_view
        } else {
            None
        };
        StateDelta {
            revision: self.revision,
            prompt: c.prompt.map(|(active, text)| p::PromptState { text, active: active.map(p::Prompt::from) }),
            log_append: log,
            selection: c.selection.map(|hs| hs.into_iter().map(map::hex).collect()),
            active_doc: c.active.map(|a| a.map(map::to_u32)),
            docs: c.docs.map(|d| d.into_iter().map(p::DocSummary::from).collect()),
            tables_changed: c.tables.any().then(|| c.tables.into()),
            settings_changed: c.settings,
            cursor: self.told_cursor(),
            running: c.running,
            errors: std::mem::take(&mut self.errors),
            committed: c.committed.into_iter().map(p::Committed::from).collect(),
            view: view_out,
            cycling: self.cycling.take(),
            mtext_edit: self.mtext_changed(),
            view3d: self.take_info(),
        }
    }

    /// The cursor of this answer, with the place of the small picture of a camera; also when only that changed.
    fn told_cursor(&mut self) -> Option<p::Cursor> {
        let picture = if self.in3d() || self.halves.layout.is_some() {
            self.view3d.view.peek().map(|p| p.1).filter(|_| self.renderer.textures())
        } else {
            None
        };
        let ended = picture.is_none() && self.view3d.pictured;
        let mut cursor = self.cursor.take().or_else(|| ended.then(|| self.cursor3d(None, self.session.cursor)))?;
        self.view3d.pictured = picture.is_some();
        cursor.picture = picture;
        Some(cursor)
    }

    /// The in-place MTEXT edit when it differs from what the last delta reported.
    fn mtext_changed(&mut self) -> Option<Option<p::MTextEdit>> {
        let now = self.session.mtext_edit().map(|m| map::mtext_edit(&m));
        if now == self.sent_mtext {
            return None;
        }
        self.sent_mtext.clone_from(&now);
        Some(now)
    }

    /// The 3D view's state when it changed since the last call.
    fn take_info(&mut self) -> Option<p::View3dInfo> {
        let (shows, split) = (self.shows3d(), self.split_info());
        self.view3d.take_info(&self.session, &self.renderer, shows, split)
    }

    /// Files the engine delivered (SAVE, PLOT) since the last call.
    pub fn take_deliveries(&mut self) -> Vec<Delivery> {
        hooks::take_deliveries()
    }

    /// One animation frame: pump a running LISP routine. Returns a delta when anything
    /// changed; `busy` tells the worker whether to keep ticking.
    pub fn tick(&mut self) -> (Option<StateDelta>, bool) {
        if !self.session.lisp_busy() {
            return (None, false);
        }
        work::watched(self.view3d.loading.watch(None), || self.session.lisp_tick());
        if self.view3d.loading.stage() == Some(p::LoadingStage::Working) {
            self.view3d.loading.done();
        }
        let d = self.delta();
        let changed = d.prompt.is_some() || !d.log_append.is_empty() || d.docs.is_some() || !d.committed.is_empty() || d.selection.is_some();
        (changed.then_some(d), self.session.lisp_busy())
    }

    /// Whether the worker should pump [`Self::tick`] every frame.
    pub fn busy(&self) -> bool {
        self.session.lisp_busy()
    }

    /// One animation frame of the renderer (`now`: the frame's time in ms). Returns whether it
    /// wants another one.
    pub fn frame(&mut self, now: f64) -> bool {
        self.arrange();
        let (both, in3d) = (self.halves.layout.is_some(), self.shows3d());
        if !in3d {
            self.view3d.leave();
        }
        if both || !in3d {
            self.say_drawing();
            let again = self.renderer.frame(&self.session, now);
            // Without a GPU yet there is no picture: the next frames bring it.
            let drawn = self.renderer.ready() || !self.renderer.wants_poll();
            // The 3D view says itself when it is ready.
            if drawn && !(both && self.view3d.loading.in_frames()) {
                self.view3d.loading.done();
            }
            if !both {
                return again;
            }
        }
        self.view3d.frame(&mut self.session, &mut self.renderer, now, both);
        self.point_again();
        if both {
            self.renderer.compose();
        }
        self.wants_frame()
    }

    /// The picture of another drawing, or of many new objects (a model made from the plan), may take
    /// a while: say so before it.
    fn say_drawing(&mut self) {
        let Ok(st) = self.session.state() else { return };
        let (uid, n) = (st.uid, st.doc.model.len());
        let long = self.drawn_plan.is_none_or(|(u, was)| u != uid || was.abs_diff(n) >= MANY) && n >= MANY;
        if long && self.renderer.ready() && !self.view3d.loading.in_frames() {
            self.view3d.loading.say(p::LoadingStage::Drawing, 0, 0);
        }
        self.drawn_plan = Some((uid, n));
    }

    /// Whether the next animation frame should call [`Self::frame`].
    pub fn wants_frame(&self) -> bool {
        let in3d = self.shows3d();
        (in3d && self.view3d.wants_frame(&self.session, &self.renderer, (in3d, self.split_info())))
            || ((!in3d || self.halves.layout.is_some()) && self.renderer.wants_frame())
    }

    /// Show a picture of the 3D view made elsewhere ([`crate::view3d::Host3d::show_picture`]).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn show_picture(&mut self, picture: bidcad_render_gpu::view3d::Picture3d, turn: u32) -> bool {
        self.view3d.show_picture(&self.session, picture, turn)
    }

    /// What a frame changed that the main thread should hear of: the camera, when it moved, and
    /// a delta when the state of the 3D view changed (the scene was made) or something else came
    /// under a pointer at rest.
    pub fn after_frame(&mut self) -> (Option<p::Camera3dInfo>, Option<StateDelta>) {
        if !self.shows3d() {
            return (None, None);
        }
        let camera = self.view3d.take_camera();
        let info = self.take_info();
        let delta = (info.is_some() || self.cursor.is_some()).then(|| StateDelta { view3d: info, ..self.delta() });
        (camera, delta)
    }

    fn dispatch(&mut self, request: Request, bytes: Option<&[u8]>, out: &mut Option<Vec<u8>>) -> Fallible<ResultValue> {
        let in3d = self.in3d();
        let s = &mut self.session;
        let none = Ok(ResultValue::None);
        match request {
            Request::EngineHello => Ok(ResultValue::Hello(Self::hello())),
            Request::DocNew(prm) => {
                s.execute("new", &serde_json::json!({ "metric": prm.metric })).map_err(engine_err)?;
                none
            }
            Request::DocOpen(prm) => self.open(prm, bytes).map(ResultValue::Opened),
            Request::DocSave(prm) => {
                let (saved, data) = self.save(prm)?;
                *out = Some(data);
                Ok(ResultValue::Saved(saved))
            }
            Request::DocSnapshot => {
                let (snap, data) = self.snapshot()?;
                *out = Some(data);
                Ok(ResultValue::Snapshot(snap))
            }
            Request::DocActivate(prm) => {
                s.execute("document.switch", &serde_json::json!({ "index": prm.index })).map_err(engine_err)?;
                none
            }
            Request::DocClose(prm) => {
                let params = match prm.index {
                    Some(i) => serde_json::json!({ "index": i }),
                    None => serde_json::json!({}),
                };
                s.execute("close", &params).map_err(engine_err)?;
                none
            }
            Request::CmdExecute(prm) => {
                text_ok(&prm.id, 256, "command id")?;
                s.execute(&prm.id, &prm.params).map(ResultValue::Json).map_err(engine_err)
            }
            Request::CmdStart(prm) => {
                text_ok(&prm.name, 256, "command name")?;
                s.start(&prm.name).map_err(engine_err)?;
                none
            }
            Request::CmdLine(prm) => {
                text_ok(&prm.text, limits::MAX_TEXT_BYTES, "command line")?;
                s.cmdline(&prm.text).map_err(engine_err)?;
                none
            }
            Request::CmdScript(prm) => {
                text_ok(&prm.text, limits::MAX_SCRIPT_BYTES, "script")?;
                s.script(&prm.text).map_err(engine_err)?;
                none
            }
            Request::CmdInput(prm) => {
                let input = engine::Input::try_from(prm.input).map_err(|m| err(ErrorCode::Protocol, m))?;
                s.input(input).map_err(engine_err)?;
                none
            }
            Request::CmdCancel => {
                self.view3d.input.cancel_window();
                self.view3d.drop_camera(s);
                // What is on its way with the handle goes back, and stays selected.
                if !self.view3d.drop_handle(s) {
                    s.cancel();
                }
                none
            }
            Request::MTextUpdate(prm) => {
                text_ok(&prm.contents, limits::MAX_TEXT_BYTES, "text")?;
                s.mtext_update(&prm.contents).map_err(engine_err)?;
                none
            }
            Request::MTextCommit(prm) => {
                if let Some(c) = &prm.contents {
                    text_ok(c, limits::MAX_TEXT_BYTES, "text")?;
                }
                s.mtext_commit(prm.contents.as_deref()).map_err(engine_err)?;
                none
            }
            Request::MTextCancel => {
                s.mtext_cancel();
                none
            }
            Request::InputPointer(e) => {
                self.pointer(&e)?;
                none
            }
            Request::InputWheel(e) => {
                self.wheel(&e)?;
                none
            }
            Request::InputKey(e) => {
                self.key(&e)?;
                none
            }
            Request::InputResize(e) => {
                let w = finite(e.width, "width")?;
                let h = finite(e.height, "height")?;
                let dpr = finite(e.dpr, "dpr")?;
                if !(0.0..=MAX_CANVAS_PX).contains(&w) || !(0.0..=MAX_CANVAS_PX).contains(&h) || !(dpr > 0.0 && dpr <= 16.0) {
                    return Err(bad("canvas size out of range"));
                }
                self.dpr = dpr;
                self.halves.canvas = (w, h);
                self.renderer.resize(w, h, dpr);
                if w < 1.0 || h < 1.0 {
                    // Hidden: nothing to lay out until it has a size again.
                    s.viewport_px = (w.max(1.0), h.max(1.0));
                    self.view3d.resize(w, h, dpr);
                    self.halves.applied = None;
                } else {
                    self.arrange();
                }
                none
            }
            Request::ViewGet => self.view().map(ResultValue::View),
            Request::ViewSet(prm) => {
                let center = map::vec2(prm.center).map_err(|m| err(ErrorCode::Protocol, m))?;
                let height = finite(prm.height, "height")?;
                let st = s.state_mut().map_err(engine_err)?;
                if !st.set_view(engine::View { center, height }) {
                    return Err(bad("the view must have a positive height"));
                }
                self.view().map(ResultValue::View)
            }
            Request::ViewZoomExtents if in3d => {
                self.view3d.sync(&mut self.session, None);
                self.view3d.fit();
                self.view().map(ResultValue::View)
            }
            Request::ViewZoomExtents => {
                s.zoom_extents().map_err(engine_err)?;
                self.view().map(ResultValue::View)
            }
            Request::ViewZoom(prm) => {
                let factor = finite(prm.factor, "factor")?;
                if factor <= 0.0 {
                    return Err(bad("`factor` must be positive"));
                }
                if self.for3d(prm.half, in3d) {
                    self.view3d.sync(&mut self.session, None);
                    let c = self.view3d.view.camera().canvas();
                    let (w, h) = (c.css_width, c.css_height);
                    let px = self.view3d.input.at.unwrap_or([w / 2.0, h / 2.0]);
                    let at = self.view3d.grabbed(px, 0.0);
                    self.view3d.zoom(factor, px, at);
                    self.view3d.store(&mut self.session);
                    return self.view().map(ResultValue::View);
                }
                let about = match prm.about {
                    Some(a) => map::vec2(a).map_err(|m| err(ErrorCode::Protocol, m))?,
                    None => self.session.state().map_err(engine_err)?.view().center,
                };
                self.session.zoom_about(factor, about).map_err(engine_err)?;
                self.view().map(ResultValue::View)
            }
            Request::ViewPan(prm) => {
                let (dx, dy) = (finite(prm.dx, "dx")?, finite(prm.dy, "dy")?);
                if self.for3d(prm.half, in3d) {
                    self.view3d.sync(&mut self.session, None);
                    let c = self.view3d.view.camera().canvas();
                    let (w, h) = (c.css_width, c.css_height);
                    let at = self.view3d.grabbed([w / 2.0, h / 2.0], 0.0);
                    self.view3d.slide(dx, dy, at);
                    self.view3d.store(&mut self.session);
                    return self.view().map(ResultValue::View);
                }
                self.pan_by(dx, dy)?;
                self.view().map(ResultValue::View)
            }
            Request::SelectionGet => Ok(ResultValue::Handles(s.selection().into_iter().map(map::hex).collect())),
            Request::SelectionSet(prm) => {
                let hs = map::handles(&prm.handles).map_err(|m| err(ErrorCode::Protocol, m))?;
                let d = s.doc().map_err(engine_err)?;
                let hs: Vec<Handle> = hs.into_iter().filter(|h| d.entity(*h).is_some()).collect();
                // What is pulled is not selected any more.
                self.view3d.drop_handle(s);
                s.set_selection(hs);
                none
            }
            Request::SelectionLasso(prm) => {
                self.lasso(&prm)?;
                none
            }
            // What is under the pointer, whichever half is in use.
            Request::SelectionCycle if self.halves.layout.and(self.halves.over).map_or(in3d, |h| h == p::Half3d::Model) => {
                let hs = self.candidates3d();
                Ok(ResultValue::Candidates(self.candidates(hs)))
            }
            Request::SelectionCycle => {
                let s = &self.session;
                Ok(ResultValue::Candidates(self.candidates(s.pick_candidates(s.cursor))))
            }
            Request::SelectionPickCycled(prm) => {
                let h = map::handle(&prm.handle).map_err(|m| err(ErrorCode::Protocol, m))?;
                s.pick_cycled(h, prm.shift).map_err(engine_err)?;
                none
            }
            Request::GripStart(prm) => {
                let h = map::handle(&prm.handle).map_err(|m| err(ErrorCode::Protocol, m))?;
                let index = usize::try_from(prm.index).map_err(|_| bad("grip index out of range"))?;
                if let Some(k) = &prm.keyword {
                    text_ok(k, 256, "keyword")?;
                }
                s.start_grip_edit(&[(h, index)]).map_err(engine_err)?;
                if let Some(k) = prm.keyword {
                    let r = s.input(engine::Input::Keyword(k));
                    self.report(r);
                }
                none
            }
            Request::QueryEntities(prm) => self.entities(&prm).map(ResultValue::Entities),
            Request::QueryTables => self.tables().map(ResultValue::Tables),
            Request::RegistryCommands => {
                let s = &self.session;
                Ok(ResultValue::Commands(engine::command_specs().iter().map(|c| p::CommandInfo::from(c.info(s))).collect()))
            }
            Request::SettingsGet => Ok(ResultValue::Settings(self.settings_info())),
            Request::SettingsSet(prm) => {
                self.set_settings(&prm.values)?;
                if let Some(t) = prm.theme {
                    self.renderer.set_theme(&t);
                    self.view3d.view.set_theme(&crate::render::theme_from(&t));
                    self.theme = Some(*t);
                }
                Ok(ResultValue::Settings(self.settings_info()))
            }
            Request::JournalReplay(prm) => {
                let rec = engine::Committed::try_from(prm.record).map_err(|m| err(ErrorCode::Protocol, m))?;
                if let Err(e) = s.replay(&rec) {
                    // The record failed the same way when it was recorded: report, don't fail.
                    self.errors.push(engine_err(e));
                }
                none
            }
            Request::DebugCrash => self.debug_crash(),
            Request::DebugHang => self.debug_hang(),
        }
    }

    #[cfg(feature = "test-hooks")]
    fn debug_crash(&mut self) -> Fallible<ResultValue> {
        // A deliberate trap (wasm `unreachable`) for crash-containment tests.
        std::process::abort()
    }

    #[cfg(not(feature = "test-hooks"))]
    fn debug_crash(&mut self) -> Fallible<ResultValue> {
        Err(err(ErrorCode::Unsupported, "test hooks are not available in this build"))
    }

    #[cfg(feature = "test-hooks")]
    fn debug_hang(&mut self) -> Fallible<ResultValue> {
        // A deliberate endless loop for watchdog tests (the client terminates the worker).
        loop {
            std::hint::spin_loop();
        }
    }

    #[cfg(not(feature = "test-hooks"))]
    fn debug_hang(&mut self) -> Fallible<ResultValue> {
        Err(err(ErrorCode::Unsupported, "test hooks are not available in this build"))
    }

    // ---------------- files ----------------

    fn open(&mut self, prm: p::DocOpenParams, bytes: Option<&[u8]>) -> Fallible<p::Opened> {
        let bytes = bytes.ok_or_else(|| err(ErrorCode::Protocol, "`doc.open` needs the file as the message's bytes"))?;
        if bytes.len() > limits::MAX_FILE_BYTES {
            return Err(err(
                ErrorCode::TooLarge,
                format!("the file is too large to open here: {} MB (at most {} MB)", bytes.len() >> 20, limits::MAX_FILE_BYTES >> 20),
            )
            .with_reason(bidcad_io::ReadError::TooLarge.code()));
        }
        text_ok(&prm.name, 1024, "file name")?;
        if let Some(path) = &prm.path {
            text_ok(path, p::MAX_VFS_PATH, "path")?;
        }
        let f = file::read_data(bytes, &prm.name).map_err(engine_err)?;
        self.view3d.loading.say(p::LoadingStage::Building, 0, 0);
        self.session.finish_open(f).map_err(engine_err)?;
        let s = &mut self.session;
        let index = s.active;
        let st = s.state_mut().map_err(engine_err)?;
        if let Some(t) = prm.title.filter(|t| !t.is_empty() && t.len() <= 1024) {
            st.title = t;
        }
        if prm.restore {
            // Recovered work is unsaved work.
            st.saved = Arc::new(Drawing::clone(&st.saved));
        }
        // Where the drawing lives in the virtual filesystem (QSAVE, relative paths). Its xrefs were
        // looked for at open time without it (the engine's byte-open takes no path).
        if let Some(path) = prm.path.filter(|p| !p.trim().is_empty()) {
            st.path = Some(path);
        }
        let warnings = st.doc.read_notes.clone();
        Ok(p::Opened { index: map::to_u32(index), warnings })
    }

    fn save(&mut self, prm: p::DocSaveParams) -> Fallible<(p::Saved, Vec<u8>)> {
        let s = &mut self.session;
        let title = s.state().map_err(engine_err)?.title.clone();
        let name = prm.name.unwrap_or_else(|| dxf_name(&title));
        text_ok(&name, 1024, "file name")?;
        let opts = SaveAs { version: prm.version.map(Into::into), binary: prm.binary };
        let data = file::save_data(s, &name, &opts).map_err(|e| {
            let mut i = engine_err(e);
            if i.message.contains("DWG") && cfg!(target_arch = "wasm32") {
                i.code = ErrorCode::Unsupported;
            }
            i
        })?;
        let saved = p::Saved { name: name.clone(), mime: mime(&name).into(), byte_length: map::to_u32(data.len()) };
        Ok((saved, data))
    }

    fn snapshot(&mut self) -> Fallible<(p::Snapshot, Vec<u8>)> {
        let s = &mut self.session;
        let active = s.active;
        let mut data = Vec::new();
        let mut docs = Vec::new();
        let mut failed = None;
        for i in 0..s.docs.len() {
            s.active = i;
            let Ok(st) = s.state() else { continue };
            let (title, dirty, path) = (st.title.clone(), st.is_dirty(), st.path.clone());
            match file::snapshot_bytes(s, "snapshot.dxf") {
                Ok(b) => {
                    docs.push(p::SnapshotPart {
                        index: map::to_u32(i),
                        name: dxf_name(&title),
                        title,
                        dirty,
                        offset: map::to_u32(data.len()),
                        length: map::to_u32(b.len()),
                        path,
                    });
                    data.extend_from_slice(&b);
                }
                Err(e) => failed = Some(engine_err(e)),
            }
        }
        s.active = active;
        if let Some(e) = failed {
            return Err(e);
        }
        if u32::try_from(data.len()).is_err() {
            return Err(err(ErrorCode::TooLarge, "the drawings are too large to snapshot"));
        }
        Ok((p::Snapshot { active: s.state().ok().map(|_| map::to_u32(active)), docs }, data))
    }

    // ---------------- view ----------------

    fn view(&self) -> Fallible<p::View> {
        let s = &self.session;
        let v = s.state().map_err(engine_err)?.view();
        Ok(p::View {
            center: map::point(v.center),
            height: v.height,
            viewport_width: s.viewport_px.0,
            viewport_height: s.viewport_px.1,
            dpr: self.dpr,
            pixel_size: s.pixel_size(),
            origin: self.halves.layout.map(|l| p::Point { x: l.plan.x, y: l.plan.y }),
            narrow: !self.has_room(),
        })
    }

    /// Whether a request about the view is for the 3D view: the half it names, else the one in use.
    fn for3d(&self, half: Option<p::Half3d>, in3d: bool) -> bool {
        match half.filter(|_| self.halves.layout.is_some()) {
            Some(h) => h == p::Half3d::Model,
            None => in3d,
        }
    }

    /// The drawing point under the CSS pixel (`x`, `y`) of the canvas.
    fn to_world(&self, x: f64, y: f64) -> Fallible<Vec2> {
        let s = &self.session;
        let v = s.state().map_err(engine_err)?.view();
        let (w, h) = s.viewport_px;
        let px = s.pixel_size();
        let p = Vec2::new(v.center.x + (x - w / 2.0) * px, v.center.y - (y - h / 2.0) * px);
        if p.is_finite() { Ok(p) } else { Err(err(ErrorCode::Protocol, "the pointer is outside the representable drawing area")) }
    }

    fn pan_by(&mut self, dx: f64, dy: f64) -> Fallible<()> {
        let px = self.session.pixel_size();
        let st = self.session.state_mut().map_err(engine_err)?;
        let v = st.view();
        st.set_view_quiet(engine::View { center: Vec2::new(v.center.x - dx * px, v.center.y + dy * px), height: v.height });
        Ok(())
    }

    /// A middle-button pan in progress follows the pointer to CSS pixel (`x`, `y`): the drawing
    /// point grabbed at the press stays under it. The cursor becomes the point under the pointer
    /// in the new view. Nothing happens without a pan.
    fn pan_to(&mut self, x: f64, y: f64) -> Fallible<()> {
        let Some((px0, py0)) = self.pan else { return Ok(()) };
        if x != px0 || y != py0 {
            self.pan_by(x - px0, y - py0)?;
        }
        self.pan = Some((x, y));
        self.session.cursor = self.to_world(x, y)?;
        Ok(())
    }

    // ---------------- input ----------------

    /// The point a click at `world` gives, with the snap that produced it, at a point prompt.
    fn snap(&mut self, world: Vec2, e: &p::PointerEvent) -> (Vec2, Option<CursorSnap>) {
        let s = &mut self.session;
        let prompt = s.current_prompt();
        let wants = prompt.as_ref().is_some_and(engine::pointmod::accepts);
        if !wants || s.pending_window.is_some() {
            if !wants {
                s.tracking.clear();
            }
            return (world, None);
        }
        let px = s.pixel_size();
        let q = CursorQuery {
            base: prompt.as_ref().and_then(|p| p.base),
            deferred: prompt.as_ref().is_some_and(|p| p.deferred),
            corner: prompt.as_ref().is_some_and(|p| p.corner),
            aperture: s.snap_aperture(),
            tol: TRACK_TOL_PX * px,
            now: e.time / 1000.0,
            shift: e.modifiers.shift,
        };
        let r = s.snap_cursor(world, &q);
        (r.point, Some(r))
    }

    pub(crate) fn report(&mut self, r: engine::Result<()>) {
        if let Err(e) = r {
            self.session.echo(e.to_string());
            self.errors.push(engine_err(e));
        }
    }

    /// The objects `hs` as a selection-cycling list (nearest first, at most 50).
    pub(crate) fn candidates(&self, hs: Vec<Handle>) -> Vec<p::CycleCandidate> {
        let Ok(d) = self.session.doc() else { return Vec::new() };
        hs.into_iter()
            .filter_map(|h| d.entity(h).map(|e| (h, e)))
            .take(50)
            .map(|(h, e)| p::CycleCandidate { handle: map::hex(h), kind: e.kind.type_name().to_string(), layer: e.common.layer.clone() })
            .collect()
    }

    /// The tracking tooltip of a cursor update: the path it slides on, measured from its origin.
    fn track_info(&self, c: &CursorSnap) -> Option<p::TrackInfo> {
        let t = c.track.as_ref()?;
        let path = t.paths.first()?;
        let name = if t.paths.len() > 1 { "Intersection" } else { t.object.unwrap_or(path.name) };
        let s = &self.session;
        Some(p::TrackInfo {
            name: name.to_string(),
            from: map::point(path.from),
            distance: s.format_length(path.from.dist(t.point)),
            angle: s.format_direction(path.from.angle_to(t.point)),
        })
    }

    /// The grip under the cursor when it has a menu of options (no command running).
    fn grip_hover(&self, world: Vec2) -> Option<p::GripHover> {
        let engine::interact::GripHit::Object { handle, index, at } = self.session.grip_at(world)? else { return None };
        let menu = self.session.grip_menu(handle, index);
        if menu.is_empty() {
            return None;
        }
        Some(p::GripHover {
            handle: map::hex(handle),
            index: map::to_u32(index),
            at: map::point(at),
            menu: menu.into_iter().map(|a| p::GripMenuItem { keyword: a.keyword().into(), label: a.label().into() }).collect(),
        })
    }

    /// `selection.lasso`: an empty path starts a lasso (drops the window the press opened); a
    /// path selects with it.
    fn lasso(&mut self, prm: &p::LassoParams) -> Fallible<()> {
        if prm.points.is_empty() {
            if self.session.pending_window.take().is_none() {
                return Err(bad("no selection window to turn into a lasso"));
            }
            self.press = None;
            return Ok(());
        }
        if prm.points.len() > engine::interact::MAX_LASSO_POINTS {
            return Err(err(ErrorCode::TooLarge, format!("a lasso has at most {} points", engine::interact::MAX_LASSO_POINTS)));
        }
        let mut poly = Vec::with_capacity(prm.points.len());
        let (x0, y0) = self.halves.layout.map_or((0.0, 0.0), |l| (l.plan.x, l.plan.y));
        for q in &prm.points {
            poly.push(self.to_world(finite(q.x, "x")? - x0, finite(q.y, "y")? - y0)?);
        }
        self.press = None;
        let r = self.session.lasso_select(&poly, prm.crossing, prm.shift);
        self.report(r);
        Ok(())
    }

    /// A click (or the end of a press-and-drag) at `world`.
    fn click(&mut self, world: Vec2, snapped: Vec2, snap: Option<&CursorSnap>, shift: bool) {
        let s = &mut self.session;
        let r = if s.prompting() {
            match snap.and_then(|c| c.snap) {
                Some(hit) => s.input_snapped(hit),
                None => s.input(engine::Input::Point(snapped)),
            }
        } else {
            s.idle_click(world, shift)
        };
        self.report(r);
    }

    /// Whether a press of the middle button is the second of a double click; the first is kept.
    pub(crate) fn double_middle(&mut self, e: &p::PointerEvent) -> bool {
        let double = self.middle_click.is_some_and(|(t, px0, py0)| {
            // Events without a time (0) never pair up.
            let dt = e.time - t;
            t > 0.0 && (0.0..=DOUBLE_CLICK_MS).contains(&dt) && (e.x - px0).hypot(e.y - py0) <= CLICK_SLOP
        });
        self.middle_click = (!double).then_some((e.time, e.x, e.y));
        double
    }

    fn pointer(&mut self, e: &p::PointerEvent) -> Fallible<()> {
        match self.halves.layout {
            Some(l) => self.pointer_in_half(e, &l),
            None if self.in3d() => self.pointer3d(e),
            None => self.pointer2d(e),
        }
    }

    /// A pointer event in the plan (CSS pixels of its part of the canvas).
    pub(crate) fn pointer2d(&mut self, e: &p::PointerEvent) -> Fallible<()> {
        finite(e.x, "x")?;
        finite(e.y, "y")?;
        finite(e.time, "time")?;
        if self.pan.is_none() {
            let held = self.view3d.cams.held() || self.view3d.hold.held();
            if self.plan_handle_takes(e) || self.pointer_on_cameras(e, false) {
                return Ok(());
            }
            if held && e.kind == p::PointerKind::Up {
                // A click on the way of a camera or on the handle that is for what is behind it.
                self.plan_pointer(&p::PointerEvent { kind: p::PointerKind::Down, ..e.clone() })?;
            }
        }
        self.plan_pointer(e)
    }

    /// The handle over the plan has the pointer: after the grips, before everything else.
    fn plan_handle_takes(&mut self, e: &p::PointerEvent) -> bool {
        let px = [e.x, e.y];
        let touch = e.pointer == Some(p::PointerType::Touch);
        let eye = bidcad_render_gpu::handle::FlatEye::of(&self.session, self.view3d.metres_of(&self.session));
        if eye.is_none() {
            return false;
        }
        if !self.view3d.hold.held() {
            let at = self.to_world(e.x, e.y).ok();
            // Grips come first, as far as a finger or the mouse reaches.
            self.session.touch_pointer = touch;
            let grip = at.is_some_and(|w| self.session.grip_at(w).is_some());
            if grip || (e.kind == p::PointerKind::Down && (e.modifiers.shift || !self.handle_first(px, touch, e.modifiers.alt, eye))) {
                return false;
            }
        }
        let took = self.pointer_on_handle(e, px, eye);
        // The crosshair goes on over it; what is pulled is seen instead of it.
        took && (self.view3d.hold.held() || e.kind != p::PointerKind::Move)
    }

    fn plan_pointer(&mut self, e: &p::PointerEvent) -> Fallible<()> {
        let (x, y) = (e.x, e.y);
        let world = match e.world {
            Some(w) => map::vec2(w).map_err(|m| err(ErrorCode::Protocol, m))?,
            None => self.to_world(x, y)?,
        };
        self.session.cursor = world;
        self.session.ctrl_down = e.modifiers.ctrl;
        self.session.touch_pointer = e.pointer == Some(p::PointerType::Touch);
        match e.kind {
            p::PointerKind::Leave => {
                // A pan that leaves the canvas follows the pointer to where it left.
                self.pan_to(x, y)?;
                self.pan = None;
                self.renderer.overlay(&self.session, &Overlay::default());
                return Ok(());
            }
            p::PointerKind::Move => {
                if self.pan.is_some() {
                    self.pan_to(x, y)?;
                    return Ok(());
                }
            }
            p::PointerKind::Down => match e.button {
                1 => {
                    // A double click of the middle button zooms to the drawing's extents (the
                    // desktop convention); a single press starts a pan.
                    if self.double_middle(e) {
                        self.pan = None;
                        return self.session.zoom_extents().map_err(engine_err);
                    }
                    self.pan = Some((x, y));
                    return Ok(());
                }
                2 => {
                    // Secondary click: Enter while a command runs (the classic drafting default);
                    // otherwise the UI opens its shortcut menu.
                    if self.session.prompting() {
                        let r = self.session.input(engine::Input::Enter);
                        self.report(r);
                    }
                    return Ok(());
                }
                0 => {
                    self.grip_press = None;
                    if !self.session.prompting() && !e.modifiers.shift {
                        self.no_keys();
                    }
                    let grip = self.session.grip_at(world);
                    let overlapping = if grip.is_none() { self.session.cycling_candidates(world) } else { Vec::new() };
                    if let Some(hit) = grip {
                        // A cold grip of the selection: it turns hot (STRETCH). A drag places it
                        // where the button is released; a click leaves it hot for the next click.
                        let r = self.session.start_grip(hit);
                        self.grip_press = r.is_ok().then_some(Press { x, y });
                        self.press = None;
                        self.report(r);
                    } else if overlapping.len() > 1 {
                        // Overlapping objects under the pick box: the UI lists them to choose.
                        let (x0, y0) = self.halves.layout.map_or((0.0, 0.0), |l| (l.plan.x, l.plan.y));
                        self.cycling =
                            Some(p::CyclingList { x: x + x0, y: y + y0, shift: e.modifiers.shift, candidates: self.candidates(overlapping) });
                        self.press = None;
                    } else {
                        let (snapped, snap) = self.snap(world, e);
                        self.click(world, snapped, snap.as_ref(), e.modifiers.shift);
                        // A press on empty space opened a selection window: releasing after a
                        // drag closes it there (press-and-drag selection).
                        self.press = self.session.pending_window.is_some().then_some(Press { x, y });
                    }
                }
                _ => {}
            },
            p::PointerKind::Up => {
                if e.button == 1 {
                    // The release carries the last position: the moves before it may have been
                    // coalesced away on the main thread (QA1-022: the pan lagged by that step).
                    self.pan_to(x, y)?;
                    self.pan = None;
                    return Ok(());
                }
                if e.button == 0
                    && let Some(press) = self.press.take()
                    && ((x - press.x).hypot(y - press.y) > CLICK_SLOP)
                    && self.session.pending_window.is_some()
                    && self.session.settings.pickdrag
                {
                    self.click(world, world, None, e.modifiers.shift);
                }
                // A hot grip dragged from where it was pressed: placed where it is released.
                if e.button == 0
                    && let Some(press) = self.grip_press.take()
                    && ((x - press.x).hypot(y - press.y) > CLICK_SLOP)
                    && self.session.running.as_ref().is_some_and(|r| r.id == "grip")
                {
                    let (snapped, snap) = self.snap(world, e);
                    self.click(world, snapped, snap.as_ref(), e.modifiers.shift);
                }
            }
        }
        // The cursor and its overlay.
        let (snapped, snap) = self.snap(world, e);
        let mut cursor = match &snap {
            Some(c) => map::cursor(world, c),
            None => p::Cursor {
                world: map::point(world),
                snapped: map::point(snapped),
                snap: None,
                tracking: false,
                wait: false,
                track: None,
                grip: None,
                cycling: false,
                point3d: None,
                hovered: None,
                hand: None,
                handle: None,
                picture: None,
            },
        };
        cursor.handle = self.told_handle();
        cursor.track = snap.as_ref().and_then(|c| self.track_info(c));
        cursor.grip = self.grip_hover(world);
        cursor.cycling = self.session.cycling_badge(world);
        self.cursor = Some(cursor);
        let s = &self.session;
        let overlay = Overlay {
            cursor: Some(snapped),
            snap: snap.as_ref().and_then(|c| c.snap),
            preview: s.preview(snapped),
            drag: s.drag(snapped),
            pickbox: s.picking_objects(),
            hover: None,
        };
        self.renderer.overlay(s, &overlay);
        Ok(())
    }

    fn wheel(&mut self, e: &p::WheelEvent) -> Fallible<()> {
        let (x, y) = (finite(e.x, "x")?, finite(e.y, "y")?);
        let dy = finite(e.delta_y, "deltaY")?;
        finite(e.delta_x, "deltaX")?;
        // Lines and pages to pixels, as browsers scroll.
        let px = match e.delta_mode {
            1 => dy * 16.0,
            2 => dy * self.session.viewport_px.1,
            _ => dy,
        };
        // The wheel is for what is under it, whichever half is in use.
        let (in3d, x, y) = match self.halves.layout {
            Some(l) => {
                let half = l.at(x, y);
                let r = l.of(half);
                (half == p::Half3d::Model, x - r.x, y - r.y)
            }
            None => (self.in3d(), x, y),
        };
        if in3d {
            self.wheel3d(e, [x, y], px);
            return Ok(());
        }
        let about = self.to_world(x, y)?;
        let factor = self.session.wheel_zoom_factor(-px);
        self.session.zoom_about(factor, about).map_err(engine_err)
    }

    fn key(&mut self, e: &p::KeyEvent) -> Fallible<()> {
        text_ok(&e.key, 64, "key")?;
        if self.key_on_handle(e) || (self.for3d(e.half, self.in3d()) && self.key3d(e)) {
            return Ok(());
        }
        if e.kind != p::KeyKind::Down {
            return Ok(());
        }
        let m = e.modifiers;
        let plain = !(m.ctrl || m.alt || m.meta);
        match e.key.as_str() {
            // A selection window of the 3D view goes first.
            "Escape" if self.view3d.input.cancel_window() || self.view3d.drop_handle(&self.session) => {}
            "Escape" => self.session.cancel(),
            "Enter" | " " if plain => {
                let r = self.session.input(engine::Input::Enter);
                self.report(r);
            }
            _ => {}
        }
        Ok(())
    }

    // ---------------- queries ----------------

    fn entities(&self, prm: &p::QueryEntitiesParams) -> Fallible<p::EntitiesSummary> {
        let s = &self.session;
        let d = s.doc().map_err(engine_err)?;
        let handles = match &prm.handles {
            Some(hs) => map::handles(hs).map_err(|m| err(ErrorCode::Protocol, m))?,
            None => s.selection(),
        };
        let limit = prm.limit.map_or(100, |l| usize::try_from(l).unwrap_or(usize::MAX)).min(limits::MAX_ENTITY_DETAILS);
        let mut kinds: BTreeMap<&'static str, u32> = BTreeMap::new();
        let mut common: Option<p::CommonProps> = None;
        let mut missing = Vec::new();
        let mut details = Vec::new();
        let mut count = 0u32;
        for h in handles {
            let Some(e) = d.entity(h) else {
                missing.push(map::hex(h));
                continue;
            };
            count = count.saturating_add(1);
            let kind = e.kind.type_name();
            let n = kinds.entry(kind).or_insert(0);
            *n = n.saturating_add(1);
            let c = &e.common;
            let rgb = p::colors::entity_rgb(d, e);
            let this = p::CommonProps {
                layer: Some(c.layer.clone()),
                color: Some(c.color.into()),
                linetype: Some(c.linetype.clone()),
                lineweight: Some(map::lineweight(c.lineweight)),
                ltscale: Some(c.ltscale),
                rgb: Some(rgb.clone()),
                transparency: Some(p::colors::transparency(&c.transparency)),
            };
            common = Some(match common {
                None => this,
                Some(acc) => p::CommonProps {
                    layer: acc.layer.filter(|v| this.layer.as_ref() == Some(v)),
                    color: acc.color.filter(|v| this.color.as_ref() == Some(v)),
                    linetype: acc.linetype.filter(|v| this.linetype.as_ref() == Some(v)),
                    lineweight: acc.lineweight.filter(|v| this.lineweight == Some(*v)),
                    ltscale: acc.ltscale.filter(|v| this.ltscale == Some(*v)),
                    rgb: acc.rgb.filter(|v| this.rgb.as_ref() == Some(v)),
                    transparency: acc.transparency.filter(|v| this.transparency.as_ref() == Some(v)),
                },
            });
            if details.len() < limit {
                details.push(p::EntityInfo {
                    handle: map::hex(h),
                    kind: kind.to_string(),
                    layer: c.layer.clone(),
                    color: c.color.into(),
                    linetype: c.linetype.clone(),
                    lineweight: map::lineweight(c.lineweight),
                    ltscale: c.ltscale,
                    rgb: Some(rgb.clone()),
                    transparency: Some(p::colors::transparency(&c.transparency)),
                    fields: fields(d, &e.kind),
                });
            }
        }
        Ok(p::EntitiesSummary {
            count,
            missing,
            kinds: kinds.into_iter().map(|(kind, count)| p::KindCount { kind: kind.to_string(), count }).collect(),
            common: common.unwrap_or_default(),
            entities: details,
        })
    }

    fn tables(&self) -> Fallible<p::TablesSummary> {
        let s = &self.session;
        let st = s.state().map_err(engine_err)?;
        let d = s.doc().map_err(engine_err)?;
        let h = &d.header;
        let clayer = h.str("CLAYER", "0");
        let names = |v: &mut dyn Iterator<Item = &String>| v.cloned().collect::<Vec<_>>();
        Ok(p::TablesSummary {
            layers: d
                .layers
                .iter()
                .map(|l| p::LayerInfo {
                    name: l.name.clone(),
                    color: l.color.into(),
                    rgb: Some(p::colors::layer_rgb(l.color)),
                    linetype: l.linetype.clone(),
                    lineweight: map::lineweight(l.lineweight),
                    on: l.on,
                    frozen: l.frozen,
                    locked: l.locked,
                    plot: l.plot,
                    transparency: l.transparency,
                    description: l.description.clone(),
                    current: l.name.eq_ignore_ascii_case(&clayer),
                })
                .collect(),
            linetypes: d.linetypes.iter().map(|l| p::LinetypeInfo { name: l.name.clone(), description: l.description.clone() }).collect(),
            text_styles: names(&mut d.text_styles.iter().map(|x| &x.name)),
            dim_styles: names(&mut d.dim_styles.iter().map(|x| &x.name)),
            mleader_styles: names(&mut d.mleader_styles.iter().map(|x| &x.name)),
            table_styles: names(&mut d.table_styles.iter().map(|x| &x.name)),
            mline_styles: names(&mut d.mline_styles.iter().map(|x| &x.name)),
            blocks: d
                .blocks
                .iter()
                .map(|(name, b)| p::BlockInfo { name: name.clone(), entities: map::to_u32(b.entities.len()), anonymous: name.starts_with('*') })
                .collect(),
            layouts: d.layouts.iter().map(|l| p::LayoutInfo { name: l.name.clone(), tab_order: l.tab_order }).collect(),
            current: p::CurrentTables {
                layer: clayer.clone(),
                linetype: h.str("CELTYPE", "ByLayer"),
                text_style: h.str("TEXTSTYLE", "Standard"),
                dim_style: h.str("DIMSTYLE", "Standard"),
            },
            revisions: self.tracker.table_revisions(st.uid).map(p::TableRevisions::from).unwrap_or_default(),
        })
    }

    fn settings_info(&self) -> p::SettingsInfo {
        let s = &self.session.settings;
        p::SettingsInfo { drafting: s.into(), all: serde_json::to_value(s).unwrap_or(Value::Null), theme: self.theme.clone() }
    }

    fn set_settings(&mut self, values: &Value) -> Fallible<()> {
        let changes = match values {
            Value::Null => return Ok(()),
            Value::Object(m) => m,
            _ => return Err(bad("`values` must be an object of settings")),
        };
        let mut all = serde_json::to_value(&self.session.settings).map_err(|e| err(ErrorCode::Internal, e.to_string()))?;
        let Some(obj) = all.as_object_mut() else { return Err(err(ErrorCode::Internal, "settings are not an object")) };
        for (k, v) in changes {
            if matches!(k.as_str(), "pickbox" | "aperture" | "gripsize" | "cursorsize") && !v.as_f64().is_some_and(|n| (0.0..=1000.0).contains(&n)) {
                return Err(bad(format!("`{k}` must be a number of pixels from 0 to 1000")));
            }
            match obj.get_mut(k) {
                Some(slot) => *slot = v.clone(),
                None => return Err(bad(format!("unknown setting `{k}`"))),
            }
        }
        let new: engine::Settings = serde_json::from_value(all).map_err(|e| bad(format!("invalid settings: {e}")))?;
        self.session.settings = new;
        Ok(())
    }
}
