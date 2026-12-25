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
        ctx.set_visuals(egui::Visuals::dark());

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
    pub fn wants_pointer(&self) -> bool {
        self.ctx.egui_wants_pointer_input()
    }

    /// Vrai si egui utilise actuellement le clavier (champ de saisie actif).
    pub fn wants_keyboard(&self) -> bool {
        self.ctx.egui_wants_keyboard_input()
    }
}
