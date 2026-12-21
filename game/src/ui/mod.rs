//! Interface du jeu (egui) : menu principal, HUD, inventaire/artisanat et pause.

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Grid, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, TextureId, Vec2, Window, vec2,
};

use aube_engine::save::WorldSummary;
use aube_engine::voxel::block::tile;

use crate::crafting::RECIPES;
use crate::inventory::{HOTBAR_SIZE, Inventory, ItemId, ItemStack};
use crate::player::{MAX_HEALTH, Player};

const GOLD: Color32 = Color32::from_rgb(236, 190, 104);
const TEXT: Color32 = Color32::from_rgb(233, 236, 242);
const MUTED: Color32 = Color32::from_rgb(152, 162, 180);
const PANEL: Color32 = Color32::from_rgb(14, 18, 28);

/// Demi-taille d'une case d'inventaire (côté de la case).
const SLOT_SIZE: f32 = 46.0;

/// Actions demandées depuis le menu principal.
#[derive(Debug, Default)]
pub struct MenuAction {
    pub start_new: bool,
    pub load_world: Option<String>,
    pub quit: bool,
}

/// Actions demandées depuis le menu pause.
#[derive(Debug, Default)]
pub struct PauseAction {
    pub resume: bool,
    pub save: bool,
    pub quit_to_menu: bool,
    pub quit_game: bool,
}

/// Actions demandées depuis l'écran inventaire / artisanat.
#[derive(Debug, Default)]
pub struct InventoryAction {
    pub craft: Option<usize>,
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
        Rect::from_min_max(content.min, Pos2::new(content.right(), content.top() + 90.0)),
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
                        RichText::new("Explorez, construisez et survivez dans les Terres de l'Aube.")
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

                    if saves.is_empty() {
                        Frame::NONE
                            .fill(Color32::from_rgb(22, 28, 40))
                            .inner_margin(Margin::same(14))
                            .corner_radius(CornerRadius::same(12))
                            .stroke(Stroke::new(1.0, Color32::from_rgb(46, 56, 76)))
                            .show(ui, |ui| {
                                ui.set_width(392.0);
                                ui.label(
                                    RichText::new("Aucune sauvegarde pour l'instant")
                                        .size(15.0)
                                        .strong()
                                        .color(TEXT),
                                );
                                ui.label(
                                    RichText::new(
                                        "Créez votre premier monde pour commencer l'aventure.",
                                    )
                                    .size(12.5)
                                    .color(MUTED),
                                );
                            });
                    } else {
                        ui.label(RichText::new("CONTINUER").size(12.0).strong().color(MUTED));
                        ui.add_space(6.0);
                        for save in saves.iter().take(4) {
                            let button = egui::Button::new(
                                RichText::new(save.name.as_str()).size(16.0).strong().color(TEXT),
                            )
                            .fill(Color32::from_rgb(28, 36, 52))
                            .corner_radius(10)
                            .min_size(vec2(420.0, 44.0));
                            let response = ui.add(button).on_hover_text(format!(
                                "Graine {} · {} blocs modifiés",
                                save.seed, save.block_count
                            ));
                            if response.clicked() {
                                action.load_world = Some(save.dir_name.clone());
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{} blocs modifiés  ·  graine {}",
                                    save.block_count, save.seed
                                ))
                                .size(11.5)
                                .color(MUTED),
                            );
                            ui.add_space(6.0);
                        }
                    }
                    ui.add_space(12.0);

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
        "Clic gauche : casser / attaquer · Clic droit : poser · E : inventaire · Échap : pause · F11 : plein écran",
        FontId::proportional(12.5),
        Color32::from_rgba_unmultiplied(225, 230, 240, 205),
    );

    action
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
            painter.line_segment([a, b], Stroke::new(3.5, Color32::from_rgba_unmultiplied(0, 0, 0, 140)));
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
                vec2((bar.width() - 2.0) * progress.clamp(0.0, 1.0), bar.height() - 2.0),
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

    // Santé (en haut à gauche).
    let origin = content.left_top() + vec2(22.0, 20.0);
    painter.text(
        origin,
        Align2::LEFT_TOP,
        "SANTÉ",
        FontId::proportional(12.0),
        MUTED,
    );
    let segment_count = MAX_HEALTH as usize;
    let filled = player.health.ceil().clamp(0.0, MAX_HEALTH) as usize;
    for index in 0..segment_count {
        let rect = Rect::from_min_size(
            origin + vec2(index as f32 * 23.0, 19.0),
            vec2(19.0, 13.0),
        );
        let color = if index < filled {
            Color32::from_rgb(214, 62, 62)
        } else {
            Color32::from_rgba_unmultiplied(40, 44, 54, 200)
        };
        painter.rect_filled(rect, CornerRadius::same(3), color);
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 120)),
            StrokeKind::Inside,
        );
    }
    painter.text(
        origin + vec2(segment_count as f32 * 23.0 + 6.0, 18.0),
        Align2::LEFT_TOP,
        format!("{:.0} / {:.0}", player.health.max(0.0).ceil(), MAX_HEALTH),
        FontId::proportional(14.0),
        TEXT,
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
        format!("X {}  Y {}  Z {}", info.position[0], info.position[1], info.position[2]),
        FontId::proportional(12.0),
        MUTED,
    );
    if info.near_workbench {
        painter.text(
            right + vec2(0.0, 60.0),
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
            "ZQSD/WASD : bouger · Maj : courir · Espace : sauter · Clic gauche : casser / attaquer · Clic droit : poser · E : inventaire · Échap : pause",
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
                                    response.on_hover_text(format!(
                                        "{} ×{}",
                                        stack.item.display_name(),
                                        stack.count
                                    ));
                                }
                                if index % HOTBAR_SIZE == HOTBAR_SIZE - 1 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Les 9 premières cases forment la barre rapide (touches 1 à 9).")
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
                                format!("{dropped} tas d'objets à récupérer après votre réapparition.")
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

    fn raw_input() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            ..Default::default()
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
        assert!(!output.shapes.is_empty(), "le message de chargement doit dessiner");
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
        }];

        // Menu principal, avec puis sans sauvegarde.
        let mut menu_action = MenuAction::default();
        let output = run_pass(&ctx, |ctx| {
            menu_action = main_menu(ctx, &saves, "0.1.0", None);
        });
        assert!(!output.shapes.is_empty(), "le menu principal doit dessiner");
        assert!(!menu_action.start_new && menu_action.load_world.is_none() && !menu_action.quit);
        let output = run_pass(&ctx, |ctx| {
            let _ = main_menu(ctx, &[], "0.1.0", Some("Impossible de charger cette sauvegarde"));
        });
        assert!(!output.shapes.is_empty());

        // HUD complet (santé entamée, minage en cours, toast, établi à proximité).
        let mut player = Player::new(Vec3::new(8.5, 40.0, 8.5));
        player.inventory.add_item(ItemId::Log, 12);
        player.inventory.add_item(ItemId::StonePickaxe, 1);
        player.inventory.add_item(ItemId::Planks, 64);
        player.inventory.add_item(ItemId::Planks, 64);
        player.health = 6.0;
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
        };
        let output = run_pass(&ctx, |ctx| {
            hud(ctx, atlas, &player, &info);
        });
        assert!(output.shapes.len() > 20, "le HUD doit produire de nombreuses formes");

        // Inventaire et artisanat.
        let output = run_pass(&ctx, |ctx| {
            let action = inventory_window(ctx, atlas, &mut player.inventory, false);
            assert!(!action.close && action.craft.is_none());
        });
        assert!(!output.shapes.is_empty());

        // Menu pause.
        let output = run_pass(&ctx, |ctx| {
            let action = pause_menu(ctx, "Monde test", 42, Some("Partie sauvegardée"));
            assert!(!action.resume && !action.save && !action.quit_to_menu && !action.quit_game);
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
