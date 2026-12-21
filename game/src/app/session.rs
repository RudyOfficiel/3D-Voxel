//! Session de jeu : état d'une partie et logique de simulation.
//!
//! Ce module ne dépend ni de la fenêtre ni du rendu GPU : ses fonctions sont testables sans écran.

use glam::{IVec3, Vec3};
use winit::keyboard::KeyCode;

use aube_engine::camera::{CameraPose, ThirdPersonCamera};
use aube_engine::core::InputState;
use aube_engine::core::input::{MOUSE_LEFT, MOUSE_RIGHT};
use aube_engine::physics::{self, Aabb};
use aube_engine::save::SaveManager;
use aube_engine::voxel::block::Block;
use aube_engine::voxel::chunk::ChunkPos;
use aube_engine::world::World;

use crate::crafting::RECIPES;
use crate::gameplay::creature::AttackEvent;
use crate::gameplay::save_game::LoadedGame;
use crate::gameplay::{Creatures, Drops, save_game};
use crate::inventory::{HOTBAR_SIZE, ItemId};
use crate::player::Player;
use crate::ui::{DeathAction, InventoryAction, PauseAction};

/// Intervalle de sauvegarde automatique en jeu (secondes).
pub(super) const AUTOSAVE_INTERVAL: f32 = 45.0;
/// Portée maximale d'interaction avec les blocs.
pub(super) const REACH_BLOCKS: f32 = 6.0;
/// Portée maximale des coups portés aux créatures.
pub(super) const REACH_CREATURES: f32 = 4.0;
/// Durée d'affichage d'une notification.
pub(super) const TOAST_DURATION: f32 = 3.2;

const HOTBAR_KEYS: [KeyCode; HOTBAR_SIZE] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// Bloc en cours de minage.
pub(super) struct MiningState {
    pub(super) block: IVec3,
    pub(super) progress: f32,
}

/// Partie en cours.
pub(super) struct Session {
    pub(super) dir_name: Option<String>,
    pub(super) world: World,
    pub(super) player: Player,
    pub(super) camera: ThirdPersonCamera,
    pub(super) creatures: Creatures,
    /// Objets tombés au sol (inventaire lâché à la mort).
    pub(super) drops: Drops,
    pub(super) paused: bool,
    pub(super) inventory_open: bool,
    pub(super) near_workbench: bool,
    pub(super) mining: Option<MiningState>,
    /// Bloc visé (contour blanc), absent si une créature est visée ou si rien n'est à portée.
    pub(super) target_outline: Option<IVec3>,
    pub(super) toast: Option<(String, f32)>,
    pub(super) save_status: Option<(String, f32)>,
    pub(super) autosave_timer: f32,
    pub(super) last_pose: Option<CameraPose>,
    /// Vrai pendant le chargement initial progressif des chunks autour du joueur.
    pub(super) loading: bool,
}

impl Session {
    pub(super) fn new(dir_name: Option<String>, world: World, player: Player) -> Self {
        let creatures = Creatures::new(world.seed());
        Self {
            dir_name,
            world,
            player,
            camera: ThirdPersonCamera::new(),
            creatures,
            drops: Drops::new(),
            paused: false,
            inventory_open: false,
            near_workbench: false,
            mining: None,
            target_outline: None,
            toast: None,
            save_status: None,
            autosave_timer: 0.0,
            last_pose: None,
            loading: true,
        }
    }

    /// Vrai si la simulation et les commandes de jeu sont actives.
    pub(super) fn input_locked(&self) -> bool {
        !self.paused && !self.inventory_open && !self.player.is_dead() && !self.loading
    }

    pub(super) fn set_toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), TOAST_DURATION));
    }
}

/// Crée une nouvelle partie : monde généré et joueur au point de spawn.
pub(super) fn new_session(name: String, seed: u64, radius: i32) -> Session {
    let world = World::new(name, seed, radius);
    let spawn = world.spawn_point();
    let player = Player::new(spawn);
    let mut session = Session::new(None, world, player);
    session.set_toast("Bienvenue dans les Terres de l'Aube !");
    session
}

/// Reconstruit une session à partir d'une partie chargée depuis le disque.
pub(super) fn session_from_loaded(loaded: LoadedGame) -> Session {
    let spawn = loaded.world.spawn_point();
    let seed = loaded.world.seed();
    let player = match loaded.player {
        Some(save) => {
            let mut player = Player::from_save(save);
            // Point de réapparition invalide (non fini) : repli sur le spawn du monde.
            if player.spawn == Vec3::ZERO {
                player.spawn = spawn;
            }
            player
        }
        None => Player::new(spawn),
    };
    let mut session = Session::new(Some(loaded.dir_name), loaded.world, player);
    if !loaded.creatures.is_empty() {
        session.creatures = Creatures::from_save(seed, &loaded.creatures);
    }
    session.set_toast("Partie chargée");
    session
}

/// Effets d'une trame de simulation sur le rendu, à appliquer par l'application.
pub(super) struct SessionStep {
    /// Chunks déchargés par le streaming, à retirer du renderer.
    pub(super) unloaded: Vec<ChunkPos>,
    /// Vrai si la trame a simulé le jeu : les maillages modifiés doivent être envoyés au GPU.
    pub(super) upload_meshes: bool,
    /// Vrai si la souris doit être libérée (joueur mort en jeu).
    pub(super) unlock_cursor: bool,
}

/// Met à jour les minuteries (notifications, statut de sauvegarde) et déclenche la sauvegarde
/// automatique quand elle est due. Rien n'est compté pendant le chargement initial.
pub(super) fn tick_timers(session: &mut Session, dt: f32, saves: &SaveManager) {
    if let Some((_, remaining)) = session.toast.as_mut() {
        *remaining -= dt;
        if *remaining <= 0.0 {
            session.toast = None;
        }
    }
    if let Some((_, remaining)) = session.save_status.as_mut() {
        *remaining -= dt;
        if *remaining <= 0.0 {
            session.save_status = None;
        }
    }
    if !session.loading {
        session.autosave_timer += dt;
        if session.autosave_timer >= AUTOSAVE_INTERVAL {
            session.autosave_timer = 0.0;
            save_session(session, saves);
        }
    }
}

/// Avance la simulation d'une trame : commandes, caméra, joueur, créatures, objets au sol,
/// interactions et streaming. Ne touche ni à la fenêtre ni au GPU : les chunks déchargés sont
/// renvoyés dans [`SessionStep`] pour que le renderer les retire.
pub(super) fn update_session(
    session: &mut Session,
    input: &InputState,
    dt: f32,
    mouse_sensitivity: f32,
    cursor_locked: bool,
) -> SessionStep {
    let mut step = SessionStep {
        unloaded: Vec::new(),
        upload_meshes: false,
        unlock_cursor: false,
    };

    if session.input_locked() {
        step.upload_meshes = true;
        if cursor_locked {
            let delta = input.mouse_delta();
            session.camera.handle_mouse(delta, mouse_sensitivity);
            let scroll = input.scroll();
            if scroll.abs() > 0.0 {
                session.camera.zoom(scroll);
            }
        }

        session
            .player
            .update(dt, input, true, session.camera.yaw, &session.world);

        let attacks = session.creatures.update(
            dt,
            &session.world,
            session.player.position,
            session.player.move_amount,
            !session.player.is_dead(),
        );
        apply_attacks(session, &attacks);
        let alive = !session.player.is_dead();

        let anchor = session.player.eye_anchor();
        let pose = session.camera.update(dt, anchor, &session.world);

        if alive {
            for (index, key) in HOTBAR_KEYS.iter().enumerate() {
                if input.was_key_pressed(*key) {
                    session.player.selected = index;
                }
            }

            handle_interactions(session, pose, input, dt);
        }

        // Objets au sol : chute, repos, puis ramassage par le joueur vivant.
        session.drops.update(dt, &session.world);
        if alive {
            let gained = session
                .drops
                .collect(&mut session.player.inventory, session.player.position);
            if !gained.is_empty() {
                session.set_toast(format!("Récupéré : {}", describe_gains(&gained)));
            }
        }

        let center = feet_center(session.player.position);
        let streamed = session.world.update_streaming(center, 3);
        step.unloaded = streamed.unloaded;
        // Déplacement, pose, casse, streaming et réapparition : on recalcule la proximité.
        refresh_workbench(session);
        session.last_pose = Some(pose);
    } else {
        let anchor = session.player.eye_anchor();
        let pose = session.camera.update(0.0, anchor, &session.world);
        session.mining = None;
        if session.player.is_dead() {
            // Pendant l'écran de mort, les objets lâchés finissent de tomber.
            session.drops.update(dt, &session.world);
        }
        session.last_pose = Some(pose);
    }

    // À la mort (ou en chargeant une partie morte), on libère la souris pour l'écran de mort.
    if cursor_locked && session.player.is_dead() {
        step.unlock_cursor = true;
    }
    step
}

/// Traite une touche de jeu (Échap, E, Entrée/Espace sur l'écran de mort).
///
/// Renvoie `Some(verrou)` si la souris doit être capturée (`true`) ou libérée (`false`) et les
/// entrées vidées ; `None` si la touche est sans effet.
pub(super) fn handle_session_key(session: &mut Session, code: KeyCode) -> Option<bool> {
    // Mort : seules Entrée et Espace relancent la partie ; Échap et E sont ignorés.
    if session.player.is_dead() {
        if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) {
            respawn_player(session);
            return Some(true);
        }
        return None;
    }
    match code {
        KeyCode::Escape => {
            if session.inventory_open {
                session.inventory_open = false;
                Some(true)
            } else if session.paused {
                session.paused = false;
                Some(true)
            } else {
                session.paused = true;
                session.save_status = None;
                session.mining = None;
                Some(false)
            }
        }
        KeyCode::KeyE => {
            if session.paused {
                return None;
            }
            if session.inventory_open {
                session.inventory_open = false;
                Some(true)
            } else {
                session.inventory_open = true;
                session.mining = None;
                Some(false)
            }
        }
        _ => None,
    }
}

/// Effets des actions du menu pause, de l'inventaire et de l'écran de mort sur la session.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct PlayingOutcome {
    /// Nouveau verrouillage de la souris demandé, si la valeur change.
    pub(super) lock_cursor: Option<bool>,
    /// Vrai si le joueur demande à quitter le jeu (sauvegarde de sortie faite par l'appelant).
    pub(super) exit: bool,
    /// Vrai si le joueur retourne au menu principal (la partie vient d'être sauvegardée).
    pub(super) to_menu: bool,
    /// Recette fabriquée avec succès cette trame.
    pub(super) crafted: Option<usize>,
}

/// Applique les actions d'interface demandées pendant une partie.
pub(super) fn apply_playing_actions(
    session: &mut Session,
    death: &DeathAction,
    pause: &PauseAction,
    inventory: &InventoryAction,
    saves: &SaveManager,
) -> PlayingOutcome {
    let mut outcome = PlayingOutcome::default();
    if death.respawn && session.player.is_dead() {
        respawn_player(session);
        outcome.lock_cursor = Some(true);
    }
    if pause.resume {
        session.paused = false;
        outcome.lock_cursor = Some(true);
    }
    if pause.save {
        save_session(session, saves);
    }
    if pause.quit_to_menu {
        save_session(session, saves);
        outcome.to_menu = true;
    }
    if pause.quit_game {
        // La sauvegarde unique est faite par `save_on_exit` juste avant la sortie.
        outcome.exit = true;
    }
    if let Some(index) = inventory.craft {
        if let Some(recipe) = RECIPES.get(index) {
            if recipe.craft(&mut session.player.inventory, session.near_workbench) {
                outcome.crafted = Some(index);
            }
        }
    }
    if inventory.close && !outcome.exit && !outcome.to_menu {
        session.inventory_open = false;
        outcome.lock_cursor = Some(true);
    }
    if let Some(index) = outcome.crafted {
        if let Some(recipe) = RECIPES.get(index) {
            session.set_toast(format!(
                "Fabriqué : {} ×{}",
                recipe.output.item.display_name(),
                recipe.output.count
            ));
        }
    }
    outcome
}

/// Centre au sol (bloc contenant les pieds) d'une position.
pub(super) fn feet_center(position: Vec3) -> IVec3 {
    IVec3::new(
        position.x.floor() as i32,
        position.y.floor() as i32,
        position.z.floor() as i32,
    )
}

/// Sauvegarde la session et met à jour le message affiché.
pub(super) fn save_session(session: &mut Session, saves: &SaveManager) {
    match save_game(
        saves,
        &session.world,
        &session.player,
        &session.creatures,
        session.dir_name.as_deref(),
    ) {
        Ok(dir) => {
            log::info!("partie sauvegardée dans « {dir} »");
            session.dir_name = Some(dir);
            session.save_status = Some(("Partie sauvegardée".to_string(), 3.0));
        }
        Err(err) => {
            log::error!("échec de sauvegarde : {err}");
            session.save_status = Some((format!("Échec de sauvegarde : {err}"), 5.0));
        }
    }
}

/// Sauvegarde la session en cours une seule fois à la sortie, puis la retire : un second appel
/// (par exemple `exiting` après `CloseRequested` ou « Quitter ») n'écrit rien et ne remplace pas
/// la copie `.bak` par une copie identique au fichier principal.
pub(super) fn exit_save(session: &mut Option<Session>, saves: &SaveManager) {
    if let Some(mut current) = session.take() {
        save_session(&mut current, saves);
    }
}

/// Applique les attaques reçues pendant la trame.
///
/// Un coup non létal ne fait que retirer des points de vie. Quand la santé atteint zéro,
/// le joueur meurt sur place : tout son inventaire tombe au sol autour de lui et l'écran
/// de mort prend le relais. Renvoie vrai si le joueur vient de mourir.
pub(super) fn apply_attacks(session: &mut Session, attacks: &[AttackEvent]) -> bool {
    for attack in attacks {
        session.player.take_damage(attack.damage, attack.from);
    }
    if session.player.is_dead() {
        session
            .drops
            .scatter_inventory(session.player.position, &mut session.player.inventory);
        session.mining = None;
        session.target_outline = None;
        true
    } else {
        false
    }
}

/// Fait réapparaître le joueur au point de spawn, en pleine santé (bouton de l'écran de mort).
pub(super) fn respawn_player(session: &mut Session) {
    let spawn = session.world.spawn_point();
    session.player.respawn(spawn);
    session.camera.yaw = 0.0;
    session.set_toast("Vous vous réveillez à l'orée de la forêt…");
}

/// Texte lisible des objets ramassés, regroupés par objet : « Terre ×12, Planches ×4 ».
pub(super) fn describe_gains(gains: &[(ItemId, u32)]) -> String {
    let mut totals: Vec<(ItemId, u32)> = Vec::new();
    for &(item, count) in gains {
        if let Some(entry) = totals.iter_mut().find(|(id, _)| *id == item) {
            entry.1 += count;
        } else {
            totals.push((item, count));
        }
    }
    totals
        .iter()
        .map(|(item, count)| format!("{} ×{}", item.display_name(), count))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Recalcule la proximité d'un établi après un déplacement, une pose, une casse,
/// un changement de chunks ou une réapparition.
pub(super) fn refresh_workbench(session: &mut Session) {
    session.near_workbench = workbench_near(&session.world, session.player.position);
}

/// Vrai s'il y a un établi à portée du joueur (≤ 4 blocs).
pub(super) fn workbench_near(world: &World, feet: Vec3) -> bool {
    const RANGE: i32 = 4;
    let bx = feet.x.floor() as i32;
    let by = feet.y.floor() as i32;
    let bz = feet.z.floor() as i32;
    for dy in -3..=3 {
        for dz in -RANGE..=RANGE {
            for dx in -RANGE..=RANGE {
                if world.get_block(bx + dx, by + dy, bz + dz) == Block::CraftingTable.id() {
                    return true;
                }
            }
        }
    }
    false
}

/// Casse, pose et combat : applique les actions souris du joueur.
pub(super) fn handle_interactions(
    session: &mut Session,
    pose: CameraPose,
    input: &InputState,
    dt: f32,
) {
    // Les rayons partent des yeux du joueur, avec la direction de la caméra :
    // la portée ne dépend ainsi ni du zoom ni du recul de la caméra.
    let origin = session.player.eye_anchor();
    // Blocs visés.
    let block_hit = physics::raycast(origin, pose.forward, REACH_BLOCKS, |x, y, z| {
        session.world.is_solid(x, y, z)
    });
    let creature_hit = session.creatures.raycast(origin, pose.forward, REACH_CREATURES);
    let creature_first = match (&block_hit, creature_hit) {
        (Some(hit), Some((_, creature_distance))) => creature_distance <= hit.distance,
        (None, Some(_)) => true,
        _ => false,
    };
    session.target_outline = if creature_first {
        None
    } else {
        block_hit.map(|hit| hit.block)
    };

    // Attaque au corps à corps (clic gauche sur une créature).
    if input.was_mouse_pressed(MOUSE_LEFT) && creature_first && session.player.attack_cooldown <= 0.0
    {
        if let Some((index, _)) = creature_hit {
            let damage = session.player.attack_damage();
            session.player.attack_cooldown = 0.38;
            session.player.attack_anim = 1.0;
            let kind_name = session
                .creatures
                .list()
                .get(index)
                .map(|creature| creature.kind.display_name())
                .unwrap_or("Créature");
            if let Some(drops) = session.creatures.hit(index, damage, origin) {
                let mut gains = Vec::new();
                for (item, count) in drops {
                    let leftover = session.player.inventory.add_item(item, count);
                    let gained = count - leftover;
                    if gained > 0 {
                        gains.push(format!("{} ×{}", item.display_name(), gained));
                    }
                }
                if gains.is_empty() {
                    session.set_toast(format!("{kind_name} vaincu"));
                } else {
                    session.set_toast(format!("{kind_name} vaincu : {}", gains.join(", ")));
                }
            }
        }
    }

    // Minage : maintenir le clic gauche sur un bloc.
    if input.is_mouse_down(MOUSE_LEFT) && !creature_first {
        if let Some(hit) = block_hit {
            if let Some(block) =
                Block::from_id(session.world.get_block(hit.block.x, hit.block.y, hit.block.z))
                    .filter(|block| block.is_breakable())
            {
                let mining_time = session.player.mining_time_for(block).max(0.05);
                let entry = match &mut session.mining {
                    Some(state) if state.block == hit.block => state,
                    other => {
                        *other = Some(MiningState {
                            block: hit.block,
                            progress: 0.0,
                        });
                        other.as_mut().expect("état de minage créé")
                    }
                };
                if entry.progress <= 0.0 {
                    session.player.attack_anim = 1.0;
                }
                entry.progress += dt / mining_time;
                if entry.progress >= 1.0 {
                    if session
                        .world
                        .set_block(hit.block.x, hit.block.y, hit.block.z, Block::Air.id())
                    {
                        if let Some(item) = ItemId::from_block(block) {
                            let leftover = session.player.inventory.add_item(item, 1);
                            if leftover > 0 {
                                session.set_toast("Inventaire plein !");
                            }
                        }
                        session.player.attack_anim = 1.0;
                    }
                    session.mining = None;
                }
            } else {
                session.mining = None;
            }
        } else {
            session.mining = None;
        }
    } else {
        session.mining = None;
    }

    // Pose d'un bloc : clic droit.
    if input.was_mouse_pressed(MOUSE_RIGHT) {
        if let Some(hit) = block_hit {
            let selected_index = session.player.selected;
            let item = session
                .player
                .inventory
                .selected(selected_index)
                .map(|stack| stack.item);
            if let Some(block) = item.and_then(|item| item.block()) {
                let place = hit.place_at;
                let inside_world = (0..aube_engine::world::WORLD_HEIGHT).contains(&place.y);
                if inside_world
                    && session.world.get_block(place.x, place.y, place.z) == Block::Air.id()
                {
                    let cell = Aabb::new(
                        Vec3::new(place.x as f32, place.y as f32, place.z as f32),
                        Vec3::new(
                            place.x as f32 + 1.0,
                            place.y as f32 + 1.0,
                            place.z as f32 + 1.0,
                        ),
                    );
                    let blocks_player = cell.intersects(&session.player.aabb());
                    let blocks_creature = session
                        .creatures
                        .list()
                        .iter()
                        .any(|creature| cell.intersects(&creature.aabb()));
                    if blocks_player || blocks_creature {
                        session.set_toast("Place occupée");
                    } else if session
                        .world
                        .set_block(place.x, place.y, place.z, block.id())
                    {
                        session.player.inventory.consume_selected(selected_index);
                        session.player.attack_anim = 0.6;
                        let was_near = session.near_workbench;
                        refresh_workbench(session);
                        if block == Block::CraftingTable && session.near_workbench && !was_near {
                            session.set_toast(
                                "Établi à proximité : recettes avancées disponibles (E)",
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::TempDir;
    use super::*;
    use crate::gameplay::creature::CreatureKind;
    use crate::player::MAX_HEALTH;
    use winit::event::MouseButton;

    fn test_session() -> Session {
        let mut world = World::new("test", 2026, 2);
        let center = feet_center(world.spawn_point());
        world.update_streaming(center, usize::MAX);
        let player = Player::new(world.spawn_point());
        let mut session = Session::new(None, world, player);
        session.loading = false;
        refresh_workbench(&mut session);
        session
    }

    #[test]
    fn sessions_are_built_from_new_world_and_loaded_game() {
        let new = new_session("Monde".to_string(), 42, 2);
        assert_eq!(new.world.name(), "Monde");
        assert_eq!(new.world.seed(), 42);
        assert!(new.loading);
        assert!(new.dir_name.is_none());
        let (toast, _) = new.toast.as_ref().expect("message de bienvenue");
        assert!(toast.contains("Bienvenue"), "message : {toast}");

        let loaded = session_from_loaded(LoadedGame {
            dir_name: "monde".to_string(),
            world: World::new("Monde", 42, 2),
            player: None,
            creatures: Vec::new(),
        });
        assert_eq!(loaded.dir_name.as_deref(), Some("monde"));
        assert!(loaded.loading);
        let (toast, _) = loaded.toast.as_ref().expect("message de chargement");
        assert_eq!(toast, "Partie chargée");
    }

    #[test]
    fn session_starts_loading_and_ignores_gameplay_input_until_ready() {
        let world = World::new("test", 2026, 2);
        let player = Player::new(world.spawn_point());
        let mut session = Session::new(None, world, player);
        assert!(session.loading);
        assert!(!session.input_locked(), "pas de commandes pendant le chargement");
        session.loading = false;
        assert!(session.input_locked());
    }

    #[test]
    fn exit_save_saves_once_and_keeps_the_backup_intact() {
        let temp = TempDir::new("exit");
        let saves = SaveManager::new(&temp.0);
        let session = test_session();
        let mut slot = Some(session);
        exit_save(&mut slot, &saves);
        assert!(slot.is_none(), "la session est retirée après la sauvegarde de sortie");
        let worlds = saves.list_worlds();
        assert_eq!(worlds.len(), 1);
        let dir = saves.world_dir(&worlds[0].dir_name);
        assert!(dir.join("blocks.bin").exists());
        assert!(!dir.join("blocks.bin.bak").exists());
        // Second appel (exiting après CloseRequested) : rien n'est réécrit, pas de .bak identique.
        exit_save(&mut slot, &saves);
        assert!(
            !dir.join("blocks.bin.bak").exists(),
            "une seule sauvegarde à la sortie"
        );
    }

    #[test]
    fn non_lethal_hit_keeps_inventory_and_lethal_hit_drops_it_on_the_ground() {
        let mut session = test_session();
        let spawn = session.world.spawn_point();
        let spot = spawn + Vec3::new(1.5, 0.0, 0.0);
        session.player.position = spot;
        session.camera.yaw = 0.9;
        session.player.inventory.add_item(ItemId::Dirt, 12);
        session.player.inventory.add_item(ItemId::StoneAxe, 1);
        let attack = AttackEvent {
            damage: 2.0,
            from: spot + Vec3::new(1.0, 0.0, 0.0),
        };

        // Un coup non létal (2 dégâts sur 10) ne téléporte pas le joueur et garde son inventaire.
        assert!(!apply_attacks(&mut session, &[attack]));
        assert_eq!(session.player.health, MAX_HEALTH - 2.0);
        assert_eq!(session.player.position, spot);
        assert_eq!(session.camera.yaw, 0.9);
        assert!(!session.player.is_dead());
        assert_eq!(session.player.inventory.count_item(ItemId::Dirt), 12);
        assert!(session.drops.is_empty());
        assert!(session.toast.is_none());

        // Pendant l'invulnérabilité, le coup suivant est ignoré.
        assert!(!apply_attacks(&mut session, &[attack]));
        assert_eq!(session.player.health, MAX_HEALTH - 2.0);

        // Après l'invulnérabilité, le coup suivant retire bien des points de vie.
        session.player.invulnerable = 0.0;
        assert!(!apply_attacks(&mut session, &[attack]));
        assert_eq!(session.player.health, MAX_HEALTH - 4.0);
        assert_eq!(session.player.position, spot);

        // Coup létal : le joueur meurt sur place et tout son inventaire tombe autour de lui.
        session.player.invulnerable = 0.0;
        session.player.health = 1.0;
        assert!(apply_attacks(&mut session, &[attack]));
        assert!(session.player.is_dead());
        assert_eq!(session.player.position, spot, "pas de téléportation immédiate");
        assert_eq!(session.camera.yaw, 0.9);
        assert!(session
            .player
            .inventory
            .slots()
            .iter()
            .all(|slot| slot.is_none()));
        assert_eq!(session.drops.len(), 2);
        let dropped: Vec<(ItemId, u32)> = session
            .drops
            .list()
            .iter()
            .map(|drop| (drop.item, drop.count))
            .collect();
        assert!(dropped.contains(&(ItemId::Dirt, 12)));
        assert!(dropped.contains(&(ItemId::StoneAxe, 1)));
        for drop in session.drops.list() {
            assert!(
                drop.position.distance(spot) < 1.5,
                "les objets tombent autour du joueur : {:?}",
                drop.position
            );
        }

        // Le bouton « Réapparaître » ramène au spawn, en pleine santé ; les objets restent au sol.
        respawn_player(&mut session);
        assert!(!session.player.is_dead());
        assert_eq!(session.player.position, spawn);
        assert_eq!(session.player.health, MAX_HEALTH);
        assert_eq!(session.camera.yaw, 0.0);
        let (toast, _) = session.toast.as_ref().expect("message de réveil");
        assert!(toast.contains("réveillez"), "message : {toast}");
        assert_eq!(session.drops.len(), 2);
    }

    #[test]
    fn inventory_dropped_at_death_can_be_picked_up_again() {
        let mut session = test_session();
        let spawn = session.world.spawn_point();
        session.player.position = spawn;
        session.player.inventory.add_item(ItemId::Planks, 8);
        session.player.inventory.add_item(ItemId::Dirt, 5);
        session.player.inventory.add_item(ItemId::StoneSword, 1);
        let attack = AttackEvent {
            damage: 99.0,
            from: spawn + Vec3::new(1.0, 0.0, 0.0),
        };
        assert!(apply_attacks(&mut session, &[attack]));
        assert!(session.player.is_dead());
        assert_eq!(session.drops.len(), 3);
        assert_eq!(session.player.inventory.count_item(ItemId::Planks), 0);

        // Le joueur réapparaît : les objets finissent de tomber et sont ramassés à portée.
        respawn_player(&mut session);
        for _ in 0..90 {
            session.drops.update(1.0 / 60.0, &session.world);
        }
        let gained = session
            .drops
            .collect(&mut session.player.inventory, session.player.position);
        let message = describe_gains(&gained);
        assert!(message.contains("Planches ×8"), "message : {message}");
        assert!(message.contains("Terre ×5"), "message : {message}");
        assert!(message.contains("Épée en pierre ×1"), "message : {message}");
        assert!(session.drops.is_empty());
        assert_eq!(session.player.inventory.count_item(ItemId::Planks), 8);
        assert_eq!(session.player.inventory.count_item(ItemId::Dirt), 5);
        assert_eq!(session.player.inventory.count_item(ItemId::StoneSword), 1);
    }

    /// Joueur en l'air, regardant vers -Z, avec un couloir dégagé devant et derrière la caméra.
    fn sky_session() -> (Session, CameraPose) {
        let mut session = test_session();
        session.player.position = Vec3::new(8.5, 60.0, 8.5);
        let eye = session.player.eye_anchor();
        assert!((eye.y - 61.55).abs() < 1e-3, "yeux à y = {}", eye.y);
        for z in 1..=14 {
            let _ = session.world.set_block(8, 61, z, Block::Air.id());
        }
        // Caméra par défaut (5,2 blocs derrière), alignée sur -Z et à l'horizontale.
        session.camera.yaw = 0.0;
        session.camera.pitch = 0.0;
        let pose = session.camera.update(0.0, eye, &session.world);
        assert!(
            (pose.eye.z - (eye.z + 5.2)).abs() < 1e-3,
            "caméra reculée de 5,2 blocs, eye = {:?}",
            pose.eye
        );
        assert!((pose.forward - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-5);
        (session, pose)
    }

    #[test]
    fn block_targeting_starts_from_player_eyes_not_from_camera() {
        let (mut session, pose) = sky_session();
        let eye = session.player.eye_anchor();
        let target = IVec3::new(8, 61, 4);
        assert!(session
            .world
            .set_block(target.x, target.y, target.z, Block::Stone.id()));

        // Le bloc est à 3,5 blocs des yeux du joueur, mais à 8,7 blocs de la caméra.
        let face = Vec3::new(8.5, eye.y, 5.0);
        let from_player = (face - eye).length();
        let from_camera = (face - pose.eye).length();
        assert!((from_player - 3.5).abs() < 1e-3, "distance joueur = {from_player}");
        assert!(from_player <= REACH_BLOCKS);
        assert!(from_camera > REACH_BLOCKS, "distance caméra = {from_camera}");

        let input = InputState::new();
        handle_interactions(&mut session, pose, &input, 1.0 / 60.0);
        assert_eq!(session.target_outline, Some(target));
    }

    #[test]
    fn creatures_in_front_of_the_player_are_reachable_at_default_camera_distance() {
        let (mut session, pose) = sky_session();
        let eye = session.player.eye_anchor();
        session
            .creatures
            .spawn_at(CreatureKind::Sylvain, Vec3::new(8.5, 60.4, 5.5));

        // La créature est à environ 2,6 blocs des yeux du joueur, mais hors de portée de la caméra.
        let (index, distance) = session
            .creatures
            .raycast(eye, pose.forward, REACH_CREATURES)
            .expect("créature à portée du joueur");
        assert_eq!(index, 0);
        assert!(distance < REACH_CREATURES, "distance = {distance}");
        assert!(session
            .creatures
            .raycast(pose.eye, pose.forward, REACH_CREATURES)
            .is_none());

        let mut input = InputState::new();
        input.set_mouse_button(MouseButton::Left, true);
        let health_before = session.creatures.list()[0].health;
        handle_interactions(&mut session, pose, &input, 1.0 / 60.0);
        assert!(session.target_outline.is_none(), "la créature masque le bloc");
        assert!(
            session.creatures.list()[0].health < health_before,
            "la créature doit être touchée"
        );
        assert!(session.player.attack_cooldown > 0.0);
    }

    #[test]
    fn workbench_proximity_follows_place_break_move_and_respawn() {
        let mut session = test_session();
        let spawn = session.world.spawn_point();
        let feet = feet_center(session.player.position);
        let table = IVec3::new(feet.x + 2, feet.y, feet.z);
        assert!(!session.near_workbench);

        // Pose de l'établi à portée : les recettes avancées se débloquent.
        let _ = session.world.set_block(table.x, table.y, table.z, Block::Air.id());
        assert!(session
            .world
            .set_block(table.x, table.y, table.z, Block::CraftingTable.id()));
        refresh_workbench(&mut session);
        assert!(session.near_workbench, "établi à 2 blocs : recettes débloquées");

        // Casse de l'établi : les recettes avancées se re-verrouillent.
        assert!(session
            .world
            .set_block(table.x, table.y, table.z, Block::Air.id()));
        refresh_workbench(&mut session);
        assert!(!session.near_workbench, "établi cassé : recettes verrouillées");

        // Éloignement du joueur.
        assert!(session
            .world
            .set_block(table.x, table.y, table.z, Block::CraftingTable.id()));
        refresh_workbench(&mut session);
        assert!(session.near_workbench);
        session.player.position = spawn + Vec3::new(12.0, 0.0, 0.0);
        refresh_workbench(&mut session);
        assert!(!session.near_workbench, "joueur éloigné : recettes verrouillées");

        // Retour près de l'établi, puis réapparition ailleurs.
        session.player.position = spawn;
        refresh_workbench(&mut session);
        assert!(session.near_workbench);
        let far_spawn = spawn + Vec3::new(24.0, 0.0, 0.0);
        session.player.respawn(far_spawn);
        refresh_workbench(&mut session);
        assert!(!session.near_workbench, "réapparu loin : recettes verrouillées");
    }

    #[test]
    fn timers_expire_messages_and_trigger_autosave() {
        let temp = TempDir::new("timers");
        let saves = SaveManager::new(&temp.0);
        let mut session = test_session();
        session.set_toast("Bonjour");
        session.save_status = Some(("Statut".to_string(), 0.5));

        tick_timers(&mut session, 0.2, &saves);
        assert!(session.toast.is_some(), "notification encore visible");
        assert!(session.save_status.is_some());
        assert!((session.autosave_timer - 0.2).abs() < 1e-6);
        assert!(saves.list_worlds().is_empty());

        // Pendant le chargement initial, pas de compteur ni de sauvegarde automatique.
        session.loading = true;
        session.autosave_timer = AUTOSAVE_INTERVAL;
        tick_timers(&mut session, 5.0, &saves);
        assert!(session.toast.is_none(), "notification expirée");
        assert!(session.save_status.is_none());
        assert!(saves.list_worlds().is_empty(), "pas de sauvegarde pendant le chargement");

        // Une fois chargé, le compteur déclenche la sauvegarde puis repart à zéro.
        session.loading = false;
        session.autosave_timer = AUTOSAVE_INTERVAL - 0.1;
        tick_timers(&mut session, 0.2, &saves);
        assert_eq!(session.autosave_timer, 0.0);
        assert_eq!(saves.list_worlds().len(), 1);
        assert_eq!(
            session.save_status.as_ref().map(|(text, _)| text.as_str()),
            Some("Partie sauvegardée")
        );
    }

    #[test]
    fn update_session_simulates_playing_and_ignores_input_when_locked() {
        // En jeu : la gravité fait tomber le joueur et une touche de barre rapide change la case.
        let (mut session, _) = sky_session();
        let mut input = InputState::new();
        input.set_key(KeyCode::Digit3, true);
        let step = update_session(&mut session, &input, 1.0 / 60.0, 0.0026, true);
        assert!(step.upload_meshes);
        assert!(!step.unlock_cursor);
        assert_eq!(session.player.selected, 2, "touche 3 : troisième case");
        assert!(
            session.player.position.y < 60.0,
            "le joueur tombe : y = {}",
            session.player.position.y
        );
        assert!(session.last_pose.is_some());

        // En pause : aucune commande n'est prise en compte et rien n'est simulé.
        session.paused = true;
        let before = session.player.position;
        let selected = session.player.selected;
        input.set_key(KeyCode::Digit5, true);
        let step = update_session(&mut session, &input, 1.0 / 60.0, 0.0026, true);
        assert!(!step.upload_meshes);
        assert!(step.unloaded.is_empty());
        assert_eq!(session.player.position, before, "joueur figé en pause");
        assert_eq!(session.player.selected, selected);
    }

    #[test]
    fn update_session_unlocks_cursor_when_player_is_dead() {
        let mut session = test_session();
        let input = InputState::new();
        let alive = update_session(&mut session, &input, 1.0 / 60.0, 0.0026, true);
        assert!(!alive.unlock_cursor);

        session.player.health = 0.0;
        let dead = update_session(&mut session, &input, 1.0 / 60.0, 0.0026, true);
        assert!(dead.unlock_cursor, "la souris est libérée pour l'écran de mort");
        assert!(!dead.upload_meshes);
    }

    #[test]
    fn keys_toggle_pause_inventory_and_respawn_dead_player() {
        let mut session = test_session();

        // Échap : ouvre la pause, puis la ferme.
        assert_eq!(handle_session_key(&mut session, KeyCode::Escape), Some(false));
        assert!(session.paused);
        assert_eq!(handle_session_key(&mut session, KeyCode::Escape), Some(true));
        assert!(!session.paused);

        // E : ouvre l'inventaire, puis le ferme ; Échap ferme d'abord l'inventaire.
        assert_eq!(handle_session_key(&mut session, KeyCode::KeyE), Some(false));
        assert!(session.inventory_open);
        assert_eq!(handle_session_key(&mut session, KeyCode::Escape), Some(true));
        assert!(!session.inventory_open);
        assert!(!session.paused, "Échap ferme l'inventaire avant d'ouvrir la pause");

        // E est ignoré pendant la pause.
        assert_eq!(handle_session_key(&mut session, KeyCode::KeyE), Some(false));
        session.paused = true;
        assert_eq!(handle_session_key(&mut session, KeyCode::KeyE), None);
        assert!(session.inventory_open, "inventaire inchangé pendant la pause");
        session.paused = false;
        session.inventory_open = false;

        // Touche sans effet.
        assert_eq!(handle_session_key(&mut session, KeyCode::KeyW), None);

        // Mort : Échap, E et F11 sont ignorés ; Entrée, Entrée pavé numérique et Espace relancent.
        session.player.health = 0.0;
        assert!(session.player.is_dead());
        for ignored in [KeyCode::Escape, KeyCode::KeyE, KeyCode::F11] {
            assert_eq!(handle_session_key(&mut session, ignored), None);
            assert!(session.player.is_dead());
            assert!(!session.paused && !session.inventory_open);
        }
        for key in [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space] {
            session.player.health = 0.0;
            assert_eq!(handle_session_key(&mut session, key), Some(true));
            assert!(!session.player.is_dead(), "réapparition avec {key:?}");
        }
    }

    #[test]
    fn playing_actions_handle_respawn_pause_craft_inventory_and_quit() {
        let temp = TempDir::new("actions");
        let saves = SaveManager::new(&temp.0);
        let mut session = test_session();
        let default_death = DeathAction::default();
        let default_pause = PauseAction::default();
        let default_inventory = InventoryAction::default();

        // Réapparition demandée depuis l'écran de mort.
        session.player.health = 0.0;
        let out = apply_playing_actions(
            &mut session,
            &DeathAction { respawn: true },
            &default_pause,
            &default_inventory,
            &saves,
        );
        assert!(!session.player.is_dead());
        assert_eq!(out.lock_cursor, Some(true));

        // Fermer l'inventaire recapture la souris.
        session.inventory_open = true;
        let out = apply_playing_actions(
            &mut session,
            &default_death,
            &default_pause,
            &InventoryAction {
                close: true,
                ..Default::default()
            },
            &saves,
        );
        assert!(!session.inventory_open);
        assert_eq!(out.lock_cursor, Some(true));
        assert!(!out.exit && !out.to_menu);

        // Reprise de la pause.
        session.paused = true;
        let out = apply_playing_actions(
            &mut session,
            &default_death,
            &PauseAction {
                resume: true,
                ..Default::default()
            },
            &default_inventory,
            &saves,
        );
        assert!(!session.paused);
        assert_eq!(out.lock_cursor, Some(true));

        // Fabrication réussie : ingrédients consommés, message affiché.
        session.player.inventory.add_item(ItemId::Log, 2);
        let out = apply_playing_actions(
            &mut session,
            &default_death,
            &default_pause,
            &InventoryAction {
                craft: Some(0),
                ..Default::default()
            },
            &saves,
        );
        assert_eq!(out.crafted, Some(0));
        assert_eq!(session.player.inventory.count_item(ItemId::Planks), 4);
        assert_eq!(session.player.inventory.count_item(ItemId::Log), 1);
        let (toast, _) = session.toast.as_ref().expect("message de fabrication");
        assert!(toast.contains("Planches ×4"), "message : {toast}");

        // Fabrication impossible (établi requis, joueur loin) : rien n'est fabriqué.
        let out = apply_playing_actions(
            &mut session,
            &default_death,
            &default_pause,
            &InventoryAction {
                craft: Some(3),
                ..Default::default()
            },
            &saves,
        );
        assert_eq!(out.crafted, None);

        // Retour au menu : la partie est sauvegardée d'abord.
        let out = apply_playing_actions(
            &mut session,
            &default_death,
            &PauseAction {
                quit_to_menu: true,
                ..Default::default()
            },
            &default_inventory,
            &saves,
        );
        assert!(out.to_menu);
        assert_eq!(saves.list_worlds().len(), 1);

        // Quitter le jeu : la sauvegarde de sortie appartient à l'appelant ; l'inventaire reste
        // ouvert (sa fermeture est ignorée quand on quitte).
        session.inventory_open = true;
        let out = apply_playing_actions(
            &mut session,
            &default_death,
            &PauseAction {
                quit_game: true,
                ..Default::default()
            },
            &InventoryAction {
                close: true,
                ..Default::default()
            },
            &saves,
        );
        assert!(out.exit);
        assert!(session.inventory_open);
    }
}
