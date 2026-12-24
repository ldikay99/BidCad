// Which lamps and windows each part of the scene sees, found with a few rays from each cell.

@group(0) @binding(4) var<storage, read_write> cells: array<vec4f>;

const RAYS = 6u;
/// What a lamp that no ray reached still counts: it may be seen through a gap.
const UNSEEN = 0.03;

var<private> best: array<vec2f, LAMP_SLOTS>; // worth, number and share seen

fn keep(slots: u32, have: ptr<function, u32>, worth: f32, item: u32) {
  if (*have < slots) {
    best[*have] = vec2f(worth, f32(item));
    *have += 1u;
    return;
  }
  var low = 0u;
  for (var i = 1u; i < slots; i++) { if (best[i].x < best[low].x) { low = i; } }
  if (best[low].x < worth) { best[low] = vec2f(worth, f32(item)); }
}

fn seen_item(i: u32, share: f32) -> u32 { return i | (u32(8191.0 * mix(UNSEEN, 1.0, clamp(share, 0.0, 1.0))) << 11u); }

/// The cells `region.x` to `region.y`.
@compute @workgroup_size(64)
fn see(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
  let number = S.region.x + id.x;
  if (number >= S.region.y) { return; }
  let n = S.cells_n;
  let side = S.cells_low.w;
  let low = S.cells_low.xyz + vec3f(f32(number % n.x), f32((number / n.x) % n.y), f32(number / (n.x * n.y))) * side;
  let center = low + side * 0.5;
  let half_ = side * 0.87;
  let row = number * CELL_ROWS;
  let out = id.x * CELL_ROWS;

  var total = 0.0;
  for (var i = 0u; i < S.count.x; i++) {
    let a = T[S.at_a.y + i * LAMP_ROWS];
    let d = max(max(length(a.xyz - center) - half_, 0.5 * half_), a.w);
    total += T[S.at_a.y + i * LAMP_ROWS + 2u].y / (d * d);
  }
  // Next to a cell of a city there are hundreds of lamps, and most of the work here goes into them: with
  // so many to choose from it matters less how well each one is known.
  var rays = RAYS;
  if (COPIES) {
    var many = 0u;
    for (var i = 0u; i < S.count.x; i++) {
      let a = T[S.at_a.y + i * LAMP_ROWS];
      let d = max(max(length(a.xyz - center) - half_, 0.5 * half_), a.w);
      if (T[S.at_a.y + i * LAMP_ROWS + 2u].y / (d * d) > 0.01 * total) { many += 1u; }
    }
    if (many > 2u * LAMP_SLOTS) { rays = 2u; }
  }
  var lamps = 0u;
  for (var i = 0u; i < S.count.x; i++) {
    let l = lamp_at(i);
    let d = max(max(length(l.center - center) - half_, 0.5 * half_), l.radius);
    let w = l.power / (d * d);
    if (!(w > 0.01 * total)) { continue; }
    var seen = 0.0;
    for (var k = 0u; k < rays; k++) {
      rng_start(number, 0x51edu, k, 0u, 0u);
      let r = pair();
      let p = low + vec3f(r, one()) * side;
      let way = way_to(l, p, one(), pair());
      if (way.pdf > 0.0 && top3(way.light) > 0.0) {
        seen += min(lum(passes(p, way.dir, way.dist * 0.9999 - 1e-4, SKIP_EMISSIVE, lane)), 1.0) / f32(rays);
      }
    }
    keep(LAMP_SLOTS, &lamps, w * mix(UNSEEN, 1.0, seen), seen_item(i, seen));
  }
  for (var r = 0u; r < LAMP_SLOTS / 4u; r++) {
    var v = vec4f(0.0);
    for (var k = 0u; k < 4u; k++) { if (r * 4u + k < lamps) { v[k] = best[r * 4u + k].y; } }
    cells[out + 1u + r] = v;
  }
  var panes = 0u;
  for (var i = 0u; i < S.count.y; i++) {
    let c = T[S.at_a.z + i * PANE_ROWS].xyz;
    let area = 4.0 * length(T[S.at_a.z + i * PANE_ROWS + 1u].xyz) * length(T[S.at_a.z + i * PANE_ROWS + 2u].xyz);
    let d = max(length(c - center) - half_, 0.5 * half_);
    var seen = 0.0;
    for (var k = 0u; k < RAYS; k++) {
      rng_start(number, 0x51edu, k, 0u, 0u);
      let r = pair();
      let p = low + vec3f(r, one()) * side;
      let way = pane_way(i, p, pair());
      if (way.w > 0.0) { seen += min(lum(passes(p, way.xyz, FAR, SOLID_BLOCKS, lane)), 1.0) / f32(RAYS); }
    }
    keep(PANE_SLOTS, &panes, area / max(d * d, area) * mix(UNSEEN, 1.0, seen), seen_item(i, seen));
  }
  for (var r = 0u; r < PANE_SLOTS / 4u; r++) {
    var v = vec4f(0.0);
    for (var k = 0u; k < 4u; k++) { if (r * 4u + k < panes) { v[k] = best[r * 4u + k].y; } }
    cells[out + 7u + r] = v;
  }
  var open = 0.0;
  var sunny = 0.0;
  for (var k = 0u; k < RAYS; k++) {
    rng_start(number, 0x51edu, k, 0u, 0u);
    let r = pair();
    let p = low + vec3f(r, one()) * side;
    let q = pair();
    let s = sqrt(q.y);
    let up = vec3f(s * cos(TAU * q.x), s * sin(TAU * q.x), sqrt(max(1.0 - q.y, 1e-7)));
    open += min(lum(passes(p, up, FAR, SOLID_BLOCKS, lane)), 1.0) / f32(RAYS);
    if (S.count.z > 0u) { sunny += min(lum(passes(p, T[S.at_b.w].xyz, FAR, SOLID_BLOCKS, lane)), 1.0) / f32(RAYS); }
  }
  cells[out] = vec4f(open, sunny, f32(lamps), f32(panes));
}
