// Positions are metres relative to the build origin; depth is reversed (1 near, 0 far).
struct Frame {
  clip: array<vec4f, 4>, // rows, for positions relative to the eye
  sun_clip: array<vec4f, 3>, // rows
  eye: vec4f, // w: 1 perspective, 0 parallel
  right: vec4f, // w: half width (at depth 1 in perspective)
  up: vec4f,
  fwd: vec4f, // w: depth where stored depths start
  size: vec4f, // target px, 1 / target px
  sun_dir: vec4f, // w: 1 when it casts shadows
  sun: vec4f, // w: ambient occlusion strength
  sky: vec4f, // w: exposure
  bounce: vec4f, // w: shadow texel in metres
  top: vec4f, // display colours from here on
  bottom: vec4f,
  ink: vec4f,
  cap: vec4f,
  selected: vec4f,
  hovered: vec4f,
  ground: vec4f, // level, fade radius, cell, fill opacity
  mid: vec4f, // fade centre, drawing origin
  opt: vec4f, // style, edge half width px, edge depth bias, linear output
  cut: vec4f, // plane count, outline px
  planes: array<vec4f, 8>,
}
struct Material {
  color: vec4f, // linear, w: opacity
  emit: vec4f, // linear, w: roughness
  prop: vec4f, // metallic, reflectance, clear coat, textured
  uv: vec4f, // repeats per metre, bump
}
@group(0) @binding(0) var<uniform> f: Frame;
@group(1) @binding(0) var sun_map: texture_depth_2d;
@group(1) @binding(1) var sun_cmp: sampler_comparison;
@group(1) @binding(2) var img: texture_2d<f32>;
@group(1) @binding(3) var img2: texture_2d<f32>;
@group(1) @binding(4) var smooth_s: sampler;
@group(2) @binding(0) var<uniform> m: Material;
@group(2) @binding(1) var base_t: texture_2d<f32>; // sRGB colour, roughness
@group(2) @binding(2) var bump_t: texture_2d<f32>;
@group(2) @binding(3) var tile_s: sampler;

struct Vert {
  @location(0) pos: vec3f,
  @location(1) oct: vec2f,
  @location(2) uv: vec2f,
}
struct Inst {
  @location(3) a: vec4f,
  @location(4) b: vec4f,
  @location(5) c: vec4f,
  @location(6) color: vec4f,
  @location(7) flags: u32, // 1 selected, 2 hovered, 4 mirrored
}
struct V {
  @builtin(position) at: vec4f,
  @location(0) w: vec3f,
  @location(1) n: vec3f,
  @location(2) uv: vec2f,
  @location(3) @interpolate(flat) color: vec4f,
  @location(4) @interpolate(flat) flags: u32,
}

fn unoct(e: vec2f) -> vec3f {
  let z = 1.0 - abs(e.x) - abs(e.y);
  let t = max(-z, 0.0);
  return normalize(vec3f(e.x - select(-t, t, e.x >= 0.0), e.y - select(-t, t, e.y >= 0.0), z));
}
fn oct(n: vec3f) -> vec2f {
  let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
  let q = (1.0 - abs(p.yx)) * select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
  return select(p, q, n.z < 0.0);
}
fn place(i: Inst, p: vec3f) -> vec3f {
  let q = vec4f(p, 1.0);
  return vec3f(dot(i.a, q), dot(i.b, q), dot(i.c, q));
}
fn to_clip(w: vec3f) -> vec4f {
  let q = vec4f(w - f.eye.xyz, 1.0);
  return vec4f(dot(f.clip[0], q), dot(f.clip[1], q), dot(f.clip[2], q), dot(f.clip[3], q));
}
fn to_sun(w: vec3f) -> vec3f {
  let q = vec4f(w, 1.0);
  return vec3f(dot(f.sun_clip[0], q), dot(f.sun_clip[1], q), dot(f.sun_clip[2], q));
}
// Unit vector from a point to the viewer.
fn to_eye(w: vec3f) -> vec3f {
  return normalize(select(-f.fwd.xyz, f.eye.xyz - w, f.eye.w > 0.5));
}
fn is_cut(w: vec3f) -> bool {
  for (var i = 0; i < i32(f.cut.x); i++) {
    if dot(f.planes[i], vec4f(w, 1.0)) < 0.0 { return true; }
  }
  return false;
}
fn to_linear(c: vec3f) -> vec3f {
  return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
fn to_srgb(c: vec3f) -> vec3f {
  return select(1.055 * pow(max(c, vec3f(1e-6)), vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}
// A display colour with coverage, premultiplied for the target.
fn put(c: vec3f, a: f32) -> vec4f {
  return vec4f(select(c, to_linear(c), f.opt.w > 0.5) * a, a);
}
// Filmic curve, linear light in, display colour out.
fn film(c: vec3f) -> vec3f {
  let x = c * f.sky.w;
  return to_srgb(clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), vec3f(0.0), vec3f(1.0)));
}

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs_back(@builtin(position) p: vec4f) -> @location(0) vec4f {
  // A pixel's worth of noise hides the steps of a slow gradient.
  let n = fract(52.98 * fract(dot(p.xy, vec2f(0.0671, 0.00584)))) - 0.5;
  return put(mix(f.top.rgb, f.bottom.rgb, smoothstep(0.0, 1.0, p.y * f.size.w)) + n / 255.0, 1.0);
}

@vertex fn vs_mesh(v: Vert, i: Inst) -> V {
  var o: V;
  o.w = place(i, v.pos);
  o.at = to_clip(o.w);
  let n = unoct(v.oct);
  let c = vec3f(dot(cross(i.b.xyz, i.c.xyz), n), dot(cross(i.c.xyz, i.a.xyz), n), dot(cross(i.a.xyz, i.b.xyz), n));
  o.n = select(c, -c, (i.flags & 4u) != 0u);
  o.uv = v.uv;
  o.color = i.color;
  o.flags = i.flags;
  return o;
}
// z 0: a point of the ground near its openings. 1: a corner of the ground, as far away as it reaches.
@vertex fn vs_ground(@location(0) p: vec3f) -> V {
  var o: V;
  o.w = vec3f(select(p.xy, f.mid.xy + p.xy * f.ground.y, p.z > 0.5), f.ground.x);
  o.at = to_clip(o.w);
  o.n = vec3f(0.0, 0.0, 1.0);
  o.uv = o.w.xy - f.mid.zw;
  return o;
}
@vertex fn vs_sun(@location(0) pos: vec3f, i: Inst) -> V {
  var o: V;
  o.w = place(i, pos);
  o.at = vec4f(to_sun(o.w), 1.0);
  return o;
}
@fragment fn fs_sun(v: V) {
  if is_cut(v.w) { discard; }
}

// 0 in full shadow, 1 in the sun.
fn sunlight(w: vec3f, n: vec3f) -> f32 {
  if f.sun_dir.w < 0.5 { return 1.0; }
  let s = to_sun(w + n * f.bounce.w * 2.0);
  let uv = vec2f(s.x, -s.y) * 0.5 + 0.5;
  let texel = 1.0 / f32(textureDimensions(sun_map).x);
  var sum = 0.0;
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      sum += textureSampleCompareLevel(sun_map, sun_cmp, uv + vec2f(f32(x), f32(y)) * texel * 1.25, min(s.z, 1.0));
    }
  }
  let e = smoothstep(0.92, 1.0, max(abs(s.x), abs(s.y)));
  return mix(sum / 9.0, 1.0, e);
}
fn sky_at(d: vec3f, rough: f32) -> vec3f {
  let k = 0.08 + rough * 0.9;
  return mix(f.bounce.rgb, f.sky.rgb * (1.0 + 0.5 * (1.0 - abs(d.z)) * (1.0 - rough)), smoothstep(-k, k, d.z));
}
struct Lit { diffuse: vec3f, shine: vec3f, edge: f32 }
fn lit(albedo: vec3f, rough: f32, metal: f32, f0: f32, coat: f32, n: vec3f, geo: vec3f, w: vec3f, ao: f32) -> Lit {
  let v = to_eye(w);
  let nv = max(dot(n, v), 1e-3);
  let l = f.sun_dir.xyz;
  let nl = max(dot(n, l), 0.0) * smoothstep(-0.02, 0.1, dot(geo, l));
  let h = normalize(l + v);
  let r = max(rough, 0.05);
  let a2 = r * r * r * r;
  let nh = max(dot(n, h), 0.0);
  let d = nh * nh * (a2 - 1.0) + 1.0;
  let g = nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2);
  let spec0 = mix(vec3f(f0), albedo, metal);
  let fr = spec0 + (1.0 - spec0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
  var sun = vec3f(0.0);
  if nl > 0.0 { sun = f.sun.rgb * nl * sunlight(w, geo) * mix(1.0, ao, 0.5); }
  // Reflected sky with the usual fit of the environment response.
  let q = r * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
  let e = min(q.x * q.x, exp2(-9.28 * nv)) * q.x + q.y;
  let env = spec0 * (q.z - 1.04 * e) + (q.w + 1.04 * e);
  let up = reflect(-v, n);
  let gloss = coat * (0.04 + 0.96 * pow(1.0 - nv, 5.0));
  var o: Lit;
  o.diffuse = albedo * (1.0 - metal) * (sun + sky_at(n, 1.0) * ao);
  o.shine = sun * fr * min(a2 / (d * d) * 0.5 / max(g, 1e-4), 20.0) + (sky_at(up, r) * env + sky_at(up, 0.0) * gloss) * ao;
  o.edge = max(env.g, gloss);
  return o;
}
fn occlusion(p: vec4f) -> f32 {
  return mix(1.0, textureSampleLevel(img, smooth_s, p.xy * f.size.zw, 0.0).r, f.sun.w);
}
fn tint(c: vec3f, flags: u32) -> vec3f {
  let s = mix(c, f.selected.rgb, select(0.0, 0.42, (flags & 1u) != 0u));
  return mix(s, f.hovered.rgb, select(0.0, 0.22, (flags & 2u) != 0u));
}

// The inside of a cut solid shows as its cut face.
@fragment fn fs_cap(v: V, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  if is_cut(v.w) || front != ((v.flags & 4u) != 0u) { discard; }
  return put(tint(f.cap.rgb, v.flags), 1.0);
}
@fragment fn fs_mesh(v: V) -> @location(0) vec4f {
  let uv = v.uv * m.uv.xy;
  let tex = textureSample(base_t, tile_s, uv);
  let bump = textureSample(bump_t, tile_s, uv).xyz * 2.0 - 1.0;
  let px = dpdx(v.w);
  let py = dpdy(v.w);
  let ux = dpdx(uv);
  let uy = dpdy(uv);
  if is_cut(v.w) { discard; }
  let eye = to_eye(v.w);
  var n = normalize(v.n);
  if dot(n, eye) < 0.0 { n = -n; }
  let geo = n;
  let style = i32(f.opt.x);
  if style >= 3 {
    if style == 3 { return put(tint(vec3f(1.0), v.flags), 1.0); }
    let nv = abs(dot(n, eye));
    if style == 4 { return put(tint(v.color.rgb * (0.68 + 0.32 * nv), v.flags), 1.0); }
    return put(tint(v.color.rgb, v.flags), 0.10 + 0.4 * pow(1.0 - nv, 3.0) + 0.2 * f32(v.flags & 1u));
  }
  let ao = occlusion(v.at);
  if style == 2 {
    let c = lit(vec3f(0.78), 0.9, 0.0, 0.03, 0.0, n, geo, v.w, ao);
    return put(tint(film(c.diffuse + c.shine), v.flags), m.color.w);
  }
  var albedo = m.color.rgb;
  var rough = m.emit.w;
  if m.prop.w > 0.5 {
    albedo = tex.rgb;
    rough = tex.a;
    // Tangent frame from the screen derivatives of position and texture coordinates.
    let a = cross(py, n);
    let b = cross(n, px);
    let t = a * ux.x + b * uy.x;
    let s = a * ux.y + b * uy.y;
    let k = m.uv.z / sqrt(max(max(dot(t, t), dot(s, s)), 1e-20));
    n = normalize(n * max(bump.z, 0.1) + (t * bump.x + s * bump.y) * k);
    if dot(n, eye) < 0.02 { n = geo; }
  }
  let c = lit(albedo, rough, m.prop.x, m.prop.y, m.prop.z, n, geo, v.w, ao);
  // Clear materials keep their reflections and lose the rest.
  let a = mix(m.color.w, 1.0, clamp(c.edge, 0.0, 1.0));
  return put(tint(film((c.diffuse * m.color.w + c.shine) / a + m.emit.rgb), v.flags), a);
}

fn grid(p: vec2f, cell: f32) -> f32 {
  let q = p / cell;
  let w = max(fwidth(q), vec2f(1e-6));
  let d = abs(fract(q - 0.5) - 0.5) / w;
  let l = (1.0 - smoothstep(vec2f(0.4), vec2f(1.2), d)) * (1.0 - smoothstep(vec2f(0.12), vec2f(0.4), w));
  return max(l.x, l.y);
}
@fragment fn fs_ground(v: V) -> @location(0) vec4f {
  let minor = grid(v.uv, f.ground.z);
  let major = grid(v.uv, f.ground.z * 10.0);
  let w = fwidth(v.uv);
  let tex = textureSample(base_t, tile_s, v.uv * m.uv.xy);
  let away = length(v.w.xy - f.mid.xy) / f.ground.y;
  let eye = to_eye(v.w);
  let fade = (1.0 - smoothstep(0.35, 1.0, away)) * smoothstep(0.0, 0.06, abs(eye.z));
  var a = f.ground.w * fade;
  var c = f.bottom.rgb;
  let n = vec3f(0.0, 0.0, 1.0);
  if a > 0.0 {
    let albedo = select(m.color.rgb, tex.rgb, m.prop.w > 0.5);
    let l = lit(select(albedo, vec3f(0.6), f.opt.x > 1.5), 0.95, 0.0, 0.02, 0.0, n, n, v.w, occlusion(v.at));
    c = film(l.diffuse + l.shine);
  }
  if f.ink.w > 0.5 {
    let line = max(minor * 0.12, major * 0.28) * fade * (1.0 - 0.4 * f.ground.w);
    let k = line + a * (1.0 - line);
    c = mix(c, f.ink.rgb, line / max(k, 1e-4));
    a = k;
    // Axes through the drawing's origin: X red, Y green.
    let ax = (1.0 - smoothstep(vec2f(0.8), vec2f(1.6), abs(v.uv.yx) / max(w.yx, vec2f(1e-6)))) * fade * 0.8;
    c = mix(mix(c, vec3f(0.80, 0.27, 0.27), ax.x), vec3f(0.30, 0.65, 0.32), ax.y);
    a = max(a, max(ax.x, ax.y));
  }
  if a < 0.004 || is_cut(v.w) { discard; }
  return put(c, a);
}

struct E {
  @builtin(position) at: vec4f,
  @location(0) w: vec3f,
  @location(1) color: vec4f,
}
// Each end of an edge comes twice, with the other end; the corner number gives the side.
@vertex fn vs_edge(@location(0) p: vec3f, @location(1) q: vec3f, i: Inst, @builtin(vertex_index) k: u32) -> E {
  var a = place(i, p) - f.eye.xyz;
  var b = place(i, q) - f.eye.xyz;
  let persp = f.eye.w > 0.5;
  // Ends behind the eye move to just in front of it.
  let za = dot(a, f.fwd.xyz);
  let zb = dot(b, f.fwd.xyz);
  let near = 0.01;
  if persp {
    if za < near && zb > near { a = mix(b, a, (zb - near) / (zb - za)); }
    else if zb < near && za > near { b = mix(a, b, (za - near) / (za - zb)); }
  }
  let w = a + f.eye.xyz;
  // Towards the viewer, so an edge wins over the faces it bounds; it stays in place on screen.
  let bias = f.opt.z;
  let near_a = select(a - f.fwd.xyz * bias * f.up.w, a * (1.0 - bias), persp);
  let ca = to_clip(near_a + f.eye.xyz);
  let cb = to_clip(b + f.eye.xyz);
  let sa = ca.xy / ca.w * f.size.xy;
  let sb = cb.xy / cb.w * f.size.xy;
  let d = sb - sa;
  let dir = d / max(length(d), 1e-6);
  let side = select(-1.0, 1.0, (k & 1u) == 0u);
  // The second end sees the direction reversed; its sides are swapped to match.
  let off = (vec2f(-dir.y, dir.x) * side - dir) * f.opt.y * 2.0;
  var o: E;
  o.at = ca + vec4f(off * f.size.zw * ca.w, 0.0, 0.0);
  o.w = w;
  let mode = i32(f.opt.x);
  var c = vec4f(f.ink.rgb, 1.0);
  if mode == 5 { c = vec4f(mix(i.color.rgb, f.ink.rgb, 0.35), 0.8); }
  if mode == 3 { c = vec4f(0.05, 0.05, 0.06, 1.0); }
  if mode <= 2 || mode == 4 { c = vec4f(0.07, 0.08, 0.10, 0.75); }
  if mode == 6 { c = vec4f(mix(i.color.rgb, f.ink.rgb, 0.45), 1.0); }
  if (i.flags & 1u) != 0u { c = vec4f(f.selected.rgb, 1.0); }
  if (i.flags & 2u) != 0u { c = vec4f(f.hovered.rgb, 1.0); }
  o.color = c;
  return o;
}
@fragment fn fs_edge(v: E) -> @location(0) vec4f {
  if is_cut(v.w) { discard; }
  return put(v.color.rgb, v.color.a);
}

// Contact darkening: normals and log depth at half size, then sampled around each pixel.
@fragment fn fs_pre(v: V) -> @location(0) vec4f {
  if is_cut(v.w) { discard; }
  var n = normalize(v.n);
  if dot(n, to_eye(v.w)) < 0.0 { n = -n; }
  let z = max(dot(v.w - f.eye.xyz, f.fwd.xyz) - f.fwd.w, 0.0);
  let e = clamp(log2(1.0 + z * 8.0) / 20.0, 0.0, 0.9999) * 255.0;
  return vec4f(oct(n) * 0.5 + 0.5, floor(e) / 255.0, fract(e));
}
fn depth_of(c: vec4f) -> f32 {
  return (exp2((floor(c.z * 255.0 + 0.5) + c.w) / 255.0 * 20.0) - 1.0) / 8.0;
}
// A point relative to the eye in camera axes.
fn at_px(p: vec2f, z: f32, half_px: vec2f) -> vec3f {
  let s = (p * half_px * 2.0 - 1.0) * vec2f(1.0, -1.0) * vec2f(f.right.w, f.up.w);
  return vec3f(s * select(1.0, z, f.eye.w > 0.5), z);
}
@fragment fn fs_ao(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(img));
  let c = textureLoad(img, vec2i(p.xy), 0);
  if c.w == 1.0 && c.z == 1.0 { return vec4f(1.0); }
  let z = depth_of(c);
  let at = at_px(p.xy, z, 1.0 / size);
  let nw = unoct(c.xy * 2.0 - 1.0);
  let n = vec3f(dot(nw, f.right.xyz), dot(nw, f.up.xyz), dot(nw, f.fwd.xyz));
  let reach = 0.7;
  let px = min(reach * size.y * 0.5 / (f.up.w * select(1.0, max(z, 0.01), f.eye.w > 0.5)), size.y * 0.2);
  if px < 1.5 { return vec4f(1.0); }
  // Sixteen directions in a 4 x 4 pattern, which the 4 x 4 blur then averages exactly.
  let cell = vec2u(p.xy) & vec2u(3u);
  let turn = f32((cell.x * 4u + cell.y * 9u + cell.x * cell.y * 2u) & 15u) * 0.3927;
  var sum = 0.0;
  for (var i = 0; i < 12; i++) {
    let r = (f32(i) + 0.5) / 12.0;
    let t = turn + f32(i) * 2.4;
    let q = clamp(p.xy + vec2f(cos(t), sin(t)) * (r * r * px + 1.0), vec2f(0.5), size - 0.5);
    let s = at_px(floor(q) + 0.5, depth_of(textureLoad(img, vec2i(q), 0)), 1.0 / size) - at;
    let d2 = dot(s, s);
    sum += max(dot(s, n) - 0.004 - z * 0.0015, 0.0) / sqrt(d2 + 1e-4) * max(1.0 - d2 / (reach * reach), 0.0);
  }
  return vec4f(clamp(1.0 - sum / 12.0 * 2.3, 0.0, 1.0));
}
@fragment fn fs_blur(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let z = depth_of(textureLoad(img2, vec2i(p.xy), 0));
  let top = vec2i(textureDimensions(img)) - 1;
  var sum = vec2f(0.0);
  for (var y = -2; y < 2; y++) {
    for (var x = -2; x < 2; x++) {
      let q = clamp(vec2i(p.xy) + vec2i(x, y), vec2i(0), top);
      let w = max(1.0 - abs(depth_of(textureLoad(img2, q, 0)) - z) / (0.03 * z + 0.05), 0.001);
      sum += vec2f(textureLoad(img, q, 0).r, 1.0) * w;
    }
  }
  return vec4f(sum.x / sum.y);
}

// Selection (red) and hover (green) silhouettes, then a line around them.
@fragment fn fs_mask(v: V) -> @location(0) vec4f {
  if is_cut(v.w) { discard; }
  return vec4f(f32(v.flags & 1u), f32((v.flags >> 1u) & 1u), 0.0, 1.0);
}
@fragment fn fs_outline(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let uv = p.xy * f.size.zw;
  let in_it = textureSampleLevel(img, smooth_s, uv, 0.0).rg;
  var near = vec2f(0.0);
  for (var i = 0; i < 12; i++) {
    let t = f32(i) * 0.5236;
    near = max(near, textureSampleLevel(img, smooth_s, uv + vec2f(cos(t), sin(t)) * f.cut.y * f.size.zw, 0.0).rg);
  }
  let a = near * (1.0 - in_it);
  let c = put(f.selected.rgb, a.r);
  return c * (1.0 - a.g) + put(f.hovered.rgb, a.g);
}
