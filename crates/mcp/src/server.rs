//! JSON-RPC 2.0 framing and the MCP lifecycle / tools / resources methods.

use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::backend::Backend;
use crate::render::{RenderWatch, watched};
use crate::tools::{call_tool, tool_definitions};

pub const PROTOCOL_VERSION: &str = "2025-06-18";
const SUPPORTED: &[&str] = &[PROTOCOL_VERSION, "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

const INSTRUCTIONS: &str = "BidCad is a 2D/3D CAD drafting app. For a 3D building use the model_* tools: \
model_help, then model_apply (dryRun first) or model_from_plan on an opened floor plan (model_storeys first when it has \
several floors), then model_check and model_render to look, correct what `findings`, `problems` and `advice` name, and model_export. For 2D drafting: coordinates are drawing units, \
y up. Fastest path: command_line with the usual CAD command-line syntax, e.g. `line 0,0 10,0 10,5 c`, `circle 5,2.5 1`, \
`rectang 0,0 4,3`, `offset 1` then pick, `zoom e`. Or execute with JSON (list_commands shows ids and params). \
Verify with inspect_drawing / query_entities and look with render.";

/// How long work that is already asked for may still run once the client has closed its end.
const GONE_GRACE: Duration = Duration::from_secs(30);
/// Most requests read ahead of the one being answered.
const QUEUE: usize = 1024;

/// What the reading side tells the side that answers.
#[derive(Default)]
struct Watched {
    /// The request being answered and its cancel flag.
    current: Mutex<Option<(Value, Arc<AtomicBool>)>>,
    /// Requests cancelled before their turn.
    cancelled: Mutex<Vec<Value>>,
    /// Set when the client is gone.
    deadline: Arc<RwLock<Option<Instant>>>,
}

impl Watched {
    /// Note a `notifications/cancelled` message.
    fn heard(&self, line: &str) {
        if !line.contains("notifications/cancelled") {
            return;
        }
        let Ok(msg) = serde_json::from_str::<Value>(line) else { return };
        if msg["method"] != "notifications/cancelled" {
            return;
        }
        let id = &msg["params"]["requestId"];
        // Held while the list changes, so that the request cannot start in between.
        let Ok(current) = self.current.lock() else { return };
        match current.as_ref() {
            Some((running, flag)) if running == id => flag.store(true, Ordering::Relaxed),
            _ => {
                if let Ok(mut list) = self.cancelled.lock() {
                    // Late notices of answered requests are dropped as new ones come.
                    if list.len() >= QUEUE {
                        list.remove(0);
                    }
                    list.push(id.clone());
                }
            }
        }
    }

    /// Make `id` the request being answered; its cancel flag, already set when it was cancelled
    /// before its turn.
    fn start(&self, id: Value) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut current) = self.current.lock() {
            if !id.is_null()
                && let Ok(mut list) = self.cancelled.lock()
                && let Some(at) = list.iter().position(|c| *c == id)
            {
                list.remove(at);
                cancel.store(true, Ordering::Relaxed);
            }
            *current = Some((id, cancel.clone()));
        }
        cancel
    }

    fn finished(&self) {
        if let Ok(mut current) = self.current.lock() {
            *current = None;
        }
    }
}

pub struct Server {
    backend: Box<dyn Backend>,
    initialized: bool,
}

fn response(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}
fn error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}})
}

impl Server {
    pub fn new(backend: Box<dyn Backend>) -> Self {
        Self { backend, initialized: false }
    }
    pub fn backend(&mut self) -> &mut dyn Backend {
        self.backend.as_mut()
    }
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Serve newline-delimited JSON-RPC until `input` closes (logs to stderr only).
    pub fn serve(&mut self, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
        for line in input.lines() {
            let line = line?;
            if let Some(reply) = self.handle_line(&line) {
                output.write_all(reply.as_bytes())?;
                output.write_all(b"\n")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    /// [`Server::serve`] that keeps reading while a tool runs, so that a render or a long command stops when the
    /// client cancels the request (`notifications/cancelled`), and soon after it closes the input.
    pub fn serve_watched(&mut self, input: impl BufRead + Send + 'static, mut output: impl Write) -> std::io::Result<()> {
        let watch = Arc::new(Watched::default());
        let (send, receive) = mpsc::sync_channel::<std::io::Result<String>>(QUEUE);
        let reader = watch.clone();
        std::thread::Builder::new().name("mcp-input".into()).spawn(move || {
            for line in input.lines() {
                if let Ok(line) = &line {
                    reader.heard(line);
                }
                let failed = line.is_err();
                if send.send(line).is_err() || failed {
                    break;
                }
            }
            if let Ok(mut d) = reader.deadline.write() {
                *d = Instant::now().checked_add(GONE_GRACE);
            }
        })?;
        for line in receive {
            let line = line?;
            let id = serde_json::from_str::<Value>(&line).ok().and_then(|m| m.get("id").cloned()).unwrap_or(Value::Null);
            let cancel = watch.start(id);
            // A request cancelled before its turn is not run.
            let reply = if cancel.load(Ordering::Relaxed) {
                None
            } else {
                let how = RenderWatch { cancel: Some(cancel.clone()), deadline: Some(watch.deadline.clone()), progress: None };
                watched(how, || self.handle_line(&line))
            };
            watch.finished();
            // A cancelled request gets no answer.
            if let Some(reply) = reply.filter(|_| !cancel.load(Ordering::Relaxed)) {
                output.write_all(reply.as_bytes())?;
                output.write_all(b"\n")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let reply = match serde_json::from_str::<Value>(line) {
            // JSON-RPC 2.0: an empty batch is one Invalid Request, not silence.
            Ok(Value::Array(batch)) if batch.is_empty() => Some(error(Value::Null, INVALID_REQUEST, "empty batch")),
            Ok(Value::Array(batch)) => {
                let replies: Vec<Value> = batch.into_iter().filter_map(|m| self.handle(m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(msg) => self.handle(msg),
            Err(e) => Some(error(Value::Null, PARSE_ERROR, format!("parse error: {e}"))),
        };
        reply.map(|r| r.to_string())
    }

    pub fn handle(&mut self, msg: Value) -> Option<Value> {
        let Value::Object(o) = &msg else { return Some(error(Value::Null, INVALID_REQUEST, "message must be an object")) };
        let id = o.get("id").cloned();
        let Some(method) = o.get("method").and_then(Value::as_str) else {
            if o.contains_key("result") || o.contains_key("error") {
                return None;
            }
            return Some(error(id.unwrap_or(Value::Null), INVALID_REQUEST, "missing `method`"));
        };
        let params = o.get("params").cloned().unwrap_or(Value::Null);
        let Some(id) = id else {
            if method == "notifications/initialized" {
                self.initialized = true;
            }
            return None;
        };
        Some(match self.request(method, &params) {
            Ok(r) => response(id, r),
            Err((code, m)) => error(id, code, m),
        })
    }

    fn request(&mut self, method: &str, params: &Value) -> Result<Value, (i64, String)> {
        match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL_VERSION);
                let version = if SUPPORTED.contains(&asked) { asked } else { PROTOCOL_VERSION };
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}, "resources": {"listChanged": false}},
                    "serverInfo": {"name": "bidcad", "title": "BidCad", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": format!("{INSTRUCTIONS} Backend: {}.", self.backend.describe()),
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(tool_definitions(self.backend.has_ui())),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).ok_or((INVALID_PARAMS, "missing tool `name`".to_string()))?;
                let args = params.get("arguments").unwrap_or(&Value::Null);
                call_tool(self.backend.as_mut(), name, args).map_err(|m| (INVALID_PARAMS, m))
            }
            "resources/list" => Ok(json!({"resources": [
                {"uri": "bidcad://drawing", "name": "Active drawing", "mimeType": "application/json"},
                {"uri": "bidcad://commands", "name": "Command catalog", "mimeType": "application/json"},
            ]})),
            "resources/read" => {
                let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
                let v = match uri {
                    "bidcad://drawing" => self.backend.call("drawing.inspect", json!({})),
                    "bidcad://commands" => self.backend.call("engine.commands", json!({})),
                    _ => return Err((-32002, format!("unknown resource `{uri}`"))),
                }
                .map_err(|e| (-32603, e))?;
                Ok(json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": v.to_string()}]}))
            }
            _ => Err((METHOD_NOT_FOUND, format!("method `{method}` not found"))),
        }
    }
}
