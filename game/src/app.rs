//! Application Astralith : fenêtre, boucle d'événements, session de jeu et rendu.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use glam::{IVec3, Mat4, Vec3};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use aube_engine::camera::{Camera, CameraPose, ThirdPersonCamera};
use aube_engine::core::input::{MOUSE_LEFT, MOUSE_RIGHT};
use aube_engine::core::rng::mix64;
use aube_engine::core::config::GameConfig;
use aube_engine::core::{InputState, Time};
use aube_engine::physics::{self, Aabb};
use aube_engine::renderer::mesh::MeshData;
use aube_engine::renderer::{
    CameraFrame, EguiHost, FrameData, HORIZON_COLOR, Renderer, SUN_DIRECTION,
};
use aube_engine::save::{SaveManager, WorldSummary};
use aube_engine::voxel::block::{Block, tile};
use aube_engine::voxel::mesher::mesh_chunk;
use aube_engine::world::World;

use crate::crafting::RECIPES;
use crate::gameplay::creature::AttackEvent;
use crate::gameplay::{
    build_creature_mesh, build_drop_mesh, load_game, save_game, Creatures, Drops,
};
use crate::inventory::{HOTBAR_SIZE, ItemId};
use crate::player::model::build_player_mesh;
use crate::player::Player;
use crate::ui;

/// Intervalle de sauvegarde automatique en jeu (secondes).
const AUTOSAVE_INTERVAL: f32 = 45.0;
/// Portée maximale d'interaction avec les blocs.
const REACH_BLOCKS: f32 = 6.0;
/// Portée maximale des coups portés aux créatures.
const REACH_CREATURES: f32 = 4.0;
/// Durée d'affichage d'une notification.
const TOAST_DURATION: f32 = 3.2;
/// Chunks générés et maillages envoyés au GPU par trame pendant le chargement initial.
const LOAD_CHUNKS_PER_FRAME: usize = 3;
const LOAD_MESHES_PER_FRAME: usize = 3;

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

/// Options de lancement transmises par `main`.
pub struct StartupOptions {
    pub config_path: PathBuf,
    pub saves_dir: PathBuf,
    pub auto_world: Option<String>,
    pub auto_seed: Option<u64>,
}

/// Écran courant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    MainMenu,
    Playing,
}

/// Bloc en cours de minage.
struct MiningState {
    block: IVec3,
    progress: f32,
}

/// Partie en cours.
struct Session {
    dir_name: Option<String>,
    world: World,
    player: Player,
    camera: ThirdPersonCamera,
    creatures: Creatures,
    /// Objets tombés au sol (inventaire lâché à la mort).
    drops: Drops,
    paused: bool,
    inventory_open: bool,
    near_workbench: bool,
    mining: Option<MiningState>,
    /// Bloc visé (contour blanc), absent si une créature est visée ou si rien n'est à portée.
    target_outline: Option<IVec3>,
    toast: Option<(String, f32)>,
    save_status: Option<(String, f32)>,
    autosave_timer: f32,
    last_pose: Option<CameraPose>,
    /// Vrai pendant le chargement initial progressif des chunks autour du joueur.
    loading: bool,
}

impl Session {
    fn new(dir_name: Option<String>, world: World, player: Player) -> Self {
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
    fn input_locked(&self) -> bool {
        !self.paused && !self.inventory_open && !self.player.is_dead() && !self.loading
    }

    fn set_toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), TOAST_DURATION));
    }
}

/// Application complète : état persistant entre les événements de la fenêtre.
pub struct GameApp {
    config: GameConfig,
    input: InputState,
    time: Time,
    saves: SaveManager,
    startup_world: Option<(String, Option<u64>)>,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    egui: Option<EguiHost>,
    atlas_ui: Option<egui::TextureId>,
    screen: Screen,
    session: Option<Session>,
    /// Monde décoratif affiché derrière le menu principal.
    menu_world: Option<World>,
    worlds: Vec<WorldSummary>,
    menu_message: Option<String>,
    cursor_locked: bool,
}

impl GameApp {
    pub fn new(options: StartupOptions) -> Self {
        let config = GameConfig::load_or_create(&options.config_path);
        let saves = SaveManager::new(&options.saves_dir);
        let worlds = saves.list_worlds();
        Self {
            config,
            input: InputState::new(),
            time: Time::new(),
            saves,
            startup_world: options.auto_world.map(|name| (name, options.auto_seed)),
            window: None,
            renderer: None,
            egui: None,
            atlas_ui: None,
            screen: Screen::MainMenu,
            session: None,
            menu_world: None,
            worlds,
            menu_message: None,
            cursor_locked: false,
        }
    }

    /// Crée une nouvelle partie (monde généré, joueur au point de spawn).
    fn start_new_game(&mut self, name: String, seed: u64) {
        let radius = self.config.graphics.render_distance as i32;
        let world = World::new(name, seed, radius);
        let spawn = world.spawn_point();
        let player = Player::new(spawn);
        let mut session = Session::new(None, world, player);
        session.set_toast("Bienvenue dans les Terres de l'Aube !");
        self.begin_session(session);
    }

    /// Charge une partie existante depuis son dossier de sauvegarde.
    fn load_existing(&mut self, dir_name: &str) {
        let radius = self.config.graphics.render_distance as i32;
        match load_game(&self.saves, dir_name, radius) {
            Ok(loaded) => {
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
                self.begin_session(session);
            }
            Err(err) => {
                log::error!("chargement de « {dir_name} » impossible : {err}");
                self.menu_message = Some(format!("Impossible de charger cette sauvegarde : {err}"));
            }
        }
    }

    /// Active une session : vide les maillages et capture la souris. Le chargement des chunks
    /// autour du joueur se fait progressivement, trame par trame, pendant l'écran de chargement.
    fn begin_session(&mut self, mut session: Session) {
        self.menu_world = None;
        self.menu_message = None;
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.clear_chunks();
        }
        session.loading = true;
        refresh_workbench(&mut session);
        let name = session.world.name().to_string();
        self.session = Some(session);
        self.screen = Screen::Playing;
        self.input.clear();
        self.set_cursor_locked(true);
        if let Some(window) = &self.window {
            window.set_title(&format!("Astralith — {name}"));
        }
    }

    /// Revient au menu principal (après sauvegarde effectuée par l'appelant).
    fn return_to_menu(&mut self) {
        self.session = None;
        self.menu_world = None;
        self.screen = Screen::MainMenu;
        self.menu_message = None;
        self.worlds = self.saves.list_worlds();
        self.set_cursor_locked(false);
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.clear_chunks();
        }
        if let Some(window) = &self.window {
            window.set_title(&self.config.window.title);
        }
        self.input.clear();
    }

    /// Sauvegarde la partie en cours une seule fois à la sortie (fermeture de l'application).
    fn save_on_exit(&mut self) {
        exit_save(&mut self.session, &self.saves);
    }

    fn set_cursor_locked(&mut self, locked: bool) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        if locked {
            if window.set_cursor_grab(CursorGrabMode::Locked).is_err()
                && window.set_cursor_grab(CursorGrabMode::Confined).is_err()
            {
                log::warn!("capture de la souris indisponible sur ce système");
            }
            window.set_cursor_visible(false);
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
        }
        self.cursor_locked = locked;
    }

    /// Gère les touches de jeu (hors saisie de texte egui).
    fn handle_key(&mut self, code: KeyCode) {
        // Mort : seules Entrée et Espace relancent la partie ; Échap et E sont ignorés.
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.player.is_dead())
        {
            if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) {
                if let Some(session) = self.session.as_mut() {
                    respawn_player(session);
                }
                self.set_cursor_locked(true);
                self.input.clear();
            }
            return;
        }
        match code {
            KeyCode::F11 => {
                if let Some(window) = &self.window {
                    let fullscreen = if window.fullscreen().is_some() {
                        None
                    } else {
                        Some(Fullscreen::Borderless(None))
                    };
                    window.set_fullscreen(fullscreen);
                }
            }
            KeyCode::Escape => {
                let mut lock_after: Option<bool> = None;
                if let Some(session) = self.session.as_mut() {
                    if session.inventory_open {
                        session.inventory_open = false;
                        lock_after = Some(true);
                    } else if session.paused {
                        session.paused = false;
                        lock_after = Some(true);
                    } else {
                        session.paused = true;
                        session.save_status = None;
                        session.mining = None;
                        lock_after = Some(false);
                    }
                }
                if let Some(lock) = lock_after {
                    self.set_cursor_locked(lock);
                    self.input.clear();
                }
            }
            KeyCode::KeyE => {
                let mut lock_after: Option<bool> = None;
                if let Some(session) = self.session.as_mut() {
                    if session.paused {
                        return;
                    }
                    if session.inventory_open {
                        session.inventory_open = false;
                        lock_after = Some(true);
                    } else {
                        session.inventory_open = true;
                        session.mining = None;
                        lock_after = Some(false);
                    }
                }
                if let Some(lock) = lock_after {
                    self.set_cursor_locked(lock);
                    self.input.clear();
                }
            }
            _ => {}
        }
    }

    fn render_frame(&mut self, window: &Arc<Window>, event_loop: &ActiveEventLoop) {
        let dt = self.time.tick();
        let aspect = {
            let renderer = self.renderer.as_ref().expect("renderer");
            let (width, height) = renderer.size();
            width as f32 / height.max(1) as f32
        };

        // --- 1. Simulation, interactions et streaming des chunks ---
        let mut unlock_cursor = false;
        if let Some(session) = self.session.as_mut() {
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
                    save_session(session, &self.saves);
                }
            }

            if session.loading {
                // Chargement initial progressif : quelques chunks et maillages par trame.
                loading_step(session, self.renderer.as_mut().expect("renderer"));
                let anchor = session.player.eye_anchor();
                let pose = session.camera.update(0.0, anchor, &session.world);
                session.last_pose = Some(pose);
            } else if session.input_locked() {
                if self.cursor_locked {
                    let delta = self.input.mouse_delta();
                    session
                        .camera
                        .handle_mouse(delta, self.config.controls.mouse_sensitivity);
                    let scroll = self.input.scroll();
                    if scroll.abs() > 0.0 {
                        session.camera.zoom(scroll);
                    }
                }

                session
                    .player
                    .update(dt, &self.input, true, session.camera.yaw, &session.world);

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
                        if self.input.was_key_pressed(*key) {
                            session.player.selected = index;
                        }
                    }

                    handle_interactions(session, pose, &self.input, dt);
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
                let renderer = self.renderer.as_mut().expect("renderer");
                for pos in streamed.unloaded {
                    renderer.remove_chunk(pos);
                }
                upload_dirty_meshes(renderer, &mut session.world);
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
            if self.cursor_locked && session.player.is_dead() {
                unlock_cursor = true;
            }
        } else if self.menu_world.is_none() {
            // Prépare le décor 3D du menu principal.
            let renderer = self.renderer.as_mut().expect("renderer");
            renderer.clear_chunks();
            let mut world = build_menu_world();
            upload_dirty_meshes(renderer, &mut world);
            self.menu_world = Some(world);
        }
        if unlock_cursor {
            self.set_cursor_locked(false);
            self.input.clear();
        }

        // --- 2. Maillage des entités et caméra ---
        let elapsed = self.time.elapsed() as f32;
        let fov = self.config.graphics.fov_degrees;
        let mut entity_mesh = MeshData::default();
        let camera_frame: CameraFrame;
        if let Some(session) = self.session.as_ref() {
            let pose = session.last_pose.unwrap_or_else(|| CameraPose {
                eye: session.player.position + Vec3::new(0.0, 2.6, 6.0),
                target: session.player.eye_anchor(),
                forward: Vec3::new(0.0, 0.0, -1.0),
            });
            if let Some(block) = session.target_outline {
                push_block_outline(&mut entity_mesh, block);
            }
            build_player_mesh(&mut entity_mesh, &session.player, elapsed);
            for creature in session.creatures.list() {
                if creature.position.distance(session.player.position) < 64.0 {
                    build_creature_mesh(&mut entity_mesh, creature, elapsed);
                }
            }
            for drop in session.drops.list() {
                if drop.position.distance(session.player.position) < 64.0 {
                    build_drop_mesh(&mut entity_mesh, drop, elapsed);
                }
            }
            let fog_end = (session.world.chunk_radius() as f32 * 16.0 - 2.0).max(24.0);
            let projection = Camera::new(aspect, fov);
            camera_frame = CameraFrame {
                view_proj: projection.view_projection(pose.eye, pose.target),
                eye: pose.eye,
                sun_dir: Vec3::from_array(SUN_DIRECTION).normalize(),
                fog_color: HORIZON_COLOR,
                fog_start: fog_end * 0.55,
                fog_end,
            };
        } else {
            let (eye, target) = menu_camera(self.menu_world.as_ref(), elapsed);
            let projection = Camera::new(aspect, fov);
            camera_frame = CameraFrame {
                view_proj: projection.view_projection(eye, target),
                eye,
                sun_dir: Vec3::from_array(SUN_DIRECTION).normalize(),
                fog_color: HORIZON_COLOR,
                fog_start: 38.0,
                fog_end: 86.0,
            };
        }

        // --- 3. Interface egui ---
        let screen = self.screen;
        let locked = self.cursor_locked;
        let fps = self.time.fps();
        let atlas_ui = self.atlas_ui.unwrap_or(egui::TextureId::Managed(0));
        let mut session_opt = self.session.take();
        let mut menu_action = ui::MenuAction::default();
        let mut pause_action = ui::PauseAction::default();
        let mut inventory_action = ui::InventoryAction::default();
        let mut death_action = ui::DeathAction::default();
        let mut ui_frame = {
            let egui_host = self.egui.as_mut().expect("egui");
            let saves = &self.worlds;
            let menu_message = self.menu_message.as_deref();
            let version = env!("CARGO_PKG_VERSION");
            egui_host.run(window.as_ref(), |ctx| match screen {
                Screen::MainMenu => {
                    menu_action = ui::main_menu(ctx, saves, version, menu_message);
                }
                Screen::Playing => {
                    if let Some(session) = session_opt.as_mut() {
                        let fx = session.player.position.x.floor() as i32;
                        let fy = session.player.position.y.floor() as i32;
                        let fz = session.player.position.z.floor() as i32;
                        let biome = session.world.biome_at(fx, fz);
                        let target_name = session.target_outline.and_then(|p| {
                            Block::from_id(session.world.get_block(p.x, p.y, p.z))
                                .map(|block| block.display_name())
                        });
                        let info = ui::HudInfo {
                            world_name: session.world.name(),
                            biome: biome.display_name(),
                            fps,
                            position: [fx, fy, fz],
                            near_workbench: session.near_workbench,
                            locked: locked && !session.loading,
                            mining_progress: session.mining.as_ref().map(|m| m.progress),
                            toast: session.toast.as_ref().map(|(text, _)| text.as_str()),
                            target_name,
                            message: session.save_status.as_ref().map(|(text, _)| text.as_str()),
                        };
                        ui::hud(ctx, atlas_ui, &session.player, &info);
                        if session.loading {
                            ui::loading_notice(ctx);
                        } else if session.player.is_dead() {
                            death_action = ui::death_screen(ctx, session.drops.len());
                        } else if session.paused {
                            let status = session.save_status.as_ref().map(|(text, _)| text.as_str());
                            pause_action = ui::pause_menu(
                                ctx,
                                session.world.name(),
                                session.world.seed(),
                                status,
                            );
                        } else if session.inventory_open {
                            inventory_action = ui::inventory_window(
                                ctx,
                                atlas_ui,
                                &mut session.player.inventory,
                                session.near_workbench,
                            );
                        }
                    }
                }
            })
        };
        self.session = session_opt;

        // --- 4. Application des actions d'interface ---
        let mut scene_changed = false;
        match screen {
            Screen::MainMenu => {
                if menu_action.start_new {
                    let seed = random_seed();
                    let name = format!("Astralith {seed}");
                    self.start_new_game(name, seed);
                    scene_changed = true;
                } else if let Some(dir) = menu_action.load_world {
                    self.load_existing(&dir);
                    scene_changed = self.session.is_some();
                } else if menu_action.quit {
                    self.save_on_exit();
                    if let Some(renderer) = self.renderer.as_mut() {
                        renderer.apply_ui_textures(&mut ui_frame);
                    }
                    event_loop.exit();
                    self.input.end_frame();
                    return;
                }
            }
            Screen::Playing => {
                let mut lock_after: Option<bool> = None;
                let mut exit_after = false;
                let mut to_menu = false;
                let mut crafted: Option<usize> = None;
                if let Some(session) = self.session.as_mut() {
                    if death_action.respawn && session.player.is_dead() {
                        respawn_player(session);
                        lock_after = Some(true);
                    }
                    if pause_action.resume {
                        session.paused = false;
                        lock_after = Some(true);
                    }
                    if pause_action.save {
                        save_session(session, &self.saves);
                    }
                    if pause_action.quit_to_menu {
                        save_session(session, &self.saves);
                        to_menu = true;
                    }
                    if pause_action.quit_game {
                        // La sauvegarde unique est faite par `save_on_exit` juste avant la sortie.
                        exit_after = true;
                    }
                    if let Some(index) = inventory_action.craft {
                        if let Some(recipe) = RECIPES.get(index) {
                            if recipe.craft(&mut session.player.inventory, session.near_workbench) {
                                crafted = Some(index);
                            }
                        }
                    }
                    if inventory_action.close && !exit_after && !to_menu {
                        session.inventory_open = false;
                        lock_after = Some(true);
                    }
                }
                if let (Some(index), Some(session)) = (crafted, self.session.as_mut()) {
                    if let Some(recipe) = RECIPES.get(index) {
                        session.set_toast(format!(
                            "Fabriqué : {} ×{}",
                            recipe.output.item.display_name(),
                            recipe.output.count
                        ));
                    }
                }
                if to_menu {
                    self.return_to_menu();
                    scene_changed = true;
                }
                if exit_after {
                    // Sauvegarde unique à la sortie ; la session est retirée pour que `exiting`
                    // ne réécrive pas une seconde fois (ce qui annulerait la copie .bak).
                    self.save_on_exit();
                    if let Some(renderer) = self.renderer.as_mut() {
                        renderer.apply_ui_textures(&mut ui_frame);
                    }
                    event_loop.exit();
                    self.input.end_frame();
                    return;
                }
                if let Some(lock) = lock_after {
                    self.set_cursor_locked(lock);
                    self.input.clear();
                }
            }
        }

        if scene_changed {
            if let Some(renderer) = self.renderer.as_mut() {
                renderer.apply_ui_textures(&mut ui_frame);
            }
            window.request_redraw();
            self.input.end_frame();
            return;
        }

        // --- 5. Rendu ---
        {
            let frame = FrameData {
                camera: camera_frame,
                entities: Some(&entity_mesh),
                ui: Some(&mut ui_frame),
            };
            let renderer = self.renderer.as_mut().expect("renderer");
            if let Err(err) = renderer.render(frame) {
                log::error!("erreur de rendu : {err}");
            }
        }
        self.input.end_frame();
    }
}

impl ApplicationHandler for GameApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(&self.config.window.title)
            .with_inner_size(LogicalSize::new(
                self.config.window.width as f64,
                self.config.window.height as f64,
            ))
            .with_min_inner_size(LogicalSize::new(960.0, 540.0));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                log::error!("impossible de créer la fenêtre : {err}");
                event_loop.exit();
                return;
            }
        };
        let mut renderer = match Renderer::new(window.clone(), self.config.graphics.vsync) {
            Ok(renderer) => renderer,
            Err(err) => {
                log::error!("initialisation graphique impossible : {err}");
                event_loop.exit();
                return;
            }
        };
        let egui_host =
            EguiHost::new(window.as_ref(), renderer.device(), renderer.surface_format());
        let atlas_ui = renderer.register_atlas_for_ui();
        log::info!("Aube Engine prêt : {}", renderer.adapter_label());

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.egui = Some(egui_host);
        self.atlas_ui = Some(atlas_ui);
        self.worlds = self.saves.list_worlds();

        // Démarrage direct demandé en ligne de commande (--world / --seed).
        if let Some((name, seed)) = self.startup_world.take() {
            let existing = self
                .worlds
                .iter()
                .find(|world| world.name.eq_ignore_ascii_case(&name) || world.dir_name == name)
                .map(|world| world.dir_name.clone());
            if let Some(dir_name) = existing {
                self.load_existing(&dir_name);
            } else {
                self.start_new_game(name, seed.unwrap_or_else(random_seed));
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        let Some(window) = self.window.clone() else {
            return;
        };
        // egui traite l'événement en premier et indique s'il est consommé.
        let consumed = match self.egui.as_mut() {
            Some(egui_host) => egui_host.on_window_event(window.as_ref(), &event).consumed,
            None => false,
        };

        match event {
            WindowEvent::CloseRequested => {
                self.save_on_exit();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => self.render_frame(&window, event_loop),
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.input.set_key(code, pressed);
                    if pressed && !event.repeat && !consumed {
                        self.handle_key(code);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if !consumed {
                    self.input.set_mouse_button(button, state == ElementState::Pressed);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
                };
                if !consumed && self.cursor_locked {
                    self.input.add_scroll(amount);
                }
            }
            WindowEvent::Focused(false) => {
                self.input.clear();
                if self.cursor_locked {
                    if let Some(session) = self.session.as_mut() {
                        if session.input_locked() {
                            session.paused = true;
                            session.mining = None;
                        }
                    }
                    self.set_cursor_locked(false);
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _device_id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.cursor_locked {
                self.input.add_mouse_delta(delta.0 as f32, delta.1 as f32);
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.save_on_exit();
    }
}

// ---------------------------------------------------------------------------
// Fonctions utilitaires
// ---------------------------------------------------------------------------

fn feet_center(position: Vec3) -> IVec3 {
    IVec3::new(
        position.x.floor() as i32,
        position.y.floor() as i32,
        position.z.floor() as i32,
    )
}

/// Graine pseudo-aléatoire à partir de l'horloge.
fn random_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0x00A0_BE1A_4D00_0001);
    mix64(nanos ^ 0xA0BE_1A4D) & 0x7FFF_FFFF
}

/// Monde décoratif du menu : petit îlot forestier fixe, entièrement chargé.
fn build_menu_world() -> World {
    let mut world = World::new("Astralith", 2026, 3);
    let spawn = world.spawn_point();
    world.update_streaming(feet_center(spawn), usize::MAX);
    world
}

/// Caméra orbitale lente autour du point de spawn pour le décor du menu.
fn menu_camera(world: Option<&World>, elapsed: f32) -> (Vec3, Vec3) {
    let Some(world) = world else {
        return (Vec3::new(8.5, 54.0, 8.5), Vec3::new(8.5, 40.0, 0.0));
    };
    let spawn = world.spawn_point();
    let angle = elapsed * 0.05 + 0.9;
    let eye = spawn
        + Vec3::new(
            angle.cos() * 14.0,
            8.5 + (elapsed * 0.17).sin() * 0.5,
            angle.sin() * 14.0,
        );
    (eye, spawn + Vec3::new(0.0, 1.5, 0.0))
}

/// Envoie au renderer tous les maillages de chunks marqués comme modifiés.
fn upload_dirty_meshes(renderer: &mut Renderer, world: &mut World) -> usize {
    upload_dirty_meshes_limited(renderer, world, usize::MAX)
}

/// Envoie au renderer au plus `max_chunks` maillages de chunks marqués comme modifiés.
/// Les chunks restants attendent la trame suivante.
fn upload_dirty_meshes_limited(
    renderer: &mut Renderer,
    world: &mut World,
    max_chunks: usize,
) -> usize {
    let dirty = world.take_dirty_meshes_limited(max_chunks);
    let count = dirty.len();
    for pos in dirty {
        if let Some(chunk) = world.chunk(pos) {
            let mesh = mesh_chunk(chunk, pos.origin(), &|x, y, z| world.get_block(x, y, z));
            renderer.upload_chunk(pos, &mesh);
        }
    }
    count
}

/// Avance d'un pas le chargement initial : quelques chunks générés et quelques maillages envoyés
/// au GPU par trame. Quand la file est vide, vérifie la position du joueur et termine le chargement.
fn loading_step(session: &mut Session, renderer: &mut Renderer) {
    let center = feet_center(session.player.position);
    let streamed = session.world.update_streaming(center, LOAD_CHUNKS_PER_FRAME);
    for pos in streamed.unloaded {
        renderer.remove_chunk(pos);
    }
    upload_dirty_meshes_limited(renderer, &mut session.world, LOAD_MESHES_PER_FRAME);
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

/// Sauvegarde la session et met à jour le message affiché.
fn save_session(session: &mut Session, saves: &SaveManager) {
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
fn exit_save(session: &mut Option<Session>, saves: &SaveManager) {
    if let Some(mut current) = session.take() {
        save_session(&mut current, saves);
    }
}

/// Applique les attaques reçues pendant la trame.
///
/// Un coup non létal ne fait que retirer des points de vie. Quand la santé atteint zéro,
/// le joueur meurt sur place : tout son inventaire tombe au sol autour de lui et l'écran
/// de mort prend le relais. Renvoie vrai si le joueur vient de mourir.
fn apply_attacks(session: &mut Session, attacks: &[AttackEvent]) -> bool {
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
fn respawn_player(session: &mut Session) {
    let spawn = session.world.spawn_point();
    session.player.respawn(spawn);
    session.camera.yaw = 0.0;
    session.set_toast("Vous vous réveillez à l'orée de la forêt…");
}

/// Texte lisible des objets ramassés, regroupés par objet : « Terre ×12, Planches ×4 ».
fn describe_gains(gains: &[(ItemId, u32)]) -> String {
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
fn refresh_workbench(session: &mut Session) {
    session.near_workbench = workbench_near(&session.world, session.player.position);
}

/// Vrai s'il y a un établi à portée du joueur (≤ 4 blocs).
fn workbench_near(world: &World, feet: Vec3) -> bool {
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

/// Contour blanc fin autour d'un bloc visé (12 arêtes en volume).
fn push_block_outline(mesh: &mut MeshData, block: IVec3) {
    let base = Mat4::from_translation(block.as_vec3());
    let lo = -0.004f32;
    let hi = 1.004f32;
    let thickness = 0.016f32;
    for axis in 0..3 {
        let (a, b) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        for sa in [lo, hi - thickness] {
            for sb in [lo, hi - thickness] {
                let mut min = Vec3::splat(lo);
                let mut max = Vec3::splat(hi);
                min[a] = sa;
                max[a] = sa + thickness;
                min[b] = sb;
                max[b] = sb + thickness;
                mesh.push_box(base, min, max, tile::OUTLINE);
            }
        }
    }
}

/// Casse, pose et combat : applique les actions souris du joueur.
fn handle_interactions(session: &mut Session, pose: CameraPose, input: &InputState, dt: f32) {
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
            if let Some(block) = Block::from_id(session.world.get_block(hit.block.x, hit.block.y, hit.block.z))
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
                        Vec3::new(place.x as f32 + 1.0, place.y as f32 + 1.0, place.z as f32 + 1.0),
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
                            session.set_toast("Établi à proximité : recettes avancées disponibles (E)");
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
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

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let unique = format!(
                "aube-app-{tag}-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
            );
            let path = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn first_launch_writes_config_and_next_launch_reads_its_values() {
        let temp = TempDir::new("config");
        let config_path = temp.0.join("aube_config.toml");
        let saves_dir = temp.0.join("saves");

        // Premier lancement : le fichier absent est créé avec les valeurs par défaut.
        let first = GameApp::new(StartupOptions {
            config_path: config_path.clone(),
            saves_dir: saves_dir.clone(),
            auto_world: None,
            auto_seed: None,
        });
        assert!(config_path.exists(), "aube_config.toml doit être écrit au premier lancement");
        assert_eq!(first.config, GameConfig::default());

        // L'utilisateur modifie son fichier de configuration.
        let mut edited = GameConfig::default();
        edited.window.width = 1600;
        edited.window.height = 900;
        edited.graphics.vsync = false;
        edited.graphics.render_distance = 9;
        edited.graphics.fov_degrees = 85.0;
        edited.controls.mouse_sensitivity = 0.004;
        edited.save(&config_path).unwrap();

        // Lancement suivant : le jeu relit ces valeurs pour sa fenêtre et ses graphismes.
        let second = GameApp::new(StartupOptions {
            config_path,
            saves_dir,
            auto_world: None,
            auto_seed: None,
        });
        assert_eq!(second.config, edited);
        assert_eq!(second.config.window.width, 1600);
        assert_eq!(second.config.graphics.render_distance, 9);
        assert!(!second.config.graphics.vsync);
        assert_eq!(second.config.graphics.fov_degrees, 85.0);
        assert_eq!(second.config.controls.mouse_sensitivity, 0.004);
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
}
