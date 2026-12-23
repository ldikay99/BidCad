//! What gets in the way of things that open: a door that hits a wall, a cupboard or another door,
//! one that swings over a stair or stands across the way when it is open, and bedrooms nobody gets
//! out of through a window.
//!
//! Leaves are looked at as the boxes they are ([`bidcad_scene::moving::Swings`]), on their whole way
//! from closed to open. What only touches is no fault: joiners work to the centimetre, plans do not.

use std::cell::OnceCell;

use bidcad_doc::{Category3d, EntityKind, Handle, Model3d, OpeningKind, Shape3d};
use bidcad_geom::{Bounds2, Vec2, point_in_polygon};
use bidcad_scene::moving::{self, MoverKind, Standing, Swings};
use bidcad_scene::tour::{Room, rooms};
use serde_json::{Value, json};

use super::super::super::check::opening_name;
use super::super::super::plan as seen;
use super::super::super::wallpath::WallPath;
use super::{Finding, House, Severity, rings};

/// Steps on the way from closed to open.
const STEPS: usize = 20;
/// Points along a leaf that are looked at, but for the ends.
const POINTS: usize = 14;
/// A door that opens less than this is not one to go through.
const PASSES: f64 = 0.6;
/// Over the floor, metres: rugs and sills are no obstacle.
const LOW: f64 = 0.06;
/// Most leaves of a drawing that are looked at.
const MOST: usize = 4000;
/// Before a door this much has to be free to go through it, metres.
const WAY: f64 = 0.45;
/// The smallest window somebody gets out of, metres and square metres, and the highest sill.
const ESCAPE: (f64, f64, f64, f64) = (0.5, 0.6, 0.53, 1.12);

/// Something that stands in the drawing, metres.
struct Stands<'a> {
    h: Handle,
    name: String,
    stair: bool,
    lo: f64,
    hi: f64,
    b: Bounds2,
    m: &'a Model3d,
    k: f64,
    /// Its outlines from above, once somebody asks: most things are far from any door.
    rings: OnceCell<Vec<Vec<Vec2>>>,
}

impl Stands<'_> {
    fn covers(&self, p: Vec2) -> bool {
        let made = || rings(self.m).into_iter().map(|r| r.into_iter().map(|p| p * self.k).collect()).collect();
        self.b.contains(p) && self.rings.get_or_init(made).iter().filter(|r| point_in_polygon(r, p)).count() % 2 == 1
    }
}

/// An object with what opens in it.
struct Opens<'a> {
    h: Handle,
    m: &'a Model3d,
    swings: Swings,
}

/// A leaf of it: a door by its number, or a part of a cupboard.
struct Leaf<'a> {
    of: &'a Opens<'a>,
    mover: usize,
    opening: Option<usize>,
    /// `door` or `gate`, and empty for what is none.
    thing: &'static str,
    mark: String,
    name: String,
    at: Vec2,
    z: f64,
    level: Option<usize>,
}

fn stands<'a>(h: &House<'a>, k: f64) -> Vec<Stands<'a>> {
    seen_in(h)
        .filter(|(_, m)| match &m.shape {
            Shape3d::Wall { .. } | Shape3d::Stair { .. } => true,
            // People and chairs step aside, curtains give way.
            Shape3d::Component { id, .. } => {
                let class = id.split('.').next().unwrap_or_default();
                !["person", "chair", "stool", "rug", "curtain", "blind", "lamp", "mirror", "painting", "switch", "receptacle"].contains(&class)
            }
            Shape3d::Light { .. }
            | Shape3d::Camera { .. }
            | Shape3d::Tour { .. }
            | Shape3d::Slab { .. }
            | Shape3d::Roof { .. }
            | Shape3d::Text { .. } => false,
            _ => matches!(
                m.category,
                Category3d::Furniture
                    | Category3d::Appliance
                    | Category3d::Fixture
                    | Category3d::Structure
                    | Category3d::Railing
                    | Category3d::Generic
            ),
        })
        .filter_map(|(handle, m)| {
            let ((lo, hi), b) = (seen::box_of(m), seen::bounds2(m));
            let ok = lo.is_finite() && hi.is_finite() && (hi - lo).len() * k < 500.0;
            ok.then(|| Stands {
                h: handle,
                name: named(m),
                stair: matches!(m.shape, Shape3d::Stair { .. }),
                lo: lo.z * k,
                hi: hi.z * k,
                b: Bounds2 { min: b.min * k, max: b.max * k },
                m,
                k,
                rings: OnceCell::new(),
            })
        })
        .collect()
}

fn named(m: &Model3d) -> String {
    if m.name.is_empty() { m.shape.type_name().to_string() } else { m.name.clone() }
}

/// Points along the middle of a leaf from its hinge to its free end, but for both ends.
fn along(s: &Standing) -> Vec<Vec2> {
    let n = s.outline.len();
    let sides = || s.outline.iter().zip(s.outline.iter().cycle().skip(1)).take(n);
    let Some((a, b)) = sides().max_by(|x, y| x.0.dist(*x.1).total_cmp(&y.0.dist(*y.1))) else { return Vec::new() };
    let (dir, long) = ((*b - *a).normalized(), a.dist(*b));
    let across = s.outline.iter().map(|p| (*p - *a).dot(dir.perp())).fold((0.0f64, 0.0f64), |(l, h), v| (l.min(v), h.max(v)));
    let middle = *a + dir.perp() * ((across.0 + across.1) * 0.5);
    if long < 0.15 {
        return Vec::new();
    }
    let inset = 0.05f64.min(long * 0.1);
    (0..=POINTS).map(|i| middle + dir * (inset + (long - 2.0 * inset) * i as f64 / POINTS as f64)).collect()
}

/// The shares of all movers with one of them open so far.
fn with(o: &Opens, mover: usize, share: f64) -> Vec<f64> {
    let closed = vec![0.0; o.swings.movers.len()];
    let mut to = moving::ask(&o.swings.movers, &closed, mover, share);
    // Its companions are out of the way, or on their own business.
    to.iter_mut().enumerate().filter(|(i, _)| *i != mover).for_each(|(_, s)| *s = 0.0);
    to
}

/// Where a point is seen from the opening of the leaf: along the wall and across it, metres.
fn seen_from(o: &Opens, opening: usize, k: f64, p: Vec2) -> Option<(f64, f64, f64, f64)> {
    let Shape3d::Wall { path, closed, thickness, openings, .. } = &o.m.shape else { return None };
    let x = openings.get(opening)?;
    let (at, dir) = WallPath::new(path, *closed).at(x.offset + x.width / 2.0)?;
    let there = |v: Vec2| o.m.placement.apply(v.to3(0.0)).xy() * k;
    let (at, dir) = (there(at), (there(at + dir) - there(at)).normalized());
    let q = p - at;
    Some((q.dot(dir), q.dot(dir.perp()), x.width * k, thickness * k))
}

/// Whether the leaves of an opening stay in the plane of their wall.
fn slides(m: &Model3d, opening: usize) -> bool {
    use OpeningKind as K;
    let Shape3d::Wall { openings, .. } = &m.shape else { return false };
    openings.get(opening).is_some_and(|x| matches!(x.kind, K::SlidingDoor | K::WallSlidingDoor | K::BypassDoor | K::GlassSlider))
}

/// How far one leaf opens before it meets something, and what that is.
fn stopped<'s, 'a>(o: &Opens, mover: usize, opening: Option<usize>, all: &'s [Stands<'a>], k: f64) -> Option<(f64, &'s Stands<'a>)> {
    let near: Vec<&'s Stands<'a>> = {
        let open = o.swings.at(&with(o, mover, 1.0), mover);
        let closed = o.swings.at(&with(o, mover, 0.0), mover);
        let points: Vec<Vec2> = open.iter().chain(&closed).flat_map(|s| s.outline.iter().copied()).collect();
        let middle = points.iter().fold(Vec2::ZERO, |a, b| a + *b) * (1.0 / points.len().max(1) as f64);
        let far = points.iter().map(|p| p.dist(middle)).fold(0.0, f64::max) * 1.5;
        let reach = Vec2::new(far, far);
        let (lo, hi) = (middle - reach, middle + reach);
        all.iter().filter(|s| s.b.min.x < hi.x && s.b.max.x > lo.x && s.b.min.y < hi.y && s.b.max.y > lo.y).collect()
    };
    if near.is_empty() {
        return None;
    }
    let sliding = opening.is_some_and(|i| slides(o.m, i));
    // What it stands in when it is closed is a matter of the plan, not of the way it opens.
    let hits = |share: f64| -> Vec<&'s Stands<'a>> {
        let mut out: Vec<&'s Stands<'a>> = Vec::new();
        for s in o.swings.at(&with(o, mover, share), mover) {
            for p in along(&s) {
                let own = opening.and_then(|i| seen_from(o, i, k, p));
                // One that slides goes into its own wall, or along it.
                let within = own.is_some_and(|(a, b, w, t)| (sliding || a.abs() < w / 2.0 + 0.05) && b.abs() < t / 2.0 + 0.07);
                for x in &near {
                    let own = x.h == o.h && (opening.is_none() || within);
                    if !own && !x.stair && x.hi > s.low + LOW && x.lo < s.high - LOW && x.covers(p) && !out.iter().any(|y| y.h == x.h) {
                        out.push(x);
                    }
                }
            }
        }
        out
    };
    let before: Vec<Handle> = hits(0.0).iter().map(|x| x.h).collect();
    (1..=STEPS).find_map(|i| {
        let share = i as f64 / STEPS as f64;
        hits(share).into_iter().find(|x| !before.contains(&x.h)).map(|x| (share, x))
    })
}

/// Another way to hang the door that has none of the trouble: its words, and what to change.
fn better(o: &Opens, opening: usize, k: f64, fine: impl Fn(&Opens, usize) -> bool) -> Option<(&'static str, Value)> {
    let Shape3d::Wall { openings, .. } = &o.m.shape else { return None };
    let x = openings.get(opening)?;
    let two = matches!(x.kind, OpeningKind::DoubleDoor);
    let ways: [(&'static str, bool, bool, bool); 4] =
        [("other-side", false, true, false), ("other-hand", true, false, false), ("both", true, true, false), ("sliding", false, false, true)];
    for (word, hinge, swing, slides) in ways {
        // Leaves on both sides: the other hand changes nothing.
        if (hinge && two) || (slides && !matches!(x.kind, OpeningKind::Door | OpeningKind::SwingDoor)) {
            continue;
        }
        let mut m = o.m.clone();
        let Shape3d::Wall { openings, .. } = &mut m.shape else { continue };
        let Some(y) = openings.get_mut(opening) else { continue };
        y.hinge_end ^= hinge;
        y.swing_right ^= swing;
        if slides {
            y.kind = OpeningKind::SlidingDoor;
        }
        let Some(swings) = Swings::of(&m, k) else { continue };
        let changed = Opens { h: o.h, m: &m, swings };
        if slides || changed.swings.movers.iter().enumerate().filter(|(_, v)| v.of as usize == opening).all(|(i, _)| fine(&changed, i)) {
            let mut p = json!({ "wall": o.h.hex(), "index": opening });
            let mut put = |key: &str, v: Value| p.as_object_mut().map(|p| p.insert(key.into(), v));
            if slides {
                put("kind", json!("slidingDoor"));
            }
            if hinge {
                put("flipHinge", json!(true));
            }
            if swing {
                put("flipSwing", json!(true));
            }
            return Some((word, p));
        }
    }
    None
}

fn suggestion(word: Option<&str>) -> &'static str {
    match word {
        Some("other-side") => "Let it open to the other side.",
        Some("other-hand") => "Hang it on the other side of the opening.",
        Some("both") => "Hang it on the other side of the opening and let it open to the other side.",
        Some("sliding") => "Take a sliding door.",
        _ => "Move the door or what is in its way.",
    }
}

pub(super) fn check(h: &House, out: &mut Vec<Finding>) {
    let k = 1.0 / h.u;
    let opens: Vec<Opens> = seen_in(h).filter_map(|(handle, m)| Some(Opens { h: handle, m, swings: Swings::of(m, k)? })).collect();
    let all = stands(h, k);
    let mut leaves: Vec<Leaf> = Vec::new();
    for o in &opens {
        for (i, v) in o.swings.movers.iter().enumerate().filter(|(_, v)| v.kind == MoverKind::Leaf) {
            let (opening, thing, mark, name, at, z) = match &o.m.shape {
                Shape3d::Wall { path, closed, openings, .. } => {
                    let Some(x) = openings.get(v.of as usize) else { continue };
                    let Some((at, _)) = WallPath::new(path, *closed).at(x.offset + x.width / 2.0) else { continue };
                    let p = o.m.placement.apply(at.to3(x.sill)) * k;
                    (Some(v.of as usize), opening_name(x), x.mark.clone(), called(x), p.xy(), p.z)
                }
                _ => {
                    let p = o.m.origin() * k;
                    (None, "", String::new(), named(o.m), p.xy(), p.z)
                }
            };
            let level = h.level_at(z * h.u);
            leaves.push(Leaf { of: o, mover: i, opening, thing, mark, name, at, z, level });
        }
        if leaves.len() > MOST {
            break;
        }
    }
    blocked(h, &leaves, &all, k, out);
    stairs(h, &leaves, &all, k, out);
    meet(h, &leaves, k, out);
    ways(h, &leaves, k, out);
    escape(h, k, out);
}

/// The 3D objects one can see.
fn seen_in<'a>(h: &House<'a>) -> impl Iterator<Item = (Handle, &'a Model3d)> {
    let d = h.d;
    let all = d.model.iter().filter(|e| d.is_visible(e));
    all.filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some((e.handle, &**m)) } else { None }).filter(|(_, m)| seen::upright(&m.placement))
}

/// Leaves that hit a wall or furniture on their way.
fn blocked(h: &House, leaves: &[Leaf], all: &[Stands], k: f64, out: &mut Vec<Finding>) {
    let mut told: Vec<(Handle, Option<usize>)> = Vec::new();
    for l in leaves {
        if told.contains(&(l.of.h, l.opening)) {
            continue;
        }
        let Some((share, x)) = stopped(l.of, l.mover, l.opening, all, k) else { continue };
        told.push((l.of.h, l.opening));
        let part = ((share - 1.0 / STEPS as f64).max(0.0) * 100.0).round();
        let fix = l.opening.and_then(|i| better(l.of, i, k, |o, m| stopped(o, m, Some(i), all, k).is_none()));
        let word = fix.as_ref().map(|f| f.0);
        let severity = if l.opening.is_some() && share < PASSES { Severity::Error } else { Severity::Warning };
        let hint = if l.opening.is_some() { suggestion(word) } else { "Move it, or what is in its way." };
        let f = Finding::new(
            "door-blocked",
            severity,
            (l.at * h.u).to3(l.z * h.u),
            format!("{} hits \"{}\" when it is opened: it opens only {part} % of its way.", the(l, true), x.name),
            hint,
        )
        .says("door-blocked", words(l, None, &[("other", json!(x.name)), ("share", json!(part)), ("way", json!(word))]));
        let mut f = f.on(h, l.level).because(key(l), format!("{} {part}", x.h.hex()));
        f.handles = vec![l.of.h, x.h];
        if let Some((_, p)) = fix {
            f = f.fix("opening.edit", p);
        }
        out.push(f);
    }
}

/// Leaves over the steps of a stair: who comes up walks into them, or steps out into nothing.
fn stairs(h: &House, leaves: &[Leaf], all: &[Stands], k: f64, out: &mut Vec<Finding>) {
    let steps: Vec<&Stands> = all.iter().filter(|x| x.stair).collect();
    let over = |o: &Opens, mover: usize, z: f64| {
        steps.iter().copied().find(|x| {
            // A stair that begins or ends on this floor.
            let here = (x.lo - z).abs() < 0.25 || (x.hi - z).abs() < 0.35;
            here && (1..=STEPS).step_by(3).any(|i| {
                let s = o.swings.at(&with(o, mover, i as f64 / STEPS as f64), mover);
                s.iter().any(|s| along(s).into_iter().filter(|p| x.covers(*p)).count() > 2)
            })
        })
    };
    let mut told: Vec<(Handle, Option<usize>)> = Vec::new();
    for l in leaves.iter().filter(|l| l.opening.is_some()) {
        if told.contains(&(l.of.h, l.opening)) {
            continue;
        }
        let Some(x) = over(l.of, l.mover, l.z) else { continue };
        told.push((l.of.h, l.opening));
        let fine = |o: &Opens, m: usize| over(o, m, l.z).is_none() && stopped(o, m, l.opening, all, k).is_none();
        let fix = l.opening.and_then(|i| better(l.of, i, k, fine));
        let word = fix.as_ref().map(|f| f.0);
        let f = Finding::new(
            "door-stair",
            Severity::Error,
            (l.at * h.u).to3(l.z * h.u),
            format!("{} opens over the steps of \"{}\": there is no landing to stand on.", the(l, true), x.name),
            suggestion(word),
        )
        .says("door-stair", words(l, None, &[("other", json!(x.name)), ("way", json!(word))]));
        let mut f = f.on(h, l.level).because(key(l), x.h.hex());
        f.handles = vec![l.of.h, x.h];
        if let Some((_, p)) = fix {
            f = f.fix("opening.edit", p);
        }
        out.push(f);
    }
}

/// Whether two leaves are in each other's way in some position of both.
fn cross(a: (&Opens, usize), b: (&Opens, usize)) -> bool {
    let at = |(o, m): (&Opens, usize), i: usize| o.swings.at(&with(o, m, i as f64 / 5.0), m);
    let (one, two): (Vec<_>, Vec<_>) = ((1..=5).map(|i| at(a, i)).collect(), (1..=5).map(|i| at(b, i)).collect());
    one.iter().any(|x| two.iter().any(|y| x.iter().any(|s| y.iter().any(|t| s.meets(t)))))
}

/// Leaves of two doors that hit each other.
fn meet(h: &House, leaves: &[Leaf], k: f64, out: &mut Vec<Finding>) {
    let long = |l: &Leaf| {
        let open = l.of.swings.at(&with(l.of, l.mover, 1.0), l.mover);
        open.iter().flat_map(|s| &s.outline).map(|p| p.dist(l.at)).fold(0.0, f64::max)
    };
    let reach: Vec<f64> = leaves.iter().map(long).collect();
    let mut told: Vec<[(Handle, Option<usize>); 2]> = Vec::new();
    for (i, (a, ra)) in leaves.iter().zip(&reach).enumerate() {
        for (b, rb) in leaves.iter().zip(&reach).skip(i + 1) {
            let pair = [(a.of.h, a.opening), (b.of.h, b.opening)];
            let one_thing = pair[0] == pair[1];
            if one_thing || (a.opening.is_none() && b.opening.is_none()) || a.at.dist(b.at) > ra + rb || (a.z - b.z).abs() > 1.5 {
                continue;
            }
            if told.contains(&pair) || !cross((a.of, a.mover), (b.of, b.mover)) {
                continue;
            }
            told.push(pair);
            // The first of them is hung otherwise, or the second.
            let fix = a
                .opening
                .and_then(|n| better(a.of, n, k, |x, m| !cross((x, m), (b.of, b.mover))))
                .or_else(|| b.opening.and_then(|n| better(b.of, n, k, |x, m| !cross((x, m), (a.of, a.mover)))));
            let word = fix.as_ref().map(|f| f.0);
            let f = Finding::new(
                "doors-meet",
                Severity::Warning,
                (a.at * h.u).to3(a.z * h.u),
                format!("{} and {} hit each other when both are open.", the(a, true), the(b, false)),
                match word {
                    None => "Hang one of them otherwise, or move it.",
                    w => suggestion(w),
                },
            )
            .says("doors-meet", words(a, Some(b), &[("way", json!(word))]));
            let mut f = f.on(h, a.level).because(format!("{}-{}", key(a), key(b)), "meet");
            f.handles = vec![a.of.h, b.of.h];
            if let Some((_, p)) = fix {
                f = f.fix("opening.edit", p);
            }
            out.push(f);
        }
    }
}

/// Open leaves that stand before another door.
fn ways(h: &House, leaves: &[Leaf], k: f64, out: &mut Vec<Finding>) {
    let across = |s: &[Standing], b: &Leaf| {
        let Some(i) = b.opening else { return false };
        let inside =
            |p: Vec2| seen_from(b.of, i, k, p).is_some_and(|(a, c, w, t)| a.abs() < w / 2.0 - 0.12 && c.abs() < t / 2.0 + WAY && c.abs() > t / 2.0);
        s.iter().any(|s| s.low < b.z + 1.8 && s.high > b.z + 0.1 && along(s).into_iter().filter(|p| inside(*p)).count() > 2)
    };
    let mut told: Vec<[(Handle, Option<usize>); 2]> = Vec::new();
    for a in leaves.iter().filter(|l| l.opening.is_some()) {
        let open = a.of.swings.at(&with(a.of, a.mover, 1.0), a.mover);
        for b in leaves {
            let pair = [(a.of.h, a.opening), (b.of.h, b.opening)];
            let door = |l: &Leaf| match (&l.of.m.shape, l.opening) {
                (Shape3d::Wall { openings, .. }, Some(i)) => openings.get(i).is_some_and(|o| !o.kind.is_window()),
                _ => false,
            };
            if pair[0] == pair[1] || !door(b) || !door(a) || a.at.dist(b.at) > 4.0 || told.contains(&pair) || !across(&open, b) {
                continue;
            }
            // Leaves that hit each other were told already.
            let met = [format!("{}-{}", key(a), key(b)), format!("{}-{}", key(b), key(a))];
            if out.iter().any(|f| f.kind == "doors-meet" && met.contains(&f.about)) {
                continue;
            }
            told.push(pair);
            let fine = |x: &Opens, n: usize| !across(&x.swings.at(&with(x, n, 1.0), n), b);
            let fix = a.opening.and_then(|n| better(a.of, n, k, fine));
            let word = fix.as_ref().map(|f| f.0);
            let f = Finding::new(
                "door-way",
                Severity::Warning,
                (a.at * h.u).to3(a.z * h.u),
                format!("When it is open, {} stands before {}.", the(a, false), the(b, false)),
                suggestion(word),
            )
            .says("door-way", words(a, Some(b), &[("way", json!(word))]));
            let mut f = f.on(h, a.level).because(format!("{}-{}", key(a), key(b)), "way");
            f.handles = vec![a.of.h, b.of.h];
            if let Some((_, p)) = fix {
                f = f.fix("opening.edit", p);
            }
            out.push(f);
        }
    }
}

/// Whether people sleep in a room of this name.
fn bedroom(name: &str) -> bool {
    let n = name.to_lowercase();
    ["bedroom", "dormitorio", "recámara", "recamara", "habitación", "habitacion", "alcoba", "chambre", "schlafzimmer", "camera da letto", "quarto"]
        .iter()
        .any(|w| n.contains(w))
}

/// The width and the height that are free when an opening is all open, metres.
fn free(o: &bidcad_doc::Opening3d, k: f64) -> (f64, f64) {
    use OpeningKind as K;
    let (w, h) = ((o.width * k - 0.1).max(0.0), (o.height * k - 0.1).max(0.0));
    match o.kind {
        K::FixedWindow | K::LouvreWindow | K::AwningWindow | K::HopperWindow => (0.0, 0.0),
        K::SlidingWindow | K::GlassSlider | K::BypassDoor => (w / 2.0, h),
        K::HungWindow => (w, h / 2.0),
        _ => (w, h),
    }
}

/// Bedrooms with windows, none of which lets somebody out.
fn escape(h: &House, k: f64, out: &mut Vec<Finding>) {
    let all = rooms(h.d);
    let bedrooms: Vec<&Room> = all.iter().filter(|r| bedroom(&r.name)).collect();
    if bedrooms.is_empty() {
        return;
    }
    let walls: Vec<(Handle, &Model3d)> = seen_in(h).filter(|(_, m)| matches!(m.shape, Shape3d::Wall { .. })).collect();
    for r in bedrooms {
        // The windows of the room: wall, number, and the largest way out.
        let mut windows: Vec<(Handle, usize, Vec2, f64, f64, f64)> = Vec::new();
        let mut out_of = false;
        for (handle, m) in &walls {
            let Shape3d::Wall { path, closed, thickness, openings, .. } = &m.shape else { continue };
            let w = WallPath::new(path, *closed);
            for (i, o) in openings.iter().enumerate().filter(|(_, o)| o.kind != OpeningKind::Hole) {
                let Some((at, dir)) = w.at(o.offset + o.width / 2.0) else { continue };
                let there = |v: Vec2| m.placement.apply(v.to3(o.sill)) * k;
                let (p, side) = (there(at), (there(at + dir.perp()) - there(at)).xy().normalized() * (thickness * k + 0.2));
                if !(-0.3..2.6).contains(&(p.z - r.z)) {
                    continue;
                }
                let holds = [1.0, -1.0].map(|s| p.xy() + side * s);
                let Some(other) = (match holds.map(|q| r.holds(q)) {
                    [true, false] => Some(holds[1]),
                    [false, true] => Some(holds[0]),
                    _ => None,
                }) else {
                    continue;
                };
                // Out of the house, not into the next room.
                if all.iter().any(|x| x.handle != r.handle && (x.z - r.z).abs() < 0.5 && x.holds(other)) {
                    continue;
                }
                let (wide, high) = free(o, k);
                let sill = p.z - r.z;
                if o.kind.is_window() {
                    windows.push((*handle, i, p.xy(), wide, high, sill));
                    out_of |= wide >= ESCAPE.0 && high >= ESCAPE.1 && wide * high >= ESCAPE.2 && sill <= ESCAPE.3;
                } else {
                    out_of |= wide >= ESCAPE.0;
                }
            }
        }
        if out_of {
            continue;
        }
        let Some((wall, i, at, wide, high, sill)) = windows.into_iter().max_by(|a, b| (a.3 * a.4).total_cmp(&(b.3 * b.4))) else { continue };
        let Some(o) =
            walls.iter().find(|w| w.0 == wall).and_then(|(_, m)| if let Shape3d::Wall { openings, .. } = &m.shape { openings.get(i) } else { None })
        else {
            continue;
        };
        // The same hole with a casement in it may be enough.
        let (w, t) = ((o.width * k - 0.1).max(0.0), (o.height * k - 0.1).max(0.0));
        let casement = w >= ESCAPE.0 && t >= ESCAPE.1 && w * t >= ESCAPE.2 && sill <= ESCAPE.3;
        let name = called(o);
        let f = Finding::new(
            "window-escape",
            Severity::Warning,
            (at * h.u).to3((r.z + sill) * h.u),
            format!(
                "Nobody gets out of \"{}\" through a window: the {name} leaves {wide:.2} x {high:.2} m free, {sill:.2} m over the floor.",
                r.name
            ),
            if casement {
                "Take a window with a leaf that opens all the way."
            } else {
                "Make a window larger or its sill lower, with a leaf that opens all the way."
            },
        )
        .says(
            if casement { "window-escape" } else { "window-escape-small" },
            json!({ "room": r.name, "name": name, "thing": "window", "mark": o.mark, "wide": wide, "high": high, "sill": sill }),
        );
        let mut f = f.on(h, h.level_at(r.z * h.u)).because(r.handle.hex(), format!("{wide:.2} {high:.2} {sill:.2}"));
        f.handles = vec![wall, r.handle];
        if casement {
            f = f.fix("opening.edit", json!({ "wall": wall.hex(), "index": i, "kind": "window" }));
        }
        out.push(f);
    }
}

/// A door as people call it.
fn called(o: &bidcad_doc::Opening3d) -> String {
    if o.mark.is_empty() { opening_name(o).to_string() } else { format!("{} {}", opening_name(o), o.mark) }
}

/// A leaf in a sentence: the door, or the thing by its name.
fn the(l: &Leaf, first: bool) -> String {
    match (l.opening, first) {
        (Some(_), true) => format!("The {}", l.name),
        (Some(_), false) => format!("the {}", l.name),
        (None, _) => format!("\"{}\"", l.name),
    }
}

/// What goes into the sentences of a finding about a leaf, and another one.
fn words(l: &Leaf, other: Option<&Leaf>, more: &[(&str, Value)]) -> Value {
    let mut o = serde_json::Map::new();
    let mut put = |key: &str, v: Value| drop(o.insert(key.to_string(), v));
    put("name", json!(l.name));
    put("thing", json!(l.thing));
    put("mark", json!(l.mark));
    if let Some(b) = other {
        put("other", json!(b.name));
        put("otherThing", json!(b.thing));
        put("otherMark", json!(b.mark));
    }
    more.iter().for_each(|(k, v)| put(k, v.clone()));
    Value::Object(o)
}

/// What a leaf is known by, as long as its object and the number of its door stay.
fn key(l: &Leaf) -> String {
    match l.opening {
        Some(i) => format!("{}/{i}", l.of.h.hex()),
        None => l.of.h.hex(),
    }
}
