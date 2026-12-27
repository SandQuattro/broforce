// Passes of `src/glow.rs`: the glow of the level and the image effects of the
// cutscene cards. All textures but the screen itself hold sRGB-encoded values, as
// in the original.

struct FullscreenVertexOutput {
    @builtin(position)
    position: vec4<f32>,
    @location(0)
    uv: vec2<f32>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var soft: texture_2d<f32>;
@group(0) @binding(2) var pixels: sampler;

struct Glow {
    intensity: f32,
    threshold: f32,
};

@group(0) @binding(3) var<uniform> glow: Glow;

// `offsets` of the blurs as a share of the screen height.
override STEP_X: f32 = 0.0;
override STEP_Y: f32 = 0.0;

// `Vignetting`.
const DARKENING: f32 = 1.75 * 0.1;
const CORNER_BLUR: f32 = 0.22;
const FRINGE: f32 = 1.85;

fn to_gamma(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

fn colour(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(picture, pixels, uv, 0.0).rgb;
}

@fragment
fn encode(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return vec4(to_gamma(colour(in.uv)), 1.0);
}

// Halves the size: every pixel is the mean of four.
@fragment
fn shrink(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return vec4(colour(in.uv), 1.0);
}

// `Hidden/BrightPassFilterForBloom`.
@fragment
fn bright(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return vec4(max(colour(in.uv) - glow.threshold, vec3(0.0)), 1.0);
}

fn blur_step() -> vec2<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    return vec2(STEP_X * size.y / size.x, STEP_Y);
}

fn pair(uv: vec2<f32>, away: vec2<f32>) -> vec3<f32> {
    return colour(uv + away) + colour(uv - away);
}

// `Hidden/SeparableBlurPlus`.
@fragment
fn blur_glow(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let d = blur_step();
    let sum = 0.225 * colour(in.uv)
        + 0.15 * pair(in.uv, d)
        + 0.11 * pair(in.uv, d * 2.0)
        + 0.075 * pair(in.uv, d * 3.0)
        + 0.0525 * pair(in.uv, d * 6.5);
    return vec4(sum, 1.0);
}

// `Hidden/SeparableBlur`.
@fragment
fn blur_corners(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let d = blur_step();
    let sum = 0.4 * colour(in.uv)
        + 0.15 * pair(in.uv, d)
        + 0.1 * pair(in.uv, d * 2.0)
        + 0.05 * pair(in.uv, d * 3.0);
    return vec4(sum, 1.0);
}

fn light(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(soft, pixels, uv, 0.0).rgb * glow.intensity;
}

// `Hidden/Blend`, pass `Add`.
@fragment
fn add_glow(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return vec4(to_linear(saturate(colour(in.uv) + light(in.uv))), 1.0);
}

// `Hidden/Blend`, pass `Screen`.
@fragment
fn screen_glow(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return vec4(1.0 - (1.0 - saturate(light(in.uv))) * (1.0 - colour(in.uv)), 1.0);
}

// `Hidden/VignettingShader`: darker and softer towards the corners.
fn vignetted(uv: vec2<f32>) -> vec3<f32> {
    let from_centre = uv * 2.0 - 1.0;
    let d = dot(from_centre, from_centre);
    let blurred = textureSampleLevel(soft, pixels, uv, 0.0).rgb;
    return mix(colour(uv), blurred, saturate(d * CORNER_BLUR)) * (1.0 - d * DARKENING);
}

// `Hidden/ChromaticAberrationShader`: green comes from nearer the centre.
@fragment
fn finish(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let from_centre = in.uv * 2.0 - 1.0;
    let shift = from_centre * dot(from_centre, from_centre) * FRINGE
        / vec2<f32>(textureDimensions(picture));
    let c = vignetted(in.uv);
    return vec4(to_linear(vec3(c.r, vignetted(in.uv - shift).g, c.b)), 1.0);
}
