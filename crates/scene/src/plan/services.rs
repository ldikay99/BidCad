//! Pipes, ducts and conduits drawn on their own layers.
//!
//! A plan shows where a service runs, not how high: each kind gets a usual height. Pipes and
//! conduits run in the floor and above the ceiling, ducts under it.

use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Shape3d};
use bidcad_geom::{Vec2, Vec3};

use super::{
    LayerRole, Work,
    bands::{self, Search},
    carrier::Carrier,
    emit::Made,
    flatten::Sheet,
};

/// Most runs made.
const MAX_RUNS: usize = 4_000;

struct Kind {
    category: Category3d,
    name: &'static str,
    material: &'static str,
    /// Diameter, or width of a duct drawn as one line.
    size: f64,
    /// Height of its axis: above the floor, or (`from_top`) above the ceiling.
    z: f64,
    from_top: bool,
    duct: bool,
}

fn kind(role: LayerRole) -> Option<Kind> {
    use Category3d as C;
    use LayerRole as L;
    let k = |category, name, material, size, z, from_top, duct| Some(Kind { category, name, material, size, z, from_top, duct });
    match role {
        L::Cold => k(C::ColdWater, "Cold water pipe", "pipe.cold", 0.025, -0.1, false, false),
        L::Hot => k(C::HotWater, "Hot water pipe", "pipe.hot", 0.025, -0.16, false, false),
        L::Drain => k(C::Drainage, "Drain pipe", "pipe.drain", 0.11, -0.45, false, false),
        L::Vent => k(C::Vent, "Vent pipe", "pipe.vent", 0.075, 0.1, true, false),
        L::Gas => k(C::Gas, "Gas pipe", "pipe.gas", 0.027, -0.08, true, false),
        L::Supply => k(C::SupplyAir, "Supply air duct", "duct.supply", 0.2, -0.2, true, true),
        L::Return => k(C::ReturnAir, "Return air duct", "duct.return", 0.25, -0.2, true, true),
        L::Exhaust => k(C::ExhaustAir, "Exhaust duct", "duct.exhaust", 0.125, -0.2, true, true),
        L::Power => k(C::Electrical, "Electrical conduit", "cable.power", 0.02, 0.08, true, false),
        L::Data => k(C::Data, "Data conduit", "cable.data", 0.02, 0.14, true, false),
        _ => None,
    }
}

/// The service runs of a plan, and a line for the report when there are any. `high` is the height
/// of the ceiling at a place.
pub(super) fn runs(s: &Sheet, high: &dyn Fn(Vec2) -> f64, inside: &dyn Fn(Vec2) -> bool, work: &mut Work) -> (Vec<Made>, Option<String>) {
    let mut out: Vec<Made> = Vec::new();
    for role in [
        LayerRole::Cold,
        LayerRole::Hot,
        LayerRole::Drain,
        LayerRole::Vent,
        LayerRole::Gas,
        LayerRole::Supply,
        LayerRole::Return,
        LayerRole::Exhaust,
        LayerRole::Power,
        LayerRole::Data,
    ] {
        let Some(k) = kind(role) else { continue };
        let z = |p: Vec2| if k.from_top { high(p) + k.z } else { k.z };
        let pick = |t| s.role(t) == role;
        let mut lines: Vec<(Vec2, Vec2, u32)> = Vec::new();
        if k.duct {
            // Ducts are drawn with both sides; what is left over are single lines.
            let f = bands::search(s, &Search { pick: &pick, range: [0.08, 1.3], single: None }, work);
            for b in f.bands.iter().filter(|b| b.len() > 0.6 * b.t && inside(b.mid())) {
                let Carrier::Line { .. } = b.c else { continue };
                let (p, q) = (b.c.at(b.s0), b.c.at(b.s1));
                let h = (0.6 * b.t).clamp(0.1, 0.3);
                let shape = Shape3d::Run { path: vec![Vec3::ZERO, (q - p).to3(0.0)], size: Vec2::new(b.t, h), corner: 0.0 };
                out.push(Made::new(k.name, k.category, shape, p.to3(high(p) - h / 2.0 - 0.04), "service runs").of(k.material).from(&b.src));
            }
            for f in f.faces.iter().filter(|f| f.used_len() < 0.2 * f.len() && f.len() > 0.5) {
                lines.push((f.a, f.b, f.src.first().copied().unwrap_or(0)));
            }
        } else {
            lines.extend(s.lines.iter().filter(|l| pick(l.tag) && l.a.dist(l.b) > 0.05).map(|l| (l.a, l.b, l.tag.src)));
        }
        lines.retain(|l| inside(l.0.mid(l.1)));
        lines.truncate(20_000);
        for (path, src) in chains(&lines) {
            let len: f64 = path.windows(2).filter_map(|w| Some(w.first()?.dist(*w.get(1)?))).sum();
            let Some(o) = path.first().copied().filter(|_| len > 0.25 && out.len() < MAX_RUNS) else { continue };
            let p = path.iter().map(|p| (*p - o).to3(0.0)).collect();
            let shape = Shape3d::Run { path: p, size: Vec2::new(k.size, 0.0), corner: k.size };
            out.push(Made::new(k.name, k.category, shape, o.to3(z(o)), "service runs").of(k.material).from(&src));
        }
        // Circles are pipes seen from above: risers through the storey.
        if matches!(role, LayerRole::Drain | LayerRole::Vent) {
            for (c, r, t) in s.circles.iter().filter(|c| pick(c.2) && (0.02..=0.12).contains(&c.1) && inside(c.0)) {
                if out.len() < MAX_RUNS {
                    let shape =
                        Shape3d::Run { path: vec![Vec3::ZERO, Vec3::new(0.0, 0.0, high(*c) + 0.3)], size: Vec2::new(2.0 * r, 0.0), corner: 0.0 };
                    out.push(Made::new(format!("{} riser", k.name), k.category, shape, c.to3(0.0), "service runs").of(k.material).from(&[t.src]));
                }
            }
        }
    }
    let note = (!out.is_empty()).then(|| {
        "Pipes, ducts and conduits have usual heights (water and drains in and under the floor, ducts and gas under the ceiling, conduits above it), because a plan does not show them.".to_string()
    });
    (out, note)
}

/// Lines end to end as polylines.
fn chains(lines: &[(Vec2, Vec2, u32)]) -> Vec<(Vec<Vec2>, Vec<u32>)> {
    let cell = |p: Vec2| ((p.x / 0.005).round() as i64, (p.y / 0.005).round() as i64);
    let mut at: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (i, (a, b, _)) in lines.iter().enumerate() {
        at.entry(cell(*a)).or_default().push(i);
        at.entry(cell(*b)).or_default().push(i);
    }
    let mut used = vec![false; lines.len()];
    let mut out = Vec::new();
    // Start at free ends and branches first, then take the closed ones.
    let ends = |p: Vec2| at.get(&cell(p)).map_or(0, Vec::len) != 2;
    let mut order: Vec<usize> = (0..lines.len()).filter(|i| lines.get(*i).is_some_and(|l| ends(l.0) || ends(l.1))).collect();
    order.extend(0..lines.len());
    for i in order {
        let Some((a, b, s)) = lines.get(i).copied().filter(|_| !used.get(i).copied().unwrap_or(true)) else { continue };
        if let Some(u) = used.get_mut(i) {
            *u = true;
        }
        let (mut path, mut src) = if ends(b) && !ends(a) { (vec![b, a], vec![s]) } else { (vec![a, b], vec![s]) };
        while let Some(tip) = path.last().copied().filter(|p| !ends(*p)) {
            let Some(j) = at.get(&cell(tip)).and_then(|v| v.iter().find(|j| !used.get(**j).copied().unwrap_or(true))).copied() else { break };
            let Some((c, d, s)) = lines.get(j).copied() else { break };
            if let Some(u) = used.get_mut(j) {
                *u = true;
            }
            path.push(if c.dist(tip) <= d.dist(tip) { d } else { c });
            src.push(s);
        }
        src.sort_unstable();
        src.dedup();
        out.push((path, src));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_join_end_to_end_and_stop_at_branches() {
        let v = Vec2::new;
        let l = [
            (v(0.0, 0.0), v(1.0, 0.0), 0),
            (v(2.0, 1.0), v(1.0, 0.0), 1),
            (v(2.0, 1.0), v(3.0, 1.0), 2),
            (v(3.0, 1.0), v(3.0, 2.0), 3),
            (v(3.0, 1.0), v(4.0, 1.0), 4),
        ];
        let mut c: Vec<usize> = chains(&l).iter().map(|c| c.0.len()).collect();
        c.sort_unstable();
        assert_eq!(c, vec![2, 2, 4]);
    }
}
