//! Named page setups (PAGESETUP) and model space's own page setup.
//!
//! A named page setup is a saved set of plot settings (DXF PLOTSETTINGS objects in the
//! `ACAD_PLOTSETTINGS` dictionary). Applying one copies its settings into a layout's page setup
//! (or into model space's) and remembers its name there (the plot settings' group 1). Model space
//! setups (plot layout flag 1024) apply to model space, the others to layouts.

use serde::{Deserialize, Serialize};

use crate::{Drawing, PageSetup, RawTag};

/// Most named page setups a drawing keeps (hostile files; the reader stops there with a note).
pub const MAX_PAGE_SETUPS: usize = 10_000;
/// Longest page setup name (characters).
pub const MAX_PAGE_SETUP_NAME: usize = 255;
/// Most groups of a PLOTSETTINGS object kept as they were read ([`NamedPageSetup::extra`]).
pub const MAX_PAGE_SETUP_EXTRA: usize = 4096;

/// Characters a page setup name may not contain (the same as layout names).
const BAD_CHARS: &[char] = &['<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', ',', '=', '`'];

/// The ISO A4 paper a metric drawing's model space plots on by default.
const A4: (&str, f64, f64) = ("ISO A4 (210.00 x 297.00 MM)", 210.0, 297.0);

/// A saved, named page setup.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedPageSetup {
    pub name: String,
    /// A model space page setup: model space applies it, layouts apply the others.
    pub model: bool,
    pub page: PageSetup,
    /// Groups of the PLOTSETTINGS object read from a file that BidCad does not model (another
    /// program's shade plot settings, view name, xdata…), written back as they were.
    #[serde(skip)]
    pub extra: Vec<RawTag>,
}

impl NamedPageSetup {
    pub fn new(name: &str, model: bool, page: PageSetup) -> Self {
        let page = PageSetup { name: name.to_string(), ..page };
        NamedPageSetup { name: name.to_string(), model, page, extra: Vec::new() }
    }
}

/// A page setup name as typed, trimmed and checked: not empty, at most
/// [`MAX_PAGE_SETUP_NAME`] characters, no control characters and none of `<>/\":;?*|,=``.
pub fn check_page_setup_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("the page setup name is empty".into());
    }
    if n.chars().count() > MAX_PAGE_SETUP_NAME {
        return Err(format!("the page setup name is longer than {MAX_PAGE_SETUP_NAME} characters"));
    }
    if n.contains(BAD_CHARS) || n.chars().any(char::is_control) {
        return Err(format!("invalid page setup name `{n}`"));
    }
    Ok(n.to_string())
}

impl Drawing {
    /// The page setup model space plots with when it has none of its own: the drawing extents
    /// scaled to fit and centred on ANSI A (inch drawings) or ISO A4 (metric drawings) paper,
    /// landscape, with lineweights.
    pub fn default_model_page(&self) -> PageSetup {
        let mut p = PageSetup { plot_area: "extents".into(), scale_to_fit: true, center: true, ..PageSetup::default() };
        if self.header.i64("MEASUREMENT", 0) == 1 {
            (p.paper, p.width_mm, p.height_mm) = (A4.0.into(), A4.1, A4.2);
        }
        p
    }

    /// Model space's page setup: its own, else [`Drawing::default_model_page`].
    pub fn model_page_or_default(&self) -> PageSetup {
        self.model_page.clone().unwrap_or_else(|| self.default_model_page())
    }

    /// The named page setup called `name` (any case).
    pub fn page_setup(&self, name: &str) -> Option<&NamedPageSetup> {
        let n = name.trim();
        self.page_setups.iter().find(|p| p.name.eq_ignore_ascii_case(n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_model_page_follows_measurement() {
        let imperial = Drawing::new_imperial().default_model_page();
        assert_eq!((imperial.paper.as_str(), imperial.width_mm), ("ANSI A (8.50 x 11.00 Inches)", 215.9));
        assert!(imperial.scale_to_fit && imperial.center && imperial.lineweights && imperial.landscape);
        assert_eq!(imperial.plot_area, "extents");
        let metric = Drawing::new_metric().default_model_page();
        assert_eq!((metric.paper.as_str(), metric.width_mm, metric.height_mm), (A4.0, 210.0, 297.0));
        let mut d = Drawing::new_metric();
        assert_eq!(d.model_page_or_default(), metric);
        d.model_page = Some(PageSetup { paper: "custom".into(), ..PageSetup::default() });
        assert_eq!(d.model_page_or_default().paper, "custom");
    }

    #[test]
    fn names_are_checked_and_found_in_any_case() {
        assert_eq!(check_page_setup_name("  Plot A3 ").as_deref(), Ok("Plot A3"));
        for bad in ["", "   ", "a/b", "x\ny", "q?", &"n".repeat(256)] {
            assert!(check_page_setup_name(bad).is_err(), "{bad:?}");
        }
        let mut d = Drawing::new_imperial();
        d.page_setups.push(NamedPageSetup::new("Check Plot", false, PageSetup::default()));
        assert_eq!(d.page_setup(" check plot ").map(|p| p.page.name.as_str()), Some("Check Plot"));
        assert!(d.page_setup("other").is_none());
    }
}
