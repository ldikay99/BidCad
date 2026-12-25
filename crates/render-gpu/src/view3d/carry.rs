//! Things that somebody has in the hand: they are drawn elsewhere until they are let go, and
//! nothing is made anew for it.

use std::collections::HashMap;

use bidcad_engine::doc::Handle;
use bidcad_engine::geom::Mat4;
use bidcad_scene::tour::Stand;

use super::View3d;
use super::pick::Placement;
use crate::handle::Figure;

/// The nodes in the hand, by their numbers in the view, with their own places.
#[derive(Default)]
pub(super) struct Carried {
    of: Vec<Handle>,
    /// The node, its own place, and which of the things it belongs to.
    rest: Vec<(usize, Placement, usize)>,
}

impl View3d {
    /// Show objects moved by transforms (metres) from where they are in the scene, until the next scene
    /// or [`Self::put_back`]. Shadows follow when `shadows` says so: they are drawn anew for each move.
    pub fn carry(&mut self, things: &[(Handle, Mat4)], shadows: bool) {
        if !self.carried.of.iter().eq(things.iter().map(|t| &t.0)) {
            self.put_back();
            let set: HashMap<Handle, usize> = things.iter().enumerate().map(|(i, t)| (t.0, i)).collect();
            let rest = self.nodes.iter().enumerate().filter_map(|(i, n)| Some((i, n.place, *set.get(&n.handle)?))).collect();
            self.carried = Carried { of: things.iter().map(|t| t.0).collect(), rest };
        }
        let rest = std::mem::take(&mut self.carried.rest);
        for (i, own, of) in &rest {
            if let Some(place) = things.get(*of).and_then(|t| Placement::new(&t.1.mul(&own.m))) {
                self.put(*i, place, Stand::There);
            }
        }
        self.carried.rest = rest;
        self.carried_on(shadows);
    }

    /// What was in the hand is where it was.
    pub fn put_back(&mut self) {
        let c = std::mem::take(&mut self.carried);
        if c.rest.is_empty() {
            return;
        }
        for (i, own, _) in &c.rest {
            self.put(*i, *own, self.built.stand(*i));
        }
        self.carried_on(true);
    }

    fn carried_on(&mut self, shadows: bool) {
        self.nodes_gen += 1;
        self.casters_gen += u64::from(shadows);
        self.model_gen = self.model_gen.wrapping_add(1);
        self.dirty = true;
    }

    /// Something is in the hand.
    pub fn carries(&self) -> bool {
        !self.carried.of.is_empty()
    }

    /// Many triangles in all: what is made anew for each move takes too long.
    pub fn is_large(&self) -> bool {
        self.large
    }

    /// The handle on what is selected, over everything else.
    pub fn set_handle(&mut self, figure: Figure) {
        self.dirty |= self.handle != figure;
        self.handle = figure;
    }

    pub fn handle(&self) -> &Figure {
        &self.handle
    }
}
