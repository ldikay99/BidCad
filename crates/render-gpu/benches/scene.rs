//! The renderer's CPU work on a large drawing (docs/performance.md): the first frame after an
//! open, the frame after drawing one LINE segment, and the longest frame while a new zoom level
//! is rebuilt once the view rests. Native and single-threaded, as the engine worker runs it
//! (set `RAYON_NUM_THREADS=1`: the display-list builder uses every core natively).
//!
//! The drawing is generated from a fixed seed; nothing is read from disk. Uses only the
//! `Scene` API, so the same file measures an earlier renderer for before/after numbers.

use std::hint::black_box;
use std::time::Instant;

use bidcad_engine::doc::{self as d, Common, Drawing, EntityKind, Space};
use bidcad_engine::geom::{PolyVertex, Vec2, Vec3};
use bidcad_engine::{Session, View};
use bidcad_render_gpu::scene::{LAYERS, VIEW_SETTLE_MS};
use bidcad_render_gpu::{Canvas, Scene};
use criterion::{Criterion, criterion_group, criterion_main};
use serde_json::json;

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

/// `n` mixed entities (lines, circles, arcs, polylines, text) over a square of side `sqrt(n) * 10`
/// (the mix of the engine's hot-path benchmark).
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
        // A run of objects drawn one after another on a layer of their own (a layer with few
        // objects, toggled by `scene_layer_toggle_100k`).
        let common = if (FEW_FROM..FEW_FROM + FEW).contains(&i) { Common { layer: "FEW".into(), ..Common::default() } } else { Common::default() };
        let _ = dr.add(&Space::Model, common, kind);
    }
    (dr, side)
}

/// Objects on layer "FEW" and where they start in drawing order.
const FEW: usize = 200;
const FEW_FROM: usize = 50_000;

const ENTITIES: usize = 100_000;

fn session() -> (Session, f64) {
    let (dr, side) = synthetic(ENTITIES);
    let mut s = Session::new();
    s.viewport_px = (1600.0, 900.0);
    s.open_drawing(dr, "bench", None);
    set_view(&mut s, Vec2::new(side * 0.5, side * 0.5), side * 1.05);
    (s, side)
}

fn set_view(s: &mut Session, center: Vec2, height: f64) {
    if let Ok(st) = s.state_mut() {
        st.set_view_quiet(View { center, height });
    }
}

fn scene() -> Scene {
    let mut sc = Scene::new();
    sc.resize(Canvas::new(1600.0, 900.0, 1.0), (1600, 900));
    sc
}

/// A frame whose uploads the (absent) GPU takes.
fn frame(sc: &mut Scene, s: &Session, now: f64, clock: &dyn Fn() -> f64) {
    sc.prepare(s, now, clock);
    for i in 0..LAYERS {
        if sc.pending[i] {
            sc.uploaded(i);
        }
    }
}

/// Frames from a fresh scene until the whole drawing is on screen (one frame for a renderer
/// that builds it at once): the frames, the longest one and when the first one ended (ms).
fn open(s: &Session, clock: &dyn Fn() -> f64) -> (Scene, u32, f64, f64) {
    let mut sc = scene();
    let (t0, mut longest, mut first, mut frames) = (clock(), 0.0f64, 0.0f64, 0u32);
    let mut now = 0.0;
    loop {
        let t = clock();
        frame(&mut sc, s, now, clock);
        let end = clock();
        longest = longest.max(end - t);
        if frames == 0 {
            first = end - t0;
        }
        frames += 1;
        now += 16.0;
        if !sc.rebuilding() || frames > 100_000 {
            return (sc, frames, longest, first);
        }
    }
}

fn bench(c: &mut Criterion) {
    let (mut s, side) = session();
    let start = Instant::now();
    let clock = move || start.elapsed().as_secs_f64() * 1000.0;

    // Open: build and mesh the whole drawing (in slices, drawn as it goes).
    c.bench_function("scene_open_100k", |b| b.iter(|| black_box(open(&s, &clock).0.stats.prims)));
    let (mut sc, frames, longest, first) = open(&s, &clock);
    eprintln!("scene_open_100k: {frames} frames, longest {longest:.1} ms, first frame ends at {first:.1} ms");

    // One LINE segment on the drawing: Enter to the frame that shows it.
    let mut k = 0.0f64;
    c.bench_function("scene_edit_line_100k", |b| {
        b.iter(|| {
            k += 1.0;
            let _ = s.execute("line", &json!({"points": [[k, 0.0], [k, side]]}));
            frame(&mut sc, &s, 0.0, &clock);
            black_box(sc.stats.prims)
        })
    });

    // A layer with few objects changes colour: the change to the frame that shows it.
    let mut color = 1;
    c.bench_function("scene_layer_toggle_100k", |b| {
        b.iter(|| {
            color = if color == 1 { 2 } else { 1 };
            let _ = s.execute("layer.set", &json!({"name": "FEW", "color": color}));
            frame(&mut sc, &s, 0.0, &clock);
            black_box(sc.stats.prims)
        })
    });

    // A new zoom level once the view rests: the longest frame until the new list is on screen
    // (the worker's longest task) and the time to get there.
    let mut longest = 0.0f64;
    let mut total = 0.0f64;
    let mut frames = 0u32;
    for round in 0..4 {
        let h = if round % 2 == 0 { side * 0.2 } else { side * 1.05 };
        set_view(&mut s, Vec2::new(side * 0.4, side * 0.45), h);
        let mut now = 10_000.0 * f64::from(round + 1);
        frame(&mut sc, &s, now, &clock);
        now += VIEW_SETTLE_MS + 1.0;
        let builds = sc.stats.list_builds;
        let t0 = clock();
        loop {
            let t = clock();
            frame(&mut sc, &s, now, &clock);
            longest = longest.max(clock() - t);
            frames += 1;
            now += 16.0;
            if sc.stats.list_builds > builds || frames > 100_000 {
                break;
            }
        }
        total += clock() - t0;
    }
    eprintln!("zoom_rest_100k: longest frame {longest:.1} ms, {:.1} ms to the new list on average, {frames} frames in 4 rests", total / 4.0);
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(10);
    targets = bench
}
criterion_main!(benches);
