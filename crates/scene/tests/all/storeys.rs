//! Buildings of several storeys: what is proposed, what is asked, and what is built.

use std::sync::Arc;

use bidcad_doc::{Category3d, Shape3d, Stated3d, StatedBy, Storeys3d};
use bidcad_geom::{Bounds2, Vec2, Vec3};
use bidcad_scene::plan::{Asked, Decision, PlanObject, PlanOptions, PlanResult, RoofChoice, moved_storeys, recognise};

use crate::houses::{self, Def, NEXT, Paper, floor, v};

fn read(plans: &[Def]) -> PlanResult {
    recognise(&Paper::row(plans), &PlanOptions::default())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Bottom and top of an object in metres, and its box in plan.
fn stands(o: &PlanObject) -> (f64, f64, Bounds2) {
    let m = &o.model.placement;
    let mut pts: Vec<Vec3> = Vec::new();
    let (mut low, mut high) = (0.0, 0.0);
    match &o.model.shape {
        Shape3d::Wall { path, thickness, height, .. } => {
            for w in path.windows(2) {
                let n = (w[1].p - w[0].p).normalized().perp() * (thickness / 2.0);
                pts.extend([w[0].p + n, w[0].p - n, w[1].p + n, w[1].p - n].map(|p| p.to3(0.0)));
            }
            high = *height;
        }
        Shape3d::Slab { profile, thickness } => {
            pts.extend(profile.outer.iter().map(|q| q.p.to3(0.0)));
            low = -thickness;
        }
        Shape3d::Stair { width, height, run, .. } => {
            pts.extend([v(0.0, 0.0), v(*width, 0.0), v(*width, *run), v(0.0, *run)].map(|p| p.to3(0.0)));
            high = *height;
        }
        _ => pts.push(Vec3::ZERO),
    }
    let p: Vec<Vec3> = pts.iter().map(|p| m.apply(*p)).collect();
    let z = p[0].z;
    let b = Bounds2::from_points(p.iter().map(|p| p.xy()));
    ((z + low) / 1000.0, (z + high) / 1000.0, Bounds2::new(b.min / 1000.0, b.max / 1000.0))
}

fn named<'a>(r: &'a PlanResult, name: &str) -> Vec<&'a PlanObject> {
    r.objects.iter().filter(|o| o.model.name.starts_with(name)).collect()
}

/// Bottom and top of each, once, from the lowest.
fn heights(l: &[&PlanObject]) -> Vec<(f64, f64)> {
    let mut v: Vec<(i64, i64)> = l.iter().map(|o| stands(o)).map(|(a, b, _)| ((a * 1000.0).round() as i64, (b * 1000.0).round() as i64)).collect();
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|(a, b)| (a as f64 / 1000.0, b as f64 / 1000.0)).collect()
}

/// Every place of the building between the outer faces is closed: at a height where a wall is
/// drawn there is wall, and there is a slab under every room and over it.
fn closed(r: &PlanResult, walls: &[(Vec2, f64, f64)], slabs: &[(Vec2, f64)]) {
    let all: Vec<(f64, f64, Bounds2, &PlanObject)> = r
        .objects
        .iter()
        .map(|o| {
            let (a, b, c) = stands(o);
            (a, b, c, o)
        })
        .collect();
    for (p, from, to) in walls {
        let mut z = from + 0.01;
        while z < *to {
            let hit = all.iter().filter(|(a, b, c, o)| {
                matches!(o.model.shape, Shape3d::Wall { .. }) && o.model.name.starts_with("Wall") && *a < z && *b > z && c.contains(*p)
            });
            let slab = all.iter().any(|(a, b, c, o)| matches!(o.model.shape, Shape3d::Slab { .. }) && *a < z && *b > z && c.contains(*p));
            assert!(hit.count() == 1 || slab, "no wall, or two, at {p:?}, {z:.2} m");
            z += 0.05;
        }
    }
    for (p, top) in slabs {
        let hit = all
            .iter()
            .filter(|(_, b, c, o)| matches!(o.model.category, Category3d::Structure | Category3d::Roof) && (b - top).abs() < 0.03 && c.contains(*p));
        assert_eq!(hit.count(), 1, "no slab, or two, at {p:?}, {top:.2} m");
    }
}

/// Every value and every question says what it rests on, in words and by a code.
fn said(r: &PlanResult) {
    for s in &r.storeys {
        let all = [
            (&s.name.why, &s.name.reasons),
            (&s.order.why, &s.order.reasons),
            (&s.floor.why, &s.floor.reasons),
            (&s.height.why, &s.height.reasons),
            (&s.area.why, &s.area.reasons),
            (&s.used.why, &s.used.reasons),
        ];
        let more = [(&s.repeat.why, &s.repeat.reasons), (&s.align.why, &s.align.reasons)];
        for (why, codes) in all.into_iter().chain(more.into_iter().filter(|_| s.used.value)) {
            assert!(!why.is_empty() && !codes.is_empty() && codes.iter().all(|c| !c.code.is_empty()), "{why:?} {codes:?}");
        }
        assert_eq!(s.parts.why.is_empty(), s.parts.reasons.is_empty());
    }
    for q in &r.questions {
        assert!(q.said.code == format!("storey-{}", q.what.word()) && !q.reasons.is_empty(), "{q:?}");
        assert!(!q.text.is_empty() && !q.why.is_empty() && q.options.iter().all(|o| !o.said.code.is_empty() && !o.text.is_empty()), "{q:?}");
    }
}

fn levels(r: &PlanResult) -> Vec<(&str, f64, f64)> {
    r.levels.iter().map(|l| (l.name.as_str(), l.elevation / 1000.0, l.height / 1000.0)).collect()
}

#[test]
fn two_storeys_need_no_question() {
    let r = read(&houses::two());
    assert_eq!(levels(&r), [("GROUND FLOOR", 0.0, 3.0), ("LEVEL 2", 3.0, 3.0)]);
    assert!(r.questions.is_empty(), "{:#?}", r.questions);
    let s = &r.storeys;
    assert_eq!(s.iter().map(|s| (s.id, s.order.value, s.used.value, s.repeat.value)).collect::<Vec<_>>(), [(1, 0, true, 1), (2, 1, true, 1)]);
    assert_eq!(r.storey_of, [1, 2]);
    // Every value says what it was read from.
    said(&r);
    assert!(s[0].height.why.contains("+3.00") && s[0].height.sure > 0.9, "{:?}", s[0].height);
    assert_eq!(s[1].align.value, Some([v(NEXT * 1000.0, 0.0), v(0.0, 0.0)]));
    let stairs = named(&r, "Stair");
    assert_eq!(heights(&stairs), [(0.0, 3.0)]);
    // The floor over the stair is open.
    let open = r
        .objects
        .iter()
        .filter(|o| o.level == Some(1))
        .filter(|o| matches!(&o.model.shape, Shape3d::Slab { profile, .. } if !profile.holes.is_empty()));
    assert_eq!(open.count(), 2);
}

#[test]
fn one_plan_for_two_storeys() {
    let r = read(&houses::typical());
    let name = "TYPICAL FLOOR, LEVELS 2-3";
    assert_eq!(levels(&r), [("GROUND FLOOR", 0.0, 3.6), (&format!("{name} (2)"), 3.6, 3.0), (&format!("{name} (3)"), 6.6, 3.0)]);
    assert!(r.questions.is_empty(), "{:#?}", r.questions);
    assert_eq!((r.storeys.len(), r.storeys[1].repeat.value), (2, 2));
    assert_eq!(r.storey_of, [1, 2, 2]);
    // The same walls on both, one stair from each storey to the next, and one roof.
    let on = |l: usize| r.objects.iter().filter(|o| o.level == Some(l) && o.model.category == Category3d::Wall).count();
    assert_eq!((on(1), on(1) > 5), (on(2), true));
    assert_eq!(heights(&named(&r, "Stair")), [(0.0, 3.6), (3.6, 6.6)]);
    assert_eq!(heights(&named(&r, "Roof slab")), [(9.35, 9.6)]);
    assert_eq!(heights(&named(&r, "Floor slab")).len(), 3);
    closed(
        &r,
        &[(v(0.1, 1.0), 0.0, 9.35), (v(9.9, 4.5), 0.0, 9.35)],
        &[(v(3.0, 3.0), 0.0), (v(3.0, 3.0), 3.6), (v(3.0, 3.0), 6.6), (v(3.0, 3.0), 9.6)],
    );
}

#[test]
fn a_basement_lies_under_the_ground() {
    let r = read(&houses::basement());
    assert_eq!(levels(&r), [("BASEMENT", -2.8, 2.8), ("GROUND FLOOR", 0.0, 3.0), ("LEVEL 2", 3.0, 3.0)]);
    assert!(r.questions.is_empty(), "{:#?}", r.questions);
    assert_eq!(r.storeys.iter().map(|s| s.order.value).collect::<Vec<_>>(), [-1, 0, 1]);
    assert_eq!(heights(&named(&r, "Stair")), [(-2.8, 0.0), (0.0, 3.0)]);
    closed(&r, &[(v(0.1, 1.0), -2.8, 5.75)], &[(v(3.0, 3.0), -2.8), (v(3.0, 3.0), 0.0), (v(3.0, 3.0), 3.0)]);
    // The camera outside stands at the ground floor's door.
    let c = r.objects[r.scene.camera.unwrap()].model.placement;
    assert!(c.m[2][3] > 0.0 && c.m[1][3] < 0.0, "{c:?}");
}

#[test]
fn split_levels_have_two_floors_in_a_storey() {
    for roof in
        [RoofChoice::Flat { parapet: 0.4 }, RoofChoice::Flat { parapet: 0.0 }, RoofChoice::Gable { angle: 0.4, overhang: 0.5 }, RoofChoice::None]
    {
        let r = recognise(&Paper::row(&houses::split()), &PlanOptions { roof, ..PlanOptions::default() });
        assert_eq!(levels(&r), [("GROUND FLOOR", 0.0, 2.9), ("LEVEL 2", 2.9, 2.9)]);
        assert!(r.questions.is_empty(), "{:#?}", r.questions);
        assert_eq!(r.storeys.iter().map(|s| s.parts.value.iter().map(|p| p.floor).collect::<Vec<_>>()).collect::<Vec<_>>(), [[-1400.0], [1500.0]]);
        // Three half stairs.
        assert_eq!(heights(&named(&r, "Stair")), [(-1.4, 0.0), (0.0, 1.5), (1.5, 2.9)], "{roof:?}");
        let (left, right) = (v(3.0, 3.0), v(9.0, 3.0));
        let mut slabs = vec![(left, 0.0), (right, -1.4), (left, 2.9), (right, 1.5)];
        if matches!(roof, RoofChoice::Flat { .. }) {
            slabs.extend([(left, 5.8), (right, 4.4)]);
        }
        let top = |low: f64| if matches!(roof, RoofChoice::Gable { .. }) { 5.55 } else { low };
        // Outer walls of both halves, beside their lowest slab too: the ground is lower than the floor.
        // And the wall between them, from its lower floor to the higher roof.
        closed(&r, &[(v(0.1, 1.0), -0.25, top(5.55)), (v(11.9, 1.0), -1.65, top(4.15)), (v(6.0, 4.0), -1.4, top(5.55))], &slabs);
        // Rooms are as high as in any other storey.
        let ceilings = heights(&named(&r, "Ceiling"));
        assert_eq!(ceilings.iter().map(|c| c.1).collect::<Vec<_>>(), [1.25, 2.65, 4.15, 5.55]);
        assert_eq!(heights(&named(&r, "Floor F")).iter().map(|c| c.1).collect::<Vec<_>>()[0], -1.4);
        // Doors and windows count from the floor of their room.
        let sills: Vec<f64> = named(&r, "Wall")
            .iter()
            .filter_map(|o| if let Shape3d::Wall { openings, .. } = &o.model.shape { Some((o, openings)) } else { None })
            .flat_map(|(o, l)| l.iter().filter(|x| x.width > 1500.0).map(|x| stands(o).0 + x.sill / 1000.0).collect::<Vec<_>>())
            .collect();
        for want in [0.9, -0.5, 3.8, 2.4] {
            assert!(sills.iter().any(|s| near(*s, want)), "no window at {want}: {sills:?}");
        }
        assert_eq!(sills.len(), 12, "{sills:?}");
    }
}

#[test]
fn what_the_sheet_does_not_say_is_asked() {
    // No titles and no levels: the order and the height.
    let plain = |stair: Option<(usize, &str)>| floor("", &[], ["ROOM A", "ROOM B", "ROOM C"], stair);
    let r = read(&[plain(None), plain(None)]);
    assert_eq!(r.questions.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(), ["order", "height:1"]);
    for q in &r.questions {
        assert!(
            q.said.code == format!("storey-{}", q.what.word()) && !q.reasons.is_empty() && q.options.iter().all(|o| !o.said.code.is_empty()),
            "{q:?}"
        );
        assert!(!q.text.is_empty() && !q.why.is_empty() && q.sure < 0.6 && q.options.len() > 1);
        assert_eq!(q.options.iter().map(|o| o.proposed).collect::<Vec<_>>(), (0..q.options.len()).map(|i| i == 0).collect::<Vec<_>>());
    }
    assert_eq!(r.questions[0].options[1].decision, Decision::Order { storeys: vec![2, 1] });
    // The stair tells which is which.
    let r = read(&[plain(Some((17, "DN"))), plain(Some((17, "UP")))]);
    assert_eq!(r.questions.iter().map(|q| q.what).collect::<Vec<_>>(), [Asked::Height]);
    assert_eq!(r.report.plans.iter().map(|p| p.level).collect::<Vec<_>>(), [Some(1), Some(0)]);
    // And the levels everything.
    let r = read(&[floor("", &["+3.10"], ["A1", "B1", "C1"], None), floor("", &["+0.00"], ["A0", "B0", "C0"], None)]);
    assert!(r.questions.is_empty(), "{:#?}", r.questions);
    assert_eq!(r.levels[1].elevation, 3100.0);
    // Titles that leave a storey out.
    let mut l = houses::two();
    l[1].title = "LEVEL 3".into();
    l[1].texts.retain(|t| !t.1.starts_with('+'));
    let r = read(&l);
    assert_eq!(r.questions.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(), ["repeat:1", "height:1"], "{:#?}", r.questions);
    // Typical, but of how many storeys?
    let mut l = houses::typical();
    l[1].title = "TYPICAL FLOOR".into();
    l[1].texts.retain(|t| t.1 != "+6.60");
    assert_eq!(read(&l).questions.iter().map(|q| q.what).collect::<Vec<_>>(), [Asked::Repeat]);
    // The furniture plan of the same storey.
    let mut l = houses::two();
    l.insert(1, floor("GROUND FLOOR, FURNITURE", &[], ["LIVING ROOM", "KITCHEN", "STUDY"], None));
    let r = read(&l);
    assert_eq!(r.questions.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(), ["used:2"]);
    assert_eq!(r.levels.len(), 2);
    // Walls that have nothing to do with those below.
    let mut l = houses::two();
    l[1].walls = vec![
        houses::WallDef { a: v(0.0, 0.1), b: v(7.0, 0.1), t: 0.2, opens: vec![] },
        houses::WallDef { a: v(0.0, 5.3), b: v(7.0, 5.3), t: 0.2, opens: vec![] },
        houses::WallDef { a: v(0.1, 0.2), b: v(0.1, 5.2), t: 0.2, opens: vec![] },
        houses::WallDef { a: v(6.9, 0.2), b: v(6.9, 5.2), t: 0.2, opens: vec![] },
        houses::WallDef { a: v(3.3, 0.2), b: v(3.3, 5.2), t: 0.1, opens: vec![] },
    ];
    l[1].stairs.clear();
    let r = read(&l);
    assert_eq!(r.questions.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(), ["align:2"], "{:#?}", r.questions);
    assert!(r.questions[0].options.len() > 3);
}

/// What was settled is used as it is; the rest is worked out around it.
#[test]
fn what_is_decided_is_not_guessed_again() {
    let d = Paper::row(&houses::two());
    let first = recognise(&d, &PlanOptions::default());
    let with = |change: &dyn Fn(&mut Storeys3d)| {
        let mut s = Storeys3d { list: first.storeys.clone(), last: 2, ..Storeys3d::default() };
        change(&mut s);
        recognise(&d, &PlanOptions { storeys: Some(Arc::new(s)), ..PlanOptions::default() })
    };
    let same = with(&|_| {});
    assert_eq!((same.levels, same.objects.len()), (first.levels.clone(), first.objects.len()));
    // A height: the floor above follows, whatever is written on it.
    let r = with(&|s| s.list[0].height = Stated3d::decided(3400.0, "said"));
    assert_eq!(levels(&r), [("GROUND FLOOR", 0.0, 3.4), ("LEVEL 2", 3.4, 3.0)]);
    assert_eq!((r.storeys[0].height.by, r.storeys[1].floor.by), (StatedBy::Decided, StatedBy::Plan));
    assert_eq!(heights(&named(&r, "Stair")), [(0.0, 3.4)]);
    // A floor: the height below follows.
    let r = with(&|s| s.list[1].floor = Stated3d::decided(2800.0, "said"));
    assert_eq!(levels(&r)[0].2, 2.8);
    // The ground floor stands higher.
    let r = with(&|s| s.list[0].floor = Stated3d::decided(500.0, "said"));
    assert_eq!(levels(&r), [("GROUND FLOOR", 0.5, 3.0), ("LEVEL 2", 3.5, 3.0)]);
    // One plan more often, another name, another order, not at all.
    let r = with(&|s| {
        s.list[1].repeat = Stated3d::decided(3, "said");
        s.list[1].name = Stated3d::decided("Flats".into(), "said");
    });
    assert_eq!(
        r.levels.iter().map(|l| (l.name.as_str(), l.elevation)).collect::<Vec<_>>()[1..],
        [("Flats (1)", 3000.0), ("Flats (2)", 6000.0), ("Flats (3)", 9000.0)]
    );
    let r = with(&|s| {
        s.list[0].order = Stated3d::decided(1, "said");
        s.list[1].order = Stated3d::decided(0, "said");
        s.list.swap(0, 1);
    });
    assert_eq!(r.levels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["LEVEL 2", "GROUND FLOOR"]);
    let r = with(&|s| s.list[1].used = Stated3d::decided(false, "said"));
    assert_eq!((r.levels.len(), r.storeys.len(), r.storeys[1].used.value), (1, 2, false));
    // Where it stands.
    let r = with(&|s| s.list[1].align = Stated3d::decided(Some([v(20_000.0, 0.0), v(1_500.0, -500.0)]), "said"));
    assert_eq!(r.report.plans[1].moved, v(-18_500.0, -500.0));
    // A storey without a plan is a level with nothing on it.
    let r = with(&|s| {
        let mut x = s.list[1].clone();
        (x.id, x.area, x.align) = (9, Stated3d::decided(None, ""), Stated3d::read(None, 1.0, ""));
        x.name = Stated3d::decided("Attic".into(), "said");
        x.order = Stated3d::decided(2, "said");
        (s.list[0].order.by, s.list[1].order.by) = (StatedBy::Decided, StatedBy::Decided);
        (x.floor.by, x.height.by) = (StatedBy::Plan, StatedBy::Plan);
        s.list.push(x);
    });
    assert_eq!(levels(&r)[2], ("Attic", 6.0, 3.0));
    assert!(r.objects.iter().all(|o| o.level != Some(2)));
}

#[test]
fn hostile_storeys_never_panic() {
    let d = Paper::row(&houses::basement());
    let first = recognise(&d, &PlanOptions::default());
    let odd = [f64::NAN, f64::INFINITY, -1e300, 1e12, -5000.0, 0.0, 1e-9];
    for (k, x) in odd.into_iter().enumerate() {
        let mut list = first.storeys.clone();
        for (i, s) in list.iter_mut().enumerate() {
            s.floor = Stated3d::decided(x, "");
            s.height = Stated3d::decided(odd[(k + i) % odd.len()], "");
            s.order = Stated3d::decided([i32::MIN, i32::MAX, 0][i], "");
            s.repeat = Stated3d::decided([0, 7, u32::MAX][i], "");
            s.align = Stated3d::decided(Some([Vec2::new(x, 0.0), Vec2::ZERO]), "");
            s.parts.value = vec![bidcad_doc::StoreyPart3d { floor: x, rooms: vec![v(3_000.0, 3_000.0), v(x, x)] }];
            s.parts.by = StatedBy::Decided;
            if k % 2 == 0 {
                s.area = Stated3d::decided(Some([Vec2::new(x, x), Vec2::new(-x, 5.0)]), "");
            }
        }
        let raw = Storeys3d { list, last: u32::MAX, ..Storeys3d::default() };
        for s in [raw.clone(), raw.sane()] {
            let r = recognise(&d, &PlanOptions { storeys: Some(Arc::new(s)), ..PlanOptions::default() });
            assert!(r.levels.len() <= 1_000 && r.objects.len() <= 20_000);
        }
    }
}

#[test]
fn storeys_go_with_their_plan() {
    let mut d = Paper::row(&houses::two());
    let r = recognise(&d, &PlanOptions::default());
    let mut s = Storeys3d { list: r.storeys, last: 2, ..Storeys3d::default() };
    assert!(!moved_storeys(&d, &mut s));
    // The upper plan is moved on the sheet.
    let far: Vec<_> = d.model.iter().filter(|e| bidcad_doc::entity_bounds(&d, e, 0).min.x > 15_000.0).map(|e| e.handle).collect();
    let by = bidcad_geom::Mat3::translate(v(3_000.0, 40_000.0));
    for h in far {
        assert!(d.model.modify(h, |e| e.kind.transform(&by)));
    }
    let before = s.clone();
    assert!(moved_storeys(&d, &mut s));
    assert_eq!(s.list[0], before.list[0]);
    assert_eq!(s.list[1].area.value.unwrap()[0], before.list[1].area.value.unwrap()[0] + v(3_000.0, 40_000.0));
    assert_eq!(s.list[1].align.value, Some([v(23_000.0, 40_000.0), v(0.0, 0.0)]));
    let again = recognise(&d, &PlanOptions { storeys: Some(Arc::new(s)), ..PlanOptions::default() });
    assert_eq!(again.levels, r.levels);
}

#[test]
fn a_shaft_goes_through() {
    let mut l = houses::typical();
    for p in &mut l {
        p.texts.iter_mut().filter(|t| t.1 == "STUDY" || t.1 == "BEDROOM 2").for_each(|t| t.1 = "ELEVATOR".into());
    }
    let r = read(&l);
    assert_eq!(r.shafts.iter().map(|s| s.level).collect::<Vec<_>>(), [0, 1, 2]);
    let in_shaft = |o: &&&PlanObject| stands(o).2.contains(v(8.0, 6.2));
    assert_eq!(named(&r, "Floor ELEVATOR").len(), 1, "only at its bottom");
    assert_eq!(named(&r, "Ceiling ELEVATOR").len(), 1, "only at its top");
    let slabs = named(&r, "Floor slab");
    for s in slabs.iter().filter(in_shaft).skip(1) {
        let Shape3d::Slab { profile, .. } = &s.model.shape else { panic!() };
        assert!(profile.holes.len() == 2 || profile.outer.len() > 4, "{:?}", profile.holes.len());
    }
}

fn kept(r: &PlanResult) -> Storeys3d {
    Storeys3d { list: r.storeys.clone(), last: r.storeys.iter().map(|s| s.id).max().unwrap_or(0), ..Storeys3d::default() }
}

fn with(s: Storeys3d) -> PlanOptions {
    PlanOptions { storeys: Some(Arc::new(s)), ..PlanOptions::default() }
}

#[test]
fn what_is_kept_reads_the_same_again() {
    for l in [houses::two(), houses::typical(), houses::basement(), houses::split()] {
        let d = Paper::row(&l);
        let r = recognise(&d, &PlanOptions::default());
        let again = recognise(&d, &with(kept(&r)));
        assert_eq!(r.storeys, again.storeys);
        assert_eq!((&r.levels, &r.storey_of, &r.questions), (&again.levels, &again.storey_of, &again.questions));
        assert_eq!(r.objects, again.objects);
        // The same when all of it is decided.
        let mut s = kept(&r);
        for x in &mut s.list {
            (x.name.by, x.order.by, x.floor.by, x.height.by) = (StatedBy::Decided, StatedBy::Decided, StatedBy::Decided, StatedBy::Decided);
            (x.area.by, x.align.by, x.used.by, x.repeat.by) = (StatedBy::Decided, StatedBy::Decided, StatedBy::Decided, StatedBy::Decided);
        }
        let again = recognise(&d, &with(s));
        assert_eq!((&r.levels, r.objects.len()), (&again.levels, again.objects.len()));
        let twice = recognise(&d, &with(kept(&again)));
        assert_eq!((twice.storeys, twice.objects), (again.storeys, again.objects));
    }
}

#[test]
fn a_storey_stays_where_it_stood_when_the_order_changes() {
    let d = Paper::row(&houses::basement());
    let r = recognise(&d, &PlanOptions::default());
    let mut s = kept(&r);
    let [here, there] = s.list[2].align.value.unwrap();
    s.list[2].align = Stated3d::decided(Some([here, there + v(1_000.0, 0.0)]), "said");
    let moved = |r: &PlanResult, id: u32| r.report.plans.iter().find(|p| p.storey == Some(id)).unwrap().moved;
    let r = recognise(&d, &with(s));
    assert_eq!(moved(&r, 3), v(-2.0 * NEXT * 1000.0 + 1_000.0, 0.0));
    // Level 2 goes under the ground floor.
    let mut s = kept(&r);
    for (id, n) in [(1, -1), (3, 0), (2, 1)] {
        s.list.iter_mut().find(|x| x.id == id).unwrap().order = Stated3d::decided(n, "said");
    }
    let r = recognise(&d, &with(s));
    assert_eq!(r.storeys.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 3, 2]);
    assert_eq!(moved(&r, 3), v(-2.0 * NEXT * 1000.0 + 1_000.0, 0.0));
    assert_eq!(moved(&r, 2), v(-NEXT * 1000.0, 0.0));
    let again = recognise(&d, &with(kept(&r)));
    assert_eq!((again.storeys, again.objects), (r.storeys.clone(), r.objects.clone()));
    // Without the one it stood on it does not move either.
    let mut s = kept(&r);
    s.list[0].used = Stated3d::decided(false, "said");
    let r = recognise(&d, &with(s));
    assert_eq!(r.storeys.iter().filter(|s| s.used.value).map(|s| s.id).collect::<Vec<_>>(), [3, 2]);
    assert_eq!(moved(&r, 3), Vec2::ZERO);
}

#[test]
fn an_area_parts_two_plans_that_are_drawn_close_together() {
    let mut p = Paper::new();
    // Half a metre between them: they look like one building.
    p.plan(v(0.0, 0.0), &Def { title: String::new(), ..houses::two().remove(0) });
    p.plan(v(10.5, 0.0), &Def { title: String::new(), ..houses::two().remove(1) });
    let r = recognise(&p.d, &PlanOptions::default());
    assert_eq!(r.storeys.len(), 1);
    let mut s = kept(&r);
    let area = |x: f64| Stated3d::decided(Some([v(x * 1000.0, -100.0), v((x + 10.1) * 1000.0, 8_100.0)]), "said");
    s.list[0].area = area(-0.1);
    s.list.push(bidcad_doc::Storey3d { id: 2, area: area(10.4), used: Stated3d::decided(true, "said"), ..Default::default() });
    let r = recognise(&p.d, &with(s));
    assert_eq!(levels(&r).iter().map(|l| (l.1, l.2)).collect::<Vec<_>>(), [(0.0, 3.0), (3.0, 3.0)]);
    assert_eq!(r.storeys.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 2]);
    assert!(r.questions.is_empty(), "{:#?}", r.questions);
}
