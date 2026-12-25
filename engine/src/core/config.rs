//! Configuration du moteur et du jeu (`astral_config.toml`).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::error::{EngineError, Result};
use crate::world::day_night::{DEFAULT_DAY_LENGTH, DEFAULT_START_HOUR, WorldClock};

/// Nom du fichier de configuration par défaut (dossier courant).
pub const CONFIG_FILE_NAME: &str = "astral_config.toml";
/// Ancien nom du fichier de configuration (v0.1 à v0.4.0), repris automatiquement.
pub const LEGACY_CONFIG_FILE_NAME: &str = "aube_config.toml";
/// Distance de rendu minimale, en chunks.
pub const MIN_RENDER_DISTANCE: u32 = 2;
/// Distance de rendu maximale, en chunks (v0.4.0).
pub const MAX_RENDER_DISTANCE: u32 = 32;
/// À partir de cette distance, un avertissement de performance s'affiche.
pub const RENDER_DISTANCE_WARNING_FROM: u32 = 17;
/// Texte de l'avertissement affiché pour une grande distance de rendu.
pub const RENDER_DISTANCE_WARNING: &str = "Nécessite un ordinateur costaud";

/// Avertissement à afficher pour une distance de rendu, s'il y a lieu.
pub fn render_distance_warning(distance: u32) -> Option<&'static str> {
    (distance >= RENDER_DISTANCE_WARNING_FROM).then_some(RENDER_DISTANCE_WARNING)
}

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
    /// Rayon de chargement des chunks (en chunks), borné à 2..=32.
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

/// Réglages audio : volumes par catégorie (0..=1) et coupure de chaque catégorie.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AudioConfig {
    /// Volume général, appliqué à toutes les catégories.
    pub master: f32,
    /// Volume des musiques.
    pub music: f32,
    /// Volume des effets sonores (pas, minage, pose, créatures…).
    pub sfx: f32,
    /// Volume des ambiances (forêt, vent, nuit).
    pub ambient: f32,
    pub master_muted: bool,
    pub music_muted: bool,
    pub sfx_muted: bool,
    pub ambient_muted: bool,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            master: 0.8,
            music: 0.6,
            sfx: 0.8,
            ambient: 0.7,
            master_muted: false,
            music_muted: false,
            sfx_muted: false,
            ambient_muted: false,
        }
    }
}

/// Cycle jour/nuit du monde.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorldConfig {
    /// Durée d'une journée complète en secondes réelles (bornée à 60..=7200).
    pub day_length_seconds: f32,
    /// Heure de départ d'un nouveau monde (0..24).
    pub start_hour: f32,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            day_length_seconds: DEFAULT_DAY_LENGTH,
            start_hour: DEFAULT_START_HOUR,
        }
    }
}

/// Configuration complète, chargée depuis `astral_config.toml` (ou son ancien nom
/// `aube_config.toml`, repris automatiquement).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct GameConfig {
    pub window: WindowConfig,
    pub graphics: GraphicsConfig,
    pub audio: AudioConfig,
    pub world: WorldConfig,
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
                // Reprise de l'ancien fichier `aube_config.toml` lors du renommage en Astral.
                if path.file_name() == Some(std::ffi::OsStr::new(CONFIG_FILE_NAME)) {
                    let legacy = path.with_file_name(LEGACY_CONFIG_FILE_NAME);
                    if legacy.exists() {
                        match Self::load(&legacy) {
                            Ok(config) => {
                                if let Err(err) = config.save(path) {
                                    log::warn!("migration de la configuration impossible ({err})");
                                } else {
                                    log::info!(
                                        "configuration reprise depuis {} vers {}",
                                        legacy.display(),
                                        path.display()
                                    );
                                }
                                return config;
                            }
                            Err(err) => log::warn!(
                                "ancienne configuration illisible ({err}) : valeurs par défaut utilisées"
                            ),
                        }
                    }
                }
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
        self.graphics.render_distance = self
            .graphics
            .render_distance
            .clamp(MIN_RENDER_DISTANCE, MAX_RENDER_DISTANCE);
        self.graphics.fov_degrees = self.graphics.fov_degrees.clamp(40.0, 110.0);
        let audio_default = AudioConfig::default();
        self.audio.master = sanitize_volume(self.audio.master, audio_default.master);
        self.audio.music = sanitize_volume(self.audio.music, audio_default.music);
        self.audio.sfx = sanitize_volume(self.audio.sfx, audio_default.sfx);
        self.audio.ambient = sanitize_volume(self.audio.ambient, audio_default.ambient);
        let clock = WorldClock::new(self.world.start_hour, self.world.day_length_seconds);
        self.world.start_hour = clock.hour();
        self.world.day_length_seconds = clock.day_length();
        self.controls.mouse_sensitivity = self.controls.mouse_sensitivity.clamp(0.0005, 0.02);
    }
}

/// Borne un volume dans `0..=1` ; une valeur non finie revient à la valeur par défaut.
fn sanitize_volume(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        fallback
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
        assert_eq!(config.graphics.render_distance, 32);
        assert_eq!(config.graphics.fov_degrees, 110.0);
        assert_eq!(config.controls.mouse_sensitivity, 0.02);
    }

    #[test]
    fn render_distance_accepts_up_to_32_chunks_with_a_warning() {
        let mut config = GameConfig::default();
        config.graphics.render_distance = 32;
        config.sanitize();
        assert_eq!(config.graphics.render_distance, 32);
        assert_eq!(render_distance_warning(16), None);
        assert_eq!(
            render_distance_warning(17),
            Some("Nécessite un ordinateur costaud")
        );
        assert_eq!(
            render_distance_warning(32),
            Some("Nécessite un ordinateur costaud")
        );
        config.graphics.render_distance = 1;
        config.sanitize();
        assert_eq!(config.graphics.render_distance, 2);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let parsed: GameConfig = toml::from_str("[graphics]\nrender_distance = 8\n").unwrap();
        assert_eq!(parsed.graphics.render_distance, 8);
        assert_eq!(parsed.window.width, 1280);
        assert!(parsed.graphics.vsync);
    }

    #[test]
    fn old_config_without_audio_section_gets_audio_defaults() {
        // Fichier écrit par la v0.1 : aucune section [audio].
        let parsed: GameConfig = toml::from_str(
            "[window]\nwidth = 1600\n\n[graphics]\nvsync = false\n\n[controls]\nmouse_sensitivity = 0.004\n",
        )
        .unwrap();
        assert_eq!(parsed.window.width, 1600);
        assert!(!parsed.graphics.vsync);
        assert_eq!(parsed.audio, AudioConfig::default());
    }

    #[test]
    fn old_config_without_world_section_gets_day_cycle_defaults() {
        // Fichier écrit par la v0.1.3 : aucune section [world].
        let parsed: GameConfig = toml::from_str(
            "[window]\nwidth = 1280\n\n[graphics]\nvsync = true\n\n[controls]\nmouse_sensitivity = 0.0026\n",
        )
        .unwrap();
        assert_eq!(parsed.world, WorldConfig::default());
        assert_eq!(parsed.world.day_length_seconds, 900.0);
        assert_eq!(parsed.world.start_hour, 8.0);
    }

    #[test]
    fn world_cycle_settings_are_sanitized() {
        let mut config = GameConfig::default();
        config.world.day_length_seconds = 5.0;
        config.world.start_hour = 25.0;
        config.sanitize();
        assert_eq!(config.world.day_length_seconds, 60.0);
        assert_eq!(config.world.start_hour, 1.0);

        config.world.day_length_seconds = f32::NAN;
        config.world.start_hour = f32::INFINITY;
        config.sanitize();
        assert_eq!(config.world, WorldConfig::default());

        config.world.day_length_seconds = 120.0;
        config.world.start_hour = 23.5;
        let text = toml::to_string_pretty(&config).unwrap();
        let reparsed: GameConfig = toml::from_str(&text).unwrap();
        assert_eq!(reparsed.world.day_length_seconds, 120.0);
        assert_eq!(reparsed.world.start_hour, 23.5);
    }

    #[test]
    fn audio_volumes_are_clamped_and_nan_gets_defaults() {
        let mut config = GameConfig::default();
        config.audio.master = 5.0;
        config.audio.music = -2.0;
        config.audio.sfx = f32::NAN;
        config.audio.ambient = f32::INFINITY;
        config.audio.sfx_muted = true;
        config.sanitize();
        assert_eq!(config.audio.master, 1.0);
        assert_eq!(config.audio.music, 0.0);
        assert_eq!(config.audio.sfx, AudioConfig::default().sfx);
        assert_eq!(config.audio.ambient, AudioConfig::default().ambient);
        assert!(config.audio.sfx_muted);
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
        assert!(
            path.exists(),
            "le fichier doit être créé au premier lancement"
        );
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
    fn legacy_aube_config_is_reused_and_copied_to_the_new_name() {
        let temp = TempDir::new("legacy");
        let legacy = temp.0.join(LEGACY_CONFIG_FILE_NAME);
        let path = temp.0.join(CONFIG_FILE_NAME);
        let mut old = GameConfig::default();
        old.window.width = 1600;
        old.graphics.render_distance = 10;
        old.save(&legacy).unwrap();

        let loaded = GameConfig::load_or_create(&path);
        assert_eq!(loaded.window.width, 1600);
        assert_eq!(loaded.graphics.render_distance, 10);
        assert!(
            path.exists(),
            "la configuration reprise doit être écrite sous le nouveau nom"
        );
        assert!(
            legacy.exists(),
            "l'ancien fichier est conservé sans être modifié"
        );
        assert_eq!(GameConfig::load_or_create(&path), loaded);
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
