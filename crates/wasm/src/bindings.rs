//! The wasm-bindgen layer: the `Engine` class and the worker entry.
//!
//! The worker module (`packages/engine-client/src/worker.ts`) loads this module and calls
//! [`start_worker`]; from then on every message from the main thread is answered here:
//!
//! - `{ id, method, params, bytes? }`: a protocol request; the answer is posted as
//!   `{ type: "response", id, ok | err, delta, bytes? }` with `bytes` (an `ArrayBuffer`) in the
//!   transfer list;
//! - `{ type: "canvas", canvas, gpu?, msaa? }`: the drawing canvas as an `OffscreenCanvas`
//!   (transferred once); the renderer draws into it (`gpu: "webgl"` forces WebGL2; `"webgpu"` and
//!   `"auto"` prefer WebGPU; `msaa: 1` or `false` turns multisampling off, `4` keeps it).
//! - `{ type: "picture", image, turn }`: an `ImageBitmap` (transferred) to show in place of the 3D model;
//!   `turn` is that of the camera it was made from, and a picture of anything else is closed.
//!
//! The renderer draws on the worker's animation frames, only while something changed (a
//! request, a pointer move, a pending rebuild); a slow timer moves on a GPU connection that waits
//! for a retry or notices a lost device, and posts `{ type: "frame", ...stats }` when frames were
//! drawn since its last tick (at most four a second). GPU connection changes post
//! `{ type: "gpu", state, backend?, adapter?, format?, samples?, message? }`.
//!
//! Before work that keeps the worker from answering for long (reading a file, making the 3D
//! scene) it posts `{ type: "loading", loading: { stage, done, total } }`, and `loading: null` when
//! that is over. In the middle of a picture or of long work it posts `{ type: "working" }` at most once
//! a second, so that slow is not taken for stopped.
//!
//! Files the engine delivers (SAVE, PLOT) follow the response as `{ type: "deliver", name, mime,
//! bytes }`. While an LISP routine runs, the worker pumps it every animation frame and posts
//! `{ type: "delta", delta }` when something changed. A panic posts `{ type: "crash", message }`
//! before the trap (best effort).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Once;

use bidcad_protocol::{Envelope, ErrorInfo, ExtEnvelope, ExtRequest, Response, WorkerMessage};
use serde::Serialize;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

use crate::facade::Facade;
use crate::render::{GpuRenderer, Renderer};

/// How often (ms) the slow timer looks at a renderer waiting for its GPU.
const GPU_POLL_MS: i32 = 250;

/// Least time between two signs of life, ms.
const WORKING_MS: f64 = 1000.0;

thread_local! {
    /// An animation frame is already requested for the renderer.
    static FRAME_PENDING: Cell<bool> = const { Cell::new(false) };
    /// The slow GPU timer runs.
    static POLL_TIMER: Cell<bool> = const { Cell::new(false) };
    /// When the worker last said that it works, ms.
    static SAID_WORKING: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
    /// Frames drawn when the last `frame` event was posted.
    static POSTED_FRAMES: Cell<u64> = const { Cell::new(0) };
}

/// Bytes of the engine's wasm memory (0 when it can't be read).
fn heap_bytes() -> f64 {
    wasm_bindgen::memory()
        .dyn_into::<js_sys::WebAssembly::Memory>()
        .ok()
        .and_then(|m| m.buffer().dyn_into::<js_sys::ArrayBuffer>().ok())
        .map_or(0.0, |b| f64::from(b.byte_length()))
}

fn serializer() -> serde_wasm_bindgen::Serializer {
    // `None` must reach JS as `null`, as the generated TypeScript types say (`T | null`): with the
    // default (`undefined`) a cleared field (`running: null` when a command ends) looks "unchanged".
    // Fields that are absent when unchanged use `skip_serializing_if` and stay absent.
    serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true).serialize_missing_as_null(true)
}

fn to_js<T: Serialize>(v: &T) -> Result<JsValue, JsValue> {
    v.serialize(&serializer()).map_err(JsValue::from)
}

fn worker_scope() -> Option<DedicatedWorkerGlobalScope> {
    js_sys::global().dyn_into::<DedicatedWorkerGlobalScope>().ok()
}

static PANIC_HOOK: Once = Once::new();

/// Log panics to the console and tell the main thread before the instance traps (the engine
/// worker and the export worker alike).
pub(crate) fn install_panic_hook() {
    PANIC_HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            console_error_panic_hook::hook(info);
            if let Some(scope) = worker_scope()
                && let Ok(msg) = to_js(&WorkerMessage::Crash { message: info.to_string() })
            {
                let _ = scope.post_message(&msg);
            }
        }));
    });
}

/// The engine: one session answering protocol requests.
#[wasm_bindgen]
pub struct Engine {
    facade: Facade<GpuRenderer>,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

#[wasm_bindgen]
impl Engine {
    /// A session with one empty drawing; installs the panic hook and the engine's host hooks.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Engine {
        install_panic_hook();
        Engine { facade: Facade::new(GpuRenderer::default()) }
    }

    /// `{ protocolVersion, engineVersion, testHooks }`.
    pub fn hello() -> Result<JsValue, JsValue> {
        to_js(&Facade::<GpuRenderer>::hello())
    }

    /// Whether every host hook is installed.
    #[wasm_bindgen(js_name = hooksInstalled)]
    pub fn hooks_installed() -> bool {
        crate::hooks::installed()
    }

    /// Answer a request `{ id, method, params }`; `bytes` is the file sent with it. Returns the
    /// `response` message, with the result file as an `ArrayBuffer` in its `bytes` property.
    /// Never throws for a bad request: that is an `err` response.
    pub fn request(&mut self, message: JsValue, bytes: Option<Vec<u8>>) -> Result<JsValue, JsValue> {
        // The methods beside the core set (`registry.fonts`, `vfs.*`) have their own envelope.
        let method = js_sys::Reflect::get(&message, &JsValue::from_str("method")).ok().and_then(|m| m.as_string());
        let decoded = if method.as_deref().is_some_and(ExtRequest::handles) {
            serde_wasm_bindgen::from_value::<ExtEnvelope>(message.clone()).map(|env| self.facade.handle_ext(env.id, env.request, bytes.as_deref()))
        } else {
            serde_wasm_bindgen::from_value::<Envelope>(message.clone()).map(|env| self.facade.handle(env.id, env.request, bytes.as_deref()))
        };
        let outcome = match decoded {
            Ok(outcome) => outcome,
            Err(e) => {
                let id = js_sys::Reflect::get(&message, &JsValue::from_str("id"))
                    .ok()
                    .and_then(|v| v.as_f64())
                    .filter(|v| v.is_finite() && *v >= 0.0 && *v <= f64::from(u32::MAX) && v.fract() == 0.0)
                    .map_or(0, |v| v as u32);
                let delta = self.facade.delta();
                crate::facade::Outcome {
                    response: Response { id, ok: None, err: Some(ErrorInfo::protocol(format!("malformed request: {e}"))), delta },
                    bytes: None,
                }
            }
        };
        let msg = to_js(&WorkerMessage::Response(Box::new(outcome.response)))?;
        if let Some(b) = outcome.bytes {
            let buf = js_sys::Uint8Array::from(b.as_slice()).buffer();
            js_sys::Reflect::set(&msg, &JsValue::from_str("bytes"), &buf)?;
        }
        Ok(msg)
    }

    /// A delta of what changed since the last one, as `{ type: "delta", delta }`.
    pub fn delta(&mut self) -> Result<JsValue, JsValue> {
        to_js(&WorkerMessage::Delta { delta: Box::new(self.facade.delta()) })
    }

    /// Files the engine delivered since the last call, as `deliver` messages with `bytes`.
    #[wasm_bindgen(js_name = takeDeliveries)]
    pub fn take_deliveries(&mut self) -> Result<js_sys::Array, JsValue> {
        let out = js_sys::Array::new();
        for d in self.facade.take_deliveries() {
            let msg = to_js(&WorkerMessage::Deliver { name: d.name, mime: d.mime })?;
            js_sys::Reflect::set(&msg, &JsValue::from_str("bytes"), &js_sys::Uint8Array::from(d.bytes.as_slice()).buffer())?;
            out.push(&msg);
        }
        Ok(out)
    }

    /// Keep the drawing canvas for the renderer.
    #[wasm_bindgen(js_name = attachCanvas)]
    pub fn attach_canvas(&mut self, canvas: web_sys::OffscreenCanvas) {
        self.facade.renderer.attach_canvas(canvas);
    }

    /// The canvas was attached.
    #[wasm_bindgen(js_name = hasCanvas)]
    pub fn has_canvas(&self) -> bool {
        self.facade.renderer.has_canvas()
    }

    /// Choose the GPU backend and multisampling before [`Self::attach_canvas`]: `webgl` forces
    /// WebGL2.
    #[wasm_bindgen(js_name = configureGpu)]
    pub fn configure_gpu(&mut self, webgl: bool, msaa: bool) {
        let choice = if webgl { bidcad_render_gpu::BackendChoice::WebGl } else { bidcad_render_gpu::BackendChoice::Auto };
        self.facade.renderer.configure(choice, msaa);
    }

    /// The renderer is connected to a GPU.
    #[wasm_bindgen(js_name = gpuReady)]
    pub fn gpu_ready(&self) -> bool {
        self.facade.renderer.gpu_ready()
    }

    /// Something changed since the last frame.
    #[wasm_bindgen(js_name = wantsFrame)]
    pub fn wants_frame(&self) -> bool {
        self.facade.wants_frame()
    }

    /// Run one renderer frame now (`now`: ms); whether it wants another.
    #[wasm_bindgen(js_name = renderFrame)]
    pub fn render_frame(&mut self, now: f64) -> bool {
        self.facade.frame(now)
    }

    /// Mark everything as changed (the next frame redraws in full).
    #[wasm_bindgen(js_name = invalidate)]
    pub fn invalidate(&mut self) {
        self.facade.renderer.scene.mark_dirty();
        self.facade.view3d.view.mark_dirty();
    }

    /// Renderer statistics: `{ frames, listBuilds, buildMs, meshBuilds, meshMs, prepareMs,
    /// uploadMs, encodeMs, uploadBytes, prims, verts, backend?, adapter?, samples?, error? }`.
    #[wasm_bindgen(js_name = frameStats)]
    pub fn frame_stats(&self) -> Result<JsValue, JsValue> {
        let r = &self.facade.renderer;
        let s = r.scene.stats;
        let o = js_sys::Object::new();
        let set = |k: &str, v: JsValue| js_sys::Reflect::set(&o, &JsValue::from_str(k), &v).map(|_| ());
        set("frames", JsValue::from_f64(s.frames as f64))?;
        set("listBuilds", JsValue::from_f64(s.list_builds as f64))?;
        set("buildMs", JsValue::from_f64(s.build_ms))?;
        set("meshBuilds", JsValue::from_f64(s.mesh_builds as f64))?;
        set("meshMs", JsValue::from_f64(s.mesh_ms))?;
        set("prepareMs", JsValue::from_f64(s.prepare_ms))?;
        set("uploadMs", JsValue::from_f64(s.upload_ms))?;
        set("encodeMs", JsValue::from_f64(s.encode_ms))?;
        set("uploadBytes", JsValue::from_f64(s.upload_bytes as f64))?;
        set("prims", JsValue::from_f64(s.prims as f64))?;
        set("verts", JsValue::from_f64(s.verts as f64))?;
        set("heapBytes", JsValue::from_f64(heap_bytes()))?;
        if let Some(i) = &r.info {
            set("backend", JsValue::from_str(i.backend))?;
            set("adapter", JsValue::from_str(&i.adapter))?;
            set("samples", JsValue::from_f64(f64::from(i.samples)))?;
        }
        set("gpu", JsValue::from_str(r.state()))?;
        if let Some(e) = &r.last_error {
            set("error", JsValue::from_str(e))?;
        }
        Ok(o.into())
    }

    /// The renderer's notes since the last call (GPU connected, lost, failed), oldest first.
    #[wasm_bindgen(js_name = takeNotes)]
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.facade.renderer.notes)
    }

    /// Destroy the GPU device (device-loss recovery tests).
    #[cfg(feature = "test-hooks")]
    #[wasm_bindgen(js_name = loseGpu)]
    pub fn lose_gpu(&self) {
        self.facade.renderer.lose_device();
    }

    /// Pump a running LISP routine once; the delta (`delta` message) when something changed.
    pub fn tick(&mut self) -> Result<JsValue, JsValue> {
        match self.facade.tick().0 {
            Some(delta) => to_js(&WorkerMessage::Delta { delta: Box::new(delta) }),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// The worker should keep calling [`Self::tick`].
    pub fn busy(&self) -> bool {
        self.facade.busy()
    }
}

fn post(scope: &DedicatedWorkerGlobalScope, msg: &JsValue) {
    let bytes = js_sys::Reflect::get(msg, &JsValue::from_str("bytes")).ok().filter(|b| b.is_instance_of::<js_sys::ArrayBuffer>());
    let r = match bytes {
        Some(b) => scope.post_message_with_transfer(msg, &js_sys::Array::of1(&b)),
        None => scope.post_message(msg),
    };
    if let Err(e) = r {
        web_sys::console::error_2(&JsValue::from_str("BidCad worker: postMessage failed"), &e);
    }
}

/// Say that the worker works and has not stopped, at most once in [`WORKING_MS`]: before a picture and in
/// the steps of long work.
fn say_working() {
    let now = crate::render::now_ms();
    if now - SAID_WORKING.with(Cell::get) < WORKING_MS {
        return;
    }
    SAID_WORKING.with(|t| t.set(now));
    if let (Some(scope), Ok(msg)) = (worker_scope(), to_js(&WorkerMessage::Working)) {
        post(&scope, &msg);
    }
}

fn post_error(scope: &DedicatedWorkerGlobalScope, message: &str) {
    if let Ok(msg) = to_js(&WorkerMessage::Log { level: bidcad_protocol::LogLevel::Error, message: message.to_string() }) {
        post(scope, &msg);
    }
}

/// Answer one message from the main thread.
fn on_message(scope: &DedicatedWorkerGlobalScope, engine: &Rc<RefCell<Engine>>, data: JsValue) {
    let Ok(mut e) = engine.try_borrow_mut() else {
        post_error(scope, "the engine is busy");
        return;
    };
    let kind = js_sys::Reflect::get(&data, &JsValue::from_str("type")).ok().and_then(|v| v.as_string());
    if kind.as_deref() == Some("canvas") {
        match js_sys::Reflect::get(&data, &JsValue::from_str("canvas")).ok().and_then(|c| c.dyn_into::<web_sys::OffscreenCanvas>().ok()) {
            Some(c) => {
                let field = |k: &str| js_sys::Reflect::get(&data, &JsValue::from_str(k)).ok();
                let choice = crate::render::backend_choice(field("gpu").and_then(|v| v.as_string()).as_deref());
                let msaa = field("msaa");
                let msaa = crate::render::msaa_wanted(msaa.as_ref().and_then(JsValue::as_f64), msaa.as_ref().and_then(JsValue::as_bool));
                e.facade.renderer.configure(choice, msaa);
                e.attach_canvas(c);
            }
            None => post_error(scope, "a `canvas` message without an OffscreenCanvas"),
        }
        post_notes(scope, &mut e);
        let wants = e.wants_frame();
        drop(e);
        start_poll_timer(scope, engine);
        if wants {
            schedule_frame(scope, engine);
        }
        return;
    }
    if kind.as_deref() == Some("picture") {
        let field = |k: &str| js_sys::Reflect::get(&data, &JsValue::from_str(k)).ok();
        let image = field("image").and_then(|i| i.dyn_into::<web_sys::ImageBitmap>().ok());
        let turn = field("turn").and_then(|v| v.as_f64()).filter(|t| (0.0..=f64::from(u32::MAX)).contains(t));
        if let (Some(image), Some(turn)) = (image, turn) {
            e.facade.show_picture(bidcad_render_gpu::view3d::Picture3d::Bitmap(image), turn as u32);
        }
        let wants = e.wants_frame();
        drop(e);
        if wants {
            schedule_frame(scope, engine);
        }
        return;
    }
    let bytes = js_sys::Reflect::get(&data, &JsValue::from_str("bytes"))
        .ok()
        .and_then(|b| b.dyn_into::<js_sys::ArrayBuffer>().ok())
        .map(|b| js_sys::Uint8Array::new(&b).to_vec());
    let answer = e.request(data, bytes);
    // An answer ends what was said before it: the next picture says so again.
    SAID_WORKING.with(|t| t.set(f64::NEG_INFINITY));
    match answer {
        Ok(msg) => post(scope, &msg),
        Err(err) => post_error(scope, &format!("could not encode the response: {err:?}")),
    }
    if let Ok(files) = e.take_deliveries() {
        for f in files.iter() {
            post(scope, &f);
        }
    }
    post_notes(scope, &mut e);
    let busy = e.busy();
    let wants = e.wants_frame();
    drop(e);
    if busy {
        schedule_tick(scope.clone(), engine.clone());
    }
    if wants {
        schedule_frame(scope, engine);
    }
}

/// Post the renderer's notes (GPU connected, lost, failed) to the main thread's log, and its
/// connection changes as `gpu` events.
fn post_notes(scope: &DedicatedWorkerGlobalScope, e: &mut Engine) {
    for n in std::mem::take(&mut e.facade.renderer.notes) {
        let level = if n.contains("lost") || n.contains("failed") { bidcad_protocol::LogLevel::Warn } else { bidcad_protocol::LogLevel::Info };
        if let Ok(msg) = to_js(&WorkerMessage::Log { level, message: n }) {
            post(scope, &msg);
        }
    }
    for g in std::mem::take(&mut e.facade.renderer.events) {
        if let Ok(msg) = to_js(&WorkerMessage::Gpu(g)) {
            post(scope, &msg);
        }
    }
}

/// Post what the last frame changed in the 3D view: its camera, and its state.
fn post_view3d(scope: &DedicatedWorkerGlobalScope, e: &mut Engine) {
    let (camera, delta) = e.facade.after_frame();
    let messages = camera.map(WorkerMessage::Camera3d).into_iter().chain(delta.map(|d| WorkerMessage::Delta { delta: Box::new(d) }));
    for m in messages {
        if let Ok(msg) = to_js(&m) {
            post(scope, &msg);
        }
    }
}

/// Post a `frame` event when frames were drawn since the last one.
fn post_frame_stats(scope: &DedicatedWorkerGlobalScope, e: &Engine) {
    let stats = &e.facade.renderer.scene.stats;
    let frames = stats.frames + e.facade.view3d.frames;
    if frames == POSTED_FRAMES.with(Cell::get) {
        return;
    }
    POSTED_FRAMES.with(|f| f.set(frames));
    let stats = bidcad_protocol::FrameStats {
        frames: frames as f64,
        view3d: e.facade.view3d.frame_stats(),
        ..crate::render::frame_stats(stats, heap_bytes())
    };
    if let Ok(msg) = to_js(&WorkerMessage::Frame(stats)) {
        post(scope, &msg);
    }
}

/// Draw on the next animation frame (once, however many messages ask), and keep drawing while
/// the renderer wants frames.
fn schedule_frame(scope: &DedicatedWorkerGlobalScope, engine: &Rc<RefCell<Engine>>) {
    if FRAME_PENDING.with(|f| f.replace(true)) {
        return;
    }
    let (s2, e2) = (scope.clone(), engine.clone());
    let cb = Closure::once_into_js(move |now: JsValue| {
        FRAME_PENDING.with(|f| f.set(false));
        let now = now.as_f64().filter(|t| t.is_finite()).unwrap_or_else(crate::render::now_ms);
        let again = match e2.try_borrow_mut() {
            Ok(mut e) => {
                say_working();
                e.facade.frame(now);
                post_notes(&s2, &mut e);
                post_view3d(&s2, &mut e);
                e.wants_frame()
            }
            // A request is being answered: try on the next frame.
            Err(_) => true,
        };
        if again {
            schedule_frame(&s2, &e2);
        }
    });
    if scope.request_animation_frame(cb.unchecked_ref()).is_err() {
        let _ = scope.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 16);
    }
}

/// The slow timer: moves on a renderer that waits for its GPU (retry delays, a lost device).
fn start_poll_timer(scope: &DedicatedWorkerGlobalScope, engine: &Rc<RefCell<Engine>>) {
    if POLL_TIMER.with(|t| t.replace(true)) {
        return;
    }
    let (s2, e2) = (scope.clone(), Rc::downgrade(engine));
    let tick = Closure::<dyn FnMut()>::new(move || {
        let Some(engine) = e2.upgrade() else { return };
        if let Ok(e) = engine.try_borrow() {
            post_frame_stats(&s2, &e);
        }
        let due = engine.try_borrow().is_ok_and(|e| e.facade.renderer.needs_poll() || e.facade.renderer.lost_pending() || e.wants_frame());
        if due {
            if let Ok(mut e) = engine.try_borrow_mut() {
                say_working();
                e.facade.frame(crate::render::now_ms());
                post_notes(&s2, &mut e);
                post_view3d(&s2, &mut e);
            }
            schedule_frame(&s2, &engine);
        }
    });
    if scope.set_interval_with_callback_and_timeout_and_arguments_0(tick.as_ref().unchecked_ref(), GPU_POLL_MS).is_ok() {
        // The timer lives as long as the worker.
        tick.forget();
    }
}

/// Pump LISP on the next animation frame while it runs.
fn schedule_tick(scope: DedicatedWorkerGlobalScope, engine: Rc<RefCell<Engine>>) {
    let s2 = scope.clone();
    let cb = Closure::once_into_js(move || {
        let Ok(mut e) = engine.try_borrow_mut() else { return };
        if let Ok(d) = e.tick()
            && !d.is_undefined()
        {
            post(&s2, &d);
        }
        let busy = e.busy();
        drop(e);
        if busy {
            schedule_tick(s2, engine);
        }
    });
    if scope.request_animation_frame(cb.unchecked_ref()).is_err() {
        let _ = scope.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 16);
    }
}

/// The worker entry: create the engine, answer messages, and post `ready`. `stop`: memory shared with the page (one
/// number), through which it stops a command that takes long; without it such a command goes on to its end.
#[wasm_bindgen(js_name = startWorker)]
pub fn start_worker(stop: Option<js_sys::SharedArrayBuffer>) -> Result<(), JsValue> {
    let scope = worker_scope().ok_or_else(|| JsValue::from_str("startWorker must run in a dedicated worker"))?;
    bidcad_scene::alive::hear(say_working);
    let engine = Rc::new(RefCell::new(Engine::new()));
    let s2 = scope.clone();
    if let Ok(e) = engine.try_borrow() {
        e.facade.view3d.loading.listen(Box::new(move |loading| {
            if let Ok(msg) = to_js(&WorkerMessage::Loading { loading }) {
                post(&s2, &msg);
            }
        }));
        if let Some(memory) = stop {
            let flag = js_sys::Int32Array::new(&memory);
            e.facade.view3d.loading.stopped_by(Box::new(move || js_sys::Atomics::load(&flag, 0).map_or(0, i32::cast_unsigned)));
        }
    }
    let s2 = scope.clone();
    let on = Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| on_message(&s2, &engine, ev.data()));
    scope.set_onmessage(Some(on.as_ref().unchecked_ref()));
    // The handler lives as long as the worker.
    on.forget();
    let hello = Facade::<GpuRenderer>::hello();
    let ready = to_js(&WorkerMessage::Ready {
        protocol_version: hello.protocol_version,
        engine_version: hello.engine_version,
        test_hooks: hello.test_hooks,
    })?;
    post(&scope, &ready);
    Ok(())
}
