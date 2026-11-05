//! Plot settings in DXF (DXF Reference, PLOTSETTINGS and LAYOUT objects, the AcDbPlotSettings
//! subclass): the plot settings of each layout (and of the Model layout, model space's page
//! setup) and the named page setups kept as PLOTSETTINGS objects in the `ACAD_PLOTSETTINGS`
//! dictionary.
//!
//! A named page setup read from a file keeps the groups BidCad does not model
//! ([`NamedPageSetup::extra`]: shade plot settings, the plot view name, unknown flag bits, other
//! applications' xdata) and writes them back as they were. References to other objects among
//! them are dropped: they would point at objects that are renumbered on save.

use bidcad_doc::{Drawing, MAX_PAGE_SETUP_EXTRA, NamedPageSetup, PageSetup, RawTag};
use bidcad_dxf::Tag;

use crate::dxf_raw::{is_pointer, raw, tag};

/// Plot layout flags (group 70) BidCad sets from the page setup: 2 display plot styles, 4
/// centred, 16 standard scale, 32 plot plot styles, 128 print lineweights, 512 draw viewports
/// first, 1024 model type. Other bits of a file's flags are kept.
const KNOWN_FLAGS: i64 = 2 | 4 | 16 | 32 | 128 | 512 | 1024;
/// The model type flag: a model space page setup.
pub(crate) const MODEL_TYPE: i64 = 1024;

/// AcDbPlotSettings groups BidCad writes from the page setup.
const MODELLED: &[i32] = &[1, 2, 4, 7, 40, 41, 42, 43, 44, 45, 48, 49, 70, 72, 73, 74, 75, 140, 141, 142, 143, 147];
/// AcDbPlotSettings groups BidCad writes with a default unless a file gave them (plot view
/// name, plot origin, paper image origin).
const DEFAULTED: &[i32] = &[6, 46, 47, 148, 149];

/// The AcDbPlotSettings groups (from `100 AcDbPlotSettings` to the paper image origin) of a page
/// setup named `name`; `model` sets the model type flag. `extra`: groups kept from the file
/// (see [`extra_groups`]), after the modelled ones, xdata last.
pub(crate) fn plot_settings(d: &Drawing, name: &str, page: &PageSetup, model: bool, extra: &[RawTag]) -> Vec<Tag> {
    let given = |code: i32| extra.iter().find(|r| r.code == code).map(tag);
    let mut t: Vec<Tag> = Vec::with_capacity(40 + extra.len().min(MAX_PAGE_SETUP_EXTRA));
    // Plot scale: a standard scale when fitting or 1:1, otherwise custom (142 paper units per
    // 143 drawing units).
    let scale = if page.scale.is_finite() && page.scale > 0.0 { page.scale } else { 1.0 };
    // The plot window's corners (0 when the page setup has none).
    let win = page.window.filter(|w| w.iter().all(|v| v.is_finite())).unwrap_or([0.0; 4]);
    let standard = page.scale_to_fit || scale == 1.0;
    let kept_bits = given(70).map(|t| t.i64()).unwrap_or(0) & !KNOWN_FLAGS;
    let flags = kept_bits
        | 512
        | 32
        | if standard { 16 } else { 0 }
        | if page.lineweights { 128 } else { 0 }
        | if page.center { 4 } else { 0 }
        | if page.show_plot_styles { 2 } else { 0 }
        | if model { MODEL_TYPE } else { 0 };
    let plot_type = match page.plot_area.as_str() {
        "display" => 0,
        "extents" => 1,
        "limits" => 2,
        "window" => 4,
        _ => 5,
    };
    let num = |v: f64| if v.is_finite() { v } else { 0.0 };
    t.push(Tag::s(100, "AcDbPlotSettings"));
    t.push(Tag::s(1, name));
    let device = page.device.trim();
    t.push(Tag::s(2, if device.is_empty() || device.eq_ignore_ascii_case("None") { "none_device" } else { device }));
    t.push(Tag::s(4, page.paper.replace(' ', "_")));
    t.push(given(6).unwrap_or_else(|| Tag::s(6, "")));
    for (c, v) in [
        (40, page.margins_mm[0]),
        (41, page.margins_mm[1]),
        (42, page.margins_mm[2]),
        (43, page.margins_mm[3]),
        (44, page.width_mm),
        (45, page.height_mm),
    ] {
        t.push(Tag::f(c, num(v)));
    }
    t.push(given(46).unwrap_or_else(|| Tag::f(46, 0.0)));
    t.push(given(47).unwrap_or_else(|| Tag::f(47, 0.0)));
    for (c, v) in [(48, win[0]), (49, win[1]), (140, win[2]), (141, win[3]), (142, scale), (143, 1.0)] {
        t.push(Tag::f(c, v));
    }
    t.push(Tag::i(70, flags));
    // Plot paper units: 1 millimetres, 0 inches.
    t.push(Tag::i(72, i64::from(bidcad_render::paper::page_unit_mm(d, page) == 1.0)));
    // Plot rotation: 0 none, 1 a quarter turn (landscape), 2 and 3 the same upside-down.
    t.push(Tag::i(73, i64::from(page.landscape) + if page.upside_down { 2 } else { 0 }));
    t.push(Tag::i(74, plot_type));
    t.push(Tag::s(7, page.plot_style_table.clone()));
    t.push(Tag::i(75, if page.scale_to_fit { 0 } else { 16 }));
    t.push(Tag::f(147, scale));
    t.push(given(148).unwrap_or_else(|| Tag::f(148, 0.0)));
    t.push(given(149).unwrap_or_else(|| Tag::f(149, 0.0)));
    t.extend(extra.iter().filter(|r| r.code < 1000 && r.code != 70 && !DEFAULTED.contains(&r.code)).map(tag));
    t.extend(extra.iter().filter(|r| r.code >= 1000).map(tag));
    t
}

/// The groups of a PLOTSETTINGS record (without its `0` group) that BidCad does not model and
/// writes back: everything but the handle, owner, reactor and extension dictionary groups,
/// subclass markers, the modelled groups (the plot layout flags are kept for their unknown bits),
/// references to other objects and BidCad's own xdata. At most [`MAX_PAGE_SETUP_EXTRA`].
pub(crate) fn extra_groups(tags: &[Tag]) -> Vec<RawTag> {
    // Kept in the order they are written back, so a file BidCad wrote reads back the same:
    // the defaulted groups that differ from the default, the unknown flag bits, the other
    // groups, then the xdata.
    let (mut defaulted, mut flags, mut other, mut xdata) = (Vec::new(), None, Vec::new(), Vec::new());
    let mut in_group = false;
    let mut owner_seen = false;
    let mut own_app = false;
    for t in tags.iter().take(MAX_PAGE_SETUP_EXTRA.saturating_mul(4)) {
        if t.code >= 1000 {
            if t.code == 1001 {
                own_app = t.str().trim().eq_ignore_ascii_case(crate::dxf_ext::APP);
            }
            if !own_app && !is_pointer(t.code) {
                xdata.push(raw(t));
            }
            continue;
        }
        match t.code {
            102 => in_group = t.str().trim().starts_with('{'),
            _ if in_group => {}
            5 | 100 => {}
            330 if !owner_seen => owner_seen = true,
            70 => flags = Some(t.i64() & !KNOWN_FLAGS).filter(|f| *f != 0),
            6 if t.str().is_empty() => {}
            c if DEFAULTED.contains(&c) && c != 6 && t.f64() == 0.0 => {}
            c if DEFAULTED.contains(&c) => defaulted.push(raw(t)),
            c if MODELLED.contains(&c) || is_pointer(c) => {}
            _ => other.push(raw(t)),
        }
    }
    let flags = flags.map(|f| RawTag { code: 70, value: f.to_string() });
    let mut out: Vec<RawTag> = defaulted.into_iter().chain(flags).chain(other).chain(xdata).collect();
    out.truncate(MAX_PAGE_SETUP_EXTRA);
    out
}

/// A named page setup from a PLOTSETTINGS record: its name is group 1, else `key` (its entry in
/// the plot settings dictionary). `None` without a usable name.
pub(crate) fn named(tags: &[Tag], key: Option<&str>, page: PageSetup) -> Option<NamedPageSetup> {
    let start = tags.iter().position(|t| t.code == 100 && t.str().trim() == "AcDbPlotSettings").unwrap_or(0);
    let body = tags.get(start..).unwrap_or(&[]);
    let own = body.iter().take_while(|t| t.code < 1000).find(|t| t.code == 1).map(Tag::str);
    let name = own.filter(|n| !n.trim().is_empty()).or_else(|| key.map(str::to_string))?;
    let name = bidcad_doc::check_page_setup_name(&name).ok()?;
    let flags = body.iter().take_while(|t| t.code < 1000).find(|t| t.code == 70).map(Tag::i64).unwrap_or(0);
    let mut s = NamedPageSetup::new(&name, flags & MODEL_TYPE != 0, page);
    s.extra = extra_groups(tags);
    Some(s)
}

/// Model space's page setup as read from the Model layout's plot settings: `None` when it is
/// what BidCad writes for a drawing without one (the default model page, or the default an
/// earlier BidCad wrote), so such a drawing keeps following its units.
pub(crate) fn model_page(d: &Drawing, page: PageSetup) -> Option<PageSetup> {
    // What a page setup looks like after a write and a read: paper units as the file says,
    // plot transparency not stored.
    let on_file = |p: &PageSetup| PageSetup {
        paper_mm: bidcad_render::paper::page_unit_mm(d, p) == 1.0,
        plot_transparency: false,
        name: p.name.trim().to_string(),
        ..p.clone()
    };
    let read = on_file(&page);
    let legacy = PageSetup { plot_area: "extents".into(), scale_to_fit: true, ..PageSetup::default() };
    let defaults = [d.default_model_page(), legacy];
    if defaults.iter().any(|p| on_file(p) == read) { None } else { Some(page) }
}
