// Ciel : dégradé zénith / horizon reconstruit depuis la direction du regard, lueur chaude
// à l'horizon, disques du soleil et de la lune, étoiles la nuit. Les couleurs et les
// positions viennent des uniformes du cycle jour/nuit.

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
    fog_params: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    // x = étoiles, y = disque solaire, z = disque lunaire, w = lueur à l'horizon.
    sky_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;

struct SkyOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) ndc: vec2<f32>,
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
    output.ndc = p;
    return output;
}

// Hash 3D sans sinus (Dave Hoskins) : stabilité et rapidité des étoiles.
fn hash13(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

@fragment
fn fs_main(input: SkyOutput) -> @location(0) vec4<f32> {
    // Direction du regard : point à l'infini (plan lointain) moins la position de la caméra.
    let far_clip = vec4<f32>(input.ndc, 1.0, 1.0);
    let world = camera.inv_view_proj * far_clip;
    let dir = normalize(world.xyz / world.w - camera.camera_pos.xyz);

    let zenith = camera.sky_zenith.rgb;
    let horizon = camera.sky_horizon.rgb;
    let fog = camera.fog_color.rgb;

    // Dégradé : horizon clair vers le zénith bleu, plus lent près de l'horizon.
    let up = max(dir.y, 0.0);
    let height = sqrt(smoothstep(0.0, 0.60, up));
    var color = mix(horizon, zenith, height);
    // Sous l'horizon : couleur du brouillard (les chunks lointains s'y fondent).
    color = mix(color, fog, smoothstep(0.0, 0.18, -dir.y));

    let sun_dir = normalize(camera.sun_dir.xyz);
    let moon_dir = normalize(camera.moon_dir.xyz);
    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let glow_amount = camera.sky_params.w;

    // Lueur chaude autour de l'azimut du soleil près de l'horizon (aube, coucher).
    // Uniquement quand elle existe (soleil bas) pour ne rien coûter à midi.
    if glow_amount > 0.002 {
        let g2 = sun_dot * sun_dot;
        let g4 = g2 * g2;
        let glow = g4 * g2 * exp(-abs(dir.y) * 4.5) * glow_amount;
        color += horizon * glow * 0.55 + vec3<f32>(1.0, 0.55, 0.25) * glow * 0.35 * glow_amount;
    }

    // Disque solaire et halo (puissances calculées par multiplications : coût réduit).
    let sun_visible = camera.sky_params.y;
    if sun_visible > 0.001 && sun_dot > 0.86 {
        let s2 = sun_dot * sun_dot;
        let s4 = s2 * s2;
        let s8 = s4 * s4;
        let s16 = s8 * s8;
        let s32 = s16 * s16;
        let s64 = s32 * s32;
        let s128 = s64 * s64;
        let disc = smoothstep(0.99930, 0.99965, sun_dot) * sun_visible;
        let halo = s128 * s32 * s16 * s4 * 0.35 * sun_visible;
        let warm = mix(
            vec3<f32>(1.0, 0.93, 0.78),
            vec3<f32>(1.0, 0.58, 0.30),
            clamp(glow_amount, 0.0, 1.0),
        );
        color += warm * (disc * 1.15 + halo);
    }

    // Disque lunaire et son halo pâle.
    let moon_visible = camera.sky_params.z;
    if moon_visible > 0.001 {
        let moon_dot = max(dot(dir, moon_dir), 0.0);
        if moon_dot > 0.90 {
            let m2 = moon_dot * moon_dot;
            let m4 = m2 * m2;
            let m8 = m4 * m4;
            let m16 = m8 * m8;
            let m32 = m16 * m16;
            let m64 = m32 * m32;
            let m128 = m64 * m64;
            let disc = smoothstep(0.99955, 0.99980, moon_dot) * moon_visible;
            let halo = m128 * m64 * m16 * m8 * m4 * 0.22 * moon_visible;
            color += vec3<f32>(0.82, 0.88, 1.0) * (disc * 1.10 + halo);
        }
    }

    // Étoiles : petits points sur une grille de directions, visibles seulement la nuit.
    let stars_amount = camera.sky_params.x;
    if stars_amount > 0.001 && dir.y > 0.0 {
        let p = dir * 190.0;
        let cell = floor(p);
        let local = fract(p) - 0.5;
        let rnd = hash13(cell);
        let star = step(0.9965, rnd) * (1.0 - smoothstep(0.10, 0.50, length(local)));
        color += vec3<f32>(0.85, 0.90, 1.0) * star * stars_amount * smoothstep(0.02, 0.22, dir.y);
    }

    return vec4<f32>(color, 1.0);
}
