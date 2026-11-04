//! Engine hot paths behind the interactive budgets (docs/performance.md, perf/budgets.json):
//! reading a large DXF, building the display list of a 100k-entity drawing at a zoom-extents view
//! (what the canvas tessellates after an open or a zoom band change), and object snap queries on it.
//!
//! The drawings are generated here from a fixed seed; nothing is read from disk. `scripts/perf.sh`
//! runs these and compares each mean with its `bench.<id>.ms` budget.

use std::hint::black_box;

use bidcad_engine::doc::{self as d, Common, Drawing, EntityKind, Space};
use bidcad_engine::geom::{PolyVertex, Vec2, Vec3};
use bidcad_engine::render::{Options, build};
use bidcad_engine::snap;
use criterion::{Criterion, criterion_group, criterion_main};

/// xorshift64*: repeatable without a dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
}

/// `n` mixed entities (lines, circles, arcs, polylines, text) over a square of side `sqrt(n) * 10`.
fn synthetic(n: usize) -> (Drawing, f64) {
    let side = (n as f64).sqrt() * 10.0;
    let mut dr = Drawing::new_imperial();
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    let v3 = |x: f64, y: f64| Vec3::new(x, y, 0.0);
    for i in 0..n {
        let (x, y) = (r.range(0.0, side), r.range(0.0, side));
        let s = r.range(0.5, 8.0);
        let kind = match i % 5 {
            0 => EntityKind::Line(d::Line { a: v3(x, y), b: v3(x + r.range(-s, s), y + r.range(-s, s)) }),
            1 => EntityKind::Circle(d::Circle { center: v3(x, y), radius: s * 0.5 }),
            2 => EntityKind::Arc(d::Arc { center: v3(x, y), radius: s * 0.5, start: r.range(0.0, 3.0), end: r.range(3.2, 6.2) }),
            3 => EntityKind::LwPolyline(d::LwPolyline {
                vertices: (0..6)
                    .map(|k| PolyVertex {
                        p: Vec2::new(x + f64::from(k) * s * 0.3, y + r.range(-s, s) * 0.3),
                        bulge: if k == 2 { 0.4 } else { 0.0 },
                        start_width: 0.0,
                        end_width: 0.0,
                    })
                    .collect(),
                closed: i % 2 == 0,
                const_width: 0.0,
                elevation: 0.0,
                plinegen: false,
            }),
            _ => EntityKind::Text(d::Text {
                insert: v3(x, y),
                align_pt: None,
                height: s * 0.2,
                value: format!("ROOM {i}"),
                rotation: 0.0,
                width_factor: 1.0,
                oblique: 0.0,
                style: "Standard".into(),
                halign: d::HAlign::Left,
                valign: d::VAlign::Baseline,
            }),
        };
        let _ = dr.add(&Space::Model, Common::default(), kind);
    }
    (dr, side)
}

fn bench(c: &mut Criterion) {
    // A drawing whose DXF is about 20 MB (the open budget of plan.md §1).
    let (large, _) = synthetic(90_000);
    let bytes = bidcad_io::write(&large, "perf.dxf").unwrap_or_default();
    eprintln!("dxf_read_large: {:.1} MB, {} entities", bytes.len() as f64 / 1_048_576.0, large.entity_count());
    drop(large);
    c.bench_function("dxf_read_large", |b| {
        b.iter(|| black_box(bidcad_io::read(&bytes, "perf.dxf").map(|d| d.entity_count())));
    });
    drop(bytes);

    let (d, side) = synthetic(100_000);
    // Zoom extents on a 1600 px wide canvas: half a pixel of chord tolerance, as the canvas builds it.
    let px = side / 1600.0;
    let opts = Options { tolerance: px * 0.5, min_dash: px * 2.0, ..Default::default() };
    c.bench_function("render_build_100k", |b| {
        b.iter(|| black_box(build(&d, &Space::Model, &opts).prims.len()));
    });

    let mut r = Rng(42);
    let points: Vec<Vec2> = (0..100).map(|_| Vec2::new(r.range(0.0, side), r.range(0.0, side))).collect();
    let osmode = snap::mode::END | snap::mode::MID | snap::mode::CEN | snap::mode::QUA | snap::mode::INT;
    // Build the spatial index once (opening the drawing does that), then time the queries.
    let _ = snap::osnap(&d, &Space::Model, Vec2::ZERO, 0.2, osmode, None, false);
    c.bench_function("osnap_100k_x100", |b| {
        b.iter(|| black_box(points.iter().filter(|p| snap::osnap(&d, &Space::Model, **p, 0.2, osmode, None, false).is_some()).count()));
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(10).warm_up_time(std::time::Duration::from_secs(1));
    targets = bench
}
criterion_main!(benches);
