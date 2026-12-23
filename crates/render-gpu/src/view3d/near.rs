//! How close the nearest thing in the picture is. WebGL2 keeps depth in steps that grow with the
//! square of the distance over that of the near plane, so in a street, where the bounds of the scene
//! are around the eye, the near plane goes as far out as what is really there.

use bidcad_engine::geom::Vec3;

use super::pick::{Bvh, Placement, coord, upper};
use super::{NodeRec, View3d};

/// Objects whose triangles are looked at in one frame at most; the bounds of the others count.
const REFINED: usize = 24;
/// No picking tree is made for a mesh of more triangles only for the near plane.
const TREE: usize = 200_000;

/// Measures from one point of the scene to boxes in an object's coordinates.
struct Ruler {
    /// The point in those coordinates, and how long they are in the scene.
    at: Vec3,
    size: Vec3,
}

impl Ruler {
    /// `None` for an object that is skewed.
    fn new(place: &Placement, p: Vec3) -> Option<Ruler> {
        let [a, b, c] = place.axes();
        let size = Vec3::new(a.len(), b.len(), c.len());
        let skew = a.dot(b).abs().max(b.dot(c).abs()).max(c.dot(a).abs());
        (skew <= 1e-6 * size.dot(size)).then(|| Ruler { at: place.local_point(p), size })
    }

    fn to(&self, lo: Vec3, hi: Vec3) -> f64 {
        let d = upper(upper(lo - self.at, self.at - hi), Vec3::ZERO);
        Vec3::new(d.x * self.size.x, d.y * self.size.y, d.z * self.size.z).len()
    }

    /// The most a length of the object measures in the scene.
    fn stretch(&self) -> f64 {
        (0..3).map(|a| coord(self.size, a)).fold(0.0, f64::max)
    }
}

impl Bvh {
    /// Metres to the nearest box around triangles that `seen` lets through (its middle and half its diagonal),
    /// looked for up to `most`.
    fn nearest(&self, ruler: &Ruler, seen: &impl Fn(Vec3, f64) -> bool, most: f64) -> f64 {
        let mut best = most;
        let mut stack = vec![0u32];
        while let Some((lo, hi, next)) = stack.pop().and_then(|i| self.part(i)) {
            let d = ruler.to(lo, hi);
            if d >= best || !seen((lo + hi) * 0.5, (hi - lo).len() / 2.0) {
                continue;
            }
            let Some(at) = next else {
                best = d;
                continue;
            };
            let of = |c: u32| self.part(c).map_or(f64::INFINITY, |(lo, hi, _)| ruler.to(lo, hi));
            let (p, q) = (at, at.saturating_add(1));
            stack.extend(if of(p) < of(q) { [q, p] } else { [p, q] });
        }
        best
    }
}

impl View3d {
    /// Metres from the eye to the nearest object in the picture, or less. `None` when it shows none.
    pub(super) fn clearance(&self) -> Option<f64> {
        #[cfg(test)]
        if !self.shake.1 {
            return None;
        }
        let eye = self.camera.eye();
        // Nothing nearer than the far side of an object that shows needs a look.
        let mut most = f64::INFINITY;
        let mut near: Vec<(f64, &NodeRec)> = Vec::new();
        for n in self.nodes.iter().filter(|n| n.visible) {
            let d = (n.center - eye).len();
            if d - n.radius < most && self.seen(n.center, n.radius).is_some() {
                most = most.min(d + n.radius);
                near.push(((d - n.radius).max(0.0), n));
            }
        }
        if near.is_empty() {
            return None;
        }
        near.retain(|n| n.0 < most);
        for (d, n) in &mut near {
            let bounds = self.meshes.get(n.mesh as usize).and_then(|m| m.bounds);
            if let (Some((lo, hi)), Some(ruler)) = (bounds, Ruler::new(&n.place, eye)) {
                *d = d.max(ruler.to(lo, hi));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (k, (d, n)) in near.into_iter().enumerate() {
            if d >= most {
                break;
            }
            let mesh = self.meshes.get(n.mesh as usize).filter(|m| k < REFINED && (m.bvh.get().is_some() || m.data.indices.len() / 3 <= TREE));
            let (Some(m), Some(ruler)) = (mesh, Ruler::new(&n.place, eye)) else { return Some(d) };
            let stretch = ruler.stretch();
            let tree = m.bvh.get_or_init(|| Bvh::build(&m.data));
            most = tree.nearest(&ruler, &|c, r| self.within(n.place.point(c), r * stretch), most);
        }
        Some(most)
    }
}
