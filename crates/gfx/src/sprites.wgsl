struct View {
    // Viewport width and height, then the pan offset, all in pixels.
    size_pan: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
// Palette indices of the flat frames; 0 is transparent.
@group(0) @binding(1) var flat_atlas: texture_2d<u32>;
// One palette per row.
@group(0) @binding(2) var palette: texture_2d<f32>;

// Keep in step with `lighting_uniform` in sprites.rs.
struct Lighting {
    // xyz: towards the light, length 1; w: ambient.
    direction_ambient: vec4f,
    // x: diffuse, y: specular, z: shininess.
    terms: vec4f,
}

@group(0) @binding(3) var<uniform> lighting: Lighting;
// Per atlas texel of lit frames: the normal, encoded as (n + 1) / 2.
@group(0) @binding(4) var normals: texture_2d<f32>;
// Per atlas texel of lit frames: rows its ground lies nearer than the sprite's.
@group(0) @binding(5) var rows: texture_2d<i32>;
// Palette indices of the lit frames, at the same texels as their normals and rows.
@group(0) @binding(6) var lit_atlas: texture_2d<u32>;

// Towards the camera in the bake's world space (yaw 45°, pitch 30°): halfway vectors use it.
// Keep in step with `VIEW_DIRECTION` in sprites.rs.
const VIEW_DIRECTION: vec3f = vec3f(0.61237244, 0.61237244, 0.5);

// Keep in step with `GROUND_RANGE` and `ground_depth` in terrain.rs.
const GROUND_RANGE: f32 = 32768.0;
// Keep in step with `SHADOW_DARKEN` in sprites.rs.
const SHADOW_DARKEN: f32 = 0.5;

fn ground_depth(row: f32) -> f32 {
    return clamp(0.5 - row / (2.0 * GROUND_RANGE), 0.0, 1.0);
}

struct SpriteOut {
    @builtin(position) position: vec4f,
    @location(0) texel: vec2f,
    // Interpolated from the left edge's row to the right edge's.
    @location(1) depth_row: f32,
    @location(2) @interpolate(flat) palette_row: f32,
    @location(3) @interpolate(flat) remap: vec4f,
    // The ground's lift and whether the sprite lies on it.
    @location(4) @interpolate(flat) floor: vec2f,
    // The world row of the pixel.
    @location(5) world_row: f32,
    // 1 when the pixel is shaded from its normal and has its own depth row.
    @location(6) @interpolate(flat) lit: f32,
    // 1 when the frame is in the lit atlas, shaded or not.
    @location(7) @interpolate(flat) in_lit_atlas: f32,
}

// The depth row of a sprite pixel: its own, or for a sprite lying on the ground at least the
// row of the ground under the pixel, as terrain counts it (screen row plus the level's lift).
fn depth_row(in: SpriteOut) -> f32 {
    if in.lit > 0.5 {
        return in.depth_row + f32(textureLoad(rows, vec2i(floor(in.texel)), 0).r);
    }
    if in.floor.y > 0.5 {
        return max(in.depth_row, in.world_row + in.floor.x);
    }
    return in.depth_row;
}

// A lit pixel's colour: ambient and diffuse scale it, the highlight adds towards white.
fn shade(rgb: vec3f, texel: vec2f) -> vec3f {
    let encoded = textureLoad(normals, vec2i(floor(texel)), 0).rgb;
    let n = normalize(encoded * 2.0 - 1.0);
    let l = lighting.direction_ambient.xyz;
    let h = normalize(l + VIEW_DIRECTION);
    let diffuse = lighting.terms.x * max(dot(n, l), 0.0);
    let highlight = lighting.terms.y * pow(max(dot(n, h), 0.0), lighting.terms.z);
    return clamp(rgb * (lighting.direction_ambient.w + diffuse) + vec3f(highlight), vec3f(0.0), vec3f(1.0));
}

// Keep in step with `TEAM_RANGE` in sprites.rs.
const TEAM_FIRST: u32 = 16u;
const TEAM_LAST: u32 = 31u;

struct Fragment {
    @location(0) colour: vec4f,
    @builtin(frag_depth) depth: f32,
}

@vertex
fn vs_sprite(
    @builtin(vertex_index) index: u32,
    @location(0) top_left: vec2f,
    @location(1) size: vec2f,
    @location(2) atlas_corner: vec2f,
    @location(3) depth_rows: vec2f,
    @location(4) palette_row: f32,
    @location(5) remap: vec4f,
    @location(6) floor: vec2f,
    @location(7) lit: vec2f,
) -> SpriteOut {
    var corners = array<vec2f, 6>(
        vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0),
        vec2f(0.0, 0.0), vec2f(1.0, 1.0), vec2f(0.0, 1.0),
    );
    let corner = corners[index] * size;
    let world = top_left + corner;
    let viewport = view.size_pan.xy;
    let pixel = viewport / 2.0 + view.size_pan.zw + world;
    var out: SpriteOut;
    out.position = vec4f(
        pixel.x / viewport.x * 2.0 - 1.0,
        1.0 - pixel.y / viewport.y * 2.0,
        0.0,
        1.0,
    );
    out.texel = atlas_corner + corner;
    out.depth_row = mix(depth_rows.x, depth_rows.y, corners[index].x);
    out.palette_row = palette_row;
    out.remap = remap;
    out.floor = floor;
    out.world_row = world.y;
    out.lit = lit.x;
    out.in_lit_atlas = lit.y;
    return out;
}

fn frame_index(in: SpriteOut) -> u32 {
    let texel = vec2i(floor(in.texel));
    if in.in_lit_atlas > 0.5 {
        return textureLoad(lit_atlas, texel, 0).r;
    }
    return textureLoad(flat_atlas, texel, 0).r;
}

@fragment
fn fs_body(in: SpriteOut) -> Fragment {
    let index = frame_index(in);
    if index == 0u {
        discard;
    }
    var rgb = textureLoad(palette, vec2i(i32(index), i32(in.palette_row)), 0).rgb;
    // The owner's colour at the palette colour's brightness, as `remap_colour` in sprites.rs.
    if in.remap.w > 0.5 && index >= TEAM_FIRST && index <= TEAM_LAST {
        rgb = in.remap.rgb * max(rgb.r, max(rgb.g, rgb.b));
    }
    if in.lit > 0.5 {
        rgb = shade(rgb, in.texel);
    }
    var out: Fragment;
    out.colour = vec4f(rgb, 1.0);
    out.depth = ground_depth(depth_row(in));
    return out;
}

@fragment
fn fs_shadow(in: SpriteOut) -> Fragment {
    if frame_index(in) == 0u {
        discard;
    }
    var out: Fragment;
    // Blended over what is there: keeps 1 - SHADOW_DARKEN of it.
    out.colour = vec4f(0.0, 0.0, 0.0, SHADOW_DARKEN);
    out.depth = ground_depth(depth_row(in));
    return out;
}
