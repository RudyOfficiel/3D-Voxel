//! Construction du maillage d'un chunk : culling des faces cachées, occlusion ambiante par sommet
//! et maillage séparé pour l'eau transparente.

use glam::{IVec3, Vec3};

use crate::renderer::mesh::{MeshData, Vertex};
use crate::voxel::block::{
    Block, BlockId, Face, is_opaque_id, is_water_id, tile, water_surface_height,
};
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

/// Hauteur de la face supérieure de l'eau affleurante (7/8 de bloc).
const WATER_SURFACE_HEIGHT: f32 = 0.875;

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

/// Maillages d'un chunk : scène opaque et eau transparente.
#[derive(Clone, Debug, Default)]
pub struct ChunkMeshes {
    pub opaque: MeshData,
    pub water: MeshData,
}

/// Construit les deux maillages d'un chunk (opaque et eau).
///
/// Les voisins situés dans le chunk sont lus directement ; `get_block` n'est appelé que pour les
/// coordonnées extérieures (chunks voisins), ce qui permet le culling et l'occlusion ambiante aux
/// frontières. `origin` est l'origine monde du chunk.
pub fn mesh_chunk_layers(
    chunk: &Chunk,
    origin: IVec3,
    get_block: &dyn Fn(i32, i32, i32) -> BlockId,
) -> ChunkMeshes {
    let mut meshes = ChunkMeshes::default();
    if chunk.is_empty() {
        return meshes;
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
                let base = [
                    origin.x + lx as i32,
                    origin.y + ly as i32,
                    origin.z + lz as i32,
                ];

                if block.is_water() {
                    emit_water_faces(base, block, &geometries, &lookup, &mut meshes.water);
                    continue;
                }
                if !block.is_solid() {
                    continue;
                }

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

                    let mesh = &mut meshes.opaque;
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

    meshes
}

/// Construit le maillage opaque d'un chunk (sans l'eau).
///
/// Les faces d'eau sont disponibles avec [`mesh_chunk_layers`].
pub fn mesh_chunk(
    chunk: &Chunk,
    origin: IVec3,
    get_block: &dyn Fn(i32, i32, i32) -> BlockId,
) -> MeshData {
    mesh_chunk_layers(chunk, origin, get_block).opaque
}

/// Émet les faces visibles d'un bloc d'eau dans le maillage transparent.
///
/// Une face n'est dessinée que si le voisin n'est ni de l'eau ni opaque. La surface supérieure
/// d'une eau affleurante (sans eau au-dessus) dépend de son type : 7/8 de bloc pour une source,
/// 1 bloc pour une chute, et une hauteur décroissante pour l'eau courante selon son niveau.
/// Les faces latérales suivent cette hauteur.
fn emit_water_faces(
    base: [i32; 3],
    block: Block,
    geometries: &[FaceGeometry; 6],
    lookup: &dyn Fn(i32, i32, i32) -> BlockId,
    mesh: &mut MeshData,
) {
    let water_above = is_water_id(lookup(base[0], base[1] + 1, base[2]));
    let surface_height = if water_above {
        1.0
    } else {
        water_surface_height(block.id()).unwrap_or(WATER_SURFACE_HEIGHT)
    };
    let [u0, v0, u1, v1] = tile_uv(tile::WATER);
    let uvs = [[u0, v1], [u1, v1], [u1, v0], [u0, v0]];

    for face in Face::ALL {
        let geom = &geometries[face.index()];
        let n = geom.normal;
        let neighbor = lookup(base[0] + n[0], base[1] + n[1], base[2] + n[2]);
        if is_water_id(neighbor) || is_opaque_id(neighbor) {
            continue;
        }
        let normal = Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32);
        let start = mesh.vertices.len() as u32;
        for (i, corner) in geom.corners.iter().enumerate() {
            let local_y = if corner[1] == 1 { surface_height } else { 0.0 };
            mesh.vertices.push(Vertex {
                position: [
                    (base[0] + corner[0] as i32) as f32,
                    base[1] as f32 + local_y,
                    (base[2] + corner[2] as i32) as f32,
                ],
                normal: normal.to_array(),
                uv: uvs[i],
                shade: FACE_SHADE[face.index()],
            });
        }
        mesh.indices
            .extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
    }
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

    fn water_layers(chunk: &Chunk) -> ChunkMeshes {
        mesh_chunk_layers(chunk, IVec3::ZERO, &|_, _, _| Block::Air.id())
    }

    #[test]
    fn empty_chunk_produces_no_geometry() {
        let chunk = Chunk::new();
        let layers = mesh_chunk_layers(&chunk, IVec3::ZERO, &|_, _, _| Block::Air.id());
        assert!(layers.opaque.vertices.is_empty());
        assert!(layers.opaque.indices.is_empty());
        assert!(layers.water.vertices.is_empty());
        assert!(layers.water.indices.is_empty());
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

    #[test]
    fn water_is_meshed_separately_with_a_lowered_surface() {
        let mut chunk = Chunk::new();
        chunk.set(4, 4, 4, Block::Water.id());
        let layers = water_layers(&chunk);
        assert!(layers.opaque.is_empty(), "l'eau n'entre pas dans l'opaque");
        assert_eq!(layers.water.vertices.len(), 24);
        assert_eq!(layers.water.indices.len(), 36);
        let max_y = layers
            .water
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        assert!(
            (max_y - 4.875).abs() < 1e-5,
            "surface d'eau abaissée : {max_y}"
        );
        for triangle in layers.water.indices.as_chunks::<3>().0 {
            let a = Vec3::from_array(layers.water.vertices[triangle[0] as usize].position);
            let b = Vec3::from_array(layers.water.vertices[triangle[1] as usize].position);
            let c = Vec3::from_array(layers.water.vertices[triangle[2] as usize].position);
            let normal = Vec3::from_array(layers.water.vertices[triangle[0] as usize].normal);
            assert!((b - a).cross(c - a).dot(normal) >= 0.0);
        }
    }

    #[test]
    fn adjacent_water_blocks_do_not_emit_a_shared_face() {
        let mut chunk = Chunk::new();
        chunk.set(4, 4, 4, Block::Water.id());
        chunk.set(5, 4, 4, Block::Water.id());
        let layers = water_layers(&chunk);
        assert_eq!(layers.water.vertices.len(), 10 * 4);
        assert_eq!(layers.water.indices.len(), 10 * 6);
    }

    #[test]
    fn water_skips_faces_against_stone_and_stone_keeps_its_face() {
        let mut chunk = Chunk::new();
        chunk.set(4, 4, 4, Block::Stone.id());
        chunk.set(5, 4, 4, Block::Water.id());
        let layers = water_layers(&chunk);
        // La pierre garde ses 6 faces : l'eau n'est pas opaque.
        assert_eq!(layers.opaque.vertices.len(), 6 * 4);
        // L'eau n'a pas de face contre la pierre : 5 faces visibles.
        assert_eq!(layers.water.vertices.len(), 5 * 4);
        assert!(
            layers
                .water
                .vertices
                .iter()
                .all(|vertex| vertex.normal != [-1.0, 0.0, 0.0]),
            "aucune face d'eau ne doit regarder la pierre"
        );
        assert!(
            layers
                .opaque
                .vertices
                .iter()
                .any(|vertex| vertex.normal == [1.0, 0.0, 0.0]),
            "la face de pierre vers l'eau reste visible"
        );
    }

    #[test]
    fn water_below_water_keeps_full_height_sides() {
        let mut chunk = Chunk::new();
        chunk.set(4, 4, 4, Block::Water.id());
        chunk.set(4, 5, 4, Block::Water.id());
        let layers = water_layers(&chunk);
        // 10 faces : 4 côtés + fond pour le bas, 4 côtés + dessus pour le haut.
        assert_eq!(layers.water.vertices.len(), 10 * 4);
        // Les faces latérales du bloc inférieur montent jusqu'à y = 5.0 (pas 4.875).
        let lower_side_max = layers
            .water
            .vertices
            .iter()
            .filter(|v| v.position[1] <= 5.0 && v.normal[1] == 0.0)
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        assert!((lower_side_max - 5.0).abs() < 1e-5);
    }

    #[test]
    fn flowing_water_surface_lowers_with_its_level() {
        let mut chunk = Chunk::new();
        chunk.set(4, 4, 4, Block::WaterFlow1.id());
        let layers = water_layers(&chunk);
        let max_y = layers
            .water
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        let expected = 4.0 + 0.875 - 0.105;
        assert!((max_y - expected).abs() < 1e-5, "surface : {max_y}");

        let mut chunk = Chunk::new();
        chunk.set(4, 4, 4, Block::WaterFalling.id());
        let layers = water_layers(&chunk);
        let max_y = layers
            .water
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        assert!((max_y - 5.0).abs() < 1e-5, "chute pleine hauteur : {max_y}");
    }
}
