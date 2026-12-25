// The walk through the tree of boxes, in software: no card needs hardware for it.
//
// A node has up to four children whose boxes are stored in 8 bits a side, relative to the node's own
// corner: 64 bytes, one cache line. The waiting nodes of each lane stay in workgroup memory.

@group(0) @binding(2) var<storage, read> nodes: array<vec4u>;
/// Three rows a triangle: corner and material, first side and light, second side and object.
@group(0) @binding(3) var<storage, read> tris: array<vec4u>;

// (STACK, the most nodes that wait in this scene, is put in front of this file.)
var<workgroup> stack: array<u32, STACK * 64u>;

const LEAF = 0x80000000u;
const NONE = 0xffffffffu;
/// In a child: the row of a copy (`copies.wgsl`).
const COPY = 0xf0000000u;
/// Among the waiting: the ray leaves the copy.
const BACK = NONE;
const EDGE = 2e-6;
const FAR_BITS = 0x7149f2cau; // of FAR

struct Hit { t: f32, tri: u32, u: f32, v: f32, copy_: u32 }

fn inverse_of(d: vec3f) -> vec3f {
  let s = select(vec3f(-1e-20), vec3f(1e-20), d >= vec3f(0.0));
  return 1.0 / select(d, s, abs(d) < vec3f(1e-20));
}

/// Where the ray enters the four boxes of a node; FAR where it does not.
fn enter(n0: vec4u, n1: vec4u, n2: vec2u, o: vec3f, inv: vec3f, tmax: f32) -> vec4f {
  let e = vec3u(n0.w & 255u, (n0.w >> 8u) & 255u, (n0.w >> 16u) & 255u) << vec3u(23u);
  let k = bitcast<vec3f>(e) * inv * 255.0;
  let b = (bitcast<vec3f>(n0.xyz) - o) * inv;
  let back = inv < vec3f(0.0);
  let lx = unpack4x8unorm(select(n1.x, n1.w, back.x)) * k.x + b.x;
  let hx = unpack4x8unorm(select(n1.w, n1.x, back.x)) * k.x + b.x;
  let ly = unpack4x8unorm(select(n1.y, n2.x, back.y)) * k.y + b.y;
  let hy = unpack4x8unorm(select(n2.x, n1.y, back.y)) * k.y + b.y;
  let lz = unpack4x8unorm(select(n1.z, n2.y, back.z)) * k.z + b.z;
  let hz = unpack4x8unorm(select(n2.y, n1.z, back.z)) * k.z + b.z;
  let near = max(max(lx, ly), max(lz, vec4f(0.0)));
  let far = min(min(hx, hy), min(hz, vec4f(tmax)));
  return select(vec4f(FAR), near, near <= far * 1.000001);
}

/// Distance, u and v where the ray crosses a triangle from either side; FAR for a miss.
fn cross_triangle(i: u32, o: vec3f, d: vec3f, tmax: f32) -> vec3f {
  let a = bitcast<vec3f>(tris[i * 3u].xyz);
  let e1 = bitcast<vec3f>(tris[i * 3u + 1u].xyz);
  let e2 = bitcast<vec3f>(tris[i * 3u + 2u].xyz);
  let p = cross(d, e2);
  let inv = 1.0 / dot(e1, p);
  let s = o - a;
  let u = dot(s, p) * inv;
  let q = cross(s, e1);
  let v = dot(d, q) * inv;
  let t = dot(e2, q) * inv;
  let inside = u >= -EDGE && v >= -EDGE && u + v <= 1.0 + 2.0 * EDGE && t > 0.0 && t < tmax;
  return select(vec3f(FAR, 0.0, 0.0), vec3f(t, u, v), inside);
}

/// The nearest surface before `tmax`, not counting the ground.
fn closest(o: vec3f, d: vec3f, tmax: f32, lane: u32) -> Hit {
  var hit = Hit(tmax, NONE, 0.0, 0.0, NONE);
  let inv = inverse_of(d);
  // The ray as the copy sees it that it is in. Its distances are the same.
  var o_ = o;
  var d_ = d;
  var inv_ = inv;
  var in_ = NONE;
  // The part of the ray that counts there, and whether what it hit first it hit from inside.
  var span = vec2f(0.0, tmax);
  var inside = false;
  var sp = 0u;
  var at = 0u;
  loop {
    if ((at & LEAF) == 0u) {
      let n0 = nodes[at * 4u];
      let n1 = nodes[at * 4u + 1u];
      let n2 = nodes[at * 4u + 2u];
      let kids = nodes[at * 4u + 3u];
      let t = enter(n0, n1, n2.xy, o_, inv_, select(hit.t, min(hit.t, span.y), COPIES));
      // Nearest first: a sorting network over distance and child. (The bits of distances sort like
      // the distances.)
      let bits = bitcast<vec4u>(t);
      var a = vec2u(bits.x, kids.x);
      var b = vec2u(bits.y, kids.y);
      var c = vec2u(bits.z, kids.z);
      var e = vec2u(bits.w, kids.w);
      var x = a;
      let ab = a.x > b.x; a = select(a, b, ab); b = select(b, x, ab);
      x = c;
      let ce = c.x > e.x; c = select(c, e, ce); e = select(e, x, ce);
      x = a;
      let ac = a.x > c.x; a = select(a, c, ac); c = select(c, x, ac);
      x = b;
      let be = b.x > e.x; b = select(b, e, be); e = select(e, x, be);
      x = b;
      let bc = b.x > c.x; b = select(b, c, bc); c = select(c, x, bc);
      if (e.x < FAR_BITS) { stack[sp * 64u + lane] = e.y; sp += 1u; }
      if (c.x < FAR_BITS) { stack[sp * 64u + lane] = c.y; sp += 1u; }
      if (b.x < FAR_BITS) { stack[sp * 64u + lane] = b.y; sp += 1u; }
      if (a.x < FAR_BITS) { at = a.y; continue; }
    } else if (COPIES && at == BACK) {
      // Something solid is cut there: its cut is what is seen.
      if (span.x > 0.0 && hit.copy_ == in_ && inside) { hit.t = span.x; hit.copy_ |= CUT; }
      span = vec2f(0.0, tmax);
      o_ = o;
      d_ = d;
      inv_ = inv;
      in_ = NONE;
    } else if (COPIES && at >= COPY) {
      in_ = at & 0xfffffffu;
      o_ = copy_across(in_, 0u, vec4f(o, 1.0));
      d_ = copy_across(in_, 0u, vec4f(d, 0.0));
      inv_ = inverse_of(d_);
      span = copy_under(in_, o, d, tmax);
      stack[sp * 64u + lane] = BACK;
      sp += 1u;
      at = tris[in_ + 6u].x;
      continue;
    } else {
      let first = at & 0xfffffffu;
      let n = (at >> 28u) & 7u;
      for (var i = first; i <= first + n; i++) {
        let h = cross_triangle(i, o_, d_, hit.t);
        if (h.x < hit.t && (!COPIES || (h.x > span.x && h.x < span.y))) {
          hit = Hit(h.x, i, h.y, h.z, in_);
          if (COPIES) { inside = dot(cross(bitcast<vec3f>(tris[i * 3u + 1u].xyz), bitcast<vec3f>(tris[i * 3u + 2u].xyz)), d_) > 0.0; }
        }
      }
    }
    if (sp == 0u) { break; }
    sp -= 1u;
    at = stack[sp * 64u + lane];
  }
  return hit;
}

/// What a straight look keeps after crossing a surface of a see-through material.
fn dimmed(mat: u32, cos_: f32, solid_blocks: bool) -> vec3f {
  let m1 = material_row(mat, 1u);
  let m2 = material_row(mat, 2u);
  let tint = material_row(mat, 4u).xyz;
  let thin = (mat & (PANE | SHEET)) != 0u;
  var through = vec3f(0.0);
  // Frosted plates scatter: the paths that reach them carry their light.
  if (!((thin && m2.y >= 0.22) || (!thin && solid_blocks))) {
    var f = fresnel(cos_, m1.w);
    through = tint;
    if ((mat & SHEET) != 0u) {
      f = 2.0 * f / (1.0 + f);
      through = tint * tint;
    }
    through *= 1.0 - f;
  }
  return vec3f(1.0 - m1.y) + through * (m1.y * m1.z);
}

/// How much light passes between `o` and `o + d * tmax`, per colour.
fn passes(o: vec3f, d: vec3f, tmax: f32, rule: u32, lane: u32) -> vec3f {
  if (ground_hit(o, d) < tmax) { return vec3f(0.0); }
  var left = vec3f(1.0);
  let inv = inverse_of(d);
  var o_ = o;
  var d_ = d;
  var inv_ = inv;
  var copy_ = NONE;
  var span = vec2f(0.0, tmax);
  var sp = 0u;
  var at = 0u;
  loop {
    if ((at & LEAF) == 0u) {
      let n0 = nodes[at * 4u];
      let n1 = nodes[at * 4u + 1u];
      let n2 = nodes[at * 4u + 2u];
      let kids = nodes[at * 4u + 3u];
      let t = enter(n0, n1, n2.xy, o_, inv_, select(tmax, span.y, COPIES));
      let in_ = t < vec4f(FAR);
      if (in_.w) { stack[sp * 64u + lane] = kids.w; sp += 1u; }
      if (in_.z) { stack[sp * 64u + lane] = kids.z; sp += 1u; }
      if (in_.y) { stack[sp * 64u + lane] = kids.y; sp += 1u; }
      if (in_.x) { at = kids.x; continue; }
    } else if (COPIES && at == BACK) {
      o_ = o;
      d_ = d;
      inv_ = inv;
      copy_ = NONE;
      span = vec2f(0.0, tmax);
    } else if (COPIES && at >= COPY) {
      copy_ = at & 0xfffffffu;
      o_ = copy_across(copy_, 0u, vec4f(o, 1.0));
      d_ = copy_across(copy_, 0u, vec4f(d, 0.0));
      inv_ = inverse_of(d_);
      span = copy_under(copy_, o, d, tmax);
      stack[sp * 64u + lane] = BACK;
      sp += 1u;
      at = tris[copy_ + 6u].x;
      continue;
    } else {
      let first = at & 0xfffffffu;
      let n = (at >> 28u) & 7u;
      for (var i = first; i <= first + n; i++) {
        let h = cross_triangle(i, o_, d_, tmax);
        if (h.x >= tmax || (COPIES && (h.x <= span.x || h.x >= span.y))) { continue; }
        var mat = tris[i * 3u].w;
        if ((rule & SKIP_EMISSIVE) != 0u && (mat & EMISSIVE) != 0u) { continue; }
        if ((mat & SEE_THROUGH) == 0u) { return vec3f(0.0); }
        var n_ = cross(bitcast<vec3f>(tris[i * 3u + 1u].xyz), bitcast<vec3f>(tris[i * 3u + 2u].xyz));
        if (COPIES && copy_ != NONE) {
          mat = (mat & ~MATERIAL) | copy_part(copy_, mat).x;
          n_ = copy_normal(copy_, n_) * sign(copy_larger(copy_));
        }
        left *= dimmed(mat, dot(unit_or(n_, d), d), (rule & SOLID_BLOCKS) != 0u);
        if (top3(left) < 1e-4) { return vec3f(0.0); }
      }
    }
    if (sp == 0u) { break; }
    sp -= 1u;
    at = stack[sp * 64u + lane];
  }
  return left;
}
