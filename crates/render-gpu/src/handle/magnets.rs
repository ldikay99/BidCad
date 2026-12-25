//! What things that are moved keep to: walls and neighbours beside them, what they stand on and
//! what is over them, and the directions of what is near when they turn.

use std::f64::consts::FRAC_PI_2;

use bidcad_engine::geom::{Vec2, Vec3};

/// Most faces looked at for one move.
const MOST: usize = 60_000;
/// Two faces count as parallel up to this, as the sine of the angle between them.
const PARALLEL: f64 = 0.02;
/// How far apart things beside one another may be to be brought in line, metres.
const BESIDE: f64 = 1.5;
/// In line is less than against: so many times the reach farther away.
const IN_LINE: f64 = 0.4;

/// An upright face of something, seen from above, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub a: Vec2,
    pub b: Vec2,
    /// Away from the thing, length 1.
    pub out: Vec2,
    /// From where to where it goes up.
    pub z: (f64, f64),
}

/// A level face, seen from above as a box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub z: f64,
    pub lo: Vec2,
    pub hi: Vec2,
    /// A top, that something stands on; else the underside.
    pub top: bool,
}

/// The faces of some things.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faces {
    pub upright: Vec<Face>,
    pub level: Vec<Level>,
}

/// A move brought to something, and where that shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caught {
    /// What is added to the move.
    pub by: Vec3,
    /// The edges it came to.
    pub lines: Vec<[Vec3; 2]>,
}

impl Faces {
    /// A box on the floor, turned as `along` (length 1) says: its middle, half its sides along and across, its heights.
    pub fn block(&mut self, middle: Vec2, along: Vec2, half: Vec2, z: (f64, f64)) {
        let (u, v) = (along * half.x, Vec2::new(-along.y, along.x) * half.y);
        let c = [middle - u - v, middle + u - v, middle + u + v, middle - u + v];
        for (i, a) in c.iter().enumerate() {
            let Some(b) = c.get((i + 1) % 4) else { continue };
            let d = *b - *a;
            if d.len() > 1e-6 && self.upright.len() < MOST {
                self.upright.push(Face { a: *a, b: *b, out: Vec2::new(d.y, -d.x) * (1.0 / d.len()), z });
            }
        }
        let lo = c.iter().fold(middle, |a, b| Vec2::new(a.x.min(b.x), a.y.min(b.y)));
        let hi = c.iter().fold(middle, |a, b| Vec2::new(a.x.max(b.x), a.y.max(b.y)));
        self.slab(lo, hi, z);
    }

    /// The top and the underside of something.
    pub fn slab(&mut self, lo: Vec2, hi: Vec2, z: (f64, f64)) {
        if self.level.len() < MOST {
            self.level.extend([Level { z: z.1, lo, hi, top: true }, Level { z: z.0, lo, hi, top: false }]);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.upright.is_empty() && self.level.is_empty()
    }
}

fn meets(a: (f64, f64), b: (f64, f64), free: f64) -> bool {
    a.0.min(a.1) < b.0.max(b.1) + free && b.0.min(b.1) < a.0.max(a.1) + free
}

/// A face that is near: how far to it along its normal, and which.
struct Near {
    gap: f64,
    score: f64,
    face: Face,
}

/// What of `others` is near the upright faces of `mine` moved by `by`, for a move that can go in any of `ways`.
fn near(mine: &Faces, others: &Faces, by: Vec3, reach: f64, can: impl Fn(Vec2) -> Option<f64>) -> Option<Near> {
    let mut best: Option<Near> = None;
    let d = by.xy();
    for m in &mine.upright {
        let (a, b, z) = (m.a + d, m.b + d, (m.z.0 + by.z, m.z.1 + by.z));
        for o in &others.upright {
            let gap = (a - o.a).dot(o.out);
            // How far it would have to go to be there.
            let Some(k) = can(o.out) else { continue };
            let way = gap.abs() * k;
            if way > reach || m.out.cross(o.out).abs() > PARALLEL {
                continue;
            }
            let along = Vec2::new(-o.out.y, o.out.x);
            let of = |p: Vec2| (p - o.a).dot(along);
            let against = m.out.dot(o.out) < 0.0;
            let there = if against {
                meets((of(a), of(b)), (0.0, of(o.b)), -1e-3) && meets(z, o.z, -1e-3)
            } else {
                meets((of(a), of(b)), (0.0, of(o.b)), BESIDE) && meets(z, o.z, BESIDE)
            };
            let score = way + if against { 0.0 } else { reach * IN_LINE };
            if there && score <= reach && best.as_ref().is_none_or(|b| score < b.score) {
                best = Some(Near { gap, score, face: *o });
            }
        }
    }
    best
}

fn line(f: &Face, z: f64) -> [Vec3; 2] {
    let z = z.clamp(f.z.0.min(f.z.1), f.z.1.max(f.z.0));
    [f.a, f.b].map(|p| Vec3::new(p.x, p.y, z))
}

/// Bring a move on the floor to what is near.
pub fn on_floor(mine: &Faces, others: &Faces, by: Vec3, reach: f64) -> Caught {
    let mut out = Caught::default();
    let foot = mine.upright.iter().map(|f| f.z.0).fold(f64::INFINITY, f64::min) + by.z;
    let Some(first) = near(mine, others, by, reach, |_| Some(1.0)) else { return out };
    out.by = Vec3::new(-first.face.out.x * first.gap, -first.face.out.y * first.gap, 0.0);
    out.lines.push(line(&first.face, foot));
    // Along the first one into a corner.
    let t = Vec2::new(-first.face.out.y, first.face.out.x);
    let second = near(mine, others, by + out.by, reach, |n| Some(n.dot(t).abs()).filter(|k| *k > 0.3).map(|k| 1.0 / k));
    if let Some(s) = second {
        let k = -s.gap / s.face.out.dot(t);
        out.by = out.by + Vec3::new(t.x * k, t.y * k, 0.0);
        out.lines.push(line(&s.face, foot));
    }
    out
}

/// Bring a move along `way` (length 1) to what is near.
pub fn along(mine: &Faces, others: &Faces, by: Vec3, way: Vec3, reach: f64) -> Caught {
    let flat = way.xy();
    let mut out = Caught::default();
    if way.z.abs() < 1e-6 {
        let Some(n) = near(mine, others, by, reach, |n| Some(n.dot(flat).abs()).filter(|k| *k > 0.3).map(|k| 1.0 / k)) else { return out };
        out.by = way * (-n.gap / n.face.out.dot(flat));
        let foot = mine.upright.iter().map(|f| f.z.0).fold(f64::INFINITY, f64::min) + by.z;
        out.lines.push(line(&n.face, foot));
        return out;
    }
    if way.z.abs() < 0.3 {
        return out;
    }
    let mut best: Option<(f64, f64, Level)> = None;
    for m in &mine.level {
        let (lo, hi, z) = (m.lo + by.xy(), m.hi + by.xy(), m.z + by.z);
        for o in &others.level {
            let gap = o.z - z;
            // It stands on it or hangs from it; or beside it, as high.
            let against = m.top != o.top;
            let free = if against { -1e-3 } else { BESIDE };
            let there = meets((lo.x, hi.x), (o.lo.x, o.hi.x), free) && meets((lo.y, hi.y), (o.lo.y, o.hi.y), free);
            let score = gap.abs() + if against { 0.0 } else { reach * IN_LINE };
            if there && gap.abs() <= reach && score <= reach && best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, gap, *o));
            }
        }
    }
    if let Some((_, gap, o)) = best {
        out.by = way * (gap / way.z);
        let c = [(o.lo.x, o.lo.y), (o.hi.x, o.lo.y), (o.hi.x, o.hi.y), (o.lo.x, o.hi.y)].map(|(x, y)| Vec3::new(x, y, o.z));
        let [a, b, c, d] = c;
        out.lines = vec![[a, b], [b, c], [c, d], [d, a]];
    }
    out
}

/// What is right under a place: the highest top not above `z` that has it, and how high.
pub fn under(others: &Faces, at: Vec2, z: f64) -> Option<f64> {
    let has = |o: &&Level| o.top && o.z <= z && (o.lo.x..=o.hi.x).contains(&at.x) && (o.lo.y..=o.hi.y).contains(&at.y);
    others.level.iter().filter(has).map(|o| o.z).reduce(f64::max)
}

/// The angle nearest to `angle`, at most `reach` away, at which something of `mine` is parallel to
/// something of `others` near `at` (all upright faces, radians).
pub fn parallel(mine: &Faces, others: &Faces, at: Vec2, angle: f64, reach: f64) -> Option<f64> {
    // How a thing is turned: along its longest face.
    let long = mine.upright.iter().map(|f| f.b - f.a).max_by(|a, b| a.len().total_cmp(&b.len()))?;
    let mut best: Option<(f64, f64)> = None;
    for o in &others.upright {
        let d = o.b - o.a;
        let l = d.len();
        let t = if l > 1e-9 { ((at - o.a).dot(d) / (l * l)).clamp(0.0, 1.0) } else { continue };
        let far = (o.a + d * t - at).len();
        if far > 2.0 * BESIDE + long.len() {
            continue;
        }
        let own = d.angle() - long.angle();
        let to = own + ((angle - own) / FRAC_PI_2).round() * FRAC_PI_2;
        // The nearest wall says it, where there are several.
        if (to - angle).abs() <= reach && best.is_none_or(|b| far < b.0) {
            best = Some((far, to));
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3::new(x, y, z)
    }

    /// A room of 4 x 3 inside, 2.7 high, walls of 0.2, and a table in it, 1.2 x 0.8.
    fn room() -> (Faces, Faces) {
        let (mut walls, mut table) = (Faces::default(), Faces::default());
        let x = Vec2::new(1.0, 0.0);
        for (m, h) in [((2.0, -0.1), (2.2, 0.1)), ((2.0, 3.1), (2.2, 0.1)), ((-0.1, 1.5), (0.1, 1.5)), ((4.1, 1.5), (0.1, 1.5))] {
            walls.block(Vec2::new(m.0, m.1), x, Vec2::new(h.0, h.1), (0.0, 2.7));
        }
        walls.slab(Vec2::new(-0.2, -0.2), Vec2::new(4.2, 3.2), (-0.2, 0.0));
        table.block(Vec2::new(2.0, 1.5), x, Vec2::new(0.6, 0.4), (0.0, 0.75));
        (walls, table)
    }

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).len() < 1e-9
    }

    #[test]
    fn it_goes_against_a_wall_and_into_a_corner() {
        let (walls, table) = room();
        let c = on_floor(&table, &walls, v(0.0, -1.05, 0.0), 0.1);
        assert!(near(c.by, v(0.0, -0.05, 0.0)) && c.lines.len() == 1, "{c:?}");
        let c = on_floor(&table, &walls, v(1.35, -1.16, 0.0), 0.1);
        assert!(near(c.by, v(0.05, 0.06, 0.0)) && c.lines.len() == 2, "{c:?}");
        // In the middle of the room there is nothing.
        assert_eq!(on_floor(&table, &walls, v(0.3, 0.2, 0.0), 0.1), Caught::default());
        assert_eq!(on_floor(&Faces::default(), &walls, v(0.3, 0.2, 0.0), 0.1), Caught::default());
        // Over the walls nothing is beside them.
        assert_eq!(on_floor(&table, &walls, v(0.0, -1.05, 5.0), 0.1), Caught::default());
    }

    #[test]
    fn it_comes_in_line_with_its_neighbour() {
        let (_, table) = room();
        let mut chair = Faces::default();
        chair.block(Vec2::new(3.0, 0.2), Vec2::new(0.0, 1.0), Vec2::new(0.25, 0.25), (0.0, 0.9));
        // Its near side at -0.05, that of the table at 1.1.
        let c = on_floor(&chair, &table, v(0.0, 1.18, 0.0), 0.1);
        assert!(near(c.by, v(0.0, -0.03, 0.0)), "{c:?}");
        // Along an axis only that way.
        let c = along(&chair, &table, v(-0.2, 1.3, 0.0), v(1.0, 0.0, 0.0), 0.1);
        assert!(near(c.by, v(0.05, 0.0, 0.0)), "{c:?}");
        assert_eq!(along(&chair, &table, v(0.0, 1.0, 0.3), v(0.0, 0.0, 1.0), 0.1), Caught::default());
    }

    #[test]
    fn at_an_angle_it_is_the_way_along_the_axis_that_counts() {
        let mut wall = Faces::default();
        let s = std::f64::consts::FRAC_1_SQRT_2;
        wall.block(Vec2::new(5.0, 0.0), Vec2::new(s, s), Vec2::new(4.0, 0.1), (0.0, 2.7));
        let mut shelf = Faces::default();
        shelf.block(Vec2::new(0.0, 0.0), Vec2::new(s, s), Vec2::new(0.4, 0.1), (0.0, 2.0));
        let gap = 5.0 * s - 0.2;
        let c = along(&shelf, &wall, v(gap / s - 0.05, 0.0, 0.0), v(1.0, 0.0, 0.0), 0.1);
        assert!(near(c.by, v(0.05, 0.0, 0.0)), "{c:?}");
        // A box that stands otherwise is not parallel to it.
        let (_, table) = room();
        assert_eq!(on_floor(&table, &wall, v(1.0, -1.4, 0.0), 0.5), Caught::default());
        assert!((parallel(&table, &wall, Vec2::new(5.0, 1.0), 0.7, 0.1).unwrap() - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
        assert_eq!(parallel(&table, &wall, Vec2::new(50.0, 1.0), 0.7, 0.1), None);
        assert_eq!(parallel(&table, &wall, Vec2::new(5.0, 1.0), 0.4, 0.1), None);
    }

    #[test]
    fn up_and_down_it_stands_on_things() {
        let (walls, table) = room();
        let mut lamp = Faces::default();
        lamp.block(Vec2::new(2.1, 1.5), Vec2::new(1.0, 0.0), Vec2::new(0.1, 0.1), (0.0, 0.4));
        let c = along(&lamp, &table, v(0.0, 0.0, 0.7), Vec3::Z, 0.1);
        assert!(near(c.by, v(0.0, 0.0, 0.05)) && c.lines.len() == 4, "{c:?}");
        assert!(near(along(&lamp, &walls, v(0.0, 0.0, -0.06), Vec3::Z, 0.1).by, v(0.0, 0.0, 0.06)));
        assert_eq!((under(&table, Vec2::new(2.1, 1.5), 5.0), under(&table, Vec2::new(0.1, 1.5), 5.0)), (Some(0.75), None));
        assert_eq!(under(&table, Vec2::new(2.1, 1.5), 0.5), None);
    }
}
