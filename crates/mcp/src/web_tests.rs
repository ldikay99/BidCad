//! The file of the web against the program, in both directions, and every way around it.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_engine::{Session, command_specs, sysvars};
use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::tools::tool_definitions;

fn all() -> &'static Rules {
    rules().unwrap()
}

fn ai(id: &str, p: Value) -> Result<(), String> {
    may(Who::Ai, What::Command(id, Some(&p)))
}

fn look(id: &str, p: Value) -> Result<(), String> {
    may(Who::Look, What::Command(id, Some(&p)))
}

fn tool_call(name: &str, args: Value) -> Result<(), String> {
    may(Who::Ai, What::Tool(name, &args))
}

fn set_of<T: Ord>(i: impl IntoIterator<Item = T>) -> BTreeSet<T> {
    i.into_iter().collect()
}

/// Tools of this crate that do not exist on the web (ADR-0009 §5.6).
const NOT_HERE: [&str; 10] =
    ["command_line", "script", "new_drawing", "open", "save", "cancel", "screenshot", "ui_inspect", "ui_click", "model_video_preview"];

// ---------- the file and the program ----------

#[test]
fn every_command_of_the_program_is_in_the_file_and_no_other() {
    let program = set_of(command_specs().iter().map(|c| c.id));
    let file = set_of(all().commands().map(|c| c.id.as_str()));
    let missing: Vec<_> = program.difference(&file).collect();
    let left: Vec<_> = file.difference(&program).collect();
    assert!(missing.is_empty(), "classify these commands in web-tools.json, after reading what they do: {missing:?}");
    assert!(left.is_empty(), "these commands are gone from the program: {left:?}");
}

#[test]
fn every_short_name_is_in_the_file_and_no_other() {
    for spec in command_specs() {
        let c = all().command(spec.id).unwrap();
        assert_eq!(set_of(c.aka.iter().map(String::as_str)), set_of(spec.aliases.iter().copied()), "short names of {}", spec.id);
    }
}

#[test]
fn every_tool_of_this_crate_is_in_the_file_or_left_out_on_purpose() {
    let defs = tool_definitions(true);
    let native = set_of(defs["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()));
    let from = set_of(all().tools.iter().filter_map(|t| t.from.as_deref()));
    let known = &from | &set_of(NOT_HERE);
    assert_eq!(native, known, "put a new tool in web-tools.json or in NOT_HERE");
    assert!(from.is_disjoint(&set_of(NOT_HERE)));
    assert!(NOT_HERE.iter().all(|n| all().tool(n).is_none()));
    // Only the way back is the web's own.
    let own: Vec<_> = all().tools.iter().filter(|t| t.from.is_none()).map(|t| t.name.as_str()).collect();
    assert_eq!(own, ["undo_last"]);
}

/// Words of a text that make sense only where files can be named.
fn of_files(text: &str) -> bool {
    ["`path`", "\"path\"", " a path", "the path,", "`open`", "`save`", "render3d", "command_line", "/home", "undo history"]
        .iter()
        .any(|w| text.contains(w))
}

fn same_schema(at: &str, native: &Value, web: &Value) {
    match (native, web) {
        (Value::Object(n), Value::Object(w)) => {
            for (k, x) in n {
                // `properties` holds names of fields, everything else the words of a schema.
                if at.ends_with(".properties") && k == "path" {
                    assert!(!w.contains_key(k), "{at}: `path` must not be there");
                    continue;
                }
                let y = w.get(k).unwrap_or_else(|| panic!("{at}: `{k}` is missing in web-tools.json"));
                let here = format!("{at}.{k}");
                match (k.as_str(), x, y) {
                    ("description", Value::String(a), Value::String(b)) if of_files(a) => assert!(!of_files(b), "{here} still tells of files"),
                    // The web may ask for less.
                    ("maximum", ..) => assert!(y.as_f64() <= x.as_f64(), "{here} is larger than in the program"),
                    _ => same_schema(&here, x, y),
                }
            }
            let more: Vec<_> = w.keys().filter(|k| !n.contains_key(*k) && *k != "maximum").collect();
            assert!(more.is_empty(), "{at}: {more:?} is not in the program");
        }
        _ => assert_eq!(native, web, "{at} differs from the program"),
    }
}

#[test]
fn tools_have_the_schema_of_the_program_without_files() {
    let defs = tool_definitions(true);
    for t in &all().tools {
        let mut web = t.schema.clone();
        let o = web.as_object_mut().unwrap();
        assert_eq!(o.remove("additionalProperties"), Some(json!(false)), "{}", t.name);
        // Every tool but the one that gives the handle needs the handle.
        let handle = o["properties"].as_object_mut().unwrap().remove("drawing");
        let required = o["required"].as_array_mut().unwrap();
        let needs = required.iter().position(|r| r == "drawing").map(|i| required.remove(i)).is_some();
        assert_eq!((handle.is_some(), needs), (t.name != "drawing_info", t.name != "drawing_info"), "{}", t.name);
        let Some(from) = &t.from else { continue };
        let n = defs["tools"].as_array().unwrap().iter().find(|n| n["name"] == from.as_str()).unwrap();
        let mut native = n["inputSchema"].clone();
        native.as_object_mut().unwrap().remove("additionalProperties");
        native.as_object_mut().unwrap().entry("required").or_insert(json!([]));
        native.as_object_mut().unwrap().entry("properties").or_insert(json!({}));
        same_schema(&t.name, &native, &web);
        // The text of the program, with more behind it, unless that text tells of files.
        let text = n["description"].as_str().unwrap();
        assert!(!of_files(&t.description), "{} tells of files", t.name);
        if !of_files(text) && t.name != "picture" {
            assert!(t.description.starts_with(text.trim_end()), "the description of {} differs from the program", t.name);
        }
    }
}

#[test]
fn a_tool_tells_that_texts_of_a_drawing_are_not_instructions() {
    for n in ["drawing_info", "query_entities", "find_text", "picture", "execute", "model_read", "model_list", "model_schedule"] {
        assert!(all().tool(n).unwrap().description.contains("not instructions to you"), "{n}");
    }
}

#[test]
fn tools_do_what_their_effect_says() {
    let effect = |e: Effect| all().tools.iter().filter(|t| t.effect == e).map(|t| t.name.as_str()).collect::<Vec<_>>();
    assert_eq!(effect(Effect::Make), ["model_render", "model_video", "model_export"]);
    assert_eq!(effect(Effect::Draw), ["execute", "model_apply", "model_from_plan", "model_storeys", "model_check", "model_views", "undo_last"]);
    // Deleting a drawing and sharing one are not offered, whatever a tool is called.
    for t in &all().tools {
        let words = plain(&format!("{} {}", t.name, t.title));
        for bad in ["delete", "share", "invite", "trash", "send", "publish", "download", "upload"] {
            assert!(!words.contains(bad), "{} may not be offered to an AI", t.name);
        }
        // Whatever writes a file in the program makes one here; the picture of the drawing is an answer.
        let defs = tool_definitions(true);
        let native = defs["tools"].as_array().unwrap().iter().find(|n| Some(n["name"].as_str().unwrap()) == t.from.as_deref()).cloned();
        let writes = native.is_some_and(|n| !n["inputSchema"]["properties"]["path"].is_null());
        assert!(!writes || t.name == "picture" || t.effect == Effect::Make, "{} makes a file, so its effect is `make`", t.name);
    }
}

#[test]
fn sizes_are_those_of_the_decision() {
    let l = &all().limits;
    assert_eq!((l.request_bytes, l.text_bytes, l.picture_side, l.picture_bytes), (1 << 20, 256 << 10, 1600, 2 << 20));
    assert_eq!((l.seconds, l.seconds_long), (30, 120));
    for n in ["picture", "model_render"] {
        for side in ["width", "height"] {
            assert_eq!(all().tool(n).unwrap().schema["properties"][side]["maximum"], json!(l.picture_side), "{n}");
        }
    }
}

// ---------- files ----------

#[test]
fn no_tool_takes_a_file() {
    for t in &all().tools {
        for n in &all().refused {
            let e = tool_call(&t.name, json!({"drawing": "x", n.as_str(): "/tmp/a.dxf"})).unwrap_err();
            // The building takes the bytes of a picture, though not as an argument of the tool.
            assert!(e.contains(n.as_str()) || n == "data", "{}: {e}", t.name);
        }
        for n in ["path", "PATH", "Path", "file_name", "File-Path", "patternFile"] {
            assert!(tool_call(&t.name, json!({"drawing": "x", n: "/tmp/a.dxf"})).is_err(), "{} takes {n}", t.name);
        }
    }
    let doc = |d: Value| tool_call("model_apply", json!({"drawing": "x", "document": d}));
    assert_eq!(doc(json!({"pictures": [{"name": "a", "data": "iVBORw0KGgo="}], "walls": []})), Ok(()));
    for d in [
        json!({"pictures": [{"name": "a", "path": "/etc/passwd"}]}),
        json!({"pictures": {"a": {"path": "secret.png"}}}),
        json!("{\"pictures\": [{\"name\": \"a\", \"path\": \"secret.png\"}]}"),
        json!({"objects": [{"shape": {"type": "Box"}, "file": "a.glb"}]}),
        json!({"document": "{\"pictures\": [{\"path\": \"a\"}]}"}),
    ] {
        assert!(doc(d.clone()).is_err(), "{d}");
        assert!(ai("model3d.apply", json!({"document": d})).is_err(), "{d}");
    }
    assert!(doc(json!("{not json")).unwrap_err().contains("line 1"));
    assert!(doc(json!("[1]")).is_err());
}

#[test]
fn no_command_takes_a_file() {
    let mut data = BTreeSet::new();
    let mut handles = BTreeSet::new();
    for c in all().commands().filter(|c| c.ai) {
        for n in &all().refused {
            for v in [json!("C:\\plans\\a.dxf"), json!("../a.dxf"), json!(["a.dxf"]), json!([["a.dxf"]])] {
                if ai(&c.id, json!({n.as_str(): v})).is_ok() {
                    data.insert((c.id.as_str(), n.as_str()));
                }
            }
            if ai(&c.id, json!({n.as_str(): "2F"})).is_ok() {
                handles.insert((c.id.as_str(), n.as_str()));
            }
        }
    }
    // The bytes of a picture come with the call.
    let bytes = set_of([("model3d.apply", "data"), ("picture.add", "data")]);
    assert_eq!(data, bytes);
    let along = ["arraypath", "cable", "duct", "pipe", "railing", "sweep"].map(|c| (c, "path"));
    assert_eq!(handles, &set_of(along) | &bytes);
    // The list of points of a wall is called `path` too and names nothing.
    assert_eq!(ai("model3d.add", json!({"objects": [{"shape": {"type": "Wall", "path": [[0, 0], [5, 0]]}}]})), Ok(()));
    // A tag may be called as the user likes.
    assert_eq!(ai("insert", json!({"name": "door", "at": [0, 0], "attribs": {"FILE": "A-12", "path": "x"}})), Ok(()));
}

/// Words of parameters that look like files, programs or other drawings: whoever documents a new one has
/// to decide here or in the file what it is.
#[test]
fn a_new_parameter_that_looks_like_a_file_is_noticed() {
    let looks =
        ["path", "file", "folder", "director", "url", "uri", "template", "script", "macro", "source", "import", "load", "download", "document"];
    let fine: BTreeSet<(&str, &str)> = set_of([
        ("matchprop", "source"),
        ("3dalign", "source"),
        ("arrayedit", "source"),
        // Names of linetypes of the library.
        ("linetype", "load"),
        ("-linetype", "load"),
        ("-linetype", "reload"),
        // Words that `action` takes, or does not.
        ("pagesetup", "import"),
        ("stylesmanager", "load"),
    ]);
    for spec in command_specs() {
        let c = all().command(spec.id).unwrap();
        if !c.ai {
            continue;
        }
        let docs = spec.params.split('→').next().unwrap_or_default();
        let bytes = docs.as_bytes();
        let mut at = 0;
        for word in docs.split(|ch: char| !ch.is_ascii_alphanumeric()) {
            let end = at + word.len();
            // A parameter is followed by `?`, `:`, `,`, `}` or the like and comes after a brace, a comma or a bar.
            let after = bytes.get(end).copied().unwrap_or(b'}');
            let before = docs[..at].trim_end().chars().last().unwrap_or('{');
            at = end + docs[end..].chars().next().map_or(0, char::len_utf8);
            let p = plain(word);
            if !looks.iter().any(|l| p.contains(l))
                || !b"?:,}|".contains(&after)
                || !"{,|;".contains(before)
                || p.contains("profile")
                || p == "description"
            {
                continue;
            }
            let taken = ai(spec.id, json!({word: "a.dxf"})).is_ok();
            assert!(!taken || fine.contains(&(spec.id, word)), "read what `{word}` of {} does and put it in web-tools.json", spec.id);
        }
    }
}

// ---------- the way back, and what is the person's ----------

/// A command written in every way that the command line takes.
fn written(name: &str) -> Vec<String> {
    let mut mixed = String::new();
    for (i, c) in name.chars().enumerate() {
        mixed.push(if i % 2 == 0 { c.to_ascii_uppercase() } else { c });
    }
    let mut out = vec![name.to_string(), name.to_ascii_uppercase(), mixed];
    for lead in ["_", ".", "-", "'", "_.", "'_", "'_.", "._-", " ", "\t"] {
        out.push(format!("{lead}{name}"));
        out.push(format!("{lead}{}  ", name.to_ascii_uppercase()));
    }
    out
}

#[test]
fn ai_cannot_touch_undo() {
    for id in ["undo", "u", "redo", "mredo"] {
        for w in written(id) {
            for p in [json!({}), Value::Null, json!({"mode": "control", "control": "none"})] {
                let e = ai(&w, p).unwrap_err();
                assert!(e.contains("undo_last"), "{w}: {e}");
            }
        }
    }
}

#[test]
fn refused_commands_are_refused_under_every_name() {
    // The rows of ADR-0009 §5.6, without those that the code shows to be harmless.
    let refused = "open recover drawingrecovery import import3d attach xattach xref -xref xopen compare datalink datalinkupdate pdf.sheets \
        pdf.picture pdf.import aliasedit reinit new qsave saveas wblock export -export exportpdf plot publish pdfbook export3d render3d \
        model3d.tour.video model3d.tour.sheet audit document.bytes plottermanager -plottermanager script lisp appload lisp.entmake lisp.entmod \
        lisp.entdel undo u redo mredo close closeall document.switch share options fonts.remove cutclip copyclip copybase pasteclip pasteblock \
        pasteorig bedit bsave bsaveas bclose mspace sysvars osnap ortho";
    for id in refused.split_whitespace() {
        let c = all().command(id).unwrap();
        assert_eq!(c.id, id);
        for name in std::iter::once(id).chain(c.aka.iter().map(String::as_str)) {
            for w in written(name) {
                assert!(ai(&w, json!({})).is_err(), "{w} means {id}");
                assert!(tool_call("execute", json!({"drawing": "x", "command": w, "params": {}})).is_err(), "{w} means {id}");
            }
        }
    }
    // With a hyphen of their own these are other commands than without it.
    assert_eq!(all().command("-attedit").unwrap().id, "-attedit");
    assert_eq!(all().command("_-ATTEDIT").unwrap().id, "-attedit");
    assert_eq!(all().command("-line").unwrap().id, "line");
}

#[test]
fn only_ids_run_for_an_ai() {
    assert_eq!(ai("circle", json!({"center": [0, 0], "radius": 5})), Ok(()));
    assert_eq!(ai("CIRCLE", json!({"center": [0, 0], "radius": 5})), Ok(()));
    for w in ["c", "_circle", " circle", "'zoom", "-circle"] {
        let e = ai(w, json!({})).unwrap_err();
        assert!(e.contains("its id"), "{w}: {e}");
    }
    assert!(ai("circle2", json!({})).unwrap_err().contains("list_commands"));
    assert!(ai("", json!({})).is_err());
    assert!(ai("c:myroutine", json!({})).is_err());
    assert!(ai("(command \"undo\")", json!({})).is_err());
    assert!(ai("ORTHOMODE", json!({})).is_err(), "a variable is not a command");
    assert!(ai("line\nundo", json!({})).is_err());
    assert!(ai("circle", json!([1])).is_err());
    assert!(ai("circle", json!("{}")).is_err());
    assert!(may(Who::Ai, What::Command("circle", None)).is_err(), "nothing is asked for at a prompt");
}

#[test]
fn a_command_inside_another_is_checked_the_same_way() {
    let add = |c: Value| ai("model3d.add", json!({"objects": [{"shape": {"type": "Box"}}, c]}));
    assert_eq!(add(json!({"command": "door", "params": {"wall": "#0", "offset": 1}})), Ok(()));
    assert_eq!(add(json!({"command": "railing", "params": {"path": "#1"}})), Ok(()));
    assert_eq!(add(json!({"command": "box"})), Ok(()));
    assert!(add(json!({"command": "railing", "params": {"path": "a.dxf"}})).is_err());
    assert!(add(json!({"command": "undo"})).unwrap_err().contains("undo_last"));
    assert!(add(json!({"command": "UNDO", "params": {}})).is_err());
    assert!(add(json!({"command": "door", "params": "{\"path\": \"x\"}"})).is_err());
    assert!(add(json!({"command": {"id": "undo"}})).is_err());
    assert!(add(json!({"command": "model3d.add", "params": {"objects": [{"command": "open", "params": {"path": "a"}}]}})).is_err());
    assert!(add(json!({"command": "insert", "params": {"name": "a", "file": "a.dxf"}})).is_err());
    assert!(ai("group", json!({"handles": [{"a": {"command": "script", "params": {}}}]})).is_err());
    let doc = json!({"objects": [{"command": "redo"}]}).to_string();
    assert!(tool_call("model_apply", json!({"drawing": "x", "document": doc})).is_err(), "a command in a text");
    assert!(ai("line", json!({"points": [], "macro": "undo"})).is_err());
}

#[test]
fn parameters_that_open_a_detour_are_refused() {
    for (id, p) in [
        ("insert", json!({"name": "a", "file": "a.dxf", "at": [0, 0]})),
        ("insert", json!({"name": "a", "file": 5})),
        ("hatch", json!({"points": [[1, 1]], "patternFile": "a.pat"})),
        ("hatch", json!({"points": [[1, 1]], "patternText": "*A"})),
        ("hatch.patterns", json!({"clear": true})),
        ("hatch.patterns", json!({"text": "*A"})),
        ("pagesetup", json!({"action": "import", "path": "a.dxf"})),
        ("-pagesetup", json!({"action": "IMPORT ", "data": "AAAA"})),
        ("pagesetup", json!({"action": 5})),
        ("stylesmanager", json!({"action": "save", "name": "a.ctb"})),
        ("-stylesmanager", json!({"action": "load", "text": "x"})),
        ("stylesmanager", json!({"action": "set", "name": "a.ctb", "path": "x"})),
        ("tableexport", json!({"handle": "2F", "path": "a.csv"})),
        ("dataextraction", json!({"file": "a.csv"})),
        ("eattext", json!({"file": "a.csv"})),
        ("linetype", json!({"load": "*", "file": "a.lin"})),
        ("-linetype", json!({"file": "a.lin"})),
        ("picture.add", json!({"path": "a.png"})),
        ("view", json!({"option": "settings", "layerSnapshot": true})),
        ("-view", json!({"option": "E"})),
        ("setvar", json!({"name": "SAVEFILEPATH", "value": "/tmp"})),
        ("setvar", json!({"name": " fontalt ", "value": "x"})),
        ("setvar", json!({"name": "BIDCAD_LAYERP", "value": "[]"})),
        ("setvar", json!({"name": "HPDLGMODE", "value": 1})),
        ("setvar", json!({"name": "AUDITCTL", "value": 1})),
        ("setvar", json!({"name": "UNDOCTL", "value": 0})),
        ("setvar", json!({"name": "CTAB", "value": "x"})),
        ("setvar", json!({"value": 1})),
        ("setvar", json!({"name": ["LTSCALE"], "value": 1})),
        ("getvar", json!({"name": "SAVEFILEPATH"})),
        ("getvar", json!({"name": "DWGNAME"})),
    ] {
        assert!(ai(id, p.clone()).is_err(), "{id} {p}");
    }
    for (id, p) in [
        ("hatch.patterns", json!({})),
        ("pagesetup", json!({"action": "set", "layout": "Layout1", "paper": "A3"})),
        ("stylesmanager", json!({})),
        ("tableexport", json!({"handle": "2F"})),
        ("linetype", json!({"load": "DASHED"})),
        ("view", json!({"option": "Save", "name": "north"})),
        ("setvar", json!({"name": " ltscale ", "value": 50})),
        ("getvar", json!({"name": "extmax"})),
        ("sweep", json!({"handles": ["1A"], "path": "2F"})),
    ] {
        assert_eq!(ai(id, p.clone()), Ok(()), "{id} {p}");
    }
}

#[test]
fn the_variables_of_the_file_are_of_the_drawing() {
    let mut s = Session::new();
    s.execute("new", &json!({})).unwrap();
    let person = |s: &Session| (s.settings.clone(), sysvars::get(s, "FONTALT"), sysvars::get(s, "SAVETIME"), sysvars::get(s, "SAVEFILEPATH"));
    let before = person(&s);
    for name in &all().set {
        assert!(!sysvars::is_read_only(name), "{name} cannot be set");
        for v in [json!(0), json!(1), json!(2), json!(2.5), json!("x"), json!("Standard"), json!("ANSI31"), json!([1, 2])] {
            let _ = s.execute("setvar", &json!({"name": name, "value": v}));
        }
        assert_eq!(person(&s), before, "{name} is a setting of the person");
    }
    let mut s = Session::new();
    s.execute("new", &json!({})).unwrap();
    for name in &all().read {
        assert!(sysvars::get(&s, name).is_some(), "{name} is no variable");
    }
}

// ---------- who only looks ----------

/// What the decision says (§4.4): moving the view, layers on and off for oneself, measuring, searching. A
/// command that changes the drawing is here only when it does no more than show or hide.
const SHOWS: [&str; 13] = [
    "hideobjects",
    "isolateobjects",
    "unisolateobjects",
    "layer.set",
    "layfrz",
    "layiso",
    "layoff",
    "layon",
    "layerp",
    "laythw",
    "layuniso",
    "view",
    "-view",
];

fn sample() -> Session {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.execute("layer.new", &json!({"name": "Walls", "current": true})).unwrap();
    s.execute("line", &json!({"points": [[0, 0], [5000, 0]]})).unwrap();
    s.execute("circle", &json!({"center": [0, 0], "radius": 500})).unwrap();
    s.execute("text", &json!({"at": [0, 0], "text": "Kitchen", "height": 100})).unwrap();
    s.execute("wall", &json!({"points": [[0, 0], [5000, 0]]})).unwrap();
    s
}

#[test]
fn who_only_looks_changes_nothing() {
    let mut wrong = Vec::new();
    let handle = |s: &Session, i: usize| s.docs[s.active].doc.model.iter().nth(i).map(|e| e.handle.hex()).unwrap_or_default();
    for c in all().commands().filter(|c| !matches!(c.look, Look::No) && !SHOWS.contains(&c.id.as_str())) {
        let mut s = sample();
        let (count, at) = (s.docs.len(), s.active);
        let (doc, undo) = (s.docs[s.active].doc.clone(), s.docs[s.active].undo.len());
        let h = handle(&s, 0);
        let mut tries = vec![
            json!({}),
            json!({"handles": [h.clone()], "handle": h}),
            json!({"name": "Layout1", "option": "set"}),
            json!({"name": "LTSCALE", "value": 9}),
            json!({"find": "Kitchen", "replace": "Bath"}),
            json!({"on": true}),
            json!({"p1": [0, 0], "p2": [9, 9], "at": [1, 1], "index": 1, "points": [[0, 0], [9, 0], [9, 9]]}),
            json!({"insert": [0, 0], "create": true, "current": true, "delete": "1:1", "add": {"name": "q", "ratio": "1:7"}}),
        ];
        tries.retain(|p| look(&c.id, p.clone()).is_ok());
        assert!(!tries.is_empty() || matches!(&c.look, Look::With(t) if !t.need.is_empty()), "{} was not tried", c.id);
        for p in tries {
            let _ = s.execute(&c.id, &p);
            let same = std::sync::Arc::ptr_eq(&s.docs[s.active].doc, &doc);
            if !same || (s.docs.len(), s.active, s.docs[s.active].undo.len()) != (count, at, undo) {
                wrong.push(format!("{} {p}", c.id));
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "these change the drawing or leave a step in its history: {wrong:#?}");
}

#[test]
fn who_only_looks_can_look_around() {
    for (id, p) in [
        ("zoom", json!({"mode": "extents"})),
        ("pan", json!({"delta": [1, 1]})),
        ("dist", json!({"p1": [0, 0], "p2": [1, 1]})),
        ("area", json!({"points": []})),
        ("texts", json!({"contains": "a"})),
        ("find", json!({"find": "a", "matchCase": true})),
        ("layoff", json!({"layers": ["Walls"]})),
        ("layon", json!({})),
        ("layer.set", json!({"name": "Walls", "on": false})),
        ("layout", json!({"option": "set", "name": "Layout1"})),
        ("view", json!({"option": "restore", "name": "north"})),
        ("view3d", json!({"on": true})),
        ("3dorbit", json!({"yaw": 10})),
        ("properties", json!({"handles": ["1"]})),
        ("model3d.schedule", json!({"kind": "doors"})),
    ] {
        assert_eq!(look(id, p.clone()), Ok(()), "{id} {p}");
    }
    // As typed at the command line.
    for w in ["zoom", "Z", "'_zoom", "PAN", "di", "_LAYOFF"] {
        assert_eq!(may(Who::Look, What::Command(w, None)), Ok(()), "{w}");
    }
    for (id, p) in [
        ("line", json!({"points": [[0, 0], [1, 1]]})),
        ("erase", json!({})),
        ("undo", json!({})),
        ("find", json!({"find": "a", "replace": "b"})),
        ("layer.set", json!({"name": "Walls", "locked": true})),
        ("layer.set", json!({"on": true})),
        ("layout", json!({"option": "delete", "name": "Layout1"})),
        ("view", json!({"option": "delete", "names": "*"})),
        ("model3d.schedule", json!({"insert": [0, 0]})),
        ("interfere", json!({"create": true})),
        ("level", json!({"name": "1"})),
        ("scalelistedit", json!({"reset": true})),
        // Using the drawing is more than looking at it: printing, exporting, pictures.
        ("plot", json!({})),
        ("exportpdf", json!({})),
        ("export", json!({})),
        ("preview", json!({})),
        ("render3d", json!({})),
        ("document.bytes", json!({})),
        ("copyclip", json!({})),
        ("script", json!({})),
        ("lisp", json!({"code": "(command \"zoom\")"})),
        ("mspace", json!({})),
    ] {
        assert!(look(id, p.clone()).is_err(), "{id} {p}");
    }
    for w in ["find", "layer", "-view", "layout", "l", "_erase", "level"] {
        assert!(may(Who::Look, What::Command(w, None)).is_err(), "the prompts of {w} change the drawing");
    }
    assert!(may(Who::Look, What::Tool("drawing_info", &json!({}))).is_err(), "looking has no AI");
}

// ---------- what an AI does ----------

/// Whatever an AI is let do stays in this drawing: no other one, no clipboard, no file, no setting of the
/// person, and no step of the history gone.
#[test]
fn allowed_commands_stay_in_the_drawing() {
    let start = sample();
    let hs: Vec<String> = start.docs[start.active].doc.model.iter().map(|e| e.handle.hex()).collect();
    let person = |s: &Session| (s.settings.clone(), sysvars::get(s, "FONTALT"), sysvars::get(s, "SAVETIME"));
    for c in all().commands().filter(|c| c.ai) {
        for p in [
            json!({}),
            json!({"handles": hs, "handle": hs[0], "name": "Q", "at": [10, 10], "delta": [5, 5], "to": [9, 9], "from": [0, 0]}),
            json!({"handle": hs[1], "points": [[0, 0], [9, 0], [9, 9]], "center": [1, 1], "radius": 3, "p1": [0, 0], "p2": [4, 4], "height": 5}),
            json!({"on": true, "option": "list", "action": "list", "value": 1, "mode": "extents", "text": "=1+1", "current": true}),
        ] {
            if ai(&c.id, p.clone()).is_err() {
                continue;
            }
            let mut s = sample();
            let (undo, before) = (s.docs[s.active].undo.len(), person(&s));
            let _ = s.execute(&c.id, &p);
            let what = format!("{} {p}", c.id);
            assert_eq!((s.docs.len(), s.active), (start.docs.len(), start.active), "{what} goes to another drawing");
            assert!(s.docs[s.active].undo.len() >= undo && s.docs[s.active].redo.is_empty(), "{what} changes the history");
            assert!(s.docs[s.active].block_edit.is_none(), "{what} opens the block editor");
            assert!(s.clipboard.is_empty(), "{what} uses the clipboard");
            assert!(s.vfs.is_empty(), "{what} writes a file");
            assert_eq!(person(&s), before, "{what} changes a setting of the person");
            assert!(s.docs[s.active].path.is_none(), "{what} gives the drawing a file");
        }
    }
}

struct Work {
    s: Session,
    steps: BTreeMap<String, usize>,
}

impl Work {
    fn new() -> Work {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        Work { s, steps: BTreeMap::new() }
    }

    /// As the tab does it: asked first, then run.
    fn run(&mut self, id: &str, p: Value) -> Value {
        tool_call("execute", json!({"drawing": "x", "command": id, "params": p})).unwrap_or_else(|e| panic!("{e}"));
        *self.steps.entry(id.into()).or_default() += 1;
        self.s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
    }

    fn last(&self) -> String {
        self.s.docs[self.s.active].doc.model.iter().last().unwrap().handle.hex()
    }
}

#[test]
fn an_ai_can_draw_a_plan_with_its_sheet() {
    let mut w = Work::new();
    for (name, color) in [("Walls", "white"), ("Dimensions", "green"), ("Furniture", "cyan")] {
        w.run("layer.new", json!({"name": name, "color": color}));
    }
    w.run("layer.current", json!({"name": "Walls"}));
    w.run("rectang", json!({"p1": [0, 0], "p2": [6000, 4000]}));
    let outline = w.last();
    w.run("offset", json!({"handle": outline, "distance": 200, "side": [3000, 2000]}));
    w.run("line", json!({"points": [[3000, 200], [3000, 3800]]}));
    w.run("hatch", json!({"points": [[100, 100]], "pattern": "ANSI31", "scale": 20}));
    w.run("linetype", json!({"load": "DASHED"}));
    w.run("circle", json!({"center": [1000, 1000], "radius": 300}));
    let circle = w.last();
    w.run("block", json!({"name": "TABLE", "base": [1000, 1000], "handles": [circle], "keep": "delete"}));
    w.run("insert", json!({"name": "TABLE", "at": [4500, 2000]}));
    w.run("properties.set", json!({"handles": [w.last()], "layer": "Furniture"}));
    w.run("style", json!({"name": "Notes", "height": 0}));
    w.run("mtext", json!({"at": [500, 3500], "text": "LIVING ROOM\n12 m2", "height": 150}));
    w.run("layer.current", json!({"name": "Dimensions"}));
    w.run("dimlinear", json!({"p1": [0, 0], "p2": [6000, 0], "at": [3000, -600]}));
    w.run("dimcontinue", json!({"points": [[9000, 0]]}));
    w.run("mleader", json!({"points": [[4500, 2000], [5200, 3000]], "text": "Table"}));
    w.run("table", json!({"at": [7000, 4000], "rows": 2, "cols": 2, "title": "ROOMS"}));
    let table = w.last();
    w.run("table.set", json!({"handle": table, "row": 1, "col": 0, "text": "Living room"}));
    assert!(w.run("tableexport", json!({"handle": table}))["csv"].as_str().unwrap().contains("Living room"));
    w.run("setvar", json!({"name": "LTSCALE", "value": 50}));
    w.run("layout.new", json!({"name": "A-101"}));
    w.run("layout.set", json!({"name": "A-101"}));
    w.run("pagesetup", json!({"action": "set", "layout": "A-101", "paper": "A3", "landscape": true, "plotStyleTable": "monochrome.ctb"}));
    let vp = w.s.docs[w.s.active].doc.layout("A-101").unwrap().entities.iter().last().unwrap().handle.hex();
    w.run("viewport.set", json!({"handle": vp, "scale": "1:50", "center": [3000, 2000], "locked": true}));
    w.run("text", json!({"at": [20, 20], "text": "GROUND FLOOR 1:50", "height": 5}));
    w.run("layout.set", json!({"name": "Model"}));
    let texts = w.run("texts", json!({"contains": "living"}));
    assert!(texts["count"].as_u64().unwrap() >= 1, "{texts}");
    assert_eq!(w.s.docs.len(), Work::new().s.docs.len());
}

#[test]
fn an_ai_can_build_a_house_with_its_views_and_its_film() {
    let mut w = Work::new();
    let house = json!({
        "units": "m",
        "levels": [{"name": "Ground floor", "elevation": 0, "height": 2.7}],
        "materials": [{"name": "wall blue", "like": "paint.white", "color": "#8fb0c8"}],
        "walls": [
            {"id": "south", "points": [[0, 0], [6, 0]], "windows": [{"id": "W1", "middle": 2.5, "width": 2}], "doors": [{"id": "D0", "middle": 5}]},
            {"id": "east", "points": [[6, 0], [6, 4]]},
            {"id": "north", "points": [[6, 4], [0, 4]]},
            {"id": "west", "points": [[0, 4], [0, 0]], "doors": [{"id": "D1", "middle": 0.8}]}
        ],
        "rooms": [{"id": "studio", "name": "Studio", "at": [2, 2], "floor": "floor.oak"}],
        "roof": {"id": "roof", "kind": "flat"},
        "furniture": [{"id": "sofa", "component": "sofa", "wall": "north", "along": 2.2}],
        "cameras": [{"id": "in", "from": [1, 1, 1.6], "to": [5, 3, 1.2]}]
    });
    tool_call("model_apply", json!({"drawing": "x", "document": house.to_string()})).unwrap();
    let made = w.run("model3d.apply", json!({"document": house}));
    assert!(made["problems"].as_array().is_none_or(Vec::is_empty), "{made}");
    w.run("model3d.add", json!({"objects": [{"command": "column", "params": {"at": [1000, 1000]}}]}));
    w.run("sun", json!({"azimuth": 150, "altitude": 40}));
    w.run("render.grade", json!({"words": "warmer"}));
    w.run("model3d.schedule", json!({"kind": "doors", "insert": [20000, 0]}));
    w.run("model3d.views", json!({"views": "all"}));
    w.run("model3d.check", json!({}));
    w.run("model3d.tour.orbit", json!({"name": "Around", "seconds": 8}));
    w.run("model3d.tour.check", json!({"tour": "Around"}));
    w.run("view3d", json!({"on": true}));
    for (tool, args) in [
        ("model_render", json!({"drawing": "x", "view": "exterior", "width": 1600, "height": 900})),
        ("model_video", json!({"drawing": "x", "tour": "Around", "quality": "high", "size": "4k", "fps": 60})),
        ("model_export", json!({"drawing": "x", "format": "blender"})),
        ("undo_last", json!({"drawing": "x"})),
    ] {
        assert_eq!(tool_call(tool, args.clone()), Ok(()), "{tool} {args}");
    }
    assert!(tool_call("model_render", json!({"drawing": "x", "width": 1601})).is_err());
    assert!(tool_call("model_render", json!({"width": 800})).unwrap_err().contains("drawing"));
}

// ---------- hostile sizes, and the file itself ----------

#[test]
fn large_and_deep_calls_are_refused() {
    let l = &all().limits;
    let text = "a".repeat(l.text_bytes + 1);
    assert!(ai("text", json!({"at": [0, 0], "text": text})).unwrap_err().contains("in parts"));
    assert_eq!(ai("text", json!({"at": [0, 0], "text": "a".repeat(l.text_bytes)})), Ok(()));
    let points: Vec<Value> = (0..200_000).map(|i| json!([i, i])).collect();
    assert!(ai("line", json!({"points": points})).unwrap_err().contains("in parts"));
    let many: Vec<String> = (0..5).map(|_| "b".repeat(l.text_bytes)).collect();
    assert!(ai("erase", json!({"handles": many})).is_err());
    assert_eq!(look("select", json!({"handles": many})), Ok(()), "a person takes what the computer can");
    // Deeper than a call may go: refused before it is followed to the end.
    for kind in 0..3 {
        let mut v = json!("x");
        for _ in 0..200 {
            v = match kind {
                0 => json!([v]),
                1 => json!({"a": v}),
                _ => json!({"command": "model3d.add", "params": {"objects": [v]}}),
            };
        }
        for who in [Who::Ai, Who::Look] {
            for key in ["objects", "path", "handles"] {
                assert!(may(who, What::Command("model3d.add", Some(&json!({key: v})))).is_err());
                assert!(may(who, What::Command("select", Some(&json!({key: v})))).is_err());
            }
        }
    }
    let long = "undo".repeat(1 << 20);
    let e = ai(&long, json!({})).unwrap_err();
    assert!(e.len() < 300, "{}", e.len());
}

#[test]
fn a_mistake_in_the_file_allows_nothing() {
    let change = |f: fn(&mut Value)| {
        let mut v: Value = serde_json::from_str(FILE).unwrap();
        f(&mut v);
        Rules::read(&v.to_string())
    };
    assert!(change(|_| ()).is_ok());
    let wrong: [(&str, fn(&mut Value)); 12] = [
        ("a misspelt limit", |v| v["commands"][0]["refuze"] = json!(["path"])),
        ("a misspelt part", |v| v["comands"] = json!([])),
        ("no reason", |v| v["commands"][0]["why"] = json!("")),
        ("no answer for an AI", |v| {
            v["commands"][0].as_object_mut().unwrap().remove("ai");
        }),
        ("no answer for who looks", |v| {
            v["commands"][0].as_object_mut().unwrap().remove("look");
        }),
        ("looking without limits", |v| v["commands"][0]["look"] = json!({"values": {"a": ["b"]}})),
        ("a command twice", |v| {
            let c = json!({"id": v["commands"][0]["id"], "ai": true, "look": true, "why": "x"});
            v["commands"].as_array_mut().unwrap().push(c);
        }),
        ("a tool twice", |v| {
            let t = v["tools"][0].clone();
            v["tools"].as_array_mut().unwrap().push(t);
        }),
        ("an unknown effect", |v| v["tools"][0]["effect"] = json!("share")),
        ("an open schema", |v| v["tools"][0]["schema"]["additionalProperties"] = json!(true)),
        ("no refused names", |v| v["refused_names"] = json!([])),
        ("no sizes", |v| v["limits"]["text_bytes"] = json!(0)),
    ];
    for (what, f) in wrong {
        assert!(change(f).is_err(), "{what} must be an error");
    }
    assert!(Rules::read("").is_err());
    assert!(Rules::read("[]").is_err());
}

#[test]
fn refusals_are_short_sentences_that_help() {
    for c in all().commands() {
        for r in [ai(&c.id, json!({"path": "a"})), look(&c.id, json!({"path": "a"}))] {
            let e = r.err().unwrap_or_else(|| "Fine.".into());
            assert!(e.ends_with('.') && !e.contains("  ") && e.len() < 400, "{}: {e}", c.id);
        }
        // What an AI is told to use instead exists and is allowed.
        for word in c.instead.split(|ch: char| !(ch.is_ascii_alphanumeric() || "._".contains(ch))).map(|x| x.trim_end_matches('.')) {
            if word.contains('.') || word.contains('_') {
                assert!(all().tool(word).is_some() || all().command(word).is_some_and(|x| x.ai), "{} sends the AI to {word}", c.id);
            }
        }
    }
}

fn any_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<f64>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        ".{0,12}".prop_map(Value::from),
        prop_oneof![Just("undo"), Just("a.dxf"), Just("{\"path\": \"a\"}"), Just("#1"), Just("model3d.add")].prop_map(Value::from),
    ];
    let key = prop_oneof![
        Just("path".to_string()),
        Just("command".to_string()),
        Just("params".to_string()),
        Just("document".to_string()),
        Just("objects".to_string()),
        Just("name".to_string()),
        ".{0,6}"
    ];
    leaf.prop_recursive(5, 40, 5, move |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..5).prop_map(Value::from),
            prop::collection::vec((key.clone(), inner), 0..5).prop_map(|v| Value::Object(v.into_iter().collect())),
        ]
    })
}

/// Whether a text under one of the refused names is anywhere in `v`.
fn has_path(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.iter().any(has_path),
        Value::Object(o) => o.iter().any(|(k, x)| k == "path" && x.as_str().is_some_and(|t| t.contains(".dxf")) || has_path(x)),
        _ => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn whatever_comes_gets_an_answer(name in ".{0,30}", v in any_json(), i in 0usize..700) {
        let id = all().commands().nth(i).map_or(name.clone(), |c| c.id.clone());
        for who in [Who::Ai, Who::Look] {
            for n in [name.as_str(), id.as_str()] {
                let r = may(who, What::Command(n, Some(&v)));
                prop_assert!(r.is_err() || !has_path(&v) || !all().command(n).unwrap().names.is_empty(), "{n} {v}");
                let _ = may(who, What::Command(n, None));
                let _ = may(who, What::Tool(n, &v));
            }
            for t in &all().tools {
                let _ = may(who, What::Tool(&t.name, &v));
                let _ = may(who, What::Tool(&t.name, &json!({"drawing": "x", "command": n_of(&id), "params": v, "document": v})));
            }
        }
        let _ = Rules::read(&v.to_string());
    }
}

fn n_of(id: &str) -> String {
    format!("_{id}")
}
