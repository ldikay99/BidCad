// How opaque and frosted surfaces scatter light: a matte body under a microfacet reflection, metals,
// and a clear coat over everything (as `bidcad_raytrace::bsdf`).

const MIN_ALPHA = 0.0016;
const COAT_ALPHA = 0.0064;
const COAT_F0 = 0.04;
const ENERGY = 32u;

/// Energy of the reflection for a white mirror: `f0 * x + y` for reflectance `f0`.
fn energy(cos_: f32, alpha: f32) -> vec2f {
  let top = f32(ENERGY - 1u);
  let x = clamp(cos_, 0.0, 1.0) * top;
  let y = min(sqrt(max(alpha, 0.0)), 1.0) * top;
  let i = min(u32(x), ENERGY - 2u);
  let j = min(u32(y), ENERGY - 2u);
  // Each row of the table holds a value and its neighbour.
  let at = S.at_b.x + j * ENERGY + i;
  let q = mix(T[at], T[at + ENERGY], y - f32(j));
  return mix(q.xy, q.zw, x - f32(i));
}
fn schlick(c: f32) -> f32 {
  let m = clamp(1.0 - c, 0.0, 1.0);
  let m2 = m * m;
  return m2 * m2 * m;
}
fn lambda(w: vec3f, a: f32) -> f32 {
  return (sqrt(1.0 + a * a * dot(w.xy, w.xy) / max(w.z * w.z, 1e-12)) - 1.0) * 0.5;
}
fn facets(h: vec3f, a: f32) -> f32 {
  let a2 = a * a;
  let t = dot(h.xy, h.xy) + a2 * h.z * h.z;
  return a2 / (PI * max(t * t, 1e-30));
}
/// A microfacet normal among those seen from `wo`.
fn visible_normal(wo: vec3f, a: f32, r: vec2f) -> vec3f {
  let w = unit_or(vec3f(wo.xy * a, wo.z), vec3f(0.0, 0.0, 1.0));
  let z = (1.0 - r.y) * (1.0 + w.z) - w.z;
  let s = sqrt(max(1.0 - z * z, 0.0));
  let h = vec3f(s * cos(TAU * r.x), s * sin(TAU * r.x), z) + w;
  return unit_or(vec3f(h.xy * a, max(h.z, 1e-6)), vec3f(0.0, 0.0, 1.0));
}
fn cosine_direction(r: vec2f) -> vec3f {
  let s = sqrt(r.y);
  return vec3f(s * cos(TAU * r.x), s * sin(TAU * r.x), sqrt(max(1.0 - r.y, 1e-7)));
}

/// What only living materials have: see `bidcad_raytrace::bsdf::Look`.
struct Live {
  coat_n: vec3f,
  coat_alpha: f32,
  sheen: f32,
  /// Share of the light on the body that shines through.
  thin: f32,
  /// The reflection is this much wider along `grain`.
  stretch: f32,
  grain: vec3f,
}

const SHEEN = 0.95492966; // 6 / (2 pi)
fn sheen_energy(c: f32) -> f32 {
  let m = 1.0 - c;
  let m2 = m * m;
  return 0.036 + m * (0.164 + 0.455 * m) + 0.252 * m2 * m2 * m2 * m2 * m2;
}
fn coat_alpha_of(rough: f32) -> f32 { return select(max(rough * rough, MIN_ALPHA), COAT_ALPHA, abs(rough - 0.08) < 1e-6); }
fn stretch_of(a: f32) -> f32 { return sqrt((1.0 + 0.9 * a) / (1.0 - 0.9 * a)); }
fn frame_along(n: vec3f, t: vec3f) -> Frame {
  let flat_ = t - n * dot(t, n);
  if (!(len2(flat_) >= 1e-8)) { return frame(n); }
  let u = normalize(flat_);
  return Frame(u, cross(n, u), n);
}
/// A direction as a round reflection would have it, and the same for a microfacet normal.
fn wider(w: vec3f, q: f32) -> vec3f { return vec3f(w.x * q, w.y / q, w.z); }
fn narrower(h: vec3f, q: f32) -> vec3f { return vec3f(h.x / q, h.y * q, h.z); }

struct Bsdf {
  f: Frame,
  wo: vec3f,
  /// Colour of the matte body, or of the light a frosted plate lets through.
  body: vec3f,
  frosted: bool,
  f0: vec3f,
  gain: vec3f,
  alpha: f32,
  coat: f32,
  coat_alpha: f32,
  /// Chances of sampling the coat, the reflection and the body.
  p: vec3f,
  albedo: vec3f,
  // Of living materials only:
  /// The coat has a normal of its own: its frame, and `wo` in it.
  film: bool,
  film_f: Frame,
  film_wo: vec3f,
  /// The body's light from behind, and the share of its directions that go there.
  behind: vec3f,
  pass_: f32,
  sheen: vec3f,
  stretch: f32,
}

fn total(f: vec3f, e: vec2f, lost: f32) -> vec3f { return min((f * e.x + e.y) * (1.0 + f * lost), vec3f(1.0)); }

fn make_bsdf(n: vec3f, wo_: vec3f, body: vec3f, frosted: bool, metal: vec3f, metallic: f32, rough: f32, ior: f32, coat: f32, least: f32, live: Live) -> Bsdf {
  var b: Bsdf;
  b.f = frame(n);
  if (LIVING) {
    b.stretch = live.stretch;
    if (live.stretch != 1.0) { b.f = frame_along(n, live.grain); }
  }
  var wo = to_local(b.f, wo_);
  wo.z = max(wo.z, 1e-3);
  b.wo = unit_or(wo, vec3f(0.0, 0.0, 1.0));
  b.alpha = max(max(rough * rough, MIN_ALPHA), least);
  let r = (ior - 1.0) / (ior + 1.0);
  let f0d = r * r;
  b.f0 = mix(vec3f(f0d), metal, metallic);
  var even = b.alpha;
  if (LIVING && b.stretch != 1.0) {
    // See even_alpha in bsdf.rs.
    let most = 1.0 / min(b.alpha, 1.0);
    b.stretch = clamp(b.stretch, 1.0 / most, most);
    let q2 = b.stretch * b.stretch;
    even *= sqrt((q2 + 1.0 / q2) * 0.5) * (1.0 + 0.7 * (b.wo.y * b.wo.y - b.wo.x * b.wo.x) * sign(b.stretch - 1.0) * (1.0 - b.wo.z) / (1.0 + b.wo.z));
  }
  let e = energy(b.wo.z, even);
  let lost = max(1.0 / max(e.x + e.y, 0.05) - 1.0, 0.0);
  let plain = total(vec3f(f0d), e, lost).x;
  let whole = mix(vec3f(plain), total(metal, e, lost), metallic);
  b.coat = coat;
  b.coat_alpha = max(COAT_ALPHA, least);
  var coat_z = b.wo.z;
  if (LIVING) {
    b.coat_alpha = max(live.coat_alpha, least);
    if (coat > 0.0 && any(live.coat_n != n)) {
      b.film = true;
      b.film_f = frame(live.coat_n);
      var to = to_local(b.film_f, wo_);
      to.z = max(to.z, 1e-3);
      b.film_wo = unit_or(to, vec3f(0.0, 0.0, 1.0));
      coat_z = b.film_wo.z;
    }
  }
  var coat_total = 0.0;
  if (coat > 0.0) {
    let c = energy(coat_z, b.coat_alpha);
    coat_total = coat * (COAT_F0 * c.x + c.y);
  }
  let under = 1.0 - coat_total;
  var rest = under * (1.0 - metallic) * (1.0 - plain);
  let inside = rest;
  if (LIVING) { rest *= 1.0 - live.sheen * sheen_energy(b.wo.z); }
  b.gain = whole / max(b.f0 * e.x + e.y, vec3f(1e-4)) * under;
  b.frosted = frosted;
  b.body = body * select(rest, rest / max(e.x + e.y, 0.05), frosted);
  var whole_body = body * rest;
  if (LIVING && !frosted) {
    if (live.sheen > 0.0) {
      b.sheen = sqrt(max(body, vec3f(0.0))) * (live.sheen * inside);
      whole_body += b.sheen * sheen_energy(b.wo.z);
    }
    if (live.thin > 0.0 && top3(b.body) > 0.0) {
      b.pass_ = live.thin;
      b.behind = b.body * live.thin;
      b.body *= 1.0 - live.thin;
    }
  }
  let w = vec3f(coat_total, lum(whole * under), lum(whole_body));
  let sum = w.x + w.y + w.z;
  b.p = select(vec3f(0.0, 0.0, 1.0), w / sum, sum > 0.0);
  b.albedo = whole * under + whole_body + coat_total;
  return b;
}

/// Share of the light from `wi_` (times cosine) sent to the viewer; w: the density of sampling it.
fn eval_bsdf(b: ptr<function, Bsdf>, wi_: vec3f) -> vec4f {
  let wi = to_local((*b).f, wi_);
  let m = vec3f(wi.xy, abs(wi.z));
  if (m.z < 1e-6) { return vec4f(0.0); }
  let wo = (*b).wo;
  let h = unit_or(wo + m, vec3f(0.0, 0.0, 1.0));
  let a = (*b).alpha;
  var h_ = h;
  var so = wo;
  var sm = m;
  if (LIVING) {
    let q = (*b).stretch;
    h_ = narrower(h, q);
    so = wider(wo, q);
    sm = wider(m, q);
  }
  let d = facets(h_, a) / (4.0 * wo.z);
  let lo = lambda(so, a);
  let both = d / (1.0 + lo + lambda(sm, a));
  let seen = d / (1.0 + lo);
  if (wi.z < 0.0) {
    if (LIVING && (*b).pass_ > 0.0) {
      let c = m.z / PI;
      return vec4f((*b).behind * c, (*b).p.z * (*b).pass_ * c);
    }
    if (!(*b).frosted) { return vec4f(0.0); }
    return vec4f((*b).body * both, (*b).p.z * seen);
  }
  let fc = schlick(dot(wo, h));
  var f = ((*b).f0 + (1.0 - (*b).f0) * fc) * (*b).gain * both;
  var pdf = (*b).p.y * seen;
  if (LIVING && (*b).film) {
    let fm = to_local((*b).film_f, wi_);
    if (fm.z > 1e-6) {
      let ca = (*b).coat_alpha;
      let fo = (*b).film_wo;
      let fh = unit_or(fo + fm, vec3f(0.0, 0.0, 1.0));
      let cd = facets(fh, ca) / (4.0 * fo.z);
      let cl = lambda(fo, ca);
      f += (*b).coat * (COAT_F0 + (1.0 - COAT_F0) * schlick(dot(fo, fh))) * cd / (1.0 + cl + lambda(fm, ca));
      pdf += (*b).p.x * cd / (1.0 + cl);
    }
  } else if ((*b).coat > 0.0) {
    let ca = (*b).coat_alpha;
    let cd = facets(h, ca) / (4.0 * wo.z);
    let cl = lambda(wo, ca);
    f += (*b).coat * (COAT_F0 + (1.0 - COAT_F0) * fc) * cd / (1.0 + cl + lambda(m, ca));
    pdf += (*b).p.x * cd / (1.0 + cl);
  }
  if (!(*b).frosted) {
    let c = m.z / PI;
    f += (*b).body * c;
    if (LIVING) {
      pdf += (*b).p.z * (1.0 - (*b).pass_) * c;
      let s2 = max(1.0 - h.z * h.z, 0.0);
      f += (*b).sheen * (SHEEN * s2 * s2 * m.z / max(4.0 * (wo.z + m.z - wo.z * m.z), 1e-3));
    } else {
      pdf += (*b).p.z * c;
    }
  }
  return vec4f(f, pdf);
}

struct Scatter {
  dir: vec3f,
  pdf: f32, // 0: none
  weight: vec3f,
  wide: bool,
}
fn sample_bsdf(b: ptr<function, Bsdf>, lobe: f32, r: vec2f) -> Scatter {
  var out = Scatter(vec3f(0.0), 0.0, vec3f(0.0), false);
  let wo = (*b).wo;
  let coat = lobe < (*b).p.x;
  let mirror = lobe < (*b).p.x + (*b).p.y;
  var w: vec3f;
  if (LIVING && coat && (*b).film) {
    let fo = (*b).film_wo;
    let h = visible_normal(fo, (*b).coat_alpha, r);
    w = to_local((*b).f, to_world((*b).film_f, h * (2.0 * dot(fo, h)) - fo));
    if (w.z < 0.0) { return out; }
  } else if (mirror || (*b).frosted) {
    let a = select((*b).alpha, (*b).coat_alpha, coat);
    var h: vec3f;
    if (LIVING && !coat && (*b).stretch != 1.0) {
      // Squeezed to where it is round, and back.
      let q = (*b).stretch;
      h = unit_or(wider(visible_normal(wider(wo, q), a, r), q), vec3f(0.0, 0.0, 1.0));
    } else {
      h = visible_normal(wo, a, r);
    }
    w = h * (2.0 * dot(wo, h)) - wo;
    // Facets that send light to the wrong side lose it; the energy table knows.
    if (w.z < 0.0) { return out; }
    if (!mirror) { w.z = -w.z; }
    out.wide = !mirror || (!coat && (*b).alpha > 0.12);
  } else {
    w = cosine_direction(r);
    out.wide = true;
    // The first part of the numbers for the body says to which side.
    if (LIVING && (lobe - (*b).p.x - (*b).p.y) < (*b).pass_ * (*b).p.z) { w.z = -w.z; }
  }
  out.dir = to_world((*b).f, w);
  let e = eval_bsdf(b, out.dir);
  if (e.w > 1e-9 && top3(e.xyz) > 0.0) {
    out.pdf = e.w;
    out.weight = e.xyz / e.w;
  }
  return out;
}
