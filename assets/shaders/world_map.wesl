// The globe of the world map: the shaders `Custom/Fake3D` and its variants,
// `PixelWater`, `MapBorder`, `Spritesheet-2layer`, `ScrollingTexture`,
// `wavingFlag`, and those of the particles. The original draws in gamma space,
// so the textures hold its numbers and the cameras of the map mix them as they
// are.
import bevy_sprite_render::mesh2d::functions::{
    get_world_from_local, mesh2d_normal_local_to_world, mesh2d_position_world_to_clip,
};
import bevy_sprite_render::mesh2d::view_bindings::{view, globals};

struct Look {
    // `_Color`.
    colour: vec4<f32>,
    // `_Shadow`; `_AlphaTest`.
    shadow: vec4<f32>,
    // `_FresCol`, `_FresPow`.
    rim: vec4<f32>,
    // `_SpecCol`, `_SpecPow`.
    shine: vec4<f32>,
    // `_MainTex_ST`; for the scrolling dust the speed and `_DistortStr`; `w` is
    // `_Progress` of a land that changes.
    tiles: vec4<f32>,
    // The helicopter that bends the trees.
    helicopter: vec4<f32>,
}

@group(2) @binding(0) var<uniform> look: Look;
@group(2) @binding(1) var picture: texture_2d<f32>;
@group(2) @binding(2) var picture_tiles: sampler;
@group(2) @binding(3) var light: texture_2d<f32>;
@group(2) @binding(4) var smooth_tiles: sampler;
@group(2) @binding(5) var bumps_1: texture_2d<f32>;
@group(2) @binding(6) var bumps_2: texture_2d<f32>;
@group(2) @binding(7) var sky: texture_cube<f32>;

// `WorldCamera.lightTransform`: the direction to the light in the space of the
// camera, which looks along -z here.
const TO_LIGHT = vec3(0.1681, 0.6465, 0.7441);

struct Vertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) light_uv: vec2<f32>,
    // The colour of the vertex, or the tangent of the water.
    @location(4) extra: vec4<f32>,
}

struct Point {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) light_uv: vec2<f32>,
    @location(4) extra: vec4<f32>,
    @location(5) shade: vec3<f32>,
}

fn to_light() -> vec3<f32> {
    return normalize((view.world_from_view * vec4(TO_LIGHT, 0.0)).xyz);
}

// Unity measures `v` upwards.
fn flip(uv: vec2<f32>) -> vec2<f32> {
    return vec2(uv.x, 1.0 - uv.y);
}

// `Custom/Fake3DTree`: the wind, stronger under the helicopter.
fn sway(place: vec3<f32>, colour: vec2<f32>) -> vec3<f32> {
    let away = look.helicopter.xyz - place;
    let near = saturate((sqrt(dot(away, away) + 1.0) - 2.0) / (1.2 - 2.0));
    let k = near * near;
    let strength = k * 9.0 + 1.0;
    let swing = sin(strength * (globals.time + colour) * 5.0) * 0.0025 * strength;
    return place - away * k * colour.x * 0.2 + vec3(swing * colour, 0.0);
}

fn project(vertex: Vertex, local: vec3<f32>) -> Point {
    var out: Point;
    out.place = (get_world_from_local(vertex.instance) * vec4(local, 1.0)).xyz;
@if(SWAYS)
    out.place = sway(out.place, vertex.extra.xy);
    out.clip = mesh2d_position_world_to_clip(vec4(out.place, 1.0));
    out.normal = normalize(mesh2d_normal_local_to_world(vertex.normal, vertex.instance));
    out.uv = vertex.uv;
    out.light_uv = vertex.light_uv;
    out.extra = vertex.extra;
    let lit = saturate(dot(out.normal, to_light()));
    out.shade = mix(look.shadow.rgb, look.colour.rgb, lit);
    return out;
}

@vertex
fn solid(vertex: Vertex) -> Point {
    return project(vertex, vertex.position);
}

@vertex
fn cloth(vertex: Vertex) -> Point {
    let x = vertex.uv.x;
    let t = globals.time;
    var local = vertex.position;
    local.x += sin(x * 3.7 - 7.23 * t) * 0.08 * x;
    local.z += sin(x * 8.37 - 11.17 * t) * 0.03 * x;
    return project(vertex, local);
}

// Behind everything solid.
@vertex
fn backdrop(vertex: Vertex) -> Point {
    var out = project(vertex, vertex.position);
    out.clip.z = 0.0;
    return out;
}

fn to_eye(place: vec3<f32>) -> vec3<f32> {
    return normalize(view.world_position - place);
}

fn lightmap(uv: vec2<f32>) -> vec3<f32> {
    // Sampled for all, for the derivatives.
    let c = textureSample(light, smooth_tiles, flip(uv));
    return select(vec3(1.0), c.rgb * c.a * 5.0, uv.x >= 0.0);
}

@fragment
fn lit(in: Point) -> @location(0) vec4<f32> {
    let texel = textureSample(picture, picture_tiles, flip(in.uv));
    let baked = lightmap(in.light_uv);
    if texel.a < look.shadow.a {
        discard;
    }
    let n = normalize(in.normal);
    let eye = to_eye(in.place);
    let rim = pow(1.0 - saturate(dot(n, eye)), look.rim.a) * look.rim.rgb;
    var c = saturate(rim * in.shade + 2.0 * texel.rgb * in.shade) * baked;
    let half_way = normalize(eye + to_light());
    c += pow(saturate(dot(n, half_way)), look.shine.a) * look.shine.rgb * texel.a;
    return vec4(saturate(c), 1.0);
}

// `Custom/Fake3DTransition`: spots of the new land grow over the old one.
@fragment
fn changing(in: Point) -> @location(0) vec4<f32> {
    let old = textureSample(picture, picture_tiles, flip(in.uv)).rgb;
    let new_ = textureSample(bumps_1, picture_tiles, flip(in.uv)).rgb;
    let spots = textureSample(bumps_2, picture_tiles, flip(in.uv * 10.0)).a;
    let texel = mix(old, new_, saturate((spots - (1.0 - look.tiles.w)) * 1000.0));
    let baked = lightmap(in.light_uv);
    let rim = pow(1.0 - saturate(dot(normalize(in.normal), to_eye(in.place))), look.rim.a);
    let c = saturate(rim * look.rim.rgb * in.shade + 2.0 * texel * in.shade) * baked;
    return vec4(saturate(c), 1.0);
}

// Two components of a normal; `x` is packed as in DXT5.
fn bump(c: vec4<f32>) -> vec2<f32> {
    return vec2(c.x * c.w, c.y);
}

@fragment
fn water(in: Point) -> @location(0) vec4<f32> {
    let t = globals.time;
    let uv = in.uv * 4.0;
    let a = bump(textureSample(bumps_1, picture_tiles, flip(uv + fract(t * vec2(0.01, 0.01)))));
    let b = bump(textureSample(bumps_2, picture_tiles, flip(uv + fract(t * vec2(-0.005, -0.01)))));
    let texel = textureSample(picture, picture_tiles, flip(in.uv)).rgb;
    let baked = lightmap(in.light_uv);

    let slope = a * 2.0 - 1.0;
    let depth = sqrt(1.0 - min(dot(slope, slope), 1.0));
    let both = normalize(vec3(2.0 * (a + b) - 2.0, depth));
    let flat_ = vec3(0.5, 0.5, 1.0);
    let wave = 0.3 * (both - flat_) + flat_;
    let up = normalize(in.normal);
    let along = normalize(in.extra.xyz);
    let across = cross(up, along) * in.extra.w;
    let n = normalize(along * wave.x + across * wave.y + up * wave.z);

    let eye = to_eye(in.place);
    let seen = textureSample(sky, smooth_tiles, reflect(-eye, n)).rgb;
    let spark = step(2.95, seen.r + seen.g + seen.b);
    let rim = pow(1.0 - saturate(dot(n, eye)), look.rim.a);
    let shade = mix(look.shadow.rgb, look.colour.rgb, saturate(dot(n, to_light())));
    var c = texel * 2.0 * shade + seen * rim * look.rim.rgb;
    c = c * baked + rim * look.rim.rgb + spark * look.shine.rgb;
    return vec4(saturate(c), 1.0);
}

// A texture that runs, times the colour: the borders, the flag, the glows.
@fragment
fn plain(in: Point) -> @location(0) vec4<f32> {
    let uv = in.uv * look.tiles.xy + globals.time * look.tiles.zw;
    return textureSample(picture, picture_tiles, flip(uv)) * look.colour;
}

// Two frames of a sheet, one above the other, six a second.
@fragment
fn waves(in: Point) -> @location(0) vec4<f32> {
    let frames = 16.0;
    let turn = globals.time * 6.0;
    let first = floor(fract(turn / frames) * frames);
    let uv = vec2(in.uv.x, (in.uv.y + first) / frames);
    let c = textureSample(picture, picture_tiles, flip(uv));
    return saturate(c + c) * look.colour;
}

@fragment
fn dust(in: Point) -> @location(0) vec4<f32> {
    let bend = textureSample(light, smooth_tiles, flip(in.uv)).xy * 2.0 - 1.0;
    let uv = in.uv + fract(globals.time * look.tiles.xy) + bend * look.tiles.z;
    return textureSample(picture, picture_tiles, flip(uv)) * look.colour * in.extra;
}

// The particles have their colours in the vertices.
@fragment
fn specks(in: Point) -> @location(0) vec4<f32> {
    return textureSample(picture, picture_tiles, flip(in.uv)) * in.extra;
}

// `Custom/GeneralUI`: a part of a sheet with dark lines that run down.
@fragment
fn scanned(in: Point) -> @location(0) vec4<f32> {
    let uv = look.tiles.xy + in.uv * look.tiles.zw;
    let c = textureSample(picture, picture_tiles, flip(uv));
    let row = floor((uv.y * 30.0 + fract(globals.time)) * 4.0);
    let line = select(1.0, 0.812, fract(row * 0.5) > 0.25);
    return vec4(c.rgb * line, c.a);
}
