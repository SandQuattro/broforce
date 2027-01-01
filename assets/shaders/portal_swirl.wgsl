// `Custom/PortalDistort`: bends the picture around the portal of Hell. The
// texture `portaldistort` points to its middle, but the original adds its two
// numbers to the coordinates of the screen, where the quad lies on its side:
// so the picture turns.

struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct Swirl {
    into_quad: mat3x3<f32>,
    strength: f32,
    _pad: vec3<f32>,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_pixels: sampler;
@group(0) @binding(2) var<uniform> swirl: Swirl;

// How far the texture points inwards, times its mask, in rings from the middle
// to the edge.
const RINGS = 12u;

fn bend(radius: f32) -> f32 {
    var rings = array<f32, RINGS>(
        0.0, 0.005, 0.022, 0.050, 0.079, 0.089, 0.076, 0.050, 0.025, 0.008, 0.0, 0.0,
    );
    let ring = max(radius * 10.0 - 0.5, 0.0);
    let i = min(u32(ring), RINGS - 2u);
    return mix(rings[i], rings[i + 1u], saturate(ring - f32(i)));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let place = swirl.into_quad * vec3(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, 1.0);
    let quad = place.xy / place.z;
    let radius = max(length(quad), 0.0001);
    let shift = -quad / radius * bend(radius) * swirl.strength;
    return textureSampleLevel(picture, picture_pixels, in.uv + vec2(shift.x, -shift.y), 0.0);
}
