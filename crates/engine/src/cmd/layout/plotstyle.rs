//! Plot styles: PLOTSTYLE (an object's or the current named plot style) and STYLESMANAGER (the
//! plot style tables: list, view, create, copy, rename, edit, delete, load and save, assign a
//! table to a layout, and the drawing's plot style mode).
//!
//! Tables the drawing keeps live in `Drawing::plot_style_tables` and are saved with it; they
//! shadow built-in tables of the same name. Editing a built-in table stores an edited copy in
//! the drawing. Table files are read in every form [`bidcad_doc::plotstyle_file`] knows (the
//! compressed `.ctb` / `.stb` form, its readable text and BidCad's JSON) and written in any of
//! them.
//!
//! The plot style mode (`PSTYLEMODE`: 1 colour-dependent, the default; 0 named) says which kind
//! of table the drawing's layouts are meant to use; assigning a table of the other kind, or
//! giving objects named styles in a colour-dependent drawing, is allowed and answered with
//! `warnings`.
//!
//! Typed at the command line, `-PLOTSTYLE` and `-STYLESMANAGER` prompt for their options.

use bidcad_doc::plotstyle_file::{self, TableFileFormat};
use bidcad_doc::{Drawing, PlotStyle, PlotStyleKind, PlotStyleTable};
use serde_json::{Value, json};

use super::*;

#[path = "plotstyle_prompts.rs"]
mod prompts;

const STYLESMANAGER_PARAMS: &str = "{action?: list (default)|get|new|copy|rename|set|delete|load|save|assign|mode, name?: table (\"x.ctb\"/\"x.stb\"), kind?: colorDependent|named (new), from?: table to copy (new), to?: new table name (copy, rename), description?, style?: {name | aci: 1-255, color?: \"#rrggbb\"|null, grayscale?, dither?, screening?: 0-100, linetype?: name|null, adaptive?, lineweight?: mm|null, pen?: 0-32, virtualPen?: 0-255, end?, join?, fill?, description?} (set), styles?: [style…] (set, several at once), removeStyle?: name, renameStyle?: {from, to} (set, named tables), scaleFactor?, applyFactor? (set), path? (load/save), text? | data?: base64 (load), format?: binary|text|json (save; default binary for a .ctb/.stb path, else json), layout? (assign; default the current layout), mode?: colorDependent|named (mode)}";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("plotstyle", "Plot Style...", run_plotstyle)
            .menu(&["Format", "Plot Style..."])
            .params(
                "{name?: \"ByLayer\"|\"ByBlock\"|style name, handles?|handle? (default: the selection; nothing selected sets the current plot style for new objects, CPLOTSTYLE)} (no name: reports the current style and the named styles)",
            ),
        CommandSpec::new("-plotstyle", "Plot Style (command line)", run_plotstyle)
            .params("{name?, handles?} (as PLOTSTYLE; typed: [?/Current] prompts)")
            .interactive(|_| Ok(Box::new(prompts::PlotStyleM::default()))),
        CommandSpec::new("stylesmanager", "Plot Style Manager...", run_stylesmanager).menu(&["File", "Plot Styles..."]).params(STYLESMANAGER_PARAMS),
        CommandSpec::new("-stylesmanager", "Plot Style Tables (command line)", run_stylesmanager)
            .params("(as STYLESMANAGER; typed: [?/Assign/Mode] prompts)")
            .interactive(|_| Ok(Box::new(prompts::StylesM::default()))),
    ]
}

// ---------- plot style mode ----------

/// The kind of table the drawing's plot style mode (`PSTYLEMODE`) asks for.
pub(crate) fn style_mode(d: &Drawing) -> PlotStyleKind {
    if d.header.i64("PSTYLEMODE", 1) == 0 { PlotStyleKind::Named } else { PlotStyleKind::ColorDependent }
}

fn kind_name(k: PlotStyleKind) -> &'static str {
    match k {
        PlotStyleKind::ColorDependent => "colorDependent",
        PlotStyleKind::Named => "named",
    }
}

/// A warning when a table of `kind` does not match the drawing's plot style mode.
fn mode_warning(d: &Drawing, table: &str, kind: PlotStyleKind) -> Option<String> {
    let mode = style_mode(d);
    (mode != kind).then(|| match mode {
        PlotStyleKind::ColorDependent => {
            format!(
                "`{table}` is a named table but the drawing uses colour-dependent plot styles (PSTYLEMODE 1); it plots by the objects' named styles"
            )
        }
        PlotStyleKind::Named => {
            format!("`{table}` is a colour-dependent table but the drawing uses named plot styles (PSTYLEMODE 0); it plots by the objects' colours")
        }
    })
}

// ---------- PLOTSTYLE ----------

/// The style names an object can be given: those of the named tables the layouts use, else of
/// every named table the drawing can use.
pub(crate) fn named_styles(d: &Drawing) -> Vec<String> {
    let mut used: Vec<PlotStyleTable> =
        d.layouts.iter().filter_map(|l| bidcad_doc::plot_style_table(d, &l.page.plot_style_table)).filter(|t| !t.is_color_dependent()).collect();
    if used.is_empty() {
        used = bidcad_doc::plot_style_table_names(d)
            .iter()
            .filter_map(|n| bidcad_doc::plot_style_table(d, n))
            .filter(|t| !t.is_color_dependent())
            .collect();
    }
    let mut out: Vec<String> = Vec::new();
    for s in used.iter().flat_map(|t| t.styles.iter()) {
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&s.name)) {
            out.push(s.name.clone());
        }
    }
    out
}

/// A plot style property value: `ByLayer`, `ByBlock` or a style name (at most 255 characters).
fn style_value(cmd: &str, v: &str) -> Result<String> {
    let v = v.trim();
    if v.is_empty() {
        return Err(bad(cmd, "the plot style name is empty"));
    }
    Ok(if v.eq_ignore_ascii_case("bylayer") {
        "ByLayer".into()
    } else if v.eq_ignore_ascii_case("byblock") {
        "ByBlock".into()
    } else {
        v.chars().take(255).collect()
    })
}

/// The warning for giving objects a named style in a colour-dependent drawing.
fn named_in_ctb_warning(d: &Drawing, name: &str) -> Vec<String> {
    let logical = name.eq_ignore_ascii_case("bylayer") || name.eq_ignore_ascii_case("byblock");
    if logical || style_mode(d) == PlotStyleKind::Named {
        return Vec::new();
    }
    vec![format!("the drawing uses colour-dependent plot styles (PSTYLEMODE 1): `{name}` takes effect when a layout plots with a named (.stb) table")]
}

pub(crate) fn run_plotstyle(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "plotstyle";
    let Some(name) = p.get("name") else {
        let d = s.doc()?;
        return Ok(json!({ "current": d.header.str("CPLOTSTYLE", "ByLayer"), "styles": named_styles(d), "mode": kind_name(style_mode(d)) }));
    };
    let name = style_value(cmd, name.as_str().ok_or_else(|| bad(cmd, "`name` must be a plot style name"))?)?;
    let handles = targets(s, p)?;
    let warnings = named_in_ctb_warning(s.doc()?, &name);
    if handles.is_empty() {
        s.doc_mut()?.header.set_str("CPLOTSTYLE", &name);
        return Ok(json!({ "current": name, "warnings": warnings }));
    }
    let mut changed = 0usize;
    for h in &handles {
        if super::super::curves::is_locked(s, *h) {
            continue;
        }
        let d = s.doc_mut()?;
        if d.entity(*h).is_none() {
            return Err(bad(cmd, format!("no object {}", h.hex())));
        }
        d.modify_entity(*h, |e| e.common.plot_style = name.clone())?;
        changed += 1;
    }
    Ok(json!({ "changed": changed, "plotStyle": name, "warnings": warnings }))
}

// ---------- STYLESMANAGER ----------

/// The layouts whose page setup names table `name`.
fn used_by(d: &Drawing, name: &str) -> Vec<String> {
    let mut ls: Vec<_> = d.layouts.iter().filter(|l| l.page.plot_style_table.trim().eq_ignore_ascii_case(name.trim())).collect();
    ls.arrange_by_key(|l| l.tab_order);
    ls.iter().map(|l| l.name.clone()).collect()
}

fn table_summary(d: &Drawing, t: &PlotStyleTable) -> Value {
    let in_drawing = d.plot_style_tables.iter().any(|x| x.name.eq_ignore_ascii_case(&t.name));
    json!({
        "name": t.name,
        "description": t.description,
        "kind": kind_name(t.kind),
        "styles": t.styles.len(),
        "inDrawing": in_drawing,
        "builtin": PlotStyleTable::builtin(&t.name).is_some() && !in_drawing,
        "usedBy": used_by(d, &t.name),
    })
}

/// A table name: trimmed, non-empty, at most 255 characters, no path separators.
fn checked_name(cmd: &str, key: &str, n: &str) -> Result<String> {
    let n = n.trim();
    if n.is_empty() {
        return Err(bad(cmd, format!("`{key}` (the table) is required")));
    }
    if n.contains(['/', '\\']) {
        return Err(bad(cmd, format!("`{key}` is a table name, not a path")));
    }
    Ok(n.chars().take(255).collect())
}

fn table_name(cmd: &str, p: &Value) -> Result<String> {
    let n = str_param(p, "name").ok_or_else(|| bad(cmd, "`name` (the table) is required"))?;
    // A name may carry a folder when it came from a file; the table is the file name.
    let n = n.rsplit(['/', '\\']).next().unwrap_or(n);
    checked_name(cmd, "name", n)
}

/// `name` with the extension of a table of `kind` (added when missing; a wrong one refused).
fn with_extension(cmd: &str, mut name: String, kind: PlotStyleKind) -> Result<String> {
    let ext = if kind == PlotStyleKind::ColorDependent { ".ctb" } else { ".stb" };
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(ext) {
        if lower.ends_with(".ctb") || lower.ends_with(".stb") {
            return Err(bad(cmd, format!("a {} table's name ends in {ext}", if ext == ".ctb" { "colour-dependent" } else { "named" })));
        }
        name.push_str(ext);
    }
    Ok(name)
}

/// The table `name` as the drawing sees it.
fn find_table(cmd: &str, d: &Drawing, name: &str) -> Result<PlotStyleTable> {
    bidcad_doc::plot_style_table(d, name).ok_or_else(|| bad(cmd, format!("no plot style table `{name}`")))
}

/// Whether a table called `name` exists, in the drawing or built in.
fn exists(d: &Drawing, name: &str) -> bool {
    bidcad_doc::plot_style_table(d, name).is_some()
}

/// Store `t` in the drawing, replacing a table of the same name.
fn store(d: &mut Drawing, t: PlotStyleTable) {
    match d.plot_style_tables.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&t.name)) {
        Some(x) => *x = t,
        None => d.plot_style_tables.push(t),
    }
}

/// A whole number in `lo..=hi`.
fn int_in(cmd: &str, v: &Value, key: &str, lo: u16, hi: u16) -> Result<u16> {
    v.as_f64()
        .filter(|n| n.is_finite() && n.fract() == 0.0 && (f64::from(lo)..=f64::from(hi)).contains(n))
        .map(|n| n as u16)
        .ok_or_else(|| bad(cmd, format!("`{key}` must be a whole number from {lo} to {hi}")))
}

fn bool_field(cmd: &str, v: &Value, key: &str) -> Result<Option<bool>> {
    v.get(key).map(|b| b.as_bool().ok_or_else(|| bad(cmd, format!("`{key}` must be true or false")))).transpose()
}

/// Apply the fields present in `v` to style `st`.
fn edit_style(cmd: &str, st: &mut PlotStyle, v: &Value) -> Result<()> {
    let opt_str = |k: &str| -> Result<Option<Option<String>>> {
        match v.get(k) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(None)),
            Some(Value::String(s)) if s.trim().is_empty() || s.eq_ignore_ascii_case("object") => Ok(Some(None)),
            Some(Value::String(s)) => Ok(Some(Some(s.trim().chars().take(255).collect()))),
            Some(_) => Err(bad(cmd, format!("`{k}` must be a string or null"))),
        }
    };
    if let Some(c) = opt_str("color")? {
        st.color = match c {
            None => None,
            Some(h) => Some(bidcad_color::Rgb::parse_hex(h.trim_start_matches('#')).ok_or_else(|| bad(cmd, "`color` must be \"#rrggbb\" or null"))?),
        };
    }
    if let Some(lt) = opt_str("linetype")? {
        st.linetype = lt;
    }
    if let Some(d) = opt_str("description")? {
        st.description = d.unwrap_or_default();
    }
    if let Some(g) = bool_field(cmd, v, "grayscale")? {
        st.grayscale = g;
    }
    if let Some(g) = bool_field(cmd, v, "dither")? {
        st.dither = g;
    }
    if let Some(g) = bool_field(cmd, v, "adaptive")? {
        st.adaptive = g;
    }
    if let Some(n) = v.get("pen") {
        st.pen = int_in(cmd, n, "pen", 0, bidcad_doc::MAX_PHYSICAL_PEN)?;
    }
    if let Some(n) = v.get("virtualPen") {
        st.virtual_pen = int_in(cmd, n, "virtualPen", 0, bidcad_doc::MAX_VIRTUAL_PEN)?;
    }
    if let Some(sc) = v.get("screening") {
        let n = sc.as_f64().filter(|n| n.is_finite() && (0.0..=100.0).contains(n)).ok_or_else(|| bad(cmd, "`screening` must be 0 to 100"))?;
        st.screening = n.round() as u8;
    }
    match v.get("lineweight") {
        None => {}
        Some(Value::Null) => st.lineweight = None,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("object") => st.lineweight = None,
        Some(w) => {
            let mm = w
                .as_f64()
                .filter(|n| n.is_finite() && (0.0..=2.11).contains(n))
                .ok_or_else(|| bad(cmd, "`lineweight` must be 0 to 2.11 mm or null"))?;
            st.lineweight = Some((mm * 100.0).round() as u16);
        }
    }
    fn field<T: serde::de::DeserializeOwned>(cmd: &str, v: &Value, k: &str, msg: &str) -> Result<Option<T>> {
        v.get(k).map(|x| serde_json::from_value(x.clone()).map_err(|_| bad(cmd, msg))).transpose()
    }
    if let Some(e) = field(cmd, v, "end", "`end` must be object, butt, square, round or diamond")? {
        st.end = e;
    }
    if let Some(j) = field(cmd, v, "join", "`join` must be object, miter, bevel, round or diamond")? {
        st.join = j;
    }
    if let Some(f) = field(
        cmd,
        v,
        "fill",
        "`fill` must be object, solid, checkerboard, crosshatch, diamonds, horizontalBars, slantLeft, slantRight, squareDots or verticalBars",
    )? {
        st.fill = f;
    }
    Ok(())
}

/// The index of the style an edit names: `aci` (colour-dependent tables) or `name` (a named
/// table gets a new style of that name).
fn style_index(cmd: &str, t: &mut PlotStyleTable, v: &Value) -> Result<usize> {
    if !v.is_object() {
        return Err(bad(cmd, "each style edit must be an object with `name` or `aci`"));
    }
    if let Some(aci) = v.get("aci") {
        if !t.is_color_dependent() {
            return Err(bad(cmd, format!("`{}` is a named table: pick its styles by `name`", t.name)));
        }
        let i = int_in(cmd, aci, "aci", 1, 255)?;
        return Ok(usize::from(i) - 1);
    }
    let sname = v.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
    let sname = sname.ok_or_else(|| bad(cmd, "`style.name` or `style.aci` is required"))?;
    match t.styles.iter().position(|x| x.name.eq_ignore_ascii_case(sname)) {
        Some(i) => Ok(i),
        None if t.kind == PlotStyleKind::Named => {
            if t.styles.len() >= bidcad_doc::MAX_NAMED_STYLES {
                return Err(bad(cmd, "the table has too many styles"));
            }
            t.styles.push(PlotStyle::object(&sname.chars().take(255).collect::<String>()));
            Ok(t.styles.len() - 1)
        }
        None => Err(bad(cmd, format!("`{}` has no style `{sname}` (colour-dependent styles are Color_1 to Color_255, or pass `aci`)", t.name))),
    }
}

/// STYLESMANAGER `set`: every edit applied to a copy, stored only when all of them are valid.
fn set_table(cmd: &str, s: &mut Session, p: &Value) -> Result<Value> {
    let name = table_name(cmd, p)?;
    let mut t = find_table(cmd, s.doc()?, &name)?;
    if let Some(desc) = str_param(p, "description") {
        t.description = desc.chars().take(255).collect();
    }
    if let Some(f) = p.get("scaleFactor") {
        t.scale_factor =
            f.as_f64().filter(|f| f.is_finite() && *f > 0.0 && *f <= 1e6).ok_or_else(|| bad(cmd, "`scaleFactor` must be a positive number"))?;
    }
    if let Some(a) = bool_field(cmd, p, "applyFactor")? {
        t.apply_factor = a;
    }
    if let Some(rm) = str_param(p, "removeStyle") {
        if t.is_color_dependent() {
            return Err(bad(cmd, "a colour-dependent table always has 255 styles"));
        }
        if rm.trim().eq_ignore_ascii_case(bidcad_doc::NORMAL_STYLE) {
            return Err(bad(cmd, "the Normal style can't be removed"));
        }
        let before = t.styles.len();
        t.styles.retain(|x| !x.name.eq_ignore_ascii_case(rm.trim()));
        if t.styles.len() == before {
            return Err(bad(cmd, format!("`{name}` has no style `{rm}`")));
        }
    }
    if let Some(r) = p.get("renameStyle") {
        if t.is_color_dependent() {
            return Err(bad(cmd, "colour-dependent styles are always named Color_1 to Color_255"));
        }
        let from = r.get("from").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
        let to = r.get("to").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
        let (Some(from), Some(to)) = (from, to) else { return Err(bad(cmd, "`renameStyle` needs `from` and `to` style names")) };
        if from.eq_ignore_ascii_case(bidcad_doc::NORMAL_STYLE) {
            return Err(bad(cmd, "the Normal style can't be renamed"));
        }
        if !from.eq_ignore_ascii_case(to) && t.by_name(to).is_some() {
            return Err(bad(cmd, format!("`{name}` already has a style `{to}`")));
        }
        let st =
            t.styles.iter_mut().find(|x| x.name.eq_ignore_ascii_case(from)).ok_or_else(|| bad(cmd, format!("`{name}` has no style `{from}`")))?;
        st.name = to.chars().take(255).collect();
    }
    let edits: Vec<&Value> = match (p.get("style"), p.get("styles")) {
        (Some(_), Some(_)) => return Err(bad(cmd, "pass `style` or `styles`, not both")),
        (Some(v), None) => vec![v],
        (None, Some(Value::Array(a))) if a.len() <= bidcad_doc::MAX_NAMED_STYLES => a.iter().collect(),
        (None, Some(_)) => return Err(bad(cmd, format!("`styles` must be a list of at most {} style edits", bidcad_doc::MAX_NAMED_STYLES))),
        (None, None) => Vec::new(),
    };
    for v in edits {
        let idx = style_index(cmd, &mut t, v)?;
        if let Some(st) = t.styles.get_mut(idx) {
            edit_style(cmd, st, v)?;
        }
    }
    let t = t.sanitized();
    let out = serde_json::to_value(&t).unwrap_or(Value::Null);
    store(s.doc_mut()?, t);
    Ok(out)
}

/// The bytes of a table file to load: `text`, base64 `data` or the file at `path`.
fn load_bytes(cmd: &str, s: &Session, p: &Value) -> Result<(Vec<u8>, String)> {
    if let Some(t) = str_param(p, "text") {
        if t.len() > bidcad_doc::MAX_TABLE_FILE {
            return Err(bad(cmd, "the plot style table file is too large"));
        }
        return Ok((t.as_bytes().to_vec(), String::new()));
    }
    if let Some(b64) = str_param(p, "data") {
        if b64.len() > bidcad_doc::MAX_TABLE_FILE / 3 * 4 + 8 {
            return Err(bad(cmd, "the plot style table file is too large"));
        }
        let bytes = super::super::file::base64_decode(b64.trim()).ok_or_else(|| bad(cmd, "`data` must be base64"))?;
        return Ok((bytes, String::new()));
    }
    let path = str_param(p, "path").ok_or_else(|| bad(cmd, "`path`, `text` or `data` is required"))?;
    // The virtual filesystem (the web's only files) or the disk.
    let bytes = s.vfs.read(path, bidcad_doc::MAX_TABLE_FILE).map_err(|e| match e {
        crate::vfs::VfsError::TooLarge { .. } => bad(cmd, format!("{path}: the plot style table file is too large")),
        e => bad(cmd, e.to_string()),
    })?;
    Ok((bytes.as_ref().clone(), path.to_string()))
}

fn load_table(cmd: &str, s: &mut Session, p: &Value) -> Result<Value> {
    let (bytes, path) = load_bytes(cmd, s, p)?;
    let format = plotstyle_file::detect_format(&bytes);
    let given = str_param(p, "name").map(|n| n.rsplit(['/', '\\']).next().unwrap_or(n).trim()).filter(|n| !n.is_empty());
    let file_name = given.unwrap_or(path.as_str());
    let mut t = plotstyle_file::read_table_file(&bytes, file_name).map_err(|e| bad(cmd, e.to_string()))?;
    if let Some(n) = given {
        t.name = checked_name(cmd, "name", n)?;
    }
    // A JSON file saved as `x.stb.json` names the table `x.stb`.
    if t.name.to_ascii_lowercase().ends_with(".json") {
        t.name.truncate(t.name.len() - ".json".len());
    }
    if t.name.is_empty() {
        return Err(bad(cmd, "the table has no name: pass `name`"));
    }
    t.name = with_extension(cmd, std::mem::take(&mut t.name), t.kind)?;
    let replaced = s.doc()?.plot_style_tables.iter().any(|x| x.name.eq_ignore_ascii_case(&t.name));
    let mut out = table_summary(s.doc()?, &t);
    store(s.doc_mut()?, t);
    if let Some(o) = out.as_object_mut() {
        o.insert("inDrawing".into(), json!(true));
        o.insert("builtin".into(), json!(false));
        o.insert("replaced".into(), json!(replaced));
        o.insert(
            "format".into(),
            json!(match format {
                Some(TableFileFormat::Binary) => "binary",
                Some(TableFileFormat::Text) => "text",
                _ => "json",
            }),
        );
    }
    Ok(out)
}

fn save_table(cmd: &str, s: &mut Session, p: &Value) -> Result<Value> {
    let name = table_name(cmd, p)?;
    let t = find_table(cmd, s.doc()?, &name)?;
    let path = str_param(p, "path");
    let format = match str_param(p, "format") {
        Some(f) => TableFileFormat::parse(f).ok_or_else(|| bad(cmd, "`format` must be binary, text or json"))?,
        None => match path.map(str::to_ascii_lowercase) {
            Some(pa) if pa.ends_with(".ctb") || pa.ends_with(".stb") => TableFileFormat::Binary,
            _ => TableFileFormat::Json,
        },
    };
    let (fname, warnings) = match format {
        TableFileFormat::Binary => ("binary", plotstyle_file::binary_losses(&t)),
        TableFileFormat::Text => ("text", plotstyle_file::binary_losses(&t)),
        TableFileFormat::Json => ("json", Vec::new()),
    };
    let bytes = plotstyle_file::write_table_file(&t, format);
    match path {
        None if format == TableFileFormat::Binary => Ok(
            json!({ "name": t.name, "format": fname, "data": super::super::file::base64_encode(&bytes), "bytes": bytes.len(), "warnings": warnings }),
        ),
        None => Ok(json!({ "name": t.name, "format": fname, "text": String::from_utf8_lossy(&bytes), "warnings": warnings })),
        Some(path) => {
            let n = bytes.len();
            s.vfs.write(path, bytes).map_err(|e| bad(cmd, e.to_string()))?;
            Ok(json!({ "name": t.name, "format": fname, "path": path, "bytes": n, "warnings": warnings }))
        }
    }
}

/// The layout an assignment is for: `layout`, else the current layout, else the first tab.
fn target_layout(cmd: &str, s: &Session, p: &Value) -> Result<String> {
    match str_param(p, "layout") {
        Some(n) if n.trim().eq_ignore_ascii_case("model") => {
            Err(bad(cmd, "model space has no page setup of its own yet: pass `plotStyleTable` to PLOT, or assign the table to a layout"))
        }
        Some(n) => super::layout_name(cmd, s.doc()?, n),
        None => match s.space().layout() {
            Some(n) => Ok(n.to_string()),
            None => {
                let d = s.doc()?;
                d.layouts.iter().min_by_key(|l| l.tab_order).map(|l| l.name.clone()).ok_or_else(|| bad(cmd, "the drawing has no layout"))
            }
        },
    }
}

/// Give a layout's page setup the plot style table `name` (`None` or empty: no table).
pub(crate) fn assign_table(cmd: &str, s: &mut Session, p: &Value) -> Result<Value> {
    let layout = target_layout(cmd, s, p)?;
    let raw = str_param(p, "name").ok_or_else(|| bad(cmd, "`name` (the table, or \"None\") is required"))?;
    let (table, warnings) = if bidcad_doc::no_plot_style_table(raw) {
        (String::new(), Vec::new())
    } else {
        let d = s.doc()?;
        let t = find_table(cmd, d, &table_name(cmd, p)?)?;
        (t.name.clone(), mode_warning(d, &t.name, t.kind).into_iter().collect::<Vec<_>>())
    };
    // Assigning the table a layout already has changes nothing (no undo step).
    let same = s.doc()?.layout(&layout).is_some_and(|l| l.page.plot_style_table == table);
    if !same && let Some(l) = s.doc_mut()?.layouts.iter_mut().find(|l| l.name == layout) {
        l.page.plot_style_table = table.clone();
    }
    Ok(json!({ "layout": layout, "plotStyleTable": if table.is_empty() { "None".to_string() } else { table }, "warnings": warnings }))
}

/// Report or set the plot style mode.
pub(crate) fn set_mode(cmd: &str, s: &mut Session, p: &Value) -> Result<Value> {
    let Some(m) = str_param(p, "mode") else {
        return Ok(json!({ "mode": kind_name(style_mode(s.doc()?)) }));
    };
    let kind = match m.trim().to_ascii_lowercase().as_str() {
        "colordependent" | "ctb" | "color" | "colour" | "1" => PlotStyleKind::ColorDependent,
        "named" | "stb" | "0" => PlotStyleKind::Named,
        _ => return Err(bad(cmd, "`mode` must be colorDependent or named")),
    };
    let d = s.doc()?;
    let changed = style_mode(d) != kind || d.header.get("PSTYLEMODE").is_none();
    let warnings: Vec<String> = d
        .layouts
        .iter()
        .filter_map(|l| bidcad_doc::plot_style_table(d, &l.page.plot_style_table).filter(|t| t.kind != kind).map(|t| (l.name.clone(), t.name)))
        .map(|(l, t)| format!("layout `{l}` plots with `{t}`, a table of the other kind"))
        .collect();
    if changed {
        s.doc_mut()?.header.set_i64("PSTYLEMODE", i64::from(kind == PlotStyleKind::ColorDependent));
    }
    Ok(json!({ "mode": kind_name(kind), "changed": changed, "warnings": warnings }))
}

pub(crate) fn run_stylesmanager(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "stylesmanager";
    let action = str_param(p, "action").unwrap_or("list").to_ascii_lowercase();
    match action.as_str() {
        "list" => {
            let d = s.doc()?;
            let tables: Vec<Value> = bidcad_doc::plot_style_table_names(d)
                .iter()
                .filter_map(|n| bidcad_doc::plot_style_table(d, n))
                .map(|t| table_summary(d, &t))
                .collect();
            let mut layouts: Vec<_> = d.layouts.iter().collect();
            layouts.arrange_by_key(|l| l.tab_order);
            let layouts: Vec<Value> = layouts
                .iter()
                .map(|l| {
                    let t = l.page.plot_style_table.trim();
                    json!({
                        "name": l.name,
                        "plotStyleTable": if bidcad_doc::no_plot_style_table(t) { "None" } else { t },
                        "displayPlotStyles": l.page.show_plot_styles,
                    })
                })
                .collect();
            Ok(json!({ "tables": tables, "mode": kind_name(style_mode(d)), "layouts": layouts }))
        }
        "get" => {
            let d = s.doc()?;
            let t = find_table(cmd, d, &table_name(cmd, p)?)?;
            let mut v = serde_json::to_value(&t).unwrap_or(Value::Null);
            if let (Some(o), Value::Object(sum)) = (v.as_object_mut(), table_summary(d, &t)) {
                for k in ["inDrawing", "builtin", "usedBy"] {
                    o.insert(k.into(), sum.get(k).cloned().unwrap_or(Value::Null));
                }
            }
            Ok(v)
        }
        "new" => {
            let name = table_name(cmd, p)?;
            let d = s.doc()?;
            let mut t = match str_param(p, "from") {
                Some(from) => find_table(cmd, d, from)?,
                None => {
                    let named = match str_param(p, "kind").map(str::to_ascii_lowercase).as_deref() {
                        None if name.to_ascii_lowercase().ends_with(".stb") => true,
                        None | Some("colordependent" | "ctb") => false,
                        Some("named" | "stb") => true,
                        Some(_) => return Err(bad(cmd, "`kind` must be colorDependent or named")),
                    };
                    if named { PlotStyleTable::named("", "", Vec::new()) } else { PlotStyleTable::color_dependent("", "", |_| None) }
                }
            };
            let name = with_extension(cmd, name, t.kind)?;
            if d.plot_style_tables.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                return Err(bad(cmd, format!("plot style table `{name}` already exists")));
            }
            t.name = name;
            if let Some(desc) = str_param(p, "description") {
                t.description = desc.chars().take(255).collect();
            }
            let t = t.sanitized();
            store(s.doc_mut()?, t.clone());
            Ok(table_summary(s.doc()?, &t))
        }
        "copy" => {
            let d = s.doc()?;
            let mut t = find_table(cmd, d, &table_name(cmd, p)?)?;
            let to = checked_name(cmd, "to", str_param(p, "to").unwrap_or_default())?;
            let to = with_extension(cmd, to, t.kind)?;
            if exists(d, &to) {
                return Err(bad(cmd, format!("plot style table `{to}` already exists")));
            }
            t.name = to;
            if let Some(desc) = str_param(p, "description") {
                t.description = desc.chars().take(255).collect();
            }
            let t = t.sanitized();
            store(s.doc_mut()?, t.clone());
            Ok(table_summary(s.doc()?, &t))
        }
        "rename" => {
            let name = table_name(cmd, p)?;
            let d = s.doc()?;
            let Some(t) = d.plot_style_tables.iter().find(|t| t.name.eq_ignore_ascii_case(&name)).cloned() else {
                return Err(bad(cmd, format!("the drawing keeps no plot style table `{name}` (built-in tables can't be renamed; copy one instead)")));
            };
            let to = with_extension(cmd, checked_name(cmd, "to", str_param(p, "to").unwrap_or_default())?, t.kind)?;
            if !to.eq_ignore_ascii_case(&t.name) && exists(d, &to) {
                return Err(bad(cmd, format!("plot style table `{to}` already exists")));
            }
            let layouts = used_by(d, &t.name);
            let old = t.name.clone();
            let d = s.doc_mut()?;
            if let Some(x) = d.plot_style_tables.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&old)) {
                x.name = to.clone();
            }
            // Layouts that plotted with it keep plotting with it.
            for l in d.layouts.iter_mut().filter(|l| layouts.contains(&l.name)) {
                l.page.plot_style_table = to.clone();
            }
            Ok(json!({ "name": to, "from": old, "layouts": layouts }))
        }
        "set" => set_table(cmd, s, p),
        "delete" => {
            let name = table_name(cmd, p)?;
            let users = used_by(s.doc()?, &name);
            let d = s.doc_mut()?;
            let before = d.plot_style_tables.len();
            d.plot_style_tables.retain(|t| !t.name.eq_ignore_ascii_case(&name));
            if d.plot_style_tables.len() == before {
                return Err(bad(cmd, format!("the drawing keeps no plot style table `{name}` (built-in tables can't be deleted)")));
            }
            let builtin_left = PlotStyleTable::builtin(&name).is_some();
            let warnings: Vec<String> = if users.is_empty() || builtin_left {
                Vec::new()
            } else {
                vec![format!("layouts {} still name `{name}`; they plot without a table until another is assigned", users.join(", "))]
            };
            Ok(json!({ "deleted": name, "usedBy": users, "warnings": warnings }))
        }
        "load" => load_table(cmd, s, p),
        "save" => save_table(cmd, s, p),
        "assign" => assign_table(cmd, s, p),
        "mode" => set_mode(cmd, s, p),
        other => Err(bad(cmd, format!("unknown action `{other}` (list, get, new, copy, rename, set, delete, load, save, assign, mode)"))),
    }
}
