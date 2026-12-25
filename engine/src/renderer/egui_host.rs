//! Intégration d'egui : entrées winit, cycle de trame et tessellation.

use winit::event::WindowEvent;
use winit::window::Window;

/// Trame d'interface prête à être dessinée par le renderer.
pub struct UiFrame {
    pub paint_jobs: Vec<egui::ClippedPrimitive>,
    pub textures_delta: egui::TexturesDelta,
    pub screen: egui_wgpu::ScreenDescriptor,
}

/// Hôte egui : possède le contexte, l'état winit et le renderer wgpu.
pub struct EguiHost {
    ctx: egui::Context,
    state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
}

impl EguiHost {
    pub fn new(window: &Window, device: &wgpu::Device, color_format: wgpu::TextureFormat) -> Self {
        let ctx = egui::Context::default();
        ctx.set_visuals(astralith_visuals());
        ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            style.spacing.button_padding = egui::vec2(10.0, 5.0);
            style.spacing.interact_size.y = 26.0;
            style.spacing.slider_rail_height = 7.0;
        });

        let max_texture_side = Some(device.limits().max_texture_dimension_2d as usize);
        let state = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            window.theme(),
            max_texture_side,
        );
        let renderer = egui_wgpu::Renderer::new(
            device,
            color_format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None,
                ..Default::default()
            },
        );
        Self {
            ctx,
            state,
            renderer,
        }
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    /// Transmet un événement fenêtre à egui ; `consumed` indique qu'egui s'en est servi.
    pub fn on_window_event(
        &mut self,
        window: &Window,
        event: &WindowEvent,
    ) -> egui_winit::EventResponse {
        self.state.on_window_event(window, event)
    }

    /// Enregistre une texture GPU (format `Rgba8Unorm` ou sRGB) pour l'afficher dans l'interface.
    pub fn register_texture(
        &mut self,
        device: &wgpu::Device,
        view: &wgpu::TextureView,
        filter: wgpu::FilterMode,
    ) -> egui::TextureId {
        self.renderer.register_native_texture(device, view, filter)
    }

    /// Exécute une trame d'interface : construit l'UI avec `build_ui` et renvoie la trame tessellée.
    pub fn run(&mut self, window: &Window, build_ui: impl FnMut(&egui::Context)) -> UiFrame {
        let raw_input = self.state.take_egui_input(window);
        let full_output = self.ctx.run_pass(raw_input, build_ui);
        self.state
            .handle_platform_output(window, full_output.platform_output);
        let paint_jobs = self
            .ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        let size = window.inner_size();
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [size.width.max(1), size.height.max(1)],
            pixels_per_point: full_output.pixels_per_point,
        };
        UiFrame {
            paint_jobs,
            textures_delta: full_output.textures_delta,
            screen,
        }
    }

    /// Vrai si egui utilise actuellement le pointeur (fenêtre, bouton, glissement).
    #[allow(dead_code)]
    pub fn wants_pointer(&self) -> bool {
        self.ctx.egui_wants_pointer_input()
    }

    /// Vrai si egui utilise actuellement le clavier (champ de saisie actif).
    pub fn wants_keyboard(&self) -> bool {
        self.ctx.egui_wants_keyboard_input()
    }
}

/// Apparence sombre d'Astralith : nuit profonde, violet astral et or chaud.
///
/// Les widgets egui standard (curseurs, champs de texte, cases, barres de défilement)
/// reprennent ainsi la palette des écrans dessinés à la main.
fn astralith_visuals() -> egui::Visuals {
    use egui::{Color32, CornerRadius, Stroke};

    let deep = Color32::from_rgb(8, 10, 20);
    let panel = Color32::from_rgb(14, 17, 31);
    let card = Color32::from_rgb(23, 27, 46);
    let border = Color32::from_rgb(58, 65, 98);
    let purple = Color32::from_rgb(166, 118, 255);
    let purple_bright = Color32::from_rgb(208, 176, 255);
    let text = Color32::from_rgb(236, 239, 248);

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(text);
    visuals.panel_fill = panel;
    visuals.window_fill = panel;
    visuals.window_stroke = Stroke::new(1.0, border);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.faint_bg_color = Color32::from_rgb(18, 22, 40);
    visuals.extreme_bg_color = deep;
    visuals.text_edit_bg_color = Some(deep);
    visuals.hyperlink_color = purple_bright;
    visuals.warn_fg_color = Color32::from_rgb(242, 196, 104);
    visuals.error_fg_color = Color32::from_rgb(238, 108, 98);
    visuals.selection = egui::style::Selection {
        bg_fill: Color32::from_rgba_unmultiplied(166, 118, 255, 130),
        stroke: Stroke::new(1.0, purple_bright),
    };
    visuals.slider_trailing_fill = true;

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = panel;
    widgets.noninteractive.weak_bg_fill = panel;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(184, 192, 216));
    widgets.noninteractive.corner_radius = CornerRadius::same(6);

    widgets.inactive.bg_fill = card;
    widgets.inactive.weak_bg_fill = card;
    widgets.inactive.bg_stroke = Stroke::new(1.0, border);
    widgets.inactive.fg_stroke = Stroke::new(1.0, text);
    widgets.inactive.corner_radius = CornerRadius::same(7);

    widgets.hovered.bg_fill = Color32::from_rgb(44, 38, 78);
    widgets.hovered.weak_bg_fill = Color32::from_rgb(44, 38, 78);
    widgets.hovered.bg_stroke = Stroke::new(1.4, purple_bright);
    widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    widgets.hovered.corner_radius = CornerRadius::same(7);
    widgets.hovered.expansion = 0.0;

    widgets.active.bg_fill = Color32::from_rgb(78, 54, 148);
    widgets.active.weak_bg_fill = Color32::from_rgb(78, 54, 148);
    widgets.active.bg_stroke = Stroke::new(1.6, purple);
    widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    widgets.active.corner_radius = CornerRadius::same(7);
    widgets.active.expansion = 0.0;

    widgets.open.bg_fill = card;
    widgets.open.weak_bg_fill = card;
    widgets.open.bg_stroke = Stroke::new(1.0, purple);
    widgets.open.fg_stroke = Stroke::new(1.0, text);
    widgets.open.corner_radius = CornerRadius::same(7);
    widgets.open.expansion = 0.0;

    visuals
}
