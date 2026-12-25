//! Physique cellulaire de l'eau : propagation depuis les sources, chutes et niveaux de flux.
//!
//! Une source (`Block::Water`) reste toujours source. Une eau courante (`Block::WaterFlow1` à
//! `WaterFlow7`) s'éloigne au plus de 7 blocs de sa source et redescend tant qu'un voisin
//! l'alimente. Une eau en chute (`Block::WaterFalling`) tombe tant qu'il y a de l'eau au-dessus
//! et s'étale en arrivant sur un solide. Sans alimentation, l'eau courante disparaît.

use crate::voxel::block::{Block, BlockId, WATER_MAX_FLOW, is_solid_id, is_water_id};

/// Vrai si l'eau posée sur `(x, y, z)` peut s'écouler horizontalement : il lui faut un solide
/// ou une source juste en dessous.
fn can_spread_from(get: &dyn Fn(i32, i32, i32) -> BlockId, x: i32, y: i32, z: i32) -> bool {
    let below = get(x, y - 1, z);
    is_solid_id(below) || below == Block::Water.id()
}

/// Niveau d'eau qui arrive dans la case `(x, y, z)` par ses quatre voisins horizontaux.
/// `None` si aucune eau ne peut s'y écouler.
fn incoming_flow(get: &dyn Fn(i32, i32, i32) -> BlockId, x: i32, y: i32, z: i32) -> Option<u8> {
    let mut best: Option<u8> = None;
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let nx = x + dx;
        let nz = z + dz;
        let Some(neighbor) = Block::from_id(get(nx, y, nz)) else {
            continue;
        };
        if !neighbor.is_water() {
            continue;
        }
        let candidate = if neighbor == Block::Water {
            1
        } else if neighbor.is_water_falling() {
            if !can_spread_from(get, nx, y, nz) {
                continue;
            }
            1
        } else if let Some(level) = neighbor.flow_level() {
            if level >= WATER_MAX_FLOW || !can_spread_from(get, nx, y, nz) {
                continue;
            }
            level + 1
        } else {
            continue;
        };
        if candidate <= WATER_MAX_FLOW {
            best = Some(best.map_or(candidate, |value| value.min(candidate)));
        }
    }
    best
}

/// Bloc que la case `(x, y, z)` doit contenir après une étape de simulation.
///
/// Renvoie `current` si rien ne change. Les blocs solides ne sont jamais modifiés.
pub fn desired_block(
    get: &dyn Fn(i32, i32, i32) -> BlockId,
    x: i32,
    y: i32,
    z: i32,
    current: BlockId,
) -> BlockId {
    let Some(block) = Block::from_id(current) else {
        return current;
    };
    if !matches!(block, Block::Air) && !block.is_water() {
        return current;
    }
    // Une source reste source : elle ne s'écoule pas d'elle-même.
    if block == Block::Water {
        return current;
    }
    let above_is_water = is_water_id(get(x, y + 1, z));
    if above_is_water {
        return Block::WaterFalling.id();
    }
    let flow = incoming_flow(get, x, y, z);
    if block.is_water() {
        match flow.and_then(Block::water_flow) {
            Some(flowing) => flowing.id(),
            None => Block::Air.id(),
        }
    } else {
        match flow.and_then(Block::water_flow) {
            Some(flowing) => flowing.id(),
            None => current,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Petit monde plat en mémoire : sol en y = 0, air au-dessus.
    struct TestWorld {
        blocks: HashMap<(i32, i32, i32), BlockId>,
    }

    impl TestWorld {
        fn new() -> Self {
            Self {
                blocks: HashMap::new(),
            }
        }

        fn get(&self, x: i32, y: i32, z: i32) -> BlockId {
            if y <= 0 {
                return Block::Stone.id();
            }
            self.blocks
                .get(&(x, y, z))
                .copied()
                .unwrap_or(Block::Air.id())
        }

        fn set(&mut self, x: i32, y: i32, z: i32, block: Block) {
            self.blocks.insert((x, y, z), block.id());
        }

        fn step(&mut self) -> usize {
            // Évalue toutes les cases autour des blocs posés, air compris : c'est l'air qui se
            // remplit d'eau.
            let Some(&(fx, fy, fz)) = self.blocks.keys().next() else {
                return 0;
            };
            let (mut min_x, mut max_x) = (fx, fx);
            let (mut min_z, mut max_z) = (fz, fz);
            let mut max_y = fy;
            for &(x, y, z) in self.blocks.keys() {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_z = min_z.min(z);
                max_z = max_z.max(z);
                max_y = max_y.max(y);
            }
            let margin = (WATER_MAX_FLOW as i32) + 1;
            let mut changed = 0;
            for y in 1..=max_y + 1 {
                for z in (min_z - margin)..=(max_z + margin) {
                    for x in (min_x - margin)..=(max_x + margin) {
                        let current = self.get(x, y, z);
                        let desired = desired_block(&|x, y, z| self.get(x, y, z), x, y, z, current);
                        if desired != current {
                            self.blocks.insert((x, y, z), desired);
                            changed += 1;
                        }
                    }
                }
            }
            changed
        }
    }

    #[test]
    fn source_spreads_up_to_seven_blocks_on_flat_ground() {
        let mut world = TestWorld::new();
        world.set(0, 1, 0, Block::Water);
        let mut steps = 0;
        while world.step() > 0 {
            steps += 1;
            assert!(steps < 100, "la propagation ne converge pas");
        }
        assert_eq!(world.get(0, 1, 0), Block::Water.id());
        for distance in 1..=7 {
            assert_eq!(
                world.get(distance, 1, 0),
                Block::water_flow(distance as u8).unwrap().id(),
                "distance {distance}"
            );
            assert_eq!(
                world.get(0, 1, distance),
                Block::water_flow(distance as u8).unwrap().id(),
                "distance {distance} vers +Z"
            );
        }
        assert_eq!(world.get(8, 1, 0), Block::Air.id(), "au-delà de 7 blocs");
        assert_eq!(world.get(0, 2, 0), Block::Air.id(), "rien au-dessus");
        // Le niveau est plus bas que la source.
        assert_eq!(world.get(3, 1, 0), Block::WaterFlow3.id());
    }

    #[test]
    fn water_falls_through_a_hole_and_spreads_on_the_ground() {
        let mut world = TestWorld::new();
        // Puits vertical de 1 × 1 : le puits est emmuré au-dessus du sol pour que la source
        // tombe droit au lieu de s'étaler sur son rebord.
        for y in 2..=3 {
            for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                world.set(x, y, z, Block::Stone);
            }
        }
        world.set(0, 3, 0, Block::Water);
        let mut steps = 0;
        while world.step() > 0 {
            steps += 1;
            assert!(steps < 200, "la chute ne converge pas");
        }
        assert_eq!(world.get(0, 2, 0), Block::WaterFalling.id());
        assert_eq!(world.get(0, 1, 0), Block::WaterFalling.id());
        // L'eau qui atterrit s'étale sur le sol.
        assert_eq!(world.get(1, 1, 0), Block::WaterFlow1.id());
        assert_eq!(world.get(2, 1, 0), Block::WaterFlow2.id());
        assert_eq!(world.get(7, 1, 0), Block::WaterFlow7.id());
        assert_eq!(world.get(8, 1, 0), Block::Air.id());
    }

    #[test]
    fn flowing_water_recedes_when_its_supply_is_cut() {
        let mut world = TestWorld::new();
        // Canal de 1 bloc de large : l'eau ne peut pas contourner le mur posé ensuite.
        for x in -2..=10 {
            world.set(x, 1, 1, Block::Stone);
            world.set(x, 1, -1, Block::Stone);
        }
        world.set(0, 1, 0, Block::Water);
        let mut steps = 0;
        while world.step() > 0 {
            steps += 1;
            assert!(steps < 100);
        }
        assert_eq!(world.get(2, 1, 0), Block::WaterFlow2.id());

        // Un mur coupe l'alimentation : l'eau au-delà finit par disparaître.
        world.set(1, 1, 0, Block::Stone);
        let mut steps = 0;
        while world.step() > 0 {
            steps += 1;
            assert!(steps < 100, "le reflux ne converge pas");
        }
        assert_eq!(world.get(1, 1, 0), Block::Stone.id());
        assert_eq!(world.get(2, 1, 0), Block::Air.id());
        assert_eq!(world.get(7, 1, 0), Block::Air.id());
        // La source reste en place.
        assert_eq!(world.get(0, 1, 0), Block::Water.id());
    }

    #[test]
    fn solid_blocks_are_never_replaced_and_sources_stay_sources() {
        let mut world = TestWorld::new();
        world.set(0, 1, 0, Block::Water);
        world.set(1, 1, 0, Block::Stone);
        let mut steps = 0;
        while world.step() > 0 {
            steps += 1;
            assert!(steps < 100);
        }
        assert_eq!(world.get(1, 1, 0), Block::Stone.id());
        assert_eq!(world.get(0, 1, 0), Block::Water.id());
        // L'eau contourne l'obstacle par les côtés (niveau 2 : un pas de plus depuis la source).
        assert_eq!(world.get(0, 1, 1), Block::WaterFlow1.id());
        assert_eq!(world.get(1, 1, 1), Block::WaterFlow2.id());
        assert_eq!(world.get(1, 1, -1), Block::WaterFlow2.id());
    }
}
