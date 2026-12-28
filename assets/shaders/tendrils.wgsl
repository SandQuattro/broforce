// The swirl of the portals of Hell (`Custom/ScrollingTendrils2`). The textures
// hold the numbers of the original, which draws in gamma space.

// The seconds and `_White`.
@group(2) @binding(0) var<uniform> state: vec4<f32>;
@group(2) @binding(1) var tendrils: texture_2d<f32>;
@group(2) @binding(2) var bumps: texture_2d<f32>;
@group(2) @binding(3) var mask: texture_2d<f32>;
@group(2) @binding(4) var tiles: sampler;

const COLOUR = vec3(0.0, 0.532, 1.0);
// `_DistortStr`.
const BEND = 0.04;

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// Unity measures `v` upwards.
fn flip(uv: vec2<f32>) -> vec2<f32> {
    return vec2(uv.x, 1.0 - uv.y);
}

@fragment
fn fragment(
    @location(2) uv: vec2<f32>,
    // The second texture coordinates.
    @location(4) band: vec4<f32>,
) -> @location(0) vec4<f32> {
    let time = state.x;
    let bump_uv = uv * 4.0 + time * vec2(-0.2, 0.1);
    let bump = (textureSample(bumps, tiles, flip(bump_uv)).xy * 2.0 - 1.0) * BEND;
    let line_uv = uv * vec2(1.0, 4.0) + time * vec2(-0.5, -0.1) + bump;
    let mask_uv = band.xy * vec2(3.0, 1.0) + vec2(time * -0.6 + bump.x, 0.0);
    let line = textureSample(tendrils, tiles, flip(line_uv)).r;
    let shade = clamp(line * textureSample(mask, tiles, flip(mask_uv)).a, 0.0, 1.0);
    let lit = min(shade / state.y, 1.0);
    return vec4(to_linear(lit * COLOUR), shade);
}
