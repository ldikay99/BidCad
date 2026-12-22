//! Trees, shrubs and pot plants. The same seed always grows the same plant; each is fitted to
//! its width, depth and height at the end. Leaves are open surfaces of a few triangles.

use bidcad_geom::Vec3;

use super::build::{Args, space};
use super::kit::{Kit, Rng, count, lerp, v};

/// Most leaves of one plant.
const MOST: usize = 16_000;

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let (w, d, h) = (a.w, a.d, a.h);
    let mut rng = Rng::new(a.get("seed") + 0.5);
    match id {
        "tree" => tree(k, w, d, h, &mut rng),
        "tree.conifer" => conifer(k, w, d, h, &mut rng),
        "tree.palm" => palm(k, w, d, h, &mut rng),
        "shrub" => shrub(k, w, d, h, &mut rng),
        "hedge" => hedge(k, w, d, h, &mut rng),
        _ => grass(k, w, d, h, &mut rng),
    }
    k.fit(space(id, a), true);
}

/// Unit vector in any direction.
fn anywhere(rng: &mut Rng) -> Vec3 {
    let (z, a) = (rng.f(-1.0, 1.0), rng.f(0.0, std::f64::consts::TAU));
    let r = (1.0 - z * z).max(0.0).sqrt();
    v(r * a.cos(), r * a.sin(), z)
}

/// Chooses between the light and the dark leaves.
fn leaves(k: &mut Kit, dark: bool) {
    if dark { k.mat("leaves.dark", "leaf.dark") } else { k.mat("leaves", "leaf") }
}

/// A trunk that divides into limbs; twigs carry clumps of leaves that together make the crown.
fn tree(k: &mut Kit, w: f64, d: f64, h: f64, rng: &mut Rng) {
    let (rx, ry, cy) = (w * 0.5, d * 0.5, d * 0.5);
    let size = (w + d + h) / 15.0;
    let (fork, low) = (h * 0.3, h * 0.27);
    let (cz, rz) = ((h + low) * 0.5, (h - low) * 0.5);
    let r = 0.024 * h.min(w * 1.6);
    let sway = v(rng.f(-0.02, 0.02) * w, rng.f(-0.02, 0.02) * d, 0.0);
    k.mat_soft("trunk", "bark");
    let top = v(sway.x * 2.0, cy + sway.y * 2.0, fork);
    k.limb(
        &[
            (v(0.0, cy, 0.0), r * 1.6),
            (v(0.0, cy, h * 0.02), r * 1.15),
            (v(sway.x, cy + sway.y, fork * 0.5), r),
            (top, r * 0.92),
            (top + v(-sway.x, -sway.y, h * 0.1), r * 0.7),
        ],
        12,
        1.0,
    );
    // Main limbs, evenly around, some higher than others.
    let limbs = 7;
    let mut hubs: Vec<Vec3> = vec![v(0.0, cy, fork + h * 0.1)];
    let first = rng.f(0.0, 1.0);
    for i in 0..limbs {
        let a = std::f64::consts::TAU * (i as f64 + first + rng.f(-0.15, 0.15)) / limbs as f64;
        let out = if i % 2 == 0 { 0.5 } else { 0.32 };
        let end = v(rx * out * a.cos(), cy + ry * out * a.sin(), if i % 2 == 0 { cz - rz * 0.1 } else { cz + rz * 0.34 });
        let start = lerp3(v(0.0, cy, fork * 0.86), v(-sway.x, cy - sway.y, fork + h * 0.09), i as f64 / limbs as f64);
        let middle = lerp3(start, end, 0.45) + v(0.0, 0.0, -h * 0.02);
        k.limb(&[(start, r * 0.55), (middle, r * 0.42), (end, r * 0.24)], 7, 1.0);
        hubs.extend([middle, end]);
    }
    // Clumps: a golden spiral over an egg gives an even crown, chance roughens it.
    let clumps = 120;
    let each = ((9000.0 * (size * size).clamp(0.3, 1.4)) as usize).min(MOST) / clumps;
    let leaf = 0.155 * size.max(0.4).powf(0.35).min(1.6) * (size / size.max(0.4));
    for i in 0..clumps {
        let t = (i as f64 + 0.5) / clumps as f64;
        let (up, a) = (1.0 - 2.0 * t * 0.92, i as f64 * 2.399_963 + rng.f(-0.3, 0.3));
        let depth = if i % 4 == 0 { rng.f(0.35, 0.6) } else { rng.f(0.72, 0.92) };
        // Wider below the middle than above it.
        let wide = (1.0 - up * up).max(0.0).sqrt() * (1.0 - 0.14 * up);
        let c = v(rx * wide * depth * a.cos(), cy + ry * wide * depth * a.sin(), cz + rz * up * depth);
        let near = hubs.iter().copied().min_by(|p, q| (*p - c).len().total_cmp(&(*q - c).len())).unwrap_or(c);
        k.mat_soft("trunk", "bark");
        let elbow = lerp3(near, c, 0.5) + v(0.0, 0.0, -0.04 * (near - c).len());
        k.limb(&[(near, r * 0.15), (elbow, r * 0.1), (c, r * 0.04)], 5, 1.0);
        let spread = v(rx * 0.25, ry * 0.25, rz * 0.21) * rng.f(0.8, 1.2);
        leaves(k, rng.f(0.0, 1.0) < 0.35);
        for _ in 0..each {
            let q = anywhere(rng);
            let q = q * rng.f(0.25, 1.0).cbrt();
            let p = c + v(q.x * spread.x, q.y * spread.y, q.z * spread.z);
            let out = (q + anywhere(rng) * 0.8 + v(0.0, 0.0, -0.25)).normalized();
            let l = leaf * rng.f(0.7, 1.25);
            k.leaf(p, out * l, l * 0.62, l * 0.12, 1);
        }
    }
}

fn lerp3(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    a + (b - a) * t
}

/// Whorls of drooping branches, each a flat spray of needles.
fn conifer(k: &mut Kit, w: f64, d: f64, h: f64, rng: &mut Rng) {
    let (rx, ry, cy) = (w * 0.5, d * 0.5, d * 0.5);
    let r = 0.014 * h.min(w * 2.4);
    k.mat_soft("trunk", "bark");
    k.limb(&[(v(0.0, cy, 0.0), r * 1.5), (v(0.0, cy, h * 0.03), r * 1.1), (v(0.0, cy, h * 0.6), r * 0.5), (v(0.0, cy, h * 0.97), r * 0.08)], 10, 1.0);
    let whorls = 26;
    for i in 0..whorls {
        let t = i as f64 / (whorls - 1) as f64;
        let z = lerp(h * 0.09, h * 0.965, t.powf(0.92));
        let reach = (1.0 - t).powf(0.85) * 0.97 + 0.03;
        let n = 6 + (7.0 * reach) as usize;
        let turn = rng.f(0.0, 1.0);
        for j in 0..n {
            let a = std::f64::consts::TAU * (j as f64 + turn + rng.f(-0.2, 0.2)) / n as f64;
            let l = reach * rng.f(0.8, 1.0);
            let dir = v(rx * l * a.cos(), ry * l * a.sin(), 0.0);
            let long = dir.len();
            let fall = long * lerp(0.42, -0.25, t);
            let at = |s: f64| v(dir.x * s, cy + dir.y * s, z - fall * s + long * 0.16 * s * s);
            k.mat_soft("trunk", "bark");
            k.limb(&[(at(0.0), r * 0.3 * (1.0 - t * 0.7)), (at(0.9), r * 0.05)], 4, 1.0);
            leaves(k, !(i + j).is_multiple_of(3));
            // Side twigs, long near the trunk's third and short at the tip.
            let twigs = count(long, h * 0.012, 5, 14);
            for m in 0..twigs {
                let s = (m as f64 + 0.8) / twigs as f64;
                let side = v(-a.sin(), a.cos(), 0.0);
                let size = long * 0.34 * (1.05 - s) + h * 0.016;
                for e in [-1.0, 1.0] {
                    let along = (dir * (1.0 / long.max(1e-9)) * 0.75 + side * e).normalized() * (size * rng.f(0.85, 1.1));
                    k.leaf(at(s * 0.95), along + v(0.0, 0.0, -size * 0.12), size * 0.34, size * 0.16, 1);
                }
            }
            let tip = dir * (1.0 / long.max(1e-9)) * (h * 0.03);
            k.leaf(at(0.93), tip, h * 0.012, 0.0, 1);
        }
    }
    leaves(k, false);
    for j in 0..6 {
        let a = f64::from(j) * 1.047;
        k.leaf(v(0.0, cy, h * 0.95), v(rx * 0.05 * a.cos(), ry * 0.05 * a.sin(), h * 0.05), h * 0.012, 0.0, 1);
    }
}

/// Ringed leaning trunk under a crown of feathered fronds.
fn palm(k: &mut Kit, w: f64, d: f64, h: f64, rng: &mut Rng) {
    let (rx, ry, cy) = (w * 0.5, d * 0.5, d * 0.5);
    let r = 0.022 * h.min(w * 2.2);
    let crown = v(0.0, cy, h * 0.8);
    let lean = rng.f(-0.06, 0.06) * w;
    k.mat("trunk", "bark");
    let rings = 22;
    let line: Vec<(Vec3, f64)> = (0..=rings * 2)
        .map(|i| {
            let t = f64::from(i) / f64::from(rings * 2);
            let wide = lerp(1.0, 0.66, t) + 0.55 * (1.0 - t * 14.0).max(0.0);
            (v(lean * (std::f64::consts::PI * t).sin(), cy, crown.z * t), r * wide * if i % 2 == 0 { 1.0 } else { 0.9 })
        })
        .collect();
    k.limb(&line, 12, 1.0);
    let fronds = 24;
    for i in 0..fronds {
        let t = f64::from(i) / f64::from(fronds - 1);
        let a = f64::from(i) * 2.399_963 + rng.f(-0.15, 0.15);
        // The first hang, the last stand up.
        let (rise, reach) = (lerp(-0.1, 0.95, t), lerp(0.86, 0.62, t * t) * rng.f(0.92, 1.05));
        let out = v(rx * a.cos(), ry * a.sin(), 0.0) * reach;
        let long = out.len();
        let at = |s: f64| crown + out * (s * (1.0 - 0.16 * s * s)) + v(0.0, 0.0, long * (rise * s - (0.62 + 0.42 * rise) * s * s * s) + r * 0.5);
        k.mat_soft("stalks", "leaf");
        let spine: Vec<(Vec3, f64)> = (0..=6).map(|j| (at(f64::from(j) / 6.0), r * lerp(0.2, 0.03, f64::from(j) / 6.0))).collect();
        k.limb(&spine, 5, 0.7);
        leaves(k, i % 3 == 0);
        let leaflets = 30;
        for j in 0..leaflets {
            let s = lerp(0.16, 0.985, f64::from(j) / f64::from(leaflets - 1));
            let (p, ahead) = (at(s), (at((s + 0.02).min(1.0)) - at((s - 0.02).max(0.0))).normalized());
            let side = ahead.cross(Vec3::Z).normalized();
            let l = long * 0.3 * (std::f64::consts::PI * (0.12 + 0.8 * s)).sin();
            for e in [-1.0, 1.0] {
                let along = (side * e + ahead * 0.75 + v(0.0, 0.0, 0.12)).normalized() * l;
                k.leaf(p, along, l * 0.13, l * 0.42, 1);
            }
        }
    }
}

/// Many stems from the ground, leaves all over a low dome.
fn shrub(k: &mut Kit, w: f64, d: f64, h: f64, rng: &mut Rng) {
    let (rx, ry, cy) = (w * 0.5, d * 0.5, d * 0.5);
    let size = (w + d + h) / 2.7;
    let stems = 22;
    let each = ((2600.0 * (size * size).clamp(0.4, 4.0)) as usize) / stems;
    let leaf = 0.058 * size.powf(0.5);
    for i in 0..stems {
        let (t, a) = ((i as f64 + 0.5) / stems as f64, i as f64 * 2.399_963);
        let out = t.sqrt() * 0.78;
        let c = v(rx * out * a.cos(), cy + ry * out * a.sin(), h * (0.28 + 0.46 * (1.0 - out * out)) * rng.f(0.85, 1.1));
        let root = v(rx * 0.1 * a.cos(), cy + ry * 0.1 * a.sin(), 0.0);
        k.mat_soft("trunk", "bark");
        k.limb(&[(root, size * 0.011), (lerp3(root, c, 0.5) + v(0.0, 0.0, h * 0.05), size * 0.007), (c, size * 0.003)], 5, 1.0);
        leaves(k, rng.f(0.0, 1.0) < 0.4);
        for _ in 0..each {
            let q = anywhere(rng);
            let q = q * rng.f(0.2, 1.0).cbrt();
            let p = c + v(q.x * rx * 0.36, q.y * ry * 0.36, q.z * h * 0.27);
            let l = leaf * rng.f(0.7, 1.2);
            let along = (q + anywhere(rng) * 0.6 + v(0.0, 0.0, 0.25)).normalized() * l;
            k.leaf(v(p.x, p.y, p.z.max(l * 0.6)), along, l * 0.5, l * 0.1, 1);
        }
    }
}

/// Clipped hedge: a dark core under a dense coat of leaves.
fn hedge(k: &mut Kit, w: f64, d: f64, h: f64, rng: &mut Rng) {
    let (hw, t) = (w * 0.5, 0.06f64.min(w.min(d).min(h) * 0.15));
    k.mat_soft("core", "leaf.dark");
    k.block([-hw + t, hw - t], [t, d - t], [h * 0.02, h - t], t * 0.5);
    k.mat_soft("trunk", "bark");
    let stems = count(w, 0.45, 1, 40);
    for x in super::kit::split([-hw + t, hw - t], stems).0 {
        k.limb(&[(v(x, d * 0.5, 0.0), t * 0.35), (v(x, d * 0.5, h * 0.1), t * 0.3)], 6, 1.0);
    }
    // Faces: middle, half sizes along two directions, outward direction.
    let (cy, cz) = (d * 0.5, h * 0.5);
    let faces = [
        (v(0.0, 0.0, cz), v(hw, 0.0, 0.0), v(0.0, 0.0, cz), v(0.0, -1.0, 0.0)),
        (v(0.0, d, cz), v(hw, 0.0, 0.0), v(0.0, 0.0, cz), v(0.0, 1.0, 0.0)),
        (v(-hw, cy, cz), v(0.0, cy, 0.0), v(0.0, 0.0, cz), v(-1.0, 0.0, 0.0)),
        (v(hw, cy, cz), v(0.0, cy, 0.0), v(0.0, 0.0, cz), v(1.0, 0.0, 0.0)),
        (v(0.0, cy, h), v(hw, 0.0, 0.0), v(0.0, cy, 0.0), v(0.0, 0.0, 1.0)),
    ];
    let area: f64 = faces.iter().map(|f| f.1.len() * f.2.len() * 4.0).sum();
    let dense = (560.0 / (t / 0.06).powi(2)).min(MOST as f64 / area);
    let leaf = (0.052 * (560.0 / dense).sqrt().min(3.0)) * (t / 0.06);
    for (c, a, b, n) in faces {
        for _ in 0..(a.len() * b.len() * 4.0 * dense) as usize {
            let p = c + a * rng.f(-0.98, 0.98) + b * rng.f(-0.98, 0.98) - n * (t * rng.f(0.5, 1.3));
            let l = leaf * rng.f(0.75, 1.2);
            leaves(k, rng.f(0.0, 1.0) < 0.45);
            let along = (n * 0.75 + anywhere(rng) * 0.8 + v(0.0, 0.0, 0.15)).normalized() * l;
            k.leaf(v(p.x, p.y, p.z.max(l * 0.5)), along, l * 0.55, l * 0.1, 1);
        }
    }
}

/// Fountain of thin blades with a few seed heads.
fn grass(k: &mut Kit, w: f64, d: f64, h: f64, rng: &mut Rng) {
    let (rx, ry, cy) = (w * 0.5, d * 0.5, d * 0.5);
    let blade = |k: &mut Kit, rng: &mut Rng, reach: f64, high: f64, wide: f64| {
        let a = rng.f(0.0, std::f64::consts::TAU);
        let (s, c) = a.sin_cos();
        let root = v(rx * 0.16 * c * rng.f(0.0, 1.0), cy + ry * 0.16 * s * rng.f(0.0, 1.0), 0.0);
        let at = |t: f64| root + v(rx * reach * c * t.powf(1.6), ry * reach * s * t.powf(1.6), high * (t * 1.55 - 0.62 * t.powi(3)));
        let half = v(-s, c, 0.0) * wide;
        let mut points = Vec::with_capacity(9);
        for i in 0..4 {
            let t = f64::from(i) / 4.0;
            let q = half * (1.0 - 0.6 * t);
            points.extend([at(t) - q, at(t) + q]);
        }
        points.push(at(1.0));
        let tris = (0..3u32).flat_map(|i| [[2 * i, 2 * i + 1, 2 * i + 3], [2 * i, 2 * i + 3, 2 * i + 2]]).chain([[6, 7, 8]]);
        k.add(&points, tris, false);
        at(1.0)
    };
    let wide = 0.0036 * (w + d + h) / 1.9;
    for i in 0..420 {
        match i % 5 {
            0 => k.mat("leaves.dry", "leaf.dry"),
            1 | 2 => leaves(k, true),
            _ => leaves(k, false),
        }
        let (reach, high) = (rng.f(0.35, 0.98), rng.f(0.5, 0.86));
        blade(k, rng, reach, h * high * (1.12 - 0.4 * reach), wide);
    }
    for _ in 0..16 {
        k.mat("leaves.dry", "leaf.dry");
        let (reach, high) = (rng.f(0.1, 0.45), rng.f(0.88, 1.0));
        let tip = blade(k, rng, reach, h * high, wide * 0.4);
        k.mat_soft("flowers", "leaf.dry");
        k.limb(&[(tip - v(0.0, 0.0, h * 0.13), wide * 0.6), (tip - v(0.0, 0.0, h * 0.07), wide * 2.6), (tip, wide * 0.3)], 6, 1.0);
    }
}

/// Large-leaved plant in a ceramic pot: several stems of different heights.
pub(super) fn potted_plant(k: &mut Kit, w: f64, d: f64, h: f64) {
    let (rx, ry, cy) = (w * 0.5, d * 0.5, d * 0.5);
    let pot = (h * 0.24).min(w.min(d) * 0.55);
    let r = (pot * 0.5).min(w.min(d) * 0.3);
    k.mat_soft("pot", "paint.white");
    k.turned(
        0.0,
        cy,
        &[
            (r * 0.66, 0.0),
            (r * 0.72, pot * 0.02),
            (r * 0.92, pot * 0.5),
            (r, pot * 0.95),
            (r * 0.99, pot),
            (r * 0.93, pot),
            (r * 0.91, pot * 0.95),
            (r * 0.9, pot * 0.86),
            (0.0, pot * 0.86),
        ],
        36,
    );
    k.mat("soil", "soil");
    k.cylinder(0.0, cy, [pot * 0.84, pot * 0.88], r * 0.9, 0.0, 28);
    let mut rng = Rng::new(4.0);
    let stems = 6;
    let mut most = Vec::new();
    for i in 0..stems {
        let a = f64::from(i) * 2.399_963 + 0.4;
        let tall = h * lerp(0.94, 0.52, f64::from(i) / f64::from(stems - 1));
        let out = if i == 0 { 0.06 } else { rng.f(0.2, 0.42) };
        let root = v(r * 0.3 * a.cos(), cy + r * 0.3 * a.sin(), pot * 0.8);
        let top = v(rx * out * a.cos(), cy + ry * out * a.sin(), tall);
        let at = |t: f64| lerp3(root, top, t) + v(-a.cos() * rx * 0.05, -a.sin() * ry * 0.05, 0.0) * (std::f64::consts::PI * t).sin();
        k.mat_soft("stalks", "leaf");
        let line: Vec<(Vec3, f64)> = (0..=5).map(|j| (at(f64::from(j) / 5.0), w * lerp(0.013, 0.005, f64::from(j) / 5.0))).collect();
        k.limb(&line, 7, 1.0);
        let leaves_here = 11;
        for j in 0..leaves_here {
            let t = lerp(0.36, 1.0, f64::from(j) / f64::from(leaves_here - 1));
            let b = f64::from(j) * 2.399_963 + a;
            most.push((at(t), b, t));
        }
    }
    for (p, b, t) in most {
        leaves(k, rng.f(0.0, 1.0) < 0.4);
        let l = w.min(d).min(h * 0.6) * rng.f(0.37, 0.5) * lerp(1.0, 0.72, t);
        let up = lerp(0.25, 1.1, t.powi(3)) + rng.f(-0.15, 0.2);
        let dir = v(b.cos(), b.sin(), up).normalized();
        // Short stalk, then the blade.
        let start = p + dir * (l * 0.22);
        k.leaf(start, dir * l, l * 0.5, l * 0.42, 5);
        k.mat_soft("stalks", "leaf");
        k.limb(&[(p, w * 0.004), (start, w * 0.003)], 4, 1.0);
    }
    k.fit([[-rx, rx], [0.0, d], [0.0, h]], false);
}
