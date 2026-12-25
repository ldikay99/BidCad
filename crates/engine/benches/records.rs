//! The history of a drawing with 100,000 objects ([`bidcad_engine::record`]): commands with and
//! without records, so what records cost the person drawing is the difference; and what taking the
//! records costs afterwards, which must follow the size of the step, not that of the drawing.

use std::hint::black_box;

use bidcad_engine::Session;
use bidcad_engine::doc::{Common, Drawing, EntityKind, Line, Space};
use bidcad_engine::geom::Vec3;
use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use serde_json::{Value, json};

const N: usize = 100_000;

fn drawing() -> Drawing {
    let mut d = Drawing::new_imperial();
    for i in 0..N {
        let (x, y) = ((i % 400) as f64 * 3.0, (i / 400) as f64 * 3.0);
        let _ = d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::new(x, y, 0.0), b: Vec3::new(x + 1.0, y + 1.0, 0.0) }));
    }
    d
}

fn session(records: bool) -> Session {
    let mut s = Session::new();
    s.open_drawing(drawing(), "bench", None);
    s.set_records(records);
    // The first digest looks at everything once.
    if records {
        let _ = s.execute("line", &json!({ "points": [[0, 0], [1, 1]] }));
        s.take_records();
    }
    s
}

fn records(c: &mut Criterion) {
    let mut g = c.benchmark_group("records");
    g.sample_size(20);
    let line = ("line", json!({ "points": [[0, 0], [5, 5]] }));
    let thousand: Vec<String> = drawing().model.iter().step_by(97).take(1000).map(|e| e.handle.hex()).collect();
    let shift = ("move", json!({ "handles": thousand, "delta": [0.25, 0.5] }));
    let steps: [(&str, &(&str, Value)); 2] = [("line", &line), ("move_1000", &shift)];
    for (name, (id, p)) in steps {
        for on in [false, true] {
            let mut s = session(on);
            g.bench_function(format!("{name}/{}", if on { "with" } else { "without" }), |b| {
                b.iter_batched(|| (), |()| black_box(s.execute(id, p).is_ok()), BatchSize::PerIteration);
            });
        }
        let mut s = session(true);
        g.bench_function(format!("{name}/take"), |b| {
            b.iter_custom(|n| {
                let mut spent = std::time::Duration::ZERO;
                for _ in 0..n {
                    let _ = s.execute(id, p);
                    let t = std::time::Instant::now();
                    black_box(s.take_records().len());
                    spent += t.elapsed();
                }
                spent
            });
        });
    }
    g.finish();
}

criterion_group!(benches, records);
criterion_main!(benches);
