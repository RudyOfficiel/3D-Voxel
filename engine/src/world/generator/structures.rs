//! Structures déterministes de la v0.3.0 : ruines, camps et villages.
//!
//! Le monde est découpé en régions de 8×8 chunks (128×128 blocs). Chaque région possède au
//! plus une structure, toujours placée à 20 blocs au moins de ses bords (emprise comprise) et
//! à 24 blocs au moins du spawn. Aucun état global n'est nécessaire : un plan est une
//! fonction pure de la graine et des coordonnées de la région.

use std::collections::BTreeMap;

use glam::IVec3;

use crate::core::rng::{Rng, hash_unit, hash2, hash3};
use crate::voxel::block::{Block, BlockId};
use crate::voxel::chunk::{CHUNK_SIZE_I, Chunk};

use super::climate::{ClimateGen, Column};
use super::{Biome, SPAWN_X, SPAWN_Z};

/// Nombre de chunks par côté d'une région de structures.
pub const REGION_CHUNKS: i32 = 8;
/// Taille d'une région en blocs.
pub const REGION_SIZE: i32 = REGION_CHUNKS * CHUNK_SIZE_I;
/// Marge minimale entre l'emprise d'une structure et les bords de sa région.
pub const REGION_MARGIN: i32 = 20;
/// Rayon maximal utilisé pour chercher les régions qui recoupent un chunk.
pub const MAX_STRUCTURE_RADIUS: i32 = 24;
/// Distance minimale entre le spawn et l'emprise d'une structure.
pub const SPAWN_CLEARANCE: i32 = 24;
/// Pente maximale (dénivelé) tolérée sur le site d'une structure.
pub const MAX_SITE_SLOPE: i32 = 12;

const RUIN_RADIUS: i32 = 4;
const CAMP_RADIUS: i32 = 8;
const VILLAGE_RADIUS: i32 = 14;
/// Probabilité qu'une région contienne un plan brut (avant validation du site).
const REGION_STRUCTURE_CHANCE: f32 = 0.70;

/// Type de structure générée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StructureKind {
    Ruine,
    Camp,
    Village,
}

impl StructureKind {
    pub const fn display_name(self) -> &'static str {
        match self {
            StructureKind::Ruine => "Ruine",
            StructureKind::Camp => "Camp",
            StructureKind::Village => "Village",
        }
    }

    /// Biomes autorisés pour le centre de la structure.
    pub const fn allowed_in(self, biome: Biome) -> bool {
        match self {
            StructureKind::Ruine => matches!(
                biome,
                Biome::Clairiere | Biome::Foret | Biome::Collines | Biome::Desert
            ),
            StructureKind::Camp => matches!(biome, Biome::Foret | Biome::Clairiere),
            StructureKind::Village => {
                matches!(biome, Biome::Clairiere | Biome::Collines | Biome::Foret)
            }
        }
    }
}

/// Plan déterministe d'une structure dans une région.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StructurePlan {
    pub kind: StructureKind,
    /// Coordonnées X et Z du centre de la structure.
    pub origin: [i32; 2],
    /// Altitude de la surface solide de référence (dessus du sol au centre).
    pub ground_y: i32,
    /// Demi-emprise maximale du site en blocs.
    pub radius: i32,
    pub seed: u64,
}

impl StructurePlan {
    pub const fn min_x(&self) -> i32 {
        self.origin[0] - self.radius
    }

    pub const fn max_x(&self) -> i32 {
        self.origin[0] + self.radius
    }

    pub const fn min_z(&self) -> i32 {
        self.origin[1] - self.radius
    }

    pub const fn max_z(&self) -> i32 {
        self.origin[1] + self.radius
    }
}

/// Nombre de positions candidates essayées dans une région avant d'abandonner.
const MAX_SITE_ATTEMPTS: u64 = 5;

/// Plan candidat d'une région pour un essai donné, déterminé uniquement par le hachage.
///
/// `ground_y` vaut 0 dans un plan candidat (avant validation du terrain).
fn candidate_plan(seed: u64, rx: i32, rz: i32, attempt: u64) -> Option<StructurePlan> {
    let selector = hash_unit(hash2(rx, rz, seed ^ 0x5354_5255_4354));
    if selector >= REGION_STRUCTURE_CHANCE {
        return None;
    }
    let kind_roll = (hash2(rx, rz, seed ^ 0x4B49_4E44) % 100) as u32;
    let (kind, radius) = if kind_roll < 38 {
        (StructureKind::Ruine, RUIN_RADIUS)
    } else if kind_roll < 68 {
        (StructureKind::Camp, CAMP_RADIUS)
    } else {
        (StructureKind::Village, VILLAGE_RADIUS)
    };

    let region_x = rx * REGION_SIZE;
    let region_z = rz * REGION_SIZE;
    let min_x = region_x + REGION_MARGIN + radius;
    let max_x = region_x + REGION_SIZE - 1 - REGION_MARGIN - radius;
    let min_z = region_z + REGION_MARGIN + radius;
    let max_z = region_z + REGION_SIZE - 1 - REGION_MARGIN - radius;
    if max_x < min_x || max_z < min_z {
        return None;
    }
    let span_x = (max_x - min_x + 1) as u64;
    let span_z = (max_z - min_z + 1) as u64;
    let step = attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let ox = min_x + (hash2(rx, rz, seed ^ 0x4F52_4758 ^ step) % span_x) as i32;
    let oz = min_z + (hash2(rx, rz, seed ^ 0x4F52_475A ^ step.rotate_left(17)) % span_z) as i32;

    if box_distance_sq(ox - radius, ox + radius, oz - radius, oz + radius)
        < SPAWN_CLEARANCE * SPAWN_CLEARANCE
    {
        return None;
    }

    Some(StructurePlan {
        kind,
        origin: [ox, oz],
        ground_y: 0,
        radius,
        seed: hash2(rx, rz, seed ^ 0x5354_5253 ^ step),
    })
}

/// Premier plan candidat (essai 0), sans validation du terrain.
#[cfg(test)]
fn raw_plan(seed: u64, rx: i32, rz: i32) -> Option<StructurePlan> {
    candidate_plan(seed, rx, rz, 0)
}

/// Carré de la distance entre le spawn et l'emprise [min_x..=max_x] × [min_z..=max_z].
fn box_distance_sq(min_x: i32, max_x: i32, min_z: i32, max_z: i32) -> i32 {
    let dx = if SPAWN_X < min_x {
        min_x - SPAWN_X
    } else if SPAWN_X > max_x {
        SPAWN_X - max_x
    } else {
        0
    };
    let dz = if SPAWN_Z < min_z {
        min_z - SPAWN_Z
    } else if SPAWN_Z > max_z {
        SPAWN_Z - max_z
    } else {
        0
    };
    dx * dx + dz * dz
}

/// Plan de structure d'une région, site validé (même résultat que
/// [`super::WorldGen::structure_in_region`]). Renvoie `None` pour le générateur v1.
pub fn structure_in_region(generator: &super::WorldGen, rx: i32, rz: i32) -> Option<StructurePlan> {
    generator.structure_in_region(rx, rz)
}

/// Calcule le plan complet d'une région, site validé sur toutes les colonnes de l'emprise.
pub(super) fn compute_structure_plan(
    generator: &ClimateGen,
    rx: i32,
    rz: i32,
) -> Option<StructurePlan> {
    for attempt in 0..MAX_SITE_ATTEMPTS {
        let Some(mut plan) = candidate_plan(generator.seed(), rx, rz, attempt) else {
            continue;
        };
        let [ox, oz] = plan.origin;
        let center = generator.evaluate_column(ox, oz);
        if !plan.kind.allowed_in(center.biome)
            || center.water_top.is_some()
            || center.protected_spawn
        {
            continue;
        }
        // Aucune colonne de l'emprise (carré du rayon) ne doit être sous l'eau.
        let r = plan.radius;
        let mut dry = true;
        for dz in -r..=r {
            for dx in -r..=r {
                let column: Column = generator.evaluate_column(ox + dx, oz + dz);
                if column.water_top.is_some()
                    || column.protected_spawn
                    || matches!(column.biome, Biome::Mer | Biome::Riviere | Biome::Lac)
                {
                    dry = false;
                    break;
                }
            }
            if !dry {
                break;
            }
        }
        if !dry {
            continue;
        }
        // La pente est mesurée sur les colonnes réellement occupées par la structure.
        let mut min_h = i32::MAX;
        let mut max_h = i32::MIN;
        let mut gentle = true;
        for &(dx, dz) in layout_for(&plan).keys() {
            let column: Column = generator.evaluate_column(ox + dx, oz + dz);
            min_h = min_h.min(column.height);
            max_h = max_h.max(column.height);
            if max_h - min_h > MAX_SITE_SLOPE {
                gentle = false;
                break;
            }
        }
        if !gentle {
            continue;
        }
        plan.ground_y = center.height;
        return Some(plan);
    }
    None
}

/// Une colonne du plan : altitude relative à `ground_y` → bloc.
type Layout = BTreeMap<(i32, i32), BTreeMap<i32, BlockId>>;

fn put(layout: &mut Layout, x: i32, z: i32, dy: i32, block: Block) {
    layout.entry((x, z)).or_default().insert(dy, block.id());
}

fn remove(layout: &mut Layout, x: i32, z: i32, dy: i32) {
    if let Some(column) = layout.get_mut(&(x, z)) {
        column.remove(&dy);
    }
}

fn floor_rect(layout: &mut Layout, x0: i32, x1: i32, z0: i32, z1: i32, dy: i32, block: Block) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            put(layout, x, z, dy, block);
        }
    }
}

/// Construit le plan de blocs d'une structure (coordonnées locales au centre).
pub(super) fn layout_for(plan: &StructurePlan) -> Layout {
    let mut layout = Layout::new();
    match plan.kind {
        StructureKind::Ruine => ruin_layout(&mut layout, plan),
        StructureKind::Camp => camp_layout(&mut layout, plan),
        StructureKind::Village => village_layout(&mut layout, plan),
    }
    layout
}

fn ruin_layout(layout: &mut Layout, plan: &StructurePlan) {
    // 7×7 ou 9×9 selon la graine, dans l'emprise de rayon 4.
    let half = if plan.seed & 1 == 0 { 3 } else { 4 };
    floor_rect(layout, -half, half, -half, half, 0, Block::Stone);
    for x in -half..=half {
        for z in -half..=half {
            if x.abs() != half && z.abs() != half {
                continue;
            }
            let pillar = x.abs() == half && z.abs() == half;
            let height = if pillar {
                4
            } else {
                2 + (hash_unit(hash3(x, z, 1, plan.seed ^ 0x5255_494E)) * 3.0) as i32
            };
            for dy in 1..=height {
                let broken =
                    !pillar && dy > 1 && hash_unit(hash3(x, z, dy, plan.seed ^ 0x4252_4F4B)) < 0.22;
                if !broken {
                    put(layout, x, z, dy, Block::Stone);
                }
            }
        }
    }
    // Une ouverture d'un bloc de large sur deux de haut sert d'entrée.
    let (door_x, door_z) = match plan.seed % 4 {
        0 => (0, half),
        1 => (half, 0),
        2 => (0, -half),
        _ => (-half, 0),
    };
    for dy in 1..=2 {
        remove(layout, door_x, door_z, dy);
    }
    put(layout, 0, 0, 1, Block::Chest);
}

fn tent_layout(layout: &mut Layout, cx: i32, cz: i32) {
    // Sol en planches 5×5.
    floor_rect(layout, cx - 2, cx + 2, cz - 2, cz + 2, 0, Block::Planks);
    // Murs de planches avec poteaux en bois ; ouverture au centre de la face +Z.
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if dx.abs() != 2 && dz.abs() != 2 {
                continue;
            }
            if dz == 2 && dx == 0 {
                continue;
            }
            let pillar = dx.abs() == 2 && dz.abs() == 2;
            for dy in 1..=2 {
                put(
                    layout,
                    cx + dx,
                    cz + dz,
                    dy,
                    if pillar { Block::Log } else { Block::Planks },
                );
            }
        }
    }
    // Toit en feuilles et planches, faîtage en bois.
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            let edge = dx.abs() == 2 || dz.abs() == 2;
            let material = if edge || (dx + dz).rem_euclid(2) == 0 {
                Block::Planks
            } else {
                Block::Leaves
            };
            put(layout, cx + dx, cz + dz, 3, material);
        }
    }
    for dx in -1i32..=1 {
        for dz in -2i32..=2 {
            let material = if dx == 0 { Block::Log } else { Block::Leaves };
            put(layout, cx + dx, cz + dz, 4, material);
        }
    }
}

fn camp_layout(layout: &mut Layout, _plan: &StructurePlan) {
    let tents = [(-4, -3), (4, 3)];
    for (cx, cz) in tents {
        tent_layout(layout, cx, cz);
    }
    // Rond de bois central : 8 bûches autour d'un socle de pierre.
    for dx in -1i32..=1 {
        for dz in -1i32..=1 {
            if dx == 0 && dz == 0 {
                put(layout, 0, 0, 0, Block::Stone);
            } else {
                put(layout, dx, dz, 0, Block::Log);
            }
        }
    }
    // Un coffre dans la première tente, contre le fond.
    put(layout, -4, -4, 1, Block::Chest);
}

fn house_layout(layout: &mut Layout, cx: i32, cz: i32, facing: i32) {
    // Sol et murs en planches, poteaux d'angle en bois.
    floor_rect(layout, cx - 3, cx + 3, cz - 3, cz + 3, 0, Block::Planks);
    for dx in -3i32..=3 {
        for dz in -3i32..=3 {
            if dx.abs() != 3 && dz.abs() != 3 {
                continue;
            }
            let corner = dx.abs() == 3 && dz.abs() == 3;
            for dy in 1..=3 {
                put(
                    layout,
                    cx + dx,
                    cz + dz,
                    dy,
                    if corner { Block::Log } else { Block::Planks },
                );
            }
        }
    }
    // Ouverture d'un bloc sur deux de haut côté chemin.
    let door_z = cz + facing * 3;
    for dy in 1..=2 {
        remove(layout, cx, door_z, dy);
    }
    // Toit en gradins : planches/bois, de 7×7 à 3×3.
    for dx in -3i32..=3 {
        for dz in -3i32..=3 {
            let border = dx.abs() == 3 || dz.abs() == 3;
            put(
                layout,
                cx + dx,
                cz + dz,
                4,
                if border { Block::Log } else { Block::Planks },
            );
        }
    }
    floor_rect(layout, cx - 2, cx + 2, cz - 2, cz + 2, 5, Block::Planks);
    floor_rect(layout, cx - 1, cx + 1, cz - 1, cz + 1, 6, Block::Log);
}

fn village_layout(layout: &mut Layout, plan: &StructurePlan) {
    // Chemin principal de pierre, 3 blocs de large.
    floor_rect(layout, -14, 14, -1, 1, 0, Block::Stone);

    // 3 à 5 maisons choisies parmi six emplacements, de part et d'autre du chemin.
    let all_slots = [
        (-10, -8, 1),
        (0, -8, 1),
        (10, -8, 1),
        (-10, 8, -1),
        (0, 8, -1),
        (10, 8, -1),
    ];
    let mut slots = all_slots;
    let mut rng = Rng::new(plan.seed ^ 0x5348_5546);
    for i in (1..slots.len()).rev() {
        let j = rng.next_u32() as usize % (i + 1);
        slots.swap(i, j);
    }
    let count = 3 + (plan.seed % 3) as usize;
    let chest_total = if plan.seed % 3 == 0 { 2 } else { 1 };
    for (index, &(cx, cz, facing)) in slots.iter().take(count).enumerate() {
        // Petit chemin reliant la porte de la maison au chemin principal.
        let front_z = cz + facing * 3;
        for step in 1..=3 {
            put(layout, cx, front_z + facing * step, 0, Block::Stone);
        }
        house_layout(layout, cx, cz, facing);
        if index < chest_total {
            put(layout, cx - 2, cz - 2, 1, Block::Chest);
        }
    }
}

/// Estampille dans `chunk` les blocs du plan qui tombent dans ses limites.
///
/// `terrain_height(wx, wz)` donne l'altitude du dessus du sol pour une colonne du chunk.
/// Chaque colonne touchée est aplanie à `ground_y`, les fondations descendent jusqu'au sol
/// solide, et tout ce qui dépasse au-dessus est effacé avant la pose des blocs du plan.
pub(super) fn stamp_structure(
    plan: &StructurePlan,
    chunk: &mut Chunk,
    origin: IVec3,
    terrain_height: impl Fn(i32, i32) -> i32,
) {
    let layout = layout_for(plan);
    let base_y = plan.ground_y;
    let chunk_max_y = origin.y + CHUNK_SIZE_I - 1;
    for (&(dx, dz), pieces) in &layout {
        let wx = plan.origin[0] + dx;
        let wz = plan.origin[1] + dz;
        let lx = wx - origin.x;
        let lz = wz - origin.z;
        if !(0..CHUNK_SIZE_I).contains(&lx) || !(0..CHUNK_SIZE_I).contains(&lz) {
            continue;
        }
        debug_assert!(
            pieces.contains_key(&0),
            "chaque colonne d'une structure doit avoir un bloc de base"
        );
        let h = terrain_height(wx, wz);
        let max_offset = pieces.keys().max().copied().unwrap_or(0);
        let clear_top = (base_y + max_offset + 1).max(h);

        // Fondations : de la surface du sol jusqu'à la base de la structure.
        if h < base_y {
            let from = (h + 1).max(origin.y);
            let to = (base_y - 1).min(chunk_max_y);
            if from <= to {
                for wy in from..=to {
                    put_in_chunk(chunk, origin, wx, wy, wz, Block::Stone.id());
                }
            }
        }
        // Vide l'espace intérieur et tout relief qui dépasse au-dessus de la base.
        let from = (base_y + 1).max(origin.y);
        let to = clear_top.min(chunk_max_y);
        if from <= to {
            for wy in from..=to {
                put_in_chunk(chunk, origin, wx, wy, wz, Block::Air.id());
            }
        }
        // Pose les blocs du plan (base comprise).
        for (&dy, &id) in pieces {
            let wy = base_y + dy;
            if (origin.y..=chunk_max_y).contains(&wy) {
                put_in_chunk(chunk, origin, wx, wy, wz, id);
            }
        }
    }
}

fn put_in_chunk(chunk: &mut Chunk, origin: IVec3, wx: i32, wy: i32, wz: i32, id: BlockId) {
    let lx = wx - origin.x;
    let ly = wy - origin.y;
    let lz = wz - origin.z;
    if (0..CHUNK_SIZE_I).contains(&lx)
        && (0..CHUNK_SIZE_I).contains(&ly)
        && (0..CHUNK_SIZE_I).contains(&lz)
    {
        chunk.set(lx as usize, ly as usize, lz as usize, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_plan(kind: StructureKind, seed: u64) -> StructurePlan {
        StructurePlan {
            kind,
            origin: [0, 0],
            ground_y: 30,
            radius: match kind {
                StructureKind::Ruine => RUIN_RADIUS,
                StructureKind::Camp => CAMP_RADIUS,
                StructureKind::Village => VILLAGE_RADIUS,
            },
            seed,
        }
    }

    fn chest_count(layout: &Layout) -> usize {
        layout
            .values()
            .flat_map(|column| column.values())
            .filter(|&&id| id == Block::Chest.id())
            .count()
    }

    #[test]
    fn layouts_have_expected_chests_and_are_bounded_by_radius() {
        for seed in 0..40u64 {
            for kind in [
                StructureKind::Ruine,
                StructureKind::Camp,
                StructureKind::Village,
            ] {
                let plan = dummy_plan(kind, seed);
                let layout = layout_for(&plan);
                let chests = chest_count(&layout);
                match kind {
                    StructureKind::Ruine | StructureKind::Camp => assert_eq!(chests, 1),
                    StructureKind::Village => assert!((1..=2).contains(&chests)),
                }
                for (&(x, z), pieces) in &layout {
                    assert!(
                        x.abs() <= plan.radius && z.abs() <= plan.radius,
                        "{kind:?} hors rayon : ({x}, {z})"
                    );
                    assert!(
                        pieces.keys().all(|&dy| dy >= 0),
                        "bloc sous la base dans {kind:?}"
                    );
                    assert!(pieces.contains_key(&0), "colonne sans base dans {kind:?}");
                    for &id in pieces.values() {
                        let block = Block::from_id(id).expect("bloc connu");
                        assert!(matches!(
                            block,
                            Block::Stone
                                | Block::Planks
                                | Block::Log
                                | Block::Leaves
                                | Block::Chest
                        ));
                    }
                }
            }
        }
    }

    #[test]
    fn raw_plans_keep_margin_and_spawn_clearance() {
        let mut counts = [0usize; 3];
        for seed in [2026u64, 1234, 42, 7, 99] {
            for rz in -8..=8 {
                for rx in -8..=8 {
                    let Some(plan) = raw_plan(seed, rx, rz) else {
                        continue;
                    };
                    let index = match plan.kind {
                        StructureKind::Ruine => 0,
                        StructureKind::Camp => 1,
                        StructureKind::Village => 2,
                    };
                    counts[index] += 1;
                    assert!(plan.min_x() >= rx * REGION_SIZE + REGION_MARGIN);
                    assert!(plan.max_x() <= (rx + 1) * REGION_SIZE - 1 - REGION_MARGIN);
                    assert!(plan.min_z() >= rz * REGION_SIZE + REGION_MARGIN);
                    assert!(plan.max_z() <= (rz + 1) * REGION_SIZE - 1 - REGION_MARGIN);
                    let dist =
                        box_distance_sq(plan.min_x(), plan.max_x(), plan.min_z(), plan.max_z());
                    assert!(
                        dist >= SPAWN_CLEARANCE * SPAWN_CLEARANCE,
                        "structure à moins de 24 blocs du spawn"
                    );
                    assert_eq!(plan, raw_plan(seed, rx, rz).unwrap());
                }
            }
        }
        for (index, &count) in counts.iter().enumerate() {
            assert!(count > 0, "type de structure {index} absent : {counts:?}");
        }
    }
}
