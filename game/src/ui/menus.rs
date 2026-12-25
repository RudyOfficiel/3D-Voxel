//! Menus et écrans hors partie : menu principal, mondes, création de monde, options,
//! statistiques, chargement animé, pause et mort.

use std::f32::consts::TAU;

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Grid, Id, LayerId, Layout, Margin, Order,
    Painter, Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui,
    pos2, vec2,
};

use aube_engine::core::config::{
    ControlsConfig, GameConfig, MAX_RENDER_DISTANCE, MIN_RENDER_DISTANCE, render_distance_warning,
};
use aube_engine::core::rng::hash2;
use aube_engine::save::WorldSummary;
use aube_engine::world::GENERATOR_VERSION;
use aube_engine::world::day_night::sky_at;

use crate::crafting::RECIPES;
use crate::inventory::ItemId;

use super::theme::*;
use super::{
    DeathAction, MenuAction, NewWorldAction, PauseAction, SettingsAction, StatisticsAction,
    WorldCreation, WorldsAction,
};

// ---------------------------------------------------------------------------
// Vignettes procédurales des mondes
// ---------------------------------------------------------------------------

fn thumbnail_unit(seed: u64, a: i32, b: i32) -> f32 {
    (hash2(a, b, seed) % 10_000) as f32 / 10_000.0
}

fn color_from_rgb(rgb: [f32; 3]) -> Color32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(channel(rgb[0]), channel(rgb[1]), channel(rgb[2]))
}

fn shade_color(color: Color32, factor: f32) -> Color32 {
    let factor = factor.clamp(0.0, 1.5);
    let channel = |value: u8| (value as f32 * factor).clamp(0.0, 255.0).round() as u8;
    Color32::from_rgb(channel(color.r()), channel(color.g()), channel(color.b()))
}

/// Petite tour crénelée avec drapeau violet et fenêtres dorées, pour l'ambiance RPG.
fn draw_thumbnail_castle(
    painter: &Painter,
    rect: Rect,
    seed: u64,
    scale: f32,
    daylight: f32,
    time: f32,
) {
    let u = scale * 0.86;
    let base_x = rect.left() + rect.width() * (0.58 + thumbnail_unit(seed, 31, 7) * 0.22);
    let base_y = rect.bottom() - rect.height() * (0.27 + thumbnail_unit(seed, 33, 4) * 0.05);
    let stone = shade_color(Color32::from_rgb(76, 72, 108), daylight);
    let stone_dark = shade_color(Color32::from_rgb(48, 46, 78), daylight);
    let stone_light = shade_color(Color32::from_rgb(112, 104, 148), daylight);
    let roof = shade_color(Color32::from_rgb(72, 48, 124), daylight);
    let roof_light = shade_color(Color32::from_rgb(112, 78, 172), daylight);
    let block = |dx0: f32, dy0: f32, w: f32, h: f32, color: Color32| {
        painter.rect_filled(
            Rect::from_min_max(
                pos2(base_x + dx0 * u, base_y + dy0 * u),
                pos2(base_x + (dx0 + w) * u, base_y + (dy0 + h) * u),
            ),
            CornerRadius::ZERO,
            color,
        );
    };
    // Rempart central.
    block(-25.0, -13.0, 50.0, 13.0, stone_dark);
    block(-25.0, -15.0, 50.0, 2.0, stone);
    for i in 0..7 {
        block(-25.0 + i as f32 * 7.2, -18.0, 4.0, 3.0, stone);
    }
    // Tours latérales.
    for side in [-1.0f32, 1.0f32] {
        let x = if side < 0.0 { -23.0 } else { 14.0 };
        block(x, -26.0, 9.0, 13.0, stone);
        block(x + 1.5, -19.0, 2.0, 4.0, Color32::from_rgb(255, 214, 128));
        painter.add(Shape::convex_polygon(
            vec![
                pos2(base_x + (x - 1.5) * u, base_y - 26.0 * u),
                pos2(base_x + (x + 4.5) * u, base_y - 35.0 * u),
                pos2(base_x + (x + 10.5) * u, base_y - 26.0 * u),
            ],
            if side < 0.0 { roof } else { roof_light },
            Stroke::NONE,
        ));
    }
    // Donjon central.
    block(-8.0, -32.0, 16.0, 19.0, stone);
    block(-8.0, -32.0, 4.0, 19.0, stone_light);
    painter.add(Shape::convex_polygon(
        vec![
            pos2(base_x - 10.0 * u, base_y - 32.0 * u),
            pos2(base_x, base_y - 46.0 * u),
            pos2(base_x + 10.0 * u, base_y - 32.0 * u),
        ],
        roof_light,
        Stroke::NONE,
    ));
    // Fenêtres allumées et drapeau qui flotte.
    for (dx, dy) in [
        (-4.5f32, -26.0f32),
        (1.5, -26.0),
        (-4.0, -17.0),
        (1.0, -17.0),
    ] {
        let flicker = 0.8 + 0.2 * (time * 2.4 + dx).sin().abs();
        block(
            dx,
            dy,
            3.0,
            4.0,
            Color32::from_rgb((255.0 * flicker) as u8, (204.0 * flicker) as u8, 112),
        );
    }
    let pole_x = base_x;
    let pole_top = base_y - 57.0 * u;
    painter.line_segment(
        [pos2(pole_x, base_y - 44.0 * u), pos2(pole_x, pole_top)],
        Stroke::new((1.2 * u).max(1.0), Color32::from_rgb(36, 32, 58)),
    );
    let wave = (time * 3.2).sin() * 1.5 * u;
    painter.add(Shape::convex_polygon(
        vec![
            pos2(pole_x, pole_top),
            pos2(pole_x + 10.0 * u, pole_top + 2.5 * u + wave),
            pos2(pole_x, pole_top + 6.0 * u),
        ],
        shade_color(Color32::from_rgb(166, 118, 255), daylight),
        Stroke::NONE,
    ));
}

/// Dessine une vignette procédurale d'un monde : ciel à son heure, astre, nuages, château,
/// collines en escalier et sapins. Animée par `time` (nuages, scintillement, drapeau).
fn draw_world_thumbnail(
    painter: &Painter,
    rect: Rect,
    seed: u64,
    hour: Option<f32>,
    time: f32,
    with_castle: bool,
) {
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
    let daylight = (1.0 - sky.star_intensity * 0.62).clamp(0.38, 1.0);

    // Étoiles scintillantes la nuit.
    if sky.star_intensity > 0.05 {
        for i in 0..26 {
            let fx = thumbnail_unit(seed ^ 0x0005_7A25, i, 0);
            let fy = thumbnail_unit(seed ^ 0x0005_7A25, i, 1) * 0.48;
            let twinkle = 0.45 + 0.55 * (time * 1.7 + i as f32 * 1.3).sin().abs();
            let alpha = (sky.star_intensity * 225.0 * twinkle).clamp(0.0, 255.0) as u8;
            clipped.circle_filled(
                pos2(rect.left() + fx * width, rect.top() + fy * height),
                scale.max(0.8),
                Color32::from_rgba_unmultiplied(240, 244, 255, alpha),
            );
        }
    }

    // Nuages voxel qui dérivent lentement.
    for i in 0..3 {
        let cloud_w = 0.18 + thumbnail_unit(seed, i, 21) * 0.12;
        let speed = 0.010 + thumbnail_unit(seed, i, 24) * 0.010;
        let span = 1.0 + cloud_w;
        let fx = (thumbnail_unit(seed, i, 23) + time * speed).rem_euclid(span) - cloud_w;
        let cx = rect.left() + fx * width;
        let cy = rect.top() + (0.10 + thumbnail_unit(seed, i, 25) * 0.18) * height;
        let cw = cloud_w * width;
        let ch = (5.0 + thumbnail_unit(seed, i, 26) * 4.0) * scale;
        let cloud = Color32::from_rgba_unmultiplied(255, 236, 228, (110.0 * daylight) as u8);
        clipped.rect_filled(
            Rect::from_min_size(pos2(cx, cy), vec2(cw, ch)),
            CornerRadius::same(2),
            cloud,
        );
        clipped.rect_filled(
            Rect::from_min_size(
                pos2(cx + cw * 0.16, cy - ch * 0.7),
                vec2(cw * 0.48, ch * 0.85),
            ),
            CornerRadius::same(2),
            cloud,
        );
        clipped.rect_filled(
            Rect::from_min_size(
                pos2(cx + cw * 0.55, cy - ch * 0.4),
                vec2(cw * 0.32, ch * 0.6),
            ),
            CornerRadius::same(2),
            cloud,
        );
    }

    // Soleil ou lune, d'après leur direction dans le ciel, avec halo.
    let body_pos = |dir: [f32; 3]| {
        Pos2::new(
            (rect.center().x + dir[0] * width * 0.38)
                .clamp(rect.left() + width * 0.12, rect.right() - width * 0.12),
            (rect.bottom() - height * 0.62 - dir[1] * height * 0.30)
                .clamp(rect.top() + height * 0.12, rect.top() + height * 0.46),
        )
    };
    if sky.sun_disc > 0.05 {
        let pos = body_pos(sky.sun_dir);
        paint_glow(
            &clipped,
            pos,
            28.0 * scale,
            Color32::from_rgb(255, 214, 138),
            150.0,
        );
        clipped.circle_filled(pos, 8.5 * scale, Color32::from_rgb(255, 228, 156));
    }
    if sky.moon_disc > 0.05 {
        let pos = body_pos(sky.moon_dir);
        paint_glow(
            &clipped,
            pos,
            22.0 * scale,
            Color32::from_rgb(190, 208, 255),
            110.0,
        );
        clipped.circle_filled(pos, 6.5 * scale, Color32::from_rgb(220, 229, 246));
    }

    // Collines en escalier : lointaines, intermédiaires, premier plan.
    let columns = 28usize;
    let step = width / columns as f32;
    let layers = [
        (Color32::from_rgb(106, 140, 152), 0.34f32, 0.12f32),
        (Color32::from_rgb(66, 120, 90), 0.26f32, 0.10f32),
        (Color32::from_rgb(42, 94, 58), 0.16f32, 0.10f32),
    ];
    // Le château se pose sur la couche intermédiaire, derrière le premier plan.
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
        if layer == 0 && with_castle {
            draw_thumbnail_castle(&clipped, rect, seed, scale, daylight, time);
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
        CornerRadius::same(8),
        Stroke::new(1.0, Color32::from_rgb(88, 96, 136)),
        StrokeKind::Inside,
    );
}

// ---------------------------------------------------------------------------
// Menu principal
// ---------------------------------------------------------------------------

/// Menu principal : décor 3D en fond, logo animé, gemme et boutons en pierre.
pub fn main_menu(
    ctx: &egui::Context,
    saves: &[WorldSummary],
    version: &str,
    message: Option<&str>,
) -> MenuAction {
    let mut action = MenuAction::default();
    let content = ctx.content_rect();
    let time = now(ctx);
    let scale = (content.height() / 720.0).clamp(0.72, 1.2);

    // Voile discret : le décor 3D reste visible, les bords sont assombris pour le texte.
    let painter = ctx.layer_painter(LayerId::new(
        Order::Background,
        Id::unique("aube_menu_backdrop"),
    ));
    paint_vertical_gradient(
        &painter,
        Rect::from_min_max(
            content.min,
            pos2(content.right(), content.top() + 190.0 * scale),
        ),
        Color32::from_rgba_unmultiplied(5, 6, 16, 185),
        Color32::from_rgba_unmultiplied(5, 6, 16, 0),
    );
    paint_vertical_gradient(
        &painter,
        Rect::from_min_max(
            pos2(content.left(), content.bottom() - 150.0 * scale),
            content.max,
        ),
        Color32::from_rgba_unmultiplied(5, 6, 16, 0),
        Color32::from_rgba_unmultiplied(5, 6, 16, 195),
    );
    paint_horizontal_gradient(
        &painter,
        Rect::from_min_max(
            content.min,
            pos2(content.left() + content.width() * 0.24, content.bottom()),
        ),
        Color32::from_rgba_unmultiplied(4, 6, 14, 120),
        Color32::from_rgba_unmultiplied(4, 6, 14, 0),
    );
    paint_horizontal_gradient(
        &painter,
        Rect::from_min_max(
            pos2(content.right() - content.width() * 0.24, content.top()),
            content.max,
        ),
        Color32::from_rgba_unmultiplied(4, 6, 14, 0),
        Color32::from_rgba_unmultiplied(4, 6, 14, 120),
    );
    paint_motes(&painter, content, time, 0xA057, 26, PURPLE_BRIGHT);
    paint_glow(
        &painter,
        pos2(content.center().x, content.top() + 150.0 * scale),
        content.width().min(520.0) * 0.68,
        PURPLE,
        36.0,
    );

    // Logo centré en haut, comme une bannière de jeu d'aventure.
    let logo_center = pos2(content.center().x, content.top() + 128.0 * scale);
    paint_logo(&painter, logo_center, scale, time);

    let button_w = (360.0 * scale).clamp(300.0, 430.0);
    let button_h = (50.0 * scale).max(42.0);
    let button_gap = 11.0 * scale;
    let buttons_y = content.top() + 278.0 * scale;
    let total_buttons = 5.0 * button_h + 4.0 * button_gap;

    egui::Area::new(Id::unique("aube_main_menu"))
        .fixed_pos(pos2(content.center().x - button_w * 0.5, buttons_y))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.set_width(button_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let entries = [
                ("Jouer", Icon::Play, ButtonKind::StoneAccent),
                ("Nouveau monde", Icon::Plus, ButtonKind::Stone),
                ("Options", Icon::Gear, ButtonKind::Stone),
                ("Statistiques", Icon::Chart, ButtonKind::Stone),
                ("Quitter", Icon::Exit, ButtonKind::Stone),
            ];
            for (index, (label, icon, kind)) in entries.into_iter().enumerate() {
                if index > 0 {
                    ui.add_space(button_gap);
                }
                if action_button(ui, label, Some(icon), button_w, button_h, kind, true).clicked() {
                    match index {
                        0 => action.open_worlds = true,
                        1 => action.new_world = true,
                        2 => action.open_settings = true,
                        3 => action.open_statistics = true,
                        _ => action.quit = true,
                    }
                }
            }
        });

    // Pied de page : version et rappel des commandes.
    let footer = ctx.layer_painter(LayerId::new(
        Order::Foreground,
        Id::unique("aube_menu_footer"),
    ));
    footer.text(
        pos2(content.left() + 22.0, content.bottom() - 16.0),
        Align2::LEFT_BOTTOM,
        format!("Astralith v{version} · Aube Engine"),
        FontId::proportional(12.0),
        Color32::from_rgba_unmultiplied(212, 218, 236, 185),
    );
    footer.text(
        pos2(content.right() - 22.0, content.bottom() - 16.0),
        Align2::RIGHT_BOTTOM,
        "ZQSD · Souris   |   E : inventaire   |   Échap : pause",
        FontId::proportional(12.0),
        Color32::from_rgba_unmultiplied(212, 218, 236, 175),
    );
    let save_hint = match saves.len() {
        0 => "Aucune sauvegarde · prêt pour une nouvelle aventure".to_string(),
        1 => "1 monde sauvegardé".to_string(),
        count => format!("{count} mondes sauvegardés"),
    };
    footer.text(
        pos2(content.center().x, content.bottom() - 16.0),
        Align2::CENTER_BOTTOM,
        save_hint,
        FontId::proportional(11.5),
        with_alpha(TEXT_DIM, 150),
    );
    if let Some(message) = message {
        let rect = Rect::from_center_size(
            pos2(content.center().x, buttons_y + total_buttons + 22.0),
            vec2(
                (message.chars().count() as f32 * 7.0 + 44.0).clamp(240.0, 600.0),
                32.0,
            ),
        );
        footer.rect_filled(
            rect,
            CornerRadius::same(10),
            Color32::from_rgba_unmultiplied(52, 20, 26, 225),
        );
        footer.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, with_alpha(DANGER, 150)),
            StrokeKind::Inside,
        );
        footer.text(
            rect.center(),
            Align2::CENTER_CENTER,
            message,
            FontId::proportional(12.5),
            Color32::from_rgb(255, 204, 192),
        );
    }

    action
}

// ---------------------------------------------------------------------------
// Liste des mondes
// ---------------------------------------------------------------------------

/// Menu de sélection des mondes : vignettes animées, chargement, création et suppression.
pub fn worlds_menu(
    ctx: &egui::Context,
    worlds: &[WorldSummary],
    pending_delete: &mut Option<String>,
    message: Option<&str>,
) -> WorldsAction {
    let mut action = WorldsAction::default();
    let content = ctx.content_rect();
    let time = now(ctx);
    paint_screen_backdrop(ctx, "aube_worlds_backdrop", 158, true, true);

    if let Some(dir) = pending_delete.as_deref()
        && !worlds.iter().any(|world| world.dir_name == dir)
    {
        *pending_delete = None;
    }
    let confirming = pending_delete
        .as_deref()
        .and_then(|dir| worlds.iter().find(|world| world.dir_name == dir))
        .map(|world| (world.dir_name.clone(), world.name.clone()));

    let panel_w = (content.width() - 70.0).clamp(360.0, 840.0);
    let inner_w = panel_w - 44.0;
    let list_height = (content.height() - 252.0)
        .clamp(140.0, 420.0)
        .min(worlds.len() as f32 * 126.0);

    egui::Area::new(Id::unique("aube_worlds"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Middle)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(with_alpha(BG_PANEL, 250))
                .inner_margin(Margin::same(22))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.4, with_alpha(PURPLE, 150)))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.add_enabled_ui(confirming.is_none(), |ui| {
                        // En-tête.
                        ui.horizontal(|ui| {
                            let (emblem, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
                            bevel_box(
                                ui.painter(),
                                emblem,
                                11,
                                Color32::from_rgb(152, 112, 242),
                                Color32::from_rgb(86, 54, 174),
                                with_alpha(PURPLE_BRIGHT, 150),
                                1.2,
                            );
                            paint_icon(ui.painter(), emblem.center(), 24.0, Icon::Worlds, Color32::from_rgb(255, 250, 255));
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new("MONDES").size(26.0).strong().color(TEXT));
                                ui.label(
                                    RichText::new(match worlds.len() {
                                        0 => "Aucune sauvegarde pour l'instant".to_string(),
                                        1 => "1 monde sauvegardé".to_string(),
                                        count => format!("{count} mondes sauvegardés"),
                                    })
                                    .size(11.5)
                                    .color(MUTED),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                if compact_button(ui, "Retour (Échap)", Some(Icon::Back), ButtonKind::Ghost, true).clicked() {
                                    action.back = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "Nouveau monde", Some(Icon::Plus), 196.0, 42.0, ButtonKind::Primary, true).clicked() {
                                action.new_world = true;
                            }
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Reprenez une aventure ou créez un monde sur mesure.")
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        });
                        if let Some(message) = message {
                            ui.add_space(6.0);
                            ui.label(RichText::new(message).size(12.5).color(Color32::from_rgb(255, 168, 152)));
                        }
                        ui.add_space(10.0);

                        if worlds.is_empty() {
                            Frame::NONE
                                .fill(BG_CARD)
                                .inner_margin(Margin::same(14))
                                .corner_radius(CornerRadius::same(12))
                                .stroke(Stroke::new(1.0, BORDER))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w - 28.0);
                                    ui.horizontal(|ui| {
                                        let (icon_rect, _) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
                                        paint_glow(ui.painter(), icon_rect.center(), 30.0, PURPLE, 100.0);
                                        paint_icon(ui.painter(), icon_rect.center(), 30.0, Icon::Sparkle, PURPLE_BRIGHT);
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new("Aucune sauvegarde pour l'instant").size(16.0).strong().color(TEXT));
                                            ui.label(
                                                RichText::new("Créez votre premier monde : nom, graine, heure, durée du jour et distance de rendu se règlent avant le départ.")
                                                    .size(11.5)
                                                    .color(MUTED),
                                            );
                                        });
                                    });
                                    ui.add_space(8.0);
                                    if action_button(ui, "Créer un monde", Some(Icon::Plus), 190.0, 38.0, ButtonKind::Primary, true).clicked() {
                                        action.new_world = true;
                                    }
                                });
                        } else {
                            // Hauteur fixe : la zone de défilement garde toujours la même place
                            // et laisse apparaître trois cartes entières.
                            ui.allocate_ui_with_layout(
                                vec2(inner_w, list_height),
                                Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(inner_w);
                                    let scroll = ScrollArea::vertical()
                                        .id_salt("aube_worlds_list")
                                        .max_height(list_height)
                                        .show(ui, |ui| {
                                            for save in worlds {
                                                Frame::NONE
                                                    .fill(BG_CARD)
                                                    .inner_margin(Margin::same(10))
                                                    .corner_radius(CornerRadius::same(12))
                                                    .stroke(Stroke::new(1.0, BORDER))
                                                    .show(ui, |ui| {
                                                        ui.set_width(inner_w - 30.0);
                                                        ui.horizontal(|ui| {
                                                            let (thumb_rect, _) = ui.allocate_exact_size(vec2(176.0, 99.0), Sense::hover());
                                                            draw_world_thumbnail(ui.painter(), thumb_rect, save.seed, save.time_of_day, time, true);
                                                            ui.add_space(8.0);
                                                            ui.vertical(|ui| {
                                                                ui.add_space(2.0);
                                                                ui.label(RichText::new(save.name.as_str()).size(18.0).strong().color(TEXT));
                                                                ui.label(
                                                                    RichText::new(format!("Graine {}  ·  {} blocs modifiés", save.seed, save.block_count))
                                                                        .size(11.5)
                                                                        .color(TEXT_DIM),
                                                                );
                                                                let hour_line = match save.time_of_day {
                                                                    Some(hour) => format!("Heure du monde : {}  ·  {}", format_hour(hour), period_label(hour)),
                                                                    None => "Heure du monde : non enregistrée".to_string(),
                                                                };
                                                                ui.label(RichText::new(hour_line).size(11.5).color(MUTED));
                                                                ui.add_space(9.0);
                                                                ui.horizontal(|ui| {
                                                                    if action_button(ui, "Jouer", Some(Icon::Play), 118.0, 34.0, ButtonKind::Gold, true).clicked() {
                                                                        action.load = Some(save.dir_name.clone());
                                                                    }
                                                                    if compact_button(ui, "Supprimer", Some(Icon::Trash), ButtonKind::Ghost, true)
                                                                        .on_hover_text("Supprimer ce monde (confirmation demandée)")
                                                                        .clicked()
                                                                    {
                                                                        *pending_delete = Some(save.dir_name.clone());
                                                                    }
                                                                });
                                                            });
                                                        });
                                                    });
                                                ui.add_space(7.0);
                                            }
                                        });
                                    // Fondu en bas de liste : la carte coupée semble sortir de l'ombre
                                    // et non être tronquée par le bord du panneau.
                                    if scroll.content_size.y > scroll.inner_rect.height() + 1.0 {
                                        let fade_h = 34.0f32.min(scroll.inner_rect.height());
                                        let fade = Rect::from_min_max(
                                            pos2(scroll.inner_rect.left(), scroll.inner_rect.bottom() - fade_h),
                                            scroll.inner_rect.right_bottom(),
                                        );
                                        paint_vertical_gradient(
                                            ui.painter(),
                                            fade,
                                            with_alpha(BG_PANEL, 0),
                                            with_alpha(BG_PANEL, 250),
                                        );
                                    }
                                },
                            );
                        }
                    });
                });
        });

    // Boîte de confirmation de suppression, au premier plan.
    if let Some((dir_name, name)) = confirming {
        let dim = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            Id::unique("aube_delete_dim"),
        ));
        dim.rect_filled(
            content,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(5, 7, 16, 178),
        );
        egui::Area::new(Id::unique("aube_delete_confirm"))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .order(Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(Color32::from_rgb(26, 15, 23))
                    .inner_margin(Margin::same(22))
                    .corner_radius(CornerRadius::same(16))
                    .stroke(Stroke::new(1.5, DANGER))
                    .show(ui, |ui| {
                        ui.set_width(420.0);
                        ui.vertical_centered(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
                            paint_icon(ui.painter(), icon_rect.center(), 30.0, Icon::Trash, DANGER);
                            ui.label(RichText::new("SUPPRIMER CE MONDE ?").size(22.0).strong().color(Color32::from_rgb(255, 148, 132)));
                            ui.add_space(4.0);
                            ui.label(RichText::new(format!("« {name} »")).size(16.0).strong().color(TEXT));
                            ui.label(
                                RichText::new("Le monde et toute sa progression seront effacés définitivement. Cette action est irréversible.")
                                    .size(12.0)
                                    .color(TEXT_DIM),
                            );
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if action_button(ui, "Supprimer définitivement", Some(Icon::Trash), 238.0, 40.0, ButtonKind::Danger, true).clicked() {
                                    action.delete = Some(dir_name.clone());
                                    *pending_delete = None;
                                }
                                if action_button(ui, "Annuler", None, 130.0, 40.0, ButtonKind::Ghost, true).clicked() {
                                    *pending_delete = None;
                                }
                            });
                        });
                    });
            });
    }

    action
}

// ---------------------------------------------------------------------------
// Création de monde : réglages avant le départ
// ---------------------------------------------------------------------------

fn field_title(ui: &mut Ui, title: &str, value: &str, value_color: Color32) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .size(11.0)
                .strong()
                .color(PURPLE_BRIGHT),
        );
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).size(11.5).strong().color(value_color));
        });
    });
}

/// Petite astuce d'exploration affichée sous l'aperçu selon l'heure de départ.
fn world_advice(start_hour: f32) -> (&'static str, &'static str) {
    let hour = start_hour.rem_euclid(24.0);
    if hour < 5.0 || hour >= 21.0 {
        (
            "Nuit profonde",
            "Les Ronciers rôdent : gardez une arme et un abri à portée.",
        )
    } else if hour < 8.0 {
        (
            "Aube naissante",
            "La lumière est douce et les Sylvains broutent près des arbres.",
        )
    } else if hour < 12.0 {
        (
            "Matin clair",
            "Bon moment pour explorer, couper du bois et miner du charbon.",
        )
    } else if hour < 17.0 {
        (
            "Plein jour",
            "Vue dégagée : repérez les collines, les lacs et les ressources.",
        )
    } else if hour < 20.0 {
        (
            "Crépuscule doré",
            "Les lanternes s'allument ; préparez un abri avant la nuit.",
        )
    } else {
        (
            "Nuit tombante",
            "Les étoiles sortent et les créatures deviennent plus hardies.",
        )
    }
}

fn format_duration(seconds: f32) -> String {
    let seconds = seconds.max(0.0);
    if seconds < 60.0 {
        format!("{seconds:.0} s")
    } else {
        let minutes = seconds / 60.0;
        if (minutes - minutes.round()).abs() < 0.05 {
            format!("{minutes:.0} min")
        } else {
            format!("{minutes:.1} min")
        }
    }
}

/// Écran de création de monde : aperçu animé et réglages avant génération.
pub fn new_world_screen(
    ctx: &egui::Context,
    creation: &mut WorldCreation,
    message: Option<&str>,
) -> NewWorldAction {
    let mut action = NewWorldAction::default();
    let content = ctx.content_rect();
    let time = now(ctx);
    paint_screen_backdrop(ctx, "aube_newworld_backdrop", 162, true, true);

    let panel_w = (content.width() - 60.0).clamp(680.0, 990.0);
    let margin = 20.0;
    let inner_w = panel_w - 2.0 * margin;
    let compact = content.height() < 650.0;
    let left_w = if compact { 218.0 } else { 252.0 };
    let right_w = inner_w - left_w - 14.0;
    let body_h = if compact {
        (content.height() - 232.0).clamp(190.0, 330.0)
    } else {
        (content.height() - 204.0).clamp(300.0, 460.0)
    };
    let valid_seed = creation.seed();
    let preview_seed = valid_seed.unwrap_or(0);
    let setup = creation.setup();
    let name_ok = !creation.name.trim().is_empty() && creation.name.trim().chars().count() <= 32;

    egui::Area::new(Id::unique("aube_new_world"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(with_alpha(BG_PANEL, 250))
                .inner_margin(Margin::same(margin as i8))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.4, with_alpha(PURPLE, 160)))
                .show(ui, |ui| {
                    ui.set_width(inner_w);

                    // En-tête.
                    ui.horizontal(|ui| {
                        let (emblem, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        bevel_box(
                            ui.painter(),
                            emblem,
                            11,
                            Color32::from_rgb(156, 116, 246),
                            Color32::from_rgb(88, 56, 178),
                            with_alpha(PURPLE_BRIGHT, 150),
                            1.2,
                        );
                        paint_icon(ui.painter(), emblem.center(), 23.0, Icon::Sparkle, Color32::from_rgb(255, 250, 255));
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new("NOUVEAU MONDE").size(24.0).strong().color(TEXT));
                            ui.label(
                                RichText::new("Réglez votre aventure avant de générer le terrain.")
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if compact_button(ui, "Retour (Échap)", Some(Icon::Back), ButtonKind::Ghost, true).clicked() {
                                action.back = true;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        // ----- Aperçu vivant -----
                        ui.allocate_ui_with_layout(vec2(left_w, body_h), Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(left_w);
                            Frame::NONE
                                .fill(BG_CARD)
                                .inner_margin(Margin::same(10))
                                .corner_radius(CornerRadius::same(12))
                                .stroke(Stroke::new(1.0, BORDER))
                                .show(ui, |ui| {
                                    ui.set_width(left_w - 20.0);
                                    let thumb_w = left_w - 20.0;
                                    let (thumb, _) = ui.allocate_exact_size(vec2(thumb_w, thumb_w * 0.5625), Sense::hover());
                                    draw_world_thumbnail(ui.painter(), thumb, preview_seed, Some(creation.start_hour), time, true);
                                    ui.add_space(7.0);
                                    ui.label(RichText::new("APERÇU DU MONDE").size(10.0).strong().color(PURPLE_BRIGHT));
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  ·  {}",
                                            format_hour(creation.start_hour),
                                            period_label(creation.start_hour)
                                        ))
                                        .size(15.0)
                                        .strong()
                                        .color(TEXT),
                                    );
                                    ui.label(
                                        RichText::new(match valid_seed {
                                            Some(seed) => format!("Graine {seed}"),
                                            None => "Graine invalide".to_string(),
                                        })
                                        .size(11.0)
                                        .color(if valid_seed.is_some() { MUTED } else { DANGER }),
                                    );
                                    ui.add_space(5.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Jour de {}  ·  {} chunks",
                                            format_duration(creation.day_length_seconds),
                                            creation.render_distance
                                        ))
                                        .size(10.5)
                                        .color(TEXT_DIM),
                                    );
                                    ui.label(
                                        RichText::new(format!("Générateur v{GENERATOR_VERSION} · 7 recettes · 2 créatures"))
                                            .size(10.5)
                                            .color(MUTED),
                                    );
                                    if !compact {
                                        ui.add_space(10.0);
                                        let (titre, astuce) = world_advice(creation.start_hour);
                                        let rendu = if let Some(warning) =
                                            render_distance_warning(creation.render_distance)
                                        {
                                            warning
                                        } else if creation.render_distance <= 4 {
                                            "Petite distance : chargement rapide, idéal pour débuter."
                                        } else {
                                            "Distance équilibrée entre vue et fluidité."
                                        };
                                        Frame::NONE
                                            .fill(with_alpha(PURPLE, 20))
                                            .inner_margin(Margin::same(10))
                                            .corner_radius(CornerRadius::same(10))
                                            .stroke(Stroke::new(1.0, with_alpha(PURPLE, 75)))
                                            .show(ui, |ui| {
                                                ui.set_width(left_w - 40.0);
                                                ui.horizontal(|ui| {
                                                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                                    paint_icon(ui.painter(), icon_rect.center(), 14.0, Icon::Sparkle, PURPLE_BRIGHT);
                                                    ui.label(RichText::new(titre).size(11.0).strong().color(PURPLE_BRIGHT));
                                                });
                                                ui.add_space(2.0);
                                                ui.label(RichText::new(astuce).size(10.5).color(TEXT_DIM));
                                                ui.add_space(2.0);
                                                ui.label(RichText::new(rendu).size(10.5).color(MUTED));
                                            });
                                    }
                                });
                        });

                        ui.add_space(12.0);

                        // ----- Options du monde -----
                        ui.allocate_ui_with_layout(vec2(right_w, body_h), Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(right_w);
                            ui.spacing_mut().slider_width = (right_w - 16.0).clamp(180.0, 430.0);
                            let mut reroll_clicked = false;
                            ScrollArea::vertical()
                                .id_salt("aube_new_world_options")
                                .max_height(body_h)
                                .show(ui, |ui| {
                                    ui.set_width(right_w - 6.0);

                                    // Nom.
                                    field_title(ui, "NOM DU MONDE", "32 caractères maximum", MUTED);
                                    let name_response = ui.add(
                                        TextEdit::singleline(&mut creation.name)
                                            .desired_width(f32::INFINITY)
                                            .hint_text("Nom du monde"),
                                    );
                                    if name_response.changed() {
                                        creation.name_custom = true;
                                    }
                                    if !name_ok {
                                        ui.label(
                                            RichText::new(if creation.name.trim().is_empty() {
                                                "Le nom ne peut pas être vide."
                                            } else {
                                                "Le nom dépasse 32 caractères."
                                            })
                                            .size(11.0)
                                            .color(DANGER),
                                        );
                                    }
                                    ui.add_space(8.0);

                                    // Graine.
                                    field_title(ui, "GRAINE", "même graine = même terrain", MUTED);
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            TextEdit::singleline(&mut creation.seed_text)
                                                .desired_width(190.0)
                                                .hint_text("Nombre entier"),
                                        );
                                        if compact_button(ui, "Aléatoire", Some(Icon::Refresh), ButtonKind::Stone, true)
                                            .on_hover_text("Tirer une nouvelle graine au hasard")
                                            .clicked()
                                        {
                                            reroll_clicked = true;
                                        }
                                    });
                                    if valid_seed.is_none() {
                                        ui.label(
                                            RichText::new("Graine invalide : entrez un nombre entier positif.")
                                                .size(11.0)
                                                .color(DANGER),
                                        );
                                    }
                                    ui.add_space(8.0);

                                    // Heure de départ.
                                    field_title(
                                        ui,
                                        "HEURE DE DÉPART",
                                        &format!(
                                            "{}  ·  {}",
                                            format_hour(creation.start_hour),
                                            period_label(creation.start_hour)
                                        ),
                                        GOLD_BRIGHT,
                                    );
                                    ui.add(
                                        egui::Slider::new(&mut creation.start_hour, 0.0..=24.0)
                                            .step_by(0.5)
                                            .fixed_decimals(1)
                                            .suffix(" h"),
                                    );
                                    ui.horizontal(|ui| {
                                        for (label, hour) in [
                                            ("Aube · 6 h", 6.0f32),
                                            ("Midi · 12 h", 12.0),
                                            ("Crépuscule · 18 h", 18.0),
                                            ("Nuit · 22 h", 22.0),
                                        ] {
                                            if pill_button(ui, label, (creation.start_hour - hour).abs() < 0.26).clicked() {
                                                creation.start_hour = hour;
                                            }
                                        }
                                    });
                                    ui.add_space(7.0);

                                    // Durée d'un jour.
                                    field_title(
                                        ui,
                                        "DURÉE D'UN JOUR",
                                        &format_duration(creation.day_length_seconds),
                                        GOLD_BRIGHT,
                                    );
                                    let mut minutes = (creation.day_length_seconds / 60.0).clamp(1.0, 60.0);
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut minutes, 1.0..=60.0)
                                                .step_by(0.5)
                                                .fixed_decimals(1)
                                                .suffix(" min"),
                                        )
                                        .changed()
                                    {
                                        creation.day_length_seconds = (minutes * 60.0).clamp(60.0, 3600.0);
                                    }
                                    ui.horizontal(|ui| {
                                        for (label, seconds) in [("5 min", 300.0f32), ("15 min", 900.0), ("30 min", 1800.0)] {
                                            if pill_button(ui, label, (creation.day_length_seconds - seconds).abs() < 1.0).clicked() {
                                                creation.day_length_seconds = seconds;
                                            }
                                        }
                                    });
                                    ui.add_space(7.0);

                                    // Distance de rendu.
                                    field_title(
                                        ui,
                                        "DISTANCE DE RENDU",
                                        &format!("{} chunks", creation.render_distance),
                                        GOLD_BRIGHT,
                                    );
                                    ui.add(
                                        egui::Slider::new(
                                            &mut creation.render_distance,
                                            MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE,
                                        )
                                        .suffix(" chunks"),
                                    );
                                    if let Some(warning) =
                                        render_distance_warning(creation.render_distance)
                                    {
                                        ui.label(
                                            RichText::new(warning)
                                                .size(11.5)
                                                .strong()
                                                .color(Color32::from_rgb(255, 190, 112)),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(format!(
                                                "Chargé sur {} × {} chunks · plus la distance est grande, plus le monde est gourmand.",
                                                2 * creation.render_distance + 1,
                                                2 * creation.render_distance + 1
                                            ))
                                            .size(10.5)
                                            .color(MUTED),
                                        );
                                    }
                                });
                            if reroll_clicked {
                                action.reroll = true;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    // Pied : résumé + actions.
                    let line = Rect::from_min_size(ui.cursor().min, vec2(inner_w, 1.0));
                    ui.painter().rect_filled(line, CornerRadius::ZERO, BORDER_SOFT);
                    ui.add_space(6.0);
                    if let Some(message) = message {
                        ui.label(RichText::new(message).size(12.0).color(DANGER));
                        ui.add_space(2.0);
                    }
                    ui.horizontal(|ui| {
                        let summary = match &setup {
                            Some(setup) => format!(
                                "Prêt : {}  ·  graine {}  ·  {}  ·  {}  ·  {} chunks",
                                setup.name,
                                setup.seed,
                                format_hour(setup.start_hour),
                                format_duration(setup.day_length_seconds),
                                setup.render_distance
                            ),
                            None => "Complétez le nom et la graine pour créer le monde.".to_string(),
                        };
                        ui.label(
                            RichText::new(summary)
                                .size(11.5)
                                .color(if setup.is_some() { TEXT_DIM } else { Color32::from_rgb(255, 176, 160) }),
                        );
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if action_button(ui, "Créer le monde", Some(Icon::Play), 206.0, 42.0, ButtonKind::Primary, setup.is_some()).clicked()
                                && let Some(setup) = setup.clone()
                            {
                                action.create = Some(setup);
                            }
                            if compact_button(ui, "Retour", Some(Icon::Back), ButtonKind::Ghost, true).clicked() {
                                action.back = true;
                            }
                        });
                    });
                });
        });

    action
}

// ---------------------------------------------------------------------------
// Paramètres
// ---------------------------------------------------------------------------

const CONTROL_HELP: &[(&str, &str)] = &[
    ("Se déplacer", "ZQSD / WASD ou flèches"),
    ("Regarder", "Souris"),
    ("Zoomer", "Molette"),
    ("Courir", "Maj (Shift)"),
    ("Sauter", "Espace"),
    ("Casser / attaquer", "Clic gauche"),
    ("Poser / utiliser", "Clic droit"),
    ("Choisir une case", "1 à 9"),
    ("Inventaire et établi", "E"),
    ("Changer de caméra", "F5"),
    ("Pause", "Échap"),
    ("Plein écran", "F11"),
    ("Statistiques", "F3"),
];

fn setting_row<R>(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    left_w: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let result = ui
        .horizontal(|ui| {
            ui.allocate_ui_with_layout(
                vec2(left_w, 40.0),
                Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_w);
                    ui.label(RichText::new(label).size(13.0).strong().color(TEXT));
                    ui.label(RichText::new(hint).size(10.5).color(MUTED));
                },
            );
            let avail = ui.available_width();
            ui.allocate_ui_with_layout(
                vec2(avail, 40.0),
                Layout::left_to_right(egui::Align::Center),
                |ui| add(ui),
            )
            .inner
        })
        .inner;
    ui.add_space(2.0);
    result
}

fn volume_row(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    value: &mut f32,
    muted: &mut bool,
    left_w: f32,
) -> bool {
    let mut changed = false;
    setting_row(ui, label, hint, left_w, |ui| {
        let mut percent = (value.clamp(0.0, 1.0) * 100.0).round() as i32;
        if ui
            .add(egui::Slider::new(&mut percent, 0..=100).suffix(" %"))
            .changed()
        {
            *value = percent as f32 / 100.0;
            changed = true;
        }
        if pill_button(ui, if *muted { "Muet" } else { "Actif" }, *muted).clicked() {
            *muted = !*muted;
            changed = true;
        }
    });
    changed
}

/// Écran de paramètres : onglets graphismes, audio et commandes. Application immédiate.
pub fn settings_screen(
    ctx: &egui::Context,
    config: &mut GameConfig,
    message: Option<&str>,
) -> SettingsAction {
    let mut action = SettingsAction::default();
    let content = ctx.content_rect();
    paint_screen_backdrop(ctx, "aube_settings_dim", 166, true, false);

    let panel_w = (content.width() - 70.0).clamp(360.0, 820.0);
    let inner_w = panel_w - 44.0;
    let list_height = (content.height() - 246.0).clamp(180.0, 430.0);
    let tab_id = Id::unique("aube_settings_tab");
    let mut tab: usize = ctx.data(|data| data.get_temp(tab_id).unwrap_or(0usize));
    let base_sensitivity = ControlsConfig::default().mouse_sensitivity;
    let left_w = 236.0f32;

    egui::Area::new(Id::unique("aube_settings"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(with_alpha(BG_PANEL, 250))
                .inner_margin(Margin::same(22))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.4, with_alpha(PURPLE, 150)))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        let (emblem, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        bevel_box(
                            ui.painter(),
                            emblem,
                            11,
                            Color32::from_rgb(150, 112, 240),
                            Color32::from_rgb(84, 54, 172),
                            with_alpha(PURPLE_BRIGHT, 150),
                            1.2,
                        );
                        paint_icon(ui.painter(), emblem.center(), 23.0, Icon::Gear, Color32::from_rgb(255, 250, 255));
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new("OPTIONS").size(24.0).strong().color(TEXT));
                            ui.label(
                                RichText::new("Les réglages s'appliquent immédiatement et sont enregistrés en quittant.")
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        for (index, label) in ["Graphismes", "Audio", "Commandes"].into_iter().enumerate() {
                            if pill_button(ui, label, tab == index).clicked() {
                                tab = index;
                            }
                        }
                    });
                    ui.add_space(7.0);

                    ScrollArea::vertical()
                        .id_salt("aube_settings_scroll")
                        .max_height(list_height)
                        .show(ui, |ui| {
                            ui.set_width(inner_w - 6.0);
                            ui.spacing_mut().slider_width = 260.0;
                            match tab {
                                0 => {
                                    Frame::NONE
                                        .fill(BG_CARD)
                                        .inner_margin(Margin::same(12))
                                        .corner_radius(CornerRadius::same(11))
                                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                                        .show(ui, |ui| {
                                            ui.set_width(inner_w - 32.0);
                                            action.changed |= setting_row(
                                                ui,
                                                "Distance de rendu",
                                                "Rayon de chargement des chunks autour du joueur (2 à 32).",
                                                left_w,
                                                |ui| {
                                                    let response = ui.add(
                                                        egui::Slider::new(
                                                            &mut config.graphics.render_distance,
                                                            MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE,
                                                        )
                                                        .suffix(" chunks"),
                                                    );
                                                    response.changed()
                                                },
                                            );
                                            if let Some(warning) =
                                                render_distance_warning(config.graphics.render_distance)
                                            {
                                                ui.label(
                                                    RichText::new(warning)
                                                        .size(11.5)
                                                        .strong()
                                                        .color(Color32::from_rgb(255, 190, 112)),
                                                );
                                                ui.add_space(4.0);
                                            }
                                            action.changed |= setting_row(
                                                ui,
                                                "Champ de vision",
                                                "Angle vertical de la caméra, en degrés.",
                                                left_w,
                                                |ui| {
                                                    ui.add(
                                                        egui::Slider::new(&mut config.graphics.fov_degrees, 40.0..=110.0)
                                                            .step_by(1.0)
                                                            .fixed_decimals(0)
                                                            .suffix("°"),
                                                    )
                                                    .changed()
                                                },
                                            );
                                            action.changed |= setting_row(
                                                ui,
                                                "Synchronisation verticale",
                                                "Évite les images déchirées. Désactivée : pas de limite de trame.",
                                                left_w,
                                                |ui| {
                                                    if pill_button(ui, if config.graphics.vsync { "VSync activée" } else { "VSync désactivée" }, config.graphics.vsync).clicked() {
                                                        config.graphics.vsync = !config.graphics.vsync;
                                                        true
                                                    } else {
                                                        false
                                                    }
                                                },
                                            );
                                        });
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("La distance de rendu s'applique immédiatement en jeu. Au-delà de 16 chunks, le chargement demande un ordinateur puissant. Vous pouvez aussi la régler monde par monde lors de la création.")
                                            .size(10.5)
                                            .color(MUTED),
                                    );
                                }
                                1 => {
                                    Frame::NONE
                                        .fill(BG_CARD)
                                        .inner_margin(Margin::same(12))
                                        .corner_radius(CornerRadius::same(11))
                                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                                        .show(ui, |ui| {
                                            ui.set_width(inner_w - 32.0);
                                            action.changed |= volume_row(ui, "Volume général", "Niveau global de tous les sons.", &mut config.audio.master, &mut config.audio.master_muted, left_w);
                                            action.changed |= volume_row(ui, "Musique", "Pistes du jour et de la nuit.", &mut config.audio.music, &mut config.audio.music_muted, left_w);
                                            action.changed |= volume_row(ui, "Effets sonores", "Pas, minage, pose, fabrication, créatures.", &mut config.audio.sfx, &mut config.audio.sfx_muted, left_w);
                                            action.changed |= volume_row(ui, "Ambiances", "Forêt, vent et nuit.", &mut config.audio.ambient, &mut config.audio.ambient_muted, left_w);
                                        });
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("Le bouton « Muet » coupe une catégorie sans effacer son volume.")
                                            .size(10.5)
                                            .color(MUTED),
                                    );
                                }
                                _ => {
                                    Frame::NONE
                                        .fill(BG_CARD)
                                        .inner_margin(Margin::same(12))
                                        .corner_radius(CornerRadius::same(11))
                                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                                        .show(ui, |ui| {
                                            ui.set_width(inner_w - 32.0);
                                            action.changed |= setting_row(
                                                ui,
                                                "Sensibilité souris",
                                                "Vitesse de rotation de la caméra.",
                                                left_w,
                                                |ui| {
                                                    let mut multiplier = config.controls.mouse_sensitivity / base_sensitivity;
                                                    let changed = ui
                                                        .add(
                                                            egui::Slider::new(&mut multiplier, 0.15..=8.0)
                                                                .step_by(0.05)
                                                                .fixed_decimals(2)
                                                                .suffix("×"),
                                                        )
                                                        .changed();
                                                    if changed {
                                                        config.controls.mouse_sensitivity = (multiplier * base_sensitivity).clamp(0.0005, 0.02);
                                                    }
                                                    let reset = compact_button(ui, "Par défaut", Some(Icon::Refresh), ButtonKind::Ghost, true).clicked();
                                                    if reset {
                                                        config.controls.mouse_sensitivity = base_sensitivity;
                                                    }
                                                    changed || reset
                                                },
                                            );
                                        });
                                    ui.add_space(7.0);
                                    Frame::NONE
                                        .fill(BG_CARD)
                                        .inner_margin(Margin::same(12))
                                        .corner_radius(CornerRadius::same(11))
                                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                                        .show(ui, |ui| {
                                            ui.set_width(inner_w - 32.0);
                                            ui.label(RichText::new("COMMANDES EN JEU").size(10.5).strong().color(PURPLE_BRIGHT));
                                            ui.add_space(4.0);
                                            Grid::new("aube_settings_keys")
                                                .num_columns(4)
                                                .spacing(vec2(14.0, 6.0))
                                                .show(ui, |ui| {
                                                    for pair in CONTROL_HELP.chunks(2) {
                                                        for (label, keys) in pair {
                                                            ui.label(RichText::new(*label).size(11.5).color(MUTED));
                                                            ui.label(RichText::new(*keys).size(11.5).strong().color(TEXT));
                                                        }
                                                        if pair.len() == 1 {
                                                            ui.label("");
                                                            ui.label("");
                                                        }
                                                        ui.end_row();
                                                    }
                                                });
                                        });
                                }
                            }
                        });

                    ui.add_space(7.0);
                    if let Some(message) = message {
                        ui.label(RichText::new(message).size(12.0).color(DANGER));
                        ui.add_space(3.0);
                    }
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(match tab {
                                0 => "Graphismes",
                                1 => "Audio",
                                _ => "Commandes",
                            })
                            .size(11.5)
                            .color(MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if action_button(ui, "Retour", Some(Icon::Back), 154.0, 40.0, ButtonKind::Primary, true).clicked() {
                                action.back = true;
                            }
                        });
                    });
                });
        });
    ctx.data_mut(|data| data.insert_temp(tab_id, tab));

    action
}

// ---------------------------------------------------------------------------
// Statistiques
// ---------------------------------------------------------------------------

/// Écran de statistiques : résumé des mondes, graphique des blocs modifiés et infos du jeu.
pub fn statistics_screen(
    ctx: &egui::Context,
    worlds: &[WorldSummary],
    version: &str,
) -> StatisticsAction {
    let mut action = StatisticsAction::default();
    let content = ctx.content_rect();
    paint_screen_backdrop(ctx, "aube_stats_backdrop", 162, true, true);
    let panel_w = (content.width() - 70.0).clamp(360.0, 840.0);
    let inner_w = panel_w - 44.0;
    let body_h = (content.height() - 172.0).clamp(200.0, 450.0);
    let total_blocks: u64 = worlds.iter().map(|world| world.block_count as u64).sum();
    let max_blocks = worlds
        .iter()
        .map(|world| world.block_count)
        .max()
        .unwrap_or(0)
        .max(1);
    let latest = worlds
        .first()
        .map(|world| world.name.as_str())
        .unwrap_or("—");

    egui::Area::new(Id::unique("aube_stats"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(with_alpha(BG_PANEL, 250))
                .inner_margin(Margin::same(22))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.4, with_alpha(PURPLE, 150)))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        let (emblem, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        bevel_box(
                            ui.painter(),
                            emblem,
                            11,
                            Color32::from_rgb(150, 112, 240),
                            Color32::from_rgb(84, 54, 172),
                            with_alpha(PURPLE_BRIGHT, 150),
                            1.2,
                        );
                        paint_icon(ui.painter(), emblem.center(), 23.0, Icon::Chart, Color32::from_rgb(255, 250, 255));
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new("STATISTIQUES").size(24.0).strong().color(TEXT));
                            ui.label(RichText::new("Votre aventure Astralith en un coup d'œil.").size(11.5).color(MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if compact_button(ui, "Retour (Échap)", Some(Icon::Back), ButtonKind::Ghost, true).clicked() {
                                action.back = true;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    let scroll = ScrollArea::vertical()
                        .id_salt("aube_stats_scroll")
                        .max_height(body_h)
                        .show(ui, |ui| {
                            ui.set_width(inner_w - 6.0);
                            // Cartes de synthèse.
                            ui.horizontal(|ui| {
                                let gap = 8.0;
                                let card_w = (inner_w - 12.0 - 2.0 * gap) / 3.0;
                                let cards = [
                                    ("MONDES", worlds.len().to_string(), "sauvegardés", Icon::Worlds, PURPLE_BRIGHT),
                                    ("BLOCS MODIFIÉS", total_blocks.to_string(), "au total", Icon::Craft, GOLD_BRIGHT),
                                    ("DERNIER MONDE", latest.to_string(), "dernière sauvegarde", Icon::Sparkle, Color32::from_rgb(132, 214, 232)),
                                ];
                                for (title, value, caption, icon, tint) in cards {
                                    Frame::NONE
                                        .fill(BG_CARD)
                                        .inner_margin(Margin::same(10))
                                        .corner_radius(CornerRadius::same(11))
                                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                                        .show(ui, |ui| {
                                            ui.set_width(card_w - 22.0);
                                            ui.horizontal(|ui| {
                                                let (icon_rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                                                bevel_box(ui.painter(), icon_rect, 8, BG_CARD_HOVER, BG_SLOT, with_alpha(tint, 125), 1.0);
                                                paint_icon(ui.painter(), icon_rect.center(), 17.0, icon, tint);
                                                ui.vertical(|ui| {
                                                    ui.label(RichText::new(title).size(9.5).strong().color(MUTED));
                                                    let value_size = if value.chars().count() > 14 { 13.0 } else { 20.0 };
                                                    ui.label(
                                                        RichText::new(value)
                                                            .size(value_size)
                                                            .strong()
                                                            .color(TEXT),
                                                    );
                                                });
                                            });
                                            ui.label(RichText::new(caption).size(10.0).color(MUTED));
                                        });
                                    ui.add_space(gap);
                                }
                            });
                            ui.add_space(10.0);

                            // Graphique des mondes.
                            ui.label(RichText::new("BLOCS MODIFIÉS PAR MONDE").size(10.5).strong().color(PURPLE_BRIGHT));
                            ui.add_space(4.0);
                            if worlds.is_empty() {
                                Frame::NONE
                                    .fill(BG_CARD)
                                    .inner_margin(Margin::same(12))
                                    .corner_radius(CornerRadius::same(10))
                                    .stroke(Stroke::new(1.0, BORDER_SOFT))
                                    .show(ui, |ui| {
                                        ui.set_width(inner_w - 30.0);
                                        ui.label(RichText::new("Aucun monde sauvegardé pour l'instant. Créez une aventure pour remplir ces statistiques.").size(12.0).color(MUTED));
                                    });
                            } else {
                                Frame::NONE
                                    .fill(BG_CARD)
                                    .inner_margin(Margin::same(10))
                                    .corner_radius(CornerRadius::same(11))
                                    .stroke(Stroke::new(1.0, BORDER_SOFT))
                                    .show(ui, |ui| {
                                        ui.set_width(inner_w - 30.0);
                                        for save in worlds.iter().take(8) {
                                            let ratio = save.block_count as f32 / max_blocks as f32;
                                            let smooth = ctx.animate_value_with_time(
                                                Id::unique(("aube_stat_bar", save.dir_name.as_str())),
                                                ratio,
                                                0.45,
                                            );
                                            ui.horizontal(|ui| {
                                                ui.allocate_ui_with_layout(vec2(150.0, 30.0), Layout::left_to_right(egui::Align::Center), |ui| {
                                                    ui.set_width(150.0);
                                                    ui.label(RichText::new(save.name.as_str()).size(12.0).strong().color(TEXT));
                                                });
                                                let bar_w = (ui.available_width() - 66.0).max(60.0);
                                                let (bar, _) = ui.allocate_exact_size(vec2(bar_w, 12.0), Sense::hover());
                                                ui.painter().rect_filled(bar, CornerRadius::same(6), Color32::from_rgb(8, 11, 22));
                                                let fill_w = (bar.width() * smooth.clamp(0.0, 1.0)).max(if save.block_count > 0 { 4.0 } else { 0.0 });
                                                if fill_w > 0.0 {
                                                    let fill = Rect::from_min_size(bar.min, vec2(fill_w, bar.height()));
                                                    paint_horizontal_gradient(ui.painter(), fill, PURPLE, GOLD);
                                                    // Arrondi léger aux extrémités.
                                                    ui.painter().circle_filled(fill.left_center(), 5.0, PURPLE);
                                                    ui.painter().circle_filled(fill.right_center(), 5.0, GOLD);
                                                }
                                                ui.label(RichText::new(format!("{} blocs", save.block_count)).size(11.5).color(TEXT_DIM));
                                            });
                                            ui.add_space(3.0);
                                        }
                                    });
                            }
                            ui.add_space(10.0);

                            // Informations sur le jeu.
                            ui.label(RichText::new("À PROPOS DU JEU").size(10.5).strong().color(PURPLE_BRIGHT));
                            ui.add_space(4.0);
                            Frame::NONE
                                .fill(BG_CARD)
                                .inner_margin(Margin::same(11))
                                .corner_radius(CornerRadius::same(11))
                                .stroke(Stroke::new(1.0, BORDER_SOFT))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w - 30.0);
                                    Grid::new("aube_stats_about")
                                        .num_columns(4)
                                        .spacing(vec2(12.0, 6.0))
                                        .show(ui, |ui| {
                                            let rows = [
                                                ("Version", version.to_string(), "Moteur", "Aube Engine".to_string()),
                                                ("Générateur", format!("v{GENERATOR_VERSION}"), "Créatures", "Sylvain, Roncier".to_string()),
                                                ("Objets", ItemId::ALL.len().to_string(), "Recettes", RECIPES.len().to_string()),
                                                ("Biomes", "Forêt, plaine, désert, montagne, océan".to_string(), "Fichiers", "saves/".to_string()),
                                            ];
                                            for (k1, v1, k2, v2) in rows {
                                                ui.label(RichText::new(k1).size(11.0).color(MUTED));
                                                ui.label(RichText::new(v1).size(11.5).strong().color(TEXT));
                                                ui.label(RichText::new(k2).size(11.0).color(MUTED));
                                                ui.label(RichText::new(v2).size(11.5).strong().color(TEXT));
                                                ui.end_row();
                                            }
                                        });
                                });
                        });
                    // Fondu bas : la liste indique qu'on peut faire défiler.
                    if scroll.content_size.y > scroll.inner_rect.height() + 1.0 {
                        let fade_h = 36.0f32.min(scroll.inner_rect.height());
                        let fade = Rect::from_min_max(
                            pos2(scroll.inner_rect.left(), scroll.inner_rect.bottom() - fade_h),
                            scroll.inner_rect.right_bottom(),
                        );
                        paint_vertical_gradient(
                            ui.painter(),
                            fade,
                            with_alpha(BG_PANEL, 0),
                            with_alpha(BG_PANEL, 250),
                        );
                    }
                });
        });

    action
}

// ---------------------------------------------------------------------------
// Pause et mort
// ---------------------------------------------------------------------------

/// Menu pause : reprendre, sauvegarder, paramètres, retour au menu ou quitter.
pub fn pause_menu(
    ctx: &egui::Context,
    world_name: &str,
    seed: u64,
    status: Option<&str>,
) -> PauseAction {
    let mut action = PauseAction::default();
    let time = now(ctx);
    paint_screen_backdrop(ctx, "aube_pause_dim", 150, false, false);

    egui::Area::new(Id::unique("aube_pause"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(with_alpha(BG_PANEL, 250))
                .inner_margin(Margin::same(22))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.4, with_alpha(PURPLE, 160)))
                .show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.vertical_centered(|ui| {
                        let (gem_rect, _) =
                            ui.allocate_exact_size(vec2(340.0, 42.0), Sense::hover());
                        paint_gem(ui.painter(), gem_rect.center(), 24.0, 34.0, time, 140.0);
                        ui.label(RichText::new("PAUSE").size(28.0).strong().color(TEXT));
                        ui.label(
                            RichText::new(format!("{world_name}  ·  graine {seed}"))
                                .size(11.5)
                                .color(MUTED),
                        );
                        if let Some(status) = status {
                            ui.add_space(5.0);
                            badge(
                                ui,
                                status,
                                GOLD_BRIGHT,
                                Color32::from_rgba_unmultiplied(74, 54, 22, 190),
                            );
                        }
                        ui.add_space(12.0);
                        if action_button(
                            ui,
                            "Reprendre",
                            Some(Icon::Play),
                            304.0,
                            42.0,
                            ButtonKind::Gold,
                            true,
                        )
                        .clicked()
                        {
                            action.resume = true;
                        }
                        ui.add_space(7.0);
                        if action_button(
                            ui,
                            "Sauvegarder",
                            Some(Icon::Save),
                            304.0,
                            40.0,
                            ButtonKind::Stone,
                            true,
                        )
                        .clicked()
                        {
                            action.save = true;
                        }
                        ui.add_space(7.0);
                        if action_button(
                            ui,
                            "Paramètres",
                            Some(Icon::Gear),
                            304.0,
                            40.0,
                            ButtonKind::Stone,
                            true,
                        )
                        .clicked()
                        {
                            action.settings = true;
                        }
                        ui.add_space(7.0);
                        if action_button(
                            ui,
                            "Retour au menu",
                            Some(Icon::Back),
                            304.0,
                            40.0,
                            ButtonKind::Stone,
                            true,
                        )
                        .clicked()
                        {
                            action.quit_to_menu = true;
                        }
                        ui.add_space(7.0);
                        if action_button(
                            ui,
                            "Quitter le jeu",
                            Some(Icon::Exit),
                            304.0,
                            40.0,
                            ButtonKind::Ghost,
                            true,
                        )
                        .clicked()
                        {
                            action.quit_game = true;
                        }
                    });
                });
        });

    action
}

/// Écran de mort : voile sombre rouge, bilan et bouton pour réapparaître.
pub fn death_screen(ctx: &egui::Context, dropped: usize) -> DeathAction {
    let mut action = DeathAction::default();
    let content = ctx.content_rect();
    let time = now(ctx);
    let painter = ctx.layer_painter(LayerId::new(
        Order::Background,
        Id::unique("aube_death_dim"),
    ));
    painter.rect_filled(
        content,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(24, 6, 12, 196),
    );
    paint_glow(
        &painter,
        content.center(),
        content.width().min(560.0) * 0.7,
        DANGER,
        70.0 + 22.0 * (time * 1.5).sin(),
    );

    egui::Area::new(Id::unique("aube_death"))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(Color32::from_rgb(25, 12, 18))
                .inner_margin(Margin::same(24))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.6, with_alpha(DANGER, 190)))
                .show(ui, |ui| {
                    ui.set_width(380.0);
                    ui.vertical_centered(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(380.0, 40.0), Sense::hover());
                        paint_icon(
                            ui.painter(),
                            icon_rect.center(),
                            30.0,
                            Icon::Sparkle,
                            DANGER,
                        );
                        ui.label(
                            RichText::new("VOUS ÊTES MORT")
                                .size(30.0)
                                .strong()
                                .color(Color32::from_rgb(255, 132, 116)),
                        );
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(if dropped > 0 {
                                "Vos objets sont tombés au sol, autour de vous."
                            } else {
                                "Votre sac était vide : rien n'a été perdu."
                            })
                            .size(13.5)
                            .color(TEXT),
                        );
                        ui.add_space(5.0);
                        badge(
                            ui,
                            &if dropped > 0 {
                                format!(
                                    "{dropped} tas d'objets à récupérer après votre réapparition"
                                )
                            } else {
                                "Votre inventaire était vide".to_string()
                            },
                            Color32::from_rgb(255, 196, 178),
                            Color32::from_rgba_unmultiplied(74, 26, 32, 190),
                        );
                        ui.add_space(16.0);
                        if action_button(
                            ui,
                            "Réapparaître",
                            Some(Icon::Refresh),
                            332.0,
                            46.0,
                            ButtonKind::Gold,
                            true,
                        )
                        .clicked()
                        {
                            action.respawn = true;
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Entrée ou Espace : réapparaître au point de départ")
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
                });
        });

    action
}

// ---------------------------------------------------------------------------
// Écran de chargement animé
// ---------------------------------------------------------------------------

const LOADING_TIPS: &[&str] = &[
    "Maintenez le clic gauche pour casser un bloc et récolter ses ressources.",
    "Un établi posé près de vous débloque les outils : ouvrez-le avec E.",
    "Dans l'établi, le bouton « Recette » montre comment fabriquer chaque matériau.",
    "Les Ronciers rôdent surtout la nuit : gardez un abri et une épée à portée.",
    "Les Sylvains donnent de la laine ; des baies les décident à se reproduire.",
    "Le clic droit pose un bloc, mange, ouvre un coffre ou tond un Sylvain.",
    "Appuyez sur F3 pour afficher les statistiques de rendu et de génération.",
];

fn paint_ellipse_stroke(
    painter: &Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    color: Color32,
    width: f32,
) {
    let mut points = Vec::with_capacity(49);
    for step in 0..49 {
        let angle = step as f32 / 48.0 * TAU;
        points.push(center + vec2(angle.cos() * rx, angle.sin() * ry));
    }
    painter.add(Shape::closed_line(points, Stroke::new(width, color)));
}

/// Petit cube voxel isométrique pour l'anneau du chargement.
fn paint_voxel_cube(
    painter: &Painter,
    center: Pos2,
    size: f32,
    top: Color32,
    left: Color32,
    right: Color32,
) {
    let s = size;
    painter.add(Shape::convex_polygon(
        vec![
            center + vec2(0.0, -s * 0.92),
            center + vec2(s * 0.82, -s * 0.46),
            center + vec2(0.0, 0.0),
            center + vec2(-s * 0.82, -s * 0.46),
        ],
        top,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![
            center + vec2(-s * 0.82, -s * 0.46),
            center + vec2(0.0, 0.0),
            center + vec2(0.0, s * 0.94),
            center + vec2(-s * 0.82, s * 0.48),
        ],
        left,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![
            center + vec2(s * 0.82, -s * 0.46),
            center + vec2(0.0, 0.0),
            center + vec2(0.0, s * 0.94),
            center + vec2(s * 0.82, s * 0.48),
        ],
        right,
        Stroke::NONE,
    ));
}

fn paint_loading_cloud(painter: &Painter, x: f32, y: f32, scale: f32, color: Color32) {
    let blocks = [
        (0.0f32, 0.0f32, 44.0f32, 12.0f32),
        (9.0, -8.0, 24.0, 9.0),
        (26.0, -5.0, 18.0, 7.0),
        (-8.0, 5.0, 18.0, 7.0),
    ];
    for (dx, dy, w, h) in blocks {
        painter.rect_filled(
            Rect::from_min_size(
                pos2(x + dx * scale, y + dy * scale),
                vec2(w * scale, h * scale),
            ),
            CornerRadius::same(2),
            color,
        );
    }
}

fn paint_loading_landscape(painter: &Painter, rect: Rect, time: f32) {
    // Deux rangées de pics voxel en silhouette, avec un léger reflet violet.
    let columns = 32usize;
    let step = rect.width() / columns as f32;
    for layer in 0..2 {
        let base = if layer == 0 { 0.15 } else { 0.09 };
        let amplitude = if layer == 0 { 0.16 } else { 0.10 };
        let color = if layer == 0 {
            Color32::from_rgb(18, 17, 44)
        } else {
            Color32::from_rgb(11, 12, 30)
        };
        let seed = 0xA57A_0000 + layer as u64 * 977;
        let mut heights = Vec::with_capacity(columns + 1);
        for i in 0..=columns {
            let unit = (hash2(i as i32, layer + 3, seed) % 10_000) as f32 / 10_000.0;
            let wave = ((i as f32 / columns as f32) * TAU * 1.5 + layer as f32 + time * 0.03).sin()
                * 0.025;
            heights.push(base + amplitude * unit + wave);
        }
        for (i, &h) in heights.iter().enumerate().take(columns) {
            let top = rect.bottom() - rect.height() * h.max(0.03);
            let x = rect.left() + i as f32 * step;
            painter.rect_filled(
                Rect::from_min_max(pos2(x, top), pos2(x + step + 0.6, rect.bottom())),
                CornerRadius::ZERO,
                color,
            );
            // Liseré violet sur la crête.
            painter.rect_filled(
                Rect::from_min_max(pos2(x, top), pos2(x + step + 0.6, top + 1.5)),
                CornerRadius::ZERO,
                with_alpha(PURPLE, if layer == 0 { 70 } else { 40 }),
            );
        }
    }
}

fn loading_stage(progress: f32) -> &'static str {
    if progress < 0.15 {
        "Éveil du terrain"
    } else if progress < 0.45 {
        "Génération des biomes"
    } else if progress < 0.75 {
        "Pose des reliefs et des eaux"
    } else if progress < 0.94 {
        "Maillage des chunks"
    } else {
        "Derniers préparatifs"
    }
}

/// Écran de chargement plein écran, animé et aux couleurs du jeu.
pub fn loading_screen(ctx: &egui::Context, world_name: &str, seed: u64, progress: f32) {
    let content = ctx.content_rect();
    let time = now(ctx);
    let progress = progress.clamp(0.0, 1.0);
    let painter = ctx.layer_painter(LayerId::new(
        Order::Background,
        Id::unique("aube_loading_screen"),
    ));
    let w = content.width();
    let h = content.height();
    let s = (h / 720.0).clamp(0.82, 1.2);

    // Fond nuit → aurore violette.
    painter.rect_filled(content, CornerRadius::ZERO, Color32::from_rgb(6, 8, 20));
    paint_vertical_gradient(
        &painter,
        content,
        Color32::from_rgb(5, 7, 19),
        Color32::from_rgb(25, 15, 48),
    );
    paint_glow(
        &painter,
        pos2(content.center().x, content.top() + h * 0.28),
        w.min(720.0) * 0.62,
        PURPLE,
        92.0 + 16.0 * (time * 1.2).sin(),
    );
    paint_glow(
        &painter,
        pos2(content.left() + w * 0.18, content.bottom()),
        w.min(420.0) * 0.8,
        GOLD,
        30.0,
    );
    paint_starfield(
        &painter,
        content,
        time,
        0xA57A_2026,
        (w * h / 15_000.0) as usize + 40,
        190,
    );

    // Nuages voxel qui dérivent.
    for i in 0..4 {
        let span = w + 180.0;
        let speed = 8.0 + i as f32 * 3.5;
        let x = w - ((time * speed + i as f32 * 260.0) % span) - 60.0;
        let y = content.top() + h * (0.08 + i as f32 * 0.055);
        paint_loading_cloud(
            &painter,
            x,
            y,
            0.9 * s + i as f32 * 0.15,
            Color32::from_rgba_unmultiplied(174, 160, 224, 22 + i as u8 * 4),
        );
    }

    paint_loading_landscape(&painter, content, time);

    // Petit nom de marque en haut.
    let brand_y = content.top() + 34.0 * s;
    paint_sparkle(
        &painter,
        pos2(content.center().x, brand_y),
        5.0 * s,
        with_alpha(PURPLE_BRIGHT, 210),
    );
    let brand_font = FontId::proportional((13.0 * s).max(10.0));
    let brand = "A S T R A L I T H";
    painter.text(
        pos2(content.center().x, brand_y + 20.0 * s),
        Align2::CENTER_CENTER,
        brand,
        brand_font,
        with_alpha(TEXT_DIM, 190),
    );

    // Anneau de cubes voxel autour de la gemme.
    let orbit_center = pos2(content.center().x, content.top() + h * 0.27);
    let rx = 104.0 * s;
    let ry = 32.0 * s;
    paint_ellipse_stroke(&painter, orbit_center, rx, ry, with_alpha(PURPLE, 95), 1.4);
    paint_ellipse_stroke(
        &painter,
        orbit_center,
        rx * 0.74,
        ry * 1.28,
        with_alpha(PURPLE_BRIGHT, 38),
        1.0,
    );
    let palettes = [
        (
            Color32::from_rgb(206, 178, 255),
            Color32::from_rgb(140, 94, 232),
            Color32::from_rgb(92, 54, 174),
        ),
        (
            Color32::from_rgb(255, 230, 160),
            Color32::from_rgb(226, 168, 80),
            Color32::from_rgb(162, 108, 44),
        ),
        (
            Color32::from_rgb(184, 218, 255),
            Color32::from_rgb(104, 140, 214),
            Color32::from_rgb(66, 88, 156),
        ),
        (
            Color32::from_rgb(160, 192, 160),
            Color32::from_rgb(94, 140, 112),
            Color32::from_rgb(58, 92, 78),
        ),
    ];
    let mut orbit_cubes = Vec::new();
    for i in 0..8 {
        let angle = time * 0.9 + i as f32 * TAU / 8.0;
        let depth = angle.sin();
        let center = pos2(
            orbit_center.x + angle.cos() * rx,
            orbit_center.y + depth * ry,
        );
        let size = (7.0 + 2.6 * (depth + 1.0) * 0.5) * s;
        let (top, left, right) = palettes[i % palettes.len()];
        orbit_cubes.push((depth, center, size, top, left, right));
    }
    orbit_cubes.sort_by(|a, b| a.0.total_cmp(&b.0));
    for &(depth, center, size, top, left, right) in orbit_cubes.iter().filter(|cube| cube.0 < 0.0) {
        let fade = 0.52 + 0.20 * (depth + 1.0);
        paint_voxel_cube(
            &painter,
            center,
            size,
            shade(top, fade),
            shade(left, fade),
            shade(right, fade),
        );
    }
    paint_gem(&painter, orbit_center, 46.0 * s, 66.0 * s, time, 220.0);
    for &(_depth, center, size, top, left, right) in orbit_cubes.iter().filter(|cube| cube.0 >= 0.0)
    {
        paint_glow(&painter, center, size * 2.4, PURPLE, 42.0);
        paint_voxel_cube(&painter, center, size, top, left, right);
    }

    // Titre et nom du monde.
    let title_y = content.top() + h * 0.48;
    let title_text = "Chargement du monde";
    painter.text(
        pos2(content.center().x, title_y + 3.0),
        Align2::CENTER_CENTER,
        title_text,
        FontId::proportional(30.0 * s),
        Color32::from_rgba_unmultiplied(0, 0, 0, 150),
    );
    painter.text(
        pos2(content.center().x, title_y),
        Align2::CENTER_CENTER,
        title_text,
        FontId::proportional(30.0 * s),
        TEXT,
    );
    let world_y = content.top() + h * 0.535;
    painter.text(
        pos2(content.center().x, world_y),
        Align2::CENTER_CENTER,
        format!("{world_name}  ·  graine {seed}"),
        FontId::proportional(13.0 * s),
        GOLD_BRIGHT,
    );

    // Barre de progression lissée, avec reflet mobile.
    let bar_w = (w * 0.4).clamp(290.0, 480.0) * s.min(1.05);
    let bar_h = 13.0 * s;
    let bar_center = pos2(content.center().x, content.top() + h * 0.635);
    let bar = Rect::from_center_size(bar_center, vec2(bar_w, bar_h));
    let smooth = ctx.animate_value_with_time(Id::unique("aube_loading_progress"), progress, 0.22);
    painter.rect_filled(
        bar.expand(3.0),
        CornerRadius::same((bar_h * 0.5 + 3.0) as u8),
        Color32::from_rgba_unmultiplied(7, 9, 22, 200),
    );
    painter.rect_stroke(
        bar.expand(3.0),
        CornerRadius::same((bar_h * 0.5 + 3.0) as u8),
        Stroke::new(1.0, with_alpha(PURPLE_BRIGHT, 115)),
        StrokeKind::Inside,
    );
    let inner = bar.shrink2(vec2(2.0, 2.0));
    let fill_w = inner.width() * smooth;
    if fill_w > 1.0 {
        let fill = Rect::from_min_size(inner.min, vec2(fill_w.max(inner.height()), inner.height()));
        painter.rect_filled(
            fill,
            CornerRadius::same((inner.height() * 0.5) as u8),
            lerp_color(PURPLE, GOLD, smooth),
        );
        let top_shine = Rect::from_min_size(
            fill.min + vec2(5.0, 1.5),
            vec2((fill.width() - 10.0).max(0.0), 2.5),
        );
        if top_shine.width() > 0.0 {
            painter.rect_filled(
                top_shine,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(255, 255, 255, 64),
            );
        }
        // Reflet blanc qui parcourt la barre.
        let shine_x = inner.left() + ((time * 0.55).fract() * (fill_w + 40.0)) - 20.0;
        let shine = Rect::from_min_size(pos2(shine_x, inner.top()), vec2(16.0, inner.height()))
            .intersect(fill);
        if shine.width() > 0.0 {
            painter.rect_filled(
                shine,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(255, 255, 255, 58),
            );
        }
        let knob = fill.right_center();
        paint_glow(&painter, knob, 20.0, GOLD_BRIGHT, 150.0);
        painter.circle_filled(knob, 4.5 * s, Color32::from_rgb(255, 250, 238));
    }

    // Libellés de progression.
    let label_y = content.top() + h * 0.595;
    let bar_left = bar.left();
    let bar_right = bar.right();
    painter.text(
        pos2(bar_left, label_y),
        Align2::LEFT_CENTER,
        loading_stage(progress),
        FontId::proportional(12.5),
        TEXT_DIM,
    );
    painter.text(
        pos2(bar_right, label_y),
        Align2::RIGHT_CENTER,
        format!("{:.0} %", progress * 100.0),
        FontId::proportional(13.5),
        GOLD_BRIGHT,
    );

    // Conseil du moment, avec fondu au changement.
    let tip_period = 4.6f32;
    let tip_index = ((time / tip_period).floor() as usize) % LOADING_TIPS.len();
    let phase = (time % tip_period) / tip_period;
    let tip_fade = if phase < 0.12 {
        phase / 0.12
    } else if phase > 0.88 {
        (1.0 - phase) / 0.12
    } else {
        1.0
    }
    .clamp(0.0, 1.0);
    let tip = LOADING_TIPS[tip_index];
    let tip_w = (w * 0.66).clamp(320.0, 660.0);
    let tip_rect = Rect::from_center_size(
        pos2(content.center().x, content.bottom() - 82.0 * s),
        vec2(tip_w, 46.0),
    );
    painter.rect_filled(
        tip_rect,
        CornerRadius::same(12),
        Color32::from_rgba_unmultiplied(11, 14, 30, (205.0 * tip_fade) as u8),
    );
    painter.rect_stroke(
        tip_rect,
        CornerRadius::same(12),
        Stroke::new(1.0, with_alpha(PURPLE_BRIGHT, (105.0 * tip_fade) as u8)),
        StrokeKind::Inside,
    );
    paint_sparkle(
        &painter,
        pos2(tip_rect.left() + 22.0, tip_rect.center().y),
        6.5,
        with_alpha(GOLD_BRIGHT, (235.0 * tip_fade) as u8),
    );
    let tip_text_size = if tip.chars().count() > 70 { 11.5 } else { 12.5 };
    painter.text(
        tip_rect.center() + vec2(10.0, 0.0),
        Align2::CENTER_CENTER,
        format!("Astuce : {tip}"),
        FontId::proportional(tip_text_size),
        with_alpha(TEXT, (240.0 * tip_fade) as u8),
    );

    // Pied de page.
    painter.text(
        pos2(content.left() + 20.0, content.bottom() - 14.0),
        Align2::LEFT_BOTTOM,
        format!("Astralith v{} · Aube Engine", env!("CARGO_PKG_VERSION")),
        FontId::proportional(11.0),
        with_alpha(TEXT_DIM, 140),
    );
    painter.text(
        pos2(content.right() - 20.0, content.bottom() - 14.0),
        Align2::RIGHT_BOTTOM,
        "Préparation des chunks et des maillages",
        FontId::proportional(11.0),
        with_alpha(TEXT_DIM, 140),
    );
    ctx.request_repaint();
}
