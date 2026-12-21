//! Configuration du moteur et du jeu (`aube_config.toml`).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::error::{EngineError, Result};

/// Nom du fichier de configuration par défaut (dossier courant).
pub const CONFIG_FILE_NAME: &str = "aube_config.toml";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "Astralith".to_string(),
            width: 1280,
            height: 720,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GraphicsConfig {
    /// Synchronisation verticale (Fifo). Désactivée : pas de limite de trame.
    pub vsync: bool,
    /// Rayon de chargement des chunks (en chunks), borné à 2..=16.
    pub render_distance: u32,
    /// Champ de vision vertical en degrés.
    pub fov_degrees: f32,
}

impl Default for GraphicsConfig {
    fn default() -> Self {
        Self {
            vsync: true,
            render_distance: 6,
            fov_degrees: 70.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ControlsConfig {
    /// Sensibilité de la souris (radians par pixel).
    pub mouse_sensitivity: f32,
}

impl Default for ControlsConfig {
    fn default() -> Self {
        Self {
            mouse_sensitivity: 0.0026,
        }
    }
}

/// Configuration complète, chargée depuis `aube_config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct GameConfig {
    pub window: WindowConfig,
    pub graphics: GraphicsConfig,
    pub controls: ControlsConfig,
}

impl GameConfig {
    /// Charge la configuration ; si le fichier est absent, renvoie les valeurs par défaut.
    pub fn load_or_default(path: &Path) -> Self {
        match Self::load(path) {
            Ok(config) => config,
            Err(EngineError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                Self::default()
            }
            Err(err) => {
                log::warn!("configuration illisible ({err}) : valeurs par défaut utilisées");
                Self::default()
            }
        }
    }

    /// Charge et valide un fichier de configuration.
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut config: Self =
            toml::from_str(&text).map_err(|err| EngineError::Config(err.to_string()))?;
        config.sanitize();
        Ok(config)
    }

    /// Écrit la configuration sur disque.
    pub fn save(&self, path: &Path) -> Result<()> {
        let text =
            toml::to_string_pretty(self).map_err(|err| EngineError::Config(err.to_string()))?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, text)?;
        Ok(())
    }

    /// Borne les valeurs pour éviter les réglages absurdes.
    pub fn sanitize(&mut self) {
        self.window.width = self.window.width.clamp(640, 7680);
        self.window.height = self.window.height.clamp(360, 4320);
        if self.window.title.trim().is_empty() {
            self.window.title = WindowConfig::default().title;
        }
        self.graphics.render_distance = self.graphics.render_distance.clamp(2, 16);
        self.graphics.fov_degrees = self.graphics.fov_degrees.clamp(40.0, 110.0);
        self.controls.mouse_sensitivity = self.controls.mouse_sensitivity.clamp(0.0005, 0.02);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trip_through_toml() {
        let config = GameConfig::default();
        let text = toml::to_string_pretty(&config).unwrap();
        let parsed: GameConfig = toml::from_str(&text).unwrap();
        assert_eq!(config, parsed);
        assert_eq!(parsed.window.width, 1280);
        assert_eq!(parsed.graphics.render_distance, 6);
    }

    #[test]
    fn sanitize_clamps_extreme_values() {
        let mut config = GameConfig::default();
        config.window.width = 10;
        config.graphics.render_distance = 999;
        config.graphics.fov_degrees = 500.0;
        config.controls.mouse_sensitivity = 10.0;
        config.sanitize();
        assert_eq!(config.window.width, 640);
        assert_eq!(config.graphics.render_distance, 16);
        assert_eq!(config.graphics.fov_degrees, 110.0);
        assert_eq!(config.controls.mouse_sensitivity, 0.02);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let parsed: GameConfig = toml::from_str("[graphics]\nrender_distance = 8\n").unwrap();
        assert_eq!(parsed.graphics.render_distance, 8);
        assert_eq!(parsed.window.width, 1280);
        assert!(parsed.graphics.vsync);
    }
}
