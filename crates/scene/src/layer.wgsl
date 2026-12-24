// The layers of a living material. The twin of layer.rs, which explains it: a change here is a change
// there. The host gives `layer_row(at, row)`, `sincos_turn(x)` and `layer_texel(image, size, uv, level)`.

const LY_ROWS: u32 = 5u;
const LY_FAR: f32 = 1e9;
const LY_TAU: f32 = 6.2831853;

struct Spot {
    world: vec3<f32>,
    object: vec3<f32>,
    axis_x: vec3<f32>,
    axis_y: vec3<f32>,
    axis_z: vec3<f32>,
    n: vec3<f32>,
    uv: vec2<f32>,
    tu: vec3<f32>,
    tv: vec3<f32>,
    grow: vec2<f32>,
    eye: vec3<f32>,
    edge: f32,
    ground: f32,
    size: f32,
    time: f32,
}

struct Surf {
    color: vec3<f32>,
    roughness: f32,
    metallic: f32,
    coat: f32,
    coat_roughness: f32,
    anisotropy: f32,
    tilt: vec3<f32>,
    film_tilt: vec3<f32>,
    film: f32,
    cover: f32,
    glow: vec3<f32>,
}

// What the eye takes in of the light of a sign or screen, so that it keeps its colour.
fn ly_eyed(light: vec3<f32>) -> f32 {
    return 1.0 / (1.0 + max(light.x, max(light.y, light.z)) * (1.0 / 1.4));
}

fn ly_smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = clamp((x - lo) / (hi - lo), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
fn ly_slope(lo: f32, hi: f32, x: f32) -> f32 {
    let t = clamp((x - lo) / (hi - lo), 0.0, 1.0);
    return 6.0 * t * (1.0 - t) / (hi - lo);
}

fn ly_hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    var h = (bitcast<u32>(x) * 0x9E3779B1u) ^ (bitcast<u32>(y) * 0x85EBCA77u) ^ (bitcast<u32>(z) * 0x27D4EB2Fu) ^ (seed * 0xC2B2AE3Du);
    h = h ^ (h >> 15u);
    h = h * 0x2C1B3C6Du;
    h = h ^ (h >> 12u);
    h = h * 0x297A2D39u;
    return h ^ (h >> 15u);
}
fn ly_next(h: u32) -> u32 {
    let k = (h ^ (h >> 13u)) * 0x5BD1E995u;
    return k ^ (k >> 15u);
}
// The number that a state of `ly_next` stands for.
fn ly_unit(h: u32) -> f32 {
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

fn ly_seen(z: f32) -> f32 {
    return 1.0 - ly_smooth(0.35, 0.9, z);
}

fn ly_corner(h: u32, d: vec3<f32>) -> vec4<f32> {
    let a = 1.0 - 2.0 * f32(h & 1u);
    let b = 1.0 - f32(h & 2u);
    let k = (h >> 2u) & 3u;
    var g = vec3<f32>(b, a, 0.0);
    if k == 0u {
        g = vec3<f32>(a, b, 0.0);
    } else if k == 1u {
        g = vec3<f32>(a, 0.0, b);
    } else if k == 2u {
        g = vec3<f32>(0.0, a, b);
    }
    return vec4<f32>(dot(g, d), g);
}

// Value, and slope.
fn ly_noise(p: vec3<f32>, seed: u32) -> vec4<f32> {
    let c = floor(p);
    let d = p - c;
    let i = vec3<i32>(c);
    let f = d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
    let s = 30.0 * d * d * (d * (d - 2.0) + 1.0);
    let n000 = ly_corner(ly_hash(i.x, i.y, i.z, seed), d);
    let n100 = ly_corner(ly_hash(i.x + 1, i.y, i.z, seed), d - vec3<f32>(1.0, 0.0, 0.0));
    let n010 = ly_corner(ly_hash(i.x, i.y + 1, i.z, seed), d - vec3<f32>(0.0, 1.0, 0.0));
    let n110 = ly_corner(ly_hash(i.x + 1, i.y + 1, i.z, seed), d - vec3<f32>(1.0, 1.0, 0.0));
    let n001 = ly_corner(ly_hash(i.x, i.y, i.z + 1, seed), d - vec3<f32>(0.0, 0.0, 1.0));
    let n101 = ly_corner(ly_hash(i.x + 1, i.y, i.z + 1, seed), d - vec3<f32>(1.0, 0.0, 1.0));
    let n011 = ly_corner(ly_hash(i.x, i.y + 1, i.z + 1, seed), d - vec3<f32>(0.0, 1.0, 1.0));
    let n111 = ly_corner(ly_hash(i.x + 1, i.y + 1, i.z + 1, seed), d - vec3<f32>(1.0, 1.0, 1.0));
    let x00 = mix(n000, n100, f.x);
    let x10 = mix(n010, n110, f.x);
    let x01 = mix(n001, n101, f.x);
    let x11 = mix(n011, n111, f.x);
    let y0 = mix(x00, x10, f.y);
    let y1 = mix(x01, x11, f.y);
    let r = mix(y0, y1, f.z);
    let across = vec3<f32>(
        mix(mix(n100.x - n000.x, n110.x - n010.x, f.y), mix(n101.x - n001.x, n111.x - n011.x, f.y), f.z),
        mix(x10.x - x00.x, x11.x - x01.x, f.z),
        y1.x - y0.x,
    );
    return r + vec4<f32>(0.0, across * s);
}

struct Fbm { v: f32, g: vec3<f32>, fine: f32, seen: f32 }

fn ly_fbm(p: vec3<f32>, z: f32, octaves: u32, seed: u32) -> Fbm {
    var out = Fbm(0.0, vec3<f32>(0.0), 0.0, ly_seen(z));
    var amp = 1.0;
    var freq = 1.0;
    for (var i = 0u; i < octaves; i++) {
        let w = ly_seen(z * freq) * amp;
        if w <= 0.0 { break; }
        let shift = f32(i) * 17.31;
        let n = ly_noise(p * freq + vec3<f32>(shift, shift * 0.37, shift * 0.73), seed + i);
        out.v += n.x * w;
        out.g += n.yzw * (w * freq);
        if i > 0u { out.fine += n.x * w; }
        amp *= 0.5;
        freq *= 2.03;
    }
    return out;
}

const LY_REACH: f32 = 0.62;
fn ly_even(v: f32) -> f32 { return ly_smooth(-LY_REACH, LY_REACH, v); }
fn ly_even_slope(v: f32) -> f32 { return ly_slope(-LY_REACH, LY_REACH, v); }

fn ly_spread(u: f32, a: f32, w: f32) -> vec2<f32> {
    let lo = 1.0 - a * (1.0 + w);
    return vec2<f32>(ly_smooth(lo, lo + w, u), ly_slope(lo, lo + w, u));
}
fn ly_spread_mean(a: f32, w: f32) -> f32 {
    let lo = 1.0 - a * (1.0 + w);
    let t = clamp((1.0 - lo) / w, 0.0, 1.0);
    let edge = w * t * t * t * (1.0 - 0.5 * t);
    return edge + max(1.0 - lo - w, 0.0) - max(-lo, 0.0) * 0.5;
}

struct LyNear { gap: f32, g: vec3<f32>, id: u32 }

fn ly_nearest(p: vec3<f32>, seed: u32) -> LyNear {
    let c = floor(p - 0.5);
    let i = vec3<i32>(c);
    var d1 = 81.0;
    var d2 = 81.0;
    var v1 = vec3<f32>(9.0);
    var v2 = vec3<f32>(9.0);
    var id = 0u;
    for (var k = 0; k < 8; k++) {
        let o = vec3<i32>(k & 1, (k >> 1u) & 1, k >> 2u);
        let h = ly_hash(i.x + o.x, i.y + o.y, i.z + o.z, seed);
        let r1 = ly_next(h);
        let r2 = ly_next(r1);
        let r3 = ly_next(r2);
        let v = p - (c + vec3<f32>(o) + 0.2 + 0.6 * vec3<f32>(ly_unit(r1), ly_unit(r2), ly_unit(r3)));
        let d = dot(v, v);
        if d < d1 {
            d2 = d1;
            v2 = v1;
            d1 = d;
            v1 = v;
            id = h;
        } else if d < d2 {
            d2 = d;
            v2 = v;
        }
    }
    let l1 = max(sqrt(d1), 1e-6);
    let l2 = max(sqrt(d2), 1e-6);
    return LyNear(l2 - l1, v2 * (1.0 / l2) - v1 * (1.0 / l1), id);
}

struct Shape { k: f32, g: vec3<f32>, guv: vec2<f32>, tone: f32 }

struct Layer {
    amount: f32,
    scale: f32,
    seed: u32,
    kind: u32,
    blend: u32,
    world: bool,
    by: u32,
    color: vec3<f32>,
    tints: f32,
    roughness: f32,
    metallic: f32,
    height: f32,
    speed: f32,
    from_to: vec2<f32>,
    what: u32,
    spot: vec2<f32>,
    row: u32,
}

fn ly_layer(at: u32) -> Layer {
    let r0 = layer_row(at, 0u);
    let r1 = layer_row(at, 1u);
    let r2 = layer_row(at, 2u);
    let r3 = layer_row(at, 3u);
    let w = u32(r0.w);
    return Layer(r0.x, r0.y, u32(r0.z), w & 31u, (w >> 5u) & 3u, ((w >> 7u) & 1u) == 1u, (w >> 8u) & 7u, r1.xyz, r1.w, r2.x, r2.y, r2.z, r2.w, r3.xy, w, r3.zw, at);
}

fn ly_turned(s: Spot, g: vec3<f32>) -> vec3<f32> {
    return s.axis_x * g.x + s.axis_y * g.y + s.axis_z * g.z;
}

fn ly_mask(l: Layer, s: Spot, at: vec3<f32>, z: f32) -> f32 {
    var x = 0.0;
    switch l.by {
        case 0u: { return 1.0; }
        case 1u: { x = at.z; }
        case 2u: { x = s.n.z; }
        case 3u: { x = s.edge; }
        case 4u: { x = ly_even(ly_noise(at * (0.6 / l.scale), select(l.seed, 0u, l.kind == 21u) + 77u).x * 1.4 * ly_seen(z * 0.6)); }
        default: { x = s.ground; }
    }
    let a = l.from_to.x;
    let b = l.from_to.y;
    if a == b { return select(0.0, 1.0, x >= b); }
    if a < b { return ly_smooth(a, b, x); }
    return 1.0 - ly_smooth(b, a, x);
}

fn ly_waves(p: vec3<f32>, z: f32, t: f32, scale: f32, seed: u32) -> vec2<f32> {
    var g = vec2<f32>(0.0);
    var freq = 1.0;
    var amp = 1.0;
    let pace = 1.25 / sqrt(scale);
    for (var i = 0; i < 7; i++) {
        let w = ly_seen(z * freq) * amp;
        if w <= 0.0 { break; }
        let r1 = ly_next(ly_hash(i, 0, 0, seed));
        let r2 = ly_next(r1);
        let sc = sincos_turn(0.06 + 0.34 * (ly_unit(r1) - 0.5) + select(0.22, 0.0, (i & 1) == 0));
        let turns = (p.x * sc.y + p.y * sc.x) * freq - t * pace * sqrt(freq) + ly_unit(r2);
        let d = sincos_turn(turns).y * w * freq * LY_TAU;
        g += vec2<f32>(sc.y, sc.x) * d;
        freq *= 1.63;
        amp *= 0.47;
    }
    return g;
}

fn ly_scratches(l: Layer, s: Spot, a: f32, inv: f32, seed: u32) -> Shape {
    var o = Shape(0.0, vec3<f32>(0.0), vec2<f32>(0.0), 0.0);
    let wide = max(0.0011 * l.scale, 0.00002);
    let w = max(s.size * 0.8, wide);
    let strong = wide / w;
    if strong < 0.02 {
        o.k = a * 0.02;
        return o;
    }
    for (var i = 0; i < 3; i++) {
        let sc = sincos_turn(0.13 + f32(i) * 0.381 + f32(l.seed) * 0.17);
        let x = (s.uv.x * sc.y + s.uv.y * sc.x) * inv;
        let y = (s.uv.y * sc.y - s.uv.x * sc.x) * inv * 9.0;
        let ix = floor(x);
        let iy = floor(y);
        var h = ly_next(ly_hash(i32(ix), i32(iy), i, seed));
        if ly_unit(h) > 0.25 + 0.75 * a { continue; }
        let fx = x - ix;
        let fy = y - iy;
        h = ly_next(h);
        var middle = 0.3 + 0.4 * ly_unit(h);
        h = ly_next(h);
        middle = middle + (fx - 0.5) * (ly_unit(h) - 0.5) * 0.5;
        let d = (fy - middle) * l.scale * (1.0 / 9.0);
        let ends = ly_smooth(0.0, 0.3, fx) * (1.0 - ly_smooth(0.6, 1.0, fx));
        h = ly_next(h);
        let line = (1.0 - ly_smooth(0.0, w, abs(d))) * ends * strong * (0.35 + 0.65 * ly_unit(h));
        o.k = max(o.k, line * sqrt(a));
        let g = ly_slope(0.0, w, abs(d)) * ends * strong * select(1.0, -1.0, d > 0.0);
        o.guv += vec2<f32>(-sc.x, sc.y) * g;
    }
    return o;
}

fn ly_fingerprints(l: Layer, s: Spot, a: f32, inv: f32, seed: u32) -> f32 {
    let p = s.uv * inv;
    let c = floor(p);
    var h = ly_next(ly_hash(i32(c.x), i32(c.y), 0, seed));
    if ly_unit(h) > a { return 0.0; }
    let h1 = ly_next(h);
    let h2 = ly_next(h1);
    h = ly_next(h2);
    let sc = sincos_turn(ly_unit(h));
    let e = (p - (c + 0.3 + 0.4 * vec2<f32>(ly_unit(h1), ly_unit(h2)))) * l.scale;
    let d = vec2<f32>(e.x * sc.y + e.y * sc.x, e.y * sc.y - e.x * sc.x);
    let r = sqrt(d.x * d.x * (1.0 / (0.0085 * 0.0085)) + d.y * d.y * (1.0 / (0.012 * 0.012)));
    if r > 1.15 { return 0.0; }
    let n = ly_noise(vec3<f32>(d * 160.0, f32(h) * 1e-7), seed).x;
    let inside = 1.0 - ly_smooth(0.7, 1.15, r + n * 0.5);
    let ring = sqrt(d.x * d.x * 1.6 + (d.y + 0.003) * (d.y + 0.003)) + n * 0.0012;
    let ridge = 0.5 + 0.5 * sincos_turn(ring * (1.0 / 0.0009)).x * ly_seen(s.size * (1.0 / 0.0009));
    return inside * (0.2 + 0.8 * ridge) * ly_smooth(-0.35, 0.2, n + 0.1) * (0.5 + 0.5 * a);
}

fn ly_wet(l: Layer, b0: Surf, s: Spot, p: vec3<f32>, z: f32, a: f32, seed: u32, t: f32) -> Surf {
    var b = b0;
    let level = ly_smooth(0.95, 0.995, s.n.z);
    let f = ly_fbm(vec3<f32>(p.xy, select(p.z, 0.37, level > 0.0)), z, 4u, seed);
    let much = ly_smooth(0.2, 1.0, a) * 0.72;
    let pool = level * mix(ly_spread_mean(much, 0.12), ly_spread(ly_even(f.v), much, 0.12).x, f.seen);
    let damp = ly_smooth(0.0, 0.45, a) * mix(0.75 + 0.25 * ly_even(f.v), 1.0, pool);
    let deep = damp * (0.35 + 0.65 * b.roughness) * (1.0 - b.metallic);
    b.color = b.color * mix(vec3<f32>(1.0), 0.35 + 0.45 * b.color, deep);
    b.roughness = mix(b.roughness, b.roughness * 0.72, damp);
    let film = pool + (1.0 - pool) * damp * 0.55 * ly_smooth(-0.6, 0.2, s.n.z);
    b.coat_roughness = mix(b.coat_roughness, mix(0.3, max(l.roughness, 0.0), pool), film);
    b.coat = max(b.coat, film);
    b.film = max(b.film, pool);
    let calm = pool * l.height;
    if calm <= 0.0 || l.speed == 0.0 { return b; }
    for (var i = 0; i < 2; i++) {
        let size = 0.32 + 0.17 * f32(i);
        let w = ly_seen(s.size * (1.0 / 0.03));
        if w <= 0.0 { break; }
        let q = s.world.xy * (1.0 / size) + vec2<f32>(0.4, 0.7) * f32(i);
        let c = floor(q);
        let when = abs(t) + ly_unit(ly_next(ly_hash(i32(c.x), i32(c.y), 9 + i, seed)));
        let turn = floor(when);
        let age = when - turn;
        let h1 = ly_next(ly_hash(i32(c.x), i32(c.y), i32(turn), seed ^ 0x55u));
        let h2 = ly_next(h1);
        let e = (q - c - 0.35 - 0.3 * vec2<f32>(ly_unit(h1), ly_unit(h2))) * size;
        let d = max(length(e), 1e-4);
        let front = age * 0.32 * size;
        let off = (d - front) * (1.0 / 0.012);
        let there = (1.0 - ly_smooth(0.0, 2.2, abs(off))) * (1.0 - age) * (1.0 - ly_smooth(0.25 * size, 0.34 * size, d));
        let g = sincos_turn(off * 0.5).y * there * w * calm * (0.5 * LY_TAU / 0.012) / d;
        b.film_tilt += vec3<f32>(e * g, 0.0);
    }
    return b;
}

fn ly_screen(l: Layer, s: Spot, z: f32, t: f32, seed: u32) -> vec3<f32> {
    let w = ly_seen(z * 2.0);
    if w <= 0.0 { return vec3<f32>(1.0); }
    let inv = 1.0 / l.scale;
    let x = s.uv.x * inv;
    let y = (s.uv.y - t) * inv;
    let iy = floor(y);
    let px = floor(x * (1.0 / 16.0));
    let py = floor(iy * 0.125);
    var h = ly_next(ly_hash(i32(px), i32(py), 1, seed));
    let kind = ly_unit(h);
    let h1 = ly_next(h);
    let h2 = ly_next(h1);
    let h3 = ly_next(h2);
    let tint = 0.55 + 0.45 * vec3<f32>(ly_unit(h1), ly_unit(h2), ly_unit(h3));
    let inx = x * (1.0 / 16.0) - px;
    let iny = y * 0.125 - floor(y * 0.125);
    let frame = ly_smooth(0.02, 0.05, inx) * (1.0 - ly_smooth(0.95, 0.98, inx)) * ly_smooth(0.03, 0.09, iny) * (1.0 - ly_smooth(0.91, 0.97, iny));
    var e = vec3<f32>(0.22, 0.26, 0.34);
    if kind < 0.4 {
        let shade = (0.7 + 1.9 * iny) * frame;
        e = mix(e, shade * tint * tint * 1.9, frame);
    } else {
        let row = ly_next(ly_hash(i32(px), i32(iy), 2, seed));
        let long = 0.35 + 0.6 * ly_unit(row);
        let bold = ly_unit(ly_next(row)) < 0.2;
        let ix = floor(x * 1.7);
        let letter = select(0.0, 1.0, ly_unit(ly_next(ly_hash(i32(ix), i32(iy), 3, seed))) > 0.2);
        let fx = x * 1.7 - ix;
        let fy = y - iy;
        var ink = letter * ly_smooth(0.08, 0.2, fx) * (1.0 - ly_smooth(0.8, 0.92, fx)) * ly_smooth(0.2, 0.32, fy) * (1.0 - ly_smooth(0.68, 0.8, fy));
        if !(inx > 0.05 && inx < long) { ink = 0.0; }
        e = mix(e, select(vec3<f32>(3.4), 4.5 * tint, bold), ink);
    }
    return mix(vec3<f32>(1.0), e * l.color, w);
}

fn ly_drops(l: Layer, s: Spot, z: f32, a: f32, seed: u32, t: f32) -> Shape {
    let w = ly_seen(z * 2.0);
    var o = Shape(a * 0.27 * (1.0 - w), vec3<f32>(0.0), vec2<f32>(0.0), 0.0);
    if w <= 0.0 { return o; }
    let inv = 1.0 / l.scale;
    for (var i = 0; i < 3; i++) {
        let lane = i == 2;
        let k = select(1.0 + f32(i) * 1.3, 0.4, lane);
        let x = s.uv.x * inv * k + f32(i) * 0.43;
        var y = s.uv.y * inv * k + f32(i) * 0.21;
        let ix = floor(x);
        let tall = select(1.0, 0.22, lane);
        let h1 = ly_next(ly_hash(i32(ix), 7, i, seed));
        let run = select(0.0, t * inv * k * tall, lane);
        y = y * tall + run * (0.5 + ly_unit(h1)) + ly_unit(ly_next(h1));
        let iy = floor(y);
        var h = ly_next(ly_hash(i32(ix), i32(iy), i, seed));
        if ly_unit(h) > a * select(0.6, 0.4, lane) { continue; }
        h = ly_next(h);
        let r = 0.16 + 0.2 * ly_unit(h);
        h = ly_next(h);
        let dx = x - ix - r - (1.0 - 2.0 * r) * ly_unit(h);
        h = ly_next(h);
        let start = select(vec2<f32>(r, 1.0 - 2.0 * r), vec2<f32>(0.4, 0.2), lane);
        var dy = (y - iy - start.x - start.y * ly_unit(h)) / tall;
        if lane && dy > 0.0 { dy = dy * 0.45; }
        let d2 = (dx * dx + dy * dy) / (r * r);
        if d2 >= 1.0 { continue; }
        let there = 1.0 - ly_smooth(0.75, 1.0, d2);
        if there > o.k {
            o.k = there * w;
            o.guv = vec2<f32>(dx, dy) * (-2.0 * w * k * inv / (r * r));
        }
    }
    return o;
}

// A picture of the drawing: `Layer::picture_at` and what is done with it.
fn ly_picture(l: Layer, b0: Surf, s: Spot, a: f32, t: f32) -> Surf {
    var b = b0;
    let last = layer_row(l.row, 4u);
    let w = l.scale;
    let h = last.x;
    let own = ((l.what >> 12u) & 1u) == 1u;
    let turn = sincos_turn(l.tints);
    let d = s.uv - l.spot;
    var x = (d.x * turn.y + d.y * turn.x) / w;
    var y = (d.y * turn.y - d.x * turn.x) / h;
    let dims = u32(l.height);
    let tw = f32(dims / 4096u);
    let th = f32(dims % 4096u);
    let px = max(max(s.size / w * tw, s.size / h * th), 1.0);
    var inside = 1.0;
    if ((l.what >> 11u) & 1u) == 0u {
        let soft = clamp(s.size, 1e-6, 0.01 * min(w, h));
        inside = clamp((0.5 - abs(x - 0.5)) * w / soft + 0.5, 0.0, 1.0) * clamp((0.5 - abs(y - 0.5)) * h / soft + 0.5, 0.0, 1.0);
        if inside <= 0.0 {
            if own { b.glow = vec3<f32>(0.0); }
            return b;
        }
        let ex = min((px - 0.5) / tw, 0.5);
        let ey = min((px - 0.5) / th, 0.5);
        if l.speed == 0.0 { x = clamp(x, ex, 1.0 - ex); }
        y = clamp(y, ey, 1.0 - ey);
    }
    let c = layer_texel(l.seed, vec2<u32>(dims / 4096u, dims % 4096u), vec2<f32>(x + t / w, 1.0 - y), log2(px));
    var o = Shape(a * inside * c.w, vec3<f32>(0.0), vec2<f32>(0.0), 0.0);
    let tinted = c.xyz * (1.0 / max(c.w, 1e-4)) * l.color;
    b.glow *= mix(select(last.yzw, vec3<f32>(0.0), own), tinted * last.yzw, o.k);
    b.cover = 1.0 - (1.0 - b.cover) * (1.0 - o.k);
    var p = l;
    p.color = tinted;
    p.tints = 1.0;
    p.height = 0.0;
    return ly_put(p, b, s, o, 0.0);
}

// Colour, polish and relief of a layer over what is below.
fn ly_put(l: Layer, b0: Surf, s: Spot, o: Shape, cover: f32) -> Surf {
    var b = b0;
    let c = l.color * clamp(1.0 + o.tone, 0.2, 2.0);
    let k = o.k * l.tints;
    var color = mix(b.color, c, k);
    if l.blend == 1u {
        color = b.color * mix(vec3<f32>(1.0), c, k);
    } else if l.blend == 2u {
        color = 1.0 - (1.0 - b.color) * (1.0 - c * k);
    } else if l.blend == 3u {
        color = b.color + c * k;
    }
    b.color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    if l.roughness >= 0.0 { b.roughness = mix(b.roughness, l.roughness, o.k); }
    if l.metallic >= 0.0 { b.metallic = mix(b.metallic, l.metallic, o.k); }
    b.cover = 1.0 - (1.0 - b.cover) * (1.0 - cover);
    if cover > 0.0 { b.coat *= 1.0 - cover; }
    let g = o.g * l.height;
    b.tilt += select(ly_turned(s, g), g, l.world) + (s.tu * o.guv.x + s.tv * o.guv.y) * l.height;
    return b;
}

fn ly_lay(l: Layer, b0: Surf, s: Spot) -> Surf {
    var b = b0;
    let at = select(s.object, s.world, l.world);
    let inv = 1.0 / l.scale;
    let z = s.size * inv;
    let a = l.amount * ly_mask(l, s, at, z);
    if a <= 0.0 {
        if ((l.what >> 12u) & 1u) == 1u { b.glow = vec3<f32>(0.0); }
        return b;
    }
    let seed = l.seed * 31u + l.kind * 1009u;
    let t = l.speed * s.time;
    let p = at * inv;
    let up = s.n.z;
    var o = Shape(0.0, vec3<f32>(0.0), vec2<f32>(0.0), 0.0);
    var cover = 0.0;
    switch l.kind {
        case 0u: { // noise
            let f = ly_fbm(p - vec3<f32>(t * inv, 0.0, 0.0), z, 4u, seed);
            o.k = a * ly_even(f.v);
            o.g = f.g * (a * ly_even_slope(f.v) * inv);
        }
        case 1u: { // clouds
            var q = p - vec3<f32>(t * inv, 0.0, 0.0);
            let w = ly_seen(z);
            if w > 0.0 { q += ly_noise(q * 0.7, seed ^ 5u).yzw * (0.1 * w); }
            let f = ly_fbm(q, z, 3u, seed);
            o.k = a * ly_even(f.v);
            o.g = f.g * (a * ly_even_slope(f.v) * inv);
        }
        case 2u: { // cells
            let w = ly_seen(z * 1.5);
            o.k = a * 0.24;
            if w > 0.0 {
                let c = ly_nearest(p, seed);
                let joint = 1.0 - ly_smooth(0.03, 0.16, c.gap);
                o.k = a * mix(0.24, joint, w);
                o.g = c.g * (a * w * ly_slope(0.0, 0.35, c.gap) * inv);
                b.color *= 1.0 + a * w * 0.5 * (ly_unit(ly_next(c.id)) - 0.5);
            }
        }
        case 3u: { o = ly_scratches(l, s, a, inv, seed); }
        case 4u: { o.k = ly_fingerprints(l, s, a, inv, seed); }
        case 5u: { // dust
            let f = ly_fbm(p, z, 3u, seed);
            o.k = a * ly_smooth(0.2, 0.95, up) * (0.5 + 0.5 * ly_even(f.v));
            o.tone = f.fine * 0.3;
            cover = o.k * 0.8;
        }
        case 6u: { // wear
            if s.edge * inv > 3.0 { return b; }
            let f = ly_fbm(p * 0.35, z * 0.35, 4u, seed);
            let d = s.edge * inv / (0.15 + 0.85 * a) + f.v * 1.5;
            o.k = (1.0 - ly_smooth(0.25, 1.0, d)) * ly_smooth(0.0, 0.2, a);
            o.tone = f.fine * 0.6;
            o.g = f.g * (-ly_slope(0.25, 1.0, d) * 0.5 * inv);
        }
        case 7u: { // stains
            let f = ly_fbm(p, z, 4u, seed);
            let soft = select(0.6, 0.3, l.blend == 0u);
            let k = ly_spread(ly_even(f.v), a, soft);
            var near = k.x;
            var far = ly_spread_mean(a, soft);
            if l.blend != 0u {
                near = (0.35 * k.x + 1.3 * k.x * (1.0 - k.x)) * (0.85 + f.fine);
                far = 0.3 * far + 0.57 * 0.15 * min(2.67 * (1.0 - a), 1.0);
            }
            o.k = clamp(mix(far, near, f.seen), 0.0, 1.0);
            o.g = f.g * (f.seen * k.y * ly_even_slope(f.v) * inv);
            o.tone = f.fine * 0.9;
            cover = o.k * 0.7;
        }
        case 8u: { // rain streaks
            let wall = 1.0 - ly_smooth(0.25, 0.85, abs(up));
            if wall <= 0.0 { return b; }
            let f = ly_fbm(vec3<f32>(p.xy, (p.z + t * inv) * 0.05), z, 3u, seed);
            let u = ly_even(f.v);
            o.k = a * wall * mix(0.5, ly_smooth(0.3, 0.95, u), f.seen);
            o.g = f.g * vec3<f32>(1.0, 1.0, 0.05) * (a * wall * ly_slope(0.3, 0.95, u) * ly_even_slope(f.v) * inv);
            cover = o.k * 0.4;
        }
        case 9u: { return ly_wet(l, b, s, p, z, a, seed, t); }
        case 10u: { // ripples
            let level = ly_smooth(0.3, 0.8, abs(up));
            let w = ly_seen(z * 0.5);
            if level * w <= 0.0 {
                b.roughness = max(b.roughness, 0.12 * a * level);
                return b;
            }
            let calm = ly_noise(p * 0.4 + vec3<f32>(0.0, 0.0, t * 0.1), seed).x;
            let g = ly_waves(p, z, t, l.scale, seed) * (a * level * l.height * inv * (1.0 + 1.2 * calm));
            let tilt = select(s.axis_x * g.x + s.axis_y * g.y, vec3<f32>(g, 0.0), l.world);
            b.tilt += tilt;
            b.film_tilt += tilt;
            b.roughness = max(b.roughness, 0.12 * a * level * (1.0 - w));
            return b;
        }
        case 11u: { // moss
            let f = ly_fbm(p, z, 5u, seed);
            let low = 1.0 - ly_smooth(0.0, 1.5, s.ground);
            let grows = min(a * (0.55 + 0.45 * ly_smooth(-0.3, 0.8, up) + 0.3 * low), 1.0);
            let k = ly_spread(ly_even(f.v), grows, 0.22);
            o.k = mix(ly_spread_mean(grows, 0.22), k.x, f.seen);
            let d = ly_fbm(p * 9.0, z * 9.0, 2u, seed ^ 3u);
            o.g = f.g * (f.seen * k.y * ly_even_slope(f.v) * 0.6 * inv) + d.g * (o.k * 0.35 * 9.0 * inv);
            o.tone = d.v * 0.7 + f.fine * 0.8;
            cover = o.k;
        }
        case 12u: { // snow
            let f = ly_fbm(p, z, 4u, seed);
            let lies = min(a * ly_smooth(0.1, 0.75, up), 1.0);
            let k = ly_spread(ly_even(f.v), lies, 0.25);
            o.k = mix(ly_spread_mean(lies, 0.25), k.x, f.seen);
            o.g = f.g * ((f.seen * k.y * ly_even_slope(f.v) * 0.5 + 0.25 * o.k) * inv);
            cover = o.k;
        }
        case 13u: { // weave
            let x = s.uv.x * inv;
            let y = s.uv.y * inv;
            let w = ly_seen(z);
            o.k = a * 0.5;
            if w > 0.0 {
                let ix = floor(x);
                let iy = floor(y);
                let fx = x - ix - 0.5;
                let fy = y - iy - 0.5;
                let weft = ((i32(ix) + i32(iy)) & 1) == 1;
                let across = select(fx, fy, weft);
                let along = select(fy, fx, weft);
                let h = ly_next(select(ly_hash(i32(ix), 0, 0, seed), ly_hash(i32(iy), 1, 0, seed), weft));
                let round = 1.0 - 4.0 * across * across;
                o.k = a * mix(0.5, select(0.0, 1.0, weft), w);
                let shade = 1.0 - a * w * (0.45 * (1.0 - round) + 0.3 * 4.0 * along * along) + a * w * 0.25 * (ly_unit(h) - 0.5) + a * w * 0.22;
                b.color *= shade;
                let g = vec2<f32>(across * -5.0, along * -3.0) * (w * a * inv);
                o.guv = select(g, g.yx, weft);
            }
        }
        case 14u: { // brushed
            let f = ly_fbm(vec3<f32>(s.uv.x * inv, s.uv.y * inv * 0.008, 0.5), z, 3u, seed);
            o.k = a * ly_even(f.v);
            o.guv = vec2<f32>(f.g.x * a * inv, 0.0);
            b.color *= 1.0 + 0.35 * a * f.v;
            b.anisotropy = max(b.anisotropy, 0.75 * a);
        }
        case 15u: { // flakes
            let w = ly_seen(z * 0.8);
            o.k = a * 0.5;
            if w > 0.0 {
                let h0 = ly_next(ly_nearest(p, seed).id);
                let h1 = ly_next(h0);
                let h2 = ly_next(h1);
                let h3 = ly_next(h2);
                o.k = a * mix(0.5, ly_unit(h0), w);
                let g = (vec3<f32>(ly_unit(h1), ly_unit(h2), ly_unit(h3)) - 0.5) * (0.55 * a * w);
                b.tilt += select(ly_turned(s, g), g, l.world);
            }
            b.roughness = mix(b.roughness, max(l.roughness, 0.0) + 0.12 * (1.0 - w), a * 0.8);
            b.metallic = mix(b.metallic, max(l.metallic, 0.0), o.k * 0.7);
            b.color = mix(b.color, l.color, o.k * 0.45 * l.tints);
            b.film = max(b.film, min(a, 0.05) * 20.0);
            return b;
        }
        case 16u: { o.k = a * ly_smooth(0.0, 1.0, p.z); } // gradient
        case 17u: { // glow
            b.glow *= 1.0 + 0.5 * a * ly_fbm(p, z, 2u, seed).v;
            return b;
        }
        case 18u: { // screen
            b.glow *= mix(vec3<f32>(1.0), ly_screen(l, s, z, t, seed), a);
            return b;
        }
        case 20u: { // room
            return ly_room(l, b, s, a, seed);
        }
        case 19u: { // drops
            o = ly_drops(l, s, z, a, seed, t);
            b.film_tilt += (s.tu * o.guv.x + s.tv * o.guv.y) * l.height;
            b.film = max(b.film, o.k);
            b.coat = max(b.coat, o.k);
            b.coat_roughness = mix(b.coat_roughness, 0.03, o.k);
        }
        case 21u: { return ly_picture(l, b, s, a, t); }
        default: { return b; }
    }
    return ly_put(l, b, s, o, cover);
}

// The surface with `count` layers on it, whose rows begin at `at`.
fn dress(b0: Surf, s: Spot, at: u32, count: u32) -> Surf {
    var b = b0;
    for (var i = 0u; i < count; i++) {
        b = ly_lay(ly_layer(at + i * LY_ROWS), b, s);
    }
    let steep = length(b.tilt);
    if steep > 2.0 { b.tilt = b.tilt * (2.0 / steep); }
    return b;
}
