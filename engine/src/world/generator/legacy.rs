//! Générateur historique de la v0.2.0, figé pour les anciennes sauvegardes.
//!
//! Le terrain produit doit rester identique au bloc près : ne pas modifier les formules, les
//! graines de bruit ni l'ordre des opérations. Le test `legacy_v1_chunks_match_v020_hashes`
//! vérifie des empreintes connues.

use noise::Perlin;

use crate::core::rng::{hash_unit, hash2};
use crate::voxel::block::Block;
use crate::voxel::chunk::{CHUNK_SIZE, CHUNK_SIZE_I, Chunk, ChunkPos};

use super::{BEACH_HEIGHT, Biome, MAX_SURFACE_HEIGHT, SPAWN_X, SPAWN_Z, Tree, fbm2, stamp_tree};

#[derive(Debug, Clone)]
pub(super) struct LegacyGen {
    seed: u64,
    continent: Perlin,
    hills: Perlin,
    forest: Perlin,
}

impl LegacyGen {
    pub(super) fn new(seed: u64) -> Self {
        let lo = seed as u32;
        let hi = (seed >> 32) as u32;
        Self {
            seed,
            continent: Perlin::new(lo),
            hills: Perlin::new(hi ^ 0x9E37_79B9),
            forest: Perlin::new(lo.rotate_left(13) ^ hi.rotate_right(7) ^ 0x51ED_270B),
        }
    }

    /// Altitude de la première case d'air au-dessus du sol pour une colonne.
    pub(super) fn height_at(&self, x: i32, z: i32) -> i32 {
        let fx = x as f64;
        let fz = z as f64;
        let continent = fbm2(&self.continent, fx, fz, 4, 0.0065);
        let hills = fbm2(&self.hills, fx, fz, 3, 0.022);
        let h = 28.0 + continent * 30.0 + hills * 5.0;
        h.round().clamp(4.0, MAX_SURFACE_HEIGHT as f64) as i32
    }

    /// Densité de forêt dans `[0, 1]` pour une colonne.
    pub(super) fn forest_density(&self, x: i32, z: i32) -> f32 {
        let f = fbm2(&self.forest, x as f64, z as f64, 2, 0.011);
        ((f + 0.12) * 1.35).clamp(0.0, 1.0) as f32
    }

    /// Biome d'une colonne (classification de la v0.2.0).
    pub(super) fn biome_at(&self, x: i32, z: i32) -> Biome {
        let h = self.height_at(x, z);
        if h <= BEACH_HEIGHT {
            Biome::Plage
        } else if self.forest_density(x, z) > 0.55 {
            Biome::Foret
        } else if h > 36 {
            Biome::Collines
        } else {
            Biome::Clairiere
        }
    }

    /// Arbre éventuel dont le tronc occupe la colonne `(x, z)`.
    pub(super) fn tree_at(&self, x: i32, z: i32) -> Option<Tree> {
        self.tree_at_with_height(x, z, self.height_at(x, z))
    }

    /// Comme [`LegacyGen::tree_at`], avec une hauteur de colonne déjà connue.
    fn tree_at_with_height(&self, x: i32, z: i32, h: i32) -> Option<Tree> {
        // Zone de départ dégagée pour apparaître dans une clairière.
        if (x - SPAWN_X).abs() <= 3 && (z - SPAWN_Z).abs() <= 3 {
            return None;
        }
        if h <= BEACH_HEIGHT {
            return None;
        }
        let density = self.forest_density(x, z);
        let probability = 0.003 + 0.038 * density;
        let roll_hash = hash2(x, z, self.seed ^ 0x5452_4545); // "TREE"
        if hash_unit(roll_hash) >= probability {
            return None;
        }
        let trunk_hash = hash2(x, z, self.seed ^ 0x5452_554E);
        let trunk = 4 + (trunk_hash % 2) as i32;
        Some(Tree {
            base_y: h + 1,
            trunk,
            seed: trunk_hash,
        })
    }

    /// Génère un chunk complet (terrain + arbres qui le chevauchent).
    pub(super) fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = Chunk::new();
        let origin = pos.origin();
        let bedrock = Block::Bedrock.id();
        let sand = Block::Sand.id();
        let grass = Block::Grass.id();
        let dirt = Block::Dirt.id();
        let stone = Block::Stone.id();

        // Hauteurs de la zone du chunk et de sa bordure de 2 blocs (houppiers), calculées une fois.
        const EXT: usize = CHUNK_SIZE + 4;
        let mut heights = [[0i32; EXT]; EXT];
        for (iz, row) in heights.iter_mut().enumerate() {
            for (ix, cell) in row.iter_mut().enumerate() {
                *cell = self.height_at(origin.x - 2 + ix as i32, origin.z - 2 + iz as i32);
            }
        }

        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let height = heights[lz + 2][lx + 2];
                let beach = height <= BEACH_HEIGHT;

                for ly in 0..CHUNK_SIZE {
                    let wy = origin.y + ly as i32;
                    let id = if wy == 0 {
                        bedrock
                    } else if wy > height {
                        Block::Air.id()
                    } else if wy == height {
                        if beach { sand } else { grass }
                    } else if wy >= height - 3 {
                        if beach { sand } else { dirt }
                    } else {
                        stone
                    };
                    if id != Block::Air.id() {
                        chunk.set(lx, ly, lz, id);
                    }
                }
            }
        }

        // Les houppiers débordent de 2 blocs : on examine aussi les colonnes voisines.
        // Un arbre d'une colonne de hauteur `h` occupe les blocs `h+1` à `h+6` au plus : les
        // colonnes hors de cette bande sont ignorées sans calculer leur forêt.
        let tree_min_h = origin.y - 6;
        let tree_max_h = origin.y + CHUNK_SIZE_I - 2;
        for (iz, row) in heights.iter().enumerate() {
            for (ix, &h) in row.iter().enumerate() {
                if h < tree_min_h || h > tree_max_h {
                    continue;
                }
                let tx = origin.x - 2 + ix as i32;
                let tz = origin.z - 2 + iz as i32;
                if let Some(tree) = self.tree_at_with_height(tx, tz, h) {
                    stamp_tree(&mut chunk, origin, tx, tz, &tree);
                }
            }
        }

        chunk.mesh_dirty = true;
        chunk
    }
}
