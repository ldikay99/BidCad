// What happens where the rays arrived: light is gathered, looks at the lights are asked for, and the
// path goes on or ends. One step of `World::path` for every path at once.

/// Three rows a triangle: normals of the corners and its lamp, then the corners in the pattern.
@group(0) @binding(2) var<storage, read> tris: array<vec4u>;
@group(0) @binding(3) var<storage, read> skins: array<vec4u>;
@group(0) @binding(4) var<storage, read_write> paths: array<vec4u>;
@group(0) @binding(5) var<storage, read_write> looks: array<vec4u>;
@group(0) @binding(6) var<storage, read_write> queue: array<u32>;
@group(0) @binding(7) var<storage, read_write> counters: Counters;
const CACHE_BINDING = 8u;

const SKIN_ROWS = 3u;
const NONE = 0xffffffffu;
const MAX_PASSES = 64u;
const CALM_ALPHA = 0.10;
const FIRST_LOOKS = 4.0;
const LATER_LOOKS = 1.0;
const FAINT = 0.03;
const GROUND_HAZE = 900.0;
/// Surfaces rougher than this find bare lamps only by looking at them.
const ROUGH_ALPHA = 0.06;

var<private> light: vec3f;
var<private> gains: vec3u;

fn add_light(c: vec3f, bounced: bool) {
  let top = select(S.limits.x, S.limits.y, bounced);
  let l = top3(c);
  if (l < FAR && low3(c) >= 0.0) { light += select(c, c * (top / l), l > top); }
}

struct Place { p: vec3f, ng: vec3f, ns: vec3f, uv: vec2f, tu: vec3f, tv: vec3f, grow: vec2f, relief: bool, mat: u32, lamp: u32, frame: u32, edge: f32 }

fn place_on_ground(p: vec3f) -> Place {
  let up = vec3f(0.0, 0.0, 1.0);
  return Place(p, up, up, p.xy + S.shift.xy, vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), vec2f(1.0), true, u32(S.ground.y), NONE, NONE, 1e3);
}
fn place_on_triangle(i: u32, u: f32, v: f32, copy_: u32) -> Place {
  let row = tris[i * 3u];
  let copied = COPIES && copy_ != NONE;
  var a = bitcast<vec3f>(row.xyz);
  var e1 = bitcast<vec3f>(tris[i * 3u + 1u].xyz);
  var e2 = bitcast<vec3f>(tris[i * 3u + 2u].xyz);
  if (copied) {
    a = copy_across(copy_, 3u, vec4f(a, 1.0));
    e1 = copy_across(copy_, 3u, vec4f(e1, 0.0));
    e2 = copy_across(copy_, 3u, vec4f(e2, 0.0));
  }
  let s0 = skins[i * SKIN_ROWS];
  let s1 = bitcast<vec4f>(skins[i * SKIN_ROWS + 1u]);
  let s2 = bitcast<vec4f>(skins[i * SKIN_ROWS + 2u]);
  var at: Place;
  at.p = a + e1 * u + e2 * v;
  at.ng = unit_or(cross(e1, e2), vec3f(0.0, 0.0, 1.0));
  // Mirrored objects keep their outside outside.
  if (copied && copy_larger(copy_) < 0.0) { at.ng = -at.ng; }
  let w = 1.0 - u - v;
  var n0 = unpack_dir(s0.x);
  var n1 = unpack_dir(s0.y);
  var n2 = unpack_dir(s0.z);
  if (copied) {
    n0 = unit_or(copy_normal(copy_, n0), vec3f(0.0));
    n1 = unit_or(copy_normal(copy_, n1), vec3f(0.0));
    n2 = unit_or(copy_normal(copy_, n2), vec3f(0.0));
  }
  at.ns = unit_or(n0 * w + n1 * u + n2 * v, at.ng);
  if (dot(at.ns, at.ng) < 0.0) { at.ns = -at.ns; }
  at.uv = s1.xy * w + s1.zw * u + s2.xy * v;
  let d1 = s1.zw - s1.xy;
  let d2 = s2.xy - s1.xy;
  let det = d1.x * d2.y - d2.x * d1.y;
  if (abs(det) > 1e-14) {
    let du = (e1 * d2.y - e2 * d1.y) / det;
    let dv = (e2 * d1.x - e1 * d2.x) / det;
    at.relief = len2(du) > 1e-12 && len2(dv) > 1e-12;
    at.tu = unit_or(du, vec3f(0.0));
    at.tv = unit_or(dv, vec3f(0.0));
    at.grow = vec2f(length(du), length(dv));
  }
  at.mat = row.w;
  at.lamp = s0.w;
  if (copied) {
    let part = copy_part(copy_, row.w);
    at.mat = (row.w & ~MATERIAL) | part.x;
    at.lamp = part.y;
  }
  if (LIVING) {
    let own = skins[i * SKIN_ROWS + 2u].zw;
    at.frame = own.x;
    if (copied) { at.frame = tris[copy_ + 6u].y; }
    at.edge = 1e3;
    if (own.y != NONE) {
      let d = min(abs(T[own.y] * w + T[own.y + 1u] * u + T[own.y + 2u] * v), vec4f(1e3));
      at.edge = min(min(d.x, d.y), min(d.z, d.w));
      // What is as far as this is nowhere.
      if (copied && at.edge < 999.0) { at.edge *= abs(copy_larger(copy_)); }
    }
  }
  return at;
}

/// Ask for a look at a light: what it brings is added next round, where `kind` keeps it.
fn look_at(kind: u32, o: vec3f, d: vec3f, dist: f32, rule: u32, slot: u32, c: vec3f, bounced: bool) {
  let i = atomicAdd(&counters.looks, 1u);
  let top = select(S.limits.x, S.limits.y, bounced);
  let l = top3(c);
  let light_ = select(c, c * (top / l), l > top);
  looks[i * LOOK_ROWS] = vec4u(bitcast<vec3u>(o), bitcast<u32>(dist));
  looks[i * LOOK_ROWS + 1u] = vec4u(bitcast<vec3u>(d), rule);
  looks[i * LOOK_ROWS + 2u] = vec4u(bitcast<vec3u>(light_), slot * 4u + kind);
}

struct Asker { p: vec3f, ng: vec3f, n: vec3f, frosted: bool, bounced: bool, through: vec3f, slot: u32 }

/// Looking at what adds little is left to chance, and counts for more when done.
fn ask(kind: u32, a: Asker, d: vec3f, dist: f32, rule: u32, c0: vec3f) {
  let c = a.through * c0;
  let most = top3(c);
  if (!(most > 0.0 && most < FAR) || !(a.frosted || dot(d, a.ng) > 0.0)) { return; }
  let faint = S.limits.z * FAINT;
  var k = 1.0;
  if (most < faint) {
    if (one() * faint >= most) { return; }
    k = faint / most;
  }
  look_at(kind, leave(a.p, a.ng, d), d, dist, rule, a.slot, c * k, a.bounced);
}

struct Left { lamps: f32, panes: f32, chance: vec2f }

/// The chance that lamp `i` is chosen from `p`.
fn lamp_chance(i: u32, p: vec3f, n: vec3f, sum: f32) -> f32 {
  let blind = T[S.at_a.y + i * LAMP_ROWS + 5u].w;
  if (!(sum > 0.0)) { return blind; }
  let row = S.cells_n.w + cell_row(p);
  let many = u32(T[row].z);
  var near = 0.0;
  for (var k = 0u; k < many; k++) {
    let e = u32(T[row + 1u + k / 4u][k % 4u]);
    if ((e & ITEM) == i) {
      near = lamp_worth(i, p, n) * f32(e >> 11u) / 8191.0;
      break;
    }
  }
  return (1.0 - BLIND) * near / sum + BLIND * blind;
}

/// Light straight from the sun, one lamp and the sky behind one window.
fn direct(b: ptr<function, Bsdf>, a: Asker, rough: bool) -> Left {
  // The sun; one of them when there are several.
  let suns = S.count.z;
  if (suns > 0u) {
    var i = 0u;
    if (suns > 1u) { i = min(u32(one() * f32(suns)), suns - 1u); }
    let s0 = T[S.at_b.w + i * 2u];
    let s1 = T[S.at_b.w + i * 2u + 1u].xyz;
    let r = pair();
    let down = r.y * s0.w;
    let s = sqrt(max(down * (2.0 - down), 0.0));
    let d = unit_or(to_world(frame(s0.xyz), vec3f(s * cos(TAU * r.x), s * sin(TAU * r.x), 1.0 - down)), s0.xyz);
    let e = eval_bsdf(b, d);
    let pdf = 1.0 / (TAU * s0.w);
    ask(0u, a, d, FAR, 0u, e.xyz * s1 * (weigh(pdf, e.w) * f32(suns) / (1.0 - 0.5 * s0.w)));
  }
  let toward = select(a.n, vec3f(0.0), a.frosted);
  let cell = S.cells_n.w + cell_row(a.p);
  let head = T[cell];
  // Walk over what matters here once, keeping one of each kind with the chance of its worth.
  var lamps = 0.0;
  var lamp = NONE;
  var lamp_near = 0.0;
  let r_lamp = one();
  var u = r_lamp;
  if (r_lamp < BLIND) { u = r_lamp / BLIND; } else { u = (r_lamp - BLIND) / (1.0 - BLIND); }
  let u_blind = u;
  let many = u32(head.z);
  for (var k = 0u; k < many; k++) {
    let e = u32(T[cell + 1u + k / 4u][k % 4u]);
    let w = lamp_worth(e & ITEM, a.p, toward) * f32(e >> 11u) / 8191.0;
    if (!(w > 0.0)) { continue; }
    lamps += w;
    let share = w / lamps;
    if (u < share) {
      lamp = e & ITEM;
      lamp_near = w;
      u = u / share;
    } else {
      u = (u - share) / (1.0 - share);
    }
  }
  var panes = 0.0;
  var pane = NONE;
  var pane_near = 0.0;
  let r_pane = one();
  var q = select((r_pane - BLIND) / (1.0 - BLIND), r_pane / BLIND, r_pane < BLIND);
  let q_blind = q;
  let some = u32(head.w);
  for (var k = 0u; k < some; k++) {
    let e = u32(T[cell + 7u + k / 4u][k % 4u]);
    let w = pane_worth(e & ITEM, a.p, toward) * f32(e >> 11u) / 8191.0;
    if (!(w > 0.0)) { continue; }
    panes += w;
    let share = w / panes;
    if (q < share) {
      pane = e & ITEM;
      pane_near = w;
      q = q / share;
    } else {
      q = (q - share) / (1.0 - share);
    }
  }
  // How often each: by the light they are likely to bring, compared with the open sky and the sun,
  // which are found without them.
  let w = panes * S.sky_side.z;
  var sunlight = 0.0;
  if (suns > 0u) { sunlight = lum(T[S.at_b.w + 1u].xyz) * max(dot(T[S.at_b.w].xyz, a.n), 0.0); }
  let all = lamps + w + 0.5 * (head.x * S.sky_side.z * PI + head.y * sunlight);
  let in_all = select(FIRST_LOOKS, LATER_LOOKS, a.bounced);
  let share = select(vec2f(0.5), vec2f(lamps, w) / all, all > 0.0);
  var chance = clamp(share * in_all, vec2f(0.1), vec2f(1.0));
  let coin = pair();
  if (S.count.x > 0u) {
    if (coin.x < chance.x) {
      if (r_lamp < BLIND || lamps <= 0.0) {
        // Blindly: by power alone, over all of them.
        var lo = 0u;
        var hi = S.count.x - 1u;
        while (lo < hi) {
          let mid = (lo + hi) / 2u;
          if (T[S.at_a.y + mid * LAMP_ROWS + 4u].w <= u_blind) { lo = mid + 1u; } else { hi = mid; }
        }
        lamp = lo;
        lamp_near = 0.0;
        for (var k = 0u; k < many; k++) {
          let e = u32(T[cell + 1u + k / 4u][k % 4u]);
          if ((e & ITEM) == lamp) { lamp_near = lamp_worth(lamp, a.p, toward) * f32(e >> 11u) / 8191.0; }
        }
        u = one();
      }
      let l = lamp_at(lamp);
      let way = way_to(l, a.p, u, pair());
      if (way.pdf > 0.0) {
        let near = select(1.0, BLIND, lamps > 0.0) * l.blind + select(0.0, (1.0 - BLIND) * lamp_near / lamps, lamps > 0.0);
        let density = way.pdf * near * chance.x;
        let e = eval_bsdf(b, way.dir);
        let share_ = select(weigh(density, e.w), 1.0, rough && l.kind != GLOW);
        var bright = way.light;
        if (LIVING && l.kind == GLOW && l.inner > 0.0) { bright *= beat(u32(l.outer), u32(l.inner)); }
        ask(1u, a, way.dir, way.dist * 0.9999 - 1e-4, SKIP_EMISSIVE, e.xyz * bright * (share_ / density));
      }
    }
  } else {
    chance.x = 0.0;
  }
  if (S.count.y > 0u) {
    if (coin.y < chance.y) {
      if (r_pane < BLIND || panes <= 0.0) {
        pane = 0u;
        var left = q_blind;
        for (var k = 0u; k < S.count.y; k++) {
          pane = k;
          left -= pane_blind(k);
          if (left < 0.0) { break; }
        }
      }
      let d = pane_way(pane, a.p, pair());
      if (d.w > 0.0) {
        let e = eval_bsdf(b, d.xyz);
        let density = panes_density(a.p, toward, panes, d.xyz) * chance.y;
        if (density > 1e-6 && top3(e.xyz) > 0.0) {
          ask(2u, a, d.xyz, FAR, SOLID_BLOCKS, e.xyz * sky(d.xyz) * (weigh(density, e.w) / density));
        }
      }
    }
  } else {
    chance.y = 0.0;
  }
  return Left(lamps, panes, chance);
}

/// Density of choosing direction `d` over all panes it crosses.
fn panes_density(p: vec3f, n: vec3f, sum: f32, d: vec3f) -> f32 {
  var out = 0.0;
  let row = S.cells_n.w + cell_row(p) + 7u;
  let some = u32(T[row - 7u].w);
  for (var i = 0u; i < S.count.y; i++) {
    let x = pane_density(i, p, d);
    if (x <= 0.0) { continue; }
    var chance = pane_blind(i);
    if (sum > 0.0) {
      chance *= BLIND;
      for (var k = 0u; k < some; k++) {
        let e = u32(T[row + k / 4u][k % 4u]);
        if ((e & ITEM) == i) { chance += (1.0 - BLIND) * pane_worth(i, p, n) * f32(e >> 11u) / 8191.0 / sum; }
      }
    }
    out += chance * x;
  }
  return out;
}

fn pattern_of(m: u32) -> Pat {
  let a = material_row(m, 6u);
  let b = material_row(m, 7u);
  let c = material_row(m, 5u);
  return Pat(a.xyz, b.xyz, vec2f(a.w, b.w), unpack_period(c.w, vec2f(a.w, b.w)));
}
/// Repeats of the pattern along u and v, packed as `u * 256 + v`.
fn unpack_period(x: f32, size: vec2f) -> vec2f { return size * vec2f(floor(x / 256.0), x - 256.0 * floor(x / 256.0)); }

fn layer_row(at: u32, row: u32) -> vec4f { return T[at + row]; }
/// Pictures are kept after the triangles.
fn layer_word(i: u32) -> u32 { return skins[i / 4u][i % 4u]; }
fn layer_texel(image: u32, size: vec2u, uv: vec2f, level: f32) -> vec4f { return px_texel(image * 4u, size, uv, level); }
fn sincos_turn(x: f32) -> vec2f {
  let a = (x - floor(x)) * TAU;
  return vec2f(sin(a), cos(a));
}
/// Where layers are asked for: see `World::spot`.
fn spot_at(at: Place, n: vec3f, eye: vec3f, size: f32) -> Spot {
  var s: Spot;
  s.world = at.p + S.place.xyz;
  s.object = s.world;
  s.axis_x = vec3f(1.0, 0.0, 0.0);
  s.axis_y = vec3f(0.0, 1.0, 0.0);
  s.axis_z = vec3f(0.0, 0.0, 1.0);
  if (at.frame != NONE) {
    let x = T[at.frame];
    let y = T[at.frame + 1u];
    let z = T[at.frame + 2u];
    s.axis_x = x.xyz;
    s.axis_y = y.xyz;
    s.axis_z = z.xyz;
    s.object = vec3f(dot(at.p, x.xyz) + x.w, dot(at.p, y.xyz) + y.w, dot(at.p, z.xyz) + z.w);
  }
  s.n = n;
  s.uv = at.uv;
  s.tu = at.tu;
  s.tv = at.tv;
  s.grow = at.grow;
  s.eye = eye;
  s.edge = at.edge;
  s.ground = at.p.z - S.place.w;
  s.size = size;
  s.time = S.ground.w;
  return s;
}
/// How bright a pulsing lamp is now, of its full light; `at` is the row of its layers.
fn beat(at: u32, count: u32) -> f32 {
  var k = 1.0;
  for (var i = 0u; i < count; i++) {
    let r0 = T[at + i * LY_ROWS];
    if ((u32(r0.w) & 31u) == 17u) { k *= 1.0 - r0.x * (0.5 - 0.5 * sincos_turn(S.ground.w * T[at + i * LY_ROWS + 2u].w).y); }
  }
  return k;
}
/// One of the layers makes its light a sign or a screen.
fn is_sign(at: u32, count: u32) -> bool {
  for (var i = 0u; i < count; i++) {
    let kind = u32(T[at + i * LY_ROWS].w) & 31u;
    if (kind == 17u || kind == 18u || kind == 20u || kind == 21u) { return true; }
  }
  return false;
}
/// The colour of a thin film turns with the angle.
fn pearly_hue(c: f32) -> vec3f {
  let turn = 1.35 * clamp(c, 0.0, 1.0);
  return 0.55 + 0.45 * vec3f(sincos_turn(turn).y, sincos_turn(turn + 0.33).y, sincos_turn(turn + 0.67).y);
}

@compute @workgroup_size(64)
fn shade(@builtin(global_invocation_id) id: vec3u, @builtin(num_workgroups) groups: vec3u) {
  let slots = S.run.z;
  let n_ = id.x;
  if (n_ >= atomicLoad(&counters.alive)) { return; }
  let flip = atomicLoad(&counters.flip);
  let slot = queue[flip * slots + n_];
  let at_ = slot * ROWS;
  let r0 = paths[at_];
  let r1 = paths[at_ + 1u];
  let r2 = paths[at_ + 2u];
  let r3 = paths[at_ + 3u];
  let r4 = paths[at_ + 4u];
  let r5 = paths[at_ + 5u];
  var r6 = paths[at_ + 6u];
  let hit = paths[at_ + 8u];
  var o = bitcast<vec3f>(r0.xyz);
  var d = bitcast<vec3f>(r1.xyz);
  var flags = r0.w;
  let pdf = bitcast<f32>(r1.w);
  var through = bitcast<vec3f>(r2.xyz);
  var travelled = bitcast<f32>(r2.w);
  light = bitcast<vec3f>(r3.xyz) + unpack_color(r6.x) + unpack_color(r6.y) + unpack_color(r6.z);
  let r7 = paths[at_ + 7u];
  rng_start(r7.z & 0xffffu, r7.z >> 16u, r3.w >> 16u, S.image.z, r3.w & 0xffffu);
  let from_p = bitcast<vec3f>(r4.xyz);
  let from_n = unpack_dir(r4.w);
  let from_sum = bitcast<vec2f>(r5.xy);
  let from_chance = unpack2x16unorm(r5.z);
  var water = r5.w;
  let bounces = flags & BOUNCES;
  let bounced = bounces > 1u;
  let from_ = (flags & FROM) != 0u;
  let matte = (flags & MATTE) != 0u;
  let dist0 = bitcast<f32>(hit.x);
  let on_ground = hit.y == NONE && dist0 < FAR;

  // Everything that ends the path leaves the loop.
  var alive = false;
  var next_r4 = r4;
  var next_r5 = r5;
  var next_pdf = pdf;
  var guide = vec2u(r6.w, r7.x);
  var guide_depth = r7.y;
  loop {
    if ((flags & (CAMERA | WIDE)) == 0u && S.count.w > 0u && !((flags & BENT) != 0u && matte)) {
      bare_lamps(o, d, dist0, from_, from_p, from_n, from_sum.x, from_chance.x, pdf, through, bounced);
    }
    if (water != 0u && dist0 < FAR) { through *= exp(-material_row(water - 1u, 5u).xyz * dist0); }
    if (dist0 >= FAR) {
      var w = 1.0;
      if (from_ && S.count.y > 0u) { w = weigh(pdf, panes_density(from_p, from_n, from_sum.y, d) * from_chance.y); }
      add_light(through * sky(d) * w, bounced);
      for (var i = 0u; i < S.count.z; i++) {
        let s0 = T[S.at_b.w + i * 2u];
        if (len2(d - s0.xyz) > 2.0 * s0.w) { continue; }
        let sun_pdf = 1.0 / (TAU * s0.w);
        var k = 1.0;
        // Sunlight focused by mirrors and glass is left out: only bright specks ever find it.
        if (from_) { k = weigh(pdf, sun_pdf / f32(S.count.z)); } else if (matte) { k = 0.0; }
        add_light(through * T[S.at_b.w + i * 2u + 1u].xyz * (k * sun_pdf / (1.0 - 0.5 * s0.w)), bounced);
      }
      if ((flags & GUIDED) == 0u) { guide = vec2u(pack_color(vec3f(1.0)), pack_dir(vec3f(0.0))); guide_depth = bitcast<u32>(1e4); }
      break;
    }
    var at: Place;
    if (on_ground) { at = place_on_ground(o + d * dist0); }
    else {
      var copy_ = NONE;
      if (COPIES) { copy_ = paths[at_ + 9u].w; }
      if (COPIES && copy_ != NONE && (copy_ & CUT) != 0u) {
        // The edge of what is being built shines, and nothing goes on from there.
        add_light(through * bitcast<vec3f>(tris[(copy_ & ~CUT) + 7u].yzw), bounced);
        if ((flags & GUIDED) == 0u) { guide = vec2u(pack_color(vec3f(1.0)), pack_dir(vec3f(0.0, 0.0, 1.0))); guide_depth = bitcast<u32>(travelled + dist0); }
        break;
      }
      at = place_on_triangle(hit.y, bitcast<f32>(hit.z), bitcast<f32>(hit.w), copy_);
    }
    let m0 = material_row(at.mat, 0u);
    let m1 = material_row(at.mat, 1u);
    let m2 = material_row(at.mat, 2u);
    let m3 = material_row(at.mat, 3u);
    let kind = u32(m2.z);
    travelled += dist0;
    if (on_ground) {
      let haze = 1.0 - exp(-dist0 / GROUND_HAZE);
      add_light(through * sky(unit_or(vec3f(d.xy, 0.0), vec3f(1.0, 0.0, 0.0))) * haze, bounced);
      through *= 1.0 - haze;
    }
    // Partly there: the ray goes on as if nothing were in the way.
    if (m1.y < 1.0 && one() >= m1.y) {
      flags += PASS_ONE;
      o = leave(at.p, at.ng, d);
      alive = (flags & PASSES) / PASS_ONE <= MAX_PASSES;
      break;
    }
    let front = dot(at.ng, d) < 0.0;
    let ng = select(-at.ng, at.ng, front);
    let ns = select(-at.ns, at.ns, front);
    // How much of the surface one pixel covers; bounced light sees no fine relief.
    let size = travelled * S.right.w * select(4.0, 0.7, bounces == 0u);
    let slant = size / max(abs(dot(ng, d)), 0.02);
    let thin = (at.mat & (PANE | SHEET)) != 0u;
    // The pattern at the point, and the normal tilted by its relief. Seen through matte light, only
    // the average colour matters; too far to make out, too.
    var color = m0.xyz;
    var rough = m0.w;
    var n = ns;
    let is_pattern = (kind & 15u) != 0u;
    if (!matte && is_pattern) {
      let blur = clamp((min(slant / max(slant + 0.06 * m3.w, 1e-6), 1.0) - 0.5) * 3.0, 0.0, 1.0);
      if (blur < 1.0) {
        let p = pattern_of(at.mat);
        let bump = material_row(at.mat, 4u).w;
        let e = clamp(size, 0.00015, 0.5);
        let relief = at.relief && bounces == 0u && bump > 0.0;
        // One loop, so that the many patterns are in the program only once.
        var h = vec3f(0.0);
        let natural = (kind & 32u) != 0u;
        var far = vec2f(1.0);
        for (var k = 0u; k < 5u; k++) {
          var q = at.uv;
          if (k == 1u || k == 2u) {
            if (!relief) { continue; }
            q += select(vec2f(0.0, e), vec2f(e, 0.0), k == 1u);
          } else if (k > 2u) {
            // Lawns and gravel reach far: larger, turned copies of the pattern hide its repeats.
            if (!natural) { break; }
            q = vec2f(at.uv.x * 0.169 + at.uv.y * 0.127, at.uv.y * 0.169 - at.uv.x * 0.127) * select(0.213, 1.0, k == 3u);
          }
          let s = pattern(kind & 15u, p, q, m2.y, bump);
          if (k == 0u) {
            color = mix(s.color, m0.xyz, blur);
            rough = mix(s.rough, m0.w, blur);
          }
          if (k < 3u) { h[k] = s.height; } else { far[k - 3u] = lum(s.color) / max(lum(m0.xyz), 1e-4); }
        }
        if (relief) {
          let g = clamp((h.yz - h.x) / e, vec2f(-2.0), vec2f(2.0));
          var tilt = at.tu * g.x + at.tv * g.y;
          tilt -= n * dot(tilt, n);
          n = unit_or(n - tilt, n);
        }
        if (natural) { color *= clamp(1.0 + (0.25 * far.x + 0.20 * far.y - 0.45) / (1.0 + slant), 0.5, 1.6); }
      }
    }
    var metallic = m1.x;
    var coat = m2.x;
    var live = Live(n, COAT_ALPHA, 0.0, 0.0, 1.0, at.tu);
    var film = 0.0;
    var cover = 0.0;
    var glow = vec3f(1.0);
    var iris = 0.0;
    if (LIVING && m2.w > 0.5) {
      let m8 = material_row(at.mat, 8u);
      let m9 = material_row(at.mat, 9u);
      live.sheen = m8.y;
      live.thin = m8.w;
      iris = m9.x;
      var turn = m8.z;
      var coat_rough = m8.x;
      let count = u32(m9.z);
      if (count > 0u) {
        var b: Surf;
        b.color = color;
        b.roughness = rough;
        b.metallic = metallic;
        b.coat = coat;
        b.coat_roughness = coat_rough;
        b.anisotropy = turn;
        b.glow = glow;
        b = dress(b, spot_at(at, ns, d, select(sqrt(size * slant), LY_FAR, matte)), u32(m9.y), count);
        color = b.color;
        rough = b.roughness;
        metallic = b.metallic;
        coat = b.coat;
        coat_rough = b.coat_roughness;
        turn = b.anisotropy;
        film = b.film;
        cover = b.cover;
        // The picture on a lamp is for the eye: what it lights gets its mean.
        if (!from_) { glow = b.glow; }
        if ((at.mat & EMISSIVE) != 0u) {
          glow *= beat(u32(m9.y), count);
          if (!from_ && is_sign(u32(m9.y), count)) { glow *= ly_eyed(m3.xyz * glow); }
        }
        n = unit_or(n - (b.tilt - ns * dot(b.tilt, ns)), ns);
        live.coat_n = n;
        let own = b.film_tilt - ns * dot(b.film_tilt, ns);
        if (film > 0.0 || top3(abs(own)) > 0.0) { live.coat_n = unit_or(mix(n, unit_or(ns - own, ns), film), ns); }
      }
      live.coat_alpha = coat_alpha_of(coat_rough);
      if (at.relief) { live.stretch = stretch_of(turn); }
      live.thin *= 1.0 - cover;
      let facing = -dot(live.coat_n, d);
      if (facing < 0.02) { live.coat_n = unit_or(live.coat_n - d * (0.02 - facing), ng); }
    }
    if ((at.mat & EMISSIVE) != 0u) {
      var w = 1.0;
      if (from_) {
        w = 1.0;
        if (at.lamp != NONE) {
          let c = max(abs(dot(at.ng, d)), 1e-6);
          let area = T[S.at_a.y + at.lamp * LAMP_ROWS + 1u].w;
          w = weigh(pdf, len2(at.p - from_p) / (area * c) * lamp_chance(at.lamp, from_p, from_n, from_sum.x) * from_chance.x);
        }
      } else if ((flags & BENT) != 0u && matte) {
        w = 0.0;
      }
      add_light(through * m3.xyz * glow * w, bounced);
    }
    var glass = (at.mat & SEE_THROUGH) != 0u && m1.z > 0.0 && (m1.z >= 1.0 || one() < m1.z);
    // Dust and snow on glass are not glass.
    if (LIVING && glass && cover > 0.0 && one() < cover) { glass = false; }
    // Never seen from behind.
    let facing = -dot(n, d);
    if (facing < 0.02) { n = unit_or(n - d * (0.02 - facing), ng); }
    let clear = m2.y < 0.22;
    let tint1 = material_row(at.mat, 4u).xyz;
    let tint = select(tint1, tint1 * tint1, (at.mat & SHEET) != 0u);
    var new_flags = flags & ~(CAMERA | FROM | WIDE);
    if (glass && thin && clear) {
      var r = fresnel(dot(ng, d), m1.w);
      if ((at.mat & SHEET) != 0u) { r = 2.0 * r / (1.0 + r); }
      // A pane that mirrors more than it lets through is what is seen.
      if (r > 0.5 && (flags & GUIDED) == 0u) { guide = vec2u(pack_color(vec3f(1.0)), pack_dir(n)); guide_depth = bitcast<u32>(travelled); flags |= GUIDED; new_flags |= GUIDED; }
      if (one() >= r) {
        flags += PASS_ONE;
        through *= tint;
        o = leave(at.p, at.ng, d);
        // A drop on the glass is a lens.
        if (LIVING && film > 0.0) { d = unit_or(d + (live.coat_n - ns) * 0.45, d); }
        alive = (flags & PASSES) / PASS_ONE <= MAX_PASSES;
        break;
      }
      // A pane seen by its reflection only: what is behind it, when another sample finds that, tells pixels apart.
      if ((flags & GUIDED) == 0u) { guide = vec2u(pack_color(vec3f(1.0)), pack_dir(n)); guide_depth = bitcast<u32>(-travelled); new_flags |= GUIDED; }
      d = unit_or(d - n * (2.0 * dot(d, n)), ng);
      if (dot(d, ng) <= 0.0) { break; }
      flags = new_flags;
    } else if (glass && !thin) {
      if ((flags & GUIDED) == 0u) { guide = vec2u(pack_color(vec3f(1.0)), pack_dir(n)); guide_depth = bitcast<u32>(travelled); new_flags |= GUIDED; }
      let u = one();
      let r = pair();
      var h = n;
      if (m2.y >= 0.04) {
        let f = frame(n);
        h = to_world(f, visible_normal(to_local(f, -d), max(m2.y * m2.y, 1e-3), r));
      }
      let eta = select(1.0 / m1.w, m1.w, front);
      let k = 1.0 / eta;
      // Light a rough facet would send to the wrong side leaves as from a smooth one.
      var turned = vec3f(0.0);
      var mirrored = false;
      var ok = false;
      for (var i = 0; i < 2 && !ok; i++) {
        if (i == 1) { h = n; }
        let c = -dot(d, h);
        if (u < fresnel(c, eta)) {
          turned = d + h * (2.0 * c);
          mirrored = true;
          ok = dot(turned, ng) > 0.0;
        } else {
          turned = d * k + h * (k * c - sqrt(max(1.0 - k * k * (1.0 - c * c), 0.0)));
          mirrored = false;
          ok = dot(turned, ng) < 0.0;
        }
      }
      if (!ok) { break; }
      d = unit_or(turned, d);
      if (!mirrored) {
        // Light is denser inside.
        through *= tint1 * (k * k);
        if ((kind & 16u) != 0u) { water = select(0u, (at.mat & MATERIAL) + 1u, front); }
        new_flags |= BENT;
      }
      flags = new_flags;
    } else {
      let frosted = glass && thin;
      var metal = color;
      if (LIVING && iris > 0.0) {
        // Part of the surface reflects as a metal of that colour.
        metal = mix(color, pearly_hue(-dot(n, d)), select(1.0, iris * 0.75, metallic > 0.0));
        metallic += (1.0 - metallic) * 0.45 * iris;
      }
      var b = make_bsdf(n, -d, select(color, tint, frosted), frosted, metal, metallic, rough, m1.w, coat, select(0.0, CALM_ALPHA, matte), live);
      // Light comes from the other side as well.
      let both = frosted || (LIVING && b.pass_ > 0.0);
      // (A lamp has the colour GLOW of `guide.wgsl`.)
      if ((flags & GUIDED) == 0u) { guide = vec2u(pack_color(select(min(b.albedo, vec3f(1.0)), vec3f(2.0), lum(m3.xyz) > 2.0 * S.limits.z)), pack_dir(n)); guide_depth = bitcast<u32>(travelled); new_flags |= GUIDED; }
      if (S.run.w != 0u && matte && !both && metallic < 0.5) {
        let side = cell_side(at.p);
        // Close by, the light changes too fast for cells.
        if (dist0 > side) {
          let cell = cell_of(at.p, n, side, pair());
          if (cell != NO_CELL) {
            let known = cell_light(cell);
            let white = through * max(b.albedo, vec3f(0.02));
            if (known.w >= f32(TRUSTED) && one() >= max(f32(TRUSTED) / known.w, REFRESH)) {
              add_light(white * known.xyz / S.up.w, bounced);
              break;
            }
            if ((flags & TEACHES) == 0u) {
              paths[at_ + 9u] = vec4u(pack_color(light * S.up.w), pack_color(white * 1024.0), cell, 0u);
              light = vec3f(0.0);
              new_flags |= TEACHES;
            }
          }
        }
      }
      let wide = b.alpha > ROUGH_ALPHA && (b.coat <= 0.0 || b.coat_alpha > ROUGH_ALPHA);
      let left = direct(&b, Asker(at.p, ng, n, both, bounces > 0u, through, slot), wide);
      if (bounces >= S.image.w) { break; }
      let w = sample_bsdf(&b, one(), pair());
      if (w.pdf <= 0.0 || (!both && dot(w.dir, ng) <= 0.0)) { break; }
      through *= w.weight;
      d = unit_or(w.dir, n);
      next_pdf = w.pdf;
      next_r4 = vec4u(bitcast<vec3u>(at.p), pack_dir(select(n, vec3f(0.0), both)));
      next_r5 = vec4u(bitcast<vec2u>(vec2f(left.lamps, left.panes)), pack2x16unorm(left.chance), 0u);
      flags = (new_flags | FROM) & ~BENT;
      if (wide) { flags |= WIDE; }
      if (w.wide) { flags |= MATTE; }
    }
    flags += 1u;
    if (bounces + 1u > S.image.w + 8u) { break; }
    if (bounces + 1u > 1u) {
      // Paths that carry little end sooner; the others stand in for them.
      let keep = clamp(top3(through) * 1.15, 0.0, 0.95);
      if (!(keep > 0.0) || one() >= keep) { break; }
      through /= keep;
    }
    o = leave(at.p, at.ng, d);
    alive = true;
    break;
  }
  alive = alive && len2(o) < FAR && len2(d) > 0.5;
  paths[at_] = vec4u(bitcast<vec3u>(o), flags);
  paths[at_ + 1u] = vec4u(bitcast<vec3u>(d), bitcast<u32>(next_pdf));
  paths[at_ + 2u] = vec4u(bitcast<vec3u>(through), bitcast<u32>(travelled));
  paths[at_ + 3u] = vec4u(bitcast<vec3u>(light), (r3.w & 0xffff0000u) | rng_dim);
  paths[at_ + 4u] = next_r4;
  paths[at_ + 5u] = vec4u(next_r5.xyz, water);
  paths[at_ + 6u] = vec4u(0u, 0u, 0u, guide.x);
  paths[at_ + 7u] = vec4u(guide.y, guide_depth, r7.z, 0u);
  if (alive) {
    queue[(1u - flip) * slots + atomicAdd(&counters.next, 1u)] = slot;
  } else {
    queue[2u * slots + atomicAdd(&counters.ended, 1u)] = slot;
  }
}

/// Lamps that have no surface in the scene, crossed by chance.
fn bare_lamps(o: vec3f, d: vec3f, tmax: f32, from_: bool, p: vec3f, n: vec3f, sum: f32, chance: f32, pdf: f32, through: vec3f, bounced: bool) {
  // They come first in the list.
  for (var i = 0u; i < S.count.w; i++) {
    let a = T[S.at_a.y + i * LAMP_ROWS];
    let to = a.xyz - o;
    let along = dot(to, d);
    let off = len2(to) - along * along;
    if (along < -a.w || off > 1.01 * a.w * a.w + 1e-4) { continue; }
    let l = lamp_at(i);
    var c = vec3f(0.0);
    var density = 0.0;
    if (l.kind == BALL) {
      let h2 = a.w * a.w - len2(to - d * along);
      if (h2 <= 0.0) { continue; }
      let t = along - sqrt(h2);
      if (!(t > 1e-4 && t < tmax)) { continue; }
      c = ball_color(l, -d);
      let sin2 = a.w * a.w / max(len2(a.xyz - p), 1e-12);
      if (sin2 < 1.0) { density = (1.0 + sqrt(1.0 - sin2)) / (TAU * sin2); }
    } else {
      let q = dot(d, l.axis);
      if (q > -1e-6) { continue; }
      let t = dot(to, l.axis) / q;
      if (!(t > 1e-4 && t < tmax)) { continue; }
      let r = d * t - to;
      if (abs(dot(r, l.u)) > len2(l.u) || abs(dot(r, l.v)) > len2(l.v)) { continue; }
      c = l.light;
      density = len2(o + d * t - p) / (l.area * max(-q, 1e-6));
    }
    if (top3(c) <= 0.0) { continue; }
    var w = 1.0;
    if (from_) { w = weigh(pdf, density * lamp_chance(i, p, n, sum) * chance); }
    add_light(through * c * w, bounced);
  }
}
