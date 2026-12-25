//! Génération procédurale et déterministe du monde : reliefs, plages, forêts.

use std::cell::RefCell;
use std::collections::HashMap;

use glam::IVec3;
use noise::{NoiseFn, Perlin};

use crate::core::rng::{hash_unit, hash2, hash3};
use crate::voxel::block::{Block, BlockId};
use crate::voxel::chunk::{CHUNK_SIZE, CHUNK_SIZE_I, Chunk, ChunkPos};

/// Nombre de chunks verticaux du monde (64 blocs de haut).
pub const WORLD_HEIGHT_CHUNKS: i32 = 4;
/// Hauteur totale du monde en blocs.
pub const WORLD_HEIGHT: i32 = WORLD_HEIGHT_CHUNKS * CHUNK_SIZE_I;
/// Altitude maximale de la surface (laisse la place aux arbres).
pub const MAX_SURFACE_HEIGHT: i32 = WORLD_HEIGHT - 14;
/// En dessous ou à cette altitude, le sol est sablonneux (plages).
pub const BEACH_HEIGHT: i32 = 19;
/// Colonne de départ protégée : aucun arbre n'y pousse.
pub const SPAWN_X: i32 = 8;
pub const SPAWN_Z: i32 = 8;
/// Taille maximale du cache des hauteurs de colonnes (le cache est vidé au-delà).
const HEIGHT_CACHE_LIMIT: usize = 32_768;

/// Grande zone écologique (utilisée par le HUD et préparée pour les biomes futurs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Biome {
    Plage,
    Foret,
    Clairiere,
    Collines,
}

impl Biome {
    pub const fn display_name(self) -> &'static str {
        match self {
            Biome::Plage => "Plage",
            Biome::Foret => "Forêt",
            Biome::Clairiere => "Clairière",
            Biome::Collines => "Collines",
        }
    }
}

/// Arbre déterministe dérivé d'une colonne.
#[derive(Debug, Clone, Copy)]
pub struct Tree {
    /// Altitude du premier bloc de tronc (juste au-dessus du sol).
    pub base_y: i32,
    /// Hauteur du tronc en blocs (4 ou 5).
    pub trunk: i32,
    pub seed: u64,
}

/// Générateur déterministe : le monde est une fonction pure de la graine et des coordonnées.
///
/// Les hauteurs de colonnes sont mises en cache (les 4 chunks verticaux d'une même colonne
/// partagent ainsi le même calcul de bruit).
#[derive(Debug, Clone)]
pub struct WorldGen {
    seed: u64,
    continent: Perlin,
    hills: Perlin,
    forest: Perlin,
    height_cache: RefCell<HashMap<(i32, i32), i32>>,
}

impl WorldGen {
    pub fn new(seed: u64) -> Self {
        let lo = seed as u32;
        let hi = (seed >> 32) as u32;
        Self {
            seed,
            continent: Perlin::new(lo),
            hills: Perlin::new(hi ^ 0x9E37_79B9),
            forest: Perlin::new(lo.rotate_left(13) ^ hi.rotate_right(7) ^ 0x51ED_270B),
            height_cache: RefCell::new(HashMap::new()),
        }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Altitude de la première case d'air au-dessus du sol pour une colonne.
    pub fn height_at(&self, x: i32, z: i32) -> i32 {
        let cached = self.height_cache.borrow().get(&(x, z)).copied();
        if let Some(height) = cached {
            return height;
        }
        let height = self.compute_height(x, z);
        let mut cache = self.height_cache.borrow_mut();
        if cache.len() >= HEIGHT_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert((x, z), height);
        height
    }

    /// Calcul du bruit de relief pour une colonne (sans cache).
    fn compute_height(&self, x: i32, z: i32) -> i32 {
        let fx = x as f64;
        let fz = z as f64;
        let continent = fbm2(&self.continent, fx, fz, 4, 0.0065);
        let hills = fbm2(&self.hills, fx, fz, 3, 0.022);
        let h = 28.0 + continent * 30.0 + hills * 5.0;
        h.round().clamp(4.0, MAX_SURFACE_HEIGHT as f64) as i32
    }

    /// Densité de forêt dans `[0, 1]` pour une colonne.
    pub fn forest_density(&self, x: i32, z: i32) -> f32 {
        let f = fbm2(&self.forest, x as f64, z as f64, 2, 0.011);
        ((f + 0.12) * 1.35).clamp(0.0, 1.0) as f32
    }

    /// Biome d'une colonne.
    pub fn biome_at(&self, x: i32, z: i32) -> Biome {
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
    pub fn tree_at(&self, x: i32, z: i32) -> Option<Tree> {
        self.tree_at_with_height(x, z, self.height_at(x, z))
    }

    /// Comme [`WorldGen::tree_at`], avec une hauteur de colonne déjà connue.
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
    pub fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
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
                    let id: BlockId = if wy == 0 {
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

/// Écrit un bloc dans le chunk s'il tombe dans ses limites.
fn place_if_inside(
    chunk: &mut Chunk,
    origin: IVec3,
    wx: i32,
    wy: i32,
    wz: i32,
    id: BlockId,
    only_into_air: bool,
) {
    let lx = wx - origin.x;
    let ly = wy - origin.y;
    let lz = wz - origin.z;
    if !(0..CHUNK_SIZE_I).contains(&lx)
        || !(0..CHUNK_SIZE_I).contains(&ly)
        || !(0..CHUNK_SIZE_I).contains(&lz)
    {
        return;
    }
    let (ux, uy, uz) = (lx as usize, ly as usize, lz as usize);
    if only_into_air && chunk.get(ux, uy, uz) != Block::Air.id() {
        return;
    }
    chunk.set(ux, uy, uz, id);
}

/// Estampille le tronc et le houppier d'un arbre dans un chunk.
fn stamp_tree(chunk: &mut Chunk, origin: IVec3, tx: i32, tz: i32, tree: &Tree) {
    let top_log = tree.base_y + tree.trunk - 1;
    let leaves = Block::Leaves.id();

    // Houppier : 4 couches de feuilles autour du sommet du tronc.
    for (dy, radius) in [(-2i32, 2i32), (-1, 2), (0, 2), (1, 1)] {
        let wy = top_log + dy;
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let ax = dx.abs();
                let az = dz.abs();
                // Coins retirés pour arrondir, base amincie.
                if ax == radius && az == radius {
                    continue;
                }
                if dy == -2 && (ax == radius || az == radius) {
                    continue;
                }
                // Quelques trous déterministes pour un feuillage moins cubique.
                if dy >= -1 {
                    let hole = hash3(tx + dx, wy, tz + dz, tree.seed ^ 0x4C_4541_56);
                    if hash_unit(hole) < 0.07 {
                        continue;
                    }
                }
                place_if_inside(chunk, origin, tx + dx, wy, tz + dz, leaves, true);
            }
        }
    }

    // Tronc : remplace l'air et les feuilles sur son passage.
    let log = Block::Log.id();
    for i in 0..tree.trunk {
        place_if_inside(chunk, origin, tx, tree.base_y + i, tz, log, false);
    }
}

/// Bruit de Perlin fractionnaire (fBm) normalisé dans environ `[-0.7, 0.7]`.
fn fbm2(noise: &Perlin, x: f64, z: f64, octaves: u32, frequency: f64) -> f64 {
    let mut sum = 0.0;
    let mut amplitude = 1.0;
    let mut norm = 0.0;
    let mut freq = frequency;
    for octave in 0..octaves {
        let offset_x = octave as f64 * 31.7;
        let offset_z = octave as f64 * 17.3;
        sum += noise.get([x * freq + offset_x, z * freq + offset_z]) * amplitude;
        norm += amplitude;
        amplitude *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic() {
        let a = WorldGen::new(1234);
        let b = WorldGen::new(1234);
        let pos = ChunkPos::new(-2, 1, 3);
        let ca = a.generate_chunk(pos);
        let cb = b.generate_chunk(pos);
        assert_eq!(ca.blocks(), cb.blocks());
        assert_eq!(a.height_at(40, -70), b.height_at(40, -70));
        assert_eq!(a.tree_at(25, 31).is_some(), b.tree_at(25, 31).is_some());
    }

    #[test]
    fn heights_are_in_range_and_varied() {
        let generator = WorldGen::new(77);
        let mut min = i32::MAX;
        let mut max = i32::MIN;
        for z in (-200..200).step_by(7) {
            for x in (-200..200).step_by(7) {
                let h = generator.height_at(x, z);
                assert!(
                    (4..=MAX_SURFACE_HEIGHT).contains(&h),
                    "hauteur {h} hors bornes"
                );
                min = min.min(h);
                max = max.max(h);
            }
        }
        assert!(max - min > 8, "le relief devrait varier : {min}..{max}");
    }

    #[test]
    fn chunks_contain_surface_and_bedrock() {
        let generator = WorldGen::new(2026);
        let h = generator.height_at(SPAWN_X, SPAWN_Z);
        assert!(h > BEACH_HEIGHT, "le spawn doit être sur la terre ferme");
        let surface_chunk = generator.generate_chunk(ChunkPos::from_world(SPAWN_X, h, SPAWN_Z).0);
        let local_y = (h % CHUNK_SIZE_I) as usize;
        let block = Block::from_id(surface_chunk.get(
            (SPAWN_X % CHUNK_SIZE_I) as usize,
            local_y,
            (SPAWN_Z % CHUNK_SIZE_I) as usize,
        ))
        .unwrap();
        assert_eq!(block, Block::Grass);

        let bottom = generator.generate_chunk(ChunkPos::new(0, 0, 0));
        assert_eq!(bottom.get(0, 0, 0), Block::Bedrock.id());
        assert_eq!(bottom.get(4, 5, 7), Block::Stone.id());
    }

    #[test]
    fn forests_grow_some_trees_but_not_at_spawn() {
        let generator = WorldGen::new(2026);
        assert!(generator.tree_at(SPAWN_X, SPAWN_Z).is_none());
        assert!(generator.tree_at(SPAWN_X + 2, SPAWN_Z - 1).is_none());
        let mut trees = 0;
        for z in -80..80 {
            for x in -80..80 {
                if generator.tree_at(x, z).is_some() {
                    trees += 1;
                }
            }
        }
        assert!(trees > 40, "trop peu d'arbres : {trees}");
        assert!(trees < 1200, "trop d'arbres : {trees}");
    }

    #[test]
    fn cached_heights_do_not_change_generated_blocks() {
        let cached = WorldGen::new(2026);
        let pos = ChunkPos::from_world(SPAWN_X, 30, SPAWN_Z).0;
        let first = cached.generate_chunk(pos);
        // Deuxième génération : les hauteurs viennent du cache.
        let second = cached.generate_chunk(pos);
        let fresh = WorldGen::new(2026).generate_chunk(pos);
        assert_eq!(first.blocks(), fresh.blocks());
        assert_eq!(second.blocks(), fresh.blocks());
        let height = cached.height_at(SPAWN_X, SPAWN_Z);
        assert_eq!(height, WorldGen::new(2026).height_at(SPAWN_X, SPAWN_Z));
    }

    #[test]
    fn trees_are_stamped_across_chunk_borders() {
        let generator = WorldGen::new(2026);
        // Cherche un arbre proche d'une frontière de chunk et vérifie que les feuilles
        // apparaissent des deux côtés.
        let mut checked = 0;
        'outer: for cz in -6..6 {
            for cx in -6..6 {
                for tz in (cx * 16 - 2)..(cx * 16 + 18) {
                    for tx in (cz * 16 - 2)..(cz * 16 + 18) {
                        if let Some(tree) = generator.tree_at(tx, tz) {
                            let local_x = tx.rem_euclid(CHUNK_SIZE_I);
                            if local_x == 0 || local_x == 1 {
                                let top = tree.base_y + tree.trunk;
                                let left = generator
                                    .generate_chunk(ChunkPos::from_world(tx - 1, top, tz).0);
                                let right =
                                    generator.generate_chunk(ChunkPos::from_world(tx, top, tz).0);
                                let has_left_leaves = left.non_air_count() > 0;
                                let has_right_leaves = right.non_air_count() > 0;
                                if has_left_leaves && has_right_leaves {
                                    checked += 1;
                                    if checked >= 3 {
                                        break 'outer;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(
            checked >= 1,
            "aucun arbre à cheval sur une frontière trouvé"
        );
    }
}
