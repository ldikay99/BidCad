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
/// A default number worked out from the session and the answers so far.
pub type NumberDefault = fn(&Session, &Map<String, Value>) -> Option<f64>;
/// Whether a conditional question is asked, from the answers so far.
pub type Condition = fn(&Map<String, Value>) -> bool;
/// Turns the answers into the JSON form's parameters (1-based numbers, two picked cells…); an
/// `Err` is the reason the last answer is asked again.
pub type Prepare = fn(&Session, &mut Map<String, Value>) -> std::result::Result<(), String>;
/// The command-line lines that report a JSON result that has no `message` of its own.
pub type Report = fn(&Value) -> Vec<String>;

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
    /// A number (an `integer` is a whole number from 0); Enter takes `default`.
    Number { key: &'static str, msg: &'static str, default: Option<NumberDefault>, integer: bool },
    /// Free text or one of the clickable `keywords` (stored as written); with `number`, a typed
    /// answer must be a number and is stored as one. Enter takes `default`.
    Word { key: &'static str, msg: &'static str, keywords: &'static [&'static str], default: Option<TextDefault>, number: bool },
    /// Yes or No, stored as `true` / `false`; Enter takes `default`.
    YesNo { key: &'static str, msg: &'static str, default: bool },
    /// A table cell picked with a point: the table's handle as `table`, its row and column (from
    /// 0) as `row` and `col`.
    Cell { msg: &'static str, table: &'static str, row: &'static str, col: &'static str },
    /// Parameters typed as a JSON object, merged into the answers.
    Json { msg: &'static str },
    /// `ask` is asked only when `when` holds for the answers so far.
    If { when: Condition, ask: &'static Ask },
}

/// The questions of one command, and what turns the answers into its parameters and reports a
/// result.
pub struct Form {
    pub id: &'static str,
    pub steps: &'static [Ask],
    pub prepare: Option<Prepare>,
    pub report: Option<Report>,
}

const fn form(id: &'static str, steps: &'static [Ask]) -> Form {
    Form { id, steps, prepare: None, report: None }
}

impl Form {
    const fn prepare(self, f: Prepare) -> Form {
        Form { prepare: Some(f), ..self }
    }
    const fn report(self, f: Report) -> Form {
        Form { report: Some(f), ..self }
    }
}

const KW_NAME: &str = "Name";
const KW_YES: &str = "Yes";
const KW_NO: &str = "No";

/// Asks the questions of a command in order, then runs its JSON form with the answers in the
/// same command (one undo step). An answer the JSON form refuses is reported and the last question
/// is asked again; the command keeps running.
pub struct AskRun {
    form: &'static Form,
    name: &'static str,
    at: usize,
    params: Map<String, Value>,
    /// The answers before each question answered so far, with its index: a refused answer goes
    /// back to the last one.
    history: Vec<(usize, Map<String, Value>)>,
    sel: SelectPhase,
    points: Vec<Vec2>,
    /// The `Name` keyword of an [`Ask::ObjectLayer`] question was chosen.
    naming: bool,
    /// Objects were picked at a prompt (they are deselected afterwards).
    picked: bool,
}

impl AskRun {
    pub fn new(form: &'static Form, name: &'static str) -> Self {
        AskRun {
            form,
            name,
            at: 0,
            params: Map::new(),
            history: Vec::new(),
            sel: SelectPhase::default(),
            points: Vec::new(),
            naming: false,
            picked: false,
        }
    }

    /// The question at `self.at` (a condition met is the question it guards).
    fn step(&self) -> Option<Ask> {
        match self.form.steps.get(self.at).copied()? {
            Ask::If { ask, .. } => Some(*ask),
            other => Some(other),
        }
    }

    /// Get ready for the question at `self.at`, past the conditional ones that do not apply.
    fn enter_step(&mut self) {
        while let Some(Ask::If { when, .. }) = self.form.steps.get(self.at)
            && !when(&self.params)
        {
            self.at += 1;
        }
        self.points.clear();
        self.naming = false;
        self.sel = match self.step() {
            Some(Ask::Objects { one: true, .. }) => SelectPhase::single(),
            _ => SelectPhase::default(),
        };
    }

    /// Store the answers of the current question and move on; after the last question run the
    /// command.
    fn answer_with(&mut self, s: &mut Session, values: Vec<(String, Value)>) -> Result<Step> {
        self.history.push((self.at, self.params.clone()));
        for (k, v) in values {
            self.params.insert(k, v);
        }
        self.next(s)
    }

    fn answer(&mut self, s: &mut Session, key: &'static str, v: Value) -> Result<Step> {
        self.answer_with(s, vec![(key.to_string(), v)])
    }

    /// Enter at an optional question: leave it out and move on.
    fn skip_question(&mut self, s: &mut Session) -> Result<Step> {
        self.history.push((self.at, self.params.clone()));
        self.next(s)
    }

    /// The next question, or run the command after the last one.
    fn next(&mut self, s: &mut Session) -> Result<Step> {
        self.at += 1;
        self.enter_step();
        if self.at < self.form.steps.len() { Ok(Step::Continue) } else { self.run(s) }
    }

    /// Ask the last answered question again, with the answers given before it.
    fn ask_again(&mut self) {
        match self.history.pop() {
            Some((at, params)) => {
                self.at = at;
                self.params = params;
            }
            None => self.at = 0,
        }
        self.enter_step();
    }

    fn run(&mut self, s: &mut Session) -> Result<Step> {
        let spec = crate::cmd::find_command(self.form.id).ok_or_else(|| EngineError::UnknownCommand(self.form.id.into()))?;
        let mut params = self.params.clone();
        if let Some(prepare) = self.form.prepare
            && let Err(m) = prepare(s, &mut params)
        {
            self.ask_again();
            return Err(EngineError::Other(crate::as_sentence(&m)));
        }
        match (spec.run)(s, &Value::Object(params)) {
            Ok(r) => {
                let lines: Vec<String> = match r.as_str().or_else(|| r.get("message").and_then(Value::as_str)) {
                    Some(m) => m.lines().map(str::to_string).collect(),
                    None => self.form.report.map(|f| f(&r)).unwrap_or_default(),
                };
                for l in lines {
                    s.echo(l);
                }
                if self.picked {
                    s.set_selection(Vec::new());
                }
                Ok(Step::Done)
            }
            // A bug ends the command (the drawing is restored).
            Err(e @ EngineError::Internal(..)) => Err(e),
            Err(e) => {
                // Explain and ask the last question again.
                self.ask_again();
                Err(EngineError::Other(e.reprompt_message()))
            }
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
            Ask::Text { msg, default, .. } => with_default(Prompt::new(msg, Accept::TEXT), default.and_then(|f| f(s, &self.params))),
            Ask::Choice { msg, options, .. } => {
                let kws: Vec<&str> = options.iter().map(|(k, _)| *k).collect();
                with_default(Prompt::new(msg, Accept::TEXT).choice(&kws), options.first().map(|(k, _)| k.to_string()))
            }
            Ask::Number { msg, default, .. } => {
                let d = default.and_then(|f| f(s, &self.params)).filter(|v| v.is_finite()).map(number_text);
                with_default(Prompt::new(msg, Accept::NUMBER), d)
            }
            Ask::Word { msg, keywords, default, .. } => {
                with_default(Prompt::new(msg, Accept::TEXT).kw(keywords), default.and_then(|f| f(s, &self.params)))
            }
            Ask::YesNo { msg, default, .. } => Prompt::new(msg, Accept::TEXT).kw(&[KW_YES, KW_NO]).default(if default { KW_YES } else { KW_NO }),
            Ask::Cell { msg, .. } => Prompt::new(msg, Accept::POINT),
            Ask::Json { msg } => Prompt::new(msg, Accept::TEXT),
            // `step` resolves conditions.
            Ask::If { .. } => Prompt::new("Press Enter", Accept::TEXT),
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
                let Some(typed) = typed_text(&i, MAX_TEXT)? else { return Ok(Step::Continue) };
                if !typed.is_empty() {
                    return self.answer(s, key, json!(typed));
                }
                match default.and_then(|f| f(s, &self.params)) {
                    Some(d) => self.answer(s, key, json!(d)),
                    None if optional => self.skip_question(s),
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
            Ask::Number { key, default, integer, .. } => {
                let Some(typed) = typed_text(&i, MAX_TEXT)? else { return Ok(Step::Continue) };
                if typed.is_empty() {
                    return match default.and_then(|f| f(s, &self.params)).filter(|v| v.is_finite()) {
                        Some(d) if integer => self.answer(s, key, json!(d.max(0.0).round() as u64)),
                        Some(d) => self.answer(s, key, json!(d)),
                        None => Err(EngineError::Other("A value is required.".into())),
                    };
                }
                if integer {
                    let n = typed.parse::<u64>().map_err(|_| EngineError::Other("Requires a whole number.".into()))?;
                    return self.answer(s, key, json!(n));
                }
                let v =
                    crate::cmd::machines::number(&typed).filter(|v| v.is_finite()).ok_or_else(|| EngineError::Other("Requires a number.".into()))?;
                self.answer(s, key, json!(v))
            }
            Ask::Word { key, keywords, default, number, .. } => {
                if let Input::Keyword(k) = &i
                    && keywords.contains(&k.as_str())
                {
                    return self.answer(s, key, json!(k));
                }
                let Some(typed) = typed_text(&i, MAX_TEXT)? else { return Ok(Step::Continue) };
                let typed = if typed.is_empty() {
                    default.and_then(|f| f(s, &self.params)).ok_or_else(|| EngineError::Other("A value is required.".into()))?
                } else {
                    typed
                };
                if let Some(k) = keywords.iter().find(|k| k.eq_ignore_ascii_case(&typed)) {
                    return self.answer(s, key, json!(k));
                }
                if number {
                    let v = crate::cmd::machines::number(&typed)
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| EngineError::Other(format!("Requires a number or one of: {}.", keywords.join(", "))))?;
                    return self.answer(s, key, json!(v));
                }
                self.answer(s, key, json!(typed))
            }
            Ask::YesNo { key, default, .. } => match &i {
                Input::Keyword(k) if k == KW_YES => self.answer(s, key, json!(true)),
                Input::Keyword(k) if k == KW_NO => self.answer(s, key, json!(false)),
                Input::Enter => self.answer(s, key, json!(default)),
                Input::Text(_) | Input::Keyword(_) => Err(EngineError::Other("Answer Yes or No.".into())),
                _ => Ok(Step::Continue),
            },
            Ask::Cell { table, row, col, .. } => match i {
                Input::Point(p) if p.is_finite() => {
                    let (h, r, c) = crate::cmd::table_cell_under(s, p)
                        .ok_or_else(|| EngineError::Other("No table cell there: pick a point inside a table.".into()))?;
                    self.answer_with(s, vec![(table.into(), json!(h.hex())), (row.into(), json!(r)), (col.into(), json!(c))])
                }
                // No cell picked: the command ends, as an empty selection does.
                Input::Enter => Ok(Step::Done),
                Input::Text(_) | Input::Keyword(_) => Err(EngineError::Other("Pick a point inside a table cell.".into())),
                _ => Ok(Step::Continue),
            },
            Ask::Json { .. } => {
                let Some(typed) = typed_text(&i, MAX_JSON)? else { return Ok(Step::Continue) };
                if typed.is_empty() {
                    return Err(EngineError::Other("A value is required.".into()));
                }
                match serde_json::from_str::<Value>(&typed) {
                    Ok(Value::Object(o)) => self.answer_with(s, o.into_iter().collect()),
                    _ => Err(EngineError::Other("Type a JSON object, such as {\"kind\": …}.".into())),
                }
            }
            Ask::If { .. } => Ok(Step::Continue),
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
/// Longest JSON answer.
const MAX_JSON: usize = 1 << 20;

fn with_default(p: Prompt, d: Option<String>) -> Prompt {
    match d {
        Some(d) => p.default(d),
        None => p,
    }
}

/// What was typed (trimmed; empty for Enter), or `None` for an input that is not typed.
fn typed_text(i: &Input, max: usize) -> Result<Option<String>> {
    let t = match i {
        Input::Text(t) | Input::Keyword(t) => t.trim().to_string(),
        Input::Enter => String::new(),
        _ => return Ok(None),
    };
    if t.len() > max {
        return Err(EngineError::Other(format!("At most {max} characters.")));
    }
    Ok(Some(t))
}

/// A number as a prompt default: whole numbers without decimals, others with up to four.
fn number_text(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let t = format!("{v:.4}");
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn objects_value(key: &str, one: bool, hs: &[bidcad_doc::Handle]) -> Value {
    if one && key == "handle" {
        hs.first().map_or(Value::Null, |h| json!(h.hex()))
    } else {
        Value::Array(hs.iter().map(|h| json!(h.hex())).collect())
    }
}

// ---------------- the questions of each command ----------------

fn current_layer(s: &Session, _: &Map<String, Value>) -> Option<String> {
    s.doc().ok().map(|d| d.header.str("CLAYER", "0"))
}

fn current_dimstyle(s: &Session, _: &Map<String, Value>) -> Option<String> {
    s.doc().ok().map(|d| d.header.str("DIMSTYLE", "Standard"))
}

fn current_textstyle(s: &Session, _: &Map<String, Value>) -> Option<String> {
    s.doc().ok().map(|d| d.header.str("TEXTSTYLE", "Standard"))
}

/// The layout shown, else the first one.
fn current_layout(s: &Session, _: &Map<String, Value>) -> Option<String> {
    if let Some(n) = s.layout_space().layout() {
        return Some(n.to_string());
    }
    let d = s.doc().ok()?;
    d.layouts.iter().min_by_key(|l| l.tab_order).map(|l| l.name.clone())
}

/// The current object colour as it is typed: ByLayer, ByBlock, an index or red,green,blue.
fn current_color(s: &Session, _: &Map<String, Value>) -> Option<String> {
    let d = s.doc().ok()?;
    if let Some(rgb) = crate::current_true_color(&d.header) {
        return Some(format!("{},{},{}", (rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF));
    }
    Some(match d.header.i64("CECOLOR", 256) {
        256 => "ByLayer".into(),
        0 => "ByBlock".into(),
        n => n.to_string(),
    })
}

/// The current lineweight as it is typed: ByLayer, ByBlock, Default or millimetres.
fn current_lineweight(s: &Session, _: &Map<String, Value>) -> Option<String> {
    let d = s.doc().ok()?;
    Some(match d.header.i64("CELWEIGHT", -1) {
        -1 => "ByLayer".into(),
        -2 => "ByBlock".into(),
        -3 => "Default".into(),
        n => number_text(n as f64 / 100.0),
    })
}

/// The drawing after the current one (numbered from 1).
fn next_drawing(s: &Session, _: &Map<String, Value>) -> Option<f64> {
    let n = s.docs.len();
    (n > 0).then(|| ((s.active + 1) % n + 1) as f64)
}

fn view_center(s: &Session) -> Option<Vec2> {
    s.state().ok().map(|st| st.view().center)
}

fn view_height(s: &Session, _: &Map<String, Value>) -> Option<f64> {
    s.state().ok().map(|st| st.view().height)
}

/// The drawing's file, or its title as a DXF file name.
fn save_name(s: &Session, _: &Map<String, Value>) -> Option<String> {
    let st = s.state().ok()?;
    if let Some(p) = &st.path {
        return Some(p.clone());
    }
    let title = st.title.trim();
    let stem = title.rsplit_once('.').map_or(title, |(stem, _)| stem);
    let stem = if stem.trim().is_empty() { "Drawing" } else { stem };
    Some(format!("{stem}.dxf"))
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

fn no_name(p: &Map<String, Value>) -> bool {
    p.get("name").is_none()
}

fn function_is(p: &Map<String, Value>, f: &str) -> bool {
    p.get("function").and_then(Value::as_str) == Some(f)
}

/// DOCUMENT.SWITCH asks for the drawing by its number from 1; the JSON form counts from 0.
fn drawing_from_one(_: &Session, p: &mut Map<String, Value>) -> std::result::Result<(), String> {
    match p.get("index").and_then(Value::as_u64) {
        Some(0) => Err("Drawing numbers start at 1".into()),
        Some(n) => {
            p.insert("index".into(), json!(n - 1));
            Ok(())
        }
        None => Err("A drawing number is required".into()),
    }
}

/// `3,4,5` as the list of sheets that PDF.IMPORT takes.
fn sheet_list(_: &Session, p: &mut Map<String, Value>) -> std::result::Result<(), String> {
    let text = p.get("sheets").and_then(Value::as_str).unwrap_or_default();
    let all: Option<Vec<u32>> = text.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| t.parse::<u32>().ok().filter(|n| *n > 0)).collect();
    let all = all.filter(|a| !a.is_empty()).ok_or("Enter the sheets as whole numbers, 1 is the first")?;
    p.insert("sheets".into(), json!(all));
    Ok(())
}

/// The two points of PDF.SCALE as one list, and a bare number as a number.
fn two_points(_: &Session, p: &mut Map<String, Value>) -> std::result::Result<(), String> {
    let (Some(a), Some(b)) = (p.remove("p1"), p.remove("p2")) else { return Err("Pick two points".into()) };
    p.insert("points".into(), json!([a, b]));
    if let Some(n) = p.get("length").and_then(Value::as_str).and_then(|t| t.trim().parse::<f64>().ok()) {
        p.insert("length".into(), json!(n));
    }
    Ok(())
}

/// What PDF.SHEETS found, a line for each sheet.
fn report_sheets(r: &Value) -> Vec<String> {
    let sheets = r.get("sheets").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let mut out = vec![format!("{} sheet(s) in the file.", r.get("count").and_then(Value::as_u64).unwrap_or(0))];
    out.extend(sheets.iter().take(200).map(|s| {
        let t = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default();
        let n = |k: &str| s.get(k).and_then(Value::as_u64).unwrap_or(0);
        format!("{}: {} {} ({}, {} objects) {}", n("sheet"), t("number"), t("title"), t("kind"), n("objects"), t("problem")).trim_end().to_string()
    }));
    out
}

/// TABLE.MERGE asks for two corner cells; the JSON form takes the first cell and a size.
fn merge_corners(_: &Session, p: &mut Map<String, Value>) -> std::result::Result<(), String> {
    let n = |p: &Map<String, Value>, k: &str| p.get(k).and_then(Value::as_u64);
    let (Some(r1), Some(c1), Some(r2), Some(c2)) = (n(p, "row"), n(p, "col"), n(p, "row2"), n(p, "col2")) else {
        return Err("Pick two cells of the table".into());
    };
    if p.get("handle") != p.get("handle2") {
        return Err("Pick both cells in the same table".into());
    }
    for k in ["handle2", "row2", "col2"] {
        p.remove(k);
    }
    p.insert("row".into(), json!(r1.min(r2)));
    p.insert("col".into(), json!(c1.min(c2)));
    p.insert("rows".into(), json!(r1.abs_diff(r2) + 1));
    p.insert("cols".into(), json!(c1.abs_diff(c2) + 1));
    Ok(())
}

fn report_dynamic_block(r: &Value) -> Vec<String> {
    if r.is_null() {
        return vec!["Not a dynamic block.".into()];
    }
    let count = |k: &str| r.get(k).and_then(Value::as_array).map_or(0, Vec::len);
    vec![format!("Dynamic block: {} parameter(s), {} action(s).", count("parameters"), count("actions"))]
}

/// The custom properties of a dynamic block reference, one per line.
fn report_properties(r: &Value) -> Vec<String> {
    let Some(props) = r.get("properties").and_then(Value::as_array) else { return vec!["Not a dynamic block reference.".into()] };
    if props.is_empty() {
        return vec!["The block reference has no custom properties.".into()];
    }
    props
        .iter()
        .take(200)
        .map(|p| {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("?");
            let value = match p.get("value") {
                Some(Value::String(v)) => v.clone(),
                Some(v) => v.to_string(),
                None => String::new(),
            };
            format!("{name} = {value}")
        })
        .collect()
}

fn report_grips(r: &Value) -> Vec<String> {
    match r.as_array().map(Vec::len) {
        Some(0) | None => vec!["Not a dynamic block reference, or it has no dynamic grips.".into()],
        Some(n) => vec![format!("{n} dynamic grip(s).")],
    }
}

fn report_lisp(r: &Value) -> Vec<String> {
    match (r.get("value").and_then(Value::as_str), r.get("error").and_then(Value::as_str)) {
        (Some(v), _) => vec![v.to_string()],
        (None, Some(e)) => vec![format!("; error: {e}")],
        (None, None) => Vec::new(),
    }
}

fn report_handle(r: &Value) -> Vec<String> {
    r.get("handle").and_then(Value::as_str).map(|h| vec![format!("Object {h}.")]).unwrap_or_default()
}

fn report_saved(r: &Value) -> Vec<String> {
    match r.get("path").and_then(Value::as_str) {
        Some(p) => vec![format!("Saved {p}.")],
        None => Vec::new(),
    }
}

fn report_opened(r: &Value) -> Vec<String> {
    match r.get("entities").and_then(Value::as_u64) {
        Some(n) => vec![format!("Drawing opened ({n} object(s)).")],
        None => vec!["Drawing opened.".into()],
    }
}

fn report_written(r: &Value) -> Vec<String> {
    match r.get("path").and_then(Value::as_str) {
        Some(p) => vec![format!("Written to {p}.")],
        None => Vec::new(),
    }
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
const ATTACH: &[Ask] =
    &[Ask::Text { key: "path", msg: "Enter the name of the DWG, DXF, SVG, GLB, OBJ or STL file to attach", default: None, optional: false }];
const PDF_PATH: Ask = Ask::Text { key: "path", msg: "Enter the name of the PDF file", default: None, optional: false };
const PDF_SHEETS: &[Ask] = &[PDF_PATH];
const PDF_PICTURE: &[Ask] = &[
    PDF_PATH,
    Ask::Number { key: "sheet", msg: "Enter the sheet (1 is the first)", default: Some(|_, _| Some(1.0)), integer: true },
    Ask::Text { key: "out", msg: "Enter the name of the PNG file", default: Some(|_, _| Some("sheet.png".into())), optional: false },
];
const PDF_IMPORT: &[Ask] =
    &[PDF_PATH, Ask::Text { key: "sheets", msg: "Enter the sheets (such as 1 or 3,4,5)", default: Some(|_, _| Some("1".into())), optional: false }];
const PDF_SCALE: &[Ask] = &[
    Ask::Point { key: "p1", msg: "Specify first point of a length you know", default: None, from: None },
    Ask::Point { key: "p2", msg: "Specify second point", default: None, from: Some("p1") },
    Ask::Text { key: "length", msg: "Enter the true length between them (such as 12'-6\" or 3.5 m)", default: None, optional: false },
];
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

// Blocks.
const BLOCK_NAME: &[Ask] = &[Ask::Text { key: "name", msg: "Enter block name", default: None, optional: false }];
const BLOCK_REFERENCE: &[Ask] = &[Ask::Objects { key: "handle", msg: "Select a block reference", one: true }];
const BLOCK_REFERENCE_SET: &[Ask] = &[
    Ask::Objects { key: "handle", msg: "Select a dynamic block reference", one: true },
    Ask::Text { key: "name", msg: "Enter the name of the custom property", default: None, optional: false },
    Ask::Text { key: "value", msg: "Enter its new value", default: None, optional: false },
];
const BLOCK_REFERENCE_GRIP: &[Ask] = &[
    Ask::Objects { key: "handle", msg: "Select a dynamic block reference", one: true },
    Ask::Number { key: "node", msg: "Enter the number of the dynamic parameter", default: None, integer: true },
    Ask::Choice { key: "part", msg: "Which grip of the parameter?", options: &[("Base", "base"), ("End", "end"), ("At", "at")] },
    Ask::Point { key: "to", msg: "Specify the new grip location", default: None, from: None },
];
const WBLOCK: &[Ask] = &[
    Ask::Text { key: "path", msg: "Enter name of output file", default: None, optional: false },
    Ask::Text { key: "name", msg: "Enter name of existing block, or press Enter to select objects", default: None, optional: true },
    Ask::If { when: no_name, ask: &Ask::Objects { key: "handles", msg: "Select objects", one: false } },
    Ask::If { when: no_name, ask: &Ask::Point { key: "base", msg: "Specify insertion base point", default: Some(|_| Some(Vec2::ZERO)), from: None } },
];

// Current properties.
const COLOR: &[Ask] =
    &[Ask::Word { key: "color", msg: "Enter default object color", keywords: &["ByLayer", "ByBlock"], default: Some(current_color), number: false }];
const LWEIGHT: &[Ask] = &[Ask::Word {
    key: "lineweight",
    msg: "Enter default lineweight in millimetres",
    keywords: &["ByLayer", "ByBlock", "Default"],
    default: Some(current_lineweight),
    number: true,
}];

// Styles.
const DIMSTYLE: &[Ask] = &[
    Ask::Text { key: "name", msg: "Enter the name of the dimension style to create or update", default: None, optional: false },
    Ask::YesNo { key: "current", msg: "Make it the current dimension style?", default: true },
];
const DIMSTYLE_CURRENT: &[Ask] =
    &[Ask::Text { key: "name", msg: "Enter the name of the dimension style to make current", default: Some(current_dimstyle), optional: false }];
const DIMSTYLE_DELETE: &[Ask] = &[Ask::Text { key: "name", msg: "Enter the name of the dimension style to delete", default: None, optional: false }];
const DIMSTYLE_RENAME: &[Ask] = &[
    Ask::Text { key: "from", msg: "Enter the name of the dimension style to rename", default: Some(current_dimstyle), optional: false },
    Ask::Text { key: "to", msg: "Enter the new name", default: None, optional: false },
];
const STYLE: &[Ask] = &[
    Ask::Text { key: "name", msg: "Enter the name of the text style to create or update", default: None, optional: false },
    Ask::Text { key: "font", msg: "Enter font name, or press Enter to keep the style's font", default: None, optional: true },
    Ask::YesNo { key: "current", msg: "Make it the current text style?", default: true },
];
const STYLE_CURRENT: &[Ask] =
    &[Ask::Text { key: "name", msg: "Enter the name of the text style to make current", default: Some(current_textstyle), optional: false }];
const STYLE_DELETE: &[Ask] = &[Ask::Text { key: "name", msg: "Enter the name of the text style to delete", default: None, optional: false }];
const STYLE_RENAME: &[Ask] = &[
    Ask::Text { key: "from", msg: "Enter the name of the text style to rename", default: Some(current_textstyle), optional: false },
    Ask::Text { key: "to", msg: "Enter the new name", default: None, optional: false },
];

// Files and drawings.
const OPEN: &[Ask] = &[Ask::Text { key: "path", msg: "Enter name of drawing to open", default: None, optional: false }];
const SAVEAS: &[Ask] = &[Ask::Text { key: "path", msg: "Enter file name", default: Some(save_name), optional: false }];
const DOCUMENT_SWITCH: &[Ask] =
    &[Ask::Number { key: "index", msg: "Enter the number of the drawing to switch to (from 1)", default: Some(next_drawing), integer: true }];
const FIND: &[Ask] = &[
    Ask::Text { key: "find", msg: "Enter text to find", default: None, optional: false },
    Ask::Text { key: "replace", msg: "Enter replacement text, or press Enter to find only", default: None, optional: true },
];

// Layers, layer states and layouts.
const LAYER_NEW: &[Ask] = &[Ask::Text { key: "name", msg: "Enter name for new layer", default: None, optional: false }];
const LAYER_DELETE: &[Ask] = &[Ask::Text { key: "name", msg: "Enter name of layer to delete", default: None, optional: false }];
const LAYERSTATE_DELETE: &[Ask] = &[Ask::Text { key: "name", msg: "Enter the name of the layer state to delete", default: None, optional: false }];
const LAYERSTATE_RESTORE: &[Ask] = &[Ask::Text { key: "name", msg: "Enter the name of the layer state to restore", default: None, optional: false }];
const LAYERSTATE_RENAME: &[Ask] = &[
    Ask::Text { key: "from", msg: "Enter the name of the layer state to rename", default: None, optional: false },
    Ask::Text { key: "to", msg: "Enter the new name", default: None, optional: false },
];
const LAYOUT_COPY: &[Ask] = &[
    Ask::Text { key: "from", msg: "Enter name of layout to copy", default: Some(current_layout), optional: false },
    Ask::Text { key: "to", msg: "Enter layout name for copy, or press Enter for the next free name", default: None, optional: true },
];
const LAYOUT_DELETE: &[Ask] = &[Ask::Text { key: "name", msg: "Enter name of layout to delete", default: Some(current_layout), optional: false }];
const LAYOUT_RENAME: &[Ask] = &[
    Ask::Text { key: "from", msg: "Enter layout to rename", default: Some(current_layout), optional: false },
    Ask::Text { key: "to", msg: "Enter new layout name", default: None, optional: false },
];

// LISP.
const LISP: &[Ask] = &[Ask::Text { key: "code", msg: "Enter a LISP expression", default: None, optional: false }];
const LISP_ENTDEL: &[Ask] = &[Ask::Objects { key: "handle", msg: "Select object to delete", one: true }];
const LISP_ENTMAKE: &[Ask] = &[Ask::Json { msg: "Enter the new object as JSON {common, kind, space?}" }];
const LISP_ENTMOD: &[Ask] =
    &[Ask::Objects { key: "handle", msg: "Select object to modify", one: true }, Ask::Json { msg: "Enter its new data as JSON {common, kind}" }];

// Tables: a cell is picked with a point.
const fn cell(msg: &'static str) -> Ask {
    Ask::Cell { msg, table: "handle", row: "row", col: "col" }
}
const TABLE_SET: &[Ask] =
    &[cell("Select a table cell"), Ask::Text { key: "text", msg: "Enter cell text (start with = for a formula)", default: None, optional: true }];
const TABLE_INSERTROW: &[Ask] = &[cell("Select a cell: the new row goes above it")];
const TABLE_INSERTCOL: &[Ask] = &[cell("Select a cell: the new column goes to its left")];
const TABLE_DELETEROW: &[Ask] = &[cell("Select a cell in the row to delete")];
const TABLE_DELETECOL: &[Ask] = &[cell("Select a cell in the column to delete")];
const TABLE_MERGE: &[Ask] =
    &[cell("Select the first cell to merge"), Ask::Cell { msg: "Select the opposite corner cell", table: "handle2", row: "row2", col: "col2" }];
const TABLE_UNMERGE: &[Ask] = &[cell("Select a merged cell")];
const TABLE_CELLSTYLE: &[Ask] = &[
    cell("Select a table cell"),
    Ask::Text { key: "style", msg: "Enter cell style name (such as Title, Header or Data)", default: None, optional: false },
];
const TABLE_FORMULA: &[Ask] = &[
    cell("Select the cell for the formula"),
    Ask::Choice {
        key: "function",
        msg: "Which formula?",
        options: &[
            ("Sum", "sum"),
            ("Average", "average"),
            ("Count", "count"),
            ("MIn", "min"),
            ("MAx", "max"),
            ("CEll", "cell"),
            ("Equation", "equation"),
        ],
    },
    Ask::If {
        when: |p| !function_is(p, "cell") && !function_is(p, "equation"),
        ask: &Ask::Text { key: "range", msg: "Enter the range (such as A2:A5), or press Enter for the cells above", default: None, optional: true },
    },
    Ask::If {
        when: |p| function_is(p, "cell"),
        ask: &Ask::Text { key: "cell", msg: "Enter the cell to refer to (such as A1)", default: None, optional: false },
    },
    Ask::If {
        when: |p| function_is(p, "equation"),
        ask: &Ask::Text { key: "expression", msg: "Enter the equation (such as A1*2)", default: None, optional: false },
    },
];

// Views.
const VIEW_SET: &[Ask] = &[
    Ask::Point { key: "center", msg: "Specify center point", default: Some(view_center), from: None },
    Ask::Number { key: "height", msg: "Enter view height", default: Some(view_height), integer: false },
];
const VPORTS_ACTIVATE: &[Ask] =
    &[Ask::Number { key: "index", msg: "Enter the number of the viewport to make current (from 1)", default: Some(|_, _| Some(1.0)), integer: true }];

/// The commands that ask for their parameters through [`AskRun`], with their questions.
static PROMPTED: &[Form] = &[
    form("layer.current", LAYER_CURRENT),
    form("laymcur", LAYMCUR),
    form("layiso", LAYISO),
    form("laymch", LAYMCH),
    form("layerstate.save", LAYERSTATE_SAVE),
    form("limits", LIMITS),
    form("base", BASE),
    form("import", IMPORT),
    form("attach", ATTACH),
    form("export", EXPORT),
    form("pdf.sheets", PDF_SHEETS).report(report_sheets),
    form("pdf.picture", PDF_PICTURE).report(|r| vec![format!("Sheet {} is in {}.", r["sheet"], r["path"].as_str().unwrap_or("the answer"))]),
    form("pdf.import", PDF_IMPORT).prepare(sheet_list),
    form("pdf.scale", PDF_SCALE).prepare(two_points),
    form("datalink", DATALINK),
    form("radius.measure", RADIUS),
    form("angle.measure", ANGLE),
    form("dimtedit.home", DIMENSION),
    form("dimtedit.left", DIMENSION),
    form("dimtedit.center", DIMENSION),
    form("dimtedit.right", DIMENSION),
    form("breakatpoint", BREAK_AT),
    form("leader", LEADER),
    form("blocks.dynamic", BLOCK_NAME).report(report_dynamic_block),
    form("blocks.reference", BLOCK_REFERENCE).report(report_properties),
    form("blocks.reference.grips", BLOCK_REFERENCE).report(report_grips),
    form("blocks.reference.set", BLOCK_REFERENCE_SET).report(report_properties),
    form("blocks.reference.grip", BLOCK_REFERENCE_GRIP).report(report_properties),
    form("wblock", WBLOCK).report(report_written),
    form("color", COLOR),
    form("lweight", LWEIGHT),
    form("dimstyle", DIMSTYLE),
    form("dimstyle.dimension", DIMSTYLE),
    form("dimstyle.current", DIMSTYLE_CURRENT),
    form("dimstyle.delete", DIMSTYLE_DELETE),
    form("dimstyle.rename", DIMSTYLE_RENAME),
    form("style", STYLE),
    form("style.current", STYLE_CURRENT),
    form("style.delete", STYLE_DELETE),
    form("style.rename", STYLE_RENAME),
    form("open", OPEN).report(report_opened),
    form("saveas", SAVEAS).report(report_saved),
    form("document.switch", DOCUMENT_SWITCH).prepare(drawing_from_one),
    form("find", FIND),
    form("layer.new", LAYER_NEW),
    form("layer.delete", LAYER_DELETE),
    form("layerstate.delete", LAYERSTATE_DELETE),
    form("layerstate.restore", LAYERSTATE_RESTORE),
    form("layerstate.rename", LAYERSTATE_RENAME),
    form("layout.copy", LAYOUT_COPY),
    form("layout.delete", LAYOUT_DELETE),
    form("layout.rename", LAYOUT_RENAME),
    form("lisp", LISP).report(report_lisp),
    form("lisp.entdel", LISP_ENTDEL).report(report_handle),
    form("lisp.entmake", LISP_ENTMAKE).report(report_handle),
    form("lisp.entmod", LISP_ENTMOD).report(report_handle),
    form("table.set", TABLE_SET),
    form("table.insertrow", TABLE_INSERTROW),
    form("table.insertcol", TABLE_INSERTCOL),
    form("table.deleterow", TABLE_DELETEROW),
    form("table.deletecol", TABLE_DELETECOL),
    form("table.merge", TABLE_MERGE).prepare(merge_corners),
    form("table.unmerge", TABLE_UNMERGE),
    form("table.cellstyle", TABLE_CELLSTYLE),
    form("table.formula", TABLE_FORMULA),
    form("view.set", VIEW_SET),
    form("vports.activate", VPORTS_ACTIVATE),
];

/// The prompting machine of the command `id`, when it is one of [`PROMPTED`].
pub fn machine(id: &str) -> Option<Box<dyn Interactive>> {
    PROMPTED.iter().find(|f| f.id == id).map(|f| Box::new(AskRun::new(f, "ASK")) as Box<dyn Interactive>)
}

/// For a command spec's `interactive` factory: its prompting machine.
pub fn factory(id: &str) -> Result<Box<dyn Interactive>> {
    machine(id).ok_or_else(|| EngineError::Internal(id.into(), "no prompts".into()))
}

/// The ids of the commands that ask for their parameters through [`AskRun`].
pub fn prompted_ids() -> impl Iterator<Item = &'static str> {
    PROMPTED.iter().map(|f| f.id)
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
    fn every_command_has_one_form() {
        let mut ids: Vec<&str> = prompted_ids().collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "a command is listed twice in PROMPTED");
    }

    #[test]
    fn messages_read_as_sentences() {
        assert_eq!(crate::as_sentence("no layer `X`"), "No layer `X`.");
        assert_eq!(crate::as_sentence("Done."), "Done.");
        assert_eq!(crate::as_sentence("  "), "Invalid answer.");
    }

    #[test]
    fn numbers_show_without_needless_decimals() {
        assert_eq!(number_text(3.0), "3");
        assert_eq!(number_text(0.25), "0.25");
        assert_eq!(number_text(1.0 / 3.0), "0.3333");
    }

    #[test]
    fn merge_corners_take_either_order() {
        let s = Session::new();
        let mut p = Map::new();
        for (k, v) in
            [("handle", json!("1A")), ("row", json!(3)), ("col", json!(2)), ("handle2", json!("1A")), ("row2", json!(1)), ("col2", json!(0))]
        {
            p.insert(k.into(), v);
        }
        assert!(merge_corners(&s, &mut p).is_ok());
        assert_eq!((p["row"].clone(), p["col"].clone(), p["rows"].clone(), p["cols"].clone()), (json!(1), json!(0), json!(3), json!(3)));
        assert!(p.get("row2").is_none());
        p.insert("handle2".into(), json!("2B"));
        p.insert("row2".into(), json!(0));
        p.insert("col2".into(), json!(0));
        assert!(merge_corners(&s, &mut p).is_err(), "cells of two tables");
    }
}
