//! Génération procédurale et déterministe du monde.
//!
//! Deux versions coexistent :
//! - version 1 (`legacy`) : générateur de la v0.2.0, figé pour les anciennes sauvegardes ;
//! - version 2 (`climate`) : climat, biomes, transitions douces et spawn protégé (v0.3.0).
//!
//! `WorldGen::new(seed)` utilise la dernière version ; `WorldGen::new_versioned(seed, version)`
//! permet de reconstruire exactement le terrain d'un ancien monde.

pub mod climate;
pub mod legacy;

use glam::IVec3;

use crate::core::rng::{hash_unit, hash3};
use crate::voxel::block::{Block, BlockId};
use crate::voxel::chunk::{CHUNK_SIZE_I, Chunk, ChunkPos};

/// Nombre de chunks verticaux du monde (64 blocs de haut).
pub const WORLD_HEIGHT_CHUNKS: i32 = 4;
/// Hauteur totale du monde en blocs.
pub const WORLD_HEIGHT: i32 = WORLD_HEIGHT_CHUNKS * CHUNK_SIZE_I;
/// Altitude maximale de la surface (laisse la place aux arbres).
pub const MAX_SURFACE_HEIGHT: i32 = WORLD_HEIGHT - 14;
/// En dessous ou à cette altitude, le sol est sablonneux (plages et fonds marins).
pub const BEACH_HEIGHT: i32 = 19;
/// Niveau de la mer de la version 2 du générateur (les blocs d'eau arrivent à l'étape B).
pub const SEA_LEVEL: i32 = 20;
/// Colonne de départ protégée : aucun arbre n'y pousse.
pub const SPAWN_X: i32 = 8;
pub const SPAWN_Z: i32 = 8;

/// Version du générateur utilisée par les nouveaux mondes.
pub const GENERATOR_VERSION: u32 = 2;
/// Version historique du générateur (v0.1.x et v0.2.0), conservée pour les anciennes sauvegardes.
pub const LEGACY_GENERATOR_VERSION: u32 = 1;

/// Vrai si une version de générateur est prise en charge.
pub const fn is_supported_generator_version(version: u32) -> bool {
    version == LEGACY_GENERATOR_VERSION || version == GENERATOR_VERSION
}

/// Grande zone écologique d'une colonne.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Biome {
    Plage,
    Mer,
    Riviere,
    Lac,
    Foret,
    Clairiere,
    Collines,
    Montagnes,
    Desert,
}

impl Biome {
    pub const fn display_name(self) -> &'static str {
        match self {
            Biome::Plage => "Plage",
            Biome::Mer => "Mer",
            Biome::Riviere => "Rivière",
            Biome::Lac => "Lac",
            Biome::Foret => "Forêt",
            Biome::Clairiere => "Clairière",
            Biome::Collines => "Collines",
            Biome::Montagnes => "Montagnes",
            Biome::Desert => "Désert",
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

#[derive(Debug, Clone)]
enum Generator {
    Legacy(legacy::LegacyGen),
    V2(Box<climate::ClimateGen>),
}

/// Générateur déterministe : le monde est une fonction pure de la graine, de la version du
/// générateur et des coordonnées. Aucun cache partagé mutable : il est `Send + Sync`.
#[derive(Debug, Clone)]
pub struct WorldGen {
    seed: u64,
    version: u32,
    inner: Generator,
}

impl WorldGen {
    /// Crée un générateur pour un nouveau monde (dernière version).
    pub fn new(seed: u64) -> Self {
        Self::new_versioned(seed, GENERATOR_VERSION)
    }

    /// Crée un générateur d'une version donnée. Une version inconnue retombe sur la dernière.
    pub fn new_versioned(seed: u64, version: u32) -> Self {
        if version == LEGACY_GENERATOR_VERSION {
            Self {
                seed,
                version: LEGACY_GENERATOR_VERSION,
                inner: Generator::Legacy(legacy::LegacyGen::new(seed)),
            }
        } else {
            Self {
                seed,
                version: GENERATOR_VERSION,
                inner: Generator::V2(Box::new(climate::ClimateGen::new(seed))),
            }
        }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Version du générateur utilisée par ce monde.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Altitude de la première case d'air au-dessus du sol pour une colonne.
    pub fn height_at(&self, x: i32, z: i32) -> i32 {
        match &self.inner {
            Generator::Legacy(generator) => generator.height_at(x, z),
            Generator::V2(generator) => generator.height_at(x, z),
        }
    }

    /// Densité de forêt dans `[0, 1]` pour une colonne.
    pub fn forest_density(&self, x: i32, z: i32) -> f32 {
        match &self.inner {
            Generator::Legacy(generator) => generator.forest_density(x, z),
            Generator::V2(generator) => generator.forest_density(x, z),
        }
    }

    /// Biome d'une colonne.
    pub fn biome_at(&self, x: i32, z: i32) -> Biome {
        match &self.inner {
            Generator::Legacy(generator) => generator.biome_at(x, z),
            Generator::V2(generator) => generator.biome_at(x, z),
        }
    }

    /// Niveau supérieur de l'eau dans la colonne (`None` si la colonne est sèche).
    ///
    /// Le générateur historique v1 n'a pas d'eau : il renvoie toujours `None`.
    pub fn water_top_at(&self, x: i32, z: i32) -> Option<i32> {
        match &self.inner {
            Generator::Legacy(_) => None,
            Generator::V2(generator) => generator.water_top_at(x, z),
        }
    }

    /// Arbre éventuel dont le tronc occupe la colonne `(x, z)`.
    pub fn tree_at(&self, x: i32, z: i32) -> Option<Tree> {
        match &self.inner {
            Generator::Legacy(generator) => generator.tree_at(x, z),
            Generator::V2(generator) => generator.tree_at(x, z),
        }
    }

    /// Génère un chunk complet (terrain et arbres qui le chevauchent).
    pub fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
        match &self.inner {
            Generator::Legacy(generator) => generator.generate_chunk(pos),
            Generator::V2(generator) => generator.generate_chunk(pos),
        }
    }
}

/// Bruit de Perlin fractionnaire (fBm) normalisé dans environ `[-0.7, 0.7]`.
pub(super) fn fbm2(noise: &noise::Perlin, x: f64, z: f64, octaves: u32, frequency: f64) -> f64 {
    use noise::NoiseFn;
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

/// Écrit un bloc dans le chunk s'il tombe dans ses limites.
pub(super) fn place_if_inside(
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
pub(super) fn stamp_tree(chunk: &mut Chunk, origin: IVec3, tx: i32, tz: i32, tree: &Tree) {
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
                    let hole = hash3(tx + dx, wy, tz + dz, tree.seed ^ 0x4C45_4156);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv_chunk(chunk: &Chunk) -> u64 {
        let mut hash = 14695981039346656037u64;
        for &id in chunk.blocks() {
            for byte in id.to_le_bytes() {
                hash ^= byte as u64;
                hash = hash.wrapping_mul(1099511628211);
            }
        }
        hash
    }

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn generator_is_send_sync() {
        assert_send_sync::<WorldGen>();
        assert_send_sync::<Chunk>();
    }

    #[test]
    fn generator_versions_are_selected_correctly() {
        assert_eq!(WorldGen::new(2026).version(), GENERATOR_VERSION);
        assert_eq!(
            WorldGen::new_versioned(2026, 1).version(),
            LEGACY_GENERATOR_VERSION
        );
        assert!(is_supported_generator_version(1));
        assert!(is_supported_generator_version(2));
        assert!(!is_supported_generator_version(0));
        assert!(!is_supported_generator_version(3));
    }

    #[test]
    fn legacy_v1_chunks_match_v020_hashes() {
        let cases = [
            (2026u64, 0, 1, 0, 0xcafd352c1814da2eu64, 2852usize),
            (2026, 1, 1, 0, 0xaff954b86f44d6b7, 3308),
            (2026, -2, 2, 3, 0x5da9763f339d1151, 298),
            (1234, 2, 1, -1, 0x6c7229d1a584af2d, 2167),
        ];
        for (seed, x, y, z, expected_hash, expected_non_air) in cases {
            let generator = WorldGen::new_versioned(seed, LEGACY_GENERATOR_VERSION);
            let chunk = generator.generate_chunk(ChunkPos::new(x, y, z));
            assert_eq!(chunk.non_air_count(), expected_non_air);
            assert_eq!(
                fnv_chunk(&chunk),
                expected_hash,
                "seed {seed}, chunk ({x}, {y}, {z})"
            );
        }
    }

    #[test]
    fn legacy_v1_biomes_keep_the_old_enumeration() {
        let generator = WorldGen::new_versioned(2026, LEGACY_GENERATOR_VERSION);
        for z in (-160..160).step_by(8) {
            for x in (-160..160).step_by(8) {
                let biome = generator.biome_at(x, z);
                assert!(matches!(
                    biome,
                    Biome::Plage | Biome::Foret | Biome::Clairiere | Biome::Collines
                ));
            }
        }
    }

    #[test]
    fn v2_generation_is_deterministic() {
        let a = WorldGen::new(1234);
        let b = WorldGen::new(1234);
        let pos = ChunkPos::new(-2, 1, 3);
        assert_eq!(
            a.generate_chunk(pos).blocks(),
            b.generate_chunk(pos).blocks()
        );
        assert_eq!(a.height_at(40, -70), b.height_at(40, -70));
        assert_eq!(a.biome_at(40, -70), b.biome_at(40, -70));
        assert_eq!(a.tree_at(25, 31).is_some(), b.tree_at(25, 31).is_some());
        assert_eq!(a.forest_density(40, -70), b.forest_density(40, -70));
    }

    #[test]
    fn v2_heights_are_in_range_and_varied() {
        let generator = WorldGen::new(77);
        let mut min = i32::MAX;
        let mut max = i32::MIN;
        for z in (-400..400).step_by(16) {
            for x in (-400..400).step_by(16) {
                let h = generator.height_at(x, z);
                assert!(
                    (4..=MAX_SURFACE_HEIGHT).contains(&h),
                    "hauteur {h} hors bornes"
                );
                min = min.min(h);
                max = max.max(h);
            }
        }
        assert!(max - min > 12, "le relief devrait varier : {min}..{max}");
    }

    #[test]
    fn v2_land_and_water_biomes_appear_across_seeds() {
        let mut counts = std::collections::HashMap::new();
        for seed in [2026u64, 1234, 42, 7, 99] {
            let generator = WorldGen::new(seed);
            for z in (-480..=480).step_by(20) {
                for x in (-480..=480).step_by(20) {
                    *counts.entry(generator.biome_at(x, z)).or_insert(0usize) += 1;
                }
            }
        }
        for biome in [
            Biome::Foret,
            Biome::Clairiere,
            Biome::Collines,
            Biome::Montagnes,
            Biome::Desert,
            Biome::Plage,
            Biome::Mer,
            Biome::Riviere,
            Biome::Lac,
        ] {
            let count = counts.get(&biome).copied().unwrap_or(0);
            assert!(count > 0, "biome {biome:?} absent : {counts:?}");
        }
    }

    #[test]
    fn v2_biome_transitions_have_no_cliffs() {
        let generator = WorldGen::new(2026);
        let mut transitions = 0usize;
        for line in [-360, -240, -120, 40, 160, 280] {
            let mut previous_biome = generator.biome_at(-400, line);
            let mut previous_height = generator.height_at(-400, line);
            for x in -399..=400 {
                let height = generator.height_at(x, line);
                let biome = generator.biome_at(x, line);
                let delta = (height - previous_height).abs();
                // Le spawn protégé lisse sa hauteur sur un rayon de 16 blocs : on tolère sa pente.
                let near_spawn = (x - SPAWN_X).abs() <= 16 && (line - SPAWN_Z).abs() <= 16;
                if !near_spawn {
                    assert!(
                        delta <= 4,
                        "pente brutale près de ({x}, {line}) : {previous_height} -> {height}"
                    );
                }
                if biome != previous_biome {
                    transitions += 1;
                }
                previous_biome = biome;
                previous_height = height;
            }
        }
        assert!(transitions >= 10, "trop peu de transitions : {transitions}");
    }

    #[test]
    fn v2_spawn_is_protected_for_many_seeds() {
        for seed in 0..50u64 {
            let generator = WorldGen::new(seed);
            let height = generator.height_at(SPAWN_X, SPAWN_Z);
            assert!(
                height > SEA_LEVEL + 1,
                "seed {seed} : spawn à {height}, pas au-dessus de l'eau"
            );
            assert_eq!(generator.biome_at(SPAWN_X, SPAWN_Z), Biome::Clairiere);
            assert!(generator.water_top_at(SPAWN_X, SPAWN_Z).is_none());
            for dx in -3..=3 {
                for dz in -3..=3 {
                    assert!(
                        generator.tree_at(SPAWN_X + dx, SPAWN_Z + dz).is_none(),
                        "seed {seed} : arbre dans la clairière de spawn"
                    );
                }
            }
            let pos = ChunkPos::from_world(SPAWN_X, height, SPAWN_Z).0;
            let chunk = generator.generate_chunk(pos);
            let local_y = (height % CHUNK_SIZE_I) as usize;
            let local_x = (SPAWN_X % CHUNK_SIZE_I) as usize;
            let local_z = (SPAWN_Z % CHUNK_SIZE_I) as usize;
            let block = Block::from_id(chunk.get(local_x, local_y, local_z)).unwrap();
            assert_eq!(block, Block::Grass, "seed {seed} : sol du spawn");
        }
    }

    #[test]
    fn v2_chunks_contain_surface_and_bedrock() {
        let generator = WorldGen::new(2026);
        let bottom = generator.generate_chunk(ChunkPos::new(0, 0, 0));
        assert_eq!(bottom.get(0, 0, 0), Block::Bedrock.id());
        assert_eq!(bottom.get(4, 5, 7), Block::Stone.id());
    }

    #[test]
    fn v2_trees_follow_biomes_and_exist() {
        let generator = WorldGen::new(2026);
        let mut trees = 0usize;
        let mut forest_trees = 0usize;
        for z in (-96..=96).step_by(2) {
            for x in (-96..=96).step_by(2) {
                let biome = generator.biome_at(x, z);
                let tree = generator.tree_at(x, z);
                if let (Biome::Desert | Biome::Mer | Biome::Plage, Some(_)) = (biome, tree) {
                    panic!("arbre interdit dans {biome:?} en ({x}, {z})");
                }
                if tree.is_some() {
                    trees += 1;
                    if biome == Biome::Foret {
                        forest_trees += 1;
                    }
                }
            }
        }
        assert!(trees >= 5, "trop peu d'arbres : {trees}");
        assert!(forest_trees >= 1, "aucun arbre en forêt : {trees}");
    }

    #[test]
    fn v2_hydrography_biomes_exist_across_seeds() {
        let mut rivers = 0usize;
        let mut lakes = 0usize;
        for seed in [2026u64, 1234, 42, 7, 99] {
            let generator = WorldGen::new(seed);
            for z in (-480..=480).step_by(20) {
                for x in (-480..=480).step_by(20) {
                    match generator.biome_at(x, z) {
                        Biome::Riviere => {
                            rivers += 1;
                            assert!(
                                generator.water_top_at(x, z).is_some(),
                                "une rivière doit avoir un niveau d'eau"
                            );
                        }
                        Biome::Lac => {
                            lakes += 1;
                            assert!(
                                generator.water_top_at(x, z).is_some(),
                                "un lac doit avoir un niveau d'eau"
                            );
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(rivers > 0, "aucune rivière dans l'échantillon");
        assert!(lakes > 0, "aucun lac dans l'échantillon");
    }

    #[test]
    fn v2_water_respects_column_and_world_rules() {
        for seed in [2026u64, 1234, 42] {
            let generator = WorldGen::new(seed);
            let mut sample = Vec::new();
            'scan: for z in (-240..=240).step_by(9) {
                for x in (-240..=240).step_by(9) {
                    if generator.water_top_at(x, z).is_some() {
                        sample.push((x, z));
                        if sample.len() >= 80 {
                            break 'scan;
                        }
                    }
                }
            }
            assert!(!sample.is_empty(), "seed {seed} : aucune colonne d'eau");
            let mut water_blocks = 0usize;
            for (wx, wz) in sample {
                let height = generator.height_at(wx, wz);
                let top = generator.water_top_at(wx, wz).expect("colonne d'eau");
                assert!(
                    (4..=MAX_SURFACE_HEIGHT).contains(&height),
                    "lit hors bornes : {height}"
                );
                assert!(
                    top > height,
                    "water_top ({top}) doit dominer le lit ({height})"
                );
                assert!(top <= MAX_SURFACE_HEIGHT, "water_top hors bornes : {top}");
                let (low, local) = ChunkPos::from_world(wx, height + 1, wz);
                let (high, _) = ChunkPos::from_world(wx, top + 1, wz);
                let lx = local[0];
                let lz = local[2];
                // Génère les chunks verticaux de la colonne, du lit jusqu'à un bloc au-dessus
                // de la surface, et vérifie chaque altitude.
                for cy in low.y..=high.y {
                    let pos = ChunkPos::new(low.x, cy, low.z);
                    let chunk = generator.generate_chunk(pos);
                    let origin_y = pos.origin().y;
                    for ly in 0..CHUNK_SIZE_I as usize {
                        let wy = origin_y + ly as i32;
                        let id = chunk.get(lx, ly, lz);
                        if id == Block::Water.id() {
                            water_blocks += 1;
                            assert!(wy > height, "eau sous le sol en ({wx},{wy},{wz})");
                            assert!(wy <= top, "eau au-dessus de water_top en ({wx},{wy},{wz})");
                            assert!(wy >= 5, "eau trop proche de la roche-mère");
                        }
                        if wy > height && wy <= top {
                            assert_eq!(
                                id,
                                Block::Water.id(),
                                "colonne d'eau incomplète en ({wx},{wy},{wz})"
                            );
                        }
                    }
                }
            }
            assert!(water_blocks > 0, "seed {seed} : aucune eau générée");
        }
    }

    #[test]
    fn v2_sea_is_filled_to_sea_level_and_bedrock_is_intact() {
        let generator = WorldGen::new(2026);
        let mut checked_sea = 0usize;
        for z in (-200..=200).step_by(4) {
            for x in (-200..=200).step_by(4) {
                let height = generator.height_at(x, z);
                if height < SEA_LEVEL {
                    assert_eq!(generator.biome_at(x, z), Biome::Mer);
                    assert_eq!(generator.water_top_at(x, z), Some(SEA_LEVEL));
                    // La couche supérieure de la mer est bien de l'eau, le socle intact.
                    let (pos, local) = ChunkPos::from_world(x, SEA_LEVEL, z);
                    let chunk = generator.generate_chunk(pos);
                    assert_eq!(chunk.get(local[0], local[1], local[2]), Block::Water.id());
                    let (bottom_pos, local) = ChunkPos::from_world(x, 0, z);
                    let bottom = generator.generate_chunk(bottom_pos);
                    assert_eq!(
                        bottom.get(local[0], local[1], local[2]),
                        Block::Bedrock.id(),
                        "roche-mère modifiée en ({x},0,{z})"
                    );
                    checked_sea += 1;
                } else {
                    assert_ne!(generator.biome_at(x, z), Biome::Mer);
                }
            }
        }
        assert!(checked_sea > 0, "aucune colonne de mer dans l'échantillon");
    }

    #[test]
    fn v2_water_is_contiguous_and_absent_at_spawn() {
        for seed in 0..50u64 {
            let generator = WorldGen::new(seed);
            for dz in -3..=3 {
                for dx in -3..=3 {
                    let x = SPAWN_X + dx;
                    let z = SPAWN_Z + dz;
                    assert!(
                        generator.water_top_at(x, z).is_none(),
                        "seed {seed} : eau dans la clairière de spawn en ({x},{z})"
                    );
                    assert_ne!(generator.biome_at(x, z), Biome::Mer);
                    assert_ne!(generator.biome_at(x, z), Biome::Riviere);
                    assert_ne!(generator.biome_at(x, z), Biome::Lac);
                }
            }
        }
    }

    #[test]
    fn v2_biome_transitions_hold_across_multiple_seeds() {
        for seed in [1234u64, 42, 7] {
            let generator = WorldGen::new(seed);
            for line in [-240, 40, 280] {
                let mut previous_height = generator.height_at(-400, line);
                for x in -399..=400 {
                    let height = generator.height_at(x, line);
                    let near_spawn = (x - SPAWN_X).abs() <= 16 && (line - SPAWN_Z).abs() <= 16;
                    if !near_spawn {
                        assert!(
                            (height - previous_height).abs() <= 4,
                            "seed {seed}, ({x}, {line}) : {previous_height} -> {height}"
                        );
                    }
                    previous_height = height;
                }
            }
        }
    }

    #[test]
    fn v2_trees_are_stamped_across_chunk_borders() {
        let generator = WorldGen::new(2026);
        let mut checked = 0;
        'outer: for cz in -8..8 {
            for cx in -8..8 {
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
                                if left.non_air_count() > 0 && right.non_air_count() > 0 {
                                    checked += 1;
                                    if checked >= 1 {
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
