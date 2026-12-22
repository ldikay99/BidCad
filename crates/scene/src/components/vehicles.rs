//! A car and a bicycle, both facing +Y.

use bidcad_geom::Vec3;

use super::build::Args;
use super::kit::{Kit, Ring, Span, bend, circle, lerp, mid, oval, rx, ry, rz, scale, spread, tr, v};

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    match id {
        "car" => car(k, a.w, a.d, a.h),
        _ => bicycle(k, a.w, a.d, a.h),
    }
}

/// Smooth curve through (x, y) pairs with increasing x, flat beyond its ends.
fn curve(table: &[(f64, f64)], x: f64) -> f64 {
    let n = table.len();
    let at = |i: usize| table.get(i.min(n.saturating_sub(1))).copied().unwrap_or_default();
    let i = table.iter().take_while(|p| p.0 <= x).count();
    if i == 0 || i >= n {
        return at(i.saturating_sub(1)).1;
    }
    let (a, b) = (at(i - 1), at(i));
    let slope = |i: usize| {
        let (p, q) = (at(i.saturating_sub(1)), at(i + 1));
        if i == 0 || i + 1 >= n { 0.0 } else { (q.1 - p.1) / (q.0 - p.0) }
    };
    let (w, t) = (b.0 - a.0, (x - a.0) / (b.0 - a.0));
    let (m, n) = (slope(i - 1) * w, slope(i) * w);
    let (t2, t3) = (t * t, t * t * t);
    a.1 * (2.0 * t3 - 3.0 * t2 + 1.0) + m * (t3 - 2.0 * t2 + t) + b.1 * (3.0 * t2 - 2.0 * t3) + n * (t3 - t2)
}

/// Half an outline seen from above, from the middle of the back (u = 0) round the corner (1),
/// along the side (2), round the corner to the middle of the front (3). Below 0 and above 3 it
/// goes on with the other half.
struct Outline {
    half: f64,
    y: Span,
    /// Depth of the rounded back and front.
    ends: Span,
    power: f64,
}

impl Outline {
    /// Position and outward direction.
    fn at(&self, u: f64) -> ([f64; 2], [f64; 2]) {
        let (u, mirror) = if u < 0.0 {
            (-u, -1.0)
        } else if u > 3.0 {
            (6.0 - u, -1.0)
        } else {
            (u, 1.0)
        };
        let p = 2.0 / self.power;
        let quarter = |t: f64| {
            let (s, c) = (t.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2).sin_cos();
            let (s, c) = (s.max(0.0), c.max(0.0));
            let n = (s.powf(2.0 - p), c.powf(2.0 - p));
            let l = n.0.hypot(n.1).max(1e-9);
            (s.powf(p), c.powf(p), n.0 / l, n.1 / l)
        };
        let (x, y, nx, ny) = if u <= 1.0 {
            let (s, c, ns, nc) = quarter(u);
            (s, self.y[0] + self.ends[0] * (1.0 - c), ns, -nc)
        } else if u < 2.0 {
            (1.0, lerp(self.y[0] + self.ends[0], self.y[1] - self.ends[1], u - 1.0), 1.0, 0.0)
        } else {
            let (s, c, ns, nc) = quarter(u - 2.0);
            (c, self.y[1] - self.ends[1] * (1.0 - s), nc, ns)
        };
        ([x * self.half * mirror, y], [nx * mirror, ny])
    }
    /// Where the side or the front corner reaches `y`.
    fn u(&self, y: f64) -> f64 {
        let (a, b) = (self.y[0] + self.ends[0], self.y[1] - self.ends[1]);
        let turn = |t: f64| t.clamp(0.0, 1.0).powf(self.power * 0.5).asin() / std::f64::consts::FRAC_PI_2;
        if y < a {
            let c = 1.0 - (y - self.y[0]) / self.ends[0];
            1.0 - turn(c)
        } else if y <= b {
            1.0 + (y - a) / (b - a).max(1e-9)
        } else {
            2.0 + turn((y - b) / self.ends[1])
        }
    }
}

/// A plate that lies on a surface `f(u, t)`: `out` proud of it. Each row is (u, lowest t, highest t).
fn patch(k: &mut Kit, f: &dyn Fn(f64, f64) -> Vec3, rows: &[(f64, f64, f64)], out: f64) {
    const STEPS: usize = 5;
    let lift = |u: f64, t: f64, by: f64| {
        let e = 0.004;
        let n = (f(u + e, t) - f(u - e, t)).cross(f(u, t + e) - f(u, t - e)).normalized();
        f(u, t) + n * by
    };
    let rings: Vec<Ring> = rows
        .iter()
        .map(|(u, a, b)| spread([*a, *b], STEPS).map(|t| lift(*u, t, out)).chain(spread([*b, *a], STEPS).map(|t| lift(*u, t, -0.012))).collect())
        .collect();
    k.skin(&rings, false);
}

/// Both sides of what `f` draws on the right (+X).
fn both(k: &mut Kit, f: impl Fn(&mut Kit)) {
    f(k);
    k.at(&[scale(-1.0, 1.0, 1.0)], f);
}

/// Family car with five doors, drawn at 1.85 x 4.6 x 1.5 m and stretched; its wheels stay round.
fn car(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (sx, sy, sz) = (w / 1.85, d / 4.6, h / 1.5);
    // Everything but the wheels is drawn at the usual size.
    let r = (0.335 * sz).min(0.4 * sy);
    let (ry_, rz_) = (r / sy, r / sz);
    let axles = [0.93, 3.72];
    let arch = 1.17;
    let line = Outline { half: 0.9, y: [0.0, 4.6], ends: [0.5, 0.72], power: 2.7 };

    let shoulder = |y: f64| curve(&[(0.0, 0.9), (0.5, 0.93), (2.4, 0.9), (3.3, 0.89), (3.9, 0.835), (4.3, 0.75), (4.6, 0.68)], y);
    let ridge = |y: f64| curve(&[(0.0, 0.94), (0.5, 0.96), (3.2, 0.97), (3.6, 0.95), (4.1, 0.875), (4.45, 0.775), (4.6, 0.72)], y);
    let lower = |y: f64| {
        let sill = curve(&[(0.0, 0.33), (0.5, 0.24), (1.4, 0.2), (3.2, 0.2), (4.2, 0.2), (4.6, 0.24)], y);
        axles.iter().fold(sill, |low, c| {
            let s = 1.0 - ((y - c) / (ry_ * arch)).powi(2);
            if s >= 0.0 { low.max(rz_ * (1.0 + arch * s.sqrt())) } else { low }
        })
    };
    // t: 0 the lower edge, 1 the shoulder, 2 near the middle line.
    let body = |u: f64, t: f64| {
        let ([x, y], [nx, ny]) = line.at(u);
        let top = shoulder(y);
        let z = lerp(lower(y), top, t.min(1.0));
        let q = ((z - 0.2) / (top - 0.2)).clamp(0.0, 1.0);
        let side = curve(&[(0.0, 0.06), (0.12, 0.028), (0.35, 0.004), (0.5, 0.0), (0.68, 0.014), (0.76, 0.012), (0.9, 0.018), (1.0, 0.035)], q);
        let front = curve(&[(0.0, 0.09), (0.12, 0.03), (0.3, 0.0), (0.5, 0.012), (0.75, 0.05), (1.0, 0.13)], q);
        let back = curve(&[(0.0, 0.1), (0.15, 0.02), (0.3, 0.0), (0.48, 0.01), (0.56, 0.05), (0.8, 0.055), (1.0, 0.085)], q);
        let mut p = v(x - nx * side, y - ny * (if ny > 0.0 { front } else { back } * ny.abs() + side * (1.0 - ny.abs())), z);
        if t > 1.0 {
            let s = t - 1.0;
            p.x *= 1.0 - 0.7 * s;
            p.y -= ny * 0.1 * s;
            p.z = lerp(top, ridge(p.y), 1.0 - (1.0 - s).powi(3));
        }
        p
    };
    // t: 0 the shoulder, 1 the edge of the roof, 2 near its middle line.
    let (sill, eave) =
        (Outline { half: 0.8, y: [0.12, 3.5], ends: [0.4, 0.75], power: 2.8 }, Outline { half: 0.6, y: [0.5, 2.42], ends: [0.3, 0.45], power: 3.2 });
    let cabin = |u: f64, t: f64| {
        let ([ax, ay], [nx, ny]) = sill.at(u);
        let ([bx, by], _) = eave.at(u);
        let s = t.min(1.0);
        let bow = 0.14 * s * (1.0 - s);
        let edge = curve(&[(0.4, 1.405), (1.5, 1.45), (2.5, 1.4)], by);
        let mut p = v(lerp(ax, bx, s) + nx * bow, lerp(ay, by, s) + ny * bow, lerp(shoulder(ay) - 0.02, edge, s));
        if t > 1.0 {
            let s = t - 1.0;
            p.x *= 1.0 - 0.7 * s;
            p.y -= ny * 0.12 * s;
            p.z += (1.0 - (1.0 - s).powi(2)) * 0.05;
        }
        p
    };

    k.at(&[scale(sx, sy, sz)], |k| {
        // Stations of the body: close together at the ends and around the wheels.
        let mut us: Vec<f64> = spread([0.06, 0.94], 9).chain(spread([1.0, 2.0], 13)).chain(spread([2.08, 2.94], 9)).collect();
        for c in axles {
            let at = |y: f64| line.u(y);
            us.retain(|u| (line.at(*u).0[1] - c).abs() > ry_ * arch + 0.02);
            us.extend(spread([-1.0, 1.0], 15).map(|t| at(c + ry_ * arch * (t * std::f64::consts::FRAC_PI_2).sin() * 0.9999)));
            us.extend([at(c - ry_ * arch * 1.0005), at(c + ry_ * arch * 1.0005)]);
        }
        us.sort_by(f64::total_cmp);
        let us: Vec<f64> = us.iter().copied().chain(us.iter().rev().map(|u| -u)).collect();
        // -u is the other half in both directions of the outline.
        let ring = |f: &dyn Fn(f64, f64) -> Vec3, t: f64| us.iter().map(|u| f(*u, t)).collect::<Ring>();
        k.mat("body", "paint.car");
        k.skin(&[0.0, 0.05, 0.12, 0.25, 0.4, 0.52, 0.6, 0.7, 0.78, 0.9, 1.0, 1.08, 1.25, 1.55, 2.0].map(|t| ring(&body, t)), false);
        k.skin(&[0.0, 0.2, 0.4, 0.6, 0.8, 0.95, 1.0, 1.06, 1.25, 1.6, 2.0].map(|t| ring(&cabin, t)), false);

        k.mat("glass", "screen");
        let g = 0.004;
        let row = |us: Span, n: usize, a: f64, b: f64| spread(us, n).map(|u| (u, a, b)).collect::<Vec<_>>();
        patch(k, &cabin, &row([2.42, 3.58], 17, 0.06, 0.95), g);
        patch(k, &cabin, &row([-0.62, 0.62], 13, 0.24, 0.93), g);
        both(k, |k| {
            // Front door, back door and the small window behind it.
            patch(
                k,
                &cabin,
                &[
                    (1.545, 0.12, 0.9),
                    (1.7, 0.12, 0.9),
                    (1.85, 0.12, 0.9),
                    (2.0, 0.12, 0.89),
                    (2.12, 0.12, 0.75),
                    (2.22, 0.12, 0.42),
                    (2.26, 0.12, 0.22),
                ],
                g,
            );
            patch(k, &cabin, &[(1.13, 0.14, 0.9), (1.25, 0.12, 0.9), (1.4, 0.12, 0.9), (1.505, 0.12, 0.9)], g);
            patch(k, &cabin, &[(0.86, 0.45, 0.74), (0.94, 0.26, 0.84), (1.02, 0.18, 0.88), (1.095, 0.15, 0.9)], g);
        });
        k.mat("gaps", "plastic.black");
        both(k, |k| {
            // Joints of the doors and of the bonnet.
            for (y, low) in [(1.42, 0.05), (2.36, 0.05), (3.28, 0.05)] {
                let u = line.u(y);
                patch(k, &body, &[(u - 0.0018, low, 1.02), (u + 0.0018, low, 1.02)], 0.0007);
            }
            patch(k, &body, &[(line.u(1.42), 0.06, 0.072), (line.u(2.3), 0.06, 0.072), (line.u(3.28), 0.06, 0.072)], 0.0007);
            patch(k, &body, &spread([line.u(3.3), 2.9], 14).map(|u| (u, 1.1, 1.13)).collect::<Vec<_>>(), 0.0007);
        });
        // Back door.
        patch(k, &body, &row([-0.8, 0.8], 21, 0.57, 0.583), 0.0007);
        k.mat("trim", "plastic.black");
        both(k, |k| {
            let (a, b) = (axles[0] + ry_ * arch * 1.02, axles[1] - ry_ * arch * 1.02);
            patch(k, &body, &spread([line.u(a), line.u(b)], 7).map(|u| (u, 0.0, 0.1)).collect::<Vec<_>>(), 0.006);
        });
        patch(k, &body, &row([2.45, 3.55], 15, 0.05, 0.3), 0.004);
        patch(k, &body, &row([-0.7, 0.7], 11, 0.0, 0.22), 0.006);
        patch(k, &body, &row([2.7, 3.3], 11, 0.52, 0.7), 0.003);
        k.mat("metal", "chrome");
        patch(k, &body, &row([2.68, 3.32], 11, 0.605, 0.625), 0.006);
        k.mat("lamps", "lacquer.white");
        both(k, |k| {
            patch(k, &body, &[(2.2, 0.82, 0.88), (2.3, 0.76, 0.9), (2.4, 0.71, 0.91), (2.5, 0.68, 0.9), (2.6, 0.67, 0.86), (2.68, 0.67, 0.8)], 0.004);
        });
        k.mat("lamps.rear", "plastic.red");
        both(k, |k| {
            patch(
                k,
                &body,
                &[(0.42, 0.7, 0.8), (0.5, 0.67, 0.86), (0.62, 0.65, 0.9), (0.75, 0.66, 0.91), (0.88, 0.7, 0.9), (1.0, 0.78, 0.86)],
                0.006,
            );
        });
        k.mat("plate", "plastic.white");
        k.at(&[tr(0.0, body(3.0, 0.4).y + 0.006, 0.42)], |k| k.block(mid(0.0, 0.5), [-0.02, 0.006], mid(0.0, 0.11), 0.002));
        k.at(&[tr(0.0, body(0.0, 0.66).y - 0.004, 0.67)], |k| k.block(mid(0.0, 0.5), [-0.006, 0.03], mid(0.0, 0.11), 0.002));
        k.mat("handles", "metal.black");
        both(k, |k| {
            for y in [1.56, 2.5] {
                let p = body(line.u(y), 0.84);
                k.slab([p.x - 0.012, p.x + 0.026], mid(y, 0.19), mid(p.z, 0.026), 0.012, 0.008, 3, 2);
            }
        });
        // Mirrors.
        k.mat_soft("body.mirrors", "paint.car");
        both(k, |k| {
            let p = v(0.84, 3.0, 1.0);
            k.soft_by([p.x, p.x + 0.17], [p.y - 0.05, p.y + 0.07], [p.z - 0.06, p.z + 0.08], 0.05, 0.0, 4, &|q| v(q.x, q.y - (q.x - p.x) * 0.2, q.z));
            k.mat("gaps", "plastic.black");
            k.limb(&[(v(0.74, 3.02, 0.92), 0.03), (v(0.88, 3.0, 0.97), 0.024)], 10, 0.7);
            k.mat("glass", "screen");
            k.block([p.x + 0.02, p.x + 0.155], [p.y - 0.095, p.y - 0.045], [p.z - 0.04, p.z + 0.06], 0.004);
            k.mat_soft("body.mirrors", "paint.car");
        });
        k.mat("underbody", "plastic.black");
        k.block(mid(0.0, 1.3), [0.35, 4.25], [0.17, 0.4], 0.0);
        for c in axles {
            k.block(mid(0.0, 1.22), mid(c, ry_ * 2.6), [0.2, (rz_ * 2.4).min(0.84)], 0.0);
        }
    });
    for (i, c) in axles.into_iter().enumerate() {
        both(k, |k| k.at(&[tr(0.862 * sx - 0.0, c * sy, r), ry(90.0), rz(20.0 * i as f64)], |k| wheel(k, r, (0.215 * sx).min(r * 0.8))));
    }
}

/// Wheel around the Z axis; its outer face is at z = 0.
fn wheel(k: &mut Kit, r: f64, wide: f64) {
    k.mat("tyres", "rubber");
    let s = wide * 0.12;
    k.hoop(
        0.0,
        0.0,
        &[
            (r * 0.7, -s * 0.6),
            (r * 0.86, 0.0),
            (r * 0.955, -s * 0.5),
            (r, -s * 1.8),
            (r, -wide + s * 1.8),
            (r * 0.955, -wide + s * 0.5),
            (r * 0.7, -wide),
        ],
        40,
    );
    k.mat("gaps", "plastic.black");
    k.cylinder(0.0, 0.0, [-wide * 0.95, -wide * 0.45], r * 0.71, 0.0, 32);
    k.mat("wheels", "aluminium");
    k.hoop(0.0, 0.0, &[(r * 0.66, -wide * 0.5), (r * 0.66, -s * 0.9), (r * 0.7, -s * 0.3), (r * 0.72, -s * 0.8), (r * 0.72, -wide * 0.5)], 40);
    for i in 0..5 {
        k.at(&[rz(72.0 * f64::from(i))], |k| {
            for e in [-1.0, 1.0] {
                let ring = |x: f64, y: f64, wide: f64, z: f64| {
                    let y = e * y;
                    vec![v(x, y - wide, z - s * 1.6), v(x, y + wide, z - s * 1.6), v(x, y + wide * 0.7, z), v(x, y - wide * 0.7, z)]
                };
                k.skin(
                    &[
                        ring(r * 0.1, r * 0.035, r * 0.04, -s * 1.3),
                        ring(r * 0.4, r * 0.06, r * 0.032, -s * 1.1),
                        ring(r * 0.68, r * 0.13, r * 0.03, -s * 0.8),
                    ],
                    false,
                );
            }
        });
    }
    k.lathe(0.0, 0.0, &[(r * 0.16, -wide * 0.4), (r * 0.16, -s * 1.3), (r * 0.12, -s * 0.9), (r * 0.08, -s * 0.9)], 24);
}

/// City bicycle on its stand.
fn bicycle(k: &mut Kit, w: f64, d: f64, h: f64) {
    let r = (d * 0.196).min(h * 0.34);
    let (back, front) = (v(0.0, r, r), v(0.0, d - r, r));
    let s = r / 0.343;
    let base = front.y - back.y;
    // Along the bicycle from the back axle, and up.
    let at = |y: f64, z: f64| v(0.0, back.y + base * y, z * h);
    let (crank, seat, saddle) = (at(0.41, 0.27), at(0.23, 0.76), at(0.2, 0.92));
    let (head, neck, stem) = (at(0.775, 0.83), at(0.815, 0.7), at(0.76, 0.925));
    k.mat("tyres", "rubber");
    for c in [back, front] {
        k.at(&[tr(0.0, c.y, c.z), ry(90.0)], |k| {
            k.mat("tyres", "rubber");
            let t = 0.018 * s;
            k.band(&circle(0.0, 0.0, 0.0, r - t, 48), t, 8);
            k.mat("wheels", "aluminium");
            k.hoop(0.0, 0.0, &[(r - t * 2.9, -t * 0.7), (r - t * 1.5, -t * 0.7), (r - t * 1.5, t * 0.7), (r - t * 2.9, t * 0.7)], 48);
            k.cylinder(0.0, 0.0, mid(0.0, 0.07 * s), 0.016 * s, 0.002, 12);
            for i in 0..24 {
                let (a, side) = (f64::from(i) * 15.0f64, if i % 2 == 0 { 1.0 } else { -1.0 });
                let ((s1, c1), (s2, c2)) = ((a + 40.0 * if i % 4 < 2 { 1.0 } else { -1.0 }).to_radians().sin_cos(), a.to_radians().sin_cos());
                k.tube(&[v(0.015 * s * c1, 0.015 * s * s1, 0.028 * s * side), v((r - t * 2.6) * c2, (r - t * 2.6) * s2, 0.0)], 0.0011 * s, 3);
            }
        });
    }
    let q = 0.016 * s;
    k.mat("frame", "lacquer.green");
    k.tube(&[crank, seat + (seat - crank) * 0.04], q, 14);
    k.tube(&[head + (head - neck) * 0.12, neck - (head - neck) * 0.12], q * 1.2, 14);
    k.tube(&[crank, neck], q * 1.1, 14);
    k.tube(&[seat - (seat - crank) * 0.06, head], q, 14);
    k.at(&[tr(crank.x, crank.y, crank.z), ry(90.0)], |k| k.cylinder(0.0, 0.0, mid(0.0, 0.07 * s), q * 1.3, 0.002, 16));
    for x in [-1.0, 1.0] {
        let side = v(x * 0.05 * s, 0.0, 0.0);
        k.tube(&[crank + side * 0.6, back + side], q * 0.55, 8);
        k.tube(&[seat - (seat - crank) * 0.08 + side * 0.3, back + side], q * 0.5, 8);
        // Fork, bent forward at its end.
        k.tube(&bend(&[neck + side * 0.7, lerp3(neck, front, 0.72) + side * 0.95 - v(0.0, 0.018 * s, 0.0), front + side], 0.1 * s), q * 0.65, 10);
    }
    k.tube(&[neck + v(-0.045 * s, 0.0, 0.0), neck + v(0.045 * s, 0.0, 0.0)], q * 0.9, 10);
    k.mat("metal", "chrome");
    k.tube(&[seat, saddle - v(0.0, 0.0, 0.01 * h)], q * 0.8, 12);
    let bar = stem + v(0.0, base * 0.03, 0.02 * h);
    k.tube(&[head, stem + v(0.0, 0.0, 0.004 * h)], q * 0.8, 12);
    k.tube(&[stem, bar], q * 0.9, 10);
    let hw = w * 0.5 - q;
    let grip = v(0.0, -base * 0.09, h - bar.z - q);
    let line = bend(
        &[bar + v(-hw, 0.0, 0.0) + grip, bar + v(-hw * 0.72, 0.0, grip.z), bar, bar + v(hw * 0.72, 0.0, grip.z), bar + v(hw, 0.0, 0.0) + grip],
        0.07 * s,
    );
    k.tube(&line, q * 0.7, 10);
    k.mat("saddle", "leather.brown");
    for x in [-1.0, 1.0] {
        let p = bar + v(x * hw, 0.0, 0.0) + grip;
        k.tube(&[p, lerp3(p, bar + v(x * hw * 0.72, 0.0, grip.z), 0.95)], q * 0.98, 10);
    }
    k.at(&[tr(0.0, saddle.y, saddle.z)], |k| {
        let ring = |y: f64, wide: f64, low: f64, high: f64| {
            oval(0.0, 0.0, 0.0, wide * s, (high - low) * 0.5 * s, 2.6, 14)
                .iter()
                .map(|p| v(p.x, y * s, p.y + (low + high) * 0.5 * s))
                .collect::<Ring>()
        };
        k.skin(
            &[
                ring(-0.12, 0.05, 0.0, 0.03),
                ring(-0.105, 0.075, -0.012, 0.042),
                ring(-0.05, 0.07, -0.012, 0.036),
                ring(0.0, 0.036, -0.012, 0.028),
                ring(0.1, 0.02, -0.01, 0.024),
                ring(0.135, 0.016, -0.004, 0.018),
            ],
            false,
        );
    });
    // Cranks, pedals and chain.
    k.mat("metal", "chrome");
    let turn = |k: &mut Kit, x: f64, c: Vec3, r: f64, z: Span, sides: usize| {
        k.at(&[tr(x, c.y, c.z), ry(90.0)], |k| k.hoop(0.0, 0.0, &[(r * 0.86, z[0]), (r, z[0]), (r, z[1]), (r * 0.86, z[1])], sides))
    };
    let side = 0.045 * s;
    turn(k, side, crank, 0.085 * s, [-0.002 * s, 0.002 * s], 36);
    turn(k, side, back, 0.036 * s, [-0.002 * s, 0.002 * s], 20);
    for i in 0..5 {
        let (sin, cos) = (72.0 * f64::from(i)).to_radians().sin_cos();
        k.tube(&[crank + v(side, 0.0, 0.0), crank + v(side, 0.078 * s * cos, 0.078 * s * sin)], 0.005 * s, 6);
    }
    for x in [-1.0, 1.0] {
        let foot = crank + v(x * 0.075 * s, x * 0.16 * s, 0.03 * s * x);
        k.mat("metal", "chrome");
        k.limb(&[(crank + v(x * 0.05 * s, 0.0, 0.0), 0.012 * s), (foot, 0.009 * s)], 8, 1.0);
        k.mat("pedals", "plastic.black");
        k.block([foot.x.min(foot.x + x * 0.09 * s), foot.x.max(foot.x + x * 0.09 * s)], mid(foot.y, 0.07 * s), mid(foot.z, 0.02 * s), 0.004 * s);
    }
    k.mat("chain", "metal.black");
    let link = 0.0035 * s;
    for e in [-1.0, 1.0] {
        k.tube(&[crank + v(side, 0.0, 0.085 * s * e), back + v(side, 0.0, 0.036 * s * e)], link, 5);
    }
    // Mudguards over the back halves of the wheels, lamps and the stand.
    k.mat("mudguards", "metal.black");
    for (c, from, to) in [(back, 10.0, 185.0), (front, 60.0, 185.0)] {
        let ring = |a: f64| {
            let (s1, c1) = f64::to_radians(a).sin_cos();
            [(-0.026, 1.03), (0.026, 1.03), (0.02, 1.052), (-0.02, 1.052)].map(|(x, q)| v(x * s, c.y + r * q * c1, c.z + r * q * s1)).to_vec()
        };
        k.skin(&spread([from, to], 20).map(ring).collect::<Vec<_>>(), false);
    }
    k.mat("lamps", "lacquer.white");
    k.at(&[tr(0.0, neck.y + 0.045 * s, neck.z + 0.06 * h), rx(-90.0)], |k| {
        k.lathe(0.0, 0.0, &[(0.012 * s, 0.0), (0.03 * s, 0.02 * s), (0.032 * s, 0.05 * s), (0.02 * s, 0.056 * s)], 20)
    });
    k.mat("lamps.rear", "plastic.red");
    k.block(mid(0.0, 0.04 * s), mid(seat.y - 0.03 * s, 0.03 * s), mid(seat.z + 0.02 * h, 0.03 * s), 0.004 * s);
    k.mat("metal", "chrome");
    k.tube(&[crank + v(-0.03 * s, -0.05 * s, -0.01 * s), v(-0.16 * s, crank.y - 0.09 * s, 0.008 * s)], q * 0.55, 8);
}

fn lerp3(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    a + (b - a) * t
}
