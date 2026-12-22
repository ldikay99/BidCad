//! Release timings, printed only when asked for:
//! `cargo nextest run -p bidcad-mesh --release --run-ignored only timings --no-capture`.

use std::time::Instant;

use bidcad_mesh::*;

use crate::{block, shift, v2, v3};

fn best<T>(name: &str, f: impl Fn() -> T) -> T {
    let mut least = f64::INFINITY;
    let mut out = f();
    for _ in 0..7 {
        let t = Instant::now();
        out = f();
        least = least.min(t.elapsed().as_secs_f64());
    }
    println!("{name}: {:.3} ms", least * 1e3);
    out
}

#[test]
#[ignore = "prints timings"]
fn timings() {
    let wall = block(v3(0., 0., 0.), v3(12000., 200., 2700.));
    let holes: Vec<TriMesh> = (0..20)
        .map(|i| block(v3(100.0 + 590.0 * f64::from(i), 0.0, if i % 3 == 0 { 0.0 } else { 900.0 }), v3(500.0 + 590.0 * f64::from(i), 200.0, 2100.0)))
        .collect();
    let m = best("wall with 20 openings, at once", || boolean(Op::Subtract, &wall, &holes).unwrap());
    println!("  {} triangles", m.tris.len());
    best("wall with 20 openings, one by one", || holes.iter().fold(wall.clone(), |w, h| subtract(&w, h).unwrap()));
    best("shade the wall", || shade(&m, 0.5).unwrap());

    let r = 1000.0;
    let ball = sphere(r, 0.19).unwrap();
    let other = ball.transformed(&shift(700.0, 130.0, 55.0)).unwrap();
    println!("ball: {} triangles", ball.tris.len());
    for (name, op) in [("union", Op::Union), ("subtract", Op::Subtract), ("intersect", Op::Intersect)] {
        let m = best(&format!("{name} of two balls"), || boolean(op, &ball, std::slice::from_ref(&other)).unwrap());
        println!("  {} triangles", m.tris.len());
    }
    let slab = block(v3(-1500., -1500., -100.), v3(1500., 1500., 100.));
    best("ball minus slab", || subtract(&ball, &slab).unwrap());
    best("shade a ball", || shade(&ball, 0.5).unwrap());
    best("cut a ball", || cut_by_plane(&ball, &Plane::horizontal(10.0)).unwrap());
    best("bvh of a ball", || Bvh::new(&ball).unwrap());
    let gear: Vec<_> = (0..10_000)
        .map(|i| bidcad_geom::Vec2::polar(v2(0., 0.), if i % 4 < 2 { 1000.0 } else { 1010.0 }, std::f64::consts::TAU * f64::from(i) / 1e4))
        .collect();
    let o = best("outline of 10000 points", || Outline::polygon(&gear).unwrap());
    best("extrude it", || extrude(&o, 100.0, 0.0).unwrap());
    best("extrude it with taper", || extrude(&o, 10.0, 0.05).unwrap());
}
