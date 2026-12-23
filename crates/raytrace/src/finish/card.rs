//! Pictures from kept light on the card: `finish.wgsl` and what it is run with, for whoever drives
//! the card. The numbers of a grade are those of the processor ([`super::Recipe::words`]); here is
//! only which step comes when.

use super::fast::MOST;
use super::maps::{CELL as SMALL, EDGE, FLOODS, GLOWS, RANGE, RINGS, SHARES, reach};
use super::recipe::{HEAD, LIFT, Needs, SIDE, STOPS};

/// The steps of `finish.wgsl`, in the order of their numbers in [`Step`].
pub const ENTRIES: [&str; 8] = ["shrink", "spreads", "blur", "line", "bright", "half", "gather", "finish"];
/// Words of the settings of a step.
pub const SETTINGS: usize = 16;
/// Pixels along the side of a group.
const GROUP: u32 = 8;

/// The kernels, with what they and the processor have to agree on.
pub fn shader() -> String {
    let shares: Vec<String> = SHARES.iter().map(|s| format!("{s:?}")).collect();
    let mut out = format!(
        "const HEAD = {HEAD}u;\nconst SIDE = {SIDE}u;\nconst CELL = {SMALL}u;\nconst LIFT = {LIFT:?};\nconst STOPS = {STOPS:?};\nconst MOST = {MOST:?};\n\
         const DARKEST = {:?};\nconst BRIGHTEST = {:?};\nconst EDGE = {EDGE:?};\nconst GLOWS = {GLOWS:?};\nconst FLOODS = {FLOODS:?};\n\
         const SHARES = array<f32, {RINGS}>({});\n",
        RANGE.0,
        RANGE.1,
        shares.join(", ")
    );
    out.push_str(crate::lean!(include_str!("finish.wgsl")));
    out
}

/// One run of a kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// Which of [`ENTRIES`].
    pub entry: u32,
    pub settings: [u32; SETTINGS],
    /// Groups across and down.
    pub groups: [u32; 2],
}

/// Where everything small about a picture is, in rows of four numbers.
#[derive(Clone, Debug)]
pub struct Plan {
    size: [u32; 2],
    /// Place, width, height: a quarter of the picture; the light around and room to make it.
    small: [u32; 3],
    around: [[u32; 3]; 2],
    rings: Vec<[u32; 3]>,
    /// Rows it needs.
    pub rows: u32,
}

impl Step {
    /// Its entry, its settings and its groups in a row.
    pub fn words(&self) -> [u32; SETTINGS + 3] {
        let mut out = [self.entry; SETTINGS + 3];
        out.iter_mut().skip(1).zip(self.settings.iter().chain(&self.groups)).for_each(|(o, v)| *o = *v);
        out
    }
}

impl Plan {
    pub fn new(width: u32, height: u32) -> Plan {
        let cell = SMALL as u32;
        let (w, h) = (width.max(1).div_ceil(cell), height.max(1).div_ceil(cell));
        let mut rows = 0;
        let mut take = |w: u32, h: u32| {
            let at = rows;
            rows += w * h;
            [at, w, h]
        };
        let small = take(w, h);
        let (aw, ah) = (w.div_ceil(2), h.div_ceil(2));
        let around = [take(aw, ah), take(aw, ah)];
        let (mut rings, mut size) = (Vec::new(), (w, h));
        for _ in 0..RINGS {
            rings.push(take(size.0, size.1));
            size = (size.0.div_ceil(2), size.1.div_ceil(2));
        }
        Plan { size: [width, height], small, around, rings, rows }
    }

    fn step(&self, entry: u32, source: [u32; 3], r: u32, goal: [u32; 3], w: u32) -> Step {
        let s = [self.size[0], self.size[1], 0, 0, source[0], source[1], source[2], r, goal[0], goal[1], goal[2], w, 0, 0, 0, 0];
        Step { entry, settings: s, groups: [goal[1].div_ceil(GROUP), goal[2].div_ceil(GROUP)] }
    }

    /// The first step: the small picture, of the rows from `from` to `to` that `held` first keeps.
    /// `from` begins a cell.
    pub fn shrink(&self, from: u32, to: u32, held: u32) -> Step {
        let cell = SMALL as u32;
        let mut s = self.step(0, [0; 3], 0, self.small, 0);
        (s.settings[2], s.settings[3]) = (from / cell, held);
        s.groups[1] = to.min(self.size[1]).div_ceil(cell).saturating_sub(from / cell).div_ceil(GROUP);
        s
    }

    /// What is made of the small picture, once for a light.
    pub fn maps(&self, needs: Needs) -> Vec<Step> {
        let mut out = Vec::new();
        if needs.around {
            let [a, b] = self.around;
            let r = reach(a[1] as usize, a[2] as usize) as u32;
            out.push(self.step(1, self.small, 0, a, 0));
            for last in [false, true] {
                out.push(self.step(2, a, r, b, 0));
                out.push(self.step(2, b, r, a, 1));
                if !last {
                    out.push(self.step(3, [0; 3], 0, a, 0));
                }
            }
        }
        if let (true, Some(first)) = (needs.glow, self.rings.first()) {
            out.push(self.step(4, self.small, 0, *first, 0));
            for p in self.rings.windows(2) {
                out.push(self.step(5, p[0], 0, p[1], 0));
            }
            for (i, ring) in self.rings.iter().enumerate().rev() {
                out.push(self.step(6, self.rings.get(i + 1).copied().unwrap_or([0; 3]), 0, *ring, i as u32));
            }
        }
        out
    }

    /// The picture, rows from `from` to `to`; `held` is the first row of light on the card. One row
    /// above and below them has to be there too.
    pub fn finish(&self, from: u32, to: u32, held: u32) -> Step {
        let mut s = self.step(7, [0; 3], 0, [0, self.size[0], to.min(self.size[1]).saturating_sub(from)], 0);
        (s.settings[2], s.settings[3]) = (from, held);
        s.settings[12] = self.around[0][0];
        s.settings[13] = self.small[0];
        s.settings[14] = self.rings.first().map_or(0, |r| r[0]);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_stays_in_its_place() {
        for (w, h) in [(1, 1), (7, 3), (1920, 1080), (16384, 8192)] {
            let p = Plan::new(w, h);
            let all = Needs { around: true, small: true, glow: true };
            let steps = [vec![p.shrink(0, h, 0)], p.maps(all), vec![p.finish(0, h, 0)]].concat();
            for s in &steps {
                let [.., x, y, z, _, _, _, _, _] = s.settings;
                assert!((s.entry as usize) < ENTRIES.len() && s.groups[0] > 0 && s.groups[1] > 0);
                assert!(s.entry == 7 || x + y * z <= p.rows, "{w} {h} {s:?}");
                let [.., a, b, c, _, _, _, _, _, _, _, _, _] = s.settings;
                assert!(a + b * c <= p.rows);
            }
            assert!(p.maps(Needs::default()).is_empty());
            // (Where the light itself fits, this does.)
            assert!(w < 100 || p.rows * 16 < w * h * 4, "{w} x {h}: {} rows", p.rows);
        }
    }
}
