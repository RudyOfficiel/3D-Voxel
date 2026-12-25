//! Maillages : sommets, construction de boîtes, tampons GPU statiques et dynamiques.

use std::mem::size_of;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::voxel::mesher::tile_uv;

/// Sommet du pipeline de scène (chunks, personnage, créatures, contour).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Teinte cuite : orientation de la face × occlusion ambiante (ou éclairage fixe pour les entités).
    pub shade: f32,
}

impl Vertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// Maillages en mémoire (avant envoi au GPU).
#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Géométrie d'une face de cube : normale et coins locaux (bas-gauche, bas-droite, haut-droite, haut-gauche).
const BOX_FACES: [([f32; 3], [[f32; 3]; 4]); 6] = [
    (
        [-1.0, 0.0, 0.0],
        [
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0],
        ],
    ),
    (
        [1.0, 0.0, 0.0],
        [
            [1.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
        ],
    ),
    (
        [0.0, -1.0, 0.0],
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ],
    ),
    (
        [0.0, 1.0, 0.0],
        [
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
    ),
    (
        [0.0, 0.0, -1.0],
        [
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ],
    ),
    (
        [0.0, 0.0, 1.0],
        [
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
    ),
];

/// Teinte par orientation pour les boîtes d'entités (indexée : -X, +X, -Y, +Y, -Z, +Z).
const BOX_SHADE: [f32; 6] = [0.80, 0.82, 0.55, 1.0, 0.86, 0.88];

impl MeshData {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Ajoute un autre maillage à la suite (décale ses indices).
    pub fn append(&mut self, other: &MeshData) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices
            .extend(other.indices.iter().map(|index| index + base));
    }

    /// Ajoute une boîte texturée avec une seule tuile pour les six faces.
    ///
    /// `min` et `max` sont les coins locaux ; `model` les transforme vers le monde
    /// (rotation + translation rigides).
    pub fn push_box(&mut self, model: Mat4, min: Vec3, max: Vec3, tile: u8) {
        let [u0, v0, u1, v1] = tile_uv(tile);
        let uvs = [[u0, v1], [u1, v1], [u1, v0], [u0, v0]];
        for (face_index, (normal, corners)) in BOX_FACES.iter().enumerate() {
            let world_normal = model
                .transform_vector3(Vec3::from_array(*normal))
                .normalize_or_zero();
            let start = self.vertices.len() as u32;
            for (i, corner) in corners.iter().enumerate() {
                let local = min + (max - min) * Vec3::from_array(*corner);
                let world = model.transform_point3(local);
                self.vertices.push(Vertex {
                    position: world.to_array(),
                    normal: world_normal.to_array(),
                    uv: uvs[i],
                    shade: BOX_SHADE[face_index],
                });
            }
            self.indices.extend_from_slice(&[
                start,
                start + 1,
                start + 2,
                start,
                start + 2,
                start + 3,
            ]);
        }
    }
}

/// Tampons GPU d'un maillage fixe (chunk).
pub struct GpuMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    vertex_capacity: u64,
    index_capacity: u64,
}

impl GpuMesh {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, mesh: &MeshData) -> Self {
        let vertex_size = (mesh.vertices.len().max(1) * size_of::<Vertex>()) as u64;
        let index_size = (mesh.indices.len().max(1) * size_of::<u32>()) as u64;
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&format!("{label}_sommets")),
            size: vertex_size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&format!("{label}_indices")),
            size: index_size,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut gpu_mesh = Self {
            vertex_buffer,
            index_buffer,
            index_count: 0,
            vertex_capacity: vertex_size,
            index_capacity: index_size,
        };
        gpu_mesh.upload(device, queue, label, mesh);
        gpu_mesh
    }

    /// Remplace le contenu du maillage (recrée les tampons si nécessaire).
    pub fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        mesh: &MeshData,
    ) {
        let needed_vertices = (mesh.vertices.len().max(1) * size_of::<Vertex>()) as u64;
        let needed_indices = (mesh.indices.len().max(1) * size_of::<u32>()) as u64;
        if needed_vertices > self.vertex_capacity {
            self.vertex_capacity = needed_vertices.next_power_of_two();
            self.vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("{label}_sommets")),
                size: self.vertex_capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if needed_indices > self.index_capacity {
            self.index_capacity = needed_indices.next_power_of_two();
            self.index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("{label}_indices")),
                size: self.index_capacity,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !mesh.vertices.is_empty() {
            queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&mesh.vertices));
        }
        if !mesh.indices.is_empty() {
            queue.write_buffer(&self.index_buffer, 0, bytemuck::cast_slice(&mesh.indices));
        }
        self.index_count = mesh.indices.len() as u32;
    }
}

/// Maillage dynamique réécrit chaque trame (personnage, créatures, contour).
pub struct DynamicMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    vertex_capacity: u64,
    index_capacity: u64,
}

impl DynamicMesh {
    pub fn new(device: &wgpu::Device, initial_vertices: usize, initial_indices: usize) -> Self {
        let vertex_capacity = (initial_vertices * size_of::<Vertex>()) as u64;
        let index_capacity = (initial_indices * size_of::<u32>()) as u64;
        Self {
            vertex_buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("entites_sommets"),
                size: vertex_capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            index_buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("entites_indices"),
                size: index_capacity,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            index_count: 0,
            vertex_capacity,
            index_capacity,
        }
    }

    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mesh: &MeshData) {
        let needed_vertices = (mesh.vertices.len().max(1) * size_of::<Vertex>()) as u64;
        let needed_indices = (mesh.indices.len().max(1) * size_of::<u32>()) as u64;
        if needed_vertices > self.vertex_capacity {
            self.vertex_capacity = needed_vertices.next_power_of_two();
            self.vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("entites_sommets"),
                size: self.vertex_capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if needed_indices > self.index_capacity {
            self.index_capacity = needed_indices.next_power_of_two();
            self.index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("entites_indices"),
                size: self.index_capacity,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !mesh.vertices.is_empty() {
            queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&mesh.vertices));
            queue.write_buffer(&self.index_buffer, 0, bytemuck::cast_slice(&mesh.indices));
        }
        self.index_count = mesh.indices.len() as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertex_is_tightly_packed() {
        assert_eq!(size_of::<Vertex>(), 36);
        assert_eq!(Vertex::ATTRIBUTES[0].offset, 0);
        assert_eq!(Vertex::ATTRIBUTES[1].offset, 12);
        assert_eq!(Vertex::ATTRIBUTES[2].offset, 24);
        assert_eq!(Vertex::ATTRIBUTES[3].offset, 32);
    }

    #[test]
    fn push_box_produces_twenty_four_vertices_and_outward_winding() {
        let mut mesh = MeshData::default();
        mesh.push_box(
            Mat4::IDENTITY,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 2.0, 1.0),
            3,
        );
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);
        for (tri_index, triangle) in mesh.indices.chunks_exact(3).enumerate() {
            let a = Vec3::from_array(mesh.vertices[triangle[0] as usize].position);
            let b = Vec3::from_array(mesh.vertices[triangle[1] as usize].position);
            let c = Vec3::from_array(mesh.vertices[triangle[2] as usize].position);
            let normal = Vec3::from_array(mesh.vertices[triangle[0] as usize].normal);
            let geometric = (b - a).cross(c - a);
            assert!(
                geometric.dot(normal) > 0.0,
                "triangle {tri_index} orienté vers l'intérieur"
            );
        }
    }

    #[test]
    fn push_box_applies_rotation_and_translation() {
        let mut mesh = MeshData::default();
        let model = Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0))
            * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        mesh.push_box(
            model,
            Vec3::new(-0.5, 0.0, -0.5),
            Vec3::new(0.5, 1.0, 0.5),
            12,
        );
        // Tous les sommets sont translatés de x=10 environ.
        assert!(
            mesh.vertices
                .iter()
                .all(|v| (v.position[0] - 10.0).abs() <= 0.75)
        );
        // La normale +Z locale devient +X après rotation de +90° autour de Y.
        let has_plus_x = mesh
            .vertices
            .iter()
            .any(|v| (v.normal[0] - 1.0).abs() < 1e-5 && v.normal[2].abs() < 1e-5);
        assert!(has_plus_x, "la rotation des normales est incorrecte");
    }

    #[test]
    fn append_shifts_indices() {
        let mut a = MeshData::default();
        a.push_box(Mat4::IDENTITY, Vec3::ZERO, Vec3::ONE, 0);
        let mut b = MeshData::default();
        b.append(&a);
        b.append(&a);
        assert_eq!(b.vertices.len(), 48);
        assert_eq!(b.indices.len(), 72);
        assert!(b.indices.iter().all(|&i| (i as usize) < 48));
        assert!(b.indices.iter().any(|&i| i >= 24));
    }
}
