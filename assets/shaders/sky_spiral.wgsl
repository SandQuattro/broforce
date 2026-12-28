// The spiral behind the last boss (`Custom/CloudTendrils`) and the glow before it. The
// textures hold the numbers of the original, which draws and mixes in gamma space.

struct Spiral {
    // Seconds, `_LightAmount`, and `_Alpha`.
    look: vec4<f32>,
    // The middle of the glow in the world, and its size.
    glow: vec4<f32>,
};

@group(2) @binding(0) var<uniform> spiral: Spiral;
@group(2) @binding(1) var tendrils: texture_2d<f32>;
@group(2) @binding(2) var lights: texture_2d<f32>;
@group(2) @binding(3) var bumps: texture_2d<f32>;
@group(2) @binding(4) var mask: texture_2d<f32>;
@group(2) @binding(5) var glow: texture_2d<f32>;
@group(2) @binding(6) var pixels: sampler;
@group(2) @binding(7) var smooth_tiles: sampler;

// `_Color1`, `_Color2`, `_FresPow`, and `_DistortStr`.
const DARK = vec3(0.02);
const BRIGHT = vec3(0.158, 0.167, 0.176);
const RIM = 0.25;
const BEND = 0.05;
// Twice `glowMax`: `Particles/Alpha Blended` doubles its tint.
const GLOW = 0.7;

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// Unity measures `v` upwards.
fn flip(uv: vec2<f32>) -> vec2<f32> {
    return vec2(uv.x, 1.0 - uv.y);
}

@fragment
fn fragment(
    @location(0) place: vec4<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // The green of the vertices is in the red.
    @location(4) tint: vec4<f32>,
) -> @location(0) vec4<f32> {
    let time = spiral.look.x;
    let opacity = spiral.look.z;
    let near = tint.r;
    let bump_uv = uv * 2.0 + fract(time * vec2(-0.2, 0.1));
    let bump = (textureSample(bumps, smooth_tiles, flip(bump_uv)).xy * 2.0 - 1.0) * BEND;
    let cloud_uv = flip(uv * vec2(8.0, 4.0) + fract(time * vec2(-0.01, -0.3)) + bump);
    let mask_uv = flip(uv + fract(time * vec2(0.1, 0.0)));

    let rim = 1.0 - 2.0 * pow(clamp(-normalize(normal).z, 0.0, 1.0), RIM);
    let cloud = textureSample(tendrils, pixels, cloud_uv).a + rim;
    let shade = cloud * textureSample(mask, smooth_tiles, mask_uv).a * near;
    let light = (textureSample(lights, pixels, cloud_uv).a * near + 0.5) * near;
    let clouds = clamp(mix(DARK, BRIGHT, shade) + light * spiral.look.y, vec3(0.0), vec3(1.0));

    let glow_uv = (place.xy - spiral.glow.xy) / spiral.glow.zw + 0.5;
    let shine = textureSample(glow, smooth_tiles, flip(glow_uv));
    let is_inside = all(abs(glow_uv - 0.5) < vec2(0.5));
    let cover = select(0.0, shine.a * GLOW * opacity, is_inside);
    // Both over the sky as one colour.
    let alpha = 1.0 - (1.0 - opacity) * (1.0 - cover);
    let color = mix(clouds * opacity, shine.rgb, cover) / max(alpha, 0.001);
    return vec4(to_linear(color), alpha);
}
