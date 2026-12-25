// Living materials: those with layers, and cloth, brushed metal and other surfaces that `fs_mesh` does not know.
// A program of its own, after view3d.wgsl and the layers (layer.wgsl), so that the others stay as they are.
//
// The surface is that of the renders. What is simpler here is the light on it: lamps are not seen in it, what is
// brushed bends the reflection instead of drawing it out, light through leaves and curtains comes from the open
// sky alone, and drops do not bend what is behind a pane.

struct Living {
  base: vec4f, // sheen, anisotropy, share of light that shines through, roughness of the coat
  more: vec4f, // iridescence, layers
  rows: array<vec4f, 30>,
}
@group(2) @binding(4) var<uniform> living: Living;
@group(2) @binding(5) var layer_t: texture_2d<f32>;

fn layer_row(at: u32, row: u32) -> vec4f { return living.rows[at + row]; }
fn layer_texel(image: u32, size: vec2u, uv: vec2f, level: f32) -> vec4f { return textureSampleLevel(layer_t, tile_s, uv, level); }
fn sincos_turn(x: f32) -> vec2f {
  let a = (x - floor(x)) * LY_TAU;
  return vec2f(sin(a), cos(a));
}

struct L {
  @builtin(position) @invariant at: vec4f,
  @location(0) w: vec3f,
  @location(1) n: vec3f,
  @location(2) uv: vec2f,
  @location(3) object: vec3f,
  @location(4) edge: vec4f,
  @location(5) @interpolate(flat) flags: u32,
  @location(6) @interpolate(flat) x: vec3f,
  @location(7) @interpolate(flat) y: vec3f,
  @location(8) @interpolate(flat) z: vec3f,
  @location(9) @interpolate(flat) cell: vec3f, // z: how high its object is built
}

fn living_corner(v: Vert, i: Inst, edge: vec4f) -> L {
  let o = mesh_corner(v, i);
  var l: L;
  l.at = o.at;
  l.w = o.w;
  l.n = o.n;
  // The square of a window (`ROOM`) apart from the place in it: near by, a pixel is less than the digits
  // of both together can tell.
  l.cell = vec3f(select(vec2f(0.0), floor(o.uv / 3.0) * 3.0, o.uv.y >= 768.0), o.color.w);
  l.uv = o.uv - l.cell.xy;
  l.flags = o.flags;
  // The object's own directions, as long as those of the world, and metres from its foot along them.
  let cols = transpose(mat3x3f(i.a.xyz, i.b.xyz, i.c.xyz));
  let sizes = vec3f(length(cols[0]), length(cols[1]), length(cols[2]));
  l.x = cols[0] / max(sizes.x, 1e-12);
  l.y = cols[1] / max(sizes.y, 1e-12);
  l.z = cols[2] / max(sizes.z, 1e-12);
  let from_ = o.w - vec3f(i.a.w, i.b.w, i.c.w);
  l.object = vec3f(dot(from_, l.x), dot(from_, l.y), dot(from_, l.z));
  l.edge = select(edge * sqrt(dot(sizes, sizes) / 3.0), vec4f(1e3), abs(edge) >= vec4f(1e3));
  return l;
}
@vertex fn vs_living(v: Vert, @location(4) node: u32) -> L { return living_corner(v, object(node, v.tag), vec4f(1e3)); }
/// Corners that know how far the outer edges of the mesh are.
@vertex fn vs_worn(v: Vert, @location(4) node: u32, @location(8) edge: vec4f) -> L { return living_corner(v, object(node, v.tag), edge); }

fn sheen_of(c: f32) -> f32 {
  let k = 1.0 - c;
  let k2 = k * k;
  return 0.036 + k * (0.164 + 0.455 * k) + 0.252 * k2 * k2 * k2 * k2 * k2;
}
fn hue_of(c: f32) -> vec3f {
  let turn = 1.35 * clamp(c, 0.0, 1.0);
  return 0.55 + 0.45 * vec3f(sincos_turn(turn).y, sincos_turn(turn + 0.33).y, sincos_turn(turn + 0.67).y);
}
/// What a mirror of this roughness shows in direction `d`.
fn mirrored(d: vec3f, rough: f32, inside: f32) -> vec3f {
  let clear = mix(mix(sky(d), f.below.rgb, smoothstep(0.0, 0.12, -d.z)), room(d), inside);
  return mix(clear, mix(around(d), room(d), inside), smoothstep(0.1, 0.7, rough));
}

struct Under { n: vec3f, coat: vec3f, geo: vec3f, along: vec3f, w: vec3f, ao: f32, inside: f32 }
fn lit_living(s: Surf, metal: vec3f, metallic: f32, u: Under) -> Lit {
  let v = to_eye(u.w);
  let n = u.n;
  let nv = max(dot(n, v), 1e-3);
  let l = f.sun_dir.xyz;
  let facing = dot(u.geo, l);
  let nl = max(dot(n, l), 0.0) * smoothstep(-0.02, 0.1, facing);
  let h = normalize(l + v);
  let r = max(s.roughness, 0.05);
  let a = r * r;
  let a2 = a * a;
  // Brushed: wider along the lines than across.
  let q = sqrt((1.0 + 0.9 * s.anisotropy) / (1.0 - 0.9 * s.anisotropy));
  let t = u.along;
  let b = cross(n, t);
  let nh = max(dot(n, h), 0.0);
  let hx = dot(h, t) / (a * q);
  let hy = dot(h, b) * q / a;
  let d = hx * hx + hy * hy + nh * nh;
  let g = nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2);
  let spec0 = mix(vec3f(m.prop.y), metal, metallic);
  let fr = spec0 + (1.0 - spec0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
  let e4 = r * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
  let e = min(e4.x * e4.x, exp2(-9.28 * nv)) * e4.x + e4.y;
  let env = spec0 * (e4.z - 1.04 * e) + (e4.w + 1.04 * e);
  var bent = n;
  if s.anisotropy != 0.0 {
    let line = select(t, b, s.anisotropy > 0.0);
    bent = normalize(mix(n, cross(cross(line, v), line), abs(s.anisotropy) * 0.8));
  }
  // The coat has a normal of its own.
  let cv = max(dot(u.coat, v), 1e-3);
  let gloss = s.coat * (0.04 + 0.96 * pow(1.0 - cv, 5.0));
  let ca = max(s.coat_roughness * s.coat_roughness, 0.0064);
  let ch = max(dot(u.coat, h), 0.0);
  let cd = ch * ch * (ca * ca - 1.0) + 1.0;
  let glint = s.coat * (0.04 + 0.96 * pow(1.0 - max(dot(v, h), 0.0), 5.0)) * min(ca * ca / (cd * cd) * 0.25, 40.0);

  var sun = vec3f(0.0);
  var bright = vec3f(0.0);
  if f.sun_dir.w >= 0.0 && (nl > 0.0 || living.base.z > 0.0) {
    bright = f.sun.rgb * sunlight(u.w, select(-u.geo, u.geo, facing > 0.0), u.inside) * mix(1.0, u.ao, 0.5);
    sun = bright * nl;
  }
  let ambient = mix(around(n), room(n), u.inside);
  let body = s.color * (1.0 - metallic);
  let hair = living.base.x * (1.0 - metallic) * (1.0 - gloss) * sqrt(max(s.color, vec3f(0.0)));
  let kept = (1.0 - gloss) * (1.0 - living.base.x * sheen_of(nv));
  let passes = living.base.z * (1.0 - s.cover);
  let behind = bright * max(-dot(n, l), 0.0) + mix(around(-n), room(-n), u.inside);

  var o: Lit;
  o.diffuse = body * kept * ((1.0 - passes) * (sun + ambient * u.ao) + passes * behind);
  let lines = 1.0 - nh * nh;
  o.diffuse += hair * (sun * 0.75 * lines * lines / max(nl + nv - nl * nv, 0.05) + ambient * sheen_of(nv) * u.ao);
  o.shine = sun * fr * min(1.0 / (a2 * d * d) * 0.5 / max(g, 1e-4), 20.0) * (1.0 - gloss);
  o.shine += mirrored(reflect(-v, bent), r, u.inside) * env * (1.0 - gloss) * u.ao;
  if s.coat > 0.0 {
    o.shine += mirrored(reflect(-v, u.coat), max(s.coat_roughness, 0.05), u.inside) * gloss * u.ao + sun * glint;
  }
  o.edge = max(env.g, gloss);
  return o;
}

@fragment fn fs_living(v: L) -> @location(0) vec4f {
  let uv = v.uv * m.uv.xy;
  var tex: vec4f;
  if m.uv.w > 0.5 { tex = lawn(v.uv); } else { tex = textureSample(base_t, tile_s, uv); }
  let bump = textureSample(bump_t, tile_s, uv).xyz * 2.0 - 1.0;
  let px = dpdx(v.w);
  let py = dpdy(v.w);
  let ux = dpdx(v.uv);
  let uy = dpdy(v.uv);
  if v.w.z > v.cell.z || is_cut(v.w) { discard; }
  let eye = to_eye(v.w);
  var geo = normalize(v.n);
  if dot(geo, eye) < 0.0 { geo = -geo; }
  let ao = occlusion(v.at);
  let inside = smoothstep(0.55, 1.0, indoors(v.w, geo, 0.4 - 0.3 * abs(geo.z)));
  // The style without materials.
  if i32(f.opt.x) == 2 {
    let c = lit(vec3f(0.78), 0.9, 0.0, 0.03, 0.0, geo, geo, v.w, ao, inside);
    return put(tint(film(c.diffuse + c.shine, exposure(inside)), v.flags), m.color.w);
  }
  // Unit directions in which the metres on the surface grow.
  let a = cross(py, geo);
  let b = cross(geo, px);
  let turned = select(-1.0, 1.0, dot(cross(px, py), geo) >= 0.0);
  let t0 = (a * ux.x + b * uy.x) * turned;
  let s0 = (a * ux.y + b * uy.y) * turned;
  let good = dot(t0, t0) > 1e-24 && dot(s0, s0) > 1e-24;
  let tu = select(vec3f(0.0), t0 / sqrt(max(dot(t0, t0), 1e-30)), good);
  let tv = select(vec3f(0.0), s0 / sqrt(max(dot(s0, s0), 1e-30)), good);

  var s: Surf;
  s.color = m.color.rgb;
  s.roughness = m.emit.w;
  s.metallic = m.prop.x;
  s.coat = m.prop.z;
  s.coat_roughness = living.base.w;
  s.anisotropy = select(0.0, living.base.y, good);
  s.glow = vec3f(1.0);
  var n = geo;
  if m.prop.w > 0.5 {
    s.color = tex.rgb;
    s.roughness = tex.a;
    // Its green points to smaller v.
    n = normalize(geo * max(bump.z, 0.1) + (tu * bump.x - tv * bump.y) * m.uv.z);
  }
  var p: Spot;
  p.world = v.w + f.place.xyz;
  p.object = v.object;
  p.axis_x = v.x;
  p.axis_y = v.y;
  p.axis_z = v.z;
  p.n = geo;
  p.uv = v.uv + v.cell.xy;
  let d2 = ux.x * uy.y - uy.x * ux.y;
  p.grow = vec2f(length(px * uy.y - py * ux.y), length(py * ux.x - px * uy.x)) / max(abs(d2), 1e-20);
  p.eye = -eye;
  p.tu = tu;
  p.tv = tv;
  let edges = abs(v.edge);
  p.edge = min(min(edges.x, edges.y), min(edges.z, edges.w));
  p.ground = v.w.z - f.ground.x - 0.02;
  // As wide as a pixel is on the surface, between its two widths.
  p.size = 0.7 * sqrt(length(px) * length(py));
  p.time = f.place.w;
  let count = u32(living.more.y);
  s = dress(s, p, 0u, count);
  n = normalize(n - (s.tilt - geo * dot(s.tilt, geo)));
  var coat = n;
  if s.film > 0.0 || any(s.film_tilt != vec3f(0.0)) {
    coat = normalize(mix(n, normalize(geo - (s.film_tilt - geo * dot(s.film_tilt, geo))), s.film));
  }
  if dot(n, eye) < 0.02 { n = normalize(n + eye * (0.02 - dot(n, eye))); }
  if dot(coat, eye) < 0.02 { coat = normalize(coat + eye * (0.02 - dot(coat, eye))); }
  var glow = s.glow;
  var is_sign = false;
  for (var i = 0u; i < count; i++) {
    let head = living.rows[i * LY_ROWS];
    let kind = u32(head.w) & 31u;
    is_sign = is_sign || kind == 17u || kind == 18u || kind == 20u || kind == 21u;
    if kind == 17u {
      glow *= 1.0 - head.x * (0.5 - 0.5 * sincos_turn(f.place.w * living.rows[i * LY_ROWS + 2u].w).y);
    }
  }
  if is_sign { glow *= ly_eyed(m.emit.rgb * glow); }
  var metal = s.color;
  var metallic = s.metallic;
  if living.more.x > 0.0 {
    metal = mix(s.color, hue_of(dot(n, eye)), select(1.0, living.more.x * 0.75, metallic > 0.0));
    metallic += (1.0 - metallic) * 0.45 * living.more.x;
  }
  var along = tu - n * dot(tu, n);
  along = select(normalize(cross(n, vec3f(0.31, 0.72, 0.62))), normalize(along + vec3f(1e-9)), dot(along, along) > 1e-6);

  let c = lit_living(s, metal, metallic, Under(n, coat, geo, along, v.w, ao, inside));
  let body = mix(m.color.w, 1.0, s.cover);
  let alpha = mix(body, 1.0, clamp(c.edge, 0.0, 1.0));
  return put(tint(film((c.diffuse * body + c.shine) / alpha + m.emit.rgb * glow, exposure(inside)), v.flags), alpha);
}
