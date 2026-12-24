// Shared by every kernel of the path tracer: the settings, the tables of the scene, random numbers.
// Light is followed as `bidcad-raytrace` does on the processor, so both make the same picture.

const PI = 3.14159265;
const TAU = 6.2831853;
const FAR = 1e30;

// Flags of a triangle's material word (as in `bidcad_raytrace::accel`).
const SEE_THROUGH = 0x1000000u;
const EMISSIVE = 0x2000000u;
const PANE = 0x4000000u;
const SHEET = 0x8000000u;
const MATERIAL = 0xffffffu;

struct Settings {
  /// The camera: where it stands, half the picture to the right and up, and where it looks.
  eye: vec4f, // w: 1 for a parallel projection
  right: vec4f, // w: angle of one pixel
  up: vec4f, // w: 1 / level, the unit of the film
  ahead: vec4f, // w: 1 inside a building
  /// Width, height, seed, times light may scatter.
  image: vec4u,
  /// The part of the picture that is being traced: x, y, width, height.
  region: vec4u,
  /// First sample, end sample, most paths at once; 1 when light is remembered in space.
  run: vec4u,
  /// Most that one path may bring: straight and after a bounce; usual brightness; how
  /// certain the tones of a square must be to take no more samples (0: never enough).
  limits: vec4f,
  sky_ground: vec4f, // w: 1 when the light is the same everywhere
  sky_side: vec4f, // x, y: towards the sun; z: usual radiance; w: light comes from below too
  /// Height, material, openings; w: the moment shown, seconds.
  ground: vec4f,
  /// x, y: what the patterns of the ground are shifted by; z: windows in outer walls.
  shift: vec4f,
  cells_low: vec4f, // w: side
  cells_n: vec4u, // w: place
  /// Places in the table: materials, lamps, windows, sky.
  at_a: vec4u,
  /// Energy of reflections, windows in outer walls, corners of the ground's openings, suns.
  at_b: vec4u,
  /// Lamps, windows, suns, lamps without a surface.
  count: vec4u,
  /// What layers fixed to the world count from; w: height of the ground.
  place: vec4f,
  /// Radius of the opening of the lens, metres (0: all is sharp), and how far away the picture is sharp.
  lens: vec4f, // z, w: where in its pixel every ray goes through, 0 when they are spread over it
  /// How far the camera moves from the middle of the time the shutter is open to its end: as its first rows.
  way: array<vec4f, 4>, // w of the first: 1 when it moves
}

@group(0) @binding(0) var<uniform> S: Settings;
/// Everything small about the scene, in rows of four numbers.
@group(0) @binding(1) var<storage, read> T: array<vec4f>;

fn lum(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn top3(c: vec3f) -> f32 { return max(c.x, max(c.y, c.z)); }
fn low3(c: vec3f) -> f32 { return min(c.x, min(c.y, c.z)); }
fn len2(v: vec3f) -> f32 { return dot(v, v); }
fn unit_or(v: vec3f, other: vec3f) -> vec3f {
  let l = length(v);
  return select(other, v / l, l > 1e-20 && l < 1e30);
}
/// The share of the first of two ways to find the same light.
fn weigh(a: f32, b: f32) -> f32 {
  let m = max(a, b);
  if (!(m > 0.0)) { return 0.0; }
  let x = a / m;
  let y = b / m;
  return x * x / (x * x + y * y);
}

struct Frame { t: vec3f, b: vec3f, n: vec3f }
fn frame(n: vec3f) -> Frame {
  let s = select(-1.0, 1.0, n.z >= 0.0);
  let a = -1.0 / (s + n.z);
  let b = n.x * n.y * a;
  return Frame(vec3f(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3f(b, s + n.y * n.y * a, -n.y), n);
}
fn to_local(f: Frame, w: vec3f) -> vec3f { return vec3f(dot(w, f.t), dot(w, f.b), dot(w, f.n)); }
fn to_world(f: Frame, l: vec3f) -> vec3f { return f.t * l.x + f.b * l.y + f.n * l.z; }

/// A start just off the surface, on the side `d` leaves to.
fn leave(p: vec3f, ng: vec3f, d: vec3f) -> vec3f {
  let e = 3e-5 + 1.5e-6 * top3(abs(p));
  return p + ng * select(-e, e, dot(ng, d) >= 0.0);
}

// Directions in 32 bits, colours of any brightness in 32 bits.
fn pack_dir(n: vec3f) -> u32 {
  let s = abs(n.x) + abs(n.y) + abs(n.z);
  if (!(s > 1e-9)) { return 0x80008000u; }
  var p = n.xy / s;
  if (n.z < 0.0) { p = (1.0 - abs(p.yx)) * select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0)); }
  return pack2x16snorm(p);
}
/// Zero comes back as zero.
fn unpack_dir(x: u32) -> vec3f {
  if (x == 0x80008000u) { return vec3f(0.0); }
  let p = unpack2x16snorm(x);
  var n = vec3f(p, 1.0 - abs(p.x) - abs(p.y));
  let t = max(-n.z, 0.0);
  n.x += select(t, -t, n.x >= 0.0);
  n.y += select(t, -t, n.y >= 0.0);
  return normalize(n);
}
fn pack_color(c: vec3f) -> u32 {
  let v = clamp(c, vec3f(0.0), vec3f(65408.0));
  let m = top3(v);
  if (!(m > 1e-5)) { return 0u; }
  let e = max(-16.0, floor(log2(m))) + 1.0;
  var k = exp2(9.0 - e);
  var x = e;
  if (floor(m * k + 0.5) >= 512.0) { k *= 0.5; x += 1.0; }
  let q = vec3u(v * k + 0.5);
  return q.x | (q.y << 9u) | (q.z << 18u) | (u32(x + 15.0) << 27u);
}
fn unpack_color(x: u32) -> vec3f {
  let k = exp2(f32(x >> 27u) - 24.0);
  return vec3f(f32(x & 511u), f32((x >> 9u) & 511u), f32((x >> 18u) & 511u)) * k;
}

// Random numbers: a two-dimensional low-discrepancy sequence, shuffled and scrambled by hashing.
fn mix32(v: u32) -> u32 {
  var x = v;
  x ^= x >> 16u;
  x *= 0x7feb352du;
  x ^= x >> 15u;
  x *= 0x846ca68bu;
  return x ^ (x >> 16u);
}
fn combine(a: u32, b: u32) -> u32 { return mix32(a ^ (b * 0x9e3779b9u + 0x7f4a7c15u + (a << 6u))); }
fn scramble_reversed(v: u32, seed: u32) -> u32 {
  var x = v;
  x ^= x * 0x3d20adeau;
  x += seed;
  x *= (seed >> 16u) | 1u;
  x ^= x * 0x05526c56u;
  return x ^ (x * 0x53a22864u);
}
fn second_reversed(v: u32) -> u32 {
  var i = v;
  i ^= i >> 16u;
  i ^= (i >> 8u) & 0x00ff00ffu;
  i ^= (i >> 4u) & 0x0f0f0f0fu;
  i ^= (i >> 2u) & 0x33333333u;
  return i ^ ((i >> 1u) & 0x55555555u);
}
fn unit_f(x: u32) -> f32 { return f32(x >> 8u) * (1.0 / 16777216.0); }

var<private> rng_seed: u32;
var<private> rng_index: u32;
var<private> rng_dim: u32;

fn rng_start(x: u32, y: u32, index: u32, seed: u32, dim: u32) {
  rng_seed = combine(combine(mix32(seed ^ 0x5bf03635u), x), y);
  rng_index = index;
  rng_dim = dim;
}
fn pair() -> vec2f {
  let h = combine(rng_seed, rng_dim);
  rng_dim += 1u;
  let i = reverseBits(scramble_reversed(reverseBits(rng_index), h));
  let x = reverseBits(scramble_reversed(i, mix32(h ^ 0xa511e9b3u)));
  let y = reverseBits(scramble_reversed(second_reversed(i), mix32(h ^ 0x63d83595u)));
  return vec2f(unit_f(x), unit_f(y));
}
fn one() -> f32 { return pair().x; }

// What is kept of every path, in rows of four words.
const ROWS = 10u;
// 0: origin, flags          1: direction, density       2: what it carries, metres gone
// 3: light found, dimension 4: last scattering, normal  5: worth of lamps, of windows, chances, water
// 6: light of three looks, colour for the denoiser      7: normal and distance for it, pixel
// 8: what was hit: distance, triangle, u, v
// 9: for a path that teaches a cell: light found before, what it carried there, the cell

const BOUNCES = 0x3fu;
const PASS_ONE = 0x40u;
const PASSES = 0x1fc0u;
const MATTE = 0x2000u;
const BENT = 0x4000u;
const CAMERA = 0x8000u;
const GUIDED = 0x10000u;
/// The path scattered before, so chance finds are weighted.
const FROM = 0x20000u;
/// Lamps without a surface are only looked at directly from there.
const WIDE = 0x40000u;
/// What it finds from now on is for a cell of the cache, too.
const TEACHES = 0x80000u;

struct Counters {
  /// Paths to trace next, paths that ended, looks at lights, paths still alive after the last round.
  next: atomic<u32>,
  ended: atomic<u32>,
  looks: atomic<u32>,
  alive: atomic<u32>,
  /// Which half of the queue lists the paths to trace.
  flip: atomic<u32>,
  /// Pixels given out.
  pixels: atomic<u32>,
  /// For whoever drives the card: rays and looks so far.
  rays: atomic<u32>,
  seen: atomic<u32>,
  /// Places in use.
  places: atomic<u32>,
}

/// A look at a light: from, how far; direction, rule; what it brings, path and place.
const LOOK_ROWS = 3u;
const SKIP_EMISSIVE = 1u;
const SOLID_BLOCKS = 2u;

const MATERIAL_ROWS = 10u;
fn material_row(m: u32, row: u32) -> vec4f { return T[S.at_a.x + (m & MATERIAL) * MATERIAL_ROWS + row]; }

fn fresnel(cos_: f32, eta: f32) -> f32 {
  let c = min(abs(cos_), 1.0);
  let g2 = eta * eta - 1.0 + c * c;
  if (g2 <= 0.0) { return 1.0; }
  let g = sqrt(g2);
  let a = (g - c) / (g + c);
  let b = (c * (g + c) - 1.0) / (c * (g - c) + 1.0);
  return min(0.5 * a * a * (1.0 + b * b), 1.0);
}

/// Distance at which a ray from above meets the ground, or FAR.
fn ground_hit(o: vec3f, d: vec3f) -> f32 {
  if (S.ground.y < 0.0 || d.z >= -1e-6 || o.z <= S.ground.x) { return FAR; }
  let t = (S.ground.x - o.z) / d.z;
  let p = o.xy + d.xy * t;
  let n = u32(S.ground.z);
  for (var i = 0u; i < n; i++) {
    let b = T[S.at_b.z + i * 2u];
    if (p.x < b.x || p.y < b.y || p.x > b.z || p.y > b.w) { continue; }
    let range = vec4u(T[S.at_b.z + i * 2u + 1u]);
    var inside = false;
    // Each row holds one side: from, to.
    for (var k = range.x; k < range.y; k++) {
      let e = T[k];
      if ((e.y > p.y) != (e.w > p.y) && p.x < (e.z - e.x) * (p.y - e.y) / (e.w - e.y) + e.x) { inside = !inside; }
    }
    if (inside) { return FAR; }
  }
  return t;
}

/// Radius in pixels of the disc that a point so far away becomes in the lens.
fn disc(depth: f32) -> f32 {
  return S.lens.x * abs(1.0 / S.lens.y - 1.0 / max(depth, 1e-3)) / S.right.w;
}

const SKY_ROWS = 48u;
const SKY_COLS = 32u;
fn sky(d: vec3f) -> vec3f {
  if (S.sky_ground.w > 0.5) { return S.sky_ground.xyz; }
  let y = sqrt(max(d.z, 0.0)) * f32(SKY_ROWS - 1u);
  let l = length(d.xy);
  let c = select(1.0, dot(d.xy, S.sky_side.xy) / l, l > 1e-20);
  let x = acos(clamp(c, -1.0, 1.0)) * ((1.0 / PI) * f32(SKY_COLS - 1u));
  let i = min(u32(y), SKY_ROWS - 2u);
  let j = min(u32(x), SKY_COLS - 2u);
  let f = clamp(vec2f(x, y) - vec2f(f32(j), f32(i)), vec2f(0.0), vec2f(1.0));
  let at = S.at_a.w + i * SKY_COLS + j;
  let a = mix(mix(T[at].xyz, T[at + 1u].xyz, f.x), mix(T[at + SKY_COLS].xyz, T[at + SKY_COLS + 1u].xyz, f.x), f.y);
  if (d.z >= 0.0) { return a; }
  let k = min(-d.z * 14.0, 1.0);
  return mix(a, S.sky_ground.xyz, k * k * (3.0 - 2.0 * k));
}
