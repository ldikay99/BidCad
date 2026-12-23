//! Which object shows where two have faces in one plane: always the same one ([`coplanar`]), pushed a
//! little towards the eye. The search goes on over some frames when the scene is large; until it is done
//! the objects keep the order they had.

use std::collections::HashMap;

use bidcad_engine::doc::Handle;
use bidcad_scene::coplanar::{self, Known, Search};

use super::{NodeRec, View3d};

/// Faces up to this far apart are kept in order as well: from far away depth cannot tell them apart, metres.
const CLOSE: f64 = 0.012;
/// Time for the search in one frame, ms.
const SEARCH_MS: f64 = 10.0;
/// Where the order is in the flags of a node.
const SHIFT: u32 = 8;

/// How far a step of the order pushes: as a share of the distance, and of the range of the depth buffer.
/// WebGL2 has only steps of 2^-24 of that range.
pub(super) fn push(webgl: bool) -> [f32; 2] {
    if webgl { [1.5e-5, 1.8e-7] } else { [1.5e-5, 0.0] }
}

#[derive(Default)]
pub(super) struct Order {
    search: Option<Search>,
    known: Known,
    /// What the last one found, by node of the scene, and by object for a scene that was changed.
    ranks: Vec<u8>,
    of: HashMap<Handle, u8>,
}

impl View3d {
    /// Look for faces in one plane, in the scene as it is now. `same`: nothing in it has another shape or place.
    pub(super) fn begin_order(&mut self, same: bool) {
        let o = &mut self.order;
        let old = |n: &NodeRec| if same { o.ranks.get(n.source as usize) } else { o.of.get(&n.handle) }.copied().unwrap_or(0);
        self.nodes.iter_mut().for_each(|n| n.rank = old(n));
        if !same || o.search.is_some() {
            let known = o.search.take().map_or_else(|| std::mem::take(&mut o.known), |s| s.done().1);
            o.search = Some(Search::new(CLOSE, false, known));
        }
    }

    /// Go on with it. True while there is more to do.
    pub(super) fn find_order(&mut self) -> bool {
        let Some(mut search) = self.order.search.take() else { return false };
        let (clock, start) = (self.clock, (self.clock)());
        let mut n = 0u32;
        let more = || {
            n = n.wrapping_add(1);
            !n.is_multiple_of(32) || clock() - start < SEARCH_MS
        };
        if !search.step(&self.scene, more) {
            self.order.search = Some(search);
            return true;
        }
        let (mut pairs, known) = search.done();
        self.order.known = known;
        // Of two sheets apart, what is in front for one side is behind for the other: there distance decides. And
        // nobody can tell which one of two that look the same shows, as long as layers give no colours.
        let layer = |i: u32| self.scene.nodes.get(i as usize).map(|n| &n.layer);
        pairs.retain(|p| (!p.open || p.gap <= coplanar::SAME) && (!p.alike || layer(p.under) != layer(p.over)));
        self.order.ranks = coplanar::ranks(self.scene.nodes.len(), &pairs);
        let mut changed = false;
        self.order.of.clear();
        for n in &mut self.nodes {
            let rank = self.order.ranks.get(n.source as usize).copied().unwrap_or(0);
            changed |= n.rank != rank;
            n.rank = rank;
            if rank > 0 {
                self.order.of.insert(n.handle, rank);
            }
        }
        self.nodes_gen += u64::from(changed);
        false
    }
}

impl NodeRec {
    /// The flags with the order, as the shader gets them.
    pub(super) fn word(&self) -> u32 {
        self.flags | u32::from(self.rank) << SHIFT
    }
}
