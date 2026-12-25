//! Objets tombés au sol : chute, repos, ramassage et lâcher de l'inventaire à la mort.

use glam::Vec3;

use astral_engine::physics;
use astral_engine::world::World;

use crate::inventory::{Inventory, ItemId, ItemStack};

/// Demi-largeur de la boîte de collision d'un objet au sol (blocs).
pub const DROP_HALF_WIDTH: f32 = 0.14;
/// Hauteur de la boîte de collision d'un objet au sol (blocs).
pub const DROP_HEIGHT: f32 = 0.28;
/// Distance horizontale maximale de ramassage automatique (blocs).
pub const PICKUP_RADIUS: f32 = 1.4;
/// Délai avant qu'un objet lâché puisse être ramassé (secondes).
pub const PICKUP_DELAY: f32 = 0.6;
/// Durée de vie d'un objet au sol avant sa disparition (secondes).
pub const DROP_LIFETIME: f32 = 300.0;

const GRAVITY: f32 = 24.0;
const TERMINAL_SPEED: f32 = 32.0;

/// Objet posé au sol, à ramasser.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemDrop {
    pub item: ItemId,
    pub count: u32,
    /// Position des pieds de la petite boîte de collision.
    pub position: Vec3,
    pub velocity: Vec3,
    /// Temps écoulé depuis le lâcher (secondes).
    pub age: f32,
    /// Décalage de phase pour l'animation (rotation, flottement).
    pub spin: f32,
}

/// Liste des objets au sol dans la session.
#[derive(Debug, Default)]
pub struct Drops {
    items: Vec<ItemDrop>,
}

impl Drops {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn list(&self) -> &[ItemDrop] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Utilisé par les tests et l'outillage.
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Fait tomber toutes les piles de l'inventaire autour de `origin` (pieds du joueur).
    /// L'inventaire est vidé.
    pub fn scatter_inventory(&mut self, origin: Vec3, inventory: &mut Inventory) {
        let stacks: Vec<ItemStack> = inventory.take_all();
        let total = stacks.len().max(1) as f32;
        for (index, stack) in stacks.into_iter().enumerate() {
            let angle = index as f32 / total * std::f32::consts::TAU + 0.35;
            let (sin, cos) = angle.sin_cos();
            let speed = 0.9 + (index % 3) as f32 * 0.35;
            self.items.push(ItemDrop {
                item: stack.item,
                count: stack.count,
                position: origin + Vec3::new(cos * 0.35, 0.9, sin * 0.35),
                velocity: Vec3::new(cos * speed, 2.8 + (index % 2) as f32 * 0.5, sin * speed),
                age: 0.0,
                spin: index as f32 * 0.9,
            });
        }
    }

    /// Pose un objet au sol, immobile (tests et outillage).
    #[allow(dead_code)]
    pub fn spawn(&mut self, item: ItemId, count: u32, position: Vec3) {
        self.items.push(ItemDrop {
            item,
            count,
            position,
            velocity: Vec3::ZERO,
            age: 0.0,
            spin: 0.0,
        });
    }

    /// Simule la chute et le repos au sol, puis retire les objets expirés ou tombés hors du monde.
    pub fn update(&mut self, dt: f32, world: &World) {
        let dt = dt.max(0.0);
        let solid = |x: i32, y: i32, z: i32| world.is_solid(x, y, z);
        for drop in self.items.iter_mut() {
            drop.age += dt;
            drop.velocity.y = (drop.velocity.y - GRAVITY * dt).max(-TERMINAL_SPEED);
            let result = physics::move_body(
                drop.position,
                drop.velocity,
                dt,
                DROP_HALF_WIDTH,
                DROP_HEIGHT,
                &solid,
            );
            drop.position = result.feet;
            drop.velocity = result.velocity;
            if result.on_ground {
                let friction = (1.0 - 10.0 * dt).clamp(0.0, 1.0);
                drop.velocity.x *= friction;
                drop.velocity.z *= friction;
            }
        }
        self.items
            .retain(|drop| drop.age < DROP_LIFETIME && drop.position.y > -12.0);
    }

    /// Ramasse les objets assez proches du joueur et les ajoute à son inventaire.
    /// Renvoie les piles effectivement ramassées (objet, quantité).
    pub fn collect(
        &mut self,
        inventory: &mut Inventory,
        player_position: Vec3,
    ) -> Vec<(ItemId, u32)> {
        let mut gained = Vec::new();
        let mut index = 0;
        while index < self.items.len() {
            let drop = &self.items[index];
            let dx = drop.position.x - player_position.x;
            let dz = drop.position.z - player_position.z;
            let dy = drop.position.y - player_position.y;
            let close =
                dx * dx + dz * dz <= PICKUP_RADIUS * PICKUP_RADIUS && (-1.5..=2.2).contains(&dy);
            if drop.age < PICKUP_DELAY || !close {
                index += 1;
                continue;
            }
            let item = drop.item;
            let count = drop.count;
            let leftover = inventory.add_item(item, count);
            let taken = count - leftover;
            if taken > 0 {
                gained.push((item, taken));
            }
            if leftover == 0 {
                self.items.remove(index);
            } else {
                self.items[index].count = leftover;
                index += 1;
            }
        }
        gained
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_engine::voxel::block::Block;
    use glam::IVec3;

    fn loaded_world() -> World {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        world.update_streaming(
            IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32),
            usize::MAX,
        );
        world
    }

    #[test]
    fn scatter_inventory_empties_it_and_spreads_stacks_around_the_player() {
        let mut inventory = Inventory::new();
        inventory.add_item(ItemId::Dirt, 12);
        inventory.add_item(ItemId::StoneAxe, 1);
        inventory.add_item(ItemId::Planks, 64);
        let origin = Vec3::new(8.5, 30.0, 8.5);
        let mut drops = Drops::new();
        drops.scatter_inventory(origin, &mut inventory);

        assert!(inventory.slots().iter().all(|slot| slot.is_none()));
        assert_eq!(drops.len(), 3);
        let mut stacks: Vec<(ItemId, u32)> = drops
            .list()
            .iter()
            .map(|drop| (drop.item, drop.count))
            .collect();
        stacks.sort_by_key(|(item, _)| item.display_name());
        let mut expected = vec![
            (ItemId::Dirt, 12),
            (ItemId::StoneAxe, 1),
            (ItemId::Planks, 64),
        ];
        expected.sort_by_key(|(item, _)| item.display_name());
        assert_eq!(stacks, expected);
        for drop in drops.list() {
            assert!(drop.position.distance(origin) < 1.0);
            assert_eq!(drop.age, 0.0);
        }
    }

    #[test]
    fn scattered_items_fall_and_settle_on_the_ground() {
        let world = loaded_world();
        let spawn = world.spawn_point();
        let mut inventory = Inventory::new();
        inventory.add_item(ItemId::Dirt, 5);
        inventory.add_item(ItemId::Stone, 3);
        let mut drops = Drops::new();
        drops.scatter_inventory(spawn, &mut inventory);
        for _ in 0..240 {
            drops.update(1.0 / 60.0, &world);
        }
        assert_eq!(drops.len(), 2);
        for drop in drops.list() {
            // Repos sur le sol : un bloc solide juste sous la boîte, plus aucun mouvement.
            let below_x = drop.position.x.floor() as i32;
            let below_y = (drop.position.y - 0.05).floor() as i32;
            let below_z = drop.position.z.floor() as i32;
            assert!(
                world.is_solid(below_x, below_y, below_z),
                "objet encore en l'air à {:?}",
                drop.position
            );
            assert!(
                drop.velocity.length() < 0.2,
                "objet encore en mouvement : {:?}",
                drop.velocity
            );
            assert!(drop.position.distance(spawn) < 4.0);
        }
    }

    #[test]
    fn items_are_collected_after_the_delay_and_respect_inventory_space() {
        let world = loaded_world();
        let spawn = world.spawn_point();
        let mut drops = Drops::new();
        drops.spawn(ItemId::Planks, 10, spawn);
        let mut inventory = Inventory::new();

        // Juste lâché : pas encore ramassable.
        assert!(drops.collect(&mut inventory, spawn).is_empty());
        assert_eq!(drops.len(), 1);

        // Après le délai, l'objet rejoint l'inventaire.
        for _ in 0..45 {
            drops.update(1.0 / 60.0, &world);
        }
        let gained = drops.collect(&mut inventory, spawn);
        assert_eq!(gained, vec![(ItemId::Planks, 10)]);
        assert!(drops.is_empty());
        assert_eq!(inventory.count_item(ItemId::Planks), 10);

        // Un objet trop loin n'est pas ramassé.
        drops.spawn(ItemId::Stone, 4, spawn + Vec3::new(6.0, 3.0, 0.0));
        for _ in 0..45 {
            drops.update(1.0 / 60.0, &world);
        }
        assert!(drops.collect(&mut inventory, spawn).is_empty());
        assert_eq!(drops.len(), 1);

        // Inventaire plein : l'objet reste au sol.
        drops.spawn(ItemId::Stone, 4, spawn);
        for _ in 0..45 {
            drops.update(1.0 / 60.0, &world);
        }
        let mut full = Inventory::new();
        full.add_item(ItemId::Dirt, 64 * 36);
        assert!(drops.collect(&mut full, spawn).is_empty());
        assert_eq!(drops.len(), 2);
    }

    #[test]
    fn items_fall_through_water_to_the_bed_and_remain_collectable() {
        let mut world = loaded_world();
        let spawn = world.spawn_point();
        let h = world.generator().height_at(8, 8);
        // Colonne d'eau au-dessus d'un fond solide, au centre du bloc du spawn.
        for y in (h + 3)..=(h + 5) {
            let _ = world.set_block(8, y, 8, Block::Air.id());
        }
        let _ = world.set_block(8, h - 2, 8, Block::Stone.id());
        for y in (h - 1)..=(h + 2) {
            let _ = world.set_block(8, y, 8, Block::Water.id());
        }
        assert!(world.is_water(8, h, 8));

        let mut drops = Drops::new();
        let start = Vec3::new(8.5, h as f32 + 4.5, 8.5);
        drops.spawn(ItemId::Stone, 1, start);
        for _ in 0..300 {
            drops.update(1.0 / 60.0, &world);
        }
        assert_eq!(drops.len(), 1);
        let drop = &drops.list()[0];
        let bed_top = (h - 1) as f32;
        assert!(
            (drop.position.y - bed_top).abs() < 0.05,
            "l'objet doit reposer au fond de l'eau : y = {}, attendu {}",
            drop.position.y,
            bed_top
        );
        assert!(world.is_water(8, h, 8), "l'objet est bien sous l'eau");
        assert!(drop.velocity.length() < 0.2);
        assert!(
            world.is_solid(8, h - 2, 8),
            "le fond sous l'objet est solide"
        );

        let mut inventory = Inventory::new();
        let gained = drops.collect(&mut inventory, drop.position);
        assert_eq!(gained, vec![(ItemId::Stone, 1)]);
        assert_eq!(inventory.count_item(ItemId::Stone), 1);
        assert!(spawn.y > 0.0);
    }
}
