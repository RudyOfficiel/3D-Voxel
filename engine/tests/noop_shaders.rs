//! Validation des shaders WGSL et des pipelines sans GPU, avec le backend `noop` de wgpu.
//!
//! Lancer avec : `cargo test -p astral-engine --features noop --test noop_shaders`

#![cfg(feature = "noop")]

use astral_engine::renderer::pipeline::create_scene_pipelines;
use astral_engine::renderer::texture::{GpuTexture, generate_atlas};
use astral_engine::renderer::{DEPTH_FORMAT, apply_textures_delta};
use astral_engine::voxel::block::tile;

fn noop_device() -> (wgpu::Device, wgpu::Queue) {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::NOOP;
    descriptor.backend_options.noop.enable = true;
    let instance = wgpu::Instance::new(descriptor);
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("adaptateur noop");
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .expect("device noop")
}

#[test]
fn wgsl_shaders_and_pipelines_validate() {
    let (device, queue) = noop_device();
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);

    for format in [
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ] {
        let pipelines = create_scene_pipelines(&device, format);
        // Le pipeline d'eau est créé avec le même shader (entrée `fs_water`) et le mélange alpha.
        let _ = &pipelines.water_pipeline;
        // Les dispositions servent à créer des bind groups réels : on vérifie qu'elles sont valides.
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera_test"),
            size: 320,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera_test"),
            layout: &pipelines.camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let atlas = GpuTexture::from_rgba8(
            &device,
            &queue,
            "atlas_test",
            tile::ATLAS_WIDTH,
            tile::ATLAS_HEIGHT,
            &generate_atlas(),
        );
        let atlas_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas_test"),
            layout: &pipelines.atlas_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas.sampler),
                },
            ],
        });
        let _ = (camera_bind_group, atlas_bind_group);
    }

    let error = pollster::block_on(error_scope.pop());
    assert!(error.is_none(), "validation wgpu échouée : {error:?}");
}

#[test]
fn ui_texture_deltas_are_applied_and_cleared() {
    let (device, queue) = noop_device();
    let mut renderer = egui_wgpu::Renderer::new(
        &device,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        egui_wgpu::RendererOptions {
            msaa_samples: 1,
            depth_stencil_format: Some(DEPTH_FORMAT),
            ..Default::default()
        },
    );
    // Une passe egui hors écran produit un delta de textures (police par défaut).
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        ..Default::default()
    };
    let output = ctx.run_pass(input, |ctx| {
        egui::Area::new(egui::Id::unique("test"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Test");
            });
    });
    let mut delta = output.textures_delta;
    assert!(
        !delta.set.is_empty(),
        "egui doit fournir au moins la texture de police"
    );
    apply_textures_delta(&mut renderer, &device, &queue, &mut delta);
    assert!(
        delta.set.is_empty() && delta.free.is_empty(),
        "le delta doit être appliqué puis vidé"
    );
}
