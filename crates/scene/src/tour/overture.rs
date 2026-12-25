//! The way of the camera while the model is built ([`Assembly`](super::Assembly)): from high in front
//! of it, with all of its plan in the picture, slowly at first, round and down to where the next part of
//! the film goes on, and as fast as that does.

use bidcad_doc::TourStop3d;
use bidcad_geom::Vec3;

use super::solid::crossing;
use super::{LENS, Motion, Pose, Solids, fov_of, lens_of, stop_at};

/// How far down it looks at the plan, radians.
const DOWN: f64 = 1.02;
/// How far round it may begin from where it ends, radians: the first one that touches nothing.
const ROUND: [f64; 6] = [0.95, -0.95, 0.55, -0.55, 1.4, -1.4];
/// Share of the picture the plan takes.
const FULL: f64 = 0.86;
/// Height of a picture over its width.
const TALL: f64 = 9.0 / 16.0;
/// Slower than this it does not move, metres a second.
const STILL: f64 = 0.3;
/// How late it goes back before the model fills its picture: a high power is late and sudden.
const SOON: i32 = 12;
/// Points of the way that are looked at.
const POINTS: usize = 240;

/// What there is to show, and how long.
#[derive(Clone, Copy, Debug)]
pub struct Overture {
    /// The box around the model, metres.
    pub around: (Vec3, Vec3),
    /// Of the lens at the beginning, millimetres.
    pub lens: f64,
    pub seconds: f64,
}

fn soft(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far an eye that looks along `ahead` has to be from the middle of a box to see all of it.
fn far(corners: &[Vec3], ahead: Vec3, lens: f64) -> f64 {
    let right = Vec3::new(ahead.y, -ahead.x, 0.0).normalized();
    let up = right.cross(ahead);
    let (tx, ty) = ((fov_of(lens) / 2.0).tan() * FULL, (fov_of(lens) / 2.0).tan() * TALL * FULL);
    corners.iter().map(|c| (c.dot(right).abs() / tx).max(c.dot(up).abs() / ty) - c.dot(ahead)).fold(3.0, f64::max)
}

/// The height over a spot at which an eye has as much of a box above the middle of its picture as below, when the box
/// is `tall`.
fn middle_of(eye: Vec3, (lo, hi): (Vec3, Vec3), tall: f64, spot: Vec3) -> f64 {
    let up = |i: usize| {
        let d = Vec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], lo.z + tall * (i >> 2 & 1) as f64) - eye;
        d.z.atan2(d.xy().len())
    };
    let (low, high) = (0..8).map(up).fold((f64::MAX, f64::MIN), |(a, b), e| (a.min(e), b.max(e)));
    let level = (spot - eye).xy().len().max(0.5);
    (eye.z + level * ((low + high) / 2.0).tan()).clamp(lo.z, lo.z + tall.max(1e-3))
}

struct Way {
    points: Vec<Vec3>,
    /// Metres from the beginning to each of them.
    long: Vec<f64>,
}

impl Way {
    /// A curve that leaves `a` towards `p` and comes to `b` from `q`.
    fn new(a: Vec3, p: Vec3, q: Vec3, b: Vec3) -> Way {
        let at = |i: usize| {
            let t = i as f64 / POINTS as f64;
            let r = 1.0 - t;
            a * (r * r * r) + p * (3.0 * r * r * t) + q * (3.0 * r * t * t) + b * (t * t * t)
        };
        let points: Vec<Vec3> = (0..=POINTS).map(at).collect();
        let mut long = vec![0.0];
        let mut now = 0.0;
        for w in points.windows(2) {
            if let [a, b] = w {
                now += (*b - *a).len();
                long.push(now);
            }
        }
        Way { points, long }
    }

    fn all(&self) -> f64 {
        self.long.last().copied().unwrap_or(0.0)
    }

    fn at(&self, far: f64) -> Vec3 {
        let i = self.long.partition_point(|l| *l < far).clamp(1, POINTS);
        let (Some(a), Some(b), Some(p), Some(q)) = (self.points.get(i - 1), self.points.get(i), self.long.get(i - 1), self.long.get(i)) else {
            return self.points.first().copied().unwrap_or_default();
        };
        *a + (*b - *a) * ((far - p) / (q - p).max(1e-9)).clamp(0.0, 1.0)
    }
}

/// The share of the time and of the way: it begins slowly, hurries in between and ends with speed `last`.
fn shares(long: f64, seconds: f64, last: f64) -> Vec<f64> {
    let first = 0.35 * long / seconds;
    // What the two ends take is what is left for the middle.
    let ends = (first + last) / 2.0 * seconds;
    let (k, bump) = if ends <= long { (1.0, (long - ends) / seconds) } else { (long / ends.max(1e-9), 0.0) };
    let speed = |x: f64| (first + (last - first) * soft(x)) * k + bump * 30.0 * x * x * (1.0 - x) * (1.0 - x);
    let mut out = vec![0.0];
    let mut now = 0.0;
    for i in 0..POINTS {
        let (a, b) = (i as f64 / POINTS as f64, (i + 1) as f64 / POINTS as f64);
        now += (speed(a) + speed(b)) / 2.0 / POINTS as f64;
        out.push(now);
    }
    out.iter().map(|v| v / now.max(1e-12)).collect()
}

/// The stops of the camera while the model is built, without the last one: there `next` goes on, which it has come to
/// `from` seconds after its beginning. The last stop takes as long as it needs to get there.
pub fn overture(o: &Overture, next: &Motion, from: f64, solids: &Solids) -> Vec<TourStop3d> {
    let end = next.at(from);
    let (lo, hi) = o.around;
    let middle = ((lo + hi) * 0.5).xy().to3(lo.z);
    let lens = o.lens.clamp(LENS.0, LENS.1);
    let seconds = o.seconds.max(1.0);
    let speed = (next.at(from + 0.05).eye - next.at((from - 0.05).max(0.0)).eye) * (1.0 / (0.05 + from.min(0.05)));
    // From a point to the corners of the model when it is so tall.
    let corners = |tall: f64, from: Vec3| -> Vec<Vec3> {
        (0..8).map(|i| Vec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], lo.z + tall * (i >> 2 & 1) as f64) - from).collect()
    };
    let out = (end.eye - middle).xy();
    let side = if out.len() > 0.5 { out.y.atan2(out.x) } else { -std::f64::consts::FRAC_PI_2 };
    let keys = (seconds.round() as usize).clamp(6, 90);
    let make = |round: f64| -> Vec<TourStop3d> {
        let a = side + round;
        let up = Vec3::new(a.cos() * DOWN.cos(), a.sin() * DOWN.cos(), DOWN.sin());
        let begin = middle + up * far(&corners((hi.z - lo.z).min(3.0), middle), -up, lens);
        let gap = (end.eye - begin).len();
        // It sets off round the model, and comes in the way the next part goes on.
        let around = Vec3::new(a.sin(), -a.cos(), 0.0) * round.signum();
        let ahead = if speed.len() > STILL { speed.normalized() } else { (end.target() - end.eye).xy().to3(0.0).normalized() };
        let way = Way::new(begin, begin + around * (gap * 0.3), end.eye - ahead * (gap * 0.3), end.eye);
        let shares = shares(way.all(), seconds, speed.len());
        (0..keys)
            .map(|k| {
                let x = k as f64 / keys as f64;
                let share = shares.get((x * POINTS as f64).round() as usize).copied().unwrap_or(x);
                let eye = way.at(share * way.all());
                // First it looks at the model as high as it is by then, and once its roof is on where the next part does.
                let look = soft((x - 0.6) / 0.4);
                let mm = lens + (lens_of(end.fov) - lens) * soft(x);
                let tall = (hi.z - lo.z) * soft(x * 2.0);
                let model = middle.xy().to3(middle_of(eye, (lo, hi), tall, middle));
                // As far away as it takes to see all of it: a tall one grows out of the picture otherwise.
                let away = model - eye;
                let near = far(&corners(tall, model), away.normalized(), mm) / away.len().max(1e-6);
                let back = away * (1.0 - (1.0 + near.powi(SOON)).powf(1.0 / f64::from(SOON)));
                let eye = eye + back * (1.0 - look);
                let target = model * (1.0 - look) + end.target() * look;
                let d = target - eye;
                let pose = Pose {
                    eye,
                    azimuth: d.x.atan2(d.y),
                    elevation: (-d.z).atan2(d.xy().len()),
                    distance: d.len(),
                    fov: fov_of(mm),
                    roll: end.roll * look,
                    ..Pose::default()
                };
                TourStop3d { seconds: seconds / keys as f64, ..stop_at(&pose) }
            })
            .collect()
    };
    let touches = |stops: &[TourStop3d]| {
        let mut list = stops.to_vec();
        list.push(stop_at(&end));
        Motion::new(&list, false).map_or(usize::MAX, |m| (0..m.stretches()).filter(|i| crossing(&m, *i, solids).is_some()).count())
    };
    ROUND.into_iter().map(make).map(|s| (touches(&s), s)).min_by_key(|s| s.0).map(|s| s.1).unwrap_or_default()
}

/// The rest of a journey from a moment on, as stops about half a second apart, with its cuts.
pub fn goes_on(m: &Motion, from: f64) -> Vec<TourStop3d> {
    const KEY: f64 = 0.5;
    const MOST: usize = 400;
    let mut out: Vec<TourStop3d> = Vec::new();
    for s in m.shots().iter().filter(|s| s.to > from || s.to >= m.duration()) {
        let begin = s.from.max(from);
        let long = (s.to - begin).max(0.1);
        let keys = ((long / KEY).round() as usize).clamp(1, MOST);
        let each = long / keys as f64;
        // At the moment of a cut the next shot shows already.
        let last = if s.to < m.duration() { s.to - 1e-6 } else { s.to };
        let cut = !out.is_empty();
        out.extend((0..=keys).map(|k| TourStop3d {
            seconds: if k == keys { 1.0 } else { each },
            cut: cut && k == 0,
            ..stop_at(&m.at((begin + each * k as f64).min(last)))
        }));
    }
    out
}

#[cfg(test)]
#[path = "overture_tests.rs"]
mod tests;
