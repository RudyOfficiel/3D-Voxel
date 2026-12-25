//! Interface du jeu (egui) : menu principal, HUD, inventaire/artisanat et pause.

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Grid, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, TextureId, Vec2, Window, pos2, vec2,
};

use aube_engine::core::config::{ControlsConfig, GameConfig};
use aube_engine::core::rng::hash2;
use aube_engine::save::WorldSummary;
use aube_engine::voxel::block::tile;
use aube_engine::world::day_night::sky_at;

use crate::chests::{CHEST_SLOTS, ChestState};
use crate::crafting::RECIPES;
use crate::inventory::{HOTBAR_SIZE, Inventory, ItemId, ItemStack};
use crate::player::{MAX_HEALTH, Player};
use crate::survival::{MAX_ENERGY, MAX_HUNGER};

const GOLD: Color32 = Color32::from_rgb(236, 190, 104);
const TEXT: Color32 = Color32::from_rgb(233, 236, 242);
const MUTED: Color32 = Color32::from_rgb(152, 162, 180);
/// Texte secondaire plus clair, pour les informations à lire sur les cartes et dialogues.
const TEXT_DIM: Color32 = Color32::from_rgb(178, 188, 205);
const PANEL: Color32 = Color32::from_rgb(14, 18, 28);

/// Demi-taille d'une case d'inventaire (côté de la case).
const SLOT_SIZE: f32 = 46.0;

/// Actions demandées depuis le menu principal.
#[derive(Debug, Default)]
pub struct MenuAction {
    pub start_new: bool,
    pub open_worlds: bool,
    pub open_settings: bool,
    pub quit: bool,
}

/// Actions demandées depuis le menu de sélection des mondes.
#[derive(Debug, Default)]
pub struct WorldsAction {
    pub load: Option<String>,
    pub delete: Option<String>,
    pub back: bool,
}

/// Actions demandées depuis l'écran des paramètres.
#[derive(Debug, Default)]
pub struct SettingsAction {
    pub back: bool,
    /// Vrai si au moins un réglage a changé pendant la passe.
    pub changed: bool,
}

/// Actions demandées depuis le menu pause.
#[derive(Debug, Default)]
pub struct PauseAction {
    pub resume: bool,
    pub save: bool,
    pub settings: bool,
    pub quit_to_menu: bool,
    pub quit_game: bool,
}

/// Actions demandées depuis l'écran inventaire / artisanat.
#[derive(Debug, Default)]
pub struct InventoryAction {
    pub craft: Option<usize>,
    pub close: bool,
}

/// Actions demandées depuis l'interface d'un coffre.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChestAction {
    /// Case du coffre cliquée : déplacer sa pile vers l'inventaire.
    pub take_from_chest: Option<usize>,
    /// Case de l'inventaire cliquée : déplacer sa pile vers le coffre.
    pub put_in_chest: Option<usize>,
    pub take_all: bool,
    pub close: bool,
}

/// Actions demandées depuis l'écran de mort.
#[derive(Debug, Default)]
pub struct DeathAction {
    pub respawn: bool,
}

/// Informations affichées par le HUD.
pub struct HudInfo<'a> {
    pub world_name: &'a str,
    pub biome: &'a str,
    pub fps: f32,
    pub position: [i32; 3],
    pub near_workbench: bool,
    pub locked: bool,
    pub mining_progress: Option<f32>,
    pub toast: Option<&'a str>,
    pub target_name: Option<&'a str>,
    pub message: Option<&'a str>,
    /// Heure du monde au format `HH:MM`.
    pub clock: &'a str,
    /// Période de la journée (« Matin », « Nuit »…).
    pub period: &'a str,
}

/// Informations du panneau de statistiques (F3).
#[derive(Debug, Clone, Copy)]
pub struct DebugInfo<'a> {
    pub fps: f32,
    pub frame_ms: f32,
    pub average_frame_ms: f32,
    pub max_frame_ms: f32,
    pub visible_chunks: usize,
    pub meshed_chunks: usize,
    pub loaded_chunks: usize,
    pub pending_meshes: usize,
    pub stream_queued: usize,
    pub stream_in_flight: usize,
    pub workers: usize,
    pub chunks_generated: u64,
    pub average_generation_ms: f32,
    pub opaque_triangles: u64,
    pub water_triangles: u64,
    pub total_triangles: u64,
    pub scene_draw_calls: u32,
    pub entity_draw_calls: u32,
    pub water_draw_calls: u32,
    pub ui_draw_calls: u32,
    pub simulation_ms: f32,
    pub streaming_ms: f32,
    pub meshing_ms: f32,
    pub upload_ms: f32,
    pub position: [i32; 3],
    pub chunk: [i32; 3],
    pub biome: &'a str,
    pub seed: u64,
    pub generator_version: u32,
}

impl DebugInfo<'_> {
    /// Total des appels de dessin de la trame.
    pub fn total_draw_calls(&self) -> u32 {
        self.scene_draw_calls + self.entity_draw_calls + self.water_draw_calls + self.ui_draw_calls
    }

    /// Lignes du panneau F3 : une ligne par famille de statistiques.
    pub fn format_lines(&self) -> [String; 5] {
        let fps = finite(self.fps);
        let frame_ms = finite(self.frame_ms);
        let average_ms = finite(self.average_frame_ms);
        let max_ms = finite(self.max_frame_ms);
        let average_generation_ms = finite(self.average_generation_ms);
        let simulation_ms = finite(self.simulation_ms);
        let streaming_ms = finite(self.streaming_ms);
        let meshing_ms = finite(self.meshing_ms);
        let upload_ms = finite(self.upload_ms);
        [
            format!(
                "FPS {fps:.0} · trame {frame_ms:.1} ms · moy {average_ms:.1} ms · max {max_ms:.1} ms"
            ),
            format!(
                "Chunks {} visibles · {} maillés · {} chargés · {} à mailler · file {} · vol {} · workers {} · générés {} · moy gén. {average_generation_ms:.2} ms",
                self.visible_chunks,
                self.meshed_chunks,
                self.loaded_chunks,
                self.pending_meshes,
                self.stream_queued,
                self.stream_in_flight,
                self.workers,
                self.chunks_generated,
            ),
            format!(
                "Triangles {} (opaque {} · eau {}) · appels {} (scène {} · entités {} · eau {} · interface {})",
                self.total_triangles,
                self.opaque_triangles,
                self.water_triangles,
                self.total_draw_calls(),
                self.scene_draw_calls,
                self.entity_draw_calls,
                self.water_draw_calls,
                self.ui_draw_calls,
            ),
            format!(
                "Temps sim {simulation_ms:.2} ms · stream {streaming_ms:.2} ms · maillage {meshing_ms:.2} ms · envoi GPU {upload_ms:.2} ms"
            ),
            format!(
                "Position X {} Y {} Z {} · chunk ({}, {}, {}) · biome {} · graine {} · générateur v{}",
                self.position[0],
                self.position[1],
                self.position[2],
                self.chunk[0],
                self.chunk[1],
                self.chunk[2],
                self.biome,
                self.seed,
                self.generator_version,
            ),
        ]
    }
}

fn finite(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// Coordonnées UV d'une tuile dans l'atlas (8 × 8 tuiles de 16 px).
pub fn atlas_tile_uv(tile_index: u8) -> Rect {
    let cols = tile::ATLAS_COLS.max(1);
    let col = (tile_index as u32 % cols) as f32;
    let row = (tile_index as u32 / cols) as f32;
    let px = tile::TILE_PX as f32;
    let width = tile::ATLAS_WIDTH as f32;
    let height = tile::ATLAS_HEIGHT as f32;
    Rect::from_min_max(
        Pos2::new(col * px / width, row * px / height),
        Pos2::new((col + 1.0) * px / width, (row + 1.0) * px / height),
    )
}

fn draw_item_icon(painter: &egui::Painter, atlas: TextureId, item: ItemId, rect: Rect) {
    painter.image(
        atlas,
        rect,
        atlas_tile_uv(item.icon_tile()),
        Color32::from_rgb(255, 255, 255),
    );
}

/// Remplit un rectangle avec un dégradé horizontal continu (couleur à gauche → couleur à droite).
fn paint_horizontal_gradient(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Remplit un rectangle avec un dégradé vertical continu (couleur en haut → couleur en bas).
fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Menu principal : décor 3D en fond, titre, nouvelle partie, sauvegardes et sortie.
pub fn main_menu(
    ctx: &egui::Context,
    saves: &[WorldSummary],
    version: &str,
    message: Option<&str>,
) -> MenuAction {
    let mut action = MenuAction::default();
    let content = ctx.content_rect();

    // Voile dégradé : sombre à gauche (lisibilité du panneau), clair à droite (le décor reste visible).
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::unique("aube_menu_backdrop"),
    ));
    paint_horizontal_gradient(
        &painter,
        content,
        Color32::from_rgba_unmultiplied(7, 10, 18, 215),
        Color32::from_rgba_unmultiplied(7, 10, 18, 18),
    );
    // Dégradés haut et bas pour encadrer le décor sans bord net.
    paint_vertical_gradient(
        &painter,
        Rect::from_min_max(
            content.min,
            Pos2::new(content.right(), content.top() + 90.0),
        ),
        Color32::from_rgba_unmultiplied(6, 9, 16, 140),
        Color32::from_rgba_unmultiplied(6, 9, 16, 0),
    );
    paint_vertical_gradient(
        &painter,
        Rect::from_min_max(
            Pos2::new(content.left(), content.bottom() - 120.0),
            content.max,
        ),
        Color32::from_rgba_unmultiplied(6, 9, 16, 0),
        Color32::from_rgba_unmultiplied(6, 9, 16, 200),
    );

    let panel_x = (content.width() * 0.055).clamp(24.0, 72.0);
    egui::Area::new(egui::Id::unique("aube_main_menu"))
        .anchor(Align2::LEFT_CENTER, [panel_x, -6.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(14, 18, 28, 238))
                .inner_margin(Margin::same(30))
                .corner_radius(CornerRadius::same(20))
                .stroke(Stroke::new(1.5, GOLD))
                .show(ui, |ui| {
                    ui.set_width(420.0);
                    ui.label(
                        RichText::new("AUBE ENGINE  ·  PROTOTYPE")
                            .size(12.0)
                            .strong()
                            .color(GOLD),
                    );
                    ui.add_space(2.0);
                    ui.label(RichText::new("ASTRALITH").size(56.0).strong().color(GOLD));
                    ui.label(
                        RichText::new(
                            "Explorez, construisez et survivez dans les Terres de l'Aube.",
                        )
                        .size(14.5)
                        .color(TEXT),
                    );
                    ui.add_space(14.0);
                    let (line, _) = ui.allocate_exact_size(vec2(420.0, 2.0), Sense::hover());
                    ui.painter().rect_filled(
                        line,
                        CornerRadius::same(1),
                        Color32::from_rgba_unmultiplied(236, 190, 104, 90),
                    );
                    ui.add_space(16.0);

                    let primary = egui::Button::new(
                        RichText::new("Nouvelle partie")
                            .size(19.0)
                            .strong()
                            .color(Color32::from_rgb(24, 20, 12)),
                    )
                    .fill(GOLD)
                    .corner_radius(10)
                    .min_size(vec2(420.0, 48.0));
                    if ui.add(primary).clicked() {
                        action.start_new = true;
                    }
                    ui.add_space(16.0);

                    let worlds_label = match saves.len() {
                        0 => "Mondes".to_string(),
                        1 => "Mondes (1 sauvegarde)".to_string(),
                        count => format!("Mondes ({count} sauvegardes)"),
                    };
                    let worlds_button = egui::Button::new(
                        RichText::new(worlds_label).size(16.0).strong().color(TEXT),
                    )
                    .fill(Color32::from_rgb(28, 36, 52))
                    .corner_radius(10)
                    .min_size(vec2(420.0, 44.0));
                    if ui
                        .add(worlds_button)
                        .on_hover_text("Voir les mondes sauvegardés, leurs vignettes et les gérer")
                        .clicked()
                    {
                        action.open_worlds = true;
                    }
                    ui.add_space(8.0);

                    let settings_button = egui::Button::new(
                        RichText::new("Paramètres").size(16.0).strong().color(TEXT),
                    )
                    .fill(Color32::from_rgb(28, 36, 52))
                    .corner_radius(10)
                    .min_size(vec2(420.0, 44.0));
                    if ui
                        .add(settings_button)
                        .on_hover_text("Graphismes, audio et commandes")
                        .clicked()
                    {
                        action.open_settings = true;
                    }
                    ui.add_space(10.0);

                    let quit = egui::Button::new(RichText::new("Quitter").size(16.0).color(TEXT))
                        .fill(Color32::from_rgb(30, 38, 54))
                        .corner_radius(10)
                        .min_size(vec2(420.0, 42.0));
                    if ui.add(quit).clicked() {
                        action.quit = true;
                    }

                    if let Some(message) = message {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(message)
                                .size(13.5)
                                .color(Color32::from_rgb(236, 140, 120)),
                        );
                    }
                });
        });

    // Pied de page : version à gauche, commandes à droite.
    let footer = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("aube_menu_footer"),
    ));
    footer.text(
        Pos2::new(content.left() + 24.0, content.bottom() - 22.0),
        Align2::LEFT_BOTTOM,
        format!("Prototype v{version} · Aube Engine"),
        FontId::proportional(12.0),
        Color32::from_rgba_unmultiplied(205, 212, 226, 185),
    );
    footer.text(
        Pos2::new(content.right() - 24.0, content.bottom() - 38.0),
        Align2::RIGHT_BOTTOM,
        "ZQSD / WASD : se déplacer · Souris : regarder · Molette : zoomer · Maj : courir · Espace : sauter",
        FontId::proportional(12.5),
        Color32::from_rgba_unmultiplied(225, 230, 240, 205),
    );
    footer.text(
        Pos2::new(content.right() - 24.0, content.bottom() - 18.0),
        Align2::RIGHT_BOTTOM,
        "Clic gauche : casser / attaquer · Clic droit : poser, manger, nourrir, tondre · E : inventaire · Échap : pause · F11 : plein écran",
        FontId::proportional(12.5),
        Color32::from_rgba_unmultiplied(225, 230, 240, 205),
    );

    action
}

/// Formate une heure (0..24) en `HH:MM`.
fn format_hour(hour: f32) -> String {
    let total_minutes = ((hour.rem_euclid(24.0)) * 60.0).round() as u32 % (24 * 60);
    format!("{:02}:{:02}", total_minutes / 60, total_minutes % 60)
}

/// Convertit une couleur linéaire du ciel (0..1) en couleur d'interface.
fn color_from_rgb(rgb: [f32; 3]) -> Color32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(channel(rgb[0]), channel(rgb[1]), channel(rgb[2]))
}

/// Nombre pseudo-aléatoire déterministe dans `0..1` pour les vignettes.
fn thumbnail_unit(seed: u64, a: i32, b: i32) -> f32 {
    (hash2(a, b, seed) % 10_000) as f32 / 10_000.0
}

/// Assombrit une couleur selon la lumière du jour (`1` en plein jour, moins la nuit).
fn shade_color(color: Color32, factor: f32) -> Color32 {
    let factor = factor.clamp(0.0, 1.5);
    let channel = |value: u8| (value as f32 * factor).clamp(0.0, 255.0).round() as u8;
    Color32::from_rgb(channel(color.r()), channel(color.g()), channel(color.b()))
}

/// Dessine une vignette procédurale d'un monde : ciel à son heure, astre, collines et sapins.
fn draw_world_thumbnail(painter: &egui::Painter, rect: Rect, seed: u64, hour: Option<f32>) {
    let sky = sky_at(hour.unwrap_or(10.0));
    let clipped = painter.with_clip_rect(rect);
    paint_vertical_gradient(
        &clipped,
        rect,
        color_from_rgb(sky.sky_zenith),
        color_from_rgb(sky.sky_horizon),
    );
    let width = rect.width();
    let height = rect.height();
    let scale = height / 108.0;
    // La végétation s'assombrit la nuit pour rester cohérente avec le ciel.
    let daylight = (1.0 - sky.star_intensity * 0.62).clamp(0.38, 1.0);

    // Étoiles la nuit.
    if sky.star_intensity > 0.05 {
        let alpha = (sky.star_intensity * 220.0).clamp(0.0, 255.0) as u8;
        for i in 0..24 {
            let fx = thumbnail_unit(seed ^ 0x0005_7A25, i, 0);
            let fy = thumbnail_unit(seed ^ 0x0005_7A25, i, 1) * 0.48;
            let point = Pos2::new(rect.left() + fx * width, rect.top() + fy * height);
            clipped.circle_filled(
                point,
                scale.max(0.8),
                Color32::from_rgba_unmultiplied(240, 244, 255, alpha),
            );
        }
    }

    // Soleil ou lune, d'après leur direction dans le ciel.
    let body_pos = |dir: [f32; 3]| {
        Pos2::new(
            (rect.center().x + dir[0] * width * 0.38)
                .clamp(rect.left() + width * 0.12, rect.right() - width * 0.12),
            (rect.bottom() - height * 0.62 - dir[1] * height * 0.30)
                .clamp(rect.top() + height * 0.12, rect.top() + height * 0.46),
        )
    };
    if sky.sun_disc > 0.05 {
        clipped.circle_filled(
            body_pos(sky.sun_dir),
            8.5 * scale,
            Color32::from_rgb(255, 228, 156),
        );
    }
    if sky.moon_disc > 0.05 {
        clipped.circle_filled(
            body_pos(sky.moon_dir),
            6.5 * scale,
            Color32::from_rgb(220, 229, 246),
        );
    }

    // Collines en escalier : lointaines (brume bleutée), intermédiaires, premier plan.
    let columns = 28usize;
    let step = width / columns as f32;
    let layers = [
        (Color32::from_rgb(106, 140, 152), 0.34f32, 0.12f32),
        (Color32::from_rgb(66, 120, 90), 0.26f32, 0.10f32),
        (Color32::from_rgb(42, 94, 58), 0.16f32, 0.10f32),
    ];
    for (layer, &(color, base, amplitude)) in layers.iter().enumerate() {
        let color = shade_color(color, daylight);
        for i in 0..columns {
            let h = thumbnail_unit(seed ^ 0xA0BE_1A4D, i as i32, layer as i32 + 1);
            let top = rect.bottom() - height * (base + amplitude * h);
            let x = rect.left() + i as f32 * step;
            clipped.rect_filled(
                Rect::from_min_max(pos2(x, top), pos2(x + step + 0.5, rect.bottom())),
                CornerRadius::ZERO,
                color,
            );
        }
    }

    // Sapins en escalier posés sur la colline du premier plan.
    let tree_count = 5;
    for i in 0..tree_count {
        let fx = (0.10
            + i as f32 / tree_count as f32 * 0.80
            + (thumbnail_unit(seed, i, 7) - 0.5) * 0.06)
            .clamp(0.06, 0.94);
        let column = ((fx * columns as f32) as i32).clamp(0, columns as i32 - 1);
        let ground_fraction = 0.16 + 0.10 * thumbnail_unit(seed ^ 0xA0BE_1A4D, column, 3);
        let ground_y = (rect.bottom() - height * ground_fraction).round();
        let center_x = (rect.left() + fx * width).round();
        let trunk_w = (3.0 * scale).round().max(2.0);
        let trunk_h = (5.0 * scale).round().max(3.0);
        clipped.rect_filled(
            Rect::from_min_max(
                pos2(center_x - trunk_w * 0.5, ground_y - trunk_h),
                pos2(center_x + trunk_w * 0.5, ground_y + 1.0),
            ),
            CornerRadius::ZERO,
            shade_color(Color32::from_rgb(94, 68, 46), daylight),
        );
        let crown_base = ground_y - trunk_h;
        let crown_dark = shade_color(Color32::from_rgb(46, 122, 72), daylight);
        let crown_light = shade_color(Color32::from_rgb(68, 148, 88), daylight);
        let tree_scale = (0.85 + thumbnail_unit(seed, i, 11) * 0.30) * scale;
        let tiers = [
            (13.0f32, 5.0f32, crown_dark),
            (9.0f32, 5.0f32, crown_dark),
            (5.0f32, 5.0f32, crown_light),
        ];
        for (tier, &(tier_w, tier_h, color)) in tiers.iter().enumerate() {
            let w = (tier_w * tree_scale).round().max(2.0);
            let h = (tier_h * tree_scale).round().max(2.0);
            let bottom = crown_base - tier as f32 * h * 0.92;
            clipped.rect_filled(
                Rect::from_min_max(
                    pos2(center_x - w * 0.5, bottom - h),
                    pos2(center_x + w * 0.5, bottom),
                ),
                CornerRadius::ZERO,
                color,
            );
        }
    }

    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, Color32::from_rgb(70, 84, 110)),
        StrokeKind::Inside,
    );
}

/// Menu de sélection des mondes : vignettes, chargement et suppression avec confirmation.
pub fn worlds_menu(
    ctx: &egui::Context,
    worlds: &[WorldSummary],
    pending_delete: &mut Option<String>,
    message: Option<&str>,
) -> WorldsAction {
    let mut action = WorldsAction::default();
    let content = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::unique("aube_worlds_backdrop"),
    ));
    painter.rect_filled(
        content,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(7, 10, 18, 208),
    );
    let list_height = (content.height() - 250.0).clamp(180.0, 420.0);

    // Oublie une confirmation qui ne correspond plus à un monde de la liste.
    if let Some(dir) = pending_delete.as_deref()
        && !worlds.iter().any(|world| world.dir_name == dir)
    {
        *pending_delete = None;
    }
    let confirming = pending_delete
        .as_deref()
        .and_then(|dir| worlds.iter().find(|world| world.dir_name == dir))
        .map(|world| (world.dir_name.clone(), world.name.clone()));

    egui::Area::new(egui::Id::unique("aube_worlds"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(14, 18, 28, 244))
                .inner_margin(Margin::same(24))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.5, GOLD))
                .show(ui, |ui| {
                    ui.set_width(720.0);
                    ui.add_enabled_ui(confirming.is_none(), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("MONDES").size(34.0).strong().color(GOLD));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Retour (Échap)").size(14.0),
                                            )
                                            .corner_radius(8),
                                        )
                                        .clicked()
                                    {
                                        action.back = true;
                                    }
                                },
                            );
                        });
                        ui.label(
                            RichText::new(match worlds.len() {
                                0 => "Aucun monde sauvegardé".to_string(),
                                1 => "1 monde sauvegardé".to_string(),
                                count => format!("{count} mondes sauvegardés"),
                            })
                            .size(13.0)
                            .color(MUTED),
                        );
                        ui.add_space(12.0);

                        if let Some(message) = message {
                            ui.label(
                                RichText::new(message)
                                    .size(13.5)
                                    .color(Color32::from_rgb(236, 140, 120)),
                            );
                            ui.add_space(8.0);
                        }

                        if worlds.is_empty() {
                            Frame::NONE
                                .fill(Color32::from_rgb(22, 28, 40))
                                .inner_margin(Margin::same(16))
                                .corner_radius(CornerRadius::same(12))
                                .stroke(Stroke::new(1.0, Color32::from_rgb(46, 56, 76)))
                                .show(ui, |ui| {
                                    ui.set_width(688.0);
                                    ui.label(
                                        RichText::new("Aucune sauvegarde pour l'instant")
                                            .size(16.0)
                                            .strong()
                                            .color(TEXT),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "Créez une nouvelle partie pour commencer l'aventure.",
                                        )
                                        .size(13.0)
                                        .color(MUTED),
                                    );
                                });
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(list_height)
                                .show(ui, |ui| {
                                    for save in worlds {
                                        Frame::NONE
                                            .fill(Color32::from_rgb(22, 28, 40))
                                            .inner_margin(Margin::same(10))
                                            .corner_radius(CornerRadius::same(12))
                                            .stroke(Stroke::new(
                                                1.0,
                                                Color32::from_rgb(46, 56, 76),
                                            ))
                                            .show(ui, |ui| {
                                                ui.set_width(690.0);
                                                ui.horizontal(|ui| {
                                                    let (thumb_rect, _) = ui.allocate_exact_size(
                                                        vec2(192.0, 108.0),
                                                        Sense::hover(),
                                                    );
                                                    draw_world_thumbnail(
                                                        ui.painter(),
                                                        thumb_rect,
                                                        save.seed,
                                                        save.time_of_day,
                                                    );
                                                    ui.add_space(14.0);
                                                    ui.vertical(|ui| {
                                                        ui.add_space(4.0);
                                                        ui.label(
                                                            RichText::new(save.name.as_str())
                                                                .size(20.0)
                                                                .strong()
                                                                .color(TEXT),
                                                        );
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Graine {}  ·  {} blocs modifiés",
                                                                save.seed, save.block_count
                                                            ))
                                                            .size(13.0)
                                                            .color(TEXT_DIM),
                                                        );
                                                        if let Some(hour) = save.time_of_day {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "Heure du monde : {}",
                                                                    format_hour(hour)
                                                                ))
                                                                .size(12.5)
                                                                .color(TEXT_DIM),
                                                            );
                                                        }
                                                        ui.add_space(10.0);
                                                        ui.horizontal(|ui| {
                                                            let play = egui::Button::new(
                                                                RichText::new("Jouer")
                                                                    .size(15.0)
                                                                    .strong()
                                                                    .color(Color32::from_rgb(
                                                                        24, 20, 12,
                                                                    )),
                                                            )
                                                            .fill(GOLD)
                                                            .corner_radius(8)
                                                            .min_size(vec2(120.0, 34.0));
                                                            if ui.add(play).clicked() {
                                                                action.load =
                                                                    Some(save.dir_name.clone());
                                                            }
                                                            let delete = egui::Button::new(
                                                                RichText::new("Supprimer")
                                                                    .size(15.0)
                                                                    .color(Color32::from_rgb(
                                                                        255, 202, 192,
                                                                    )),
                                                            )
                                                            .fill(Color32::from_rgb(52, 28, 32))
                                                            .corner_radius(8)
                                                            .stroke(Stroke::new(
                                                                1.0,
                                                                Color32::from_rgb(140, 66, 60),
                                                            ))
                                                            .min_size(vec2(120.0, 34.0));
                                                            if ui
                                                                .add(delete)
                                                                .on_hover_text(
                                                                    "Supprimer ce monde (confirmation demandée)",
                                                                )
                                                                .clicked()
                                                            {
                                                                *pending_delete =
                                                                    Some(save.dir_name.clone());
                                                            }
                                                        });
                                                    });
                                                });
                                            });
                                        ui.add_space(8.0);
                                    }
                                });
                        }
                    });
                });
        });

    // Boîte de confirmation de suppression, au premier plan.
    if let Some((dir_name, name)) = confirming {
        let dim = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("aube_delete_dim"),
        ));
        dim.rect_filled(
            content,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(6, 8, 14, 160),
        );
        egui::Area::new(egui::Id::unique("aube_delete_confirm"))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(Color32::from_rgb(20, 16, 22))
                    .inner_margin(Margin::same(24))
                    .corner_radius(CornerRadius::same(16))
                    .stroke(Stroke::new(1.5, Color32::from_rgb(198, 80, 70)))
                    .show(ui, |ui| {
                        ui.set_width(440.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("SUPPRIMER CE MONDE ?")
                                    .size(24.0)
                                    .strong()
                                    .color(Color32::from_rgb(234, 98, 86)),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("« {name} »"))
                                    .size(17.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new(
                                    "Le monde et toute sa progression seront effacés définitivement. Cette action est irréversible.",
                                )
                                .size(13.5)
                                .color(TEXT_DIM),
                            );
                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                let cancel = egui::Button::new(
                                    RichText::new("Annuler")
                                        .size(15.0)
                                        .strong()
                                        .color(Color32::from_rgb(24, 20, 12)),
                                )
                                .fill(GOLD)
                                .corner_radius(9)
                                .min_size(vec2(190.0, 40.0));
                                if ui.add(cancel).clicked() {
                                    *pending_delete = None;
                                }
                                ui.add_space(8.0);
                                let confirm = egui::Button::new(
                                    RichText::new("Supprimer définitivement")
                                        .size(15.0)
                                        .strong()
                                        .color(Color32::from_rgb(255, 212, 202)),
                                )
                                .fill(Color32::from_rgb(150, 52, 46))
                                .corner_radius(9)
                                .min_size(vec2(220.0, 40.0));
                                if ui.add(confirm).clicked() {
                                    action.delete = Some(dir_name.clone());
                                    *pending_delete = None;
                                }
                            });
                        });
                    });
            });
    }

    action
}

const CONTROL_HELP: &[(&str, &str)] = &[
    ("Se déplacer", "ZQSD / WASD ou flèches"),
    ("Regarder", "Souris"),
    ("Zoomer", "Molette"),
    ("Courir", "Maj (Shift)"),
    ("Sauter", "Espace"),
    ("Casser / attaquer", "Clic gauche"),
    ("Poser / manger / nourrir / tondre", "Clic droit"),
    ("Choisir une case", "1 à 9"),
    ("Inventaire et artisanat", "E"),
    ("Pause", "Échap"),
    ("Plein écran", "F11"),
];

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(13.0).strong().color(GOLD));
    ui.separator();
}

/// Libellé de ligne aligné sur une colonne fixe, commun à toutes les sections.
fn row_label(ui: &mut egui::Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(180.0, 20.0), Sense::hover());
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(13.5),
        TEXT,
    );
}

/// Ligne de volume : libellé, curseur en pourcentage et case « Muet ».
fn volume_row(ui: &mut egui::Ui, label: &str, value: &mut f32, muted: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        row_label(ui, label);
        let mut percent = (value.clamp(0.0, 1.0) * 100.0).round() as i32;
        if ui
            .add(egui::Slider::new(&mut percent, 0..=100).suffix(" %"))
            .changed()
        {
            *value = percent as f32 / 100.0;
            changed = true;
        }
        changed |= ui.checkbox(muted, "Muet").changed();
    });
    changed
}

/// Écran de paramètres : graphismes, audio et commandes. Les réglages s'appliquent en direct.
pub fn settings_screen(
    ctx: &egui::Context,
    config: &mut GameConfig,
    message: Option<&str>,
) -> SettingsAction {
    let mut action = SettingsAction::default();
    let content = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::unique("aube_settings_dim"),
    ));
    painter.rect_filled(
        content,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(6, 8, 14, 176),
    );

    let base_sensitivity = ControlsConfig::default().mouse_sensitivity;
    // Zone défilante adaptée à la hauteur de la fenêtre (minimum 960 × 540).
    let list_height = (content.height() - 230.0).clamp(220.0, 480.0);
    egui::Area::new(egui::Id::unique("aube_settings"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::same(24))
                .corner_radius(CornerRadius::same(16))
                .stroke(Stroke::new(1.5, GOLD))
                .show(ui, |ui| {
                    ui.set_width(700.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("PARAMÈTRES").size(32.0).strong().color(GOLD));
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    RichText::new("Les réglages s'appliquent immédiatement.")
                                        .size(12.0)
                                        .color(MUTED),
                                );
                            },
                        );
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(list_height)
                        .show(ui, |ui| {
                            ui.spacing_mut().slider_width = 300.0;

                            section_title(ui, "GRAPHISMES");
                            ui.horizontal(|ui| {
                                row_label(ui, "Distance de rendu");
                                action.changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut config.graphics.render_distance,
                                            2..=16,
                                        )
                                        .suffix(" chunks"),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                row_label(ui, "Champ de vision");
                                action.changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut config.graphics.fov_degrees,
                                            40.0..=110.0,
                                        )
                                        .step_by(1.0)
                                        .fixed_decimals(0)
                                        .suffix("°"),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                row_label(ui, "VSync");
                                action.changed |= ui
                                    .checkbox(
                                        &mut config.graphics.vsync,
                                        "Synchronisation verticale",
                                    )
                                    .changed();
                            });
                            ui.label(
                                RichText::new(
                                    "La distance de rendu s'applique au prochain chargement ou à la reprise de la partie.",
                                )
                                .size(11.5)
                                .color(MUTED),
                            );

                            section_title(ui, "AUDIO");
                            action.changed |= volume_row(
                                ui,
                                "Volume général",
                                &mut config.audio.master,
                                &mut config.audio.master_muted,
                            );
                            action.changed |= volume_row(
                                ui,
                                "Musique",
                                &mut config.audio.music,
                                &mut config.audio.music_muted,
                            );
                            action.changed |= volume_row(
                                ui,
                                "Effets sonores",
                                &mut config.audio.sfx,
                                &mut config.audio.sfx_muted,
                            );
                            action.changed |= volume_row(
                                ui,
                                "Ambiances",
                                &mut config.audio.ambient,
                                &mut config.audio.ambient_muted,
                            );

                            section_title(ui, "COMMANDES");
                            ui.horizontal(|ui| {
                                row_label(ui, "Sensibilité souris");
                                let mut multiplier =
                                    config.controls.mouse_sensitivity / base_sensitivity;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut multiplier, 0.15..=8.0)
                                            .step_by(0.05)
                                            .fixed_decimals(2)
                                            .suffix("×"),
                                    )
                                    .changed()
                                {
                                    config.controls.mouse_sensitivity =
                                        (multiplier * base_sensitivity).clamp(0.0005, 0.02);
                                    action.changed = true;
                                }
                            });
                            ui.add_space(6.0);
                            egui::Grid::new("aube_settings_keys")
                                .num_columns(4)
                                .spacing(vec2(16.0, 5.0))
                                .show(ui, |ui| {
                                    for pair in CONTROL_HELP.chunks(2) {
                                        for (label, keys) in pair {
                                            ui.label(
                                                RichText::new(*label).size(12.5).color(MUTED),
                                            );
                                            ui.label(RichText::new(*keys).size(12.5).color(TEXT));
                                        }
                                        if pair.len() == 1 {
                                            ui.label("");
                                            ui.label("");
                                        }
                                        ui.end_row();
                                    }
                                });
                        });

                    ui.add_space(6.0);
                    if let Some(message) = message {
                        ui.label(
                            RichText::new(message)
                                .size(13.0)
                                .color(Color32::from_rgb(236, 140, 120)),
                        );
                        ui.add_space(4.0);
                    }
                    ui.horizontal(|ui| {
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let back = egui::Button::new(
                                    RichText::new("Retour")
                                        .size(16.0)
                                        .strong()
                                        .color(Color32::from_rgb(24, 20, 12)),
                                )
                                .fill(GOLD)
                                .corner_radius(9)
                                .min_size(vec2(180.0, 40.0));
                                if ui.add(back).clicked() {
                                    action.back = true;
                                }
                            },
                        );
                    });
                });
        });

    action
}

/// Dessine une jauge de vitalité : libellé, 10 segments et valeur « courante / max ».
fn vital_bar(
    painter: &egui::Painter,
    origin: Pos2,
    label: &str,
    value: f32,
    max: f32,
    color: Color32,
    warning: bool,
) {
    let label_color = if warning {
        Color32::from_rgb(240, 128, 104)
    } else {
        MUTED
    };
    painter.text(
        origin,
        Align2::LEFT_TOP,
        label,
        FontId::proportional(12.0),
        label_color,
    );
    let segments = 10usize;
    let ratio = if max > 0.0 {
        (value.max(0.0) / max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let filled = (ratio * segments as f32).ceil() as usize;
    for index in 0..segments {
        let rect = Rect::from_min_size(origin + vec2(index as f32 * 23.0, 19.0), vec2(19.0, 13.0));
        let fill = if index < filled {
            if warning {
                Color32::from_rgb(236, 104, 84)
            } else {
                color
            }
        } else {
            Color32::from_rgba_unmultiplied(40, 44, 54, 200)
        };
        painter.rect_filled(rect, CornerRadius::same(3), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 120)),
            StrokeKind::Inside,
        );
    }
    painter.text(
        origin + vec2(segments as f32 * 23.0 + 6.0, 18.0),
        Align2::LEFT_TOP,
        format!("{:.0} / {:.0}", value.max(0.0).ceil(), max),
        FontId::proportional(14.0),
        TEXT,
    );
}

/// HUD en jeu : santé, réticule, barre rapide, aides et notifications.
pub fn hud(ctx: &egui::Context, atlas: TextureId, player: &Player, info: &HudInfo<'_>) {
    let content = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("aube_hud"),
    ));

    // Flash rouge lorsqu'on est blessé.
    if player.hurt_flash > 0.0 {
        let alpha = ((player.hurt_flash / 0.45).clamp(0.0, 1.0) * 80.0) as u8;
        painter.rect_filled(
            content,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(190, 30, 30, alpha),
        );
    }

    // Réticule et progression de minage.
    if info.locked {
        let c = content.center();
        let segments = [
            (c + vec2(-9.0, 0.0), c + vec2(-2.5, 0.0)),
            (c + vec2(2.5, 0.0), c + vec2(9.0, 0.0)),
            (c + vec2(0.0, -9.0), c + vec2(0.0, -2.5)),
            (c + vec2(0.0, 2.5), c + vec2(0.0, 9.0)),
        ];
        for (a, b) in segments {
            painter.line_segment(
                [a, b],
                Stroke::new(3.5, Color32::from_rgba_unmultiplied(0, 0, 0, 140)),
            );
        }
        for (a, b) in segments {
            painter.line_segment([a, b], Stroke::new(1.6, Color32::from_rgb(245, 245, 245)));
        }
        painter.circle_filled(c, 1.6, Color32::from_rgb(245, 245, 245));

        if let Some(progress) = info.mining_progress {
            let bar = Rect::from_center_size(c + vec2(0.0, 26.0), vec2(96.0, 9.0));
            painter.rect_filled(
                bar,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(10, 12, 18, 190),
            );
            let fill = Rect::from_min_size(
                bar.min + vec2(1.0, 1.0),
                vec2(
                    (bar.width() - 2.0) * progress.clamp(0.0, 1.0),
                    bar.height() - 2.0,
                ),
            );
            painter.rect_filled(fill, CornerRadius::same(3), GOLD);
        }
        if let Some(target) = info.target_name {
            painter.text(
                c + vec2(0.0, 44.0),
                Align2::CENTER_TOP,
                target,
                FontId::proportional(14.0),
                Color32::from_rgb(240, 240, 240),
            );
        }
    }

    // Vitalité (en haut à gauche) : santé, faim et énergie.
    let origin = content.left_top() + vec2(22.0, 20.0);
    vital_bar(
        &painter,
        origin,
        "SANTÉ",
        player.health,
        MAX_HEALTH,
        Color32::from_rgb(214, 62, 62),
        false,
    );
    let survival = &player.survival;
    let hunger_label = if survival.hunger <= 0.0 {
        "FAIM — famine !"
    } else if survival.is_hungry() {
        "FAIM — basse"
    } else {
        "FAIM"
    };
    vital_bar(
        &painter,
        origin + vec2(0.0, 38.0),
        hunger_label,
        survival.hunger,
        MAX_HUNGER,
        Color32::from_rgb(222, 146, 64),
        survival.is_hungry(),
    );
    let energy_label = if survival.is_exhausted() {
        "ÉNERGIE — basse"
    } else {
        "ÉNERGIE"
    };
    vital_bar(
        &painter,
        origin + vec2(0.0, 76.0),
        energy_label,
        survival.energy,
        MAX_ENERGY,
        Color32::from_rgb(86, 166, 220),
        survival.is_exhausted(),
    );

    // Informations du monde (en haut à droite).
    let right = content.right_top() + vec2(-22.0, 18.0);
    painter.text(
        right,
        Align2::RIGHT_TOP,
        info.world_name,
        FontId::proportional(17.0),
        GOLD,
    );
    painter.text(
        right + vec2(0.0, 22.0),
        Align2::RIGHT_TOP,
        format!("{}  ·  {:.0} i/s", info.biome, info.fps),
        FontId::proportional(13.0),
        TEXT,
    );
    painter.text(
        right + vec2(0.0, 40.0),
        Align2::RIGHT_TOP,
        format!(
            "X {}  Y {}  Z {}",
            info.position[0], info.position[1], info.position[2]
        ),
        FontId::proportional(12.0),
        MUTED,
    );
    // Horloge discrète : période et heure du monde, sous les coordonnées.
    painter.text(
        right + vec2(0.0, 58.0),
        Align2::RIGHT_TOP,
        format!("{}  ·  {}", info.period, info.clock),
        FontId::proportional(13.0),
        Color32::from_rgb(214, 206, 184),
    );
    if info.near_workbench {
        painter.text(
            right + vec2(0.0, 78.0),
            Align2::RIGHT_TOP,
            "Établi à proximité · E pour fabriquer",
            FontId::proportional(13.0),
            GOLD,
        );
    }

    // Notification en haut au centre.
    if let Some(toast) = info.toast {
        let width = (toast.chars().count() as f32 * 8.2 + 44.0).max(180.0);
        let rect = Rect::from_center_size(
            Pos2::new(content.center().x, content.top() + 64.0),
            vec2(width, 34.0),
        );
        painter.rect_filled(
            rect,
            CornerRadius::same(10),
            Color32::from_rgba_unmultiplied(12, 16, 24, 215),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(236, 190, 104, 160)),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            toast,
            FontId::proportional(15.0),
            TEXT,
        );
    }
    if let Some(message) = info.message {
        painter.text(
            Pos2::new(content.center().x, content.top() + 104.0),
            Align2::CENTER_CENTER,
            message,
            FontId::proportional(15.0),
            GOLD,
        );
    }

    // Barre rapide (9 cases).
    let gap = 6.0;
    let total = HOTBAR_SIZE as f32 * SLOT_SIZE + (HOTBAR_SIZE as f32 - 1.0) * gap;
    let x0 = content.center().x - total / 2.0;
    let y0 = content.bottom() - 84.0;
    for index in 0..HOTBAR_SIZE {
        let rect = Rect::from_min_size(
            Pos2::new(x0 + index as f32 * (SLOT_SIZE + gap), y0),
            Vec2::splat(SLOT_SIZE),
        );
        let selected = index == player.selected;
        painter.rect_filled(
            rect,
            CornerRadius::same(9),
            Color32::from_rgba_unmultiplied(12, 15, 22, 195),
        );
        if selected {
            painter.rect_filled(
                rect,
                CornerRadius::same(9),
                Color32::from_rgba_unmultiplied(236, 190, 104, 38),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(9),
                Stroke::new(2.5, GOLD),
                StrokeKind::Inside,
            );
        } else {
            painter.rect_stroke(
                rect,
                CornerRadius::same(9),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
                StrokeKind::Inside,
            );
        }
        painter.text(
            rect.left_top() + vec2(5.0, 3.0),
            Align2::LEFT_TOP,
            format!("{}", index + 1),
            FontId::proportional(11.0),
            if selected { GOLD } else { MUTED },
        );
        if let Some(stack) = player.inventory.slot(index) {
            draw_item_icon(&painter, atlas, stack.item, rect.shrink(9.0));
            if stack.count > 1 {
                painter.text(
                    rect.right_bottom() + vec2(-6.0, -4.0),
                    Align2::RIGHT_BOTTOM,
                    stack.count.to_string(),
                    FontId::proportional(15.0),
                    Color32::WHITE,
                );
            }
        }
    }

    if info.locked {
        painter.text(
            Pos2::new(content.center().x, content.bottom() - 15.0),
            Align2::CENTER_CENTER,
            "ZQSD/WASD : bouger · Maj : courir · Espace : sauter · Clic gauche : casser / attaquer · Clic droit : ouvrir un coffre / poser / manger / nourrir / tondre · E : inventaire · Échap : pause",
            FontId::proportional(12.5),
            Color32::from_rgba_unmultiplied(225, 230, 240, 180),
        );
    }
}

/// Fenêtre inventaire (grille 9 × 4) et artisanat (liste des recettes).
pub fn inventory_window(
    ctx: &egui::Context,
    atlas: TextureId,
    inventory: &mut Inventory,
    near_workbench: bool,
) -> InventoryAction {
    let mut action = InventoryAction::default();
    let slots: Vec<Option<ItemStack>> = inventory.slots().to_vec();

    Window::new("inventaire")
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .order(egui::Order::Foreground)
        .frame(
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::same(20))
                .corner_radius(CornerRadius::same(16))
                .stroke(Stroke::new(1.5, Color32::from_rgb(70, 84, 110))),
        )
        .show(ctx, |ui| {
            ui.set_width(850.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Inventaire & artisanat").size(24.0).strong().color(GOLD));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Fermer (E)").size(14.0))
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        action.close = true;
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                // Grille de l'inventaire.
                ui.vertical(|ui| {
                    Grid::new("aube_inventory_grid")
                        .spacing(vec2(5.0, 5.0))
                        .show(ui, |ui| {
                            for (index, stack) in slots.iter().enumerate() {
                                let (rect, response) =
                                    ui.allocate_exact_size(Vec2::splat(SLOT_SIZE), Sense::hover());
                                let hotbar_slot = index < HOTBAR_SIZE;
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    Color32::from_rgb(24, 30, 42),
                                );
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(8),
                                    Stroke::new(
                                        1.0,
                                        if hotbar_slot {
                                            Color32::from_rgb(150, 122, 70)
                                        } else {
                                            Color32::from_rgb(58, 68, 88)
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                if let Some(stack) = stack {
                                    draw_item_icon(ui.painter(), atlas, stack.item, rect.shrink(7.0));
                                    if stack.count > 1 {
                                        ui.painter().text(
                                            rect.right_bottom() + vec2(-4.0, -2.0),
                                            Align2::RIGHT_BOTTOM,
                                            stack.count.to_string(),
                                            FontId::proportional(13.0),
                                            Color32::WHITE,
                                        );
                                    }
                                    let mut tooltip = format!(
                                        "{} ×{}",
                                        stack.item.display_name(),
                                        stack.count
                                    );
                                    if let Some(nutrition) = stack.item.food_nutrition() {
                                        tooltip.push_str(&format!(" · +{:.0} faim", nutrition));
                                    }
                                    response.on_hover_text(tooltip);
                                }
                                if index % HOTBAR_SIZE == HOTBAR_SIZE - 1 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Les 9 premières cases forment la barre rapide (touches 1 à 9). Clic droit en jeu : manger, nourrir un Sylvain avec des baies ou le tondre.",
                        )
                        .size(12.0)
                        .color(MUTED),
                    );
                });

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(8.0);

                // Colonne artisanat.
                ui.vertical(|ui| {
                    ui.set_width(330.0);
                    ui.label(RichText::new("Artisanat").size(19.0).strong().color(GOLD));
                    ui.label(
                        RichText::new(if near_workbench {
                            "Établi à proximité : toutes les recettes sont disponibles."
                        } else {
                            "Fabriquez un établi et restez à moins de 4 blocs pour débloquer les outils."
                        })
                        .size(12.5)
                        .color(if near_workbench { GOLD } else { MUTED }),
                    );
                    ui.add_space(8.0);
                    for (index, recipe) in RECIPES.iter().enumerate() {
                        let can = recipe.can_craft(inventory, near_workbench);
                        Frame::NONE
                            .fill(Color32::from_rgb(22, 28, 40))
                            .inner_margin(Margin::same(9))
                            .corner_radius(CornerRadius::same(10))
                            .show(ui, |ui| {
                                ui.set_width(310.0);
                                ui.horizontal(|ui| {
                                    let (icon_rect, _) = ui
                                        .allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                                    ui.painter().rect_filled(
                                        icon_rect,
                                        CornerRadius::same(7),
                                        Color32::from_rgb(14, 18, 26),
                                    );
                                    draw_item_icon(
                                        ui.painter(),
                                        atlas,
                                        recipe.output.item,
                                        icon_rect.shrink(5.0),
                                    );
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} ×{}",
                                                recipe.output.item.display_name(),
                                                recipe.output.count
                                            ))
                                            .size(15.0)
                                            .strong()
                                            .color(if can { TEXT } else { MUTED }),
                                        );
                                        ui.label(
                                            RichText::new(recipe.inputs_description())
                                                .size(12.5)
                                                .color(MUTED),
                                        );
                                        if let Some(nutrition) = recipe.output.item.food_nutrition() {
                                            ui.label(
                                                RichText::new(format!("+{:.0} faim", nutrition))
                                                    .size(11.5)
                                                    .color(MUTED),
                                            );
                                        }
                                        if recipe.requires_workbench {
                                            ui.label(
                                                RichText::new(if near_workbench {
                                                    "Établi requis : présent"
                                                } else {
                                                    "Établi requis : absent"
                                                })
                                                .size(11.5)
                                                .color(if near_workbench {
                                                    GOLD
                                                } else {
                                                    Color32::from_rgb(200, 124, 112)
                                                }),
                                            );
                                        }
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add_enabled(
                                                    can,
                                                    egui::Button::new(
                                                        RichText::new("Fabriquer").size(13.0),
                                                    )
                                                    .corner_radius(8),
                                                )
                                                .clicked()
                                            {
                                                action.craft = Some(index);
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(5.0);
                    }
                });
            });
        });

    action
}

/// Interface d'un coffre : grille du coffre (9 × 3), inventaire du joueur et bouton
/// « Tout prendre ». Un clic sur une pile la déplace vers l'autre grille.
pub fn chest_window(
    ctx: &egui::Context,
    atlas: TextureId,
    chest: &ChestState,
    inventory: &Inventory,
) -> ChestAction {
    let mut action = ChestAction::default();
    let chest_slots = chest.slots();
    let player_slots = inventory.slots();

    Window::new("coffre")
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .order(egui::Order::Foreground)
        .frame(
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::same(20))
                .corner_radius(CornerRadius::same(16))
                .stroke(Stroke::new(1.5, Color32::from_rgb(70, 84, 110))),
        )
        .show(ctx, |ui| {
            ui.set_width(9.0 * SLOT_SIZE + 8.0 * 5.0 + 8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Coffre").size(24.0).strong().color(GOLD));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Fermer (Échap)").size(14.0))
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        action.close = true;
                    }
                });
            });
            ui.add_space(8.0);

            let draw_slot = |ui: &mut egui::Ui, stack: Option<ItemStack>, hint: &str| {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(SLOT_SIZE), Sense::click());
                let hovered = response.hovered();
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(8),
                    if hovered {
                        Color32::from_rgb(34, 42, 58)
                    } else {
                        Color32::from_rgb(24, 30, 42)
                    },
                );
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, Color32::from_rgb(58, 68, 88)),
                    StrokeKind::Inside,
                );
                if let Some(stack) = stack {
                    draw_item_icon(ui.painter(), atlas, stack.item, rect.shrink(7.0));
                    if stack.count > 1 {
                        ui.painter().text(
                            rect.right_bottom() + vec2(-4.0, -2.0),
                            Align2::RIGHT_BOTTOM,
                            stack.count.to_string(),
                            FontId::proportional(13.0),
                            Color32::WHITE,
                        );
                    }
                    response.on_hover_text(format!(
                        "{} ×{} · {hint}",
                        stack.item.display_name(),
                        stack.count
                    ))
                } else {
                    response
                }
                .clicked()
            };

            Grid::new("aube_chest_grid")
                .spacing(vec2(5.0, 5.0))
                .show(ui, |ui| {
                    for index in 0..CHEST_SLOTS {
                        let stack = chest_slots.get(index).copied().flatten();
                        if draw_slot(ui, stack, "prendre") {
                            action.take_from_chest = Some(index);
                        }
                        if index % HOTBAR_SIZE == HOTBAR_SIZE - 1 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Inventaire").size(17.0).strong().color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Tout prendre").size(14.0))
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        action.take_all = true;
                    }
                });
            });
            ui.add_space(4.0);
            Grid::new("aube_chest_inventory_grid")
                .spacing(vec2(5.0, 5.0))
                .show(ui, |ui| {
                    for (index, &stack) in player_slots.iter().enumerate() {
                        if draw_slot(ui, stack, "déposer") {
                            action.put_in_chest = Some(index);
                        }
                        if index % HOTBAR_SIZE == HOTBAR_SIZE - 1 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Cliquez sur une pile pour la déplacer. Si l'inventaire est plein, le reliquat reste dans le coffre.",
                )
                .size(12.0)
                .color(MUTED),
            );
        });

    action
}

/// Menu pause : reprendre, sauvegarder, revenir au menu ou quitter.
pub fn pause_menu(
    ctx: &egui::Context,
    world_name: &str,
    seed: u64,
    status: Option<&str>,
) -> PauseAction {
    let mut action = PauseAction::default();
    let content = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::unique("aube_pause_dim"),
    ));
    painter.rect_filled(
        content,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(6, 8, 14, 150),
    );

    egui::Area::new(egui::Id::unique("aube_pause"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::same(26))
                .corner_radius(CornerRadius::same(16))
                .stroke(Stroke::new(1.5, GOLD))
                .show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("PAUSE").size(34.0).strong().color(GOLD));
                        ui.label(
                            RichText::new(format!("{world_name} · graine {seed}"))
                                .size(13.0)
                                .color(MUTED),
                        );
                        ui.add_space(16.0);
                        let resume = egui::Button::new(
                            RichText::new("Reprendre")
                                .size(17.0)
                                .strong()
                                .color(Color32::from_rgb(24, 20, 12)),
                        )
                        .fill(GOLD)
                        .corner_radius(9)
                        .min_size(vec2(300.0, 42.0));
                        if ui.add(resume).clicked() {
                            action.resume = true;
                        }
                        ui.add_space(8.0);
                        if ui
                            .add_sized(
                                [300.0, 40.0],
                                egui::Button::new(RichText::new("Sauvegarder").size(16.0))
                                    .corner_radius(9),
                            )
                            .clicked()
                        {
                            action.save = true;
                        }
                        ui.add_space(8.0);
                        if ui
                            .add_sized(
                                [300.0, 40.0],
                                egui::Button::new(RichText::new("Paramètres").size(16.0))
                                    .corner_radius(9),
                            )
                            .clicked()
                        {
                            action.settings = true;
                        }
                        ui.add_space(8.0);
                        if ui
                            .add_sized(
                                [300.0, 40.0],
                                egui::Button::new(
                                    RichText::new("Retour au menu principal").size(16.0),
                                )
                                .corner_radius(9),
                            )
                            .clicked()
                        {
                            action.quit_to_menu = true;
                        }
                        ui.add_space(8.0);
                        if ui
                            .add_sized(
                                [300.0, 40.0],
                                egui::Button::new(RichText::new("Quitter le jeu").size(16.0))
                                    .corner_radius(9),
                            )
                            .clicked()
                        {
                            action.quit_game = true;
                        }
                        if let Some(status) = status {
                            ui.add_space(10.0);
                            ui.label(RichText::new(status).size(13.0).color(MUTED));
                        }
                    });
                });
        });

    action
}

/// Panneau compact de statistiques (F3), en police monospace au-dessus de la barre rapide.
pub fn debug_overlay(ctx: &egui::Context, info: &DebugInfo<'_>) {
    egui::Area::new(egui::Id::unique("aube_debug"))
        .anchor(Align2::LEFT_BOTTOM, [12.0, -90.0])
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(8, 11, 18, 220))
                .inner_margin(Margin::symmetric(10, 7))
                .corner_radius(CornerRadius::same(8))
                .stroke(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(236, 190, 104, 110),
                ))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for line in info.format_lines() {
                        ui.label(
                            RichText::new(line)
                                .font(FontId::monospace(11.0))
                                .color(Color32::from_rgb(214, 222, 234)),
                        );
                    }
                });
        });
}

/// Message affiché pendant le chargement initial progressif des chunks.
pub fn loading_notice(ctx: &egui::Context) {
    egui::Area::new(egui::Id::unique("aube_loading"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(10, 13, 22, 235))
                .inner_margin(Margin::symmetric(28, 20))
                .corner_radius(CornerRadius::same(14))
                .stroke(Stroke::new(1.0, GOLD))
                .show(ui, |ui| {
                    ui.set_width(320.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Chargement du monde…")
                                .size(22.0)
                                .strong()
                                .color(GOLD),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Les chunks autour de vous se préparent.")
                                .size(13.5)
                                .color(MUTED),
                        );
                    });
                });
        });
}

/// Écran de mort : voile sombre, bilan et bouton pour réapparaître.
pub fn death_screen(ctx: &egui::Context, dropped: usize) -> DeathAction {
    let mut action = DeathAction::default();
    let content = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::unique("aube_death_dim"),
    ));
    painter.rect_filled(
        content,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(24, 6, 9, 190),
    );

    egui::Area::new(egui::Id::unique("aube_death"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(Color32::from_rgb(22, 13, 17))
                .inner_margin(Margin::same(28))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.5, Color32::from_rgb(198, 80, 70)))
                .show(ui, |ui| {
                    ui.set_width(380.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("VOUS ÊTES MORT")
                                .size(36.0)
                                .strong()
                                .color(Color32::from_rgb(234, 98, 86)),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Vos objets sont tombés au sol, autour de vous.")
                                .size(14.5)
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(if dropped > 0 {
                                format!(
                                    "{dropped} tas d'objets à récupérer après votre réapparition."
                                )
                            } else {
                                "Votre inventaire était vide.".to_string()
                            })
                            .size(13.0)
                            .color(MUTED),
                        );
                        ui.add_space(20.0);
                        let respawn = egui::Button::new(
                            RichText::new("Réapparaître")
                                .size(18.0)
                                .strong()
                                .color(Color32::from_rgb(24, 20, 12)),
                        )
                        .fill(GOLD)
                        .corner_radius(10)
                        .min_size(vec2(330.0, 46.0));
                        if ui.add(respawn).clicked() {
                            action.respawn = true;
                        }
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Entrée ou Espace : réapparaître au point de départ")
                                .size(12.0)
                                .color(MUTED),
                        );
                    });
                });
        });

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Inventory;
    use glam::Vec3;

    fn raw_input_with_size(size: Vec2) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        }
    }

    fn raw_input() -> egui::RawInput {
        raw_input_with_size(vec2(1280.0, 720.0))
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

    /// Exécute une passe egui sans GPU. Dans l'application, `Renderer::render` applique puis vide
    /// les deltas de textures ; ici on les vide directement (egui refuse un delta non appliqué).
    fn run_pass(ctx: &egui::Context, ui: impl FnMut(&egui::Context)) -> egui::FullOutput {
        let mut output = ctx.run_pass(raw_input(), ui);
        output.textures_delta.clear();
        output
    }

    #[test]
    fn loading_notice_draws() {
        let ctx = egui::Context::default();
        let output = run_pass(&ctx, loading_notice);
        assert!(
            !output.shapes.is_empty(),
            "le message de chargement doit dessiner"
        );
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

        // Des valeurs non finies ne doivent jamais produire NaN ou inf dans le panneau.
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
        for size in [vec2(1280.0, 720.0), vec2(960.0, 540.0)] {
            let ctx = egui::Context::default();
            // Première passe : egui mesure la taille de l'Area avant de la peindre.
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
    fn every_screen_draws_without_panicking() {
        let ctx = egui::Context::default();
        let atlas = TextureId::Managed(0);
        let saves = vec![WorldSummary {
            dir_name: "monde-test".to_string(),
            name: "Monde test".to_string(),
            seed: 42,
            saved_at: 0,
            block_count: 3,
            time_of_day: Some(8.5),
        }];

        // Menu principal, avec puis sans sauvegarde.
        let mut menu_action = MenuAction::default();
        let output = run_pass(&ctx, |ctx| {
            menu_action = main_menu(ctx, &saves, "0.1.0", None);
        });
        assert!(!output.shapes.is_empty(), "le menu principal doit dessiner");
        assert!(
            !menu_action.start_new
                && !menu_action.open_worlds
                && !menu_action.open_settings
                && !menu_action.quit
        );
        let output = run_pass(&ctx, |ctx| {
            let _ = main_menu(
                ctx,
                &[],
                "0.1.0",
                Some("Impossible de charger cette sauvegarde"),
            );
        });
        assert!(!output.shapes.is_empty());

        // Menu des mondes : liste avec vignette, puis demande de confirmation de suppression.
        let mut pending_delete = None;
        let output = run_pass(&ctx, |ctx| {
            let action = worlds_menu(ctx, &saves, &mut pending_delete, None);
            assert!(action.load.is_none() && action.delete.is_none() && !action.back);
        });
        assert!(
            !output.shapes.is_empty(),
            "le menu des mondes doit dessiner"
        );
        pending_delete = Some("monde-test".to_string());
        let output = run_pass(&ctx, |ctx| {
            let action = worlds_menu(ctx, &saves, &mut pending_delete, None);
            assert!(action.load.is_none() && action.delete.is_none() && !action.back);
        });
        assert!(
            !output.shapes.is_empty(),
            "la confirmation de suppression doit dessiner"
        );
        assert_eq!(pending_delete.as_deref(), Some("monde-test"));
        // Monde disparu entre-temps : la confirmation est oubliée.
        let output = run_pass(&ctx, |ctx| {
            let _ = worlds_menu(ctx, &[], &mut pending_delete, Some("Erreur"));
        });
        assert!(!output.shapes.is_empty());
        assert!(pending_delete.is_none());

        // Écran de paramètres (graphismes, audio, commandes).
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

        // HUD complet (santé entamée, minage en cours, toast, établi à proximité).
        let mut player = Player::new(Vec3::new(8.5, 40.0, 8.5));
        player.inventory.add_item(ItemId::Log, 12);
        player.inventory.add_item(ItemId::StonePickaxe, 1);
        player.inventory.add_item(ItemId::Planks, 64);
        player.inventory.add_item(ItemId::Planks, 64);
        player.health = 6.0;
        player.survival = crate::survival::Survival::from_values(18.0, 12.0);
        player.hurt_flash = 0.2;
        let info = HudInfo {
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
        };
        let output = run_pass(&ctx, |ctx| {
            hud(ctx, atlas, &player, &info);
        });
        assert!(
            output.shapes.len() > 20,
            "le HUD doit produire de nombreuses formes"
        );

        // Inventaire et artisanat.
        let output = run_pass(&ctx, |ctx| {
            let action = inventory_window(ctx, atlas, &mut player.inventory, false);
            assert!(!action.close && action.craft.is_none());
        });
        assert!(!output.shapes.is_empty());

        // Coffre : grille 9×3, inventaire du joueur et bouton « Tout prendre ».
        let mut chest = crate::chests::ChestState::new();
        chest.add_item(crate::inventory::ItemId::Coal, 5);
        chest.add_item(crate::inventory::ItemId::StonePickaxe, 1);
        let output = run_pass(&ctx, |ctx| {
            let action = chest_window(ctx, atlas, &chest, &player.inventory);
            assert_eq!(action, ChestAction::default());
        });
        assert!(
            !output.shapes.is_empty(),
            "la fenêtre de coffre doit dessiner"
        );

        // Menu pause.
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
        assert!(!output.shapes.is_empty());
        let _ = Inventory::new();

        // Écran de mort.
        let output = run_pass(&ctx, |ctx| {
            let action = death_screen(ctx, 3);
            assert!(!action.respawn);
        });
        assert!(!output.shapes.is_empty());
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
        for index in 0..tile::TILE_COUNT {
            let uv = atlas_tile_uv(index);
            assert!(
                uv.min.x >= 0.0 && uv.min.y >= 0.0 && uv.max.x <= 1.0 && uv.max.y <= 1.0,
                "tuile {index} hors atlas : {uv:?}"
            );
            assert!((uv.width() - 16.0 / 128.0).abs() < 1e-5);
        }
    }
}
