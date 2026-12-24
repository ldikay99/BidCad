// `layer_texel` for hosts that keep the pixels of pictures in a buffer. The host gives
// `layer_word(i: u32) -> u32`: four bytes, the texels of every size one after the other, the largest first.

fn px_linear(v: vec4<f32>) -> vec4<f32> {
    let c = v.xyz;
    return vec4<f32>(select(pow((c + 0.055) * (1.0 / 1.055), vec3<f32>(2.4)), c * (1.0 / 12.92), c <= vec3<f32>(0.04045)), v.w);
}

/// `at`: the word of the first texel; `size`: of the largest version; `level`: how many times halved.
fn px_texel(at: u32, size: vec2<u32>, uv: vec2<f32>, level: f32) -> vec4<f32> {
    var first = at;
    var s = size;
    for (var k = u32(max(level + 0.5, 0.0)); k > 0u && (s.x > 1u || s.y > 1u); k--) {
        first += s.x * s.y;
        s = max(s / 2u, vec2<u32>(1u));
    }
    let p = fract(uv) * vec2<f32>(s) - 0.5;
    let c = floor(p);
    let f = p - c;
    let i = vec2<i32>(c);
    let n = vec2<i32>(s);
    let a = vec2<u32>((i + n) % n);
    let b = vec2<u32>((i + 1 + n) % n);
    let t00 = px_linear(unpack4x8unorm(layer_word(first + a.y * s.x + a.x)));
    let t10 = px_linear(unpack4x8unorm(layer_word(first + a.y * s.x + b.x)));
    let t01 = px_linear(unpack4x8unorm(layer_word(first + b.y * s.x + a.x)));
    let t11 = px_linear(unpack4x8unorm(layer_word(first + b.y * s.x + b.x)));
    return mix(mix(t00, t10, f.x), mix(t01, t11, f.x), f.y);
}
