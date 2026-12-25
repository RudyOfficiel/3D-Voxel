//! Application Astralith : fenêtre, boucle d'événements et rendu.
//!
//! La session de jeu et sa logique de simulation (déplacement, interactions, sauvegarde,
//! touches, actions d'interface) vivent dans [`session`], sans dépendance à la fenêtre ni au GPU.

mod session;
mod streaming;
#[cfg(test)]
mod test_support;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use glam::{IVec3, Mat4, Vec3};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use astral_engine::camera::{Camera, CameraMode, CameraPose};
use astral_engine::core::config::GameConfig;
use astral_engine::core::rng::mix64;
use astral_engine::core::{FrameMetrics, InputState, Time};
use astral_engine::renderer::mesh::MeshData;
use astral_engine::renderer::{CameraFrame, EguiHost, FrameData, Renderer};
use astral_engine::save::{SaveManager, WorldSummary};
use astral_engine::voxel::block::{Block, tile};
use astral_engine::voxel::chunk::ChunkPos;
use astral_engine::voxel::mesher::mesh_chunk_layers;
use astral_engine::world::World;
use astral_engine::world::day_night::sky_at;

use crate::audio::AudioDirector;
use crate::gameplay::{build_creature_mesh, build_drop_mesh, load_game};
use crate::player::model::build_player_mesh;
use crate::ui;
use session::{
    Session, advance_loading, apply_chest_action, apply_playing_actions, exit_save, feet_center,
    finish_loading_if_ready, handle_session_key, new_session, refresh_workbench,
    session_from_loaded, tick_timers, update_session,
};
use streaming::{LOAD_MESHES_PER_FRAME, PLAY_MESHES_PER_FRAME};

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
    Worlds,
    NewWorld,
    Settings,
    Statistics,
    Playing,
}

/// Application complète : état persistant entre les événements de la fenêtre.
pub struct GameApp {
    config: GameConfig,
    config_path: PathBuf,
    audio: AudioDirector,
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
    worlds_message: Option<String>,
    pending_delete: Option<String>,
    settings_message: Option<String>,
    /// Réglages en cours de saisie dans l'écran de création de monde.
    world_creation: ui::WorldCreation,
    /// Écran vers lequel revenir avec Échap depuis la création de monde.
    new_world_parent: Screen,
    /// Sélection et fil d'Ariane du carnet de recettes de l'établi.
    workshop: ui::WorkshopState,
    /// Vrai quand l'écran de paramètres est ouvert par-dessus la pause.
    ingame_settings: bool,
    cursor_locked: bool,
    /// Vrai quand le panneau de statistiques (F3) est affiché en jeu.
    show_debug: bool,
    frame_metrics: FrameMetrics,
    last_frame_start: Option<Instant>,
}

impl GameApp {
    pub fn new(options: StartupOptions) -> Self {
        let config = GameConfig::load_or_create(&options.config_path);
        let saves = SaveManager::new(&options.saves_dir);
        let worlds = saves.list_worlds();
        let audio = AudioDirector::new(config.audio.clone());
        let world_creation = ui::WorldCreation::fresh(0, &config);
        Self {
            config,
            config_path: options.config_path,
            audio,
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
            worlds_message: None,
            pending_delete: None,
            settings_message: None,
            world_creation,
            new_world_parent: Screen::MainMenu,
            workshop: ui::WorkshopState::default(),
            ingame_settings: false,
            cursor_locked: false,
            show_debug: false,
            frame_metrics: FrameMetrics::new(),
            last_frame_start: None,
        }
    }

    /// Crée une nouvelle partie (monde généré, joueur au point de spawn).
    fn start_new_game(&mut self, name: String, seed: u64) {
        let radius = self.config.graphics.render_distance as i32;
        let session = new_session(
            name,
            seed,
            radius,
            self.config.world.start_hour,
            self.config.world.day_length_seconds,
        );
        self.begin_session(session);
    }

    /// Applique les réglages choisis dans l'écran de création, les enregistre, puis démarre
    /// le nouveau monde.
    fn create_world_from_setup(&mut self, setup: &ui::WorldSetup) {
        self.config.world.start_hour = setup.start_hour;
        self.config.world.day_length_seconds = setup.day_length_seconds;
        self.config.graphics.render_distance = setup.render_distance;
        self.config.sanitize();
        self.apply_config_change();
        if let Err(err) = self.config.save(&self.config_path) {
            log::warn!("enregistrement des réglages du nouveau monde impossible : {err}");
        }
        self.start_new_game(setup.name.clone(), setup.seed);
    }

    /// Charge une partie existante depuis son dossier de sauvegarde.
    fn load_existing(&mut self, dir_name: &str) {
        let radius = self.config.graphics.render_distance as i32;
        match load_game(&self.saves, dir_name, radius) {
            Ok(loaded) => {
                let session = session_from_loaded(
                    loaded,
                    self.config.world.start_hour,
                    self.config.world.day_length_seconds,
                );
                self.begin_session(session);
            }
            Err(err) => {
                log::error!("chargement de « {dir_name} » impossible : {err}");
                let message = format!("Impossible de charger cette sauvegarde : {err}");
                self.menu_message = Some(message.clone());
                self.worlds_message = Some(message);
            }
        }
    }

    /// Active une session : vide les maillages et capture la souris. Le chargement des chunks
    /// autour du joueur se fait progressivement, trame par trame, pendant l'écran de chargement.
    fn begin_session(&mut self, mut session: Session) {
        self.menu_world = None;
        self.menu_message = None;
        self.worlds_message = None;
        self.pending_delete = None;
        self.settings_message = None;
        self.ingame_settings = false;
        self.workshop = ui::WorkshopState::default();
        self.reset_debug_state();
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
        self.worlds_message = None;
        self.pending_delete = None;
        self.settings_message = None;
        self.ingame_settings = false;
        self.reset_debug_state();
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

    /// Masque le panneau F3 et efface les mesures de trame.
    fn reset_debug_state(&mut self) {
        self.show_debug = false;
        self.frame_metrics = FrameMetrics::new();
        self.last_frame_start = None;
    }

    /// Sauvegarde la partie en cours une seule fois à la sortie (fermeture de l'application)
    /// et enregistre les derniers réglages.
    fn save_on_exit(&mut self) {
        exit_save(&mut self.session, &self.saves);
        if let Err(err) = self.config.save(&self.config_path) {
            log::warn!("enregistrement de la configuration impossible : {err}");
        }
    }

    /// Applique au moteur les réglages qui peuvent changer à chaud (audio, VSync, distance).
    fn apply_config_change(&mut self) {
        self.audio.set_config(self.config.audio.clone());
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.set_vsync(self.config.graphics.vsync);
        }
        if let Some(session) = self.session.as_mut() {
            let radius = self.config.graphics.render_distance as i32;
            if session.world.chunk_radius() != radius {
                session.world.set_chunk_radius(radius);
            }
        }
    }

    /// Enregistre la configuration ; en cas d'échec, le message reste affiché dans les paramètres.
    fn save_config(&mut self) -> bool {
        match self.config.save(&self.config_path) {
            Ok(()) => {
                self.settings_message = None;
                true
            }
            Err(err) => {
                log::error!("enregistrement de la configuration impossible : {err}");
                self.settings_message = Some(format!("Enregistrement impossible : {err}"));
                false
            }
        }
    }

    /// Ferme l'écran de paramètres après un enregistrement réussi.
    fn close_settings(&mut self) {
        if !self.save_config() {
            return;
        }
        if self.ingame_settings {
            self.ingame_settings = false;
        } else {
            self.screen = Screen::MainMenu;
        }
        self.input.clear();
    }

    /// Ouvre la liste des mondes sauvegardés.
    fn open_worlds(&mut self) {
        self.worlds = self.saves.list_worlds();
        self.pending_delete = None;
        self.worlds_message = None;
        self.screen = Screen::Worlds;
        self.input.clear();
    }

    /// Ouvre l'écran des paramètres depuis le menu principal.
    fn open_settings(&mut self) {
        self.settings_message = None;
        self.screen = Screen::Settings;
        self.input.clear();
    }

    /// Ouvre l'écran de création de monde avec des réglages neufs, en mémorisant l'écran
    /// vers lequel revenir avec Échap.
    fn open_new_world(&mut self, parent: Screen) {
        self.world_creation = ui::WorldCreation::fresh(random_seed(), &self.config);
        self.new_world_parent = parent;
        self.screen = Screen::NewWorld;
        self.input.clear();
    }

    /// Ouvre l'écran de statistiques depuis le menu principal.
    fn open_statistics(&mut self) {
        self.worlds = self.saves.list_worlds();
        self.screen = Screen::Statistics;
        self.input.clear();
    }

    /// Supprime un monde de sauvegarde et rafraîchit la liste.
    fn delete_world(&mut self, dir_name: &str) {
        match self.saves.delete_world(dir_name) {
            Ok(()) => {
                log::info!("monde supprimé : « {dir_name} »");
                self.worlds_message = None;
            }
            Err(err) => {
                log::error!("suppression de « {dir_name} » impossible : {err}");
                self.worlds_message = Some(format!("Suppression impossible : {err}"));
            }
        }
        self.pending_delete = None;
        self.worlds = self.saves.list_worlds();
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
        // F11 bascule le plein écran, sauf pendant l'écran de mort.
        let fullscreen_allowed = self
            .session
            .as_ref()
            .is_none_or(|session| !session.player.is_dead());
        if code == KeyCode::F11 && fullscreen_allowed {
            self.toggle_fullscreen();
            return;
        }
        // F3 bascule le panneau de statistiques en jeu, chargement et pause compris.
        // Il reste inactif dans les menus.
        if code == KeyCode::F3 && self.screen == Screen::Playing && self.session.is_some() {
            self.show_debug = !self.show_debug;
            return;
        }
        // Paramètres en jeu : Échap enregistre et revient au menu pause.
        if self.ingame_settings {
            if code == KeyCode::Escape {
                self.close_settings();
            }
            return;
        }
        // Sous-écrans du menu principal : Échap revient au menu.
        if code == KeyCode::Escape {
            match self.screen {
                Screen::Worlds => {
                    self.pending_delete = None;
                    self.worlds_message = None;
                    self.screen = Screen::MainMenu;
                    self.input.clear();
                    return;
                }
                Screen::NewWorld => {
                    self.screen = self.new_world_parent;
                    self.input.clear();
                    return;
                }
                Screen::Settings => {
                    self.close_settings();
                    return;
                }
                Screen::Statistics => {
                    self.screen = Screen::MainMenu;
                    self.input.clear();
                    return;
                }
                Screen::MainMenu | Screen::Playing => {}
            }
        }
        if let Some(session) = self.session.as_mut()
            && let Some(lock) = handle_session_key(session, code)
        {
            self.set_cursor_locked(lock);
            self.input.clear();
        }
    }

    /// Bascule entre fenêtre et plein écran sans bordure.
    fn toggle_fullscreen(&mut self) {
        if let Some(window) = &self.window {
            let fullscreen = if window.fullscreen().is_some() {
                None
            } else {
                Some(Fullscreen::Borderless(None))
            };
            window.set_fullscreen(fullscreen);
        }
    }

    fn render_frame(&mut self, window: &Arc<Window>, event_loop: &ActiveEventLoop) {
        let frame_started = Instant::now();
        let dt = self.time.tick();
        let frame_ms = self
            .last_frame_start
            .replace(frame_started)
            .map_or(dt * 1000.0, |previous| {
                frame_started.duration_since(previous).as_secs_f32() * 1000.0
            });
        let aspect = {
            let renderer = self.renderer.as_ref().expect("renderer");
            let (width, height) = renderer.size();
            width as f32 / height.max(1) as f32
        };

        // --- 1. Simulation, interactions et streaming des chunks ---
        let mut unlock_cursor = false;
        let mut simulation_ms = 0.0f32;
        let mut phases = PhaseTimings::default();
        if let Some(session) = self.session.as_mut() {
            let simulation_started = Instant::now();
            tick_timers(session, dt, &self.saves);

            if session.loading {
                // Chargement initial progressif : quelques chunks et maillages par trame.
                let step = loading_step(session, self.renderer.as_mut().expect("renderer"));
                phases.streaming_ms = step.streaming_ms;
                phases.meshing_ms += step.meshing_ms;
                phases.upload_ms += step.upload_ms;
                let anchor = session.player.eye_anchor();
                let pose =
                    session
                        .camera
                        .update_for(session.camera_mode, 0.0, anchor, &session.world);
                session.last_pose = Some(pose);
            } else {
                let step = update_session(
                    session,
                    &self.input,
                    dt,
                    self.config.controls.mouse_sensitivity,
                    self.cursor_locked,
                );
                phases.streaming_ms = step.streaming_ms;
                let renderer = self.renderer.as_mut().expect("renderer");
                for pos in step.unloaded {
                    renderer.remove_chunk(pos);
                }
                if step.upload_meshes {
                    let timings = upload_dirty_meshes_limited(
                        renderer,
                        &mut session.world,
                        PLAY_MESHES_PER_FRAME,
                    );
                    phases.meshing_ms += timings.meshing_ms;
                    phases.upload_ms += timings.upload_ms;
                }
                unlock_cursor = step.unlock_cursor;
            }
            let total_ms = simulation_started.elapsed().as_secs_f32() * 1000.0;
            simulation_ms =
                (total_ms - phases.streaming_ms - phases.meshing_ms - phases.upload_ms).max(0.0);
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

        // Sons des événements de simulation (pas, saut, minage, dégâts…).
        let session_events = self
            .session
            .as_mut()
            .map(|session| session.take_events())
            .unwrap_or_default();
        self.audio.handle_events(&session_events);
        // Ambiances et musiques jour/nuit : elles suivent l'horloge du monde (jour dans les menus).
        let night = self
            .session
            .as_ref()
            .is_some_and(|session| session.clock.is_night());
        self.audio.set_night(night);
        self.audio.update(dt);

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
            // En première personne, le modèle du joueur est masqué pour ne pas gêner la vue.
            if session.camera_mode != CameraMode::FirstPerson {
                build_player_mesh(&mut entity_mesh, &session.player, elapsed);
            }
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
            // Ambiance du cycle jour/nuit : ciel, soleil, lune et brouillard adaptés à l'heure.
            let sky = session.clock.sky();
            let base_fog_end = (session.world.chunk_radius() as f32 * 16.0 - 2.0).max(24.0);
            let fog_end = (base_fog_end * sky.fog_end_scale).max(16.0);
            let fog_start = (base_fog_end * sky.fog_start_scale).clamp(4.0, fog_end - 4.0);
            let projection = camera_for_view_distance(aspect, fov, session.world.chunk_radius());
            camera_frame = CameraFrame {
                view_proj: projection.view_projection(pose.eye, pose.target),
                eye: pose.eye,
                sky,
                fog_start,
                fog_end,
                time: elapsed,
            };
        } else {
            let (eye, target) = menu_camera(self.menu_world.as_ref(), elapsed);
            let projection = Camera::new(aspect, fov);
            // Décor du menu : crépuscule doré, brume douce sur les reliefs.
            let sky = sky_at(17.8);
            camera_frame = CameraFrame {
                view_proj: projection.view_projection(eye, target),
                eye,
                sky,
                fog_start: 24.0,
                fog_end: 64.0,
                time: elapsed,
            };
        }

        // --- 3. Interface egui ---
        let screen = self.screen;
        let locked = self.cursor_locked;
        let fps = self.time.fps();
        let atlas_ui = self.atlas_ui.unwrap_or(egui::TextureId::Managed(0));
        let render_stats = self
            .renderer
            .as_ref()
            .map(Renderer::last_stats)
            .unwrap_or_default();
        let frame_metrics = self.frame_metrics;
        let show_debug = self.show_debug;
        let mut session_opt = self.session.take();
        let mut menu_action = ui::MenuAction::default();
        let mut worlds_action = ui::WorldsAction::default();
        let mut new_world_action = ui::NewWorldAction::default();
        let mut statistics_action = ui::StatisticsAction::default();
        let mut settings_action = ui::SettingsAction::default();
        let mut pause_action = ui::PauseAction::default();
        let mut inventory_action = ui::InventoryAction::default();
        let mut chest_action = ui::ChestAction::default();
        let mut death_action = ui::DeathAction::default();
        let ingame_settings = self.ingame_settings;
        let mut ui_frame = {
            let egui_host = self.egui.as_mut().expect("egui");
            let saves = &self.worlds;
            let menu_message = self.menu_message.as_deref();
            let worlds_message = self.worlds_message.as_deref();
            let pending_delete = &mut self.pending_delete;
            let config = &mut self.config;
            let world_creation = &mut self.world_creation;
            let workshop = &mut self.workshop;
            let settings_message = self.settings_message.as_deref();
            let version = env!("CARGO_PKG_VERSION");
            egui_host.run(window.as_ref(), |ctx| match screen {
                Screen::MainMenu => {
                    menu_action = ui::main_menu(ctx, saves, version, menu_message);
                }
                Screen::Worlds => {
                    worlds_action = ui::worlds_menu(ctx, saves, pending_delete, worlds_message);
                }
                Screen::NewWorld => {
                    new_world_action = ui::new_world_screen(ctx, world_creation, None);
                }
                Screen::Settings => {
                    settings_action = ui::settings_screen(ctx, config, settings_message);
                }
                Screen::Statistics => {
                    statistics_action = ui::statistics_screen(ctx, saves, version);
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
                        let clock_text = session.clock.clock_label();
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
                            clock: &clock_text,
                            period: session.clock.period_label(),
                        };
                        if session.loading {
                            ui::loading_screen(
                                ctx,
                                session.world.name(),
                                session.world.seed(),
                                session.loading_progress(),
                            );
                        } else if !session.player.is_dead()
                            && !session.inventory_open
                            && session.open_chest.is_none()
                        {
                            // Les fenêtres d'établi et de coffre occupent l'écran : le HUD s'efface.
                            ui::hud(ctx, atlas_ui, &session.player, &info);
                        }
                        if session.loading {
                            // L'écran de chargement plein écran remplace le HUD.
                        } else if session.player.is_dead() {
                            // L'écran de mort recouvre tout : le HUD s'efface.
                            death_action = ui::death_screen(ctx, session.drops.len());
                        } else if session.paused {
                            if ingame_settings {
                                settings_action =
                                    ui::settings_screen(ctx, config, settings_message);
                            } else {
                                let status =
                                    session.save_status.as_ref().map(|(text, _)| text.as_str());
                                pause_action = ui::pause_menu(
                                    ctx,
                                    session.world.name(),
                                    session.world.seed(),
                                    status,
                                );
                            }
                        } else if let Some(pos) = session.open_chest {
                            if let Some(chest) = session.chests.get(pos) {
                                chest_action = ui::chest_window(
                                    ctx,
                                    atlas_ui,
                                    chest,
                                    &session.player.inventory,
                                );
                            }
                        } else if session.inventory_open {
                            inventory_action = ui::inventory_window(
                                ctx,
                                atlas_ui,
                                &mut session.player.inventory,
                                session.near_workbench,
                                workshop,
                            );
                        }
                        if show_debug {
                            let streaming_stats = session.streaming.stats();
                            let world_stats = session.world.stream_stats();
                            let chunk = ChunkPos::from_world(fx, fy, fz).0;
                            let debug = ui::DebugInfo {
                                fps: frame_metrics.fps(),
                                frame_ms: frame_metrics.frame_ms(),
                                average_frame_ms: frame_metrics.average_ms(),
                                max_frame_ms: frame_metrics.max_ms(),
                                visible_chunks: render_stats.visible_chunks,
                                meshed_chunks: render_stats.meshed_chunks,
                                loaded_chunks: session.world.loaded_chunk_count(),
                                pending_meshes: session.world.pending_mesh_count(),
                                stream_queued: world_stats.queued,
                                stream_in_flight: world_stats.in_flight,
                                workers: streaming_stats.workers,
                                chunks_generated: streaming_stats.generated,
                                average_generation_ms: streaming_stats.average_generation_nanos
                                    as f32
                                    / 1_000_000.0,
                                opaque_triangles: render_stats.opaque_triangles,
                                water_triangles: render_stats.water_triangles,
                                total_triangles: render_stats.total_triangles,
                                scene_draw_calls: render_stats.scene_draw_calls,
                                entity_draw_calls: render_stats.entity_draw_calls,
                                water_draw_calls: render_stats.water_draw_calls,
                                ui_draw_calls: render_stats.ui_draw_calls,
                                simulation_ms: frame_metrics.simulation_ms(),
                                streaming_ms: frame_metrics.streaming_ms(),
                                meshing_ms: frame_metrics.meshing_ms(),
                                upload_ms: frame_metrics.upload_ms(),
                                position: [fx, fy, fz],
                                chunk: [chunk.x, chunk.y, chunk.z],
                                biome: biome.display_name(),
                                seed: session.world.seed(),
                                generator_version: session.world.generator_version(),
                            };
                            ui::debug_overlay(ctx, &debug);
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
                if menu_action.open_worlds {
                    self.open_worlds();
                } else if menu_action.new_world {
                    self.open_new_world(Screen::MainMenu);
                } else if menu_action.open_settings {
                    self.open_settings();
                } else if menu_action.open_statistics {
                    self.open_statistics();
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
            Screen::Worlds => {
                if let Some(dir) = worlds_action.load {
                    self.load_existing(&dir);
                    scene_changed = self.session.is_some();
                } else if let Some(dir) = worlds_action.delete {
                    self.delete_world(&dir);
                } else if worlds_action.new_world {
                    self.open_new_world(Screen::Worlds);
                } else if worlds_action.back {
                    self.pending_delete = None;
                    self.worlds_message = None;
                    self.screen = Screen::MainMenu;
                    self.input.clear();
                }
            }
            Screen::NewWorld => {
                if new_world_action.reroll {
                    self.world_creation.reroll(random_seed());
                } else if new_world_action.back {
                    self.screen = self.new_world_parent;
                    self.input.clear();
                } else if let Some(setup) = new_world_action.create.take() {
                    self.create_world_from_setup(&setup);
                    scene_changed = true;
                }
            }
            Screen::Settings => {
                if settings_action.changed {
                    self.apply_config_change();
                }
                if settings_action.back {
                    self.close_settings();
                }
            }
            Screen::Statistics => {
                if statistics_action.back {
                    self.screen = Screen::MainMenu;
                    self.input.clear();
                }
            }
            Screen::Playing => {
                let mut lock_after: Option<bool> = None;
                let mut exit_after = false;
                let mut to_menu = false;
                if let Some(session) = self.session.as_mut() {
                    let outcome = apply_playing_actions(
                        session,
                        &death_action,
                        &pause_action,
                        &inventory_action,
                        &self.saves,
                    );
                    lock_after = outcome.lock_cursor;
                    exit_after = outcome.exit;
                    to_menu = outcome.to_menu;
                    if apply_chest_action(session, &chest_action) {
                        lock_after = Some(true);
                    }
                }
                // Sons des actions d'interface (fabrication…).
                let action_events = self
                    .session
                    .as_mut()
                    .map(|session| session.take_events())
                    .unwrap_or_default();
                self.audio.handle_events(&action_events);
                if ingame_settings {
                    if settings_action.changed {
                        self.apply_config_change();
                    }
                    if settings_action.back {
                        self.close_settings();
                    }
                } else if pause_action.settings {
                    self.ingame_settings = true;
                    self.settings_message = None;
                    self.input.clear();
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
        self.frame_metrics.record(
            frame_ms,
            simulation_ms,
            phases.streaming_ms,
            phases.meshing_ms,
            phases.upload_ms,
        );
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
        let egui_host = EguiHost::new(
            window.as_ref(),
            renderer.device(),
            renderer.surface_format(),
        );
        let atlas_ui = renderer.register_atlas_for_ui();
        log::info!("Astral prêt : {}", renderer.adapter_label());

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

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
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
                    self.input
                        .set_mouse_button(button, state == ElementState::Pressed);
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

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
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

/// Graine pseudo-aléatoire à partir de l'horloge.
fn random_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0x00A0_BE1A_4D00_0001);
    mix64(nanos ^ 0xA0BE_1A4D) & 0x7FFF_FFFF
}

/// Monde décoratif du menu : petit territoire fixe, entièrement chargé.
fn build_menu_world() -> World {
    let mut world = World::new("Astralith", 2026, 4);
    let spawn = world.spawn_point();
    world.update_streaming(feet_center(spawn), usize::MAX);
    world
}

/// Caméra de jeu dont le plan lointain couvre toute la distance de rendu (jusqu'à 32 chunks).
fn camera_for_view_distance(aspect: f32, fov: f32, chunk_radius: i32) -> Camera {
    let mut camera = Camera::new(aspect, fov);
    camera.far = (chunk_radius as f32 * 32.0 + 64.0).max(400.0);
    camera
}

/// Caméra orbitale lente autour du point de spawn pour le décor du menu.
fn menu_camera(world: Option<&World>, elapsed: f32) -> (Vec3, Vec3) {
    let Some(world) = world else {
        return (Vec3::new(8.5, 54.0, 8.5), Vec3::new(8.5, 40.0, 0.0));
    };
    let spawn = world.spawn_point();
    let angle = elapsed * 0.035 + 0.72;
    let eye = spawn
        + Vec3::new(
            angle.cos() * 27.0,
            17.5 + (elapsed * 0.17).sin() * 0.6,
            angle.sin() * 27.0,
        );
    (eye, spawn + Vec3::new(0.0, 4.2, 0.0))
}

/// Durées mesurées pour le streaming, le maillage CPU et l'envoi GPU d'une trame (ms).
#[derive(Debug, Clone, Copy, Default)]
struct PhaseTimings {
    streaming_ms: f32,
    meshing_ms: f32,
    upload_ms: f32,
}

/// Envoie au renderer tous les maillages de chunks marqués comme modifiés.
fn upload_dirty_meshes(renderer: &mut Renderer, world: &mut World) {
    upload_dirty_meshes_limited(renderer, world, usize::MAX);
}

/// Envoie au renderer au plus `max_chunks` maillages de chunks marqués comme modifiés.
/// Les chunks restants attendent la trame suivante.
fn upload_dirty_meshes_limited(
    renderer: &mut Renderer,
    world: &mut World,
    max_chunks: usize,
) -> PhaseTimings {
    let dirty = world.take_dirty_meshes_limited(max_chunks);
    let mut timings = PhaseTimings::default();
    for pos in dirty {
        if let Some(chunk) = world.chunk(pos) {
            let started = Instant::now();
            let meshes =
                mesh_chunk_layers(chunk, pos.origin(), &|x, y, z| world.get_block(x, y, z));
            timings.meshing_ms += started.elapsed().as_secs_f32() * 1000.0;
            let started = Instant::now();
            renderer.upload_chunk(pos, &meshes.opaque, &meshes.water);
            timings.upload_ms += started.elapsed().as_secs_f32() * 1000.0;
        }
    }
    timings
}

/// Avance d'un pas le chargement initial : quelques chunks demandés/générés et quelques
/// maillages envoyés au GPU par trame. Quand la file est vide, aucune requête n'est en vol et
/// tous les maillages sont envoyés, vérifie la position du joueur et termine le chargement.
fn loading_step(session: &mut Session, renderer: &mut Renderer) -> PhaseTimings {
    let streamed = advance_loading(session);
    for pos in streamed.unloaded {
        renderer.remove_chunk(pos);
    }
    let mut timings =
        upload_dirty_meshes_limited(renderer, &mut session.world, LOAD_MESHES_PER_FRAME);
    timings.streaming_ms = session.streaming.last_update_ms();
    finish_loading_if_ready(session);
    timings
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

#[cfg(test)]
mod tests {
    use super::test_support::TempDir;
    use super::*;

    #[test]
    fn camera_far_plane_covers_the_largest_render_distance() {
        let far = camera_for_view_distance(16.0 / 9.0, 70.0, 32).far;
        assert!(
            far > 32.0 * 16.0 + 64.0,
            "le plan lointain doit couvrir 32 chunks : {far}"
        );
        assert!(camera_for_view_distance(16.0 / 9.0, 70.0, 2).far >= 400.0);
    }

    #[test]
    fn first_launch_writes_config_and_next_launch_reads_its_values() {
        let temp = TempDir::new("config");
        let config_path = temp.0.join("astral_config.toml");
        let saves_dir = temp.0.join("saves");

        // Premier lancement : le fichier absent est créé avec les valeurs par défaut.
        let first = GameApp::new(StartupOptions {
            config_path: config_path.clone(),
            saves_dir: saves_dir.clone(),
            auto_world: None,
            auto_seed: None,
        });
        assert!(
            config_path.exists(),
            "astral_config.toml doit être écrit au premier lancement"
        );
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
    fn settings_are_saved_when_leaving_the_settings_screen() {
        let temp = TempDir::new("settings");
        let config_path = temp.0.join("astral_config.toml");
        let saves_dir = temp.0.join("saves");
        let mut app = GameApp::new(StartupOptions {
            config_path: config_path.clone(),
            saves_dir,
            auto_world: None,
            auto_seed: None,
        });

        app.open_settings();
        assert_eq!(app.screen, Screen::Settings);
        app.config.graphics.render_distance = 10;
        app.config.graphics.fov_degrees = 92.0;
        app.config.graphics.vsync = false;
        app.config.audio.music = 0.25;
        app.config.audio.sfx_muted = true;
        app.config.controls.mouse_sensitivity = 0.005;
        app.apply_config_change();
        app.close_settings();

        assert_eq!(app.screen, Screen::MainMenu);
        assert!(app.settings_message.is_none());
        let reloaded = GameConfig::load(&config_path).unwrap();
        assert_eq!(reloaded, app.config);
        assert_eq!(reloaded.graphics.render_distance, 10);
        assert_eq!(reloaded.graphics.fov_degrees, 92.0);
        assert!(!reloaded.graphics.vsync);
        assert_eq!(reloaded.audio.music, 0.25);
        assert!(reloaded.audio.sfx_muted);
        assert_eq!(reloaded.controls.mouse_sensitivity, 0.005);
    }

    #[test]
    fn settings_save_failure_stays_on_screen_with_a_message() {
        let temp = TempDir::new("settingsfail");
        // Un dossier à la place du fichier : l'écriture échoue.
        let config_path = temp.0.join("config-dir");
        std::fs::create_dir_all(&config_path).unwrap();
        let mut app = GameApp::new(StartupOptions {
            config_path,
            saves_dir: temp.0.join("saves"),
            auto_world: None,
            auto_seed: None,
        });

        app.open_settings();
        app.close_settings();
        assert_eq!(
            app.screen,
            Screen::Settings,
            "l'écran reste ouvert quand l'enregistrement échoue"
        );
        assert!(
            app.settings_message
                .as_deref()
                .is_some_and(|message| message.contains("Enregistrement impossible")),
            "message : {:?}",
            app.settings_message
        );
    }

    #[test]
    fn f3_toggles_the_debug_panel_only_during_a_game() {
        let temp = TempDir::new("f3");
        let mut app = GameApp::new(StartupOptions {
            config_path: temp.0.join("astral_config.toml"),
            saves_dir: temp.0.join("saves"),
            auto_world: None,
            auto_seed: None,
        });
        assert!(!app.show_debug);
        // Inactif dans les menus.
        app.handle_key(KeyCode::F3);
        assert!(
            !app.show_debug,
            "F3 ne doit rien faire dans le menu principal"
        );
        app.open_worlds();
        app.handle_key(KeyCode::F3);
        assert!(
            !app.show_debug,
            "F3 ne doit rien faire dans la liste des mondes"
        );
        app.open_settings();
        app.handle_key(KeyCode::F3);
        assert!(!app.show_debug, "F3 ne doit rien faire dans les paramètres");

        // Actif pendant le chargement initial.
        app.start_new_game("Debug".to_string(), 42);
        assert_eq!(app.screen, Screen::Playing);
        assert!(
            app.session.as_ref().is_some_and(|session| session.loading),
            "la nouvelle partie doit commencer par le chargement"
        );
        app.handle_key(KeyCode::F3);
        assert!(
            app.show_debug,
            "F3 doit activer le panneau pendant le chargement"
        );

        // Actif aussi en pause.
        if let Some(session) = app.session.as_mut() {
            session.loading = false;
            session.paused = true;
        }
        app.handle_key(KeyCode::F3);
        assert!(!app.show_debug, "F3 doit désactiver le panneau en pause");
        app.handle_key(KeyCode::F3);
        assert!(app.show_debug, "F3 doit fonctionner en pause");

        // Le retour au menu masque le panneau et F3 redevient inactif.
        app.return_to_menu();
        assert!(!app.show_debug);
        app.handle_key(KeyCode::F3);
        assert!(!app.show_debug);
    }

    #[test]
    fn deleting_a_world_refreshes_the_list_and_reports_errors() {
        let temp = TempDir::new("deleteapp");
        let saves_dir = temp.0.join("saves");
        let saves = SaveManager::new(&saves_dir);
        let keep = saves.save_world("À garder", 1, &[], b"{}", None).unwrap();
        let gone = saves
            .save_world("À supprimer", 2, &[], b"{}", None)
            .unwrap();
        let mut app = GameApp::new(StartupOptions {
            config_path: temp.0.join("astral_config.toml"),
            saves_dir,
            auto_world: None,
            auto_seed: None,
        });
        assert_eq!(app.worlds.len(), 2);

        app.open_worlds();
        assert_eq!(app.screen, Screen::Worlds);
        app.delete_world(&gone);
        assert_eq!(app.screen, Screen::Worlds);
        assert_eq!(app.worlds.len(), 1);
        assert_eq!(app.worlds[0].dir_name, keep);
        assert!(app.worlds_message.is_none());
        assert!(!saves.world_dir(&gone).exists());
        assert!(saves.world_dir(&keep).exists());

        // Monde déjà supprimé : l'erreur est affichée et la liste reste intacte.
        app.delete_world(&gone);
        assert_eq!(app.worlds.len(), 1);
        assert!(
            app.worlds_message
                .as_deref()
                .is_some_and(|message| message.contains("Suppression impossible")),
            "message : {:?}",
            app.worlds_message
        );
    }

    #[test]
    fn new_world_screen_navigation_and_creation_apply_the_chosen_settings() {
        let temp = TempDir::new("newworld");
        let config_path = temp.0.join("astral_config.toml");
        let saves_dir = temp.0.join("saves");
        let mut app = GameApp::new(StartupOptions {
            config_path: config_path.clone(),
            saves_dir,
            auto_world: None,
            auto_seed: None,
        });
        assert_eq!(app.screen, Screen::MainMenu);

        // Depuis le menu, « Nouveau monde » ouvre l'écran de réglages ; Échap revient au menu.
        app.open_new_world(Screen::MainMenu);
        assert_eq!(app.screen, Screen::NewWorld);
        assert_eq!(
            app.world_creation.setup().map(|setup| setup.seed),
            Some(app.world_creation.seed().unwrap())
        );
        app.handle_key(KeyCode::Escape);
        assert_eq!(app.screen, Screen::MainMenu);

        // Depuis la liste des mondes, Échap revient à la liste.
        app.open_worlds();
        app.open_new_world(Screen::Worlds);
        assert_eq!(app.screen, Screen::NewWorld);
        app.handle_key(KeyCode::Escape);
        assert_eq!(app.screen, Screen::Worlds);

        // Les statistiques s'ouvrent et se ferment avec Échap.
        app.open_statistics();
        assert_eq!(app.screen, Screen::Statistics);
        app.handle_key(KeyCode::Escape);
        assert_eq!(app.screen, Screen::MainMenu);

        // Création avec des réglages personnalisés : ils sont appliqués au monde et enregistrés.
        app.open_new_world(Screen::MainMenu);
        app.world_creation.name = "Royaume de l'Aube".to_string();
        app.world_creation.seed_text = "777".to_string();
        app.world_creation.start_hour = 18.0;
        app.world_creation.day_length_seconds = 1800.0;
        app.world_creation.render_distance = 4;
        let setup = app.world_creation.setup().expect("réglages valides");
        app.create_world_from_setup(&setup);
        assert_eq!(app.screen, Screen::Playing);
        let session = app.session.as_ref().expect("session créée");
        assert!(session.loading);
        assert_eq!(session.world.name(), "Royaume de l'Aube");
        assert_eq!(session.world.seed(), 777);
        assert_eq!(session.world.chunk_radius(), 4);
        assert_eq!(session.clock.day_length(), 1800.0);
        assert!((session.clock.hour() - 18.0).abs() < 1e-4);
        let saved = GameConfig::load(&config_path).unwrap();
        assert_eq!(saved.world.start_hour, 18.0);
        assert_eq!(saved.world.day_length_seconds, 1800.0);
        assert_eq!(saved.graphics.render_distance, 4);
    }

    #[test]
    fn opening_new_world_replaces_previous_draft_with_fresh_defaults() {
        let temp = TempDir::new("freshdraft");
        let mut app = GameApp::new(StartupOptions {
            config_path: temp.0.join("astral_config.toml"),
            saves_dir: temp.0.join("saves"),
            auto_world: None,
            auto_seed: None,
        });
        app.open_new_world(Screen::MainMenu);
        app.world_creation.name = "Brouillon".to_string();
        app.world_creation.name_custom = true;
        app.world_creation.start_hour = 2.0;
        app.open_new_world(Screen::MainMenu);
        assert_ne!(app.world_creation.name, "Brouillon");
        assert!(!app.world_creation.name_custom);
        assert_eq!(app.world_creation.start_hour, app.config.world.start_hour);
        assert!(app.world_creation.setup().is_some());
    }
}
