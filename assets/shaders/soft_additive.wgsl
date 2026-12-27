// `Particles/Additive (Soft)`: `One OneMinusSrcColor`, so each channel brightens
// what is behind it by itself.

// The left edge and the width of the cell on the sheet.
@group(2) @binding(0) var<uniform> cell: vec4<f32>;
@group(2) @binding(1) var sheet: texture_2d<f32>;
@group(2) @binding(2) var pixels: sampler;

@fragment
fn fragment(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let color = textureSample(sheet, pixels, vec2<f32>(cell.x + uv.x * cell.y, uv.y));
    return vec4<f32>(color.rgb * color.a, color.a);
}
