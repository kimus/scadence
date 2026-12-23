@group(0) @binding(0) var model: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex fn vs(@builtin(vertex_index) i: u32) -> Vertex {
    let uv = array(vec2(0.0, 0.0), vec2(0.0, 2.0), vec2(2.0, 0.0))[i];
    return Vertex(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

@fragment fn fs(v: Vertex) -> @location(0) vec4<f32> {
    return textureSample(model, linear_sampler, v.uv);
}
