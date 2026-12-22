//! Measuring and editing a [`TriMesh`].

use bidcad_geom::{Mat4, Vec3};

use crate::util::{Aabb, At, FastMap, NONE, Pool, Sets, area_vector, edge_key, in_range3, invalid};
use crate::{MAX_TRIANGLES, MeshError, Result, TriMesh};

/// How well a mesh encloses a volume.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// Edges that do not have as many triangles on one side as on the other: borders of holes
    /// and places where the winding changes. None in a solid.
    pub open_edges: usize,
    /// Edges shared by more than two triangles. A closed solid has them where it touches itself
    /// along an edge, such as two boxes joined corner to corner.
    pub bad_edges: usize,
}

impl Check {
    /// No open edges: the mesh has an inside and an outside.
    pub fn is_closed(&self) -> bool {
        self.open_edges == 0
    }
    /// Closed, and every edge joins exactly two triangles.
    pub fn is_manifold(&self) -> bool {
        self.open_edges == 0 && self.bad_edges == 0
    }
}

/// Neighbour of every triangle across its edges (corner `i` to corner `i + 1`). `NONE` at borders
/// and at edges shared by more than two triangles.
pub(crate) fn neighbours(tris: &[[u32; 3]]) -> Vec<[u32; 3]> {
    // Sorting beats hashing by far: neighbours usually have neighbouring numbers.
    let mut half: Vec<(u32, u32, u32, u32)> = Vec::with_capacity(tris.len() * 3);
    for (t, v) in tris.iter().enumerate() {
        for i in 0..3u32 {
            let (a, b) = edge_key(v.at(i), v.at((i + 1) % 3));
            half.push((a, b, t as u32, i));
        }
    }
    half.sort_unstable();
    let mut out = vec![[NONE; 3]; tris.len()];
    for run in half.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
        if let [(_, _, t, i), (_, _, s, j)] = run
            && tris.at(*t).at(*i) != tris.at(*s).at(*j)
        {
            for (t, i, s) in [(*t, *i, *s), (*s, *j, *t)] {
                if let Some(n) = out.get_mut(t as usize) {
                    n.put(i, s);
                }
            }
        }
    }
    out
}

impl TriMesh {
    pub fn new() -> TriMesh {
        TriMesh::default()
    }

    /// A mesh of one part. Fails for indices out of range and points that are not finite.
    pub fn from_triangles(points: Vec<Vec3>, tris: Vec<[u32; 3]>, part: u16) -> Result<TriMesh> {
        let m = TriMesh { points, part: vec![part; tris.len()], tris };
        m.validate()?;
        Ok(m)
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    /// Checks indices, coordinates, part numbers and size. The functions of this crate that take
    /// a mesh call it, so a mesh assembled by hand can be passed to them as it is.
    pub fn validate(&self) -> Result<()> {
        if self.tris.len() > MAX_TRIANGLES || self.points.len() > MAX_TRIANGLES * 3 {
            return Err(MeshError::TooLarge);
        }
        if self.part.len() != self.tris.len() {
            return Err(invalid("the mesh needs one part number per triangle"));
        }
        if !self.points.iter().all(|p| in_range3(*p)) {
            return Err(invalid("the mesh has points that are not finite or too far away"));
        }
        let n = self.points.len() as u32;
        if !self.tris.iter().flatten().all(|i| *i < n) {
            return Err(invalid("the mesh refers to points it does not have"));
        }
        Ok(())
    }

    /// Corners of triangle `i`.
    pub fn triangle(&self, i: usize) -> Option<[Vec3; 3]> {
        let [a, b, c] = *self.tris.get(i)?;
        Some([*self.points.get(a as usize)?, *self.points.get(b as usize)?, *self.points.get(c as usize)?])
    }

    pub(crate) fn corners(&self, t: [u32; 3]) -> [Vec3; 3] {
        t.map(|i| self.points.at(i))
    }

    pub(crate) fn push(&mut self, t: [u32; 3], part: u16) {
        self.tris.push(t);
        self.part.push(part);
    }

    pub(crate) fn aabb(&self) -> Aabb {
        Aabb::of(self.tris.iter().flatten().map(|i| self.points.at(*i)))
    }

    /// Lowest and highest corner of the triangles, or `None` for an empty mesh.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let b = self.aabb();
        (!b.is_empty()).then_some((b.lo, b.hi))
    }

    /// Counts open and shared edges. Points must be welded (every generator and boolean of this
    /// crate returns welded meshes; see [`TriMesh::weld`] for others).
    pub fn check(&self) -> Check {
        let mut edges: Vec<(u32, u32, bool)> = Vec::with_capacity(self.tris.len() * 3);
        for [a, b, c] in &self.tris {
            for (a, b) in [(*a, *b), (*b, *c), (*c, *a)] {
                let (lo, hi) = edge_key(a, b);
                edges.push((lo, hi, a < b));
            }
        }
        edges.sort_unstable();
        let mut out = Check::default();
        for run in edges.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
            let forward = run.iter().filter(|e| e.2).count();
            out.open_edges += usize::from(forward * 2 != run.len());
            out.bad_edges += usize::from(run.len() > 2);
        }
        out
    }

    /// Enclosed volume; negative for a mesh turned inside out. Meaningful for closed meshes.
    pub fn volume(&self) -> f64 {
        let o = self.tris.first().map_or(Vec3::ZERO, |t| self.points.at(t.at(0u32)));
        self.tris
            .iter()
            .map(|t| {
                let [a, b, c] = self.corners(*t).map(|p| p - o);
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }

    /// Surface area.
    pub fn area(&self) -> f64 {
        self.tris
            .iter()
            .map(|t| {
                let [a, b, c] = self.corners(*t);
                area_vector(a, b, c).len() / 2.0
            })
            .sum()
    }

    /// Centre of mass of the enclosed volume, or of the surface when nothing is enclosed.
    pub fn centroid(&self) -> Option<Vec3> {
        let o = self.points.at(self.tris.first()?.at(0u32));
        let (mut volume, mut by_volume, mut area, mut by_area) = (0.0, Vec3::ZERO, 0.0, Vec3::ZERO);
        for t in &self.tris {
            let [a, b, c] = self.corners(*t).map(|p| p - o);
            let v = a.dot(b.cross(c));
            volume += v;
            by_volume = by_volume + (a + b + c) * (v / 4.0);
            let s = area_vector(a, b, c).len();
            area += s;
            by_area = by_area + (a + b + c) * (s / 3.0);
        }
        let size = self.aabb().diagonal();
        let c = if volume.abs() > 1e-12 * size * size * size && self.check().is_closed() {
            by_volume * (1.0 / volume)
        } else if area > 0.0 {
            by_area * (1.0 / area)
        } else {
            Vec3::ZERO
        };
        c.is_finite().then_some(o + c)
    }

    /// Turns the mesh inside out.
    pub fn flip(&mut self) {
        for t in &mut self.tris {
            t.swap(1, 2);
        }
    }

    /// Applies a transform. A mirroring transform also reverses the triangles, so outside stays
    /// outside. A transform that flattens the mesh is refused.
    pub fn transform(&mut self, m: &Mat4) -> Result<()> {
        if !m.m.iter().flatten().all(|v| v.is_finite()) {
            return Err(invalid("the transform has numbers that are not finite"));
        }
        let [r0, r1, r2, _] = m.m;
        let row = |r: [f64; 4]| Vec3::new(r.at(0u32), r.at(1u32), r.at(2u32));
        let (a, b, c) = (row(r0), row(r1), row(r2));
        let det = a.dot(b.cross(c));
        if det.is_nan() || det.abs() <= 1e-15 * a.len() * b.len() * c.len() {
            return Err(invalid("the transform would flatten the object"));
        }
        let moved: Vec<Vec3> = self.points.iter().map(|p| m.apply(*p)).collect();
        if !moved.iter().all(|p| in_range3(*p)) {
            return Err(invalid("the transform moves the object out of the drawing range"));
        }
        self.points = moved;
        if det < 0.0 {
            self.flip();
        }
        Ok(())
    }

    /// [`TriMesh::transform`] on a copy.
    pub fn transformed(&self, m: &Mat4) -> Result<TriMesh> {
        let mut out = self.clone();
        out.transform(m)?;
        Ok(out)
    }

    /// Adds another mesh next to this one, without combining the solids (that is [`crate::union`]).
    pub fn append(&mut self, other: &TriMesh) -> Result<()> {
        if self.tris.len() + other.tris.len() > MAX_TRIANGLES || self.points.len() + other.points.len() > MAX_TRIANGLES * 3 {
            return Err(MeshError::TooLarge);
        }
        let n = self.points.len() as u32;
        self.points.extend_from_slice(&other.points);
        self.tris.extend(other.tris.iter().map(|t| t.map(|i| i.saturating_add(n))));
        self.part.extend_from_slice(&other.part);
        Ok(())
    }

    /// Gives every triangle the same part number.
    pub fn set_part(&mut self, part: u16) {
        self.part = vec![part; self.tris.len()];
    }

    /// [`TriMesh::set_part`] by value, for chaining after a generator.
    pub fn with_part(mut self, part: u16) -> TriMesh {
        self.set_part(part);
        self
    }

    /// Part numbers in use, in order.
    pub fn parts(&self) -> Vec<u16> {
        let mut p = self.part.clone();
        p.sort_unstable();
        p.dedup();
        p
    }

    /// The triangles of one part.
    pub fn only_part(&self, part: u16) -> TriMesh {
        self.keep(|t| self.part.at(t) == part)
    }

    fn keep(&self, f: impl Fn(u32) -> bool) -> TriMesh {
        let mut out = TriMesh::default();
        let mut index = vec![NONE; self.points.len()];
        for (t, v) in self.tris.iter().enumerate() {
            if !f(t as u32) {
                continue;
            }
            let v = v.map(|i| {
                if index.at(i) == NONE {
                    index.put(i, out.points.len() as u32);
                    out.points.push(self.points.at(i));
                }
                index.at(i)
            });
            out.push(v, self.part.at(t));
        }
        out
    }

    /// Joins points closer than `tol` (0: only equal points), drops triangles that lose a corner
    /// and points that nothing uses.
    pub fn weld(&mut self, tol: f64) -> Result<()> {
        self.validate()?;
        if !(0.0..=bidcad_geom::MAX_COORD).contains(&tol) {
            return Err(invalid("the weld tolerance must be zero or a positive number"));
        }
        let mut pool = Pool::new(if tol > 0.0 { tol } else { self.aabb().reach() * 1e-16 });
        let mut index = vec![NONE; self.points.len()];
        let mut out = TriMesh::default();
        for (t, v) in self.tris.iter().enumerate() {
            let v = v.map(|i| {
                if index.at(i) == NONE {
                    index.put(i, pool.add(self.points.at(i)));
                }
                index.at(i)
            });
            if distinct(v) {
                out.push(v, self.part.at(t));
            }
        }
        out.points = pool.pts;
        // Welding can leave points that only dropped triangles used.
        *self = out.keep(|_| true);
        Ok(())
    }

    /// Removes triangles thinner than `tol` without opening the mesh: corners closer than `tol`
    /// are welded, and a sliver whose corner lies on its longest edge is merged into the triangle
    /// behind that edge.
    pub fn remove_degenerate(&mut self, tol: f64) -> Result<()> {
        self.weld(tol)?;
        let tol = tol.max(self.aabb().tolerance());
        let points = &self.points;
        flip_slivers(&mut self.tris, &mut self.part, |i| points.at(i), tol);
        *self = self.keep(|_| true);
        Ok(())
    }

    /// Splits the mesh into pieces that share no point. A closed cavity is a piece of its own,
    /// with negative volume.
    pub fn pieces(&self) -> Vec<TriMesh> {
        if self.validate().is_err() {
            return Vec::new();
        }
        let mut sets = Sets::new(self.points.len());
        for [a, b, c] in &self.tris {
            sets.join(*a, *b);
            sets.join(*b, *c);
        }
        let mut piece_of: FastMap<u32, u32> = FastMap::default();
        let mut out: Vec<TriMesh> = Vec::new();
        let mut index = vec![NONE; self.points.len()];
        for (t, v) in self.tris.iter().enumerate() {
            let n = out.len() as u32;
            let k = *piece_of.entry(sets.find(v.at(0u32))).or_insert(n);
            if k == n {
                out.push(TriMesh::default());
            }
            let Some(m) = out.get_mut(k as usize) else { continue };
            let v = v.map(|i| {
                if index.at(i) == NONE {
                    index.put(i, m.points.len() as u32);
                    m.points.push(self.points.at(i));
                }
                index.at(i)
            });
            m.push(v, self.part.at(t));
        }
        out
    }
}

pub(crate) fn distinct([a, b, c]: [u32; 3]) -> bool {
    a != b && b != c && c != a
}

/// Which edge (corner `k` to `k + 1`) is the longest, and its length.
fn longest_edge([a, b, c]: [Vec3; 3]) -> (u32, f64) {
    let l = [(b - a).len(), (c - b).len(), (a - c).len()];
    let k = if l.at(0u32) >= l.at(1u32) && l.at(0u32) >= l.at(2u32) {
        0
    } else if l.at(1u32) >= l.at(2u32) {
        1
    } else {
        2
    };
    (k, l.at(k))
}

/// Removes triangles not higher than `tol` by exchanging their longest edge for the other diagonal
/// of the pair they form with the triangle behind it. Every edge keeps its partner, so what was
/// closed stays closed. The longest slivers go first, which makes each exchange shorten something.
pub(crate) fn flip_slivers(tris: &mut Vec<[u32; 3]>, part: &mut Vec<u16>, at: impl Fn(u32) -> Vec3, tol: f64) {
    for _ in 0..256 {
        let mut slivers: Vec<(f64, u32, u32)> = Vec::new();
        for (t, v) in tris.iter().enumerate() {
            let [a, b, c] = v.map(&at);
            let (k, longest) = longest_edge([a, b, c]);
            if area_vector(a, b, c).len() <= tol * longest {
                slivers.push((longest, t as u32, k));
            }
        }
        if slivers.is_empty() {
            return;
        }
        slivers.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        let next = neighbours(tris);
        let mut busy = vec![false; tris.len()];
        let mut dead = vec![false; tris.len()];
        let mut changed = false;
        for (_, t, k) in slivers {
            if busy.at(t) {
                continue;
            }
            let n = next.at(t);
            let s = n.at(k);
            if s == NONE || s == t || busy.at(s) {
                // One that is not attached to anything can simply go.
                if n == [NONE; 3] {
                    dead.put(t, true);
                    changed = true;
                }
                continue;
            }
            let v = tris.at(t);
            let (a, b, c) = (v.at(k), v.at((k + 1) % 3), v.at((k + 2) % 3));
            let d = tris.at(s).into_iter().find(|x| *x != a && *x != b).unwrap_or(c);
            busy.put(t, true);
            busy.put(s, true);
            changed = true;
            if d == c {
                // Two back to back cancel out.
                dead.put(t, true);
                dead.put(s, true);
            } else {
                // (a, b, c) and (b, a, d) become (c, a, d) and (d, b, c).
                tris.put(t, [c, a, d]);
                tris.put(s, [d, b, c]);
                let p = part.at(s);
                part.put(t, p);
            }
        }
        if !changed {
            return;
        }
        let mut i = 0u32;
        part.retain(|_| {
            i += 1;
            !dead.at(i - 1)
        });
        i = 0;
        tris.retain(|_| {
            i += 1;
            !dead.at(i - 1)
        });
    }
}

/// Last step of every generator: weld equal points, and refuse anything that is not a solid.
pub(crate) fn finish(mut m: TriMesh, what: &str) -> Result<TriMesh> {
    if m.tris.len() > MAX_TRIANGLES {
        return Err(MeshError::TooLarge);
    }
    m.weld(0.0)?;
    let v = m.volume();
    if m.is_empty() || !m.check().is_closed() || !v.is_finite() || v == 0.0 {
        return Err(invalid(format!("this {what} does not enclose a volume")));
    }
    if v < 0.0 {
        m.flip();
    }
    Ok(m)
}
