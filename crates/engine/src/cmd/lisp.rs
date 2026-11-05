//! LISP commands: APPLOAD loads a `.lsp` file; `lisp` evaluates LISP for programmatic
//! callers (scripts, the control channel, MCP, the CLI).

use serde_json::{Value, json};

use super::{bad, str_param};
use crate::lisp::value::{Value as Lv, to_text};
use crate::{Accept, CommandSpec, EngineError, Input, Interactive, Prompt, Result, Session, Step};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("appload", "Load Application...", run_appload)
            .menu(&["Tools", "Load Application..."])
            .alias(&["ap"])
            .params("{path: .lsp file} | {name, data: base64 | text} → {value?, error?}")
            .noundo()
            .interactive(|_| Ok(Box::new(ApploadM))),
        CommandSpec::new("lisp", "Evaluate LISP", run_lisp).interactive(|_| crate::ask::factory("lisp"))
            .params(
                "{code: LISP source, inputs?: [answers to get… calls: numbers, strings, [x,y] points]} → {value (printed as prin1), output: lines printed, error?}",
            )
            .noundo(),
        // The drawing edits of LISP's entity-list functions, as commands: the routine calls
        // them so each edit is a replayable record ([`crate::track`]) and part of the routine's
        // undo step. Entities are given in the engine's own JSON form, already decoded from the
        // entity list, so a replay does not need the DXF codec.
        CommandSpec::new("lisp.entmake", "Make Entity", run_entmake).interactive(|_| crate::ask::factory("lisp.entmake")).params("{common, kind, space?: \"model\" | {paper: layout}} → {handle}"),
        CommandSpec::new("lisp.entmod", "Modify Entity", run_entmod).interactive(|_| crate::ask::factory("lisp.entmod")).params("{handle, common, kind (same type as the entity)} → {handle}"),
        CommandSpec::new("lisp.entdel", "Delete Entity", run_entdel).interactive(|_| crate::ask::factory("lisp.entdel"))
            .params("{handle} | {restore: {entity: {handle, common, kind}, space}} (bring back an entity deleted before) → {handle}"),
    ]
}

/// The entity's common properties and kind from `{common, kind}`. An unknown (proxy) kind is
/// refused: it can't be made, as the entity list functions can't make it.
fn entity_parts(cmd: &str, p: &Value) -> Result<(bidcad_doc::Common, bidcad_doc::EntityKind)> {
    let common = match p.get("common") {
        None | Some(Value::Null) => bidcad_doc::Common::default(),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("`common`: {e}")))?,
    };
    let kind: bidcad_doc::EntityKind = serde_json::from_value(p.get("kind").cloned().unwrap_or(Value::Null))
        .map_err(|e| bad(cmd, format!("`kind` (an entity) is required: {e}")))?;
    if matches!(kind, bidcad_doc::EntityKind::Unknown(_)) {
        return Err(bad(cmd, "this entity type can't be made"));
    }
    Ok((common, kind))
}

fn space_param(cmd: &str, s: &Session, p: &Value) -> Result<bidcad_doc::Space> {
    match p.get("space") {
        None | Some(Value::Null) => Ok(s.space()),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("`space`: {e}"))),
    }
}

fn handle_req(cmd: &str, p: &Value) -> Result<bidcad_doc::Handle> {
    super::curves::handle_param(p, "handle").ok_or_else(|| bad(cmd, "`handle` (an object handle such as \"1A\") is required"))
}

fn run_entmake(s: &mut Session, p: &Value) -> Result<Value> {
    let (common, kind) = entity_parts("lisp.entmake", p)?;
    let space = space_param("lisp.entmake", s, p)?;
    // Validate before touching the drawing: a failed command leaves it (and undo) alone.
    if s.doc()?.space(&space).is_none() {
        return Err(bad("lisp.entmake", format!("no such space {space:?}")));
    }
    let d = s.doc_mut()?;
    // A layer the list names that doesn't exist yet is created.
    d.ensure_layer(&common.layer);
    let h = d.add(&space, common, kind)?;
    Ok(json!({ "handle": h.hex() }))
}

fn run_entmod(s: &mut Session, p: &Value) -> Result<Value> {
    let h = handle_req("lisp.entmod", p)?;
    let (common, kind) = entity_parts("lisp.entmod", p)?;
    let Some(old) = s.doc()?.entity(h) else { return Err(bad("lisp.entmod", format!("no object with handle {}", h.hex()))) };
    // An entity list changes an entity, never its type.
    if old.kind.dxf_name() != kind.dxf_name() {
        return Err(bad("lisp.entmod", format!("an entity list can't change a {} into a {}", old.kind.dxf_name(), kind.dxf_name())));
    }
    let d = s.doc_mut()?;
    d.ensure_layer(&common.layer);
    d.modify_entity(h, |e| {
        e.common = common;
        e.kind = kind;
    })?;
    Ok(json!({ "handle": h.hex() }))
}

fn run_entdel(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(r) = p.get("restore").filter(|v| !v.is_null()) {
        let e: bidcad_doc::Entity = serde_json::from_value(r.get("entity").cloned().unwrap_or(Value::Null))
            .map_err(|e| bad("lisp.entdel", format!("`restore.entity`: {e}")))?;
        let space: bidcad_doc::Space = serde_json::from_value(r.get("space").cloned().unwrap_or(Value::Null))
            .map_err(|e| bad("lisp.entdel", format!("`restore.space`: {e}")))?;
        if matches!(e.kind, bidcad_doc::EntityKind::Unknown(_)) || e.handle.0 == 0 {
            return Err(bad("lisp.entdel", "this entity can't be brought back"));
        }
        let d = s.doc()?;
        if d.entity(e.handle).is_some() {
            return Err(bad("lisp.entdel", format!("an object with handle {} already exists", e.handle.hex())));
        }
        if d.space(&space).is_none() {
            return Err(bad("lisp.entdel", format!("no such space {space:?}")));
        }
        let h = e.handle;
        let d = s.doc_mut()?;
        d.ensure_layer(&e.common.layer);
        let Some(store) = d.space_mut(&space) else { return Err(bad("lisp.entdel", format!("no such space {space:?}"))) };
        store.push(e);
        d.bump_handseed(h);
        return Ok(json!({ "handle": h.hex() }));
    }
    let h = handle_req("lisp.entdel", p)?;
    if s.doc()?.entity(h).is_none() {
        return Err(bad("lisp.entdel", format!("no object with handle {}", h.hex())));
    }
    if s.doc_mut()?.remove_entity(h).is_none() {
        return Err(bad("lisp.entdel", format!("no object with handle {}", h.hex())));
    }
    Ok(json!({ "handle": h.hex() }))
}

/// The text of a LISP file from `{path}` or `{name, data | text}`, and its name.
fn source(vfs: &crate::vfs::Vfs, p: &Value) -> Result<(String, String)> {
    if let Some(text) = str_param(p, "text") {
        return Ok((str_param(p, "name").unwrap_or("untitled.lsp").to_string(), text.to_string()));
    }
    if let Some(data) = str_param(p, "data") {
        let bytes = super::file::base64_decode(data).ok_or_else(|| bad("appload", "invalid base64"))?;
        return Ok((str_param(p, "name").unwrap_or("untitled.lsp").to_string(), String::from_utf8_lossy(&bytes).into_owned()));
    }
    let path = str_param(p, "path").ok_or_else(|| bad("appload", "`path`, or `name` with `data` (base64) or `text`, is required"))?;
    let text = crate::lisp::builtins::read_text_file(vfs, path).ok_or_else(|| bad("appload", format!("{path}: can't read the file")))?;
    Ok((path.to_string(), text))
}

/// The result of a blocking LISP run as JSON, with the lines it printed.
fn report(s: &Session, from_log: usize, r: Option<std::result::Result<Lv, String>>) -> Value {
    let output: Vec<String> = s.log.get(from_log..).map(|l| l.to_vec()).unwrap_or_default();
    match r {
        Some(Ok(v)) => json!({ "value": to_text(&v, true), "output": output }),
        Some(Err(e)) => json!({ "error": e, "output": output }),
        None => json!({ "output": output }),
    }
}

fn run_appload(s: &mut Session, p: &Value) -> Result<Value> {
    let (name, text) = source(&s.vfs, p)?;
    let from = s.log.len();
    let r = s.lisp_load(&name, &text, true)?;
    Ok(report(s, from, r))
}

/// A JSON input as a LISP value: numbers, strings, `[x, y(, z)]` points, null for Enter.
fn input_value(v: &Value) -> Lv {
    match v {
        Value::Array(a) if a.len() >= 2 && a.iter().all(Value::is_number) => Lv::point(&a.iter().filter_map(Value::as_f64).collect::<Vec<_>>()),
        other => crate::lisp::drawing_from_json(other),
    }
}

fn run_lisp(s: &mut Session, p: &Value) -> Result<Value> {
    let code = str_param(p, "code").ok_or_else(|| bad("lisp", "`code` is required"))?;
    let inputs = p.get("inputs").and_then(Value::as_array).map(|a| a.iter().map(input_value).collect()).unwrap_or_default();
    let from = s.log.len();
    let r = s.lisp_eval(code, false, true, inputs).map_err(|e| match e {
        EngineError::Other(m) => bad("lisp", m),
        e => e,
    })?;
    Ok(report(s, from, r))
}

/// APPLOAD typed or chosen from the menu: asks for the file by name.
struct ApploadM;

impl Interactive for ApploadM {
    fn name(&self) -> &'static str {
        "APPLOAD"
    }
    fn prompt(&self, _: &Session) -> Prompt {
        Prompt::new("Enter name of LISP file to load", Accept::TEXT)
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if matches!(i, Input::Cancel | Input::Enter) {
            return Ok(Step::Cancel);
        }
        let Input::Text(t) = i else { return Ok(Step::Continue) };
        let path = t.trim().trim_matches('"').to_string();
        if path.is_empty() {
            return Ok(Step::Cancel);
        }
        match source(&s.vfs, &json!({ "path": path })) {
            Ok((name, text)) => {
                // The routine may wait for the user: it carries on after this command ends.
                if let Err(e) = s.lisp_load(&name, &text, false) {
                    s.echo(e.to_string());
                }
                Ok(Step::Done)
            }
            Err(EngineError::BadParams { msg, .. }) => {
                s.echo(msg);
                Ok(Step::Done)
            }
            Err(e) => Err(e),
        }
    }
}
