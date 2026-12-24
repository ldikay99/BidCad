// The frames of a video: what the last frame found of the light on the same surfaces counts as samples
// of this one. Things and lights stand still between frames and only the camera moves, so the light on
// a surface is the same; what is seen in glass and mirrors is not, and is left alone.
//
// S.run.x: the most samples that are taken over.

@group(0) @binding(2) var<storage, read_write> film: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> guides: array<vec4u>;
@group(0) @binding(4) var<storage, read> last_film: array<vec4f>;
@group(0) @binding(5) var<storage, read> last_guides: array<vec4u>;
/// Light without the surface's colour and how many samples it counts for; its squared brightness and that colour.
@group(0) @binding(6) var<storage, read_write> found: array<vec4f>;
@group(0) @binding(7) var<storage, read_write> found_squares: array<vec4f>;
/// The last frame's camera: the first rows of its settings.
struct Camera { eye: vec4f, right: vec4f, up: vec4f, ahead: vec4f }
@group(0) @binding(8) var<uniform> last: Camera;

/// How far the last light may be from what the pixels around show now, in spreads of those.
const TRUST = 1.0;
/// Reflections move over a surface when it is seen from another side: turned by this angle (radians), the
/// last light counts half.
const TURNED = 0.01;

fn inside(p: vec2i) -> bool { return all(p >= vec2i(0)) && all(p < vec2i(S.image.xy)); }
fn index(p: vec2i) -> u32 { return u32(p.y) * S.image.x + u32(p.x); }
fn body(albedo: vec3f) -> vec3f { return max(albedo, vec3f(0.02)); }

/// Glass, mirrors and the sky: their colour is white, which no matte surface is.
fn passing(g: Guide) -> bool { return low3(g.albedo) > 0.98 || g.depth > 9e3; }

/// How far a pixel is out of focus, 0 to 1: it shows a mix of places that is never the same twice.
fn soft(depth: f32) -> f32 {
  if (S.lens.x <= 0.0) { return 0.0; }
  return saturate(disc(depth) * 0.25);
}
fn depth_at(p: vec2i, or: f32) -> f32 {
  if (!inside(p)) { return or; }
  return abs(bitcast<f32>(guides[index(p)].x));
}
/// `slope`: how much farther the next pixel of the surface may be.
fn same_surface(g: Guide, h: Guide, depth: f32, slope: f32) -> bool {
  let s = min(soft(depth), soft(h.depth));
  return abs(h.depth - depth) < (0.02 + 0.2 * s) * depth + 0.005 + slope
    && dot(g.normal, h.normal) > (0.9 - 0.6 * s) * sqrt(len2(g.normal) * len2(h.normal))
    && top3(abs(g.albedo - h.albedo)) < 0.12 + 0.18 * s;
}

@compute @workgroup_size(8, 8)
fn recall(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2i(vec2u(id.x, id.y + S.region.y));
  if (!inside(p)) { return; }
  let i = index(p);
  found[i] = vec4f(0.0);
  let g = unpack_guide(guides[i]);
  if (passing(g) || S.eye.w > 0.5 || last.eye.w > 0.5) { return; }
  // Where the surface was in the last frame.
  let at = (vec2f(p) + 0.5) / vec2f(S.image.xy);
  let ray = normalize(S.ahead.xyz + S.right.xyz * (2.0 * at.x - 1.0) + S.up.xyz * (1.0 - 2.0 * at.y));
  let v = S.eye.xyz + ray * g.depth - last.eye.xyz;
  let far = dot(v, last.ahead.xyz);
  if (far <= 1e-3) { return; }
  let x = dot(v, last.right.xyz) / (far * len2(last.right.xyz));
  let y = dot(v, last.up.xyz) / (far * len2(last.up.xyz));
  let q = vec2f(0.5 + 0.5 * x, 0.5 - 0.5 * y) * vec2f(S.image.xy) - 0.5;
  if (any(q < vec2f(-1.0)) || any(q > vec2f(S.image.xy))) { return; }
  let low = vec2i(floor(q));
  let t = q - vec2f(low);
  let depth = length(v);
  // Seen at a flat angle a surface is much farther from one pixel to the next.
  let sx = min(abs(depth_at(p + vec2i(1, 0), 1e9) - g.depth), abs(depth_at(p - vec2i(1, 0), 1e9) - g.depth));
  let sy = min(abs(depth_at(p + vec2i(0, 1), 1e9) - g.depth), abs(depth_at(p - vec2i(0, 1), 1e9) - g.depth));
  let slope = min(1.5 * max(sx, sy), 0.1 * g.depth);
  var sum = vec4f(0.0);
  var squares = 0.0;
  var color = vec3f(0.0);
  var total = 0.0;
  for (var k = 0; k < 4; k++) {
    let o = vec2i(k & 1, k >> 1u);
    let c = low + o;
    if (!inside(c)) { continue; }
    let h = unpack_guide(last_guides[index(c)]);
    if (passing(h) || !same_surface(g, h, depth, slope)) { continue; }
    let w = mix(1.0 - t.x, t.x, f32(o.x)) * mix(1.0 - t.y, t.y, f32(o.y));
    let f = last_film[index(c)];
    let b = body(h.albedo);
    sum += vec4f(f.xyz / b, h.count) * w;
    squares += f.w / (lum(b) * lum(b)) * w;
    color += h.albedo * w;
    total += w;
  }
  if (total < 0.05) { return; }
  sum /= total;
  squares /= total;
  // Reflections move: light unlike all that is around here now is from before.
  var mean = vec3f(0.0);
  var spread = vec3f(0.0);
  var n = 0.0;
  for (var dy = -2; dy <= 2; dy++) {
    for (var dx = -2; dx <= 2; dx++) {
      let c = p + vec2i(dx, dy);
      if (!inside(c)) { continue; }
      let h = unpack_guide(guides[index(c)]);
      if (!same_surface(g, h, g.depth, slope)) { continue; }
      let l = film[index(c)].xyz / body(h.albedo);
      mean += l;
      spread += l * l;
      n += 1.0;
    }
  }
  mean /= max(n, 1.0);
  let room = sqrt(max(spread / max(n, 1.0) - mean * mean, vec3f(0.0))) * TRUST + mean * 0.02;
  let kept = clamp(sum.xyz, mean - room, mean + room);
  let k = lum(kept) / max(lum(sum.xyz), 1e-9);
  let turn = len2(v / depth - ray) / (TURNED * TURNED);
  found[i] = vec4f(kept, min(sum.w, f32(S.run.x)) * min(total, 1.0) / (1.0 + turn));
  found_squares[i] = vec4f(squares * k * k, color / total);
}

@compute @workgroup_size(8, 8)
fn take_over(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2i(vec2u(id.x, id.y + S.region.y));
  if (!inside(p)) { return; }
  let i = index(p);
  let had = found[i];
  if (had.w < 0.5) { return; }
  var g = unpack_guide(guides[i]);
  let b = body(g.albedo);
  let share = had.w / (had.w + g.count);
  film[i] = mix(film[i], vec4f(had.xyz * b, found_squares[i].x * lum(b) * lum(b)), share);
  // The mix of places that a pixel out of focus shows is better known, too.
  g.albedo = mix(g.albedo, found_squares[i].yzw, share * soft(g.depth));
  g.count += floor(had.w);
  guides[i] = pack_guide(g, 0.5);
}
