//! A person standing at ease, facing +Y: gives a room its scale.

use bidcad_geom::Vec3;

use super::build::Args;
use super::kit::{Kit, Ring, egg, v};

/// Drawn 0.5 wide, 0.35 deep and 1.72 tall in jumper, trousers and shoes.
pub(super) fn make(_id: &str, a: &Args, k: &mut Kit) {
    let (sx, sy, sz) = (a.w / 0.5, a.d / 0.35, a.h / 1.72);
    k.at(&[super::kit::scale(sx, sy, sz)], |k| {
        const CY: f64 = 0.155;
        // Section: height, half width, behind and in front of the middle line, its offset in y.
        let ring = |x: f64, (z, wide, back, front, dy): (f64, f64, f64, f64, f64), e: f64, n: usize| -> Ring {
            egg(x, CY + dy, z, wide, [back, front], e, n)
        };
        k.mat_soft("jumper", "fabric.blue");
        k.skin(
            &[
                (0.86, 0.150, 0.098, 0.088, 0.0),
                (0.862, 0.168, 0.112, 0.102, 0.0),
                (0.90, 0.170, 0.114, 0.103, 0.0),
                (1.02, 0.160, 0.104, 0.104, 0.002),
                (1.14, 0.165, 0.104, 0.112, 0.002),
                (1.26, 0.176, 0.112, 0.116, 0.0),
                (1.33, 0.184, 0.110, 0.108, -0.004),
                (1.375, 0.184, 0.102, 0.096, -0.007),
                (1.41, 0.160, 0.088, 0.080, -0.010),
                (1.438, 0.112, 0.072, 0.065, -0.012),
                (1.462, 0.074, 0.060, 0.056, -0.012),
                (1.48, 0.062, 0.058, 0.056, -0.010),
                (1.482, 0.055, 0.050, 0.048, -0.010),
            ]
            .map(|s| ring(0.0, s, 2.3, 28)),
            false,
        );
        for x in [-1.0, 1.0] {
            // Sleeves hang from round shoulders, elbows a little bent.
            k.mat_soft("jumper", "fabric.blue");
            let arm = |x_: f64, y: f64, z: f64| v(x * x_, CY + y, z);
            k.limb(
                &[
                    (arm(0.158, -0.008, 1.402), 0.02),
                    (arm(0.161, -0.008, 1.396), 0.036),
                    (arm(0.167, -0.008, 1.38), 0.048),
                    (arm(0.176, -0.008, 1.35), 0.055),
                    (arm(0.185, -0.009, 1.31), 0.056),
                    (arm(0.196, -0.012, 1.24), 0.051),
                    (arm(0.208, -0.014, 1.12), 0.045),
                    (arm(0.212, -0.004, 1.06), 0.043),
                    (arm(0.212, 0.016, 0.96), 0.039),
                    (arm(0.208, 0.036, 0.872), 0.034),
                    (arm(0.208, 0.037, 0.866), 0.03),
                ],
                14,
                1.0,
            );
            hand(k, x, CY);
            k.mat_soft("trousers", "fabric.dark");
            k.skin(
                &[
                    (0.045, 0.050, 0.062, 0.060, -0.012),
                    (0.05, 0.056, 0.068, 0.066, -0.012),
                    (0.10, 0.056, 0.066, 0.064, -0.010),
                    (0.30, 0.060, 0.072, 0.062, -0.012),
                    (0.48, 0.063, 0.066, 0.066, 0.0),
                    (0.62, 0.072, 0.076, 0.076, 0.002),
                    (0.76, 0.079, 0.092, 0.084, 0.0),
                    (0.84, 0.080, 0.098, 0.086, 0.0),
                    (0.90, 0.076, 0.096, 0.084, 0.0),
                ]
                .map(|s| ring(x * (0.105 - 0.027 * (s.0 / 0.9)), s, 2.2, 22)),
                false,
            );
            shoe(k, x * 0.108, CY);
        }
        head(k, CY - 0.004);
    });
}

fn hand(k: &mut Kit, x: f64, cy: f64) {
    k.mat_soft("skin", "skin");
    let p = |out: f64, y: f64, z: f64| v(x * out, cy + y, z);
    // Palm with loosely curled fingers, thumb in front.
    let line: [(Vec3, f64); 7] = [
        (p(0.207, 0.036, 0.89), 0.022),
        (p(0.207, 0.04, 0.855), 0.024),
        (p(0.207, 0.046, 0.82), 0.036),
        (p(0.206, 0.05, 0.785), 0.037),
        (p(0.202, 0.05, 0.745), 0.031),
        (p(0.194, 0.047, 0.712), 0.024),
        (p(0.186, 0.042, 0.695), 0.012),
    ];
    k.at(&[super::kit::tr(x * 0.205, 0.0, 0.0), super::kit::scale(0.5, 1.0, 1.0), super::kit::tr(-x * 0.205, 0.0, 0.0)], |k| k.limb(&line, 12, 1.0));
    k.limb(
        &[(p(0.202, 0.062, 0.835), 0.012), (p(0.194, 0.086, 0.795), 0.0115), (p(0.188, 0.092, 0.765), 0.01), (p(0.186, 0.092, 0.75), 0.005)],
        8,
        1.0,
    );
}

fn shoe(k: &mut Kit, x: f64, cy: f64) {
    let ring = |z: f64, i: f64, toe: f64| -> Ring { egg(x, cy + 0.03, z, 0.047 - i, [0.112 - i, 0.158 - i - toe], 2.7, 24) };
    k.mat("soles", "rubber");
    k.skin(&[ring(0.0, 0.003, 0.0), ring(0.004, 0.0, 0.0), ring(0.018, 0.0, 0.0), ring(0.02, 0.003, 0.0)], false);
    k.mat_soft("shoes", "leather.black");
    let top = |z: f64, wide: f64, back: f64, front: f64| -> Ring { egg(x, cy - 0.012, z, wide, [back, front], 2.4, 24) };
    k.skin(
        &[
            ring(0.018, 0.003, 0.0),
            ring(0.035, 0.002, 0.006),
            top(0.052, 0.045, 0.07, 0.175),
            top(0.066, 0.043, 0.068, 0.13),
            top(0.082, 0.042, 0.064, 0.082),
            top(0.1, 0.041, 0.06, 0.056),
        ],
        false,
    );
}

fn head(k: &mut Kit, cy: f64) {
    k.mat_soft("skin", "skin");
    k.limb(&[(v(0.0, cy - 0.016, 1.42), 0.056), (v(0.0, cy - 0.012, 1.48), 0.048), (v(0.0, cy - 0.006, 1.55), 0.047)], 18, 1.0);
    // From under the chin to the crown: height, half width, back, front.
    let ring = |(z, wide, back, front): (f64, f64, f64, f64), grow: f64| egg(0.0, cy + 0.008, z, wide + grow, [back + grow, front + grow], 2.15, 28);
    k.skin(
        &[
            (1.492, 0.018, -0.02, 0.066),
            (1.496, 0.032, 0.0, 0.080),
            (1.51, 0.047, 0.03, 0.088),
            (1.535, 0.058, 0.066, 0.089),
            (1.565, 0.066, 0.084, 0.088),
            (1.60, 0.071, 0.094, 0.084),
            (1.63, 0.073, 0.098, 0.087),
            (1.66, 0.073, 0.098, 0.086),
            (1.685, 0.066, 0.088, 0.074),
            (1.70, 0.046, 0.066, 0.052),
            (1.707, 0.022, 0.03, 0.026),
        ]
        .map(|s| ring(s, 0.0)),
        false,
    );
    // Nose, brow and ears.
    let f = cy + 0.092;
    k.limb(
        &[
            (v(0.0, f - 0.006, 1.622), 0.006),
            (v(0.0, f + 0.004, 1.6), 0.0085),
            (v(0.0, f + 0.013, 1.58), 0.0115),
            (v(0.0, f + 0.006, 1.57), 0.01),
            (v(0.0, f - 0.006, 1.566), 0.006),
        ],
        10,
        1.0,
    );
    for x in [-1.0, 1.0] {
        k.limb(
            &[
                (v(x * 0.071, cy - 0.004, 1.566), 0.006),
                (v(x * 0.076, cy - 0.008, 1.585), 0.012),
                (v(x * 0.078, cy - 0.012, 1.61), 0.015),
                (v(x * 0.074, cy - 0.01, 1.63), 0.008),
            ],
            8,
            0.6,
        );
    }
    // Short hair: a cap that leaves the face free.
    k.mat_soft("hair", "hair");
    let g = 0.009;
    let cap = |(z, wide, back, front): (f64, f64, f64, f64), hairline: f64| -> Ring {
        ring((z, wide, back, front), g)
            .iter()
            .map(|p| {
                // In front of the hairline the cap lies under the skin.
                let ahead = ((p.y - (cy + hairline)) / 0.012).clamp(0.0, 1.0);
                v(p.x * (1.0 - 0.18 * ahead), p.y - (p.y - cy) * 0.22 * ahead, p.z)
            })
            .collect()
    };
    k.skin(
        &[
            cap((1.53, 0.045, 0.056, 0.05), -0.045),
            cap((1.55, 0.062, 0.076, 0.06), -0.03),
            cap((1.585, 0.069, 0.091, 0.07), -0.018),
            cap((1.62, 0.072, 0.097, 0.08), 0.012),
            cap((1.645, 0.073, 0.099, 0.086), 0.03),
            cap((1.665, 0.072, 0.097, 0.084), 0.2),
            cap((1.69, 0.064, 0.086, 0.074), 0.2),
            cap((1.707, 0.048, 0.066, 0.054), 0.2),
            cap((1.713, 0.02, 0.03, 0.026), 0.2),
        ],
        false,
    );
}
