//! Doors and drawers that open during a tour: each of their parts is an object of its own in the
//! scene, and is moved from image to image.

use std::sync::Arc;

use bidcad_doc::Handle;
use bidcad_geom::Mat4;

use super::Tracks;
use crate::{Node, Scene, SceneMesh};

struct Thing {
    handle: Handle,
    mesh: Arc<SceneMesh>,
    rest: Mat4,
    drawn: Vec<f64>,
    /// Its pieces, and their nodes in the scene.
    nodes: Vec<(usize, usize)>,
}

#[derive(Default)]
pub struct Opens {
    list: Vec<Thing>,
}

impl Opens {
    /// Take apart what the tour opens in a scene made with [`Tracks::by_hand`].
    pub fn new(scene: &mut Scene, tracks: &Tracks) -> Opens {
        let own = tracks.objects();
        let mut list = Vec::new();
        for i in 0..scene.nodes.len() {
            let Some(n) = scene.nodes.get(i).filter(|n| own.binary_search(&n.handle).is_ok()).cloned() else { continue };
            let Some(mesh) = scene.meshes.get(n.mesh as usize).cloned() else { continue };
            let Some(apart) = mesh.apart() else { continue };
            let mut add = |m: SceneMesh| {
                scene.meshes.push(Arc::new(m));
                scene.meshes.len() as u32 - 1
            };
            let rest = add(apart.rest);
            let parts: Vec<(usize, u32)> = apart.pieces.into_iter().map(|(piece, m)| (piece, add(m))).collect();
            if let Some(n) = scene.nodes.get_mut(i) {
                n.mesh = rest;
            }
            let mut nodes = Vec::new();
            for (piece, mesh) in parts {
                nodes.push((piece, scene.nodes.len()));
                scene.nodes.push(Node { mesh, ..n.clone() });
            }
            list.push(Thing { handle: n.handle, drawn: mesh.drawn(), rest: n.transform, mesh, nodes });
        }
        Opens { list }
    }

    /// The nodes of the parts, in order.
    pub fn nodes(&self) -> Vec<usize> {
        self.list.iter().flat_map(|t| t.nodes.iter().map(|n| n.1)).collect()
    }

    /// Where every part is at a moment: the nodes of the scene and their places.
    pub fn at(&self, tracks: &Tracks, time: f64) -> Vec<(usize, Mat4)> {
        let mut out = Vec::new();
        for t in &self.list {
            let Some(shares) = tracks.shares(t.handle, &t.mesh.movers, time) else { continue };
            for (piece, node) in &t.nodes {
                if let Some(p) = t.mesh.pieces.get(*piece) {
                    out.push((*node, t.rest.mul(&p.motion(&t.drawn, &shares))));
                }
            }
        }
        out
    }
}
