// Pictures from kept light, with a grade: `bidcad_raytrace::finish`, which says what each step is
// for, on the card. The first lines (constants, tables) come from there as well.

struct Job {
  /// Width and height of the picture; first row of the picture of this step; first row that `kept` holds.
  size: vec4u,
  /// The small picture that is read, and the one that is written: place, width, height.
  source: vec4u, // w: reach in cells
  goal: vec4u, // w: 1 down the columns
  /// Place of the light around, of the small picture, of the glow.
  maps: vec4u,
}

@group(0) @binding(0) var<uniform> J: Job;
/// Half floats: red and green, blue and how much of the pixel shows something.
@group(0) @binding(1) var<storage, read> kept: array<vec2u>;
/// Rows of numbers (two pairs of words each), then the cube of colours.
@group(0) @binding(2) var<storage, read> recipe: array<vec2u>;
@group(0) @binding(3) var<storage, read_write> small: array<vec4f>;
@group(0) @binding(4) var picture: texture_storage_2d<rgba8unorm, write>;

fn lum(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }

fn light(p: vec2i) -> vec3f {
  let q = vec2u(clamp(p, vec2i(0), vec2i(J.size.xy) - 1));
  let w = kept[(q.y - J.size.w) * J.size.x + q.x];
  let c = vec3f(unpack2x16float(w.x), unpack2x16float(w.y).x);
  return clamp(c, vec3f(0.0), vec3f(MOST));
}

fn stops(c: vec3f) -> f32 { return clamp(log2(max(lum(c), 1e-6)), DARKEST, BRIGHTEST); }

/// A cell of a small picture; beyond an edge the one at it.
fn cell(s: vec4u, p: vec2i) -> vec4f {
  let q = vec2u(clamp(p, vec2i(0), vec2i(s.yz) - 1));
  return small[s.x + q.y * s.y + q.x];
}

/// The mean light of a cell of the picture, and the mean of its brightness in stops.
@compute @workgroup_size(8, 8)
fn shrink(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2u(id.x, id.y + J.size.z);
  if (any(p >= J.goal.yz)) { return; }
  var s = vec4f(0.0);
  var n = 0.0;
  for (var j = 0u; j < CELL; j++) {
    for (var i = 0u; i < CELL; i++) {
      let q = p * CELL + vec2u(i, j);
      if (any(q >= J.size.xy)) { continue; }
      let c = light(vec2i(q));
      s += vec4f(c, stops(c));
      n += 1.0;
    }
  }
  small[J.goal.x + p.y * J.goal.y + p.x] = s / n;
}

/// Mean brightness and mean square of it, half the size.
@compute @workgroup_size(8, 8)
fn spreads(@builtin(global_invocation_id) id: vec3u) {
  if (any(id.xy >= J.goal.yz)) { return; }
  var s = vec2f(0.0);
  for (var k = 0; k < 4; k++) {
    let l = cell(J.source, vec2i(id.xy) * 2 + vec2i(k & 1, k >> 1u)).w;
    s += 0.25 * vec2f(l, l * l);
  }
  small[J.goal.x + id.y * J.goal.y + id.x] = vec4f(s, 0.0, 0.0);
}

/// The mean of the cells around, along rows or down columns.
@compute @workgroup_size(8, 8)
fn blur(@builtin(global_invocation_id) id: vec3u) {
  if (any(id.xy >= J.goal.yz)) { return; }
  let r = i32(J.source.w);
  let way = select(vec2i(1, 0), vec2i(0, 1), J.goal.w == 1u);
  var s = vec4f(0.0);
  for (var i = -r; i <= r; i++) { s += cell(J.source, vec2i(id.xy) + way * i); }
  small[J.goal.x + id.y * J.goal.y + id.x] = s / f32(2 * r + 1);
}

/// The straight line through a neighbourhood: factor and addition.
@compute @workgroup_size(8, 8)
fn line(@builtin(global_invocation_id) id: vec3u) {
  if (any(id.xy >= J.goal.yz)) { return; }
  let at = J.goal.x + id.y * J.goal.y + id.x;
  let m = small[at].xy;
  let v = max(m.y - m.x * m.x, 0.0);
  let a = v / (v + EDGE);
  small[at] = vec4f(a, m.x * (1.0 - a), 0.0, 0.0);
}

/// The light above white.
@compute @workgroup_size(8, 8)
fn bright(@builtin(global_invocation_id) id: vec3u) {
  if (any(id.xy >= J.goal.yz)) { return; }
  let c = cell(J.source, vec2i(id.xy)).xyz;
  let top = max(c.x, max(c.y, c.z));
  small[J.goal.x + id.y * J.goal.y + id.x] = vec4f(c * select(0.0, (min(top, FLOODS) - GLOWS) / top, top > GLOWS), 0.0);
}

/// Half the size.
@compute @workgroup_size(8, 8)
fn half(@builtin(global_invocation_id) id: vec3u) {
  if (any(id.xy >= J.goal.yz)) { return; }
  var w = array<f32, 4>(0.125, 0.375, 0.375, 0.125);
  var s = vec4f(0.0);
  for (var k = 0; k < 16; k++) {
    let o = vec2i(k & 3, k >> 2u);
    s += w[o.x] * w[o.y] * cell(J.source, vec2i(id.xy) * 2 + o - 1);
  }
  small[J.goal.x + id.y * J.goal.y + id.x] = s;
}

/// Its share of a ring, and all the larger ones (the source; none when it has no width).
@compute @workgroup_size(8, 8)
fn gather(@builtin(global_invocation_id) id: vec3u) {
  if (any(id.xy >= J.goal.yz)) { return; }
  let at = J.goal.x + id.y * J.goal.y + id.x;
  var share = SHARES;
  var s = small[at] * share[J.goal.w];
  if (J.source.y > 0u) {
    var w = array<f32, 6>(0.28125, 0.6875, 0.03125, 0.03125, 0.6875, 0.28125);
    let odd = vec2i(id.xy & vec2u(1u)) * 3;
    for (var k = 0; k < 9; k++) {
      let o = vec2i(k % 3, k / 3);
      s += w[odd.x + o.x] * w[odd.y + o.y] * cell(J.source, vec2i(id.xy / 2u) + o - 1);
    }
  }
  small[at] = s;
}

/// Between the cells of a small picture.
fn between(place: u32, size: vec2u, p: vec2u, wide: f32) -> vec4f {
  let s = vec4u(place, size, 0u);
  let x = (vec2f(p) + 0.5) / wide - 0.5;
  let i = vec2i(floor(x));
  let t = x - floor(x);
  return mix(mix(cell(s, i), cell(s, i + vec2i(1, 0)), t.x), mix(cell(s, i + vec2i(0, 1)), cell(s, i + vec2i(1, 1)), t.x), t.y);
}

fn row(i: u32) -> vec4f { return vec4f(bitcast<vec2f>(recipe[2u * i]), bitcast<vec2f>(recipe[2u * i + 1u])); }

fn bend(x: f32) -> f32 { return x * x / (x + 0.8); }
fn local(base: f32, highlights: f32, shadows: f32) -> f32 {
  let b = bend(max(base + 0.6, 0.0));
  let up = select(0.95 * b, 0.5 * min(b, 2.0), highlights > 0.0);
  return highlights * up + shadows * 0.6 * min(bend(max(-1.6 - base, 0.0)), 3.6);
}

fn color(i: u32) -> vec3f {
  let w = recipe[2u * HEAD + i];
  return vec3f(unpack2x16unorm(w.x), unpack2x16unorm(w.y).x);
}

fn look_up(c: vec3f) -> vec3f {
  let top = f32(SIDE - 1u);
  let p = min(log2(1.0 + LIFT * c) * (top / STOPS), vec3f(top - 1e-3));
  let i = vec3u(p);
  let f = p - floor(p);
  let first = i.x + (i.y + i.z * SIDE) * SIDE;
  // One step at a time, first along the channel that is furthest between two places.
  let rank = vec3u(select(0u, 1u, f.y > f.x) + select(0u, 1u, f.z > f.x),
                   select(0u, 1u, f.x >= f.y) + select(0u, 1u, f.z > f.y),
                   select(0u, 1u, f.x >= f.z) + select(0u, 1u, f.y >= f.z));
  let step = vec3u(1u, SIDE, SIDE * SIDE);
  let a = dot(step, select(vec3u(0u), vec3u(1u), rank == vec3u(0u)));
  let b = a + dot(step, select(vec3u(0u), vec3u(1u), rank == vec3u(1u)));
  let hi = max(f.x, max(f.y, f.z));
  let lo = min(f.x, min(f.y, f.z));
  let mid = f.x + f.y + f.z - hi - lo;
  return color(first) * (1.0 - hi) + color(first + a) * (hi - mid) + color(first + b) * (mid - lo) + color(first + step.x + step.y + step.z) * lo;
}

fn grit(p: vec2u, seed: u32) -> f32 {
  var h = (p.x * 0x9e3779b1u) ^ (p.y * 0x85ebca77u) ^ (seed * 0xc2b2ae3du);
  h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
  h = (h ^ (h >> 12u)) * 0x297a2d39u;
  h ^= h >> 15u;
  return f32((h & 0xffffu) + (h >> 16u)) / 65535.0 - 1.0;
}

@compute @workgroup_size(8, 8)
fn finish(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2u(id.x, id.y + J.size.z);
  if (any(p >= J.size.xy)) { return; }
  let q = vec2i(p);
  let m0 = row(0u);
  let m1 = row(1u);
  let m2 = row(2u);
  let r3 = row(3u); // sharpness, softness, glow, corners
  let r4 = row(4u); // grain, its seed
  var c = light(q);
  let size = vec2f(J.size.xy);
  let away = (2.0 * vec2f(p) + 1.0 - size) / length(size);
  let far = dot(away, away);
  let quarter = (J.size.xy + CELL - 1u) / CELL;
  var gain = 0.0;
  if (m1.w != 0.0 || m2.w != 0.0 || r3.x > 0.0) {
    let own = stops(c);
    let a = between(J.maps.x, (quarter + 1u) / 2u, p, 2.0 * f32(CELL));
    let base = a.x * own + a.y;
    if (m1.w != 0.0 || m2.w != 0.0) { gain += local(base + m0.w, m1.w, m2.w); }
    if (r3.x > 0.0) {
      var near = 0.25 * own;
      near += 0.125 * (stops(light(q + vec2i(-1, 0))) + stops(light(q + vec2i(1, 0))) + stops(light(q + vec2i(0, -1))) + stops(light(q + vec2i(0, 1))));
      near += 0.0625 * (stops(light(q + vec2i(-1, -1))) + stops(light(q + vec2i(1, -1))) + stops(light(q + vec2i(-1, 1))) + stops(light(q + vec2i(1, 1))));
      gain += clamp(r3.x * (1.6 * (own - near) + 0.12 * (own - base)), -0.6, 0.45);
    }
  }
  if (r3.y > 0.0) { c = mix(c, between(J.maps.y, quarter, p, f32(CELL)).xyz, r3.y * (0.22 + 0.6 * far)); }
  if (r3.z > 0.0) { c += between(J.maps.z, quarter, p, f32(CELL)).xyz * (r3.z * 0.5); }
  if (r3.w != 0.0) { gain -= 1.5 * r3.w * smoothstep(0.1, 1.15, far); }
  c = max(vec3f(dot(m0.xyz, c), dot(m1.xyz, c), dot(m2.xyz, c)) * exp2(gain), vec3f(0.0));
  c = look_up(c);
  if (r4.x > 0.0) {
    let l = lum(c);
    let s = u32(r4.y);
    let n = 0.55 * grit(p, s) + 0.25 * (grit(p + vec2u(1u, 0u), s) + grit(p + vec2u(0u, 1u), s)) + 0.12 * grit(p + vec2u(1u, 1u), s);
    c = clamp(c + r4.x * 0.11 * n * (0.35 + 2.6 * l * (1.0 - l)), vec3f(0.0), vec3f(1.0));
  }
  textureStore(picture, p, vec4f(c, 1.0));
}
