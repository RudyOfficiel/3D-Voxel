//! Gameplay : créatures, modèles associés et persistance d'une partie.

pub mod creature;
pub mod model;
pub mod save_game;

pub use creature::Creatures;
pub use model::build_creature_mesh;
pub use save_game::{load_game, save_game};
