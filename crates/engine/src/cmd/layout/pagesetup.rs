//! PAGESETUP: the page setup of a layout or of model space, and the drawing's named page
//! setups (save, apply, rename, delete, import from another drawing).
//!
//! `layout: "Model"` (or the Model tab without `layout`) edits model space's own page setup
//! (`Drawing::model_page`); plots of model space use it. A named page setup saved from model
//! space is a model space setup and applies to model space only; the others apply to layouts.
//! Applying one copies its settings and remembers its name; editing a page setup directly
//! forgets the name.
//!
//! Every change is one undo step; a call that changes nothing records none. The JSON form never
//! prompts; typed at the command line, `-PAGESETUP` asks for its options ([`prompts`]).

use bidcad_doc::{Drawing, NamedPageSetup, PageSetup, Space};
use serde_json::{Value, json};

use super::*;

#[path = "pagesetup_prompts.rs"]
mod prompts;

pub(super) const PARAMS: &str = "{action?: set (default) | list | save | apply | rename | delete | import, layout?: layout name | \"Model\" (default: the current tab). set: {device?: plotter name (PLOTTERMANAGER) | \"None\", paper?: the device's paper | \"A4\"|\"A3\"|\"Letter\"|\"ANSI B\"|…, width?, height? (mm), landscape?, margins?: [l,b,r,t] mm, lineweights?, plotArea?: layout (layouts only)|extents|display|limits|window, window?: [[x1,y1],[x2,y2]] | null, scale?: number | \"1:50\", scaleToFit?, center?, upsideDown?: bool, plotStyleTable?: \"monochrome.ctb\"|\"grayscale.ctb\"|\"default.ctb\"|\"None\"|…, displayPlotStyles?: bool, plotTransparency?: bool} → {layout, page}; list → {current, layouts: [{name, page}], model: page, named: [{name, model, page}]}; save: {name, layout?, replace?: bool} → {name, model, page}; apply: {name, layout?} → {layout, page}; rename: {name, to}; delete: {name | names: [..]}; import: {path | data (base64) + fileName?, names?: [..] (default all), replace?: bool} → {imported, skipped}} — every answer also has {papers, plotStyleTables, devices, plotStyleMode}";

const CMD: &str = "pagesetup";

/// Keys of `set` that edit a page setup.
const EDIT_KEYS: [&str; 16] = [
    "device",
    "paper",
    "width",
    "height",
    "landscape",
    "margins",
    "lineweights",
    "plotArea",
    "scale",
    "scaleToFit",
    "center",
    "plotStyleTable",
    "displayPlotStyles",
    "plotTransparency",
    "upsideDown",
    "window",
];

/// Largest drawing file IMPORT reads page setups from.
const MAX_IMPORT_BYTES: usize = 1 << 30;

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("-pagesetup", "Page Setup (command line)", run)
            .params("as PAGESETUP (typed: Edit/Save/Apply/Rename/Delete/? options and the page setup questions)")
            .interactive(|_| Ok(Box::new(prompts::DashPageSetup::default()))),
    ]
}

/// Whose page setup a call edits.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    Model,
    Layout(String),
}

impl Target {
    fn name(&self) -> &str {
        match self {
            Target::Model => "Model",
            Target::Layout(n) => n,
        }
    }
    fn is_model(&self) -> bool {
        *self == Target::Model
    }
}

/// `layout` (`"Model"` in any case for model space), else the tab shown.
pub(super) fn target(s: &Session, p: &Value) -> Result<Target> {
    match str_param(p, "layout").map(str::trim) {
        Some(n) if n.eq_ignore_ascii_case("model") => Ok(Target::Model),
        Some(n) => Ok(Target::Layout(layout_name(CMD, s.doc()?, n)?)),
        None => Ok(match s.layout_space() {
            Space::Paper(n) => Target::Layout(n),
            Space::Model => Target::Model,
        }),
    }
}

/// The page setup of `t` (model space: its own or the default).
pub(super) fn page_of(d: &Drawing, t: &Target) -> Result<PageSetup> {
    match t {
        Target::Model => Ok(d.model_page_or_default()),
        Target::Layout(n) => d.layout(n).map(|l| l.page.clone()).ok_or_else(|| bad(CMD, format!("no layout `{n}`"))),
    }
}

/// Store `page` as `t`'s page setup.
fn store(d: &mut Drawing, t: &Target, page: PageSetup) {
    match t {
        Target::Model => d.model_page = Some(page),
        Target::Layout(n) => {
            if let Some(l) = d.layouts.iter_mut().find(|l| &l.name == n) {
                l.page = page;
            }
        }
    }
}

/// What a page setup can choose from, reported from any space: the papers, the plot style
/// tables the drawing can use (its own, then the built-in ones) and the plotters.
fn choices(s: &Session) -> Result<Value> {
    let d = s.doc()?;
    Ok(json!({
        "papers": bidcad_render::PAPER_SIZES.iter().map(|p| p.name).collect::<Vec<_>>(),
        "plotStyleTables": bidcad_doc::plot_style_table_names(d),
        "devices": super::super::plotters::device_names(&s.vfs),
        "plotStyleMode": if d.header.i64("PSTYLEMODE", 1) == 0 { "named" } else { "colorDependent" },
    }))
}

fn with_choices(s: &Session, mut v: Value) -> Result<Value> {
    if let (Some(o), Value::Object(c)) = (v.as_object_mut(), choices(s)?) {
        o.extend(c);
    }
    Ok(v)
}

fn page_json(p: &PageSetup) -> Value {
    serde_json::to_value(p).unwrap_or(Value::Null)
}

fn named_json(n: &NamedPageSetup) -> Value {
    json!({ "name": n.name, "model": n.model, "page": page_json(&n.page) })
}

/// PAGESETUP's JSON form.
pub(super) fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let action = str_param(p, "action").map(|a| a.trim().to_ascii_lowercase()).unwrap_or_else(|| "set".into());
    let out = match action.as_str() {
        "set" => set(s, p)?,
        "list" => list(s)?,
        "save" => save(s, p)?,
        "apply" => apply(s, p)?,
        "rename" => rename(s, p)?,
        "delete" => delete(s, p)?,
        "import" => import(s, p)?,
        other => return Err(bad(CMD, format!("unknown action `{other}` (set, list, save, apply, rename, delete or import)"))),
    };
    with_choices(s, out)
}

/// Every page setup of the drawing.
pub(super) fn list(s: &Session) -> Result<Value> {
    let d = s.doc()?;
    let mut layouts: Vec<_> = d.layouts.iter().collect();
    layouts.arrange_by_key(|l| l.tab_order);
    Ok(json!({
        "current": s.layout_space().tab_name(),
        "layouts": layouts.iter().map(|l| json!({"name": l.name, "page": page_json(&l.page)})).collect::<Vec<_>>(),
        "model": page_json(&d.model_page_or_default()),
        "named": d.page_setups.iter().map(named_json).collect::<Vec<_>>(),
    }))
}

/// `set`: edit the page setup of a layout or of model space. Without any setting it reports the
/// page setup (in the Model tab without `layout`: every page setup, as `list`).
fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let changes = EDIT_KEYS.iter().any(|k| p.get(k).is_some());
    if !changes && p.get("layout").is_none() && s.layout_space() == Space::Model {
        return list(s);
    }
    let t = target(s, p)?;
    let before = page_of(s.doc()?, &t)?;
    let mut page = before.clone();
    if changes {
        edit(s, p, &t, &mut page)?;
        // Edited directly: no longer the named page setup it came from.
        let unnamed = |p: &PageSetup| PageSetup { name: String::new(), ..p.clone() };
        if unnamed(&page) != unnamed(&before) {
            page.name.clear();
        }
        if page != before {
            store(s.doc_mut()?, &t, page.clone());
        }
        s.touch();
    }
    Ok(json!({ "layout": t.name(), "page": page_json(&page) }))
}

/// The settings of `set` applied to `page` (validated: an error leaves it unusable, so the
/// caller stores nothing).
pub(super) fn edit(s: &Session, p: &Value, t: &Target, page: &mut PageSetup) -> Result<()> {
    // A plotter's own papers (with their printable areas) come first.
    let device_paper = super::super::plotters::page_device(&s.vfs, CMD, p, page)?;
    if let Some(paper) = p.get("paper").filter(|_| !device_paper) {
        let n = paper.as_str().ok_or_else(|| bad(CMD, "`paper` must be a paper name"))?;
        let ps = bidcad_render::paper_size(n).ok_or_else(|| {
            let known: Vec<&str> = bidcad_render::PAPER_SIZES.iter().filter_map(|p| p.aliases.first().copied()).collect();
            bad(CMD, format!("unknown paper size `{n}` (known: {})", known.join(", ")))
        })?;
        page.paper = ps.name.into();
        page.width_mm = ps.width_mm;
        page.height_mm = ps.height_mm;
    }
    let mm = |k: &str| p.get(k).and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0 && *v <= 5080.0);
    match (mm("width"), mm("height")) {
        (Some(w), Some(h)) => {
            page.paper = format!("User ({w:.2} x {h:.2} MM)");
            page.width_mm = w.min(h);
            page.height_mm = w.max(h);
        }
        (None, None) if p.get("width").is_none() && p.get("height").is_none() => {}
        _ => return Err(bad(CMD, "`width` and `height` (mm, 0-5080) are both required for a custom size")),
    }
    if let Some(l) = p.get("landscape").and_then(Value::as_bool) {
        page.landscape = l;
    }
    if let Some(m) = p.get("margins") {
        let a: Vec<f64> = m.as_array().map(|a| a.iter().take(5).filter_map(Value::as_f64).collect()).unwrap_or_default();
        match a[..] {
            [l, b, r, t] if a.iter().all(|v| v.is_finite() && (0.0..=1000.0).contains(v)) => page.margins_mm = [l, b, r, t],
            _ => return Err(bad(CMD, "`margins` must be [left, bottom, right, top] in mm")),
        }
    }
    if let Some(v) = p.get("lineweights").and_then(Value::as_bool) {
        page.lineweights = v;
    }
    if let Some(v) = p.get("scaleToFit").and_then(Value::as_bool) {
        page.scale_to_fit = v;
    }
    if let Some(v) = p.get("center").and_then(Value::as_bool) {
        page.center = v;
    }
    if let Some(v) = p.get("scale") {
        page.scale = parse_scale(v).ok_or_else(|| bad(CMD, "`scale` must be positive"))?;
    }
    if let Some(w) = p.get("window") {
        page.window = match w {
            Value::Null => None,
            w => {
                let corner = |i: usize| point_value(w.get(i)?);
                let (Some(a), Some(b)) = (corner(0), corner(1)) else {
                    return Err(bad(CMD, "`window` must be [[x1, y1], [x2, y2]] or null"));
                };
                if (a.x - b.x).abs() <= 0.0 || (a.y - b.y).abs() <= 0.0 || a.x.abs().max(a.y.abs()).max(b.x.abs()).max(b.y.abs()) > 1e12 {
                    return Err(bad(CMD, "`window` needs two corners with a width and a height"));
                }
                Some([a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)])
            }
        };
    }
    if let Some(v) = str_param(p, "plotArea") {
        let v = v.trim().to_ascii_lowercase();
        if !["layout", "extents", "display", "window", "limits"].contains(&v.as_str()) {
            return Err(bad(CMD, "`plotArea` must be layout, extents, display, window or limits"));
        }
        if v == "layout" && t.is_model() {
            return Err(bad(CMD, "model space has no layout: `plotArea` must be extents, display, limits or window"));
        }
        if v == "window" && page.window.is_none() {
            return Err(bad(CMD, "the `window` plot area needs `window`: [[x1, y1], [x2, y2]]"));
        }
        page.plot_area = v;
    }
    if let Some(v) = p.get("upsideDown") {
        page.upside_down = v.as_bool().ok_or_else(|| bad(CMD, "`upsideDown` must be true or false"))?;
    }
    if let Some(v) = str_param(p, "plotStyleTable") {
        page.plot_style_table = v.chars().take(260).collect();
    }
    if let Some(v) = p.get("displayPlotStyles").and_then(Value::as_bool) {
        page.show_plot_styles = v;
    }
    if let Some(v) = p.get("plotTransparency").and_then(Value::as_bool) {
        page.plot_transparency = v;
    }
    Ok(())
}

/// A page setup name parameter, checked.
fn name_param(p: &Value, key: &str) -> Result<String> {
    let n = str_param(p, key).ok_or_else(|| bad(CMD, format!("`{key}` (a page setup name) is required")))?;
    bidcad_doc::check_page_setup_name(n).map_err(|e| bad(CMD, e))
}

/// The index of the named page setup `name` (any case).
fn find(d: &Drawing, name: &str) -> Result<usize> {
    d.page_setups.iter().position(|n| n.name.eq_ignore_ascii_case(name.trim())).ok_or_else(|| bad(CMD, format!("no page setup `{}`", name.trim())))
}

/// `save`: the page setup of a layout or model space as a named page setup.
fn save(s: &mut Session, p: &Value) -> Result<Value> {
    let name = name_param(p, "name")?;
    let t = target(s, p)?;
    let replace = bool_or(p, "replace", false);
    let d = s.doc()?;
    let existing = d.page_setups.iter().position(|n| n.name.eq_ignore_ascii_case(&name));
    if existing.is_some() && !replace {
        return Err(bad(CMD, format!("page setup `{name}` already exists (pass `replace: true` to replace it)")));
    }
    if existing.is_none() && d.page_setups.len() >= bidcad_doc::MAX_PAGE_SETUPS {
        return Err(bad(CMD, format!("a drawing keeps at most {} page setups", bidcad_doc::MAX_PAGE_SETUPS)));
    }
    let saved = NamedPageSetup::new(&name, t.is_model(), page_of(d, &t)?);
    let out = named_json(&saved);
    if existing.and_then(|i| d.page_setups.get(i)) != Some(&saved) {
        let d = s.doc_mut()?;
        match existing.and_then(|i| d.page_setups.get_mut(i)) {
            Some(slot) => *slot = saved,
            None => d.page_setups.push(saved),
        }
    }
    s.touch();
    Ok(out)
}

/// `apply`: a named page setup's settings become the page setup of a layout (layout setups)
/// or of model space (model space setups).
fn apply(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad(CMD, "`name` (a page setup name) is required"))?;
    let t = target(s, p)?;
    let d = s.doc()?;
    let named = d.page_setups.get(find(d, name)?).cloned().ok_or_else(|| bad(CMD, "no such page setup"))?;
    if named.model != t.is_model() {
        let (kind, other) = if named.model { ("model space", "model space") } else { ("layout", "layouts") };
        return Err(bad(CMD, format!("`{}` is a {kind} page setup: apply it to {other}", named.name)));
    }
    let page = PageSetup { name: named.name.clone(), ..named.page.clone() };
    if page_of(d, &t)? != page {
        store(s.doc_mut()?, &t, page.clone());
    }
    s.touch();
    Ok(json!({ "layout": t.name(), "page": page_json(&page) }))
}

/// Give the page setups that came from `from` the name `to` (`None`: forget it).
fn rename_uses(d: &mut Drawing, from: &str, to: Option<&str>) {
    let fix = |p: &mut PageSetup| {
        if p.name.eq_ignore_ascii_case(from) {
            p.name = to.unwrap_or_default().to_string();
        }
    };
    for l in &mut d.layouts {
        fix(&mut l.page);
    }
    if let Some(m) = &mut d.model_page {
        fix(m);
    }
}

/// `rename`: a named page setup's new name (layouts it was applied to follow it).
fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    let from = str_param(p, "name").ok_or_else(|| bad(CMD, "`name` (the page setup to rename) is required"))?;
    let to = name_param(p, "to")?;
    let d = s.doc()?;
    let i = find(d, from)?;
    let old = d.page_setups.get(i).map(|n| n.name.clone()).unwrap_or_default();
    if d.page_setups.iter().enumerate().any(|(j, n)| j != i && n.name.eq_ignore_ascii_case(&to)) {
        return Err(bad(CMD, format!("page setup `{to}` already exists")));
    }
    if old != to {
        let d = s.doc_mut()?;
        if let Some(n) = d.page_setups.get_mut(i) {
            n.name = to.clone();
            n.page.name = to.clone();
        }
        rename_uses(d, &old, Some(&to));
    }
    s.touch();
    Ok(json!({ "name": to, "from": old }))
}

/// `delete`: named page setups (`name`, or `names`). Layouts keep their settings.
fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    let names: Vec<String> = match (p.get("names"), str_param(p, "name")) {
        (Some(Value::Array(a)), _) => a
            .iter()
            .take(bidcad_doc::MAX_PAGE_SETUPS)
            .map(|v| v.as_str().map(str::to_string).ok_or_else(|| bad(CMD, "`names` must be page setup names")))
            .collect::<Result<_>>()?,
        (Some(_), _) => return Err(bad(CMD, "`names` must be a list of page setup names")),
        (None, Some(n)) => vec![n.to_string()],
        (None, None) => return Err(bad(CMD, "`name` or `names` is required")),
    };
    if names.is_empty() {
        return Err(bad(CMD, "`names` is empty"));
    }
    let d = s.doc()?;
    let mut gone: Vec<String> = Vec::new();
    for n in &names {
        let i = find(d, n)?;
        if let Some(name) = d.page_setups.get(i).map(|x| x.name.clone())
            && !gone.contains(&name)
        {
            gone.push(name);
        }
    }
    let d = s.doc_mut()?;
    d.page_setups.retain(|n| !gone.contains(&n.name));
    for n in &gone {
        rename_uses(d, n, None);
    }
    s.touch();
    Ok(json!({ "deleted": gone }))
}

/// `import`: named page setups of another drawing (`path`, or base64 `data`).
fn import(s: &mut Session, p: &Value) -> Result<Value> {
    let hooks = super::super::file::io().ok_or_else(|| bad(CMD, "file formats are not available in this build"))?;
    let (bytes, file) = match (str_param(p, "path"), str_param(p, "data")) {
        (Some(path), _) => {
            let b = s.vfs.read(path, MAX_IMPORT_BYTES).map_err(|e| bad(CMD, e.to_string()))?;
            (b.as_ref().clone(), path.to_string())
        }
        (None, Some(data)) => {
            let b = super::super::file::base64_decode(data.trim()).ok_or_else(|| bad(CMD, "`data` must be base64"))?;
            (b, str_param(p, "fileName").unwrap_or("Drawing.dxf").to_string())
        }
        (None, None) => return Err(bad(CMD, "`path` or `data` (base64) is required")),
    };
    let src = (hooks.read)(&bytes, &file).map_err(|e| bad(CMD, format!("{file}: {}", e.message)))?;
    let wanted: Option<Vec<String>> = match p.get("names") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) => Some(
            a.iter()
                .take(bidcad_doc::MAX_PAGE_SETUPS)
                .map(|v| v.as_str().map(|n| n.trim().to_string()).ok_or_else(|| bad(CMD, "`names` must be page setup names")))
                .collect::<Result<_>>()?,
        ),
        Some(_) => return Err(bad(CMD, "`names` must be a list of page setup names")),
    };
    let picked: Vec<NamedPageSetup> = match &wanted {
        None => src.page_setups.clone(),
        Some(names) => names
            .iter()
            .map(|n| src.page_setup(n).cloned().ok_or_else(|| bad(CMD, format!("{file} has no page setup `{n}`"))))
            .collect::<Result<_>>()?,
    };
    let replace = bool_or(p, "replace", false);
    let d = s.doc()?;
    let mut setups = d.page_setups.clone();
    let (mut imported, mut skipped) = (Vec::new(), Vec::new());
    for n in picked {
        match setups.iter().position(|x| x.name.eq_ignore_ascii_case(&n.name)) {
            Some(i) if replace => {
                imported.push(n.name.clone());
                if let Some(slot) = setups.get_mut(i) {
                    *slot = n;
                }
            }
            Some(_) => skipped.push(n.name),
            None if setups.len() >= bidcad_doc::MAX_PAGE_SETUPS => skipped.push(n.name),
            None => {
                imported.push(n.name.clone());
                setups.push(n);
            }
        }
    }
    if setups != d.page_setups {
        s.doc_mut()?.page_setups = setups;
    }
    s.touch();
    Ok(json!({ "imported": imported, "skipped": skipped, "file": file }))
}

#[cfg(test)]
#[path = "pagesetup_tests.rs"]
mod tests;
