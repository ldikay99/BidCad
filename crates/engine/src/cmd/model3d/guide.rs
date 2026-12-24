//! Step-by-step questions with a live preview for the 3D commands. A [`Guide`] lists what a
//! command needs; [`GuideRun`] asks for it one answer at a time, shows the result under the
//! cursor and runs the command's JSON form with the answers.

use std::collections::BTreeMap;

use bidcad_doc::{EntityKind, Model3d};
use bidcad_geom::Vec2;
use serde_json::{Map, Value, json};

use super::plan;
use crate::cmd::helpers::lwpoly;
use crate::cmd::machines::{SelOutcome, SelectPhase};
use crate::cmd::{find_command, point_param, points_param};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

type Answers = Map<String, Value>;

/// The answer Enter takes.
#[derive(Clone, Copy)]
pub enum Def {
    None,
    /// Enter leaves the answer out.
    Skip,
    /// A length: millimetres in a metric drawing, inches in an imperial one.
    Len(f64, f64),
    Num(f64),
    /// Worked out from the drawing and the answers so far.
    From(fn(&Session, &Map<String, Value>) -> Option<f64>),
}

/// One question.
#[derive(Clone, Copy)]
pub enum Q {
    /// A point; `from` is the earlier point the rubber band starts at.
    Point {
        key: &'static str,
        msg: &'static str,
        from: Option<&'static str>,
        optional: bool,
    },
    /// The opposite corner of a rectangle.
    Corner {
        key: &'static str,
        msg: &'static str,
        from: &'static str,
    },
    /// Points until Enter, at least `min`; Close ends a closed figure (stored as `close: true`).
    /// With `rise`, the Elevation option applies to the points that follow, with an upright
    /// stretch in between.
    Points {
        key: &'static str,
        first: &'static str,
        next: &'static str,
        min: usize,
        close: bool,
        rise: bool,
    },
    /// A length above zero: typed, or picked as the distance from an earlier point.
    Dist {
        key: &'static str,
        msg: &'static str,
        def: Def,
        from: Option<&'static str>,
    },
    /// Any number: an angle in degrees, an elevation, a count.
    Num {
        key: &'static str,
        msg: &'static str,
        def: Def,
    },
    /// One of `options` (keyword shown, value stored); Enter takes the first.
    Choice {
        key: &'static str,
        msg: &'static str,
        options: &'static [(&'static str, &'static str)],
    },
    /// Free text; empty is refused unless `optional`.
    Text {
        key: &'static str,
        msg: &'static str,
        optional: bool,
    },
    YesNo {
        key: &'static str,
        msg: &'static str,
        default: bool,
    },
    /// Objects as `handles`, or a single one as `handle` when `one`. Stored under `key`.
    Objects {
        key: &'static str,
        msg: &'static str,
        one: bool,
    },
    /// Asked only when `when` holds for the answers so far.
    If {
        when: fn(&Map<String, Value>) -> bool,
        ask: &'static Q,
    },
}

pub type Preview = fn(&Session, &Value) -> Result<Vec<Model3d>>;

/// A command's questions.
pub struct Guide {
    pub id: &'static str,
    pub steps: &'static [Q],
    /// Questions a keyword opens at any step.
    pub options: &'static [(&'static str, Q)],
    /// What the answers would make, drawn while asking.
    pub preview: Option<Preview>,
    /// Ask again after each one, until Enter or Esc (doors, components).
    pub repeat: bool,
    /// Start with the options as they were last set (the thickness of walls).
    pub sticky: bool,
    /// Parameters the step-by-step form always sets.
    pub fixed: &'static [(&'static str, bool)],
}

pub const fn guide(id: &'static str, steps: &'static [Q]) -> Guide {
    Guide { id, steps, options: &[], preview: None, repeat: false, sticky: false, fixed: &[] }
}

impl Guide {
    pub const fn options(self, options: &'static [(&'static str, Q)]) -> Guide {
        Guide { options, ..self }
    }
    pub const fn preview(self, p: Preview) -> Guide {
        Guide { preview: Some(p), ..self }
    }
    pub const fn repeat(self) -> Guide {
        Guide { repeat: true, ..self }
    }
    pub const fn sticky(self) -> Guide {
        Guide { sticky: true, ..self }
    }
    pub const fn fixed(self, fixed: &'static [(&'static str, bool)]) -> Guide {
        Guide { fixed, ..self }
    }
}

// Short constructors, so the tables of questions read as lists.
pub const fn point(key: &'static str, msg: &'static str) -> Q {
    Q::Point { key, msg, from: None, optional: false }
}
pub const fn point_from(key: &'static str, msg: &'static str, from: &'static str) -> Q {
    Q::Point { key, msg, from: Some(from), optional: false }
}
pub const fn dist(key: &'static str, msg: &'static str, mm: f64, inch: f64) -> Q {
    Q::Dist { key, msg, def: Def::Len(mm, inch), from: None }
}
pub const fn dist_from(key: &'static str, msg: &'static str, from: &'static str, mm: f64, inch: f64) -> Q {
    Q::Dist { key, msg, def: Def::Len(mm, inch), from: Some(from) }
}
pub const fn num(key: &'static str, msg: &'static str, v: f64) -> Q {
    Q::Num { key, msg, def: Def::Num(v) }
}
pub const fn objects(msg: &'static str) -> Q {
    Q::Objects { key: "handles", msg, one: false }
}
pub const fn object(key: &'static str, msg: &'static str) -> Q {
    Q::Objects { key, msg, one: true }
}

/// Every keyword that changes where or what a new object is.
pub const ELEVATION: (&str, Q) =
    ("Elevation", Q::Num { key: "elevation", msg: "Specify elevation of the base", def: Def::From(|s, _| Some(super::base_level(s))) });
pub const MATERIAL: (&str, Q) = ("Material", Q::Text { key: "material", msg: "Enter material name", optional: true });
pub const ROTATION: (&str, Q) = ("Rotation", Q::Num { key: "rotation", msg: "Specify rotation angle in degrees", def: Def::Num(0.0) });
pub const COMMON: &[(&str, Q)] = &[ELEVATION, ROTATION, MATERIAL];

const KW_UNDO: &str = "Undo";
const KW_CLOSE: &str = "Close";
const MAX_POINTS: usize = 10_000;
const MAX_TEXT: usize = 4096;
/// Most objects drawn in a preview.
const MAX_PREVIEW: usize = 200;

pub struct GuideRun {
    guide: &'static Guide,
    at: usize,
    /// The option question a keyword opened.
    option: Option<Q>,
    answers: Answers,
    /// What was answered before each question, to go back to.
    history: Vec<(usize, Answers)>,
    sel: SelectPhase,
    /// Points so far, with their elevation where one was given.
    points: Vec<(Vec2, Option<f64>)>,
    picked: bool,
    made: usize,
}

/// The interactive form of a command, from its guide.
pub fn run(guide: &'static Guide) -> Result<Box<dyn Interactive>> {
    Ok(Box::new(GuideRun {
        guide,
        at: 0,
        option: None,
        answers: Map::new(),
        history: Vec::new(),
        sel: SelectPhase::default(),
        points: Vec::new(),
        picked: false,
        made: 0,
    }))
}

fn say(msg: impl Into<String>) -> EngineError {
    EngineError::Other(msg.into())
}

/// A number as people type it.
pub fn number_text(v: f64) -> String {
    let t = format!("{v:.4}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" { "0".into() } else { t.into() }
}

fn unwrap_if(q: Q) -> Q {
    match q {
        Q::If { ask, .. } => unwrap_if(*ask),
        q => q,
    }
}

impl GuideRun {
    fn question(&self) -> Option<Q> {
        self.option.or_else(|| self.guide.steps.get(self.at).copied()).map(unwrap_if)
    }

    /// The remembered answer of an earlier run, else the built-in one.
    fn default(&self, s: &Session, key: &str, def: Def) -> Option<f64> {
        let built = match def {
            Def::None | Def::Skip => return None,
            // Follows the drawing (the current level): never what was typed for another object.
            Def::From(f) => return f(s, &self.answers).filter(|v| v.is_finite()),
            Def::Len(mm, inch) => super::length(s, mm, inch),
            Def::Num(v) => v,
        };
        s.model3d.remembered(self.guide.id, key).and_then(Value::as_f64).or(Some(built))
    }

    fn first_choice(&self, s: &Session, key: &str, options: &[(&'static str, &'static str)]) -> Option<(&'static str, &'static str)> {
        let last = s.model3d.remembered(self.guide.id, key).and_then(Value::as_str);
        options.iter().find(|(_, v)| Some(*v) == last).or(options.first()).copied()
    }

    /// Get ready for the question at `at`, past the ones that do not apply.
    fn enter(&mut self) {
        while let Some(Q::If { when, .. }) = self.guide.steps.get(self.at)
            && !when(&self.answers)
        {
            self.at += 1;
        }
        self.points.clear();
        self.sel = match self.question() {
            Some(Q::Objects { one: true, .. }) => SelectPhase::single(),
            _ => SelectPhase::default(),
        };
    }

    fn store(&mut self, s: &mut Session, key: &'static str, v: Value) -> Result<Step> {
        if self.option.take().is_some() {
            s.model3d.remember(self.guide.id, key, &v);
            // From here on at another height: an upright stretch joins the two levels.
            if let (true, Some(z), Some((p, _)), true) = (key == "elevation", v.as_f64(), self.points.last().copied(), self.rises()) {
                // The points so far stay at the height they were drawn at.
                let usual = self.guide.options.iter().find_map(|(_, q)| match q {
                    Q::Num { key: "elevation", def, .. } => self.default(s, key, *def),
                    _ => None,
                });
                self.points.iter_mut().for_each(|p| p.1 = p.1.or(usual));
                self.points.push((p, Some(z)));
            }
            if v.is_null() {
                self.answers.remove(key);
            } else {
                self.answers.insert(key.into(), v);
            }
            // The option can make the question that was waiting unnecessary.
            let skipped = matches!(self.guide.steps.get(self.at), Some(Q::If { when, .. }) if !when(&self.answers));
            if skipped {
                self.history.push((self.at, self.answers.clone()));
                self.enter();
                if self.at >= self.guide.steps.len() {
                    return self.finish(s);
                }
            }
            return Ok(Step::Continue);
        }
        self.history.push((self.at, self.answers.clone()));
        if v.is_number() || v.is_string() {
            s.model3d.remember(self.guide.id, key, &v);
        }
        if !v.is_null() {
            self.answers.insert(key.into(), v);
        }
        self.at += 1;
        self.enter();
        if self.at >= self.guide.steps.len() {
            return self.finish(s);
        }
        // Only questions that Enter may skip are left: what cannot work with the answers so far
        // is refused now, while the answer that is wrong can still be given again.
        if let (true, Some(preview)) = (self.only_optional_left(), self.guide.preview)
            && let Err(e) = preview(s, &Value::Object(self.answers.clone()))
        {
            self.back();
            return Err(say(crate::as_sentence(&e.reprompt_message())));
        }
        Ok(Step::Continue)
    }

    fn only_optional_left(&self) -> bool {
        self.guide.steps.iter().skip(self.at).all(|q| matches!(unwrap_if(*q), Q::Point { optional: true, .. } | Q::Text { optional: true, .. }))
    }

    /// Run the command with the answers; when it refuses them, ask the last question again.
    fn finish(&mut self, s: &mut Session) -> Result<Step> {
        let Some(spec) = find_command(self.guide.id) else { return Err(say("This command is not in the list of commands.")) };
        let before = s.state().ok().map(|st| (st.doc.clone(), st.selection.clone()));
        match (spec.run)(s, &Value::Object(self.answers.clone())) {
            Ok(r) => {
                if let Some(m) = r.get("message").and_then(Value::as_str) {
                    s.echo(m.to_string());
                }
                if self.picked {
                    s.set_selection(Vec::new());
                }
                if !self.guide.repeat {
                    return Ok(Step::Done);
                }
                self.made += 1;
                // The options stay for the next one; what the steps asked is asked again.
                let steps: Vec<&str> = self.guide.steps.iter().map(|q| key_of(*q)).collect();
                self.answers.retain(|k, _| !steps.contains(&k.as_str()) && k != "close");
                self.history.clear();
                self.at = 0;
                self.enter();
                Ok(Step::Continue)
            }
            Err(e) => {
                if let (Some((doc, sel)), Ok(st)) = (before, s.state_mut()) {
                    st.doc = doc;
                    st.selection = sel;
                }
                self.back();
                Err(say(crate::as_sentence(&e.reprompt_message())))
            }
        }
    }

    fn back(&mut self) {
        if let Some((at, answers)) = self.history.pop() {
            // Options answered since then stay.
            let steps: Vec<&str> = self.guide.steps.iter().map(|q| key_of(*q)).collect();
            let options: Vec<(String, Value)> =
                self.answers.iter().filter(|(k, _)| !steps.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
            self.answers = answers;
            self.answers.extend(options);
            self.at = at;
            let points = std::mem::take(&mut self.points);
            self.enter();
            self.points = points;
        }
    }

    fn option_of(&self, typed: &str, s: &Session) -> Option<Q> {
        if self.option.is_some() {
            return None;
        }
        let k = self.prompt(s).match_keyword(typed)?;
        self.guide.options.iter().find(|(name, _)| *name == k).map(|(_, q)| *q)
    }

    fn rises(&self) -> bool {
        matches!(self.guide.steps.get(self.at).copied().map(unwrap_if), Some(Q::Points { rise: true, .. }))
    }

    /// The elevation of the next point of a path that can rise.
    fn level(&self) -> Option<f64> {
        self.answers.get("elevation").and_then(Value::as_f64).filter(|_| self.rises())
    }

    fn origin(&self, key: Option<&str>) -> Option<Vec2> {
        let p = Value::Object(self.answers.clone());
        let key = key?;
        point_param(&p, key).or_else(|| points_param(&p, key).and_then(|v| v.last().copied()))
    }

    fn points_done(&mut self, s: &mut Session, key: &'static str, close: bool) -> Result<Step> {
        let v = points_json(&self.points);
        if close {
            self.answers.insert("close".into(), json!(true));
        }
        let r = self.store(s, key, v);
        if r.is_ok() {
            self.points.clear();
        }
        r
    }

    /// The answers with `cursor` for the question being asked and defaults for the ones after it.
    fn guess(&self, s: &Session, cursor: Vec2) -> Value {
        let mut a = self.answers.clone();
        let steps = self.guide.steps.iter().skip(self.at);
        for (i, q) in steps.enumerate() {
            let now = i == 0 && self.option.is_none();
            let q = match *q {
                Q::If { when, .. } if !when(&a) => continue,
                q => unwrap_if(q),
            };
            let at = json!([cursor.x, cursor.y]);
            let v = match q {
                Q::Point { .. } | Q::Corner { .. } if now => at,
                Q::Points { key, close, .. } if now => {
                    let mut p = self.points.clone();
                    p.push((cursor, self.level()));
                    // An outline shows closed while it is drawn.
                    if close && key == "outline" && p.len() < 3 {
                        return Value::Object(a);
                    }
                    points_json(&p)
                }
                Q::Dist { key, def, from, .. } => match self.origin(from).map(|f| f.dist(cursor)).filter(|d| now && *d > 0.0) {
                    Some(d) => json!(d),
                    None => json!(self.default(s, key, def)),
                },
                Q::Num { key, def, .. } => json!(self.default(s, key, def)),
                Q::Choice { key, options, .. } => json!(self.first_choice(s, key, options).map(|c| c.1)),
                Q::YesNo { default, .. } => json!(default),
                _ => continue,
            };
            if !v.is_null() {
                a.insert(key_of(q).into(), v);
            }
        }
        Value::Object(a)
    }
}

fn key_of(q: Q) -> &'static str {
    match unwrap_if(q) {
        Q::Point { key, .. }
        | Q::Corner { key, .. }
        | Q::Points { key, .. }
        | Q::Dist { key, .. }
        | Q::Num { key, .. }
        | Q::Choice { key, .. }
        | Q::Text { key, .. }
        | Q::YesNo { key, .. }
        | Q::Objects { key, .. } => key,
        Q::If { .. } => "",
    }
}

/// What a text answer says; `None` for inputs that are not answers here.
fn typed(i: &Input) -> Option<&str> {
    match i {
        Input::Text(t) | Input::Keyword(t) => Some(t.trim()),
        Input::Enter => Some(""),
        _ => None,
    }
}

impl Interactive for GuideRun {
    fn name(&self) -> &'static str {
        find_command(self.guide.id).map_or(self.guide.id, |c| c.label)
    }

    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.answers.extend(self.guide.fixed.iter().map(|(k, v)| ((*k).to_string(), json!(v))));
        if self.guide.sticky {
            let kept: Vec<(&str, &str, Value)> = self
                .guide
                .options
                .iter()
                .filter_map(|(name, q)| Some((*name, key_of(*q), s.model3d.remembered(self.guide.id, key_of(*q))?.clone())))
                .collect();
            if !kept.is_empty() {
                let shown = |v: &Value| v.as_f64().map(number_text).or_else(|| v.as_str().map(str::to_string)).unwrap_or_default();
                let list: Vec<String> = kept.iter().map(|(n, _, v)| format!("{} = {}", n.to_ascii_lowercase(), shown(v))).collect();
                s.echo(format!("Current settings: {}", list.join(", ")));
            }
            self.answers.extend(kept.into_iter().map(|(_, k, v)| (k.to_string(), v)));
        }
        self.enter();
        if let Some(Q::Objects { key, one, .. }) = self.question() {
            let sel = SelectPhase::begin(s);
            if sel.done && (!one || sel.picked.len() == 1) {
                let v = handles_json(&sel.picked, one);
                return self.store(s, key, v);
            }
        }
        Ok(Step::Continue)
    }

    fn prompt(&self, s: &Session) -> Prompt {
        let Some(q) = self.question() else { return Prompt::new("Press Enter", Accept::TEXT) };
        let mut keywords: Vec<&str> = Vec::new();
        let mut p = match q {
            Q::Point { msg, from, .. } => Prompt::new(msg, Accept::POINT).base_opt(self.origin(from)),
            Q::Corner { msg, from, .. } => {
                let p = Prompt::new(msg, Accept::POINT);
                match self.origin(Some(from)) {
                    Some(c) => p.corner(c),
                    None => p,
                }
            }
            Q::Points { first, next, min, close, .. } => {
                if close && self.points.len() > 2 {
                    keywords.push(KW_CLOSE);
                }
                if !self.points.is_empty() {
                    keywords.push(KW_UNDO);
                }
                let _ = min;
                Prompt::new(if self.points.is_empty() { first } else { next }, Accept::POINT).base_opt(self.points.last().map(|p| p.0))
            }
            Q::Dist { key, msg, def, from } => {
                let from = self.origin(from);
                let accept = if from.is_some() { Accept::POINT_OR_NUMBER } else { Accept::NUMBER };
                let p = Prompt::new(msg, accept).base_opt(from).distance();
                self.default(s, key, def).map(|d| p.clone().default(number_text(d))).unwrap_or(p)
            }
            Q::Num { key, msg, def } => {
                let p = Prompt::new(msg, Accept::NUMBER);
                self.default(s, key, def).map(|d| p.clone().default(number_text(d))).unwrap_or(p)
            }
            Q::Choice { key, msg, options } => {
                let k: Vec<&str> = options.iter().map(|o| o.0).collect();
                let p = Prompt::new(msg, Accept::TEXT).choice(&k);
                return self.first_choice(s, key, options).map(|c| p.clone().default(c.0)).unwrap_or(p);
            }
            Q::Text { msg, .. } => return Prompt::new(msg, Accept::TEXT),
            Q::YesNo { msg, default, .. } => {
                return Prompt::new(msg, Accept::TEXT).choice(&["Yes", "No"]).default(if default { "Yes" } else { "No" });
            }
            Q::Objects { msg, .. } => {
                return if self.sel.removing { self.sel.prompt() } else { Prompt::new(msg, Accept::SELECT) };
            }
            Q::If { .. } => return Prompt::new("Press Enter", Accept::TEXT),
        };
        if self.option.is_none() {
            keywords.extend(self.guide.options.iter().map(|o| o.0));
        }
        p = p.kw(&keywords);
        p
    }

    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let Some(q) = self.question() else { return Ok(Step::Done) };
        if let Q::Objects { key, one, .. } = q {
            return match self.sel.feed(s, &i)? {
                SelOutcome::More => Ok(Step::Continue),
                SelOutcome::Empty if self.option.take().is_some() => Ok(Step::Continue),
                SelOutcome::Empty => Ok(Step::Done),
                SelOutcome::Done(hs) => {
                    self.picked = true;
                    let v = handles_json(&hs, one);
                    self.store(s, key, v)
                }
            };
        }
        if let Some(t) = typed(&i).filter(|t| !t.is_empty())
            && let Some(o) = self.option_of(t, s)
        {
            self.option = Some(o);
            self.sel = if matches!(o, Q::Objects { one: true, .. }) { SelectPhase::single() } else { SelectPhase::default() };
            // A path of its own replaces the points picked so far.
            if matches!(o, Q::Points { .. }) {
                self.points.clear();
            }
            return Ok(Step::Continue);
        }
        match q {
            Q::Point { key, optional, .. } => match i {
                Input::Point(p) => self.store(s, key, json!([p.x, p.y])),
                Input::Enter if optional => self.store(s, key, Value::Null),
                Input::Enter if self.at == 0 || self.guide.repeat => Ok(Step::Done),
                Input::Enter => Err(say("Pick a point or type its coordinates.")),
                _ => Err(say("Pick a point, or type its coordinates as x,y.")),
            },
            Q::Corner { key, from, .. } => match i {
                Input::Point(p) if self.origin(Some(from)).is_some_and(|c| (c.x - p.x).abs() < 1e-9 || (c.y - p.y).abs() < 1e-9) => {
                    Err(say("The corners must be apart in both directions: pick another point."))
                }
                Input::Point(p) => self.store(s, key, json!([p.x, p.y])),
                _ => Err(say("Pick the opposite corner, or type its coordinates as x,y.")),
            },
            Q::Points { key, min, close, .. } => match i {
                Input::Point(p) => {
                    if self.points.len() >= MAX_POINTS {
                        return Err(say(format!("Use at most {MAX_POINTS} points.")));
                    }
                    let z = self.level();
                    if self.points.last().is_some_and(|l| l.0.near(p, 1e-12) && l.1 == z) {
                        return Err(say("That is the same point again: pick another one."));
                    }
                    self.points.push((p, z));
                    Ok(Step::Continue)
                }
                Input::Enter if self.points.is_empty() && self.option.take().is_some() => Ok(Step::Continue),
                Input::Enter if self.points.is_empty() && self.at == 0 => Ok(Step::Done),
                Input::Enter if self.points.len() >= min => self.points_done(s, key, false),
                Input::Enter => Err(say(format!("At least {min} points are needed."))),
                Input::Text(_) | Input::Keyword(_) => {
                    let k = typed(&i).and_then(|t| self.prompt(s).match_keyword(t));
                    match k.as_deref() {
                        Some(KW_UNDO) => {
                            self.points.pop();
                            Ok(Step::Continue)
                        }
                        Some(KW_CLOSE) if close => self.points_done(s, key, true),
                        _ => Err(say("Pick a point, or type its coordinates as x,y.")),
                    }
                }
                _ => Ok(Step::Continue),
            },
            Q::Dist { key, def, from, .. } => {
                let d = match &i {
                    Input::Point(p) => self.origin(from).map(|f| f.dist(*p)).ok_or_else(|| say("Type a distance."))?,
                    _ => match typed(&i) {
                        Some("") => match (self.default(s, key, def), def) {
                            (Some(d), _) => d,
                            (None, Def::Skip) => return self.store(s, key, Value::Null),
                            _ => return Err(say("Type a distance greater than zero.")),
                        },
                        Some(t) => crate::cmd::machines::number(t).ok_or_else(|| say("Type a distance greater than zero."))?,
                        None => return Ok(Step::Continue),
                    },
                };
                if !(d.is_finite() && d > 0.0 && d <= bidcad_geom::MAX_COORD) {
                    return Err(say("The distance must be greater than zero."));
                }
                self.store(s, key, json!(d))
            }
            Q::Num { key, def, .. } => {
                let v = match typed(&i) {
                    Some("") => match (self.default(s, key, def), def) {
                        (Some(d), _) => d,
                        (None, Def::Skip) => return self.store(s, key, Value::Null),
                        _ => return Err(say("Type a number.")),
                    },
                    Some(t) => crate::cmd::machines::number(t).ok_or_else(|| say("Type a number."))?,
                    None => return Ok(Step::Continue),
                };
                if !bidcad_geom::in_range(v) {
                    return Err(say("That number is too large."));
                }
                self.store(s, key, json!(v))
            }
            Q::Choice { key, options, .. } => {
                let v = match typed(&i) {
                    Some("") => self.first_choice(s, key, options),
                    Some(t) => {
                        let k = self.prompt(s).match_keyword(t);
                        options.iter().copied().find(|o| Some(o.0) == k.as_deref() || o.1.eq_ignore_ascii_case(t))
                    }
                    None => return Ok(Step::Continue),
                };
                match v {
                    Some((_, v)) => self.store(s, key, json!(v)),
                    None => Err(say(format!("Choose one of: {}.", options.iter().map(|o| o.0).collect::<Vec<_>>().join(", ")))),
                }
            }
            Q::Text { key, optional, .. } => match typed(&i) {
                Some("") if optional => self.store(s, key, Value::Null),
                Some("") if self.at == 0 && self.option.is_none() => Ok(Step::Done),
                Some("") => Err(say("Type an answer.")),
                Some(t) if t.len() > MAX_TEXT => Err(say(format!("Use at most {MAX_TEXT} characters."))),
                Some(t) => {
                    let t = json!(t);
                    self.store(s, key, t)
                }
                None => Ok(Step::Continue),
            },
            Q::YesNo { key, default, .. } => {
                let v = match typed(&i) {
                    Some("") => Some(default),
                    Some(t) => self.prompt(s).match_keyword(t).map(|k| k == "Yes"),
                    None => return Ok(Step::Continue),
                };
                match v {
                    Some(v) => self.store(s, key, json!(v)),
                    None => Err(say("Answer Yes or No.")),
                }
            }
            Q::Objects { .. } | Q::If { .. } => Ok(Step::Continue),
        }
    }

    fn preview(&self, s: &Session, cursor: Vec2) -> Vec<EntityKind> {
        let mut out = Vec::new();
        if let Some(Q::Points { .. }) = self.question()
            && !self.points.is_empty()
        {
            let line: Vec<_> = self.points.iter().map(|p| p.0).chain([cursor]).map(bidcad_geom::PolyVertex::new).collect();
            out.push(lwpoly(line, false));
        }
        let Some(build) = self.guide.preview else { return out };
        if let Ok(ms) = build(s, &self.guess(s, cursor)) {
            let shown = ms.iter().take(MAX_PREVIEW).filter(|m| super::check::shape(&m.shape).is_ok());
            out.extend(shown.flat_map(plan::outlines).map(|(v, closed)| lwpoly(v, closed)));
        }
        out
    }
}

fn points_json(pts: &[(Vec2, Option<f64>)]) -> Value {
    let one = |(p, z): &(Vec2, Option<f64>)| z.map_or(json!([p.x, p.y]), |z| json!([p.x, p.y, z]));
    Value::Array(pts.iter().map(one).collect())
}

fn handles_json(hs: &[bidcad_doc::Handle], one: bool) -> Value {
    if one { json!(hs.first().map(|h| h.hex())) } else { json!(hs.iter().map(|h| h.hex()).collect::<Vec<_>>()) }
}

/// What the session remembers for the 3D commands: the last answers, offered as defaults.
#[derive(Clone, Debug, Default)]
pub struct Memory {
    last: BTreeMap<(String, String), Value>,
}

impl Memory {
    pub fn remembered(&self, id: &str, key: &str) -> Option<&Value> {
        self.last.get(&(id.to_string(), key.to_string()))
    }
    fn remember(&mut self, id: &str, key: &str, v: &Value) {
        // Positions and names belong to one object; sizes and kinds are worth offering again.
        if (v.is_number() || v.as_str().is_some_and(|t| t.len() < 40)) && !matches!(key, "elevation" | "rotation" | "name" | "path" | "material") {
            self.last.insert((id.to_string(), key.to_string()), v.clone());
        }
    }
}
