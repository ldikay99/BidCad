//! P5.9: the command registry walk. Every command a person or an AI can reach (typing it, a menu
//! item, a toolbar button, a shortcut, an alias, the JSON form) is exercised on a small fixture
//! drawing, so nothing reachable is broken: it starts or completes, cancelling it leaves no trace,
//! its JSON form refuses missing parameters with a plain error, a documented example succeeds as
//! one undo step, and the registry metadata (aliases, menus, shortcuts, help) is consistent and
//! English. The coverage report is `docs/commands-coverage.md`
//! (`BIDCAD_WRITE_COVERAGE=1 scripts/test-scope.sh rust bidcad-engine registry_walk` rewrites it).
//!
//! Real command bugs found by the walk are listed in `KNOWN_GAPS` (one line each, with the
//! symptom); the walk stays green on them, and fails when one of them is fixed (so the list
//! shrinks) or when a new problem appears.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use bidcad_engine::cmd::{CommandSpec, command_specs, find_command, resolve_alias};
use bidcad_engine::record::{Record, Whole};
use bidcad_engine::{EngineError, Input, Session};
use bidcad_geom::Vec2;
use serde_json::{Value, json};

use super::registry_walk_examples::{EXAMPLES, KNOWN_GAPS, NO_EXAMPLE_YET};

/// The fixture: a small drawing, and the extra objects an example asks for by name.
struct Fixture {
    session: Session,
    tokens: BTreeMap<String, String>,
    /// A directory for the commands that write or read real files; removed when the fixture drops.
    dir: Option<crate::support::TempDir>,
}

impl Fixture {
    /// A drawing with layers 0, A and B; a line and a polyline on A, a circle and a text on B.
    /// Nothing is selected and nothing is running.
    fn new() -> Fixture {
        let mut f = Fixture { session: Session::new(), tokens: BTreeMap::new(), dir: None };
        f.make("layer.new", json!({"name": "A"}));
        f.make("layer.new", json!({"name": "B"}));
        f.make("layer.current", json!({"name": "A"}));
        f.record("LINE", "line", json!({"points": [[0, 0], [10, 0]]}));
        f.record("PLINE", "pline", json!({"points": [[0, 5], [10, 5], [10, 10]]}));
        f.make("layer.current", json!({"name": "B"}));
        f.record("CIRCLE", "circle", json!({"center": [5, 5], "radius": 3}));
        f.record("TEXT", "text", json!({"at": [1, 12], "height": 2, "text": "Fixture"}));
        f.make("layer.current", json!({"name": "0"}));
        f.session.set_selection(Vec::new());
        f
    }

    /// Runs a fixture command; a failure is a bug of the fixture, not of the command under test.
    fn make(&mut self, id: &str, p: Value) -> Value {
        self.session.execute(id, &p).unwrap_or_else(|e| panic!("fixture {id} {p}: {e}"))
    }

    fn record(&mut self, token: &str, id: &str, p: Value) -> String {
        let v = self.make(id, p);
        let h = v["handle"].as_str().or_else(|| v["handles"][0].as_str()).or_else(|| v["name"].as_str()).map(str::to_string);
        let h = h.unwrap_or_else(|| panic!("fixture {id} returns no handle: {v}"));
        self.tokens.insert(token.to_string(), h.clone());
        h
    }

    /// The bytes of a small drawing made elsewhere (a line), for the commands that read files.
    fn foreign_drawing(&self) -> Vec<u8> {
        use bidcad_engine::doc::geom::Vec3;
        use bidcad_engine::doc::{Drawing, Entity, EntityKind, Line};
        let mut d = Drawing::new_metric();
        d.layers.push(bidcad_engine::doc::Layer { name: "L1".into(), ..Default::default() });
        let h = d.new_handle();
        d.model.push(Entity::new(h, EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(3.0, 3.0, 0.0) })));
        bidcad_io::write(&d, "in.dxf").unwrap_or_default()
    }

    /// The handle (or name) behind `$TOKEN`, making the object the first time it is asked for.
    fn token(&mut self, token: &str) -> String {
        if let Some(h) = self.tokens.get(token) {
            return h.clone();
        }
        let h = match token {
            "LINE2" => self.record(token, "line", json!({"points": [[5, -5], [5, -1]]})),
            "LINE3" => self.record(token, "line", json!({"points": [[20, 5], [30, 8]]})),
            "LINE4" => self.record(token, "line", json!({"points": [[0, 2], [10, 2]]})),
            // A corner (HL and VL meet at 0,-30) and a diagonal closing a triangle with them.
            "HL" => self.record(token, "line", json!({"points": [[0, -30], [10, -30]]})),
            "VL" => self.record(token, "line", json!({"points": [[0, -30], [0, -20]]})),
            "DIAG" => self.record(token, "line", json!({"points": [[0, -20], [10, -30]]})),
            "EDGE" => self.record(token, "line", json!({"points": [[15, -5], [15, 5]]})),
            "CUT" => self.record(token, "line", json!({"points": [[5, -5], [5, 5]]})),
            "CIRCLE2" => self.record(token, "circle", json!({"center": [8, 5], "radius": 3})),
            "ARC" => self.record(token, "arc", json!({"center": [20, 0], "radius": 3, "start": 0, "end": 90})),
            "MTEXT" => self.record(token, "mtext", json!({"at": [20, 20], "text": "Note", "height": 2})),
            "SPLINE" => self.record(token, "spline", json!({"fit": [[0, 20], [3, 24], [6, 20], [9, 24]]})),
            "MLINE" => self.record(token, "mline", json!({"points": [[0, 40], [10, 40]]})),
            "MLEADER" => self.record(token, "mleader", json!({"points": [[0, 50], [5, 55]], "text": "A"})),
            "TABLE" => self.record(token, "table", json!({"at": [0, 60], "rows": 3, "cols": 3})),
            "MTABLE" => {
                let h = self.record(token, "table", json!({"at": [0, 80], "rows": 3, "cols": 3}));
                self.make("table.merge", json!({"handle": h, "row": 1, "col": 0, "rows": 1, "cols": 2}));
                h
            }
            "DIM" => self.record(token, "dimlinear", json!({"p1": [0, 0], "p2": [10, 0], "at": [5, -4]})),
            "DIM2" => self.record(token, "dimlinear", json!({"p1": [0, 0], "p2": [10, 0], "at": [5, -8]})),
            "HATCH" => self.record(token, "hatch", json!({"points": [[5, 5]]})),
            "RECT1" => self.record(token, "rectang", json!({"p1": [40, 0], "p2": [50, 10]})),
            "RECT2" => self.record(token, "rectang", json!({"p1": [42, 2], "p2": [48, 8]})),
            "REGION1" | "REGION2" => {
                let r = self.token(if token == "REGION1" { "RECT1" } else { "RECT2" });
                self.make("region", json!({"handles": [r]}));
                // REGION reports a count, not handles: the new region is the newest object.
                let newest = self.session.doc().ok().and_then(|d| d.model.iter().map(|e| e.handle).max_by_key(|h| h.0)).map(|h| h.hex());
                let h = newest.unwrap_or_else(|| panic!("fixture region made nothing"));
                self.tokens.insert(token.to_string(), h.clone());
                h
            }
            "ARRAY" => {
                self.record(token, "arraypolar", json!({"handles": [self.tokens["LINE"]], "center": [30, 30], "count": 4, "associative": true}))
            }
            "BLOCKDEF" => {
                let src = self.make("line", json!({"points": [[60, 0], [61, 0]]}));
                let h = src["handle"].as_str().or_else(|| src["handles"][0].as_str()).unwrap_or_default().to_string();
                self.make("block", json!({"name": "B1", "base": [60, 0], "handles": [h], "keep": "delete"}));
                self.tokens.insert(token.to_string(), "B1".into());
                "B1".into()
            }
            "BLOCKREF" => {
                self.token("BLOCKDEF");
                self.record(token, "insert", json!({"name": "B1", "at": [70, 0]}))
            }
            // A reference to a dynamic block (the io tests' DOOR, with grips: Width's end grip is
            // node 2): the drawing that has it is opened and becomes the active one, so an
            // example naming it names no other fixture object.
            "DYNREF" => {
                self.session.open_drawing(crate::support::door_drawing(|src| src), "door", None);
                self.record(token, "insert", json!({"name": "Door", "at": [100, 0]}))
            }
            "GROUP" => {
                let (a, b) = (self.tokens["LINE"].clone(), self.tokens["PLINE"].clone());
                self.make("-group", json!({"option": "create", "name": "G1", "handles": [a, b]}));
                self.tokens.insert(token.to_string(), "G1".into());
                "G1".into()
            }
            // Multileaders with block content (block B1).
            "MLB1" | "MLB2" => {
                self.token("BLOCKDEF");
                let x = if token == "MLB1" { 0 } else { 10 };
                self.record(token, "mleader", json!({"points": [[x, 100], [x + 5, 105]], "block": "B1"}))
            }
            "MLINE2" => self.record(token, "mline", json!({"points": [[5, 35], [5, 45]]})),
            "MLEADER2" => self.record(token, "mleader", json!({"points": [[10, 50], [15, 55]], "text": "B"})),
            "MLEADERX" => {
                let h = self.token("MLEADER");
                self.make("mleaderedit.add", json!({"handle": h, "points": [[8, 8]]}));
                h
            }
            // Files in the session's virtual file system: a drawing, a table, a script, a LISP file.
            "DXF" | "CSV" | "SCR" | "LSP" => {
                let (path, bytes) = match token {
                    "DXF" => ("walk/in.dxf", self.foreign_drawing()),
                    "CSV" => ("walk/t.csv", b"a,b\n1,2\n".to_vec()),
                    "SCR" => ("walk/t.scr", b"line 0,0 5,5 \n".to_vec()),
                    _ => ("walk/t.lsp", b"(defun c:zz () 1)".to_vec()),
                };
                self.session.vfs.put(path, bytes).unwrap_or_else(|e| panic!("fixture file {path}: {e:?}"));
                self.tokens.insert(token.to_string(), path.into());
                path.into()
            }
            // A directory on disk (`$TMP`) and a drawing file in it (`$DISKDXF`), for the commands
            // that write or read files by their real path.
            "TMP" => {
                let dir = crate::support::TempDir::new("walk");
                let path = dir.path().to_string_lossy().into_owned();
                self.dir = Some(dir);
                self.tokens.insert(token.to_string(), path.clone());
                path
            }
            "DISKDXF" => {
                let dir = self.token("TMP");
                let path = format!("{dir}/in.dxf");
                std::fs::write(&path, self.foreign_drawing()).unwrap_or_else(|e| panic!("fixture file {path}: {e}"));
                self.tokens.insert(token.to_string(), path.clone());
                path
            }
            "FRAME" => self.record(token, "rectang", json!({"p1": [200, 200], "p2": [410, 497]})),
            "XREF" => {
                let path = self.token("DISKDXF");
                let v = self.make("xattach", json!({"path": path, "at": [100, 0]}));
                let name = v["name"].as_str().unwrap_or("in").to_string();
                self.tokens.insert(token.to_string(), name.clone());
                name
            }
            "COMPARED" => {
                let path = self.token("DXF");
                self.make("compare", json!({"path": path}));
                self.tokens.insert(token.to_string(), "compared".into());
                "compared".into()
            }
            // The entity JSON LISP's ENTMAKE and ENTMOD take, from the fixture's first object.
            "ENTKIND" | "ENTCOMMON" => {
                let first = self.session.doc().ok().and_then(|d| d.model.iter().next().cloned());
                let e = first.unwrap_or_else(|| panic!("fixture has no entity"));
                let (kind, common) = (serde_json::to_string(&e.kind).unwrap_or_default(), serde_json::to_string(&e.common).unwrap_or_default());
                self.tokens.insert("ENTKIND".into(), kind.clone());
                self.tokens.insert("ENTCOMMON".into(), common.clone());
                if token == "ENTKIND" { kind } else { common }
            }
            "TILES" => {
                self.make("-vports", json!({"option": "2", "arrangement": "vertical"}));
                self.tokens.insert(token.to_string(), "tiles".into());
                "tiles".into()
            }
            // Paper space with one viewport; VPMODEL also enters model space through it.
            "LAYOUT1" => {
                self.make("layout.set", json!({"name": "Layout1"}));
                self.tokens.insert(token.to_string(), "Layout1".into());
                "Layout1".into()
            }
            "VP" | "VPMODEL" => {
                self.token("LAYOUT1");
                let v = self.make("mview", json!({"p1": [10, 10], "p2": [100, 80]}));
                let h = v["handle"]
                    .as_str()
                    .or_else(|| v["handles"][0].as_str())
                    .or_else(|| v["viewports"][0].as_str())
                    .unwrap_or_else(|| panic!("mview returns no viewport: {v}"))
                    .to_string();
                self.tokens.insert("VP".into(), h.clone());
                if token == "VPMODEL" {
                    self.make("mspace", json!({"handle": h}));
                    self.tokens.insert("VPMODEL".into(), h.clone());
                }
                h
            }
            "DSTYLE" => {
                self.make("dimstyle", json!({"name": "Walk"}));
                self.make("dimstyle.current", json!({"name": "Standard"}));
                self.tokens.insert(token.to_string(), "Walk".into());
                "Walk".into()
            }
            "TSTYLE" => {
                self.make("style", json!({"name": "WalkT"}));
                self.make("style.current", json!({"name": "Standard"}));
                self.tokens.insert(token.to_string(), "WalkT".into());
                "WalkT".into()
            }
            "LAYERC" => {
                self.make("layer.new", json!({"name": "C"}));
                self.tokens.insert(token.to_string(), "C".into());
                "C".into()
            }
            "LSTATE" => {
                self.make("layerstate.save", json!({"name": "S1"}));
                self.tokens.insert(token.to_string(), "S1".into());
                "S1".into()
            }
            // 3D objects.
            "BOX3" => self.record(token, "box", json!({"at": [300, 0, 0], "size": [20, 20, 20]})),
            "BOX4" => self.record(token, "box", json!({"at": [310, 10, 0], "size": [20, 20, 20]})),
            "WALL3" => self.record(token, "wall", json!({"points": [[0, 200], [200, 200]], "thickness": 8, "height": 100})),
            // A tour past a wall.
            "TOUR3" => {
                self.token("WALL3");
                let stops = json!([{"from": [0, 0, 60], "to": [100, 200, 60], "seconds": 2}, {"from": [200, 0, 60], "to": [100, 200, 60]}]);
                self.record(token, "model3d.tour.new", json!({"name": "Past the wall", "stops": stops}))
            }
            // The two faces of the walls round a room.
            "PLAN3" => {
                self.make("rectang", json!({"p1": [2000, 0], "p2": [2260, 210]}));
                self.make("rectang", json!({"p1": [2006, 6], "p2": [2254, 204]}));
                self.tokens.insert(token.to_string(), "plan".into());
                "plan".into()
            }
            // A plan that changed after its model was made.
            "MODEL3" => {
                self.token("PLAN3");
                let area = json!([[1990, -10], [2270, 220]]);
                self.make("model3d.fromplan", json!({"units": "in", "wallHeight": 100, "roof": "none", "window": area, "layers": {"*": "wall"}}));
                self.make("stretch", json!({"window": [[2200, -10], [2270, 220]], "delta": [5, 0]}));
                self.tokens.insert(token.to_string(), "model".into());
                "model".into()
            }
            // Two plans whose storeys the drawing keeps.
            "STOREYS3" => {
                self.token("PLAN3");
                self.make("rectang", json!({"p1": [2600, 0], "p2": [2860, 210]}));
                self.make("rectang", json!({"p1": [2606, 6], "p2": [2854, 204]}));
                let area = json!([[1990, -10], [2870, 220]]);
                self.make("model3d.storeys.propose", json!({"window": area, "layers": {"*": "wall"}}));
                self.tokens.insert(token.to_string(), "storeys".into());
                "storeys".into()
            }
            // A finding that somebody dismissed.
            "DISMISSED3" => {
                self.token("MODEL3");
                self.make("model3d.check.dismiss", json!({"finding": "outdated", "reason": "The plan is not finished"}));
                self.tokens.insert(token.to_string(), "outdated".into());
                "outdated".into()
            }
            "DOORWALL" => {
                let h = self.record(token, "wall", json!({"points": [[0, 200], [200, 200]], "thickness": 8, "height": 100}));
                self.make("door", json!({"wall": h, "offset": 50, "width": 36, "height": 80}));
                h
            }
            "CAM3" => self.record(token, "camera", json!({"from": [0, -200, 60], "to": [0, 0, 40]})),
            "THICK" => {
                let h = self.token("RECT1");
                if let Ok(d) = self.session.doc_mut() {
                    let h = d.model.iter().map(|e| e.handle).find(|x| x.hex() == h);
                    h.map(|h| d.modify_entity(h, |e| e.common.thickness = 5.0));
                }
                h
            }
            "MAT3" => {
                self.make("material.new", json!({"name": "Walk paint", "color": "#336699", "layers": ["dust", "wear"]}));
                self.tokens.insert(token.to_string(), "Walk paint".into());
                "Walk paint".into()
            }
            "PICTURE3" => {
                self.make("picture.add", json!({"name": "Walk poster", "data": crate::picture_files::PNG}));
                self.tokens.insert(token.to_string(), "Walk poster".into());
                "Walk poster".into()
            }
            "LEVEL3" => {
                self.make("level.new", json!({"name": "Upper", "elevation": 0, "height": 100, "current": false}));
                self.tokens.insert(token.to_string(), "Upper".into());
                "Upper".into()
            }
            "COMPONENT" => {
                let v = self.make("model3d.components", json!({}));
                let id = v["components"][0]["id"].as_str().unwrap_or_else(|| panic!("no components: {v}")).to_string();
                self.tokens.insert(token.to_string(), id.clone());
                id
            }
            "STL3" => {
                let corner = |p: [i32; 3]| format!("vertex {} {} {}\n", p[0], p[1], p[2]);
                let facet = |a, b, c| format!("facet normal 0 0 0\nouter loop\n{}{}{}endloop\nendfacet\n", corner(a), corner(b), corner(c));
                let (o, x, y, z) = ([0, 0, 0], [100, 0, 0], [0, 100, 0], [0, 0, 100]);
                let text = format!("solid s\n{}{}{}{}endsolid s\n", facet(o, y, x), facet(o, x, z), facet(o, z, y), facet(x, y, z));
                self.session.vfs.put("walk/part.stl", text.into_bytes()).unwrap_or_else(|e| panic!("fixture stl: {e:?}"));
                self.tokens.insert(token.to_string(), "walk/part.stl".into());
                "walk/part.stl".into()
            }
            "PDFSHEET" => {
                self.make("pdf.import", json!({"data": "JVBERi0=", "sheets": [1], "leaveOut": ["pictures"], "place": [0, 0]}));
                "PDFSHEET".into()
            }
            other => panic!("the example asks for the unknown fixture object ${other}"),
        };
        self.session.set_selection(Vec::new());
        h
    }

    /// `json` with every `$TOKEN` replaced by the handle (or name) of its fixture object, and
    /// `"$ALL"` by the list of the four base objects. A `"_setup": [tokens]` key only makes
    /// objects (for commands that act on what exists, like DIMBASELINE) and is not passed on.
    fn params(&mut self, json: &str) -> Value {
        let mut text = json.replace(
            "\"$ALL\"",
            &format!("[\"{}\",\"{}\",\"{}\",\"{}\"]", self.tokens["LINE"], self.tokens["PLINE"], self.tokens["CIRCLE"], self.tokens["TEXT"]),
        );
        let mut out = String::new();
        while let Some(at) = text.find('$') {
            out.push_str(&text[..at]);
            let rest = &text[at + 1..];
            let len = rest.find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit())).unwrap_or(rest.len());
            let name = rest[..len].to_string();
            out.push_str(&self.token(&name));
            text = rest[len..].to_string();
        }
        out.push_str(&text);
        let mut v: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("example {json}: {e}"));
        if let Some(o) = v.as_object_mut() {
            o.remove("_setup");
        }
        v
    }
}

fn undo_steps(s: &Session) -> usize {
    s.state().map_or(0, |st| st.undo.len())
}
fn drawing(s: &Session) -> Option<Arc<bidcad_doc::Drawing>> {
    s.state().ok().map(|st| st.doc.clone())
}
fn drawing_unchanged(a: &Option<Arc<bidcad_doc::Drawing>>, b: &Option<Arc<bidcad_doc::Drawing>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// One finding: the check that failed, the command, and what happened.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub check: &'static str,
    pub id: String,
    pub message: String,
}

/// An error a person may legitimately be told after starting a command: a plain sentence.
/// Anything else is a defect: a raw parameter error, an internal error or an unknown command.
fn plain_refusal(e: &EngineError) -> Result<(), String> {
    match e {
        EngineError::BadParams { .. } => Err(format!("raw parameter error: {e}")),
        EngineError::Internal(..) => Err(format!("internal error: {e}")),
        EngineError::UnknownCommand(_) => Err(format!("unknown command: {e}")),
        other if other.to_string().trim().is_empty() => Err("empty error message".into()),
        _ => Ok(()),
    }
}

fn raw_lines(s: &Session, from: usize) -> Vec<String> {
    s.log.iter().skip(from).filter(|l| l.contains("invalid parameters for") || l.contains("internal error")).cloned().collect()
}

/// Checks (a): starting the command like a menu click or the command line does.
fn check_start(spec: &CommandSpec, out: &mut Vec<Finding>) {
    let mut f = Fixture::new();
    let s = &mut f.session;
    let (before, steps, log_before) = (drawing(s), undo_steps(s), s.log.len());
    let started = catch_unwind(AssertUnwindSafe(|| s.start(spec.id)));
    let in_menu = if spec.menu.is_empty() { "" } else { " [in a menu]" };
    let mut bad = |message: String| out.push(Finding { check: "start", id: spec.id.into(), message: format!("{message}{in_menu}") });
    match started {
        Err(_) => return bad("start panicked".into()),
        Ok(Err(e)) => {
            if let Err(m) = plain_refusal(&e) {
                bad(m);
            }
            if s.running.is_some() {
                bad("start failed but left a command running".into());
            }
            return;
        }
        Ok(Ok(())) => {}
    }
    for l in raw_lines(s, log_before) {
        bad(format!("echoes a raw error: {l}"));
    }
    if s.log.len() == log_before {
        bad("echoes nothing".into());
    }
    if s.running.is_some() {
        if s.prompt_text().trim().is_empty() || s.current_prompt().is_none() {
            bad("running without a prompt".into());
        }
        let _ = catch_unwind(AssertUnwindSafe(|| (s.prompt_text(), s.preview(Vec2::new(1.0, 1.0)))));
        s.cancel();
        if s.running.is_some() {
            bad("still running after Esc".into());
        }
        if !drawing_unchanged(&before, &drawing(s)) {
            bad("Esc changed the drawing".into());
        }
        if undo_steps(s) != steps {
            bad(format!("Esc left {} undo step(s)", undo_steps(s) as isize - steps as isize));
        }
    } else if undo_steps(s) > steps + 1 {
        bad(format!("completed on start with {} undo steps", undo_steps(s) - steps));
    }
}

/// Checks (a, continued): a few answers, then Esc. No panic, nothing left running.
fn check_start_input(spec: &CommandSpec, out: &mut Vec<Finding>) {
    let mut f = Fixture::new();
    let s = &mut f.session;
    if s.start(spec.id).is_err() || s.running.is_none() {
        return;
    }
    let mut bad = |message: String| out.push(Finding { check: "start-input", id: spec.id.into(), message });
    let log_before = s.log.len();
    for input in [Input::Point(Vec2::new(1.0, 2.0)), Input::Text("1".into()), Input::Enter] {
        if s.running.is_none() {
            break;
        }
        match catch_unwind(AssertUnwindSafe(|| s.input(input))) {
            Err(_) => return bad("input panicked".into()),
            Ok(Err(e @ (EngineError::Internal(..) | EngineError::BadParams { .. }))) => return bad(format!("answer refused with: {e}")),
            Ok(_) => {}
        }
    }
    for l in raw_lines(s, log_before) {
        bad(format!("echoes a raw error: {l}"));
    }
    s.cancel();
    if s.running.is_some() {
        bad("still running after Esc".into());
    }
}

/// Checks (b): the JSON form without parameters is an error or a result, never a panic.
fn check_json_empty(spec: &CommandSpec, out: &mut Vec<Finding>) {
    for p in [Value::Null, json!({})] {
        let mut f = Fixture::new();
        let s = &mut f.session;
        let steps = undo_steps(s);
        let mut bad = |message: String| out.push(Finding { check: "json-empty", id: spec.id.into(), message });
        match catch_unwind(AssertUnwindSafe(|| s.execute(spec.id, &p))) {
            Err(_) => bad(format!("panicked with {p}")),
            Ok(Err(EngineError::Internal(_, m))) => bad(format!("internal error with {p}: {m}")),
            Ok(Err(EngineError::UnknownCommand(_))) => bad("the registry id is not executable".into()),
            Ok(Err(e)) if e.to_string().trim().is_empty() => bad(format!("empty error message with {p}")),
            Ok(Err(EngineError::BadParams { msg, .. })) if spec.params.trim().is_empty() || msg.trim().is_empty() => {
                bad("refuses missing parameters but documents none".into())
            }
            Ok(Err(_)) => {}
            Ok(Ok(_)) if undo_steps(s) > steps + 1 => bad(format!("{} undo steps with {p}", undo_steps(s) - steps)),
            Ok(Ok(_)) => {}
        }
        if s.running.is_some() {
            bad("the JSON form left a command running".into());
        }
    }
}

/// Checks (c): a documented example succeeds and is one undo step when it changes the drawing.
fn check_example(spec: &CommandSpec, json_text: &str, out: &mut Vec<Finding>) {
    let mut f = Fixture::new();
    let p = f.params(json_text);
    let s = &mut f.session;
    let (before, steps) = (drawing(s), undo_steps(s));
    let mut bad = |message: String| out.push(Finding { check: "example", id: spec.id.into(), message });
    match catch_unwind(AssertUnwindSafe(|| s.execute(spec.id, &p))) {
        Err(_) => bad(format!("panicked with {p}")),
        Ok(Err(e)) => bad(format!("refused its example {p}: {e}")),
        Ok(Ok(_)) => {
            let changed = !drawing_unchanged(&before, &drawing(s));
            let added = undo_steps(s) as isize - steps as isize;
            if spec.undoable && changed && added != 1 {
                bad(format!("changed the drawing in {added} undo steps (expected 1)"));
            }
            if added > 1 {
                bad(format!("{added} undo steps"));
            }
            if s.running.is_some() {
                bad("the JSON form left a command running".into());
            }
            // One undo step takes it all back.
            if spec.undoable && changed && added == 1 && s.undo().is_ok() && !drawing_unchanged(&before, &drawing(s)) {
                bad("undo does not restore the drawing".into());
            }
        }
    }
}

/// How many hostile variants ran (reported by the coverage output).
static HOSTILE_RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The ways one value of an example is made hostile: huge, negative, zero, empty, the wrong type.
fn mutations(v: &Value) -> Vec<Value> {
    let mut out = vec![Value::Null, json!(true), json!({}), json!([]), json!("x")];
    match v {
        Value::Number(_) => out.extend([json!(1e308), json!(-1e308), json!(0), json!(-1), json!(1e-300), json!(65_536), json!(2.5)]),
        Value::String(_) => out.extend([json!(""), json!("a".repeat(4096)), json!("\u{0}"), json!("1e999"), json!("-5")]),
        Value::Array(a) => {
            out.extend([json!([null]), json!([[]]), json!([[1e308, -1e308]])]);
            if a.len() > 1 {
                out.push(Value::Array(a[..1].to_vec()));
            }
        }
        _ => {}
    }
    out
}

/// Every place in `v` a mutation can go, as JSON pointers (objects and arrays, then their members).
fn pointers(v: &Value, at: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                let p = format!("{at}/{}", k.replace('~', "~0").replace('/', "~1"));
                out.push(p.clone());
                pointers(x, &p, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate().take(4) {
                let p = format!("{at}/{i}");
                out.push(p.clone());
                pointers(x, &p, out);
            }
        }
        _ => {}
    }
}

/// Hostile variants of an example: each parameter in turn made huge, negative, empty or the wrong
/// type. Whatever the command answers, it must not panic and a refusal must leave no trace.
fn check_hostile(spec: &CommandSpec, json_text: &str, out: &mut Vec<Finding>) {
    let base = Fixture::new().params(json_text);
    let mut places = Vec::new();
    pointers(&base, "", &mut places);
    for place in places {
        let Some(original) = base.pointer(&place) else { continue };
        for m in mutations(original) {
            let mut f = Fixture::new();
            let mut p = f.params(json_text);
            if let Some(slot) = p.pointer_mut(&place) {
                *slot = m.clone();
            }
            let s = &mut f.session;
            HOSTILE_RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let (before, steps) = (drawing(s), undo_steps(s));
            let mut bad = |message: String| {
                let shown: String = message.chars().take(200).collect();
                out.push(Finding {
                    check: "hostile",
                    id: spec.id.into(),
                    message: format!("{shown} (at {place} = {})", m.to_string().chars().take(40).collect::<String>()),
                })
            };
            match catch_unwind(AssertUnwindSafe(|| s.execute(spec.id, &p))) {
                Err(_) => bad("panicked".into()),
                Ok(Err(EngineError::Internal(_, msg))) => bad(format!("internal error: {msg}")),
                Ok(Err(e)) => {
                    if e.to_string().trim().is_empty() {
                        bad("refused with an empty message".into());
                    }
                    if spec.undoable && (!drawing_unchanged(&before, &drawing(s)) || undo_steps(s) != steps) {
                        bad(format!("refused ({e}) but left a change"));
                    }
                }
                Ok(Ok(_)) => {}
            }
        }
    }
}

/// The most a record of the examples was, by command (`BIDCAD_RECORD_SIZES=file` writes them all).
type Sizes = BTreeMap<&'static str, usize>;

/// A whole drawing, as the storage keeps it: only text.
fn kept(s: &mut Session, uid: u64) -> Whole {
    let w = s.whole_drawing(uid).unwrap_or_else(|e| panic!("whole drawing: {e}"));
    serde_json::from_str(&serde_json::to_string(&w).unwrap_or_default()).unwrap_or_else(|e| panic!("whole drawing as text: {e}"))
}

/// Plays `records` in an engine that knows nothing but the drawing `from`. Its session then.
fn play(from: &Whole, records: &[Record]) -> Result<Session, String> {
    let mut fresh = Session::new();
    fresh.set_records(true);
    let i = fresh.open_whole(from, "replayed").map_err(|e| format!("the drawing before does not open: {e}"))?;
    // Without the empty drawing it began with.
    let uid = fresh.docs[i].uid;
    fresh.docs.retain(|d| d.uid == uid);
    fresh.active = 0;
    for r in records.iter().filter(|r| r.head.drawing == from.drawing) {
        let text = serde_json::to_string(r).map_err(|e| e.to_string())?;
        let r: Record = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        fresh.replay_record(&r).map_err(|e| format!("{e} Its body: {}", r.body.chars().take(600).collect::<String>()))?;
    }
    Ok(fresh)
}

/// Records with one value changed each: refused, and the drawing is as it was, or what comes out is a
/// drawing that passes the check of a whole one. `after` is set to what comes out, as somebody who
/// means harm would do.
fn spoil(from: &Whole, r: &Record, out: &mut dyn FnMut(String)) {
    let Ok(body) = serde_json::from_str::<Value>(&r.body) else { return out("the body is no JSON".into()) };
    let mut places = Vec::new();
    pointers(&body, "", &mut places);
    // Enough of a large one, from everywhere in it.
    let every = places.len().div_ceil(40).max(1);
    for place in places.iter().step_by(every) {
        let Some(original) = body.pointer(place) else { continue };
        for m in mutations(original) {
            let mut b = body.clone();
            if let Some(slot) = b.pointer_mut(place) {
                *slot = m.clone();
            }
            let r = Record { body: b.to_string(), ..r.clone() };
            let mut s = Session::new();
            s.set_records(true);
            let Ok(i) = s.open_whole(from, "spoiled") else { return out("the drawing before does not open".into()) };
            SPOILED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let was = s.docs[i].doc.clone();
            let shown = || format!("(at {place} = {})", m.to_string().chars().take(40).collect::<String>());
            match catch_unwind(AssertUnwindSafe(|| s.try_record(&r))) {
                Err(_) => out(format!("a changed record panicked {}", shown())),
                Ok(Err(_)) => {
                    if !Arc::ptr_eq(&was, &s.docs[i].doc) || !s.docs[i].undo.is_empty() {
                        out(format!("a refused record left a trace {}", shown()));
                    }
                }
                Ok(Ok(d)) => {
                    if let Err(e) = bidcad_engine::record::check::step(&bidcad_doc::change::nothing(), &d) {
                        out(format!("a changed record gave a drawing that does not pass: {e} {}", shown()));
                    }
                }
            }
        }
    }
}
static SPOILED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Checks (g): what `run` does to the drawings of the fixture can be played again from its records
/// alone, taking it back included, and a run that changes nothing leaves none.
fn check_records(spec: &CommandSpec, check: &'static str, f: &mut Fixture, sizes: &mut Sizes, out: &mut Vec<Finding>, run: impl Fn(&mut Session)) {
    let mut bad = |message: String| out.push(Finding { check, id: spec.id.into(), message });
    let s = &mut f.session;
    s.set_records(true);
    s.set_record_limit(usize::MAX);
    let uids: Vec<u64> = s.docs.iter().map(|d| d.uid).collect();
    let before: Vec<Whole> = uids.iter().map(|u| kept(s, *u)).collect();
    if catch_unwind(AssertUnwindSafe(|| run(s))).is_err() {
        return bad("panicked".into());
    }
    let compare = |bad: &mut dyn FnMut(String), s: &mut Session, records: &[Record], before: &[Whole], one: bool| {
        for w in before {
            let Some(uid) = s.docs.iter().map(|d| d.uid).find(|u| format!("session:{u}") == w.drawing) else { continue };
            let now = kept(s, uid);
            let of_it = records.iter().filter(|r| r.head.drawing == w.drawing).count();
            // A step and its undo together end where they began.
            if one && (of_it > 0) != (now.digest != w.digest) {
                bad(format!("{of_it} record(s), but the digest is {}", if now.digest == w.digest { "the same" } else { "another one" }));
            }
            match play(w, records) {
                Err(m) => bad(m),
                Ok(mut fresh) => {
                    let uid = fresh.docs[0].uid;
                    let again = kept(&mut fresh, uid);
                    // Everything about it is the same, not only the digest.
                    if again != now {
                        bad("played again, the drawing is another one".into());
                    }
                }
            }
        }
    };
    let records = s.take_records();
    if let ([r, ..], "records") = (records.as_slice(), check)
        && let Some(w) = before.iter().find(|w| w.drawing == r.head.drawing)
    {
        spoil(w, r, &mut bad);
    }
    if let Some(n) = records.iter().map(|r| r.body.len()).max() {
        let most = sizes.entry(spec.id).or_default();
        *most = n.max(*most);
    }
    if records.len() > s.docs.len() {
        bad(format!("{} records for one command", records.len()));
    }
    compare(&mut bad, s, &records, &before, true);
    // Drawings it opened can be kept too.
    for uid in s.docs.iter().map(|d| d.uid).filter(|u| !uids.contains(u)).collect::<Vec<_>>() {
        let w = kept(s, uid);
        if let Err(m) = play(&w, &[]) {
            bad(m);
        }
    }
    // Taken back, from the drawing after it: a replay that starts there never saw the step.
    let after: Vec<Whole> = s.docs.iter().map(|d| d.uid).collect::<Vec<_>>().into_iter().map(|u| kept(s, u)).collect();
    if s.execute("u", &json!({})).is_ok() {
        let undone = s.take_records();
        compare(&mut bad, s, &undone, &after, true);
        // And both steps from the start: the replay went back on its own undo stack.
        let all: Vec<Record> = records.iter().chain(&undone).cloned().collect();
        compare(&mut bad, s, &all, &before, false);
    }
}

const ALLOWED_NON_ASCII: &[char] = &['…', '→', '–', '—', '·', '°', '×', '±', '²', '³', '≤', '≥', '⌀', '∠', '′', '″'];

fn english(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii() || ALLOWED_NON_ASCII.contains(&c))
}

/// Checks (d), (e), (f): the registry's own metadata.
fn check_metadata(out: &mut Vec<Finding>) {
    let specs = command_specs();
    let ids: BTreeSet<&str> = specs.iter().map(|c| c.id).collect();
    if ids.len() != specs.len() {
        out.push(Finding { check: "registry", id: "-".into(), message: "duplicate command ids".into() });
    }
    let mut alias_owner: BTreeMap<String, &str> = BTreeMap::new();
    let mut key_owner: BTreeMap<String, &str> = BTreeMap::new();
    let mut menu_owner: BTreeMap<Vec<&str>, &str> = BTreeMap::new();
    for c in specs {
        let mut push = |check: &'static str, message: String| out.push(Finding { check, id: c.id.into(), message });
        if c.id != c.id.to_ascii_lowercase() || c.id.is_empty() || c.id.contains(char::is_whitespace) {
            push("id", "ids are lower case, without spaces".into());
        }
        if find_command(c.id).map(|f| f.id) != Some(c.id) {
            push("id", "find_command does not return it".into());
        }
        // (d) aliases
        for a in c.aliases {
            if *a != a.to_ascii_lowercase() || a.is_empty() || a.contains(char::is_whitespace) {
                push("alias", format!("alias `{a}` is not a lower-case word"));
            }
            if ids.contains(a) && *a != c.id {
                push("alias", format!("alias `{a}` is another command's id"));
            }
            if let Some(prev) = alias_owner.insert(a.to_string(), c.id)
                && prev != c.id
            {
                push("alias", format!("alias `{a}` is also {prev}'s"));
            }
            if resolve_alias(a) != c.id && !ids.contains(a) {
                push("alias", format!("alias `{a}` resolves to `{}`", resolve_alias(a)));
            }
        }
        // (e) menus and shortcuts
        if !c.menu.is_empty() {
            if c.menu.len() < 2 {
                push("menu", format!("menu path {:?} has no menu and item", c.menu));
            }
            if c.menu.iter().any(|m| m.trim().is_empty() || m.trim() != *m) {
                push("menu", format!("menu path {:?} has an empty or untrimmed part", c.menu));
            }
            if let Some(prev) = menu_owner.insert(c.menu.to_vec(), c.id) {
                push("menu", format!("menu path {:?} is also {prev}'s", c.menu));
            }
        }
        if let Some(k) = c.shortcut {
            if k.trim().is_empty() || k.contains(char::is_whitespace) {
                push("shortcut", format!("shortcut `{k}` is malformed"));
            }
            if let Some(prev) = key_owner.insert(k.to_ascii_lowercase(), c.id) {
                push("shortcut", format!("shortcut `{k}` is also {prev}'s"));
            }
        }
        // (f) help text and parameter schema
        if c.label.trim().is_empty() || c.label != c.label.trim() {
            push("help", "label is empty or untrimmed".into());
        }
        for (what, t) in [("label", c.label), ("params", c.params)] {
            if !english(t) {
                push("help", format!("{what} is not English text: {t}"));
            }
        }
        if c.menu.iter().any(|m| !english(m)) {
            push("help", format!("menu path is not English text: {:?}", c.menu));
        }
    }
    // HELP.SHORTCUTS lists only registry commands.
    let mut s = Session::new();
    match s.execute("help.shortcuts", &json!({})) {
        Ok(v) => {
            for k in v["shortcuts"].as_array().into_iter().flatten() {
                if k["kind"] == "command"
                    && let Some(t) = k["target"].as_str()
                    && find_command(t).is_none()
                {
                    out.push(Finding { check: "shortcut", id: t.into(), message: format!("{} points to an unknown command", k["keys"]) });
                }
            }
        }
        Err(e) => out.push(Finding { check: "shortcut", id: "help.shortcuts".into(), message: e.to_string() }),
    }
}

/// Everything the walk found, and what each command was walked with.
pub struct Walk {
    pub findings: Vec<Finding>,
    pub with_example: BTreeSet<&'static str>,
    pub needs_params: BTreeSet<&'static str>,
}

fn walk() -> &'static Walk {
    static WALK: std::sync::OnceLock<Walk> = std::sync::OnceLock::new();
    WALK.get_or_init(|| compute_walk(false))
}

/// The host hooks the browser build installs (`crates/wasm/src/hooks.rs`), so the file, plot and
/// LISP commands behave as they do for a person. They are process-wide and the first set wins;
/// nextest runs this test in a process of its own.
fn install_host_hooks() {
    use bidcad_engine::cmd::file::{self, EntityCodec, IoHooks, ReadFailure};
    file::set_io(IoHooks {
        read: |bytes, name| {
            bidcad_io::read(bytes, name).map_err(|e| ReadFailure { code: e.read_code().map(|c| c.code().to_string()), message: e.to_string() })
        },
        write: |d, name| bidcad_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| bidcad_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
    file::set_write_as(|d, name, o| {
        bidcad_io::write_with(d, name, &bidcad_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
    });
    file::set_entity_codec(EntityCodec { groups: bidcad_io::entity_groups, entity: bidcad_io::entity_from_groups });
    file::set_deliver(|_name, _mime, _bytes| Ok(()));
    crate::pdf_plans::install();
    bidcad_engine::cmd::set_video3d(&crate::model3d_video::PROMISES);
    bidcad_engine::cmd::set_render3d(|_, what| Ok(bidcad_engine::cmd::Rendered3d { bytes: b"picture".to_vec(), grade: what.grade.clone() }));
}

/// Runs the walk in an empty directory of its own: commands that save, export or write a script
/// take their path from the parameters (the hostile variants make them `x`, `-5`, ...), and such
/// a relative path must never land in the source tree. The previous directory comes back on drop.
struct ScratchDir {
    dir: crate::support::TempDir,
    previous: Option<std::path::PathBuf>,
    /// The directory belongs to the whole process: one walk after the other. Released last.
    _alone: std::sync::MutexGuard<'static, ()>,
}

impl ScratchDir {
    fn enter() -> ScratchDir {
        static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let alone = ALONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = crate::support::TempDir::new("walk-cwd");
        let previous = std::env::current_dir().ok();
        let _ = std::env::set_current_dir(dir.path());
        ScratchDir { dir, previous, _alone: alone }
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        if let Some(p) = &self.previous {
            let _ = std::env::set_current_dir(p);
        }
        let _ = &self.dir;
    }
}

fn compute_walk(hostile: bool) -> Walk {
    install_host_hooks();
    let _scratch = ScratchDir::enter();
    let mut findings = Vec::new();
    check_metadata(&mut findings);
    let examples: BTreeMap<&str, &str> = EXAMPLES.iter().copied().collect();
    for id in examples.keys() {
        if find_command(id).is_none() {
            findings.push(Finding { check: "example", id: id.to_string(), message: "the example's command is not in the registry".into() });
        }
    }
    let mut needs_params = BTreeSet::new();
    let mut with_example = BTreeSet::new();
    for spec in command_specs() {
        check_start(spec, &mut findings);
        check_start_input(spec, &mut findings);
        check_json_empty(spec, &mut findings);
        // A command needs an example when its JSON form refuses an empty parameter object.
        let mut f = Fixture::new();
        if matches!(f.session.execute(spec.id, &json!({})), Err(EngineError::BadParams { .. })) {
            needs_params.insert(spec.id);
        }
        if let Some(ex) = examples.get(spec.id) {
            with_example.insert(spec.id);
            check_example(spec, ex, &mut findings);
            if hostile {
                check_hostile(spec, ex, &mut findings);
            }
        }
    }
    findings.sort();
    findings.dedup();
    Walk { findings, with_example, needs_params }
}

#[test]
fn every_command_in_the_registry_works_or_is_a_known_gap() {
    let w = walk();
    if std::env::var_os("BIDCAD_WALK_VERBOSE").is_some() {
        for f in &w.findings {
            eprintln!("[{}] {}: {}", f.check, f.id, f.message);
        }
        eprintln!("commands: {}, need params: {}, with example: {}", command_specs().len(), w.needs_params.len(), w.with_example.len());
        let missing: Vec<&&str> = w.needs_params.iter().filter(|id| !w.with_example.contains(*id)).collect();
        for id in &missing {
            let spec = find_command(id);
            eprintln!("NEEDS {id} | {}", spec.map_or("", |c| c.params));
        }
    }
    let known: BTreeSet<(&str, &str)> = KNOWN_GAPS.iter().filter(|(c, _, _)| *c != "hostile").map(|(c, i, _)| (*c, *i)).collect();
    let found: BTreeSet<(&str, &str)> = w.findings.iter().map(|f| (f.check, f.id.as_str())).collect();
    let new: Vec<String> =
        w.findings.iter().filter(|f| !known.contains(&(f.check, f.id.as_str()))).map(|f| format!("[{}] {}: {}", f.check, f.id, f.message)).collect();
    assert!(new.is_empty(), "{} new problem(s):\n{}", new.len(), new.join("\n"));
    let fixed: Vec<String> = known.iter().filter(|k| !found.contains(*k)).map(|(c, i)| format!("[{c}] {i}")).collect();
    assert!(fixed.is_empty(), "known gaps that no longer happen (remove them from KNOWN_GAPS): {}", fixed.join(", "));
}

#[test]
fn every_command_that_needs_parameters_has_an_example_or_is_listed() {
    let w = walk();
    let missing: BTreeSet<&str> = w.needs_params.iter().copied().filter(|id| !w.with_example.contains(id)).collect();
    let listed: BTreeSet<&str> = NO_EXAMPLE_YET.iter().map(|(id, _)| *id).collect();
    let new: Vec<&&str> = missing.iter().filter(|id| !listed.contains(**id)).collect();
    assert!(new.is_empty(), "commands whose JSON form needs parameters but have no example: {new:?}");
    let stale: Vec<&&str> = listed.iter().filter(|id| !missing.contains(**id)).collect();
    assert!(stale.is_empty(), "NO_EXAMPLE_YET lists commands that have an example or need none: {stale:?}");
}

#[test]
fn every_command_leaves_records_that_can_be_played_alone() {
    install_host_hooks();
    let _scratch = ScratchDir::enter();
    let examples: BTreeMap<&str, &str> = EXAMPLES.iter().copied().collect();
    let (mut findings, mut sizes) = (Vec::new(), Sizes::new());
    for spec in command_specs() {
        let mut f = Fixture::new();
        let p = examples.get(spec.id).map_or_else(|| json!({}), |ex| f.params(ex));
        check_records(spec, "records", &mut f, &mut sizes, &mut findings, |s| _ = s.execute(spec.id, &p));
        // The same through its prompts, as far as these answers carry it.
        check_records(spec, "records-input", &mut Fixture::new(), &mut sizes, &mut findings, |s| {
            let _ = s.start(spec.id);
            for input in [Input::Point(Vec2::new(1.0, 2.0)), Input::Point(Vec2::new(4.0, 3.0)), Input::Text("1".into()), Input::Enter, Input::Enter] {
                if s.running.is_some() {
                    let _ = s.input(input);
                }
            }
            s.cancel();
        });
    }
    if let Some(path) = std::env::var_os("BIDCAD_RECORD_SIZES") {
        let mut list: Vec<_> = sizes.iter().collect();
        list.sort_by_key(|(id, n)| (std::cmp::Reverse(**n), **id));
        let _ = std::fs::write(path, list.iter().map(|(id, n)| format!("{n}\t{id}\n")).collect::<String>());
    }
    // Most commands change something here: a walk that finds no records would pass for no reason.
    assert!(sizes.len() > 250, "only {} commands left a record", sizes.len());
    let spoiled = SPOILED.load(std::sync::atomic::Ordering::Relaxed);
    assert!(spoiled > 5_000, "only {spoiled} changed records were tried");
    findings.sort();
    let lines: Vec<String> = findings.iter().map(|f| format!("[{}] {}: {}", f.check, f.id, f.message)).collect();
    assert!(lines.is_empty(), "{} problem(s):\n{}", lines.len(), lines.join("\n"));
}

#[test]
fn hostile_variants_of_every_example_never_panic_and_leave_no_trace() {
    let w = compute_walk(true);
    let runs = HOSTILE_RUNS.load(std::sync::atomic::Ordering::Relaxed);
    assert!(runs > 5_000, "only {runs} hostile variants ran");
    if std::env::var_os("BIDCAD_WALK_VERBOSE").is_some() {
        eprintln!("hostile variants run: {runs}");
    }
    let known: BTreeSet<&str> = KNOWN_GAPS.iter().filter(|(c, _, _)| *c == "hostile").map(|(_, i, _)| *i).collect();
    let hostile: Vec<&Finding> = w.findings.iter().filter(|f| f.check == "hostile").collect();
    let new: Vec<String> = hostile.iter().filter(|f| !known.contains(f.id.as_str())).map(|f| format!("{}: {}", f.id, f.message)).collect();
    assert!(new.is_empty(), "{} hostile input problem(s):\n{}", new.len(), new.join("\n"));
    let found: BTreeSet<&str> = hostile.iter().map(|f| f.id.as_str()).collect();
    let fixed: Vec<&&str> = known.iter().filter(|k| !found.contains(**k)).collect();
    assert!(fixed.is_empty(), "known hostile gaps that no longer happen (remove them from KNOWN_GAPS): {fixed:?}");
}

/// The coverage report as Markdown: what each command was walked with, and what is still missing.
fn coverage_markdown(w: &Walk) -> String {
    use std::fmt::Write as _;
    let specs = command_specs();
    let gaps_of = |id: &str| KNOWN_GAPS.iter().filter(|(_, i, _)| *i == id).map(|(c, _, _)| *c).collect::<Vec<_>>().join(", ");
    let no_example: BTreeMap<&str, &str> = NO_EXAMPLE_YET.iter().copied().collect();
    let count = |f: &dyn Fn(&CommandSpec) -> bool| specs.iter().filter(|c| f(c)).count();
    let mut o = String::new();
    let _ = writeln!(o, "# Command registry coverage\n");
    let _ = writeln!(o, "Generated by `crates/engine/tests/all/registry_walk.rs`; do not edit by hand. Rewrite it with");
    let _ = writeln!(o, "`BIDCAD_WRITE_COVERAGE=1 scripts/test-scope.sh rust bidcad-engine registry_walk`.\n");
    let _ = writeln!(o, "The walk starts every command on a small fixture drawing (like a menu click or typing its name), answers");
    let _ = writeln!(o, "its first prompts, cancels it, runs its JSON form without parameters, and runs the documented example");
    let _ = writeln!(o, "below (one undo step, undo restores the drawing). It checks aliases, menu paths, shortcuts and help text,");
    let _ = writeln!(o, "and runs hostile variants of every example (huge, negative, empty and wrong-typed values).\n");
    let _ = writeln!(o, "## Summary\n");
    let _ = writeln!(o, "| What | Count |\n|---|---|");
    let _ = writeln!(o, "| Commands in the registry | {} |", specs.len());
    let _ = writeln!(o, "| With an interactive form (prompts) | {} |", count(&|c| c.interactive.is_some()));
    let _ = writeln!(o, "| JSON form only | {} |", count(&|c| c.interactive.is_none()));
    let _ = writeln!(o, "| In a menu | {} |", count(&|c| !c.menu.is_empty()));
    let _ = writeln!(o, "| With a shortcut | {} |", count(&|c| c.shortcut.is_some()));
    let _ = writeln!(o, "| With aliases | {} |", count(&|c| !c.aliases.is_empty()));
    let _ = writeln!(o, "| JSON form needs parameters | {} |", w.needs_params.len());
    let _ = writeln!(o, "| Of those, with a documented example | {} |", w.needs_params.iter().filter(|id| w.with_example.contains(**id)).count());
    let _ = writeln!(o, "| Of those, without an example yet | {} |", w.needs_params.iter().filter(|id| !w.with_example.contains(**id)).count());
    let _ = writeln!(o, "| Commands with an example (all) | {} |", w.with_example.len());
    let _ = writeln!(o, "| Known gaps (real defects, listed below) | {} |", KNOWN_GAPS.len());
    let _ = writeln!(o, "\n## Commands without an example yet\n");
    if no_example.is_empty() {
        let _ = writeln!(o, "None.");
    } else {
        let _ = writeln!(o, "| Command | Why |\n|---|---|");
        for (id, why) in &no_example {
            let _ = writeln!(o, "| `{id}` | {why} |");
        }
    }
    let _ = writeln!(o, "\n## Known gaps\n");
    let _ = writeln!(o, "Real defects found by the walk. Each is reported, not fixed, by the test that found it; the walk fails");
    let _ = writeln!(o, "when one stops happening, so the list only shrinks.\n");
    if KNOWN_GAPS.is_empty() {
        let _ = writeln!(o, "None.");
    } else {
        let _ = writeln!(o, "| Check | Command | Symptom |\n|---|---|---|");
        for (check, id, why) in KNOWN_GAPS {
            let _ = writeln!(o, "| {check} | `{id}` | {} |", why.replace('|', "\\|"));
        }
    }
    let _ = writeln!(o, "\n## Every command\n");
    let _ = writeln!(
        o,
        "`needs params`: the JSON form refuses `{{}}`. `example`: the walk runs a documented example. `gaps`: checks that fail, see above.\n"
    );
    let _ = writeln!(o, "| Command | Label | Menu | Prompts | Needs params | Example | Gaps |\n|---|---|---|---|---|---|---|");
    let mut sorted: Vec<&CommandSpec> = specs.iter().collect();
    sorted.sort_by_key(|c| c.id);
    for c in sorted {
        let example = if w.with_example.contains(c.id) {
            "yes"
        } else if w.needs_params.contains(c.id) {
            "missing"
        } else {
            "not needed"
        };
        let _ = writeln!(
            o,
            "| `{}` | {} | {} | {} | {} | {} | {} |",
            c.id,
            c.label.replace('|', "\\|"),
            c.menu.join(" > ").replace('|', "\\|"),
            if c.interactive.is_some() { "yes" } else { "no" },
            if w.needs_params.contains(c.id) { "yes" } else { "no" },
            example,
            gaps_of(c.id),
        );
    }
    o
}

/// With `BIDCAD_WRITE_COVERAGE=1` the walk rewrites `docs/commands-coverage.md`. Without it the report
/// is only built, so a new command never turns the gate red because the file is a step behind.
#[test]
fn the_coverage_report_is_written_on_request() {
    let w = walk();
    let text = coverage_markdown(w);
    assert!(text.contains("## Known gaps") && text.contains("## Every command"));
    if std::env::var_os("BIDCAD_WRITE_COVERAGE").is_some() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/commands-coverage.md");
        std::fs::write(&path, &text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
}
