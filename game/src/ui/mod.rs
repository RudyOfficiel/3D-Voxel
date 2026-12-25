//! Interface du jeu (egui) : menus, HUD, établi, coffre, pause, chargement et mort.
//!
//! Le module est découpé en trois parties :
//! - [`theme`] : palette, logo animé, icônes et boutons personnalisés ;
//! - [`menus`] : écrans hors partie et chargement ;
//! - [`ingame`] : HUD, inventaire / établi, coffre et panneau F3.

mod ingame;
mod menus;
#[cfg(test)]
mod tests;
mod theme;

use astral_engine::core::config::{GameConfig, MAX_RENDER_DISTANCE, MIN_RENDER_DISTANCE};

pub use ingame::{
    DebugInfo, HudInfo, WorkshopState, chest_window, debug_overlay, hud, inventory_window,
};
pub use menus::{
    death_screen, loading_screen, main_menu, new_world_screen, pause_menu, settings_screen,
    statistics_screen, worlds_menu,
};

/// Actions demandées depuis le menu principal.
#[derive(Debug, Default)]
pub struct MenuAction {
    pub open_worlds: bool,
    pub new_world: bool,
    pub open_settings: bool,
    pub open_statistics: bool,
    pub quit: bool,
}

/// Actions demandées depuis le menu de sélection des mondes.
#[derive(Debug, Default)]
pub struct WorldsAction {
    pub load: Option<String>,
    pub delete: Option<String>,
    pub new_world: bool,
    pub back: bool,
}

/// Actions demandées depuis l'écran des paramètres.
#[derive(Debug, Default)]
pub struct SettingsAction {
    pub back: bool,
    /// Vrai si au moins un réglage a changé pendant la passe.
    pub changed: bool,
}

/// Actions demandées depuis l'écran de création de monde.
#[derive(Debug, Default)]
pub struct NewWorldAction {
    pub create: Option<WorldSetup>,
    /// Vrai si le joueur demande une nouvelle graine aléatoire.
    pub reroll: bool,
    pub back: bool,
}

/// Actions demandées depuis l'écran de statistiques.
#[derive(Debug, Default)]
pub struct StatisticsAction {
    pub back: bool,
}

/// Actions demandées depuis le menu pause.
#[derive(Debug, Default)]
pub struct PauseAction {
    pub resume: bool,
    pub save: bool,
    pub settings: bool,
    pub quit_to_menu: bool,
    pub quit_game: bool,
}

/// Actions demandées depuis l'écran inventaire / établi.
#[derive(Debug, Default)]
pub struct InventoryAction {
    pub craft: Option<usize>,
    /// Nombre de fabrications enchaînées (0 ou 1 = une seule).
    pub amount: u32,
    pub close: bool,
}

/// Actions demandées depuis l'interface d'un coffre.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChestAction {
    /// Case du coffre cliquée : déplacer sa pile vers l'inventaire.
    pub take_from_chest: Option<usize>,
    /// Case de l'inventaire cliquée : déplacer sa pile vers le coffre.
    pub put_in_chest: Option<usize>,
    pub take_all: bool,
    pub close: bool,
}

/// Actions demandées depuis l'écran de mort.
#[derive(Debug, Default)]
pub struct DeathAction {
    pub respawn: bool,
}

/// Réglages choisis avant la création d'un monde.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldCreation {
    pub name: String,
    /// Vrai si le joueur a saisi son propre nom (la graine ne l'écrase plus).
    pub name_custom: bool,
    pub seed_text: String,
    pub start_hour: f32,
    pub day_length_seconds: f32,
    pub render_distance: u32,
}

/// Paramètres validés d'un nouveau monde, transmis à l'application.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldSetup {
    pub name: String,
    pub seed: u64,
    pub start_hour: f32,
    pub day_length_seconds: f32,
    pub render_distance: u32,
}

impl WorldCreation {
    /// Valeurs initiales d'un nouveau monde : graine tirée, nom suggéré et réglages
    /// repris de la configuration courante.
    pub fn fresh(seed: u64, config: &GameConfig) -> Self {
        Self {
            name: format!("Astralith {seed}"),
            name_custom: false,
            seed_text: seed.to_string(),
            start_hour: config.world.start_hour,
            day_length_seconds: config.world.day_length_seconds.clamp(60.0, 3600.0),
            render_distance: config
                .graphics
                .render_distance
                .clamp(MIN_RENDER_DISTANCE, MAX_RENDER_DISTANCE),
        }
    }

    /// Tire une nouvelle graine ; le nom suggéré suit tant que le joueur ne l'a pas modifié.
    pub fn reroll(&mut self, seed: u64) {
        self.seed_text = seed.to_string();
        if !self.name_custom {
            self.name = format!("Astralith {seed}");
        }
    }

    /// Graine saisie, ou `None` si le texte n'est pas un entier non signé valide.
    pub fn seed(&self) -> Option<u64> {
        self.seed_text.trim().parse::<u64>().ok()
    }

    /// Valide les réglages et renvoie le monde prêt à créer, ou `None` si un champ est invalide.
    pub fn setup(&self) -> Option<WorldSetup> {
        let name = self.name.trim();
        let length = name.chars().count();
        if name.is_empty() || length > 32 {
            return None;
        }
        let seed = self.seed()?;
        let start_hour = if self.start_hour.is_finite() {
            self.start_hour.rem_euclid(24.0)
        } else {
            8.0
        };
        let day_length_seconds = if self.day_length_seconds.is_finite() {
            self.day_length_seconds.clamp(60.0, 3600.0)
        } else {
            900.0
        };
        let render_distance = self
            .render_distance
            .clamp(MIN_RENDER_DISTANCE, MAX_RENDER_DISTANCE);
        Some(WorldSetup {
            name: name.to_string(),
            seed,
            start_hour,
            day_length_seconds,
            render_distance,
        })
    }
}
