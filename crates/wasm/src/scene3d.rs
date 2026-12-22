//! Evaluating the scene of a drawing a part at a time: walls and floors are on screen while the
//! furniture is still being made, and plants come last. Every part shows the parts before it too
//! (their meshes are remembered), and what an object looks like never depends on the part it came
//! with, because joints are studied with the whole drawing.

use std::collections::BTreeSet;
use std::sync::Arc;

use bidcad_engine::doc::{Category3d, Drawing, EntityKind, Handle};
use bidcad_protocol::LoadingStage;
use bidcad_render_gpu::Rgba;
use bidcad_scene::BuildOptions;

use crate::view3d::Host3d;

/// Scenes with fewer new objects are made at once.
const FEW: usize = 40;
/// How long a part may keep the worker from answering, ms (a goal: one object may take longer).
const SLICE_MS: f64 = 120.0;
/// How many objects the first part of a kind takes, until it is known how long they take: one tree
/// may take longer than twenty lamps.
const TRY: [usize; 4] = [FEW, 8, 2, FEW];
/// Every part adds at least this share of what is there already, so few parts are made again.
const GROWTH: usize = 16;

/// Objects of a scene still to be evaluated.
pub(crate) struct Pending {
    /// In the scene shown now.
    shown: BTreeSet<Handle>,
    /// To do, the next one last.
    rest: Vec<(u8, Handle)>,
    /// The kind of objects the last part had, and how many of it the next one takes.
    rank: u8,
    next: usize,
}

/// Which part an object comes with: the house, what is in it, plants, flat drawings.
fn rank(d: &Drawing, kind: &EntityKind) -> u8 {
    use Category3d as C;
    let of = |c: Category3d| match c {
        C::Wall | C::Floor | C::Ceiling | C::Roof | C::Door | C::Window | C::Stair | C::Structure | C::Foundation | C::Site => 0,
        C::Vegetation => 2,
        _ => 1,
    };
    match kind {
        EntityKind::Model3d(m) => of(m.category),
        EntityKind::Insert(i) => d
            .block(&i.block)
            .and_then(|b| {
                b.entities.iter().find_map(|e| match &e.kind {
                    EntityKind::Model3d(m) => Some(of(m.category)),
                    _ => None,
                })
            })
            .unwrap_or(3),
        _ => 3,
    }
}

impl Host3d {
    /// Make the scene of a drawing: at once when little is new, else its first part.
    pub(crate) fn build(&mut self, doc: &Drawing, other: bool) {
        let was: BTreeSet<Handle> = if other { BTreeSet::new() } else { self.view.scene().nodes.iter().map(|n| n.handle).collect() };
        let (mut shown, mut rest) = (BTreeSet::new(), Vec::new());
        for e in doc.model.iter() {
            if was.contains(&e.handle) {
                shown.insert(e.handle);
            } else if matches!(e.kind, EntityKind::Model3d(_) | EntityKind::Insert(_)) {
                rest.push((rank(doc, &e.kind), e.handle));
            }
        }
        self.pending = None;
        self.stats.scene_ms = 0.0;
        if rest.len() < FEW {
            self.make(doc, None);
            return;
        }
        // Stable, so objects drawn together arrive together.
        rest.sort_by_key(|r| r.0);
        rest.reverse();
        // The house comes whole: half of it tells nobody anything.
        let next = rest.iter().filter(|r| r.0 == 0).count();
        self.pending = Some(Pending { shown, rest, rank: 0, next });
        if other {
            self.metres = bidcad_scene::metres_per_unit(doc);
        }
    }

    /// Evaluate the next part, after telling the main thread that it starts.
    pub(crate) fn make_part(&mut self) {
        // Something is there and the hand moves it: that comes first.
        let moves = self.input.drag.is_some() || self.keys_held() != 0 || self.held != 0;
        if moves && self.pending.as_ref().is_some_and(|p| !p.shown.is_empty()) {
            return;
        }
        let (Some(doc), Some(mut p)) = (self.shown_doc(), self.pending.take()) else { return };
        let total = p.shown.len() + p.rest.len();
        let rank = p.rest.last().map_or(0, |r| r.0);
        self.loading.say(if rank >= 2 { LoadingStage::Plants } else { LoadingStage::Scene }, p.shown.len(), total);
        if rank != p.rank {
            (p.rank, p.next) = (rank, TRY.get(usize::from(rank)).copied().unwrap_or(FEW));
        } else if rank != 2 {
            p.next = p.next.max(p.shown.len() / GROWTH);
        }
        let n = p.rest.iter().rev().take(p.next.max(1)).take_while(|r| r.0 == rank).count();
        let part = p.rest.split_off(p.rest.len() - n);
        p.shown.extend(part.iter().map(|r| r.1));
        if p.rest.is_empty() {
            self.make(&doc, None);
            return;
        }
        let before = self.stats.scene_ms;
        self.make(&doc, Some(p.shown.clone()));
        let took = self.stats.scene_ms - before;
        let faster = if took > 0.0 { (SLICE_MS / took).clamp(0.25, 2.0) } else { 1.0 };
        p.next = ((n as f64 * faster) as usize).max(1);
        self.pending = Some(p);
    }

    /// Finish the scene now: something needs all of it.
    pub(crate) fn complete(&mut self) {
        if self.pending.take().is_some()
            && let Some(doc) = self.shown_doc()
        {
            self.make(&doc, None);
        }
    }

    fn make(&mut self, doc: &Drawing, only: Option<BTreeSet<Handle>>) {
        let t0 = crate::render::now();
        let options = BuildOptions { only, ..BuildOptions::default() };
        let scene = bidcad_scene::build_with(doc, &options, Some(&mut self.cache));
        self.metres = bidcad_scene::metres_per_unit(doc);
        let colors: Vec<(String, Rgba)> = doc
            .layers
            .iter()
            .map(|l| {
                let c = l.color.resolve(l.color, bidcad_engine::doc::color::Color::Index(7));
                (l.name.clone(), Rgba::rgb(c.0, c.1, c.2))
            })
            .collect();
        self.view.set_scene(Arc::new(scene));
        self.view.set_layer_colors(&colors);
        self.builds = self.builds.saturating_add(1);
        self.textures = true;
        self.unbaked = self.view.missing_textures().len();
        self.stats.scene_ms += (crate::render::now() - t0).max(0.0);
    }
}
