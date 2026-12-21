//! Rendu 3D wgpu : ciel, scène voxel éclairée, entités et interface egui.

pub mod egui_host;
pub mod gpu;
pub mod mesh;
pub mod texture;

use std::collections::HashMap;
use std::mem::size_of;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use winit::window::Window;

use crate::core::{EngineError, Result};
use crate::voxel::block::tile;
use crate::voxel::chunk::ChunkPos;
use gpu::GpuContext;
use mesh::{DynamicMesh, GpuMesh, MeshData, Vertex};
use texture::{GpuTexture, generate_atlas};

pub use egui_host::{EguiHost, UiFrame};

/// Format du tampon de profondeur.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Direction (normalisée à l'usage) du soleil : la lumière vient de ce vecteur.
pub const SUN_DIRECTION: [f32; 3] = [0.45, 0.80, 0.35];
/// Couleur linéaire de l'horizon (assortie au ciel et au brouillard).
pub const HORIZON_COLOR: [f32; 3] = [0.62, 0.78, 0.90];

/// Uniformes de la caméra et de l'ambiance pour une trame.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun_dir: [f32; 4],
    fog_color: [f32; 4],
    fog_params: [f32; 4],
}

/// Données de caméra et d'ambiance transmises au renderer.
#[derive(Debug, Clone, Copy)]
pub struct CameraFrame {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub sun_dir: Vec3,
    pub fog_color: [f32; 3],
    /// Distance où le brouillard commence.
    pub fog_start: f32,
    /// Distance où le brouillard est total.
    pub fog_end: f32,
}

impl CameraFrame {
    fn to_uniform(self) -> CameraUniform {
        CameraUniform {
            view_proj: self.view_proj.to_cols_array_2d(),
            camera_pos: [self.eye.x, self.eye.y, self.eye.z, 1.0],
            sun_dir: [self.sun_dir.x, self.sun_dir.y, self.sun_dir.z, 0.0],
            fog_color: [self.fog_color[0], self.fog_color[1], self.fog_color[2], 1.0],
            fog_params: [self.fog_start, self.fog_end, 0.0, 0.0],
        }
    }
}

/// Tout ce qu'il faut dessiner pour une trame.
pub struct FrameData<'a> {
    pub camera: CameraFrame,
    /// Maillage des entités (personnage, créatures, contour), réécrit chaque trame.
    pub entities: Option<&'a MeshData>,
    /// Interface egui tessellée.
    pub ui: Option<&'a UiFrame>,
}

/// Renderer principal : possède le contexte GPU, les pipelines et les maillages des chunks.
pub struct Renderer {
    gpu: GpuContext,
    depth_view: wgpu::TextureView,
    scene_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    atlas: GpuTexture,
    atlas_bind_group: wgpu::BindGroup,
    chunk_meshes: HashMap<ChunkPos, GpuMesh>,
    entity_mesh: DynamicMesh,
    ui_renderer: egui_wgpu::Renderer,
}

impl Renderer {
    /// Initialise le contexte GPU et tous les pipelines pour une fenêtre.
    pub fn new(window: Arc<Window>, vsync: bool) -> Result<Self> {
        let gpu = GpuContext::new(window, vsync)?;
        let device = &gpu.device;
        let queue = &gpu.queue;
        let color_format = gpu.config.format;
        let (width, height) = gpu.size();
        let depth_view = create_depth_view(device, width, height);

        // --- Groupe 0 : caméra ---
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera_uniform"),
            size: size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera_bind_group"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        // --- Groupe 1 : atlas de textures ---
        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atlas_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let atlas_pixels = generate_atlas();
        let atlas = GpuTexture::from_rgba8(
            device,
            queue,
            "atlas",
            tile::ATLAS_WIDTH,
            tile::ATLAS_HEIGHT,
            &atlas_pixels,
        );
        let atlas_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas_bind_group"),
            layout: &atlas_layout,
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

        // --- Pipelines ---
        let scene_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/scene.wgsl"));
        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene_layout"),
            bind_group_layouts: &[Some(&camera_layout), Some(&atlas_layout)],
            immediate_size: 0,
        });
        let scene_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene_pipeline"),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &scene_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(Vertex::layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &scene_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let sky_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/sky.wgsl"));
        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky_layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky_pipeline"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let ui_renderer = egui_wgpu::Renderer::new(
            device,
            color_format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None,
                ..Default::default()
            },
        );
        let entity_mesh = DynamicMesh::new(device, 4096, 6144);
        log::info!(
            "Renderer prêt : {} (format {:?}, {}×{})",
            gpu.adapter_label(),
            color_format,
            width,
            height
        );

        Ok(Self {
            gpu,
            depth_view,
            scene_pipeline,
            sky_pipeline,
            camera_buffer,
            camera_bind_group,
            atlas,
            atlas_bind_group,
            chunk_meshes: HashMap::new(),
            entity_mesh,
            ui_renderer,
        })
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.gpu.device
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.gpu.config.format
    }

    pub fn adapter_label(&self) -> String {
        self.gpu.adapter_label()
    }

    pub fn size(&self) -> (u32, u32) {
        self.gpu.size()
    }

    /// Vue de l'atlas de textures (pour l'afficher dans l'interface).
    pub fn atlas_view(&self) -> &wgpu::TextureView {
        &self.atlas.view
    }

    pub fn set_vsync(&mut self, vsync: bool) {
        self.gpu.set_vsync(vsync);
    }

    /// Redimensionne la cible de rendu.
    pub fn resize(&mut self, width: u32, height: u32) {
        if self.gpu.resize(width, height) {
            let (w, h) = self.gpu.size();
            self.depth_view = create_depth_view(&self.gpu.device, w, h);
        }
    }

    /// Envoie (ou remplace) le maillage GPU d'un chunk. Un maillage vide retire le chunk.
    pub fn upload_chunk(&mut self, pos: ChunkPos, mesh: &MeshData) {
        if mesh.is_empty() {
            self.chunk_meshes.remove(&pos);
            return;
        }
        match self.chunk_meshes.get_mut(&pos) {
            Some(existing) => {
                existing.upload(&self.gpu.device, &self.gpu.queue, "chunk", mesh);
            }
            None => {
                let gpu_mesh = GpuMesh::new(&self.gpu.device, &self.gpu.queue, "chunk", mesh);
                self.chunk_meshes.insert(pos, gpu_mesh);
            }
        }
    }

    /// Libère le maillage GPU d'un chunk déchargé.
    pub fn remove_chunk(&mut self, pos: ChunkPos) {
        self.chunk_meshes.remove(&pos);
    }

    /// Libère tous les maillages de chunks.
    pub fn clear_chunks(&mut self) {
        self.chunk_meshes.clear();
    }

    /// Nombre de chunks actuellement dessinés.
    pub fn chunk_mesh_count(&self) -> usize {
        self.chunk_meshes.len()
    }

    /// Dessine une trame complète et la présente à l'écran.
    pub fn render(&mut self, frame: &FrameData<'_>) -> Result<()> {
        let surface_texture = match self.gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.gpu.reconfigure();
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(EngineError::Render("texture de surface invalide".into()));
            }
        };

        // Uniformes de caméra.
        let uniform = frame.camera.to_uniform();
        self.gpu
            .queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));

        // Maillage des entités (vide si absent).
        if let Some(entities) = frame.entities {
            self.entity_mesh
                .upload(&self.gpu.device, &self.gpu.queue, entities);
        } else {
            self.entity_mesh.index_count = 0;
        }

        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("trame"),
            });

        let mut extra_buffers = Vec::new();
        if let Some(ui) = frame.ui {
            for (id, deltas) in &ui.textures_delta.set {
                for delta in deltas {
                    self.ui_renderer
                        .update_texture(&self.gpu.device, &self.gpu.queue, *id, delta);
                }
            }
            extra_buffers = self.ui_renderer.update_buffers(
                &self.gpu.device,
                &self.gpu.queue,
                &mut encoder,
                &ui.paint_jobs,
                &ui.screen,
            );
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("passe_scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: HORIZON_COLOR[0] as f64,
                            g: HORIZON_COLOR[1] as f64,
                            b: HORIZON_COLOR[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            // 1. Ciel (sans profondeur).
            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);

            // 2. Scène voxel.
            pass.set_pipeline(&self.scene_pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_bind_group(1, &self.atlas_bind_group, &[]);
            for mesh in self.chunk_meshes.values() {
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }

            // 3. Entités.
            if self.entity_mesh.index_count > 0 {
                pass.set_vertex_buffer(0, self.entity_mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(
                    self.entity_mesh.index_buffer.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                pass.draw_indexed(0..self.entity_mesh.index_count, 0, 0..1);
            }

            // 4. Interface egui.
            if let Some(ui) = frame.ui {
                let mut ui_pass = pass.forget_lifetime();
                self.ui_renderer
                    .render(&mut ui_pass, &ui.paint_jobs, &ui.screen);
            }
        }

        let command_buffer = encoder.finish();
        self.gpu
            .queue
            .submit(extra_buffers.into_iter().chain(std::iter::once(command_buffer)));
        self.gpu.queue.present(surface_texture);

        if let Some(ui) = frame.ui {
            for id in &ui.textures_delta.free {
                self.ui_renderer.free_texture(id);
            }
        }
        Ok(())
    }
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("profondeur"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
