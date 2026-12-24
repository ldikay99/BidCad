//! The layer `room`: what is seen through a window, worked out from the direction one looks in. Nothing of
//! it is built: a room is a box behind the pane, with things as flat figures at two depths and cloth close
//! to the glass, all of it from the number of the room. The twin of `room.wgsl`.
//!
//! Lengths are metres, `x` to the right along the wall from the left side of the room and `z` up from its floor.

use bidcad_doc::{ROOM_BAYS, ROOM_CODED};

use super::{F3, Layer, Spot, Surf, below, f3, hash, mix, seen, smooth};

/// What rooms are used for: the two lowest bits of the storey of a coded place.
const OFFICE: i32 = 0;
const HOTEL: i32 = 2;
const SHOP: i32 = 3;
/// Mean light of each before [`Layer::room`] makes it [`SHOWN`].
const MEANS: [f32; 4] = [0.324, 0.109, 0.070, 0.215];
/// What shows of each by daylight, on the mean.
const BY_DAY: [f32; 4] = [0.093, 0.126, 0.161, 0.059];
/// What the eye sees of the light of a room. What it lights gets all of it: a picture that shows the street
/// and not the room as white is made like that. Rooms with one lamp are dark but for the light round it.
pub(super) const SHOWN: [f32; 4] = [0.45, 0.34, 0.34, 0.28];

/// Mean brightness of a room among those of its use ([`Layer::room`] draws it).
const MUCH: [f32; 4] = [0.8, 0.675, 0.675, 1.0];

/// Four random numbers, one for each byte: a graphics card takes long to make another hash.
#[inline]
fn four(h: u32) -> [f32; 4] {
    [0, 8, 16, 24].map(|s| (h >> s & 255) as f32 * (1.0 / 256.0))
}
/// Another word that belongs to `h`.
#[inline]
fn next(h: u32) -> u32 {
    let k = (h ^ (h >> 13)).wrapping_mul(0x5BD1_E995);
    k ^ (k >> 15)
}

/// How much of the wall of a bay is glass.
const GLASS: [f32; 4] = [0.8, 0.28, 0.67, 0.6];
/// What is left of the daylight after the pane, on its way in and out.
const PANE: f32 = 0.65;
/// What walls, floor, ceiling and things of a room send back of their light, on the mean.
const BACK: [f32; 4] = [0.47, 0.45, 0.42, 0.4];

/// The daylight in a room, that of the open sky being 1. What comes straight through the window fades with
/// the distance from it; what walls, floor and ceiling pass on to each other is the same everywhere.
struct Sky {
    /// On what faces the window, close behind it; and on what stands along its way in.
    face: f32,
    side: f32,
    near: f32,
    all: f32,
}
impl Sky {
    /// `size`: width, height and depth in metres, and the height of the storey.
    fn of(kind: i32, [wide, high, deep, storey]: [f32; 4]) -> Sky {
        let k = (kind & 3) as usize;
        let open = GLASS[k] * wide * storey;
        let inner = 2.0 * (wide * high + (wide + high) * deep) - open;
        // As large as a round window of this radius, squared: the light of one is known for every distance.
        let q = open * std::f32::consts::FRAC_1_PI;
        // All that comes in lands somewhere: what the far wall does not get is on the sides. Then it goes to
        // and fro until it is taken or finds the window; three quarters of an even share get to where one
        // looks, as more of it is lost close to the window.
        let again = 0.75 * BACK[k] / (1.0 - BACK[k] * inner / (inner + open));
        Sky { face: PANE, side: PANE * q.sqrt() / (wide + high), near: 1.0 / q, all: PANE * open / inner * again }
    }
    #[inline]
    fn at(&self, share: f32, t: f32) -> f32 {
        share / (1.0 + t * t * self.near) + self.all
    }
}

#[inline]
fn fract(x: f32) -> f32 {
    x - x.floor()
}
#[inline]
fn tri(x: f32) -> f32 {
    (2.0 * fract(x) - 1.0).abs()
}
/// A colour as bright as `v`, of the hue `h` (0 red, 1/3 green, 2/3 blue) and as strong as `s`.
#[inline]
fn tone(v: f32, h: f32, s: f32) -> F3 {
    f3(mix(1.0, tri(h), s), mix(1.0, tri(h + 2.0 / 3.0), s), mix(1.0, tri(h + 1.0 / 3.0), s)) * v
}
/// Of goods, clothes and books: most of them quiet.
#[inline]
fn thing(v: f32, h: f32, q: f32) -> F3 {
    // Warm colours more often than cold ones.
    tone(0.08 + 0.62 * v, h * h, 0.1 + 0.7 * q * q)
}

/// Light and colour of what is seen: with the daylight that comes in, and with the lamps.
struct View {
    day: F3,
    lamp: F3,
    /// The light of its lamps on what hangs in the window.
    near: f32,
}
impl View {
    /// The share `k` of it hides behind something that is as light as this by day and by lamplight.
    #[inline]
    fn over(&mut self, k: f32, c: F3, day: f32, lamp: f32) {
        self.day = self.day.mix(c * day, k);
        self.lamp = self.lamp.mix(c * lamp, k);
    }
}

impl Layer {
    pub(super) fn room(&self, b: &mut Surf, s: &Spot, a: f32, seed: u32) {
        let inv = 1.0 / self.scale;
        let (gx, gy) = ((s.grow[0] * self.scale).clamp(0.3, 60.0), (s.grow[1] * self.scale).clamp(0.3, 60.0));
        let (x, y) = (s.uv[0] * inv, s.uv[1] * inv);
        let (ix, iy) = (x.floor(), y.floor());
        let (fx, fy) = (x - ix, y - iy);
        let (ix, iy) = (ix as i32, iy as i32);
        // Who makes a building says with the place which window of which room this is.
        let coded = iy >= ROOM_CODED;
        let code = if coded { ix & (ROOM_BAYS - 1) } else { 0 };
        let mut kind = if coded { iy & 3 } else { hash(ix, iy, 4, seed) as i32 & 3 };
        if self.height > 0.02 {
            kind = SHOP;
        } else if !coded && kind == SHOP {
            kind = 1;
        }
        let (office, shop) = (kind == OFFICE, kind == SHOP);
        let home = !office && !shop;
        let glass = F3::from(self.color);
        // From far away a window is as bright as its room, and farther yet all of them are one grey. The
        // room itself opens when the pane is some pixels wide.
        let far = s.size * 2.0 / gy;
        let (some, whole) = (seen(far), 1.0 - smooth(0.1, 0.28, far));
        let (mean, shown) = (BY_DAY[(kind & 3) as usize], SHOWN[(kind & 3) as usize]);
        let (mut day, mut lamp) = (f3(mean, mean, mean), f3(shown, shown, shown));
        if some > 0.0 {
            let (n, k) = match code {
                1 | 2 => (2, code - 1),
                3..=5 => (3, code - 3),
                _ => (1, 0),
            };
            let id = if coded { ix >> 3 } else { ix };
            let r1 = hash(id, iy, 1, seed);
            let [q, cool, dye, plain] = four(r1);
            let [s1, s2, storey, _] = four(hash(if coded { iy >> 2 & 15 } else { iy }, kind, 3, seed));
            let (much, cool) = if office {
                (0.5 + 0.6 * s1, (s2 - 0.5) * 1.4)
            } else if shop {
                (0.7 + 0.6 * q, (cool - 0.5) * 0.6)
            } else {
                // Most are dim, a few are bright.
                (0.3 + 1.5 * q * q * q, (cool - 0.6) * 0.8)
            };
            let light = f3(1.0 - 0.1 * cool, 1.0 + 0.06 * cool, 1.0 + 0.5 * cool) * (much * shown);
            lamp = lamp.mix(light * (1.0 / MUCH[(kind & 3) as usize]), some);
            // No pane stands quite like the next, and none is quite flat.
            let (tu, tv) = (F3::from(s.tangents[0]), F3::from(s.tangents[1]));
            let p1 = hash(ix, iy, 2, seed);
            let [t1, t2, t3, t4] = four(p1);
            let lean = tu * ((t1 - 0.5) * 0.016 + (t2 - 0.5) * 0.03 * (fx - 0.5)) + tv * ((t3 - 0.5) * 0.012 + (t4 - 0.3) * 0.03 * (fy - 0.5));
            b.tilt = (F3::from(b.tilt) + lean * (a * some)).into();
            // Curtains, blinds or nothing, as far as that can be told.
            day = day * mix(1.0, 0.4 + 1.2 * t2, some);
            if whole > 0.0 {
                let (eye, nn) = (F3::from(s.eye), F3::from(s.n));
                let inward = (-eye.dot(nn)).max(0.05);
                let (sx, sz) = (eye.dot(tu) / inward, eye.dot(tv) / inward);
                let look = Look { kind, home, n, id, iy, fx, gx, gy, x: (k as f32 + fx) * gx, z: fy * gy, sx, sz, size: s.size.max(0.004) };
                let mut v = look.view(plain, next(r1), seed, Sky::of);
                look.cloth(&mut v, four(next(p1)), storey, dye);
                // Above the ceiling there is no room.
                let inside = below(look.z, look.ceiling(), look.size);
                day = day.mix(v.day * inside, whole);
                lamp = lamp.mix(v.lamp * light * (inside / MEANS[(kind & 3) as usize]), whole);
            }
        }
        // What is mirrored keeps the colour of the metal on the glass.
        let c = F3::from(b.color) * b.metallic + day * glass * (1.0 - b.metallic);
        b.color = F3::from(b.color).mix(c, a).into();
        b.glow = (F3::from(b.glow) * f3(1.0, 1.0, 1.0).mix(lamp * glass, a)).into();
    }
}

/// A room and the way one looks into it.
struct Look {
    kind: i32,
    home: bool,
    /// Windows of the room.
    n: i32,
    id: i32,
    iy: i32,
    fx: f32,
    /// Metres of a bay and of a storey.
    gx: f32,
    gy: f32,
    /// Where one looks through the glass, and how far sideways and up for each metre inwards.
    x: f32,
    z: f32,
    sx: f32,
    sz: f32,
    size: f32,
}

impl Look {
    #[inline]
    fn ceiling(&self) -> f32 {
        self.gy - if self.kind == OFFICE { 0.45 } else { 0.25 }
    }
    /// What cannot be told apart, `t` metres behind the glass.
    #[inline]
    fn blur(&self, t: f32) -> f32 {
        self.size * (1.0 + 0.12 * t)
    }

    /// The room without what hangs in its windows.
    fn view(&self, plain: f32, r2: u32, seed: u32, sky: impl Fn(i32, [f32; 4]) -> Sky) -> View {
        let (home, office, shop) = (self.home, self.kind == OFFICE, self.kind == SHOP);
        let (wide, high) = (self.gx * self.n as f32, self.ceiling());
        let (id, iy) = (self.id, self.iy);
        let r3 = next(r2);
        let ([h, q, a, hang], [b, spread, c, _], rows) = (four(r2), four(r3), four(next(r3)));
        let deep = if home { 3.2 + 1.8 * c } else { 5.0 + 3.0 * c };
        // To the side wall, and to the floor or ceiling.
        let to = |slope: f32, at: f32, end: f32| {
            if slope > 1e-5 {
                (end - at) / slope
            } else if slope < -1e-5 {
                -at / slope
            } else {
                1e9
            }
        };
        let (tx, tz) = (to(self.sx, self.x, wide), to(self.sz, self.z, high));
        let wall = tone(0.32 + 0.5 * plain, 0.98 + 0.2 * h, 0.08 + 0.5 * q * q * q);
        let wall = if home { wall } else { wall.mix(f3(0.78, 0.78, 0.76), 0.6) * if shop { 0.6 } else { 1.0 } };
        let lx = wide * (0.25 + 0.5 * a);
        let lz = high - if hang < 0.5 { 0.35 } else { 1.0 };
        let lt = deep * (0.35 + 0.4 * b);
        // The light of its lamps at a place, and what comes in by day.
        let lamps = |x: f32, z: f32, t: f32| {
            if home {
                let d2 = (x - lx) * (x - lx) + (z - lz) * (z - lz) + (t - lt) * (t - lt);
                0.04 + 2.2 / (1.0 + d2 / (0.3 + 0.7 * spread))
            } else if shop {
                // Rows of spots that shine down on the goods: less gets to what is higher up or farther back.
                let d = fract(x * (1.0 / 1.3)) - 0.5;
                (0.25 + 0.85 / (1.0 + 9.0 * d * d)) * (1.25 - 0.75 * z / high) * (1.0 - 0.5 * t / deep)
            } else {
                0.8 + 0.2 * z / high - 0.35 * (t / deep - 0.6).max(0.0)
            }
        };
        let sky = sky(self.kind, [wide, high, deep, self.gy]);

        // Walls, floor and ceiling: the nearest, and how far it is to the next.
        let t0 = tx.min(tz).min(deep).max(0.0);
        let t1 = tx.min(tz).max(tx.max(tz).min(deep));
        let (px, pz, w) = (self.x + self.sx * t0, self.z + self.sz * t0, self.blur(t0));
        let (mut e, mut day, mut c) = (lamps(px, pz, t0), sky.at(if t0 >= deep { sky.face } else { sky.side }, t0), wall);
        if t0 >= deep {
            let door = below((px - wide * spread).abs(), 0.45, w) * below(pz, 2.05, w);
            let q = (px + 1.7 * hang) * (1.0 / 1.5);
            let iq = q.floor();
            let u = ((q - iq - 0.5) * 1.5).abs();
            let h = hash(iq as i32, id, iy, seed.wrapping_add(9));
            let [there, half, tall, _] = four(h);
            if shop {
                // Goods up to the head and over it.
                let row = (pz * 2.5).floor();
                let [g, v, h, q] = four(hash((px * 6.0).floor() as i32, row as i32, iq as i32, seed.wrapping_add(7)));
                let one = below(pz - row * 0.4, 0.12 + 0.2 * g, w) * seen(w * 5.0);
                let goods = f3(0.22, 0.2, 0.18).mix(thing(v, h, q), one);
                c = c.mix(goods, below(u, 0.66, w) * below(pz, 1.6 + 0.8 * tall, w));
            } else {
                c = c.mix(f3(0.33, 0.25, 0.18), door * 0.9);
                if there < 0.5 {
                    // A picture in its frame.
                    let (half, tall) = (0.16 + 0.3 * half, 0.14 + 0.24 * tall);
                    let [v, h, q, _] = four(next(h));
                    let d = (u - half).max((pz - 1.6).abs() - tall);
                    c = c.mix(f3(0.08, 0.07, 0.06), below(d, 0.03, w) * (1.0 - door));
                    c = c.mix(thing(v, h, q), below(d, 0.0, w) * (1.0 - door));
                }
            }
        } else if tz <= tx {
            if self.sz > 0.0 {
                c = f3(0.8, 0.8, 0.78);
                (e, day) = (e * if shop { 0.5 } else { 0.7 }, day * 0.8);
                let (across, along) = if office { (2.4, 1.8) } else { (1.3, 1.3) };
                let (u, v) = ((fract(px / across) - 0.5) * across, (fract(t0 / along) - 0.5) * along);
                if office {
                    e += 5.5 * mix(0.09, below(u.abs(), 0.6, w * 1.5) * below(v.abs(), 0.15, w * 3.0), seen(w));
                } else if shop {
                    e += 12.0 * mix(0.02, below((u * u + v * v).sqrt(), 0.1, w * 2.0), seen(w * 2.0));
                }
            } else {
                c = tone(if home { 0.34 } else { 0.3 }, 0.08, if home { 0.62 * spread } else { 0.25 * spread });
                day *= 1.2;
            }
        } else {
            // Cupboards along the side walls.
            let q = t0 * (1.0 / 1.4);
            let iq = q.floor();
            let [tall, v, h, k] = four(hash(iq as i32, id, if self.sx > 0.0 { 7 } else { 8 }, seed.wrapping_add(iy as u32)));
            if tall < 0.5 {
                let own = thing(v, h, k) * 0.7;
                c = c.mix(own, below(pz, 0.7 + 2.8 * tall, w) * below((q - iq - 0.5).abs() * 1.4, 0.6, w));
            }
        }
        // Corners are darker.
        let near = 1.0 - ((t1 - t0) * 1.1).min(1.0);
        let shade = 1.0 - 0.35 * near * near;
        let mut v = View { day: c * (day * shade), lamp: c * (e * shade), near: lamps(self.x, self.z, 0.1) * if home { 1.7 } else { 1.1 } };

        // What is in it, as long as it is more than a few points.
        let fine = 1.0 - smooth(0.045, 0.09, self.size);
        if fine > 0.0 {
            let empty = (v.day, v.lamp);
            for far in [1, 0] {
                let [q, at] = if far == 0 { [rows[0], rows[1]] } else { [rows[2], rows[3]] };
                let t = if far == 0 { 0.55 + 0.7 * q } else { deep * if shop { mix(0.5, 0.85, q) } else { mix(0.42, 0.8, q) } };
                if t < t0 {
                    let (x, z, w) = (self.x + self.sx * t, self.z + self.sz * t, self.blur(t));
                    // The fronts of goods are what the lamps of a shop are for.
                    let turned = if shop {
                        1.15
                    } else if far == 1 {
                        0.85
                    } else {
                        0.55
                    };
                    let e = lamps(x, z, t) * turned;
                    self.figures(&mut v, far, [x, z, w, at], (sky.at(sky.face, t), e), seed);
                }
            }
            (v.day, v.lamp) = (empty.0.mix(v.day, fine), empty.1.mix(v.lamp, fine));
        }
        if home && lt < t0 {
            let (x, z, w) = (self.x + self.sx * lt - lx, self.z + self.sz * lt - lz, self.blur(lt));
            v.over(below((x * x + z * z * 1.4).sqrt(), 0.15, w), f3(0.85, 0.8, 0.7), 0.05, 4.5);
            v.over(below(x.abs(), 0.012, w) * below(-z, 0.0, w), f3(0.1, 0.1, 0.1), 0.03, 0.5);
        }
        v
    }

    /// A row of things and people that stand at one depth.
    fn figures(&self, v: &mut View, far: i32, [x, z, w, at]: [f32; 4], (day, e): (f32, f32), seed: u32) {
        let (home, office, shop) = (self.home, self.kind == OFFICE, self.kind == SHOP);
        let step = if far == 1 { 1.35 } else { 1.15 };
        let q = x / step + at;
        let iq = q.floor();
        let u = (q - iq - 0.5) * step;
        let au = u.abs();
        let h = hash(iq as i32, self.id.wrapping_mul(2).wrapping_add(far), self.iy, seed.wrapping_add(21));
        let ([what, m, ..], [a, b, c, _]) = (four(h), four(next(h)));
        let own = thing(a, b, c);
        // Of a person: how far beside the middle, how high the floor is, and the light.
        let mut person = [0.0, 0.0, 0.0];
        if (shop && (far == 1 || what < 0.4)) || (home && far == 1 && what < 0.2) {
            // Shelves full of goods or books.
            let top = if far == 1 { 1.3 + 0.9 * m } else { 0.4 + 0.45 * m };
            let there = below(au, step * 0.44, w) * below(z, top, w);
            let thick = if home { 0.06 } else { 0.1 + 0.18 * fract(m * 7.0) };
            let (row, col) = ((z * (1.0 / 0.34)).floor(), ((u + 9.0) / thick).floor());
            let [g, a, b, c] = four(hash(col as i32, row as i32, iq as i32, seed.wrapping_add(5)));
            let one = below(z - row * 0.34, 0.13 + 0.17 * g, w) * below((u + 9.0 - (col + 0.5) * thick).abs(), thick * 0.44, w);
            let c = f3(0.09, 0.08, 0.07).mix((own * 0.8).mix(thing(a, b, c), 0.55), one);
            v.over(there, f3(0.24, 0.22, 0.2).mix(c, seen(w * 1.5 / thick)), day, e * if shop { 1.6 } else { 0.9 });
        } else if shop {
            if what < 0.75 {
                person = [u, 0.22, e * 1.5];
            }
        } else if office {
            if what < 0.68 {
                // A desk with a screen, and who works at it.
                v.over(below(au, step * 0.5, w) * below((z - 0.73).abs(), 0.025, w), f3(0.5, 0.46, 0.42), day, e);
                let screen = (below(au, 0.27, w) * below((z - 1.02).abs(), 0.17, w)).max(below(au, 0.03, w) * below((z - 0.8).abs(), 0.06, w));
                if m < 0.45 {
                    v.over(screen, f3(0.3, 0.37, 0.5), day * 0.3, 1.6);
                } else {
                    v.over(screen, f3(0.03, 0.03, 0.035), day * 0.3, e);
                }
                if fract(m * 9.0) < 0.5 {
                    person = [u - 0.33, -0.42, e];
                }
            } else if what < 0.85 {
                v.over(below(au, step * 0.48, w) * below(z, if far == 1 { 1.9 } else { 1.1 }, w), f3(0.45, 0.45, 0.44), day, e);
            } else {
                person = [u, 0.0, e];
            }
        } else if what < 0.36 {
            // A plant in its pot.
            let d = (u * u + (z - 1.02) * (z - 1.02) * 0.56).sqrt();
            v.over(below(d, 0.2 + 0.11 * tri(u * 3.1 + z * 4.3 + m), w + 0.02), f3(0.06, 0.12, 0.045), day, e);
            v.over(below(au, 0.13, w) * below(z, 0.72, w), f3(0.42, 0.33, 0.27), day, e);
        } else if what < 0.62 {
            // A sofa or a bed.
            v.over(below(au, step * 0.5, w) * below(z, 0.8 + 0.25 * fract(m * 5.0), w), own * 0.9, day, e * 0.9);
            v.over(below(au, step * 0.46, w) * below(z, 0.52, w), f3(0.6, 0.57, 0.52), day, e);
        } else if what < 0.75 {
            // A lamp that stands on the floor.
            v.over(below(au, 0.012, w) * below(z, 1.42, w), f3(0.1, 0.1, 0.1), day, e);
            v.over(below(au, 0.17 - (z - 1.5) * 0.15, w) * below((z - 1.55).abs(), 0.15, w), f3(0.8, 0.72, 0.6), day, e + 2.6);
        } else if what < 0.86 {
            person = [u, 0.0, e];
        }
        if person[2] > 0.0 {
            let tall = 1.0 / (0.93 + 0.13 * m);
            let (u, z, e) = (person[0] * tall, (z - person[1]) * tall, person[2]);
            let au = u.abs();
            let skin = if shop { f3(0.72, 0.7, 0.66) } else { tone(0.12 + 0.4 * fract(m * 13.0), 0.07, 0.55) };
            v.over(below((au - 0.09).abs(), 0.075, w) * below(z, 0.9, w), f3(0.07, 0.07, 0.09), day, e);
            let shoulders = 0.21 * (1.0 - smooth(1.38, 1.53, z)) * mix(0.72, 1.0, smooth(1.0, 1.4, z));
            v.over(below(au, shoulders, w) * below((z - 1.18).abs(), 0.32, w), own, day, e);
            let head = (z - 1.62) * 0.8;
            v.over(below((u * u + head * head).sqrt(), 0.095, w), skin, day, e);
            if !shop {
                let (dark, top) = (fract(m * 17.0), head - 0.035);
                v.over(below((u * u + top * top).sqrt(), 0.1, w) * below(1.65, z, w), tone(0.03 + 0.3 * dark * dark, 0.07, 0.5), day, e);
            }
        }
    }

    /// Blinds, curtains and nets of one window.
    fn cloth(&self, v: &mut View, [what, m, faded, net]: [f32; 4], storey: f32, dye: f32) {
        let (office, w) = (self.kind == OFFICE, self.size);
        let cream = f3(0.74, 0.71, 0.64).mix(f3(0.5, 0.49, 0.46), faded);
        let (px, pz, high) = (self.fx * self.gx + self.sx * 0.07, self.z + self.sz * 0.07, self.ceiling());
        // On some storeys nearly everybody has them down.
        let many = if office {
            if storey < 0.7 { 0.62 } else { 0.2 }
        } else if self.home {
            0.4
        } else {
            0.0
        };
        if what < many {
            let down = if !office {
                m
            } else if m < 0.4 {
                0.12 + 0.15 * m
            } else if m < 0.75 {
                0.45
            } else {
                0.85
            };
            let low = high - (high - 0.5) * down;
            let slats = if office { mix(0.85, 0.55 + 0.6 * fract(pz * 20.0), seen(w * (1.0 / 0.03))) } else { 1.0 };
            v.over(1.0 - below(pz, low, w), cream, 0.5 * slats, 0.4 * slats * v.near);
        }
        if self.home && what > 0.3 && what < 0.93 {
            let hotel = self.kind == HOTEL;
            let open = self.gx
                * if !hotel {
                    0.1 + 0.32 * m * m
                } else if m < 0.25 {
                    0.5
                } else {
                    0.12 + 0.1 * m
                };
            let fold = mix(0.75, 0.5 + 0.5 * tri(px * (1.0 / 0.13) + m), seen(w * (1.0 / 0.07)));
            let k = below(self.fx.min(1.0 - self.fx) * self.gx, open, w);
            if net < 0.35 {
                let net = mix(0.95, 0.85 + 0.2 * tri(px * (1.0 / 0.09)), seen(w * (1.0 / 0.05)));
                v.over((1.0 - k) * 0.45, f3(0.8, 0.8, 0.78), 0.42, 0.45 * net * v.near);
            }
            let own = tone(0.35 + 0.35 * dye, 0.95 + 0.3 * fract(dye * 7.0), 0.35 * fract(dye * 13.0));
            v.over(k, cream.mix(own, if hotel { 0.4 } else { 0.7 }), 0.5 * fold, 0.34 * fold * v.near);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bay of each use as buildings have them, and its glass: from, to, from the floor, to.
    const BAYS: [([f32; 2], [f32; 4]); 4] = [
        ([1.6, 3.9], [0.0, 1.0, 0.2, 1.0]),
        ([2.7, 3.4], [0.24, 0.76, 0.26, 0.8]),
        ([3.2, 3.6], [0.08, 0.92, 0.2, 1.0]),
        ([5.6, 4.5], [0.05, 0.95, 0.1, 0.76]),
    ];

    /// What comes out of the window of many rooms of a use when the light outside is 1 from everywhere,
    /// with this light inside; with the cloth in the window or without. `size`: what cannot be told apart.
    fn given_back(kind: i32, cloth: bool, size: f32, sky: impl Fn(i32, [f32; 4]) -> Sky) -> f64 {
        let ([gx, gy], [a, b, low, top]) = BAYS[kind as usize];
        let n = 60_000;
        let mut sum = 0.0;
        for k in 0..n {
            let r = |m: f64, off: f64| (f64::from(k) * m + off).fract() as f32;
            let (fx, fy) = (a + (b - a) * r(0.754_877_666, 0.1), low + (top - low) * r(0.569_840_29, 0.7));
            // As much from every direction as comes through a flat hole: even over a disc.
            let (d, turn) = (r(0.618_033_988, 0.3).sqrt() * 0.998, r(0.414_213_562, 0.9) * std::f32::consts::TAU);
            let inward = (1.0 - d * d).sqrt();
            let (id, iy) = (k / 40, 256 + kind);
            let look = Look {
                kind,
                home: kind != OFFICE && kind != SHOP,
                n: 1,
                id,
                iy,
                fx,
                gx,
                gy,
                x: fx * gx,
                z: fy * gy,
                sx: d * turn.cos() / inward,
                sz: d * turn.sin() / inward,
                size,
            };
            let r1 = hash(id, iy, 1, 5);
            let [_, _, dye, plain] = four(r1);
            let mut v = look.view(plain, next(r1), 5, &sky);
            if cloth {
                look.cloth(&mut v, four(next(hash(id, iy, 2, 5))), 0.5, dye);
            }
            let v = v.day * below(look.z, look.ceiling(), look.size);
            sum += f64::from(v.1) / f64::from(n);
        }
        sum
    }

    /// The same for a box of one colour with a hole as large as the glass, by following the light: it goes
    /// from wall to wall as matt walls send it, and loses what they take.
    fn hollow(kind: i32) -> f64 {
        let k = kind as usize;
        let ([gx, gy], [a, b, low, top]) = BAYS[k];
        let high = gy - if kind == OFFICE { 0.45 } else { 0.25 };
        let size = [gx, high, if kind == OFFICE || kind == SHOP { 6.5 } else { 4.1 }];
        let mut h = hash(kind, 3, 5, 7);
        let mut r = || crate::layer::rnd(&mut h);
        let (n, mut sum) = (60_000, 0.0);
        for _ in 0..n {
            let mut p = [(a + (b - a) * r()) * gx, (low + (top - low) * r()) * gy, 0.0];
            // Glass before the ceiling and over it has no room behind it.
            let (mut wall, mut way, mut left) = (2, 1.0, if p[1] < high { f64::from(PANE) } else { 0.0 });
            while left > 1e-3 {
                let (u, turn) = (r(), r() * std::f32::consts::TAU);
                let mut d = [0.0; 3];
                d[wall] = (1.0 - u).sqrt() * way;
                (d[(wall + 1) % 3], d[(wall + 2) % 3]) = (u.sqrt() * turn.cos(), u.sqrt() * turn.sin());
                let to = |i: usize| if d[i] > 0.0 { (size[i] - p[i]) / d[i] } else { (-p[i] / d[i]).max(0.0) };
                let next = (0..3).filter(|i| d[*i] != 0.0).min_by(|i, j| to(*i).total_cmp(&to(*j))).unwrap();
                let t = to(next);
                (0..3).for_each(|i| p[i] = (p[i] + d[i] * t).clamp(0.0, size[i]));
                (wall, way) = (next, if d[next] > 0.0 { -1.0 } else { 1.0 });
                p[wall] = if way < 0.0 { size[wall] } else { 0.0 };
                let (x, z) = (p[0] / gx, p[1] / gy);
                if wall == 2 && way > 0.0 && x > a && x < b && z > low && z < top {
                    sum += left / f64::from(n);
                    break;
                }
                left *= f64::from(BACK[k]);
            }
        }
        sum
    }

    #[test]
    fn rooms_by_day_give_back_what_their_colours_say() {
        let mut wrong = Vec::new();
        for kind in 0..4 {
            // Under a light of 1 everywhere one sees the colours themselves.
            let back = given_back(kind, false, 0.005, |_, _| Sky { face: 0.0, side: 0.0, near: 1.0, all: 1.0 });
            // Where a third of a metre cannot be told apart, no things stand in the room.
            let (due, empty) = (hollow(kind), given_back(kind, false, 0.36, Sky::of));
            let (room, with) = (given_back(kind, false, 0.005, Sky::of), given_back(kind, true, 0.005, Sky::of));
            // Seen with `--no-capture`.
            println!("use {kind}: colours {back:.3}, due {due:.4}, empty {empty:.4}, with things {room:.4}, and with cloth {with:.4}");
            let known = (back - f64::from(BACK[kind as usize])).abs() < 0.02;
            // Things near the window get more light than the walls behind them, and curtains yet more.
            if !known || !(0.8..1.25).contains(&(empty / due)) || room < empty * 0.95 || with < room * 0.97 || with > 0.65 * 0.5 {
                wrong.push(format!("use {kind}: due {due:.4}, empty {empty:.4}, {room:.4} with things, {with:.4} with cloth, colours {back:.3}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
