// Scène voxel : éclairage directionnel, occlusion ambiante cuite (shade) et brouillard de distance.

struct Camera {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    fog_color: vec4<f32>,
    // x = distance de début du brouillard, y = distance de fin, z/w non utilisés.
    fog_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var atlas_texture: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) shade: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light: f32,
    @location(2) view_distance: f32,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let world_position = vec4<f32>(input.position, 1.0);
    output.clip_position = camera.view_proj * world_position;
    output.uv = input.uv;

    let normal = normalize(input.normal);
    let sun = normalize(camera.sun_dir.xyz);
    let diffuse = max(dot(normal, sun), 0.0);
    // La teinte cuite (orientation de face + occlusion ambiante) est modulée par le soleil.
    output.light = input.shade * (0.82 + 0.34 * diffuse);

    output.view_distance = length(input.position - camera.camera_pos.xyz);
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas_texture, atlas_sampler, input.uv);
    let lit = texel.rgb * input.light;

    let fog_start = camera.fog_params.x;
    let fog_end = camera.fog_params.y;
    let fog_factor = clamp((input.view_distance - fog_start) / max(fog_end - fog_start, 0.001), 0.0, 1.0);
    let color = mix(lit, camera.fog_color.rgb, fog_factor * fog_factor);
    return vec4<f32>(color, 1.0);
}
