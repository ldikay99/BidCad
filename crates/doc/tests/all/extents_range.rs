//! Extents stay finite and inside the safe coordinate range whatever the drawing holds, and new
//! objects beyond that range are refused (QA1-023: `circle 0,0 1e308` froze Zoom Extents).

use bidcad_doc::*;
use bidcad_geom::{MAX_COORD, Vec2, Vec3};

/// A fixed-seed xorshift64* generator: the cases are the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    /// A number chosen to be nasty about half of the time: non-finite, huge, tiny or raw bits.
    fn hostile(&mut self) -> f64 {
        match self.next() % 16 {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => f64::NEG_INFINITY,
            3 => 1e308,
            4 => -1e308,
            5 => MAX_COORD * 1.5,
            6 => f64::from_bits(self.next()),
            7 => 5e-324,
            _ => ((self.next() >> 11) as f64 / (1u64 << 53) as f64) * 2000.0 - 1000.0,
        }
    }
    fn v3(&mut self) -> Vec3 {
        Vec3::new(self.hostile(), self.hostile(), 0.0)
    }
}

fn text(insert: Vec3, height: f64) -> Text {
    Text {
        insert,
        align_pt: None,
        height,
        value: "ROOM".into(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".into(),
        halign: HAlign::Left,
        valign: VAlign::Baseline,
    }
}

fn insert(block: &str, at: Vec3) -> Insert {
    Insert {
        block: block.into(),
        insert: at,
        scale: Vec3::new(1.0, 1.0, 1.0),
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    }
}

fn hostile_kind(r: &mut Rng) -> EntityKind {
    match r.next() % 6 {
        0 => EntityKind::Line(Line { a: r.v3(), b: r.v3() }),
        1 => EntityKind::Circle(Circle { center: r.v3(), radius: r.hostile() }),
        2 => EntityKind::Arc(Arc { center: r.v3(), radius: r.hostile(), start: r.hostile(), end: r.hostile() }),
        3 => EntityKind::Point(Point { p: r.v3(), angle: 0.0 }),
        4 => EntityKind::Text(text(r.v3(), r.hostile())),
        _ => EntityKind::XLine(RayLine { base: r.v3(), dir: Vec3::new(1.0, 0.0, 0.0) }),
    }
}

#[test]
fn extents_of_hostile_drawings_are_finite_and_in_range() {
    let mut r = Rng(0x0E17E);
    for round in 0..400 {
        let mut d = Drawing::new_metric();
        // Pushed straight into the store, as a file reader or an old drawing could hold them.
        let n = 1 + r.next() % 6;
        for i in 0..n {
            d.model.push(Entity::new(Handle(0x100 + round * 16 + i), hostile_kind(&mut r)));
        }
        let rep = d.extents_report(&Space::Model);
        let b = rep.bounds;
        assert!(b.is_empty() || b.is_finite(), "round {round}: {b:?}");
        assert!(b.reach() <= MAX_COORD, "round {round}: {b:?}");
        assert!(b.width().is_finite() && b.height().is_finite() && b.center().is_finite(), "round {round}: {b:?}");
        assert_eq!(d.extents(&Space::Model), b);
        assert!(rep.ignored + rep.clamped <= n as usize);
        // Every object that new objects may become passes or fails the range check without panicking.
        for e in d.model.iter() {
            let reach = d.reach(e);
            assert!(!reach.is_nan());
            assert_eq!(d.check_range(e).is_ok(), reach <= MAX_COORD);
        }
    }
}

#[test]
fn a_far_object_is_clamped_and_a_non_finite_one_left_out() {
    let mut d = Drawing::new_metric();
    d.model.push(Entity::new(Handle(0x100), EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 5.0 })));
    d.model.push(Entity::new(Handle(0x101), EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 1e308 })));
    d.model.push(Entity::new(Handle(0x102), EntityKind::Circle(Circle { center: Vec3::ZERO, radius: f64::INFINITY })));
    let rep = d.extents_report(&Space::Model);
    assert_eq!((rep.clamped, rep.ignored), (1, 1));
    assert_eq!(rep.bounds.min, Vec2::new(-MAX_COORD, -MAX_COORD));
    assert_eq!(rep.bounds.max, Vec2::new(MAX_COORD, MAX_COORD));
    assert_eq!(rep.bounds.width(), 2.0 * MAX_COORD);
    // Without the far ones the extents are the drawing's own.
    let _ = d.remove_entity(Handle(0x101));
    let rep = d.extents_report(&Space::Model);
    assert_eq!((rep.clamped, rep.ignored), (0, 1));
    assert_eq!(rep.bounds.max, Vec2::new(5.0, 5.0));
}

#[test]
fn add_refuses_objects_beyond_the_safe_range_and_changes_nothing() {
    let mut d = Drawing::new_metric();
    let before = d.clone();
    for kind in [
        EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 1e308 }),
        EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(1e308, 1e308, 0.0) }),
        EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(MAX_COORD * 1.01, 0.0, 0.0) }),
        EntityKind::Point(Point { p: Vec3::new(0.0, -2e12, 0.0), angle: 0.0 }),
        EntityKind::XLine(RayLine { base: Vec3::new(5e12, 0.0, 0.0), dir: Vec3::new(1.0, 0.0, 0.0) }),
        EntityKind::Circle(Circle { center: Vec3::ZERO, radius: f64::INFINITY }),
        EntityKind::Text(text(Vec3::ZERO, 1e13)),
    ] {
        let err = d.add(&Space::Model, Common::default(), kind.clone()).unwrap_err();
        assert!(matches!(err, DocError::OutOfRange { .. }), "{kind:?}: {err:?}");
        let msg = err.to_string();
        assert!(msg.contains("±1e12 drawing units") && msg.ends_with("it was not added."), "{msg}");
    }
    assert_eq!(d.model.len(), before.model.len());
    assert_eq!(d.handseed, before.handseed, "no handle was used up");
    let err = d.add(&Space::Model, Common::default(), EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 1e308 })).unwrap_err();
    assert_eq!(err.to_string(), "Coordinates must stay within ±1e12 drawing units (this object would reach 1e308): it was not added.");
    // At the limit itself, and an ordinary object, are fine.
    d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(MAX_COORD, -MAX_COORD, 0.0) })).unwrap();
    d.add(&Space::Model, Common::default(), EntityKind::Circle(Circle { center: Vec3::new(10.0, 0.0, 0.0), radius: 2.0 })).unwrap();
    assert_eq!(d.model.len(), 2);
    // Block references are refused too (the engine restores the whole drawing when a command
    // fails, so ARRAY and BLOCK leave nothing half done); a near one is added.
    let far = Entity::new(Handle(0), EntityKind::Insert(insert("MISSING", Vec3::new(1e300, 0.0, 0.0))));
    assert!(matches!(d.check_range(&far), Err(DocError::OutOfRange { .. })));
    assert!(matches!(d.add(&Space::Model, Common::default(), far.kind), Err(DocError::OutOfRange { .. })));
    assert_eq!(d.model.len(), 2);
    d.add(&Space::Model, Common::default(), EntityKind::Insert(insert("MISSING", Vec3::new(5.0, 5.0, 0.0)))).unwrap();
    assert_eq!(d.model.len(), 3);
}
