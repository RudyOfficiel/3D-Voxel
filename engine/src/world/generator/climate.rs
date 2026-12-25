//! Générateur v2 : climat (température, humidité), biomes, transitions douces, spawn protégé,
//! eau statique (mers, rivières et lacs), grottes et filons de minerais.
//!
//! Tous les calculs sont des fonctions pures de la graine et des coordonnées. Aucun état mutable
//! partagé : ce générateur est `Send + Sync`.

use std::collections::HashMap;
use std::sync::Mutex;

use noise::Perlin;

use crate::core::rng::{hash_unit, hash2};
use crate::voxel::block::Block;
use crate::voxel::chunk::{CHUNK_SIZE, CHUNK_SIZE_I, Chunk, ChunkPos};

use super::caves::{self, Caves};
use super::structures::{self, StructurePlan};
use super::{Biome, MAX_SURFACE_HEIGHT, SEA_LEVEL, SPAWN_X, SPAWN_Z, Tree, fbm2, stamp_tree};

/// Colonnes évaluées autour d'un chunk : 2 blocs de bordure pour les arbres et les côtes.
const EXT: usize = CHUNK_SIZE + 4;
/// Épaisseur du toit rocheux au-dessus des grottes (6 blocs, 10 près de l'eau).
const CAVE_ROOF: i32 = 6;
const CAVE_ROOF_COAST: i32 = 10;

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
/// Hauteur minimale du lit des rivières et des lacs (laisse la roche-mère intacte).
const MIN_WATER_BED: f32 = 4.0;

/// Description d'une colonne en version 2.
#[derive(Debug, Clone, Copy)]
pub(super) struct Column {
    pub(super) height: i32,
    pub(super) water_top: Option<i32>,
    pub(super) biome: Biome,
    forest_density: f32,
    pub(super) protected_spawn: bool,
    /// Bord sec d'un lac : la surface est sablonneuse.
    sandy_shore: bool,
}

const EMPTY_COLUMN: Column = Column {
    height: 0,
    water_top: None,
    biome: Biome::Clairiere,
    forest_density: 0.0,
    protected_spawn: false,
    sandy_shore: false,
};

#[derive(Debug)]
pub(super) struct ClimateGen {
    seed: u64,
    continent: Perlin,
    hills: Perlin,
    temperature: Perlin,
    humidity: Perlin,
    mountain: Perlin,
    river: Perlin,
    river_level: Perlin,
    lake: Perlin,
    lake_level: Perlin,
    caves: Caves,
    /// Cache par générateur des plans de structures (résultat pur, sans état global).
    structure_cache: Mutex<HashMap<(i32, i32), Option<StructurePlan>>>,
}

impl Clone for ClimateGen {
    fn clone(&self) -> Self {
        let cache = self
            .structure_cache
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        Self {
            seed: self.seed,
            continent: self.continent,
            hills: self.hills,
            temperature: self.temperature,
            humidity: self.humidity,
            mountain: self.mountain,
            river: self.river,
            river_level: self.river_level,
            lake: self.lake,
            lake_level: self.lake_level,
            caves: self.caves.clone(),
            structure_cache: Mutex::new(cache),
        }
    }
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
            river: Perlin::new(lo.rotate_left(5) ^ hi.wrapping_mul(0x9E37_79B9) ^ 0x7F4A_7C15),
            river_level: Perlin::new(
                lo.rotate_left(23) ^ hi.wrapping_mul(0x85EB_CA6B) ^ 0xD6E8_FEB8,
            ),
            lake: Perlin::new(hi.rotate_left(11) ^ lo.wrapping_mul(0xC2B2_AE3D) ^ 0x94D0_49BB),
            lake_level: Perlin::new(
                hi.rotate_left(17) ^ lo.wrapping_mul(0x27D4_EB2F) ^ 0x1656_67B1,
            ),
            caves: Caves::new(seed),
            structure_cache: Mutex::new(HashMap::new()),
        }
    }

    pub(super) fn seed(&self) -> u64 {
        self.seed
    }

    /// Plan de structure d'une région (validé et mis en cache pour ce générateur).
    pub(super) fn structure_in_region(&self, rx: i32, rz: i32) -> Option<StructurePlan> {
        let key = (rx, rz);
        if let Ok(cache) = self.structure_cache.lock()
            && let Some(plan) = cache.get(&key)
        {
            return *plan;
        }
        let plan = structures::compute_structure_plan(self, rx, rz);
        if let Ok(mut cache) = self.structure_cache.lock() {
            cache.insert(key, plan);
        }
        plan
    }

    /// Vrai si la colonne `(x, z)` est dans l'emprise (avec marge) d'une structure validée.
    /// Avec 20 blocs de marge dans la région, un point proche d'une emprise est forcément dans
    /// la même région que celle-ci.
    fn tree_blocked_by_structure(&self, x: i32, z: i32, margin: i32) -> bool {
        let rx = x.div_euclid(structures::REGION_SIZE);
        let rz = z.div_euclid(structures::REGION_SIZE);
        let Some(plan) = self.structure_in_region(rx, rz) else {
            return false;
        };
        (x - plan.origin[0]).abs() <= plan.radius + margin
            && (z - plan.origin[1]).abs() <= plan.radius + margin
    }

    /// Altitude de la première case d'air (ou d'eau) au-dessus du sol solide.
    pub(super) fn height_at(&self, x: i32, z: i32) -> i32 {
        self.evaluate_column(x, z).height
    }

    /// Niveau supérieur de l'eau dans la colonne, s'il y en a.
    pub(super) fn water_top_at(&self, x: i32, z: i32) -> Option<i32> {
        self.evaluate_column(x, z).water_top
    }

    /// Biome dominant de la colonne.
    pub(super) fn biome_at(&self, x: i32, z: i32) -> Biome {
        self.evaluate_column(x, z).biome
    }

    /// Densité de forêt dans `[0, 1]` (humidité lissée).
    pub(super) fn forest_density(&self, x: i32, z: i32) -> f32 {
        self.evaluate_column(x, z).forest_density
    }

    /// Épaisseur du toit rocheux des grottes dans une colonne : 10 blocs sous l'eau et près
    /// des côtes, 6 blocs ailleurs.
    fn cave_roof_at(&self, x: i32, z: i32, column: &Column) -> i32 {
        let mut near_coast = column.water_top.is_some() || column.biome == Biome::Plage;
        if !near_coast {
            'scan: for dz in -2..=2 {
                for dx in -2..=2 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    if self.evaluate_column(x + dx, z + dz).water_top.is_some() {
                        near_coast = true;
                        break 'scan;
                    }
                }
            }
        }
        if near_coast {
            CAVE_ROOF_COAST
        } else {
            CAVE_ROOF
        }
    }

    /// Minerai effectivement généré en `(x, y, z)` (mêmes règles que `generate_chunk`).
    pub(super) fn ore_at(&self, x: i32, y: i32, z: i32) -> Option<Block> {
        let cell_size = caves::ORE_CELL_SIZE;
        let cell_x = x.div_euclid(cell_size);
        let cell_y = y.div_euclid(cell_size);
        let cell_z = z.div_euclid(cell_size);
        let vein = caves::vein_in_cell(self.seed, cell_x, cell_y, cell_z)?;
        let local = [
            x.rem_euclid(cell_size) as u8,
            y.rem_euclid(cell_size) as u8,
            z.rem_euclid(cell_size) as u8,
        ];
        if !vein.offsets().contains(&local) {
            return None;
        }
        let base_x = cell_x * cell_size;
        let base_y = cell_y * cell_size;
        let base_z = cell_z * cell_size;
        for offset in vein.offsets() {
            let wx = base_x + offset[0] as i32;
            let wy = base_y + offset[1] as i32;
            let wz = base_z + offset[2] as i32;
            let column = self.evaluate_column(wx, wz);
            if column.protected_spawn {
                return None;
            }
            if wy < 2
                || wy > column.height
                || surface_block(column.biome, column.height, wy, column.sandy_shore)
                    != Block::Stone.id()
            {
                return None;
            }
            let roof = self.cave_roof_at(wx, wz, &column);
            if wy <= column.height - roof && self.caves.is_cave(wx, wy, wz) {
                return None;
            }
        }
        Some(vein.ore)
    }

    /// Arbre éventuel dont le tronc occupe `(x, z)`.
    pub(super) fn tree_at(&self, x: i32, z: i32) -> Option<Tree> {
        let column = self.evaluate_column(x, z);
        self.tree_at_with_column(x, z, column)
    }

    fn tree_at_with_column(&self, x: i32, z: i32, column: Column) -> Option<Tree> {
        if column.protected_spawn || column.water_top.is_some() {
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
        // Les arbres évitent l'emprise des structures validées (marge de 2 blocs).
        if self.tree_blocked_by_structure(x, z, 2) {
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

    /// Évalue une colonne : climat, relief, biomes pondérés, spawn protégé, rivières et lacs.
    pub(super) fn evaluate_column(&self, x: i32, z: i32) -> Column {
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
        let mut height_f = raw_height + (target - raw_height) * influence;
        // Aucune rivière ni lac dans la clairière protégée ni dans sa zone de lissage.
        let spawn_safe = smoothstep(SPAWN_RADIUS, SPAWN_BLEND_RADIUS, distance);

        let mut water_top: Option<i32> = None;
        let mut water_biome: Option<Biome> = None;
        let mut lake_shore_info: Option<(i32, f32)> = None;

        // --- Rivières : rubans sinueux autour des lignes de niveau du bruit ridgé. ---
        let river_noise = normalized_fbm(&self.river, fx, fz, 2, 0.0060);
        let river_mask = 1.0 - smoothstep(0.0, 0.12, river_noise.abs());
        if river_mask > 0.0 && spawn_safe > 0.0 {
            let level_noise = normalized_fbm(&self.river_level, fx, fz, 2, 0.0035);
            let river_level = ((SEA_LEVEL as f32 + 1.0) + level_noise * 3.0)
                .round()
                .clamp(SEA_LEVEL as f32, (SEA_LEVEL + 6) as f32)
                as i32;
            // Pas de rivière qui s'accroche aux sommets : le lit suit les zones basses et
            // s'efface progressivement quand le terrain monte au-dessus du niveau d'eau.
            let lowland =
                1.0 - smoothstep((river_level + 3) as f32, (river_level + 7) as f32, height_f);
            let river_strength = river_mask * spawn_safe * lowland;
            if river_strength > 0.0 {
                let depth = 3.0
                    + if hash_unit(hash2(x, z, self.seed ^ 0x5249_5644)) < 0.5 {
                        0.0
                    } else {
                        1.0
                    };
                let bed = (river_level as f32 - depth).max(MIN_WATER_BED);
                let carved = height_f + (bed - height_f) * river_strength;
                if carved < river_level as f32 {
                    height_f = carved;
                    water_top = Some(river_level);
                    water_biome = Some(Biome::Riviere);
                } else if carved < height_f {
                    // Berge adoucie, encore au-dessus du niveau de l'eau.
                    height_f = carved;
                }
            }
        }

        // --- Lacs : bassins dans les zones basses et peu pentues. ---
        let lake_noise = normalized_fbm(&self.lake, fx, fz, 2, 0.0060);
        // Bande de transition large pour des berges douces.
        let lake_mask = smoothstep(0.28, 0.78, lake_noise);
        if lake_mask > 0.0 && spawn_safe > 0.0 {
            let slope_ok = 1.0 - smoothstep(0.15, 0.38, hill.abs() * hill_w + mountain_w * 0.9);
            let level_noise = normalized_fbm(&self.lake_level, fx, fz, 2, 0.0040);
            let lake_level = ((SEA_LEVEL as f32 + 5.0) + level_noise * 4.0)
                .round()
                .clamp((SEA_LEVEL + 2) as f32, (SEA_LEVEL + 12) as f32)
                as i32;
            // Le bassin ne se creuse que dans un terrain proche du niveau du lac : au-delà,
            // le facteur s'éteint pour éviter une falaise sur les flancs escarpés.
            let near_level =
                1.0 - smoothstep((lake_level + 1) as f32, (lake_level + 4) as f32, height_f);
            // Facteurs continus : pas de bascule brutale aux limites du bassin.
            let above_floor =
                smoothstep(lake_level as f32 - 3.0, lake_level as f32 + 0.5, height_f);
            // Lacs dans les zones basses uniquement : le facteur s'éteint avant les collines
            // escarpées et les montagnes.
            let altitude_ok = smoothstep((SEA_LEVEL + 1) as f32, (SEA_LEVEL + 3) as f32, height_f)
                * (1.0 - smoothstep((SEA_LEVEL + 9) as f32, (SEA_LEVEL + 13) as f32, height_f));
            let mountain_ok = 1.0 - smoothstep(0.35, 0.50, mountain_w);
            let strength = lake_mask
                * spawn_safe
                * slope_ok
                * near_level
                * above_floor
                * altitude_ok
                * mountain_ok;
            if strength > 0.0 {
                let core = smoothstep(0.55, 0.90, lake_noise);
                let depth = 2.0 + 2.0 * core;
                let bed = (lake_level as f32 - depth).max(MIN_WATER_BED);
                let carved = height_f + (bed - height_f) * strength;
                if carved < lake_level as f32 {
                    height_f = carved;
                    water_top = Some(lake_level);
                    water_biome = Some(Biome::Lac);
                } else if carved < height_f {
                    height_f = carved;
                }
                if strength > 0.2 {
                    lake_shore_info = Some((lake_level, strength));
                }
            }
        }

        let height = height_f.round().clamp(4.0, MAX_SURFACE_HEIGHT as f32) as i32;

        // Un niveau d'eau sous le sol (ou égal) n'a pas de sens : la colonne reste sèche.
        water_top = water_top.filter(|&level| level > height);
        if water_top.is_none() {
            water_biome = None;
        }
        let mut sandy_shore = false;
        if protected_spawn {
            water_top = None;
            water_biome = None;
        } else if height < SEA_LEVEL {
            // Mer et plages : toute colonne sous le niveau de la mer est remplie jusqu'à lui.
            water_top = Some(SEA_LEVEL);
            water_biome = Some(Biome::Mer);
        } else if let Some((lake_level, _)) = lake_shore_info
            && water_top.is_none()
            && height <= lake_level + 1
        {
            sandy_shore = true;
        }

        let biome = if protected_spawn {
            Biome::Clairiere
        } else if let Some(water_biome) = water_biome {
            water_biome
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
            water_top,
            biome,
            forest_density,
            protected_spawn,
            sandy_shore,
        }
    }

    pub(super) fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = Chunk::new();
        let origin = pos.origin();

        // Colonnes du chunk et de sa bordure de 2 blocs (houppiers, côtes), évaluées une seule fois.
        let mut columns = [[EMPTY_COLUMN; EXT]; EXT];
        for (iz, row) in columns.iter_mut().enumerate() {
            for (ix, cell) in row.iter_mut().enumerate() {
                *cell = self.evaluate_column(origin.x - 2 + ix as i32, origin.z - 2 + iz as i32);
            }
        }

        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let column = columns[lz + 2][lx + 2];
                let cave_roof = cave_roof_in_grid(column, &columns, lx + 2, lz + 2);
                let cave_top = column.height - cave_roof;
                let wx = origin.x + lx as i32;
                let wz = origin.z + lz as i32;
                for ly in 0..CHUNK_SIZE {
                    let wy = origin.y + ly as i32;
                    let mut id = if column
                        .water_top
                        .is_some_and(|top| wy > column.height && wy <= top)
                    {
                        Block::Water.id()
                    } else {
                        surface_block(column.biome, column.height, wy, column.sandy_shore)
                    };
                    // Grottes : uniquement dans la pierre, sous le toit rocheux, hors spawn.
                    if id == Block::Stone.id()
                        && !column.protected_spawn
                        && wy >= 2
                        && wy <= cave_top
                        && self.caves.is_cave(wx, wy, wz)
                    {
                        id = Block::Air.id();
                    }
                    if id != Block::Air.id() {
                        chunk.set(lx, ly, lz, id);
                    }
                }
            }
        }

        // Minerais : filons déterministes de 3 à 8 blocs, uniquement dans la pierre restante
        // et jamais dans la zone de spawn protégée. Un filon touché par une grotte est ignoré
        // en entier pour ne pas couper les parois.
        let cells = CHUNK_SIZE_I / caves::ORE_CELL_SIZE;
        let cell_x0 = origin.x.div_euclid(caves::ORE_CELL_SIZE);
        let cell_y0 = origin.y.div_euclid(caves::ORE_CELL_SIZE);
        let cell_z0 = origin.z.div_euclid(caves::ORE_CELL_SIZE);
        for cly in 0..cells {
            for clz in 0..cells {
                for clx in 0..cells {
                    let Some(vein) =
                        caves::vein_in_cell(self.seed, cell_x0 + clx, cell_y0 + cly, cell_z0 + clz)
                    else {
                        continue;
                    };
                    let base_lx = clx * caves::ORE_CELL_SIZE;
                    let base_ly = cly * caves::ORE_CELL_SIZE;
                    let base_lz = clz * caves::ORE_CELL_SIZE;
                    let mut intact = true;
                    for offset in vein.offsets() {
                        let lx = (base_lx + offset[0] as i32) as usize;
                        let ly = (base_ly + offset[1] as i32) as usize;
                        let lz = (base_lz + offset[2] as i32) as usize;
                        if columns[lz + 2][lx + 2].protected_spawn
                            || chunk.get(lx, ly, lz) != Block::Stone.id()
                        {
                            intact = false;
                            break;
                        }
                    }
                    if !intact {
                        continue;
                    }
                    for offset in vein.offsets() {
                        let lx = (base_lx + offset[0] as i32) as usize;
                        let ly = (base_ly + offset[1] as i32) as usize;
                        let lz = (base_lz + offset[2] as i32) as usize;
                        chunk.set(lx, ly, lz, vein.ore.id());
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

        // Structures : régions dont la boîte englobante (rayon maximal 24 blocs) recoupe
        // le chunk. Elles sont estampillées après les arbres et écrasent ce qui dépasse.
        let min_rx =
            (origin.x - structures::MAX_STRUCTURE_RADIUS).div_euclid(structures::REGION_SIZE);
        let max_rx = (origin.x + CHUNK_SIZE_I - 1 + structures::MAX_STRUCTURE_RADIUS)
            .div_euclid(structures::REGION_SIZE);
        let min_rz =
            (origin.z - structures::MAX_STRUCTURE_RADIUS).div_euclid(structures::REGION_SIZE);
        let max_rz = (origin.z + CHUNK_SIZE_I - 1 + structures::MAX_STRUCTURE_RADIUS)
            .div_euclid(structures::REGION_SIZE);
        for rz in min_rz..=max_rz {
            for rx in min_rx..=max_rx {
                let Some(plan) = self.structure_in_region(rx, rz) else {
                    continue;
                };
                if plan.max_x() < origin.x
                    || plan.min_x() >= origin.x + CHUNK_SIZE_I
                    || plan.max_z() < origin.z
                    || plan.min_z() >= origin.z + CHUNK_SIZE_I
                {
                    continue;
                }
                structures::stamp_structure(&plan, &mut chunk, origin, |wx, wz| {
                    let ix = (wx - origin.x + 2) as usize;
                    let iz = (wz - origin.z + 2) as usize;
                    columns[iz][ix].height
                });
            }
        }

        chunk.mesh_dirty = true;
        chunk
    }
}

/// Épaisseur du toit rocheux des grottes pour une colonne du chunk (côtes dans un rayon de 2).
fn cave_roof_in_grid(column: Column, columns: &[[Column; EXT]; EXT], ix: usize, iz: usize) -> i32 {
    let mut near_coast = column.water_top.is_some() || column.biome == Biome::Plage;
    if !near_coast {
        'scan: for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                let gx = (ix as i32 + dx) as usize;
                let gz = (iz as i32 + dz) as usize;
                if columns[gz][gx].water_top.is_some() {
                    near_coast = true;
                    break 'scan;
                }
            }
        }
    }
    if near_coast {
        CAVE_ROOF_COAST
    } else {
        CAVE_ROOF
    }
}

/// Bloc de terrain à une altitude donnée pour une colonne connue.
///
/// `sandy_shore` force un dessus sableux sur les bords secs des lacs.
fn surface_block(biome: Biome, height: i32, y: i32, sandy_shore: bool) -> u16 {
    if y == 0 {
        return Block::Bedrock.id();
    }
    if y > height {
        return Block::Air.id();
    }
    let depth = height - y;
    if sandy_shore && depth <= 1 {
        return Block::Sand.id();
    }
    let block = match biome {
        Biome::Mer | Biome::Plage | Biome::Riviere | Biome::Lac => {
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
        let block =
            |biome, height, y| Block::from_id(surface_block(biome, height, y, false)).unwrap();
        assert_eq!(block(Biome::Foret, 30, 30), Block::Grass);
        assert_eq!(block(Biome::Foret, 30, 29), Block::Dirt);
        assert_eq!(block(Biome::Foret, 30, 26), Block::Stone);
        assert_eq!(block(Biome::Desert, 30, 30), Block::Sand);
        assert_eq!(block(Biome::Desert, 30, 25), Block::Sandstone);
        assert_eq!(block(Biome::Desert, 30, 21), Block::Stone);
        assert_eq!(block(Biome::Mer, 15, 15), Block::Sand);
        assert_eq!(block(Biome::Plage, 21, 21), Block::Sand);
        assert_eq!(block(Biome::Riviere, 16, 16), Block::Sand);
        assert_eq!(block(Biome::Lac, 22, 22), Block::Sand);
        assert_eq!(block(Biome::Lac, 22, 17), Block::Stone);
        assert_eq!(block(Biome::Montagnes, 45, 45), Block::Stone);
        assert_eq!(block(Biome::Montagnes, 35, 35), Block::Grass);
        assert_eq!(block(Biome::Foret, 30, 0), Block::Bedrock);
        assert_eq!(block(Biome::Foret, 30, 31), Block::Air);
        // Bord sec d'un lac : sable sur les deux premiers blocs, puis matériau normal.
        assert_eq!(
            Block::from_id(surface_block(Biome::Foret, 30, 30, true)).unwrap(),
            Block::Sand
        );
        assert_eq!(
            Block::from_id(surface_block(Biome::Foret, 30, 29, true)).unwrap(),
            Block::Sand
        );
        assert_eq!(
            Block::from_id(surface_block(Biome::Foret, 30, 28, true)).unwrap(),
            Block::Dirt
        );
    }

    #[test]
    fn caves_and_ores_only_change_stone_and_follow_the_rules() {
        let generator = ClimateGen::new(2026);
        let sample = [
            (0, 0, 0),
            (0, 1, 0),
            (0, 2, 0),
            (1, 0, 0),
            (-1, 1, 1),
            (2, 2, 0),
        ];
        let mut cave_blocks = 0usize;
        let mut ore_counts = [0usize; 4];
        for (cx, cy, cz) in sample {
            let pos = ChunkPos::new(cx, cy, cz);
            let chunk = generator.generate_chunk(pos);
            let origin = pos.origin();
            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    let wx = origin.x + lx as i32;
                    let wz = origin.z + lz as i32;
                    let column = generator.evaluate_column(wx, wz);
                    let roof = generator.cave_roof_at(wx, wz, &column);
                    for ly in 0..CHUNK_SIZE {
                        let wy = origin.y + ly as i32;
                        let actual = chunk.get(lx, ly, lz);
                        let expected = if column
                            .water_top
                            .is_some_and(|top| wy > column.height && wy <= top)
                        {
                            Block::Water.id()
                        } else {
                            surface_block(column.biome, column.height, wy, column.sandy_shore)
                        };
                        if actual == expected {
                            continue;
                        }
                        // Les arbres (feuilles et troncs) sont ajoutés après les minerais.
                        if expected == Block::Air.id()
                            && (actual == Block::Leaves.id() || actual == Block::Log.id())
                        {
                            continue;
                        }
                        assert_eq!(
                            expected,
                            Block::Stone.id(),
                            "seule la pierre peut changer en ({wx},{wy},{wz}) : {expected:?} -> {actual:?}"
                        );
                        assert!(
                            !column.protected_spawn,
                            "spawn protégé modifié en ({wx},{wy},{wz})"
                        );
                        if actual == Block::Air.id() {
                            assert!(
                                wy >= 2 && wy <= column.height - roof,
                                "grotte hors des bornes en ({wx},{wy},{wz}) : surface {}, toit {roof}",
                                column.height
                            );
                            assert!(generator.caves.is_cave(wx, wy, wz));
                            cave_blocks += 1;
                        } else {
                            let ore = Block::from_id(actual).expect("bloc connu");
                            let (min_y, max_y) = caves::ore_depth_range(ore).expect("minerai");
                            assert!((min_y..=max_y).contains(&wy));
                            let carved = wy >= 2
                                && wy <= column.height - roof
                                && generator.caves.is_cave(wx, wy, wz);
                            assert!(!carved, "minerai dans une grotte en ({wx},{wy},{wz})");
                            assert_eq!(generator.ore_at(wx, wy, wz), Some(ore));
                            let index = match ore {
                                Block::CoalOre => 0,
                                Block::IronOre => 1,
                                Block::CopperOre => 2,
                                Block::GoldOre => 3,
                                _ => unreachable!(),
                            };
                            ore_counts[index] += 1;
                        }
                    }
                }
            }
        }
        assert!(cave_blocks > 0, "aucune grotte dans l'échantillon");
        for (index, &count) in ore_counts.iter().enumerate() {
            assert!(
                count > 0,
                "minerai {index} absent de l'échantillon : {ore_counts:?}"
            );
        }
    }
}
