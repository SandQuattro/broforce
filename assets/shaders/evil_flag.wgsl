// The waving flag behind the boss cards: `Custom/DistortedFlag` multiplied by
// its `Custom/ScrollingMultiplyTransparent` child (`flagShadows`).

struct EvilFlag {
    // (normal scroll, shadow scroll, shadow width, shadow light), in UV units.
    shade: vec4<f32>,
    // (distortion strength, seconds, unused, unused)
    wave: vec4<f32>,
};

@group(2) @binding(0) var<uniform> flag: EvilFlag;
@group(2) @binding(1) var cloth: texture_2d<f32>;
@group(2) @binding(2) var normals: texture_2d<f32>;
@group(2) @binding(3) var shadows: texture_2d<f32>;
@group(2) @binding(4) var pixels: sampler;

fn to_gamma(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@fragment
fn fragment(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let seconds = flag.wave.y;
    let bump = textureSample(normals, pixels, uv + vec2(seconds * flag.shade.x, 0.0));
    // Unity measures `v` upwards.
    let shift = (bump.xy * 2.0 - 1.0) * flag.wave.x * vec2(1.0, -1.0);
    let colour = textureSample(cloth, pixels, uv + shift).rgb;
    let shadow_uv = vec2(uv.x * flag.shade.z + seconds * flag.shade.y, uv.y);
    let shadow = textureSample(shadows, pixels, shadow_uv).rgb;
    // The original multiplies gamma-encoded colours.
    let lit = to_gamma(colour) * (to_gamma(shadow) + flag.shade.w);
    return vec4(to_linear(clamp(lit, vec3(0.0), vec3(1.0))), 1.0);
}
