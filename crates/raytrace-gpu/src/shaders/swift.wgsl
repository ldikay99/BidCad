// The frames of a video with few samples: all pixels of a frame look at the same place within a pixel, and
// the finished light of the frames before, moved to where it is now, makes edges smooth and leaves nothing to
// flicker (`steady`). What the lens and the open shutter blur is blurred after that, by distance: they would
// need hundreds of samples (`halve` to `blend`, `hurry` and `sweep`).
//
// S: the view with its lens and its way, S.region.y: first row of this band.

/// The light of this frame, and what comes out.
@group(0) @binding(2) var<storage, read> light: array<vec4f>;
@group(0) @binding(3) var<storage, read> guides: array<vec4u>;
/// The finished light of the frame before; w: how many frames are in it.
@group(0) @binding(4) var<storage, read> shown: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> next: array<vec4f>;
/// Pictures of half the size, one after the other: the light and its blur, the same evened out, what is behind
/// the focus and what is before it.
@group(0) @binding(6) var<storage, read_write> small: array<vec4f>;
/// Numbers of squares of the picture: the largest blur before the focus, or the fastest move.
@group(0) @binding(7) var<storage, read_write> tiles: array<vec2f>;
/// The last frame's camera: the first rows of its settings.
struct Camera { eye: vec4f, right: vec4f, up: vec4f, ahead: vec4f }
@group(0) @binding(8) var<uniform> last: Camera;

fn inside(p: vec2i) -> bool { return all(p >= vec2i(0)) && all(p < vec2i(S.image.xy)); }
fn index(p: vec2i) -> u32 { return u32(p.y) * S.image.x + u32(p.x); }
fn near_to(p: vec2i, size: vec2i) -> vec2i { return clamp(p, vec2i(0), size - 1); }
fn size_of() -> vec2i { return vec2i(S.image.xy); }
fn half_size() -> vec2i { return (vec2i(S.image.xy) + 1) / 2; }
/// Glass and mirrors: their colour is white, which no matte surface is.
fn passing_at(p: vec2i) -> bool { return low3(unpack_guide(guides[index(p)]).albedo) > 0.98; }
fn depth_at(p: vec2i) -> f32 { return abs(bitcast<f32>(guides[index(p)].x)); }

/// Frames that count at most.
const FRAMES = 14.0;
/// Bright light counts less, or it would crawl along the edges that it is on.
fn tame(c: vec3f) -> vec3f { return c / (1.0 + top3(c)); }
fn untame(c: vec3f) -> vec3f { return c / max(1.0 - top3(c), 1e-3); }
fn to_hue(c: vec3f) -> vec3f { return vec3f(dot(c, vec3f(0.25, 0.5, 0.25)), 0.5 * (c.x - c.z), dot(c, vec3f(-0.25, 0.5, -0.25))); }
fn from_hue(c: vec3f) -> vec3f { return vec3f(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z); }

/// From the eye through a pixel, 1 metre along the middle of the view.
fn through(p: vec2f) -> vec3f {
  let at = 2.0 * p / vec2f(S.image.xy) - 1.0;
  return S.ahead.xyz + S.right.xyz * at.x - S.up.xyz * at.y;
}
/// Where a camera sees something, in pixels; z: how far along its view.
fn seen(v: vec3f, right: vec3f, up: vec3f, ahead: vec3f) -> vec3f {
  let far = dot(v, ahead) / len2(ahead);
  let x = dot(v, right) / (far * len2(right));
  let y = dot(v, up) / (far * len2(up));
  return vec3f((vec2f(0.5) + 0.5 * vec2f(x, -y)) * vec2f(S.image.xy), far);
}

/// Four weights that keep a picture sharp when it is moved by a part of a pixel.
fn sharp_weights(t: f32) -> vec4f {
  let a = t * t;
  let b = a * t;
  return vec4f(-0.5 * b + a - 0.5 * t, 1.5 * b - 2.5 * a + 1.0, -1.5 * b + 2.0 * a + 0.5 * t, 0.5 * b - 0.5 * a);
}

@compute @workgroup_size(8, 8)
fn steady(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2i(vec2u(id.x, id.y + S.region.y));
  if (!inside(p)) { return; }
  let i = index(p);
  var own = tame(max(light[i].xyz, vec3f(0.0)));
  // What is around now, and the nearest of it: its edge moves with it.
  var mean = vec3f(0.0);
  var squares = vec3f(0.0);
  var n = 0.0;
  var front = depth_at(p);
  var at = p;
  var least = vec3f(1e9);
  var most = vec3f(0.0);
  for (var dy = -1; dy <= 1; dy++) {
    for (var dx = -1; dx <= 1; dx++) {
      let q = p + vec2i(dx, dy);
      if (!inside(q)) { continue; }
      let raw = tame(max(light[index(q)].xyz, vec3f(0.0)));
      if (any(q != p)) { least = min(least, raw); most = max(most, raw); }
      let c = to_hue(raw);
      mean += c;
      squares += c * c;
      n += 1.0;
      let d = depth_at(q);
      if (d < front * 0.98) { front = d; at = q; }
    }
  }
  mean /= n;
  // A ray that glass throws back where all around go through is no more than chance.
  if (passing_at(p)) { own = clamp(own, least, most); }
  let spread = sqrt(max(squares / n - mean * mean, vec3f(0.0)));
  next[i] = vec4f(untame(own), 1.0);
  if (S.run.x == 0u || S.eye.w > 0.5) { return; }
  let v = S.eye.xyz + normalize(through(vec2f(at) + 0.5)) * min(front, 9e3) - last.eye.xyz;
  let q = seen(v, last.right.xyz, last.up.xyz, last.ahead.xyz);
  if (q.z <= 1e-3) { return; }
  let from_ = q.xy - (vec2f(at) + 0.5) + vec2f(p);
  let size = vec2f(S.image.xy);
  if (any(from_ < vec2f(-0.5)) || any(from_ > size - 0.5)) { return; }
  let low = floor(from_ + 1e-3);
  let t = max(from_ - low, vec2f(0.0));
  let wx = sharp_weights(t.x);
  let wy = sharp_weights(t.y);
  var sum = vec4f(0.0);
  var low_ = vec3f(1e9);
  var high = vec3f(0.0);
  for (var y = 0; y < 4; y++) {
    for (var x = 0; x < 4; x++) {
      let w = wx[x] * wy[y];
      if (abs(w) < 1e-4) { continue; }
      let s = shown[index(near_to(vec2i(low) + vec2i(x, y) - 1, size_of()))];
      let c = tame(max(s.xyz, vec3f(0.0)));
      sum += vec4f(c, s.w) * w;
      // Of the pixels that it lies between, unless it lies on one of them.
      if (x > 0 && x < 3 && y > 0 && y < 3) { low_ = min(low_, c); high = max(high, c); }
    }
  }
  // Sharp weights go beyond what is there: again in every frame, that would draw lines along all edges.
  let had = to_hue(clamp(sum.xyz, low_, high));
  // What is unlike all that is around now is from before: the light has gone, or something was in front.
  let room = spread * 1.5 + vec3f(0.004, 0.002, 0.002) + 0.01 * mean.x;
  let kept = clamp(had, mean - room, mean + room);
  let off = length((had - kept) / room);
  let frames = clamp(sum.w, 1.0, FRAMES) / (1.0 + 0.5 * off);
  let c = from_hue(mix(kept, to_hue(own), 1.0 / (frames + 1.0)));
  next[i] = vec4f(untame(max(c, vec3f(0.0))), frames + 1.0);
}

// The way of the camera.

const TILE = 16;
/// How far in pixels a point of the picture moves from the middle of the open time to its end.
fn move_of(p: vec2i) -> vec2f {
  let v = through(vec2f(p) + 0.5);
  let far = min(depth_at(p), 9e3) / length(v);
  let to = seen(v * far - S.way[0].xyz, S.right.xyz + S.way[1].xyz, S.up.xyz + S.way[2].xyz, S.ahead.xyz + S.way[3].xyz);
  let m = to.xy - vec2f(p) - 0.5;
  let most = 0.04 * f32(S.image.x);
  return m * min(1.0, most / max(length(m), 1e-6));
}
/// The fastest around a square.
@compute @workgroup_size(8, 8)
fn hurry(@builtin(global_invocation_id) id: vec3u) {
  let across = (size_of() + TILE - 1) / TILE;
  let t = vec2i(id.xy);
  if (any(t >= across)) { return; }
  var most = vec2f(0.0);
  for (var y = -TILE; y < 2 * TILE; y += 4) {
    for (var x = -TILE; x < 2 * TILE; x += 4) {
      let q = t * TILE + vec2i(x, y);
      if (!inside(q)) { continue; }
      let m = move_of(q);
      if (len2(vec3f(m, 0.0)) > len2(vec3f(most, 0.0))) { most = m; }
    }
  }
  tiles[t.y * across.x + t.x] = most;
}
@compute @workgroup_size(8, 8)
fn sweep(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2i(vec2u(id.x, id.y + S.region.y));
  if (!inside(p)) { return; }
  let i = index(p);
  let across = (size_of() + TILE - 1) / TILE;
  let way = tiles[(p.y / TILE) * across.x + p.x / TILE];
  let long = length(way);
  let c = light[i].xyz;
  if (long < 0.5) { next[i] = vec4f(c, 1.0); return; }
  let own = length(move_of(p));
  let depth = depth_at(p);
  let taps = i32(clamp(ceil(long), 3.0, 14.0));
  // Not the same places for all pixels, or lines beside each other show.
  let shift = fract(52.98 * fract(dot(vec2f(p), vec2f(0.0671, 0.00584)))) - 0.5;
  var sum = vec4f(c, 1.0) / max(own, 1.0);
  for (var k = -taps; k <= taps; k++) {
    if (k == 0) { continue; }
    let part = (f32(k) + shift) / (f32(taps) + 0.5);
    let q = p + vec2i(round(way * part));
    if (!inside(q)) { continue; }
    let off = abs(part) * long;
    let d = depth_at(q);
    let speed = length(move_of(q));
    // In front: when it moves far enough to be here. Behind: as far as this pixel moves itself.
    let before = saturate((depth - d) / (0.02 * depth) + 0.5);
    let w = before * saturate(speed - off + 1.0) / max(speed, 1.0) + (1.0 - before) * saturate(own - off + 1.0) / max(own, 1.0);
    sum += vec4f(light[index(q)].xyz, 1.0) * w;
  }
  next[i] = vec4f(sum.xyz / sum.w, 1.0);
}

// The lens: as `crates/render-gpu/src/view3d/cinema.wgsl` does it for the view.

const MOST_BLUR = 48.0;
/// Signed radius in pixels of what a pixel shows, negative in front of the focus.
fn blur_of(p: vec2i) -> f32 {
  let far = depth_at(p) / length(through(vec2f(p) + 0.5));
  let r = S.lens.x * (1.0 / S.lens.y - 1.0 / max(far, 1e-3)) / S.right.w;
  return clamp(r, -MOST_BLUR, MOST_BLUR);
}
fn part(k: i32, p: vec2i) -> i32 {
  let h = half_size();
  return (k * h.y + p.y) * h.x + p.x;
}
@compute @workgroup_size(8, 8)
fn halve(@builtin(global_invocation_id) id: vec3u) {
  let h = half_size();
  let p = vec2i(id.xy);
  if (any(p >= h)) { return; }
  var sum = vec4f(0.0);
  var total = 0.0;
  var front = 0.0;
  for (var k = 0; k < 4; k++) {
    let q = near_to(p * 2 + vec2i(k & 1, k >> 1u), size_of());
    let r = blur_of(q);
    let w = min(abs(r), 4.0) + 0.02;
    sum += vec4f(light[index(q)].xyz, r) * w;
    total += w;
    front = min(front, r);
  }
  sum /= total;
  small[part(0, p)] = vec4f(sum.xyz, 0.5 * select(sum.w, front, front < -1.0));
}
const SQUARE = 12;
@compute @workgroup_size(8, 8)
fn ahead_of(@builtin(global_invocation_id) id: vec3u) {
  let h = half_size();
  let across = (h + SQUARE - 1) / SQUARE;
  let t = vec2i(id.xy);
  if (any(t >= across)) { return; }
  var most = 0.0;
  for (var y = -2 * SQUARE; y < 3 * SQUARE; y += 2) {
    for (var x = -2 * SQUARE; x < 3 * SQUARE; x += 2) {
      let r = -small[part(0, near_to(t * SQUARE + vec2i(x, y), h))].w;
      let off = length(vec2f(max(vec2i(0), max(vec2i(-x, -y), vec2i(x, y) - SQUARE))));
      if (r > most && r + f32(SQUARE) > off) { most = r; }
    }
  }
  tiles[t.y * across.x + t.x] = vec2f(most, 0.0);
}
@compute @workgroup_size(8, 8)
fn even_out(@builtin(global_invocation_id) id: vec3u) {
  let h = half_size();
  let p = vec2i(id.xy);
  if (any(p >= h)) { return; }
  let mid = small[part(0, p)];
  let step = min(abs(mid.w) * 0.13, 3.5);
  var sum = mid.xyz;
  var total = 1.0;
  for (var k = 0; k < 8 && step >= 0.5; k++) {
    let t = f32(k) * 0.7854;
    let s = small[part(0, near_to(p + vec2i(round(vec2f(cos(t), sin(t)) * step)), h))];
    let w = saturate(1.0 - abs(s.w - mid.w) / (0.25 * abs(mid.w) + 0.5));
    sum += s.xyz * w;
    total += w;
  }
  small[part(1, p)] = vec4f(sum / total, mid.w);
}
fn before_focus(p: vec2i) -> f32 {
  let across = (half_size() + SQUARE - 1) / SQUARE;
  let at = max((vec2f(p) + 0.5) / f32(SQUARE) - 0.5, vec2f(0.0));
  let low = vec2i(at);
  let t = at - vec2f(low);
  var sum = 0.0;
  for (var k = 0; k < 4; k++) {
    let o = vec2i(k & 1, k >> 1u);
    let q = near_to(low + o, across);
    sum += tiles[q.y * across.x + q.x].x * mix(1.0 - t.x, t.x, f32(o.x)) * mix(1.0 - t.y, t.y, f32(o.y));
  }
  return sum;
}
const TAPS = 64;
@compute @workgroup_size(8, 8)
fn soften(@builtin(global_invocation_id) id: vec3u) {
  let h = half_size();
  let p = vec2i(id.xy);
  if (any(p >= h)) { return; }
  let mid = small[part(1, p)];
  let reach = max(abs(mid.w), before_focus(p));
  let behind = max(mid.w, 0.0);
  var far = vec4f(mid.xyz, 1.0) * (0.02 + select(0.0, 1.0 / max(behind * behind, 1.0), mid.w >= 0.0));
  var near = vec4f(0.0);
  for (var k = 0; k < TAPS && reach >= 0.4; k++) {
    let r = sqrt((f32(k) + 0.5) / f32(TAPS)) * reach;
    let t = f32(k) * 2.3999632;
    let s = small[part(1, near_to(p + vec2i(round(vec2f(cos(t), sin(t)) * r)), h))];
    let f = min(s.w, behind);
    far += vec4f(s.xyz, 1.0) * (saturate(f - r + 0.75) * step(0.0, s.w) / max(f * f, 1.0));
    let n = -s.w;
    near += vec4f(s.xyz, 1.0) * (saturate(n - r + 0.75) * step(0.25, n) / max(n * n, 1.0));
  }
  small[part(2, p)] = vec4f(far.xyz / far.w, 1.0);
  let cover = saturate(near.w * reach * reach / f32(TAPS) * 1.1);
  small[part(3, p)] = vec4f(near.xyz / max(near.w, 1e-6) * cover, cover);
}
fn small_at(k: i32, p: vec2i) -> vec4f {
  let at = max((vec2f(p) + 0.5) * 0.5 - 0.5, vec2f(0.0));
  let low = vec2i(at);
  let t = at - vec2f(low);
  var sum = vec4f(0.0);
  for (var j = 0; j < 4; j++) {
    let o = vec2i(j & 1, j >> 1u);
    sum += small[part(k, near_to(low + o, half_size()))] * (mix(1.0 - t.x, t.x, f32(o.x)) * mix(1.0 - t.y, t.y, f32(o.y)));
  }
  return sum;
}
@compute @workgroup_size(8, 8)
fn blend(@builtin(global_invocation_id) id: vec3u) {
  let p = vec2i(vec2u(id.x, id.y + S.region.y));
  if (!inside(p)) { return; }
  var soft = 0.0;
  for (var k = 0; k < 5; k++) {
    let q = p + vec2i(select(0, k * 2 - 1, k < 2), select(0, k * 2 - 5, k == 2 || k == 3));
    soft += smoothstep(0.6, 2.2, blur_of(near_to(q, size_of())));
  }
  var x = mix(light[index(p)].xyz, small_at(2, p).xyz, soft / 5.0);
  let n = small_at(3, p);
  let own = smoothstep(0.6, 2.2, -blur_of(p));
  x = mix(x, n.xyz / max(n.w, 1e-3), max(n.w, own * step(1e-3, n.w)));
  next[index(p)] = vec4f(x, 1.0);
}
