// Scène voxel : éclairage directionnel soleil + lune, lumière ambiante, teinte cuite (shade)
// et brouillard de distance. Les uniformes sont remplis par le cycle jour/nuit du moteur.

struct Camera {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    moon_dir: vec4<f32>,
    sun_color: vec4<f32>,
    moon_color: vec4<f32>,
    ambient_color: vec4<f32>,
    fog_color: vec4<f32>,
    // x = distance de début du brouillard, y = distance de fin, z = temps écoulé (secondes).
    fog_params: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    // x = étoiles, y = disque solaire, z = disque lunaire, w = lueur à l'horizon.
    sky_params: vec4<f32>,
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
    @location(1) light: vec3<f32>,
    @location(2) view_distance: f32,
    @location(3) world_position: vec3<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let world_position = vec4<f32>(input.position, 1.0);
    output.clip_position = camera.view_proj * world_position;
    output.uv = input.uv;

    let normal = normalize(input.normal);
    let sun = normalize(camera.sun_dir.xyz);
    let moon = normalize(camera.moon_dir.xyz);
    let sun_diffuse = max(dot(normal, sun), 0.0);
    let moon_diffuse = max(dot(normal, moon), 0.0);
    // La teinte cuite (orientation de face + occlusion ambiante) module l'éclairage :
    // ambiance + soleil (jour, aube, coucher) + lune (nuit).
    let direct = camera.sun_color.rgb * sun_diffuse + camera.moon_color.rgb * moon_diffuse;
    output.light = input.shade * (camera.ambient_color.rgb + direct);

    output.view_distance = length(input.position - camera.camera_pos.xyz);
    output.world_position = input.position;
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

// Eau transparente : même éclairage et même brouillard, mais l'alpha vient de la tuile
// (environ 190/255) et le mélange alpha est activé par le pipeline `water_pipeline`.
@fragment
fn fs_water(input: VertexOutput) -> @location(0) vec4<f32> {
    // Ondulation lente de la texture : l'eau qui coule ondule en surface.
    let time = camera.fog_params.z;
    let ripple = vec2<f32>(
        sin(time * 1.7 + input.world_position.x * 1.9 + input.world_position.z * 1.3),
        cos(time * 1.3 + input.world_position.z * 2.1 + input.world_position.y * 1.7),
    ) * 0.0014;
    let texel = textureSample(atlas_texture, atlas_sampler, input.uv + ripple);
    let lit = texel.rgb * input.light;

    let fog_start = camera.fog_params.x;
    let fog_end = camera.fog_params.y;
    let fog_factor = clamp((input.view_distance - fog_start) / max(fog_end - fog_start, 0.001), 0.0, 1.0);
    let color = mix(lit, camera.fog_color.rgb, fog_factor * fog_factor);
    return vec4<f32>(color, texel.a);
}
