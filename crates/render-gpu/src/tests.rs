use bidcad_engine::doc::color::Rgb;
use bidcad_engine::doc::{Handle, Space};
use bidcad_engine::geom::{Bounds2, Vec2};
use bidcad_engine::render::{DPrim, DisplayList, Kind};
use bidcad_engine::{Input, Session, View};
use serde_json::json;

use crate::gpu::{BackendChoice, COMPOSE_SHADER, SHADER};
use crate::mesh::*;
use crate::overlay;
use crate::recovery::{Plan, Recovery};
use crate::scene::*;
use crate::theme::{Rgba, Theme, parse_css_color};
use crate::view::*;

fn list() -> DisplayList {
    let mut l = DisplayList {
        verts: vec![Vec2::new(1e6, 1e6), Vec2::new(1e6 + 1.0, 1e6), Vec2::new(1e6 + 1.0, 1e6 + 1.0), Vec2::new(5.0, 5.0)],
        tris: vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)],
        ..Default::default()
    };
    let p = |kind, start, len, lw| DPrim { handle: Handle(1), color: Rgb(255, 255, 255), aci7: true, lw, transparency: 0, kind, start, len };
    l.prims = vec![p(Kind::Polyline, 0, 3, 0.0), p(Kind::Tris, 0, 3, 0.0), p(Kind::Point, 3, 1, 0.0), p(Kind::Infinite { ray: false }, 0, 2, 0.0)];
    for v in l.verts.clone() {
        l.bounds.add(v);
    }
    l
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

// ---------------- mesh ----------------

#[test]
fn mesh_counts_and_precision() {
    let l = list();
    let origin = Vec2::new(1e6, 1e6);
    let m = build_mesh(&l, origin, Rgb(255, 255, 255), false);
    assert_eq!(m.line_vertices(), 4, "two segments");
    assert_eq!(m.tri_vertices(), 3);
    assert_eq!(m.quad_instances(), 1, "the point marker");
    // First vertex is stored relative to the origin, so it's exactly zero.
    assert_eq!(&m.lines[0..8], &[0u8; 8]);
    // Colour 7 on a white background inverts to black.
    assert_eq!(&m.lines[8..12], &[0, 0, 0, 255]);
    assert_eq!(f32_at(&m.lines, 12), 1.0);
    assert_eq!(VERTEX_SIZE, 12);
    assert_eq!(INSTANCE_SIZE, 28);
}

#[test]
fn large_world_coordinates_keep_sub_unit_precision() {
    // A drawing far from the world origin (surveyed coordinates): 1e7 + 0.001 steps.
    let base = Vec2::new(12_345_678.0, 9_876_543.0);
    let mut l = DisplayList::default();
    for i in 0..4 {
        l.verts.push(base + Vec2::new(f64::from(i) * 0.001, 0.0));
    }
    l.prims.push(DPrim { handle: Handle(1), color: Rgb(1, 2, 3), aci7: false, lw: 0.0, transparency: 0, kind: Kind::Polyline, start: 0, len: 4 });
    l.bounds = Bounds2::from_points(l.verts.iter().copied());
    let origin = choose_origin(&l.bounds, base, 0.01);
    let m = build_mesh(&l, origin, Rgb(0, 0, 0), false);
    // Six vertices (three segments); consecutive ones 0.001 apart, exactly representable
    // relative to a nearby origin (raw f32 world coordinates would round them all together).
    let xs: Vec<f32> = (0..m.line_vertices()).map(|i| f32_at(&m.lines, i * VERTEX_SIZE)).collect();
    for w in xs.windows(2) {
        let d = (w[1] - w[0]).abs();
        assert!(d == 0.0 || (d - 0.001).abs() < 1e-6, "{xs:?}");
    }
    assert!((12_345_678.001f64 as f32 - 12_345_678.0f64 as f32) == 0.0, "f32 alone would lose the step");
}

#[test]
fn lineweights_become_quads() {
    let mut l = list();
    l.prims[0].lw = 0.7;
    let m = build_mesh(&l, Vec2::ZERO, Rgb(0, 0, 0), true);
    assert_eq!(m.line_vertices(), 0);
    assert_eq!(m.quad_instances(), 3);
    assert_eq!(wide_width(0.25, true), None, "thin lineweights stay hairlines");
    assert_eq!(wide_width(0.7, false), None);
    assert_eq!(wide_width(f32::NAN, true), None);
    assert_eq!(wide_width(100.0, true), Some(12.0), "clamped");
}

#[test]
fn transparent_objects_get_premultiplied_alpha() {
    let mut l = list();
    for p in &mut l.prims {
        p.transparency = 50;
    }
    let m = build_mesh(&l, Vec2::ZERO, Rgb(0, 0, 0), false);
    assert_eq!(&m.lines[8..12], &[128, 128, 128, 128]);
    assert_eq!(&m.tris[8..12], &[128, 128, 128, 128]);
    l.prims[1].kind = Kind::Mask;
    let m = build_mesh(&l, Vec2::ZERO, Rgb(10, 20, 30), false);
    assert_eq!(&m.tris[8..12], &[10, 20, 30, 255], "a wipeout's mask stays opaque");
    assert_eq!(premultiplied(Rgb(255, 0, 0), 255), [255, 0, 0, 255]);
}

#[test]
fn wipeout_masks_start_a_draw_order_group() {
    let mut l = list();
    l.prims[1].kind = Kind::Mask;
    let bg = Rgb(10, 20, 30);
    let m = build_mesh(&l, Vec2::ZERO, bg, false);
    // The polyline's two segments come before the mask; the point marker after it.
    assert_eq!(m.breaks, vec![[0, 4, 0]]);
    assert_eq!(m.tri_vertices(), 3);
    assert_eq!(&m.tris[8..12], &[10, 20, 30, 255], "the mask takes the background colour");
    assert_eq!(m.quad_instances(), 1);
}

#[test]
fn highlight_dashes_run_on_along_each_polyline() {
    let l = list();
    let m = build_highlight_mesh(&l, &[0, 2], Vec2::new(1e6, 1e6), [1, 2, 3, 255], 1.5, true);
    assert_eq!(m.quad_instances(), 3);
    let start = |i: usize| f32_at(&m.quads, i * INSTANCE_SIZE + 24);
    assert_eq!([start(0), start(1), start(2)], [0.0, 1.0, 0.0]);
    assert!(m.lines.is_empty() && m.tris.is_empty());
}

#[test]
fn highlight_fills_fills_and_outlines_wipeouts() {
    let mut l = list();
    let m = build_highlight_mesh(&l, &[1], Vec2::ZERO, [1, 2, 3, 255], 1.5, false);
    assert_eq!((m.tri_vertices(), m.quad_instances()), (3, 0));
    assert_eq!(&m.tris[8..12], &[1, 1, 2, 128], "see-through highlight colour (premultiplied)");
    let m = build_highlight_mesh(&l, &[1], Vec2::ZERO, [1, 2, 3, 255], 1.5, true);
    assert_eq!((m.tri_vertices(), m.quad_instances()), (0, 3));
    let mut runs = [0, 1, 2].map(|i| f32_at(&m.quads, i * INSTANCE_SIZE + 24));
    runs.sort_by(f32::total_cmp);
    assert!(runs[0] == 0.0 && runs[1] > 0.9 && runs[2] > runs[1] + 0.9, "{runs:?}");
    l.prims[1].kind = Kind::Mask;
    let m = build_highlight_mesh(&l, &[1], Vec2::ZERO, [1, 2, 3, 255], 1.5, false);
    assert_eq!((m.tri_vertices(), m.quad_instances()), (0, 3), "a wipeout is outlined, never filled");
}

#[test]
fn rebuilding_dashed_fill_highlights_keeps_the_same_gpu_dash_positions() {
    let l = list();
    let expected = build_highlight_mesh(&l, &[1], Vec2::ZERO, [1, 2, 3, 255], 1.5, true);
    assert_eq!(expected.quad_instances(), 3);
    for _ in 0..64 {
        assert_eq!(build_highlight_mesh(&l, &[1], Vec2::ZERO, [1, 2, 3, 255], 1.5, true).quads, expected.quads);
    }
}

#[test]
fn origin_follows_deep_zoom() {
    let b = Bounds2::new(Vec2::new(0.0, 0.0), Vec2::new(1e6, 1e6));
    assert_eq!(choose_origin(&b, Vec2::new(10.0, 10.0), 1e5), b.center());
    let o = choose_origin(&b, Vec2::new(123_456.7, 654_321.2), 1.0);
    assert!((o.x - 123_456.7).abs() <= 32.0 && (o.y - 654_321.2).abs() <= 32.0);
    assert_eq!(choose_origin(&Bounds2::EMPTY, Vec2::new(1.0, 1.0), 1.0), Vec2::ZERO);
    assert_eq!(choose_origin(&b, Vec2::new(f64::NAN, 0.0), 1.0), b.center());
    assert_eq!(choose_origin(&b, Vec2::new(1.0, 1.0), f64::INFINITY), b.center());
    assert_eq!(choose_origin(&b, Vec2::new(1.0, 1.0), -1.0), b.center());
}

#[test]
fn batch_ranges_cover_a_range_across_batches() {
    assert_eq!(batch_ranges(&[4, 4, 4], 2..9), vec![(0, 2..4), (1, 0..4), (2, 0..1)]);
    assert_eq!(batch_ranges(&[4, 4], 4..8), vec![(1, 0..4)]);
    assert!(batch_ranges(&[4, 4], 3..3).is_empty());
    assert!(batch_ranges(&[], 0..5).is_empty());
    assert!(batch_ranges(&[4], 10..20).is_empty(), "past the end");
}

#[test]
fn chunks_respect_the_device_buffer_limit_and_never_split_a_primitive() {
    assert_eq!(chunk_len(VERTEX_SIZE, u64::MAX), CHUNK);
    // WebGL2-sized limit: 256 MiB.
    let n = chunk_len(INSTANCE_SIZE, 256 << 20);
    assert!(n * INSTANCE_SIZE <= 256 << 20 && n.is_multiple_of(6));
    let n = chunk_len(VERTEX_SIZE, 1000);
    assert!(n * VERTEX_SIZE <= 1000 && n.is_multiple_of(6), "{n}");
    assert_eq!(chunk_len(VERTEX_SIZE, 0), 6, "never zero");
    assert_eq!(CHUNK % 6, 0);
}

#[test]
fn hostile_lists_never_panic() {
    let p = |kind, start, len| DPrim { handle: Handle(1), color: Rgb(9, 9, 9), aci7: false, lw: 1.0, transparency: 200, kind, start, len };
    let mut l = DisplayList {
        verts: vec![Vec2::new(f64::NAN, 0.0), Vec2::new(1.0, f64::INFINITY), Vec2::new(1.0, 1.0), Vec2::new(1e300, -1e300), Vec2::new(2.0, 2.0)],
        tris: vec![Vec2::new(f64::NAN, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::ZERO],
        ..Default::default()
    };
    l.prims = vec![
        p(Kind::Polyline, 0, 5),
        p(Kind::Polyline, 3, 100),
        p(Kind::Polyline, u32::MAX, u32::MAX),
        p(Kind::Tris, 0, 4),
        p(Kind::Tris, 2, u32::MAX),
        p(Kind::Mask, u32::MAX - 1, 3),
        p(Kind::Point, 0, 1),
        p(Kind::Point, 99, 1),
        p(Kind::Infinite { ray: true }, 0, 2),
    ];
    l.bounds = Bounds2::EMPTY;
    for lw in [false, true] {
        let m = build_mesh(&l, Vec2::ZERO, Rgb(0, 0, 0), lw);
        // Only finite geometry: the 2-point tail (1,1)-(1e300..) overflows f32 and is dropped.
        for c in m.lines.as_chunks::<12>().0 {
            assert!(f32_at(c, 0).is_finite() && f32_at(c, 4).is_finite());
        }
        for c in m.quads.as_chunks::<28>().0 {
            assert!((0..5).all(|k| f32_at(c, k * 4).is_finite()) && f32_at(c, 24).is_finite());
        }
    }
    let all: Vec<usize> = (0..20).collect();
    let _ = build_highlight_mesh(&l, &all, Vec2::ZERO, [1, 1, 1, 255], 1.5, true);
    let _ = build_highlight_mesh(&l, &all, Vec2::ZERO, [1, 1, 1, 255], 1.5, false);
    let _ = build_mesh(&DisplayList::default(), Vec2::new(f64::NAN, f64::NAN), Rgb(0, 0, 0), true);
    assert_eq!(rel(Vec2::new(1.0, 1.0), Vec2::new(f64::NAN, 0.0)), None);
}

#[test]
fn shader_is_valid_for_webgpu_and_webgl2() {
    let module = naga::front::wgsl::parse_str(SHADER).unwrap();
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap();
    for (stage, entry) in [(naga::ShaderStage::Vertex, "vs_line"), (naga::ShaderStage::Vertex, "vs_quad"), (naga::ShaderStage::Fragment, "fs_main")] {
        let options = naga::back::glsl::Options { version: naga::back::glsl::Version::new_gles(300), ..Default::default() };
        let pipeline = naga::back::glsl::PipelineOptions { shader_stage: stage, entry_point: entry.into(), multiview: None };
        let mut out = String::new();
        let mut w = naga::back::glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default()).unwrap();
        w.write().unwrap();
        assert!(out.contains("#version 300 es"), "{entry}");
    }
    let module = naga::front::wgsl::parse_str(COMPOSE_SHADER).unwrap();
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap();
    for (stage, entry) in [(naga::ShaderStage::Vertex, "vs_compose"), (naga::ShaderStage::Fragment, "fs_compose")] {
        let options = naga::back::glsl::Options { version: naga::back::glsl::Version::new_gles(300), ..Default::default() };
        let pipeline = naga::back::glsl::PipelineOptions { shader_stage: stage, entry_point: entry.into(), multiview: None };
        let mut out = String::new();
        let mut w = naga::back::glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default()).unwrap();
        w.write().unwrap();
    }
    // Only a uniform buffer: no storage buffers or textures (the WebGL2 limits).
    assert!(!SHADER.contains("var<storage"));
    assert!(!SHADER.contains("texture"));
}

// ---------------- view and uniform ----------------

/// The shader's `to_px` in Rust, on the uniform's own numbers.
fn shader_px(u: &ViewUniform, p: [f32; 2]) -> [f32; 2] {
    let [a, b, c, d, tx, ty] = u.xform;
    let q = [a * p[0] + c * p[1] + tx, b * p[0] + d * p[1] + ty];
    let w = [(q[0] + u.offset[0]) * u.scale, (q[1] + u.offset[1]) * u.scale];
    [u.center[0] + w[0], u.center[1] - w[1]]
}

fn canvas() -> Canvas {
    Canvas::new(800.0, 600.0, 2.0)
}

#[test]
fn uniform_is_eighty_bytes_in_shader_order() {
    let cam = Camera { center: Vec2::new(10.0, 20.0), height: 60.0, canvas: canvas() };
    let u = ViewUniform::world(&cam, Vec2::new(15.0, 20.0), (1600, 1200), true).with_dash(10.0);
    let b = u.bytes();
    assert_eq!(b.len(), UNIFORM_SIZE);
    assert_eq!(f32_at(&b, 0), 5.0, "offset x = origin - centre");
    assert_eq!(f32_at(&b, 8), 20.0, "scale: 600 css px * 2 / 60 units");
    assert_eq!(f32_at(&b, 12), 1.0, "linear output");
    assert_eq!([f32_at(&b, 16), f32_at(&b, 20)], [800.0, 600.0], "canvas centre, device px");
    assert_eq!([f32_at(&b, 24), f32_at(&b, 28)], [1600.0, 1200.0]);
    assert_eq!([f32_at(&b, 32), f32_at(&b, 36)], [2.0, 10.0], "ppp, dash");
    assert_eq!([f32_at(&b, 48), f32_at(&b, 60)], [1.0, 1.0], "identity transform");
}

#[test]
fn world_uniform_matches_the_camera_and_screen_uniform_is_identity() {
    let cam = Camera { center: Vec2::new(1_000_000.0, 2_000_000.0), height: 30.0, canvas: canvas() };
    let origin = Vec2::new(1_000_010.0, 1_999_990.0);
    let u = ViewUniform::world(&cam, origin, (1600, 1200), false);
    for p in [Vec2::new(1_000_000.0, 2_000_000.0), Vec2::new(1_000_003.25, 1_999_998.5)] {
        let rel = rel(p, origin).unwrap();
        let got = shader_px(&u, rel);
        let want = cam.to_px(p);
        assert!((got[0] as f64 - want[0]).abs() < 1e-2 && (got[1] as f64 - want[1]).abs() < 1e-2, "{got:?} {want:?}");
    }
    let s = ViewUniform::screen((1600, 1200), 2.0, false);
    assert_eq!(shader_px(&s, [12.5, 300.0]), [12.5, 300.0]);
    // Round trip through the camera.
    let w = cam.to_world(cam.to_px(Vec2::new(1_000_001.0, 2_000_002.0)));
    assert!(w.near(Vec2::new(1_000_001.0, 2_000_002.0), 1e-6));
}

#[test]
fn drag_transform_through_the_uniform_equals_the_matrix() {
    use bidcad_engine::geom::Mat3;
    let cam = Camera { center: Vec2::new(5.0, 5.0), height: 20.0, canvas: canvas() };
    let o = Vec2::new(3.0, 4.0);
    let m = Mat3::rotate_about(Vec2::new(1.0, 1.0), 0.7);
    let t = m.apply(o) - o;
    let u = ViewUniform::world(&cam, o, (1600, 1200), false).with_xform([m.a as f32, m.b as f32, m.c as f32, m.d as f32, t.x as f32, t.y as f32]);
    let p = Vec2::new(7.0, -2.0);
    let got = shader_px(&u, rel(p, o).unwrap());
    let want = cam.to_px(m.apply(p));
    assert!((got[0] as f64 - want[0]).abs() < 1e-3 && (got[1] as f64 - want[1]).abs() < 1e-3);
}

#[test]
fn canvas_sizes_are_device_pixels_and_never_zero() {
    let c = Canvas::new(801.0, 600.5, 1.5);
    assert_eq!(c.device_size(16384), Some((1202, 901)));
    assert_eq!(Canvas::new(0.0, 100.0, 1.0).device_size(16384), None);
    assert_eq!(Canvas::new(f64::NAN, 100.0, 1.0).device_size(16384), None);
    assert_eq!(Canvas::new(100_000.0, 100.0, 2.0).device_size(8192), Some((8192, 200)));
    assert_eq!(Canvas::new(10.0, 10.0, f64::INFINITY).dpr, 1.0);
}

#[test]
fn bands_and_build_window() {
    assert_eq!(band(1.0), 0);
    assert_eq!(band(1.9), 0);
    assert_eq!(band(2.0), 1);
    assert_eq!(band(0.5), -1);
    assert_eq!(band(f64::NAN), band(1e-300));
    assert_eq!(band(0.0), band(1e-300));
    let v = Bounds2::new(Vec2::ZERO, Vec2::new(10.0, 4.0));
    let w = build_window(&[v]).unwrap();
    assert_eq!((w.min, w.max), (Vec2::new(-5.0, -5.0), Vec2::new(15.0, 9.0)));
    assert_eq!(build_window(&[Bounds2::EMPTY]), None);
    assert_eq!(build_window(&[]), None);
}

// ---------------- theme ----------------

#[test]
fn css_colours_parse() {
    assert_eq!(parse_css_color("#fff"), Some(Rgba(255, 255, 255, 255)));
    assert_eq!(parse_css_color(" #22282F "), Some(Rgba(0x22, 0x28, 0x2f, 255)));
    assert_eq!(parse_css_color("#11223344"), Some(Rgba(0x11, 0x22, 0x33, 0x44)));
    assert_eq!(parse_css_color("rgb(1, 2, 3)"), Some(Rgba(1, 2, 3, 255)));
    assert_eq!(parse_css_color("rgba(10, 20, 30, 0.5)"), Some(Rgba(10, 20, 30, 128)));
    assert_eq!(parse_css_color("rgb(10 20 30 / 50%)"), Some(Rgba(10, 20, 30, 128)));
    assert_eq!(parse_css_color("rgb(300, -5, 1e9)"), Some(Rgba(255, 0, 255, 255)));
    for bad in ["", "#12", "#ggg", "red", "rgb(1,2)", "rgb(a,b,c)", "rgb(nan, 1, 1)", &"#".repeat(100)] {
        assert_eq!(parse_css_color(bad), None, "{bad}");
    }
    let mut t = Theme::default();
    assert!(t.set("gridMajor", "#010203"));
    assert_eq!(t.grid_major, Rgba(1, 2, 3, 255));
    assert!(!t.set("nope", "#010203") && !t.set("grid", "zz"));
    assert!(Theme::light().light_background() && !Theme::dark().light_background());
}

// ---------------- overlays ----------------

#[test]
fn adaptive_grid_is_bounded() {
    assert_eq!(adaptive_or(1.0, 100.0), 1.0);
    assert_eq!(adaptive_or(1.0, 1.0), 25.0, "1 -> 5 -> 25 units for 8 px at 1 px per unit");
    // Absurd zoom: at most 40 steps, no endless loop.
    let u = overlay::adaptive(1e-12, 1e-300, 8.0);
    assert!(u.is_finite() && u > 0.0);
    assert_eq!(overlay::adaptive(f64::NAN, 1.0, 8.0), 25.0);
    fn adaptive_or(unit: f64, scale: f64) -> f64 {
        overlay::adaptive(unit, scale, 8.0)
    }
}

#[test]
fn grid_lines_are_capped_and_axes_drawn() {
    let theme = Theme::default();
    let g = overlay::GridSpec { on: true, iso: false, unit: Vec2::new(1.0, 1.0), major_every: 5, origin: Vec2::ZERO, angle: 0.0 };
    let cam = Camera { center: Vec2::ZERO, height: 100.0, canvas: canvas() };
    let mut m = MeshData::default();
    overlay::grid(&mut m, &cam, &g, &theme);
    // 800x600 css at 6 css px per unit: 1-unit lines (6 px) coarsen to 5 units (30 px).
    let n = m.line_vertices() / 2;
    assert!(n > 20 && n < 100, "{n}");
    m.clear();
    overlay::grid(&mut m, &cam, &overlay::GridSpec { on: false, ..g }, &theme);
    assert_eq!(m.line_vertices(), 4, "the axes only");
    m.clear();
    let iso = overlay::GridSpec { iso: true, ..g };
    overlay::grid(&mut m, &cam, &iso, &theme);
    assert!(m.line_vertices() > 4);
    // Hostile camera: no panic, nothing absurd.
    let bad = Camera { center: Vec2::new(f64::NAN, 1e308), height: 1e-300, canvas: canvas() };
    m.clear();
    overlay::grid(&mut m, &bad, &g, &theme);
    assert!(m.line_vertices() <= 4 * overlay::MAX_GRID_LINES as usize + 4);
}

#[test]
fn every_snap_mode_has_a_glyph() {
    use bidcad_engine::snap::mode;
    for (m, _) in mode::ALL {
        let mut mesh = MeshData::default();
        overlay::snap_marker(&mut mesh, [100.0, 100.0], m, 2.0, Rgba::rgb(0, 255, 0));
        assert!(mesh.quad_instances() >= 2, "mode {m}");
        let x = f32_at(&mesh.quads, 0);
        assert!((x - 100.0).abs() <= overlay::SNAP_MARKER_HALF * 2.0 + 0.1, "glyph around the point, in device px");
    }
}

#[test]
fn window_is_solid_and_crossing_is_dashed() {
    let cam = Camera { center: Vec2::ZERO, height: 100.0, canvas: canvas() };
    let theme = Theme::default();
    let (mut solid, mut dashed) = (MeshData::default(), MeshData::default());
    let crossing = overlay::selection_window(&mut solid, &mut dashed, &cam, Vec2::ZERO, Vec2::new(10.0, 10.0), None, &theme);
    assert!(!crossing && solid.quad_instances() == 4 && dashed.is_empty());
    let (mut solid, mut dashed) = (MeshData::default(), MeshData::default());
    let crossing = overlay::selection_window(&mut solid, &mut dashed, &cam, Vec2::ZERO, Vec2::new(-10.0, 10.0), Some(Rgba(0, 0, 255, 60)), &theme);
    assert!(crossing && dashed.quad_instances() == 4 && solid.tri_vertices() == 6);
    assert_eq!(&dashed.quads[16..20], &theme.crossing_stroke.premul());
}

#[test]
fn infinite_lines_reach_past_the_view_and_reject_garbage() {
    let cam = Camera { center: Vec2::ZERO, height: 100.0, canvas: canvas() };
    let [a, b] = overlay::clip_infinite(&cam, Vec2::ZERO, Vec2::new(1.0, 0.0), false).unwrap();
    assert!(a[0] < 0.0 && b[0] > 1600.0);
    let [a, _] = overlay::clip_infinite(&cam, Vec2::ZERO, Vec2::new(1.0, 0.0), true).unwrap();
    assert_eq!(a, [800.0, 600.0], "a ray starts at its base");
    assert!(overlay::clip_infinite(&cam, Vec2::new(f64::NAN, 0.0), Vec2::X, false).is_none());
    assert!(overlay::clip_infinite(&cam, Vec2::ZERO, Vec2::ZERO, false).is_none());
}

#[test]
fn crosshair_hides_the_pick_box_gap() {
    let mut m = MeshData::default();
    overlay::crosshair(&mut m, [50.0, 50.0], 1.0, 20.0, [0.0, std::f64::consts::FRAC_PI_2], Some(4.5), Rgba::rgb(255, 255, 255));
    assert_eq!(m.quad_instances(), 4 + 4, "four arms and the pick box");
    let mut m = MeshData::default();
    overlay::crosshair(&mut m, [50.0, 50.0], 1.0, 20.0, [0.0, std::f64::consts::FRAC_PI_2], None, Rgba::rgb(255, 255, 255));
    assert_eq!(m.quad_instances(), 4);
    assert_eq!(overlay::pickbox_half(0.0), None);
    assert_eq!(overlay::pickbox_half(3.0), Some(4.5));
}

// ---------------- canvas 2d fallback ----------------

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

fn area2(t: &[[f32; 2]]) -> f32 {
    let [a, b, c] = [t[0], t[1], t[2]];
    (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
}

#[test]
fn canvas2d_plan_joins_polylines_and_groups_by_colour() {
    use crate::canvas2d::plan;
    let mut m = MeshData::default();
    // A two-segment red polyline, a green segment between, then a third red segment that
    // continues the polyline: one red subpath of four points.
    m.line([0.0, 0.0], [1.0, 0.0], RED);
    m.line([5.0, 5.0], [6.0, 5.0], GREEN);
    m.line([1.0, 0.0], [1.0, 1.0], RED);
    m.line([1.0, 1.0], [0.0, 1.0], RED);
    // A separate red segment: a new subpath.
    m.line([9.0, 9.0], [9.0, 8.0], RED);
    // Wide polyline (dash runs on) and a separate wide line sharing its end (a new subpath).
    m.wide_polyline(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0]], RED, 2.0);
    m.wide([2.0, 2.0], [3.0, 3.0], RED, 2.0, 0.0);
    m.wide([0.0, 0.0], [1.0, 0.0], RED, 4.0, 0.0);
    // A point marker.
    m.wide([7.0, 7.0], [7.0, 7.0], GREEN, POINT_SIZE, 0.0);
    let g = plan(&m);
    assert_eq!(g.len(), 1);
    let g = &g[0];
    assert_eq!(g.lines.len(), 2);
    assert_eq!(g.lines[0].color, RED, "colours in order of first appearance");
    let red: Vec<_> = g.lines[0].shape.subpaths().collect();
    assert_eq!(red, vec![&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]][..], &[[9.0, 9.0], [9.0, 8.0]][..]]);
    assert_eq!(g.wide.len(), 2, "one stroke per colour and width");
    let w2: Vec<_> = g.wide[0].shape.subpaths().collect();
    assert_eq!(w2, vec![&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0]][..], &[[2.0, 2.0], [3.0, 3.0]][..]]);
    assert_eq!((g.wide[1].width, g.wide[1].shape.subpaths().count()), (4.0, 1));
    assert_eq!(g.dots.len(), 1);
    assert_eq!((g.dots[0].color, g.dots[0].width, g.dots[0].at.clone()), (GREEN, POINT_SIZE, vec![[7.0, 7.0]]));
}

#[test]
fn canvas2d_plan_keeps_fill_order_and_one_winding() {
    use crate::canvas2d::plan;
    let mut m = MeshData::default();
    m.tri([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], RED);
    // Clockwise: wound back so a nonzero fill does not cancel the overlap.
    m.tri([0.0, 0.0], [0.0, 1.0], [1.0, 1.0], RED);
    m.tri([0.0, 0.0], [2.0, 0.0], [0.0, 2.0], GREEN);
    m.tri([0.0, 0.0], [3.0, 0.0], [0.0, 3.0], RED);
    // Degenerate and transparent triangles draw nothing.
    m.tri([0.0, 0.0], [1.0, 1.0], [2.0, 2.0], RED);
    m.tri([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0, 0, 0, 0]);
    let g = plan(&m);
    let fills = &g[0].fills;
    assert_eq!(fills.iter().map(|f| f.color).collect::<Vec<_>>(), vec![RED, GREEN, RED], "runs in draw order");
    let first: Vec<_> = fills[0].shape.subpaths().collect();
    assert_eq!(first.len(), 2);
    assert!(first.iter().all(|t| t.len() == 3 && area2(t) > 0.0), "{first:?}");
}

#[test]
fn canvas2d_plan_follows_wipeout_breaks_and_survives_hostile_meshes() {
    use crate::canvas2d::plan;
    let mut m = MeshData::default();
    m.tri([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], RED);
    m.line([0.0, 0.0], [1.0, 0.0], RED);
    m.breaks.push([m.tri_vertices(), m.line_vertices(), m.quad_instances()]);
    m.tri([5.0, 0.0], [6.0, 0.0], [5.0, 1.0], GREEN);
    m.wide([0.0, 0.0], [1.0, 1.0], GREEN, 1.0, 0.0);
    let g = plan(&m);
    assert_eq!(g.len(), 2);
    assert_eq!((g[0].fills.len(), g[0].lines.len(), g[0].wide.len()), (1, 1, 0));
    assert_eq!((g[1].fills.len(), g[1].lines.len(), g[1].wide.len()), (1, 0, 1));
    assert_eq!(g[1].fills[0].color, GREEN);
    // Truncated streams, breaks past the end or backwards, non-finite values: skipped.
    let mut h = m.clone();
    h.tris.truncate(h.tris.len() - 5);
    h.quads.extend_from_slice(&[1, 2, 3]);
    h.breaks = vec![[usize::MAX, 7, 1], [0, 0, 0], [2, usize::MAX, usize::MAX]];
    h.lines.extend_from_slice(&f32::NAN.to_le_bytes());
    h.lines.extend_from_slice(&[0; 20]);
    let _ = plan(&h);
    assert!(plan(&MeshData::default()).iter().all(|g| g.fills.is_empty() && g.lines.is_empty()));
}

#[test]
fn canvas2d_transform_matches_the_shader() {
    use crate::canvas2d::{affine, apply, dash_pattern, unit};
    let cam = Camera { center: Vec2::new(1_000_000.0, 2_000_000.0), height: 30.0, canvas: canvas() };
    let origin = Vec2::new(1_000_010.0, 1_999_990.0);
    let rot = [0.8f32, 0.6, -0.6, 0.8, 3.0, -2.0];
    for u in [
        ViewUniform::world(&cam, origin, (1600, 1200), false),
        ViewUniform::world(&cam, origin, (1600, 1200), false).with_xform(rot),
        ViewUniform::screen((1600, 1200), 2.0, false),
    ] {
        let t = affine(&u);
        for p in [[0.0f32, 0.0], [12.5, -3.25], [-40.0, 17.0]] {
            let want = shader_px(&u, p);
            let got = apply(&t, p);
            assert!((got[0] - f64::from(want[0])).abs() < 1e-3 && (got[1] - f64::from(want[1])).abs() < 1e-3, "{u:?} {p:?}: {got:?} {want:?}");
        }
        assert!((unit(&t) - f64::from(u.scale)).abs() < 1e-3 * f64::from(u.scale), "rotations keep the unit");
    }
    // The world uniform puts a world point where the camera does.
    let u = ViewUniform::world(&cam, origin, (1600, 1200), false);
    let p = Vec2::new(1_000_003.0, 2_000_004.0);
    let got = apply(&affine(&u), rel(p, origin).unwrap());
    let want = cam.to_px(p);
    assert!((got[0] - want[0]).abs() < 1e-3 && (got[1] - want[1]).abs() < 1e-3, "{got:?} {want:?}");
    // Dashes: 6 on, 4 off of the period in points, in position units.
    let k = unit(&affine(&u));
    let [on, off] = dash_pattern(&u.with_dash(10.0), k).unwrap();
    assert!((on * k - 12.0).abs() < 1e-6 && (off * k - 8.0).abs() < 1e-6, "{on} {off}");
    assert_eq!(dash_pattern(&u, k), None);
    assert_eq!(unit(&[0.0; 6]), 0.0);
    assert_eq!(unit(&[f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0]), 0.0);
}

#[test]
fn canvas2d_colours_are_unpremultiplied_css() {
    use crate::canvas2d::css;
    assert_eq!(css([255, 128, 0, 255]).as_deref(), Some("rgb(255,128,0)"));
    assert_eq!(css([128, 64, 0, 128]).as_deref(), Some("rgba(255,128,0,0.502)"));
    assert_eq!(css([0, 0, 0, 0]), None);
    // Hostile premultiplied bytes (colour above alpha) clamp.
    assert_eq!(css([255, 255, 255, 1]).as_deref(), Some("rgba(255,255,255,0.004)"));
}

// ---------------- recovery ----------------

#[test]
fn repeated_losses_fall_back_to_webgl_unless_the_canvas_is_bound() {
    let mut r = Recovery::new(BackendChoice::Auto);
    r.lost(0.0);
    assert_eq!(r.plan(0.0), Plan::Connect(BackendChoice::Auto), "the first loss reconnects at once");
    r.lost(1000.0);
    assert_eq!(r.plan(1000.0), Plan::Wait, "the second waits a little");
    r.lost(2000.0);
    assert_eq!(r.choice(), BackendChoice::WebGl);
    // Old losses age out of the window.
    let mut r = Recovery::new(BackendChoice::Auto);
    r.lost(0.0);
    r.lost(70_000.0);
    r.lost(140_000.0);
    assert_eq!(r.choice(), BackendChoice::Auto);
    // A canvas that holds a WebGPU context keeps WebGPU.
    let mut r = Recovery::new(BackendChoice::Auto);
    r.connected("webgpu");
    for t in [0.0, 1.0, 2.0, 3.0] {
        r.lost(t);
    }
    assert_eq!(r.choice(), BackendChoice::Auto);
    r.failed(10.0);
    assert_eq!(r.plan(10.0), Plan::Wait);
    assert_eq!(r.plan(10.0 + crate::recovery::MAX_RETRY_DELAY_MS), Plan::Connect(BackendChoice::Auto));
}

// ---------------- scene ----------------

fn clock() -> f64 {
    0.0
}

fn session() -> Session {
    let mut s = Session::new();
    s.viewport_px = (800.0, 600.0);
    for i in 0..10 {
        let y = f64::from(i);
        s.execute("line", &json!({"points": [[0, y], [10, y]]})).unwrap();
    }
    s.execute("circle", &json!({"center": [5, 5], "radius": 3})).unwrap();
    set_view(&mut s, Vec2::new(5.0, 5.0), 12.0);
    s
}

fn set_view(s: &mut Session, center: Vec2, height: f64) {
    s.state_mut().unwrap().set_view_quiet(View { center, height });
}

/// Prepare a frame and pretend the GPU took every pending upload.
fn frame(scene: &mut Scene, s: &Session, now: f64) {
    assert!(scene.prepare(s, now, &clock));
    for i in 0..LAYERS {
        if scene.pending[i] {
            scene.uploaded(i);
        }
    }
}

fn new_scene() -> Scene {
    let mut sc = Scene::new();
    sc.resize(Canvas::new(800.0, 600.0, 1.0), (800, 600));
    sc
}

#[test]
fn pan_and_zoom_inside_a_band_only_change_uniforms() {
    let mut s = session();
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    assert_eq!(sc.stats.list_builds, 1);
    assert_eq!(sc.stats.mesh_builds, 1);
    let key = sc.keys[LAYER_DRAWING];
    let u0 = sc.draws[LAYER_DRAWING].uniform;
    // Pan by a few units (inside the build window).
    set_view(&mut s, Vec2::new(7.0, 6.0), 12.0);
    sc.mark_dirty();
    frame(&mut sc, &s, 16.0);
    assert_eq!((sc.stats.list_builds, sc.stats.mesh_builds), (1, 1), "no re-tessellation on pan");
    assert_eq!(sc.keys[LAYER_DRAWING], key);
    assert!(!sc.pending[LAYER_DRAWING]);
    assert_ne!(sc.draws[LAYER_DRAWING].uniform.offset, u0.offset, "the uniform moved");
    // Zoom within the same band (12 -> 13 units high at 600 px).
    set_view(&mut s, Vec2::new(7.0, 6.0), 13.0);
    frame(&mut sc, &s, 32.0);
    assert_eq!(sc.stats.list_builds, 1);
    assert_ne!(sc.draws[LAYER_DRAWING].uniform.scale, u0.scale);
}

#[test]
fn a_new_zoom_band_rebuilds_once_the_view_rests() {
    let mut s = session();
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    set_view(&mut s, Vec2::new(5.0, 5.0), 120.0);
    frame(&mut sc, &s, 1000.0);
    assert_eq!(sc.stats.list_builds, 1, "still zooming: the old list is drawn, scaled");
    assert!(sc.wants_frame(), "a deferred rebuild asks for another frame");
    frame(&mut sc, &s, 1000.0 + VIEW_SETTLE_MS + 1.0);
    assert_eq!(sc.stats.list_builds, 2);
    assert!(!sc.wants_frame());
}

#[test]
fn an_edit_rebuilds_at_once() {
    let mut s = session();
    let mut sc = new_scene();
    frame(&mut sc, &s, 0.0);
    let prims = sc.list_prims();
    s.execute("line", &json!({"points": [[0, 0], [10, 10]]})).unwrap();
    // Even while the view is moving.
    set_view(&mut s, Vec2::new(5.0, 5.1), 120.0);
    frame(&mut sc, &s, 5.0);
    assert_eq!(sc.stats.list_builds, 2);
    assert_eq!(sc.list_prims(), prims + 1);
    assert!(sc.stats.prims > 0 && sc.stats.verts > 0);
}

#[test]
fn selection_is_highlighted_dashed_per_selectioneffect() {
    let mut s = session();
    let hs: Vec<Handle> = s.doc().unwrap().model.iter().take(2).map(|e| e.handle).collect();
    s.set_selection(hs);
    s.settings.selectioneffect = 0;
    let mut sc = new_scene();
    sc.prepare(&s, 0.0, &clock);
    let d = sc.draws[LAYER_HIGHLIGHT];
    assert!(d.visible && d.uniform.dash > 0.0);
    assert!(sc.meshes[LAYER_HIGHLIGHT].quad_instances() >= 2);
    s.settings.selectioneffect = 1;
    sc.prepare(&s, 0.0, &clock);
    assert_eq!(sc.draws[LAYER_HIGHLIGHT].uniform.dash, 0.0);
    s.settings.highlight = false;
    sc.prepare(&s, 0.0, &clock);
    assert!(!sc.draws[LAYER_HIGHLIGHT].visible);
    // Grips show on the selected objects when idle.
    assert!(sc.meshes[LAYER_OVER].tri_vertices() >= 6);
}

#[test]
fn crosshair_follows_the_pointer_and_hides_outside() {
    let s = session();
    let mut sc = new_scene();
    sc.set_overlay(CursorOverlay { cursor: Some(Vec2::new(5.0, 5.0)), pointer: Some(Vec2::new(5.0, 5.0)), pickbox: true, ..Default::default() });
    sc.prepare(&s, 0.0, &clock);
    let with = sc.meshes[LAYER_OVER].quad_instances();
    assert!(with >= 8, "arms and pick box: {with}");
    sc.set_overlay(CursorOverlay::default());
    sc.prepare(&s, 0.0, &clock);
    assert_eq!(sc.meshes[LAYER_OVER].quad_instances(), 0, "no crosshair while the pointer is outside");
}

#[test]
fn drag_is_uploaded_once_and_moved_by_the_uniform() {
    let mut s = session();
    let hs: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    s.set_selection(hs);
    s.start("move").unwrap();
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    let mut sc = new_scene();
    let mut builds = 0;
    let mut xforms = Vec::new();
    for i in 0..5 {
        let c = Vec2::new(f64::from(i), 1.0);
        let drag = s.drag(c);
        assert!(drag.is_some(), "MOVE drags its objects");
        sc.set_overlay(CursorOverlay { cursor: Some(c), pointer: Some(c), drag, ..Default::default() });
        sc.prepare(&s, f64::from(i), &clock);
        if sc.pending[LAYER_DRAG] {
            builds += 1;
            sc.uploaded(LAYER_DRAG);
        }
        assert!(sc.draws[LAYER_DRAG].visible);
        xforms.push(sc.draws[LAYER_DRAG].uniform.xform);
    }
    assert_eq!(builds, 1, "the dragged objects are tessellated once");
    assert_ne!(xforms[0], xforms[4], "only the transform moves");
    assert_eq!(xforms[1][4], 1.0, "translation x = cursor - base");
}

#[test]
fn rubber_band_preview_is_drawn() {
    let mut s = session();
    s.start("line").unwrap();
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    let mut sc = new_scene();
    let c = Vec2::new(3.0, 4.0);
    sc.set_overlay(CursorOverlay { cursor: Some(c), pointer: Some(c), preview: s.preview(c), ..Default::default() });
    sc.prepare(&s, 0.0, &clock);
    assert!(sc.draws[LAYER_PREVIEW].visible);
    assert!(!sc.meshes[LAYER_PREVIEW].is_empty());
}

#[test]
fn layouts_draw_the_sheet_and_clip_the_working_viewport() {
    let mut s = Session::new();
    s.new_drawing(true);
    s.viewport_px = (800.0, 600.0);
    for i in 0..=10 {
        let y = f64::from(i) * 10.0;
        s.execute("line", &json!({"points": [[0, y], [100, y]]})).unwrap();
    }
    s.execute("layout.set", &json!({"name": "Layout1"})).unwrap();
    let mut sc = new_scene();
    sc.prepare(&s, 0.0, &clock);
    assert!(sc.sheet().is_some());
    assert_eq!(sc.clear, sc.theme.paper_surround);
    assert!(sc.meshes[LAYER_UNDER].tri_vertices() >= 12, "shadow and sheet");
    // A polygonal viewport, then work inside it: its contents are drawn apart, stencil-clipped.
    const L: [[f64; 2]; 6] = [[10.0, 10.0], [110.0, 10.0], [110.0, 60.0], [60.0, 60.0], [60.0, 110.0], [10.0, 110.0]];
    s.execute("mview", &json!({"option": "polygonal", "points": L})).unwrap();
    s.execute("mspace", &json!({"at": [20, 100]})).unwrap();
    sc.prepare(&s, 10.0, &clock);
    assert!(sc.draws[LAYER_MASK].visible && sc.draws[LAYER_MASK].stencil == Stencil::Mask);
    assert!(sc.draws[LAYER_VIEWPORT].visible && sc.draws[LAYER_VIEWPORT].stencil == Stencil::Inside);
    assert!(sc.meshes[LAYER_MASK].tri_vertices() >= 12, "a fan over the L outline");
    assert!(!sc.drawing.vp_order.is_empty() && sc.drawing.vp_order.iter().all(|k| !sc.drawing.pieces[k].mesh.is_empty()));
    assert!(matches!(s.state().unwrap().space, Space::Paper(_)));
}

#[test]
fn hostile_scenes_never_panic() {
    let mut s = Session::new();
    s.viewport_px = (1.0, 1.0);
    let mut sc = Scene::new();
    sc.prepare(&s, f64::NAN, &clock);
    sc.resize(Canvas::new(0.0, 0.0, f64::NAN), (0, 0));
    sc.prepare(&s, 0.0, &clock);
    s.execute("line", &json!({"points": [[1e300, 1e300], [-1e300, -1e300]]})).ok();
    set_view(&mut s, Vec2::new(1e300, -1e300), 1e-300);
    sc.set_overlay(CursorOverlay {
        cursor: Some(Vec2::new(f64::NAN, 0.0)),
        pointer: Some(Vec2::new(f64::INFINITY, 0.0)),
        pickbox: true,
        ..Default::default()
    });
    sc.mark_dirty();
    sc.prepare(&s, 1.0, &clock);
    sc.invalidate_gpu();
    sc.prepare(&s, 2.0, &clock);
    let empty = Session::empty();
    sc.prepare(&empty, 3.0, &clock);
}
