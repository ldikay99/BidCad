// What a lens and a film make of a picture of the view: what is out of focus is blurred by its depth, the
// pictures of one image of a video are added up, and what is brighter than white glows.
struct Shot {
  // Pixels of blur for each 1/metre off the focus, 1 / metres to the focus (0: all is sharp), most pixels of
  // blur, what the picture holds: 0 display colours, 1 linear display colours, 2 light
  lens: vec4f,
  // Share of this picture in the image, turn of the pattern, 1 to give display colours, 1 to give linear ones
  give: vec4f,
  glow: vec4f, // strength
  // Half of what is seen across and up at 1 metre: now, and when the shutter closes.
  seen: vec4f,
  // From the camera now to the one then.
  way: array<vec4f, 3>,
}
@group(0) @binding(0) var<uniform> S: Shot;
@group(0) @binding(1) var a: texture_2d<f32>;
@group(0) @binding(2) var b: texture_2d<f32>;
@group(0) @binding(3) var c: texture_2d<f32>;
@group(0) @binding(4) var d: texture_2d<f32>;
@group(0) @binding(5) var smooth_s: sampler;

@vertex fn vs_all(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

fn to_linear(c: vec3f) -> vec3f {
  return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
fn to_srgb(c: vec3f) -> vec3f {
  return select(1.055 * pow(max(c, vec3f(1e-6)), vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}
// The curve of `film` in view3d.wgsl, and back again as far as display colours tell.
fn bend(x: vec3f) -> vec3f {
  let peak = max(x.r, max(x.g, x.b));
  let t = max(peak - 0.7, 0.0) / 0.3;
  let top = min(select(peak, 0.7 + 0.3 * t * (1.0 + t * 0.00131) / (1.0 + t), peak > 0.7), 1.0);
  let y = x * (top / max(peak, 1e-6));
  return mix(vec3f(top), y, 1.0 / (1.0 + 0.3 * max(peak - top, 0.0)));
}
fn unbend(y: vec3f) -> vec3f {
  let top = max(y.r, max(y.g, y.b));
  let q = min(max(top - 0.7, 0.0) / 0.3, 0.94);
  return y * (select(top, 0.7 + 0.3 * q / (1.0 - q), top > 0.7) / max(top, 1e-6));
}
const BRIGHTEST = 60.0;
fn light(v: vec3f) -> vec3f {
  if S.lens.w > 1.5 { return min(max(v, vec3f(0.0)) / max(1.0 - max(v.r, max(v.g, v.b)), 0.01), vec3f(BRIGHTEST)); }
  return unbend(select(to_linear(v), v, S.lens.w > 0.5));
}
fn show(x: vec3f, p: vec2f) -> vec4f {
  // A pixel's worth of noise hides the steps of a slow gradient.
  let grain = (fract(52.98 * fract(dot(p, vec2f(0.0671, 0.00584)))) - 0.5) / 255.0;
  let y = to_srgb(bend(max(x, vec3f(0.0)))) + grain;
  return vec4f(select(y, to_linear(max(y, vec3f(0.0))), S.give.w > 0.5), 1.0);
}

// Metres to what a pixel shows. `q`: what `fs_pre` wrote.
fn depth_of(q: vec4f) -> f32 {
  if q.w == 1.0 && q.z == 1.0 { return 1e5; }
  return max((exp2((floor(q.z * 255.0 + 0.5) + q.w) / 255.0 * 20.0) - 1.0) / 8.0, 1e-3);
}
// Signed radius in pixels of what a pixel shows, negative in front of the focus.
fn blur_of(q: vec4f) -> f32 {
  return clamp((S.lens.y - 1.0 / depth_of(q)) * S.lens.x, -S.lens.z, S.lens.z);
}
fn inside(p: vec2i, t: vec2u) -> vec2i { return clamp(p, vec2i(0), vec2i(t) - 1); }

// The way of the camera while the shutter is open: what it passes is blurred along that way, by its depth.
const SQUARE = 16;
// How far in pixels what is `z` metres away moves until the shutter closes.
fn move_of(p: vec2f, z: f32, size: vec2f) -> vec2f {
  let s = (p / size * 2.0 - 1.0) * vec2f(1.0, -1.0);
  let v = vec4f(s * S.seen.xy * z, z, 1.0);
  let to = vec3f(dot(S.way[0], v), dot(S.way[1], v), dot(S.way[2], v));
  let m = (to.xy / (max(to.z, 0.02) * S.seen.zw) - s) * 0.5 * size * vec2f(1.0, -1.0);
  return m * min(1.0, 0.04 * size.x / max(length(m), 1e-6));
}
// The fastest around a square of the picture.
@fragment fn fs_hurry(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let size = textureDimensions(b);
  let at = vec2i(p.xy) * SQUARE;
  var most = vec2f(0.0);
  for (var y = 2 - SQUARE; y < 2 * SQUARE; y += 4) {
    for (var x = 2 - SQUARE; x < 2 * SQUARE; x += 4) {
      let q = inside(at + vec2i(x, y), size);
      let m = move_of(vec2f(q) + 0.5, depth_of(textureLoad(b, q, 0)), vec2f(size));
      if dot(m, m) > dot(most, most) { most = m; }
    }
  }
  return vec4f(most, 0.0, 1.0);
}
@fragment fn fs_sweep(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let at = vec2i(p.xy);
  let size = vec2f(textureDimensions(a));
  let way = textureLoad(c, at / SQUARE, 0).xy;
  let long = length(way);
  let mine = textureLoad(a, at, 0);
  if long < 0.5 { return mine; }
  let depth = depth_of(textureLoad(b, at, 0));
  let own = length(move_of(p.xy, depth, size));
  let taps = i32(clamp(ceil(long * 0.7), 2.0, 12.0));
  // Neighbours look at other places, or copies of an edge would show.
  let shift = fract(52.98 * fract(dot(p.xy, vec2f(0.0671, 0.00584)))) - 0.5;
  var sum = vec4f(light(mine.rgb), 1.0) / max(own, 1.0);
  for (var k = -taps; k <= taps; k++) {
    if k == 0 { continue; }
    let part = (f32(k) + shift) / (f32(taps) + 0.5);
    let to = p.xy + way * part;
    if any(to < vec2f(0.0)) || any(to >= size) { continue; }
    let off = abs(part) * long;
    let z = depth_of(textureLoad(b, vec2i(to), 0));
    let speed = length(move_of(to, z, size));
    // What is in front counts when it moves far enough to be here, what is behind when this pixel moves so far.
    let front = saturate((depth - z) / (0.02 * depth) + 0.5);
    let w = front * saturate(speed - off + 1.0) / max(speed, 1.0) + (1.0 - front) * saturate(own - off + 1.0) / max(own, 1.0);
    sum += vec4f(light(textureLoad(a, vec2i(to), 0).rgb), 1.0) * w;
  }
  let x = sum.rgb / sum.a;
  return vec4f(x / (1.0 + max(x.r, max(x.g, x.b))), 1.0);
}

// Half as large: light, and the blur in pixels of this size. What is sharp does not run into what is not.
@fragment fn fs_halve(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let at = vec2i(p.xy) * 2;
  let size = textureDimensions(a);
  var sum = vec4f(0.0);
  var total = 0.0;
  var front = 0.0;
  for (var i = 0; i < 4; i++) {
    let q = inside(at + vec2i(i & 1, i >> 1u), size);
    let r = blur_of(textureLoad(b, q, 0));
    let w = min(abs(r), 4.0) + 0.02;
    sum += vec4f(light(textureLoad(a, q, 0).rgb), r) * w;
    total += w;
    front = min(front, r);
  }
  let m = sum / total;
  return vec4f(m.rgb, select(m.a, front, front < -1.0) * 0.5);
}
// Rounds small bright things a little, so that the samples of `fs_gather` do not miss them.
@fragment fn fs_soften(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let size = textureDimensions(a);
  let mid = textureLoad(a, inside(vec2i(p.xy), size), 0);
  let step = min(abs(mid.a) * 0.13, 3.5);
  if step < 0.5 { return mid; }
  var sum = mid.rgb;
  var total = 1.0;
  for (var i = 0; i < 8; i++) {
    let t = f32(i) * 0.7854;
    let s = textureSampleLevel(a, smooth_s, (p.xy + vec2f(cos(t), sin(t)) * step) / vec2f(size), 0.0);
    let w = saturate(1.0 - abs(s.a - mid.a) / (0.25 * abs(mid.a) + 0.5));
    sum += s.rgb * w;
    total += w;
  }
  return vec4f(sum / total, mid.a);
}
const TILE = 12;
// The largest blur in front of the focus around a tile: it reaches over what is sharp.
@fragment fn fs_near(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let size = textureDimensions(a);
  let at = vec2i(p.xy) * TILE;
  var most = 0.0;
  for (var y = -2 * TILE; y < 3 * TILE; y += 2) {
    for (var x = -2 * TILE; x < 3 * TILE; x += 2) {
      let r = -textureLoad(a, inside(at + vec2i(x, y), size), 0).a;
      let off = length(vec2f(max(vec2i(-x, -y), vec2i(x, y) - TILE)));
      if r > most && r + f32(TILE) > off { most = r; }
    }
  }
  return vec4f(most);
}
struct Layers { @location(0) far: vec4f, @location(1) near: vec4f }
const TAPS = 56;
// Every sample gives its light to the disc that it is blurred to. What is behind the focus never runs over what
// is in front of it: no bright or dark halo round a sharp thing.
@fragment fn fs_gather(@builtin(position) p: vec4f) -> Layers {
  let size = vec2f(textureDimensions(a));
  let mid = textureLoad(a, vec2i(p.xy), 0);
  let tiles = vec2f(textureDimensions(b)) * f32(TILE);
  let front = textureSampleLevel(b, smooth_s, p.xy / tiles, 0.0).r;
  let reach = max(abs(mid.a), front);
  var o: Layers;
  o.far = vec4f(mid.rgb, 1.0);
  o.near = vec4f(0.0);
  if reach < 0.4 { return o; }
  let behind = max(mid.a, 0.0);
  var far = vec4f(mid.rgb, 1.0) * (0.02 + select(0.0, 1.0 / max(behind * behind, 1.0), mid.a >= 0.0));
  var near = vec4f(0.0);
  for (var i = 0; i < TAPS; i++) {
    let r = sqrt((f32(i) + 0.5) / f32(TAPS)) * reach;
    let t = f32(i) * 2.3999632 + S.give.y;
    let s = textureSampleLevel(a, smooth_s, (p.xy + vec2f(cos(t), sin(t)) * r) / size, 0.0);
    let f = min(s.a, behind);
    far += vec4f(s.rgb, 1.0) * (saturate(f - r + 0.75) * step(0.0, s.a) / max(f * f, 1.0));
    let n = -s.a;
    near += vec4f(s.rgb, 1.0) * (saturate(n - r + 0.75) * step(0.25, n) / max(n * n, 1.0));
  }
  o.far = vec4f(far.rgb / far.a, 1.0);
  let cover = saturate(near.a * reach * reach / f32(TAPS) * 1.1);
  o.near = vec4f(near.rgb / max(near.a, 1e-6) * cover, cover);
  return o;
}
fn give(x: vec3f, p: vec2f) -> vec4f {
  if S.give.z > 0.5 { return show(x, p); }
  return vec4f(x * S.give.x, S.give.x);
}
// The sharp picture and the two blurred ones.
@fragment fn fs_join(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let at = vec2i(p.xy);
  let size = textureDimensions(a);
  var x = light(textureLoad(a, at, 0).rgb);
  // An edge is as smooth as in the sharp picture: the pixels beside it tell where it is.
  var soft = 0.0;
  for (var i = 0; i < 5; i++) {
    let q = at + vec2i(select(0, i * 2 - 1, i < 2), select(0, i * 2 - 5, i == 2 || i == 3));
    soft += smoothstep(0.6, 2.2, blur_of(textureLoad(b, inside(q, size), 0)));
  }
  let uv = p.xy / vec2f(size);
  x = mix(x, textureSampleLevel(c, smooth_s, uv, 0.0).rgb, soft / 5.0);
  let n = textureSampleLevel(d, smooth_s, uv, 0.0);
  let own = smoothstep(0.6, 2.2, -blur_of(textureLoad(b, at, 0)));
  // Inside of what is near the light is all its own.
  let k = max(n.a, own * step(1e-3, n.a));
  x = mix(x, n.rgb / max(n.a, 1e-3), k);
  return give(x, p.xy);
}
@fragment fn fs_keep(@builtin(position) p: vec4f) -> @location(0) vec4f {
  return give(light(textureLoad(a, vec2i(p.xy), 0).rgb), p.xy);
}

fn four(p: vec2f, by: f32) -> vec3f {
  let px = 1.0 / vec2f(textureDimensions(a));
  var sum = vec3f(0.0);
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i & 1) - 0.5, f32(i >> 1u) - 0.5) * 2.0 * by;
    sum += textureSampleLevel(a, smooth_s, (p + o) * px, 0.0).rgb;
  }
  return sum * 0.25;
}
// What is brighter than white.
@fragment fn fs_bright(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let x = min(four(p.xy * 2.0, 0.5), vec3f(BRIGHTEST));
  let peak = max(x.r, max(x.g, x.b));
  let over = max(peak - 0.9, 0.0);
  return vec4f(x * (over * over / (over + 0.6) / max(peak, 1e-4)), 1.0);
}
@fragment fn fs_down(@builtin(position) p: vec4f) -> @location(0) vec4f {
  return vec4f(four(p.xy * 2.0, 1.0), 1.0);
}
@fragment fn fs_up(@builtin(position) p: vec4f) -> @location(0) vec4f {
  return vec4f(four(p.xy * 0.5, 0.75), 1.0);
}
@fragment fn fs_show(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let glow = textureSampleLevel(b, smooth_s, p.xy / vec2f(textureDimensions(a)), 0.0).rgb;
  return show(textureLoad(a, vec2i(p.xy), 0).rgb + glow * S.glow.x, p.xy);
}
