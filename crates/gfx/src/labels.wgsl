// Labels on the map: one quad per character, from a glyph atlas whose red channel is the glyph's
// coverage. White glyphs with a black outline one font pixel wide.

struct View {
    // Viewport width and height, then the pan offset, all in pixels (as the terrain's).
    size_pan: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var atlas: texture_2d<f32>;

struct Out {
    @builtin(position) position: vec4f,
    // In font pixels from the glyph's top left corner; the outline lies outside.
    @location(0) pixel: vec2f,
    // Left, top, width and height of the glyph in the atlas.
    @location(1) @interpolate(flat) rect: vec4u,
}

@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) corner: vec2f,
    @location(1) rect: vec4u,
) -> Out {
    var corners = array<vec2f, 6>(
        vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0),
        vec2f(0.0, 0.0), vec2f(1.0, 1.0), vec2f(0.0, 1.0),
    );
    // One font pixel is one world pixel; the outline takes one more on every side.
    let along = corners[index] * (vec2f(rect.zw) + 2.0) - 1.0;
    let screen = view.size_pan.xy;
    let pixel = screen / 2.0 + view.size_pan.zw + corner + along;
    var out: Out;
    out.position = vec4f(pixel.x / screen.x * 2.0 - 1.0, 1.0 - pixel.y / screen.y * 2.0, 0.0, 1.0);
    out.pixel = along;
    out.rect = rect;
    return out;
}

// The glyph's coverage at a pixel of it; none outside, where the atlas has other glyphs.
fn coverage(rect: vec4u, pixel: vec2i) -> f32 {
    if any(pixel < vec2i(0)) || any(pixel >= vec2i(rect.zw)) {
        return 0.0;
    }
    return textureLoad(atlas, vec2i(rect.xy) + pixel, 0).r;
}

@fragment
fn fs_main(in: Out) -> @location(0) vec4f {
    let pixel = vec2i(floor(in.pixel));
    let white = coverage(in.rect, pixel);
    var covered = white;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            covered = max(covered, coverage(in.rect, pixel + vec2i(x, y)));
        }
    }
    // Premultiplied, as much as the glyph or its outline covers.
    return vec4f(vec3f(white), covered);
}
