//! Contexte GPU : instance wgpu, adaptateur, device, queue et surface de fenêtre.

use std::sync::Arc;

use winit::window::Window;

use crate::core::{EngineError, Result};

/// Ressources GPU liées à la fenêtre.
pub struct GpuContext {
    pub adapter_info: wgpu::AdapterInfo,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    instance: wgpu::Instance,
    vsync: bool,
}

impl GpuContext {
    /// Initialise wgpu pour une fenêtre : sélectionne un adaptateur compatible avec la surface,
    /// crée le device et configure la surface (format sRGB si possible).
    pub fn new(window: Arc<Window>, vsync: bool) -> Result<Self> {
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).map_err(|err| {
            EngineError::Render(format!("création de la surface impossible : {err}"))
        })?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|err| {
            EngineError::Render(format!("aucun adaptateur graphique compatible : {err}"))
        })?;

        let adapter_info = adapter.get_info();
        log::info!(
            "GPU : {} ({:?}, pilote {:?})",
            adapter_info.name,
            adapter_info.backend,
            adapter_info.driver
        );

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Aube Engine"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|err| EngineError::Render(format!("création du device impossible : {err}")))?;

        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| {
                EngineError::Render("la surface ne prend en charge aucune configuration".into())
            })?;
        let capabilities = surface.get_capabilities(&adapter);
        if let Some(srgb) = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| format.is_srgb())
        {
            config.format = srgb;
        }
        config.present_mode = if vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        config.view_formats = vec![config.format];
        surface.configure(&device, &config);

        Ok(Self {
            adapter_info,
            adapter,
            device,
            queue,
            surface,
            config,
            instance,
            vsync,
        })
    }

    /// Taille courante de la surface en pixels physiques.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Reconfigure la surface (après un redimensionnement ou une perte de surface).
    pub fn reconfigure(&self) {
        self.surface.configure(&self.device, &self.config);
    }

    /// Redimensionne la surface si la taille change réellement.
    pub fn resize(&mut self, width: u32, height: u32) -> bool {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.config.width && height == self.config.height {
            return false;
        }
        self.config.width = width;
        self.config.height = height;
        self.reconfigure();
        true
    }

    /// Résumé lisible de l'adaptateur (HUD de débogage).
    pub fn adapter_label(&self) -> String {
        format!(
            "{} ({:?})",
            self.adapter_info.name, self.adapter_info.backend
        )
    }

    /// Change le mode de présentation (VSync) à chaud.
    pub fn set_vsync(&mut self, vsync: bool) {
        if self.vsync == vsync {
            return;
        }
        self.vsync = vsync;
        self.config.present_mode = if vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        self.reconfigure();
    }

    /// Instance wgpu sous-jacente (pour les outils et tests).
    pub fn instance(&self) -> &wgpu::Instance {
        &self.instance
    }
}
