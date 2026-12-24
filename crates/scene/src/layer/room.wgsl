// The layer `room`: what is seen through a window. The twin of room.rs, which explains it: a change here
// is a change there.

fn ly_four(h: u32) -> vec4<f32> {
    return vec4<f32>((vec4<u32>(h) >> vec4<u32>(0u, 8u, 16u, 24u)) & vec4<u32>(255u)) * (1.0 / 256.0);
}
fn ly_below(x: f32, a: f32, w: f32) -> f32 {
    return clamp((a - x) / w + 0.5, 0.0, 1.0);
}
fn ly_tri(x: f32) -> f32 { return abs(2.0 * fract(x) - 1.0); }
fn ly_tone(v: f32, h: f32, s: f32) -> vec3<f32> {
    return mix(vec3<f32>(1.0), vec3<f32>(ly_tri(h), ly_tri(h + 2.0 / 3.0), ly_tri(h + 1.0 / 3.0)), s) * v;
}
fn ly_thing(r: vec3<f32>) -> vec3<f32> {
    return ly_tone(0.08 + 0.62 * r.x, r.y * r.y, 0.1 + 0.7 * r.z * r.z);
}

struct LyView { day: vec3<f32>, lamp: vec3<f32>, near: f32 }
fn ly_over(v: ptr<function, LyView>, k: f32, c: vec3<f32>, day: f32, lamp: f32) {
    (*v).day = mix((*v).day, c * day, k);
    (*v).lamp = mix((*v).lamp, c * lamp, k);
}

// The room and the way one looks into it: `at` is where one looks through the glass, `slope` how far
// sideways and up for each metre inwards, `grow` a bay and a storey, `use_` what it is used for.
struct LyLook { use_: i32, n: f32, id: i32, iy: i32, fx: f32, grow: vec2<f32>, at: vec2<f32>, slope: vec2<f32>, size: f32, high: f32 }

fn ly_to(slope: f32, at: f32, end: f32) -> f32 {
    if slope > 1e-5 { return (end - at) / slope; }
    if slope < -1e-5 { return -at / slope; }
    return 1e9;
}

fn ly_room(l: Layer, b0: Surf, s: Spot, a: f32, seed: u32) -> Surf {
    var b = b0;
    let grow = clamp(s.grow * l.scale, vec2<f32>(0.3), vec2<f32>(60.0));
    let q0 = s.uv * (1.0 / l.scale);
    let c0 = floor(q0);
    let f = q0 - c0;
    let ix = i32(c0.x);
    let iy = i32(c0.y);
    let coded = iy >= 256;
    let code = select(0, ix & 7, coded);
    var use_ = select(bitcast<i32>(ly_hash(ix, iy, 4, seed)), iy, coded) & 3;
    if l.height > 0.02 {
        use_ = 3;
    } else if !coded && use_ == 3 {
        use_ = 1;
    }
    let office = use_ == 0;
    let shop = use_ == 3;
    let far = s.size * 2.0 / grow.y;
    let some = ly_seen(far);
    let whole = 1.0 - ly_smooth(0.1, 0.28, far);
    var day = vec3<f32>(vec4<f32>(0.093, 0.126, 0.161, 0.059)[use_ & 3]);
    let shown = vec4<f32>(0.45, 0.34, 0.34, 0.28)[use_ & 3];
    var lamp = vec3<f32>(shown);
    if some > 0.0 {
        var n = 1;
        var k = 0;
        if code > 2 && code < 6 {
            n = 3;
            k = code - 3;
        } else if code > 0 && code < 3 {
            n = 2;
            k = code - 1;
        }
        let id = select(ix, ix >> 3u, coded);
        let r1 = ly_hash(id, iy, 1, seed);
        let own = ly_four(r1);
        let st = ly_four(ly_hash(select(iy, (iy >> 2u) & 15, coded), use_, 3, seed));
        var much = 0.3 + 1.5 * own.x * own.x * own.x;
        var cool = own.y;
        if office {
            much = 0.5 + 0.6 * st.x;
            cool = (st.y - 0.5) * 1.4;
        } else if shop {
            much = 0.7 + 0.6 * own.x;
            cool = (cool - 0.5) * 0.6;
        } else {
            cool = (cool - 0.6) * 0.8;
        }
        let light = vec3<f32>(1.0 - 0.1 * cool, 1.0 + 0.06 * cool, 1.0 + 0.5 * cool) * (much * shown);
        lamp = mix(lamp, light * (1.0 / vec4<f32>(0.8, 0.675, 0.675, 1.0)[use_ & 3]), some);
        let p1 = ly_hash(ix, iy, 2, seed);
        let t = ly_four(p1);
        let lean = s.tu * ((t.x - 0.5) * 0.016 + (t.y - 0.5) * 0.03 * (f.x - 0.5)) + s.tv * ((t.z - 0.5) * 0.012 + (t.w - 0.3) * 0.03 * (f.y - 0.5));
        b.tilt += lean * (a * some);
        day *= mix(1.0, 0.4 + 1.2 * t.y, some);
        if whole > 0.0 {
            let slope = vec2<f32>(dot(s.eye, s.tu), dot(s.eye, s.tv)) / max(-dot(s.eye, s.n), 0.05);
            let high = grow.y - select(0.25, 0.45, office);
            let look = LyLook(use_, f32(n), id, iy, f.x, grow, vec2<f32>(f32(k) + f.x, f.y) * grow, slope, max(s.size, 0.004), high);
            var v = ly_view(look, own.w, ly_next(r1), seed);
            ly_cloth(&v, look, ly_four(ly_next(p1)), st.z, own.z);
            let inside = ly_below(look.at.y, high, look.size);
            day = mix(day, v.day * inside, whole);
            lamp = mix(lamp, v.lamp * light * (inside / vec4<f32>(0.324, 0.109, 0.070, 0.215)[use_ & 3]), whole);
        }
    }
    b.color = mix(b.color, b.color * b.metallic + day * l.color * (1.0 - b.metallic), a);
    b.glow *= mix(vec3<f32>(1.0), lamp * l.color, a);
    return b;
}

fn ly_view(o: LyLook, plain: f32, r2: u32, seed: u32) -> LyView {
    let office = o.use_ == 0;
    let shop = o.use_ == 3;
    let home = !office && !shop;
    let wide = o.grow.x * o.n;
    let r3 = ly_next(r2);
    let a = ly_four(r2);
    let b = ly_four(r3);
    let deep = select(5.0, 3.2, home) + select(3.0, 1.8, home) * b.z;
    let tx = ly_to(o.slope.x, o.at.x, wide);
    let tz = ly_to(o.slope.y, o.at.y, o.high);
    var wall = ly_tone(0.32 + 0.5 * plain, 0.98 + 0.2 * a.x, 0.08 + 0.5 * a.y * a.y * a.y);
    if !home { wall = mix(wall, vec3<f32>(0.78, 0.78, 0.76), 0.6) * select(1.0, 0.6, shop); }
    let lx = wide * (0.25 + 0.5 * a.z);
    let hang = a.w;
    let lz = o.high - select(1.0, 0.35, hang < 0.5);
    let lt = deep * (0.35 + 0.4 * b.x);
    let spread = b.y;
    let bulb = vec4<f32>(lx, lz, lt, spread);

    let t0 = max(min(min(tx, tz), deep), 0.0);
    let t1 = max(min(tx, tz), min(max(tx, tz), deep));
    let p = o.at + o.slope * t0;
    let w = o.size * (1.0 + 0.12 * t0);
    var e = ly_lamps(o, bulb, deep, p, t0);
    let sky = ly_sky(o, wide, deep);
    var day = ly_day(sky, select(sky.y, sky.x, t0 >= deep), t0);
    var c = wall;
    if t0 >= deep {
        let door = ly_below(abs(p.x - wide * spread), 0.45, w) * ly_below(p.y, 2.05, w);
        let q = (p.x + 1.7 * hang) * (1.0 / 1.5);
        let iq = floor(q);
        let u = abs((q - iq - 0.5) * 1.5);
        let h = ly_hash(i32(iq), o.id, o.iy, seed + 9u);
        let g = ly_four(h);
        if shop {
            let row = floor(p.y * 2.5);
            let k = ly_four(ly_hash(i32(floor(p.x * 6.0)), i32(row), i32(iq), seed + 7u));
            let one = ly_below(p.y - row * 0.4, 0.12 + 0.2 * k.x, w) * ly_seen(w * 5.0);
            let goods = mix(vec3<f32>(0.22, 0.2, 0.18), ly_thing(k.yzw), one);
            c = mix(c, goods, ly_below(u, 0.66, w) * ly_below(p.y, 1.6 + 0.8 * g.z, w));
        } else {
            c = mix(c, vec3<f32>(0.33, 0.25, 0.18), door * 0.9);
            if g.x < 0.5 {
                let d = max(u - (0.16 + 0.3 * g.y), abs(p.y - 1.6) - (0.14 + 0.24 * g.z));
                c = mix(c, vec3<f32>(0.08, 0.07, 0.06), ly_below(d, 0.03, w) * (1.0 - door));
                c = mix(c, ly_thing(ly_four(ly_next(h)).xyz), ly_below(d, 0.0, w) * (1.0 - door));
            }
        }
    } else if tz <= tx {
        if o.slope.y > 0.0 {
            c = vec3<f32>(0.8, 0.8, 0.78);
            e *= select(0.7, 0.5, shop);
            day *= 0.8;
            let every = select(vec2<f32>(1.3), vec2<f32>(2.4, 1.8), office);
            let u = abs(fract(vec2<f32>(p.x, t0) / every) - 0.5) * every;
            if office {
                e += 5.5 * mix(0.09, ly_below(u.x, 0.6, w * 1.5) * ly_below(u.y, 0.15, w * 3.0), ly_seen(w));
            } else if shop {
                e += 12.0 * mix(0.02, ly_below(length(u), 0.1, w * 2.0), ly_seen(w * 2.0));
            }
        } else {
            c = ly_tone(select(0.3, 0.34, home), 0.08, select(0.25, 0.62, home) * spread);
            day *= 1.2;
        }
    } else {
        let q = t0 * (1.0 / 1.4);
        let iq = floor(q);
        let h = ly_four(ly_hash(i32(iq), o.id, select(8, 7, o.slope.x > 0.0), seed + bitcast<u32>(o.iy)));
        if h.x < 0.5 {
            let own = ly_thing(h.yzw) * 0.7;
            c = mix(c, own, ly_below(p.y, 0.7 + 2.8 * h.x, w) * ly_below(abs(q - iq - 0.5) * 1.4, 0.6, w));
        }
    }
    let near = 1.0 - min((t1 - t0) * 1.1, 1.0);
    let shade = 1.0 - 0.35 * near * near;
    var v = LyView(c * (day * shade), c * (e * shade), ly_lamps(o, bulb, deep, o.at, 0.1) * select(1.1, 1.7, home));
    let fine = 1.0 - ly_smooth(0.045, 0.09, o.size);
    if fine > 0.0 {
        let empty = v;
        let rows = ly_four(ly_next(r3));
        for (var far = 1; far >= 0; far--) {
            let q = select(rows.z, rows.x, far == 0);
            let at = select(rows.w, rows.y, far == 0);
            let t = select(deep * select(mix(0.42, 0.8, q), mix(0.5, 0.85, q), shop), 0.55 + 0.7 * q, far == 0);
            if t < t0 {
                let x = o.at + o.slope * t;
                let light = ly_lamps(o, bulb, deep, x, t) * select(select(0.55, 0.85, far == 1), 1.15, shop);
                ly_figures(&v, o, far, vec4<f32>(x, o.size * (1.0 + 0.12 * t), at), ly_day(sky, sky.x, t), light, seed);
            }
        }
        v.day = mix(empty.day, v.day, fine);
        v.lamp = mix(empty.lamp, v.lamp, fine);
    }
    if home && lt < t0 {
        let x = o.at + o.slope * lt - vec2<f32>(lx, lz);
        let w = o.size * (1.0 + 0.12 * lt);
        ly_over(&v, ly_below(sqrt(x.x * x.x + x.y * x.y * 1.4), 0.15, w), vec3<f32>(0.85, 0.8, 0.7), 0.05, 4.5);
        ly_over(&v, ly_below(abs(x.x), 0.012, w) * ly_below(-x.y, 0.0, w), vec3<f32>(0.1), 0.03, 0.5);
    }
    return v;
}
fn ly_lamps(o: LyLook, bulb: vec4<f32>, deep: f32, p: vec2<f32>, t: f32) -> f32 {
    if o.use_ == 0 { return 0.8 + 0.2 * p.y / o.high - 0.35 * max(t / deep - 0.6, 0.0); }
    if o.use_ == 3 {
        let d = fract(p.x * (1.0 / 1.3)) - 0.5;
        return (0.25 + 0.85 / (1.0 + 9.0 * d * d)) * (1.25 - 0.75 * p.y / o.high) * (1.0 - 0.5 * t / deep);
    }
    let d = vec3<f32>(p, t) - bulb.xyz;
    return 0.04 + 2.2 / (1.0 + dot(d, d) / (0.3 + 0.7 * bulb.w));
}
fn ly_sky(o: LyLook, wide: f32, deep: f32) -> vec4<f32> {
    let k = o.use_ & 3;
    let back = vec4<f32>(0.47, 0.45, 0.42, 0.4)[k];
    let open = vec4<f32>(0.8, 0.28, 0.67, 0.6)[k] * wide * o.grow.y;
    let inner = 2.0 * (wide * o.high + (wide + o.high) * deep) - open;
    let q = open * 0.31830988618;
    let again = 0.75 * back / (1.0 - back * inner / (inner + open));
    return vec4<f32>(0.65, 0.65 * sqrt(q) / (wide + o.high), 1.0 / q, 0.65 * open / inner * again);
}
fn ly_day(sky: vec4<f32>, share: f32, t: f32) -> f32 { return share / (1.0 + t * t * sky.z) + sky.w; }

// `at`: beside the left wall, above the floor, what cannot be told apart, and where the row begins.
fn ly_figures(v: ptr<function, LyView>, o: LyLook, far: i32, at: vec4<f32>, day: f32, e: f32, seed: u32) {
    let office = o.use_ == 0;
    let shop = o.use_ == 3;
    let home = !office && !shop;
    let z = at.y;
    let w = at.z;
    let step = select(1.15, 1.35, far == 1);
    let q = at.x / step + at.w;
    let iq = floor(q);
    let u = (q - iq - 0.5) * step;
    let au = abs(u);
    let h = ly_hash(i32(iq), o.id * 2 + far, o.iy, seed + 21u);
    let two = ly_four(h);
    let what = two.x;
    let m = two.y;
    let own = ly_thing(ly_four(ly_next(h)).xyz);
    var person = vec3<f32>(0.0);
    if (shop && (far == 1 || what < 0.4)) || (home && far == 1 && what < 0.2) {
        let top = select(0.4 + 0.45 * m, 1.3 + 0.9 * m, far == 1);
        let there = ly_below(au, step * 0.44, w) * ly_below(z, top, w);
        let thick = select(0.1 + 0.18 * fract(m * 7.0), 0.06, home);
        let row = floor(z * (1.0 / 0.34));
        let col = floor((u + 9.0) / thick);
        let g = ly_four(ly_hash(i32(col), i32(row), i32(iq), seed + 5u));
        let one = ly_below(z - row * 0.34, 0.13 + 0.17 * g.x, w) * ly_below(abs(u + 9.0 - (col + 0.5) * thick), thick * 0.44, w);
        let c = mix(vec3<f32>(0.09, 0.08, 0.07), mix(own * 0.8, ly_thing(g.yzw), 0.55), one);
        ly_over(v, there, mix(vec3<f32>(0.24, 0.22, 0.2), c, ly_seen(w * 1.5 / thick)), day, e * select(0.9, 1.6, shop));
    } else if shop {
        if what < 0.75 { person = vec3<f32>(u, 0.22, e * 1.5); }
    } else if office {
        if what < 0.68 {
            ly_over(v, ly_below(au, step * 0.5, w) * ly_below(abs(z - 0.73), 0.025, w), vec3<f32>(0.5, 0.46, 0.42), day, e);
            let screen = max(ly_below(au, 0.27, w) * ly_below(abs(z - 1.02), 0.17, w), ly_below(au, 0.03, w) * ly_below(abs(z - 0.8), 0.06, w));
            let on = m < 0.45;
            ly_over(v, screen, select(vec3<f32>(0.03, 0.03, 0.035), vec3<f32>(0.3, 0.37, 0.5), on), day * 0.3, select(e, 1.6, on));
            if fract(m * 9.0) < 0.5 { person = vec3<f32>(u - 0.33, -0.42, e); }
        } else if what < 0.85 {
            ly_over(v, ly_below(au, step * 0.48, w) * ly_below(z, select(1.1, 1.9, far == 1), w), vec3<f32>(0.45, 0.45, 0.44), day, e);
        } else {
            person = vec3<f32>(u, 0.0, e);
        }
    } else if what < 0.36 {
        let d = sqrt(u * u + (z - 1.02) * (z - 1.02) * 0.56);
        ly_over(v, ly_below(d, 0.2 + 0.11 * ly_tri(u * 3.1 + z * 4.3 + m), w + 0.02), vec3<f32>(0.06, 0.12, 0.045), day, e);
        ly_over(v, ly_below(au, 0.13, w) * ly_below(z, 0.72, w), vec3<f32>(0.42, 0.33, 0.27), day, e);
    } else if what < 0.62 {
        ly_over(v, ly_below(au, step * 0.5, w) * ly_below(z, 0.8 + 0.25 * fract(m * 5.0), w), own * 0.9, day, e * 0.9);
        ly_over(v, ly_below(au, step * 0.46, w) * ly_below(z, 0.52, w), vec3<f32>(0.6, 0.57, 0.52), day, e);
    } else if what < 0.75 {
        ly_over(v, ly_below(au, 0.012, w) * ly_below(z, 1.42, w), vec3<f32>(0.1), day, e);
        ly_over(v, ly_below(au, 0.17 - (z - 1.5) * 0.15, w) * ly_below(abs(z - 1.55), 0.15, w), vec3<f32>(0.8, 0.72, 0.6), day, e + 2.6);
    } else if what < 0.86 {
        person = vec3<f32>(u, 0.0, e);
    }
    if person.z > 0.0 {
        let tall = 1.0 / (0.93 + 0.13 * m);
        let x = person.x * tall;
        let y = (z - person.y) * tall;
        let light = person.z;
        var skin = vec3<f32>(0.72, 0.7, 0.66);
        if !shop { skin = ly_tone(0.12 + 0.4 * fract(m * 13.0), 0.07, 0.55); }
        ly_over(v, ly_below(abs(abs(x) - 0.09), 0.075, w) * ly_below(y, 0.9, w), vec3<f32>(0.07, 0.07, 0.09), day, light);
        let shoulders = 0.21 * (1.0 - ly_smooth(1.38, 1.53, y)) * mix(0.72, 1.0, ly_smooth(1.0, 1.4, y));
        ly_over(v, ly_below(abs(x), shoulders, w) * ly_below(abs(y - 1.18), 0.32, w), own, day, light);
        let head = (y - 1.62) * 0.8;
        ly_over(v, ly_below(sqrt(x * x + head * head), 0.095, w), skin, day, light);
        if !shop {
            let dark = fract(m * 17.0);
            let top = head - 0.035;
            ly_over(v, ly_below(sqrt(x * x + top * top), 0.1, w) * ly_below(1.65, y, w), ly_tone(0.03 + 0.3 * dark * dark, 0.07, 0.5), day, light);
        }
    }
}

fn ly_cloth(v: ptr<function, LyView>, o: LyLook, p: vec4<f32>, storey: f32, dye: f32) {
    let office = o.use_ == 0;
    let home = !office && o.use_ != 3;
    let w = o.size;
    let what = p.x;
    let m = p.y;
    let cream = mix(vec3<f32>(0.74, 0.71, 0.64), vec3<f32>(0.5, 0.49, 0.46), p.z);
    let x = vec2<f32>(o.fx * o.grow.x, o.at.y) + o.slope * 0.07;
    var many = select(0.0, 0.4, home);
    if office { many = select(0.2, 0.62, storey < 0.7); }
    if what < many {
        var down = m;
        if office { down = select(select(0.85, 0.45, m < 0.75), 0.12 + 0.15 * m, m < 0.4); }
        let low = o.high - (o.high - 0.5) * down;
        var slats = 1.0;
        if office { slats = mix(0.85, 0.55 + 0.6 * fract(x.y * 20.0), ly_seen(w * (1.0 / 0.03))); }
        ly_over(v, 1.0 - ly_below(x.y, low, w), cream, 0.5 * slats, 0.4 * slats * (*v).near);
    }
    if home && what > 0.3 && what < 0.93 {
        let hotel = o.use_ == 2;
        var open = 0.1 + 0.32 * m * m;
        if hotel { open = select(0.12 + 0.1 * m, 0.5, m < 0.25); }
        let fold = mix(0.75, 0.5 + 0.5 * ly_tri(x.x * (1.0 / 0.13) + m), ly_seen(w * (1.0 / 0.07)));
        let k = ly_below(min(o.fx, 1.0 - o.fx) * o.grow.x, open * o.grow.x, w);
        if p.w < 0.35 {
            let net = mix(0.95, 0.85 + 0.2 * ly_tri(x.x * (1.0 / 0.09)), ly_seen(w * (1.0 / 0.05)));
            ly_over(v, (1.0 - k) * 0.45, vec3<f32>(0.8, 0.8, 0.78), 0.42, 0.45 * net * (*v).near);
        }
        let own = ly_tone(0.35 + 0.35 * dye, 0.95 + 0.3 * fract(dye * 7.0), 0.35 * fract(dye * 13.0));
        ly_over(v, k, mix(cream, own, select(0.7, 0.4, hotel)), 0.5 * fold, 0.34 * fold * (*v).near);
    }
}
