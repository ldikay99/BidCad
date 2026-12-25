//! People, facing +Y: they give rooms and streets their scale.
//!
//! All of them are one figure, drawn standing at ease 1.72 m tall and carried to its pose joint
//! by joint. Its builds stretch the same shapes, and coat, bags, caps and hair are added to it.

use bidcad_geom::Vec3;

use super::build::Args;
use super::kit::{Kit, Ring, bend, egg, lerp, rect, rx, rz, scale, smooth, spread, tr, v};
use super::rig::{Bones, dense, spin};

/// The middle line of the figure at rest, from its back.
const CY: f64 = 0.155;
const ACROSS: Vec3 = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
/// The bend of elbow and knee: height at rest, and how far up and down the cloth bends with it.
const ELBOW: (f64, f64) = (1.1, 0.055);
const KNEE: (f64, f64) = (0.51, 0.085);

/// What differs from one person to another.
struct Look {
    /// Widths against the usual, and how far the belly goes ahead.
    shoulders: f64,
    waist: f64,
    hips: f64,
    belly: f64,
    limbs: f64,
    head: f64,
    hair: usize,
    coat: bool,
    bag: usize,
}

const SHORT: usize = 0;
const LONG: usize = 1;
const TIED: usize = 2;
const BACKPACK: usize = 1;
const HANDBAG: usize = 2;

impl Look {
    fn read(id: &str, a: &Args) -> Look {
        let [shoulders, waist, hips, belly, limbs, head] = match (id, a.count("build")) {
            ("person.child", _) => [0.9, 1.04, 0.94, 1.1, 0.98, 1.24],
            (_, 1) => [0.88, 0.86, 1.03, 0.96, 0.87, 0.97],
            (_, 2) => [1.07, 1.24, 1.12, 1.55, 1.16, 1.02],
            _ => [1.0; 6],
        };
        Look { shoulders, waist, hips, belly, limbs, head, hair: a.count("hair"), coat: a.count("coat") > 0, bag: a.count("bag") }
    }

    /// The trunk at rest with the widths of this build.
    fn trunk(&self, p: Vec3) -> Vec3 {
        let row = |t: &[(f64, f64)]| {
            let i = t.iter().take_while(|r| r.0 < p.z).count();
            match (t.get(i.saturating_sub(1)), t.get(i)) {
                (Some(a), Some(b)) if i > 0 => lerp(a.1, b.1, (p.z - a.0) / (b.0 - a.0)),
                (Some(a), _) => a.1,
                _ => 1.0,
            }
        };
        let wide = row(&[(0.96, self.hips), (1.1, self.waist), (1.25, (self.waist + self.shoulders) * 0.5), (1.34, self.shoulders), (1.44, 1.0)]);
        let deep = row(&[(0.88, lerp(1.0, self.belly, 0.4)), (1.03, self.belly), (1.2, lerp(1.0, self.belly, 0.5)), (1.36, 1.0)]);
        if wide == 1.0 && deep == 1.0 { p } else { v(p.x * wide, if p.y > CY { lerp(CY, p.y, deep) } else { p.y }, p.z) }
    }

    /// How far an arm at rest is moved outwards at a height.
    fn aside(&self, z: f64) -> f64 {
        (self.shoulders - 1.0) * 0.17 + (self.waist - 1.0).max(0.0) * 0.12 * smooth(1.36, 1.1, z)
    }
}

/// Where a hand goes: its wrist (outwards, ahead of the middle line, up), the side the elbow
/// points to, how far the palm turns down from facing the body and the hand bends up, degrees.
#[derive(Clone, Copy)]
struct Arm {
    wrist: [f64; 3],
    elbow: [f64; 3],
    palm: f64,
    lift: f64,
}

/// Where a foot stands on: its heel or its ball, ahead of the middle line and over the ground;
/// how far its toes point up, degrees, and how far it stands outside its usual place.
#[derive(Clone, Copy)]
struct Foot {
    heel: bool,
    y: f64,
    z: f64,
    toes: f64,
    out: f64,
}

/// How a figure stands. Arms and legs: first those at -X.
#[derive(Clone, Copy)]
struct Pose {
    /// The hips from their place at rest: ahead and up.
    hips: [f64; 2],
    /// Degrees: the back bends forward, the chest turns to its left, the head looks down and to
    /// its left.
    lean: f64,
    turn: f64,
    nod: f64,
    look: f64,
    arms: [Arm; 2],
    feet: [Foot; 2],
    seated: bool,
    /// The hand with a handbag, and the one with a telephone.
    bag: usize,
    phone: Option<usize>,
    /// From the back of the space to the middle line at rest.
    back: f64,
}

const HANGING: Arm = Arm { wrist: [0.212, 0.03, 0.873], elbow: [0.3, -1.0, 0.0], palm: 0.0, lift: 0.0 };
const FLAT: Foot = Foot { heel: false, y: BALL, z: 0.0, toes: 0.0, out: 0.0 };
/// The ball and the heel of a foot at rest from the middle line.
const BALL: f64 = 0.11;
const HEEL: f64 = -0.07;

/// The pose of a component; nothing for a figure at rest.
fn pose(id: &str, step: usize, look: &Look) -> Option<Pose> {
    let base = Pose {
        hips: [0.0; 2],
        lean: 0.0,
        turn: 0.0,
        nod: 0.0,
        look: 0.0,
        arms: [HANGING; 2],
        feet: [FLAT; 2],
        seated: false,
        bag: 1,
        phone: None,
        back: CY,
    };
    let swing = |ahead: f64, high: f64| Arm { wrist: [0.208, ahead, high], elbow: [0.3, -1.0, -0.1], palm: 15.0, lift: 4.0 };
    let mut p = match id {
        "person.walking" => {
            let walk = Pose { lean: 3.0, nod: 2.0, back: 0.395, ..base };
            match step {
                0 => Pose {
                    hips: [0.0, -0.046],
                    turn: -7.0,
                    arms: [swing(0.235, 0.96), swing(-0.2, 0.93)],
                    feet: [Foot { toes: -35.0, y: -0.25, ..FLAT }, Foot { heel: true, y: 0.255, toes: 18.0, ..FLAT }],
                    ..walk
                },
                1 => Pose {
                    hips: [0.015, -0.01],
                    arms: [swing(0.07, 0.885), swing(0.0, 0.873)],
                    feet: [Foot { toes: -28.0, y: 0.02, z: 0.065, ..FLAT }, FLAT],
                    ..walk
                },
                _ => Pose {
                    hips: [0.02, -0.022],
                    turn: -4.0,
                    arms: [swing(0.15, 0.91), swing(-0.12, 0.89)],
                    feet: [Foot { toes: -30.0, y: -0.08, ..FLAT }, Foot { y: 0.29, ..FLAT }],
                    ..walk
                },
            }
        }
        "person.sitting" => {
            // On the thighs, or holding the sides of a bag on the lap.
            let hand = match look.bag {
                BACKPACK => Arm { wrist: [0.166, 0.22, 0.74], elbow: [0.6, -1.0, -0.4], palm: 8.0, lift: 72.0 },
                HANDBAG => Arm { wrist: [0.158, 0.17, 0.7], elbow: [0.6, -1.0, -0.4], palm: 8.0, lift: 72.0 },
                _ => Arm { wrist: [0.135, 0.2, 0.655], elbow: [0.5, -1.0, -0.3], palm: 90.0, lift: 6.0 },
            };
            let foot = Foot { y: 0.41 + BALL, out: 0.01, ..FLAT };
            Pose { hips: [0.0, -0.385], nod: 4.0, arms: [hand; 2], feet: [foot, Foot { y: foot.y + 0.05, ..foot }], seated: true, back: 0.21, ..base }
        }
        "person.phone" => {
            let foot = Foot { out: 0.012, ..FLAT };
            Pose {
                hips: [0.0, -0.006],
                nod: 24.0,
                look: -6.0,
                arms: [HANGING, Arm { wrist: [0.075, 0.225, 1.2], elbow: [0.5, -0.4, -1.0], palm: -65.0, lift: 32.0 }],
                feet: [foot, Foot { y: BALL + 0.07, ..foot }],
                bag: 0,
                phone: Some(1),
                ..base
            }
        }
        "person.talking" => {
            let foot = Foot { out: 0.03, ..FLAT };
            Pose {
                hips: [0.0, -0.01],
                look: -14.0,
                turn: -5.0,
                arms: [
                    Arm { wrist: [0.12, 0.18, 1.06], elbow: [0.7, -0.6, -1.0], palm: 25.0, lift: 0.0 },
                    Arm { wrist: [0.25, 0.23, 1.24], elbow: [0.4, -0.5, -1.0], palm: -45.0, lift: -12.0 },
                ],
                feet: [foot, Foot { y: BALL + 0.05, ..foot }],
                bag: 0,
                ..base
            }
        }
        _ => return None,
    };
    if look.bag == HANDBAG && !p.seated {
        // The hand with the bag hangs.
        if let Some(a) = p.arms.get_mut(p.bag) {
            *a = HANGING;
        }
    }
    Some(p)
}

/// A figure at rest or in a pose.
struct Figure<'a> {
    look: &'a Look,
    pose: Option<&'a Pose>,
}

impl Figure<'_> {
    /// The trunk, drawn from the hips to the neck.
    fn trunk(&self, p: Vec3) -> Vec3 {
        let p = self.look.trunk(p);
        let Some(s) = self.pose else { return p };
        let p = spin(p, v(0.0, CY, 0.0), Vec3::Z, s.turn.to_radians() * smooth(0.95, 1.3, p.z));
        let p = spin(p, v(0.0, CY, 0.95), ACROSS, -s.lean.to_radians() * smooth(0.9, 1.15, p.z));
        p + v(0.0, s.hips[0], s.hips[1])
    }

    fn head(&self, p: Vec3) -> Vec3 {
        let neck = v(0.0, CY - 0.012, 1.47);
        let p = if self.look.head == 1.0 { p } else { neck + (p - neck) * lerp(1.0, self.look.head, smooth(1.43, 1.5, p.z)) };
        let Some(s) = self.pose else { return self.trunk(p) };
        let t = smooth(1.42, 1.54, p.z);
        let p = spin(spin(p, neck, ACROSS, -s.nod.to_radians() * t), neck, Vec3::Z, s.look.to_radians() * t);
        self.trunk(p)
    }

    fn arm(&self, x: f64) -> Option<(Bones, Arm)> {
        let s = self.pose?;
        let a = *s.arms.get(usize::from(x > 0.0))?;
        let at = |p: [f64; 3]| v(x * (p[0] + self.look.aside(p[2])), CY + p[1], p[2]);
        let root = self.trunk(v(x * 0.172, CY - 0.008, 1.365));
        let rest = [v(x * 0.172, CY - 0.008, 1.365), v(x * 0.21, CY - 0.012, ELBOW.0), v(x * 0.208, CY + 0.036, 0.87)];
        let lower = if s.seated { 0.0 } else { s.hips[1] };
        let end = at(a.wrist) + v(0.0, s.hips[0], lower);
        Some((Bones::reach(rest, ACROSS, root, end, v(x * a.elbow[0], a.elbow[1], a.elbow[2]), ELBOW.1), a))
    }

    fn sleeve(&self, x: f64, p: Vec3, arm: Option<&(Bones, Arm)>) -> Vec3 {
        let still = p + v(x * self.look.aside(p.z), 0.0, 0.0);
        // The top of the shoulder stays with the trunk, the arm turns below it.
        arm.map_or(still, |a| {
            let t = smooth(1.41, 1.3, p.z);
            if t < 1.0 { self.trunk(still) * (1.0 - t) + a.0.place(p) * t } else { a.0.place(p) }
        })
    }

    fn hand(&self, x: f64, p: Vec3, arm: Option<&(Bones, Arm)>) -> Vec3 {
        let Some((_, a)) = arm else { return self.sleeve(x, p, arm) };
        let wrist = v(x * 0.208, CY + 0.036, 0.87);
        let p = spin(p, wrist, Vec3::Z, x * a.palm.to_radians());
        self.sleeve(x, spin(p, wrist, ACROSS, a.lift.to_radians()), arm)
    }

    fn foot(&self, x: f64, p: Vec3) -> Vec3 {
        let Some(f) = self.pose.and_then(|s| s.feet.get(usize::from(x > 0.0))) else { return p };
        let rest = CY + if f.heel { HEEL } else { BALL };
        // On the ball of a foot the toes stay on the ground.
        let ball = v(0.0, CY + BALL, 0.012);
        let flat = if f.heel || f.z > 0.0 { 0.0 } else { smooth(ball.y - 0.03, ball.y + 0.03, p.y) };
        let p = spin(p, ball, ACROSS, -f.toes.to_radians() * flat);
        spin(p, v(0.0, rest, 0.0), ACROSS, f.toes.to_radians()) + v(x * f.out, CY + f.y - rest, f.z)
    }

    fn leg(&self, x: f64) -> Option<Bones> {
        let s = self.pose?;
        let h = self.look.hips;
        let rest = [v(x * 0.078, CY, 0.925), v(x * 0.09, CY + 0.002, KNEE.0), v(x * 0.103, CY - 0.012, 0.085)];
        let root = v(rest[0].x * h, CY + s.hips[0], rest[0].z + s.hips[1]);
        Some(Bones::reach(rest, ACROSS * -1.0, root, self.foot(x, rest[2]), v(x * 0.08, 1.0, 0.0), KNEE.1))
    }

    /// Clothes that hang from the trunk reach around both legs below the hips.
    fn hang(&self, mut r: Row) -> Row {
        const HIP: f64 = 0.925;
        if r[0] < HIP && self.pose.is_some_and(|p| !p.seated) {
            let hip = self.trunk(v(0.0, CY, HIP));
            for b in [self.leg(-1.0), self.leg(1.0)].iter().flatten() {
                let knee = b.joint();
                let ahead = (knee.y - hip.y) * ((HIP - r[0]) / (hip.z - knee.z).max(0.1)).min(1.0);
                r[2] = r[2].max(0.116 - 1.2 * ahead);
                r[3] = r[3].max(0.108 + 1.2 * ahead);
            }
        }
        r
    }
}

impl Figure<'_> {
    /// Sides of a round shape. Figures in a pose have more joints, a coat or a bag is one shape
    /// more: they do with fewer.
    fn sides(&self, n: usize) -> usize {
        if self.pose.is_some() || self.look.coat || self.look.bag > 0 { n * 3 / 4 } else { n }
    }
}

/// Section of a body: height, half width, behind and in front of the middle line, its offset in y.
type Row = [f64; 5];

fn section(x: f64, [z, wide, back, front, dy]: Row, e: f64, n: usize) -> Ring {
    egg(x, CY + dy, z, wide, [back, front], e, n)
}
fn sections(rows: &[Row], grow: f64, e: f64, n: usize) -> Vec<Ring> {
    rows.iter().map(|[z, w, b, f, dy]| section(0.0, [*z, w + grow, b + grow, f + grow, *dy], e, n)).collect()
}

/// The jumper from hem to neck.
const TRUNK: [Row; 13] = [
    [0.86, 0.150, 0.098, 0.088, 0.0],
    [0.862, 0.168, 0.112, 0.102, 0.0],
    [0.90, 0.170, 0.114, 0.103, 0.0],
    [1.02, 0.160, 0.104, 0.104, 0.002],
    [1.14, 0.165, 0.104, 0.112, 0.002],
    [1.26, 0.176, 0.112, 0.116, 0.0],
    [1.33, 0.184, 0.110, 0.108, -0.004],
    [1.375, 0.184, 0.102, 0.096, -0.007],
    [1.41, 0.160, 0.088, 0.080, -0.010],
    [1.438, 0.112, 0.072, 0.065, -0.012],
    [1.462, 0.074, 0.060, 0.056, -0.012],
    [1.48, 0.062, 0.058, 0.056, -0.010],
    [1.482, 0.055, 0.050, 0.048, -0.010],
];
/// A sleeve, of a round shoulder and an elbow a little bent: height, out, ahead, radius.
const SLEEVE: [Row; 11] = [
    [1.402, 0.158, -0.008, 0.02, 0.0],
    [1.396, 0.161, -0.008, 0.036, 0.0],
    [1.38, 0.167, -0.008, 0.048, 0.0],
    [1.35, 0.176, -0.008, 0.055, 0.0],
    [1.31, 0.185, -0.009, 0.056, 0.0],
    [1.24, 0.196, -0.012, 0.051, 0.0],
    [1.12, 0.208, -0.014, 0.045, 0.0],
    [1.06, 0.212, -0.004, 0.043, 0.0],
    [0.96, 0.212, 0.016, 0.039, 0.0],
    [0.872, 0.208, 0.036, 0.034, 0.0],
    [0.866, 0.208, 0.037, 0.03, 0.0],
];
const LEG: [Row; 9] = [
    [0.045, 0.050, 0.062, 0.060, -0.012],
    [0.05, 0.056, 0.068, 0.066, -0.012],
    [0.10, 0.056, 0.066, 0.064, -0.010],
    [0.30, 0.060, 0.072, 0.062, -0.012],
    [0.48, 0.063, 0.066, 0.066, 0.0],
    [0.62, 0.072, 0.076, 0.076, 0.002],
    [0.76, 0.079, 0.092, 0.084, 0.0],
    [0.84, 0.080, 0.098, 0.086, 0.0],
    [0.90, 0.076, 0.096, 0.084, 0.0],
];
/// What the trousers close between the legs of a figure that moves them.
const SEAT: [Row; 6] = [
    [0.80, 0.05, 0.045, 0.04, 0.0],
    [0.815, 0.11, 0.08, 0.07, 0.0],
    [0.845, 0.145, 0.102, 0.088, 0.0],
    [0.90, 0.158, 0.110, 0.096, 0.0],
    [0.96, 0.15, 0.1, 0.09, 0.0],
    [0.98, 0.1, 0.07, 0.06, 0.0],
];

pub(super) fn make(id: &str, a: &Args, k: &mut Kit) {
    let look = Look::read(id, a);
    let pose = pose(id, a.count("step"), &look);
    let usual = |name: &str| super::find(id).and_then(|c| c.default(name)).unwrap_or(1.0);
    let side = if a.get("mirror") > 0.0 { -1.0 } else { 1.0 };
    // What the figure measures as it is drawn: a child is one with a larger head, made smaller.
    let [w, d, h] = if id == "person.child" { [0.47, 0.35, 1.775] } else { ["w", "d", "h"].map(usual) };
    let by = scale(side * a.w / w, a.d / d, a.h / h);
    let back = pose.as_ref().map_or(CY, |p| p.back) - CY;
    let f = Figure { look: &look, pose: pose.as_ref() };
    k.at(&[by, tr(0.0, back, 0.0)], |k| {
        clothes(k, &f);
        head(k, &f);
        if look.bag == BACKPACK {
            backpack(k, &f);
        }
    });
}

fn clothes(k: &mut Kit, f: &Figure) {
    let look = f.look;
    let seated = f.pose.is_some_and(|p| p.seated);
    let grow = if look.coat { 0.014 } else { 0.0 };
    k.mat_soft("jumper", "fabric.blue");
    let trunk = if look.coat { TRUNK.get(7..).unwrap_or_default() } else { &TRUNK };
    let trunk: Vec<Row> = trunk.iter().map(|r| f.hang(*r)).collect();
    k.moved(&|p| f.trunk(p), |k| k.skin(&sections(&trunk, 0.0, 2.3, f.sides(28)), false));
    if look.coat {
        coat(k, f, seated);
    }
    if f.pose.is_some() {
        k.mat_soft("trousers", "fabric.dark");
        // Seated, it is as flat below as the seat.
        let rows = if seated { SEAT.get(1..).unwrap_or_default() } else { &SEAT };
        let low = if seated { 0.03 } else { 0.0 };
        let rows: Vec<Row> = rows.iter().map(|r| [r[0] + low * smooth(0.9, 0.8, r[0]), r[1], r[2], r[3], r[4]]).collect();
        k.moved(&|p| f.trunk(p), |k| k.skin(&sections(&rows, 0.0, 2.4, 20), false));
    }
    for x in [-1.0, 1.0] {
        let arm = f.arm(x);
        if look.coat {
            k.mat_soft("coat", "fabric.grey");
        } else {
            k.mat_soft("jumper", "fabric.blue");
        }
        let rows = if arm.is_some() { dense(&SLEEVE, ELBOW) } else { SLEEVE.to_vec() };
        let line: Vec<(Vec3, f64)> = rows.iter().map(|[z, out, y, r, _]| (v(x * out, CY + y, *z), r * look.limbs + grow * 0.6)).collect();
        k.moved(&|p| f.sleeve(x, p, arm.as_ref()), |k| k.limb(&line, f.sides(14), 1.0));
        k.moved(&|p| f.hand(x, p, arm.as_ref()), |k| {
            hand(k, x, CY, f.sides(12));
            if f.pose.is_some_and(|p| p.phone == Some(usize::from(x > 0.0))) {
                k.mat("phone", "screen");
                let palm = x * 0.181;
                k.slab([palm - 0.0045, palm + 0.0045], [CY + 0.012, CY + 0.086], [0.665, 0.82], 0.003, 0.003, 1, 1);
            }
        });
        if look.bag == HANDBAG && f.pose.map_or(1, |p| p.bag) == usize::from(x > 0.0) {
            handbag(k, f, x, arm.as_ref(), seated);
        }
        k.mat_soft("trousers", "fabric.dark");
        let leg = f.leg(x);
        let rows = if leg.is_some() { dense(&LEG, KNEE) } else { LEG.to_vec() };
        let g = look.limbs;
        let hips = look.hips;
        let rings: Vec<Ring> =
            rows.iter().map(|r| section(x * (0.105 - 0.027 * (r[0] / 0.9)), [r[0], r[1] * g, r[2] * g, r[3] * g, r[4]], 2.2, f.sides(22))).collect();
        let aside = |p: Vec3| if hips == 1.0 { p } else { p + v(x * (hips - 1.0) * 0.078 * smooth(0.1, 0.9, p.z), 0.0, 0.0) };
        k.moved(&|p| leg.as_ref().map_or_else(|| aside(p), |b| b.place(p)), |k| k.skin(&rings, false));
        k.moved(&|p| f.foot(x, p), |k| shoe(k, x * 0.108, CY, f.sides(24)));
    }
}

/// An open coat over the jumper, down to the knees; to the hips of someone who sits.
fn coat(k: &mut Kit, f: &Figure, seated: bool) {
    const SKIRT: [Row; 3] = [[0.545, 0.178, 0.122, 0.11, 0.0], [0.55, 0.19, 0.13, 0.118, 0.0], [0.72, 0.184, 0.124, 0.112, 0.0]];
    let grow = 0.014;
    k.mat_soft("coat", "fabric.grey");
    // Around stouter legs as well.
    let more = (f.look.limbs - 1.0).max(0.0) * 0.1;
    let mut rings: Vec<Ring> = Vec::new();
    if !seated {
        rings.extend(sections(&SKIRT.map(|r| f.hang(r)), more, 2.3, 22));
    }
    let upper = TRUNK.get(if seated { 0 } else { 2 }..11).unwrap_or_default();
    let upper = upper.iter().map(|r| f.hang([r[0], r[1], r[2] + more * smooth(1.05, 0.9, r[0]), r[3], r[4]]));
    rings.extend(sections(&upper.collect::<Vec<_>>(), grow, 2.3, 22));
    k.moved(&|p| f.trunk(p), |k| k.skin(&rings, false));
    // Lapels and the edge where it closes lie on it; the jumper shows between them.
    let front = |z: f64| {
        let i = TRUNK.iter().take_while(|r| r[0] < z).count().clamp(1, TRUNK.len() - 1);
        let at = |i: usize| TRUNK.get(i).copied().unwrap_or_default();
        let (a, b) = (at(i - 1), at(i));
        let t = ((z - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
        CY + lerp(a[3] + a[4], b[3] + b[4], t) + grow
    };
    k.moved(&|p| f.trunk(p), |k| {
        let plate = |z: f64, half: f64| {
            vec![v(-half, front(z) - 0.02, z), v(half, front(z) - 0.02, z), v(half, front(z) + 0.0025, z), v(-half, front(z) + 0.0025, z)]
        };
        k.mat_soft("jumper", "fabric.blue");
        k.skin(&[plate(1.2, 0.002), plate(1.28, 0.018), plate(1.36, 0.034), plate(1.41, 0.044), plate(1.437, 0.05)], false);
        k.mat_soft("coat", "fabric.grey");
        for x in [-1.0, 1.0] {
            let line = [(1.455, 0.066, -0.03), (1.437, 0.057, 0.0), (1.36, 0.044, 0.0), (1.28, 0.027, 0.0), (1.19, 0.006, 0.0)];
            k.limb(&line.map(|(z, out, y)| (v(x * out, front(z) + y, z), 0.013)), 6, 0.5);
        }
        let low = if seated { 0.868 } else { 0.9 };
        k.limb(&spread([1.19, low], 5).map(|z| (v(0.004, front(z), z), 0.006)).collect::<Vec<_>>(), 6, 0.5);
        // The collar stands around the neck.
        let ring = |z: f64, g: f64| section(0.0, [z, 0.074 + g, 0.062 + g, 0.05 + g, -0.012], 2.0, 20);
        k.skin(&[ring(1.44, 0.016), ring(1.482, 0.012), ring(1.487, 0.006), ring(1.482, 0.0), ring(1.44, 0.0)], true);
    });
}

/// How high the lap of someone who sits is.
const LAP: f64 = 0.602;

/// A soft pack on the back with its straps, or on the lap.
fn backpack(k: &mut Kit, f: &Figure) {
    let g = if f.look.coat { 0.016 } else { 0.002 };
    let back = CY - 0.108 - g;
    let pack = |k: &mut Kit| {
        k.mat_soft("bag", "fabric.rust");
        let ring = |z: f64, i: f64, deep: f64| rect([-0.15 + i, 0.15 - i], [back - deep + i, back + 0.012], z, 0.05 - i * 0.5, 3);
        let rows = [
            (1.0, 0.03, 0.12),
            (1.008, 0.012, 0.135),
            (1.04, 0.0, 0.15),
            (1.2, 0.0, 0.15),
            (1.34, 0.004, 0.13),
            (1.4, 0.022, 0.1),
            (1.425, 0.05, 0.075),
        ];
        k.skin(&rows.map(|(z, i, d)| ring(z, i, d)), false);
        k.slab([-0.115, 0.115], [back - 0.185, back - 0.13], [1.03, 1.19], 0.03, 0.016, 2, 1);
    };
    if f.pose.is_some_and(|p| p.seated) {
        return k.at(&[tr(0.0, CY + 0.012 + 0.11 * f.look.belly + g, LAP), rz(180.0), tr(0.0, -back, -1.0)], pack);
    }
    k.moved(&|p| f.trunk(p), |k| {
        pack(k);
        k.mat("straps", "fabric.dark");
        for x in [-1.0, 1.0] {
            let p = |out: f64, y: f64, z: f64| v(x * out, y, z);
            let front = CY + 0.112 + g;
            let line = [
                p(0.07, back - 0.01, 1.37),
                p(0.082, CY - 0.07, 1.447 + g),
                p(0.09, CY - 0.012, 1.452 + g),
                p(0.1, CY + 0.055, 1.418 + g),
                p(0.112, front - 0.018, 1.34),
                p(0.128, front - 0.006, 1.22),
                p(0.158, CY + 0.05 + g, 1.12),
                p(0.168 + g, CY - 0.03, 1.07),
                p(0.13, back - 0.01, 1.04),
            ];
            k.limb(&line.map(|q| (q, 0.014)), 6, 0.55);
        }
    });
}

/// A bag with two handles, carried in a hand at the side `x`, or on the lap.
fn handbag(k: &mut Kit, f: &Figure, x: f64, arm: Option<&(Bones, Arm)>, seated: bool) {
    let grip = if seated { v(0.0, CY + 0.11 * f.look.belly + 0.13, LAP + 0.315) } else { f.hand(x, v(x * 0.196, CY + 0.052, 0.728), arm) };
    let (turn, high) = if seated { (90.0, 0.2) } else { (0.0, 0.24) };
    k.at(&[tr(grip.x, grip.y, grip.z), rz(turn)], |k| {
        let top = -0.12;
        let low = top - high;
        k.mat_soft("bag", "leather.brown");
        let ring = |z: f64, i: f64, s: f64| rect([i - 0.045 * s, 0.045 * s - i], [i - 0.15 * s, 0.15 * s - i], z, 0.022, 2);
        k.skin(
            &[
                ring(low, 0.01, 1.0),
                ring(low + 0.01, 0.0, 1.0),
                ring(lerp(low, top, 0.6), 0.0, 0.97),
                ring(top - 0.006, 0.0, 0.8),
                ring(top, 0.008, 0.8),
            ],
            false,
        );
        for x in [-0.022, 0.022] {
            let arch = [v(x, -0.06, top - 0.02), v(x, -0.054, top * 0.25), v(x * 0.3, 0.0, 0.004), v(x, 0.054, top * 0.25), v(x, 0.06, top - 0.02)];
            k.tube(&bend(&arch, 0.05).iter().step_by(2).copied().collect::<Vec<_>>(), 0.005, 5);
        }
    });
}

fn hand(k: &mut Kit, x: f64, cy: f64, sides: usize) {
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
    k.at(&[tr(x * 0.205, 0.0, 0.0), scale(0.5, 1.0, 1.0), tr(-x * 0.205, 0.0, 0.0)], |k| k.limb(&line, sides, 1.0));
    k.limb(
        &[(p(0.202, 0.062, 0.835), 0.012), (p(0.194, 0.086, 0.795), 0.0115), (p(0.188, 0.092, 0.765), 0.01), (p(0.186, 0.092, 0.75), 0.005)],
        8,
        1.0,
    );
}

fn shoe(k: &mut Kit, x: f64, cy: f64, sides: usize) {
    let ring = |z: f64, i: f64, toe: f64| -> Ring { egg(x, cy + 0.03, z, 0.047 - i, [0.112 - i, 0.158 - i - toe], 2.7, sides) };
    k.mat("soles", "rubber");
    k.skin(&[ring(0.0, 0.003, 0.0), ring(0.004, 0.0, 0.0), ring(0.018, 0.0, 0.0), ring(0.02, 0.003, 0.0)], false);
    k.mat_soft("shoes", "leather.black");
    let top = |z: f64, wide: f64, back: f64, front: f64| -> Ring { egg(x, cy - 0.012, z, wide, [back, front], 2.4, sides) };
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

fn head(k: &mut Kit, f: &Figure) {
    k.moved(&|p| f.head(p), |k| {
        face(k, CY - 0.004, f.sides(28));
        features(k, CY - 0.004);
        hair(k, CY - 0.004, f.look.hair, f.sides(28));
    });
}

/// From under the chin to the crown: height, half width, back, front.
fn skull(cy: f64, (z, wide, back, front): (f64, f64, f64, f64), grow: f64, sides: usize) -> Ring {
    egg(0.0, cy + 0.008, z, wide + grow, [back + grow, front + grow], 2.15, sides)
}

/// The sections of a head, from the chin to the crown.
const HEAD: [(f64, f64, f64, f64); 11] = [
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
];

/// The point of the face `x` from its middle at the height `z`.
fn on_face(cy: f64, x: f64, z: f64) -> Vec3 {
    let (wide, front) = HEAD
        .windows(2)
        .find_map(|w| {
            let [a, b] = w else { return None };
            let t = (z - a.0) / (b.0 - a.0);
            (0.0..=1.0).contains(&t).then_some((a.1 + (b.1 - a.1) * t, a.3 + (b.3 - a.3) * t))
        })
        .unwrap_or((0.07, 0.086));
    let ahead = (1.0 - (x.abs() / wide).min(1.0).powf(2.15)).powf(1.0 / 2.15);
    v(x, cy + 0.008 + front * ahead, z)
}

/// Eyes, brows and mouth, laid on the skin: from a few metres they are what makes it a face.
fn features(k: &mut Kit, cy: f64) {
    // Points from the middle outwards: how far, how high and how thick; `out` is before the skin.
    let line = |k: &mut Kit, x: f64, points: &[(f64, f64, f64)], out: f64, sides: usize| {
        let line: Vec<(Vec3, f64)> = points.iter().map(|&(a, z, r)| (on_face(cy, x * a, z) + v(0.0, out, 0.0), r)).collect();
        k.limb(&line, sides, 1.0);
    };
    for x in [-1.0, 1.0] {
        k.mat_soft("eyes", "ceramic");
        line(
            k,
            x,
            &[(0.0165, 1.6095, 0.0008), (0.023, 1.6115, 0.0046), (0.031, 1.612, 0.0058), (0.039, 1.6115, 0.0044), (0.0455, 1.611, 0.0008)],
            -0.003,
            6,
        );
        k.mat_soft("irises", "plastic.black");
        let eye = on_face(cy, x * 0.031, 1.612);
        k.limb(&[(eye + v(0.0, -0.001, 0.0), 0.0052), (eye + v(0.0, 0.0022, 0.0), 0.0048), (eye + v(0.0, 0.0036, 0.0), 0.002)], 8, 1.0);
        k.mat_soft("hair", "hair");
        line(k, x, &[(0.013, 1.6275, 0.0022), (0.03, 1.632, 0.0028), (0.047, 1.6275, 0.0012)], 0.0002, 4);
    }
    k.mat_soft("lips", "paint.terracotta");
    line(
        k,
        1.0,
        &[(-0.0235, 1.5415, 0.0008), (-0.009, 1.5445, 0.0034), (0.0, 1.5435, 0.003), (0.009, 1.5445, 0.0034), (0.0235, 1.5415, 0.0008)],
        -0.0008,
        5,
    );
    line(k, 1.0, &[(-0.02, 1.54, 0.0008), (0.0, 1.5375, 0.0042), (0.02, 1.54, 0.0008)], -0.0008, 5);
}

fn face(k: &mut Kit, cy: f64, sides: usize) {
    k.mat_soft("skin", "skin");
    k.limb(&[(v(0.0, cy - 0.016, 1.42), 0.056), (v(0.0, cy - 0.012, 1.48), 0.048), (v(0.0, cy - 0.006, 1.55), 0.047)], 18, 1.0);
    k.skin(&HEAD.map(|s| skull(cy, s, 0.0, sides)), false);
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
}

/// Short hair, a cap that leaves the face free, and what is longer or worn on top of it.
fn hair(k: &mut Kit, cy: f64, style: usize, sides: usize) {
    k.mat_soft("hair", "hair");
    let g = 0.009;
    let cap = |(z, wide, back, front): (f64, f64, f64, f64), hairline: f64| -> Ring {
        skull(cy, (z, wide, back, front), g, sides)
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
    match style {
        SHORT => {}
        LONG => {
            // Over the ears and down to the shoulder blades.
            let rows = [
                (1.33, 0.05, -0.142, -0.09),
                (1.337, 0.074, -0.148, -0.085),
                (1.4, 0.09, -0.142, -0.05),
                (1.46, 0.09, -0.122, -0.02),
                (1.52, 0.086, -0.114, 0.0),
                (1.6, 0.086, -0.114, 0.012),
                (1.65, 0.083, -0.110, 0.018),
                (1.685, 0.07, -0.096, 0.012),
                (1.705, 0.045, -0.066, 0.0),
            ];
            k.skin(&rows.map(|(z, wide, back, front)| egg(0.0, cy + (back + front) * 0.5, z, wide, [(front - back) * 0.5; 2], 2.6, 24)), false);
        }
        TIED => {
            let line = [
                (-0.09, 1.65, 0.014),
                (-0.108, 1.655, 0.022),
                (-0.13, 1.63, 0.03),
                (-0.142, 1.58, 0.029),
                (-0.142, 1.52, 0.021),
                (-0.136, 1.47, 0.006),
            ];
            k.limb(&line.map(|(y, z, r)| (v(0.0, cy + y, z), r)), 12, 1.0);
        }
        _ => {
            k.mat_soft("cap", "fabric.rust");
            let dome = [
                (1.634, 0.073, 0.098, 0.088),
                (1.64, 0.074, 0.099, 0.089),
                (1.67, 0.074, 0.099, 0.087),
                (1.698, 0.065, 0.087, 0.075),
                (1.714, 0.046, 0.064, 0.052),
                (1.719, 0.014, 0.022, 0.014),
            ];
            k.skin(&dome.map(|s| skull(cy, s, 0.0118, sides)), false);
            // The peak: a thin crescent that drops a little.
            k.at(&[tr(0.0, cy + 0.055, 1.642), rx(-12.0)], |k| {
                let ring = |z: f64, i: f64| egg(0.0, 0.0, z, 0.074 - i, [0.01, 0.118 - i], 2.4, 20);
                k.skin(&[ring(-0.004, 0.003), ring(0.0, 0.0), ring(0.004, 0.003)], false);
            });
        }
    }
}
