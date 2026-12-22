//! Which lamps and windows each part of the scene can see.
//!
//! A house has dozens of lamps, but a point sees those of its own room. The space of the model is
//! divided into cells; the first time light is looked for in one, a few rays from it find out
//! which lamps and windows it sees, and from then on these are chosen most of the time. Every
//! other lamp keeps a small chance, so nothing is lost, only found more rarely.
//!
//! A cell depends only on its place, so it is the same whichever thread or worker makes it.

use std::sync::OnceLock;

use crate::math::V3;

/// Smallest side of a cell, metres, and most cells.
const SIDE: f32 = 1.0;
const MAX_CELLS: f32 = 60_000.0;
/// Rays from a cell to each lamp.
pub const RAYS: u32 = 10;
/// How often a lamp is chosen without looking at what the cell sees.
const BLIND: f32 = 0.05;
/// What a lamp that no ray reached still counts: it may be seen through a gap.
const UNSEEN: f32 = 0.03;
/// Most lights a cell chooses from; the weaker ones are only found blindly.
const NEAR: usize = 24;

/// The chances of one kind of light in a cell.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    /// Lights that matter here, in order, and how much of each is seen, 0..=1.
    near: Vec<(u32, f32)>,
    /// Running sum of every light's chance to be chosen blindly.
    blind: Vec<f32>,
}

impl Choice {
    /// `power` is roughly what each light sends into the cell if nothing is in between, `seen`
    /// finds out which part of it arrives.
    pub fn new(power: &[f32], mut seen: impl FnMut(usize) -> f32) -> Choice {
        let total: f32 = power.iter().sum();
        if !(total > 0.0 && total.is_finite()) {
            return Choice::default();
        }
        let mut near = Vec::new();
        for (i, w) in power.iter().enumerate() {
            if *w > 0.002 * total {
                near.push((i as u32, UNSEEN + (1.0 - UNSEEN) * seen(i).clamp(0.0, 1.0)));
            }
        }
        if near.len() > NEAR {
            let worth = |n: &(u32, f32)| power.get(n.0 as usize).map_or(0.0, |w| w * n.1);
            near.sort_by(|a, b| worth(b).total_cmp(&worth(a)).then(a.0.cmp(&b.0)));
            near.truncate(NEAR);
            near.sort_by_key(|n| n.0);
        }
        let mut sum = 0.0;
        let blind = power
            .iter()
            .map(|w| {
                sum += w / total;
                sum
            })
            .collect();
        Choice { near, blind }
    }

    fn blind(&self, i: usize) -> f32 {
        let before = i.checked_sub(1).and_then(|k| self.blind.get(k)).copied().unwrap_or(0.0);
        self.blind.get(i).map_or(0.0, |s| (s - before).max(0.0))
    }

    /// Position among the lights that matter here.
    fn place(&self, i: usize) -> Option<usize> {
        self.near.binary_search_by_key(&(i as u32), |n| n.0).ok()
    }
}

/// What each light is worth at one point: worked out once, used for all choices made there.
#[derive(Default)]
pub struct Worth {
    /// Of the lights that matter in the cell, or of all without a cell.
    list: Vec<f32>,
    total: f32,
}

impl Worth {
    /// `weight` is roughly the light each of the `count` lights sends to the point.
    pub fn weigh(&mut self, c: Option<&Choice>, count: usize, weight: impl Fn(usize) -> f32) {
        self.list.clear();
        match c {
            Some(c) => self.list.extend(c.near.iter().map(|(i, v)| weight(*i as usize) * v)),
            None => self.list.extend((0..count).map(weight)),
        }
        let total: f32 = self.list.iter().sum();
        self.total = if total > 0.0 && total.is_finite() { total } else { 0.0 };
    }

    /// How much light is expected here in all.
    pub fn total(&self) -> f32 {
        self.total
    }

    fn part(&self, k: Option<usize>) -> f32 {
        if self.total > 0.0 { k.and_then(|k| self.list.get(k)).map_or(0.0, |w| w / self.total) } else { 0.0 }
    }

    /// Choose a light: which, its chance, and a new random number. `c` is the cell of [`Self::weigh`].
    pub fn pick(&self, c: Option<&Choice>, pick: f32) -> Option<(usize, f32, f32)> {
        let Some(c) = c else {
            let (i, again) = walk(&self.list, self.total, pick)?;
            return Some((i, self.part(Some(i)), again));
        };
        let blind = if self.total > 0.0 { BLIND } else { 1.0 };
        let (i, again, near) = if pick < 1.0 - blind {
            let (k, again) = walk(&self.list, self.total, pick / (1.0 - blind))?;
            (c.near.get(k)?.0 as usize, again, self.part(Some(k)))
        } else {
            let at = ((pick - (1.0 - blind)) / blind).clamp(0.0, 0.999_999);
            let i = c.blind.partition_point(|s| *s <= at).min(c.blind.len().checked_sub(1)?);
            let (w, end) = (c.blind(i), c.blind.get(i).copied().unwrap_or(1.0));
            (i, ((at - (end - w)) / w.max(1e-12)).clamp(0.0, 0.999_999), self.part(c.place(i)))
        };
        let chance = (1.0 - blind) * near + blind * c.blind(i);
        (chance > 0.0 && chance.is_finite()).then_some((i, chance, again))
    }

    /// The chance that [`Self::pick`] chooses light `i`.
    pub fn chance(&self, c: Option<&Choice>, i: usize) -> f32 {
        let Some(c) = c else { return self.part(Some(i)) };
        let blind = if self.total > 0.0 { BLIND } else { 1.0 };
        (1.0 - blind) * self.part(c.place(i)) + blind * c.blind(i)
    }
}

/// Which of the weights `pick` falls on, and where in it.
fn walk(list: &[f32], total: f32, pick: f32) -> Option<(usize, f32)> {
    if !(total > 0.0 && total.is_finite()) {
        return None;
    }
    let mut at = pick * total;
    let mut chosen = None;
    for (i, w) in list.iter().enumerate() {
        if *w > 0.0 {
            chosen = Some((i, (at / w).clamp(0.0, 0.999_999)));
            if at < *w {
                break;
            }
            at -= w;
        }
    }
    chosen
}

#[derive(Default)]
pub struct Cell {
    pub lamps: Choice,
    pub windows: Choice,
    /// Share of the sky that is seen, and of the sun.
    pub open: f32,
    pub sunny: f32,
}

/// The cells around the model.
#[derive(Default)]
pub struct Cells {
    low: V3,
    pub side: f32,
    n: [usize; 3],
    list: Vec<OnceLock<Box<Cell>>>,
}

impl Cells {
    pub fn new(low: V3, high: V3) -> Cells {
        let size = high - low;
        if !(size.is_finite() && size.min_part() >= 0.0) {
            return Cells::default();
        }
        let volume = f64::from(size.x + SIDE) * f64::from(size.y + SIDE) * f64::from(size.z + SIDE);
        let side = SIDE.max((volume / f64::from(MAX_CELLS)).cbrt() as f32);
        let n = [size.x, size.y, size.z].map(|s| ((s / side) as usize).min(1 << 16) + 1);
        let Some(count) = n[0].checked_mul(n[1]).and_then(|c| c.checked_mul(n[2])).filter(|c| *c <= 4 * MAX_CELLS as usize) else {
            return Cells::default();
        };
        Cells { low, side, n, list: (0..count).map(|_| OnceLock::new()).collect() }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The cell around a point, made by `make` from its number and lowest corner when it is new.
    pub fn at(&self, p: V3, make: impl FnOnce(u32, V3) -> Cell) -> Option<&Cell> {
        if self.list.is_empty() {
            return None;
        }
        let q = (p - self.low) * (1.0 / self.side);
        if !(q.is_finite() && q.min_part() >= 0.0) {
            return None;
        }
        let [x, y, z] = [q.x as usize, q.y as usize, q.z as usize];
        if x >= self.n[0] || y >= self.n[1] || z >= self.n[2] {
            return None;
        }
        let i = (z * self.n[1] + y) * self.n[0] + x;
        let corner = self.low + V3::from([x as f32, y as f32, z as f32]) * self.side;
        self.list.get(i).map(|c| &**c.get_or_init(|| Box::new(make(i as u32, corner))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chances_add_up_and_match_the_choices() {
        let power = [1.0f32, 4.0, 0.0, 2.0, 1e-6];
        let weight = |i: usize| power[i] * [1.0, 0.0, 1.0, 0.5, 1.0][i];
        let seen = Choice::new(&power, |i| if i == 1 { 1.0 } else { 0.4 });
        let mut worth = Worth::default();
        for c in [None, Some(&seen), Some(&Choice::new(&power, |_| 0.0))] {
            worth.weigh(c, 5, weight);
            let all: f32 = (0..5).map(|i| worth.chance(c, i)).sum();
            assert!((all - 1.0).abs() < 1e-5, "{all}");
            let mut found = [0.0f32; 5];
            for k in 0..20_000 {
                let (i, p, again) = worth.pick(c, (k as f32 + 0.5) / 20_000.0).unwrap();
                assert!((p - worth.chance(c, i)).abs() < 1e-6 && (0.0..1.0).contains(&again));
                found[i] += 1.0 / 20_000.0;
            }
            for (i, f) in found.iter().enumerate() {
                assert!((f - worth.chance(c, i)).abs() < 2e-3, "{i}: {f}");
            }
        }
        // Nothing shines here: any light may still be tried, and nothing breaks.
        worth.weigh(Some(&seen), 5, |_| 0.0);
        assert!(worth.pick(Some(&seen), 0.3).is_some());
        worth.weigh(None, 5, |_| 0.0);
        assert!(worth.pick(None, 0.3).is_none());
        worth.weigh(Some(&Choice::default()), 0, |_| 0.0);
        assert!(worth.pick(Some(&Choice::default()), 0.3).is_none());
    }

    #[test]
    fn of_very_many_lights_the_strongest_are_chosen_and_none_is_lost() {
        let power: Vec<f32> = (0..200).map(|i| if i % 9 == 4 { 5.0 } else { 1.0 }).collect();
        let c = Choice::new(&power, |_| 1.0);
        assert_eq!(c.near.len(), NEAR);
        let mut worth = Worth::default();
        worth.weigh(Some(&c), 200, |i| power[i]);
        let chances: Vec<f32> = (0..200).map(|i| worth.chance(Some(&c), i)).collect();
        assert!((chances.iter().sum::<f32>() - 1.0).abs() < 1e-4 && chances.iter().all(|c| *c > 0.0));
        assert!((0..200).filter(|i| i % 9 == 4).all(|i| chances[i] > 0.04));
    }

    #[test]
    fn cells_are_made_once_and_only_around_the_model() {
        let c = Cells::new(V3::ZERO, V3::splat(3.5));
        let mut made = 0;
        let mut new = |_: u32, _: V3| {
            made += 1;
            Cell::default()
        };
        assert!(c.at(V3::splat(0.5), &mut new).is_some() && c.at(V3::splat(0.9), &mut new).is_some());
        assert!(c.at(V3::splat(3.4), &mut new).is_some());
        for p in [V3::splat(-0.1), V3::splat(4.1), V3::splat(f32::NAN), V3::splat(f32::INFINITY)] {
            assert!(c.at(p, &mut new).is_none());
        }
        assert_eq!(made, 2);
        for far in [f32::NAN, f32::INFINITY, 1e30, -1.0] {
            let c = Cells::new(V3::ZERO, V3::splat(far));
            assert!(c.at(V3::splat(0.5), |_, _| Cell::default()).is_none() || far == 1e30);
        }
    }
}
