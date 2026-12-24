//! Building a space's display list one part of its entity store at a time.
//!
//! The canvas keeps one display list per [`EntityStore`](bidcad_doc::EntityStore) chunk
//! (`chunk_slices`), so an edit re-tessellates only the chunks it touched and a rebuild for a new
//! zoom level can be spread over several frames. [`SpaceBuild::part`] builds the entities of one
//! chunk exactly as [`build`](crate::build) builds them inside the whole space: the parts of a
//! store laid end to end ([`DisplayList::append`]) are the list [`build`](crate::build) returns
//! (see the tests). [`same_context`] tells whether a part built from one drawing is still valid
//! for another: everything an entity's tessellation reads besides the entity itself;
//! [`context_change`] tells a change of layers apart, so only the parts whose entities draw on
//! those layers ([`layer_deps`], [`LayerChange::touches`]) need rebuilding. [`ViewportBuild`]
//! does the same for model space seen through a layout viewport.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use bidcad_doc::{Drawing, Entity, EntityKind, Handle, Space};
use bidcad_geom::{Bounds2, Mat3};

use crate::paper::Sheet;
use crate::{Builder, Ctx, DisplayList, MAX_VIEWPORTS, Options, entity, pen, plotstyle, style_table, top_ctx, top_entity, viewport, with_point_view};

/// What every part of one on-screen build of a space shares: the drawing, the options (with the
/// view height for relative point sizes resolved once), the plot style table a layout displays,
/// and a layout's sheet.
pub struct SpaceBuild<'a> {
    d: &'a Drawing,
    opts: Options,
    /// For what is outside the area being looked at.
    far: Option<Options>,
    styler: Option<plotstyle::Styler>,
    paper: bool,
    sheet: Option<Sheet>,
    plan: bidcad_scene::PlanSymbols<'a>,
    store: &'a bidcad_doc::EntityStore,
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
        let far = crate::far_options(&opts);
        SpaceBuild { d, opts, far, styler, paper, sheet, plan: bidcad_scene::PlanSymbols::new(d), store: d.space(space).unwrap_or(&d.model) }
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
            plan: &self.plan,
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
            top_entity(&mut b, &Ctx { store: self.store, ..top_ctx(self.d, Mat3::IDENTITY, e.handle, &[], &[]) }, e, self.far.as_ref());
        }
        // A layout is drawn in paper units, so its pens become geometry now.
        if let Some(sheet) = self.sheet {
            pen::apply(&mut b.list, sheet.unit_mm);
        }
        b.list
    }
}

/// Model space seen through a layout viewport, built one model-space chunk at a time: the parts
/// laid end to end are what [`viewport_content`](crate::viewport_content) returns for the same
/// area (see the tests), so the canvas keeps the working viewport's contents per chunk too.
pub struct ViewportBuild<'a> {
    d: &'a Drawing,
    vp: &'a bidcad_doc::Viewport,
    opts: Options,
    styler: Option<plotstyle::Styler>,
    frame: crate::VpFrame,
    area: Bounds2,
    unit_mm: f64,
    plan: bidcad_scene::PlanSymbols<'a>,
}

impl<'a> ViewportBuild<'a> {
    /// Prepare the contents of viewport `handle` of `space` over paper area `area`; `None` when
    /// the viewport shows nothing there (its list is empty).
    pub fn new(d: &'a Drawing, space: &Space, handle: Handle, area: Bounds2, opts: &Options) -> Option<ViewportBuild<'a>> {
        ViewportBuild::of_entity(d, space, d.space(space)?.get(handle)?, area, opts)
    }

    /// [`ViewportBuild::new`] for viewport object `e` as given (the canvas keeps the object a
    /// build was made for, whose view may differ from the drawing's by now).
    pub fn of_entity(d: &'a Drawing, space: &Space, e: &'a Entity, area: Bounds2, opts: &Options) -> Option<ViewportBuild<'a>> {
        let handle = e.handle;
        let EntityKind::Viewport(vp) = &e.kind else { return None };
        if !crate::viewport_shown(d, e, vp) || area.is_empty() || !(area.min.is_finite() && area.max.is_finite()) {
            return None;
        }
        let frame = crate::VpFrame::new(d, vp, area)?;
        let opts = with_point_view(d, space, opts);
        let styler = style_table(d, space, &opts, false).map(|t| plotstyle::Styler::new(d, t));
        let plan = bidcad_scene::PlanSymbols::new(d);
        Some(ViewportBuild { d, vp, opts, styler, frame, area, unit_mm: crate::paper::unit_mm_of(d, handle), plan })
    }

    /// The contents drawn by `ents`, a run of model space in drawing order; `expanded`: block
    /// contents the parts before it expanded.
    pub fn part<'e>(&self, ents: impl IntoIterator<Item = &'e Arc<Entity>>, expanded: usize) -> DisplayList {
        let budget = AtomicUsize::new(expanded);
        let mut sub = Builder {
            list: DisplayList::default(),
            opts: &self.opts,
            plan: &self.plan,
            plotting: false,
            styles: self.styler.as_ref(),
            named: None,
            shared_budget: Some(&budget),
            transparency: 0,
        };
        let c = self.frame.ctx(self.d, self.vp);
        for me in ents {
            if self.frame.seen(self.d, me) {
                entity(&mut sub, &c, me);
            }
        }
        let mut out = DisplayList::default();
        crate::finish_contents(&mut out, sub.list, &crate::Clip::Rect(self.area), self.unit_mm);
        out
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
/// drawing changed at all. 3D walls, pipes and ducts are drawn joined to their neighbours: when
/// some of them changed, a part with others may be stale ([`context_change`] tells which).
///
/// The comparison destructures [`Drawing`] without a rest pattern: a new field fails to compile
/// here until someone decides whether it affects drawing.
pub fn same_context(a: &Drawing, b: &Drawing, space: &Space) -> bool {
    std::ptr::eq(a, b) || (same_context_but_layers(a, b, space) && a.layers == b.layers)
}

/// What [`same_context`] compares, except the layer table.
fn same_context_but_layers(a: &Drawing, b: &Drawing, space: &Space) -> bool {
    let Drawing {
        header,
        foreign: _,
        // Compared by the callers (whole, or layer by layer).
        layers: _,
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
        // Materials and sun only matter in the 3D view and renders, storeys in the plan too.
        materials3d: _,
        pictures3d: _,
        scene3d,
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
        && *linetypes == b.linetypes
        && *text_styles == b.text_styles
        && *dim_styles == b.dim_styles
        && *mleader_styles == b.mleader_styles
        && *table_styles == b.table_styles
        && *mline_styles == b.mline_styles
        && *plot_style_tables == b.plot_style_tables
        && *scales == b.scales
        && scene3d.levels == b.scene3d.levels
        && *hidden_objects == b.hidden_objects
}

/// Whether a part built with `expanded_at` block expansions spent before it, which used
/// `expanded` itself, is also exact when `start` expansions come before it: it is when the
/// shared budget ([`crate::MAX_BLOCK_EXPANSION`]) ran out in neither build (or `start` is the
/// same), since a part that never hit the budget draws the same whatever came before.
pub fn reusable_at(expanded_at: usize, expanded: usize, start: usize) -> bool {
    let fits = |s: usize| s.checked_add(expanded).is_some_and(|n| n <= crate::MAX_BLOCK_EXPANSION);
    expanded_at == start || (fits(expanded_at) && fits(start))
}

/// What changed between two drawings for the parts of an on-screen build of a space
/// ([`context_change`]).
#[derive(Debug)]
pub enum ContextChange {
    /// Nothing an entity's tessellation reads besides the entity itself.
    Same,
    /// Only how some layers draw, or 3D objects that join their neighbours: a part is stale when
    /// its entities draw on one of the layers, directly or through a block, or join others
    /// ([`LayerChange::touches`]).
    Layers(LayerChange),
    /// Something every part may read (a style, a block, a header variable, the fonts...).
    Other,
}

/// [`same_context`], told apart: when the only difference is how some layers draw, which ones.
/// For on-screen builds (layer plot flags are not compared).
pub fn context_change(a: &Drawing, b: &Drawing, space: &Space) -> ContextChange {
    if std::ptr::eq(a, b) {
        return ContextChange::Same;
    }
    if !same_context_but_layers(a, b, space) {
        return ContextChange::Other;
    }
    let changed = if a.layers == b.layers { HashSet::new() } else { changed_layers(&a.layers, &b.layers) };
    // Joined objects run into each other: those next to an edited or hidden one change with it.
    let joins = !changed.is_empty() || a.space(space).zip(b.space(space)).is_some_and(|(x, y)| bidcad_scene::joins_changed(x, y));
    if joins { ContextChange::Layers(LayerChange { joins, ..LayerChange::new(b, changed) }) } else { ContextChange::Same }
}

/// The key of a layer or block name: names are compared ignoring ASCII case (FNV-1a over the
/// lowercased bytes). Two names sharing a key only make a change look wider than it is.
fn name_key(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b.to_ascii_lowercase())).wrapping_mul(0x0100_0000_01b3))
}

/// Whether two layer records draw the same on screen. Destructured without a rest pattern: a new
/// layer field fails to compile here until someone decides whether it affects drawing.
fn layer_draws_same(a: &bidcad_doc::Layer, b: &bidcad_doc::Layer) -> bool {
    let bidcad_doc::Layer {
        // Looked up ignoring case: a record found under the same name.
        name: _,
        color,
        linetype,
        lineweight,
        on,
        frozen,
        // Locking, plotting and new-viewport freezing do not change how a layer draws on screen.
        locked: _,
        plot: _,
        transparency,
        description: _,
        plot_style,
        vp_freeze_new: _,
    } = a;
    *color == b.color
        && *linetype == b.linetype
        && *lineweight == b.lineweight
        && *on == b.on
        && *frozen == b.frozen
        && *transparency == b.transparency
        && *plot_style == b.plot_style
}

/// The keys of the layer names whose record (as [`Drawing::layer`] finds it: the first one
/// with that name in any case) draws differently in `a` and `b`, or exists in only one.
fn changed_layers(a: &[bidcad_doc::Layer], b: &[bidcad_doc::Layer]) -> HashSet<u64> {
    fn first(ls: &[bidcad_doc::Layer]) -> HashMap<String, &bidcad_doc::Layer> {
        let mut m: HashMap<String, &bidcad_doc::Layer> = HashMap::with_capacity(ls.len());
        for l in ls {
            m.entry(l.name.to_ascii_lowercase()).or_insert(l);
        }
        m
    }
    let (ma, mb) = (first(a), first(b));
    let mut out = HashSet::new();
    for (name, la) in &ma {
        if mb.get(name).is_none_or(|lb| !layer_draws_same(la, lb)) {
            out.insert(name_key(name));
        }
    }
    for name in mb.keys() {
        if !ma.contains_key(name) {
            out.insert(name_key(name));
        }
    }
    out
}

/// The layers and blocks a run of top-level entities reads when drawn ([`layer_deps`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerDeps {
    layers: Vec<u64>,
    blocks: Vec<u64>,
    /// A layout viewport: it draws model space, so every layer.
    all: bool,
    /// A 3D wall, pipe or duct, whose symbol depends on those it meets.
    joins: bool,
}

/// The layers and blocks `ents` read: their own layers, their attributes' layers and the
/// blocks they reference (block references, dimension blocks, multileader block content).
pub fn layer_deps<'e>(ents: impl IntoIterator<Item = &'e Arc<Entity>>) -> LayerDeps {
    let mut deps = LayerDeps::default();
    let mut last: Option<&str> = None;
    for e in ents {
        // Neighbouring objects mostly share a layer: hash each run once.
        if last.is_none_or(|l| l != e.common.layer) {
            deps.layers.push(name_key(&e.common.layer));
            last = Some(&e.common.layer);
        }
        if matches!(e.kind, EntityKind::Viewport(_)) {
            deps.all = true;
        }
        deps.joins |= matches!(&e.kind, EntityKind::Model3d(m) if bidcad_scene::joins(m));
        refs(e, &mut |l| deps.layers.push(name_key(l)), &mut |b| deps.blocks.push(name_key(b)));
    }
    for v in [&mut deps.layers, &mut deps.blocks] {
        v.sort_unstable();
        v.dedup();
    }
    deps
}

/// The layers (besides its own) and the blocks `e` reads when drawn.
fn refs(e: &Entity, layer: &mut impl FnMut(&str), block: &mut impl FnMut(&str)) {
    fn insert(ins: &bidcad_doc::Insert, layer: &mut impl FnMut(&str), block: &mut impl FnMut(&str)) {
        block(&ins.block);
        for a in &ins.attribs {
            if let Some(l) = &a.props.layer {
                layer(l);
            }
        }
    }
    match &e.kind {
        EntityKind::Insert(ins) => insert(ins, layer, block),
        EntityKind::MLeader(m) => {
            if let Some(ins) = &m.block {
                insert(ins, layer, block);
            }
        }
        EntityKind::Dimension(dm) => {
            if let Some(b) = &dm.block {
                block(b);
            }
        }
        _ => {}
    }
}

/// Layers that draw differently, and the blocks whose contents (directly or through nested
/// blocks) draw on one of them.
#[derive(Debug, Default)]
pub struct LayerChange {
    layers: HashSet<u64>,
    blocks: HashSet<u64>,
    /// Whether 3D objects that join their neighbours may look different.
    joins: bool,
}

impl LayerChange {
    fn new(d: &Drawing, layers: HashSet<u64>) -> LayerChange {
        if layers.is_empty() {
            return LayerChange::default();
        }
        let mut hit: HashSet<u64> = HashSet::new();
        let mut uses: Vec<(u64, Vec<u64>)> = Vec::with_capacity(d.blocks.len());
        for (name, blk) in &d.blocks {
            let key = name_key(name);
            let (mut direct, mut nested) = (false, Vec::new());
            for e in blk.entities.iter() {
                direct |= layers.contains(&name_key(&e.common.layer));
                refs(e, &mut |l| direct |= layers.contains(&name_key(l)), &mut |b| nested.push(name_key(b)));
            }
            if direct {
                hit.insert(key);
            }
            if !nested.is_empty() {
                uses.push((key, nested));
            }
        }
        // A block using a hit block is hit; each round adds at least one block or ends.
        loop {
            let before = hit.len();
            for (key, nested) in &uses {
                if !hit.contains(key) && nested.iter().any(|b| hit.contains(b)) {
                    hit.insert(*key);
                }
            }
            if hit.len() == before {
                break;
            }
        }
        LayerChange { layers, blocks: hit, joins: false }
    }

    /// Whether objects with dependencies `deps` draw differently now.
    pub fn touches(&self, deps: &LayerDeps) -> bool {
        deps.all
            || (self.joins && deps.joins)
            || deps.layers.iter().any(|l| self.layers.contains(l))
            || deps.blocks.iter().any(|b| self.blocks.contains(b))
    }

    /// Whether layer `name` draws differently now.
    pub fn touches_layer(&self, name: &str) -> bool {
        self.layers.contains(&name_key(name))
    }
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
