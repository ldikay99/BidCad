// From light to a picture: what a photographer does (`bidcad_raytrace::balance` and `tonemap`). The
// numbers are measured on a sample of the pixels by the processor (`grade.rs`) and applied here.

@group(0) @binding(2) var<storage, read> light: array<vec4f>;
@group(0) @binding(3) var<storage, read> guides: array<vec4u>;
/// Two rows a measured pixel: light and how much of it is outside; colour and whether it is a surface.
@group(0) @binding(4) var<storage, read_write> sample: array<vec4f>;
/// Eight rows of numbers, then the blurred brightness of the picture: value and weight.
@group(0) @binding(5) var<storage, read> how: array<vec4f>;
/// The light as it is kept (`bidcad_raytrace::finish`): half floats, red and green, blue and how much of
/// the pixel shows something.
@group(0) @binding(6) var<storage, read_write> kept: array<vec2u>;
@group(0) @binding(7) var picture: texture_storage_2d<rgba8unorm, write>;

fn direction(x: vec2f) -> vec3f {
  let r = 2.0 * x / vec2f(S.image.xy) - 1.0;
  return S.ahead.xyz + S.right.xyz * r.x - S.up.xyz * r.y;
}

/// How much of a pixel looks out of the building through a window, or at the sky, for a camera inside.
fn outside(p: vec2u, depth: f32) -> f32 {
  if (S.ahead.w < 0.5) { return 0.0; }
  if (depth > 5e3) { return 1.0; }
  // Where the rays went that found the depth: all through one place, or anywhere in the pixel.
  let aimed = S.lens.z > 0.0;
  let rays = select(4u, 1u, aimed);
  var sum = 0.0;
  for (var k = 0u; k < rays; k++) {
    let at = vec2f(p) + select(0.25 + 0.5 * vec2f(f32(k & 1u), f32(k >> 1u)), S.lens.zw, aimed);
    var d = direction(at);
    var o = S.eye.xyz;
    if (S.eye.w > 0.5) { o += d - S.ahead.xyz; d = S.ahead.xyz; }
    d = normalize(d);
    for (var i = 0u; i < u32(S.shift.z); i++) {
      let r = S.at_b.y + i * PANE_ROWS;
      let c = T[r].xyz;
      let n = T[r + 3u].xyz;
      let toward = dot(d, n);
      if (toward < 1e-4) { continue; }
      let t = dot(c - o, n) / toward;
      let q = o + d * t - c;
      let u = T[r + 1u].xyz;
      let v = T[r + 2u].xyz;
      if (t > 0.0 && t < depth + 0.02 && abs(dot(q, u)) <= 1.01 * len2(u) && abs(dot(q, v)) <= 1.01 * len2(v)) {
        sum += 1.0 / f32(rays);
        break;
      }
    }
  }
  return sum;
}
const PANE_ROWS = 4u;

/// Every S.run.x-th pixel each way, for the processor to measure.
@compute @workgroup_size(8, 8)
fn measure(@builtin(global_invocation_id) id: vec3u) {
  let across = (S.image.x + S.run.x - 1u) / S.run.x;
  let down = (S.image.y + S.run.x - 1u) / S.run.x;
  if (id.x >= across || id.y >= down) { return; }
  let p = min(id.xy * S.run.x + S.run.x / 2u, S.image.xy - 1u);
  let i = p.y * S.image.x + p.x;
  let g = unpack_guide(guides[i]);
  let at = (id.y * across + id.x) * 2u;
  sample[at] = vec4f(light[i].xyz, outside(p, g.depth));
  sample[at + 1u] = vec4f(g.albedo, select(0.0, 1.0, len2(g.normal) > 0.25 && top3(g.albedo) < LAMP));
}

/// The brightness around a pixel, as a logarithm above the middle of the picture.
fn overall(p: vec2u, l: f32) -> f32 {
  let size = vec3i(how[3].xyz);
  let x = clamp(vec3f(vec2f(p) / how[4].x, clamp(l + how[4].y, 0.0, 2.0 * how[4].y) * how[4].z), vec3f(0.0), vec3f(size) - 1.001);
  let at = vec3i(x);
  let f = x - floor(x);
  var sum = vec2f(0.0);
  for (var k = 0; k < 8; k++) {
    let b = vec3i(k & 1, (k >> 1u) & 1, k >> 2u);
    let w = mix(1.0 - f, f, vec3f(b));
    let c = at + b;
    sum += w.x * w.y * w.z * how[8 + (c.z * size.y + c.y) * size.x + c.x].xy;
  }
  return select(l, sum.x / sum.y, sum.y > 1e-6);
}

const BEND = 0.70;
const WHITE = 9.0;
fn curve(c: vec3f) -> vec3f {
  let peak = top3(c);
  if (!(peak > 0.0 && peak < FAR)) { return vec3f(0.0); }
  let r = 1.0 - BEND;
  let t = (peak - BEND) / r;
  let w = (WHITE - BEND) / r;
  let top = select(min(BEND + r * t * (1.0 + t / (w * w)) / (1.0 + t), 1.0), peak, peak <= BEND);
  // Over-bright colours lose their colour gradually.
  let fade = 1.0 - 1.0 / (1.0 + 0.30 * max(peak - top, 0.0));
  let x = clamp(mix(c * (top / peak), vec3f(top), fade), vec3f(0.0), vec3f(1.0));
  return select(1.055 * pow(x, vec3f(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3f(0.0031308));
}

// how[0]: gain of the room's light, exposure | 1: of the light outside | 2: middle, of the view taken,
// even light, windows known | 3: size of the grid | 4: pixels a cell, range, steps
fn exposed(p: vec2u, i: u32) -> vec3f {
  var c = max(light[i].xyz, vec3f(0.0));
  let known = how[2].w > 0.5;
  let base = overall(p, log(max(lum(c), 1e-12)) - how[2].x);
  var part = smoothstep(1.0, 2.0, base);
  if (known) { part = outside(p, unpack_guide(guides[i]).depth); }
  c *= mix(how[0].xyz, how[1].xyz, part);
  if (how[2].z > 0.5) {
    // (Begins gently.)
    let more = max(base - 0.9, 0.0);
    let over = 0.55 * more * more / (more + 0.4);
    c *= exp(-select(over, how[2].y * part + over * (1.0 - part), known));
  }
  return c * how[0].w;
}

/// The light of a frame as bright as it will show, four numbers a pixel in the place of `kept`: before the frames
/// and the lens mix what is inside with what is outside, whose light is not turned down alike. The picture is then
/// developed with numbers that change nothing.
@compute @workgroup_size(8, 8)
fn expose(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2u(id.x, id.y + S.region.y);
  if (any(p >= S.image.xy)) { return; }
  let i = p.y * S.image.x + p.x;
  let c = exposed(p, i);
  kept[2u * i] = bitcast<vec2u>(c.xy);
  kept[2u * i + 1u] = bitcast<vec2u>(vec2f(c.z, 1.0));
}

/// The picture.
@compute @workgroup_size(8, 8)
fn develop(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2u(id.x, id.y + S.region.y);
  if (any(p >= S.image.xy)) { return; }
  textureStore(picture, p, vec4f(curve(exposed(p, p.y * S.image.x + p.x)), 1.0));
}

/// Its light, to be finished later and again (`finish.wgsl`).
@compute @workgroup_size(8, 8)
fn keep(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2u(id.x, id.y + S.region.y);
  if (any(p >= S.image.xy)) { return; }
  let i = p.y * S.image.x + p.x;
  let c = exposed(p, i);
  let clean = select(vec3f(0.0), min(c, vec3f(4096.0)), c > vec3f(0.0));
  let shows = clamp((1.0 - unpack_guide(guides[i]).depth * 1e-4) * 1.1, 0.0, 1.0);
  kept[i] = vec2u(pack2x16float(clean.xy), pack2x16float(vec2f(clean.z, shows)));
}
