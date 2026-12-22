//! Distances along a wall: where its openings sit, and which wall a point is on.

use bidcad_doc::{Opening3d, WallSide};
use bidcad_geom::{PolyVertex, Polyline, Segment, Vec2};

/// The path of a wall with the distance at which each stretch starts.
pub struct WallPath {
    pub segments: Vec<Segment>,
    pub starts: Vec<f64>,
    pub length: f64,
}

/// A point projected on a wall.
#[derive(Clone, Copy, Debug)]
pub struct OnWall {
    pub segment: usize,
    /// Distance along the path.
    pub offset: f64,
    /// Distance to the left of the path (negative: to the right).
    pub left: f64,
}

impl WallPath {
    pub fn new(path: &[PolyVertex], closed: bool) -> WallPath {
        let segments = Polyline { vertices: path.to_vec(), closed }.segments();
        let mut length = 0.0;
        let starts = segments
            .iter()
            .map(|s| {
                let at = length;
                length += s.len();
                at
            })
            .collect();
        WallPath { segments, starts, length }
    }

    /// The point at `offset` along the path and the direction of the path there.
    pub fn at(&self, offset: f64) -> Option<(Vec2, Vec2)> {
        let i = self.segment_at(offset)?;
        let (s, start) = (self.segments.get(i)?, self.starts.get(i)?);
        let t = ((offset - start) / s.len().max(1e-300)).clamp(0.0, 1.0);
        Some((s.at(t), s.tangent(t).normalized()))
    }

    /// The stretch `offset` is on.
    pub fn segment_at(&self, offset: f64) -> Option<usize> {
        let i = self.starts.iter().rposition(|s| *s <= offset + 1e-9).unwrap_or(0);
        (i < self.segments.len()).then_some(i)
    }

    /// The stretch an opening lies on when it does not run across a corner.
    pub fn segment_of(&self, o: &Opening3d) -> Option<usize> {
        let tol = self.length.abs() * 1e-9 + 1e-9;
        self.segments.iter().zip(&self.starts).position(|(s, start)| o.offset >= start - tol && o.offset + o.width <= start + s.len() + tol)
    }

    /// The nearest place on the path to `p`.
    pub fn project(&self, p: Vec2) -> Option<OnWall> {
        let near = |(i, s): (usize, &Segment)| (i, s.closest(p).dist(p));
        let (i, _) = self.segments.iter().enumerate().map(near).min_by(|a, b| a.1.total_cmp(&b.1))?;
        self.project_on(i, p)
    }

    /// The nearest place to `p` on stretch `i`.
    pub fn project_on(&self, i: usize, p: Vec2) -> Option<OnWall> {
        let (s, start) = (self.segments.get(i)?, self.starts.get(i)?);
        let q = s.closest(p);
        let along = match s {
            Segment::Line(l) => l.a.dist(q),
            Segment::Arc { arc, ccw } => {
                let (from, to) = if *ccw { (arc.start, arc.center.angle_to(q)) } else { (arc.center.angle_to(q), arc.end) };
                let turn = bidcad_geom::ccw_sweep(from, to);
                // An end of the arc can come back as a whole turn.
                if turn > arc.sweep() + 1e-9 { 0.0 } else { arc.radius * turn }
            }
        };
        let len = s.len();
        let along = along.clamp(0.0, len);
        let dir = s.tangent((along / len.max(1e-300)).clamp(0.0, 1.0)).normalized();
        Some(OnWall { segment: i, offset: start + along, left: dir.cross(p - q) })
    }

    /// Put an opening of `width` centred as near to `offset` (its middle) as stretch `i` allows;
    /// `None` when the stretch is shorter than the opening.
    pub fn fit(&self, i: usize, middle: f64, width: f64) -> Option<f64> {
        let (s, start) = (self.segments.get(i)?, *self.starts.get(i)?);
        let room = s.len() - width;
        (room >= -1e-9).then(|| (middle - width / 2.0).clamp(start, start + room.max(0.0)))
    }
}

/// How far the two faces of a wall are to the left of its path.
pub fn faces(side: WallSide, thickness: f64) -> (f64, f64) {
    match side {
        WallSide::Left => (0.0, -thickness),
        WallSide::Center => (thickness / 2.0, -thickness / 2.0),
        WallSide::Right => (thickness, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_goes_to_its_place_on_straight_and_curved_walls() {
        let v = |x: f64, y: f64, b: f64| PolyVertex::with_bulge(Vec2::new(x, y), b);
        // 10 along X, then half a circle of radius 5 back to the left (counter-clockwise).
        let w = WallPath::new(&[v(0.0, 0.0, 0.0), v(10.0, 0.0, 1.0), v(10.0, 10.0, 0.0)], false);
        assert!((w.length - (10.0 + 5.0 * std::f64::consts::PI)).abs() < 1e-9);
        let a = w.project(Vec2::new(4.0, 1.0)).unwrap();
        assert!((a.offset - 4.0).abs() < 1e-9 && (a.left - 1.0).abs() < 1e-9 && a.segment == 0);
        let b = w.project(Vec2::new(16.0, 5.0)).unwrap();
        assert!((b.offset - (10.0 + 2.5 * std::f64::consts::PI)).abs() < 1e-9 && (b.left + 1.0).abs() < 1e-9, "{b:?}");
        for off in [0.0, 3.0, 12.0, w.length] {
            let (p, _) = w.at(off).unwrap();
            assert!((w.project(p).unwrap().offset - off).abs() < 1e-6, "{off}");
        }
        assert_eq!(w.fit(0, 9.9, 2.0), Some(8.0));
        assert_eq!(w.fit(0, 5.0, 11.0), None);
    }

    #[test]
    fn a_clockwise_arc_counts_from_its_start() {
        let w = WallPath::new(&[PolyVertex::with_bulge(Vec2::new(0.0, 0.0), -1.0), PolyVertex::new(Vec2::new(10.0, 0.0))], false);
        let q = w.project(Vec2::new(5.0, 9.0)).unwrap();
        assert!((q.offset - w.length / 2.0).abs() < 1e-9 && q.left > 0.0, "{q:?}");
        assert!(w.project(Vec2::new(0.0, -0.1)).unwrap().offset < 1e-6);
    }
}
