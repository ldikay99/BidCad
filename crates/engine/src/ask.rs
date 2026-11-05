//! Prompts for commands whose JSON form needs parameters: [`AskRun`] asks a person for them one
//! question at a time (objects, points, a name, an option) and then runs the command's JSON form
//! with the answers, so typing the command or picking it from a menu prompts the way the desktop
//! convention does instead of answering with a parameter error. The JSON form itself never prompts.
//!
//! A command uses it by declaring `.interactive(|_| crate::ask::factory("id"))` in its spec, with
//! its questions listed in `PROMPTED` here.

use bidcad_geom::Vec2;
use serde_json::{Map, Value, json};

use crate::cmd::machines::{SelOutcome, SelectPhase};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// A default answer worked out from the session and the answers so far.
pub type TextDefault = fn(&Session, &Map<String, Value>) -> Option<String>;
/// A default point worked out from the session.
pub type PointDefault = fn(&Session) -> Option<Vec2>;

/// One question of an [`AskRun`].
#[derive(Clone, Copy)]
pub enum Ask {
    /// Objects, stored as `handles: [hex]`; one object (`one`) is stored as `handle: hex` when the
    /// key is `handle`. A pickfirst selection answers the first question at once.
    Objects { key: &'static str, msg: &'static str, one: bool },
    /// The layer of a picked object, or a typed name after the `Name` keyword, stored as text.
    ObjectLayer { key: &'static str, msg: &'static str },
    /// A point `[x, y]`; Enter takes `default`. `from` names an earlier point the rubber band
    /// starts at.
    Point { key: &'static str, msg: &'static str, default: Option<PointDefault>, from: Option<&'static str> },
    /// Points until Enter, at least `min` of them, stored as `[[x, y], …]`.
    Points { key: &'static str, first: &'static str, next: &'static str, min: usize },
    /// Free text (spaces included). Enter takes `default`; with no default an `optional` answer
    /// is left out and a required one is asked again.
    Text { key: &'static str, msg: &'static str, default: Option<TextDefault>, optional: bool },
    /// One of the `options` (keyword as shown, value stored); Enter takes the first.
    Choice { key: &'static str, msg: &'static str, options: &'static [(&'static str, &'static str)] },
}

impl Ask {
    fn key(&self) -> &'static str {
        match self {
            Ask::Objects { key, .. }
            | Ask::ObjectLayer { key, .. }
            | Ask::Point { key, .. }
            | Ask::Points { key, .. }
            | Ask::Text { key, .. }
            | Ask::Choice { key, .. } => key,
        }
    }
}

const KW_NAME: &str = "Name";

/// Asks the questions of a command in order, then runs its JSON form with the answers in the
/// same command (one undo step). An answer the JSON form refuses is reported and the last question
/// is asked again; the command keeps running.
pub struct AskRun {
    id: &'static str,
    name: &'static str,
    steps: &'static [Ask],
    at: usize,
    params: Map<String, Value>,
    sel: SelectPhase,
    points: Vec<Vec2>,
    /// The `Name` keyword of an [`Ask::ObjectLayer`] question was chosen.
    naming: bool,
    /// Objects were picked at a prompt (they are deselected afterwards).
    picked: bool,
}

impl AskRun {
    pub fn new(id: &'static str, name: &'static str, steps: &'static [Ask]) -> Self {
        AskRun { id, name, steps, at: 0, params: Map::new(), sel: SelectPhase::default(), points: Vec::new(), naming: false, picked: false }
    }

    fn step(&self) -> Option<Ask> {
        self.steps.get(self.at).copied()
    }

    /// Get ready for the question at `self.at`.
    fn enter_step(&mut self) {
        self.points.clear();
        self.naming = false;
        self.sel = match self.step() {
            Some(Ask::Objects { one: true, .. }) => SelectPhase::single(),
            _ => SelectPhase::default(),
        };
    }

    /// Store an answer and move on; after the last question run the command.
    fn answer(&mut self, s: &mut Session, key: &'static str, v: Value) -> Result<Step> {
        self.params.insert(key.into(), v);
        self.at += 1;
        self.enter_step();
        if self.at < self.steps.len() {
            return Ok(Step::Continue);
        }
        self.run(s)
    }

    fn run(&mut self, s: &mut Session) -> Result<Step> {
        let spec = crate::cmd::find_command(self.id).ok_or_else(|| EngineError::UnknownCommand(self.id.into()))?;
        match (spec.run)(s, &Value::Object(self.params.clone())) {
            Ok(r) => {
                if let Some(m) = r.as_str().or_else(|| r.get("message").and_then(Value::as_str)) {
                    for l in m.lines() {
                        s.echo(l.to_string());
                    }
                }
                if self.picked {
                    s.set_selection(Vec::new());
                }
                Ok(Step::Done)
            }
            Err(EngineError::BadParams { msg, .. }) | Err(EngineError::Other(msg)) => {
                // Ask the last question again.
                self.at = self.steps.len().saturating_sub(1);
                if let Some(step) = self.step() {
                    self.params.remove(step.key());
                }
                self.enter_step();
                Err(EngineError::Other(sentence(&msg)))
            }
            Err(e) => Err(e),
        }
    }

    fn point_default(&self, s: &Session) -> Option<Vec2> {
        match self.step() {
            Some(Ask::Point { default: Some(f), .. }) => f(s).filter(|p| p.is_finite()),
            _ => None,
        }
    }

    fn earlier_point(&self, key: Option<&'static str>) -> Option<Vec2> {
        key.and_then(|k| self.params.get(k)).and_then(crate::cmd::point_value)
    }
}

impl Interactive for AskRun {
    fn name(&self) -> &'static str {
        self.name
    }

    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.enter_step();
        if let Some(Ask::Objects { key, one, .. }) = self.step() {
            let pre = SelectPhase::begin(s);
            if pre.done {
                let v = objects_value(key, one, &pre.picked);
                return self.answer(s, key, v);
            }
        }
        Ok(Step::Continue)
    }

    fn prompt(&self, s: &Session) -> Prompt {
        let Some(step) = self.step() else { return Prompt::new("Press Enter", Accept::TEXT) };
        match step {
            Ask::Objects { msg, .. } => {
                if self.sel.removing {
                    self.sel.prompt()
                } else {
                    Prompt::new(msg, Accept::SELECT)
                }
            }
            Ask::ObjectLayer { msg, .. } => {
                if self.naming {
                    Prompt::new("Enter layer name", Accept::TEXT)
                } else {
                    Prompt::new(msg, Accept::SELECT).kw(&[KW_NAME])
                }
            }
            Ask::Point { msg, from, .. } => {
                let mut p = Prompt::new(msg, Accept::POINT);
                if let Some(d) = self.point_default(s) {
                    let (lu, lp) = s.doc().map(|d| (d.header.i64("LUNITS", 2), d.header.i64("LUPREC", 4))).unwrap_or((2, 4));
                    p = p.default(format!("{},{}", crate::units::format_distance(d.x, lu, lp), crate::units::format_distance(d.y, lu, lp)));
                }
                if let Some(b) = self.earlier_point(from) {
                    p = p.base(b);
                }
                p
            }
            Ask::Points { first, next, .. } => match self.points.last() {
                None => Prompt::new(first, Accept::POINT),
                Some(b) => Prompt::new(next, Accept::POINT).base(*b),
            },
            Ask::Text { msg, default, .. } => {
                let p = Prompt::new(msg, Accept::TEXT);
                match default.and_then(|f| f(s, &self.params)) {
                    Some(d) => p.default(d),
                    None => p,
                }
            }
            Ask::Choice { msg, options, .. } => {
                let kws: Vec<&str> = options.iter().map(|(k, _)| *k).collect();
                let p = Prompt::new(msg, Accept::TEXT).kw(&kws);
                match options.first() {
                    Some((k, _)) => p.default(*k),
                    None => p,
                }
            }
        }
    }

    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if i == Input::Cancel {
            return Ok(Step::Cancel);
        }
        let Some(step) = self.step() else { return self.run(s) };
        match step {
            Ask::Objects { key, one, .. } => match self.sel.feed(s, &i)? {
                SelOutcome::More => Ok(Step::Continue),
                // Nothing selected: the command ends, as at the desktop.
                SelOutcome::Empty => Ok(Step::Done),
                SelOutcome::Done(hs) => {
                    self.picked = true;
                    let v = objects_value(key, one, &hs);
                    self.answer(s, key, v)
                }
            },
            Ask::ObjectLayer { key, .. } => {
                if self.naming {
                    return match i {
                        Input::Text(t) if !t.trim().is_empty() => self.answer(s, key, json!(t.trim())),
                        Input::Enter | Input::Text(_) => {
                            self.naming = false;
                            Ok(Step::Continue)
                        }
                        _ => Ok(Step::Continue),
                    };
                }
                match i {
                    Input::Keyword(k) if k == KW_NAME => {
                        self.naming = true;
                        Ok(Step::Continue)
                    }
                    Input::Pick(hs) => {
                        let layer = s.doc()?.entity(hs.first().copied().unwrap_or(bidcad_doc::Handle(0))).map(|e| e.common.layer.clone());
                        match layer {
                            Some(l) => {
                                s.echo(format!("Layer: {l}"));
                                self.answer(s, key, json!(l))
                            }
                            None => {
                                s.echo("0 found");
                                Ok(Step::Continue)
                            }
                        }
                    }
                    Input::Enter => Ok(Step::Done),
                    Input::Text(_) => Err(EngineError::Other("Select an object, or type N to enter a layer name.".into())),
                    _ => Ok(Step::Continue),
                }
            }
            Ask::Point { key, .. } => match i {
                Input::Point(p) if p.is_finite() => self.answer(s, key, json!([p.x, p.y])),
                Input::Enter => match self.point_default(s) {
                    Some(d) => self.answer(s, key, json!([d.x, d.y])),
                    None => Err(EngineError::Other("Specify a point.".into())),
                },
                Input::Text(_) | Input::Keyword(_) => Err(EngineError::Other("Point or option keyword required.".into())),
                _ => Ok(Step::Continue),
            },
            Ask::Points { key, min, .. } => match i {
                Input::Point(p) if p.is_finite() => {
                    if self.points.len() >= MAX_POINTS {
                        return Err(EngineError::Other(format!("At most {MAX_POINTS} points.")));
                    }
                    self.points.push(p);
                    Ok(Step::Continue)
                }
                Input::Enter if self.points.len() >= min => {
                    let v: Vec<Value> = self.points.iter().map(|p| json!([p.x, p.y])).collect();
                    self.answer(s, key, Value::Array(v))
                }
                Input::Enter if self.points.is_empty() => Ok(Step::Done),
                Input::Enter => Err(EngineError::Other(format!("Specify at least {min} points."))),
                Input::Text(_) | Input::Keyword(_) => Err(EngineError::Other("Point or option keyword required.".into())),
                _ => Ok(Step::Continue),
            },
            Ask::Text { key, default, optional, .. } => {
                let typed = match &i {
                    Input::Text(t) | Input::Keyword(t) => t.trim().to_string(),
                    Input::Enter => String::new(),
                    _ => return Ok(Step::Continue),
                };
                if !typed.is_empty() {
                    if typed.len() > MAX_TEXT {
                        return Err(EngineError::Other(format!("At most {MAX_TEXT} characters.")));
                    }
                    return self.answer(s, key, json!(typed));
                }
                match default.and_then(|f| f(s, &self.params)) {
                    Some(d) => self.answer(s, key, json!(d)),
                    None if optional => {
                        self.at += 1;
                        self.enter_step();
                        if self.at < self.steps.len() { Ok(Step::Continue) } else { self.run(s) }
                    }
                    None => Err(EngineError::Other("A value is required.".into())),
                }
            }
            Ask::Choice { key, options, .. } => {
                let chosen = match &i {
                    Input::Keyword(k) => options.iter().find(|(o, _)| o == k),
                    Input::Enter => options.first(),
                    Input::Text(_) => None,
                    _ => return Ok(Step::Continue),
                };
                match chosen {
                    Some((_, v)) => self.answer(s, key, json!(v)),
                    None => {
                        let names: Vec<&str> = options.iter().map(|(o, _)| *o).collect();
                        Err(EngineError::Other(format!("Invalid option. Choose one of: {}.", names.join(", "))))
                    }
                }
            }
        }
    }

    fn preview(&self, _s: &Session, cursor: Vec2) -> Vec<bidcad_doc::EntityKind> {
        match self.step() {
            Some(Ask::Points { .. }) if !self.points.is_empty() => {
                let mut pts = self.points.clone();
                pts.push(cursor);
                pts.windows(2)
                    .filter_map(|w| match w {
                        [a, b] => Some(crate::cmd::helpers::line(*a, *b)),
                        _ => None,
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}

/// Most points one [`Ask::Points`] question takes.
const MAX_POINTS: usize = 10_000;
/// Longest text answer.
const MAX_TEXT: usize = 4096;

fn objects_value(key: &str, one: bool, hs: &[bidcad_doc::Handle]) -> Value {
    if one && key == "handle" {
        hs.first().map_or(Value::Null, |h| json!(h.hex()))
    } else {
        Value::Array(hs.iter().map(|h| json!(h.hex())).collect())
    }
}

/// An engine message as a sentence: capital first letter, final full stop.
fn sentence(msg: &str) -> String {
    let t = msg.trim();
    let mut c = t.chars();
    let mut out = match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect::<String>(),
        None => return "Invalid answer.".into(),
    };
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

// ---------------- the questions of each command ----------------

fn current_layer(s: &Session, _: &Map<String, Value>) -> Option<String> {
    s.doc().ok().map(|d| d.header.str("CLAYER", "0"))
}

fn header_point(s: &Session, var: &str) -> Option<Vec2> {
    match s.doc().ok()?.header.get(var)? {
        bidcad_doc::HVal::Point(p) => Some(p.xy()),
        _ => None,
    }
}

/// The drawing's title with the extension of the chosen export format.
fn export_name(s: &Session, p: &Map<String, Value>) -> Option<String> {
    let format = p.get("format").and_then(Value::as_str).unwrap_or("dxf");
    let title = s.state().ok().map(|st| st.title.clone()).unwrap_or_default();
    let stem = title.rsplit_once('.').map_or(title.as_str(), |(stem, _)| stem);
    let stem = if stem.trim().is_empty() { "Drawing" } else { stem };
    Some(format!("{stem}.{format}"))
}

const LAYER_CURRENT: &[Ask] =
    &[Ask::Text { key: "name", msg: "Enter the name of the layer to make current", default: Some(current_layer), optional: false }];
const LAYMCUR: &[Ask] = &[Ask::Objects { key: "handles", msg: "Select object whose layer will become current", one: true }];
const LAYISO: &[Ask] = &[Ask::Objects { key: "handles", msg: "Select objects on the layer(s) to be isolated", one: false }];
const LAYMCH: &[Ask] = &[
    Ask::Objects { key: "handles", msg: "Select objects to be changed", one: false },
    Ask::ObjectLayer { key: "layer", msg: "Select object on destination layer" },
];
const LAYERSTATE_SAVE: &[Ask] = &[Ask::Text { key: "name", msg: "Enter new layer state name", default: None, optional: false }];
const LIMITS: &[Ask] = &[
    Ask::Point { key: "min", msg: "Specify lower left corner", default: Some(|s| header_point(s, "LIMMIN")), from: None },
    Ask::Point { key: "max", msg: "Specify upper right corner", default: Some(|s| header_point(s, "LIMMAX")), from: Some("min") },
];
const BASE: &[Ask] = &[Ask::Point { key: "at", msg: "Enter base point", default: Some(|s| header_point(s, "INSBASE")), from: None }];
const IMPORT: &[Ask] = &[Ask::Text { key: "path", msg: "Enter the name of the DXF or DWG file to import", default: None, optional: false }];
const EXPORT: &[Ask] = &[
    Ask::Choice {
        key: "format",
        msg: "Export as which format?",
        options: &[("Dxf", "dxf"), ("dWg", "dwg"), ("Svg", "svg"), ("Png", "png"), ("pdF", "pdf")],
    },
    Ask::Text { key: "path", msg: "Enter the file name", default: Some(export_name), optional: false },
];
const DATALINK: &[Ask] = &[
    Ask::Objects { key: "handle", msg: "Select a table", one: true },
    Ask::Text { key: "path", msg: "Enter the path of the data file (.csv, .txt)", default: None, optional: false },
];
const RADIUS: &[Ask] = &[Ask::Objects { key: "handle", msg: "Select arc or circle", one: true }];
const ANGLE: &[Ask] = &[
    Ask::Point { key: "vertex", msg: "Specify angle vertex", default: None, from: None },
    Ask::Point { key: "p1", msg: "Specify first angle endpoint", default: None, from: Some("vertex") },
    Ask::Point { key: "p2", msg: "Specify second angle endpoint", default: None, from: Some("vertex") },
];
const DIMENSION: &[Ask] = &[Ask::Objects { key: "handles", msg: "Select dimension", one: true }];
const BREAK_AT: &[Ask] = &[
    Ask::Objects { key: "handle", msg: "Select object", one: true },
    Ask::Point { key: "at", msg: "Specify break point", default: None, from: None },
];
const LEADER: &[Ask] = &[
    Ask::Points { key: "points", first: "Specify leader start point", next: "Specify next point", min: 2 },
    Ask::Text { key: "text", msg: "Enter first line of annotation text", default: None, optional: true },
];

/// The commands that ask for their parameters through [`AskRun`], with their questions.
const PROMPTED: &[(&str, &[Ask])] = &[
    ("layer.current", LAYER_CURRENT),
    ("laymcur", LAYMCUR),
    ("layiso", LAYISO),
    ("laymch", LAYMCH),
    ("layerstate.save", LAYERSTATE_SAVE),
    ("limits", LIMITS),
    ("base", BASE),
    ("import", IMPORT),
    ("export", EXPORT),
    ("datalink", DATALINK),
    ("radius.measure", RADIUS),
    ("angle.measure", ANGLE),
    ("dimtedit.home", DIMENSION),
    ("dimtedit.left", DIMENSION),
    ("dimtedit.center", DIMENSION),
    ("dimtedit.right", DIMENSION),
    ("breakatpoint", BREAK_AT),
    ("leader", LEADER),
];

/// The prompting machine of the command `id`, when it is one of [`PROMPTED`].
pub fn machine(id: &str) -> Option<Box<dyn Interactive>> {
    PROMPTED.iter().find(|(i, _)| *i == id).map(|(i, steps)| Box::new(AskRun::new(i, "ASK", steps)) as Box<dyn Interactive>)
}

/// For a command spec's `interactive` factory: its prompting machine.
pub fn factory(id: &str) -> Result<Box<dyn Interactive>> {
    machine(id).ok_or_else(|| EngineError::Internal(id.into(), "no prompts".into()))
}

/// The ids of the commands that ask for their parameters through [`AskRun`].
pub fn prompted_ids() -> impl Iterator<Item = &'static str> {
    PROMPTED.iter().map(|(id, _)| *id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prompted_command_exists() {
        for id in prompted_ids() {
            assert!(crate::cmd::find_command(id).is_some(), "{id}");
        }
    }

    /// The questions are declared by each command's own spec (nothing falls back to them in
    /// `Session::start`), so the registry tells every host the command prompts.
    #[test]
    fn every_prompted_command_declares_its_prompts() {
        for id in prompted_ids() {
            let spec = crate::cmd::find_command(id);
            assert!(spec.is_some_and(|c| c.interactive.is_some()), "{id} has no `.interactive(...)`");
        }
    }

    #[test]
    fn messages_read_as_sentences() {
        assert_eq!(sentence("no layer `X`"), "No layer `X`.");
        assert_eq!(sentence("Done."), "Done.");
        assert_eq!(sentence("  "), "Invalid answer.");
    }
}
