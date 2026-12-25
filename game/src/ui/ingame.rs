//! Interfaces en jeu : HUD, inventaire / établi, coffre et panneau de statistiques (F3).

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Id, LayerId, Layout, Margin, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextureId, Vec2, Window, pos2, vec2,
};

use crate::chests::{CHEST_SLOTS, ChestState};
use crate::crafting::{self, RECIPES};
use crate::inventory::{HOTBAR_SIZE, Inventory, ItemId, ItemStack};
use crate::player::{MAX_HEALTH, Player};
use crate::survival::{MAX_ENERGY, MAX_HUNGER};

use super::theme::*;
use super::{ChestAction, InventoryAction};

/// Côté d'une case de la barre rapide du HUD.
const SLOT_SIZE: f32 = 46.0;

// ---------------------------------------------------------------------------
// Structures d'informations partagées avec l'application
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Panneau F3
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// HUD
// ---------------------------------------------------------------------------

fn paint_shadowed_text(
    painter: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: impl ToString,
    font: FontId,
    color: Color32,
) {
    let text = text.to_string();
    painter.text(
        pos + vec2(0.0, 1.4),
        align,
        text.as_str(),
        font.clone(),
        Color32::from_rgba_unmultiplied(0, 0, 0, 165),
    );
    painter.text(pos, align, text, font, color);
}

fn paint_diamond(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    painter.add(egui::Shape::convex_polygon(
        vec![
            center + vec2(0.0, -radius),
            center + vec2(radius, 0.0),
            center + vec2(0.0, radius),
            center + vec2(-radius, 0.0),
        ],
        color,
        Stroke::NONE,
    ));
}

/// Jauge de vitalité dans une carte en verre : pastille, libellé, valeur et barre animée.
#[allow(clippy::too_many_arguments)]
fn vital_bar(
    ctx: &egui::Context,
    painter: &egui::Painter,
    card: Rect,
    row: usize,
    label: &str,
    value: f32,
    max: f32,
    color: Color32,
    warning: bool,
    time: f32,
) {
    let left = card.left() + 16.0;
    let top = card.top() + 12.0 + row as f32 * 33.0;
    let ratio = if max > 0.0 {
        (value.max(0.0) / max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let smooth = ctx.animate_value_with_time(Id::unique(("aube_vital", row)), ratio, 0.25);

    // Pastille en losange, couleur de la jauge.
    let pip = pos2(left + 6.0, top + 11.0);
    if warning {
        let pulse = 0.55 + 0.45 * (time * 5.0).sin().abs();
        paint_glow(painter, pip, 14.0, DANGER, 120.0 * pulse);
    }
    paint_diamond(painter, pip, 5.0, color);
    paint_diamond(painter, pip, 2.0, with_alpha(Color32::WHITE, 190));

    painter.text(
        pos2(left + 18.0, top),
        Align2::LEFT_TOP,
        label,
        FontId::proportional(11.5),
        if warning { DANGER } else { TEXT_DIM },
    );
    painter.text(
        pos2(card.right() - 14.0, top),
        Align2::RIGHT_TOP,
        format!("{:.0} / {:.0}", value.max(0.0).ceil(), max),
        FontId::proportional(12.5),
        if warning { DANGER } else { TEXT },
    );

    let bar = Rect::from_min_size(
        pos2(left + 18.0, top + 18.0),
        vec2(card.width() - 48.0, 9.0),
    );
    painter.rect_filled(bar, CornerRadius::same(5), Color32::from_rgb(7, 10, 20));
    if smooth > 0.0 {
        let fill_w = (bar.width() * smooth).max(3.0);
        let fill = Rect::from_min_size(bar.min, vec2(fill_w, bar.height()));
        let fill_color = if warning {
            lerp_color(DANGER, Color32::from_rgb(255, 190, 140), 0.3)
        } else {
            color
        };
        painter.rect_filled(fill, CornerRadius::same(5), fill_color);
        // Reflet supérieur de la barre.
        let shine = Rect::from_min_size(
            fill.min + vec2(2.0, 1.0),
            vec2((fill_w - 4.0).max(0.0), 2.0),
        );
        if shine.width() > 0.0 {
            painter.rect_filled(
                shine,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(255, 255, 255, 56),
            );
        }
    }
    painter.rect_stroke(
        bar,
        CornerRadius::same(5),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        StrokeKind::Inside,
    );
}

/// HUD en jeu : jauges, réticule, horloge, notifications et barre rapide.
pub fn hud(ctx: &egui::Context, atlas: TextureId, player: &Player, info: &HudInfo<'_>) {
    let content = ctx.content_rect();
    let time = now(ctx);
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("aube_hud")));

    // Flash rouge lorsqu'on est blessé.
    if player.hurt_flash > 0.0 {
        let alpha = ((player.hurt_flash / 0.45).clamp(0.0, 1.0) * 88.0) as u8;
        painter.rect_filled(
            content,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(190, 30, 30, alpha),
        );
    }

    // Volets sombres discrets en haut et en bas pour la lisibilité.
    let top_strip = Rect::from_min_max(content.min, pos2(content.right(), content.top() + 120.0));
    paint_vertical_gradient(
        &painter,
        top_strip,
        Color32::from_rgba_unmultiplied(5, 7, 16, 112),
        Color32::from_rgba_unmultiplied(5, 7, 16, 0),
    );
    let bottom_strip =
        Rect::from_min_max(pos2(content.left(), content.bottom() - 140.0), content.max);
    paint_vertical_gradient(
        &painter,
        bottom_strip,
        Color32::from_rgba_unmultiplied(5, 7, 16, 0),
        Color32::from_rgba_unmultiplied(5, 7, 16, 150),
    );

    // --- Réticule et progression de minage ---
    if info.locked {
        let c = content.center();
        painter.circle_stroke(
            c,
            13.0,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 110)),
        );
        let segments = [
            (c + vec2(-10.0, 0.0), c + vec2(-3.0, 0.0)),
            (c + vec2(3.0, 0.0), c + vec2(10.0, 0.0)),
            (c + vec2(0.0, -10.0), c + vec2(0.0, -3.0)),
            (c + vec2(0.0, 3.0), c + vec2(0.0, 10.0)),
        ];
        for (a, b) in segments {
            painter.line_segment(
                [a, b],
                Stroke::new(4.0, Color32::from_rgba_unmultiplied(0, 0, 0, 150)),
            );
        }
        for (a, b) in segments {
            painter.line_segment([a, b], Stroke::new(1.8, Color32::from_rgb(248, 249, 252)));
        }
        painter.circle_filled(c, 1.8, Color32::from_rgb(248, 249, 252));
        paint_diamond(&painter, c, 2.6, with_alpha(PURPLE_BRIGHT, 190));

        if let Some(progress) = info.mining_progress {
            let progress = progress.clamp(0.0, 1.0);
            let bar = Rect::from_center_size(c + vec2(0.0, 30.0), vec2(112.0, 10.0));
            painter.rect_filled(
                bar,
                CornerRadius::same(5),
                Color32::from_rgba_unmultiplied(8, 10, 20, 220),
            );
            let fill_w = ((bar.width() - 2.0) * progress).max(0.0);
            if fill_w > 0.0 {
                let fill =
                    Rect::from_min_size(bar.min + vec2(1.0, 1.0), vec2(fill_w, bar.height() - 2.0));
                painter.rect_filled(fill, CornerRadius::same(4), GOLD);
                let shimmer_x = ((time * 1.4).fract() * (fill_w + 20.0)) - 10.0;
                let shimmer = Rect::from_min_size(
                    pos2(fill.left() + shimmer_x, fill.top()),
                    vec2(8.0, fill.height()),
                )
                .intersect(fill);
                if shimmer.width() > 0.0 {
                    painter.rect_filled(
                        shimmer,
                        CornerRadius::same(3),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 80),
                    );
                }
            }
            painter.rect_stroke(
                bar,
                CornerRadius::same(5),
                Stroke::new(1.0, with_alpha(GOLD_BRIGHT, 130)),
                StrokeKind::Inside,
            );
        }
        if let Some(target) = info.target_name {
            let w = (target.chars().count() as f32 * 7.2 + 28.0).max(80.0);
            let pill = Rect::from_center_size(c + vec2(0.0, 52.0), vec2(w, 26.0));
            painter.rect_filled(
                pill,
                CornerRadius::same(13),
                Color32::from_rgba_unmultiplied(9, 12, 24, 190),
            );
            painter.rect_stroke(
                pill,
                CornerRadius::same(13),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
                StrokeKind::Inside,
            );
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                target,
                FontId::proportional(13.0),
                Color32::from_rgb(244, 245, 250),
            );
        }
    }

    // --- Vitalité et expérience (en haut à gauche) ---
    let vitals = Rect::from_min_size(content.left_top() + vec2(18.0, 14.0), vec2(292.0, 149.0));
    painter.rect_filled(
        vitals.translate(vec2(0.0, 3.0)),
        CornerRadius::same(13),
        Color32::from_rgba_unmultiplied(3, 4, 10, 90),
    );
    painter.rect_filled(
        vitals,
        CornerRadius::same(13),
        Color32::from_rgba_unmultiplied(11, 14, 27, 205),
    );
    painter.rect_stroke(
        vitals,
        CornerRadius::same(13),
        Stroke::new(1.0, with_alpha(BORDER, 190)),
        StrokeKind::Inside,
    );
    let low_health = player.health / MAX_HEALTH < 0.35;
    vital_bar(
        ctx,
        &painter,
        vitals,
        0,
        "SANTÉ",
        player.health,
        MAX_HEALTH,
        Color32::from_rgb(228, 74, 78),
        low_health,
        time,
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
        ctx,
        &painter,
        vitals,
        1,
        hunger_label,
        survival.hunger,
        MAX_HUNGER,
        Color32::from_rgb(228, 152, 66),
        survival.is_hungry(),
        time,
    );
    let energy_label = if survival.is_exhausted() {
        "ÉNERGIE — basse"
    } else {
        "ÉNERGIE"
    };
    vital_bar(
        ctx,
        &painter,
        vitals,
        2,
        energy_label,
        survival.energy,
        MAX_ENERGY,
        Color32::from_rgb(92, 170, 232),
        survival.is_exhausted(),
        time,
    );
    // Barre d'expérience : progression vers le niveau suivant.
    let (xp_level, xp_into_level, xp_needed) = player.experience.progress();
    let xp_label = format!("EXPÉRIENCE · Niv. {xp_level}");
    vital_bar(
        ctx,
        &painter,
        vitals,
        3,
        &xp_label,
        xp_into_level as f32,
        xp_needed.max(1) as f32,
        Color32::from_rgb(112, 208, 120),
        false,
        time,
    );

    // --- Informations du monde (en haut à droite) ---
    let info_w = 270.0;
    let info_h = if info.near_workbench { 112.0 } else { 90.0 };
    let info_rect = Rect::from_min_size(
        pos2(content.right() - 18.0 - info_w, content.top() + 14.0),
        vec2(info_w, info_h),
    );
    painter.rect_filled(
        info_rect.translate(vec2(0.0, 3.0)),
        CornerRadius::same(13),
        Color32::from_rgba_unmultiplied(3, 4, 10, 80),
    );
    painter.rect_filled(
        info_rect,
        CornerRadius::same(13),
        Color32::from_rgba_unmultiplied(11, 14, 27, 195),
    );
    painter.rect_stroke(
        info_rect,
        CornerRadius::same(13),
        Stroke::new(1.0, with_alpha(BORDER, 170)),
        StrokeKind::Inside,
    );
    let right = info_rect.right_top() + vec2(-14.0, 10.0);
    painter.text(
        right,
        Align2::RIGHT_TOP,
        info.world_name,
        FontId::proportional(16.0),
        GOLD_BRIGHT,
    );
    painter.text(
        right + vec2(0.0, 22.0),
        Align2::RIGHT_TOP,
        format!("{}  ·  {:.0} i/s", info.biome, info.fps),
        FontId::proportional(12.5),
        TEXT,
    );
    painter.text(
        right + vec2(0.0, 39.0),
        Align2::RIGHT_TOP,
        format!(
            "X {}  Y {}  Z {}",
            info.position[0], info.position[1], info.position[2]
        ),
        FontId::proportional(11.5),
        MUTED,
    );
    painter.text(
        right + vec2(0.0, 55.0),
        Align2::RIGHT_TOP,
        format!("{}  ·  {}", info.period, info.clock),
        FontId::proportional(12.5),
        Color32::from_rgb(222, 212, 188),
    );
    if info.near_workbench {
        let badge_rect = Rect::from_min_max(
            pos2(info_rect.left() + 10.0, info_rect.bottom() - 29.0),
            pos2(info_rect.right() - 10.0, info_rect.bottom() - 7.0),
        );
        painter.rect_filled(
            badge_rect,
            CornerRadius::same(9),
            Color32::from_rgba_unmultiplied(72, 52, 22, 170),
        );
        painter.rect_stroke(
            badge_rect,
            CornerRadius::same(9),
            Stroke::new(1.0, with_alpha(GOLD, 150)),
            StrokeKind::Inside,
        );
        painter.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            "ÉTABLI À PROXIMITÉ  ·  E pour fabriquer",
            FontId::proportional(11.5),
            GOLD_BRIGHT,
        );
    }

    // --- Notifications ---
    let toast_t =
        ctx.animate_bool_with_time(Id::unique("aube_toast_vis"), info.toast.is_some(), 0.22);
    if let Some(toast) = info.toast {
        let width = (toast.chars().count() as f32 * 7.4 + 72.0).clamp(200.0, 560.0);
        let rect = Rect::from_center_size(
            pos2(
                content.center().x,
                content.top() + 58.0 - (1.0 - toast_t) * 12.0,
            ),
            vec2(width, 36.0),
        );
        painter.rect_filled(
            rect.translate(vec2(0.0, 3.0)),
            CornerRadius::same(11),
            Color32::from_rgba_unmultiplied(3, 4, 10, 90),
        );
        painter.rect_filled(
            rect,
            CornerRadius::same(11),
            Color32::from_rgba_unmultiplied(14, 17, 33, (225.0 * toast_t) as u8),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(1.0, with_alpha(PURPLE_BRIGHT, (130.0 * toast_t) as u8)),
            StrokeKind::Inside,
        );
        paint_sparkle(
            &painter,
            pos2(rect.left() + 19.0, rect.center().y),
            6.0,
            with_alpha(GOLD_BRIGHT, (235.0 * toast_t) as u8),
        );
        painter.text(
            rect.center() + vec2(8.0, 0.0),
            Align2::CENTER_CENTER,
            toast,
            FontId::proportional(14.5),
            with_alpha(TEXT, (255.0 * toast_t) as u8),
        );
    }
    if let Some(message) = info.message {
        paint_shadowed_text(
            &painter,
            Pos2::new(content.center().x, content.top() + 102.0),
            Align2::CENTER_CENTER,
            message,
            FontId::proportional(14.5),
            GOLD_BRIGHT,
        );
    }

    // --- Barre rapide ---
    let gap = 6.0;
    let total = HOTBAR_SIZE as f32 * SLOT_SIZE + (HOTBAR_SIZE as f32 - 1.0) * gap;
    let x0 = content.center().x - total * 0.5;
    let y0 = content.bottom() - 84.0;
    let bar_bg = Rect::from_min_size(
        pos2(x0 - 9.0, y0 - 8.0),
        vec2(total + 18.0, SLOT_SIZE + 16.0),
    );
    painter.rect_filled(
        bar_bg.translate(vec2(0.0, 3.0)),
        CornerRadius::same(15),
        Color32::from_rgba_unmultiplied(3, 4, 10, 100),
    );
    painter.rect_filled(
        bar_bg,
        CornerRadius::same(15),
        Color32::from_rgba_unmultiplied(10, 13, 25, 190),
    );
    painter.rect_stroke(
        bar_bg,
        CornerRadius::same(15),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26)),
        StrokeKind::Inside,
    );
    for index in 0..HOTBAR_SIZE {
        let base = Rect::from_min_size(
            pos2(x0 + index as f32 * (SLOT_SIZE + gap), y0),
            Vec2::splat(SLOT_SIZE),
        );
        let selected = index == player.selected;
        let sel_t =
            ctx.animate_bool_with_time(Id::unique(("aube_hotbar_sel", index)), selected, 0.14);
        let rect = base.translate(vec2(0.0, -sel_t * 5.0));
        if sel_t > 0.01 {
            paint_glow(&painter, rect.center(), 42.0, GOLD, 105.0 * sel_t);
        }
        painter.rect_filled(
            rect,
            CornerRadius::same(9),
            if selected {
                Color32::from_rgba_unmultiplied(34, 30, 44, 240)
            } else {
                Color32::from_rgba_unmultiplied(16, 20, 36, 220)
            },
        );
        if selected {
            painter.rect_filled(
                rect,
                CornerRadius::same(9),
                Color32::from_rgba_unmultiplied(242, 196, 104, 24),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(9),
                Stroke::new(2.2, GOLD_BRIGHT),
                StrokeKind::Inside,
            );
            let accent = Rect::from_min_size(
                pos2(rect.left() + 10.0, rect.bottom() - 3.5),
                vec2(rect.width() - 20.0, 2.5),
            );
            painter.rect_filled(accent, CornerRadius::same(2), PURPLE_BRIGHT);
        } else {
            painter.rect_stroke(
                rect,
                CornerRadius::same(9),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
                StrokeKind::Inside,
            );
        }
        painter.text(
            rect.left_top() + vec2(6.0, 3.0),
            Align2::LEFT_TOP,
            format!("{}", index + 1),
            FontId::proportional(10.5),
            if selected { GOLD_BRIGHT } else { MUTED },
        );
        if let Some(stack) = player.inventory.slot(index) {
            draw_item_icon(&painter, atlas, stack.item, rect.shrink(9.0));
            if stack.count > 1 {
                paint_shadowed_text(
                    &painter,
                    rect.right_bottom() + vec2(-6.0, -4.0),
                    Align2::RIGHT_BOTTOM,
                    stack.count,
                    FontId::proportional(14.0),
                    Color32::WHITE,
                );
            }
        }
    }
    if let Some(stack) = player.inventory.slot(player.selected) {
        let label = stack.item.display_name();
        let width = (label.chars().count() as f32 * 7.0 + 26.0).max(70.0);
        let pill = Rect::from_center_size(pos2(content.center().x, y0 - 22.0), vec2(width, 23.0));
        painter.rect_filled(
            pill,
            CornerRadius::same(11),
            Color32::from_rgba_unmultiplied(9, 12, 24, 180),
        );
        paint_shadowed_text(
            &painter,
            pill.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            TEXT,
        );
    }

    if info.locked {
        painter.text(
            Pos2::new(content.center().x, content.bottom() - 14.0),
            Align2::CENTER_CENTER,
            "ZQSD / WASD · Maj · Espace     |     Clic gauche : casser / attaquer     |     E : inventaire     |     F5 : caméra     |     Échap : pause",
            FontId::proportional(11.5),
            Color32::from_rgba_unmultiplied(225, 230, 242, 160),
        );
    }
}

// ---------------------------------------------------------------------------
// Inventaire et établi (carnet de recettes avec arbre des matériaux)
// ---------------------------------------------------------------------------

/// Catégories du carnet de recettes de l'établi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeCategory {
    All,
    Materials,
    Tools,
    Food,
}

impl RecipeCategory {
    pub const ALL: [RecipeCategory; 4] = [
        RecipeCategory::All,
        RecipeCategory::Materials,
        RecipeCategory::Tools,
        RecipeCategory::Food,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            RecipeCategory::All => "Tous",
            RecipeCategory::Materials => "Matériaux",
            RecipeCategory::Tools => "Outils",
            RecipeCategory::Food => "Cuisine",
        }
    }
}

fn recipe_category(index: usize) -> RecipeCategory {
    match RECIPES.get(index).map(|recipe| recipe.output.item) {
        Some(ItemId::Planks | ItemId::Stick | ItemId::CraftingTable) => RecipeCategory::Materials,
        Some(ItemId::StoneAxe | ItemId::StonePickaxe | ItemId::StoneSword) => RecipeCategory::Tools,
        Some(ItemId::CookedMeat) => RecipeCategory::Food,
        _ => RecipeCategory::Materials,
    }
}

/// État d'interface de l'établi : sélection, catégorie et fil d'Ariane des matériaux.
#[derive(Debug, Clone)]
pub struct WorkshopState {
    pub selected: usize,
    pub category: RecipeCategory,
    /// Recettes parentes consultées avant d'ouvrir la recette d'un matériau.
    pub history: Vec<usize>,
}

impl Default for WorkshopState {
    fn default() -> Self {
        Self {
            selected: 0,
            category: RecipeCategory::All,
            history: Vec::new(),
        }
    }
}

/// Dessine une grille de cases et renvoie l'index cliqué (si `interactive`).
#[allow(clippy::too_many_arguments)]
fn slot_grid(
    ui: &mut egui::Ui,
    atlas: TextureId,
    slots: &[Option<ItemStack>],
    slot: f32,
    gap: f32,
    hotbar_count: usize,
    interactive: bool,
    id_salt: &'static str,
) -> Option<usize> {
    let cols = HOTBAR_SIZE;
    let rows = slots.len().div_ceil(cols).max(1);
    let separator = if hotbar_count > 0 && rows > 1 {
        6.0
    } else {
        0.0
    };
    let width = cols as f32 * slot + (cols as f32 - 1.0) * gap;
    let height = rows as f32 * slot + (rows as f32 - 1.0) * gap + separator;
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter().clone();
    let mut clicked = None;
    for (index, stack) in slots.iter().take(rows * cols).enumerate() {
        let row = index / cols;
        let col = index % cols;
        let extra = if row >= 1 { separator } else { 0.0 };
        let rect = Rect::from_min_size(
            pos2(
                area.left() + col as f32 * (slot + gap),
                area.top() + row as f32 * (slot + gap) + extra,
            ),
            Vec2::splat(slot),
        );
        let sense = if interactive {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, ui.scope_id().with((id_salt, index)), sense);
        let hover_t =
            ui.ctx()
                .animate_bool_with_time(response.id.with("h"), response.hovered(), 0.1);
        let hotbar = index < hotbar_count;
        let fill = lerp_color(BG_SLOT, BG_CARD_HOVER, hover_t);
        painter.rect_filled(rect, CornerRadius::same(7), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(
                1.0,
                if hotbar {
                    with_alpha(GOLD, 110)
                } else {
                    BORDER_SOFT
                },
            ),
            StrokeKind::Inside,
        );
        if hover_t > 0.02 {
            painter.rect_stroke(
                rect,
                CornerRadius::same(7),
                Stroke::new(1.0, with_alpha(PURPLE_BRIGHT, (130.0 * hover_t) as u8)),
                StrokeKind::Inside,
            );
        }
        if let Some(stack) = stack {
            draw_item_icon(&painter, atlas, stack.item, rect.shrink(slot * 0.15));
            if stack.count > 1 {
                paint_shadowed_text(
                    &painter,
                    rect.right_bottom() + vec2(-4.0, -3.0),
                    Align2::RIGHT_BOTTOM,
                    stack.count,
                    FontId::proportional(12.5),
                    Color32::WHITE,
                );
            }
        }
        if interactive && response.clicked() {
            clicked = Some(index);
        }
        if let Some(stack) = stack {
            let mut tip = format!("{} ×{}", stack.item.display_name(), stack.count);
            if let Some(nutrition) = stack.item.food_nutrition() {
                tip.push_str(&format!("\n+{:.0} faim", nutrition));
            }
            if interactive {
                tip.push_str("\nCliquer pour déplacer");
            }
            let _ = response.on_hover_text(tip);
        } else if interactive {
            let _ = response.on_hover_text("Case vide");
        }
    }
    clicked
}

fn paint_header_emblem(
    painter: &egui::Painter,
    rect: Rect,
    icon: Icon,
    top: Color32,
    bottom: Color32,
) {
    bevel_box(
        painter,
        rect,
        12,
        top,
        bottom,
        with_alpha(Color32::WHITE, 70),
        1.2,
    );
    paint_icon(
        painter,
        rect.center(),
        rect.width() * 0.52,
        icon,
        Color32::from_rgb(255, 250, 240),
    );
}

/// Fenêtre inventaire / établi : grille du sac, carnet de recettes et détail des matériaux.
pub fn inventory_window(
    ctx: &egui::Context,
    atlas: TextureId,
    inventory: &mut Inventory,
    near_workbench: bool,
    state: &mut WorkshopState,
) -> InventoryAction {
    let mut action = InventoryAction::default();
    let content = ctx.content_rect();
    let compact = content.width() < 1120.0 || content.height() < 640.0;
    let slot = if compact { 42.0 } else { 48.0 };
    let gap = 4.0;
    let margin = if compact { 16.0 } else { 20.0 };
    let panel_w = (content.width() - 36.0).clamp(660.0, 1080.0);
    let inner_w = panel_w - 2.0 * margin;
    let grid_w = HOTBAR_SIZE as f32 * slot + (HOTBAR_SIZE as f32 - 1.0) * gap;
    let right_w = inner_w - grid_w - 22.0;
    let list_w = (right_w * 0.42).clamp(160.0, 232.0);
    let detail_w = right_w - list_w - 10.0;
    let body_h = (content.height() - 188.0).clamp(250.0, 430.0);
    let content_h = (body_h - 42.0).max(200.0);

    let slots: Vec<Option<ItemStack>> = inventory.slots().to_vec();
    if state.selected >= RECIPES.len() {
        state.selected = 0;
        state.history.clear();
    }

    Window::new("inventaire")
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .order(Order::Foreground)
        .frame(
            Frame::NONE
                .fill(with_alpha(BG_PANEL, 250))
                .inner_margin(Margin::same(margin as i8))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.4, with_alpha(PURPLE, 150))),
        )
        .show(ctx, |ui| {
            ui.set_width(inner_w);

            // ----- En-tête -----
            ui.horizontal(|ui| {
                let (emblem, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
                if near_workbench {
                    paint_header_emblem(
                        ui.painter(),
                        emblem,
                        Icon::Craft,
                        Color32::from_rgb(255, 210, 122),
                        Color32::from_rgb(190, 124, 48),
                    );
                } else {
                    paint_header_emblem(
                        ui.painter(),
                        emblem,
                        Icon::Sparkle,
                        Color32::from_rgb(142, 104, 232),
                        Color32::from_rgb(82, 52, 168),
                    );
                }
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(if near_workbench {
                            "Établi"
                        } else {
                            "Inventaire & artisanat"
                        })
                        .size(22.0)
                        .strong()
                        .color(if near_workbench { GOLD_BRIGHT } else { TEXT }),
                    );
                    ui.label(
                        RichText::new(if near_workbench {
                            "Établi à proximité : toutes les recettes sont disponibles."
                        } else {
                            "Fabriquez un établi et restez à moins de 4 blocs pour débloquer les outils."
                        })
                        .size(11.5)
                        .color(MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if compact_button(ui, "Fermer (E)", Some(Icon::Close), ButtonKind::Ghost, true)
                        .clicked()
                    {
                        action.close = true;
                    }
                    ui.add_space(4.0);
                    if near_workbench {
                        badge(
                            ui,
                            "ÉTABLI ACTIF",
                            GOLD_BRIGHT,
                            Color32::from_rgba_unmultiplied(82, 58, 22, 190),
                        );
                    } else {
                        badge(
                            ui,
                            "ARTISANAT À LA MAIN",
                            PURPLE_BRIGHT,
                            Color32::from_rgba_unmultiplied(54, 38, 104, 180),
                        );
                    }
                });
            });
            ui.add_space(8.0);

            // ----- Corps : inventaire à gauche, carnet de recettes à droite -----
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(grid_w, body_h),
                    Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(grid_w);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Inventaire").size(15.0).strong().color(TEXT));
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                badge(
                                    ui,
                                    "Barre rapide : 1–9",
                                    GOLD_BRIGHT,
                                    Color32::from_rgba_unmultiplied(62, 46, 24, 170),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        slot_grid(ui, atlas, &slots, slot, gap, HOTBAR_SIZE, false, "aube_inv");
                        ui.add_space(8.0);
                        Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(18, 22, 40, 210))
                            .inner_margin(Margin::symmetric(10, 7))
                            .corner_radius(CornerRadius::same(9))
                            .stroke(Stroke::new(1.0, BORDER_SOFT))
                            .show(ui, |ui| {
                                ui.set_width(grid_w - 20.0);
                                ui.label(
                                    RichText::new(
                                        "Les 9 premières cases forment la barre rapide (touches 1 à 9). En jeu, clic droit : manger, nourrir un Sylvain avec des baies ou le tondre.",
                                    )
                                    .size(11.5)
                                    .color(MUTED),
                                );
                            });
                    },
                );

                ui.add_space(14.0);
                let (sep_rect, _) = ui.allocate_exact_size(vec2(1.0, body_h), Sense::hover());
                ui.painter().rect_filled(sep_rect, CornerRadius::ZERO, BORDER_SOFT);
                ui.add_space(8.0);

                ui.allocate_ui_with_layout(
                    vec2(right_w, body_h),
                    Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(right_w);

                        // Onglets de catégories.
                        let mut changed_category = None;
                        ui.horizontal(|ui| {
                            for category in RecipeCategory::ALL {
                                if pill_button(ui, category.label(), state.category == category)
                                    .clicked()
                                {
                                    changed_category = Some(category);
                                }
                            }
                        });
                        if let Some(category) = changed_category {
                            state.category = category;
                            state.history.clear();
                            if state.category != RecipeCategory::All
                                && recipe_category(state.selected) != state.category
                                && let Some(first) = RECIPES
                                    .iter()
                                    .enumerate()
                                    .find(|(index, _)| recipe_category(*index) == state.category)
                                    .map(|(index, _)| index)
                            {
                                state.selected = first;
                            } else if state.category == RecipeCategory::All
                                && state.selected >= RECIPES.len()
                            {
                                state.selected = 0;
                            }
                        }
                        ui.add_space(5.0);

                        ui.horizontal(|ui| {
                            // ----- Liste des recettes -----
                            ui.allocate_ui_with_layout(
                                vec2(list_w, content_h),
                                Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(list_w);
                                    let mut clicked_recipe = None;
                                    let scroll = ScrollArea::vertical()
                                        .id_salt("aube_recipe_list")
                                        .max_height(content_h)
                                        .show(ui, |ui| {
                                            ui.set_width(list_w - 4.0);
                                            for (index, recipe) in RECIPES.iter().enumerate() {
                                                if state.category != RecipeCategory::All
                                                    && recipe_category(index) != state.category
                                                {
                                                    continue;
                                                }
                                                let selected = state.selected == index;
                                                let can = recipe.can_craft(inventory, near_workbench);
                                                let locked = recipe.requires_workbench && !near_workbench;
                                                let (rect, response) = ui.allocate_exact_size(
                                                    vec2(list_w - 8.0, 44.0),
                                                    Sense::click(),
                                                );
                                                let hover_t = ui.ctx().animate_bool_with_time(
                                                    response.id.with("h"),
                                                    response.hovered(),
                                                    0.1,
                                                );
                                                let painter = ui.painter().clone();
                                                let fill = if selected {
                                                    Color32::from_rgb(45, 35, 80)
                                                } else {
                                                    lerp_color(BG_CARD, BG_CARD_HOVER, hover_t)
                                                };
                                                painter.rect_filled(
                                                    rect,
                                                    CornerRadius::same(9),
                                                    fill,
                                                );
                                                painter.rect_stroke(
                                                    rect,
                                                    CornerRadius::same(9),
                                                    Stroke::new(
                                                        if selected { 1.5 } else { 1.0 },
                                                        if selected {
                                                            PURPLE_BRIGHT
                                                        } else {
                                                            lerp_color(BORDER_SOFT, PURPLE, hover_t * 0.7)
                                                        },
                                                    ),
                                                    StrokeKind::Inside,
                                                );
                                                if selected {
                                                    let accent = Rect::from_min_max(
                                                        pos2(rect.left() + 1.0, rect.top() + 8.0),
                                                        pos2(rect.left() + 4.0, rect.bottom() - 8.0),
                                                    );
                                                    painter.rect_filled(
                                                        accent,
                                                        CornerRadius::same(2),
                                                        GOLD_BRIGHT,
                                                    );
                                                }
                                                let icon_rect = Rect::from_min_size(
                                                    rect.left_top() + vec2(8.0, 6.0),
                                                    Vec2::splat(32.0),
                                                );
                                                painter.rect_filled(
                                                    icon_rect,
                                                    CornerRadius::same(6),
                                                    Color32::from_rgb(12, 15, 28),
                                                );
                                                draw_item_icon(
                                                    &painter,
                                                    atlas,
                                                    recipe.output.item,
                                                    icon_rect.shrink(4.0),
                                                );
                                                let name_color = if can || selected { TEXT } else { TEXT_DIM };
                                                painter.text(
                                                    pos2(rect.left() + 47.0, rect.center().y - 8.0),
                                                    Align2::LEFT_CENTER,
                                                    recipe.output.item.display_name(),
                                                    FontId::proportional(12.5),
                                                    name_color,
                                                );
                                                painter.text(
                                                    pos2(rect.left() + 47.0, rect.center().y + 8.0),
                                                    Align2::LEFT_CENTER,
                                                    format!("×{}", recipe.output.count),
                                                    FontId::proportional(10.5),
                                                    MUTED,
                                                );
                                                // Pastille d'état : prêt, établi requis, manquant.
                                                let dot = pos2(rect.right() - 13.0, rect.center().y);
                                                let dot_color = if locked {
                                                    GOLD
                                                } else if can {
                                                    SUCCESS
                                                } else {
                                                    Color32::from_rgb(112, 92, 106)
                                                };
                                                painter.circle_filled(dot, 4.0, dot_color);
                                                if response.clicked() {
                                                    clicked_recipe = Some(index);
                                                }
                                                let tip = if locked {
                                                    "Établi requis : placez-vous à moins de 4 blocs"
                                                } else if can {
                                                    "Prêt à fabriquer — cliquer pour voir la recette"
                                                } else {
                                                    "Ingrédients manquants — cliquer pour voir la recette"
                                                };
                                                let _ = response.on_hover_text(tip);
                                                ui.add_space(4.0);
                                            }
                                        });
                                    // Fondu bas : la dernière recette coupée invite à faire défiler.
                                    if scroll.content_size.y > scroll.inner_rect.height() + 1.0 {
                                        let fade_h = 28.0f32.min(scroll.inner_rect.height());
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
                                    if let Some(index) = clicked_recipe {
                                        state.selected = index;
                                        state.history.clear();
                                    }
                                },
                            );

                            ui.add_space(8.0);

                            // ----- Détail de la recette sélectionnée -----
                            ui.allocate_ui_with_layout(
                                vec2(detail_w, content_h),
                                Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(detail_w);
                                    let selected = state.selected.min(RECIPES.len() - 1);
                                    let recipe = &RECIPES[selected];
                                    let can = recipe.can_craft(inventory, near_workbench);
                                    let locked = recipe.requires_workbench && !near_workbench;
                                    let max_crafts = recipe.max_crafts(inventory, near_workbench);
                                    let inner_detail = detail_w - 22.0;

                                    Frame::NONE
                                        .fill(Color32::from_rgba_unmultiplied(20, 24, 43, 235))
                                        .inner_margin(Margin::same(11))
                                        .corner_radius(CornerRadius::same(12))
                                        .stroke(Stroke::new(1.0, BORDER))
                                        .show(ui, |ui| {
                                            ui.set_width(inner_detail);
                                            let scroll_h = (content_h - 66.0).max(140.0);
                                            let mut back_requested = false;
                                            let mut view_material: Option<usize> = None;

                                            ScrollArea::vertical()
                                                .id_salt("aube_recipe_detail")
                                                .max_height(scroll_h)
                                                .show(ui, |ui| {
                                                    ui.set_width(inner_detail - 2.0);

                                                    if !state.history.is_empty() {
                                                        ui.horizontal(|ui| {
                                                            if compact_button(
                                                                ui,
                                                                "Retour",
                                                                Some(Icon::Back),
                                                                ButtonKind::Ghost,
                                                                true,
                                                            )
                                                            .on_hover_text("Revenir à la recette précédente")
                                                            .clicked()
                                                            {
                                                                back_requested = true;
                                                            }
                                                            badge(
                                                                ui,
                                                                "RECETTE D'UN MATÉRIAU",
                                                                GOLD_BRIGHT,
                                                                Color32::from_rgba_unmultiplied(72, 52, 22, 180),
                                                            );
                                                        });
                                                        ui.add_space(4.0);
                                                    }

                                                    ui.horizontal(|ui| {
                                                        let (icon_box, _) = ui.allocate_exact_size(
                                                            vec2(54.0, 54.0),
                                                            Sense::hover(),
                                                        );
                                                        bevel_box(
                                                            ui.painter(),
                                                            icon_box,
                                                            11,
                                                            Color32::from_rgb(52, 42, 88),
                                                            Color32::from_rgb(28, 22, 52),
                                                            with_alpha(PURPLE_BRIGHT, 130),
                                                            1.2,
                                                        );
                                                        draw_item_icon(
                                                            ui.painter(),
                                                            atlas,
                                                            recipe.output.item,
                                                            icon_box.shrink(9.0),
                                                        );
                                                        ui.add_space(4.0);
                                                        ui.vertical(|ui| {
                                                            ui.label(
                                                                RichText::new(recipe.output.item.display_name())
                                                                    .size(17.0)
                                                                    .strong()
                                                                    .color(TEXT),
                                                            );
                                                            ui.horizontal(|ui| {
                                                                badge(
                                                                    ui,
                                                                    &format!("×{} par fabrication", recipe.output.count),
                                                                    GOLD_BRIGHT,
                                                                    Color32::from_rgba_unmultiplied(64, 46, 20, 170),
                                                                );
                                                            });
                                                        });
                                                    });
                                                    ui.add_space(6.0);
                                                    ui.label(
                                                        RichText::new(recipe.description())
                                                            .size(12.0)
                                                            .color(TEXT_DIM),
                                                    );
                                                    ui.add_space(6.0);

                                                    // Bandeau de disponibilité.
                                                    let (status_text, status_color, status_bg) = if can {
                                                        (
                                                            format!("Prêt à fabriquer · {max_crafts} possible(s)"),
                                                            SUCCESS,
                                                            Color32::from_rgba_unmultiplied(22, 58, 42, 190),
                                                        )
                                                    } else if locked {
                                                        (
                                                            "Établi requis : placez-vous à moins de 4 blocs.".to_string(),
                                                            GOLD_BRIGHT,
                                                            Color32::from_rgba_unmultiplied(66, 48, 20, 190),
                                                        )
                                                    } else {
                                                        (
                                                            "Ingrédients manquants".to_string(),
                                                            Color32::from_rgb(246, 156, 138),
                                                            Color32::from_rgba_unmultiplied(62, 28, 34, 190),
                                                        )
                                                    };
                                                    Frame::NONE
                                                        .fill(status_bg)
                                                        .inner_margin(Margin::symmetric(8, 5))
                                                        .corner_radius(CornerRadius::same(7))
                                                        .stroke(Stroke::new(1.0, with_alpha(status_color, 105)))
                                                        .show(ui, |ui| {
                                                            ui.set_width(inner_detail - 20.0);
                                                            ui.horizontal(|ui| {
                                                                let (icon_rect, _) = ui.allocate_exact_size(
                                                                    vec2(16.0, 16.0),
                                                                    Sense::hover(),
                                                                );
                                                                let icon = if can {
                                                                    Icon::Check
                                                                } else if locked {
                                                                    Icon::Lock
                                                                } else {
                                                                    Icon::Info
                                                                };
                                                                paint_icon(
                                                                    ui.painter(),
                                                                    icon_rect.center(),
                                                                    14.0,
                                                                    icon,
                                                                    status_color,
                                                                );
                                                                ui.label(
                                                                    RichText::new(status_text)
                                                                        .size(11.5)
                                                                        .color(status_color),
                                                                );
                                                            });
                                                        });
                                                    ui.add_space(8.0);

                                                    // Ingrédients avec accès à leur propre recette.
                                                    ui.label(
                                                        RichText::new("INGRÉDIENTS")
                                                            .size(10.5)
                                                            .strong()
                                                            .color(MUTED),
                                                    );
                                                    ui.add_space(3.0);
                                                    for (item, need) in recipe.inputs {
                                                        let have = inventory.count_item(*item);
                                                        let enough = have >= *need;
                                                        let component_recipe = crafting::recipe_for(*item);
                                                        Frame::NONE
                                                            .fill(Color32::from_rgba_unmultiplied(14, 18, 33, 230))
                                                            .inner_margin(Margin::symmetric(8, 6))
                                                            .corner_radius(CornerRadius::same(8))
                                                            .stroke(Stroke::new(1.0, BORDER_SOFT))
                                                            .show(ui, |ui| {
                                                                ui.set_width(inner_detail - 20.0);
                                                                ui.horizontal(|ui| {
                                                                    let (item_rect, _) = ui
                                                                        .allocate_exact_size(
                                                                            vec2(26.0, 26.0),
                                                                            Sense::hover(),
                                                                        );
                                                                    draw_item_icon(
                                                                        ui.painter(),
                                                                        atlas,
                                                                        *item,
                                                                        item_rect.shrink(2.0),
                                                                    );
                                                                    ui.vertical(|ui| {
                                                                        ui.label(
                                                                            RichText::new(item.display_name())
                                                                                .size(12.0)
                                                                                .strong()
                                                                                .color(if enough {
                                                                                    TEXT
                                                                                } else {
                                                                                    Color32::from_rgb(255, 196, 184)
                                                                                }),
                                                                        );
                                                                        ui.label(
                                                                            RichText::new(format!(
                                                                                "{have} / {need} en stock"
                                                                            ))
                                                                            .size(10.5)
                                                                            .color(if enough { MUTED } else { DANGER }),
                                                                        );
                                                                    });
                                                                    ui.with_layout(
                                                                        Layout::right_to_left(egui::Align::Center),
                                                                        |ui| {
                                                                            if let Some((component_index, _)) = component_recipe {
                                                                                if compact_button(
                                                                                    ui,
                                                                                    "Recette",
                                                                                    Some(Icon::Search),
                                                                                    ButtonKind::Stone,
                                                                                    true,
                                                                                )
                                                                                .on_hover_text(format!(
                                                                                    "Voir la recette de : {}",
                                                                                    item.display_name()
                                                                                ))
                                                                                .clicked()
                                                                                {
                                                                                    view_material = Some(component_index);
                                                                                }
                                                                            } else {
                                                                                badge(
                                                                                    ui,
                                                                                    "RESSOURCE",
                                                                                    TEXT_DIM,
                                                                                    Color32::from_rgb(28, 33, 55),
                                                                                );
                                                                            }
                                                                        },
                                                                    );
                                                                });
                                                                if component_recipe.is_none() {
                                                                    ui.label(
                                                                        RichText::new(format!(
                                                                            "Origine : {}",
                                                                            crafting::source_hint(*item)
                                                                        ))
                                                                        .size(10.5)
                                                                        .color(MUTED),
                                                                    );
                                                                }
                                                            });
                                                        ui.add_space(4.0);
                                                    }

                                                    // Chaîne complète des matériaux.
                                                    ui.add_space(3.0);
                                                    ui.label(
                                                        RichText::new("CHAÎNE DE FABRICATION")
                                                            .size(10.5)
                                                            .strong()
                                                            .color(MUTED),
                                                    );
                                                    ui.add_space(3.0);
                                                    Frame::NONE
                                                        .fill(Color32::from_rgb(10, 13, 25))
                                                        .inner_margin(Margin::symmetric(8, 6))
                                                        .corner_radius(CornerRadius::same(8))
                                                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                                                        .show(ui, |ui| {
                                                            ui.set_width(inner_detail - 20.0);
                                                            let mut lines = crafting::recipe_chain_lines(
                                                                recipe.output.item,
                                                            );
                                                            if lines.len() == 1 {
                                                                lines.push(format!(
                                                                    "   · {}",
                                                                    crafting::source_hint(recipe.output.item)
                                                                ));
                                                            }
                                                            for (line_index, line) in lines.iter().enumerate() {
                                                                ui.label(
                                                                    RichText::new(line)
                                                                        .font(FontId::monospace(10.5))
                                                                        .color(if line_index == 0 {
                                                                            GOLD_BRIGHT
                                                                        } else {
                                                                            TEXT_DIM
                                                                        }),
                                                                );
                                                            }
                                                        });
                                                });

                                            ui.add_space(6.0);
                                            ui.horizontal(|ui| {
                                                let max_w = 62.0;
                                                let craft_w = (inner_detail - max_w - 6.0).max(90.0);
                                                if action_button(
                                                    ui,
                                                    "Fabriquer",
                                                    Some(Icon::Craft),
                                                    craft_w,
                                                    36.0,
                                                    ButtonKind::Gold,
                                                    can,
                                                )
                                                .on_hover_text(if locked {
                                                    "Il faut un établi à proximité"
                                                } else if can {
                                                    "Fabriquer un exemplaire"
                                                } else {
                                                    "Il manque des ingrédients"
                                                })
                                                .clicked()
                                                {
                                                    action.craft = Some(selected);
                                                    action.amount = 1;
                                                }
                                                if action_button(
                                                    ui,
                                                    "Max",
                                                    None,
                                                    max_w,
                                                    36.0,
                                                    ButtonKind::Primary,
                                                    max_crafts > 0,
                                                )
                                                .on_hover_text(format!(
                                                    "Tout fabriquer ({max_crafts} fabrication(s) possible(s))"
                                                ))
                                                .clicked()
                                                {
                                                    action.craft = Some(selected);
                                                    action.amount = max_crafts.max(1);
                                                }
                                            });

                                            if back_requested {
                                                if let Some(previous) = state.history.pop() {
                                                    state.selected = previous;
                                                }
                                            } else if let Some(component) = view_material {
                                                state.history.push(selected);
                                                state.selected = component;
                                            }
                                        });
                                },
                            );
                        });
                    },
                );
            });
        });

    action
}

// ---------------------------------------------------------------------------
// Coffre
// ---------------------------------------------------------------------------

/// Interface d'un coffre : contenu (9 × 3), inventaire du joueur et « Tout prendre ».
pub fn chest_window(
    ctx: &egui::Context,
    atlas: TextureId,
    chest: &ChestState,
    inventory: &Inventory,
) -> ChestAction {
    let mut action = ChestAction::default();
    let content = ctx.content_rect();
    let compact = content.height() < 660.0;
    let slot = if compact { 41.0 } else { 46.0 };
    let gap = 4.0;
    let panel_w = 9.0 * slot + 8.0 * gap + 36.0;
    let chest_slots = chest.slots();
    let player_slots = inventory.slots();
    let used = chest_slots.iter().flatten().count();

    Window::new("coffre")
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .order(Order::Foreground)
        .frame(
            Frame::NONE
                .fill(with_alpha(BG_PANEL, 250))
                .inner_margin(Margin::same(18))
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.4, with_alpha(GOLD, 135))),
        )
        .show(ctx, |ui| {
            ui.set_width(panel_w - 36.0);
            ui.horizontal(|ui| {
                let (emblem, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                paint_header_emblem(
                    ui.painter(),
                    emblem,
                    Icon::Chest,
                    Color32::from_rgb(126, 94, 232),
                    Color32::from_rgb(68, 44, 150),
                );
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Coffre")
                            .size(22.0)
                            .strong()
                            .color(GOLD_BRIGHT),
                    );
                    ui.label(
                        RichText::new("Clic : déplacer une pile.")
                            .size(11.5)
                            .color(MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if compact_button(
                        ui,
                        "Fermer (Échap)",
                        Some(Icon::Close),
                        ButtonKind::Ghost,
                        true,
                    )
                    .clicked()
                    {
                        action.close = true;
                    }
                    ui.add_space(4.0);
                    badge(
                        ui,
                        &format!("{used} / {CHEST_SLOTS} cases"),
                        GOLD_BRIGHT,
                        Color32::from_rgba_unmultiplied(62, 46, 22, 180),
                    );
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Contenu du coffre")
                        .size(13.5)
                        .strong()
                        .color(TEXT),
                );
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if compact_button(
                        ui,
                        "Tout prendre",
                        Some(Icon::Plus),
                        ButtonKind::Primary,
                        true,
                    )
                    .on_hover_text("Vider le coffre dans l'inventaire")
                    .clicked()
                    {
                        action.take_all = true;
                    }
                });
            });
            ui.add_space(4.0);
            if let Some(index) = slot_grid(
                ui,
                atlas,
                chest_slots,
                slot,
                gap,
                0,
                true,
                "aube_chest_grid",
            ) {
                action.take_from_chest = Some(index);
            }
            ui.add_space(8.0);
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            paint_horizontal_gradient(
                ui.painter(),
                line,
                with_alpha(GOLD, 130),
                with_alpha(GOLD, 0),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Votre inventaire")
                        .size(13.5)
                        .strong()
                        .color(TEXT),
                );
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(
                        ui,
                        "Barre rapide : 1–9",
                        GOLD_BRIGHT,
                        Color32::from_rgba_unmultiplied(62, 46, 24, 170),
                    );
                });
            });
            ui.add_space(4.0);
            if let Some(index) = slot_grid(
                ui,
                atlas,
                player_slots,
                slot,
                gap,
                HOTBAR_SIZE,
                true,
                "aube_chest_inv",
            ) {
                action.put_in_chest = Some(index);
            }
            ui.add_space(5.0);
            ui.label(
                RichText::new("Si l'inventaire est plein, le reliquat reste dans le coffre.")
                    .size(11.0)
                    .color(MUTED),
            );
        });

    action
}

// ---------------------------------------------------------------------------
// Panneau F3
// ---------------------------------------------------------------------------

/// Panneau compact de statistiques (F3), en police monospace au-dessus de la barre rapide.
pub fn debug_overlay(ctx: &egui::Context, info: &DebugInfo<'_>) {
    egui::Area::new(Id::unique("aube_debug"))
        .anchor(Align2::LEFT_BOTTOM, [12.0, -90.0])
        .order(Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(8, 11, 22, 228))
                .inner_margin(Margin::symmetric(10, 7))
                .corner_radius(CornerRadius::same(9))
                .stroke(Stroke::new(1.0, with_alpha(PURPLE_BRIGHT, 115)))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for line in info.format_lines() {
                        ui.label(
                            RichText::new(line)
                                .font(FontId::monospace(11.0))
                                .color(Color32::from_rgb(214, 222, 236)),
                        );
                    }
                });
        });
}
