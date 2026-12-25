//! Rendu 3D wgpu : ciel, scène voxel éclairée, entités et interface egui.

pub mod egui_host;
mod frustum;
pub mod gpu;
pub mod mesh;
pub mod pipeline;
pub mod texture;

use std::collections::HashMap;
use std::mem::size_of;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use winit::window::Window;

use crate::core::{EngineError, Result};
use crate::voxel::block::tile;
use crate::voxel::chunk::{CHUNK_SIZE, ChunkPos};
use crate::world::day_night::SkyState;
use frustum::Frustum;
use gpu::GpuContext;
use mesh::{DynamicMesh, GpuMesh, MeshData};
use texture::{GpuTexture, generate_atlas};

pub use egui_host::{EguiHost, UiFrame};

/// Format du tampon de profondeur.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Uniformes de la caméra et de l'ambiance pour une trame.
///
/// Doit rester identique à la struct `Camera` des shaders `sky.wgsl` et `scene.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    /// Direction vers le soleil (xyz).
    sun_dir: [f32; 4],
    /// Direction vers la lune (xyz).
    moon_dir: [f32; 4],
    /// Lumière directionnelle du soleil (rgb = teinte × intensité).
    sun_color: [f32; 4],
    /// Lumière directionnelle de la lune (rgb = teinte × intensité).
    moon_color: [f32; 4],
    ambient_color: [f32; 4],
    fog_color: [f32; 4],
    /// x = début du brouillard, y = fin du brouillard, z = temps écoulé (eau animée).
    fog_params: [f32; 4],
    sky_zenith: [f32; 4],
    sky_horizon: [f32; 4],
    /// x = étoiles, y = disque solaire, z = disque lunaire, w = lueur à l'horizon.
    sky_params: [f32; 4],
}

/// Données de caméra et d'ambiance transmises au renderer.
#[derive(Debug, Clone, Copy)]
pub struct CameraFrame {
    pub view_proj: Mat4,
    pub eye: Vec3,
    /// Ambiance du cycle jour/nuit : soleil, lune, ciel et brouillard.
    pub sky: SkyState,
    /// Distance où le brouillard commence.
    pub fog_start: f32,
    /// Distance où le brouillard est total.
    pub fog_end: f32,
    /// Temps écoulé (secondes), pour animer l'eau.
    pub time: f32,
}

fn rgba(color: [f32; 3], alpha: f32) -> [f32; 4] {
    [color[0], color[1], color[2], alpha]
}

impl CameraFrame {
    fn to_uniform(self) -> CameraUniform {
        let sky = self.sky;
        CameraUniform {
            view_proj: self.view_proj.to_cols_array_2d(),
            inv_view_proj: self.view_proj.inverse().to_cols_array_2d(),
            camera_pos: [self.eye.x, self.eye.y, self.eye.z, 1.0],
            sun_dir: rgba(sky.sun_dir, 0.0),
            moon_dir: rgba(sky.moon_dir, 0.0),
            sun_color: rgba(sky.sun_color, 1.0),
            moon_color: rgba(sky.moon_color, 1.0),
            ambient_color: rgba(sky.ambient_color, 1.0),
            fog_color: rgba(sky.fog_color, 1.0),
            fog_params: [self.fog_start, self.fog_end, self.time, 0.0],
            sky_zenith: rgba(sky.sky_zenith, 1.0),
            sky_horizon: rgba(sky.sky_horizon, 1.0),
            sky_params: [
                sky.star_intensity,
                sky.sun_disc,
                sky.moon_disc,
                sky.horizon_glow,
            ],
        }
    }
}

/// Compteurs d'une trame de rendu, mis à jour à chaque appel à [`Renderer::render`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderStats {
    /// Chunks opaques visibles dans le champ de la caméra.
    pub visible_chunks: usize,
    /// Chunks ayant un maillage opaque en mémoire (comme [`Renderer::chunk_mesh_count`]).
    pub meshed_chunks: usize,
    /// Triangles opaques dessinés.
    pub opaque_triangles: u64,
    /// Triangles d'eau dessinés.
    pub water_triangles: u64,
    /// Total des triangles opaques et d'eau dessinés.
    pub total_triangles: u64,
    /// Appels de dessin de la scène : ciel et chunks opaques visibles.
    pub scene_draw_calls: u32,
    /// Appels de dessin des entités (0 ou 1).
    pub entity_draw_calls: u32,
    /// Appels de dessin de l'eau : un par chunk d'eau visible.
    pub water_draw_calls: u32,
    /// Appels de dessin de l'interface (0 ou 1).
    pub ui_draw_calls: u32,
}

impl RenderStats {
    /// Compte les maillages visibles pour une matrice vue-projection, sans allocation.
    pub(crate) fn count_visible(
        opaque: impl ExactSizeIterator<Item = (ChunkPos, u32)>,
        water: impl ExactSizeIterator<Item = (ChunkPos, u32)>,
        view_proj: Mat4,
        has_entities: bool,
        has_ui: bool,
    ) -> Self {
        let mut stats = Self {
            meshed_chunks: opaque.len(),
            scene_draw_calls: 1, // ciel
            entity_draw_calls: u32::from(has_entities),
            ui_draw_calls: u32::from(has_ui),
            ..Self::default()
        };
        let frustum = Frustum::from_view_projection(view_proj);
        let extent = Vec3::splat(CHUNK_SIZE as f32);
        for (pos, index_count) in opaque {
            let min = pos.origin().as_vec3();
            if frustum.intersects_aabb(min, min + extent) {
                stats.add_visible_opaque(index_count);
            }
        }
        for (pos, index_count) in water {
            let min = pos.origin().as_vec3();
            if frustum.intersects_aabb(min, min + extent) {
                stats.add_visible_water(index_count);
            }
        }
        stats.total_triangles = stats.opaque_triangles + stats.water_triangles;
        stats
    }

    fn add_visible_opaque(&mut self, index_count: u32) {
        self.visible_chunks += 1;
        self.opaque_triangles += u64::from(index_count) / 3;
        self.scene_draw_calls += 1;
    }

    fn add_visible_water(&mut self, index_count: u32) {
        self.water_triangles += u64::from(index_count) / 3;
        self.water_draw_calls += 1;
    }

    /// Total des appels de dessin de la trame.
    pub fn total_draw_calls(&self) -> u32 {
        self.scene_draw_calls + self.entity_draw_calls + self.water_draw_calls + self.ui_draw_calls
    }
}

/// Tout ce qu'il faut dessiner pour une trame.
pub struct FrameData<'a> {
    pub camera: CameraFrame,
    /// Maillage des entités (personnage, créatures, contour), réécrit chaque trame.
    pub entities: Option<&'a MeshData>,
    /// Interface egui tessellée. `Renderer::render` applique puis vide ses deltas de textures
    /// (egui refuse qu'un delta reste non appliqué).
    pub ui: Option<&'a mut UiFrame>,
}

/// Renderer principal : possède le contexte GPU, les pipelines et les maillages des chunks.
pub struct Renderer {
    gpu: GpuContext,
    depth_view: wgpu::TextureView,
    scene_pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    atlas: GpuTexture,
    atlas_bind_group: wgpu::BindGroup,
    chunk_meshes: HashMap<ChunkPos, GpuMesh>,
    water_meshes: HashMap<ChunkPos, GpuMesh>,
    entity_mesh: DynamicMesh,
    ui_renderer: egui_wgpu::Renderer,
    last_stats: RenderStats,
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

        // Dispositions et pipelines (scène + ciel), partagés avec le test `noop_shaders`.
        let pipeline::ScenePipelines {
            camera_layout,
            atlas_layout,
            scene_pipeline,
            water_pipeline,
            sky_pipeline,
        } = pipeline::create_scene_pipelines(device, color_format);

        // --- Groupe 0 : caméra ---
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

        let ui_renderer = egui_wgpu::Renderer::new(
            device,
            color_format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                // L'interface est dessinée dans la passe de scène, qui possède un tampon de profondeur.
                depth_stencil_format: Some(DEPTH_FORMAT),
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
            water_pipeline,
            sky_pipeline,
            camera_buffer,
            camera_bind_group,
            atlas,
            atlas_bind_group,
            chunk_meshes: HashMap::new(),
            water_meshes: HashMap::new(),
            entity_mesh,
            ui_renderer,
            last_stats: RenderStats::default(),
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

    /// Enregistre l'atlas pour l'interface (vue non sRGB, format attendu par egui-wgpu).
    pub fn register_atlas_for_ui(&mut self) -> egui::TextureId {
        let view = self
            .atlas
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                label: Some("atlas_ui"),
                format: Some(wgpu::TextureFormat::Rgba8Unorm),
                ..Default::default()
            });
        self.ui_renderer
            .register_native_texture(&self.gpu.device, &view, wgpu::FilterMode::Nearest)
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

    /// Envoie (ou remplace) les maillages GPU d'un chunk : scène opaque et eau transparente.
    /// Un maillage vide retire la couche correspondante.
    pub fn upload_chunk(&mut self, pos: ChunkPos, mesh: &MeshData, water: &MeshData) {
        upload_mesh_layer(
            &mut self.chunk_meshes,
            &self.gpu.device,
            &self.gpu.queue,
            pos,
            "chunk",
            mesh,
        );
        upload_mesh_layer(
            &mut self.water_meshes,
            &self.gpu.device,
            &self.gpu.queue,
            pos,
            "chunk_eau",
            water,
        );
    }

    /// Libère les maillages GPU d'un chunk déchargé.
    pub fn remove_chunk(&mut self, pos: ChunkPos) {
        self.chunk_meshes.remove(&pos);
        self.water_meshes.remove(&pos);
    }

    /// Libère tous les maillages de chunks.
    pub fn clear_chunks(&mut self) {
        self.chunk_meshes.clear();
        self.water_meshes.clear();
    }

    /// Nombre de chunks opaques actuellement dessinés.
    pub fn chunk_mesh_count(&self) -> usize {
        self.chunk_meshes.len()
    }

    /// Nombre de chunks avec un maillage d'eau actuellement dessiné.
    pub fn water_mesh_count(&self) -> usize {
        self.water_meshes.len()
    }

    /// Compteurs de la dernière trame rendue.
    pub fn last_stats(&self) -> RenderStats {
        self.last_stats
    }

    /// Applique les deltas de textures egui (ajouts, mises à jour et libérations) puis les vide.
    ///
    /// À appeler quand la trame d'interface ne sera pas dessinée (changement d'écran, sortie) :
    /// egui refuse qu'un delta reste non appliqué.
    pub fn apply_ui_textures(&mut self, ui: &mut UiFrame) {
        apply_textures_delta(
            &mut self.ui_renderer,
            &self.gpu.device,
            &self.gpu.queue,
            &mut ui.textures_delta,
        );
    }

    /// Dessine une trame complète et la présente à l'écran.
    pub fn render(&mut self, frame: FrameData<'_>) -> Result<()> {
        let FrameData {
            camera,
            entities,
            ui: mut ui_frame,
        } = frame;

        // Compteurs de la trame : ils restent à jour même si la surface est indisponible.
        let stats = RenderStats::count_visible(
            self.chunk_meshes
                .iter()
                .map(|(pos, mesh)| (*pos, mesh.index_count)),
            self.water_meshes
                .iter()
                .map(|(pos, mesh)| (*pos, mesh.index_count)),
            camera.view_proj,
            entities.is_some_and(|mesh| !mesh.is_empty()),
            ui_frame.is_some(),
        );
        self.last_stats = stats;

        // Applique les textures egui (polices, images) avant d'acquérir la surface : un delta
        // ne doit jamais être perdu, même si la trame est sautée.
        if let Some(ui) = ui_frame.as_deref_mut() {
            for (id, deltas) in &ui.textures_delta.set {
                for delta in deltas {
                    self.ui_renderer
                        .update_texture(&self.gpu.device, &self.gpu.queue, *id, delta);
                }
            }
        }

        let surface_texture = match self.gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.finish_ui_textures(ui_frame.as_deref_mut());
                self.gpu.reconfigure();
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                self.finish_ui_textures(ui_frame.as_deref_mut());
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                self.finish_ui_textures(ui_frame.as_deref_mut());
                return Err(EngineError::Render("texture de surface invalide".into()));
            }
        };

        // Uniformes de caméra.
        let uniform = camera.to_uniform();
        let clear_color = camera.sky.fog_color;
        self.gpu
            .queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));

        // Maillage des entités (vide si absent).
        if let Some(entities) = entities {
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
        if let Some(ui) = ui_frame.as_deref_mut() {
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
                            r: clear_color[0] as f64,
                            g: clear_color[1] as f64,
                            b: clear_color[2] as f64,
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

            // 1. Ciel (sans profondeur), dessiné avec les mêmes uniformes que la scène.
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.draw(0..3, 0..1);

            // 2. Scène voxel : seuls les chunks dans le champ de la caméra sont dessinés.
            pass.set_pipeline(&self.scene_pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_bind_group(1, &self.atlas_bind_group, &[]);
            let frustum = Frustum::from_view_projection(camera.view_proj);
            let chunk_extent = Vec3::splat(CHUNK_SIZE as f32);
            for (pos, mesh) in &self.chunk_meshes {
                let min = pos.origin().as_vec3();
                if !frustum.intersects_aabb(min, min + chunk_extent) {
                    continue;
                }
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

            // 4. Eau transparente, après les entités et avant l'interface.
            pass.set_pipeline(&self.water_pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_bind_group(1, &self.atlas_bind_group, &[]);
            for (pos, mesh) in &self.water_meshes {
                let min = pos.origin().as_vec3();
                if !frustum.intersects_aabb(min, min + chunk_extent) {
                    continue;
                }
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }

            // 5. Interface egui.
            if let Some(ui) = ui_frame.as_deref_mut() {
                let mut ui_pass = pass.forget_lifetime();
                self.ui_renderer
                    .render(&mut ui_pass, &ui.paint_jobs, &ui.screen);
            }
        }

        let command_buffer = encoder.finish();
        self.gpu.queue.submit(
            extra_buffers
                .into_iter()
                .chain(std::iter::once(command_buffer)),
        );
        self.gpu.queue.present(surface_texture);

        self.finish_ui_textures(ui_frame.as_deref_mut());
        Ok(())
    }

    /// Libère les textures egui obsolètes et vide les deltas de la trame.
    fn finish_ui_textures(&mut self, ui: Option<&mut UiFrame>) {
        if let Some(ui) = ui {
            for id in &ui.textures_delta.free {
                self.ui_renderer.free_texture(id);
            }
            ui.textures_delta.clear();
        }
    }
}

/// Applique tous les deltas de textures egui (ajouts, mises à jour et libérations) et vide la liste.
///
/// Utilisé par [`Renderer::apply_ui_textures`] et par les tests `noop`.
pub fn apply_textures_delta(
    renderer: &mut egui_wgpu::Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    delta: &mut egui::TexturesDelta,
) {
    for (id, deltas) in &delta.set {
        for texture in deltas {
            renderer.update_texture(device, queue, *id, texture);
        }
    }
    for id in &delta.free {
        renderer.free_texture(id);
    }
    delta.clear();
}

/// Envoie une couche de maillage (opaque ou eau) pour un chunk. Un maillage vide retire la couche.
fn upload_mesh_layer(
    meshes: &mut HashMap<ChunkPos, GpuMesh>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pos: ChunkPos,
    label: &str,
    mesh: &MeshData,
) {
    if mesh.is_empty() {
        meshes.remove(&pos);
        return;
    }
    match meshes.get_mut(&pos) {
        Some(existing) => existing.upload(device, queue, label, mesh),
        None => {
            let gpu_mesh = GpuMesh::new(device, queue, label, mesh);
            meshes.insert(pos, gpu_mesh);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;
    use crate::voxel::block::Block;
    use crate::voxel::chunk::Chunk;
    use crate::voxel::mesher::mesh_chunk_layers;
    use glam::IVec3;

    #[test]
    fn render_stats_count_a_water_chunk_and_cull_hidden_chunks() {
        // Un chunk avec de la pierre et de l'eau : les deux couches sont comptées séparément.
        let mut chunk = Chunk::new();
        chunk.set(4, 4, 4, Block::Stone.id());
        chunk.set(5, 4, 4, Block::Water.id());
        let layers = mesh_chunk_layers(&chunk, IVec3::ZERO, &|_, _, _| Block::Air.id());
        assert!(layers.opaque.indices.len() % 3 == 0);
        assert!(layers.water.indices.len() % 3 == 0);
        assert!(!layers.opaque.is_empty() && !layers.water.is_empty());

        // Chunk (0, 1, 0) devant la caméra, chunk (0, 1, 2) derrière elle.
        let camera = Camera::new(16.0 / 9.0, 70.0);
        let view_proj =
            camera.view_projection(Vec3::new(8.0, 30.0, 24.0), Vec3::new(8.0, 30.0, 8.0));
        let visible = ChunkPos::new(0, 1, 0);
        let hidden = ChunkPos::new(0, 1, 2);
        let opaque = [(visible, layers.opaque.indices.len() as u32), (hidden, 60)];
        let water = [(visible, layers.water.indices.len() as u32), (hidden, 18)];
        let stats = RenderStats::count_visible(
            opaque.into_iter(),
            water.into_iter(),
            view_proj,
            true,
            true,
        );

        assert_eq!(stats.meshed_chunks, 2, "deux maillages opaques en mémoire");
        assert_eq!(stats.visible_chunks, 1);
        assert_eq!(
            stats.opaque_triangles,
            layers.opaque.indices.len() as u64 / 3
        );
        assert_eq!(stats.water_triangles, layers.water.indices.len() as u64 / 3);
        assert_eq!(
            stats.total_triangles,
            stats.opaque_triangles + stats.water_triangles
        );
        // Ciel + chunk opaque visible pour la scène ; une passe d'eau, une d'entités, une d'interface.
        assert_eq!(stats.scene_draw_calls, 2);
        assert_eq!(stats.water_draw_calls, 1);
        assert_eq!(stats.entity_draw_calls, 1);
        assert_eq!(stats.ui_draw_calls, 1);
        assert_eq!(stats.total_draw_calls(), 5);
        assert!(stats.visible_chunks <= stats.meshed_chunks);
    }
}
