//! Thème visuel commun : couleurs, animations, logo, icônes et boutons personnalisés.

use std::f32::consts::TAU;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Id, LayerId, Order, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, TextureId, Vec2, pos2, vec2,
};

use astral_engine::core::rng::hash2;
use astral_engine::voxel::block::tile;

use crate::inventory::ItemId;

// ---------------------------------------------------------------------------
// Palette « Astralith » : nuit profonde, pierre, violet astral et or chaud.
// ---------------------------------------------------------------------------

pub(super) const BG_PANEL: Color32 = Color32::from_rgb(14, 17, 31);
pub(super) const BG_CARD: Color32 = Color32::from_rgb(23, 27, 46);
pub(super) const BG_CARD_HOVER: Color32 = Color32::from_rgb(31, 36, 61);
pub(super) const BG_SLOT: Color32 = Color32::from_rgb(15, 19, 34);
pub(super) const BORDER: Color32 = Color32::from_rgb(58, 65, 98);
pub(super) const BORDER_SOFT: Color32 = Color32::from_rgb(42, 48, 76);
pub(super) const PURPLE: Color32 = Color32::from_rgb(166, 118, 255);
pub(super) const PURPLE_BRIGHT: Color32 = Color32::from_rgb(208, 176, 255);
pub(super) const PURPLE_DARK: Color32 = Color32::from_rgb(86, 50, 164);
pub(super) const GOLD: Color32 = Color32::from_rgb(242, 196, 104);
pub(super) const GOLD_BRIGHT: Color32 = Color32::from_rgb(255, 222, 150);
pub(super) const TEXT: Color32 = Color32::from_rgb(236, 239, 248);
pub(super) const TEXT_DIM: Color32 = Color32::from_rgb(184, 192, 216);
pub(super) const MUTED: Color32 = Color32::from_rgb(148, 157, 186);
pub(super) const DANGER: Color32 = Color32::from_rgb(238, 108, 98);
pub(super) const SUCCESS: Color32 = Color32::from_rgb(118, 214, 152);

/// Instantané animé : temps en secondes fourni par egui.
pub(super) fn now(ctx: &egui::Context) -> f32 {
    ctx.input(|input| input.time) as f32
}

/// Mélange linéaire de deux couleurs (canal alpha compris).
pub(super) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Copie une couleur avec une nouvelle opacité.
pub(super) fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub(super) fn shade(color: Color32, factor: f32) -> Color32 {
    let channel = |value: u8| (value as f32 * factor).clamp(0.0, 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(color.r()),
        channel(color.g()),
        channel(color.b()),
        color.a(),
    )
}

// ---------------------------------------------------------------------------
// Dégradés et formes
// ---------------------------------------------------------------------------

/// Dégradé horizontal continu (couleur à gauche → couleur à droite).
pub(super) fn paint_horizontal_gradient(
    painter: &Painter,
    rect: Rect,
    left: Color32,
    right: Color32,
) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Dégradé vertical continu (couleur en haut → couleur en bas).
pub(super) fn paint_vertical_gradient(
    painter: &Painter,
    rect: Rect,
    top: Color32,
    bottom: Color32,
) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Halo doux simulé par des cercles concentriques translucides.
pub(super) fn paint_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32, alpha: f32) {
    let steps = 7;
    for step in (1..=steps).rev() {
        let fraction = step as f32 / steps as f32;
        let a = (alpha * (1.0 - fraction) * 0.32).clamp(0.0, 255.0) as u8;
        if a == 0 {
            continue;
        }
        painter.circle_filled(center, radius * fraction, with_alpha(color, a));
    }
}

/// Boîte à deux tons avec liseré : le style « pierre taillée » des boutons du menu.
pub(super) fn bevel_box(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    top: Color32,
    bottom: Color32,
    border: Color32,
    border_width: f32,
) {
    painter.rect_filled(rect, CornerRadius::same(radius), top);
    let lower = Rect::from_min_max(pos2(rect.left(), rect.center().y), rect.max);
    painter.rect_filled(
        lower,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: radius,
            se: radius,
        },
        bottom,
    );
    // Reflet supérieur discret.
    let shine = Rect::from_min_max(
        pos2(rect.left() + radius as f32, rect.top() + 1.0),
        pos2(rect.right() - radius as f32, rect.top() + 2.0),
    );
    painter.rect_filled(
        shine,
        CornerRadius::same(1),
        Color32::from_rgba_unmultiplied(255, 255, 255, 34),
    );
    if border_width > 0.0 {
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(border_width, border),
            StrokeKind::Inside,
        );
    }
}

/// Champ d'étoiles scintillantes, déterministe pour une graine donnée.
pub(super) fn paint_starfield(
    painter: &Painter,
    rect: Rect,
    time: f32,
    seed: u64,
    count: usize,
    base_alpha: u8,
) {
    let clipped = painter.with_clip_rect(rect);
    for index in 0..count {
        let fx = (hash2(index as i32, 17, seed) % 10_000) as f32 / 10_000.0;
        let fy = (hash2(index as i32, 29, seed ^ 0x51A7) % 10_000) as f32 / 10_000.0;
        let phase = (hash2(index as i32, 41, seed) % 1_000) as f32 / 1_000.0 * TAU;
        let twinkle = (0.5 + 0.5 * (time * (0.7 + fx * 1.1) + phase).sin()).powi(2);
        let alpha = (base_alpha as f32 * (0.22 + 0.78 * twinkle)) as u8;
        let point = pos2(
            rect.left() + fx * rect.width(),
            rect.top() + fy * rect.height(),
        );
        let tone = hash2(index as i32, 53, seed) % 5;
        let color = match tone {
            0 => GOLD_BRIGHT,
            1 => PURPLE_BRIGHT,
            2 => Color32::from_rgb(190, 214, 255),
            _ => Color32::from_rgb(244, 246, 255),
        };
        let radius = 0.7 + (hash2(index as i32, 61, seed) % 100) as f32 / 100.0 * 1.1;
        clipped.circle_filled(point, radius, with_alpha(color, alpha));
        if tone == 1 && twinkle > 0.7 {
            let arm = 3.5 + twinkle * 3.0;
            let stroke = Stroke::new(1.0, with_alpha(color, (alpha as f32 * 0.55) as u8));
            clipped.line_segment([point + vec2(-arm, 0.0), point + vec2(arm, 0.0)], stroke);
            clipped.line_segment([point + vec2(0.0, -arm), point + vec2(0.0, arm)], stroke);
        }
    }
}

/// Poussières astrales qui montent doucement, pour donner vie aux arrière-plans.
pub(super) fn paint_motes(
    painter: &Painter,
    rect: Rect,
    time: f32,
    seed: u64,
    count: usize,
    color: Color32,
) {
    let clipped = painter.with_clip_rect(rect);
    for index in 0..count {
        let fx = (hash2(index as i32, 7, seed) % 10_000) as f32 / 10_000.0;
        let offset = (hash2(index as i32, 11, seed) % 10_000) as f32 / 10_000.0;
        let speed = 0.012 + (hash2(index as i32, 13, seed) % 100) as f32 / 100.0 * 0.022;
        let fy = (offset - time * speed).rem_euclid(1.0);
        let drift = (time * 0.6 + index as f32 * 1.7).sin() * 14.0;
        let point = pos2(
            rect.left() + fx * rect.width() + drift,
            rect.top() + fy * rect.height(),
        );
        let pulse = 0.4 + 0.6 * (time * 1.6 + index as f32 * 0.9).sin().abs();
        let alpha = (38.0 + 70.0 * pulse) as u8;
        let radius = 1.4 + (hash2(index as i32, 17, seed) % 100) as f32 / 100.0 * 2.2;
        clipped.circle_filled(point, radius, with_alpha(color, alpha));
    }
}

/// Voile de fond pour les sous-écrans : nuit translucide, halos violets, étoiles.
pub(super) fn paint_screen_backdrop(
    ctx: &egui::Context,
    id: &str,
    dim: u8,
    stars: bool,
    warm_bottom: bool,
) {
    let content = ctx.content_rect();
    let time = now(ctx);
    let painter = ctx.layer_painter(LayerId::new(Order::Background, Id::unique(id)));
    let top = Color32::from_rgba_unmultiplied(7, 9, 20, dim);
    let bottom = if warm_bottom {
        Color32::from_rgba_unmultiplied(27, 17, 46, dim.saturating_sub(10).max(120))
    } else {
        Color32::from_rgba_unmultiplied(12, 12, 30, dim.saturating_sub(10).max(120))
    };
    paint_vertical_gradient(&painter, content, top, bottom);
    paint_glow(
        &painter,
        pos2(content.center().x, content.top() + content.height() * 0.08),
        content.width().min(520.0) * 0.9,
        PURPLE,
        46.0,
    );
    paint_glow(
        &painter,
        pos2(content.left() + content.width() * 0.12, content.bottom()),
        content.width().min(360.0),
        GOLD,
        22.0,
    );
    if stars {
        paint_starfield(
            &painter,
            content,
            time,
            0x00A5_7A11,
            (content.width() * content.height() / 22_000.0) as usize,
            150,
        );
        paint_motes(&painter, content, time, 0x57A7, 18, PURPLE_BRIGHT);
    }
}

// ---------------------------------------------------------------------------
// Gemme, logo et étoiles à quatre branches (identité du menu)
// ---------------------------------------------------------------------------

/// Étoile à quatre branches scintillante.
pub(super) fn paint_sparkle(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size.max(1.0);
    let points = vec![
        center + vec2(0.0, -s),
        center + vec2(s * 0.28, -s * 0.28),
        center + vec2(s, 0.0),
        center + vec2(s * 0.28, s * 0.28),
        center + vec2(0.0, s),
        center + vec2(-s * 0.28, s * 0.28),
        center + vec2(-s, 0.0),
        center + vec2(-s * 0.28, -s * 0.28),
    ];
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

/// Gemme violette facettée, cœur du logo Astralith. `time` l'anime doucement.
pub(super) fn paint_gem(
    painter: &Painter,
    center: Pos2,
    width: f32,
    height: f32,
    time: f32,
    glow: f32,
) {
    let bob = (time * 1.8).sin() * height * 0.045;
    let c = center + vec2(0.0, bob);
    let pulse = 0.86 + 0.14 * (time * 2.3).sin();
    paint_glow(painter, c, width * 2.2, PURPLE, glow * pulse);

    let w = width * 0.5;
    let h = height * 0.5;
    // Contour sombre légèrement plus grand.
    let outline = vec![
        c + vec2(0.0, -h * 1.12),
        c + vec2(w * 1.12, -h * 0.20),
        c + vec2(w * 0.82, h * 0.58),
        c + vec2(0.0, h * 1.12),
        c + vec2(-w * 0.82, h * 0.58),
        c + vec2(-w * 1.12, -h * 0.20),
    ];
    painter.add(Shape::convex_polygon(
        outline,
        Color32::from_rgb(24, 17, 46),
        Stroke::NONE,
    ));

    // Facette supérieure gauche (violet clair).
    painter.add(Shape::convex_polygon(
        vec![
            c + vec2(0.0, -h),
            c + vec2(-w, -h * 0.16),
            c + vec2(-w * 0.34, h * 0.18),
            c + vec2(0.0, -h * 0.08),
        ],
        Color32::from_rgb(190, 150, 255),
        Stroke::NONE,
    ));
    // Facette supérieure droite (violet moyen).
    painter.add(Shape::convex_polygon(
        vec![
            c + vec2(0.0, -h),
            c + vec2(0.0, -h * 0.08),
            c + vec2(w * 0.34, h * 0.18),
            c + vec2(w, -h * 0.16),
        ],
        Color32::from_rgb(133, 86, 232),
        Stroke::NONE,
    ));
    // Facette centrale (lavande lumineuse).
    painter.add(Shape::convex_polygon(
        vec![
            c + vec2(0.0, -h * 0.58),
            c + vec2(w * 0.44, -h * 0.10),
            c + vec2(0.0, h * 0.36),
            c + vec2(-w * 0.44, -h * 0.10),
        ],
        Color32::from_rgb(225, 200, 255),
        Stroke::NONE,
    ));
    // Facette inférieure gauche (violet profond).
    painter.add(Shape::convex_polygon(
        vec![
            c + vec2(-w, -h * 0.16),
            c + vec2(-w * 0.34, h * 0.18),
            c + vec2(0.0, h * 0.36),
            c + vec2(0.0, h),
            c + vec2(-w * 0.74, h * 0.52),
        ],
        Color32::from_rgb(102, 61, 194),
        Stroke::NONE,
    ));
    // Facette inférieure droite (violet sombre).
    painter.add(Shape::convex_polygon(
        vec![
            c + vec2(0.0, h),
            c + vec2(0.0, h * 0.36),
            c + vec2(w * 0.34, h * 0.18),
            c + vec2(w, -h * 0.16),
            c + vec2(w * 0.74, h * 0.52),
        ],
        Color32::from_rgb(76, 43, 158),
        Stroke::NONE,
    ));
    // Reflet blanc mobile sur la pointe.
    let glint = c + vec2(-w * 0.18, -h * 0.52);
    painter.circle_filled(
        glint,
        (w * 0.10).max(1.2),
        Color32::from_rgba_unmultiplied(255, 255, 255, 210),
    );
    painter.rect_filled(
        Rect::from_center_size(
            glint + vec2(0.0, h * 0.30),
            vec2((w * 0.11).max(1.4), h * 0.36),
        ),
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(245, 232, 255, 140),
    );
    // Arête claire du sommet vers la pointe.
    painter.line_segment(
        [c + vec2(0.0, -h * 0.96), c + vec2(0.0, -h * 0.10)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(245, 232, 255, 140)),
    );
}

/// Texte épais simulé par superpositions : egui n'a pas de graisse native pour `Painter::text`.
fn paint_bold_text(
    painter: &Painter,
    center: Pos2,
    text: &str,
    size: f32,
    color: Color32,
    weight: f32,
) {
    let font = FontId::proportional(size);
    let offsets = [
        vec2(0.0, 0.0),
        vec2(weight, 0.0),
        vec2(-weight, 0.0),
        vec2(0.0, weight * 0.75),
        vec2(0.0, -weight * 0.75),
    ];
    for offset in offsets {
        painter.text(
            center + offset,
            Align2::CENTER_CENTER,
            text,
            font.clone(),
            color,
        );
    }
}

/// Logo complet : gemme animée, barres violettes, mot « ASTRALITH » en relief et étincelles.
pub(super) fn paint_logo(painter: &Painter, center: Pos2, scale: f32, time: f32) {
    let s = scale;
    let gem_center = center + vec2(0.0, -82.0 * s);
    paint_gem(painter, gem_center, 34.0 * s, 48.0 * s, time, 190.0);

    // Barres latérales violettes, comme des ailes autour de la gemme.
    let bar_y = gem_center.y + 2.0 * s;
    for direction in [-1.0f32, 1.0f32] {
        let inner = gem_center.x + direction * 30.0 * s;
        let outer = gem_center.x + direction * 150.0 * s;
        let rect = Rect::from_min_max(
            pos2(inner.min(outer), bar_y - 3.2 * s),
            pos2(inner.max(outer), bar_y + 3.2 * s),
        );
        bevel_box(
            painter,
            rect,
            3,
            PURPLE_BRIGHT,
            PURPLE_DARK,
            Color32::from_rgb(26, 17, 48),
            (1.5 * s).max(1.0),
        );
        // Petit décroché décoratif près de la gemme.
        let notch = Rect::from_min_max(
            pos2(
                gem_center.x + direction * 58.0 * s - 13.0 * s,
                bar_y - 7.8 * s,
            ),
            pos2(
                gem_center.x + direction * 58.0 * s + 13.0 * s,
                bar_y - 2.4 * s,
            ),
        );
        bevel_box(
            painter,
            notch,
            2,
            PURPLE_BRIGHT,
            PURPLE_DARK,
            Color32::from_rgb(26, 17, 48),
            (1.2 * s).max(1.0),
        );
        let glow = (0.55 + 0.45 * (time * 1.6 + direction).sin()).clamp(0.0, 1.0);
        let sparkle_pos = pos2(outer + direction * 8.0 * s, bar_y - 9.0 * s);
        paint_sparkle(
            painter,
            sparkle_pos,
            (4.0 + 2.5 * glow) * s,
            with_alpha(PURPLE_BRIGHT, (140.0 + 110.0 * glow) as u8),
        );
    }

    let word_center = center;
    let font_size = 100.0 * s;
    // Ombre portée épaisse.
    for step in 0..5 {
        let offset = vec2(2.0 * s, (7.0 + step as f32 * 1.2) * s);
        paint_bold_text(
            painter,
            word_center + offset,
            "ASTRALITH",
            font_size,
            Color32::from_rgba_unmultiplied(4, 5, 12, 210 - step as u8 * 30),
            2.6 * s,
        );
    }
    // Contour sombre.
    paint_bold_text(
        painter,
        word_center + vec2(0.0, 3.2 * s),
        "ASTRALITH",
        font_size,
        Color32::from_rgb(12, 13, 24),
        3.0 * s,
    );
    paint_bold_text(
        painter,
        word_center,
        "ASTRALITH",
        font_size,
        Color32::from_rgb(64, 66, 86),
        3.2 * s,
    );
    // Corps clair en deux tons : bas un peu plus sombre, haut presque blanc.
    let approx_width = painter
        .layout_no_wrap(
            "ASTRALITH".to_string(),
            FontId::proportional(font_size),
            Color32::WHITE,
        )
        .size()
        .x
        + 14.0 * s;
    let clip_top = Rect::from_center_size(
        word_center + vec2(0.0, -font_size * 0.22),
        vec2(approx_width, font_size * 0.60),
    );
    let top_painter = painter.with_clip_rect(clip_top.intersect(painter.clip_rect()));
    paint_bold_text(
        &top_painter,
        word_center,
        "ASTRALITH",
        font_size,
        Color32::from_rgb(243, 244, 250),
        2.0 * s,
    );
    let clip_bottom = Rect::from_min_max(
        pos2(
            word_center.x - approx_width,
            word_center.y - font_size * 0.10,
        ),
        pos2(
            word_center.x + approx_width,
            word_center.y + font_size * 0.85,
        ),
    );
    let bottom_painter = painter.with_clip_rect(clip_bottom.intersect(painter.clip_rect()));
    paint_bold_text(
        &bottom_painter,
        word_center,
        "ASTRALITH",
        font_size,
        Color32::from_rgb(186, 190, 208),
        1.8 * s,
    );
    // Arête lumineuse en haut des lettres.
    let clip_rim = Rect::from_center_size(
        word_center + vec2(0.0, -font_size * 0.36),
        vec2(approx_width, font_size * 0.13),
    );
    let rim_painter = painter.with_clip_rect(clip_rim.intersect(painter.clip_rect()));
    paint_bold_text(
        &rim_painter,
        word_center,
        "ASTRALITH",
        font_size,
        Color32::from_rgb(255, 255, 255),
        1.5 * s,
    );

    // Sous-titre avec espacement des lettres. Un contour sombre le garde lisible
    // même quand le décor 3D derrière lui est très clair.
    let subtitle = "LES TERRES DE L'AUBE";
    let sub_font = FontId::proportional((14.5 * s).max(10.5));
    let spacing = 5.5 * s;
    let letters: Vec<char> = subtitle.chars().collect();
    let char_w = 9.2 * s;
    let total_w = (letters.len() as f32 - 1.0) * (char_w + spacing);
    let sub_y = word_center.y + 72.0 * s;
    for (index, ch) in letters.iter().enumerate() {
        let pos = pos2(
            center.x - total_w * 0.5 + index as f32 * (char_w + spacing),
            sub_y,
        );
        let text = ch.to_string();
        let ink = Color32::from_rgba_unmultiplied(16, 10, 28, 210);
        for offset in [vec2(0.0, 1.4 * s), vec2(1.1 * s, 0.0), vec2(-1.1 * s, 0.0)] {
            painter.text(
                pos + offset,
                Align2::CENTER_CENTER,
                text.as_str(),
                sub_font.clone(),
                ink,
            );
        }
        painter.text(
            pos,
            Align2::CENTER_CENTER,
            text.as_str(),
            sub_font.clone(),
            Color32::from_rgb(255, 220, 142),
        );
    }

    // Étincelles animées autour du mot.
    let sparkles = [
        (-0.52f32, -0.20f32, 9.0f32, 0.0f32),
        (0.55, -0.34, 6.0, 1.7),
        (0.45, 0.34, 7.0, 3.1),
        (-0.60, 0.30, 5.0, 4.4),
    ];
    for (fx, fy, size, phase) in sparkles {
        let tw = 0.45 + 0.55 * (time * 2.1 + phase).sin().abs();
        let pos = pos2(
            center.x + fx * font_size * 2.6,
            word_center.y + fy * font_size,
        );
        paint_sparkle(
            painter,
            pos,
            size * s * (0.7 + 0.5 * tw),
            with_alpha(GOLD_BRIGHT, (120.0 + 120.0 * tw) as u8),
        );
    }

    // Reflet qui balaie le titre de temps en temps.
    let sweep = ((time * 0.32) % 1.0) * 1.4 - 0.2;
    let sweep_x = word_center.x + (sweep - 0.5) * approx_width;
    let band = Rect::from_min_max(
        pos2(sweep_x - 14.0 * s, word_center.y - font_size * 0.55),
        pos2(sweep_x + 14.0 * s, word_center.y + font_size * 0.55),
    );
    let band = band.intersect(clip_top.union(Rect::from_center_size(
        word_center + vec2(0.0, font_size * 0.22),
        vec2(approx_width, font_size * 0.62),
    )));
    if band.width() > 0.0 && band.height() > 0.0 {
        let mut mesh = egui::Mesh::default();
        let clear = Color32::from_rgba_unmultiplied(255, 255, 255, 0);
        let bright = Color32::from_rgba_unmultiplied(255, 255, 255, 46);
        mesh.colored_vertex(band.left_top(), clear);
        mesh.colored_vertex(band.right_top(), clear);
        mesh.colored_vertex(band.center_top(), bright);
        mesh.colored_vertex(band.left_bottom(), clear);
        mesh.colored_vertex(band.right_bottom(), clear);
        mesh.colored_vertex(band.center_bottom(), bright);
        mesh.add_triangle(0, 2, 5);
        mesh.add_triangle(0, 5, 3);
        mesh.add_triangle(2, 1, 4);
        mesh.add_triangle(2, 4, 5);
        painter.add(Shape::mesh(mesh));
    }
}

// ---------------------------------------------------------------------------
// Icônes vectorielles
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Icon {
    Play,
    Plus,
    Worlds,
    Gear,
    Chart,
    Exit,
    Back,
    Close,
    Save,
    Trash,
    Check,
    Lock,
    Craft,
    Sparkle,
    Search,
    Info,
    Refresh,
    Chest,
}

/// Dessine une icône vectorielle centrée en `center`, dans un carré de côté `size`.
pub(super) fn paint_icon(painter: &Painter, center: Pos2, size: f32, icon: Icon, color: Color32) {
    let r = size * 0.5;
    let stroke = Stroke::new((size * 0.13).clamp(1.2, 2.8), color);
    let line = |points: Vec<Pos2>| {
        painter.add(Shape::line(points, stroke));
    };
    match icon {
        Icon::Play => {
            let points = vec![
                center + vec2(-r * 0.62, -r * 0.82),
                center + vec2(r * 0.86, 0.0),
                center + vec2(-r * 0.62, r * 0.82),
            ];
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
        }
        Icon::Plus => {
            let t = r * 0.24;
            painter.rect_filled(
                Rect::from_center_size(center, vec2(r * 1.7, t * 2.0)),
                CornerRadius::same(2),
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(center, vec2(t * 2.0, r * 1.7)),
                CornerRadius::same(2),
                color,
            );
        }
        Icon::Worlds => {
            painter.circle_stroke(center, r * 0.88, stroke);
            painter.line_segment(
                [center + vec2(-r * 0.88, 0.0), center + vec2(r * 0.88, 0.0)],
                Stroke::new(stroke.width * 0.8, color),
            );
            painter.line_segment(
                [
                    center + vec2(-r * 0.62, -r * 0.45),
                    center + vec2(r * 0.62, -r * 0.45),
                ],
                Stroke::new(stroke.width * 0.7, color),
            );
            painter.line_segment(
                [
                    center + vec2(-r * 0.62, r * 0.45),
                    center + vec2(r * 0.62, r * 0.45),
                ],
                Stroke::new(stroke.width * 0.7, color),
            );
        }
        Icon::Gear => {
            for index in 0..8 {
                let angle = index as f32 * TAU / 8.0;
                let dir = vec2(angle.cos(), angle.sin());
                painter.line_segment(
                    [center + dir * r * 0.62, center + dir * r * 1.04],
                    Stroke::new(stroke.width * 1.25, color),
                );
            }
            painter.circle_stroke(center, r * 0.58, Stroke::new(stroke.width * 1.15, color));
            painter.circle_filled(center, r * 0.18, color);
        }
        Icon::Chart => {
            let base_y = center.y + r * 0.85;
            painter.line_segment(
                [center + vec2(-r, r * 0.85), center + vec2(r, r * 0.85)],
                Stroke::new(stroke.width * 0.8, color),
            );
            for (index, height) in [0.62f32, 1.0f32, 1.42f32].iter().enumerate() {
                let x = center.x + (index as f32 - 1.0) * r * 0.62;
                let bar = Rect::from_min_max(
                    pos2(x - r * 0.18, base_y - height * r * 0.86),
                    pos2(x + r * 0.18, base_y),
                );
                painter.rect_filled(bar, CornerRadius::same(2), color);
            }
        }
        Icon::Exit => {
            line(vec![
                center + vec2(-r * 0.85, -r * 0.9),
                center + vec2(-r * 0.1, -r * 0.9),
            ]);
            line(vec![
                center + vec2(-r * 0.85, -r * 0.9),
                center + vec2(-r * 0.85, r * 0.9),
                center + vec2(-r * 0.1, r * 0.9),
            ]);
            line(vec![
                center + vec2(-r * 0.15, 0.0),
                center + vec2(r * 0.9, 0.0),
            ]);
            line(vec![
                center + vec2(r * 0.42, -r * 0.45),
                center + vec2(r * 0.9, 0.0),
                center + vec2(r * 0.42, r * 0.45),
            ]);
        }
        Icon::Back => {
            line(vec![
                center + vec2(r * 0.85, 0.0),
                center + vec2(-r * 0.85, 0.0),
            ]);
            line(vec![
                center + vec2(-r * 0.3, -r * 0.55),
                center + vec2(-r * 0.85, 0.0),
                center + vec2(-r * 0.3, r * 0.55),
            ]);
        }
        Icon::Close => {
            line(vec![
                center + vec2(-r * 0.7, -r * 0.7),
                center + vec2(r * 0.7, r * 0.7),
            ]);
            line(vec![
                center + vec2(r * 0.7, -r * 0.7),
                center + vec2(-r * 0.7, r * 0.7),
            ]);
        }
        Icon::Save => {
            let body = Rect::from_center_size(center, Vec2::splat(r * 1.6));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            let notch = Rect::from_min_max(
                pos2(center.x - r * 0.45, center.y - r * 0.8),
                pos2(center.x + r * 0.45, center.y - r * 0.28),
            );
            painter.rect_filled(notch, CornerRadius::same(1), color);
            let label = Rect::from_min_max(
                pos2(center.x - r * 0.45, center.y + r * 0.12),
                pos2(center.x + r * 0.45, center.y + r * 0.8),
            );
            painter.rect_filled(label, CornerRadius::same(1), color);
        }
        Icon::Trash => {
            line(vec![
                center + vec2(-r * 0.9, -r * 0.58),
                center + vec2(r * 0.9, -r * 0.58),
            ]);
            line(vec![
                center + vec2(-r * 0.32, -r * 0.58),
                center + vec2(-r * 0.26, -r * 0.9),
                center + vec2(r * 0.26, -r * 0.9),
                center + vec2(r * 0.32, -r * 0.58),
            ]);
            line(vec![
                center + vec2(-r * 0.62, -r * 0.42),
                center + vec2(-r * 0.48, r * 0.88),
                center + vec2(r * 0.48, r * 0.88),
                center + vec2(r * 0.62, -r * 0.42),
            ]);
            painter.line_segment(
                [
                    center + vec2(-r * 0.18, -r * 0.18),
                    center + vec2(-r * 0.12, r * 0.58),
                ],
                Stroke::new(stroke.width * 0.75, color),
            );
            painter.line_segment(
                [
                    center + vec2(r * 0.18, -r * 0.18),
                    center + vec2(r * 0.12, r * 0.58),
                ],
                Stroke::new(stroke.width * 0.75, color),
            );
        }
        Icon::Check => {
            line(vec![
                center + vec2(-r * 0.82, 0.02 * r),
                center + vec2(-r * 0.18, r * 0.62),
                center + vec2(r * 0.88, -r * 0.62),
            ]);
        }
        Icon::Lock => {
            let body = Rect::from_min_max(
                pos2(center.x - r * 0.76, center.y - r * 0.1),
                pos2(center.x + r * 0.76, center.y + r * 0.92),
            );
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
            line(vec![
                center + vec2(-r * 0.48, -r * 0.12),
                center + vec2(-r * 0.48, -r * 0.5),
                center + vec2(-r * 0.28, -r * 0.86),
                center + vec2(r * 0.28, -r * 0.86),
                center + vec2(r * 0.48, -r * 0.5),
                center + vec2(r * 0.48, -r * 0.12),
            ]);
            painter.circle_filled(center + vec2(0.0, r * 0.34), r * 0.16, color);
        }
        Icon::Craft => {
            // Marteau de forgeron : manche en diagonale et tête perpendiculaire.
            painter.line_segment(
                [
                    center + vec2(-r * 0.7, r * 0.82),
                    center + vec2(r * 0.22, -r * 0.24),
                ],
                Stroke::new(stroke.width * 1.2, color),
            );
            painter.line_segment(
                [
                    center + vec2(-r * 0.12, -r * 0.92),
                    center + vec2(r * 0.9, -r * 0.06),
                ],
                Stroke::new(stroke.width * 2.1, color),
            );
        }
        Icon::Chest => {
            let body =
                Rect::from_center_size(center + vec2(0.0, r * 0.08), vec2(r * 1.7, r * 1.25));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment(
                [
                    center + vec2(-r * 0.85, -r * 0.22),
                    center + vec2(r * 0.85, -r * 0.22),
                ],
                Stroke::new(stroke.width, color),
            );
            painter.rect_filled(
                Rect::from_center_size(center + vec2(0.0, r * 0.16), Vec2::splat(r * 0.34)),
                CornerRadius::same(1),
                color,
            );
        }
        Icon::Sparkle => {
            paint_sparkle(painter, center, r * 1.05, color);
        }
        Icon::Search => {
            painter.circle_stroke(center + vec2(-r * 0.18, -r * 0.18), r * 0.58, stroke);
            painter.line_segment(
                [
                    center + vec2(r * 0.26, r * 0.26),
                    center + vec2(r * 0.86, r * 0.86),
                ],
                Stroke::new(stroke.width * 1.25, color),
            );
        }
        Icon::Info => {
            painter.circle_stroke(center, r * 0.9, stroke);
            painter.circle_filled(center + vec2(0.0, -r * 0.46), stroke.width * 0.62, color);
            painter.line_segment(
                [center + vec2(0.0, -r * 0.08), center + vec2(0.0, r * 0.58)],
                Stroke::new(stroke.width * 1.05, color),
            );
        }
        Icon::Refresh => {
            // Arc circulaire dessiné en segments, avec pointe de flèche.
            let mut points = Vec::new();
            for step in 0..=14 {
                let angle = -0.6 + step as f32 / 14.0 * TAU * 0.82;
                points.push(center + vec2(angle.cos(), angle.sin()) * r * 0.75);
            }
            painter.add(Shape::line(points.clone(), stroke));
            let tip = points[points.len() - 1];
            line(vec![
                tip + vec2(-r * 0.45, r * 0.05),
                tip,
                tip + vec2(-r * 0.05, -r * 0.48),
            ]);
        }
    }
}

// ---------------------------------------------------------------------------
// Boutons et contrôles personnalisés
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ButtonKind {
    /// Bouton de pierre du menu principal (icône grise).
    Stone,
    /// Bouton de pierre avec icône violette : action « Jouer » du menu.
    StoneAccent,
    /// Action principale de navigation : dégradé violet.
    Primary,
    /// Action de jeu (fabriquer, réapparaître, confirmer) : dégradé or.
    Gold,
    /// Action destructrice : dégradé rouge.
    Danger,
    /// Bouton discret, contour seulement.
    Ghost,
}

#[derive(Clone, Copy)]
struct ButtonPalette {
    top: Color32,
    bottom: Color32,
    border: Color32,
    text: Color32,
    icon: Color32,
    glow: Color32,
}

fn button_palette(kind: ButtonKind, hovered: bool, pressed: bool) -> ButtonPalette {
    let lift = if pressed { -0.06 } else { 0.0 };
    let base = match kind {
        ButtonKind::Stone | ButtonKind::StoneAccent => ButtonPalette {
            top: Color32::from_rgb(96, 101, 124),
            bottom: Color32::from_rgb(58, 62, 82),
            border: Color32::from_rgb(24, 27, 40),
            text: Color32::from_rgb(245, 246, 252),
            icon: if kind == ButtonKind::StoneAccent {
                PURPLE_BRIGHT
            } else {
                Color32::from_rgb(208, 214, 230)
            },
            glow: PURPLE,
        },
        ButtonKind::Primary => ButtonPalette {
            top: Color32::from_rgb(168, 122, 255),
            bottom: Color32::from_rgb(104, 62, 206),
            border: Color32::from_rgb(224, 198, 255),
            text: Color32::from_rgb(255, 255, 255),
            icon: Color32::from_rgb(255, 255, 255),
            glow: PURPLE_BRIGHT,
        },
        ButtonKind::Gold => ButtonPalette {
            top: Color32::from_rgb(255, 216, 132),
            bottom: Color32::from_rgb(214, 154, 66),
            border: Color32::from_rgb(255, 238, 190),
            text: Color32::from_rgb(44, 28, 10),
            icon: Color32::from_rgb(44, 28, 10),
            glow: GOLD_BRIGHT,
        },
        ButtonKind::Danger => ButtonPalette {
            top: Color32::from_rgb(206, 92, 86),
            bottom: Color32::from_rgb(132, 46, 50),
            border: Color32::from_rgb(255, 164, 150),
            text: Color32::from_rgb(255, 242, 236),
            icon: Color32::from_rgb(255, 224, 214),
            glow: DANGER,
        },
        ButtonKind::Ghost => ButtonPalette {
            top: Color32::from_rgba_unmultiplied(34, 39, 64, 220),
            bottom: Color32::from_rgba_unmultiplied(22, 26, 46, 220),
            border: Color32::from_rgb(64, 72, 108),
            text: TEXT_DIM,
            icon: TEXT_DIM,
            glow: PURPLE,
        },
    };
    let _ = lift;
    if hovered && !pressed {
        ButtonPalette {
            top: lerp_color(base.top, Color32::WHITE, 0.14),
            bottom: lerp_color(base.bottom, base.glow, 0.22),
            border: lerp_color(base.border, base.glow, 0.75),
            text: base.text,
            icon: if matches!(kind, ButtonKind::Stone | ButtonKind::Ghost) {
                Color32::from_rgb(255, 255, 255)
            } else {
                base.icon
            },
            glow: base.glow,
        }
    } else if pressed {
        ButtonPalette {
            top: lerp_color(base.top, Color32::BLACK, 0.14),
            bottom: lerp_color(base.bottom, Color32::BLACK, 0.18),
            border: base.border,
            text: base.text,
            icon: base.icon,
            glow: base.glow,
        }
    } else {
        base
    }
}

/// Bouton dessiné à la main : relief, ombre, animation au survol et icône optionnelle.
pub(super) fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<Icon>,
    width: f32,
    height: f32,
    kind: ButtonKind,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), hovered, 0.12);
    let press_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("press"), pressed, 0.06);
    let lift = hover_t * 2.0 - press_t * 1.5;
    let draw_rect = rect.translate(vec2(0.0, -lift));
    let radius = (height * 0.22).clamp(7.0, 12.0) as u8;
    let painter = ui.painter();

    if !enabled {
        // État désactivé : pierre éteinte, sans relief ni accent.
        bevel_box(
            painter,
            rect,
            radius,
            Color32::from_rgb(41, 46, 66),
            Color32::from_rgb(31, 35, 52),
            Color32::from_rgb(50, 56, 80),
            1.0,
        );
        if let Some(icon) = icon {
            paint_icon(
                painter,
                pos2(rect.left() + height * 0.5, rect.center().y),
                height * 0.42,
                icon,
                Color32::from_rgb(91, 99, 126),
            );
        }
        paint_bold_text(
            painter,
            rect.center(),
            label,
            (height * 0.37).clamp(13.0, 19.5),
            Color32::from_rgb(104, 112, 139),
            0.5,
        );
        return response;
    }

    // Ombre portée.
    painter.rect_filled(
        rect.translate(vec2(0.0, 3.0 + hover_t * 1.5)),
        CornerRadius::same(radius),
        Color32::from_rgba_unmultiplied(3, 4, 10, 120),
    );
    // Halo coloré au survol.
    if hover_t > 0.01 {
        paint_glow(
            painter,
            draw_rect.center(),
            draw_rect.width().max(draw_rect.height()) * 0.62,
            button_palette(kind, true, false).glow,
            55.0 * hover_t,
        );
    }
    let palette = button_palette(kind, hovered, pressed);
    bevel_box(
        painter,
        draw_rect,
        radius,
        palette.top,
        palette.bottom,
        palette.border,
        if hover_t > 0.2 { 1.8 } else { 1.2 },
    );
    if matches!(kind, ButtonKind::Stone | ButtonKind::StoneAccent) {
        // Fin liseré violet à gauche pour rappeler la gemme du menu.
        let accent = Rect::from_min_max(
            pos2(draw_rect.left() + 1.0, draw_rect.top() + radius as f32),
            pos2(draw_rect.left() + 4.0, draw_rect.bottom() - radius as f32),
        );
        painter.rect_filled(
            accent,
            CornerRadius::same(2),
            with_alpha(
                lerp_color(PURPLE, PURPLE_BRIGHT, hover_t),
                (110.0 + 120.0 * hover_t) as u8,
            ),
        );
    }
    let icon_size = height * 0.42;
    if let Some(icon) = icon {
        paint_icon(
            painter,
            pos2(draw_rect.left() + height * 0.58, draw_rect.center().y),
            icon_size,
            icon,
            palette.icon,
        );
    }
    // Léger décalage du texte vers la droite quand il y a une icône : le bloc
    // icône + texte reste optiquement centré, comme dans le menu de référence.
    let text_center = if icon.is_some() {
        draw_rect.center() + vec2(icon_size * 0.42, 0.0)
    } else {
        draw_rect.center()
    };
    // Ombre courte sous le texte pour le relief, puis texte légèrement gras.
    let text_size = (height * 0.37).clamp(13.0, 19.5);
    let weight = if kind == ButtonKind::Gold { 0.45 } else { 0.6 };
    paint_bold_text(
        painter,
        text_center + vec2(0.0, 1.4),
        label,
        text_size,
        Color32::from_rgba_unmultiplied(0, 0, 0, if kind == ButtonKind::Gold { 40 } else { 110 }),
        weight,
    );
    paint_bold_text(painter, text_center, label, text_size, palette.text, weight);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Petit bouton compact (recettes, ingrédients, actions secondaires).
pub(super) fn compact_button(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<Icon>,
    kind: ButtonKind,
    enabled: bool,
) -> Response {
    let text_w = label.chars().count() as f32 * 7.4;
    let width = (text_w + if icon.is_some() { 38.0 } else { 22.0 }).max(54.0);
    action_button(ui, label, icon, width, 30.0, kind, enabled)
}

/// Bouton pilule pour les onglets, catégories et préréglages.
pub(super) fn pill_button(ui: &mut egui::Ui, label: &str, selected: bool) -> Response {
    let width = (label.chars().count() as f32 * 7.2 + 26.0).max(48.0);
    let height = 30.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    let selected_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("sel"), selected, 0.16);
    let painter = ui.painter();
    let fill = if selected {
        lerp_color(
            Color32::from_rgb(77, 52, 138),
            Color32::from_rgb(104, 70, 186),
            hover_t,
        )
    } else {
        lerp_color(
            Color32::from_rgb(25, 30, 50),
            BG_CARD_HOVER,
            hover_t.max(selected_t * 0.4),
        )
    };
    let border = if selected {
        PURPLE_BRIGHT
    } else {
        lerp_color(BORDER_SOFT, PURPLE, hover_t * 0.8)
    };
    painter.rect_filled(rect, CornerRadius::same(15), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(15),
        Stroke::new(if selected { 1.5 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        if selected { TEXT } else { TEXT_DIM },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Pastille de texte (badge) dessinée dans l'interface.
pub(super) fn badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let size = vec2(galley.size().x + 18.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, with_alpha(fg, 120)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.5),
        fg,
    );
    response
}

/// Dégradé + image d'un objet de l'inventaire.
pub(super) fn draw_item_icon(painter: &Painter, atlas: TextureId, item: ItemId, rect: Rect) {
    painter.image(
        atlas,
        rect,
        atlas_tile_uv(item.icon_tile()),
        Color32::from_rgb(255, 255, 255),
    );
}

/// Coordonnées UV d'une tuile dans l'atlas.
pub(crate) fn atlas_tile_uv(tile_index: u8) -> Rect {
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

/// Formate une heure (0..24) en `HH:MM`.
pub(super) fn format_hour(hour: f32) -> String {
    let total_minutes = ((hour.rem_euclid(24.0)) * 60.0).round() as u32 % (24 * 60);
    format!("{:02}:{:02}", total_minutes / 60, total_minutes % 60)
}

/// Période de la journée en français pour une heure donnée.
pub(super) fn period_label(hour: f32) -> &'static str {
    match hour.rem_euclid(24.0) {
        h if h < 5.0 => "Nuit",
        h if h < 8.0 => "Aube",
        h if h < 12.0 => "Matin",
        h if h < 17.5 => "Après-midi",
        h if h < 20.5 => "Crépuscule",
        _ => "Nuit",
    }
}
