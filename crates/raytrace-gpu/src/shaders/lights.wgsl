// Lamps, glowing surfaces and windows: which to look at from a point, where on it, and how likely.
//
// The space of the model is divided into cells; each knows the lamps and windows that matter there
// and how much of each is seen (`cells.wgsl` finds out). Every other one keeps a small chance.

struct Lamp {
  center: vec3f,
  radius: f32,
  light: vec3f,
  area: f32,
  kind: u32, // 0: ball, 1: rectangle, 2: triangles
  power: f32,
  outer: f32,
  inner: f32,
  axis: vec3f, // the side it shines to
  first: u32,
  u: vec3f,
  tris: u32,
  v: vec3f,
  /// Chance of being chosen blindly, by its power alone.
  blind: f32,
}
// Rows: centre, radius | light, area | kind + 4 * triangles, power, cone | axis, first triangle |
// u, running sum of the blind chances | v, blind chance.
const LAMP_ROWS = 6u;
const BALL = 0u;
const RECT = 1u;
const GLOW = 2u;

fn lamp_at(i: u32) -> Lamp {
  let k = S.at_a.y + i * LAMP_ROWS;
  let a = T[k];
  let b = T[k + 1u];
  let c = T[k + 2u];
  let d = T[k + 3u];
  let e = T[k + 4u];
  let f = T[k + 5u];
  let k_ = u32(c.x);
  return Lamp(a.xyz, a.w, b.xyz, b.w, k_ & 3u, c.y, c.z, c.w, d.xyz, u32(d.w), e.xyz, k_ >> 2u, f.xyz, f.w);
}

/// Roughly the light the lamp sends to `p` with normal `n` (zero: lit from both sides).
fn lamp_worth(i: u32, p: vec3f, n: vec3f) -> f32 {
  let k = S.at_a.y + i * LAMP_ROWS;
  let a = T[k];
  let c = T[k + 2u];
  let axis = T[k + 3u].xyz;
  let kind = u32(c.x) & 3u;
  let to = a.xyz - p;
  let d2 = len2(to);
  let d = max(sqrt(d2), 1e-6);
  let far = d > a.w;
  let spread = min(a.w / d, 1.0);
  var w = c.y * (0.25 / PI) / max(max(d2, a.w * a.w), 1e-6);
  if (far) {
    let facing = dot(to, n) / d + spread;
    if (facing <= 0.0) { return 0.0; }
    w *= clamp(facing, 0.03, 1.0);
  }
  if (kind == RECT) {
    let q = -dot(to, axis) / d;
    if (far) { return w * clamp(q + spread, 0.0, 1.0); }
    return select(w * 0.3, w, q > 0.0);
  }
  if (kind == BALL && c.z > -1.5) {
    if (-dot(to, axis) / d + spread * 1.5 < c.z) { return 0.0; }
  }
  return w;
}

/// Light leaving a ball in direction `d`.
fn ball_color(l: Lamp, d: vec3f) -> vec3f {
  if (l.outer < -1.5) { return l.light; }
  let c = dot(d, l.axis);
  if (c <= l.outer) { return vec3f(0.0); }
  let t = min((c - l.outer) / max(l.inner - l.outer, 1e-6), 1.0);
  return l.light * (t * t * (3.0 - 2.0 * t));
}

struct Way { dir: vec3f, dist: f32, light: vec3f, pdf: f32 }
const NO_WAY = Way(vec3f(0.0), 0.0, vec3f(0.0), 0.0);

/// A way from `p` to a point of the lamp; density per steradian, 0 when there is none.
fn way_to(l: Lamp, p: vec3f, pick: f32, r: vec2f) -> Way {
  if (l.kind == BALL) {
    let to = l.center - p;
    let d2 = len2(to);
    let r2 = l.radius * l.radius;
    if (d2 <= r2 * 1.0001) { return NO_WAY; }
    let sin2 = r2 / d2;
    let cone = sin2 / (1.0 + sqrt(1.0 - sin2));
    let down = r.y * cone;
    let s = sqrt(max(down * (2.0 - down), 0.0));
    let axis = to / sqrt(d2);
    let dir = unit_or(to_world(frame(axis), vec3f(s * cos(TAU * r.x), s * sin(TAU * r.x), 1.0 - down)), axis);
    let along = dot(dir, to);
    let dist = along - sqrt(max(r2 - (d2 - along * along), 0.0));
    return Way(dir, dist, ball_color(l, -dir), 1.0 / (TAU * cone));
  }
  var q = l.center + l.u * (2.0 * r.x - 1.0) + l.v * (2.0 * r.y - 1.0);
  var n = l.axis;
  if (l.kind == GLOW) {
    // The triangle by its share of the surface: rows of corner and running sum.
    var lo = 0u;
    var hi = l.tris - 1u;
    let want = pick * l.area;
    while (lo < hi) {
      let mid = (lo + hi) / 2u;
      if (T[l.first + mid * 3u].w <= want) { lo = mid + 1u; } else { hi = mid; }
    }
    let k = l.first + lo * 3u;
    let a = T[k].xyz;
    let b = T[k + 1u].xyz;
    let c = T[k + 2u].xyz;
    let s = sqrt(r.x);
    q = a * (1.0 - s) + b * (s * (1.0 - r.y)) + c * (s * r.y);
    n = unit_or(cross(b - a, c - a), vec3f(0.0));
  }
  let to = q - p;
  let d2 = len2(to);
  let dist = sqrt(d2);
  let dir = to / max(dist, 1e-9);
  var c = -dot(n, dir);
  if (l.kind == GLOW) { c = abs(c); }
  if (!(dist > 1e-5 && c > 1e-6)) { return NO_WAY; }
  return Way(dir, dist, l.light, d2 / (l.area * c));
}

// Cells: for each a row with the share of sky and sun seen and the numbers of lamps and windows,
// then six rows of lamps and two of windows. An item is a whole number: which in its low 11 bits,
// how much of it is seen above them.
const ITEM = 2047u;
const CELL_ROWS = 9u;
const LAMP_SLOTS = 24u;
const PANE_SLOTS = 8u;
/// How often a lamp is chosen without looking at what the cell sees.
const BLIND = 0.05;

fn cell_row(p: vec3f) -> u32 {
  let last = S.cells_n.x * S.cells_n.y * S.cells_n.z;
  let q = (p - S.cells_low.xyz) / S.cells_low.w;
  // The last cell stands for everything outside.
  if (any(q < vec3f(0.0)) || any(q >= vec3f(S.cells_n.xyz))) { return last * CELL_ROWS; }
  let c = vec3u(q);
  return ((c.z * S.cells_n.y + c.y) * S.cells_n.x + c.x) * CELL_ROWS;
}

/// Where the sky is seen in a pane from `p`: the part above it. x: its half height as a share of the
/// pane's, y: how far its middle moves up along `v`; x is 0 when nothing is left.
fn pane_part(center_z: f32, v: vec3f, p: vec3f) -> vec2f {
  if (S.sky_side.w > 0.5 || v.z < 0.2 * length(v)) { return vec2f(1.0, 0.0); }
  let top = center_z + v.z;
  let k = (top - max(center_z - v.z, p.z)) / (2.0 * v.z);
  return select(vec2f(0.0), vec2f(k, 1.0 - k), k > 0.01);
}
const PANE_ROWS = 4u;

fn pane_worth(i: u32, p: vec3f, n: vec3f) -> f32 {
  let k = S.at_a.z + i * PANE_ROWS;
  let c = T[k].xyz;
  let u = T[k + 1u].xyz;
  let v0 = T[k + 2u].xyz;
  let pn = T[k + 3u].xyz;
  let part = pane_part(c.z, v0, p);
  if (part.x <= 0.0) { return 0.0; }
  let v = v0 * part.x;
  let to = c + v0 * part.y - p;
  let off = abs(dot(to, pn));
  if (off < 0.03) { return 0.0; }
  let area = 4.0 * length(u) * length(v);
  let d = max(length(to), 1e-4);
  let spread = min(sqrt(len2(u) + len2(v)) / d, 1.0);
  let facing = dot(to, n) / d + spread;
  if (facing <= 0.0) { return 0.0; }
  return max(off / d, 0.1 * spread) * area / max(d * d, area) * min(facing, 1.0);
}
fn pane_blind(i: u32) -> f32 { return T[S.at_a.z + i * PANE_ROWS].w; }

/// Direction from `p` to a point of the part of a pane that shows the sky; w: 0 when there is none.
fn pane_way(i: u32, p: vec3f, r: vec2f) -> vec4f {
  let k = S.at_a.z + i * PANE_ROWS;
  let c = T[k].xyz;
  let v = T[k + 2u].xyz;
  let part = pane_part(c.z, v, p);
  let to = c + T[k + 1u].xyz * (2.0 * r.x - 1.0) + v * (part.y + part.x * (2.0 * r.y - 1.0)) - p;
  let d = length(to);
  if (part.x <= 0.0 || d < 1e-4) { return vec4f(0.0); }
  return vec4f(to / d, 1.0);
}
/// Density per steradian of a point of pane `i` in direction `d`; 0 when it is not crossed.
fn pane_density(i: u32, p: vec3f, d: vec3f) -> f32 {
  let k = S.at_a.z + i * PANE_ROWS;
  let c = T[k].xyz;
  let n = T[k + 3u].xyz;
  let cos_ = dot(d, n);
  if (abs(cos_) < 1e-6) { return 0.0; }
  let t = dot(c - p, n) / cos_;
  if (t <= 0.0) { return 0.0; }
  let q = p + d * t - c;
  let u = T[k + 1u].xyz;
  if (abs(dot(q, u)) > len2(u)) { return 0.0; }
  let v = T[k + 2u].xyz;
  let part = pane_part(c.z, v, p);
  if (part.x <= 0.0 || abs(dot(q - v * part.y, v)) > len2(v) * part.x) { return 0.0; }
  return t * t / (4.0 * length(u) * length(v) * part.x * abs(cos_));
}
