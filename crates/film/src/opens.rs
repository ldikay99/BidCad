//! Doors and drawers that open during a tour: each of their parts is an object of its own in the
//! scene, and is moved from image to image.

use std::sync::Arc;

use bidcad_doc::Handle;
use bidcad_engine::geom::Mat4;
use bidcad_scene::tour::Tracks;
use bidcad_scene::{Node, Scene, SceneMesh};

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

#[cfg(test)]
mod tests {
    use bidcad_engine::Session;
    use bidcad_scene::BuildOptions;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_door_opens_from_image_to_image() {
        let mut s = Session::new();
        s.execute("new", &json!({"metric": true})).unwrap();
        s.execute("wall", &json!({"points": [[0, 0], [5000, 0]], "thickness": 200, "height": 2700})).unwrap();
        let wall = s.doc().unwrap().model.iter().next().unwrap().handle;
        s.execute("door", &json!({"wall": wall.hex(), "offset": 1000, "width": 900, "height": 2100})).unwrap();
        let tracks = Tracks::new(&[bidcad_doc::Track3d {
            channel: bidcad_scene::tour::open_channel(wall, None),
            keys: [(0.0, 0.0), (2.0, 1.0)].map(|(time, value)| bidcad_doc::TrackKey3d { time, value, ..Default::default() }).to_vec(),
            ..Default::default()
        }]);
        let d = s.doc().unwrap();
        let mut scene = bidcad_scene::build(d, &BuildOptions { by_hand: tracks.by_hand(d, None), ..BuildOptions::default() });
        let before = scene.nodes.len();
        let opens = Opens::new(&mut scene, &tracks);
        assert_eq!(scene.nodes.len(), before + 1, "the leaf is an object of its own");
        let at = |time: f64| opens.at(&tracks, time);
        let same = |a: &Mat4, b: &Mat4| a.m.iter().flatten().zip(b.m.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-9);
        let rest = scene.nodes[before].transform;
        assert!(at(0.0).len() == 1 && at(0.0)[0].0 == before && same(&at(0.0)[0].1, &rest), "closed as it is drawn");
        assert!(!same(&at(1.0)[0].1, &rest) && !same(&at(2.0)[0].1, &at(1.0)[0].1));
        // A tour that opens nothing leaves the scene alone.
        let n = scene.nodes.len();
        assert!(Opens::new(&mut scene, &Tracks::default()).at(&Tracks::default(), 1.0).is_empty() && scene.nodes.len() == n);
    }
}
