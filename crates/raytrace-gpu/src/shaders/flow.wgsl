// The course of the work: paths begin, end and give their place to the next sample.
//
// Samples are given out over the picture, one of every pixel after the other, and a place whose path
// ended takes the next. So all places stay busy until the picture is through, and paths that lie side
// by side in the queue begin side by side in the picture, which is what cards are fast with. Two
// samples of one pixel are a whole picture apart and hardly ever end in the same step; in small
// pictures there are fewer places than pixels (`places` in the driver).

@group(0) @binding(2) var<storage, read_write> paths: array<vec4u>;
@group(0) @binding(3) var<storage, read_write> queue: array<u32>;
@group(0) @binding(4) var<storage, read_write> counters: Counters;
/// The picture, one row a pixel in each: average light and squared brightness; what it is of.
@group(0) @binding(5) var<storage, read_write> film: array<vec4f>;
@group(0) @binding(6) var<storage, read_write> guides: array<vec4u>;

const CACHE_BINDING = 7u;
/// One word for every square of 8 x 8 pixels: 1 when it needs no more samples.
@group(0) @binding(8) var<storage, read_write> settled: array<u32>;

/// Spread a uniform number over the neighbouring pixels, less and less likely further out.
fn tent(u: f32) -> f32 {
  let w = 0.75;
  if (u < 0.5) { return w * (sqrt(2.0 * u) - 1.0); }
  return w * (1.0 - sqrt(max(2.0 - 2.0 * u, 0.0)));
}

/// The pixels are taken in squares of 8, so that neighbours in the queue see neighbouring things.
/// Returns x, y and the sample; x is NO_PIXEL when all are taken.
const NO_PIXEL = 0xffffffffu;
fn next_pixel() -> vec3u {
  let across = (S.region.z + 7u) / 8u;
  let down = (S.region.w + 7u) / 8u;
  let turn = across * down * 64u;
  // Squares at the borders reach over the edge, and others are done: their places are skipped.
  for (var tries = 0u; tries < 4096u; tries++) {
    let n = atomicAdd(&counters.pixels, 1u);
    let sample = S.run.x + n / turn;
    if (sample >= S.run.y) { break; }
    let k = n % turn;
    let tile = k / 64u;
    let q = vec2u(tile % across, tile / across) * 8u + vec2u(k % 8u, (k / 8u) % 8u);
    if (all(q < S.region.zw) && settled[tile] == 0u) { return vec3u(S.region.xy + q, sample); }
  }
  return vec3u(NO_PIXEL, 0u, 0u);
}

fn camera_path(slot: u32, pixel: vec2u, index: u32) {
  rng_start(pixel.x, pixel.y, index, S.image.z, 0u);
  let r = pair();
  let at_ = select(0.5 + vec2f(tent(r.x), tent(r.y)), S.lens.zw, S.lens.z > 0.0);
  let u = (f32(pixel.x) + at_.x) / f32(S.image.x);
  let v = (f32(pixel.y) + at_.y) / f32(S.image.y);
  var off = S.right.xyz * (2.0 * u - 1.0) + S.up.xyz * (1.0 - 2.0 * v);
  var o = S.eye.xyz;
  var d = S.ahead.xyz;
  if (S.way[0].w > 0.5) {
    // A moment of the time the shutter is open.
    let t = 2.0 * one() - 1.0;
    o += S.way[0].xyz * t;
    d += S.way[3].xyz * t;
    off += (S.way[1].xyz * (2.0 * u - 1.0) + S.way[2].xyz * (1.0 - 2.0 * v)) * t;
  }
  if (S.eye.w > 0.5) { o += off; } else if (S.lens.x > 0.0) {
    // From a point of the opening to where the ray through its middle is sharp.
    let q = pair();
    let r = S.lens.x * sqrt(q.x);
    let from_ = normalize(S.right.xyz) * (r * cos(TAU * q.y)) + normalize(S.up.xyz) * (r * sin(TAU * q.y));
    d = normalize((d + off) * S.lens.y - from_);
    o += from_;
  } else { d = normalize(d + off); }
  let at = slot * ROWS;
  let one_ = bitcast<u32>(1.0);
  paths[at] = vec4u(bitcast<vec3u>(o), CAMERA);
  paths[at + 1u] = vec4u(bitcast<vec3u>(d), 0u);
  paths[at + 2u] = vec4u(one_, one_, one_, 0u);
  paths[at + 3u] = vec4u(0u, 0u, 0u, (index << 16u) | rng_dim);
  paths[at + 4u] = vec4u(0u);
  paths[at + 5u] = vec4u(0u);
  paths[at + 6u] = vec4u(0u);
  paths[at + 7u] = vec4u(0u, 0u, pixel.x | (pixel.y << 16u), 0u);
}

/// Give a place its next path; false when there is no more work.
fn take(slot: u32) -> bool {
  let pixel = next_pixel();
  if (pixel.x == NO_PIXEL) { return false; }
  camera_path(slot, pixel.xy, pixel.z);
  return true;
}

/// More places join those that are at work.
@compute @workgroup_size(64)
fn start(@builtin(global_invocation_id) id: vec3u) {
  let slot = atomicAdd(&counters.places, 1u);
  if (slot >= S.run.z || !take(slot)) { return; }
  queue[atomicLoad(&counters.flip) * S.run.z + atomicAdd(&counters.alive, 1u)] = slot;
}

/// A sample joins its pixel.
fn hand_over(pixel: vec2u, light: vec4f, albedo: vec3f, depth: f32, normal: vec3f) {
  let at = pixel.y * S.image.x + pixel.x;
  let g = unpack_guide(guides[at]);
  let n = g.count + 1.0;
  let k = 1.0 / n;
  film[at] = mix(film[at], light, k);
  // Reflections in a pane are light on what is behind it. They must not look like another surface: which of
  // the first samples are reflected is chance, and noise is not smoothed across surfaces.
  let stand_in = bitcast<f32>(guides[at].x) < 0.0;
  if (depth < 0.0 && g.count > 0.0) {
    guides[at].w = (guides[at].w & 0xffffu) | (u32(min(n, 65535.0)) << 16u);
  } else if (depth < 0.0 || stand_in) {
    guides[at] = pack_guide(Guide(n, depth, albedo, normal), 0.5);
  } else {
    guides[at] = pack_guide(Guide(n, mix(g.depth, depth, k), mix(g.albedo, albedo, k), mix(g.normal, normal, k)), fract(n * 0.618034 + f32(pixel.x) * 0.754878 + f32(pixel.y) * 0.569840));
  }
}

@compute @workgroup_size(64)
fn begin(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= atomicLoad(&counters.ended)) { return; }
  let slot = queue[2u * S.run.z + id.x];
  let at = slot * ROWS;
  let r3 = paths[at + 3u];
  let r6 = paths[at + 6u];
  let r7 = paths[at + 7u];
  let light = bitcast<vec3f>(r3.xyz) + unpack_color(r6.x) + unpack_color(r6.y) + unpack_color(r6.z);
  var c = clamp(light * S.up.w, vec3f(0.0), vec3f(65536.0));
  if ((paths[at].w & TEACHES) != 0u) {
    let r9 = paths[at + 9u];
    let white = unpack_color(r9.y) / 1024.0;
    rng_start(slot, r9.z, r3.w, S.image.z, 0u);
    if (low3(white) > 1e-7) { teach_cell(r9.z, c / white, one()); }
    c += unpack_color(r9.x);
  }
  let l = min(lum(c), 1000.0);
  hand_over(vec2u(r7.z & 0xffffu, r7.z >> 16u), vec4f(c, l * l), unpack_color(r6.w), clamp(bitcast<f32>(r7.y), -1e4, 1e4), unpack_dir(r7.x));
  if (take(slot)) { queue[(1u - atomicLoad(&counters.flip)) * S.run.z + atomicAdd(&counters.next, 1u)] = slot; }
}

/// Find the squares whose tones are certain, by the same rule as `Film::noise` on the processor.
@compute @workgroup_size(64)
fn settle(@builtin(global_invocation_id) id: vec3u) {
  let across = (S.region.z + 7u) / 8u;
  let down = (S.region.w + 7u) / 8u;
  if (id.x >= across * down || settled[id.x] != 0u) { return; }
  let low = vec2u(id.x % across, id.x / across) * 8u;
  let high = min(low + 8u, S.region.zw);
  var sum = 0.0;
  var count = 0.0;
  for (var y = low.y; y < high.y; y++) {
    for (var x = low.x; x < high.x; x++) {
      let at = (S.region.y + y) * S.image.x + S.region.x + x;
      let n = f32(guides[at].w >> 16u);
      if (n < 2.0) { return; }
      let f = film[at];
      let mean = lum(f.xyz);
      // Of the mean; and as much as the tone x / (1 + x) changes with it.
      let slope = 1.0 / ((1.0 + mean) * (1.0 + mean));
      sum += max(f.w - mean * mean, 0.0) / (n - 1.0) * slope * slope;
      count += 1.0;
    }
  }
  if (sum < count * S.limits.w * S.limits.w) { settled[id.x] = 1u; }
}
