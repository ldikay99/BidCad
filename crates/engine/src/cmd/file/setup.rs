//! NEW's blank-drawing setup: the unit system (named, or taken from a locale's region) and the
//! drawing scale.
//!
//! A metric drawing is in millimetres with millimetre-sized annotation; an imperial drawing is in
//! inches with inch-sized annotation (see [`bidcad_doc::Setup`]). The drawing scale multiplies
//! the annotation sizes, so the first dimension, text and hatch of a 1:50 plan read at plot size.

use bidcad_doc::{MAX_DRAWING_SCALE, MIN_DRAWING_SCALE, Units};
use serde_json::Value;

use super::*;

/// Regions whose drawings are customarily in inches: the countries of the US measurement system
/// (United States, Liberia, Myanmar) and the US territories. Every other region is metric.
const IMPERIAL_REGIONS: [&str; 9] = ["US", "LR", "MM", "PR", "GU", "VI", "AS", "MP", "UM"];

/// Longest locale tag NEW reads.
const MAX_LOCALE_LEN: usize = 64;

/// The unit system drawings follow in the locale `tag` (BCP 47, `es-ES`, `en_US`, `zh-Hant-TW`):
/// its measurement-system extension (`-u-ms-metric`, `-u-ms-ussystem`) when it has one, else its
/// region (inches in [`IMPERIAL_REGIONS`], millimetres elsewhere), else its language (`en`
/// alone keeps inches, any other language is metric). `None` when `tag` is not a locale tag.
pub fn units_for_locale(tag: &str) -> Option<Units> {
    let tag = tag.trim();
    if tag.is_empty() || tag.len() > MAX_LOCALE_LEN || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    let mut parts = tag.split(['-', '_']);
    let language = parts.next()?;
    if !(2..=8).contains(&language.len()) || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    // The `u` extension's `ms` key names the measurement system outright.
    let mut ext = rest.iter().skip_while(|p| !p.eq_ignore_ascii_case("u")).skip(1).take_while(|p| p.len() != 1);
    while let Some(key) = ext.next() {
        if key.eq_ignore_ascii_case("ms") {
            match ext.next().map(|v| v.to_ascii_lowercase()).as_deref() {
                Some("ussystem") => return Some(Units::Imperial),
                // Drafting in the United Kingdom is metric, whatever road signs say.
                Some("metric" | "uksystem") => return Some(Units::Metric),
                _ => break,
            }
        }
    }
    // The region: two letters or three digits, after the language (and script); a singleton
    // starts the extensions.
    let region = rest
        .iter()
        .take_while(|p| p.len() != 1)
        .find(|p| (p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic())) || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit())));
    Some(match region {
        Some(r) if IMPERIAL_REGIONS.contains(&r.to_ascii_uppercase().as_str()) => Units::Imperial,
        Some(_) => Units::Metric,
        None if language.eq_ignore_ascii_case("en") => Units::Imperial,
        None => Units::Metric,
    })
}

/// The units NEW's parameters name: `units`, else `metric`, else the region of `locale`; `None`
/// when they name none (the session default, MEASUREINIT, applies).
pub(super) fn units_param(p: &Value) -> Result<Option<Units>> {
    let given = |key: &str| p.get(key).filter(|v| !v.is_null());
    if let Some(v) = given("units") {
        return match v.as_str().map(|t| t.trim().to_ascii_lowercase()).as_deref() {
            Some("metric" | "mm" | "millimeters" | "millimetres") => Ok(Some(Units::Metric)),
            Some("imperial" | "in" | "inch" | "inches") => Ok(Some(Units::Imperial)),
            _ => Err(bad("new", "`units` must be \"metric\" (millimetres) or \"imperial\" (inches)")),
        };
    }
    if let Some(v) = given("metric") {
        let metric = v.as_bool().ok_or_else(|| bad("new", "`metric` must be true or false"))?;
        return Ok(Some(if metric { Units::Metric } else { Units::Imperial }));
    }
    if let Some(v) = given("locale") {
        let units = v.as_str().and_then(units_for_locale);
        return units.map(Some).ok_or_else(|| bad("new", "`locale` must be a language tag such as \"es-ES\" or \"en-US\""));
    }
    Ok(None)
}

/// NEW's `scale`: a drawing scale (`"1:50"`, `"2:1"`, a scale-list name such as
/// `"1/4\" = 1'-0\""`) or a factor (drawing units per paper unit); 1 when absent.
pub(super) fn scale_param(p: &Value) -> Result<f64> {
    let Some(v) = p.get("scale").filter(|v| !v.is_null()) else { return Ok(1.0) };
    let k = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(t) => parse_scale(t),
        _ => None,
    };
    k.filter(|k| k.is_finite() && (MIN_DRAWING_SCALE..=MAX_DRAWING_SCALE).contains(k)).ok_or_else(|| {
        bad(
            "new",
            format!("`scale` must be a drawing scale such as \"1:50\" or \"2:1\", or a factor from {MIN_DRAWING_SCALE} to {MAX_DRAWING_SCALE}"),
        )
    })
}

/// `"1:50"` is 50 drawing units per paper unit, `"2:1"` is 0.5; a name from the standard scale
/// list (the architectural `1/4" = 1'-0"`) is that scale; a bare number is the factor.
fn parse_scale(t: &str) -> Option<f64> {
    let t = t.trim();
    if t.len() > 64 {
        return None;
    }
    if let Some(s) = bidcad_doc::imperial_scales().into_iter().find(|s| s.name.eq_ignore_ascii_case(t)) {
        return (s.paper_units > 0.0).then(|| s.drawing_units / s.paper_units);
    }
    match t.split_once(':') {
        Some((paper, drawing)) => {
            let (paper, drawing) = (paper.trim().parse::<f64>().ok()?, drawing.trim().parse::<f64>().ok()?);
            (paper.is_finite() && drawing.is_finite() && paper > 0.0 && drawing > 0.0).then(|| drawing / paper)
        }
        None => t.parse().ok(),
    }
}

/// The paper NEW gives the new drawing's sheets (every layout's page setup), as PAGESETUP would.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Paper {
    pub size: Option<&'static bidcad_render::PaperSize>,
    pub landscape: Option<bool>,
}

/// NEW's `paper` (a paper name PAGESETUP knows: `A3`, `Letter`, `ANSI B`; absent, null or empty:
/// the sheets the new drawing comes with) and `landscape` (true or false; absent: as made).
pub(super) fn paper_param(p: &Value) -> Result<Paper> {
    let size = match p.get("paper").filter(|v| !v.is_null()) {
        None => None,
        Some(Value::String(t)) if t.trim().is_empty() => None,
        Some(Value::String(t)) => Some(bidcad_render::paper_size(t).ok_or_else(|| {
            let known: Vec<&str> = bidcad_render::PAPER_SIZES.iter().filter_map(|p| p.aliases.first().copied()).collect();
            let name: String = t.chars().take(40).collect();
            bad("new", format!("unknown paper size `{name}` (known: {})", known.join(", ")))
        })?),
        Some(_) => return Err(bad("new", "`paper` must be a paper name such as \"A3\" or \"Letter\"")),
    };
    let landscape = match p.get("landscape").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad("new", "`landscape` must be true or false"))?),
    };
    Ok(Paper { size, landscape })
}

/// Give the sheets of the drawing just made (`i`) and its model page the chosen paper. It stays an unchanged new
/// drawing: nothing to save, no undo step.
pub(super) fn apply_paper(s: &mut Session, i: usize, paper: Paper) {
    if paper == Paper::default() {
        return;
    }
    let Some(st) = s.docs.get_mut(i) else { return };
    let d = std::sync::Arc::make_mut(&mut st.doc);
    let set = |page: &mut bidcad_doc::PageSetup| {
        if let Some(ps) = paper.size {
            page.paper = ps.name.into();
            page.width_mm = ps.width_mm;
            page.height_mm = ps.height_mm;
        }
        if let Some(landscape) = paper.landscape {
            page.landscape = landscape;
        }
    };
    for l in &mut d.layouts {
        set(&mut l.page);
    }
    // Model space plots on the same paper: its page setup (the template's, else the default
    // model page) takes the paper and keeps the rest.
    let mut model = d.model_page_or_default();
    set(&mut model);
    d.model_page = Some(model);
    st.saved = st.doc.clone();
    st.revision += 1;
}

/// The units' name in NEW's result.
pub(super) fn units_name(u: Units) -> &'static str {
    match u {
        Units::Metric => "metric",
        Units::Imperial => "imperial",
    }
}
