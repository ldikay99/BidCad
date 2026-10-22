//! The wasm-bindgen layer: the `Engine` class and the worker entry.
//!
//! The worker module (`packages/engine-client/src/worker.ts`) loads this module and calls
//! [`start_worker`]; from then on every message from the main thread is answered here:
//!
//! - `{ id, method, params, bytes? }`: a protocol request; the answer is posted as
//!   `{ type: "response", id, ok | err, delta, bytes? }` with `bytes` (an `ArrayBuffer`) in the
//!   transfer list;
//! - `{ type: "canvas", canvas }`: the drawing canvas as an `OffscreenCanvas` (transferred once),
//!   kept for the renderer.
//!
//! Files the engine delivers (SAVE, PLOT) follow the response as `{ type: "deliver", name, mime,
//! bytes }`. While an AutoLISP routine runs, the worker pumps it every animation frame and posts
//! `{ type: "delta", delta }` when something changed. A panic posts `{ type: "crash", message }`
//! before the trap (best effort).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Once;

use bidcad_protocol::{Envelope, ErrorInfo, Response, WorkerMessage};
use serde::Serialize;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

use crate::facade::Facade;
use crate::render::{NoopRenderer, Renderer};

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

/// Log panics to the console and tell the main thread before the instance traps.
fn install_panic_hook() {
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
    facade: Facade<NoopRenderer>,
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
        Engine { facade: Facade::default() }
    }

    /// `{ protocolVersion, engineVersion, testHooks }`.
    pub fn hello() -> Result<JsValue, JsValue> {
        to_js(&Facade::<NoopRenderer>::hello())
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
        let outcome = match serde_wasm_bindgen::from_value::<Envelope>(message.clone()) {
            Ok(env) => self.facade.handle(env.id, env.request, bytes.as_deref()),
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
        self.facade.renderer.canvas.is_some()
    }

    /// Pump a running AutoLISP routine once; the delta (`delta` message) when something changed.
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
            Some(c) => e.attach_canvas(c),
            None => post_error(scope, "a `canvas` message without an OffscreenCanvas"),
        }
        return;
    }
    let bytes = js_sys::Reflect::get(&data, &JsValue::from_str("bytes"))
        .ok()
        .and_then(|b| b.dyn_into::<js_sys::ArrayBuffer>().ok())
        .map(|b| js_sys::Uint8Array::new(&b).to_vec());
    match e.request(data, bytes) {
        Ok(msg) => post(scope, &msg),
        Err(err) => post_error(scope, &format!("could not encode the response: {err:?}")),
    }
    if let Ok(files) = e.take_deliveries() {
        for f in files.iter() {
            post(scope, &f);
        }
    }
    let busy = e.busy();
    drop(e);
    if busy {
        schedule_tick(scope.clone(), engine.clone());
    }
}

/// Pump AutoLISP on the next animation frame while it runs.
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

/// The worker entry: create the engine, answer messages, and post `ready`.
#[wasm_bindgen(js_name = startWorker)]
pub fn start_worker() -> Result<(), JsValue> {
    let scope = worker_scope().ok_or_else(|| JsValue::from_str("startWorker must run in a dedicated worker"))?;
    let engine = Rc::new(RefCell::new(Engine::new()));
    let s2 = scope.clone();
    let on = Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| on_message(&s2, &engine, ev.data()));
    scope.set_onmessage(Some(on.as_ref().unchecked_ref()));
    // The handler lives as long as the worker.
    on.forget();
    let hello = Facade::<NoopRenderer>::hello();
    let ready = to_js(&WorkerMessage::Ready {
        protocol_version: hello.protocol_version,
        engine_version: hello.engine_version,
        test_hooks: hello.test_hooks,
    })?;
    post(&scope, &ready);
    Ok(())
}
