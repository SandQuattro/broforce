// The force field of Satan (`Custom/SatanForcefield`). The textures hold the
// numbers of the original, which draws in gamma space.

struct ForceField {
    // (seconds, tiling of the pattern, opacity, red of a hit)
    look: vec4<f32>,
};

@group(2) @binding(0) var<uniform> field: ForceField;
@group(2) @binding(1) var pattern: texture_2d<f32>;
@group(2) @binding(2) var bumps: texture_2d<f32>;
@group(2) @binding(3) var mask: texture_2d<f32>;
@group(2) @binding(4) var fresnel: texture_2d<f32>;
@group(2) @binding(5) var tiles: sampler;

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// Unity measures `v` upwards.
fn flip(uv: vec2<f32>) -> vec2<f32> {
    return vec2(uv.x, 1.0 - uv.y);
}

@fragment
fn fragment(
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // The second texture coordinates.
    @location(4) band: vec4<f32>,
) -> @location(0) vec4<f32> {
    let seconds = field.look.x;
    let bump_uv = uv * vec2(1.0, 3.0) - seconds * vec2(0.2, 0.1);
    let bump = (textureSample(bumps, tiles, flip(bump_uv)).xy * 2.0 - 1.0) * 0.06;
    let bent = normalize(normalize(normal) + vec3(bump, 0.0));
    let edge = clamp(pow(abs(bent.z), 0.13), 0.002, 0.998);
    let glow = textureSample(fresnel, tiles, vec2(edge, 0.5));
    let mask_uv = band.xy * vec2(4.0, 1.0) + seconds * vec2(0.2, 0.0) + bump;
    let covers = textureSample(mask, tiles, flip(mask_uv)).xy;
    let pattern_uv = uv * field.look.y - seconds * vec2(0.04, 0.3) + bump;
    let line = textureSample(pattern, tiles, flip(pattern_uv)).a;
    let shade = clamp(line * covers.x + covers.y, 0.0, 1.0);
    let dark = vec4(0.0, 0.0, 0.0, covers.x * shade);
    let colour = mix(glow, dark, shade);
    let red = mix(colour.rgb, vec3(1.0, 0.0, 0.0), field.look.w);
    return vec4(to_linear(red), colour.a * field.look.z);
}
