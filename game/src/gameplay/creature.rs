//! Créatures originales : le Sylvain (paisible, fuit) et le Roncier (hostile, poursuit et attaque).

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use astral_engine::core::rng::Rng;
use astral_engine::physics::{self, Aabb};
use astral_engine::voxel::block::Block;
use astral_engine::voxel::chunk::ChunkPos;
use astral_engine::world::{WORLD_HEIGHT, World};

use crate::inventory::ItemId;

const GRAVITY: f32 = 24.0;
const TERMINAL_SPEED: f32 = 48.0;
/// Accélération de flottaison dans l'eau (compense la gravité et fait remonter).
const WATER_BUOYANCY: f32 = 34.0;
/// Vitesse de remontée maximale d'une créature dans l'eau (blocs/s).
const WATER_RISE_SPEED: f32 = 2.5;
/// Vitesse de chute maximale d'une créature dans l'eau (blocs/s).
const WATER_TERMINAL_SPEED: f32 = 3.0;

/// Durée de repousse de la laine d'un Sylvain tondu (secondes).
pub const WOOL_REGROW_SECONDS: f32 = 120.0;
/// Durée pendant laquelle un Sylvain nourri reste disposé à se reproduire (secondes).
pub const FED_DURATION: f32 = 120.0;
/// Délai avant qu'un Sylvain puisse à nouveau se reproduire (secondes).
pub const BREED_COOLDOWN_SECONDS: f32 = 180.0;
/// Distance horizontale maximale entre deux Sylvains nourris pour se reproduire (blocs).
pub const BREED_RADIUS: f32 = 4.5;
/// Durée de croissance d'un petit Sylvain avant l'âge adulte (secondes).
pub const YOUNG_GROWTH_SECONDS: f32 = 180.0;
/// Taille d'un petit Sylvain par rapport à un adulte.
pub const YOUNG_SCALE: f32 = 0.55;
/// Probabilité d'apparition d'un Roncier à chaque tentative, de jour et de nuit.
pub const DAY_RONCIER_CHANCE: f32 = 0.05;
pub const NIGHT_RONCIER_CHANCE: f32 = 0.9;

/// Espèces de créatures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreatureKind {
    /// Herbivore craintif des clairières : s'éloigne des joueurs trop pressants.
    Sylvain,
    /// Rôdeur épineux qui chasse les joueurs à portée de vue.
    Roncier,
}

impl CreatureKind {
    pub const fn display_name(self) -> &'static str {
        match self {
            CreatureKind::Sylvain => "Sylvain",
            CreatureKind::Roncier => "Roncier",
        }
    }

    pub const fn max_health(self) -> f32 {
        match self {
            CreatureKind::Sylvain => 8.0,
            CreatureKind::Roncier => 12.0,
        }
    }

    pub const fn walk_speed(self) -> f32 {
        match self {
            CreatureKind::Sylvain => 1.5,
            CreatureKind::Roncier => 2.0,
        }
    }

    /// Vitesse de fuite (Sylvain) ou de poursuite (Roncier).
    pub const fn run_speed(self) -> f32 {
        match self {
            CreatureKind::Sylvain => 4.6,
            CreatureKind::Roncier => 3.4,
        }
    }

    pub const fn half_width(self) -> f32 {
        match self {
            CreatureKind::Sylvain => 0.38,
            CreatureKind::Roncier => 0.42,
        }
    }

    pub const fn height(self) -> f32 {
        match self {
            CreatureKind::Sylvain => 1.30,
            CreatureKind::Roncier => 1.55,
        }
    }

    pub const fn hostile(self) -> bool {
        matches!(self, CreatureKind::Roncier)
    }

    pub const fn attack_damage(self) -> f32 {
        match self {
            CreatureKind::Sylvain => 0.0,
            CreatureKind::Roncier => 2.0,
        }
    }

    pub const fn attack_range(self) -> f32 {
        match self {
            CreatureKind::Sylvain => 0.0,
            CreatureKind::Roncier => 1.7,
        }
    }

    /// Distance à laquelle la créature hostile repère le joueur.
    pub const fn sight_range(self) -> f32 {
        match self {
            CreatureKind::Sylvain => 0.0,
            CreatureKind::Roncier => 15.0,
        }
    }

    /// Objets lâchés à la mort.
    pub const fn drops(self) -> &'static [(ItemId, u32)] {
        match self {
            CreatureKind::Sylvain => &[(ItemId::SylvainWool, 1)],
            CreatureKind::Roncier => &[(ItemId::ThornShard, 1), (ItemId::RawMeat, 1)],
        }
    }

    /// Expérience gagnée en tuant cette créature (v0.4.0).
    pub const fn xp_reward(self) -> u64 {
        match self {
            CreatureKind::Sylvain => 2,
            CreatureKind::Roncier => 6,
        }
    }
}

/// Attaque portée par une créature à une trame donnée.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackEvent {
    pub damage: f32,
    pub from: Vec3,
}

/// État sauvegardé d'une créature (dans `player.json`, avec le joueur).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatureSave {
    pub id: u32,
    pub kind: CreatureKind,
    pub position: [f32; 3],
    pub yaw: f32,
    pub health: f32,
    /// Temps de repousse de la laine restant (0 = laine prête). Absent des anciennes sauvegardes.
    #[serde(default)]
    pub wool_timer: f32,
    /// Temps restant de satiété après avoir été nourri (0 = non nourri).
    #[serde(default)]
    pub fed_timer: f32,
    /// Délai restant avant une nouvelle reproduction.
    #[serde(default)]
    pub breed_cooldown: f32,
    /// Vrai pour un petit Sylvain qui n'a pas encore grandi.
    #[serde(default)]
    pub young: bool,
    /// Temps de croissance restant (secondes) pour un petit Sylvain.
    #[serde(default)]
    pub growth_timer: f32,
}

/// Borne un minuteur relu d'une sauvegarde : valeur non finie → 0, sinon bornée à `[0, max]`.
fn sanitize_timer(value: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, max)
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AiState {
    Wander,
    Flee,
    Chase,
}

/// Une créature vivante dans le monde.
#[derive(Debug, Clone)]
pub struct Creature {
    pub id: u32,
    pub kind: CreatureKind,
    /// Position des pieds.
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub health: f32,
    pub on_ground: bool,
    pub walk_phase: f32,
    pub move_amount: f32,
    pub hurt_flash: f32,
    /// Animation d'attaque (1 = frappe, décroît vers 0).
    pub attack_anim: f32,
    /// Temps de repousse de la laine restant (0 = laine prête).
    pub wool_timer: f32,
    /// Temps restant de satiété après avoir été nourri (0 = non nourri).
    pub fed_timer: f32,
    /// Délai restant avant une nouvelle reproduction.
    pub breed_cooldown: f32,
    /// Vrai si c'est un petit qui grandit encore.
    pub young: bool,
    /// Temps de croissance restant avant l'âge adulte.
    pub growth_timer: f32,
    state: AiState,
    state_timer: f32,
    wander_dir: Vec3,
    attack_cooldown: f32,
}

impl Creature {
    pub fn new(id: u32, kind: CreatureKind, position: Vec3, rng: &mut Rng) -> Self {
        Self {
            id,
            kind,
            position,
            velocity: Vec3::ZERO,
            yaw: rng.range(0.0, std::f32::consts::TAU),
            health: kind.max_health(),
            on_ground: false,
            walk_phase: rng.range(0.0, std::f32::consts::TAU),
            move_amount: 0.0,
            hurt_flash: 0.0,
            attack_anim: 0.0,
            wool_timer: 0.0,
            fed_timer: 0.0,
            breed_cooldown: 0.0,
            young: false,
            growth_timer: 0.0,
            state: AiState::Wander,
            state_timer: rng.range(0.3, 2.0),
            wander_dir: Vec3::ZERO,
            attack_cooldown: 0.0,
        }
    }

    /// Crée un petit Sylvain, plus petit et incapable de se reproduire avant l'âge adulte.
    pub fn new_young(id: u32, position: Vec3, rng: &mut Rng) -> Self {
        let mut creature = Self::new(id, CreatureKind::Sylvain, position, rng);
        creature.young = true;
        creature.growth_timer = YOUNG_GROWTH_SECONDS;
        creature
    }

    /// Échelle du modèle et de la boîte de collision (petit ou adulte).
    pub fn size_scale(&self) -> f32 {
        if self.young { YOUNG_SCALE } else { 1.0 }
    }

    pub fn half_width(&self) -> f32 {
        self.kind.half_width() * self.size_scale()
    }

    pub fn height(&self) -> f32 {
        self.kind.height() * self.size_scale()
    }

    pub fn aabb(&self) -> Aabb {
        Aabb::from_feet(self.position, self.half_width(), self.height())
    }

    pub fn is_dead(&self) -> bool {
        self.health <= 0.0
    }

    /// Vrai si un Sylvain adulte porte une laine prête à être tondue.
    pub fn can_be_sheared(&self) -> bool {
        self.kind == CreatureKind::Sylvain
            && !self.young
            && !self.is_dead()
            && self.wool_timer <= 0.0
    }

    /// Tond un Sylvain : la laine repousse après [`WOOL_REGROW_SECONDS`]. Renvoie faux si
    /// l'animal n'a pas de laine prête (petit, Roncier, laine en repousse ou mort).
    pub fn shear(&mut self) -> bool {
        if !self.can_be_sheared() {
            return false;
        }
        self.wool_timer = WOOL_REGROW_SECONDS;
        true
    }

    /// Nourrit un Sylvain : il reste disposé à se reproduire pendant [`FED_DURATION`].
    /// Renvoie faux s'il est déjà nourri, si c'est un Roncier ou s'il est mort.
    pub fn feed(&mut self) -> bool {
        if self.kind != CreatureKind::Sylvain || self.is_dead() || self.is_fed() {
            return false;
        }
        self.fed_timer = FED_DURATION;
        if self.state == AiState::Flee {
            self.state = AiState::Wander;
            self.state_timer = 0.0;
        }
        true
    }

    /// Vrai si le Sylvain vient d'être nourri et attend un partenaire.
    pub fn is_fed(&self) -> bool {
        self.fed_timer > 0.0
    }

    /// Distance horizontale (plan XZ) à un point.
    pub fn horizontal_distance_to(&self, point: Vec3) -> f32 {
        Vec2::new(self.position.x - point.x, self.position.z - point.z).length()
    }

    /// Effraie un Sylvain : il fuit dans la direction opposée à `from`.
    pub fn startle(&mut self, from: Vec3) {
        if self.kind != CreatureKind::Sylvain || self.is_dead() {
            return;
        }
        self.state = AiState::Flee;
        self.state_timer = 3.6;
        let away = Vec3::new(self.position.x - from.x, 0.0, self.position.z - from.z);
        self.wander_dir = away.normalize_or_zero();
    }

    /// Inflige des dégâts avec recul. Renvoie vrai si la créature meurt.
    pub fn take_damage(&mut self, amount: f32, from: Vec3) -> bool {
        if self.is_dead() {
            return true;
        }
        self.health -= amount;
        self.hurt_flash = 0.35;
        let away = Vec3::new(self.position.x - from.x, 0.0, self.position.z - from.z);
        let away = away.normalize_or_zero();
        self.velocity.x = away.x * 6.0;
        self.velocity.z = away.z * 6.0;
        self.velocity.y = 3.8;
        self.on_ground = false;
        if self.kind == CreatureKind::Sylvain {
            self.startle(from);
        }
        self.is_dead()
    }

    /// Met à jour l'IA, la physique et l'animation. Renvoie une attaque éventuelle.
    pub fn update(
        &mut self,
        dt: f32,
        world: &World,
        player_pos: Vec3,
        player_move: f32,
        player_alive: bool,
        rng: &mut Rng,
    ) -> Option<AttackEvent> {
        let dt = dt.max(0.0);
        self.hurt_flash = (self.hurt_flash - dt).max(0.0);
        self.attack_anim = (self.attack_anim - dt * 4.0).max(0.0);
        self.attack_cooldown = (self.attack_cooldown - dt).max(0.0);
        self.wool_timer = (self.wool_timer - dt).max(0.0);
        self.fed_timer = (self.fed_timer - dt).max(0.0);
        self.breed_cooldown = (self.breed_cooldown - dt).max(0.0);
        if self.young {
            self.growth_timer = (self.growth_timer - dt).max(0.0);
            if self.growth_timer <= 0.0 {
                self.young = false;
            }
        }
        let in_water = body_in_water(world, self.position, self.half_width(), self.height());
        let player_in_water = player_is_in_water(world, player_pos);

        let to_player = Vec3::new(
            player_pos.x - self.position.x,
            0.0,
            player_pos.z - self.position.z,
        );
        let distance = to_player.length();
        let dir_to_player = to_player.normalize_or_zero();
        // Ligne de vue : des yeux de la créature vers la poitrine du joueur.
        let eye = self.position + Vec3::new(0.0, self.height() * 0.8, 0.0);
        let target = player_pos + Vec3::new(0.0, 1.0, 0.0);

        // Transitions d'état.
        match self.kind {
            CreatureKind::Roncier => {
                // Le Roncier ne repère le joueur que s'il le voit (aucun mur entre eux).
                let sees_player = player_alive
                    && !player_in_water
                    && distance <= self.kind.sight_range()
                    && has_line_of_sight(world, eye, target);
                if sees_player {
                    self.state = AiState::Chase;
                } else if self.state == AiState::Chase {
                    self.state = AiState::Wander;
                    self.state_timer = 0.0;
                }
            }
            CreatureKind::Sylvain => {
                if self.state == AiState::Flee {
                    self.state_timer -= dt;
                    if self.state_timer <= 0.0 {
                        self.state = AiState::Wander;
                        self.state_timer = 0.0;
                    }
                } else if player_alive && distance < 3.6 && player_move > 0.85 {
                    self.startle(player_pos);
                }
            }
        }

        // Direction et vitesse souhaitées.
        let mut desired: Vec3;
        let mut speed: f32;
        let mut attack = None;
        match self.state {
            AiState::Wander => {
                self.state_timer -= dt;
                if self.state_timer <= 0.0 {
                    if rng.chance(0.35) {
                        self.wander_dir = Vec3::ZERO;
                        self.state_timer = rng.range(1.2, 3.0);
                    } else {
                        // Ne choisit pas une direction qui mène dans une colonne d'eau.
                        let mut chosen = Vec3::ZERO;
                        for _ in 0..8 {
                            let angle = rng.range(0.0, std::f32::consts::TAU);
                            let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
                            let ahead = self.position + dir * 1.6;
                            if !ahead_is_water(world, ahead) {
                                chosen = dir;
                                break;
                            }
                        }
                        self.wander_dir = chosen;
                        self.state_timer = rng.range(2.0, 4.5);
                    }
                    // Ne s'éloigne pas trop du joueur (et reste dans les chunks chargés).
                    if distance > 26.0 && self.wander_dir.dot(dir_to_player) < 0.0 {
                        self.wander_dir = dir_to_player;
                    }
                }
                desired = self.wander_dir;
                speed = self.kind.walk_speed();
            }
            AiState::Flee => {
                desired = -dir_to_player;
                speed = self.kind.run_speed();
            }
            AiState::Chase => {
                desired = dir_to_player;
                speed = self.kind.run_speed();
                // Frappe uniquement à portée, à la même altitude et avec une ligne de vue dégagée.
                let can_reach = player_alive
                    && distance <= self.kind.attack_range()
                    && (player_pos.y - self.position.y).abs() <= 1.6
                    && has_line_of_sight(world, eye, target);
                if can_reach {
                    if self.attack_cooldown <= 0.0 {
                        self.attack_cooldown = 1.25;
                        self.attack_anim = 1.0;
                        attack = Some(AttackEvent {
                            damage: self.kind.attack_damage(),
                            from: self.position,
                        });
                    }
                    speed *= 0.25;
                }
            }
        }

        // Dans l'eau : retour vers la terre ferme la plus proche ; sur terre, l'errance évite
        // les colonnes d'eau.
        if in_water {
            desired = land_direction(world, self.position).unwrap_or(Vec3::ZERO);
            speed = if desired.length_squared() > 0.0 {
                self.kind.walk_speed()
            } else {
                0.0
            };
        } else if self.state == AiState::Wander && desired.length_squared() > 0.01 {
            let ahead = self.position + desired * 0.9;
            if ahead_is_water(world, ahead) {
                self.wander_dir = Vec3::ZERO;
                self.state_timer = 0.0;
                desired = Vec3::ZERO;
                speed = 0.0;
            }
        }

        // Accélération horizontale.
        let target = desired * speed;
        let blend = 1.0 - (-10.0 * dt).exp();
        self.velocity.x += (target.x - self.velocity.x) * blend;
        self.velocity.z += (target.z - self.velocity.z) * blend;
        if in_water {
            // Poussée de flottaison : la créature remonte et se maintient à la surface.
            self.velocity.y = (self.velocity.y + WATER_BUOYANCY * dt)
                .clamp(-WATER_TERMINAL_SPEED, WATER_RISE_SPEED);
        } else {
            self.velocity.y = (self.velocity.y - GRAVITY * dt).max(-TERMINAL_SPEED);
        }

        // Saut par-dessus un obstacle lorsqu'elle avance.
        if self.on_ground && desired.length_squared() > 0.01 && speed > 0.0 {
            let probe = Aabb::from_feet(
                self.position + desired * 0.75,
                self.half_width(),
                self.height(),
            );
            if physics::collides(&probe, &|x, y, z| world.is_solid(x, y, z)) {
                self.velocity.y = 7.6;
                self.on_ground = false;
            }
        }

        let solid = |x: i32, y: i32, z: i32| world.is_solid(x, y, z);
        let result = physics::move_body(
            self.position,
            self.velocity,
            dt,
            self.half_width(),
            self.height(),
            &solid,
        );
        self.position = result.feet;
        self.velocity = result.velocity;
        self.on_ground = result.on_ground;

        // Orientation et animation de marche.
        let horizontal_speed = Vec2::new(self.velocity.x, self.velocity.z).length();
        if horizontal_speed > 0.2 {
            let target_yaw = self.velocity.x.atan2(-self.velocity.z);
            let diff = (target_yaw - self.yaw + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.yaw += diff * (1.0 - (-10.0 * dt).exp());
        }
        let target_amount = (horizontal_speed / self.kind.walk_speed().max(0.1)).clamp(0.0, 1.3);
        self.move_amount += (target_amount - self.move_amount) * (1.0 - (-8.0 * dt).exp());
        if self.on_ground && horizontal_speed > 0.2 {
            self.walk_phase += horizontal_speed * dt * 2.6;
        }

        attack
    }
}

/// Événements d'une trame de créatures.
#[derive(Debug, Default)]
pub struct CreatureEvents {
    /// Attaques portées au joueur pendant la trame.
    pub attacks: Vec<AttackEvent>,
    /// Positions des petits Sylvains nés pendant la trame.
    pub births: Vec<Vec3>,
}

/// Gestion des créatures : mise à jour, apparitions autour du joueur, combat, élevage.
pub struct Creatures {
    list: Vec<Creature>,
    next_id: u32,
    spawn_timer: f32,
    rng: Rng,
}

/// Nombre maximal de Sylvains et de Ronciers simultanés.
pub const MAX_SYLVAINS: usize = 6;
pub const MAX_RONCIERS: usize = 4;

impl Creatures {
    pub fn new(seed: u64) -> Self {
        Self {
            list: Vec::new(),
            next_id: 1,
            spawn_timer: 1.0,
            rng: Rng::new(seed ^ 0xC0FF_EE15_EED0),
        }
    }

    pub fn list(&self) -> &[Creature] {
        &self.list
    }

    /// Utilisé par les tests et l'outillage.
    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Utilisé par les tests et l'outillage.
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn count(&self, kind: CreatureKind) -> usize {
        self.list
            .iter()
            .filter(|creature| creature.kind == kind)
            .count()
    }

    /// Photographie des créatures vivantes pour la sauvegarde.
    pub fn to_save(&self) -> Vec<CreatureSave> {
        self.list
            .iter()
            .map(|creature| CreatureSave {
                id: creature.id,
                kind: creature.kind,
                position: creature.position.to_array(),
                yaw: creature.yaw,
                health: creature.health,
                wool_timer: creature.wool_timer,
                fed_timer: creature.fed_timer,
                breed_cooldown: creature.breed_cooldown,
                young: creature.young,
                growth_timer: creature.growth_timer,
            })
            .collect()
    }

    /// Restaure les créatures sauvegardées. Les entrées invalides (position non finie, santé
    /// nulle ou négative) sont ignorées ; la santé est bornée au maximum de l'espèce.
    pub fn from_save(seed: u64, saved: &[CreatureSave]) -> Self {
        let mut creatures = Self::new(seed);
        for save in saved {
            if !save.position.iter().all(|value| value.is_finite())
                || !save.health.is_finite()
                || save.health <= 0.0
            {
                continue;
            }
            let id = save.id.max(1);
            let mut creature = Creature::new(
                id,
                save.kind,
                Vec3::from_array(save.position),
                &mut creatures.rng,
            );
            creature.yaw = if save.yaw.is_finite() { save.yaw } else { 0.0 };
            creature.health = save.health.clamp(0.0, save.kind.max_health());
            creature.wool_timer = sanitize_timer(save.wool_timer, WOOL_REGROW_SECONDS);
            creature.fed_timer = sanitize_timer(save.fed_timer, FED_DURATION);
            creature.breed_cooldown = sanitize_timer(save.breed_cooldown, BREED_COOLDOWN_SECONDS);
            creature.young = save.young && save.kind == CreatureKind::Sylvain;
            creature.growth_timer = if creature.young {
                sanitize_timer(save.growth_timer, YOUNG_GROWTH_SECONDS)
            } else {
                0.0
            };
            creatures.next_id = creatures.next_id.max(id + 1);
            creatures.list.push(creature);
        }
        creatures
    }

    /// Met à jour toutes les créatures, gère l'élevage, les apparitions (Ronciers plus
    /// fréquents la nuit) et renvoie les événements de la trame.
    pub fn update(
        &mut self,
        dt: f32,
        world: &World,
        player_pos: Vec3,
        player_move: f32,
        player_alive: bool,
        night: bool,
    ) -> CreatureEvents {
        let mut events = CreatureEvents::default();
        for creature in self.list.iter_mut() {
            if let Some(attack) = creature.update(
                dt,
                world,
                player_pos,
                player_move,
                player_alive,
                &mut self.rng,
            ) {
                events.attacks.push(attack);
            }
        }

        // Retire les créatures mortes, tombées hors du monde, trop lointaines ou sorties des
        // colonnes chargées (sans chunks, elles tomberaient dans le vide).
        self.list.retain(|creature| {
            if creature.is_dead()
                || creature.position.y <= -12.0
                || creature.horizontal_distance_to(player_pos) >= 72.0
            {
                return false;
            }
            let (chunk, _) = ChunkPos::from_world(
                creature.position.x.floor() as i32,
                creature.position.y.floor() as i32,
                creature.position.z.floor() as i32,
            );
            world.is_chunk_column_loaded(chunk.x, chunk.z)
        });

        // Reproduction : deux Sylvains adultes nourris et proches donnent un petit.
        self.breed(&mut events.births);

        // Apparitions périodiques.
        self.spawn_timer -= dt;
        if self.spawn_timer <= 0.0 {
            self.spawn_timer = 1.6;
            if self.count(CreatureKind::Sylvain) < MAX_SYLVAINS {
                self.try_spawn(world, player_pos, CreatureKind::Sylvain);
            }
            let roncier_chance = if night {
                NIGHT_RONCIER_CHANCE
            } else {
                DAY_RONCIER_CHANCE
            };
            if self.count(CreatureKind::Roncier) < MAX_RONCIERS && self.rng.chance(roncier_chance) {
                self.try_spawn(world, player_pos, CreatureKind::Roncier);
            }
        }
        events
    }

    /// Cherche un couple de Sylvains adultes nourris et proches ; crée un petit au milieu
    /// et remet les parents en attente avant une nouvelle naissance.
    fn breed(&mut self, births: &mut Vec<Vec3>) {
        if self.count(CreatureKind::Sylvain) >= MAX_SYLVAINS {
            return;
        }
        let mut pair = None;
        'search: for (i, a) in self.list.iter().enumerate() {
            if a.kind != CreatureKind::Sylvain || a.young || !a.is_fed() || a.breed_cooldown > 0.0 {
                continue;
            }
            for (j, b) in self.list.iter().enumerate().skip(i + 1) {
                if b.kind != CreatureKind::Sylvain
                    || b.young
                    || !b.is_fed()
                    || b.breed_cooldown > 0.0
                {
                    continue;
                }
                let dx = a.position.x - b.position.x;
                let dz = a.position.z - b.position.z;
                if dx * dx + dz * dz <= BREED_RADIUS * BREED_RADIUS
                    && (a.position.y - b.position.y).abs() <= 1.5
                {
                    pair = Some((i, j));
                    break 'search;
                }
            }
        }
        let Some((i, j)) = pair else {
            return;
        };
        let position = (self.list[i].position + self.list[j].position) * 0.5;
        self.list[i].fed_timer = 0.0;
        self.list[i].breed_cooldown = BREED_COOLDOWN_SECONDS;
        self.list[j].fed_timer = 0.0;
        self.list[j].breed_cooldown = BREED_COOLDOWN_SECONDS;
        let id = self.next_id;
        self.next_id += 1;
        let baby = Creature::new_young(id, position, &mut self.rng);
        self.list.push(baby);
        births.push(position);
    }

    /// Nourrit le Sylvain `index`. Renvoie faux s'il est déjà nourri ou si l'entrée est invalide.
    pub fn feed(&mut self, index: usize) -> bool {
        self.list
            .get_mut(index)
            .is_some_and(|creature| creature.feed())
    }

    /// Tond le Sylvain `index` s'il a de la laine prête.
    pub fn shear(&mut self, index: usize) -> bool {
        self.list
            .get_mut(index)
            .is_some_and(|creature| creature.shear())
    }

    fn try_spawn(&mut self, world: &World, player_pos: Vec3, kind: CreatureKind) {
        for _ in 0..6 {
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let radius = self.rng.range(10.0, 22.0);
            let x = (player_pos.x + angle.cos() * radius).floor() as i32;
            let z = (player_pos.z + angle.sin() * radius).floor() as i32;
            let Some(surface_y) = find_ground(world, x, z) else {
                continue;
            };
            if world.is_water(x, surface_y, z) || world.is_water(x, surface_y + 1, z) {
                continue;
            }
            let ground = world.get_block(x, surface_y - 1, z);
            let on_grass = ground == Block::Grass.id();
            let on_sand = ground == Block::Sand.id();
            if !(on_grass || (on_sand && kind == CreatureKind::Sylvain)) {
                continue;
            }
            let position = Vec3::new(x as f32 + 0.5, surface_y as f32, z as f32 + 0.5);
            if self
                .list
                .iter()
                .any(|creature| creature.position.distance(position) < 2.5)
            {
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            self.list
                .push(Creature::new(id, kind, position, &mut self.rng));
            return;
        }
    }

    /// Ajoute une créature à une position précise (outils et tests).
    #[allow(dead_code)]
    pub fn spawn_at(&mut self, kind: CreatureKind, position: Vec3) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.list
            .push(Creature::new(id, kind, position, &mut self.rng));
        id
    }

    /// Lance un rayon contre les créatures ; renvoie l'indice et la distance du plus proche touché.
    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<(usize, f32)> {
        let dir = direction.normalize_or_zero();
        if dir == Vec3::ZERO {
            return None;
        }
        let mut best: Option<(usize, f32)> = None;
        for (index, creature) in self.list.iter().enumerate() {
            if let Some(distance) = ray_aabb(origin, dir, &creature.aabb(), max_distance) {
                if best.map_or(true, |(_, best_distance)| distance < best_distance) {
                    best = Some((index, distance));
                }
            }
        }
        best
    }

    /// Inflige des dégâts à la créature `index`. Renvoie les objets lâchés si elle meurt.
    pub fn hit(&mut self, index: usize, damage: f32, from: Vec3) -> Option<Vec<(ItemId, u32)>> {
        let creature = self.list.get_mut(index)?;
        let died = creature.take_damage(damage, from);
        if died {
            let drops = creature.kind.drops().to_vec();
            self.list.remove(index);
            Some(drops)
        } else {
            None
        }
    }
}

/// Vrai si aucun bloc solide ne coupe le segment entre `from` et `to`.
pub fn has_line_of_sight(world: &World, from: Vec3, to: Vec3) -> bool {
    let delta = to - from;
    let distance = delta.length();
    if distance < 1e-4 {
        return true;
    }
    physics::raycast(from, delta / distance, distance, |x, y, z| {
        world.is_solid(x, y, z)
    })
    .is_none()
}

/// Altitude de la première case d'air au-dessus d'un sol solide (avec deux cases d'air de
/// dégagement). Une colonne d'eau n'est jamais un sol d'apparition.
pub fn find_ground(world: &World, x: i32, z: i32) -> Option<i32> {
    let mut y = WORLD_HEIGHT - 3;
    let air = Block::Air.id();
    while y >= 1 {
        if world.is_solid(x, y, z)
            && world.get_block(x, y + 1, z) == air
            && world.get_block(x, y + 2, z) == air
        {
            return Some(y + 1);
        }
        y -= 1;
    }
    None
}

/// Vrai si le point (bloc contenant `point`) est dans l'eau.
fn point_in_water(world: &World, point: Vec3) -> bool {
    world.is_water(
        point.x.floor() as i32,
        point.y.floor() as i32,
        point.z.floor() as i32,
    )
}

/// Vrai si la colonne juste devant `point` contient de l'eau (au niveau du corps ou juste sous
/// les pieds, pour éviter de quitter une berge).
fn ahead_is_water(world: &World, point: Vec3) -> bool {
    [-0.4f32, 0.2, 0.8, 1.3]
        .iter()
        .any(|&dy| point_in_water(world, point + Vec3::new(0.0, dy, 0.0)))
}

/// Vrai si le joueur est dans l'eau (pieds, torse ou tête).
fn player_is_in_water(world: &World, player_pos: Vec3) -> bool {
    [0.1f32, 0.9, 1.4]
        .iter()
        .any(|&dy| point_in_water(world, player_pos + Vec3::new(0.0, dy, 0.0)))
}

/// Vrai si la boîte de la créature recouvre au moins un bloc d'eau.
fn body_in_water(world: &World, feet: Vec3, half_width: f32, height: f32) -> bool {
    let aabb = Aabb::from_feet(feet, half_width, height);
    let min_x = aabb.min.x.floor() as i32;
    let max_x = (aabb.max.x - 0.001).floor() as i32;
    let min_y = aabb.min.y.floor() as i32;
    let max_y = (aabb.max.y - 0.001).floor() as i32;
    let min_z = aabb.min.z.floor() as i32;
    let max_z = (aabb.max.z - 0.001).floor() as i32;
    for y in min_y..=max_y {
        for z in min_z..=max_z {
            for x in min_x..=max_x {
                if world.is_water(x, y, z) {
                    return true;
                }
            }
        }
    }
    false
}

/// Direction horizontale vers la terre ferme la plus proche autour d'une créature dans l'eau.
fn land_direction(world: &World, pos: Vec3) -> Option<Vec3> {
    let px = pos.x.floor() as i32;
    let py = pos.y.floor() as i32;
    let pz = pos.z.floor() as i32;
    let mut best: Option<(i32, Vec3)> = None;
    for dz in -8..=8 {
        for dx in -8..=8 {
            if dx == 0 && dz == 0 {
                continue;
            }
            let dist2 = dx * dx + dz * dz;
            if dist2 > 64 || best.is_some_and(|(best_dist, _)| dist2 >= best_dist) {
                continue;
            }
            let x = px + dx;
            let z = pz + dz;
            let mut water_column = false;
            let mut has_land = false;
            for y in (py - 1)..=(py + 2) {
                if world.is_water(x, y, z) {
                    water_column = true;
                }
                if world.is_solid(x, y, z) && world.get_block(x, y + 1, z) == Block::Air.id() {
                    has_land = true;
                }
            }
            if !water_column && has_land {
                best = Some((
                    dist2,
                    Vec3::new(dx as f32, 0.0, dz as f32).normalize_or_zero(),
                ));
            }
        }
    }
    best.map(|(_, dir)| dir)
}

/// Intersection rayon / boîte englobante (méthode des dalles). Renvoie la distance d'entrée.
pub fn ray_aabb(origin: Vec3, direction: Vec3, aabb: &Aabb, max_distance: f32) -> Option<f32> {
    let mut t_min = 0.0f32;
    let mut t_max = max_distance;
    for axis in 0..3 {
        let o = origin[axis];
        let d = direction[axis];
        let min = aabb.min[axis];
        let max = aabb.max[axis];
        if d.abs() < 1e-6 {
            if o < min || o > max {
                return None;
            }
            continue;
        }
        let mut t1 = (min - o) / d;
        let mut t2 = (max - o) / d;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        t_min = t_min.max(t1);
        t_max = t_max.min(t2);
        if t_min > t_max {
            return None;
        }
    }
    Some(t_min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_engine::core::rng::Rng;
    use glam::IVec3;

    fn loaded_world(radius: i32) -> World {
        let mut world = World::new("test", 2026, radius);
        let spawn = world.spawn_point();
        world.update_streaming(
            IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32),
            usize::MAX,
        );
        world
    }

    /// Plateforme plate suspendue dans le vide : sol déterministe, indépendant du relief.
    fn flat_platform(world: &mut World, y: i32) {
        for x in 2..=22 {
            for z in 6..=12 {
                let _ = world.set_block(x, y, z, Block::Stone.id());
                for clear in y + 1..=y + 4 {
                    let _ = world.set_block(x, clear, z, Block::Air.id());
                }
            }
        }
    }

    #[test]
    fn creature_falls_onto_the_ground() {
        let world = loaded_world(2);
        let spawn = world.spawn_point();
        let mut rng = Rng::new(7);
        let position = spawn + Vec3::new(3.0, 4.0, 0.0);
        let mut creature = Creature::new(1, CreatureKind::Sylvain, position, &mut rng);
        creature.wander_dir = Vec3::ZERO;
        creature.state_timer = 100.0;
        for _ in 0..180 {
            creature.update(1.0 / 60.0, &world, spawn, 0.0, true, &mut rng);
        }
        assert!(creature.on_ground, "la créature doit atterrir");
        assert!(creature.position.y >= 1.0);
    }

    #[test]
    fn sylvain_flees_when_startled() {
        // Plateforme plate suspendue dans le vide : test déterministe, indépendant du relief.
        let mut world = loaded_world(2);
        for x in 2..=22 {
            for z in 6..=12 {
                let _ = world.set_block(x, 44, z, Block::Stone.id());
                for y in 45..=48 {
                    let _ = world.set_block(x, y, z, Block::Air.id());
                }
            }
        }
        let player = Vec3::new(6.5, 45.0, 9.5);
        let mut rng = Rng::new(11);
        let mut sylvain = Creature::new(
            1,
            CreatureKind::Sylvain,
            Vec3::new(10.5, 45.0, 9.5),
            &mut rng,
        );
        sylvain.startle(player);
        for _ in 0..150 {
            sylvain.update(1.0 / 60.0, &world, player, 0.0, true, &mut rng);
        }
        let after = sylvain.horizontal_distance_to(player);
        assert!(after > 11.0, "le Sylvain devrait fuir : distance {after}");
        assert!(
            sylvain.position.x > 17.0,
            "x final = {}",
            sylvain.position.x
        );
        // Il reste sur la plateforme (il ne traverse pas le sol).
        assert!(
            (sylvain.position.y - 45.0).abs() < 0.05,
            "y final = {}",
            sylvain.position.y
        );
    }

    #[test]
    fn roncier_chases_and_attacks_the_player() {
        let mut world = loaded_world(2);
        flat_platform(&mut world, 44);
        let player = Vec3::new(6.5, 45.0, 9.5);
        let mut creatures = Creatures::new(2026);
        creatures.spawn_at(CreatureKind::Roncier, Vec3::new(12.5, 45.0, 9.5));
        let mut attacks = Vec::new();
        for _ in 0..600 {
            attacks.extend(
                creatures
                    .update(1.0 / 60.0, &world, player, 0.0, true, false)
                    .attacks,
            );
            if !attacks.is_empty() {
                break;
            }
        }
        assert!(
            !attacks.is_empty(),
            "le Roncier aurait dû atteindre et frapper le joueur"
        );
        assert_eq!(attacks[0].damage, 2.0);
        let distance = creatures.list()[0].horizontal_distance_to(player);
        assert!(distance < 2.2, "distance finale : {distance}");
    }

    #[test]
    fn roncier_does_not_see_or_attack_through_walls() {
        let mut world = loaded_world(2);
        flat_platform(&mut world, 44);
        // Mur de 3 blocs de haut sur toute la largeur de la plateforme.
        for y in 45..=47 {
            for z in 6..=12 {
                assert!(world.set_block(9, y, z, Block::Stone.id()));
            }
        }
        let player = Vec3::new(6.5, 45.0, 9.5);
        let mut rng = Rng::new(21);
        let mut roncier = Creature::new(
            1,
            CreatureKind::Roncier,
            Vec3::new(12.5, 45.0, 9.5),
            &mut rng,
        );
        for _ in 0..600 {
            let attack = roncier.update(1.0 / 60.0, &world, player, 0.0, true, &mut rng);
            assert!(
                attack.is_none(),
                "le Roncier ne doit pas frapper à travers un mur"
            );
        }
        assert!(
            roncier.horizontal_distance_to(player) > 1.7,
            "le mur doit bloquer l'approche"
        );
    }

    #[test]
    fn roncier_does_not_attack_from_another_altitude() {
        let mut world = loaded_world(2);
        flat_platform(&mut world, 44);
        // Pilier de 3 blocs : le Roncier se tient 3 blocs au-dessus du joueur.
        for y in 45..=47 {
            assert!(world.set_block(6, y, 9, Block::Stone.id()));
        }
        let player = Vec3::new(8.0, 45.0, 9.5);
        let mut rng = Rng::new(5);
        let mut roncier = Creature::new(
            1,
            CreatureKind::Roncier,
            Vec3::new(6.5, 48.0, 9.5),
            &mut rng,
        );
        roncier.state = AiState::Chase;
        // Distance horizontale 1,5 (≤ 1,7), ligne de vue dégagée, mais 3 blocs plus haut.
        let attack = roncier.update(1.0 / 60.0, &world, player, 0.0, true, &mut rng);
        assert!(attack.is_none(), "pas de coup depuis une autre altitude");
        // Même distance horizontale, au même niveau : le coup part.
        roncier.position = Vec3::new(9.5, 45.0, 9.5);
        let attack = roncier.update(1.0 / 60.0, &world, player, 0.0, true, &mut rng);
        assert!(attack.is_some(), "au même niveau, le Roncier doit frapper");
    }

    #[test]
    fn creature_outside_loaded_columns_is_removed_instead_of_falling() {
        let world = loaded_world(2);
        let spawn = world.spawn_point();
        let mut creatures = Creatures::new(7);
        creatures.spawn_at(CreatureKind::Roncier, spawn + Vec3::new(60.0, 0.0, 0.0));
        creatures.spawn_at(CreatureKind::Sylvain, spawn + Vec3::new(2.0, 0.0, 0.0));
        let events = creatures.update(1.0 / 60.0, &world, spawn, 0.0, true, false);
        assert!(events.attacks.is_empty() && events.births.is_empty());
        assert_eq!(
            creatures.len(),
            1,
            "celle hors des colonnes chargées est retirée"
        );
        assert_eq!(creatures.list()[0].kind, CreatureKind::Sylvain);
    }

    #[test]
    fn creatures_round_trip_through_save() {
        let mut creatures = Creatures::new(42);
        creatures.spawn_at(CreatureKind::Roncier, Vec3::new(4.5, 40.0, 6.5));
        creatures.spawn_at(CreatureKind::Sylvain, Vec3::new(10.5, 41.0, 2.5));
        creatures.list[0].health = 3.0;
        creatures.list[0].yaw = 1.2;
        creatures.list[0].wool_timer = 33.0;
        creatures.list[0].fed_timer = 12.0;
        creatures.list[0].breed_cooldown = 60.0;
        creatures.list[1].young = true;
        creatures.list[1].growth_timer = 42.0;
        let saved = creatures.to_save();
        let restored = Creatures::from_save(42, &saved);
        assert_eq!(restored.len(), 2);
        assert_eq!(restored.to_save(), saved);
        assert!(!restored.list[0].can_be_sheared(), "laine en repousse");
        assert!(restored.list[1].young, "le petit reste petit");
        assert!(restored.list[1].size_scale() < 1.0);
        assert!(restored.next_id > creatures.list.iter().map(|c| c.id).max().unwrap());

        // Entrées altérées : position non finie, santé négative → ignorées ; santé bornée.
        let tampered = vec![
            CreatureSave {
                id: 9,
                kind: CreatureKind::Roncier,
                position: [f32::NAN, 40.0, 0.0],
                yaw: 0.0,
                health: 5.0,
                wool_timer: 0.0,
                fed_timer: 0.0,
                breed_cooldown: 0.0,
                young: false,
                growth_timer: 0.0,
            },
            CreatureSave {
                id: 10,
                kind: CreatureKind::Sylvain,
                position: [1.0, 40.0, 1.0],
                yaw: 0.0,
                health: -3.0,
                wool_timer: 0.0,
                fed_timer: 0.0,
                breed_cooldown: 0.0,
                young: false,
                growth_timer: 0.0,
            },
            CreatureSave {
                id: 11,
                kind: CreatureKind::Sylvain,
                position: [1.0, 40.0, 1.0],
                yaw: f32::INFINITY,
                health: 99.0,
                wool_timer: -8.0,
                fed_timer: f32::NAN,
                breed_cooldown: 9999.0,
                young: true,
                growth_timer: -2.0,
            },
        ];
        let cleaned = Creatures::from_save(42, &tampered);
        assert_eq!(cleaned.len(), 1);
        let cleaned_sylvain = &cleaned.list()[0];
        assert_eq!(cleaned_sylvain.health, CreatureKind::Sylvain.max_health());
        assert_eq!(cleaned_sylvain.yaw, 0.0);
        assert_eq!(cleaned_sylvain.wool_timer, 0.0);
        assert_eq!(cleaned_sylvain.fed_timer, 0.0);
        assert_eq!(cleaned_sylvain.breed_cooldown, BREED_COOLDOWN_SECONDS);
        assert_eq!(cleaned_sylvain.growth_timer, 0.0);
    }

    #[test]
    fn old_creature_save_without_breeding_fields_uses_defaults() {
        let legacy = serde_json::json!({
            "id": 3,
            "kind": "sylvain",
            "position": [4.5, 40.0, 6.5],
            "yaw": 0.0,
            "health": 8.0
        });
        let save: CreatureSave = serde_json::from_value(legacy).unwrap();
        let restored = Creatures::from_save(42, &[save]);
        assert_eq!(restored.len(), 1);
        let sylvain = &restored.list()[0];
        assert!(!sylvain.young);
        assert!(sylvain.can_be_sheared(), "un ancien Sylvain a sa laine");
        assert_eq!(sylvain.wool_timer, 0.0);
        assert_eq!(sylvain.fed_timer, 0.0);
        assert_eq!(sylvain.breed_cooldown, 0.0);
    }

    #[test]
    fn hit_kills_and_returns_drops() {
        let mut creatures = Creatures::new(1);
        let id = creatures.spawn_at(CreatureKind::Roncier, Vec3::new(0.0, 40.0, 0.0));
        assert_eq!(id, 1);
        assert!(creatures.hit(0, 3.0, Vec3::new(1.0, 40.0, 0.0)).is_none());
        assert_eq!(creatures.len(), 1);
        let drops = creatures.hit(0, 100.0, Vec3::new(1.0, 40.0, 0.0)).unwrap();
        assert_eq!(drops, vec![(ItemId::ThornShard, 1), (ItemId::RawMeat, 1)]);
        assert!(creatures.is_empty());
    }

    #[test]
    fn raycast_finds_creature_in_front() {
        let mut creatures = Creatures::new(1);
        creatures.spawn_at(CreatureKind::Sylvain, Vec3::new(0.5, 40.0, 0.5));
        // La créature regarde vers -Z ; son AABB s'étend de y=40 à 41.3 autour de (0.5, 0.5).
        let hit = creatures.raycast(Vec3::new(0.5, 40.6, 4.0), Vec3::new(0.0, 0.0, -1.0), 6.0);
        let (index, distance) = hit.expect("la créature doit être touchée");
        assert_eq!(index, 0);
        // Le bord avant de la boîte est à z = 0.5 + 0.38 = 0.88 → distance ≈ 3.12.
        assert!((distance - 3.12).abs() < 0.05, "distance = {distance}");
        assert!(
            creatures
                .raycast(Vec3::new(0.5, 40.6, 4.0), Vec3::new(0.0, 1.0, 0.0), 6.0)
                .is_none()
        );
        assert!(
            creatures
                .raycast(Vec3::new(0.5, 40.6, 4.0), Vec3::new(0.0, 0.0, -1.0), 2.0)
                .is_none()
        );
    }

    #[test]
    fn creatures_spawn_around_the_player_and_respect_caps() {
        let world = loaded_world(2);
        let spawn = world.spawn_point();
        let mut creatures = Creatures::new(99);
        for _ in 0..60 * 60 {
            creatures.update(1.0 / 60.0, &world, spawn, 0.0, true, false);
        }
        assert!(
            creatures.count(CreatureKind::Sylvain) >= 1,
            "des Sylvains devraient apparaître"
        );
        assert!(creatures.count(CreatureKind::Sylvain) <= MAX_SYLVAINS);
        assert!(creatures.count(CreatureKind::Roncier) <= MAX_RONCIERS);
        for creature in creatures.list() {
            let distance = creature.horizontal_distance_to(spawn);
            assert!(distance < 72.0);
            // Les créatures restent dans les chunks chargés (pas de chute dans le vide).
            assert!(creature.position.y > 0.0);
        }
    }

    #[test]
    fn shearing_wool_starts_a_regrowth_timer() {
        let world = loaded_world(2);
        let spawn = world.spawn_point();
        let mut rng = Rng::new(13);
        let mut sylvain = Creature::new(1, CreatureKind::Sylvain, spawn, &mut rng);
        assert!(sylvain.can_be_sheared());
        assert!(sylvain.shear());
        assert!(!sylvain.can_be_sheared(), "laine en repousse");
        assert_eq!(sylvain.wool_timer, WOOL_REGROW_SECONDS);
        assert!(!sylvain.shear(), "pas de double tonte");
        // La laine repousse avec le temps.
        for _ in 0..((WOOL_REGROW_SECONDS + 1.0) as usize) {
            sylvain.update(1.0, &world, spawn, 0.0, true, &mut rng);
        }
        assert_eq!(sylvain.wool_timer, 0.0);
        assert!(sylvain.can_be_sheared(), "laine repoussée");
        // Un Roncier ne se tond pas.
        let mut roncier = Creature::new(2, CreatureKind::Roncier, spawn, &mut rng);
        assert!(!roncier.can_be_sheared());
        assert!(!roncier.shear());
        assert!(!Creature::new_young(3, spawn, &mut rng).can_be_sheared());
    }

    #[test]
    fn fed_sylvains_breed_and_the_young_grows_up() {
        let mut world = loaded_world(2);
        flat_platform(&mut world, 44);
        let player = Vec3::new(6.5, 45.0, 9.5);
        let mut creatures = Creatures::new(2026);
        creatures.spawn_at(CreatureKind::Sylvain, Vec3::new(11.5, 45.0, 9.5));
        creatures.spawn_at(CreatureKind::Sylvain, Vec3::new(13.5, 45.0, 9.5));

        // Sans nourriture, pas de naissance.
        let events = creatures.update(1.0 / 60.0, &world, player, 0.0, true, false);
        assert!(events.births.is_empty());
        // Les deux parents nourris se reproduisent.
        assert!(creatures.feed(0));
        assert!(creatures.feed(1));
        assert!(
            !creatures.feed(0),
            "un Sylvain nourri refuse de manger encore"
        );
        let events = creatures.update(1.0 / 60.0, &world, player, 0.0, true, false);
        assert_eq!(events.births.len(), 1, "un petit doit naître");
        assert_eq!(creatures.count(CreatureKind::Sylvain), 3);
        let baby = creatures
            .list()
            .iter()
            .find(|creature| creature.young)
            .expect("petit Sylvain");
        assert!(baby.size_scale() < 1.0);
        assert!(!baby.can_be_sheared(), "un petit n'a pas de laine à tondre");
        assert_eq!(baby.growth_timer, YOUNG_GROWTH_SECONDS);
        // Les parents se reposent et ne refont pas de petit tout de suite.
        assert!(creatures.list()[0].breed_cooldown > 0.0);
        assert!(creatures.feed(0));
        assert!(creatures.feed(1));
        let events = creatures.update(1.0 / 60.0, &world, player, 0.0, true, false);
        assert!(events.births.is_empty(), "délai de reproduction respecté");

        // Le petit grandit et devient un adulte able à être tondu.
        let mut baby = creatures
            .list()
            .iter()
            .find(|creature| creature.young)
            .unwrap()
            .clone();
        let mut rng = Rng::new(5);
        let steps = (YOUNG_GROWTH_SECONDS / 0.5).ceil() as usize + 2;
        for _ in 0..steps {
            baby.update(0.5, &world, player, 0.0, true, &mut rng);
        }
        assert!(!baby.young, "le petit doit devenir adulte");
        assert_eq!(baby.growth_timer, 0.0);
        assert!(baby.can_be_sheared());
    }

    /// Plateforme suspendue avec une piscine de 5×3 blocs (surface au niveau de la berge, y = 45).
    fn pool_platform(world: &mut World) {
        flat_platform(world, 44);
        for x in 8..=12 {
            for z in 8..=10 {
                // Colonne pleine jusqu'au fond de la piscine : pas de vide sous l'eau.
                for y in 1..=41 {
                    let _ = world.set_block(x, y, z, Block::Stone.id());
                }
                for y in 42..=44 {
                    let _ = world.set_block(x, y, z, Block::Water.id());
                }
            }
        }
    }

    #[test]
    fn find_ground_never_returns_a_water_column() {
        let mut world = loaded_world(2);
        pool_platform(&mut world);
        assert_eq!(find_ground(&world, 10, 9), None);
        assert_eq!(find_ground(&world, 7, 9), Some(45));
    }

    #[test]
    fn creature_in_water_floats_and_returns_to_land() {
        let mut world = loaded_world(2);
        pool_platform(&mut world);
        let player = Vec3::new(4.5, 45.0, 9.5);
        let mut rng = Rng::new(21);
        let mut sylvain = Creature::new(
            1,
            CreatureKind::Sylvain,
            Vec3::new(10.5, 42.05, 9.5),
            &mut rng,
        );
        sylvain.wander_dir = Vec3::ZERO;
        sylvain.state_timer = 100.0;
        assert!(body_in_water(
            &world,
            sylvain.position,
            sylvain.half_width(),
            sylvain.height()
        ));
        let mut reached_land = false;
        for _ in 0..900 {
            sylvain.update(1.0 / 60.0, &world, player, 0.0, true, &mut rng);
            if !body_in_water(
                &world,
                sylvain.position,
                sylvain.half_width(),
                sylvain.height(),
            ) && sylvain.on_ground
            {
                reached_land = true;
                break;
            }
        }
        assert!(
            reached_land,
            "la créature doit flotter puis regagner la terre : {:?}",
            sylvain.position
        );
        assert!(
            (sylvain.position.y - 45.0).abs() < 0.2,
            "la créature doit finir sur la berge : y = {}",
            sylvain.position.y
        );
    }

    #[test]
    fn roncier_does_not_chase_a_player_in_water() {
        let mut world = loaded_world(2);
        pool_platform(&mut world);
        let player = Vec3::new(10.5, 42.5, 9.5);
        assert!(player_is_in_water(&world, player));
        let mut rng = Rng::new(3);
        let mut roncier = Creature::new(
            1,
            CreatureKind::Roncier,
            Vec3::new(6.5, 45.0, 9.5),
            &mut rng,
        );
        roncier.wander_dir = Vec3::ZERO;
        roncier.state_timer = 100.0;
        let mut attacks = 0;
        for _ in 0..300 {
            if roncier
                .update(1.0 / 60.0, &world, player, 0.0, true, &mut rng)
                .is_some()
            {
                attacks += 1;
            }
        }
        assert_eq!(attacks, 0, "aucune attaque depuis l'eau");
        assert_ne!(roncier.state, AiState::Chase);
    }

    #[test]
    fn wandering_creature_does_not_walk_into_water() {
        let mut world = loaded_world(2);
        pool_platform(&mut world);
        let player = Vec3::new(4.5, 45.0, 9.5);
        let mut rng = Rng::new(5);
        let start = Vec3::new(7.4, 45.0, 9.5);
        let mut sylvain = Creature::new(1, CreatureKind::Sylvain, start, &mut rng);
        sylvain.wander_dir = Vec3::new(1.0, 0.0, 0.0); // droit vers la piscine
        sylvain.state_timer = 100.0;
        sylvain.update(1.0 / 60.0, &world, player, 0.0, true, &mut rng);
        assert!(
            sylvain.horizontal_distance_to(start) < 0.05,
            "la créature doit s'arrêter au bord de l'eau"
        );
        let mut entered_water = false;
        for _ in 0..180 {
            sylvain.update(1.0 / 60.0, &world, player, 0.0, true, &mut rng);
            if body_in_water(
                &world,
                sylvain.position,
                sylvain.half_width(),
                sylvain.height(),
            ) {
                entered_water = true;
                break;
            }
        }
        assert!(!entered_water, "l'errance ne doit pas entrer dans l'eau");
    }

    #[test]
    fn ronciers_spawn_far_more_at_night() {
        let world = loaded_world(2);
        let spawn = world.spawn_point();
        let count_after_a_minute = |night: bool| {
            let mut creatures = Creatures::new(99);
            for _ in 0..60 * 60 {
                creatures.update(1.0 / 60.0, &world, spawn, 0.0, true, night);
            }
            creatures.count(CreatureKind::Roncier)
        };
        let day = count_after_a_minute(false);
        let night = count_after_a_minute(true);
        assert!(night > day, "Ronciers de jour : {day}, de nuit : {night}");
        assert!(night >= 1, "les Ronciers apparaissent la nuit");
    }
}
