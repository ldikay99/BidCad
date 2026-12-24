// Noise removal, as `bidcad_raytrace::denoise`: a smoothing filter that widens in steps and does not
// cross the edges seen in the first surfaces' colour, direction and distance, nor differences in light
// larger than the remaining noise explains. Colour patterns are divided out first and put back untouched.
//
// S.image: size; S.run.x: how far apart the filter looks; S.region.y: first row of this band.

@group(0) @binding(2) var<storage, read> film: array<vec4f>;
@group(0) @binding(3) var<storage, read> guides: array<vec4u>;
/// Light without the surface's own colour, and its uncertainty: before and after a pass.
@group(0) @binding(4) var<storage, read_write> before: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> after: array<vec4f>;
/// Brightness and noise around each pixel, and the slope of its surface; for `mend` a pixel's own light.
@group(0) @binding(6) var<storage, read_write> around: array<vec4f>;
/// How much company a pixel has.
@group(0) @binding(7) var<storage, read_write> company: array<f32>;

/// How many times the noise a difference in light may be and still be smoothed.
const LIGHT = 3.5;
/// Pixels with less company than the first number in the first pass are made from what is around them, those
/// with more than the second are not.
const LONELY = vec2f(0.40, 0.62);
/// How far around, in pixels.
const AROUND = 3;
/// A row of pixels is a line when it is further off than what is around it by more than the root of this many
/// times its noise, and surely one at twice that.
const SURE = 9.0;
/// Noise kept from pass to pass beyond what independent pixels would keep.
const SHARED = 2.0;

fn inside(p: vec2i) -> bool { return all(p >= vec2i(0)) && all(p < vec2i(S.image.xy)); }
fn index(p: vec2i) -> u32 { return u32(p.y) * S.image.x + u32(p.x); }
fn here(id: vec3u) -> vec2i { return vec2i(vec2u(id.x, id.y + S.region.y)); }
fn body(albedo: vec3f) -> vec3f { return max(albedo, vec3f(0.02)); }
fn depth_at(p: vec2i) -> f32 {
  if (!inside(p)) { return FAR; }
  return abs(bitcast<f32>(guides[index(p)].x));
}

/// Uncertainty of the average brightness of a pixel.
fn variance(c: vec4f, count: f32) -> f32 {
  let l = lum(c.xyz);
  // Too few samples to know: assume the light itself is the noise.
  if (count < 2.0) { return l * l; }
  return max(c.w - l * l, 0.0) / (count - 1.0);
}

/// Colour and uncertainty of a pixel; single pixels far brighter than all around are pulled down.
fn calm_pixel(p: vec2i, g: Guide) -> vec4f {
  let c = film[index(p)];
  let v = variance(c, g.count);
  var top = vec3f(0.0);
  for (var dy = -1; dy <= 1; dy++) {
    for (var dx = -1; dx <= 1; dx++) {
      let q = p + vec2i(dx, dy);
      if ((dx == 0 && dy == 0) || !inside(q)) { continue; }
      let l = lum(film[index(q)].xyz);
      if (l > top.x) { top = vec3f(l, top.xy); } else if (l > top.y) { top = vec3f(top.x, l, top.y); } else { top.z = max(top.z, l); }
    }
  }
  // An edge or a small lamp has company; a firefly has none, and is uncertain.
  let l = lum(c.xyz);
  let most = top.z * 1.6 + 1e-3;
  if (l > most && sqrt(v) > 0.12 * l && top3(g.albedo) <= LAMP) {
    let k = most / l;
    return vec4f(c.xyz * k, v * k * k);
  }
  return vec4f(c.xyz, v);
}

@compute @workgroup_size(8, 8)
fn split(@builtin(global_invocation_id) id: vec3u) {
  let p = here(id);
  if (!inside(p)) { return; }
  let g = unpack_guide(guides[index(p)]);
  let c = calm_pixel(p, g);
  let b = body(g.albedo);
  let l = lum(b);
  before[index(p)] = vec4f(c.xyz / b, c.w / (l * l));
  // The smaller of the two sides: a silhouette on one side is not a slope.
  let sx = min(abs(depth_at(p + vec2i(1, 0)) - g.depth), abs(depth_at(p - vec2i(1, 0)) - g.depth));
  let sy = min(abs(depth_at(p + vec2i(0, 1)) - g.depth), abs(depth_at(p - vec2i(0, 1)) - g.depth));
  around[index(p)] = vec4f(0.0, 0.0, min(max(sx, sy), g.depth), 0.0);
}

/// How far two pixels are both out of focus, 0 to 1: what they show then is a mix of many places, each of
/// them another, and where one begins and the other ends is not to be seen.
fn both_soft(p: f32, q: f32) -> f32 {
  if (S.lens.x <= 0.0) { return 0.0; }
  return saturate(min(disc(p), disc(q)) * 0.25);
}

/// How much two pixels look like one surface, `far` pixels apart; `slope` is that of the first.
fn alike(p: Guide, q: Guide, slope: f32, far: f32) -> f32 {
  let soft = both_soft(p.depth, q.depth);
  let a = len2(p.normal);
  let b = len2(q.normal);
  // Sky has no normal: it only mixes with sky.
  var same = 1.0;
  if (a >= 0.01 || b >= 0.01) {
    let n = min(max(dot(p.normal, q.normal), 0.0) / max(sqrt(a * b), 1e-3), 1.0);
    let n2 = n * n;
    let n4 = n2 * n2;
    let n16 = n4 * n4 * n4 * n4;
    same = mix(n16 * n16 * n16, n2, soft);
  }
  if (same < 1e-3) { return 0.0; }
  let dz = abs(p.depth - q.depth) / (slope * max(far, 1.0) * 1.5 + (0.004 + 0.25 * soft) * p.depth + 1e-4);
  return same * exp(-dz - top3(abs(p.albedo - q.albedo)) * (2.5 - 1.5 * soft));
}

/// Before every pass. Brightness and noise of single pixels are noisy themselves: differences are
/// judged by averages over the nearest pixels of the same surface.
@compute @workgroup_size(8, 8)
fn calm(@builtin(global_invocation_id) id: vec3u) {
  let p = here(id);
  if (!inside(p)) { return; }
  let i = index(p);
  let g = unpack_guide(guides[i]);
  let slope = around[i].z;
  var near = array<f32, 3>(1.0, 0.6, 0.15);
  var sum = vec3f(0.0);
  for (var dy = -2; dy <= 2; dy++) {
    for (var dx = -2; dx <= 2; dx++) {
      let q = p + vec2i(dx, dy);
      if (!inside(q)) { continue; }
      let j = index(q);
      let w = near[abs(dx)] * near[abs(dy)] * alike(g, unpack_guide(guides[j]), slope, 0.0);
      let c = before[j];
      sum += w * vec3f(lum(c.xyz), c.w, 1.0);
    }
  }
  let own = before[i];
  let out = select(vec2f(lum(own.xyz), own.w), sum.xy / sum.z, sum.z > 1e-3);
  around[i] = vec4f(out, slope, 0.0);
}

@compute @workgroup_size(8, 8)
fn widen(@builtin(global_invocation_id) id: vec3u) {
  let p = here(id);
  if (!inside(p)) { return; }
  let i = index(p);
  let step = i32(S.run.x);
  let g = unpack_guide(guides[i]);
  let own = around[i];
  let tolerance = LIGHT * sqrt(max(own.y, 0.0)) + 1e-4 + 0.003 * own.x;
  var kernel = array<f32, 3>(0.375, 0.25, 0.0625);
  let w0 = kernel[0] * kernel[0];
  let c = before[i];
  var sum = vec4f(c.xyz * w0, c.w * w0 * w0);
  var total = w0;
  var near = 0.0;
  for (var dy = -2; dy <= 2; dy++) {
    for (var dx = -2; dx <= 2; dx++) {
      let q = p + vec2i(dx, dy) * step;
      if ((dx == 0 && dy == 0) || !inside(q)) { continue; }
      let j = index(q);
      let far = sqrt(f32(dx * dx + dy * dy)) * f32(step);
      var w = kernel[abs(dx)] * kernel[abs(dy)] * alike(g, unpack_guide(guides[j]), own.z, far);
      if (w < 1e-6) { continue; }
      near += w;
      w *= exp(-abs(own.x - around[j].x) / tolerance);
      let l = before[j];
      sum += vec4f(l.xyz * w, l.w * w * w);
      total += w;
    }
  }
  // Neighbours already share samples, so they are less certain than independent ones.
  after[i] = vec4f(sum.xyz / total, SHARED * sum.w / (total * total));
  if (step == 1) { company[i] = near / (1.0 - w0); }
}

/// A pixel's colour. Out of focus it is a mix of as many places as the pixel has samples: what is left to
/// chance in it is evened out within the disc that it is blurred to anyway.
fn own_color(p: vec2i, g: Guide) -> vec3f {
  let b = body(g.albedo);
  let wide = min(disc(g.depth) * 0.3, 5.0);
  if (S.lens.x <= 0.0 || wide < 0.5) { return b; }
  var sum = b;
  var total = 1.0;
  for (var k = 0; k < 16; k++) {
    let r = wide * sqrt((f32(k) + 0.5) / 16.0);
    let a = f32(k) * 2.4;
    let q = p + vec2i(round(vec2f(cos(a), sin(a)) * r));
    if (!inside(q)) { continue; }
    let h = unpack_guide(guides[index(q)]);
    let w = saturate(disc(h.depth) * 0.6 / max(disc(g.depth), 1.0) * 2.0 - 0.4);
    sum += body(h.albedo) * w;
    total += w;
  }
  return sum / total;
}

/// The surfaces get their colour back.
@compute @workgroup_size(8, 8)
fn join(@builtin(global_invocation_id) id: vec3u) {
  let p = here(id);
  if (!inside(p)) { return; }
  let i = index(p);
  let g = unpack_guide(guides[i]);
  after[i] = vec4f(before[i].xyz * own_color(p, g), 1.0);
  around[i] = calm_pixel(p, g);
}

// A pixel on the edge between surfaces is like none of them, but the first surface's colour, direction and
// distance mix in it in the same shares as the light does. Around it the picture is taken for a linear function
// of these, found by least squares, and read off for the pixel's own mix.
const N = 8;
/// The pixel that is mended, the farthest and the average brightness around it.
var<private> own: Guide;
var<private> farthest: f32;
var<private> level: f32;
var<private> m: array<array<f32, 8>, 8>;
/// What is solved for: the pixel's share of each neighbour, and the slopes of the light.
var<private> shares: array<f32, 8>;
var<private> slopes: array<f32, 8>;

/// What a pixel shows, seen from the one that is mended.
fn features(q: Guide) -> array<f32, 8> {
  let a = q.albedo - own.albedo;
  let n = q.normal - own.normal;
  return array<f32, 8>(1.0, a.x, a.y, a.z, n.x, n.y, n.z, (q.depth - own.depth) / farthest);
}

/// Light and weight of a neighbour: clean pixels count fully, those on edges by how sure their own light is.
fn use_of(d: vec2i, j: u32) -> vec4f {
  let raw = around[j];
  let good = saturate((company[j] - LONELY.x) / (LONELY.y - LONELY.x));
  let l = 0.0004 * level * level;
  let sure = l / (l + raw.w + 1e-12);
  let place = 1.0 / (1.0 + 0.25 * f32(d.x * d.x + d.y * d.y));
  return vec4f(mix(raw.xyz, before[j].xyz, good), place * (good + (1.0 - good) * max(sure, 0.02)));
}

/// Solve for `shares` and `slopes` by elimination; false when there is no telling.
fn solve() -> bool {
  for (var k = 0; k < N; k++) {
    let d = m[k][k];
    if (!(d > 1e-9)) { return false; }
    for (var r = k + 1; r < N; r++) {
      let f = m[r][k] / d;
      if (f == 0.0) { continue; }
      for (var c = k; c < N; c++) { m[r][c] -= f * m[k][c]; }
      shares[r] -= f * shares[k];
      slopes[r] -= f * slopes[k];
    }
  }
  for (var k = N - 1; k >= 0; k--) {
    var a = shares[k];
    var b = slopes[k];
    for (var c = k + 1; c < N; c++) {
      a -= m[k][c] * shares[c];
      b -= m[k][c] * slopes[c];
    }
    shares[k] = a / m[k][k];
    slopes[k] = b / m[k][k];
  }
  return true;
}

/// Rows of pixels through one, in eight directions: half of each, with the weight of the pixels.
var<private> LINES: array<vec3f, 24> = array<vec3f, 24>(
  vec3f(1.0, 0.0, 1.0), vec3f(2.0, 0.0, 1.0), vec3f(0.0), vec3f(0.0, 1.0, 1.0), vec3f(0.0, 2.0, 1.0), vec3f(0.0),
  vec3f(1.0, 1.0, 1.0), vec3f(2.0, 2.0, 1.0), vec3f(0.0), vec3f(1.0, -1.0, 1.0), vec3f(2.0, -2.0, 1.0), vec3f(0.0),
  vec3f(1.0, 0.0, 0.5), vec3f(1.0, 1.0, 0.5), vec3f(2.0, 1.0, 1.0),
  vec3f(1.0, 0.0, 0.5), vec3f(1.0, -1.0, 0.5), vec3f(2.0, -1.0, 1.0),
  vec3f(0.0, 1.0, 0.5), vec3f(1.0, 1.0, 0.5), vec3f(1.0, 2.0, 1.0),
  vec3f(0.0, 1.0, 0.5), vec3f(-1.0, 1.0, 0.5), vec3f(-1.0, 2.0, 1.0),
);

/// How far a pixel is off the linear function, and its noise.
fn off(p: vec2i) -> vec2f {
  let j = index(p);
  let f = features(unpack_guide(guides[j]));
  var there = 0.0;
  for (var k = 0; k < N; k++) { there += f[k] * slopes[k]; }
  return vec2f(lum(around[j].xyz) - there, around[j].w);
}

/// Half a row with the pixel itself: how far it is off together, and the noise of that.
fn half_line(p: vec2i, line: i32, side: i32, here: vec2f, usual: f32) -> vec2f {
  var sum = here;
  var n = vec2f(1.0);
  for (var k = 0; k < 3; k++) {
    let at = LINES[line * 3 + k];
    let q = p + vec2i(at.xy) * side;
    if (at.z == 0.0 || !inside(q)) { continue; }
    sum += at.z * off(q);
    n += vec2f(at.z, at.z * at.z);
  }
  return vec2f(sum.x / n.x, max(sum.y / n.x, usual) * n.y / (n.x * n.x));
}

/// The pixel read off the linear function. Where its own light differs by more than its noise and others beside
/// it do too, it is kept: gaps and wires thinner than a pixel stay, and lamps always.
fn mended(p: vec2i, c: vec3f) -> vec3f {
  let i = index(p);
  own = unpack_guide(guides[i]);
  farthest = 1e-3;
  var n = 0.0;
  level = 0.0;
  var usual = vec2f(0.0);
  for (var dy = -AROUND; dy <= AROUND; dy++) {
    for (var dx = -AROUND; dx <= AROUND; dx++) {
      let q = p + vec2i(dx, dy);
      if (!inside(q)) { continue; }
      let j = index(q);
      farthest = max(farthest, depth_at(q));
      level += lum(before[j].xyz);
      n += 1.0;
      if (dx * dx + dy * dy <= 2) { usual += vec2f(around[j].w, 1.0); }
    }
  }
  level /= n;
  var all = 0.0;
  for (var dy = -AROUND; dy <= AROUND; dy++) {
    for (var dx = -AROUND; dx <= AROUND; dx++) {
      let q = p + vec2i(dx, dy);
      if (!inside(q)) { continue; }
      let j = index(q);
      let u = use_of(vec2i(dx, dy), j);
      let l = lum(u.xyz);
      var f = features(unpack_guide(guides[j]));
      for (var r = 0; r < N; r++) {
        let w = u.w * f[r];
        slopes[r] += w * l;
        for (var k = r; k < N; k++) { m[r][k] += w * f[k]; }
      }
      all += u.w;
    }
  }
  // Where the surroundings do not tell, no slope.
  for (var r = 0; r < N; r++) {
    for (var k = 0; k < r; k++) { m[r][k] = m[k][r]; }
    if (r > 0) { m[r][r] += 0.002 * all; }
  }
  shares[0] = 1.0;
  if (!solve()) { return c; }
  var fit = vec3f(0.0);
  var kept = 0.0;
  var low = vec3f(1e30);
  var high = vec3f(0.0);
  for (var dy = -AROUND; dy <= AROUND; dy++) {
    for (var dx = -AROUND; dx <= AROUND; dx++) {
      let q = p + vec2i(dx, dy);
      if (!inside(q)) { continue; }
      let j = index(q);
      let u = use_of(vec2i(dx, dy), j);
      let f = features(unpack_guide(guides[j]));
      var h = 0.0;
      for (var k = 0; k < N; k++) { h += f[k] * shares[k]; }
      h *= u.w;
      fit += u.xyz * h;
      kept += h * h * around[j].w * max(1.0 - company[j], 0.0);
      low = min(low, u.xyz);
      high = max(high, u.xyz);
    }
  }
  fit = clamp(fit, low, high);
  let raw = around[i];
  let noisy = usual.x / max(usual.y, 1.0);
  if (top3(own.albedo) > LAMP) {
    // A lamp itself.
    let o = lum(raw.xyz - fit);
    let noise = max(raw.w, noisy) + kept;
    let real = max(o * o - 3.0 * noise, 0.0);
    return mix(fit, raw.xyz, real / (real + noise + 1e-12));
  }
  // Gaps and wires thinner than a pixel: the row of pixels that is furthest off to one side together, and by
  // how much. A line is there in both halves of a row, chance is not.
  let here_off = off(p);
  var best = vec2f(0.0);
  for (var line = 0; line < 8; line++) {
    let a = half_line(p, line, 1, here_off, noisy);
    let b = half_line(p, line, -1, here_off, noisy);
    let least = select(0.0, min(abs(a.x), abs(b.x)), a.x * b.x > 0.0);
    let sure = least * least / (0.5 * (a.y + b.y) + 1e-12);
    if (sure > best.x) { best = vec2f(sure, 0.5 * (a.x + b.x)); }
  }
  let l = lum(fit);
  let share = saturate(best.x / SURE - 1.0);
  return fit * max((l + (slopes[0] + best.y - l) * share) / max(l, 1e-6), 0.05);
}

@compute @workgroup_size(8, 8)
fn mend(@builtin(global_invocation_id) id: vec3u) {
  let p = here(id);
  if (!inside(p)) { return; }
  let i = index(p);
  let c = before[i].xyz;
  let share = saturate((LONELY.y - company[i]) / (LONELY.y - LONELY.x));
  if (share > 0.0) { after[i] = vec4f(mix(c, mended(p, c), share), 1.0); } else { after[i] = vec4f(c, 1.0); }
}

/// Without noise removal: the light as it is.
@compute @workgroup_size(8, 8)
fn plain(@builtin(global_invocation_id) id: vec3u) {
  let p = here(id);
  if (inside(p)) { after[index(p)] = vec4f(film[index(p)].xyz, 1.0); }
}
