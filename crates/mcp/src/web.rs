//! What an AI may do on the web, and what somebody may do who only looks at a drawing.
//!
//! `web-tools.json` says all of it: a tool or a command that is not in it does not exist there. This
//! module reads that file and answers one question, [`may`]. It uses nothing of the engine and nothing
//! of the network, so whoever has to ask (the tab before it runs a call, the server before it passes one
//! on) gets the same answer. A file that cannot be read allows nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde_json::{Map, Value};

use crate::schema;

/// The file itself: `tools/list` on the web is answered from it.
pub const FILE: &str = include_str!("../web-tools.json");

/// Most letters of a name that an answer repeats.
const SHOWN: usize = 60;

/// For whom something shall run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// An AI that a person let into the drawing.
    Ai,
    /// A person without the right to edit: an owner without a seat, or somebody whose membership ended.
    Look,
}

/// What shall run.
#[derive(Clone, Copy, Debug)]
pub enum What<'a> {
    /// A tool with its arguments.
    Tool(&'a str, &'a Value),
    /// A command with its parameters; `None` when it is started as if typed, and asks for them.
    Command(&'a str, Option<&'a Value>),
}

/// What a tool does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Changes nothing.
    Read,
    /// Changes the drawing, in one undo step.
    Draw,
    /// Makes a picture, a video or a file.
    Make,
}

/// A tool of the web.
#[derive(Clone, Debug)]
pub struct Tool {
    pub name: String,
    /// The tool of this crate that it is; `None` for one that only the web has.
    pub from: Option<String>,
    pub effect: Effect,
    /// May take [`Limits::seconds_long`].
    pub long: bool,
    pub title: String,
    pub description: String,
    pub schema: Value,
    names: BTreeSet<String>,
    data: BTreeSet<String>,
}

/// Which parameters a command takes.
#[derive(Clone, Debug, Default)]
pub struct Takes {
    /// Only these, when given.
    pub only: Option<BTreeSet<String>>,
    pub need: BTreeSet<String>,
    /// The only values of a parameter, in small letters.
    pub values: BTreeMap<String, BTreeSet<String>>,
}

/// Whether a command runs for somebody who only looks.
#[derive(Clone, Debug)]
pub enum Look {
    No,
    Yes,
    /// Only with these parameters, so not without any: its prompts could change the drawing.
    With(Takes),
}

/// A command of the engine.
#[derive(Clone, Debug)]
pub struct Command {
    pub id: String,
    pub aka: Vec<String>,
    pub ai: bool,
    pub look: Look,
    /// What the command does that decides it.
    pub why: String,
    /// What to do instead of a refused one.
    pub instead: String,
    pub takes: Takes,
    /// Parameters that are never taken.
    pub refuse: BTreeSet<String>,
    /// Parameters that name an object, although others name a file with that word.
    pub objects: BTreeSet<String>,
    names: BTreeSet<String>,
    data: BTreeSet<String>,
    /// The parameter that names a variable, and whether it is only read.
    variable: Option<(String, bool)>,
}

/// How large and how long a call may be.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub request_bytes: usize,
    pub text_bytes: usize,
    pub depth: usize,
    pub picture_side: u64,
    pub picture_bytes: usize,
    pub seconds: u64,
    pub seconds_long: u64,
}

/// The whole file, read.
#[derive(Clone, Debug)]
pub struct Rules {
    pub limits: Limits,
    pub tools: Vec<Tool>,
    commands: BTreeMap<String, Command>,
    /// The id of each short name.
    aka: BTreeMap<String, String>,
    /// Names of parameters that would name a file or carry a program, as [`plain`] writes them.
    refused: BTreeSet<String>,
    set: BTreeSet<String>,
    read: BTreeSet<String>,
}

/// Whether `what` may run for `who`. `Err` says in plain words why not and what to do instead.
pub fn may(who: Who, what: What<'_>) -> Result<(), String> {
    rules()?.may(who, what)
}

/// The rules of [`FILE`].
pub fn rules() -> Result<&'static Rules, String> {
    static RULES: OnceLock<Result<Rules, String>> = OnceLock::new();
    RULES
        .get_or_init(|| Rules::read(FILE))
        .as_ref()
        .map_err(|_| "BidCad cannot read its list of what may run, so nothing runs: tell the person to load the page again.".to_string())
}

// ---------- reading the file ----------

fn known(o: &Map<String, Value>, at: &str, keys: &[&str]) -> Result<(), String> {
    // A misspelt limit must not become no limit.
    match o.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(k) => Err(format!("{at}: `{k}` is not a field")),
        None => Ok(()),
    }
}

fn object<'a>(v: &'a Value, at: &str) -> Result<&'a Map<String, Value>, String> {
    v.as_object().ok_or_else(|| format!("{at} must be an object"))
}

fn string(o: &Map<String, Value>, at: &str, key: &str) -> Result<String, String> {
    let t = o.get(key).and_then(Value::as_str).unwrap_or_default();
    if t.trim().is_empty() { Err(format!("{at}: `{key}` is missing")) } else { Ok(t.to_string()) }
}

fn flag(o: &Map<String, Value>, at: &str, key: &str) -> Result<bool, String> {
    o.get(key).and_then(Value::as_bool).ok_or_else(|| format!("{at}: `{key}` must be true or false"))
}

fn list(o: &Map<String, Value>, at: &str, key: &str) -> Result<Option<Vec<String>>, String> {
    let Some(v) = o.get(key) else { return Ok(None) };
    let texts = v.as_array().and_then(|a| a.iter().map(|x| x.as_str().map(str::to_string)).collect::<Option<Vec<_>>>());
    texts.map(Some).ok_or_else(|| format!("{at}: `{key}` must be a list of names"))
}

fn set(o: &Map<String, Value>, at: &str, key: &str) -> Result<BTreeSet<String>, String> {
    Ok(list(o, at, key)?.unwrap_or_default().into_iter().collect())
}

fn whole(o: &Map<String, Value>, at: &str, key: &str) -> Result<u64, String> {
    o.get(key).and_then(Value::as_u64).filter(|n| *n > 0).ok_or_else(|| format!("{at}: `{key}` must be a whole number above 0"))
}

fn takes(o: &Map<String, Value>, at: &str) -> Result<Takes, String> {
    let mut values = BTreeMap::new();
    if let Some(v) = o.get("values") {
        for k in object(v, at)?.keys() {
            values.insert(k.clone(), set(object(v, at)?, at, k)?);
        }
    }
    Ok(Takes { only: list(o, at, "only")?.map(|l| l.into_iter().collect()), need: set(o, at, "need")?, values })
}

fn tool(v: &Value) -> Result<Tool, String> {
    let o = object(v, "a tool")?;
    let name = string(o, "a tool", "name")?;
    known(o, &name, &["name", "from", "effect", "long", "title", "description", "schema", "names", "data"])?;
    let effect = match o.get("effect").and_then(Value::as_str) {
        Some("read") => Effect::Read,
        Some("draw") => Effect::Draw,
        Some("make") => Effect::Make,
        _ => return Err(format!("{name}: `effect` must be read, draw or make")),
    };
    let schema = o.get("schema").cloned().unwrap_or_default();
    if schema["additionalProperties"] != Value::Bool(false) || !schema["properties"].is_object() {
        return Err(format!("{name}: the schema must name every field"));
    }
    Ok(Tool {
        from: o.get("from").and_then(Value::as_str).map(str::to_string),
        effect,
        long: flag(o, &name, "long")?,
        title: string(o, &name, "title")?,
        description: string(o, &name, "description")?,
        schema,
        names: set(o, &name, "names")?,
        data: set(o, &name, "data")?,
        name,
    })
}

fn command(v: &Value) -> Result<Command, String> {
    let o = object(v, "a command")?;
    let id = string(o, "a command", "id")?;
    let keys = ["id", "aka", "ai", "look", "why", "do", "refuse", "only", "need", "values", "variable", "objects", "names", "data"];
    known(o, &id, &keys)?;
    let look = match o.get("look") {
        Some(Value::Bool(true)) => Look::Yes,
        Some(Value::Bool(false)) => Look::No,
        Some(Value::Object(w)) => {
            known(w, &id, &["only", "need", "values"])?;
            let t = takes(w, &id)?;
            if t.only.is_none() {
                return Err(format!("{id}: `look` must say which parameters it takes (`only`)"));
            }
            Look::With(t)
        }
        _ => return Err(format!("{id}: `look` must be true, false or the parameters it takes")),
    };
    let variable = match o.get("variable") {
        None => None,
        Some(v) => match object(v, &id)?.iter().next() {
            Some((k, Value::String(t))) if t == "set" || t == "read" => Some((k.clone(), t == "read")),
            _ => return Err(format!("{id}: `variable` must be {{\"parameter\": \"set\"}} or {{\"parameter\": \"read\"}}")),
        },
    };
    Ok(Command {
        aka: list(o, &id, "aka")?.unwrap_or_default(),
        ai: flag(o, &id, "ai")?,
        look,
        why: string(o, &id, "why")?,
        instead: o.get("do").and_then(Value::as_str).unwrap_or_default().to_string(),
        takes: takes(o, &id)?,
        refuse: set(o, &id, "refuse")?,
        objects: set(o, &id, "objects")?,
        names: set(o, &id, "names")?,
        data: set(o, &id, "data")?,
        variable,
        id,
    })
}

impl Rules {
    /// Read the text of a file like [`FILE`]. A field it does not know, a missing one or two entries of
    /// one name are errors: nothing is allowed by a mistake of spelling.
    pub fn read(text: &str) -> Result<Rules, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        let o = object(&v, "the file")?;
        known(o, "the file", &["about", "limits", "refused_names", "variables", "tools", "commands"])?;
        let part = |k: &str| object(o.get(k).unwrap_or(&Value::Null), k);
        let l = part("limits")?;
        known(l, "limits", &["request_bytes", "text_bytes", "depth", "picture_side", "picture_bytes", "seconds", "seconds_long"])?;
        let size = |k: &str| whole(l, "limits", k).and_then(|n| usize::try_from(n).map_err(|_| format!("limits: `{k}` is too large")));
        let limits = Limits {
            request_bytes: size("request_bytes")?,
            text_bytes: size("text_bytes")?,
            // Deeper is not followed anywhere: the stack stays small whatever the file says.
            depth: size("depth")?.min(100),
            picture_side: whole(l, "limits", "picture_side")?,
            picture_bytes: size("picture_bytes")?,
            seconds: whole(l, "limits", "seconds")?,
            seconds_long: whole(l, "limits", "seconds_long")?,
        };
        let vars = part("variables")?;
        known(vars, "variables", &["set", "read"])?;
        let entries = |k: &str| o.get(k).and_then(Value::as_array).filter(|a| !a.is_empty()).ok_or_else(|| format!("`{k}` must be a list"));
        let mut tools: Vec<Tool> = Vec::new();
        for v in entries("tools")? {
            let t = tool(v)?;
            if tools.iter().any(|x| x.name == t.name) {
                return Err(format!("{} is there twice", t.name));
            }
            tools.push(t);
        }
        let (mut commands, mut aka) = (BTreeMap::new(), BTreeMap::new());
        for v in entries("commands")? {
            let c = command(v)?;
            for a in &c.aka {
                if aka.insert(a.to_ascii_lowercase(), c.id.clone()).is_some() {
                    return Err(format!("the short name {a} is there twice"));
                }
            }
            if let Some(old) = commands.insert(c.id.clone(), c) {
                return Err(format!("{} is there twice", old.id));
            }
        }
        let refused: BTreeSet<String> = set(o, "the file", "refused_names")?.iter().map(|n| plain(n)).collect();
        if refused.is_empty() {
            return Err("`refused_names` is empty".into());
        }
        Ok(Rules { limits, tools, commands, aka, refused, set: set(vars, "variables", "set")?, read: set(vars, "variables", "read")? })
    }

    pub fn tool(&self, name: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.name == name)
    }

    /// The commands in the order of their ids.
    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        self.commands.values()
    }

    /// The command an id, a short name or a typed form such as `'_zoom` or `-LAYER` means.
    pub fn command(&self, name: &str) -> Option<&Command> {
        // No id and no short name is longer; a hostile one is not copied.
        if name.len() > 100 {
            return None;
        }
        let l = name.trim().to_ascii_lowercase();
        let find = |n: &str| self.commands.get(n).or_else(|| self.aka.get(n).and_then(|id| self.commands.get(id)));
        let typed = l.trim_start_matches(['\'', '_', '.']);
        // A form with a hyphen of its own (-ATTEDIT) is another command than the one it is written like.
        find(&l).or_else(|| find(typed)).or_else(|| find(typed.trim_start_matches(['\'', '_', '.', '-'])))
    }

    /// Whether `what` may run for `who`; `Err` says why not.
    pub fn may(&self, who: Who, what: What<'_>) -> Result<(), String> {
        let mut size = 0;
        match what {
            What::Tool(name, args) => self.may_tool(who, name, args),
            What::Command(name, params) => self.may_command(who, name, params, 0, &mut size),
        }
    }

    fn may_tool(&self, who: Who, name: &str, args: &Value) -> Result<(), String> {
        let Some(t) = self.tool(name) else {
            let all: Vec<&str> = self.tools.iter().map(|t| t.name.as_str()).collect();
            return Err(format!("There is no tool `{}` here; use one of: {}.", shown(name), all.join(", ")));
        };
        if who == Who::Look {
            return Err("An AI cannot work here, because this person can look at the drawing but not change it.".into());
        }
        let none = BTreeSet::new();
        let taker = Taker { who, id: &t.name, why: "", refuse: &none, objects: &none, names: &t.names, data: &t.data };
        self.walk(&taker, "", args, 0, &mut 0)?;
        schema::check(args, &t.schema).map_err(|e| format!("The arguments of {} do not fit: {e}.", t.name))
    }

    fn may_command(&self, who: Who, name: &str, params: Option<&Value>, depth: usize, size: &mut usize) -> Result<(), String> {
        let Some(c) = self.command(name) else {
            return Err(format!("There is no command `{}` here; find the right one with list_commands.", shown(name)));
        };
        let id = c.id.as_str();
        let part = match (who, &c.look) {
            (Who::Ai, _) if !c.ai => return Err(format!("`{id}` is not for an AI. {} {}", c.why, c.instead).trim_end().to_string()),
            // The engine takes ids in any letters, and nothing else.
            (Who::Ai, _) if !name.eq_ignore_ascii_case(id) => return Err(format!("Write this command as `{id}`, its id.")),
            (Who::Ai, _) if params.is_none() => return Err(format!("Give `{id}` its parameters, {{}} when it needs none.")),
            (Who::Ai, _) => Some(&c.takes),
            (Who::Look, Look::No) => {
                return Err(format!("`{id}` does not run, because you can look at this drawing but not change it."));
            }
            (Who::Look, Look::Yes) => None,
            (Who::Look, Look::With(_)) if params.is_none() => {
                return Err(format!("`{id}` could change the drawing, which you can only look at, so it does not start without its parameters."));
            }
            (Who::Look, Look::With(t)) => Some(t),
        };
        let empty = Map::new();
        let p = match params {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(o)) => o,
            Some(_) => return Err(format!("The parameters of `{id}` must be an object, such as {{\"handles\": [\"2F\"]}}.")),
        };
        if let Some(t) = part {
            fits(id, t, p)?;
        }
        if who == Who::Ai
            && let Some((k, reads)) = &c.variable
        {
            let given = p.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_ascii_uppercase();
            if !(self.set.contains(&given) || *reads && self.read.contains(&given)) {
                return Err(format!(
                    "`{}` is not a variable of the drawing that an AI may use; the settings of the person stay as they are.",
                    shown(&given)
                ));
            }
        }
        let taker = Taker { who, id, why: &c.why, refuse: &c.refuse, objects: &c.objects, names: &c.names, data: &c.data };
        p.iter().try_for_each(|(k, v)| self.field(&taker, k, v, depth, size))
    }

    /// Look through a value: how deep and how large it is, what its fields are called, and the commands
    /// that it starts.
    fn walk(&self, t: &Taker<'_>, key: &str, v: &Value, depth: usize, size: &mut usize) -> Result<(), String> {
        let l = &self.limits;
        if depth >= l.depth {
            return Err(format!("This is nested deeper than {} levels; send it flatter.", l.depth));
        }
        let own = match v {
            Value::String(s) => s.len(),
            _ => 0,
        };
        *size = size.saturating_add(own).saturating_add(4);
        // A person draws with what their computer can take; what an AI sends goes over the network.
        if t.who == Who::Ai {
            if own > l.text_bytes {
                return Err(format!("One text has {own} bytes and the most is {}; send it in parts.", l.text_bytes));
            }
            if *size > l.request_bytes {
                return Err(format!("The call is larger than {} bytes; send it in parts.", l.request_bytes));
            }
        }
        match v {
            // The building document may come as text: it is read like the object it says.
            Value::String(s) if key == "document" => match serde_json::from_str::<Value>(s) {
                Ok(d @ Value::Object(_)) => self.walk(t, "", &d, depth + 1, size),
                Ok(_) => Err("`document` must be an object.".into()),
                Err(e) => Err(format!("`document` is not valid JSON at line {}, column {}.", e.line(), e.column())),
            },
            Value::Array(a) => a.iter().try_for_each(|x| self.walk(t, "", x, depth + 1, size)),
            Value::Object(o) => {
                let starts = o.get("command").filter(|c| !c.is_null());
                if let Some(c) = starts {
                    let name = c.as_str().ok_or("`command` must be the id of a command.")?;
                    self.may_command(t.who, name, Some(o.get("params").unwrap_or(&Value::Null)), depth + 1, size)?;
                }
                o.iter()
                    .filter(|(k, _)| starts.is_none() || !matches!(k.as_str(), "command" | "params"))
                    .try_for_each(|(k, x)| self.field(t, k, x, depth, size))
            }
            _ => Ok(()),
        }
    }

    fn field(&self, t: &Taker<'_>, key: &str, v: &Value, depth: usize, size: &mut usize) -> Result<(), String> {
        *size = size.saturating_add(key.len());
        let name = plain(key);
        let is = |s: &BTreeSet<String>| s.iter().any(|x| plain(x) == name);
        if !v.is_null() && is(t.refuse) {
            return Err(format!("`{}` does not take `{}` here. {}", t.id, shown(key), t.why));
        }
        if self.refused.contains(&name) && texts(v, self.limits.depth) && !is(t.data) && !(is(t.objects) && handle(v)) {
            if is(t.objects) {
                return Err(format!("`{}` of `{}` must be the handle of an object, such as \"2F\".", shown(key), t.id));
            }
            return Err(format!(
                "`{}` of `{}` is refused: nothing here reads or writes a file or runs a program, so leave it out.",
                shown(key),
                t.id
            ));
        }
        // Tags and layers may be called as the user likes, also `path`.
        if is(t.names)
            && let Value::Object(o) = v
        {
            return o.iter().try_for_each(|(k, x)| {
                *size = size.saturating_add(k.len());
                self.walk(t, "", x, depth + 2, size)
            });
        }
        self.walk(t, key, v, depth + 1, size)
    }
}

/// Whose parameters are looked through.
struct Taker<'a> {
    who: Who,
    id: &'a str,
    why: &'a str,
    refuse: &'a BTreeSet<String>,
    objects: &'a BTreeSet<String>,
    names: &'a BTreeSet<String>,
    data: &'a BTreeSet<String>,
}

fn fits(id: &str, t: &Takes, p: &Map<String, Value>) -> Result<(), String> {
    if let Some(only) = &t.only
        && let Some((k, _)) = p.iter().find(|(k, v)| !v.is_null() && !only.contains(*k))
    {
        let all: Vec<&str> = only.iter().map(String::as_str).collect();
        let all = if all.is_empty() { "no parameters".to_string() } else { format!("only {}", all.join(", ")) };
        return Err(format!("`{id}` does not take `{}` here; it takes {all}.", shown(k)));
    }
    if let Some(k) = t.need.iter().find(|k| p.get(*k).is_none_or(Value::is_null)) {
        return Err(format!("`{id}` needs `{k}`."));
    }
    for (k, all) in &t.values {
        match p.get(k) {
            None | Some(Value::Null) => {}
            Some(Value::String(x)) if x.len() <= SHOWN && all.contains(&x.trim().to_ascii_lowercase()) => {}
            Some(_) => {
                let all: Vec<&str> = all.iter().map(String::as_str).collect();
                return Err(format!("`{k}` of `{id}` must be one of: {}.", all.join(", ")));
            }
        }
    }
    Ok(())
}

/// A name without capitals and signs: `pattern_file` and `PatternFile` are `patternfile`.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).take(SHOWN).flat_map(char::to_lowercase).collect()
}

/// A name that somebody sent, fit to stand in a sentence.
fn shown(name: &str) -> String {
    name.trim().chars().filter(|c| !c.is_control() && *c != '`').take(SHOWN).collect()
}

/// Whether `v` is a text with something in it, or a list that has one.
fn texts(v: &Value, left: usize) -> bool {
    match v {
        Value::String(s) => !s.trim().is_empty(),
        Value::Array(a) => left == 0 || a.iter().any(|x| texts(x, left - 1)),
        _ => false,
    }
}

/// Whether `v` names an object: a handle, or `#3` for the third of a list being made.
fn handle(v: &Value) -> bool {
    v.as_str().is_some_and(|t| {
        let t = t.strip_prefix('#').unwrap_or(t);
        (1..=16).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

#[cfg(test)]
#[path = "web_tests.rs"]
mod tests;
