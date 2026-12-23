struct Uniforms {
    // xy: viewport size, zw: top-left corner of the frame in pixels.
    viewport_origin: vec4f,
    // xy: frame size in pixels, z: depth range.
    size_range: vec4f,
    // rgb: team colour, a: 1 when enabled.
    team: vec4f,
    light: vec4f,
    // xy: first and last remap index.
    remap: vec4u,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var color_index: texture_2d<u32>;
@group(0) @binding(2) var normal_map: texture_2d<f32>;
@group(0) @binding(3) var depth_map: texture_2d<f32>;
@group(0) @binding(4) var palette_map: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4f,
    @location(0) texel: vec2f,
};

struct FragmentOut {
    @location(0) color: vec4f,
    @builtin(frag_depth) depth: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    let corner = vec2f(f32(index & 1u), f32((index >> 1u) & 1u));
    let texel = corner * u.size_range.xy;
    let pixel = u.viewport_origin.zw + texel;
    let size = u.viewport_origin.xy;
    var out: VertexOut;
    out.position = vec4f(pixel.x / size.x * 2.0 - 1.0, 1.0 - pixel.y / size.y * 2.0, 0.0, 1.0);
    out.texel = texel;
    return out;
}

fn luma(color: vec3f) -> f32 {
    return dot(color, vec3f(0.299, 0.587, 0.114));
}

fn palette_color(index: u32) -> vec3f {
    return textureLoad(palette_map, vec2i(i32(index), 0), 0).rgb;
}

@fragment
fn fs_main(in: VertexOut) -> FragmentOut {
    let texel = vec2i(floor(in.texel));
    let index = textureLoad(color_index, texel, 0).r;
    if index == 0u {
        discard;
    }

    var base = palette_color(index);
    if u.team.a > 0.0 && index >= u.remap.x && index <= u.remap.y {
        let reference = max(luma(palette_color(u.remap.x)), 0.001);
        base = clamp(u.team.rgb * luma(base) / reference, vec3f(0.0), vec3f(1.0));
    }

    let normal = normalize(textureLoad(normal_map, texel, 0).rgb * 2.0 - 1.0);
    let lit = 0.45 + 0.75 * max(dot(normal, normalize(u.light.xyz)), 0.0);

    var out: FragmentOut;
    out.color = vec4f(base * min(lit, 1.0), 1.0);
    let view_z = textureLoad(depth_map, texel, 0).r;
    out.depth = clamp(0.5 + view_z / (2.0 * u.size_range.z), 0.0, 1.0);
    return out;
}
