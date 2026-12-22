// Surface patterns, the same as `bidcad_scene::pattern` works out on the processor: metres on the
// surface in, colour, roughness and relief out. Only the first surfaces of a path need them.

struct Look {
  color: vec3f,
  rough: f32,
  height: f32,
}

fn sat3(c: vec3f) -> vec3f { return clamp(c, vec3f(0.0), vec3f(1.0)); }
fn wrap_i(a: i32, n: i32) -> i32 { let r = a % n; return select(r, r + n, r < 0); }
fn wrap_f(x: f32, p: f32) -> f32 { return clamp(x - floor(x / p) * p, 0.0, p * 0.9999999); }

fn cell_hash(x: i32, y: i32, seed: u32) -> u32 {
  var h = (u32(x) * 0x9E3779B1u) ^ (u32(y) * 0x85EBCA77u) ^ (seed * 0xC2B2AE3Du);
  h ^= h >> 15u;
  h *= 0x2C1B3C6Du;
  h ^= h >> 12u;
  h *= 0x297A2D39u;
  return h ^ (h >> 15u);
}
fn rnd(x: i32, y: i32, seed: u32) -> f32 { return f32(cell_hash(x, y, seed) >> 8u) * (1.0 / 16777216.0); }

fn slope(cx: i32, cy: i32, d: vec2f, seed: u32) -> f32 {
  let h = cell_hash(cx, cy, seed);
  let g = vec2f(f32(h & 0xffu), f32((h >> 8u) & 0xffu)) * (2.0 / 255.0) - 1.0;
  return dot(g, d);
}

/// Smooth noise in -1..1 on a lattice that repeats every `n` cells.
fn noise(p: vec2f, n: vec2i, seed: u32) -> f32 {
  let f = floor(p);
  let t = p - f;
  let x0 = wrap_i(i32(f.x), n.x);
  let y0 = wrap_i(i32(f.y), n.y);
  let x1 = select(x0 + 1, 0, x0 + 1 == n.x);
  let y1 = select(y0 + 1, 0, y0 + 1 == n.y);
  let s = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
  let a = mix(slope(x0, y0, t, seed), slope(x1, y0, t - vec2f(1.0, 0.0), seed), s.x);
  let b = mix(slope(x0, y1, t - vec2f(0.0, 1.0), seed), slope(x1, y1, t - vec2f(1.0, 1.0), seed), s.x);
  return clamp(mix(a, b, s.y) * 1.5, -1.0, 1.0);
}

struct Lattice { p: vec2f, n: vec2i }

/// Cells of about `feature` metres that fit the period a whole number of times.
fn lattice(p: vec2f, period: vec2f, feature: vec2f) -> Lattice {
  let n = clamp(floor(period / feature + 0.5), vec2f(1.0), vec2f(131072.0));
  return Lattice(p / period * n, vec2i(n));
}

fn fbm(l: Lattice, octaves: u32, seed: u32) -> f32 {
  var sum = 0.0;
  var amp = 0.5;
  var f = 1;
  for (var o = 0u; o < octaves; o++) {
    sum += amp * noise(l.p * f32(f), l.n * f, seed + o * 101u);
    amp *= 0.5;
    f *= 2;
  }
  return sum * 1.6;
}
fn lnoise(l: Lattice, seed: u32) -> f32 { return noise(l.p, l.n, seed); }

struct Near { d1: f32, d2: f32, id: vec2i }

/// Nearest and second nearest feature point of a jittered grid.
fn feature_points(l: Lattice, seed: u32) -> Near {
  let f = floor(l.p);
  var r = Near(9.0, 9.0, vec2i(0));
  for (var j = -1; j <= 1; j++) {
    for (var i = -1; i <= 1; i++) {
      let c = vec2i(wrap_i(i32(f.x) + i, l.n.x), wrap_i(i32(f.y) + j, l.n.y));
      let q = f + vec2f(f32(i), f32(j)) + 0.15 + 0.7 * vec2f(rnd(c.x, c.y, seed), rnd(c.x, c.y, seed ^ 0x5bd1u)) - l.p;
      let d = length(q);
      if (d < r.d1) {
        r = Near(d, r.d1, c);
      } else if (d < r.d2) {
        r.d2 = d;
      }
    }
  }
  return r;
}

struct Pat { a: vec3f, b: vec3f, size: vec2f, period: vec2f }

/// Wood figure over a board that repeats after `period`, running along y.
fn wood(p: vec2f, period: vec2f, a: vec3f, b: vec3f, seed: u32) -> Look {
  let bend = fbm(lattice(p, period, vec2f(0.11, 0.9)), 3u, 11u ^ seed);
  let rings = max(floor(period.x / 0.022 + 0.5), 1.0);
  var ring = sin(TAU * fract(p.x / period.x * rings + bend * 2.6)) * 0.5 + 0.5;
  ring = ring * ring * (0.6 + 0.4 * ring);
  let fibre = lnoise(lattice(p, period, vec2f(0.0022, 0.16)), 23u ^ seed);
  let pore = smoothstep(0.35, 0.75, lnoise(lattice(p, period, vec2f(0.0011, 0.030)), 37u ^ seed));
  let cloud = lnoise(lattice(p, period, vec2f(0.25, 0.8)), 51u ^ seed);
  let dark = clamp(0.10 + 0.46 * ring + 0.13 * fibre + 0.22 * pore + 0.12 * cloud, 0.0, 1.0);
  return Look(mix(a, b, dark), 0.06 * ring + 0.08 * pore, -0.00010 * pore - 0.00004 * ring + 0.00003 * fibre);
}

fn planks(m: Pat, p: vec2f) -> Look {
  let w = m.size.x;
  let l = m.size.y;
  let col = clamp(i32(floor(p.x / w)), 0, 15);
  let shift = fract(f32(col) * 0.381966 + 0.12 * rnd(col, 0, 5u)) * l;
  let t = (p.y + shift) / l;
  let row = wrap_i(i32(floor(t)), 4);
  let q = vec2f(p.x - f32(col) * w, fract(t) * l);
  let board = vec2f(4.0 * max(w, 0.12), 2.0 * max(l, 0.8));
  let g = q + vec2f(rnd(col, row, 1u), rnd(col, row, 2u)) * board;
  let k = wood(vec2f(wrap_f(g.x, board.x), wrap_f(g.y, board.y)), board, m.a, m.b, 7u);
  let tone = 0.80 + 0.36 * rnd(col, row, 3u);
  let r4 = rnd(col, row, 4u);
  let edge = min(min(q.x, w - q.x), min(q.y, l - q.y) * 1.2);
  let gap = min(w * 0.02, 0.0012);
  let joint = 1.0 - smoothstep(gap * 0.45, gap, edge);
  let bevel = 1.0 - smoothstep(gap, gap * 2.6, edge);
  let c = sat3(mix(k.color, m.b, 0.22 * r4 * r4) * (tone * (1.0 - 0.78 * joint) * (1.0 - 0.10 * bevel)));
  return Look(c, k.rough + 0.3 * joint + 0.05 * (rnd(col, row, 5u) - 0.5), k.height - 0.00025 * bevel - 0.001 * joint);
}

fn tiles(m: Pat, p: vec2f, rough: f32) -> Look {
  let c = clamp(vec2i(floor(p / m.size)), vec2i(0), vec2i(7));
  let q = p - vec2f(c) * m.size;
  let half = clamp(min(m.size.x, m.size.y) * 0.02, 0.0004, 0.0016);
  let e = min(q, m.size - q);
  let edge = min(e.x, e.y);
  let face = smoothstep(half * 0.8, half * 1.5, edge);
  let round = smoothstep(half, half * 3.5, edge);
  let cloud = fbm(lattice(p, m.period, vec2f(0.09)), 4u, 3u);
  let tone = 1.0 + 0.07 * (rnd(c.x, c.y, 9u) - 0.5) + 0.05 * cloud;
  let sand = lnoise(lattice(p, m.period, vec2f(0.0016)), 71u);
  let grout = sat3(m.b * (0.95 + 0.12 * sand));
  let tilt = (q.x / m.size.x - 0.5) * (rnd(c.x, c.y, 21u) - 0.5) + (q.y / m.size.y - 0.5) * (rnd(c.x, c.y, 22u) - 0.5);
  let height = -0.0010 * (1.0 - face) - 0.00025 * (1.0 - round) + 0.0006 * tilt * face + 0.00008 * sand * (1.0 - face);
  return Look(mix(grout, sat3(m.a * tone), face), max(0.85 - rough, 0.0) * (1.0 - face), height);
}

fn bricks(m: Pat, p: vec2f) -> Look {
  let j = clamp(i32(floor(p.y / m.size.y)), 0, 23);
  let sx = p.x / m.size.x + select(0.0, 0.5, (j & 1) == 1);
  let i = wrap_i(i32(floor(sx)), 8);
  let q = vec2f(fract(sx) * m.size.x, p.y - f32(j) * m.size.y);
  let rough = fbm(lattice(p, m.period, vec2f(0.012)), 3u, 13u);
  let sand = lnoise(lattice(p, m.period, vec2f(0.0025)), 17u);
  let half = min(min(m.size.x, m.size.y) * 0.09, 0.005);
  let e = min(q, m.size - q);
  let face = smoothstep(half * 0.8, half * 1.35, min(e.x, e.y) + 0.0011 * rough);
  let tone = 0.78 + 0.40 * rnd(i, j, 1u) + 0.13 * rough + 0.08 * sand - 0.30 * smoothstep(0.86, 1.0, rnd(i, j, 2u));
  let r3 = rnd(i, j, 3u) - 0.5;
  let brick = sat3(m.a * tone * vec3f(1.0, 1.0 + 0.16 * r3, 1.0 + 0.22 * r3));
  let mortar = sat3(m.b * (0.92 + 0.10 * rough + 0.12 * sand));
  return Look(mix(mortar, brick, face), 0.08 * (1.0 - face), -0.006 * (1.0 - face) + 0.0009 * rough + 0.0003 * sand);
}

fn vein(m: Pat, p: vec2f, d: vec2f, feature: f32, bend: f32, sharp: f32, seed: u32) -> f32 {
  let l = lattice(p, m.period, m.size * feature);
  let x = abs(noise(l.p + d * bend, l.n, seed));
  return 0.75 * (1.0 - smoothstep(0.0, sharp, x)) + 0.25 * (1.0 - smoothstep(0.0, sharp * 6.0, x));
}
fn marble(m: Pat, p: vec2f) -> Look {
  let l = lattice(p, m.period, m.size * 0.6);
  let d = vec2f(fbm(l, 4u, 31u), fbm(l, 4u, 32u));
  let fade = smoothstep(-0.45, 0.55, d.x + 0.5 * d.y);
  let big = vein(m, p, d, 0.75, 1.5, 0.035, 33u) * (0.25 + 0.75 * fade);
  let small = vein(m, p, d, 0.28, 1.1, 0.03, 34u) * 0.45 * (1.0 - 0.7 * fade);
  let k = clamp(big + small + 0.10 + 0.13 * d.y, 0.0, 1.0);
  return Look(mix(m.a, m.b, k * 0.85), 0.03 * k, 0.0);
}

fn concrete(m: Pat, p: vec2f) -> Look {
  let cloud = fbm(lattice(p, m.period, m.size * 0.7), 5u, 41u);
  let mott = fbm(lattice(p, m.period, vec2f(0.035)), 3u, 42u);
  let grit = lnoise(lattice(p, m.period, vec2f(0.003)), 43u);
  let c = feature_points(lattice(p, m.period, vec2f(0.045)), 44u);
  let radius = 0.02 + 0.07 * rnd(c.id.x, c.id.y, 45u);
  let pit = select(0.0, 1.0 - smoothstep(radius * 0.6, radius, c.d1), rnd(c.id.x, c.id.y, 46u) < 0.35);
  let k = clamp(0.40 + 0.34 * cloud + 0.16 * mott, 0.0, 1.0);
  return Look(sat3(mix(m.a, m.b, k) * ((1.0 + 0.05 * grit) * (1.0 - 0.45 * pit))), 0.10 * mott, 0.0005 * mott + 0.00010 * grit - 0.0015 * pit);
}

fn plaster(m: Pat, p: vec2f) -> Look {
  let cloud = fbm(lattice(p, m.period, m.size * 0.5), 3u, 61u);
  let trowel = fbm(lattice(p, m.period, vec2f(0.05, 0.03)), 3u, 62u);
  let grit = lnoise(lattice(p, m.period, vec2f(0.004)), 63u);
  let c = sat3(mix(m.a, m.b, max(0.05 + 0.10 * cloud, 0.0)) * (1.0 + 0.012 * trowel + 0.012 * grit));
  return Look(c, 0.0, 0.00045 * trowel + 0.00010 * grit);
}

fn fabric(m: Pat, p: vec2f) -> Look {
  let t = p / m.size * 2.0;
  let c = vec2i(floor(t));
  let f = fract(t) - 0.5;
  let over = ((c.x + c.y) & 1) == 0;
  let across = select(f.y, f.x, over);
  let along = select(f.x, f.y, over);
  let id = select(rnd(0, c.y, 82u), rnd(c.x, 0, 81u), over);
  let bulge = sqrt(max(1.0 - 4.0 * across * across, 0.0)) * (1.0 - 1.6 * along * along);
  let worn = lnoise(lattice(p, m.period, m.size * 8.0), 83u);
  let twist = sin(TAU * (along * 2.0 + across * 1.5));
  let shade = (0.62 + 0.40 * bulge + 0.05 * twist) * (0.93 + 0.14 * id) * (1.0 + 0.06 * worn);
  let c3 = sat3(mix(m.a, m.b, select(0.35, 0.0, over) + 0.2 * (id - 0.5)) * shade);
  return Look(c3, 0.0, min(m.size.x, m.size.y) * 0.10 * bulge);
}

fn grass(m: Pat, p: vec2f) -> Look {
  let patch_ = fbm(lattice(p, m.period, m.size * 0.8), 4u, 91u);
  let l = lattice(p, m.period, vec2f(0.013));
  let f = floor(l.p);
  var top = 0.0;
  var tone = 0.0;
  var ridge = 0.0;
  for (var k = 0; k < 18; k++) {
    let o = vec2i(k % 3 - 1, (k / 3) % 3 - 1);
    let s = 200u + u32(k / 9) * 7u;
    let g = vec2i(wrap_i(i32(f.x) + o.x, l.n.x), wrap_i(i32(f.y) + o.y, l.n.y));
    let q = l.p - f - vec2f(o) - vec2f(rnd(g.x, g.y, s), rnd(g.x, g.y, s + 1u));
    let a = TAU * rnd(g.x, g.y, s + 2u);
    let sn = sin(a);
    let cs = cos(a);
    let along = q.x * cs + q.y * sn;
    let across = abs(q.y * cs - q.x * sn);
    let width = 0.15 * (1.0 - along * along * 1.25);
    let height = 0.35 + 0.65 * rnd(g.x, g.y, s + 3u) + 0.25 * along;
    if (across < width && height > top) {
      top = height;
      tone = rnd(g.x, g.y, s + 4u);
      ridge = 1.0 - across / width;
    }
  }
  let tuft = fbm(lattice(p, m.period, vec2f(0.11)), 2u, 94u);
  let k = clamp(0.55 * tone - 0.20 * tuft + 0.45 * patch_ + 0.15, 0.0, 1.0);
  let c = sat3(mix(m.a, m.b, k) * (0.42 + 0.52 * top + 0.12 * ridge + 0.10 * tuft));
  return Look(c, 0.0, 0.003 * top + 0.0008 * ridge + 0.010 * tuft);
}

fn gravel(m: Pat, p: vec2f) -> Look {
  let n = feature_points(lattice(p, m.period, vec2f(0.024)), 95u);
  let stone = smoothstep(0.02, 0.22, n.d2 - n.d1);
  let speck = lnoise(lattice(p, m.period, vec2f(0.005)), 96u);
  let r98 = rnd(n.id.x, n.id.y, 98u) - 0.5;
  let tone = (0.72 + 0.5 * rnd(n.id.x, n.id.y, 99u) + 0.10 * speck) * (0.22 + 0.78 * stone);
  let c = sat3(mix(m.a, m.b, rnd(n.id.x, n.id.y, 97u)) * vec3f(1.0 + 0.10 * r98, 1.0, 1.0 - 0.14 * r98) * tone);
  let h = 0.007 * stone * (1.0 - 0.8 * n.d1 * n.d1) + 0.004 * rnd(n.id.x, n.id.y, 100u) * stone + 0.0003 * speck;
  return Look(c, 0.0, h);
}

fn water_waves(m: Pat, p: vec2f) -> Look {
  let l = lattice(p, m.period, m.size * vec2f(0.55, 0.40));
  let d = vec2f(lnoise(l, 111u), lnoise(l, 112u));
  let b = lattice(p, m.period, m.size * vec2f(0.16, 0.12));
  let crest = 1.0 - abs(noise(b.p + d, b.n, 113u));
  let c = lattice(p, m.period, m.size * vec2f(0.05, 0.045));
  let fine = noise(c.p + d.yx, c.n, 114u);
  return Look(m.a, 0.0, min(m.size.x, m.size.y) * (0.010 * d.x + 0.0035 * crest * crest + 0.0006 * fine));
}

fn brushed(m: Pat, p: vec2f) -> Look {
  let line = 0.65 * lnoise(lattice(p, m.period, vec2f(0.12, 0.0007)), 121u) + 0.35 * lnoise(lattice(p, m.period, vec2f(0.35, 0.003)), 122u);
  return Look(mix(m.a, m.b, clamp(0.5 + 0.8 * line, 0.0, 1.0) * 0.35), 0.10 * line, 0.000006 * line);
}

/// `kind` is the place of the pattern in `Pattern3d`; `rough` and `bump` are the material's own.
fn pattern(kind: u32, m: Pat, uv: vec2f, rough: f32, bump: f32) -> Look {
  let p = vec2f(wrap_f(uv.x, m.period.x), wrap_f(uv.y, m.period.y));
  var s = Look(m.a, 0.0, 0.0);
  switch kind {
    case 1u: { s = planks(m, p); }
    case 2u: { s = wood(p, m.period, m.a, m.b, 0u); }
    case 3u: { s = tiles(m, p, rough); }
    case 4u: { s = bricks(m, p); }
    case 5u: { s = marble(m, p); }
    case 6u: { s = concrete(m, p); }
    case 7u: { s = plaster(m, p); }
    case 8u: { s = fabric(m, p); }
    case 9u: { s = grass(m, p); }
    case 10u: { s = gravel(m, p); }
    case 11u: { s = water_waves(m, p); }
    case 12u: { s = brushed(m, p); }
    default: {}
  }
  return Look(s.color, clamp(rough + s.rough, 0.0, 1.0), s.height * bump);
}
