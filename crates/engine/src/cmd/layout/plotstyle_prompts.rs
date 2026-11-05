//! -PLOTSTYLE and -STYLESMANAGER typed at the command line: an option, then the name it needs.
//! Every option runs the JSON form's code, so validation matches it and the command is one undo
//! step.

use serde_json::{Value, json};

use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Keyword-only: spaces separate inputs.
const KW: Accept = Accept { point: false, number: false, text: false, select: false, enter: true };

const LIST: &str = "?";
const CURRENT: &str = "Current";
const ASSIGN: &str = "Assign";
const MODE: &str = "Mode";
const NONE: &str = "None";
const COLOR_DEPENDENT: &str = "ColorDependent";
const NAMED: &str = "Named";

/// An engine refusal as a re-prompt message (no `invalid parameters for …` prefix).
fn retry(e: EngineError) -> EngineError {
    match e {
        EngineError::BadParams { msg, .. } => EngineError::Other(msg),
        other => other,
    }
}

/// The name typed at a name prompt (`None` for Enter).
fn typed(i: &Input) -> Option<String> {
    match i {
        Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()).filter(|t| !t.is_empty()),
        _ => None,
    }
}

fn warn(s: &mut Session, r: &Value) {
    for w in r.get("warnings").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        s.echo(format!("Warning: {w}"));
    }
}

// ---------- -PLOTSTYLE ----------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum StyleStage {
    #[default]
    Option,
    Current,
}

/// -PLOTSTYLE: `?` lists the named styles; `Current` sets the style of the selected objects,
/// or the current style for new objects when nothing is selected.
#[derive(Default)]
pub struct PlotStyleM {
    stage: StyleStage,
}

impl PlotStyleM {
    fn list(s: &mut Session) -> Result<()> {
        let r = super::run_plotstyle(s, &json!({}))?;
        let names: Vec<String> =
            r.get("styles").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        s.echo(format!("Plot styles: ByLayer, ByBlock{}", names.iter().map(|n| format!(", {n}")).collect::<String>()));
        Ok(())
    }
}

impl Interactive for PlotStyleM {
    fn name(&self) -> &'static str {
        "-PLOTSTYLE"
    }
    fn prompt(&self, s: &Session) -> Prompt {
        let cur = s.doc().map(|d| d.header.str("CPLOTSTYLE", "ByLayer")).unwrap_or_else(|_| "ByLayer".into());
        match self.stage {
            StyleStage::Option => Prompt::new(format!("Current plot style is \"{cur}\"\nEnter an option"), KW).kw(&[LIST, CURRENT]),
            StyleStage::Current => Prompt::new("Set current plot style", Accept::TEXT).kw(&[LIST]).default(cur),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (self.stage, i) {
            (_, Input::Cancel) | (StyleStage::Option, Input::Enter) => Ok(Step::Cancel),
            (_, Input::Keyword(k)) if k == LIST => {
                Self::list(s)?;
                Ok(Step::Continue)
            }
            (StyleStage::Option, Input::Keyword(k)) if k == CURRENT => {
                self.stage = StyleStage::Current;
                Ok(Step::Continue)
            }
            (StyleStage::Option, _) => Err(EngineError::Other("Invalid option keyword.".into())),
            (StyleStage::Current, Input::Enter) => Ok(Step::Done),
            (StyleStage::Current, i) => {
                let name = typed(&i).ok_or_else(|| EngineError::Other("Requires a plot style name.".into()))?;
                let r = super::run_plotstyle(s, &json!({ "name": name })).map_err(retry)?;
                warn(s, &r);
                Ok(Step::Done)
            }
        }
    }
}

// ---------- -STYLESMANAGER ----------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum TableStage {
    #[default]
    Option,
    Assign,
    Mode,
}

/// -STYLESMANAGER: `?` lists the tables, `Assign` gives the current layout a table (or None),
/// `Mode` sets the drawing's plot style mode.
#[derive(Default)]
pub struct StylesM {
    stage: TableStage,
}

impl StylesM {
    fn list(s: &mut Session) -> Result<()> {
        let r = super::run_stylesmanager(s, &json!({ "action": "list" }))?;
        let mode = r.get("mode").and_then(Value::as_str).unwrap_or_default().to_string();
        s.echo(format!("Plot style mode: {}", if mode == "named" { "named (.stb)" } else { "colour-dependent (.ctb)" }));
        let names: Vec<String> =
            r.get("tables").and_then(Value::as_array).into_iter().flatten().filter_map(|t| t.get("name")?.as_str().map(str::to_string)).collect();
        s.echo(format!("Plot style tables: {}", names.join(", ")));
        Ok(())
    }

    /// The table the current layout plots with ("None" when it has none).
    fn current_table(s: &Session) -> String {
        let layout = s.space().layout().map(str::to_string).or_else(|| {
            let d = s.doc().ok()?;
            d.layouts.iter().min_by_key(|l| l.tab_order).map(|l| l.name.clone())
        });
        let table = layout.and_then(|n| s.doc().ok()?.layout(&n).map(|l| l.page.plot_style_table.clone())).unwrap_or_default();
        if bidcad_doc::no_plot_style_table(&table) { NONE.into() } else { table }
    }
}

impl Interactive for StylesM {
    fn name(&self) -> &'static str {
        "-STYLESMANAGER"
    }
    fn prompt(&self, s: &Session) -> Prompt {
        match self.stage {
            TableStage::Option => Prompt::new("Enter an option", KW).kw(&[LIST, ASSIGN, MODE]),
            TableStage::Assign => {
                let layout = s.space().layout().map(str::to_string).unwrap_or_else(|| "the first layout".into());
                Prompt::new(format!("Enter plot style table name for {layout}"), Accept::TEXT).kw(&[LIST, NONE]).default(Self::current_table(s))
            }
            TableStage::Mode => {
                let cur = s.doc().map(super::style_mode).unwrap_or_default();
                let cur = if cur == bidcad_doc::PlotStyleKind::Named { NAMED } else { COLOR_DEPENDENT };
                Prompt::new("Enter plot style mode", KW).kw(&[COLOR_DEPENDENT, NAMED]).default(cur)
            }
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (self.stage, i) {
            (_, Input::Cancel) | (TableStage::Option, Input::Enter) => Ok(Step::Cancel),
            (TableStage::Option | TableStage::Assign, Input::Keyword(k)) if k == LIST => {
                Self::list(s)?;
                Ok(Step::Continue)
            }
            (TableStage::Option, Input::Keyword(k)) if k == ASSIGN => {
                self.stage = TableStage::Assign;
                Ok(Step::Continue)
            }
            (TableStage::Option, Input::Keyword(k)) if k == MODE => {
                self.stage = TableStage::Mode;
                Ok(Step::Continue)
            }
            (TableStage::Option, _) => Err(EngineError::Other("Invalid option keyword.".into())),
            (TableStage::Assign | TableStage::Mode, Input::Enter) => Ok(Step::Done),
            (TableStage::Assign, i) => {
                let name = typed(&i).ok_or_else(|| EngineError::Other("Requires a plot style table name.".into()))?;
                let r = super::assign_table("stylesmanager", s, &json!({ "name": name })).map_err(retry)?;
                warn(s, &r);
                let layout = r.get("layout").and_then(Value::as_str).unwrap_or_default().to_string();
                let table = r.get("plotStyleTable").and_then(Value::as_str).unwrap_or_default().to_string();
                s.echo(format!("Layout \"{layout}\" plots with \"{table}\"."));
                Ok(Step::Done)
            }
            (TableStage::Mode, Input::Keyword(k)) if k == COLOR_DEPENDENT || k == NAMED => {
                let mode = if k == NAMED { "named" } else { "colorDependent" };
                let r = super::set_mode("stylesmanager", s, &json!({ "mode": mode })).map_err(retry)?;
                warn(s, &r);
                Ok(Step::Done)
            }
            (TableStage::Mode, _) => Err(EngineError::Other("Enter ColorDependent or Named.".into())),
        }
    }
}
