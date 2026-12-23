// One triangle over the whole target, each pixel the average of a square of the scene's.

@group(0) @binding(0) var scene: texture_2d<f32>;
// x: how many scene pixels a side of a target pixel covers.
@group(0) @binding(1) var<uniform> samples: vec4u;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let first = vec2u(position.xy) * samples.x;
    var sum = vec3f(0.0);
    for (var y = 0u; y < samples.x; y++) {
        for (var x = 0u; x < samples.x; x++) {
            sum += textureLoad(scene, first + vec2u(x, y), 0).rgb;
        }
    }
    return vec4f(sum / f32(samples.x * samples.x), 1.0);
}
