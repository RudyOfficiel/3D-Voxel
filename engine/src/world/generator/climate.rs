//! Générateur v2 : climat (température, humidité), biomes, transitions douces, spawn protégé.
//!
//! Tous les calculs sont des fonctions pures de la graine et des coordonnées. Aucun état mutable
//! partagé : ce générateur est `Send + Sync`.

use noise::Perlin;

use crate::core::rng::{hash_unit, hash2};
use crate::voxel::block::Block;
use crate::voxel::chunk::{CHUNK_SIZE, CHUNK_SIZE_I, Chunk, ChunkPos};

use super::{Biome, MAX_SURFACE_HEIGHT, SEA_LEVEL, SPAWN_X, SPAWN_Z, Tree, fbm2, stamp_tree};

/// Altitude minimale du spawn protégé (au-dessus du niveau de la mer).
const SPAWN_MIN_HEIGHT: f32 = 26.0;
/// Rayon de la clairière de spawn (herbe, clairière, sans arbre).
const SPAWN_RADIUS: f32 = 6.0;
/// Fin du lissage de la hauteur autour du spawn.
const SPAWN_BLEND_RADIUS: f32 = 16.0;
/// Les arbres sont exclus un peu au-delà de la clairière pour que leur houppier ne la couvre pas.
const SPAWN_TREE_EXCLUSION: f32 = 8.0;
/// Au-dessus de cette altitude, un biome Montagnes a une surface de pierre.
const MOUNTAIN_STONE_LINE: i32 = 40;
/// Limite des arbres en montagne.
const MOUNTAIN_TREE_LINE: i32 = 38;

/// Description d'une colonne en version 2.
#[derive(Debug, Clone, Copy)]
struct Column {
    height: i32,
    biome: Biome,
    forest_density: f32,
    protected_spawn: bool,
}

const EMPTY_COLUMN: Column = Column {
    height: 0,
    biome: Biome::Clairiere,
    forest_density: 0.0,
    protected_spawn: false,
};

#[derive(Debug, Clone)]
pub(super) struct ClimateGen {
    seed: u64,
    continent: Perlin,
    hills: Perlin,
    temperature: Perlin,
    humidity: Perlin,
    mountain: Perlin,
}

impl ClimateGen {
    pub(super) fn new(seed: u64) -> Self {
        let lo = seed as u32;
        let hi = (seed >> 32) as u32;
        Self {
            seed,
            continent: Perlin::new(lo),
            hills: Perlin::new(hi ^ 0x9E37_79B9),
            temperature: Perlin::new(
                lo.wrapping_mul(0x9E37_79B1) ^ hi.rotate_left(7) ^ 0xC2B2_AE35,
            ),
            humidity: Perlin::new(hi.wrapping_mul(0x85EB_CA6B) ^ lo.rotate_right(9) ^ 0x27D4_EB2F),
            mountain: Perlin::new(lo.rotate_left(19) ^ hi.wrapping_mul(0x1656_67B1) ^ 0xD1B5_4A35),
        }
    }

    /// Altitude de la première case d'air au-dessus du sol.
    pub(super) fn height_at(&self, x: i32, z: i32) -> i32 {
        self.evaluate_column(x, z).height
    }

    /// Biome dominant de la colonne.
    pub(super) fn biome_at(&self, x: i32, z: i32) -> Biome {
        self.evaluate_column(x, z).biome
    }

    /// Densité de forêt dans `[0, 1]` (humidité lissée).
    pub(super) fn forest_density(&self, x: i32, z: i32) -> f32 {
        self.evaluate_column(x, z).forest_density
    }

    /// Arbre éventuel dont le tronc occupe `(x, z)`.
    pub(super) fn tree_at(&self, x: i32, z: i32) -> Option<Tree> {
        let column = self.evaluate_column(x, z);
        self.tree_at_with_column(x, z, column)
    }

    fn tree_at_with_column(&self, x: i32, z: i32, column: Column) -> Option<Tree> {
        if column.protected_spawn {
            return None;
        }
        let dx = (x - SPAWN_X) as f32;
        let dz = (z - SPAWN_Z) as f32;
        if dx * dx + dz * dz <= SPAWN_TREE_EXCLUSION * SPAWN_TREE_EXCLUSION {
            return None;
        }
        let density = column.forest_density.clamp(0.0, 1.0);
        let probability = match column.biome {
            Biome::Foret => 0.006 + 0.050 * density,
            Biome::Collines => 0.0015 + 0.012 * density,
            Biome::Clairiere => 0.001 + 0.007 * density,
            Biome::Montagnes if column.height < MOUNTAIN_TREE_LINE => 0.001 + 0.008 * density,
            _ => 0.0,
        };
        if probability <= 0.0 {
            return None;
        }
        let roll_hash = hash2(x, z, self.seed ^ 0x5452_4545); // "TREE"
        if hash_unit(roll_hash) >= probability {
            return None;
        }
        let trunk_hash = hash2(x, z, self.seed ^ 0x5452_554E);
        let trunk = 4 + (trunk_hash % 2) as i32;
        Some(Tree {
            base_y: column.height + 1,
            trunk,
            seed: trunk_hash,
        })
    }

    /// Évalue une colonne : climat, relief, biomes pondérés, spawn protégé.
    fn evaluate_column(&self, x: i32, z: i32) -> Column {
        let fx = x as f64;
        let fz = z as f64;
        let continent = normalized_fbm(&self.continent, fx, fz, 4, 0.0065);
        let hill = normalized_fbm(&self.hills, fx, fz, 3, 0.022);
        let mountain_noise = normalized_fbm(&self.mountain, fx, fz, 3, 0.0085);
        let temperature = normalized_fbm(&self.temperature, fx, fz, 3, 0.0040);
        let humidity = normalized_fbm(&self.humidity, fx, fz, 3, 0.0040);

        // Relief de base avant reliefs spéciaux.
        let base = 27.0 + continent * 15.0 + hill * 4.0;
        let high_land = smoothstep(28.0, 41.0, base);
        let ridge = (1.0 - mountain_noise.abs()).clamp(0.0, 1.0);
        let mountain_w = smoothstep(0.28, 0.72, 0.55 * high_land + 0.45 * ridge);
        let hill_w =
            (1.0 - mountain_w) * smoothstep(0.08, 0.55, hill) * smoothstep(18.0, 26.0, base);
        let rest = (1.0 - mountain_w - hill_w).clamp(0.0, 1.0);

        // Poids climatiques : désert (chaud et sec), forêt (humide), clairière (reste).
        let warm = smoothstep(0.02, 0.40, temperature);
        let dry = 1.0 - smoothstep(-0.35, 0.10, humidity);
        let desert_raw = warm * dry;
        let wet = smoothstep(-0.10, 0.45, humidity);
        let forest_raw = wet * (1.0 - desert_raw);
        let clearing_raw = (1.0 - desert_raw - forest_raw).max(0.0);

        let desert_w = desert_raw * rest;
        let forest_w = forest_raw * rest;
        let clearing_w = clearing_raw * rest;

        // Hauteur : le désert aplatit un peu les collines, la montagne ajoute un relief ridgé.
        let flat = 1.0 - 0.35 * desert_raw;
        let base_h = 27.0 + continent * 15.0 + hill * 4.0 * flat;
        let ridge_peak = ridge.powf(1.3) * 11.0 + 4.0;
        let raw_height = base_h + mountain_w * ridge_peak;

        // Clairière de spawn : hauteur remontée au-dessus de l'eau, lissée autour.
        let dx = (x - SPAWN_X) as f32;
        let dz = (z - SPAWN_Z) as f32;
        let distance = dx.hypot(dz);
        let protected_spawn = distance <= SPAWN_RADIUS;
        let target = raw_height.max(SPAWN_MIN_HEIGHT);
        let influence = 1.0 - smoothstep(SPAWN_RADIUS, SPAWN_BLEND_RADIUS, distance);
        let adjusted = raw_height + (target - raw_height) * influence;
        let height = adjusted.round().clamp(4.0, MAX_SURFACE_HEIGHT as f32) as i32;

        let biome = if protected_spawn {
            Biome::Clairiere
        } else if height < SEA_LEVEL {
            Biome::Mer
        } else if height <= SEA_LEVEL + 1 {
            Biome::Plage
        } else {
            let mut best = (Biome::Clairiere, clearing_w);
            for (candidate, weight) in [
                (Biome::Foret, forest_w),
                (Biome::Collines, hill_w),
                (Biome::Montagnes, mountain_w),
                (Biome::Desert, desert_w),
            ] {
                if weight > best.1 {
                    best = (candidate, weight);
                }
            }
            best.0
        };

        let forest_density = smoothstep(-0.25, 0.55, humidity);

        Column {
            height,
            biome,
            forest_density,
            protected_spawn,
        }
    }

    pub(super) fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = Chunk::new();
        let origin = pos.origin();

        // Colonnes du chunk et de sa bordure de 2 blocs (houppiers), évaluées une seule fois.
        const EXT: usize = CHUNK_SIZE + 4;
        let mut columns = [[EMPTY_COLUMN; EXT]; EXT];
        for (iz, row) in columns.iter_mut().enumerate() {
            for (ix, cell) in row.iter_mut().enumerate() {
                *cell = self.evaluate_column(origin.x - 2 + ix as i32, origin.z - 2 + iz as i32);
            }
        }

        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let column = columns[lz + 2][lx + 2];
                for ly in 0..CHUNK_SIZE {
                    let wy = origin.y + ly as i32;
                    let id = surface_block(column.biome, column.height, wy);
                    if id != Block::Air.id() {
                        chunk.set(lx, ly, lz, id);
                    }
                }
            }
        }

        // Arbres : mêmes bornes de bande verticale que la v0.2 (tronc et houppier).
        let tree_min_h = origin.y - 6;
        let tree_max_h = origin.y + CHUNK_SIZE_I - 2;
        for (iz, row) in columns.iter().enumerate() {
            for (ix, &column) in row.iter().enumerate() {
                let h = column.height;
                if h < tree_min_h || h > tree_max_h {
                    continue;
                }
                let tx = origin.x - 2 + ix as i32;
                let tz = origin.z - 2 + iz as i32;
                if let Some(tree) = self.tree_at_with_column(tx, tz, column) {
                    stamp_tree(&mut chunk, origin, tx, tz, &tree);
                }
            }
        }

        chunk.mesh_dirty = true;
        chunk
    }
}

/// Bloc à une altitude donnée pour une colonne de biome et de hauteur connues.
fn surface_block(biome: Biome, height: i32, y: i32) -> u16 {
    if y == 0 {
        return Block::Bedrock.id();
    }
    if y > height {
        return Block::Air.id();
    }
    let depth = height - y;
    let block = match biome {
        Biome::Mer | Biome::Plage => {
            if depth <= 3 {
                Block::Sand
            } else {
                Block::Stone
            }
        }
        Biome::Desert => {
            if depth <= 4 {
                Block::Sand
            } else if depth <= 8 {
                Block::Sandstone
            } else {
                Block::Stone
            }
        }
        Biome::Montagnes => {
            if height >= MOUNTAIN_STONE_LINE {
                Block::Stone
            } else if depth == 0 {
                Block::Grass
            } else if depth <= 3 {
                Block::Dirt
            } else {
                Block::Stone
            }
        }
        _ => {
            if depth == 0 {
                Block::Grass
            } else if depth <= 3 {
                Block::Dirt
            } else {
                Block::Stone
            }
        }
    };
    block.id()
}

fn normalized_fbm(noise: &Perlin, x: f64, z: f64, octaves: u32, frequency: f64) -> f32 {
    (fbm2(noise, x, z, octaves, frequency) / 0.65).clamp(-1.0, 1.0) as f32
}

/// Fonction de lissage : 0 sous `edge0`, 1 au-dessus de `edge1`, transition cubique.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < f32::EPSILON {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_material_follows_biome() {
        let block = |biome, height, y| Block::from_id(surface_block(biome, height, y)).unwrap();
        assert_eq!(block(Biome::Foret, 30, 30), Block::Grass);
        assert_eq!(block(Biome::Foret, 30, 29), Block::Dirt);
        assert_eq!(block(Biome::Foret, 30, 26), Block::Stone);
        assert_eq!(block(Biome::Desert, 30, 30), Block::Sand);
        assert_eq!(block(Biome::Desert, 30, 25), Block::Sandstone);
        assert_eq!(block(Biome::Desert, 30, 21), Block::Stone);
        assert_eq!(block(Biome::Mer, 15, 15), Block::Sand);
        assert_eq!(block(Biome::Plage, 21, 21), Block::Sand);
        assert_eq!(block(Biome::Montagnes, 45, 45), Block::Stone);
        assert_eq!(block(Biome::Montagnes, 35, 35), Block::Grass);
        assert_eq!(block(Biome::Foret, 30, 0), Block::Bedrock);
        assert_eq!(block(Biome::Foret, 30, 31), Block::Air);
    }
}
