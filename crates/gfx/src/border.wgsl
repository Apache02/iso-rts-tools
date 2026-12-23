// A rectangle's border: one quad over the rectangle and its border, without the inside.

struct Border {
    // Left, top, right and bottom of the inside, in target pixels.
    inside: vec4f,
    colour: vec4f,
    // Width and height of the target in pixels.
    size: vec2f,
    width: f32,
}

@group(0) @binding(0) var<uniform> border: Border;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    var corners = array<vec2f, 6>(
        vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0),
        vec2f(0.0, 0.0), vec2f(1.0, 1.0), vec2f(0.0, 1.0),
    );
    let low = border.inside.xy - border.width;
    let high = border.inside.zw + border.width;
    let pixel = mix(low, high, corners[index]);
    let clip = pixel / border.size * 2.0 - 1.0;
    return vec4f(clip.x, -clip.y, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4f) -> @location(0) vec4f {
    if all(position.xy > border.inside.xy) && all(position.xy < border.inside.zw) {
        discard;
    }
    return border.colour;
}
