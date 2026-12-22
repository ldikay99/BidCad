// Light remembered in space. After its first matte scattering a path arrives at places where many paths
// came before; what those found is kept in a table of small cells, and later paths take the average
// instead of searching on. Shorter paths, less noise, and it stays valid when the camera moves.
//
// A cell is a cube of space and a direction the surface faces. Its place in the table is a hash of
// both; a second hash tells whether it is the one that was meant.

@group(0) @binding(CACHE_BINDING) var<storage, read_write> cache: array<atomic<u32>>;

/// Words of a cell: who it is, red, green, blue, samples.
const CELL_WORDS = 5u;
/// Places tried for a cell.
const TRIES = 8u;
/// Side of the smallest cells, metres, and how much of the distance to the camera a side may be.
const CELL_SIDE = 0.12;
const CELL_REACH = 0.02;
/// Samples before a cell is trusted, and the share of paths that go on finding more afterwards.
const TRUSTED = 32u;
const REFRESH = 0.06;
/// Light is added up in whole numbers of this share of the usual brightness.
const GRAIN = 256.0;
const MOST_LIGHT = 512.0;
const NO_CELL = 0xffffffffu;

fn cell_side(p: vec3f) -> f32 {
  let far = length(p - S.eye.xyz) * CELL_REACH / CELL_SIDE;
  return CELL_SIDE * exp2(ceil(clamp(log2(max(far, 1.0)), 0.0, 10.0)));
}

/// The cell at `p`, made when it is new. `r` moves the point about, so that the borders of cells
/// become noise instead of edges.
fn cell_of(p: vec3f, n: vec3f, side: f32, r: vec2f) -> u32 {
  let f = frame(n);
  let q = p + (f.t * (r.x - 0.5) + f.b * (r.y - 0.5) + n * 0.25) * side;
  let c = bitcast<vec3u>(vec3i(floor(q / side)));
  let d = vec3u(vec3i(round(n * 1.5)) + 2);
  var h = combine(combine(c.x, c.y), c.z);
  h = combine(h, d.x | (d.y << 4u) | (d.z << 8u) | (bitcast<u32>(side) & 0xfffff000u));
  let who = max(mix32(h ^ 0x2545f491u), 1u);
  let cells = arrayLength(&cache) / CELL_WORDS;
  for (var i = 0u; i < TRIES; i++) {
    let at = ((h + i) % cells) * CELL_WORDS;
    var is = atomicLoad(&cache[at]);
    if (is == 0u) {
      let x = atomicCompareExchangeWeak(&cache[at], 0u, who);
      is = select(x.old_value, who, x.exchanged);
    }
    if (is == who) { return at; }
  }
  return NO_CELL;
}

/// The average light leaving a cell, in usual brightnesses, for a white surface; w: samples.
fn cell_light(at: u32) -> vec4f {
  let n = f32(atomicLoad(&cache[at + 4u]));
  let sum = vec3f(f32(atomicLoad(&cache[at + 1u])), f32(atomicLoad(&cache[at + 2u])), f32(atomicLoad(&cache[at + 3u])));
  return vec4f(sum / (GRAIN * max(n, 1.0)), n);
}

fn teach_cell(at: u32, light: vec3f, r: f32) {
  let c = vec3u(clamp(light, vec3f(0.0), vec3f(MOST_LIGHT)) * GRAIN + r);
  // Full: it knows enough.
  if (atomicLoad(&cache[at + 4u]) > 30000u) { return; }
  atomicAdd(&cache[at + 1u], c.x);
  atomicAdd(&cache[at + 2u], c.y);
  atomicAdd(&cache[at + 3u], c.z);
  atomicAdd(&cache[at + 4u], 1u);
}
