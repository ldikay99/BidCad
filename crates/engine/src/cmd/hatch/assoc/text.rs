//! Text islands (QA1-030): a hatch leaves a gap around the text inside its area, so labels stay
//! readable, as drafters expect from island detection. Each TEXT, MTEXT, attribute definition and
//! visible attribute of a block reference gets a box: the measured extent of its glyphs in the
//! text's own direction, widened by [`MARGIN`] of the text height on every side. A box becomes an
//! island loop of the hatch when it lies wholly inside a hatched part of it (not across a boundary
//! or another island, and not inside an unhatched island); boxes that overlap merge into one loop.
//!
//! The switch is the hatch's island detection style (HPISLANDDETECTION, the Hatch dialog's
//! Island detection): Normal and Outer leave room for text, Ignore hatches through it.
//!
//! When the hatch is associative, a text island lists its text objects as the loop's sources, so
//! the island follows when the text moves or is edited, and goes when the text is erased (the
//! hatch then fills the area). An island whose text no longer fits inside the hatch goes too.
//!
//! Deviation, documented: islands are made when a hatch is added (HATCH, GRADIENT, and copies,
//! which already carry theirs) and when HATCHEDIT adds areas or turns island detection back on;
//! text added later inside an existing hatch is not an island until then. Text inside block
//! references other than their attributes is not considered.

use std::collections::HashSet;
use std::sync::Arc;

use bidcad_doc::{Drawing, Entity, EntityKind, EntityStore, Handle, Hatch, HatchLoop};
use bidcad_geom::{Bounds2, PolyVertex, Vec2, convex_polygons_overlap, point_in_polygon, region, segments_touch};

/// The gap left around a text, as a fraction of its height on every side.
pub(crate) const MARGIN: f64 = 0.2;
/// Upper bound on the text objects considered for one hatch (a hatch over a whole sheet of
/// notes): the ones beyond it are hatched over.
const MAX_TEXTS: usize = 2000;
/// Upper bound on the edge tests (box edges × boundary edges) for one hatch; past it no more
/// islands are added.
const MAX_WORK: usize = 20_000_000;
/// Upper bound on the new hatches given islands after one command (a bulk paste).
const MAX_NEW_HATCHES: usize = 1000;

/// Whether `e` can make a text island.
pub(super) fn is_text_like(e: &Entity) -> bool {
    matches!(e.kind, EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::AttDef(_) | EntityKind::Insert(_))
}

/// The oriented box around `pts` in a frame turned by `rotation`, widened by `margin`; `None`
/// when there are no finite points.
fn oriented_box(pts: impl Iterator<Item = Vec2>, rotation: f64, margin: f64) -> Option<[Vec2; 4]> {
    let rot = if rotation.is_finite() { rotation } else { 0.0 };
    let local = Bounds2::from_points(pts.map(|p| p.rotate(-rot)));
    if local.is_empty() || !local.is_finite() {
        return None;
    }
    let m = if margin.is_finite() && margin > 0.0 { margin } else { 0.0 };
    let b = local.expand(m);
    let quad = b.corners().map(|c| c.rotate(rot));
    quad.iter().all(|c| c.is_finite()).then_some(quad)
}

/// The text height used for the margin: positive and finite, else 1.
fn height(h: f64) -> f64 {
    if h.is_finite() && h > 0.0 { h } else { 1.0 }
}

fn text_quad(d: &Drawing, t: &bidcad_doc::Text, value: &str) -> Option<[Vec2; 4]> {
    if value.replace("\\~", " ").chars().all(char::is_whitespace) {
        return None;
    }
    let (shaped, _) = bidcad_render::place_text_entity(d, t, value);
    // The direction the line runs in: aligned and fit text run from point to point.
    let rotation = match (t.halign, t.align_pt) {
        (bidcad_doc::HAlign::Aligned | bidcad_doc::HAlign::Fit, Some(p)) if p.xy().dist(t.insert.xy()) > 1e-12 => t.insert.xy().angle_to(p.xy()),
        _ => t.rotation,
    };
    let pts = shaped.strokes.iter().flatten().chain(shaped.glyphs.iter().flatten().flatten()).copied();
    oriented_box(pts, rotation, MARGIN * height(t.height))
}

fn mtext_quad(d: &Drawing, t: &bidcad_doc::MText) -> Option<[Vec2; 4]> {
    if t.contents.replace("\\P", " ").replace("\\~", " ").chars().all(char::is_whitespace) {
        return None;
    }
    let l = bidcad_render::layout_mtext_entity(d, t);
    oriented_box(l.strokes.iter().flatten().copied(), t.rotation, MARGIN * height(t.height))
}

/// The boxes of an object's visible text (none when it shows no glyph).
fn quads(d: &Drawing, e: &Entity) -> Vec<[Vec2; 4]> {
    match &e.kind {
        EntityKind::Text(t) => text_quad(d, t, &t.value).into_iter().collect(),
        EntityKind::AttDef(a) => text_quad(d, &a.text, &a.tag).into_iter().collect(),
        EntityKind::MText(t) => mtext_quad(d, t).into_iter().collect(),
        EntityKind::Insert(ins) => ins
            .attribs
            .iter()
            .filter(|a| !a.invisible)
            .filter_map(|a| match a.multiline_text() {
                Some(m) => mtext_quad(d, &m),
                None => text_quad(d, &a.text, &a.text.value),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The boundary loops of a hatch that take part in its fill, tessellated as drawn, with their
/// bounds.
struct Faces {
    loops: Vec<Vec<Vec2>>,
    bounds: Vec<Bounds2>,
    all: Bounds2,
}

impl Faces {
    fn of(loops: &[HatchLoop], style: u8) -> Option<Faces> {
        let all = Bounds2::from_points(loops.iter().flat_map(|l| l.vertices.iter().map(|v| v.p)));
        if all.is_empty() || !all.is_finite() {
            return None;
        }
        let tol = ((all.width() + all.height()) / 20000.0).max(1e-9);
        let probe = Hatch {
            pattern: String::new(),
            solid: true,
            loops: loops.to_vec(),
            scale: 1.0,
            angle: 0.0,
            associative: false,
            style,
            elevation: 0.0,
            gradient: None,
            origin: Vec2::ZERO,
            background: None,
            pattern_lines: Vec::new(),
        };
        let loops = bidcad_render::hatch_fill_loops(&probe, tol);
        let bounds = loops.iter().map(|l| Bounds2::from_points(l.iter().copied())).collect();
        Some(Faces { loops, bounds, all })
    }

    /// Whether the box lies wholly inside one hatched part: no boundary edge touches it, no
    /// boundary lies inside it, and its centre is inside an odd number of loops (odd parity, as
    /// drawn). `work` counts the edge tests.
    fn holds(&self, quad: &[Vec2; 4], work: &mut usize) -> bool {
        let qb = Bounds2::from_points(quad.iter().copied());
        if !self.all.contains_box(&qb) {
            return false;
        }
        let edges = [(quad[0], quad[1]), (quad[1], quad[2]), (quad[2], quad[3]), (quad[3], quad[0])];
        for (l, lb) in self.loops.iter().zip(&self.bounds) {
            if !lb.intersects(&qb) {
                continue;
            }
            let n = l.len();
            *work = work.saturating_add(n.saturating_mul(4));
            if *work > MAX_WORK {
                return false;
            }
            for i in 0..n {
                let (Some(&p), Some(&q)) = (l.get(i), l.get((i + 1) % n)) else { continue };
                if !Bounds2::new(p, q).intersects(&qb) {
                    continue;
                }
                if edges.iter().any(|(a, b)| segments_touch(*a, *b, p, q)) || point_in_polygon(quad, p) {
                    return false;
                }
            }
        }
        let centre = (quad[0] + quad[2]) * 0.5;
        let inside = self.loops.iter().zip(&self.bounds).filter(|(l, lb)| lb.contains(centre) && point_in_polygon(l, centre)).count();
        inside % 2 == 1
    }
}

/// Island loops for the text objects `texts` inside a hatch with `loops` and island `style`:
/// the boxes that lie wholly in a hatched part, overlapping ones merged. Sources (the text
/// objects) are kept when `associative`.
fn islands<'a>(d: &Drawing, loops: &[HatchLoop], style: u8, associative: bool, texts: impl Iterator<Item = &'a Entity>) -> Vec<HatchLoop> {
    if style == 2 {
        return Vec::new();
    }
    let Some(faces) = Faces::of(loops, style) else { return Vec::new() };
    let mut work = 0usize;
    // Every box of an object must fit, or the object gets none (a block's attributes go together).
    let mut boxes: Vec<(Handle, [Vec2; 4])> = Vec::new();
    for e in texts.take(MAX_TEXTS) {
        let qs = quads(d, e);
        if !qs.is_empty() && qs.iter().all(|q| faces.holds(q, &mut work)) {
            boxes.extend(qs.into_iter().map(|q| (e.handle, q)));
        }
    }
    merge(boxes, associative)
}

/// Boxes that overlap become one loop (their outline): under odd parity two overlapping boxes
/// would hatch their overlap again.
fn merge(boxes: Vec<(Handle, [Vec2; 4])>, associative: bool) -> Vec<HatchLoop> {
    let n = boxes.len();
    // Union-find with parents always below their children, so every walk ends.
    let mut group: Vec<usize> = (0..n).collect();
    fn root(g: &mut [usize], mut i: usize) -> usize {
        loop {
            let Some(&p) = g.get(i) else { return i };
            if p >= i {
                return i;
            }
            let gp = g.get(p).copied().unwrap_or(p).min(p);
            if let Some(slot) = g.get_mut(i) {
                *slot = gp;
            }
            i = gp;
        }
    }
    let bounds: Vec<Bounds2> = boxes.iter().map(|(_, q)| Bounds2::from_points(q.iter().copied())).collect();
    for i in 0..n {
        for j in i + 1..n {
            let (Some(bi), Some(bj), Some((_, qi)), Some((_, qj))) = (bounds.get(i), bounds.get(j), boxes.get(i), boxes.get(j)) else { continue };
            if bi.intersects(bj) && convex_polygons_overlap(qi, qj) {
                let (ri, rj) = (root(&mut group, i), root(&mut group, j));
                if let Some(slot) = group.get_mut(ri.max(rj)) {
                    *slot = ri.min(rj);
                }
            }
        }
    }
    let mut clusters: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..n {
        let r = root(&mut group, i);
        match clusters.iter_mut().find(|(k, _)| *k == r) {
            Some((_, members)) => members.push(i),
            None => clusters.push((r, vec![i])),
        }
    }
    let mut out = Vec::new();
    for (_, members) in clusters {
        let quads: Vec<[Vec2; 4]> = members.iter().filter_map(|&i| boxes.get(i).map(|(_, q)| *q)).collect();
        let outline = match quads.as_slice() {
            [q] => Some(q.to_vec()),
            qs => {
                let polys: Vec<Vec<Vec2>> = qs.iter().map(|q| vec![q[0], q[1], q[2], q[3], q[0]]).collect();
                let size = qs.iter().fold(Bounds2::EMPTY, |b, q| b.union(&Bounds2::from_points(q.iter().copied())));
                region::outline(&polys, ((size.width() + size.height()) * 1e-9).max(1e-12), 0.0)
            }
        };
        // Overlapping boxes whose outline cannot be traced get no island rather than a wrong one.
        let Some(outline) = outline.filter(|o| o.len() >= 3) else { continue };
        let mut sources: Vec<Handle> = if associative { members.iter().filter_map(|&i| boxes.get(i).map(|(h, _)| *h)).collect() } else { Vec::new() };
        sources.sort_unstable();
        sources.dedup();
        out.push(HatchLoop { vertices: outline.into_iter().map(PolyVertex::new).collect(), outer: false, sources });
    }
    out
}

/// A rough area a text-like object's text may cover, cheap to compute: the bounds of a text, and
/// for a block reference the neighbourhood of its visible attributes (its block is not
/// expanded). Only for picking candidates; the islands use the measured boxes.
fn rough_bounds(d: &Drawing, e: &Entity) -> Bounds2 {
    match &e.kind {
        EntityKind::Insert(ins) => ins.attribs.iter().filter(|a| !a.invisible).fold(Bounds2::EMPTY, |b, a| {
            let reach = height(a.text.height) * (a.text.value.chars().count().min(10_000) as f64 + 2.0) * a.text.width_factor.abs().max(1.0);
            let at = Bounds2::from_points([a.text.insert.xy()].into_iter().chain(a.text.align_pt.map(|p| p.xy())));
            let at = match a.multiline_text() {
                Some(m) => at.union(&Bounds2::from_points([m.insert.xy()])).expand(m.width.abs().min(bidcad_geom::MAX_COORD)),
                None => at,
            };
            b.union(&at.expand(reach))
        }),
        _ => bidcad_doc::entity_bounds(d, e, 0),
    }
}

/// The visible text-like objects of `store`, with their rough bounds.
fn candidates<'a>(d: &'a Drawing, store: &'a EntityStore) -> Vec<(&'a Entity, Bounds2)> {
    store
        .iter()
        .map(|e| e.as_ref())
        .filter(|e| is_text_like(e) && d.is_visible(e))
        .map(|e| (e, rough_bounds(d, e)))
        .filter(|(_, b)| !b.is_empty())
        .collect()
}

fn loop_bounds(loops: &[HatchLoop]) -> Bounds2 {
    Bounds2::from_points(loops.iter().flat_map(|l| l.vertices.iter().map(|v| v.p)))
}

/// Add to `h` the islands of the `texts` (of its space) inside it, around its current loops.
fn add_islands_from(d: &Drawing, texts: &[(&Entity, Bounds2)], h: &mut Hatch) {
    let area = loop_bounds(&h.loops);
    if area.is_empty() || h.style == 2 {
        return;
    }
    let near = texts.iter().filter(|(_, b)| b.intersects(&area)).map(|(e, _)| *e);
    let new = islands(d, &h.loops, h.style, h.associative, near);
    h.loops.extend(new);
}

/// Add the text islands of the text in `store` (the hatch's space) to `h`, around its current
/// loops. Used when HATCHEDIT adds areas or turns island detection on.
pub(in crate::cmd::hatch) fn add_islands(d: &Drawing, store: &EntityStore, h: &mut Hatch) {
    if h.style == 2 {
        return;
    }
    add_islands_from(d, &candidates(d, store), h);
}

/// Whether `l` is a text island: an island loop made from text objects only that has the shape
/// of their boxes. (A loop traced from a block reference's geometry also lists the reference,
/// but not with that shape.) `d` is the drawing the loop belongs to: the one before a command,
/// so erased text still identifies its island.
pub(super) fn is_text_loop(l: &HatchLoop, d: &Drawing) -> bool {
    !l.outer
        && !l.sources.is_empty()
        && l.sources.len() <= MAX_TEXTS
        && l.sources.iter().all(|h| d.entity(*h).is_some_and(|e| is_text_like(e)))
        && outlines_of_sources(d, &l.sources).iter().any(|o| super::same_shape(o, &l.vertices))
}

/// The text islands of an associative hatch traced again around its other loops `others`, for
/// the text objects `sources` still in `after`.
pub(super) fn refill(after: &Drawing, others: &[HatchLoop], style: u8, sources: &[Handle]) -> Vec<HatchLoop> {
    let mut seen = HashSet::new();
    let texts = sources
        .iter()
        .filter(|h| seen.insert(**h))
        .filter_map(|h| after.entity(*h))
        .map(|e| e.as_ref())
        .filter(|e| is_text_like(e) && after.is_visible(e));
    islands(after, others, style, true, texts)
}

/// The outlines the text `sources` make on their own (their boxes, overlapping ones merged; a
/// block reference's attributes may make several), for comparing with a loop as it is.
pub(super) fn outlines_of_sources(d: &Drawing, sources: &[Handle]) -> Vec<Vec<PolyVertex>> {
    let mut seen = HashSet::new();
    let boxes: Vec<(Handle, [Vec2; 4])> = sources
        .iter()
        .filter(|h| seen.insert(**h))
        .filter_map(|h| d.entity(*h))
        .flat_map(|e| quads(d, e).into_iter().map(|q| (e.handle, q)))
        .collect();
    merge(boxes, false).into_iter().map(|l| l.vertices).collect()
}

/// After a command: give every hatch it added (in model space or a layout) the islands of the
/// text inside it. Only the store chunks the command changed are looked at.
pub(super) fn for_new_hatches(after: &mut Arc<Drawing>, before: &Drawing) {
    let mut changes: Vec<(Handle, Hatch)> = Vec::new();
    {
        let d: &Drawing = after;
        let layouts = d.layouts.iter().map(|l| (&l.entities, before.layout(&l.name).map(|b| &b.entities)));
        for (store, old) in std::iter::once((&d.model, Some(&before.model))).chain(layouts) {
            if old.is_some_and(|o| o.same_as(store)) {
                continue;
            }
            let shared: HashSet<usize> = old.map(|o| o.chunk_slices().map(|(key, _)| key).collect()).unwrap_or_default();
            let new_hatches = store
                .chunk_slices()
                .filter(|(key, _)| !shared.contains(key))
                .flat_map(|(_, items)| items.iter())
                .filter(|e| before.entity(e.handle).is_none())
                .filter_map(|e| match &e.kind {
                    EntityKind::Hatch(h) if h.style != 2 => Some((e.handle, h)),
                    _ => None,
                });
            // The space's text, gathered once and only when the command added a hatch.
            let mut texts: Option<Vec<(&Entity, Bounds2)>> = None;
            for (handle, h) in new_hatches.take(MAX_NEW_HATCHES) {
                let texts = texts.get_or_insert_with(|| candidates(d, store));
                if texts.is_empty() {
                    break;
                }
                let mut nh = h.clone();
                add_islands_from(d, texts, &mut nh);
                if nh.loops.len() != h.loops.len() {
                    changes.push((handle, nh));
                }
            }
        }
    }
    if changes.is_empty() {
        return;
    }
    let d = Arc::make_mut(after);
    for (h, nh) in changes {
        let _ = d.modify_entity(h, |e| e.kind = EntityKind::Hatch(nh));
    }
}
