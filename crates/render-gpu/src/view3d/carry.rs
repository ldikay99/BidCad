//! Things that somebody has in the hand: they are drawn elsewhere until they are let go, and
//! nothing is made anew for it.

use std::collections::HashSet;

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
    rest: Vec<(usize, Placement)>,
}

impl View3d {
    /// Show objects moved by a transform (metres) from where they are in the scene, until the next scene
    /// or [`Self::put_back`]. Shadows follow when `shadows` says so: they are drawn anew for each move.
    pub fn carry(&mut self, handles: &[Handle], by: &Mat4, shadows: bool) {
        if self.carried.of != handles {
            self.put_back();
            let set: HashSet<Handle> = handles.iter().copied().collect();
            let rest = self.nodes.iter().enumerate().filter(|(_, n)| set.contains(&n.handle)).map(|(i, n)| (i, n.place)).collect();
            self.carried = Carried { of: handles.to_vec(), rest };
        }
        let rest = std::mem::take(&mut self.carried.rest);
        for (i, own) in &rest {
            if let Some(place) = Placement::new(&by.mul(&own.m)) {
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
        for (i, own) in &c.rest {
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
