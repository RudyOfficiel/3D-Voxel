// Ciel : dégradé vertical plein écran (horizon pâle vers zénith bleu).

struct SkyOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) height: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> SkyOutput {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[index];
    var output: SkyOutput;
    output.clip_position = vec4<f32>(p, 0.9999, 1.0);
    output.height = p.y;
    return output;
}

@fragment
fn fs_main(input: SkyOutput) -> @location(0) vec4<f32> {
    let horizon = vec3<f32>(0.62, 0.78, 0.90);
    let zenith = vec3<f32>(0.11, 0.32, 0.72);
    let t = smoothstep(-0.15, 1.0, input.height);
    let color = mix(horizon, zenith, t);
    return vec4<f32>(color, 1.0);
}
