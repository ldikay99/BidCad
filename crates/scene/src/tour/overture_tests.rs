//! The camera while the model is built: what is in its picture.

use super::*;

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A walk of six seconds to the door of a house at the origin.
fn walk() -> Motion {
    let stop =
        |x: f64, y: f64| TourStop3d { seconds: 3.0, ..stop_at(&Pose { eye: v(x, y, 1.7), distance: 5.0, fov: fov_of(24.0), ..Pose::default() }) };
    Motion::new(&[stop(7.0, -12.0), stop(7.0, -7.0), stop(7.0, -2.0)], false).unwrap()
}

/// How far up and down the corners of a box are in the picture, as shares of its half; more than 1 is outside.
fn reach(s: &TourStop3d, (lo, hi): (Vec3, Vec3)) -> f64 {
    let m = Motion::new(&[s.clone(), s.clone()], false).unwrap();
    let p = m.at(0.0);
    let ahead = (p.target() - p.eye).normalized();
    let right = Vec3::new(ahead.y, -ahead.x, 0.0).normalized();
    let up = right.cross(ahead);
    let tall = (p.fov / 2.0).tan() * TALL;
    let corner = |i: usize| v([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2 & 1]) - p.eye;
    (0..8).map(corner).map(|c| (c.dot(up) / c.dot(ahead).max(0.1)).abs() / tall).fold(0.0, f64::max)
}

#[test]
fn a_model_of_any_height_is_in_the_picture_until_its_roof_is_on() {
    for tall in [3.2, 8.5, 14.0] {
        let around = (v(0.0, 0.0, 0.0), v(10.0, 8.0, tall));
        let stops = overture(&Overture { around, lens: 24.0, seconds: 15.0 }, &walk(), 1.0, &Solids::default());
        assert!(stops.len() >= 6);
        let mut now = 0.0;
        for s in &stops {
            // It grows for the first half.
            let grown = (around.0, v(10.0, 8.0, tall * soft(now / 7.5)));
            let far = reach(s, grown);
            println!("{tall} m, {now:.1} s: {far:.2}, eye {:?}", s.position);
            assert!(now > 10.5 || far < 1.05, "{tall} m at {now} s: {far}");
            now += s.seconds;
        }
    }
}
