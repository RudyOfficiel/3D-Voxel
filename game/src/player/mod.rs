//! Joueur : déplacements, course, saut, santé, inventaire et état sauvegardable.

pub mod model;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;

use astral_engine::camera::{flat_forward, flat_right};
use astral_engine::core::InputState;
use astral_engine::physics::{self, Aabb};
use astral_engine::voxel::block::Block;
use astral_engine::world::World;

use crate::inventory::{Inventory, ItemId};
use crate::progression::Experience;
use crate::survival::Survival;

/// Demi-largeur de la boîte de collision du joueur (blocs).
pub const PLAYER_HALF_WIDTH: f32 = 0.3;
/// Hauteur de la boîte de collision du joueur (blocs).
pub const PLAYER_HEIGHT: f32 = 1.8;
/// Hauteur de l'ancre de caméra (au niveau des yeux).
pub const EYE_HEIGHT: f32 = 1.55;
/// Vitesse de marche (blocs/s).
pub const WALK_SPEED: f32 = 4.6;
/// Vitesse de course (blocs/s).
pub const SPRINT_SPEED: f32 = 6.9;
/// Vitesse initiale d'un saut (blocs/s).
pub const JUMP_SPEED: f32 = 8.6;
/// Gravité (blocs/s²).
pub const GRAVITY: f32 = 24.0;
/// Vitesse de chute maximale (blocs/s).
pub const TERMINAL_SPEED: f32 = 48.0;
/// Vitesse horizontale de nage (55 % de la marche).
pub const SWIM_SPEED: f32 = WALK_SPEED * 0.55;
/// Gravité réduite dans l'eau (blocs/s²).
pub const SWIM_GRAVITY: f32 = 6.0;
/// Vitesse de chute maximale dans l'eau (blocs/s).
pub const SWIM_TERMINAL_SPEED: f32 = 4.0;
/// Vitesse de remontée continue avec Espace dans l'eau (blocs/s).
pub const SWIM_RISE_SPEED: f32 = 3.5;
/// Impulsion verticale près d'une berge pour sortir de l'eau sur un bloc (blocs/s).
pub const SWIM_EXIT_SPEED: f32 = 8.0;
/// Santé maximale.
pub const MAX_HEALTH: f32 = 10.0;

/// Faim par défaut des anciennes sauvegardes (sans champ `hunger`).
fn full_hunger() -> f32 {
    crate::survival::MAX_HUNGER
}

/// Énergie par défaut des anciennes sauvegardes (sans champ `energy`).
fn full_energy() -> f32 {
    crate::survival::MAX_ENERGY
}

/// État du joueur tel qu'enregistré dans `player.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSave {
    pub position: [f32; 3],
    pub yaw: f32,
    pub health: f32,
    pub selected: usize,
    pub spawn: [f32; 3],
    pub inventory: Inventory,
    /// Faim (0..100), ajoutée en v0.2.0 ; absente des sauvegardes v0.1.x ({défaut : 100}).
    #[serde(default = "full_hunger")]
    pub hunger: f32,
    /// Énergie (0..100), ajoutée en v0.2.0 ; absente des sauvegardes v0.1.x ({défaut : 100}).
    #[serde(default = "full_energy")]
    pub energy: f32,
    /// Expérience accumulée, ajoutée en v0.4.0 ; absente des sauvegardes antérieures (0 XP).
    #[serde(default)]
    pub experience: Experience,
}

/// Joueur contrôlé par le clavier et la souris.
#[derive(Debug, Clone)]
pub struct Player {
    /// Position des pieds (centre de la base).
    pub position: Vec3,
    pub velocity: Vec3,
    /// Orientation du corps (radians) : 0 regarde vers -Z.
    pub yaw: f32,
    pub on_ground: bool,
    pub health: f32,
    /// Faim et énergie (survie).
    pub survival: Survival,
    pub inventory: Inventory,
    /// Case sélectionnée sur la barre rapide (0..9).
    pub selected: usize,
    /// Point de réapparition.
    pub spawn: Vec3,
    /// Phase du cycle de marche (animation).
    pub walk_phase: f32,
    /// Intensité du mouvement lissée (0 = immobile, 1 = marche, >1 = course).
    pub move_amount: f32,
    /// Animation d'attaque (1 = bras levé, décroît vers 0).
    pub attack_anim: f32,
    /// Délai restant avant la prochaine attaque au corps à corps.
    pub attack_cooldown: f32,
    /// Invulnérabilité temporaire après un coup reçu.
    pub invulnerable: f32,
    /// Intensité du flash de dégâts (pour l'interface).
    pub hurt_flash: f32,
    /// Vrai si une partie de la boîte du joueur est dans l'eau.
    pub in_water: bool,
    /// Vrai si la tête (hauteur des yeux) est dans l'eau.
    pub head_in_water: bool,
    /// Expérience accumulée (minerais et créatures).
    pub experience: Experience,
    /// Inclinaison de la tête (radians), recopiée du tangage de la caméra.
    pub head_pitch: f32,
    /// Animation d'atterrissage (1 = impact, décroît vers 0).
    pub land_anim: f32,
}

impl Player {
    pub fn new(spawn: Vec3) -> Self {
        Self {
            position: spawn,
            spawn,
            velocity: Vec3::ZERO,
            yaw: 0.0,
            on_ground: false,
            health: MAX_HEALTH,
            survival: Survival::new(),
            inventory: Inventory::new(),
            selected: 0,
            walk_phase: 0.0,
            move_amount: 0.0,
            attack_anim: 0.0,
            attack_cooldown: 0.0,
            invulnerable: 0.0,
            hurt_flash: 0.0,
            in_water: false,
            head_in_water: false,
            experience: Experience::default(),
            head_pitch: 0.0,
            land_anim: 0.0,
        }
    }

    /// Reconstitue un joueur depuis une sauvegarde (joueur existant ou nouveau).
    ///
    /// Valide les valeurs relues : position, point de réapparition et angle finis, santé dans
    /// `[0, MAX_HEALTH]`, case sélectionnée dans la barre rapide, inventaire assaini.
    pub fn from_save(save: PlayerSave) -> Self {
        let finite = |values: [f32; 3]| {
            let vec = Vec3::from_array(values);
            if vec.is_finite() { vec } else { Vec3::ZERO }
        };
        let mut player = Self::new(finite(save.spawn));
        player.position = finite(save.position);
        player.yaw = if save.yaw.is_finite() { save.yaw } else { 0.0 };
        player.health = if save.health.is_finite() {
            save.health.clamp(0.0, MAX_HEALTH)
        } else {
            MAX_HEALTH
        };
        player.selected = save.selected.min(crate::inventory::HOTBAR_SIZE - 1);
        player.survival = Survival::from_values(save.hunger, save.energy);
        player.inventory = save.inventory.sanitized();
        player.experience = save.experience.sanitized();
        player
    }

    pub fn to_save(&self) -> PlayerSave {
        PlayerSave {
            position: self.position.to_array(),
            yaw: self.yaw,
            health: self.health,
            selected: self.selected,
            spawn: self.spawn.to_array(),
            inventory: self.inventory.clone(),
            hunger: self.survival.hunger,
            energy: self.survival.energy,
            experience: self.experience,
        }
    }

    /// Ajoute de l'expérience et renvoie le nombre de niveaux gagnés.
    pub fn add_xp(&mut self, amount: u64) -> u32 {
        self.experience.add_xp(amount)
    }

    /// Ancre de la caméra troisième personne (hauteur des yeux).
    pub fn eye_anchor(&self) -> Vec3 {
        self.position + Vec3::new(0.0, EYE_HEIGHT, 0.0)
    }

    pub fn aabb(&self) -> Aabb {
        Aabb::from_feet(self.position, PLAYER_HALF_WIDTH, PLAYER_HEIGHT)
    }

    pub fn is_dead(&self) -> bool {
        self.health <= 0.0
    }

    /// Objet actuellement tenu en main.
    pub fn held_item(&self) -> Option<ItemId> {
        self.inventory
            .selected(self.selected)
            .map(|stack| stack.item)
    }

    /// Durée nécessaire pour casser un bloc avec l'objet tenu (secondes).
    pub fn mining_time_for(&self, block: Block) -> f32 {
        let base = match block {
            Block::Leaves => 0.25,
            Block::Grass | Block::Dirt | Block::Sand => 0.40,
            Block::Planks | Block::CraftingTable | Block::Chest => 0.60,
            Block::Log => 0.90,
            Block::Stone => 1.25,
            Block::Sandstone => 1.05,
            Block::CoalOre | Block::IronOre | Block::CopperOre => 1.4,
            Block::GoldOre => 1.8,
            Block::Air | Block::Bedrock | Block::Water => return f32::INFINITY,
            Block::WaterFalling
            | Block::WaterFlow1
            | Block::WaterFlow2
            | Block::WaterFlow3
            | Block::WaterFlow4
            | Block::WaterFlow5
            | Block::WaterFlow6
            | Block::WaterFlow7 => return f32::INFINITY,
        };
        match (self.held_item(), block) {
            (
                Some(ItemId::StonePickaxe),
                Block::Stone
                | Block::Sandstone
                | Block::CoalOre
                | Block::IronOre
                | Block::CopperOre
                | Block::GoldOre,
            ) => base * 0.45,
            (
                Some(ItemId::StoneAxe),
                Block::Log | Block::Planks | Block::CraftingTable | Block::Chest,
            ) => base * 0.5,
            _ => base,
        }
    }

    /// Dégâts d'une attaque au corps à corps.
    pub fn attack_damage(&self) -> f32 {
        match self.held_item() {
            Some(ItemId::StoneSword) => 5.0,
            _ => 2.5,
        }
    }

    /// Met à jour `in_water` et `head_in_water` à partir des blocs qui recouvrent le joueur.
    fn refresh_water_state(&mut self, world: &World) {
        let aabb = self.aabb();
        let min_x = aabb.min.x.floor() as i32;
        let max_x = (aabb.max.x - 0.001).floor() as i32;
        let min_y = aabb.min.y.floor() as i32;
        let max_y = (aabb.max.y - 0.001).floor() as i32;
        let min_z = aabb.min.z.floor() as i32;
        let max_z = (aabb.max.z - 0.001).floor() as i32;
        let mut in_water = false;
        'cells: for y in min_y..=max_y {
            for z in min_z..=max_z {
                for x in min_x..=max_x {
                    if world.is_water(x, y, z) {
                        in_water = true;
                        break 'cells;
                    }
                }
            }
        }
        self.in_water = in_water;
        let head = self.position + Vec3::new(0.0, EYE_HEIGHT, 0.0);
        self.head_in_water = world.is_water(
            head.x.floor() as i32,
            head.y.floor() as i32,
            head.z.floor() as i32,
        );
    }

    /// Met à jour le joueur : entrées, gravité, saut, nage, collisions et animation.
    ///
    /// `lock` vaut faux quand un menu est ouvert : le joueur ralentit alors sans recevoir d'ordres.
    pub fn update(
        &mut self,
        dt: f32,
        input: &InputState,
        lock: bool,
        camera_yaw: f32,
        world: &World,
    ) {
        self.attack_cooldown = (self.attack_cooldown - dt).max(0.0);
        self.invulnerable = (self.invulnerable - dt).max(0.0);
        self.hurt_flash = (self.hurt_flash - dt).max(0.0);
        self.attack_anim = (self.attack_anim - dt * 5.0).max(0.0);
        self.land_anim = (self.land_anim - dt * 4.5).max(0.0);
        self.refresh_water_state(world);

        // Direction souhaitée, relative à la caméra.
        let axes = if lock {
            input.movement_axes()
        } else {
            Vec2::ZERO
        };
        let mut wish = flat_forward(camera_yaw) * axes.y + flat_right(camera_yaw) * axes.x;
        if wish.length_squared() > 1.0 {
            wish = wish.normalize();
        }
        let wants_sprint = lock
            && axes.y > 0.0
            && (input.is_key_down(KeyCode::ShiftLeft) || input.is_key_down(KeyCode::ShiftRight));
        let in_water = self.in_water;
        // Pas de course dans l'eau : la vitesse est réduite à 55 % de la marche.
        let sprinting = wants_sprint && self.survival.allows_sprint() && !in_water;
        let target_speed = if in_water {
            SWIM_SPEED
        } else if sprinting {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };
        let target = wish * target_speed;

        // Accélération horizontale : réactive au sol, réduite en l'air, moyenne dans l'eau.
        let accel = if in_water {
            8.0
        } else if self.on_ground {
            14.0
        } else {
            4.0
        };
        let blend = 1.0 - (-accel * dt).exp();
        self.velocity.x += (target.x - self.velocity.x) * blend;
        self.velocity.z += (target.z - self.velocity.z) * blend;

        // Saut, nage et gravité.
        let space_down = lock && input.is_key_down(KeyCode::Space);
        if in_water {
            if space_down {
                if near_bank(world, self.position) {
                    // Près d'une berge : petite impulsion pour sortir de l'eau sur un bloc.
                    self.velocity.y = self.velocity.y.max(SWIM_EXIT_SPEED);
                } else {
                    // Appui continu : remontée régulière vers la surface.
                    self.velocity.y = SWIM_RISE_SPEED;
                }
            } else {
                self.velocity.y = (self.velocity.y - SWIM_GRAVITY * dt).max(-SWIM_TERMINAL_SPEED);
            }
        } else {
            if lock && self.on_ground && input.was_key_pressed(KeyCode::Space) {
                self.velocity.y = JUMP_SPEED;
                self.on_ground = false;
            }
            self.velocity.y = (self.velocity.y - GRAVITY * dt).max(-TERMINAL_SPEED);
        }

        // Déplacement avec collisions voxel (l'eau n'est pas solide : elle ne bloque pas).
        let was_on_ground = self.on_ground;
        let solid = |x: i32, y: i32, z: i32| world.is_solid(x, y, z);
        let result = physics::move_body(
            self.position,
            self.velocity,
            dt,
            PLAYER_HALF_WIDTH,
            PLAYER_HEIGHT,
            &solid,
        );
        self.position = result.feet;
        self.velocity = result.velocity;
        self.on_ground = result.on_ground;
        // Impact d'atterrissage : déclenche l'animation d'écrasement.
        if !was_on_ground && self.on_ground {
            self.land_anim = 1.0;
        }
        self.refresh_water_state(world);

        // Orientation du corps vers la direction de déplacement.
        if wish.length_squared() > 0.01 {
            let target_yaw = wish.x.atan2(-wish.z);
            let mut diff = (target_yaw - self.yaw + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            if diff < -std::f32::consts::PI {
                diff += std::f32::consts::TAU;
            }
            self.yaw += diff * (1.0 - (-12.0 * dt).exp());
        }

        // Animation de marche.
        let horizontal_speed = Vec2::new(self.velocity.x, self.velocity.z).length();
        let target_amount = (horizontal_speed / WALK_SPEED).clamp(0.0, 1.4);
        self.move_amount += (target_amount - self.move_amount) * (1.0 - (-10.0 * dt).exp());
        if self.on_ground && horizontal_speed > 0.3 {
            self.walk_phase += horizontal_speed * dt * 2.1;
        }

        // Survie : la faim baisse avec le temps et la course ; l'énergie suit l'effort.
        // Dans l'eau, la nage consomme un peu d'énergie sans régénération.
        if lock {
            if self.in_water {
                self.survival.update_swimming(dt, &mut self.health);
            } else {
                self.survival.update(dt, sprinting, &mut self.health);
            }
        }

        // Sécurité : chute hors du monde.
        if self.position.y < -24.0 {
            self.respawn(self.spawn);
        }
    }

    /// Applique des dégâts avec recul. Renvoie faux si le coup est ignoré (invulnérabilité).
    pub fn take_damage(&mut self, amount: f32, from: Vec3) -> bool {
        if self.invulnerable > 0.0 || self.is_dead() {
            return false;
        }
        self.health = (self.health - amount).max(0.0);
        self.invulnerable = 0.9;
        self.hurt_flash = 0.4;
        let away = Vec3::new(self.position.x - from.x, 0.0, self.position.z - from.z);
        let away = away.normalize_or_zero();
        self.velocity.x = away.x * 5.0;
        self.velocity.z = away.z * 5.0;
        if self.on_ground {
            self.velocity.y = 4.2;
            self.on_ground = false;
        }
        true
    }

    /// Ramène le joueur au point de réapparition, en pleine santé.
    pub fn respawn(&mut self, spawn: Vec3) {
        self.position = spawn;
        self.spawn = spawn;
        self.velocity = Vec3::ZERO;
        self.health = MAX_HEALTH;
        self.survival = Survival::new();
        self.invulnerable = 1.5;
        self.hurt_flash = 0.0;
        self.attack_anim = 0.0;
        self.land_anim = 0.0;
        self.head_pitch = 0.0;
        self.in_water = false;
        self.head_in_water = false;
    }
}

/// Vrai si un bloc solide borde horizontalement le joueur (berge ou paroi proche).
fn near_bank(world: &World, feet: Vec3) -> bool {
    let bx = feet.x.floor() as i32;
    let by = feet.y.floor() as i32;
    let bz = feet.z.floor() as i32;
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for dy in [0, 1] {
            if world.is_solid(bx + dx, by + dy, bz + dz) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_engine::core::InputState;
    use glam::IVec3;
    use winit::keyboard::KeyCode;

    fn test_world() -> World {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        world.update_streaming(
            IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32),
            usize::MAX,
        );
        world
    }

    #[test]
    fn player_lands_on_spawn_ground_and_can_walk() {
        let world = test_world();
        let spawn = world.spawn_point();
        let mut player = Player::new(spawn + Vec3::new(0.0, 2.0, 0.0));
        let mut input = InputState::new();

        // Chute initiale.
        for _ in 0..120 {
            player.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        assert!(player.on_ground, "le joueur doit atterrir");
        let ground_y = world.generator().height_at(8, 8) as f32 + 1.0;
        assert!(
            (player.position.y - ground_y).abs() < 0.05,
            "y = {}",
            player.position.y
        );

        // Avance vers -Z (lacet caméra = 0).
        let start_z = player.position.z;
        input.set_key(KeyCode::KeyW, true);
        for _ in 0..60 {
            player.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        assert!(
            player.position.z < start_z - 2.0,
            "z = {}",
            player.position.z
        );
        assert!(player.move_amount > 0.5);
        assert!(player.attack_damage() > 0.0);
    }

    #[test]
    fn player_sprints_faster_than_walking() {
        let world = test_world();
        let spawn = world.spawn_point();

        let mut walker = Player::new(spawn);
        let mut sprinter = Player::new(spawn);
        let mut input = InputState::new();
        input.set_key(KeyCode::KeyW, true);
        // Courte durée : sur le terrain v0.3, une pente ou un arbre peut bloquer la course
        // au-delà de la clairière de spawn.
        for _ in 0..30 {
            walker.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        input.set_key(KeyCode::ShiftLeft, true);
        for _ in 0..30 {
            sprinter.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        let walk_speed = Vec2::new(walker.velocity.x, walker.velocity.z).length();
        let sprint_speed = Vec2::new(sprinter.velocity.x, sprinter.velocity.z).length();
        assert!(
            sprint_speed > walk_speed + 0.5,
            "{sprint_speed} vs {walk_speed}"
        );
    }

    #[test]
    fn jump_leaves_the_ground_and_input_lock_blocks_orders() {
        let world = test_world();
        let spawn = world.spawn_point();
        let mut player = Player::new(spawn);
        let mut input = InputState::new();
        for _ in 0..60 {
            player.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        assert!(player.on_ground);
        input.set_key(KeyCode::Space, true);
        player.update(1.0 / 60.0, &input, true, 0.0, &world);
        assert!(player.velocity.y > 5.0, "saut immédiat");
        input.end_frame();
        for _ in 0..120 {
            player.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        assert!(player.on_ground, "le joueur doit retomber");

        // Verrouillé : aucune impulsion.
        input.set_key(KeyCode::KeyW, true);
        let position = player.position;
        for _ in 0..30 {
            player.update(1.0 / 60.0, &input, false, 0.0, &world);
        }
        assert!((player.position.x - position.x).abs() < 1e-4);
        assert!((player.position.z - position.z).abs() < 1e-4);
    }

    #[test]
    fn damage_respects_invulnerability_and_respawn_restores_health() {
        let spawn = Vec3::new(8.5, 40.0, 8.5);
        let mut player = Player::new(spawn);
        assert!(player.take_damage(4.0, spawn + Vec3::new(1.0, 0.0, 0.0)));
        assert!(
            !player.take_damage(4.0, spawn),
            "invulnérable juste après un coup"
        );
        assert_eq!(player.health, 6.0);
        assert!(player.take_damage(100.0, spawn + Vec3::new(0.0, 0.0, 1.0)) == false);
        player.invulnerable = 0.0;
        assert!(player.take_damage(100.0, spawn + Vec3::new(0.0, 0.0, 1.0)));
        assert!(player.is_dead());
        player.respawn(spawn);
        assert_eq!(player.health, MAX_HEALTH);
        assert!(!player.is_dead());
    }

    #[test]
    fn from_save_rejects_non_finite_values_and_clamps_health_and_inventory() {
        let mut save = Player::new(Vec3::new(4.0, 30.0, 4.0)).to_save();
        save.position = [f32::NAN, f32::INFINITY, 3.0];
        save.spawn = [0.0, f32::NEG_INFINITY, 0.0];
        save.yaw = f32::NAN;
        save.health = 999.0;
        save.hunger = 999.0;
        save.energy = -4.0;
        save.selected = 40;
        save.inventory
            .set_slot(0, Some(crate::inventory::ItemStack::new(ItemId::Dirt, 500)));
        save.inventory.set_slot(
            1,
            Some(crate::inventory::ItemStack::new(ItemId::StoneAxe, 9)),
        );
        let player = Player::from_save(save);
        assert!(player.position.is_finite());
        assert!(player.spawn.is_finite());
        assert_eq!(player.position, Vec3::ZERO);
        assert_eq!(player.spawn, Vec3::ZERO);
        assert_eq!(player.yaw, 0.0);
        assert_eq!(player.health, MAX_HEALTH);
        assert_eq!(player.survival.hunger, crate::survival::MAX_HUNGER);
        assert_eq!(player.survival.energy, 0.0);
        assert_eq!(player.selected, crate::inventory::HOTBAR_SIZE - 1);
        assert_eq!(
            player.inventory.count_item(ItemId::Dirt),
            crate::inventory::MAX_STACK
        );
        assert_eq!(player.inventory.count_item(ItemId::StoneAxe), 1);

        // Santé négative ou non finie : bornée ou valeur par défaut.
        let mut save = Player::new(Vec3::new(4.0, 30.0, 4.0)).to_save();
        save.health = -4.0;
        assert_eq!(Player::from_save(save.clone()).health, 0.0);
        save.health = f32::NAN;
        assert_eq!(Player::from_save(save).health, MAX_HEALTH);
    }

    #[test]
    fn save_round_trip_preserves_position_and_inventory() {
        let mut player = Player::new(Vec3::new(1.0, 2.0, 3.0));
        player.position = Vec3::new(4.5, 30.0, -2.5);
        player.selected = 3;
        player.health = 7.5;
        player.survival = Survival::from_values(42.0, 18.5);
        player.inventory.add_item(ItemId::Planks, 10);
        player.inventory.add_item(ItemId::StoneAxe, 1);
        let save = player.to_save();
        let json = serde_json::to_vec(&save).unwrap();
        let parsed: PlayerSave = serde_json::from_slice(&json).unwrap();
        let restored = Player::from_save(parsed);
        assert_eq!(restored.position, player.position);
        assert_eq!(restored.selected, 3);
        assert_eq!(restored.health, 7.5);
        assert_eq!(restored.survival.hunger, 42.0);
        assert_eq!(restored.survival.energy, 18.5);
        assert_eq!(restored.inventory.count_item(ItemId::Planks), 10);
        assert_eq!(restored.inventory.count_item(ItemId::StoneAxe), 1);
    }

    #[test]
    fn experience_is_saved_gained_and_kept_after_respawn() {
        let mut player = Player::new(Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(player.experience.level(), 1);
        assert_eq!(player.add_xp(30), 1);
        assert_eq!(player.experience.xp, 30);
        assert_eq!(player.experience.level(), 2);
        let save = player.to_save();
        let json = serde_json::to_vec(&save).unwrap();
        let parsed: PlayerSave = serde_json::from_slice(&json).unwrap();
        assert_eq!(Player::from_save(parsed).experience, player.experience);

        // Ancienne sauvegarde sans champ `experience` : 0 XP.
        let mut value = serde_json::to_value(save).unwrap();
        assert!(
            value
                .as_object_mut()
                .unwrap()
                .remove("experience")
                .is_some()
        );
        let old: PlayerSave = serde_json::from_value(value).unwrap();
        assert_eq!(Player::from_save(old).experience, Experience::default());

        // Une valeurs aberrante est bornée ; la réapparition garde l'expérience.
        let mut dirty = player.to_save();
        dirty.experience.xp = u64::MAX;
        assert_eq!(
            Player::from_save(dirty).experience.xp,
            crate::progression::MAX_XP
        );
        player.respawn(Vec3::ZERO);
        assert_eq!(player.experience.xp, 30);
    }

    #[test]
    fn old_save_without_survival_uses_full_hunger_and_energy() {
        let mut player = Player::new(Vec3::new(1.0, 2.0, 3.0));
        player.health = 8.0;
        player.inventory.add_item(ItemId::Planks, 3);
        let mut value = serde_json::to_value(player.to_save()).unwrap();
        let object = value.as_object_mut().unwrap();
        assert!(object.remove("hunger").is_some());
        assert!(object.remove("energy").is_some());
        let save: PlayerSave = serde_json::from_value(value).unwrap();
        let restored = Player::from_save(save);
        assert_eq!(restored.health, 8.0);
        assert_eq!(restored.inventory.count_item(ItemId::Planks), 3);
        assert_eq!(restored.survival.hunger, crate::survival::MAX_HUNGER);
        assert_eq!(restored.survival.energy, crate::survival::MAX_ENERGY);
    }

    #[test]
    fn sprint_stops_when_energy_runs_out() {
        let world = test_world();
        let spawn = world.spawn_point();
        let mut player = Player::new(spawn);
        player.survival = Survival::from_values(100.0, 20.0);
        let mut input = InputState::new();
        input.set_key(KeyCode::KeyW, true);
        input.set_key(KeyCode::ShiftLeft, true);
        for _ in 0..30 {
            player.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        let sprint_speed = Vec2::new(player.velocity.x, player.velocity.z).length();
        assert!(
            sprint_speed > WALK_SPEED + 1.0,
            "vitesse de course : {sprint_speed}"
        );
        assert!(player.survival.energy < 20.0);
        // Continue jusqu'à l'épuisement complet.
        let mut emptied = false;
        for _ in 0..600 {
            player.update(1.0 / 60.0, &input, true, 0.0, &world);
            if player.survival.energy <= 0.0 {
                emptied = true;
                break;
            }
        }
        assert!(emptied, "l'énergie doit finir par s'épuiser");
        assert!(!player.survival.allows_sprint());
        // Après l'épuisement, le joueur ralentit au pas.
        for _ in 0..30 {
            player.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        let walk_speed = Vec2::new(player.velocity.x, player.velocity.z).length();
        assert!(
            walk_speed < SPRINT_SPEED - 0.5,
            "le joueur ne doit plus courir : {walk_speed}"
        );
    }

    #[test]
    fn tools_speed_up_mining_and_sword_adds_damage() {
        let mut player = Player::new(Vec3::ZERO);
        let bare_stone = player.mining_time_for(Block::Stone);
        let bare_log = player.mining_time_for(Block::Log);
        let sword_damage = player.attack_damage();
        player.inventory.set_slot(
            0,
            Some(crate::inventory::ItemStack::new(ItemId::StonePickaxe, 1)),
        );
        player.inventory.set_slot(
            1,
            Some(crate::inventory::ItemStack::new(ItemId::StoneAxe, 1)),
        );
        player.inventory.set_slot(
            2,
            Some(crate::inventory::ItemStack::new(ItemId::StoneSword, 1)),
        );
        player.selected = 0;
        assert!(player.mining_time_for(Block::Stone) < bare_stone);
        assert!(player.mining_time_for(Block::Stone) <= player.mining_time_for(Block::Dirt) * 1.5);
        player.selected = 1;
        assert!(player.mining_time_for(Block::Log) < bare_log);
        player.selected = 2;
        assert!(player.attack_damage() > sword_damage);
        assert!(player.mining_time_for(Block::Bedrock).is_infinite());
        assert!(player.mining_time_for(Block::Water).is_infinite());
    }

    #[test]
    fn ores_have_slow_mining_times_sped_up_by_the_pickaxe() {
        let mut player = Player::new(Vec3::ZERO);
        assert!((player.mining_time_for(Block::CoalOre) - 1.4).abs() < 1e-5);
        assert!((player.mining_time_for(Block::IronOre) - 1.4).abs() < 1e-5);
        assert!((player.mining_time_for(Block::CopperOre) - 1.4).abs() < 1e-5);
        assert!((player.mining_time_for(Block::GoldOre) - 1.8).abs() < 1e-5);
        let bare_coal = player.mining_time_for(Block::CoalOre);
        let bare_gold = player.mining_time_for(Block::GoldOre);
        player.inventory.set_slot(
            0,
            Some(crate::inventory::ItemStack::new(ItemId::StonePickaxe, 1)),
        );
        player.selected = 0;
        assert!((player.mining_time_for(Block::CoalOre) - bare_coal * 0.45).abs() < 1e-5);
        assert!((player.mining_time_for(Block::IronOre) - bare_coal * 0.45).abs() < 1e-5);
        assert!((player.mining_time_for(Block::CopperOre) - bare_coal * 0.45).abs() < 1e-5);
        assert!((player.mining_time_for(Block::GoldOre) - bare_gold * 0.45).abs() < 1e-5);
        assert!(player.mining_time_for(Block::GoldOre) > player.mining_time_for(Block::CoalOre));
    }

    /// Monde de test avec une piscine de 5×5 blocs et une berge d'un bloc au-dessus du fond.
    /// Renvoie le monde et la hauteur `h` du sol d'origine (berge : bloc solide en `y = h`).
    fn test_water_world() -> (World, i32) {
        let mut world = test_world();
        let h = world.generator().height_at(8, 8);
        for x in 3..=9 {
            for z in 1..=7 {
                for y in (h + 1)..=(h + 4) {
                    world.set_block(x, y, z, Block::Air.id());
                }
                world.set_block(x, h, z, Block::Stone.id());
            }
        }
        for x in 4..=8 {
            for z in 2..=6 {
                world.set_block(x, h - 3, z, Block::Stone.id());
                for y in (h - 2)..=h {
                    world.set_block(x, y, z, Block::Water.id());
                }
            }
        }
        (world, h)
    }

    #[test]
    fn player_detects_water_and_swims_with_reduced_gravity() {
        let (world, h) = test_water_world();
        let mut input = InputState::new();

        // Immersion : les drapeaux d'eau sont déduits de la boîte du joueur.
        let mut player = Player::new(Vec3::new(6.5, h as f32 - 2.0, 4.5));
        player.update(1.0 / 60.0, &input, true, 0.0, &world);
        assert!(player.in_water, "le joueur devrait être dans l'eau");
        assert!(player.head_in_water, "la tête est sous la surface");

        // Gravité réduite : une trame de chute libre dans l'eau.
        let mut falling = Player::new(Vec3::new(6.5, h as f32 - 0.5, 4.5));
        falling.update(1.0 / 60.0, &input, true, 0.0, &world);
        assert!(
            (falling.velocity.y - (-SWIM_GRAVITY / 60.0)).abs() < 0.05,
            "gravité dans l'eau : {}",
            falling.velocity.y
        );
        for _ in 0..120 {
            falling.update(1.0 / 60.0, &input, true, 0.0, &world);
            assert!(
                falling.velocity.y >= -SWIM_TERMINAL_SPEED - 0.01,
                "vitesse de chute dans l'eau : {}",
                falling.velocity.y
            );
        }

        // Espace maintenu : remontée régulière et petite dépense d'énergie.
        let start_y = player.position.y;
        input.set_key(KeyCode::Space, true);
        for _ in 0..20 {
            player.update(1.0 / 60.0, &input, true, 0.0, &world);
        }
        assert!(player.in_water);
        assert!(
            player.position.y > start_y + 0.8,
            "le joueur devrait remonter : {} -> {}",
            start_y,
            player.position.y
        );
        assert!((player.velocity.y - SWIM_RISE_SPEED).abs() < 0.01);
        assert!(
            player.survival.energy < 100.0,
            "la nage consomme de l'énergie"
        );

        // Vitesse horizontale réduite et course impossible dans l'eau.
        let mut swimmer = Player::new(Vec3::new(6.5, h as f32 - 1.0, 4.5));
        let mut moving = InputState::new();
        moving.set_key(KeyCode::KeyW, true);
        moving.set_key(KeyCode::ShiftLeft, true);
        for _ in 0..30 {
            swimmer.update(1.0 / 60.0, &moving, true, 0.0, &world);
        }
        let speed = Vec2::new(swimmer.velocity.x, swimmer.velocity.z).length();
        assert!(
            (speed - SWIM_SPEED).abs() < 0.25,
            "vitesse de nage : {speed}"
        );
        assert!(speed < WALK_SPEED);
        assert!(speed < SPRINT_SPEED - 1.0);
        assert!(swimmer.in_water);
        assert!(swimmer.survival.energy < 100.0);
    }

    #[test]
    fn player_in_water_cannot_walk_through_solid_bank() {
        let (world, h) = test_water_world();
        let mut player = Player::new(Vec3::new(4.35, h as f32 - 2.0, 4.5));
        let mut input = InputState::new();
        input.set_key(KeyCode::KeyW, true);
        // Lacet -PI/2 : avance vers -X, droit sur la berge (bloc solide x = 3).
        for _ in 0..120 {
            player.update(
                1.0 / 60.0,
                &input,
                true,
                -std::f32::consts::FRAC_PI_2,
                &world,
            );
        }
        assert!(player.in_water);
        assert!(
            player.position.x >= 4.0 + PLAYER_HALF_WIDTH - 0.02,
            "le joueur a traversé la berge : x = {}",
            player.position.x
        );
    }

    #[test]
    fn player_can_climb_out_of_water_onto_bank_with_space() {
        let (world, h) = test_water_world();
        let mut player = Player::new(Vec3::new(4.35, h as f32 - 2.0, 4.5));
        let mut input = InputState::new();
        input.set_key(KeyCode::KeyW, true);
        input.set_key(KeyCode::Space, true);
        let yaw = -std::f32::consts::FRAC_PI_2;
        let mut climbed = false;
        for _ in 0..360 {
            player.update(1.0 / 60.0, &input, true, yaw, &world);
            if !player.in_water
                && player.on_ground
                && player.position.y >= h as f32 + 0.95
                && player.position.x < 4.0
            {
                climbed = true;
                break;
            }
        }
        assert!(
            climbed,
            "le joueur doit sortir sur la berge : pos = {:?}, in_water = {}",
            player.position, player.in_water
        );
        assert!(!player.in_water);
        assert!(!player.head_in_water);
    }
}
