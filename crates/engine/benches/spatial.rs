//! Spatial index cost on a large drawing: a full build, a pick on an unchanged drawing, and the
//! common interactive case of one edit followed by a pick (incremental rebuild + query).

use std::hint::black_box;

use bidcad_engine::doc::{Circle, Common, Drawing, EntityKind, Line, Space};
use bidcad_engine::geom::{Vec2, Vec3};
use bidcad_engine::{select, spatial};
use criterion::{Criterion, criterion_group, criterion_main};

const N: usize = 100_000;

fn drawing() -> Drawing {
    let mut d = Drawing::new_imperial();
    let side = (N as f64).sqrt().ceil();
    for i in 0..N {
        let (x, y) = ((i as f64 % side) * 3.0, (i as f64 / side).floor() * 3.0);
        let kind = if i % 2 == 0 {
            EntityKind::Line(Line { a: Vec3::new(x, y, 0.0), b: Vec3::new(x + 1.0, y + 1.0, 0.0) })
        } else {
            EntityKind::Circle(Circle { center: Vec3::new(x, y, 0.0), radius: 0.5 })
        };
        let _ = d.add(&Space::Model, Common::default(), kind);
    }
    d
}

fn bench(c: &mut Criterion) {
    let d = drawing();
    c.bench_function("spatial_build_100k", |b| {
        b.iter(|| {
            spatial::clear_cache();
            black_box(spatial::index(&d, &Space::Model).map(|ix| ix.len()))
        });
    });
    spatial::clear_cache();
    let _ = spatial::index(&d, &Space::Model);
    c.bench_function("spatial_pick_100k", |b| {
        b.iter(|| black_box(select::pick(&d, &Space::Model, Vec2::new(450.0, 450.0), 0.5)));
    });
    let mut k = 0.0;
    c.bench_function("spatial_edit_then_pick_100k", |b| {
        b.iter(|| {
            k += 1.0;
            let mut e = d.clone();
            let _ = e.add(&Space::Model, Common::default(), EntityKind::Circle(Circle { center: Vec3::new(-k, 0.0, 0.0), radius: 0.5 }));
            black_box(select::pick(&e, &Space::Model, Vec2::new(-k + 0.5, 0.0), 0.1))
        });
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(20);
    targets = bench
}
criterion_main!(benches);
