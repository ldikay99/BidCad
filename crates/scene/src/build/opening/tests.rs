use super::*;
use crate::build::body::join;
use bidcad_mesh::Op;

const KINDS: [OpeningKind; 22] = [
    OpeningKind::Hole,
    OpeningKind::Door,
    OpeningKind::DoubleDoor,
    OpeningKind::SlidingDoor,
    OpeningKind::GlassSlider,
    OpeningKind::GarageDoor,
    OpeningKind::Window,
    OpeningKind::SlidingWindow,
    OpeningKind::AwningWindow,
    OpeningKind::FixedWindow,
    OpeningKind::SwingDoor,
    OpeningKind::WallSlidingDoor,
    OpeningKind::BypassDoor,
    OpeningKind::FoldingDoor,
    OpeningKind::AccordionDoor,
    OpeningKind::PivotDoor,
    OpeningKind::RollerDoor,
    OpeningKind::Gate,
    OpeningKind::TiltTurnWindow,
    OpeningKind::HopperWindow,
    OpeningKind::HungWindow,
    OpeningKind::LouvreWindow,
];

fn usual(kind: OpeningKind, panels: u32) -> Fill {
    let (w, h) = match kind {
        _ if kind.is_window() => (0.7 * f64::from(panels.max(1)), 1.2),
        OpeningKind::GarageDoor | OpeningKind::RollerDoor => (2.4, 2.2),
        _ => (0.9 * f64::from(panels.clamp(1, 4)), 2.1),
    };
    Fill { kind, w, h, t: 0.15, hinge_end: false, swing_right: false, open: 0.0, each: vec![], panels }
}

#[test]
fn every_solid_is_closed_and_outward_at_any_size() {
    for kind in KINDS {
        for (w, h, t) in [(0.9, 2.1, 0.15), (1.8, 1.2, 0.3), (0.02, 0.02, 0.02), (0.3, 0.2, 0.05), (12.0, 6.0, 1.0), (0.05, 4.0, 0.1)] {
            for (hinge_end, swing_right, open) in
                [(false, false, 0.0), (true, false, 0.4), (false, true, 1.0), (true, true, 0.7), (false, false, -0.6)]
            {
                let f = Fill { w, h, t, hinge_end, swing_right, open, ..usual(kind, 0) };
                let b = fill(&f).unwrap();
                for s in &b.solids {
                    assert!(s.check().is_manifold() && s.volume() > 0.0, "{f:?}: {:?} {}", s.check(), s.volume());
                }
                let names = f.movers().len();
                assert!(b.loose.iter().flat_map(|l| &l.steps).all(|s| (s.mover as usize) < names), "{f:?}");
                assert!(b.loose.iter().all(|l| l.parts.end <= b.parts.len()));
            }
        }
    }
}

#[test]
fn a_closed_door_fits_in_its_opening_and_an_open_one_does_not() {
    let f = usual(OpeningKind::Door, 1);
    let (lo, hi) = fill(&f).unwrap().bounds().unwrap();
    assert!(lo.y > -0.2 && hi.y < 0.2 && lo.z >= 0.0 && hi.z < 2.2, "{lo:?} {hi:?}");
    let (_, hi) = fill(&Fill { open: 1.0, ..f.clone() }).unwrap().bounds().unwrap();
    assert!(hi.y > 0.8, "{hi:?}");
    let (lo, _) = fill(&Fill { open: 1.0, swing_right: true, ..f }).unwrap().bounds().unwrap();
    assert!(lo.y < -0.8);
}

/// Solids of the piece `of` (none: of what stays), without handles and hinges.
fn solids(b: &Body, of: Option<usize>) -> Vec<TriMesh> {
    let mine = |m: &&TriMesh| {
        let n = usize::from(m.part.first().copied().unwrap_or(0));
        b.loose.iter().position(|l| l.parts.contains(&n)) == of && b.parts[n].name != "handle"
    };
    b.solids.iter().filter(mine).cloned().collect()
}

fn bounds(b: &Body, of: usize) -> (Vec3, Vec3) {
    solids(b, Some(of)).iter().filter_map(TriMesh::bounds).reduce(join).unwrap()
}

/// Most of the volume two groups share, cubic metres.
fn shared(a: &[TriMesh], b: &[TriMesh]) -> f64 {
    let mut most = 0.0f64;
    for (p, q) in a.iter().flat_map(|p| b.iter().map(move |q| (p, q))) {
        let ((a, b), (c, d)) = (p.bounds().unwrap(), q.bounds().unwrap());
        let room = (b.x.min(d.x) - a.x.max(c.x)).min(b.y.min(d.y) - a.y.max(c.y)).min(b.z.min(d.z) - a.z.max(c.z));
        if room > 1e-5 {
            most = most.max(bidcad_mesh::boolean(Op::Intersect, p, std::slice::from_ref(q)).map_or(1.0, |m| m.volume()));
        }
    }
    most
}

#[test]
fn leaves_never_cross_each_other_or_their_frame() {
    // Every number of leaves a kind has.
    let most = |k: OpeningKind| if k == OpeningKind::FoldingDoor { &[0, 1, 2, 3, 4, 6, 8][..] } else { &[0, 1, 2, 3, 4] };
    let all = KINDS.into_iter().filter(|k| *k != OpeningKind::Hole).flat_map(|k| most(k).iter().map(move |n| (k, *n)));
    let (mut seen, mut bad) = (std::collections::BTreeSet::new(), Vec::new());
    for (kind, panels) in all {
        let f = usual(kind, panels);
        if !seen.insert((kind as u8, f.count(), f.movers().len())) {
            continue;
        }
        for (k, share) in [0.0, 0.2, 0.5, 0.8, 1.0, -0.4, -1.0].into_iter().enumerate() {
            if share < kind.least_open() {
                continue;
            }
            let f = Fill { open: share, hinge_end: k % 2 == 1, swing_right: k % 3 == 1, ..f.clone() };
            let b = fill(&f).unwrap();
            let rest = solids(&b, None);
            let pieces: Vec<_> = (0..b.loose.len()).map(|i| solids(&b, Some(i))).collect();
            for (i, p) in pieces.iter().enumerate() {
                let hit = shared(p, &rest);
                if hit > 2e-7 {
                    bad.push(format!("{kind:?} of {panels}, {share} open: piece {i} is {:.1} cm3 in its frame", hit * 1e6));
                }
                // Slats lie on each other in their box.
                for (j, q) in pieces.iter().enumerate().skip(i + 1).filter(|_| kind != OpeningKind::RollerDoor) {
                    let hit = shared(p, q);
                    if hit > 2e-7 {
                        bad.push(format!("{kind:?} of {panels}, {share} open: pieces {i} and {j} share {:.1} cm3", hit * 1e6));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} times: {:#?}", bad.len(), bad.iter().take(60).collect::<Vec<_>>());
}

/// Between two groups, along the upright face of one that separates them best, metres.
fn between(a: &[TriMesh], b: &[TriMesh]) -> f64 {
    let faces = |m: &TriMesh| -> Vec<Vec3> {
        let of = |t: &[u32; 3]| {
            let [p, q, r] = t.map(|i| m.points[i as usize]);
            let n = (q - p).cross(r - p);
            (n.len() > 1e-9).then(|| n * (1.0 / n.len())).filter(|n| n.z.abs() < 0.1)
        };
        m.tris.iter().filter_map(of).collect()
    };
    let far = |g: &[TriMesh], n: Vec3| g.iter().flat_map(|m| &m.points).map(|p| p.dot(n)).fold(f64::MIN, f64::max);
    a.iter().chain(b).flat_map(faces).map(|n| (-far(b, n * -1.0) - far(a, n)).max(-far(a, n * -1.0) - far(b, n))).fold(f64::MIN, f64::max)
}

#[test]
fn folded_leaves_stand_beside_each_other_and_do_not_touch() {
    for (panels, w) in [(2, 0.8), (4, 1.6), (6, 2.4), (8, 3.2)] {
        let f = Fill { w, open: 1.0, ..usual(OpeningKind::FoldingDoor, panels) };
        let b = fill(&f).unwrap();
        let leaves: Vec<_> = (0..b.loose.len()).map(|i| solids(&b, Some(i))).collect();
        assert_eq!(leaves.len(), panels as usize);
        let mut at = 0;
        for (n, _) in f.packs() {
            for i in at..at + n as usize - 1 {
                let gap = between(&leaves[i], &leaves[i + 1]);
                assert!((0.004..0.012).contains(&gap), "{panels} leaves, {i} and the next: {:.2} mm", gap * 1e3);
            }
            at += n as usize;
        }
        // A pack takes little of the way through.
        let wide = bounds(&b, 0).1.x.max(bounds(&b, f.packs()[0].0 as usize - 1).1.x);
        assert!(wide < 0.05 + 0.05 * f64::from(f.packs()[0].0), "{panels} leaves: {wide}");
    }
}

fn near(a: Vec3, b: Vec3, by: f64) -> bool {
    (a - b).len() < by
}

/// Where the corners of every kind are when it is closed, half open and open.
#[test]
fn every_kind_moves_as_it_should() {
    let v = Vec3::new;
    let bad = std::cell::RefCell::new(Vec::new());
    let at = |f: &Fill, open: f64, piece: usize| bounds(&fill(&Fill { open, ..f.clone() }).unwrap(), piece);
    let check = |f: &Fill, open: f64, piece: usize, lo: Vec3, hi: Vec3| {
        let b = at(f, open, piece);
        if !(near(b.0, lo, 0.012) && near(b.1, hi, 0.012)) {
            bad.borrow_mut().push(format!("{:?} {open} open, piece {piece}: {b:?}, not {lo:?} {hi:?}", f.kind));
        }
    };
    let half = std::f64::consts::FRAC_1_SQRT_2;
    // A leaf 0.83 wide about the corner of its jamb.
    let f = usual(OpeningKind::Door, 1);
    check(&f, 0.0, 0, v(0.035, 0.035, 0.006), v(0.865, 0.075, 2.065));
    check(&f, 0.5, 0, v(0.032, 0.05, 0.006), v(0.032 + 0.833 * half + 0.028, 0.075 + 0.833 * half, 2.065));
    check(&f, 1.0, 0, v(0.032, 0.078, 0.006), v(0.072, 0.908, 2.065));
    let f = Fill { hinge_end: true, swing_right: true, ..f };
    check(&f, 1.0, 0, v(0.828, -0.908, 0.006), v(0.868, -0.078, 2.065));
    let f = usual(OpeningKind::DoubleDoor, 2);
    check(&f, 0.0, 0, v(0.035, 0.035, 0.006), v(0.897, 0.075, 2.065));
    check(&f, 1.0, 0, v(0.032, 0.078, 0.006), v(0.072, 0.94, 2.065));
    check(&f, 1.0, 1, v(1.728, 0.078, 0.006), v(1.768, 0.94, 2.065));
    // Into the wall, but for a hand's breadth.
    let f = usual(OpeningKind::SlidingDoor, 1);
    check(&f, 0.0, 0, v(0.03, -0.018, 0.006), v(0.87, 0.018, 2.07));
    check(&f, 1.0, 0, v(-0.776, -0.018, 0.006), v(0.064, 0.018, 2.07));
    // Both ways, about a line a little in from its jamb.
    let f = usual(OpeningKind::SwingDoor, 1);
    check(&f, 0.0, 0, v(0.036, -0.02, 0.008), v(0.864, 0.02, 2.064));
    check(&f, 1.0, 0, v(0.066, -0.05, 0.008), v(0.106, 0.778, 2.064));
    check(&f, -1.0, 0, v(0.066, -0.778, 0.008), v(0.106, 0.05, 2.064));
    // Along the face of the wall.
    let f = usual(OpeningKind::WallSlidingDoor, 1);
    check(&f, 0.0, 0, v(-0.05, 0.096, 0.012), v(0.95, 0.132, 2.15));
    check(&f, 0.5, 0, v(-0.525, 0.096, 0.012), v(0.475, 0.132, 2.15));
    check(&f, 1.0, 0, v(-1.0, 0.096, 0.012), v(0.0, 0.132, 2.15));
    // One goes over the other.
    let f = usual(OpeningKind::BypassDoor, 2);
    check(&f, 0.0, 0, v(0.032, 0.003, 0.01), v(0.918, 0.037, 2.05));
    check(&f, 1.0, 0, v(0.882, 0.003, 0.01), v(1.768, 0.037, 2.05));
    check(&f, 1.0, 1, v(0.882, -0.037, 0.01), v(1.768, -0.003, 2.05));
    let f = usual(OpeningKind::FoldingDoor, 2);
    check(&f, 0.0, 0, v(0.037, -0.015, 0.01), v(0.9, 0.015, 2.05));
    let ((a, b), (c, d)) = (at(&f, 1.0, 0), at(&f, 1.0, 1));
    assert!(a.x > 0.03 && b.x < 0.14 && c.x > 0.05 && d.x < 0.24 && b.y > 0.8 && d.y > 0.8 && c.y > -0.12, "{a:?} {b:?} {c:?} {d:?}");
    // The bellows take a fifth of the way when open.
    let f = usual(OpeningKind::AccordionDoor, 0);
    let last = fill(&f).unwrap().loose.len() - 1;
    let (closed, open) = (at(&f, 0.0, last), at(&f, 1.0, last));
    assert!((closed.1.x - 0.864).abs() < 0.012 && open.1.x < 0.25 && (open.0.y - closed.0.y).abs() < 1e-9, "{closed:?} {open:?}");
    let f = usual(OpeningKind::PivotDoor, 1);
    check(&f, 1.0, 0, v(0.136, -0.124, 0.008), v(0.186, 0.702, 2.064));
    // Up, round the bend and under the ceiling.
    let f = usual(OpeningKind::GarageDoor, 0);
    let top = fill(&f).unwrap().loose.len() - 1;
    check(&f, 0.0, 0, v(-0.02, 0.07, 0.002), v(2.42, 0.121, 0.553));
    let (lo, hi) = at(&f, 1.0, top);
    assert!(lo.z > 2.4 && hi.z < 2.6 && lo.y > 1.0, "{lo:?} {hi:?}");
    // The slats end in their box.
    let f = usual(OpeningKind::RollerDoor, 0);
    let b = fill(&Fill { open: 1.0, ..f.clone() }).unwrap();
    let (_, box_) = solids(&b, None).iter().filter_map(TriMesh::bounds).reduce(join).unwrap();
    for i in 0..b.loose.len() {
        let (lo, hi) = bounds(&b, i);
        assert!(hi.z < box_.z && hi.y < box_.y && lo.z > 2.1, "{i}: {lo:?} {hi:?} {box_:?}");
    }
    let f = usual(OpeningKind::Gate, 1);
    check(&f, 1.0, 0, v(0.0, 0.032, 0.05), v(0.04, 0.908, 2.09));
    let f = usual(OpeningKind::Window, 1);
    check(&f, 1.0, 0, v(0.045, 0.046, 0.073), v(0.1, 0.65, 1.152));
    // Below 0 it leans in by a hand's breadth at its head.
    let f = usual(OpeningKind::TiltTurnWindow, 1);
    let (lo, hi) = at(&f, -1.0, 0);
    assert!((0.14..0.26).contains(&(hi.y - 0.043)) && lo.x > 0.04 && hi.x < 0.66, "{lo:?} {hi:?}");
    check(&f, 1.0, 0, v(0.045, 0.046, 0.073), v(0.1, 0.65, 1.152));
    let (lo, hi) = at(&usual(OpeningKind::HopperWindow, 1), 1.0, 0);
    assert!(hi.y > 0.6 && hi.z < 1.05 && lo.z > 0.06, "{lo:?} {hi:?}");
    let (lo, hi) = at(&usual(OpeningKind::AwningWindow, 1), 1.0, 0);
    assert!(hi.y > 0.7 && lo.z > 0.3, "{lo:?} {hi:?}");
    // Each covers the other when it is moved all the way.
    let f = usual(OpeningKind::HungWindow, 2);
    let ((_, low), (up, _)) = (at(&f, 0.0, 0), at(&f, 0.0, 1));
    assert!((low.z - up.z - 0.045).abs() < 1e-9);
    let ((a, b), (c, d)) = (at(&f, 1.0, 0), at(&f, 0.0, 1));
    assert!((a.z - c.z).abs() < 0.004 && (b.z - d.z).abs() < 0.004 && c.y.min(d.y) < a.y);
    let (lo, hi) = at(&usual(OpeningKind::LouvreWindow, 0), 1.0, 3);
    assert!(hi.z - lo.z < 0.04 && hi.y - lo.y > 0.1, "{lo:?} {hi:?}");
    assert!(bad.borrow().is_empty(), "{:#?}", bad.borrow());
}

#[test]
fn moving_parts_keep_what_was_drawn() {
    // From where it is drawn a piece goes to where it would be drawn.
    for kind in KINDS {
        let f = usual(kind, 0);
        let (a, b) = (
            bake(fill(&Fill { open: 0.3, ..f.clone() }).unwrap()).unwrap().mesh,
            bake(fill(&Fill { open: 0.9, ..f.clone() }).unwrap()).unwrap().mesh,
        );
        assert_eq!(a.pieces.len(), b.pieces.len());
        let runs: u32 = a.pieces.iter().flat_map(|p| &p.runs).map(|r| r[1]).sum();
        assert_eq!(runs == 0, matches!(kind, OpeningKind::Hole | OpeningKind::FixedWindow), "{kind:?}");
        for (p, q) in a.pieces.iter().zip(&b.pieces) {
            let m = p.motion(&a.drawn(), &b.drawn());
            assert_eq!(p.runs, q.runs);
            for r in &p.runs {
                for i in r[0]..r[0] + r[1] {
                    let of = |m: &crate::SceneMesh| m.positions[m.indices[i as usize] as usize].map(f64::from);
                    let ([x, y, z], [u, v, w]) = (of(&a), of(&b));
                    let (at, to) = (m.apply(Vec3::new(x, y, z)), Vec3::new(u, v, w));
                    assert!(near(at, to, 1e-5), "{kind:?}: {at:?} {to:?}");
                }
            }
        }
        let whole = a.apart();
        assert_eq!(whole.is_none(), runs == 0);
        if let Some(w) = whole {
            let n = |m: &crate::SceneMesh| m.indices.len();
            assert!(!w.rest.loose() && w.pieces.iter().all(|p| p.1.loose()));
            assert_eq!(n(&w.rest) + w.pieces.iter().map(|p| n(&p.1)).sum::<usize>(), n(&a));
            assert_eq!(w.rest.edges.len() + w.pieces.iter().map(|p| p.1.edges.len()).sum::<usize>(), a.edges.len());
        }
    }
}

#[test]
fn shares_that_cannot_be_are_mended() {
    let f = usual(OpeningKind::DoubleDoor, 2);
    let shares = |f: &Fill| f.movers().iter().map(|m| m.share).collect::<Vec<_>>();
    assert_eq!(shares(&Fill { each: vec![0.0, 1.0], ..f.clone() }), [0.0, 0.0]);
    assert_eq!(shares(&Fill { each: vec![0.0, 1.0], hinge_end: true, ..f.clone() }), [0.0, 1.0]);
    assert_eq!(shares(&Fill { open: 0.1, ..f.clone() }), [0.1, 0.1]);
    assert_eq!(shares(&Fill { each: vec![f64::NAN, 7.0, 1.0, 1.0], ..f }), [0.0, 0.0]);
    assert_eq!(shares(&Fill { open: 1.0, ..usual(OpeningKind::BypassDoor, 3) }), [1.0, 0.0, 0.0]);
    assert_eq!(shares(&Fill { each: vec![0.0, -1.0], ..usual(OpeningKind::BypassDoor, 3) }), [0.0, -1.0, 0.0]);
    assert!(usual(OpeningKind::FixedWindow, 0).movers().is_empty());
}
