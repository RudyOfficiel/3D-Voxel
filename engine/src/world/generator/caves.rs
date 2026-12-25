//! Grottes 3D et filons de minerais (v0.3.0, étape C).
//!
//! Tous les calculs sont des fonctions pures de la graine et des coordonnées : aucun état
//! mutable partagé, le générateur reste `Send + Sync`.

use noise::Perlin;

use crate::core::rng::{Rng, hash_unit, hash3};
use crate::voxel::block::Block;

/// Fréquence horizontale des galeries en spaghetti.
pub(super) const CAVE_FREQUENCY: f64 = 0.045;
/// Échelle verticale appliquée à la fréquence des galeries.
pub(super) const CAVE_VERTICAL_SCALE: f64 = 1.4;
/// Seuil de proximité de zéro pour chacune des deux valeurs de bruit.
pub(super) const CAVE_THRESHOLD: f64 = 0.07;
/// Fréquence basse des salles plus larges.
const ROOM_FREQUENCY: f64 = 0.020;
/// Seuil rare du bruit de salle.
const ROOM_THRESHOLD: f64 = 0.52;

/// Taille d'une cellule de filon (un filon tient entièrement dans sa cellule 4×4×4).
pub(super) const ORE_CELL_SIZE: i32 = 4;
/// Nombre minimal de blocs d'un filon.
pub const ORE_VEIN_MIN: usize = 3;
/// Nombre maximal de blocs d'un filon.
pub const ORE_VEIN_MAX: usize = 8;

/// Minerais, dans l'ordre de rareté, avec leur plage de profondeur inclusive.
const ORES: [(Block, i32, i32); 4] = [
    (Block::CoalOre, 6, 35),
    (Block::IronOre, 4, 30),
    (Block::CopperOre, 8, 32),
    (Block::GoldOre, 2, 14),
];

/// Plages de profondeur (incluses) des minerais.
pub const fn ore_depth_range(ore: Block) -> Option<(i32, i32)> {
    match ore {
        Block::CoalOre => Some((6, 35)),
        Block::IronOre => Some((4, 30)),
        Block::CopperOre => Some((8, 32)),
        Block::GoldOre => Some((2, 14)),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub(super) struct Caves {
    spaghetti_a: Perlin,
    spaghetti_b: Perlin,
    rooms: Perlin,
}

impl Caves {
    pub(super) fn new(seed: u64) -> Self {
        let lo = seed as u32;
        let hi = (seed >> 32) as u32;
        Self {
            spaghetti_a: Perlin::new(
                lo.wrapping_mul(0x9E37_79B1) ^ hi.rotate_left(13) ^ 0x00CA_5EA1,
            ),
            spaghetti_b: Perlin::new(
                hi.wrapping_mul(0x85EB_CA6B) ^ lo.rotate_right(7) ^ 0x000B_5EB2,
            ),
            rooms: Perlin::new(lo.rotate_left(29) ^ hi.wrapping_mul(0x1656_67B1) ^ 0x005E_5510),
        }
    }

    /// Vrai si le bruit de grotte ouvre la roche en `(x, y, z)`.
    ///
    /// Deux bruits 3D proches de zéro percent des galeries en spaghetti ; un troisième bruit
    /// basse fréquence ouvre, plus rarement, des salles plus larges.
    pub(super) fn is_cave(&self, x: i32, y: i32, z: i32) -> bool {
        use noise::NoiseFn;
        let fx = x as f64;
        let fy = y as f64;
        let fz = z as f64;
        let scale = CAVE_FREQUENCY * CAVE_VERTICAL_SCALE;
        let a = self
            .spaghetti_a
            .get([fx * CAVE_FREQUENCY, fy * scale, fz * CAVE_FREQUENCY]);
        let b = self
            .spaghetti_b
            .get([fx * CAVE_FREQUENCY, fy * scale, fz * CAVE_FREQUENCY]);
        if a.abs() < CAVE_THRESHOLD && b.abs() < CAVE_THRESHOLD {
            return true;
        }
        let room = self.rooms.get([
            fx * ROOM_FREQUENCY,
            fy * ROOM_FREQUENCY * 1.2,
            fz * ROOM_FREQUENCY,
        ]);
        room > ROOM_THRESHOLD
    }
}

/// Filon de minerai contenu dans une cellule 4×4×4 (coordonnées locales `[x, y, z]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Vein {
    pub(super) ore: Block,
    offsets: [[u8; 3]; ORE_VEIN_MAX],
    len: usize,
}

impl Vein {
    pub(super) fn offsets(&self) -> &[[u8; 3]] {
        &self.offsets[..self.len]
    }
}

const NEIGHBORS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

fn ore_for_roll(roll: f32) -> Option<(Block, i32, i32)> {
    let index = if roll < 0.28 {
        0
    } else if roll < 0.50 {
        1
    } else if roll < 0.70 {
        2
    } else if roll < 0.76 {
        3
    } else {
        return None;
    };
    Some(ORES[index])
}

/// Filon déterministe d'une cellule `(cx, cy, cz)` de taille 4×4×4.
///
/// Chaque cellule contient au plus un filon de 3 à 8 blocs, connexe, entièrement contenu dans
/// la cellule et dans la plage de profondeur de son minerai. Une cellule sur deux environ
/// reste vide.
pub(super) fn vein_in_cell(seed: u64, cx: i32, cy: i32, cz: i32) -> Option<Vein> {
    let hash = hash3(cx, cy, cz, seed ^ 0x4F52_4521);
    let roll = hash_unit(hash3(cx, cy, cz, hash));
    let (ore, min_y, max_y) = ore_for_roll(roll)?;
    let cell_y0 = cy * ORE_CELL_SIZE;
    let low = cell_y0.max(min_y);
    let high = (cell_y0 + ORE_CELL_SIZE - 1).min(max_y);
    if low > high {
        return None;
    }
    let mut rng = Rng::new(hash);
    let sx = (rng.next_u32() % ORE_CELL_SIZE as u32) as i32;
    let sy = low + (rng.next_u32() % (high - low + 1) as u32) as i32;
    let sz = (rng.next_u32() % ORE_CELL_SIZE as u32) as i32;
    let target =
        ORE_VEIN_MIN + (rng.next_u32() % (ORE_VEIN_MAX - ORE_VEIN_MIN + 1) as u32) as usize;

    let mut offsets = [[0u8; 3]; ORE_VEIN_MAX];
    offsets[0] = [sx as u8, (sy - cell_y0) as u8, sz as u8];
    let mut len = 1usize;
    while len < target {
        let mut candidates = [[0i32; 3]; ORE_VEIN_MAX * 6];
        let mut count = 0usize;
        for offset in &offsets[..len] {
            let ox = offset[0] as i32;
            let oy = offset[1] as i32;
            let oz = offset[2] as i32;
            for [dx, dy, dz] in NEIGHBORS {
                let nx = ox + dx;
                let ny = oy + dy;
                let nz = oz + dz;
                if !(0..ORE_CELL_SIZE).contains(&nx)
                    || !(0..ORE_CELL_SIZE).contains(&ny)
                    || !(0..ORE_CELL_SIZE).contains(&nz)
                {
                    continue;
                }
                let absolute_y = cell_y0 + ny;
                if !(min_y..=max_y).contains(&absolute_y) {
                    continue;
                }
                let occupied = offsets[..len]
                    .iter()
                    .any(|o| o[0] as i32 == nx && o[1] as i32 == ny && o[2] as i32 == nz);
                if occupied
                    || candidates[..count]
                        .iter()
                        .any(|c| c[0] == nx && c[1] == ny && c[2] == nz)
                {
                    continue;
                }
                if count < candidates.len() {
                    candidates[count] = [nx, ny, nz];
                    count += 1;
                }
            }
        }
        if count == 0 {
            break;
        }
        let pick = (rng.next_u32() as usize) % count;
        let [px, py, pz] = candidates[pick];
        offsets[len] = [px as u8, py as u8, pz as u8];
        len += 1;
    }
    if len < ORE_VEIN_MIN {
        return None;
    }
    Some(Vein { ore, offsets, len })
}

/// Minerai d'un filon en `(x, y, z)` sans tenir compte du terrain (fonction pure).
///
/// Renvoie `None` hors des plages de profondeur ou hors des filons.
pub fn ore_at(seed: u64, x: i32, y: i32, z: i32) -> Option<Block> {
    let cx = x.div_euclid(ORE_CELL_SIZE);
    let cy = y.div_euclid(ORE_CELL_SIZE);
    let cz = z.div_euclid(ORE_CELL_SIZE);
    let vein = vein_in_cell(seed, cx, cy, cz)?;
    let local = [
        x.rem_euclid(ORE_CELL_SIZE) as u8,
        y.rem_euclid(ORE_CELL_SIZE) as u8,
        z.rem_euclid(ORE_CELL_SIZE) as u8,
    ];
    vein.offsets().contains(&local).then_some(vein.ore)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cave_noise_is_deterministic_and_opens_passages() {
        use noise::NoiseFn;
        let a = Caves::new(2026);
        let b = Caves::new(2026);
        let other = Caves::new(99);
        let mut opened = 0usize;
        let mut rooms = 0usize;
        let mut different = 0usize;
        for z in 0..64 {
            for x in 0..64 {
                for y in 2..24 {
                    let value = a.is_cave(x, y, z);
                    assert_eq!(value, b.is_cave(x, y, z));
                    if value {
                        opened += 1;
                    }
                    let room = a.rooms.get([
                        x as f64 * ROOM_FREQUENCY,
                        y as f64 * ROOM_FREQUENCY * 1.2,
                        z as f64 * ROOM_FREQUENCY,
                    ]);
                    if room > ROOM_THRESHOLD {
                        rooms += 1;
                    }
                    if value != other.is_cave(x, y, z) {
                        different += 1;
                    }
                }
            }
        }
        assert!(opened > 200, "trop peu de grottes : {opened}");
        assert!(opened < 64 * 64 * 22 / 2, "trop de grottes : {opened}");
        assert!(
            rooms > 0,
            "aucune salle ouverte par le bruit basse fréquence"
        );
        assert!(different > 0, "la graine doit changer les grottes");
    }

    #[test]
    fn veins_are_small_connected_and_in_depth_range() {
        let mut counts = [0usize; 4];
        for cy in 0..10 {
            for cz in -6..6 {
                for cx in -6..6 {
                    let Some(vein) = vein_in_cell(2026, cx, cy, cz) else {
                        continue;
                    };
                    let (min_y, max_y) = ore_depth_range(vein.ore).expect("minerai");
                    let offsets = vein.offsets();
                    assert!(
                        (ORE_VEIN_MIN..=ORE_VEIN_MAX).contains(&offsets.len()),
                        "taille de filon invalide : {}",
                        offsets.len()
                    );
                    assert!(offsets.iter().all(|o| o[0] < 4 && o[1] < 4 && o[2] < 4));
                    for &[lx, ly, lz] in offsets {
                        let y = cy * ORE_CELL_SIZE + ly as i32;
                        assert!(
                            (min_y..=max_y).contains(&y),
                            "minerai {:?} hors plage à y = {y}",
                            vein.ore
                        );
                        assert!(lx < 4 && lz < 4);
                    }
                    // Connexité par faces : chaque bloc est joignable depuis le premier.
                    let mut reached = vec![offsets[0]];
                    let mut frontier = vec![offsets[0]];
                    while let Some(current) = frontier.pop() {
                        for &[lx, ly, lz] in offsets {
                            if reached.contains(&[lx, ly, lz]) {
                                continue;
                            }
                            let dx = (lx as i32 - current[0] as i32).abs();
                            let dy = (ly as i32 - current[1] as i32).abs();
                            let dz = (lz as i32 - current[2] as i32).abs();
                            if dx + dy + dz == 1 {
                                reached.push([lx, ly, lz]);
                                frontier.push([lx, ly, lz]);
                            }
                        }
                    }
                    assert_eq!(reached.len(), offsets.len(), "filon non connexe");
                    let index = match vein.ore {
                        Block::CoalOre => 0,
                        Block::IronOre => 1,
                        Block::CopperOre => 2,
                        Block::GoldOre => 3,
                        _ => unreachable!(),
                    };
                    counts[index] += 1;
                    for &[lx, ly, lz] in offsets {
                        assert_eq!(
                            ore_at(
                                2026,
                                cx * ORE_CELL_SIZE + lx as i32,
                                cy * ORE_CELL_SIZE + ly as i32,
                                cz * ORE_CELL_SIZE + lz as i32
                            ),
                            Some(vein.ore)
                        );
                    }
                }
            }
        }
        for (index, &count) in counts.iter().enumerate() {
            assert!(count >= 1, "minerai {index} absent de l'échantillon");
        }
        assert!(
            counts[0] > counts[3],
            "le charbon doit être plus commun que l'or"
        );
    }

    #[test]
    fn ore_at_respects_depth_ranges_everywhere() {
        for y in 0..45 {
            for x in -20..20 {
                for z in -20..20 {
                    if let Some(ore) = ore_at(2026, x, y, z) {
                        let (min_y, max_y) = ore_depth_range(ore).expect("minerai");
                        assert!((min_y..=max_y).contains(&y), "{ore:?} à y = {y}");
                    }
                }
            }
        }
    }
}
