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
}

fn total(f: vec3f, e: vec2f, lost: f32) -> vec3f { return min((f * e.x + e.y) * (1.0 + f * lost), vec3f(1.0)); }

fn make_bsdf(n: vec3f, wo_: vec3f, body: vec3f, frosted: bool, metal: vec3f, metallic: f32, rough: f32, ior: f32, coat: f32, least: f32) -> Bsdf {
  var b: Bsdf;
  b.f = frame(n);
  var wo = to_local(b.f, wo_);
  wo.z = max(wo.z, 1e-3);
  b.wo = unit_or(wo, vec3f(0.0, 0.0, 1.0));
  b.alpha = max(max(rough * rough, MIN_ALPHA), least);
  let r = (ior - 1.0) / (ior + 1.0);
  let f0d = r * r;
  b.f0 = mix(vec3f(f0d), metal, metallic);
  let e = energy(b.wo.z, b.alpha);
  let lost = max(1.0 / max(e.x + e.y, 0.05) - 1.0, 0.0);
  let plain = total(vec3f(f0d), e, lost).x;
  let whole = mix(vec3f(plain), total(metal, e, lost), metallic);
  b.coat = coat;
  b.coat_alpha = max(COAT_ALPHA, least);
  var coat_total = 0.0;
  if (coat > 0.0) {
    let c = energy(b.wo.z, b.coat_alpha);
    coat_total = coat * (COAT_F0 * c.x + c.y);
  }
  let under = 1.0 - coat_total;
  let rest = under * (1.0 - metallic) * (1.0 - plain);
  b.gain = whole / max(b.f0 * e.x + e.y, vec3f(1e-4)) * under;
  b.frosted = frosted;
  b.body = body * select(rest, rest / max(e.x + e.y, 0.05), frosted);
  let w = vec3f(coat_total, lum(whole * under), lum(body * rest));
  let sum = w.x + w.y + w.z;
  b.p = select(vec3f(0.0, 0.0, 1.0), w / sum, sum > 0.0);
  b.albedo = whole * under + body * rest + coat_total;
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
  let d = facets(h, a) / (4.0 * wo.z);
  let lo = lambda(wo, a);
  let both = d / (1.0 + lo + lambda(m, a));
  let seen = d / (1.0 + lo);
  if (wi.z < 0.0) {
    if (!(*b).frosted) { return vec4f(0.0); }
    return vec4f((*b).body * both, (*b).p.z * seen);
  }
  let fc = schlick(dot(wo, h));
  var f = ((*b).f0 + (1.0 - (*b).f0) * fc) * (*b).gain * both;
  var pdf = (*b).p.y * seen;
  if ((*b).coat > 0.0) {
    let ca = (*b).coat_alpha;
    let cd = facets(h, ca) / (4.0 * wo.z);
    let cl = lambda(wo, ca);
    f += (*b).coat * (COAT_F0 + (1.0 - COAT_F0) * fc) * cd / (1.0 + cl + lambda(m, ca));
    pdf += (*b).p.x * cd / (1.0 + cl);
  }
  if (!(*b).frosted) {
    let c = m.z / PI;
    f += (*b).body * c;
    pdf += (*b).p.z * c;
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
  if (mirror || (*b).frosted) {
    let h = visible_normal(wo, select((*b).alpha, (*b).coat_alpha, coat), r);
    w = h * (2.0 * dot(wo, h)) - wo;
    // Facets that send light to the wrong side lose it; the energy table knows.
    if (w.z < 0.0) { return out; }
    if (!mirror) { w.z = -w.z; }
    out.wide = !mirror || (!coat && (*b).alpha > 0.12);
  } else {
    w = cosine_direction(r);
    out.wide = true;
  }
  out.dir = to_world((*b).f, w);
  let e = eval_bsdf(b, out.dir);
  if (e.w > 1e-9 && top3(e.xyz) > 0.0) {
    out.pdf = e.w;
    out.weight = e.xyz / e.w;
  }
  return out;
}
