//! Building a space's display list one part of its entity store at a time.
//!
//! The canvas keeps one display list per [`EntityStore`](bidcad_doc::EntityStore) chunk
//! (`chunk_slices`), so an edit re-tessellates only the chunks it touched and a rebuild for a new
//! zoom level can be spread over several frames. [`SpaceBuild::part`] builds the entities of one
//! chunk exactly as [`build`](crate::build) builds them inside the whole space: the parts of a
//! store laid end to end ([`DisplayList::append`]) are the list [`build`](crate::build) returns
//! (see the tests). [`same_context`] tells whether a part built from one drawing is still valid
//! for another: everything an entity's tessellation reads besides the entity itself.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use bidcad_doc::{Drawing, Entity, EntityKind, Space};
use bidcad_geom::Mat3;

use crate::paper::Sheet;
use crate::{Builder, DisplayList, MAX_VIEWPORTS, Options, entity, pen, plotstyle, style_table, top_ctx, viewport, with_point_view};

/// What every part of one on-screen build of a space shares: the drawing, the options (with the
/// view height for relative point sizes resolved once), the plot style table a layout displays,
/// and a layout's sheet.
pub struct SpaceBuild<'a> {
    d: &'a Drawing,
    opts: Options,
    styler: Option<plotstyle::Styler>,
    paper: bool,
    sheet: Option<Sheet>,
}

impl<'a> SpaceBuild<'a> {
    /// Prepare an on-screen build of `space` (as [`build`](crate::build), not a plot).
    pub fn new(d: &'a Drawing, space: &Space, opts: &Options) -> SpaceBuild<'a> {
        let opts = with_point_view(d, space, opts);
        let styler = style_table(d, space, &opts, false).map(|t| plotstyle::Styler::new(d, t));
        let (paper, sheet) = match space {
            Space::Paper(name) => (true, crate::paper::sheet(d, name)),
            Space::Model => (false, None),
        };
        SpaceBuild { d, opts, styler, paper, sheet }
    }

    /// The paper sheet of a layout ([`DisplayList::sheet`] of the whole list).
    pub fn sheet(&self) -> Option<Sheet> {
        self.sheet
    }

    /// The options the parts are built with.
    pub fn options(&self) -> &Options {
        &self.opts
    }

    /// The display list of `ents`, a run of the space's entities in drawing order. `expanded`:
    /// block contents the parts before it expanded (they share [`crate::MAX_BLOCK_EXPANSION`]);
    /// `viewports`: layout viewports before it (at most `MAX_VIEWPORTS` are drawn). The part's
    /// own [`DisplayList::sheet`] is `None`.
    pub fn part<'e>(&self, ents: impl IntoIterator<Item = &'e Arc<Entity>>, expanded: usize, viewports: usize) -> DisplayList {
        let budget = AtomicUsize::new(expanded);
        let mut b = Builder {
            list: DisplayList::default(),
            opts: &self.opts,
            plotting: false,
            styles: self.styler.as_ref(),
            named: None,
            shared_budget: Some(&budget),
            transparency: 0,
        };
        let mut viewports = viewports;
        for e in ents {
            if self.paper
                && let EntityKind::Viewport(vp) = &e.kind
            {
                if viewports < MAX_VIEWPORTS {
                    viewports += 1;
                    viewport(&mut b, self.d, e, vp);
                }
                continue;
            }
            entity(&mut b, &top_ctx(self.d, Mat3::IDENTITY, e.handle, &[], &[]), e);
        }
        // A layout is drawn in paper units, so its pens become geometry now.
        if let Some(sheet) = self.sheet {
            pen::apply(&mut b.list, sheet.unit_mm);
        }
        b.list
    }
}

/// A fingerprint of the fonts text is drawn with (the registered fonts and the substitution
/// settings): a part built before a font arrived is stale once it is there.
pub fn font_fingerprint() -> u64 {
    use bidcad_fonts::ttf;
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (ttf::list(), ttf::font_alt(), ttf::fallback_fonts()).hash(&mut h);
    h.finish()
}

/// Layout viewports among `ents` (what [`SpaceBuild::part`] counts against `MAX_VIEWPORTS`).
pub fn viewports_in<'e>(ents: impl IntoIterator<Item = &'e Arc<Entity>>) -> usize {
    ents.into_iter().filter(|e| matches!(e.kind, EntityKind::Viewport(_))).count()
}

/// Whether a part of `space` built from drawing `a` is still exact for drawing `b`, given that
/// the part's own entities are the same: every table, style, block, header variable and setting
/// the tessellation reads is equal. Header variables that only remember a command's last input
/// ([`INPUT_MEMORY`]) are ignored, so drawing a circle (which remembers its radius) does not
/// invalidate every part. Entity stores are not compared (model space and every layout's
/// entities): a layout viewport shows model space and is clipped by another object, so a caller
/// keeping parts must rebuild the parts holding viewports ([`viewports_in`]) whenever the
/// drawing changed at all.
///
/// The comparison destructures [`Drawing`] without a rest pattern: a new field fails to compile
/// here until someone decides whether it affects drawing.
pub fn same_context(a: &Drawing, b: &Drawing, space: &Space) -> bool {
    if std::ptr::eq(a, b) {
        return true;
    }
    let Drawing {
        header,
        foreign: _,
        layers,
        linetypes,
        text_styles,
        dim_styles,
        mleader_styles,
        table_styles,
        mline_styles,
        blocks,
        model,
        layouts,
        views: _,
        vports: _,
        ucss: _,
        layer_states: _,
        groups: _,
        plot_style_tables,
        // Named page setups and model space's page setup only matter when plotting.
        page_setups: _,
        model_page: _,
        constraints: _,
        parametric: _,
        scales,
        handseed: _,
        hidden_objects,
        read_notes: _,
        refedit: _,
        skipped_records: _,
    } = a;
    let same_blocks = blocks.len() == b.blocks.len() && blocks.iter().zip(&b.blocks).all(|((ka, va), (kb, vb))| ka == kb && Arc::ptr_eq(va, vb));
    // Layouts (their sheets, plot styles shown, paper units) only draw in paper space: a model
    // space part never reads them.
    let same_layouts = matches!(space, Space::Model)
        || (layouts.len() == b.layouts.len()
            && layouts.iter().zip(&b.layouts).all(|(x, y)| x.name == y.name && x.tab_order == y.tab_order && x.page == y.page));
    // The space being built decides which entity store the parts come from (not compared).
    let _ = model;
    same_blocks
        && same_layouts
        && same_header(header, &b.header)
        && *layers == b.layers
        && *linetypes == b.linetypes
        && *text_styles == b.text_styles
        && *dim_styles == b.dim_styles
        && *mleader_styles == b.mleader_styles
        && *table_styles == b.table_styles
        && *mline_styles == b.mline_styles
        && *plot_style_tables == b.plot_style_tables
        && *scales == b.scales
        && *hidden_objects == b.hidden_objects
}

/// Header variables that only hold what a command uses for new objects or remembers from its
/// last use: no existing object draws differently when they change.
pub const INPUT_MEMORY: &[&str] = &[
    "CECOLOR",
    "CECOLOR_RGB",
    "CELTSCALE",
    "CELTYPE",
    "CELWEIGHT",
    "CETRANSPARENCY",
    "CHAMMODE",
    "CHAMFERA",
    "CHAMFERB",
    "CHAMFERC",
    "CHAMFERD",
    "CIRCLERAD",
    "CLAYER",
    "CMLEADERSTYLE",
    "CMLJUST",
    "CMLSCALE",
    "CMLSTYLE",
    "CPLOTSTYLE",
    "CTABLESTYLE",
    "EDGEMODE",
    "FILLETRAD",
    "HANDSEED",
    "HPANG",
    "HPNAME",
    "HPSCALE",
    "HPSEPARATE",
    "HPSPACE",
    "INSBASE",
    "INSNAME",
    "LASTPOINT",
    "LIMMAX",
    "LIMMIN",
    "OFFSETDIST",
    "PLINEWID",
    "POLYSIDES",
    "PROJMODE",
    "SPLKNOTS",
    "TDUPDATE",
    "TDUUPDATE",
    "TDINDWG",
    "TEXTSIZE",
    "TEXTSTYLE",
    "THICKNESS",
    "TRIMEXTENDMODE",
    "TRIMMODE",
];

fn same_header(a: &bidcad_doc::Header, b: &bidcad_doc::Header) -> bool {
    if a == b {
        return true;
    }
    let drawn = |(k, _): &(&String, &bidcad_doc::HVal)| !INPUT_MEMORY.contains(&k.as_str());
    a.vars.iter().filter(drawn).eq(b.vars.iter().filter(drawn))
}
