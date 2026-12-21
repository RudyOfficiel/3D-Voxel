//! Application Astralith : fenêtre, boucle d'événements et rendu.
//!
//! La session de jeu et sa logique de simulation (déplacement, interactions, sauvegarde,
//! touches, actions d'interface) vivent dans [`session`], sans dépendance à la fenêtre ni au GPU.

mod session;
#[cfg(test)]
mod test_support;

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

use aube_engine::camera::{Camera, CameraPose};
use aube_engine::core::config::GameConfig;
use aube_engine::core::rng::mix64;
use aube_engine::core::{InputState, Time};
use aube_engine::physics;
use aube_engine::renderer::mesh::MeshData;
use aube_engine::renderer::{
    CameraFrame, EguiHost, FrameData, HORIZON_COLOR, Renderer, SUN_DIRECTION,
};
use aube_engine::save::{SaveManager, WorldSummary};
use aube_engine::voxel::block::{Block, tile};
use aube_engine::voxel::mesher::mesh_chunk;
use aube_engine::world::World;

use crate::gameplay::{build_creature_mesh, build_drop_mesh, load_game};
use crate::player::model::build_player_mesh;
use crate::ui;
use session::{
    Session, apply_playing_actions, exit_save, feet_center, handle_session_key, new_session,
    refresh_workbench, session_from_loaded, tick_timers, update_session,
};

/// Chunks générés et maillages envoyés au GPU par trame pendant le chargement initial.
const LOAD_CHUNKS_PER_FRAME: usize = 3;
const LOAD_MESHES_PER_FRAME: usize = 3;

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
        let session = new_session(name, seed, radius);
        self.begin_session(session);
    }

    /// Charge une partie existante depuis son dossier de sauvegarde.
    fn load_existing(&mut self, dir_name: &str) {
        let radius = self.config.graphics.render_distance as i32;
        match load_game(&self.saves, dir_name, radius) {
            Ok(loaded) => {
                let session = session_from_loaded(loaded);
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
        // F11 bascule le plein écran, sauf pendant l'écran de mort.
        let fullscreen_allowed = self
            .session
            .as_ref()
            .is_none_or(|session| !session.player.is_dead());
        if code == KeyCode::F11 && fullscreen_allowed {
            self.toggle_fullscreen();
            return;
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
        let dt = self.time.tick();
        let aspect = {
            let renderer = self.renderer.as_ref().expect("renderer");
            let (width, height) = renderer.size();
            width as f32 / height.max(1) as f32
        };

        // --- 1. Simulation, interactions et streaming des chunks ---
        let mut unlock_cursor = false;
        if let Some(session) = self.session.as_mut() {
            tick_timers(session, dt, &self.saves);

            if session.loading {
                // Chargement initial progressif : quelques chunks et maillages par trame.
                loading_step(session, self.renderer.as_mut().expect("renderer"));
                let anchor = session.player.eye_anchor();
                let pose = session.camera.update(0.0, anchor, &session.world);
                session.last_pose = Some(pose);
            } else {
                let step = update_session(
                    session,
                    &self.input,
                    dt,
                    self.config.controls.mouse_sensitivity,
                    self.cursor_locked,
                );
                let renderer = self.renderer.as_mut().expect("renderer");
                for pos in step.unloaded {
                    renderer.remove_chunk(pos);
                }
                if step.upload_meshes {
                    upload_dirty_meshes(renderer, &mut session.world);
                }
                unlock_cursor = step.unlock_cursor;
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
}
