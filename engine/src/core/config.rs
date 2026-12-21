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
    /// Charge la configuration. Si le fichier est absent, écrit les valeurs par défaut dans
    /// `path` (premier lancement) puis les renvoie. Un fichier présent mais invalide ou
    /// illisible n'est jamais écrasé : les valeurs par défaut sont utilisées avec un avertissement.
    pub fn load_or_create(path: &Path) -> Self {
        match Self::load(path) {
            Ok(config) => config,
            Err(EngineError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                let config = Self::default();
                match config.save(path) {
                    Ok(()) => {
                        log::info!("configuration par défaut écrite dans {}", path.display())
                    }
                    Err(err) => log::warn!(
                        "écriture de la configuration impossible ({err}) : valeurs par défaut utilisées"
                    ),
                }
                config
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

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let unique = format!(
                "aube-config-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let path = std::env::temp_dir().join(unique);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn load_or_create_writes_defaults_on_first_launch_and_reads_values_back() {
        let temp = TempDir::new("first");
        // Fichier dans un sous-dossier absent : le dossier est créé à l'écriture.
        let path = temp.0.join("donnees").join(CONFIG_FILE_NAME);

        // Premier lancement : le fichier est écrit avec les valeurs par défaut.
        let first = GameConfig::load_or_create(&path);
        assert_eq!(first, GameConfig::default());
        assert!(path.exists(), "le fichier doit être créé au premier lancement");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("render_distance = 6"), "{text}");
        assert!(text.contains("title = \"Astralith\""), "{text}");

        // L'utilisateur modifie les valeurs dans le fichier.
        let mut edited = GameConfig::default();
        edited.window.title = "Mon titre".to_string();
        edited.window.width = 1600;
        edited.window.height = 900;
        edited.graphics.vsync = false;
        edited.graphics.render_distance = 9;
        edited.graphics.fov_degrees = 85.0;
        edited.controls.mouse_sensitivity = 0.004;
        edited.save(&path).unwrap();
        let saved_text = fs::read_to_string(&path).unwrap();

        // Lancement suivant : les valeurs du fichier sont relues telles quelles.
        let reloaded = GameConfig::load_or_create(&path);
        assert_eq!(reloaded, edited);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            saved_text,
            "un fichier existant ne doit pas être réécrit"
        );
    }

    #[test]
    fn load_or_create_does_not_overwrite_an_invalid_file() {
        let temp = TempDir::new("invalid");
        let path = temp.0.join(CONFIG_FILE_NAME);
        let broken = "ceci n'est pas = [du toml";
        fs::write(&path, broken).unwrap();
        let config = GameConfig::load_or_create(&path);
        assert_eq!(config, GameConfig::default());
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    }
}
