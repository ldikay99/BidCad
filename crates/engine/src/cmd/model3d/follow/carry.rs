//! An object of the model that is moved by hand takes its symbol in the plan along, so that both
//! stay one thing: what the plan gives afterwards is where the object is, and nothing is put back.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bidcad_doc::{Entity, EntityKind, Handle, PlanMade3d, Shape3d};
use bidcad_geom::{Mat3, Mat4, Vec2};

use super::{first_reading, first_settings};
use crate::cmd::model3d::{from_plan, plan};
use crate::cmd::modify;
use crate::{Result, Session};

/// The part of a motion that a plan can show: along the floor and about the upright axis.
fn flat(t: &Mat4) -> Option<Mat3> {
    let [x, y, z, w] = t.m;
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let level = near(x[2], 0.0) && near(y[2], 0.0) && near(z[0], 0.0) && near(z[1], 0.0) && near(z[2], 1.0) && near(w[3], 1.0);
    let turns = near(x[0], y[1]) && near(x[1], -y[0]) && near(x[0].hypot(x[1]), 1.0);
    if !(level && turns) {
        return None;
    }
    Some(Mat3 { a: x[0], b: y[0], c: x[1], d: y[1], e: x[3], f: y[3] })
}

/// Words name a room and measures belong to walls: they are not the symbol of an object.
fn symbol(k: &EntityKind) -> bool {
    !matches!(k, EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::Dimension(_) | EntityKind::Model3d(_) | EntityKind::Hatch(_))
}

/// How far the plan of an object's storey is moved to stand where the storey does.
fn lies(s: &Session, m: &PlanMade3d, several: bool) -> Option<Vec2> {
    if !several {
        return Some(Vec2::ZERO);
    }
    let doc = s.state().ok()?.doc.clone();
    let o = first_reading(&doc).or_else(|| first_settings(&doc))?;
    let found = from_plan::recognised(&doc, o, true).0;
    found.report.plans.iter().find(|p| p.level.is_some() && p.level == m.level).map(|p| p.moved)
}

/// The objects `moved` went by `t`: so do their symbols in the plan, and what the plan gave.
pub(crate) fn plan_along(s: &mut Session, moved: &[Handle], t: &Mat4) -> Result<usize> {
    let Some(link) = s.doc()?.scene3d.from_plan.clone().filter(|l| !l.runs.is_empty()) else { return Ok(0) };
    let Some(m) = flat(t) else { return Ok(0) };
    let set: BTreeSet<Handle> = moved.iter().copied().collect();
    // A symbol that stands for several objects goes only with all of them.
    let mut users: BTreeMap<Handle, bool> = BTreeMap::new();
    for x in link.runs.iter().flat_map(|r| &r.made).filter(|x| x.gone.is_none()) {
        for h in x.sources.iter().chain(x.openings.iter().flatten()) {
            *users.entry(*h).or_insert(true) &= set.contains(&x.handle);
        }
    }
    let mut link = Arc::unwrap_or_clone(link);
    let mut done: BTreeSet<Handle> = BTreeSet::new();
    let mut count = 0;
    for r in 0..link.runs.len() {
        let several = link.runs.get(r).is_some_and(|r| r.scene.levels.len() > 1);
        let made: Vec<usize> = link
            .runs
            .get(r)
            .map(|r| r.made.iter().enumerate().filter(|(_, x)| set.contains(&x.handle) && x.base.is_some()).map(|q| q.0).collect())
            .unwrap_or_default();
        for i in made {
            let Some(x) = link.runs.get(r).and_then(|r| r.made.get(i)) else { continue };
            let mine: Vec<Handle> = x.sources.clone();
            let d = s.doc()?;
            let free = |h: &Handle| {
                users.get(h) == Some(&true) && d.entity(*h).is_some_and(|e| symbol(&e.kind) && !d.layer(&e.common.layer).is_some_and(|l| l.locked))
            };
            if mine.is_empty() || !mine.iter().all(free) {
                continue;
            }
            let Some(at) = lies(s, x, several) else { continue };
            let own = Mat3::translate(-at).then_before(m).then_before(Mat3::translate(at));
            let hs: Vec<Handle> = mine.into_iter().filter(|h| done.insert(*h)).collect();
            modify::transform_entities(s, &hs, &own, false)?;
            if let Some(b) = link.runs.get_mut(r).and_then(|r| r.made.get_mut(i)).and_then(|x| x.base.as_mut()) {
                let mut n = (**b).clone();
                // Up and down is of the model alone.
                let mut level = *t;
                level.m[2][3] = 0.0;
                n.placement = level.mul(&n.placement);
                *b = Arc::new(n);
            }
            count += 1;
        }
    }
    if count > 0 {
        s.doc_mut()?.scene3d.from_plan = Some(Arc::new(link));
    }
    Ok(count)
}

/// The stretches of moved walls in the drawing, as bands: from, to, half as wide, and how far beyond its
/// ends.
pub(crate) type Band = (Vec2, Vec2, f64, f64);

fn on_band(p: Vec2, bands: &[Band]) -> bool {
    bands.iter().any(|(a, b, half, more)| {
        let (d, q) = ((*b - *a).normalized(), p - *a);
        d.cross(q).abs() <= *half && q.dot(d) >= -more && q.dot(d) <= a.dist(*b) + more
    })
}

/// The lines of a wall that stays go on to where the moved one is now: along themselves, or, drawn in
/// one with it, across it.
fn follows(e: &mut Entity, at: Vec2, by: Vec2, bands: &[Band]) {
    let on = |v: Vec2| bands.iter().find(|b| on_band(v + at, std::slice::from_ref(*b)));
    match &mut e.kind {
        EntityKind::Line(l) => {
            let u = (l.b - l.a).xy().normalized();
            let d = u * by.dot(u);
            for p in [&mut l.a, &mut l.b].into_iter().filter(|p| on(p.xy()).is_some()) {
                (p.x, p.y) = (p.x + d.x, p.y + d.y);
            }
        }
        EntityKind::LwPolyline(l) => {
            for v in &mut l.vertices {
                if let Some((a, b, ..)) = on(v.p) {
                    let u = (*b - *a).normalized();
                    v.p += by - u * by.dot(u);
                }
            }
        }
        _ => {}
    }
}

/// Walls went by `by` and the ends of the walls joined to them came along (`joined`: how far the
/// first and the last, and where they were): their lines in the plan do the same. `bands`: where the
/// walls were.
pub(crate) fn walls_along(s: &mut Session, moved: &[Handle], by: Vec2, joined: &[(Handle, [Vec2; 2], [Vec2; 2])], bands: &[Band]) -> Result<usize> {
    let Some(link) = s.doc()?.scene3d.from_plan.clone().filter(|l| !l.runs.is_empty()) else { return Ok(0) };
    let is_wall = |x: &PlanMade3d| x.gone.is_none() && x.base.as_ref().is_some_and(|b| matches!(b.shape, Shape3d::Wall { .. }));
    let ours = |h: &Handle| moved.contains(h) || joined.iter().any(|j| j.0 == *h);
    let mut link = Arc::unwrap_or_clone(link);
    let mut count = 0;
    for r in 0..link.runs.len() {
        let Some(run) = link.runs.get(r) else { continue };
        let several = run.scene.levels.len() > 1;
        let walls: Vec<(usize, PlanMade3d)> = run.made.iter().enumerate().filter(|(_, x)| is_wall(x)).map(|(i, x)| (i, x.clone())).collect();
        let levels: Vec<_> = walls.iter().filter(|w| moved.contains(&w.1.handle)).map(|w| w.1.level).collect();
        // Those of the storey; a line that several of them have is of none.
        let walls: Vec<_> = walls.into_iter().filter(|w| levels.contains(&w.1.level)).collect();
        let mut users: BTreeMap<Handle, usize> = BTreeMap::new();
        for h in walls.iter().flat_map(|w| &w.1.sources) {
            *users.entry(*h).or_default() += 1;
        }
        let mut done: BTreeSet<Handle> = BTreeSet::new();
        for (i, x) in walls {
            let Some(at) = lies(s, &x, several) else { continue };
            let whole = moved.contains(&x.handle);
            let own = joined.iter().find(|j| j.0 == x.handle);
            let parts: Vec<(Vec2, Option<(bool, [Vec2; 2])>)> = match own {
                _ if whole => vec![(by, None)],
                Some((_, [a, b], ends)) => vec![(*a, Some((true, *ends))), (*b, Some((false, *ends)))],
                None => Vec::new(),
            };
            let moves = |part: &Option<(bool, [Vec2; 2])>, v: Vec2| match part {
                None => true,
                // The end of a joined wall, where the moved one was.
                Some((first, [p, q])) => (v.dist(*p) <= v.dist(*q)) == *first && on_band(v, bands),
            };
            let holes = x.openings.iter().flatten().filter(|_| whole);
            for h in x.sources.iter().chain(holes).copied() {
                let d = s.doc()?;
                let free = d.entity(h).is_some_and(|e| symbol(&e.kind) && !d.layer(&e.common.layer).is_some_and(|l| l.locked));
                if !free || !done.insert(h) {
                    continue;
                }
                let alone = users.get(&h).is_none_or(|n| *n == 1);
                s.doc_mut()?.modify_entity(h, |e| {
                    if parts.is_empty() || !alone {
                        return follows(e, at, by, bands);
                    }
                    for (d, part) in parts.iter().filter(|p| p.0.len() > 1e-12) {
                        modify::stretch_by(e, &|v| moves(part, v + at), *d);
                    }
                })?;
            }
            if !ours(&x.handle) {
                continue;
            }
            if let Some(b) = link.runs.get_mut(r).and_then(|r| r.made.get_mut(i)).and_then(|x| x.base.as_mut()) {
                let mut n = (**b).clone();
                for (d, part) in parts.iter().filter(|p| p.0.len() > 1e-12) {
                    plan::stretch(&mut n, &|v| moves(part, v), *d);
                }
                *b = Arc::new(n);
            }
            count += 1;
        }
    }
    if count > 0 {
        s.doc_mut()?.scene3d.from_plan = Some(Arc::new(link));
    }
    Ok(count)
}
