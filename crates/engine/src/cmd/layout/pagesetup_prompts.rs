//! -PAGESETUP typed at the command line. First an option:
//! - `Edit` (Enter): the page setup of the current tab, question by question (output device,
//!   paper, orientation, upside-down, plot area, scale, centring, plot style table,
//!   lineweights); Enter keeps each current value;
//! - `Save`, `Apply`, `Rename`, `Delete`: named page setups;
//! - `?`: lists the named page setups.
//!
//! Every option ends in PAGESETUP's JSON form, so validation matches it and the command is one
//! undo step.

use bidcad_doc::{PageSetup, Space};
use bidcad_geom::Vec2;
use serde_json::{Map, Value, json};

use super::{Target, page_of, run};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Keyword-only: spaces separate inputs.
const KW: Accept = Accept { point: false, number: false, text: false, select: false, enter: true };

const EDIT: &str = "Edit";
const SAVE: &str = "Save";
const APPLY: &str = "Apply";
const RENAME: &str = "Rename";
const DELETE: &str = "Delete";
const LIST: &str = "?";
const OPTIONS: &[&str] = &[EDIT, SAVE, APPLY, RENAME, DELETE, LIST];
const YES: &str = "Yes";
const NO: &str = "No";
const FIT: &str = "Fit";
const AREAS: &[&str] = &["Display", "Extents", "Limits", "Window"];
const LAYOUT_AREAS: &[&str] = &["Layout", "Display", "Extents", "Limits", "Window"];

/// An engine refusal as a re-prompt message (no `invalid parameters for …` prefix).
fn retry(e: EngineError) -> EngineError {
    match e {
        EngineError::BadParams { msg, .. } => EngineError::Other(msg),
        other => other,
    }
}

/// The text typed at a prompt (`None` for Enter).
fn typed(i: &Input) -> Option<String> {
    match i {
        Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()).filter(|t| !t.is_empty()),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Option,
    Device,
    Paper,
    Orientation,
    UpsideDown,
    Area,
    Corner1,
    Corner2(Vec2),
    Scale,
    Center,
    Table,
    Lineweights,
    Save,
    Apply,
    RenameFrom,
    RenameTo(String),
    Delete,
}

/// -PAGESETUP's state: the option, and the settings answered so far (the JSON form's keys).
#[derive(Default)]
pub struct DashPageSetup {
    stage: Stage,
    set: Map<String, Value>,
}

/// The tab whose page setup -PAGESETUP edits.
fn current(s: &Session) -> Target {
    match s.layout_space() {
        Space::Paper(n) => Target::Layout(n),
        Space::Model => Target::Model,
    }
}

fn layout_param(t: &Target) -> Value {
    match t {
        Target::Model => json!("Model"),
        Target::Layout(n) => json!(n),
    }
}

/// The current page setup with the answers so far applied (for the defaults shown).
fn page_now(s: &Session) -> PageSetup {
    s.doc().ok().and_then(|d| page_of(d, &current(s)).ok()).unwrap_or_default()
}

fn yes_no(v: bool) -> &'static str {
    if v { YES } else { NO }
}

impl DashPageSetup {
    fn answer(&mut self, key: &str, v: Value, next: Stage) -> Result<Step> {
        self.set.insert(key.into(), v);
        self.stage = next;
        Ok(Step::Continue)
    }

    /// The value shown as a default: an answer already given, else the page setup's.
    fn shown<T>(&self, s: &Session, key: &str, from_value: impl Fn(&Value) -> Option<T>, from_page: impl Fn(&PageSetup) -> T) -> T {
        self.set.get(key).and_then(from_value).unwrap_or_else(|| from_page(&page_now(s)))
    }

    fn list(s: &mut Session) -> Result<Step> {
        let names: Vec<(String, bool)> = s.doc()?.page_setups.iter().map(|n| (n.name.clone(), n.model)).collect();
        if names.is_empty() {
            s.echo("No named page setups.");
        }
        for (n, model) in names {
            s.echo(format!("Page setup: {n} ({})", if model { "model space" } else { "layout" }));
        }
        Ok(Step::Done)
    }

    /// Store the answers: PAGESETUP's `set` for the current tab.
    fn finish(&mut self, s: &mut Session) -> Result<Step> {
        let mut p = std::mem::take(&mut self.set);
        p.insert("layout".into(), layout_param(&current(s)));
        let r = run(s, &Value::Object(p)).map_err(retry)?;
        let name = r.get("layout").and_then(Value::as_str).unwrap_or_default().to_string();
        s.echo(format!("Page setup of \"{name}\" updated."));
        Ok(Step::Done)
    }

    fn yes_no_input(&mut self, i: &Input, key: &str, next: Stage) -> Result<Step> {
        match i {
            Input::Enter => {
                self.stage = next;
                Ok(Step::Continue)
            }
            Input::Keyword(k) if k == YES => self.answer(key, json!(true), next),
            Input::Keyword(k) if k == NO => self.answer(key, json!(false), next),
            _ => Err(EngineError::Other("Enter Yes or No.".into())),
        }
    }
}

impl Interactive for DashPageSetup {
    fn name(&self) -> &'static str {
        "-PAGESETUP"
    }

    fn prompt(&self, s: &Session) -> Prompt {
        let model = current(s) == Target::Model;
        match &self.stage {
            Stage::Option => Prompt::new("Enter an option", KW).kw(OPTIONS).default(EDIT),
            Stage::Device => {
                let d = self.shown(s, "device", |v| v.as_str().map(str::to_string), |p| p.device.clone());
                Prompt::new("Enter an output device name", Accept::TEXT).kw(&[LIST]).default(d)
            }
            Stage::Paper => {
                let paper = self.shown(s, "paper", |v| v.as_str().map(str::to_string), |p| p.paper.clone());
                Prompt::new("Enter paper size", Accept::TEXT).kw(&[LIST]).default(paper)
            }
            Stage::Orientation => {
                let l = self.shown(s, "landscape", Value::as_bool, |p| p.landscape);
                Prompt::new("Enter drawing orientation", KW).kw(&["Portrait", "Landscape"]).default(if l { "Landscape" } else { "Portrait" })
            }
            Stage::UpsideDown => {
                let u = self.shown(s, "upsideDown", Value::as_bool, |p| p.upside_down);
                Prompt::new("Plot upside down?", KW).kw(&[YES, NO]).default(yes_no(u))
            }
            Stage::Area => {
                let a = page_now(s).plot_area;
                let shown = (if model { AREAS } else { LAYOUT_AREAS }).iter().find(|k| k.eq_ignore_ascii_case(&a)).copied().unwrap_or("Extents");
                Prompt::new("Enter plot area", KW).kw(if model { AREAS } else { LAYOUT_AREAS }).default(shown)
            }
            Stage::Corner1 => Prompt::new("Enter lower left corner of window", Accept::POINT),
            Stage::Corner2(a) => Prompt::new("Enter upper right corner of window", Accept::POINT).base(*a).corner(*a),
            Stage::Scale => {
                let fit = self.shown(s, "scaleToFit", Value::as_bool, |p| p.scale_to_fit);
                let shown = if fit { FIT.to_string() } else { format!("{}", page_now(s).scale) };
                Prompt::new("Enter plot scale (plotted units = drawing units)", Accept::TEXT).kw(&[FIT]).default(shown)
            }
            Stage::Center => {
                let c = self.shown(s, "center", Value::as_bool, |p| p.center);
                Prompt::new("Center the plot?", KW).kw(&[YES, NO]).default(yes_no(c))
            }
            Stage::Table => {
                let t = self.shown(s, "plotStyleTable", |v| v.as_str().map(str::to_string), |p| p.plot_style_table.clone());
                Prompt::new("Enter plot style table name (enter . for none)", Accept::TEXT).kw(&[LIST]).default(if t.is_empty() {
                    ".".into()
                } else {
                    t
                })
            }
            Stage::Lineweights => {
                let l = self.shown(s, "lineweights", Value::as_bool, |p| p.lineweights);
                Prompt::new("Plot with lineweights?", KW).kw(&[YES, NO]).default(yes_no(l))
            }
            Stage::Save => {
                let next = s.doc().ok().and_then(|d| (1..=10_000).map(|i| format!("Setup{i}")).find(|n| d.page_setup(n).is_none()));
                let p = Prompt::new("Enter name for the new page setup", Accept::TEXT);
                match next {
                    Some(n) => p.default(n),
                    None => p,
                }
            }
            Stage::Apply => Prompt::new("Enter name of page setup to apply", Accept::TEXT).kw(&[LIST]),
            Stage::RenameFrom => Prompt::new("Enter page setup to rename", Accept::TEXT),
            Stage::RenameTo(_) => Prompt::new("Enter new page setup name", Accept::TEXT),
            Stage::Delete => Prompt::new("Enter page setup name to delete", Accept::TEXT),
        }
    }

    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if i == Input::Cancel {
            return Ok(Step::Cancel);
        }
        let t = current(s);
        let text = typed(&i);
        match self.stage.clone() {
            Stage::Option => match &i {
                Input::Enter => {
                    self.stage = Stage::Device;
                    Ok(Step::Continue)
                }
                Input::Keyword(k) => {
                    self.stage = match k.as_str() {
                        EDIT => Stage::Device,
                        SAVE => Stage::Save,
                        APPLY => Stage::Apply,
                        RENAME => Stage::RenameFrom,
                        DELETE => Stage::Delete,
                        _ => return Self::list(s),
                    };
                    Ok(Step::Continue)
                }
                _ => Err(EngineError::Other("Invalid option keyword.".into())),
            },
            Stage::Device => match (&i, text) {
                (Input::Keyword(k), _) if k == LIST => {
                    let names = super::super::super::plotters::device_names(&s.vfs);
                    s.echo(format!("Output devices: None{}", names.iter().map(|n| format!(", {n}")).collect::<String>()));
                    Ok(Step::Continue)
                }
                (_, None) => {
                    self.stage = Stage::Paper;
                    Ok(Step::Continue)
                }
                (_, Some(n)) => {
                    // Checked now so a wrong name re-prompts here.
                    let mut probe = page_now(s);
                    super::super::super::plotters::page_device(&s.vfs, "pagesetup", &json!({ "device": n }), &mut probe).map_err(retry)?;
                    self.answer("device", json!(n), Stage::Paper)
                }
            },
            Stage::Paper => match (&i, text) {
                (Input::Keyword(k), _) if k == LIST => {
                    let names: Vec<&str> = bidcad_render::PAPER_SIZES.iter().map(|p| p.name).collect();
                    s.echo(format!("Paper sizes: {}", names.join(", ")));
                    Ok(Step::Continue)
                }
                (_, None) => {
                    self.stage = Stage::Orientation;
                    Ok(Step::Continue)
                }
                (_, Some(n)) => {
                    if bidcad_render::paper_size(&n).is_none() && !self.set.contains_key("device") {
                        return Err(EngineError::Other(format!("Unknown paper size \"{n}\".")));
                    }
                    self.answer("paper", json!(n), Stage::Orientation)
                }
            },
            Stage::Orientation => match &i {
                Input::Enter => {
                    self.stage = Stage::UpsideDown;
                    Ok(Step::Continue)
                }
                Input::Keyword(k) => self.answer("landscape", json!(k == "Landscape"), Stage::UpsideDown),
                _ => Err(EngineError::Other("Enter Portrait or Landscape.".into())),
            },
            Stage::UpsideDown => self.yes_no_input(&i, "upsideDown", Stage::Area),
            Stage::Area => match &i {
                Input::Enter => {
                    self.stage = Stage::Scale;
                    Ok(Step::Continue)
                }
                Input::Keyword(k) if k == "Window" => {
                    self.stage = Stage::Corner1;
                    Ok(Step::Continue)
                }
                Input::Keyword(k) => {
                    let area = k.to_ascii_lowercase();
                    if t == Target::Model && area == "layout" {
                        return Err(EngineError::Other("Model space has no layout plot area.".into()));
                    }
                    self.answer("plotArea", json!(area), Stage::Scale)
                }
                _ => Err(EngineError::Other("Invalid plot area.".into())),
            },
            Stage::Corner1 => match i {
                Input::Point(p) => {
                    self.stage = Stage::Corner2(p);
                    Ok(Step::Continue)
                }
                _ => Err(EngineError::Other("Specify a point.".into())),
            },
            Stage::Corner2(a) => match i {
                Input::Point(b) if (a.x - b.x).abs() > 0.0 && (a.y - b.y).abs() > 0.0 => {
                    self.set.insert("window".into(), json!([[a.x, a.y], [b.x, b.y]]));
                    self.answer("plotArea", json!("window"), Stage::Scale)
                }
                Input::Point(_) => Err(EngineError::Other("The window needs a width and a height.".into())),
                _ => Err(EngineError::Other("Specify a point.".into())),
            },
            Stage::Scale => match (&i, text) {
                (Input::Keyword(k), _) if k == FIT => self.answer("scaleToFit", json!(true), Stage::Center),
                (_, None) => {
                    self.stage = Stage::Center;
                    Ok(Step::Continue)
                }
                (_, Some(v)) => {
                    let k = super::super::parse_scale(&json!(v))
                        .ok_or_else(|| EngineError::Other("Requires a positive scale, such as 1:50 or 0.02.".into()))?;
                    self.set.insert("scaleToFit".into(), json!(false));
                    self.answer("scale", json!(k), Stage::Center)
                }
            },
            Stage::Center => self.yes_no_input(&i, "center", Stage::Table),
            Stage::Table => match (&i, text) {
                (Input::Keyword(k), _) if k == LIST => {
                    let names = bidcad_doc::plot_style_table_names(s.doc()?);
                    s.echo(format!("Plot style tables: {}", names.join(", ")));
                    Ok(Step::Continue)
                }
                (_, None) => {
                    self.stage = Stage::Lineweights;
                    Ok(Step::Continue)
                }
                (_, Some(v)) if v == "." => self.answer("plotStyleTable", json!(""), Stage::Lineweights),
                (_, Some(v)) => self.answer("plotStyleTable", json!(v), Stage::Lineweights),
            },
            Stage::Lineweights => match &i {
                Input::Enter => self.finish(s),
                Input::Keyword(k) if k == YES || k == NO => {
                    self.set.insert("lineweights".into(), json!(k == YES));
                    self.finish(s)
                }
                _ => Err(EngineError::Other("Enter Yes or No.".into())),
            },
            Stage::Save => {
                let name = match text {
                    Some(n) => n,
                    None => {
                        s.doc().ok().and_then(|d| (1..=10_000).map(|i| format!("Setup{i}")).find(|n| d.page_setup(n).is_none())).unwrap_or_default()
                    }
                };
                let r = run(s, &json!({"action": "save", "name": name, "layout": layout_param(&t)})).map_err(retry)?;
                s.echo(format!("Page setup \"{}\" saved.", r.get("name").and_then(Value::as_str).unwrap_or_default()));
                Ok(Step::Done)
            }
            Stage::Apply => match (&i, text) {
                (Input::Keyword(k), _) if k == LIST => {
                    Self::list(s)?;
                    Ok(Step::Continue)
                }
                (_, None) => Err(EngineError::Other("Requires a page setup name.".into())),
                (_, Some(n)) => {
                    run(s, &json!({"action": "apply", "name": n, "layout": layout_param(&t)})).map_err(retry)?;
                    s.echo(format!(
                        "Page setup \"{n}\" applied to \"{}\".",
                        match &t {
                            Target::Model => "Model",
                            Target::Layout(l) => l.as_str(),
                        }
                    ));
                    Ok(Step::Done)
                }
            },
            Stage::RenameFrom => {
                let n = text.ok_or_else(|| EngineError::Other("Requires a page setup name.".into()))?;
                let found = s.doc()?.page_setup(&n).map(|x| x.name.clone()).ok_or_else(|| EngineError::Other(format!("No page setup \"{n}\".")))?;
                self.stage = Stage::RenameTo(found);
                Ok(Step::Continue)
            }
            Stage::RenameTo(from) => {
                let to = text.ok_or_else(|| EngineError::Other("Requires a page setup name.".into()))?;
                run(s, &json!({"action": "rename", "name": from, "to": to})).map_err(retry)?;
                Ok(Step::Done)
            }
            Stage::Delete => {
                let n = text.ok_or_else(|| EngineError::Other("Requires a page setup name.".into()))?;
                let r = run(s, &json!({"action": "delete", "name": n})).map_err(retry)?;
                let gone: Vec<&str> = r.get("deleted").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
                s.echo(format!("Page setup \"{}\" deleted.", gone.join("\", \"")));
                Ok(Step::Done)
            }
        }
    }
}
