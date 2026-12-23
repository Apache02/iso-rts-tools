struct View {
    // Viewport width and height, then the pan offset, all in pixels.
    size_pan: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
// R: palette index (0 is transparent), G: z of the pixel's ground above the diamond's bottom.
@group(0) @binding(1) var atlas: texture_2d<u32>;
@group(0) @binding(2) var palette: texture_2d<f32>;

// Keep in step with `GROUND_RANGE` and `ground_depth` in terrain.rs.
const GROUND_RANGE: f32 = 32768.0;
const KIND_TILE: u32 = 1u;

fn ground_depth(row: f32) -> f32 {
    return clamp(0.5 - row / (2.0 * GROUND_RANGE), 0.0, 1.0);
}

fn clip(world: vec2f) -> vec4f {
    let size = view.size_pan.xy;
    let pixel = size / 2.0 + view.size_pan.zw + world;
    return vec4f(pixel.x / size.x * 2.0 - 1.0, 1.0 - pixel.y / size.y * 2.0, 0.0, 1.0);
}

struct FillOut {
    @builtin(position) position: vec4f,
    @location(0) texel: vec2f,
    @location(1) colour: vec4f,
    @location(2) world_row: f32,
    @location(3) @interpolate(flat) bottom: f32,
    @location(4) @interpolate(flat) kind: u32,
    // Rows the cell is raised by its level; depth counts rows as at level 0.
    @location(5) @interpolate(flat) lift: f32,
    // Blended over the colour by its alpha.
    @location(6) @interpolate(flat) tint: vec4f,
}

struct Fragment {
    @location(0) colour: vec4f,
    @builtin(frag_depth) depth: f32,
}

@vertex
fn vs_fill(
    @location(0) world: vec2f,
    @location(1) texel: vec2f,
    @location(2) colour: vec4f,
    @location(3) bottom: f32,
    @location(4) kind: u32,
    @location(5) lift: f32,
    @location(6) tint: vec4f,
) -> FillOut {
    var out: FillOut;
    out.position = clip(world);
    out.texel = texel;
    out.colour = colour;
    out.world_row = world.y;
    out.bottom = bottom;
    out.kind = kind;
    out.lift = lift;
    out.tint = tint;
    return out;
}

@fragment
fn fs_fill(in: FillOut) -> Fragment {
    var out: Fragment;
    if in.kind == KIND_TILE {
        let texel = textureLoad(atlas, vec2i(floor(in.texel)), 0);
        if texel.r == 0u {
            discard;
        }
        out.colour = vec4f(textureLoad(palette, vec2i(i32(texel.r), 0), 0).rgb, 1.0);
        out.depth = ground_depth(in.bottom - f32(texel.g) + in.lift);
    } else {
        out.colour = in.colour;
        out.depth = ground_depth(in.world_row + in.lift);
    }
    out.colour = vec4f(mix(out.colour.rgb, in.tint.rgb, in.tint.a), 1.0);
    return out;
}

struct LineOut {
    @builtin(position) position: vec4f,
    @location(0) colour: vec4f,
}

@vertex
fn vs_line(@location(0) world: vec2f, @location(1) colour: vec4f) -> LineOut {
    var out: LineOut;
    out.position = clip(world);
    out.colour = colour;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4f {
    return in.colour;
}
