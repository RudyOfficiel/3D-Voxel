use glam::Vec3;

use astral_engine::save::WorldSummary;
use astral_engine::voxel::block::tile;

use super::ingame::RecipeCategory;
use super::theme::{atlas_tile_uv, format_hour};
use super::*;
use crate::inventory::{Inventory, ItemId};
use crate::player::Player;

fn raw_input_with_size(size: egui::Vec2) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        ..Default::default()
    }
}

fn raw_input() -> egui::RawInput {
    raw_input_with_size(egui::vec2(1280.0, 720.0))
}

fn sample_saves() -> Vec<WorldSummary> {
    vec![
        WorldSummary {
            dir_name: "monde-test".to_string(),
            name: "Monde test".to_string(),
            seed: 42,
            saved_at: 0,
            block_count: 123,
            time_of_day: Some(8.5),
        },
        WorldSummary {
            dir_name: "royaume".to_string(),
            name: "Royaume d'Aube".to_string(),
            seed: 2026,
            saved_at: 1,
            block_count: 48,
            time_of_day: Some(18.25),
        },
    ]
}

fn sample_debug_info() -> DebugInfo<'static> {
    DebugInfo {
        fps: 60.0,
        frame_ms: 16.7,
        average_frame_ms: 16.8,
        max_frame_ms: 22.5,
        visible_chunks: 128,
        meshed_chunks: 140,
        loaded_chunks: 512,
        pending_meshes: 12,
        stream_queued: 8,
        stream_in_flight: 4,
        workers: 4,
        chunks_generated: 900,
        average_generation_ms: 0.42,
        opaque_triangles: 11000,
        water_triangles: 1345,
        total_triangles: 12345,
        scene_draw_calls: 37,
        entity_draw_calls: 1,
        water_draw_calls: 3,
        ui_draw_calls: 1,
        simulation_ms: 1.25,
        streaming_ms: 0.4,
        meshing_ms: 2.5,
        upload_ms: 0.75,
        position: [10, 40, -20],
        chunk: [0, 2, -2],
        biome: "Forêt",
        seed: 42,
        generator_version: 2,
    }
}

fn sample_player() -> Player {
    let mut player = Player::new(Vec3::new(8.5, 40.0, 8.5));
    player.inventory.add_item(ItemId::Log, 12);
    player.inventory.add_item(ItemId::StonePickaxe, 1);
    player.inventory.add_item(ItemId::Planks, 64);
    player.inventory.add_item(ItemId::Planks, 64);
    player.health = 6.0;
    player.survival = crate::survival::Survival::from_values(18.0, 12.0);
    player.hurt_flash = 0.2;
    player
}

fn sample_hud_info() -> HudInfo<'static> {
    HudInfo {
        world_name: "Monde test",
        biome: "Forêt",
        fps: 60.0,
        position: [8, 40, 8],
        near_workbench: true,
        locked: true,
        mining_progress: Some(0.4),
        toast: Some("Bienvenue dans les Terres de l'Aube !"),
        target_name: Some("Terre"),
        message: Some("Partie sauvegardée"),
        clock: "08:30",
        period: "Matin",
    }
}

fn sample_chest() -> crate::chests::ChestState {
    let mut chest = crate::chests::ChestState::new();
    chest.add_item(ItemId::Coal, 5);
    chest.add_item(ItemId::StonePickaxe, 1);
    chest
}

/// Exécute une passe egui sans GPU. Dans l'application, `Renderer::render` applique puis vide
/// les deltas de textures ; ici on les vide directement (egui refuse un delta non appliqué).
fn run_pass(ctx: &egui::Context, ui: impl FnMut(&egui::Context)) -> egui::FullOutput {
    let mut output = ctx.run_pass(raw_input(), ui);
    output.textures_delta.clear();
    output
}

fn run_pass_sized(
    ctx: &egui::Context,
    size: egui::Vec2,
    mut ui: impl FnMut(&egui::Context),
) -> egui::FullOutput {
    let mut output = ctx.run_pass(raw_input_with_size(size), &mut ui);
    output.textures_delta.clear();
    output
}

#[test]
fn loading_screen_draws_at_every_progress() {
    for progress in [0.0, 0.08, 0.42, 0.77, 1.0] {
        let ctx = egui::Context::default();
        let output = run_pass(&ctx, |ctx| {
            loading_screen(ctx, "Astralith 2026", 2026, progress);
        });
        assert!(
            output.shapes.len() > 30,
            "l'écran de chargement doit être riche en formes (progression {progress}) : {}",
            output.shapes.len()
        );
    }
}

#[test]
fn debug_info_formats_labels_and_clamps_invalid_values() {
    let info = sample_debug_info();
    let lines = info.format_lines();
    let text = lines.join("\n");
    assert_eq!(info.total_draw_calls(), 42);
    for expected in [
        "FPS 60",
        "trame 16.7 ms",
        "moy 16.8 ms",
        "max 22.5 ms",
        "128 visibles",
        "140 maillés",
        "512 chargés",
        "12 à mailler",
        "file 8",
        "vol 4",
        "workers 4",
        "générés 900",
        "0.42 ms",
        "Triangles 12345",
        "opaque 11000",
        "eau 1345",
        "appels 42",
        "scène 37",
        "entités 1",
        "interface 1",
        "Temps sim 1.25 ms",
        "stream 0.40 ms",
        "maillage 2.50 ms",
        "envoi GPU 0.75 ms",
        "Position X 10 Y 40 Z -20",
        "chunk (0, 2, -2)",
        "biome Forêt",
        "graine 42",
        "générateur v2",
    ] {
        assert!(
            text.contains(expected),
            "libellé absent : {expected}\n{text}"
        );
    }
    assert!(!text.contains("NaN") && !text.contains("inf"));

    let weird = DebugInfo {
        fps: f32::NAN,
        frame_ms: f32::INFINITY,
        average_frame_ms: f32::NEG_INFINITY,
        max_frame_ms: -3.0,
        average_generation_ms: f32::NAN,
        simulation_ms: f32::INFINITY,
        streaming_ms: f32::NAN,
        meshing_ms: f32::NEG_INFINITY,
        upload_ms: f32::NAN,
        ..info
    };
    let text = weird.format_lines().join("\n");
    assert!(
        !text.contains("NaN") && !text.to_lowercase().contains("inf"),
        "valeur non finie affichée :\n{text}"
    );
}

#[test]
fn debug_overlay_draws_at_1280_and_960() {
    for size in [egui::vec2(1280.0, 720.0), egui::vec2(960.0, 540.0)] {
        let ctx = egui::Context::default();
        let mut sizing = ctx.run_pass(raw_input_with_size(size), |ctx| {
            debug_overlay(ctx, &sample_debug_info());
        });
        sizing.textures_delta.clear();
        let mut output = ctx.run_pass(raw_input_with_size(size), |ctx| {
            debug_overlay(ctx, &sample_debug_info());
        });
        output.textures_delta.clear();
        let text_shapes = output
            .shapes
            .iter()
            .filter(|shape| matches!(shape.shape, egui::Shape::Text(_)))
            .count();
        assert!(
            text_shapes >= 5 && output.shapes.len() >= 6,
            "panneau F3 incomplet en {size:?} : {text_shapes} textes, {} formes",
            output.shapes.len()
        );
    }
}

#[test]
fn main_menu_draws_and_reports_no_action_without_clicks() {
    let ctx = egui::Context::default();
    let saves = sample_saves();
    let mut action = MenuAction::default();
    let output = run_pass(&ctx, |ctx| {
        action = main_menu(ctx, &saves, "0.3.0", None);
    });
    assert!(!output.shapes.is_empty(), "le menu principal doit dessiner");
    assert!(
        !action.open_worlds
            && !action.new_world
            && !action.open_settings
            && !action.open_statistics
            && !action.quit
    );

    let output = run_pass(&ctx, |ctx| {
        let _ = main_menu(
            ctx,
            &[],
            "0.3.0",
            Some("Impossible de charger cette sauvegarde"),
        );
    });
    assert!(!output.shapes.is_empty());
}

#[test]
fn worlds_menu_draws_list_empty_state_and_delete_confirmation() {
    let ctx = egui::Context::default();
    let saves = sample_saves();
    let mut pending_delete = None;
    let mut output = run_pass(&ctx, |ctx| {
        let action = worlds_menu(ctx, &saves, &mut pending_delete, None);
        assert!(
            action.load.is_none() && action.delete.is_none() && !action.back && !action.new_world
        );
    });
    assert!(
        !output.shapes.is_empty(),
        "le menu des mondes doit dessiner"
    );

    pending_delete = Some("monde-test".to_string());
    output = run_pass(&ctx, |ctx| {
        let action = worlds_menu(ctx, &saves, &mut pending_delete, None);
        assert!(action.load.is_none() && action.delete.is_none() && !action.back);
    });
    assert!(
        !output.shapes.is_empty(),
        "la confirmation de suppression doit dessiner"
    );
    assert_eq!(pending_delete.as_deref(), Some("monde-test"));

    // Monde disparu entre-temps : la confirmation est oubliée.
    output = run_pass(&ctx, |ctx| {
        let _ = worlds_menu(ctx, &[], &mut pending_delete, Some("Erreur"));
    });
    assert!(!output.shapes.is_empty());
    assert!(pending_delete.is_none());
}

#[test]
fn new_world_screen_draws_valid_and_invalid_states() {
    let ctx = egui::Context::default();
    let config = GameConfig::default();
    let mut creation = WorldCreation::fresh(1234, &config);
    let mut action = NewWorldAction::default();
    let output = run_pass(&ctx, |ctx| {
        action = new_world_screen(ctx, &mut creation, None);
    });
    assert!(
        !output.shapes.is_empty(),
        "l'écran de création doit dessiner"
    );
    assert!(action.create.is_none() && !action.reroll && !action.back);

    creation.seed_text = "pas un nombre".to_string();
    creation.name.clear();
    let output = run_pass(&ctx, |ctx| {
        let action = new_world_screen(ctx, &mut creation, Some("Erreur de test"));
        assert!(action.create.is_none());
    });
    assert!(!output.shapes.is_empty());
}

#[test]
fn settings_screen_draws_and_keeps_config_untouched() {
    let ctx = egui::Context::default();
    let mut config = GameConfig::default();
    let output = run_pass(&ctx, |ctx| {
        let action = settings_screen(ctx, &mut config, Some("Enregistrement impossible"));
        assert!(!action.back && !action.changed);
    });
    assert!(
        !output.shapes.is_empty(),
        "l'écran de paramètres doit dessiner"
    );
    assert_eq!(config, GameConfig::default());
}

#[test]
fn statistics_screen_draws_with_and_without_worlds() {
    let ctx = egui::Context::default();
    let saves = sample_saves();
    let output = run_pass(&ctx, |ctx| {
        let action = statistics_screen(ctx, &saves, "0.3.0");
        assert!(!action.back);
    });
    assert!(
        !output.shapes.is_empty(),
        "les statistiques doivent dessiner"
    );
    let output = run_pass(&ctx, |ctx| {
        let _ = statistics_screen(ctx, &[], "0.3.0");
    });
    assert!(!output.shapes.is_empty());
}

#[test]
fn in_game_screens_draw_without_panicking() {
    let ctx = egui::Context::default();
    let atlas = egui::TextureId::Managed(0);
    let player = sample_player();
    let info = sample_hud_info();
    let output = run_pass(&ctx, |ctx| {
        hud(ctx, atlas, &player, &info);
    });
    assert!(
        output.shapes.len() > 40,
        "le HUD doit produire de nombreuses formes"
    );

    let mut inventory = player.inventory.clone();
    let mut workshop = WorkshopState::default();
    assert_eq!(workshop.selected, 0);
    assert_eq!(workshop.category, RecipeCategory::All);
    assert!(workshop.history.is_empty());
    let output = run_pass(&ctx, |ctx| {
        let action = inventory_window(ctx, atlas, &mut inventory, false, &mut workshop);
        assert!(!action.close && action.craft.is_none());
    });
    assert!(!output.shapes.is_empty(), "l'inventaire doit dessiner");
    let output = run_pass(&ctx, |ctx| {
        let action = inventory_window(ctx, atlas, &mut inventory, true, &mut workshop);
        assert!(!action.close && action.craft.is_none());
    });
    assert!(!output.shapes.is_empty(), "l'établi doit dessiner");

    let chest = sample_chest();
    let output = run_pass(&ctx, |ctx| {
        let action = chest_window(ctx, atlas, &chest, &inventory);
        assert_eq!(action, ChestAction::default());
    });
    assert!(
        !output.shapes.is_empty(),
        "la fenêtre de coffre doit dessiner"
    );

    let output = run_pass(&ctx, |ctx| {
        let action = pause_menu(ctx, "Monde test", 42, Some("Partie sauvegardée"));
        assert!(
            !action.resume
                && !action.save
                && !action.settings
                && !action.quit_to_menu
                && !action.quit_game
        );
    });
    assert!(!output.shapes.is_empty(), "le menu pause doit dessiner");

    let output = run_pass(&ctx, |ctx| {
        let action = death_screen(ctx, 3);
        assert!(!action.respawn);
    });
    assert!(!output.shapes.is_empty(), "l'écran de mort doit dessiner");
    let _ = Inventory::new();
}

#[test]
fn every_screen_draws_at_960x540() {
    let size = egui::vec2(960.0, 540.0);
    let atlas = egui::TextureId::Managed(0);
    let saves = sample_saves();
    let config = GameConfig::default();
    let mut creation = WorldCreation::fresh(7, &config);
    let mut inventory = sample_player().inventory;
    let mut workshop = WorkshopState::default();
    let player = sample_player();
    let info = sample_hud_info();
    let chest = sample_chest();

    let ctx = egui::Context::default();
    let output = run_pass_sized(&ctx, size, |ctx| {
        let _ = main_menu(ctx, &saves, "0.3.0", None);
    });
    assert!(!output.shapes.is_empty());
    let output = run_pass_sized(&ctx, size, |ctx| {
        let _ = inventory_window(ctx, atlas, &mut inventory, true, &mut workshop);
    });
    assert!(!output.shapes.is_empty());
    let output = run_pass_sized(&ctx, size, |ctx| {
        let _ = new_world_screen(ctx, &mut creation, None);
    });
    assert!(!output.shapes.is_empty());

    let ctx = egui::Context::default();
    let output = run_pass_sized(&ctx, size, |ctx| {
        loading_screen(ctx, "Astralith 7", 7, 0.5);
    });
    assert!(output.shapes.len() > 30);
    let output = run_pass_sized(&ctx, size, |ctx| {
        let _ = settings_screen(ctx, &mut config.clone(), None);
    });
    assert!(!output.shapes.is_empty());
    let output = run_pass_sized(&ctx, size, |ctx| {
        hud(ctx, atlas, &player, &info);
    });
    assert!(!output.shapes.is_empty());
    let output = run_pass_sized(&ctx, size, |ctx| {
        let _ = chest_window(ctx, atlas, &chest, &inventory);
    });
    assert!(!output.shapes.is_empty());
    let output = run_pass_sized(&ctx, size, |ctx| {
        let _ = statistics_screen(ctx, &saves, "0.3.0");
    });
    assert!(!output.shapes.is_empty());
    let output = run_pass_sized(&ctx, size, |ctx| {
        let _ = pause_menu(ctx, "Monde test", 42, None);
    });
    assert!(!output.shapes.is_empty());
    let output = run_pass_sized(&ctx, size, |ctx| {
        let _ = death_screen(ctx, 0);
    });
    assert!(!output.shapes.is_empty());
}

#[test]
fn world_creation_validates_rerolls_and_clamps_values() {
    let config = GameConfig::default();
    let mut creation = WorldCreation::fresh(123, &config);
    assert_eq!(creation.name, "Astralith 123");
    assert_eq!(creation.seed(), Some(123));
    let setup = creation.setup().expect("réglages par défaut valides");
    assert_eq!(setup.seed, 123);
    assert_eq!(setup.name, "Astralith 123");
    assert_eq!(setup.render_distance, config.graphics.render_distance);

    // Une nouvelle graine met à jour le nom suggéré…
    creation.reroll(456);
    assert_eq!(creation.seed_text, "456");
    assert_eq!(creation.name, "Astralith 456");
    // … mais pas un nom saisi par le joueur.
    creation.name = "Mon royaume".to_string();
    creation.name_custom = true;
    creation.reroll(789);
    assert_eq!(creation.name, "Mon royaume");
    assert_eq!(creation.seed(), Some(789));

    // Nom et graine invalides bloquent la création.
    creation.name = "   ".to_string();
    assert!(creation.setup().is_none());
    creation.name = "x".repeat(33);
    assert!(creation.setup().is_none());
    creation.name = "  Royaume  ".to_string();
    creation.seed_text = "-4".to_string();
    assert!(creation.seed().is_none());
    assert!(creation.setup().is_none());
    creation.seed_text = "007".to_string();
    assert_eq!(creation.seed(), Some(7));
    let setup = creation.setup().unwrap();
    assert_eq!(
        setup.name, "Royaume",
        "les espaces autour du nom sont retirés"
    );

    // Valeurs hors bornes ramenées dans les limites du jeu.
    creation.start_hour = 25.0;
    creation.day_length_seconds = 5.0;
    creation.render_distance = 16;
    let setup = creation.setup().unwrap();
    assert_eq!(setup.render_distance, 16);
    assert_eq!(
        astral_engine::core::config::render_distance_warning(setup.render_distance),
        None,
        "pas d'avertissement jusqu'à 16 chunks"
    );
    creation.render_distance = 32;
    let setup = creation.setup().unwrap();
    assert_eq!(setup.render_distance, 32);
    assert_eq!(
        astral_engine::core::config::render_distance_warning(setup.render_distance),
        Some("Nécessite un ordinateur costaud")
    );
    creation.render_distance = 99;
    let setup = creation.setup().unwrap();
    assert_eq!(setup.start_hour, 1.0);
    assert_eq!(setup.day_length_seconds, 60.0);
    assert_eq!(setup.render_distance, 32);
}

#[test]
fn hours_are_formatted_for_world_cards() {
    assert_eq!(format_hour(0.0), "00:00");
    assert_eq!(format_hour(8.5), "08:30");
    assert_eq!(format_hour(23.999), "00:00");
    assert_eq!(format_hour(25.0), "01:00");
}

#[test]
fn atlas_uv_stays_inside_the_atlas() {
    let expected = tile::TILE_PX as f32 / tile::ATLAS_WIDTH as f32;
    for index in 0..tile::TILE_COUNT {
        let uv = atlas_tile_uv(index);
        assert!(
            uv.min.x >= 0.0 && uv.min.y >= 0.0 && uv.max.x <= 1.0 && uv.max.y <= 1.0,
            "tuile {index} hors atlas : {uv:?}"
        );
        assert!((uv.width() - expected).abs() < 1e-5);
    }
}
