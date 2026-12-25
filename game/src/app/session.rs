//! Session de jeu : état d'une partie et logique de simulation.
//!
//! Ce module ne dépend ni de la fenêtre ni du rendu GPU : ses fonctions sont testables sans écran.

use glam::{IVec3, Vec3};
use winit::keyboard::KeyCode;

use astral_engine::camera::{CameraMode, CameraPose, ThirdPersonCamera};
use astral_engine::core::InputState;
use astral_engine::core::input::{MOUSE_LEFT, MOUSE_RIGHT};
use astral_engine::physics::{self, Aabb};
use astral_engine::save::SaveManager;
use astral_engine::voxel::block::Block;
use astral_engine::voxel::chunk::ChunkPos;
use astral_engine::world::day_night::WorldClock;
use astral_engine::world::{StreamingResult, WORLD_HEIGHT_CHUNKS, World};

use super::streaming::StreamingRuntime;
use crate::audio::GameEvent;
use crate::chests::Chests;
use crate::crafting::RECIPES;
use crate::gameplay::creature::{AttackEvent, CreatureKind};
use crate::gameplay::save_game::LoadedGame;
use crate::gameplay::{Creatures, Drops, save_game};
use crate::inventory::{HOTBAR_SIZE, ItemId};
use crate::player::Player;
use crate::progression::mining_xp;
use crate::survival::leaves_give_berries;
use crate::ui::{ChestAction, DeathAction, InventoryAction, PauseAction};

/// Intervalle de sauvegarde automatique en jeu (secondes).
pub(super) const AUTOSAVE_INTERVAL: f32 = 45.0;
/// Portée maximale d'interaction avec les blocs.
pub(super) const REACH_BLOCKS: f32 = 6.0;
/// Portée maximale des coups portés aux créatures.
pub(super) const REACH_CREATURES: f32 = 4.0;
/// Durée d'affichage d'une notification.
pub(super) const TOAST_DURATION: f32 = 3.2;
/// Intervalle entre deux pas de simulation de l'eau (secondes).
const WATER_TICK_INTERVAL: f32 = 0.15;
/// Nombre maximal de cases d'eau examinées par pas de simulation.
const WATER_UPDATES_PER_TICK: usize = 512;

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
    /// Pool de génération asynchrone et budgets de streaming de cette partie.
    pub(super) streaming: StreamingRuntime,
    /// Horloge du monde : heure courante et durée de la journée (cycle jour/nuit).
    pub(super) clock: WorldClock,
    pub(super) player: Player,
    pub(super) camera: ThirdPersonCamera,
    /// Mode de vue courant (F5 : troisième personne, première personne, caméra inversée).
    pub(super) camera_mode: CameraMode,
    pub(super) creatures: Creatures,
    /// Objets tombés au sol (inventaire lâché à la mort).
    pub(super) drops: Drops,
    pub(super) paused: bool,
    pub(super) inventory_open: bool,
    /// Coffre ouvert par clic droit, s'il y en a un.
    pub(super) open_chest: Option<IVec3>,
    /// Coffres ouverts (butin tiré à la première ouverture) et coffres posés.
    pub(super) chests: Chests,
    pub(super) near_workbench: bool,
    pub(super) mining: Option<MiningState>,
    /// Bloc visé (contour blanc), absent si une créature est visée ou si rien n'est à portée.
    pub(super) target_outline: Option<IVec3>,
    pub(super) toast: Option<(String, f32)>,
    pub(super) save_status: Option<(String, f32)>,
    pub(super) autosave_timer: f32,
    /// Accumulateur de la simulation de l'eau.
    pub(super) water_timer: f32,
    pub(super) last_pose: Option<CameraPose>,
    /// Vrai pendant le chargement initial progressif des chunks autour du joueur.
    pub(super) loading: bool,
    /// Événements de la trame à transmettre à l'audio (pas, saut, minage, dégâts…).
    pub(super) events: Vec<GameEvent>,
}

impl Session {
    pub(super) fn new(
        dir_name: Option<String>,
        world: World,
        player: Player,
        clock: WorldClock,
    ) -> Self {
        let creatures = Creatures::new(world.seed());
        let streaming = StreamingRuntime::new(world.generator().clone());
        Self {
            dir_name,
            world,
            streaming,
            clock,
            player,
            camera: ThirdPersonCamera::new(),
            camera_mode: CameraMode::ThirdPerson,
            creatures,
            drops: Drops::new(),
            paused: false,
            inventory_open: false,
            open_chest: None,
            chests: Chests::new(),
            near_workbench: false,
            mining: None,
            target_outline: None,
            toast: None,
            save_status: None,
            autosave_timer: 0.0,
            water_timer: 0.0,
            last_pose: None,
            loading: true,
            events: Vec::new(),
        }
    }

    /// Vrai si la simulation et les commandes de jeu sont actives.
    pub(super) fn input_locked(&self) -> bool {
        !self.paused
            && !self.inventory_open
            && self.open_chest.is_none()
            && !self.player.is_dead()
            && !self.loading
    }

    pub(super) fn set_toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), TOAST_DURATION));
    }

    /// Ajoute un événement à transmettre à l'audio.
    pub(super) fn push_event(&mut self, event: GameEvent) {
        self.events.push(event);
    }

    /// Retire et renvoie les événements accumulés depuis le dernier appel.
    pub(super) fn take_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.events)
    }

    /// Progression du chargement initial, entre 0 et 1.
    ///
    /// Le streaming des chunks compte pour 85 % et le maillage final pour 15 %. La file
    /// contient toutes les colonnes du rayon, sur toute la hauteur du monde ; les chunks
    /// vides sont retirés de la file comme les autres, la proportion reste donc juste.
    pub(super) fn loading_progress(&self) -> f32 {
        if !self.loading {
            return 1.0;
        }
        let stats = self.world.stream_stats();
        let remaining = stats.queued + stats.in_flight;
        let pending_meshes = self.world.pending_mesh_count();
        if remaining == 0 && pending_meshes == 0 {
            return 1.0;
        }
        let radius = self.world.chunk_radius();
        let mut columns = 0usize;
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dz * dz <= radius * radius {
                    columns += 1;
                }
            }
        }
        let total = (columns * WORLD_HEIGHT_CHUNKS as usize).max(1) as f32;
        let generated = (1.0 - remaining as f32 / total).clamp(0.0, 1.0);
        let mesh_done = (1.0 - pending_meshes as f32 / total).clamp(0.0, 1.0);
        let mesh_weight = if remaining == 0 {
            mesh_done * 0.15
        } else {
            0.0
        };
        (generated * 0.85 + mesh_weight).clamp(0.0, 1.0)
    }
}

/// Crée une nouvelle partie : monde généré, joueur au point de spawn et horloge réglée sur
/// l'heure de départ et la durée de journée configurées.
pub(super) fn new_session(
    name: String,
    seed: u64,
    radius: i32,
    start_hour: f32,
    day_length: f32,
) -> Session {
    let world = World::new(name, seed, radius);
    let spawn = world.spawn_point();
    let player = Player::new(spawn);
    let mut session = Session::new(None, world, player, WorldClock::new(start_hour, day_length));
    session.set_toast("Bienvenue dans les Terres de l'Aube !");
    session
}

/// Reconstruit une session à partir d'une partie chargée depuis le disque.
///
/// L'heure sauvegardée est restaurée ; une ancienne sauvegarde sans heure (v0.1.x) repart de
/// l'heure de départ configurée.
pub(super) fn session_from_loaded(loaded: LoadedGame, start_hour: f32, day_length: f32) -> Session {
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
    let clock = WorldClock::new(loaded.world_time.unwrap_or(start_hour), day_length);
    let chests = Chests::from_save(&loaded.chests);
    let mut session = Session::new(Some(loaded.dir_name), loaded.world, player, clock);
    session.chests = chests;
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
    /// Vrai si la souris doit être libérée (joueur mort ou coffre ouvert en jeu).
    pub(super) unlock_cursor: bool,
    /// Durée du streaming de cette trame (ms), pour le panneau F3.
    pub(super) streaming_ms: f32,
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
        streaming_ms: 0.0,
    };

    if session.input_locked() {
        step.upload_meshes = true;
        // Le temps du monde avance uniquement en jeu (pas en pause, ni à la mort).
        session.clock.advance(dt);
        if cursor_locked {
            let delta = input.mouse_delta();
            session.camera.handle_mouse(delta, mouse_sensitivity);
            let scroll = input.scroll();
            if scroll.abs() > 0.0 {
                session.camera.zoom(scroll);
            }
        }
        // La tête du personnage suit l'inclinaison de la caméra.
        session.player.head_pitch = session.camera.pitch;

        let was_on_ground = session.player.on_ground;
        let step_before = (session.player.walk_phase / std::f32::consts::PI).floor() as i32;
        session
            .player
            .update(dt, input, true, session.camera.yaw, &session.world);
        // Saut, atterrissage et pas : déduits des changements d'état du joueur.
        if !was_on_ground && session.player.on_ground {
            session.push_event(GameEvent::Land);
        }
        if was_on_ground && !session.player.on_ground && session.player.velocity.y > 0.0 {
            session.push_event(GameEvent::Jump);
        }
        let step_after = (session.player.walk_phase / std::f32::consts::PI).floor() as i32;
        if step_after != step_before && session.player.on_ground {
            let block = block_below(&session.world, session.player.position);
            session.push_event(GameEvent::Step(block));
        }

        let creature_events = session.creatures.update(
            dt,
            &session.world,
            session.player.position,
            session.player.move_amount,
            !session.player.is_dead(),
            session.clock.is_night(),
        );
        apply_attacks(session, &creature_events.attacks);
        for _ in &creature_events.births {
            session.set_toast("Un petit Sylvain est né !");
            session.push_event(GameEvent::Breed);
        }
        let alive = !session.player.is_dead();

        let anchor = session.player.eye_anchor();
        let pose = session
            .camera
            .update_for(session.camera_mode, dt, anchor, &session.world);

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
                session.push_event(GameEvent::Pickup);
            }
        }

        // Physique de l'eau : propagation des sources, chutes et reflux.
        session.water_timer += dt;
        while session.water_timer >= WATER_TICK_INTERVAL {
            session.water_timer -= WATER_TICK_INTERVAL;
            session.world.tick_water(WATER_UPDATES_PER_TICK);
        }

        let center = feet_center(session.player.position);
        let streamed = session.streaming.update_playing(&mut session.world, center);
        step.unloaded = streamed.unloaded;
        step.streaming_ms = session.streaming.last_update_ms();
        // Déplacement, pose, casse, streaming et réapparition : on recalcule la proximité.
        refresh_workbench(session);
        session.last_pose = Some(pose);
    } else {
        let anchor = session.player.eye_anchor();
        let pose = session
            .camera
            .update_for(session.camera_mode, 0.0, anchor, &session.world);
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
    // Un coffre ouvert libère aussi le curseur, comme l'inventaire.
    if session.open_chest.is_some() {
        step.unlock_cursor = true;
    }
    step
}

/// Avance le chargement initial d'une trame : demande des chunks au pool et applique ceux
/// qui sont prêts. L'appelant retire les maillages déchargés et envoie les maillages prêts.
pub(super) fn advance_loading(session: &mut Session) -> StreamingResult {
    let center = feet_center(session.player.position);
    session.streaming.update_loading(&mut session.world, center)
}

/// Termine le chargement initial quand la file est vide, aucune requête n'est en vol et tous
/// les maillages sont envoyés. Vérifie la position du joueur et débloque la simulation.
pub(super) fn finish_loading_if_ready(session: &mut Session) {
    if session.world.is_streaming_idle() && !session.world.has_pending_meshes() {
        let spawn = session.world.spawn_point();
        // Si la position sauvegardée est bloquée dans le décor, repli sur le point de spawn.
        if physics::collides(&session.player.aabb(), &|x, y, z| {
            session.world.is_solid(x, y, z)
        }) {
            session.player.position = spawn;
            session.player.velocity = Vec3::ZERO;
        }
        refresh_workbench(session);
        session.loading = false;
    }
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
    // F5 : cycle des modes de caméra, uniquement quand le joueur contrôle son personnage.
    if code == KeyCode::F5 && session.input_locked() {
        session.camera_mode = session.camera_mode.next();
        let label = match session.camera_mode {
            CameraMode::ThirdPerson => "troisième personne",
            CameraMode::FirstPerson => "première personne",
            CameraMode::FrontView => "caméra inversée",
        };
        session.set_toast(format!("Caméra : {label}"));
        return Some(true);
    }
    match code {
        KeyCode::Escape => {
            if session.open_chest.is_some() {
                session.open_chest = None;
                Some(true)
            } else if session.inventory_open {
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
            if session.paused || session.open_chest.is_some() {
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
    /// Nombre de fabrications enchaînées pour cette recette (au moins 1 si `crafted`).
    pub(super) crafted_times: u32,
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
    if let Some(index) = inventory.craft
        && let Some(recipe) = RECIPES.get(index)
    {
        let times = inventory.amount.max(1);
        let mut done = 0u32;
        for _ in 0..times {
            if recipe.craft(&mut session.player.inventory, session.near_workbench) {
                done += 1;
            } else {
                break;
            }
        }
        if done > 0 {
            outcome.crafted = Some(index);
            outcome.crafted_times = done;
        }
    }
    if inventory.close && !outcome.exit && !outcome.to_menu {
        session.inventory_open = false;
        outcome.lock_cursor = Some(true);
    }
    if let Some(index) = outcome.crafted
        && let Some(recipe) = RECIPES.get(index)
    {
        let total = recipe.output.count * outcome.crafted_times.max(1);
        session.set_toast(format!(
            "Fabriqué : {} ×{}",
            recipe.output.item.display_name(),
            total
        ));
        session.push_event(GameEvent::Craft);
    }
    outcome
}

/// Applique les actions de l'interface d'un coffre ouvert.
///
/// Renvoie vrai si le coffre vient d'être fermé (la souris doit alors être recapturée).
pub(super) fn apply_chest_action(session: &mut Session, action: &ChestAction) -> bool {
    let Some(pos) = session.open_chest else {
        return false;
    };
    if session.chests.get(pos).is_none() {
        session.open_chest = None;
        return true;
    }
    if let Some(index) = action.take_from_chest
        && let Some(state) = session.chests.get_mut(pos)
    {
        let _ = state.move_slot_to_inventory(index, &mut session.player.inventory);
    }
    if let Some(index) = action.put_in_chest
        && let Some(state) = session.chests.get_mut(pos)
    {
        let _ = state.move_inventory_slot(index, &mut session.player.inventory);
    }
    if action.take_all {
        let gains = session.chests.take_all(pos, &mut session.player.inventory);
        if !gains.is_empty() {
            session.set_toast(format!("Récupéré : {}", describe_gains(&gains)));
            session.push_event(GameEvent::Pickup);
        }
    }
    if action.close {
        session.open_chest = None;
        return true;
    }
    false
}

/// Bloc sous les pieds du joueur (matériau du son de pas).
fn block_below(world: &World, feet: Vec3) -> Block {
    let cell = feet_center(feet - Vec3::new(0.0, 0.1, 0.0));
    Block::from_id(world.get_block(cell.x, cell.y, cell.z)).unwrap_or(Block::Dirt)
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
        &session.chests,
        &session.clock,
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
        if session.player.take_damage(attack.damage, attack.from) {
            session.push_event(GameEvent::Hurt);
        }
    }
    if session.player.is_dead() {
        session
            .drops
            .scatter_inventory(session.player.position, &mut session.player.inventory);
        session.mining = None;
        session.target_outline = None;
        session.open_chest = None;
        true
    } else {
        false
    }
}

/// Fait réapparaître le joueur au point de spawn, en pleine santé (bouton de l'écran de mort).
pub(super) fn respawn_player(session: &mut Session) {
    let spawn = session.world.spawn_point();
    session.player.respawn(spawn);
    session.open_chest = None;
    session.camera.yaw = 0.0;
    session.set_toast("Vous vous réveillez à l'orée de la forêt…");
}

/// Ajoute de l'expérience au joueur. Un gain de niveau affiche toujours un message ;
/// `announce` affiche aussi le montant gagné sinon.
pub(super) fn award_xp(session: &mut Session, amount: u64, announce: bool) {
    if amount == 0 {
        return;
    }
    let levels = session.player.add_xp(amount);
    if levels > 0 {
        session.set_toast(format!(
            "Niveau {} ! (+{} XP)",
            session.player.experience.level(),
            amount
        ));
    } else if announce {
        session.set_toast(format!("+{amount} XP"));
    }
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
    let creature_hit = session
        .creatures
        .raycast(origin, pose.forward, REACH_CREATURES);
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
    if input.was_mouse_pressed(MOUSE_LEFT)
        && creature_first
        && session.player.attack_cooldown <= 0.0
    {
        if let Some((index, _)) = creature_hit {
            let damage = session.player.attack_damage();
            session.player.attack_cooldown = 0.38;
            session.player.attack_anim = 1.0;
            let kind = session
                .creatures
                .list()
                .get(index)
                .map(|creature| creature.kind);
            let kind_name = kind.map(|kind| kind.display_name()).unwrap_or("Créature");
            let xp = kind.map_or(0, |kind| kind.xp_reward());
            let drops = session.creatures.hit(index, damage, origin);
            let killed = drops.is_some();
            if let Some(kind) = kind {
                session.push_event(GameEvent::CreatureHit(kind));
                if killed {
                    session.push_event(GameEvent::CreatureKilled(kind));
                }
            }
            if let Some(drops) = drops {
                let mut gains = Vec::new();
                for (item, count) in drops {
                    let leftover = session.player.inventory.add_item(item, count);
                    let gained = count - leftover;
                    if gained > 0 {
                        gains.push(format!("{} ×{}", item.display_name(), gained));
                    }
                }
                let xp_suffix = if xp > 0 {
                    format!(" · +{xp} XP")
                } else {
                    String::new()
                };
                if gains.is_empty() {
                    session.set_toast(format!("{kind_name} vaincu{xp_suffix}"));
                } else {
                    session.set_toast(format!(
                        "{kind_name} vaincu : {}{xp_suffix}",
                        gains.join(", ")
                    ));
                }
            }
            if killed && xp > 0 {
                // Le message de victoire contient déjà le montant ; seul un niveau gagné
                // remplace la notification.
                award_xp(session, xp, false);
            }
        }
    }

    // Minage : maintenir le clic gauche sur un bloc.
    if input.is_mouse_down(MOUSE_LEFT) && !creature_first {
        let mut tick_block: Option<Block> = None;
        let mut broken_block: Option<Block> = None;
        if let Some(hit) = block_hit {
            if let Some(block) = Block::from_id(session.world.get_block(
                hit.block.x,
                hit.block.y,
                hit.block.z,
            ))
            .filter(|block| block.is_breakable())
            {
                let mining_time = session.player.mining_time_for(block).max(0.05);
                let mut started = false;
                let entry = match &mut session.mining {
                    Some(state) if state.block == hit.block => state,
                    other => {
                        *other = Some(MiningState {
                            block: hit.block,
                            progress: 0.0,
                        });
                        started = true;
                        other.as_mut().expect("état de minage créé")
                    }
                };
                if entry.progress <= 0.0 {
                    session.player.attack_anim = 1.0;
                }
                let ticks_before = (entry.progress * 3.0).floor() as i32;
                entry.progress += dt / mining_time;
                let ticks_after = (entry.progress * 3.0).floor() as i32;
                if started || (entry.progress < 1.0 && ticks_after > ticks_before) {
                    tick_block = Some(block);
                }
                if entry.progress >= 1.0 {
                    if session.world.set_block(
                        hit.block.x,
                        hit.block.y,
                        hit.block.z,
                        Block::Air.id(),
                    ) {
                        let mut chest_spilled = false;
                        if block == Block::Chest {
                            if let Some(state) = session.chests.remove(hit.block) {
                                for (spill_index, stack) in
                                    state.slots().iter().flatten().enumerate()
                                {
                                    let offset_x = ((spill_index % 3) as f32 - 1.0) * 0.18;
                                    let offset_z = (((spill_index / 3) % 3) as f32 - 1.0) * 0.18;
                                    session.drops.spawn(
                                        stack.item,
                                        stack.count,
                                        Vec3::new(
                                            hit.block.x as f32 + 0.5 + offset_x,
                                            hit.block.y as f32 + 0.35,
                                            hit.block.z as f32 + 0.5 + offset_z,
                                        ),
                                    );
                                    chest_spilled = true;
                                }
                            }
                            if session.open_chest == Some(hit.block) {
                                session.open_chest = None;
                            }
                        }
                        if let Some(item) = ItemId::from_block(block) {
                            let mut full = session.player.inventory.add_item(item, 1) > 0;
                            let mut berries = false;
                            if block == Block::Leaves
                                && leaves_give_berries(
                                    session.world.seed(),
                                    hit.block.x,
                                    hit.block.y,
                                    hit.block.z,
                                )
                            {
                                if session.player.inventory.add_item(ItemId::Berries, 1) > 0 {
                                    full = true;
                                } else {
                                    berries = true;
                                }
                            }
                            if full {
                                session.set_toast("Inventaire plein !");
                            } else if berries {
                                session.set_toast("Baies récoltées ×1");
                            }
                        }
                        // Miner un minerai rapporte de l'expérience.
                        let xp = mining_xp(block);
                        if xp > 0 {
                            award_xp(session, xp, true);
                        }
                        if chest_spilled {
                            session.set_toast("Contenu du coffre lâché au sol");
                        }
                        session.player.attack_anim = 1.0;
                        broken_block = Some(block);
                    }
                    session.mining = None;
                }
            } else {
                session.mining = None;
            }
        } else {
            session.mining = None;
        }
        if let Some(block) = tick_block {
            session.push_event(GameEvent::MineTick(block));
        }
        if let Some(block) = broken_block {
            session.push_event(GameEvent::BreakBlock(block));
        }
    } else {
        session.mining = None;
    }

    // Clic droit : ouvrir un coffre visé à portée, sinon nourrir ou tondre un Sylvain visé,
    // sinon manger l'aliment sélectionné, sinon poser un bloc.
    if input.was_mouse_pressed(MOUSE_RIGHT) {
        if !creature_first
            && let Some(hit) = block_hit
            && session
                .world
                .get_block(hit.block.x, hit.block.y, hit.block.z)
                == Block::Chest.id()
        {
            let _ = session
                .chests
                .open_or_create(session.world.seed(), hit.block);
            session.open_chest = Some(hit.block);
            session.inventory_open = false;
            session.mining = None;
            session.player.attack_anim = 0.6;
            return;
        }
        let selected_index = session.player.selected;
        let item = session
            .player
            .inventory
            .selected(selected_index)
            .map(|stack| stack.item);
        let sylvain_hit = if creature_first {
            creature_hit.and_then(|(index, _)| {
                let creature = session.creatures.list().get(index)?;
                (creature.kind == CreatureKind::Sylvain).then_some(index)
            })
        } else {
            None
        };
        if let Some(index) = sylvain_hit {
            if item == Some(ItemId::Berries) {
                if session.creatures.feed(index) {
                    session.player.inventory.consume_selected(selected_index);
                    session.set_toast("Sylvain nourri avec des baies");
                    session.push_event(GameEvent::Feed);
                } else {
                    session.set_toast("Ce Sylvain n'a plus faim");
                }
                return;
            }
            if item.is_none_or(|item| item.food_nutrition().is_none()) {
                if !session.player.inventory.can_add(ItemId::SylvainWool, 1) {
                    session.set_toast("Inventaire plein !");
                } else if session.creatures.shear(index) {
                    session.player.inventory.add_item(ItemId::SylvainWool, 1);
                    session.player.attack_anim = 0.6;
                    session.set_toast("Laine tondue ×1 (repousse en 2 min)");
                    session.push_event(GameEvent::HarvestWool);
                } else {
                    session.set_toast("Ce Sylvain n'a pas de laine à tondre");
                }
                return;
            }
        }
        if let Some(item) = item {
            if let Some(nutrition) = item.food_nutrition() {
                if session.player.survival.eat(nutrition) {
                    session.player.inventory.consume_selected(selected_index);
                    session.set_toast(format!(
                        "Mangé : {} (+{:.0} faim)",
                        item.display_name(),
                        nutrition
                    ));
                    session.push_event(GameEvent::Eat);
                } else {
                    session.set_toast("Vous n'avez plus faim");
                }
            } else if let (Some(block), Some(hit)) = (item.block(), block_hit) {
                let place = hit.place_at;
                let inside_world = (0..astral_engine::world::WORLD_HEIGHT).contains(&place.y);
                let target = session.world.get_block(place.x, place.y, place.z);
                // Poser dans une case vide ou dans l'eau est autorisé : le bloc remplace l'eau.
                let target_is_water = Block::from_id(target).is_some_and(|block| block.is_water());
                if inside_world && (target == Block::Air.id() || target_is_water) {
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
                        if block == Block::Chest {
                            session.chests.insert_empty(place);
                        }
                        let was_near = session.near_workbench;
                        refresh_workbench(session);
                        if block == Block::CraftingTable && session.near_workbench && !was_near {
                            session.set_toast(
                                "Établi à proximité : recettes avancées disponibles (E)",
                            );
                        }
                        session.push_event(GameEvent::PlaceBlock(block));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::streaming::LOAD_MESHES_PER_FRAME;
    use super::super::test_support::TempDir;
    use super::*;
    use crate::chests::{ChestState, loot_for_chest};
    use crate::gameplay::creature::CreatureKind;
    use crate::inventory::{Inventory, ItemStack};
    use crate::player::MAX_HEALTH;
    use crate::survival::Survival;
    use winit::event::MouseButton;

    fn test_session() -> Session {
        let mut world = World::new("test", 2026, 2);
        let center = feet_center(world.spawn_point());
        world.update_streaming(center, usize::MAX);
        let player = Player::new(world.spawn_point());
        let mut session = Session::new(None, world, player, WorldClock::new(8.0, 900.0));
        // Tests déterministes et rapides : streaming synchrone, sans pool de threads.
        session.streaming = StreamingRuntime::synchronous();
        session.loading = false;
        refresh_workbench(&mut session);
        session
    }

    #[test]
    fn loading_progress_reaches_full_when_queue_and_meshes_are_empty() {
        let mut session = test_session();
        assert_eq!(session.loading_progress(), 1.0, "partie chargée : 100 %");
        let _ = session.world.take_dirty_meshes_limited(usize::MAX);
        session.loading = true;
        assert_eq!(
            session.loading_progress(),
            1.0,
            "file vide et maillages pris : 100 %, pas de retour à zéro"
        );
    }

    #[test]
    fn f5_cycles_camera_modes_only_while_playing() {
        let mut session = test_session();
        assert_eq!(session.camera_mode, CameraMode::ThirdPerson);
        assert_eq!(handle_session_key(&mut session, KeyCode::F5), Some(true));
        assert_eq!(session.camera_mode, CameraMode::FirstPerson);
        let (toast, _) = session.toast.as_ref().expect("message de caméra");
        assert!(toast.contains("première personne"), "message : {toast}");
        assert_eq!(handle_session_key(&mut session, KeyCode::F5), Some(true));
        assert_eq!(session.camera_mode, CameraMode::FrontView);
        assert_eq!(handle_session_key(&mut session, KeyCode::F5), Some(true));
        assert_eq!(session.camera_mode, CameraMode::ThirdPerson);

        // En pause ou mort, F5 ne change rien.
        session.paused = true;
        assert_eq!(handle_session_key(&mut session, KeyCode::F5), None);
        assert_eq!(session.camera_mode, CameraMode::ThirdPerson);
        session.paused = false;
        session.player.health = 0.0;
        assert_eq!(handle_session_key(&mut session, KeyCode::F5), None);
        assert_eq!(session.camera_mode, CameraMode::ThirdPerson);
    }

    #[test]
    fn mining_ores_grants_experience_and_fills_the_bar() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 4);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::CoalOre.id())
        );
        let mut mine = InputState::new();
        mine.set_mouse_button(MouseButton::Left, true);
        let mut broken = false;
        for _ in 0..180 {
            handle_interactions(&mut session, pose, &mine, 1.0 / 60.0);
            if session
                .take_events()
                .contains(&GameEvent::BreakBlock(Block::CoalOre))
            {
                broken = true;
                break;
            }
            mine.end_frame();
        }
        assert!(broken, "le minerai doit être cassé");
        assert_eq!(session.player.experience.xp, 2);
        let (toast, _) = session.toast.as_ref().expect("message d'expérience");
        assert!(toast.contains("+2 XP"), "message : {toast}");

        // Casser un bloc ordinaire ne donne rien.
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Dirt.id())
        );
        let mut mine = InputState::new();
        mine.set_mouse_button(MouseButton::Left, true);
        for _ in 0..90 {
            handle_interactions(&mut session, pose, &mine, 1.0 / 60.0);
            mine.end_frame();
            if session.world.get_block(target.x, target.y, target.z) == Block::Air.id() {
                break;
            }
        }
        assert_eq!(session.player.experience.xp, 2);
    }

    #[test]
    fn killing_creatures_grants_experience_and_levels_up() {
        let (mut session, pose) = sky_session();
        session.player.experience.xp = 28;
        session
            .creatures
            .spawn_at(CreatureKind::Sylvain, Vec3::new(8.5, 60.4, 5.5));
        let mut input = InputState::new();
        // Le Sylvain a 8 PV : deux coups d'épée (5 dégâts) le tuent.
        session.player.inventory.add_item(ItemId::StoneSword, 1);
        session.player.selected = 0;
        let mut kills = 0;
        for _ in 0..4 {
            session.player.attack_cooldown = 0.0;
            input.set_mouse_button(MouseButton::Left, false);
            input.end_frame();
            input.set_mouse_button(MouseButton::Left, true);
            handle_interactions(&mut session, pose, &input, 1.0 / 60.0);
            input.end_frame();
            if session.creatures.list().is_empty() {
                kills += 1;
                break;
            }
        }
        assert_eq!(kills, 1, "le Sylvain doit être tué");
        // 28 + 2 = 30 XP : passage au niveau 2.
        assert_eq!(session.player.experience.xp, 30);
        assert_eq!(session.player.experience.level(), 2);
        let (toast, _) = session.toast.as_ref().expect("message de niveau");
        assert!(toast.contains("Niveau 2"), "message : {toast}");
    }

    #[test]
    fn session_water_flows_when_a_block_is_removed() {
        let mut session = test_session();
        let spawn = session.world.spawn_point();
        let (cx, cz) = (spawn.x.floor() as i32, spawn.z.floor() as i32);
        let y = 55;
        for x in (cx - 2)..=(cx + 12) {
            for z in (cz - 2)..=(cz + 2) {
                for clear in (y + 1)..=(y + 4) {
                    let _ = session.world.set_block(x, clear, z, Block::Air.id());
                }
                let _ = session.world.set_block(x, y, z, Block::Stone.id());
            }
        }
        assert!(session.world.set_block(cx, y + 1, cz, Block::Water.id()));
        // Laisse la physique avancer en jeu.
        let idle = InputState::new();
        session.player.position = Vec3::new(spawn.x, y as f32 + 2.0, spawn.z);
        for _ in 0..120 {
            update_session(&mut session, &idle, 0.05, 0.0026, true);
        }
        assert_eq!(
            session.world.get_block(cx + 3, y + 1, cz),
            Block::water_flow(3).unwrap().id(),
            "l'eau doit couler à trois blocs de la source"
        );
    }

    #[test]
    fn sessions_are_built_from_new_world_and_loaded_game() {
        let new = new_session("Monde".to_string(), 42, 2, 9.5, 600.0);
        assert_eq!(new.world.name(), "Monde");
        assert_eq!(new.world.seed(), 42);
        assert!(new.loading);
        assert!(new.dir_name.is_none());
        assert_eq!(new.clock.hour(), 9.5);
        assert_eq!(new.clock.day_length(), 600.0);
        let (toast, _) = new.toast.as_ref().expect("message de bienvenue");
        assert!(toast.contains("Bienvenue"), "message : {toast}");

        // Partie chargée avec une heure sauvegardée : l'heure est restaurée.
        let loaded = session_from_loaded(
            LoadedGame {
                dir_name: "monde".to_string(),
                world: World::new("Monde", 42, 2),
                player: None,
                creatures: Vec::new(),
                chests: Vec::new(),
                world_time: Some(21.25),
            },
            8.0,
            900.0,
        );
        assert_eq!(loaded.dir_name.as_deref(), Some("monde"));
        assert!(loaded.loading);
        assert_eq!(loaded.clock.hour(), 21.25);
        assert!(loaded.clock.is_night());
        let (toast, _) = loaded.toast.as_ref().expect("message de chargement");
        assert_eq!(toast, "Partie chargée");

        // Ancienne sauvegarde v0.1.x sans heure : heure de départ configurée.
        let old = session_from_loaded(
            LoadedGame {
                dir_name: "ancien".to_string(),
                world: World::new("Ancien", 7, 2),
                player: None,
                creatures: Vec::new(),
                chests: Vec::new(),
                world_time: None,
            },
            7.5,
            1200.0,
        );
        assert_eq!(old.clock.hour(), 7.5);
        assert_eq!(old.clock.day_length(), 1200.0);
    }

    #[test]
    fn initial_loading_finishes_with_the_threaded_streamer() {
        let mut session = new_session("test".to_string(), 2026, 2, 8.0, 900.0);
        assert!(
            session.streaming.is_async(),
            "le pool de threads doit être actif pour ce test"
        );
        let started = std::time::Instant::now();
        let mut frames = 0usize;
        while session.loading {
            let _ = advance_loading(&mut session);
            let _ = session
                .world
                .take_dirty_meshes_limited(LOAD_MESHES_PER_FRAME);
            finish_loading_if_ready(&mut session);
            frames += 1;
            assert!(
                frames < 20_000 && started.elapsed() < std::time::Duration::from_secs(30),
                "chargement bloqué après {frames} trames : {:?}",
                session.world.stream_stats()
            );
            if session.loading {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        assert!(frames > 0);
        assert!(session.input_locked());
        assert!(session.world.is_streaming_idle());
        assert!(!session.world.has_pending_meshes());
        assert!(session.world.loaded_chunk_count() > 0);
    }

    #[test]
    fn session_starts_loading_and_ignores_gameplay_input_until_ready() {
        let world = World::new("test", 2026, 2);
        let player = Player::new(world.spawn_point());
        let mut session = Session::new(None, world, player, WorldClock::new(8.0, 900.0));
        session.streaming = StreamingRuntime::synchronous();
        assert!(session.loading);
        assert!(
            !session.input_locked(),
            "pas de commandes pendant le chargement"
        );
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
        assert!(
            slot.is_none(),
            "la session est retirée après la sauvegarde de sortie"
        );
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
        assert_eq!(
            session.player.position, spot,
            "pas de téléportation immédiate"
        );
        assert_eq!(session.camera.yaw, 0.9);
        assert!(
            session
                .player
                .inventory
                .slots()
                .iter()
                .all(|slot| slot.is_none())
        );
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
        assert!(session.take_events().contains(&GameEvent::Hurt));
        assert!(session.player.is_dead());
        assert_eq!(session.drops.len(), 3);
        assert_eq!(session.player.inventory.count_item(ItemId::Planks), 0);

        // Le joueur réapparaît : les objets finissent de tomber puis sont ramassés à portée
        // pendant une trame de jeu (ce qui émet l'événement Pickup).
        respawn_player(&mut session);
        for _ in 0..90 {
            session.drops.update(1.0 / 60.0, &session.world);
        }
        let idle = InputState::new();
        update_session(&mut session, &idle, 1.0 / 60.0, 0.0026, true);
        let events = session.take_events();
        assert!(
            events.contains(&GameEvent::Pickup),
            "événements : {events:?}"
        );
        let (message, _) = session.toast.as_ref().expect("message de ramassage");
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
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Stone.id())
        );

        // Le bloc est à 3,5 blocs des yeux du joueur, mais à 8,7 blocs de la caméra.
        let face = Vec3::new(8.5, eye.y, 5.0);
        let from_player = (face - eye).length();
        let from_camera = (face - pose.eye).length();
        assert!(
            (from_player - 3.5).abs() < 1e-3,
            "distance joueur = {from_player}"
        );
        assert!(from_player <= REACH_BLOCKS);
        assert!(
            from_camera > REACH_BLOCKS,
            "distance caméra = {from_camera}"
        );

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
        assert!(
            session
                .creatures
                .raycast(pose.eye, pose.forward, REACH_CREATURES)
                .is_none()
        );

        let mut input = InputState::new();
        input.set_mouse_button(MouseButton::Left, true);
        let health_before = session.creatures.list()[0].health;
        handle_interactions(&mut session, pose, &input, 1.0 / 60.0);
        assert!(
            session.target_outline.is_none(),
            "la créature masque le bloc"
        );
        assert!(
            session.creatures.list()[0].health < health_before,
            "la créature doit être touchée"
        );
        assert!(session.player.attack_cooldown > 0.0);
        assert!(
            session
                .take_events()
                .contains(&GameEvent::CreatureHit(CreatureKind::Sylvain))
        );
    }

    #[test]
    fn workbench_proximity_follows_place_break_move_and_respawn() {
        let mut session = test_session();
        let spawn = session.world.spawn_point();
        let feet = feet_center(session.player.position);
        let table = IVec3::new(feet.x + 2, feet.y, feet.z);
        assert!(!session.near_workbench);

        // Pose de l'établi à portée : les recettes avancées se débloquent.
        let _ = session
            .world
            .set_block(table.x, table.y, table.z, Block::Air.id());
        assert!(
            session
                .world
                .set_block(table.x, table.y, table.z, Block::CraftingTable.id())
        );
        refresh_workbench(&mut session);
        assert!(
            session.near_workbench,
            "établi à 2 blocs : recettes débloquées"
        );

        // Casse de l'établi : les recettes avancées se re-verrouillent.
        assert!(
            session
                .world
                .set_block(table.x, table.y, table.z, Block::Air.id())
        );
        refresh_workbench(&mut session);
        assert!(
            !session.near_workbench,
            "établi cassé : recettes verrouillées"
        );

        // Éloignement du joueur.
        assert!(
            session
                .world
                .set_block(table.x, table.y, table.z, Block::CraftingTable.id())
        );
        refresh_workbench(&mut session);
        assert!(session.near_workbench);
        session.player.position = spawn + Vec3::new(12.0, 0.0, 0.0);
        refresh_workbench(&mut session);
        assert!(
            !session.near_workbench,
            "joueur éloigné : recettes verrouillées"
        );

        // Retour près de l'établi, puis réapparition ailleurs.
        session.player.position = spawn;
        refresh_workbench(&mut session);
        assert!(session.near_workbench);
        let far_spawn = spawn + Vec3::new(24.0, 0.0, 0.0);
        session.player.respawn(far_spawn);
        refresh_workbench(&mut session);
        assert!(
            !session.near_workbench,
            "réapparu loin : recettes verrouillées"
        );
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
        assert!(
            saves.list_worlds().is_empty(),
            "pas de sauvegarde pendant le chargement"
        );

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
    fn world_clock_advances_only_while_playing_and_is_saved() {
        let temp = TempDir::new("clock");
        let saves = SaveManager::new(&temp.0);
        let mut session = test_session();
        let start = session.clock.hour();
        let idle = InputState::new();

        // 1 s réelle avance de 24/900 h (journée de 15 minutes).
        update_session(&mut session, &idle, 1.0, 0.0026, true);
        let after = session.clock.hour();
        assert!(
            (after - start - 24.0 / 900.0).abs() < 1e-4,
            "heure {after} (départ {start})"
        );

        // Pause, inventaire ouvert et mort : le temps du monde s'arrête.
        session.paused = true;
        update_session(&mut session, &idle, 1.0, 0.0026, true);
        assert_eq!(session.clock.hour(), after, "pause");
        session.paused = false;
        session.inventory_open = true;
        update_session(&mut session, &idle, 1.0, 0.0026, true);
        assert_eq!(session.clock.hour(), after, "inventaire");
        session.inventory_open = false;
        session.player.health = 0.0;
        update_session(&mut session, &idle, 1.0, 0.0026, true);
        assert_eq!(session.clock.hour(), after, "mort");

        // Sauvegarde : l'heure est écrite dans world.json et relue avec la partie.
        session.player.health = MAX_HEALTH;
        session.clock = WorldClock::new(19.75, 900.0);
        save_session(&mut session, &saves);
        let dir = session
            .dir_name
            .clone()
            .expect("dossier de sauvegarde créé");
        let loaded = crate::gameplay::load_game(&saves, &dir, 2).unwrap();
        assert_eq!(loaded.world_time, Some(19.75));
    }

    #[test]
    fn update_session_unlocks_cursor_when_player_is_dead() {
        let mut session = test_session();
        let input = InputState::new();
        let alive = update_session(&mut session, &input, 1.0 / 60.0, 0.0026, true);
        assert!(!alive.unlock_cursor);

        session.player.health = 0.0;
        let dead = update_session(&mut session, &input, 1.0 / 60.0, 0.0026, true);
        assert!(
            dead.unlock_cursor,
            "la souris est libérée pour l'écran de mort"
        );
        assert!(!dead.upload_meshes);
    }

    #[test]
    fn keys_toggle_pause_inventory_and_respawn_dead_player() {
        let mut session = test_session();

        // Échap : ouvre la pause, puis la ferme.
        assert_eq!(
            handle_session_key(&mut session, KeyCode::Escape),
            Some(false)
        );
        assert!(session.paused);
        assert_eq!(
            handle_session_key(&mut session, KeyCode::Escape),
            Some(true)
        );
        assert!(!session.paused);

        // E : ouvre l'inventaire, puis le ferme ; Échap ferme d'abord l'inventaire.
        assert_eq!(handle_session_key(&mut session, KeyCode::KeyE), Some(false));
        assert!(session.inventory_open);
        assert_eq!(
            handle_session_key(&mut session, KeyCode::Escape),
            Some(true)
        );
        assert!(!session.inventory_open);
        assert!(
            !session.paused,
            "Échap ferme l'inventaire avant d'ouvrir la pause"
        );

        // E est ignoré pendant la pause.
        assert_eq!(handle_session_key(&mut session, KeyCode::KeyE), Some(false));
        session.paused = true;
        assert_eq!(handle_session_key(&mut session, KeyCode::KeyE), None);
        assert!(
            session.inventory_open,
            "inventaire inchangé pendant la pause"
        );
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
        assert!(session.take_events().contains(&GameEvent::Craft));
        assert_eq!(session.player.inventory.count_item(ItemId::Planks), 4);
        assert_eq!(session.player.inventory.count_item(ItemId::Log), 1);
        assert_eq!(out.crafted_times, 1);
        let (toast, _) = session.toast.as_ref().expect("message de fabrication");
        assert!(toast.contains("Planches ×4"), "message : {toast}");

        // Fabrication par lot : 4 demandées, 3 possibles avec 3 bûches.
        session.player.inventory.add_item(ItemId::Log, 2);
        let out = apply_playing_actions(
            &mut session,
            &default_death,
            &default_pause,
            &InventoryAction {
                craft: Some(0),
                amount: 4,
                ..Default::default()
            },
            &saves,
        );
        assert_eq!(out.crafted, Some(0));
        assert_eq!(out.crafted_times, 3);
        assert_eq!(session.player.inventory.count_item(ItemId::Planks), 16);
        assert_eq!(session.player.inventory.count_item(ItemId::Log), 0);
        let (toast, _) = session.toast.as_ref().expect("message de lot");
        assert!(toast.contains("Planches ×12"), "message : {toast}");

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

    #[test]
    fn update_session_emits_jump_land_step_and_hurt_events() {
        let mut session = test_session();
        let idle = InputState::new();
        // Se poser au sol.
        for _ in 0..120 {
            update_session(&mut session, &idle, 1.0 / 60.0, 0.0026, true);
            session.take_events();
        }
        assert!(session.player.on_ground, "le joueur doit atterrir au spawn");

        // Saut puis atterrissage.
        let mut input = InputState::new();
        input.set_key(KeyCode::Space, true);
        update_session(&mut session, &input, 1.0 / 60.0, 0.0026, true);
        let events = session.take_events();
        assert!(events.contains(&GameEvent::Jump), "événements : {events:?}");
        input.end_frame();
        input.set_key(KeyCode::Space, false);
        let mut landed = false;
        for _ in 0..180 {
            update_session(&mut session, &input, 1.0 / 60.0, 0.0026, true);
            if session.take_events().contains(&GameEvent::Land) {
                landed = true;
                break;
            }
        }
        assert!(landed, "le joueur doit retomber et émettre Land");

        // Marche : au moins un pas.
        let mut walk = InputState::new();
        walk.set_key(KeyCode::KeyW, true);
        let mut steps = Vec::new();
        for _ in 0..120 {
            update_session(&mut session, &walk, 1.0 / 60.0, 0.0026, true);
            for event in session.take_events() {
                if let GameEvent::Step(block) = event {
                    steps.push(block);
                }
            }
        }
        assert!(
            !steps.is_empty(),
            "la marche doit produire des sons de pas (position {:?})",
            session.player.position
        );

        // Dégâts : un coup valide émet Hurt ; un coup pendant l'invulnérabilité non.
        let spawn = session.world.spawn_point();
        let spot = spawn + Vec3::new(1.5, 0.0, 0.0);
        session.player.position = spot;
        let attack = AttackEvent {
            damage: 1.0,
            from: spot + Vec3::new(1.0, 0.0, 0.0),
        };
        apply_attacks(&mut session, &[attack]);
        assert!(session.take_events().contains(&GameEvent::Hurt));
        apply_attacks(&mut session, &[attack]);
        assert!(!session.take_events().contains(&GameEvent::Hurt));
    }

    #[test]
    fn mining_emits_tick_and_break_events() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 4);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Stone.id())
        );
        let mut mine = InputState::new();
        mine.set_mouse_button(MouseButton::Left, true);
        let mut events = Vec::new();
        for _ in 0..90 {
            handle_interactions(&mut session, pose, &mine, 1.0 / 60.0);
            events.extend(session.take_events());
            mine.end_frame();
            if session.world.get_block(target.x, target.y, target.z) == Block::Air.id() {
                break;
            }
        }
        assert_eq!(
            session.world.get_block(target.x, target.y, target.z),
            Block::Air.id(),
            "le bloc doit être cassé"
        );
        assert!(
            events.contains(&GameEvent::MineTick(Block::Stone)),
            "événements : {events:?}"
        );
        assert!(
            events.contains(&GameEvent::BreakBlock(Block::Stone)),
            "événements : {events:?}"
        );
        assert_eq!(session.player.inventory.count_item(ItemId::Stone), 1);
    }

    #[test]
    fn mining_each_ore_gives_its_raw_item() {
        let cases = [
            (Block::CoalOre, ItemId::Coal),
            (Block::IronOre, ItemId::RawIron),
            (Block::CopperOre, ItemId::RawCopper),
            (Block::GoldOre, ItemId::RawGold),
        ];
        for (ore, item) in cases {
            let (mut session, pose) = sky_session();
            let target = IVec3::new(8, 61, 4);
            assert!(
                session
                    .world
                    .set_block(target.x, target.y, target.z, ore.id())
            );
            let mut mine = InputState::new();
            mine.set_mouse_button(MouseButton::Left, true);
            let mut broken = false;
            for _ in 0..180 {
                handle_interactions(&mut session, pose, &mine, 1.0 / 60.0);
                let events = session.take_events();
                if events.contains(&GameEvent::BreakBlock(ore)) {
                    broken = true;
                    break;
                }
                mine.end_frame();
            }
            assert!(broken, "{ore:?} doit être cassé");
            assert_eq!(
                session.world.get_block(target.x, target.y, target.z),
                Block::Air.id()
            );
            assert_eq!(
                session.player.inventory.count_item(item),
                1,
                "{ore:?} doit donner {item:?}"
            );
        }
    }

    #[test]
    fn placing_a_block_emits_place_event() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 4);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Stone.id())
        );
        session.player.inventory.add_item(ItemId::Stone, 1);
        let mut place = InputState::new();
        place.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &place, 1.0 / 60.0);
        let events = session.take_events();
        assert!(
            events.contains(&GameEvent::PlaceBlock(Block::Stone)),
            "événements : {events:?}"
        );
        assert_eq!(session.world.get_block(8, 61, 5), Block::Stone.id());
        assert_eq!(session.player.inventory.count_item(ItemId::Stone), 0);
    }

    #[test]
    fn targeting_crosses_water_and_reaches_the_solid_block_behind() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 3);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Stone.id())
        );
        for z in 4..=6 {
            assert!(
                session.world.set_block(8, 61, z, Block::Water.id()),
                "colonne d'eau posée en z = {z}"
            );
        }
        let input = InputState::new();
        handle_interactions(&mut session, pose, &input, 1.0 / 60.0);
        assert_eq!(
            session.target_outline,
            Some(target),
            "l'eau ne doit pas arrêter le rayon de visée"
        );
    }

    #[test]
    fn placing_a_block_replaces_water_and_targets_through_water() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 3);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Stone.id())
        );
        for z in 4..=6 {
            assert!(
                session.world.set_block(8, 61, z, Block::Water.id()),
                "colonne d'eau posée en z = {z}"
            );
        }
        session.player.inventory.add_item(ItemId::Stone, 1);
        let mut place = InputState::new();
        place.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &place, 1.0 / 60.0);
        let events = session.take_events();
        assert!(
            events.contains(&GameEvent::PlaceBlock(Block::Stone)),
            "événements : {events:?}"
        );
        assert_eq!(
            session.world.get_block(8, 61, 4),
            Block::Stone.id(),
            "le bloc posé remplace l'eau"
        );
        assert_eq!(session.world.get_block(8, 61, 5), Block::Water.id());
        assert_eq!(session.player.inventory.count_item(ItemId::Stone), 0);
    }

    #[test]
    fn eating_restores_hunger_and_is_refused_when_nearly_full() {
        let (mut session, pose) = sky_session();
        session.player.survival = Survival::from_values(40.0, 100.0);
        session.player.inventory.add_item(ItemId::Berries, 2);
        session.player.selected = 0;

        // Clic droit sur l'aliment sélectionné : une baie consommée, faim restaurée.
        let mut eat = InputState::new();
        eat.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &eat, 1.0 / 60.0);
        assert_eq!(session.player.inventory.count_item(ItemId::Berries), 1);
        assert_eq!(session.player.survival.hunger, 52.0);
        let events = session.take_events();
        assert!(events.contains(&GameEvent::Eat), "événements : {events:?}");
        let (toast, _) = session.toast.as_ref().expect("retour visuel");
        assert!(toast.contains("Baies"), "message : {toast}");

        // Faim presque pleine : l'aliment est refusé et reste dans l'inventaire.
        session.player.survival = Survival::from_values(96.0, 100.0);
        let mut again = InputState::new();
        again.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &again, 1.0 / 60.0);
        assert_eq!(session.player.inventory.count_item(ItemId::Berries), 1);
        assert_eq!(session.player.survival.hunger, 96.0);
        assert!(!session.take_events().contains(&GameEvent::Eat));
        let (toast, _) = session.toast.as_ref().expect("message de refus");
        assert!(toast.contains("plus faim"), "message : {toast}");
    }

    #[test]
    fn breaking_leaves_of_a_berry_block_drops_berries() {
        let (mut session, _) = sky_session();
        let seed = session.world.seed();
        let eye = session.player.eye_anchor();
        // Cherche une cellule de feuilles à portée qui donne une baie (déterministe).
        let mut target = None;
        for z in 3..=14 {
            if leaves_give_berries(seed, 8, 61, z)
                && session.world.get_block(8, 61, z) == Block::Air.id()
            {
                target = Some(IVec3::new(8, 61, z));
                break;
            }
        }
        let target = target.expect("une cellule de feuilles donne une baie");
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Leaves.id())
        );
        let center = Vec3::new(
            target.x as f32 + 0.5,
            target.y as f32 + 0.5,
            target.z as f32 + 0.5,
        );
        let pose = CameraPose {
            eye,
            target: center,
            forward: (center - eye).normalize(),
        };
        let mut mine = InputState::new();
        mine.set_mouse_button(MouseButton::Left, true);
        for _ in 0..30 {
            handle_interactions(&mut session, pose, &mine, 1.0 / 60.0);
            mine.end_frame();
            if session.world.get_block(target.x, target.y, target.z) == Block::Air.id() {
                break;
            }
        }
        assert_eq!(
            session.world.get_block(target.x, target.y, target.z),
            Block::Air.id(),
            "le bloc de feuilles doit être cassé"
        );
        assert_eq!(session.player.inventory.count_item(ItemId::Leaves), 1);
        assert_eq!(session.player.inventory.count_item(ItemId::Berries), 1);
        let (toast, _) = session.toast.as_ref().expect("message de récolte");
        assert!(toast.contains("Baies"), "message : {toast}");
    }

    #[test]
    fn starvation_damages_health_and_death_drops_inventory() {
        let mut session = test_session();
        session.player.inventory.add_item(ItemId::Dirt, 4);
        session.player.survival = Survival::from_values(0.0, 100.0);
        session.player.health = 0.05;
        let before = session.player.health;
        let idle = InputState::new();
        update_session(&mut session, &idle, 1.0 / 60.0, 0.0026, true);
        assert!(
            session.player.health < before,
            "la famine doit entamer la santé"
        );
        for _ in 0..120 {
            if session.player.is_dead() {
                break;
            }
            update_session(&mut session, &idle, 1.0 / 60.0, 0.0026, true);
        }
        assert!(session.player.is_dead());
        assert_eq!(session.player.inventory.count_item(ItemId::Dirt), 0);
        assert_eq!(session.drops.len(), 1);
    }

    #[test]
    fn hunger_and_energy_advance_only_while_playing() {
        let mut session = test_session();
        session.player.survival = Survival::from_values(80.0, 50.0);
        let idle = InputState::new();
        update_session(&mut session, &idle, 1.0, 0.0026, true);
        assert!(session.player.survival.hunger < 80.0);
        assert!(
            session.player.survival.energy > 50.0,
            "l'énergie remonte au repos"
        );
        let hunger = session.player.survival.hunger;
        let energy = session.player.survival.energy;
        session.paused = true;
        update_session(&mut session, &idle, 5.0, 0.0026, true);
        assert_eq!(session.player.survival.hunger, hunger);
        assert_eq!(session.player.survival.energy, energy);
        session.paused = false;
        session.inventory_open = true;
        update_session(&mut session, &idle, 5.0, 0.0026, true);
        assert_eq!(session.player.survival.hunger, hunger);
        assert_eq!(session.player.survival.energy, energy);
    }

    #[test]
    fn right_click_feeds_then_shears_a_sylvain() {
        let (mut session, pose) = sky_session();
        session
            .creatures
            .spawn_at(CreatureKind::Sylvain, Vec3::new(8.5, 60.4, 5.5));
        session.player.inventory.add_item(ItemId::Berries, 1);
        session.player.selected = 0;

        // Baies en main : le Sylvain est nourri et la baie consommée.
        let mut feed = InputState::new();
        feed.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &feed, 1.0 / 60.0);
        assert_eq!(session.player.inventory.count_item(ItemId::Berries), 0);
        assert!(session.creatures.list()[0].is_fed());
        assert!(session.take_events().contains(&GameEvent::Feed));
        let (toast, _) = session.toast.as_ref().expect("message de nourrissage");
        assert!(toast.contains("nourri"), "message : {toast}");

        // Case vide en main : le Sylvain est tondu, une laine entre dans l'inventaire.
        let mut shear = InputState::new();
        shear.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &shear, 1.0 / 60.0);
        assert_eq!(session.player.inventory.count_item(ItemId::SylvainWool), 1);
        assert!(session.take_events().contains(&GameEvent::HarvestWool));
        let (toast, _) = session.toast.as_ref().expect("message de tonte");
        assert!(toast.contains("Laine"), "message : {toast}");

        // Laine en repousse : nouvelle tonte refusée.
        let mut again = InputState::new();
        again.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &again, 1.0 / 60.0);
        assert_eq!(session.player.inventory.count_item(ItemId::SylvainWool), 1);
        assert!(!session.take_events().contains(&GameEvent::HarvestWool));
        let (toast, _) = session.toast.as_ref().expect("message de refus");
        assert!(toast.contains("pas de laine"), "message : {toast}");
    }

    #[test]
    fn sylvain_birth_in_session_plays_sound_and_shows_a_toast() {
        let mut session = test_session();
        let spot = session.world.spawn_point();
        session
            .creatures
            .spawn_at(CreatureKind::Sylvain, spot + Vec3::new(2.0, 0.0, 0.0));
        session
            .creatures
            .spawn_at(CreatureKind::Sylvain, spot + Vec3::new(4.0, 0.0, 0.0));
        assert!(session.creatures.feed(0));
        assert!(session.creatures.feed(1));
        let idle = InputState::new();
        update_session(&mut session, &idle, 1.0 / 60.0, 0.0026, true);
        assert_eq!(session.creatures.count(CreatureKind::Sylvain), 3);
        assert!(session.take_events().contains(&GameEvent::Breed));
        let (toast, _) = session.toast.as_ref().expect("message de naissance");
        assert!(toast.contains("né"), "message : {toast}");
        assert!(
            session
                .creatures
                .list()
                .iter()
                .any(|creature| creature.young)
        );
    }

    #[test]
    fn right_click_opens_chest_pauses_and_escape_closes_it() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 4);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Chest.id())
        );
        assert!(!session.chests.contains(target));
        let expected = loot_for_chest(session.world.seed(), target);

        // Clic droit à portée : le coffre s'ouvre, le butin est tiré et enregistré.
        let mut click = InputState::new();
        click.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &click, 1.0 / 60.0);
        assert_eq!(session.open_chest, Some(target));
        assert!(!session.inventory_open);
        assert!(session.chests.contains(target));
        assert_eq!(session.chests.get(target), Some(&expected));
        assert!(!session.input_locked(), "simulation en pause logique");

        // La simulation ne tourne pas et le curseur est libéré tant que le coffre est ouvert.
        let hour = session.clock.hour();
        let idle = InputState::new();
        let step = update_session(&mut session, &idle, 1.0, 0.0026, true);
        assert!(step.unlock_cursor);
        assert_eq!(session.clock.hour(), hour);
        assert_eq!(session.open_chest, Some(target));

        // E est ignoré pendant qu'un coffre est ouvert ; Échap le ferme et recapture la souris.
        assert_eq!(handle_session_key(&mut session, KeyCode::KeyE), None);
        assert_eq!(session.open_chest, Some(target));
        assert!(!session.inventory_open);
        assert_eq!(
            handle_session_key(&mut session, KeyCode::Escape),
            Some(true)
        );
        assert_eq!(session.open_chest, None);
        assert!(session.input_locked());
    }

    #[test]
    fn chest_window_actions_transfer_stacks_and_leave_leftovers() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 4);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Chest.id())
        );
        let mut click = InputState::new();
        click.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &click, 1.0 / 60.0);
        assert_eq!(session.open_chest, Some(target));

        // Coffre de test : 60 planches puis 40 terres ; inventaire presque plein.
        let mut state = ChestState::new();
        state.add_item(ItemId::Planks, 60);
        state.add_item(ItemId::Dirt, 40);
        session.chests.insert(target, state);
        session.player.inventory = Inventory::new();
        session.player.inventory.add_item(ItemId::Stone, 64 * 35);
        session.player.inventory.add_item(ItemId::Planks, 60);

        // Clic sur la pile de planches : seules 4 unités entrent, 56 restent dans le coffre.
        let action = ChestAction {
            take_from_chest: Some(0),
            ..Default::default()
        };
        assert!(!apply_chest_action(&mut session, &action));
        assert_eq!(
            session.chests.get(target).unwrap().slots()[0],
            Some(ItemStack::new(ItemId::Planks, 56))
        );
        assert_eq!(session.player.inventory.count_item(ItemId::Planks), 64);

        // Inventaire vidé : « Tout prendre » récupère tout le coffre.
        session.player.inventory = Inventory::new();
        let action = ChestAction {
            take_all: true,
            ..Default::default()
        };
        assert!(!apply_chest_action(&mut session, &action));
        assert!(session.chests.get(target).unwrap().is_empty());
        assert_eq!(session.player.inventory.count_item(ItemId::Planks), 56);
        assert_eq!(session.player.inventory.count_item(ItemId::Dirt), 40);
        let (toast, _) = session.toast.as_ref().expect("message de récupération");
        assert!(toast.contains("Récupéré"), "message : {toast}");

        // Clic sur une pile de l'inventaire : elle passe dans le coffre.
        session.player.inventory = Inventory::new();
        session.player.inventory.add_item(ItemId::Log, 20);
        let action = ChestAction {
            put_in_chest: Some(0),
            ..Default::default()
        };
        assert!(!apply_chest_action(&mut session, &action));
        assert_eq!(
            session.chests.get(target).unwrap().slots()[0],
            Some(ItemStack::new(ItemId::Log, 20))
        );
        assert_eq!(session.player.inventory.count_item(ItemId::Log), 0);

        // Fermeture : le coffre ouvert disparaît et l'action signale la recapture.
        let action = ChestAction {
            close: true,
            ..Default::default()
        };
        assert!(apply_chest_action(&mut session, &action));
        assert_eq!(session.open_chest, None);
    }

    #[test]
    fn breaking_chest_drops_every_stack_and_returns_the_chest_item() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 4);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Chest.id())
        );
        let mut state = ChestState::new();
        state.add_item(ItemId::Planks, 12);
        state.add_item(ItemId::Coal, 5);
        session.chests.insert(target, state);

        let mut mine = InputState::new();
        mine.set_mouse_button(MouseButton::Left, true);
        let mut broken = false;
        for _ in 0..120 {
            handle_interactions(&mut session, pose, &mine, 1.0 / 60.0);
            if session
                .take_events()
                .contains(&GameEvent::BreakBlock(Block::Chest))
            {
                broken = true;
                break;
            }
            mine.end_frame();
        }
        assert!(broken, "le coffre doit être cassé");
        assert_eq!(
            session.world.get_block(target.x, target.y, target.z),
            Block::Air.id()
        );
        assert!(!session.chests.contains(target), "entrée retirée de Chests");
        assert_eq!(
            session.player.inventory.count_item(ItemId::Chest),
            1,
            "l'objet Coffre tombe dans l'inventaire"
        );
        assert_eq!(session.drops.len(), 2, "les deux piles tombent au sol");
        let dropped: Vec<(ItemId, u32)> = session
            .drops
            .list()
            .iter()
            .map(|drop| (drop.item, drop.count))
            .collect();
        assert!(dropped.contains(&(ItemId::Planks, 12)));
        assert!(dropped.contains(&(ItemId::Coal, 5)));
    }

    #[test]
    fn placing_a_chest_registers_an_empty_state() {
        let (mut session, pose) = sky_session();
        let target = IVec3::new(8, 61, 4);
        assert!(
            session
                .world
                .set_block(target.x, target.y, target.z, Block::Stone.id())
        );
        session.player.inventory.add_item(ItemId::Chest, 1);
        let mut place = InputState::new();
        place.set_mouse_button(MouseButton::Right, true);
        handle_interactions(&mut session, pose, &place, 1.0 / 60.0);
        let placed = IVec3::new(8, 61, 5);
        assert_eq!(
            session.world.get_block(placed.x, placed.y, placed.z),
            Block::Chest.id()
        );
        assert!(session.chests.contains(placed));
        assert!(
            session.chests.get(placed).unwrap().is_empty(),
            "un coffre posé par le joueur démarre vide"
        );
        assert_eq!(session.player.inventory.count_item(ItemId::Chest), 0);
    }

    #[test]
    fn saving_and_loading_session_restores_chests() {
        let temp = TempDir::new("chests");
        let saves = SaveManager::new(&temp.0);
        let mut session = test_session();
        let pos = IVec3::new(10, 40, 10);
        let mut state = ChestState::new();
        state.add_item(ItemId::Coal, 7);
        state.add_item(ItemId::RawGold, 2);
        session.chests.insert(pos, state.clone());
        save_session(&mut session, &saves);
        let dir = session.dir_name.clone().expect("dossier de sauvegarde");
        assert_eq!(
            session.save_status.as_ref().map(|(text, _)| text.as_str()),
            Some("Partie sauvegardée")
        );
        let loaded = crate::gameplay::load_game(&saves, &dir, 2).unwrap();
        assert_eq!(loaded.chests, session.chests.to_save());
        let restored = session_from_loaded(loaded, 8.0, 900.0);
        assert_eq!(restored.chests.get(pos), Some(&state));
        assert_eq!(restored.chests.len(), 1);
    }
}
