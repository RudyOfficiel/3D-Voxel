//! Construction du maillage d'un chunk : culling des faces cachées, occlusion ambiante par sommet.

use glam::{IVec3, Vec3};

use crate::renderer::mesh::{MeshData, Vertex};
use crate::voxel::block::{Block, BlockId, Face, is_opaque_id, tile};
use crate::voxel::chunk::{CHUNK_SIZE, CHUNK_SIZE_I, Chunk};

/// Description géométrique d'une face : coins dans l'ordre bas-gauche, bas-droite, haut-droite, haut-gauche
/// (sens antihoraire vu de l'extérieur), axes tangents pour l'occlusion ambiante.
struct FaceGeometry {
    normal: [i32; 3],
    t1: usize,
    t2: usize,
    corners: [[u8; 3]; 4],
}

const fn face_geometry(face: Face) -> FaceGeometry {
    match face {
        Face::PosX => FaceGeometry {
            normal: [1, 0, 0],
            t1: 1,
            t2: 2,
            corners: [[1, 0, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]],
        },
        Face::NegX => FaceGeometry {
            normal: [-1, 0, 0],
            t1: 1,
            t2: 2,
            corners: [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]],
        },
        Face::PosY => FaceGeometry {
            normal: [0, 1, 0],
            t1: 0,
            t2: 2,
            corners: [[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]],
        },
        Face::NegY => FaceGeometry {
            normal: [0, -1, 0],
            t1: 0,
            t2: 2,
            corners: [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
        },
        Face::PosZ => FaceGeometry {
            normal: [0, 0, 1],
            t1: 0,
            t2: 1,
            corners: [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]],
        },
        Face::NegZ => FaceGeometry {
            normal: [0, 0, -1],
            t1: 0,
            t2: 1,
            corners: [[1, 0, 0], [0, 0, 0], [0, 1, 0], [1, 1, 0]],
        },
    }
}

/// Atténuation de base selon l'orientation de la face (avant éclairage dynamique).
const FACE_SHADE: [f32; 6] = [0.80, 0.82, 0.55, 1.0, 0.86, 0.88];

/// Facteurs d'occlusion ambiante pour 0, 1, 2 ou 3 voisins bloquants.
const AO_FACTORS: [f32; 4] = [0.45, 0.62, 0.80, 1.0];

/// Rectangle UV d'une tuile dans l'atlas, avec une marge d'un demi-texel.
pub fn tile_uv(tile_index: u8) -> [f32; 4] {
    let col = (tile_index as u32 % tile::ATLAS_COLS) as f32;
    let row = (tile_index as u32 / tile::ATLAS_COLS) as f32;
    let tile_px = tile::TILE_PX as f32;
    let width = tile::ATLAS_WIDTH as f32;
    let height = tile::ATLAS_HEIGHT as f32;
    let inset = 0.5;
    let u0 = (col * tile_px + inset) / width;
    let u1 = ((col + 1.0) * tile_px - inset) / width;
    let v0 = (row * tile_px + inset) / height;
    let v1 = ((row + 1.0) * tile_px - inset) / height;
    [u0, v0, u1, v1]
}

/// Construit le maillage d'un chunk.
///
/// Les voisins situés dans le chunk sont lus directement ; `get_block` n'est appelé que pour les
/// coordonnées extérieures (chunks voisins), ce qui permet le culling et l'occlusion ambiante aux
/// frontières. `origin` est l'origine monde du chunk.
pub fn mesh_chunk(
    chunk: &Chunk,
    origin: IVec3,
    get_block: &dyn Fn(i32, i32, i32) -> BlockId,
) -> MeshData {
    let mut mesh = MeshData::default();
    if chunk.is_empty() {
        return mesh;
    }

    let lookup = |x: i32, y: i32, z: i32| -> BlockId {
        let lx = x - origin.x;
        let ly = y - origin.y;
        let lz = z - origin.z;
        if (0..CHUNK_SIZE_I).contains(&lx)
            && (0..CHUNK_SIZE_I).contains(&ly)
            && (0..CHUNK_SIZE_I).contains(&lz)
        {
            chunk.get(lx as usize, ly as usize, lz as usize)
        } else {
            get_block(x, y, z)
        }
    };

    let geometries: [FaceGeometry; 6] = [
        face_geometry(Face::NegX),
        face_geometry(Face::PosX),
        face_geometry(Face::NegY),
        face_geometry(Face::PosY),
        face_geometry(Face::NegZ),
        face_geometry(Face::PosZ),
    ];

    for ly in 0..CHUNK_SIZE {
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let id = chunk.get(lx, ly, lz);
                let Some(block) = Block::from_id(id) else {
                    continue;
                };
                if !block.is_solid() {
                    continue;
                }
                let base = [
                    origin.x + lx as i32,
                    origin.y + ly as i32,
                    origin.z + lz as i32,
                ];

                for face in Face::ALL {
                    let geom = &geometries[face.index()];
                    let n = geom.normal;
                    let nx = base[0] + n[0];
                    let ny = base[1] + n[1];
                    let nz = base[2] + n[2];
                    if is_opaque_id(lookup(nx, ny, nz)) {
                        continue;
                    }

                    let tile_index = block.texture_for(face);
                    let [u0, v0, u1, v1] = tile_uv(tile_index);
                    let uvs = [[u0, v1], [u1, v1], [u1, v0], [u0, v0]];
                    let normal = Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32);
                    let face_shade = FACE_SHADE[face.index()];

                    // Occlusion ambiante pour chaque coin, à partir des 3 voisins dans le plan de la face.
                    let mut ao_levels = [0u8; 4];
                    let mut corners = [Vec3::ZERO; 4];
                    for (i, corner) in geom.corners.iter().enumerate() {
                        corners[i] = Vec3::new(
                            (base[0] + corner[0] as i32) as f32,
                            (base[1] + corner[1] as i32) as f32,
                            (base[2] + corner[2] as i32) as f32,
                        );

                        let mut d1 = [0i32; 3];
                        let mut d2 = [0i32; 3];
                        d1[geom.t1] = if corner[geom.t1] == 1 { 1 } else { -1 };
                        d2[geom.t2] = if corner[geom.t2] == 1 { 1 } else { -1 };

                        let side1 = is_opaque_id(lookup(nx + d1[0], ny + d1[1], nz + d1[2]));
                        let side2 = is_opaque_id(lookup(nx + d2[0], ny + d2[1], nz + d2[2]));
                        let diagonal = is_opaque_id(lookup(
                            nx + d1[0] + d2[0],
                            ny + d1[1] + d2[1],
                            nz + d1[2] + d2[2],
                        ));
                        ao_levels[i] = if side1 && side2 {
                            0
                        } else {
                            3 - (side1 as u8 + side2 as u8 + diagonal as u8)
                        };
                    }

                    let start = mesh.vertices.len() as u32;
                    for (i, corner) in corners.iter().enumerate() {
                        mesh.vertices.push(Vertex {
                            position: corner.to_array(),
                            normal: normal.to_array(),
                            uv: uvs[i],
                            shade: face_shade * AO_FACTORS[ao_levels[i] as usize],
                        });
                    }

                    // Diagonale choisie pour éviter les artefacts d'occlusion ambiante.
                    let flip = ao_levels[0] + ao_levels[2] < ao_levels[1] + ao_levels[3];
                    if flip {
                        mesh.indices.extend_from_slice(&[
                            start + 1,
                            start + 2,
                            start + 3,
                            start + 1,
                            start + 3,
                            start,
                        ]);
                    } else {
                        mesh.indices.extend_from_slice(&[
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
        }
    }

    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::block::Block;
    use crate::voxel::chunk::CHUNK_SIZE_I;

    fn single_block_mesh() -> MeshData {
        let mut chunk = Chunk::new();
        chunk.set(4, 4, 4, Block::Stone.id());
        mesh_chunk(&chunk, IVec3::ZERO, &|_, _, _| Block::Air.id())
    }

    #[test]
    fn empty_chunk_produces_no_geometry() {
        let chunk = Chunk::new();
        let mesh = mesh_chunk(&chunk, IVec3::ZERO, &|_, _, _| Block::Air.id());
        assert!(mesh.vertices.is_empty());
        assert!(mesh.indices.is_empty());
    }

    #[test]
    fn lone_block_has_six_quads() {
        let mesh = single_block_mesh();
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);
        for index in &mesh.indices {
            assert!((*index as usize) < mesh.vertices.len());
        }
    }

    #[test]
    fn adjacent_blocks_cull_shared_faces() {
        // Deux blocs côte à côte dans le même chunk : 10 faces visibles.
        let mut chunk = Chunk::new();
        chunk.set(2, 2, 2, Block::Stone.id());
        chunk.set(3, 2, 2, Block::Stone.id());
        let mesh = mesh_chunk(&chunk, IVec3::ZERO, &|_, _, _| Block::Air.id());
        assert_eq!(mesh.vertices.len(), 10 * 4);
        assert_eq!(mesh.indices.len(), 10 * 6);
    }

    #[test]
    fn neighbor_across_chunk_boundary_culls_face() {
        // Un bloc au bord local x=15 ; le voisin en x=16 (monde) est solide.
        let mut chunk = Chunk::new();
        chunk.set(15, 0, 0, Block::Dirt.id());
        let mesh = mesh_chunk(&chunk, IVec3::ZERO, &|x, y, z| {
            if x == 16 && y == 0 && z == 0 {
                Block::Stone.id()
            } else {
                Block::Air.id()
            }
        });
        assert_eq!(mesh.vertices.len(), 5 * 4);
    }

    #[test]
    fn face_winding_matches_outward_normals() {
        let mesh = single_block_mesh();
        for triangle in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_array(mesh.vertices[triangle[0] as usize].position);
            let b = Vec3::from_array(mesh.vertices[triangle[1] as usize].position);
            let c = Vec3::from_array(mesh.vertices[triangle[2] as usize].position);
            let normal = Vec3::from_array(mesh.vertices[triangle[0] as usize].normal);
            let geometric = (b - a).cross(c - a);
            assert!(
                geometric.dot(normal) > 0.0,
                "triangle mal orienté : {:?} vs normale {:?}",
                geometric,
                normal
            );
        }
    }

    #[test]
    fn occlusion_darkens_corner_next_to_wall() {
        // Sol complet + un bloc au-dessus du sol : le sommet du sol collé au mur est assombri.
        let mut chunk = Chunk::new();
        for z in 0..CHUNK_SIZE_I as usize {
            for x in 0..CHUNK_SIZE_I as usize {
                chunk.set(x, 0, z, Block::Stone.id());
            }
        }
        chunk.set(1, 1, 1, Block::Stone.id());
        // Deuxième bloc en angle : un coin du sol a alors deux côtés bloquants (occlusion maximale).
        chunk.set(0, 1, 2, Block::Stone.id());
        let mesh = mesh_chunk(&chunk, IVec3::ZERO, &|_, _, _| Block::Air.id());
        let min_shade = mesh
            .vertices
            .iter()
            .filter(|v| v.normal == [0.0, 1.0, 0.0])
            .map(|v| v.shade)
            .fold(f32::INFINITY, f32::min);
        let max_shade = mesh
            .vertices
            .iter()
            .filter(|v| v.normal == [0.0, 1.0, 0.0])
            .map(|v| v.shade)
            .fold(0.0f32, f32::max);
        assert!(
            min_shade < 0.5,
            "un coin devrait être fortement assombri : {min_shade}"
        );
        assert!((max_shade - 1.0).abs() < 1e-6);
    }
}
