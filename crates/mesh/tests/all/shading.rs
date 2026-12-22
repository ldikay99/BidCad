use bidcad_geom::Vec3;
use bidcad_mesh::*;

use crate::{block, shift, v2, v3};

const CREASE: f64 = 0.523_598_775_598_298_8;

fn sane(m: &TriMesh, s: &Shaded) {
    assert_eq!(s.positions.len(), s.normals.len());
    assert_eq!(s.positions.len(), s.uvs.len());
    assert_eq!(s.indices.len(), m.tris.len() * 3);
    assert!(s.indices.iter().all(|i| (*i as usize) < s.positions.len()));
    for n in &s.normals {
        assert!((n.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-5);
    }
    let mut at = 0;
    for p in &s.parts {
        assert_eq!(p.start, at);
        at += p.count;
    }
    assert_eq!(at as usize, s.indices.len());
    assert!(s.parts.windows(2).all(|w| w[0].part < w[1].part));
    // Normals face the same way as the triangles.
    let v = |a: [f32; 3]| v3(f64::from(a[0]), f64::from(a[1]), f64::from(a[2]));
    for t in s.indices.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| v(s.positions[i as usize]));
        let n = (b - a).cross(c - a);
        for i in t {
            assert!(v(s.normals[*i as usize]).dot(n) > 0.0);
        }
    }
}

#[test]
fn a_box_has_flat_faces_and_twelve_edges() {
    let m = block(v3(0., 0., 0.), v3(4., 3., 2.));
    let s = shade(&m, CREASE).unwrap();
    sane(&m, &s);
    assert_eq!(s.positions.len(), 24);
    assert_eq!(s.edges.len(), 12);
    for (n, (uv, p)) in s.normals.iter().zip(s.uvs.iter().zip(&s.positions)) {
        if n[2].abs() > 0.5 {
            assert_eq!(*uv, [p[0], p[1]], "floors are mapped by x and y");
        } else {
            assert_eq!(uv[1], p[2], "v is the height on walls");
            // u runs to the right for someone looking at the wall.
            let along = -n[1] * p[0] + n[0] * p[1];
            assert_eq!(uv[0], along);
        }
    }
}

#[test]
fn edges_in_line_are_joined() {
    // The top edge of the wall is interrupted by nothing but the triangulation.
    let wall = subtract(&block(v3(0., 0., 0.), v3(9., 1., 3.)), &block(v3(2., 0., 1.), v3(3., 1., 2.))).unwrap();
    let s = shade(&wall, CREASE).unwrap();
    sane(&wall, &s);
    assert_eq!(s.edges.len(), 24);
    // Two boxes side by side, not joined: the split edges become long ones where they meet.
    let mut row = block(v3(0., 0., 0.), v3(1., 1., 1.));
    row.append(&block(v3(1., 0., 0.), v3(2., 1., 1.))).unwrap();
    let s = shade(&row, CREASE).unwrap();
    assert_eq!(s.edges.iter().filter(|[a, b]| (a[0] - b[0]).abs() == 2.0).count(), 4);
}

#[test]
fn a_cylinder_is_smooth_around_and_sharp_at_the_ends() {
    let r = 50.0;
    let m = cylinder(r, r, 30.0, 0.1).unwrap();
    let s = shade(&m, CREASE).unwrap();
    sane(&m, &s);
    let n = circle_segments(r, 0.1) as usize;
    assert_eq!(s.edges.len(), 2 * n);
    let mut widest = (f32::INFINITY, f32::NEG_INFINITY);
    for ((p, n), uv) in s.positions.iter().zip(&s.normals).zip(&s.uvs) {
        if n[2] == 0.0 {
            // Straight away from the axis.
            assert!((n[0] * 50.0 - p[0]).abs() < 1e-3 && (n[1] * 50.0 - p[1]).abs() < 1e-3);
            widest = (widest.0.min(uv[0]), widest.1.max(uv[0]));
            assert!((uv[1] - p[2]).abs() < 1e-3);
        }
    }
    // The pattern is laid around once: its length is the girth.
    let girth = 2.0 * n as f64 * r * (std::f64::consts::PI / n as f64).sin();
    assert!((f64::from(widest.1 - widest.0) - girth).abs() < girth * 0.51, "{widest:?} of {girth}");
    // No triangle is stretched across the seam.
    for t in s.indices.chunks(3) {
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (t[a] as usize, t[b] as usize);
            let far: f32 = s.positions[a].iter().zip(&s.positions[b]).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt();
            let uv: f32 = s.uvs[a].iter().zip(&s.uvs[b]).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt();
            assert!((far - uv).abs() < 0.01 * far + 1e-3, "{far} {uv}");
        }
    }
}

#[test]
fn a_ball_has_no_edges_and_a_cone_keeps_its_tip() {
    let m = sphere(10.0, 0.05).unwrap();
    let s = shade(&m, CREASE).unwrap();
    sane(&m, &s);
    assert!(s.edges.is_empty());
    for (p, n) in s.positions.iter().zip(&s.normals) {
        let d: f32 = p.iter().zip(n).map(|(a, b)| a * b).sum();
        assert!(d > 9.99, "{p:?} {n:?}");
    }
    let m = cylinder(10.0, 0.0, 10.0, 0.05).unwrap();
    let s = shade(&m, CREASE).unwrap();
    sane(&m, &s);
    for (p, n) in s.positions.iter().zip(&s.normals) {
        if p[2] > 9.0 {
            assert!((n[2] - 0.5f32.sqrt()).abs() < 0.01, "the tip is shaded like the sides around it: {n:?}");
        }
    }
}

#[test]
fn the_crease_angle_decides() {
    let m = pyramid(12, 5.0, 5.0, 3.0).unwrap();
    // The sides turn by 30 degrees.
    assert_eq!(shade(&m, 29f64.to_radians()).unwrap().edges.len(), 36);
    assert_eq!(shade(&m, 31f64.to_radians()).unwrap().edges.len(), 24);
    assert_eq!(shade(&m, 0.0).unwrap().edges.len(), 36);
    assert!(shade(&m, std::f64::consts::PI).unwrap().edges.is_empty());
    for bad in [-0.1, 4.0, f64::NAN, f64::INFINITY] {
        assert!(shade(&m, bad).is_err());
    }
}

#[test]
fn parts_come_in_order() {
    let mut m = block(v3(0., 0., 0.), v3(1., 1., 1.)).with_part(9);
    m.append(&block(v3(3., 0., 0.), v3(4., 1., 1.)).with_part(2)).unwrap();
    m.append(&block(v3(6., 0., 0.), v3(7., 1., 1.)).with_part(9)).unwrap();
    let s = shade(&m, CREASE).unwrap();
    sane(&m, &s);
    assert_eq!(s.parts, [PartRange { part: 2, start: 0, count: 36 }, PartRange { part: 9, start: 36, count: 72 }]);
}

#[test]
fn an_open_sheet_shows_its_border() {
    let m = Outline::rectangle(v2(0., 0.), v2(4., 2.)).unwrap().to_mesh().unwrap().transformed(&shift(0., 0., 5.)).unwrap();
    let s = shade(&m, CREASE).unwrap();
    assert_eq!(s.positions.len(), 4);
    assert_eq!(s.edges.len(), 4);
    let empty = shade(&TriMesh::new(), CREASE).unwrap();
    assert_eq!(empty, Shaded::default());
}

#[test]
fn walls_in_every_direction_have_upright_textures() {
    for k in 0..16 {
        let a = std::f64::consts::TAU * f64::from(k) / 16.0;
        let m = block(v3(0., 0., 0.), v3(4., 0.2, 3.)).transformed(&crate::turn(Vec3::Z, a)).unwrap();
        let s = shade(&m, CREASE).unwrap();
        for ((p, n), uv) in s.positions.iter().zip(&s.normals).zip(&s.uvs) {
            if n[2] == 0.0 {
                assert!((uv[1] - p[2]).abs() < 1e-6);
            }
        }
    }
}
