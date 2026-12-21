//! Gameplay : créatures, modèles associés et persistance d'une partie.

pub mod creature;
pub mod drops;
pub mod model;
pub mod save_game;

pub use creature::Creatures;
pub use drops::Drops;
pub use model::{build_creature_mesh, build_drop_mesh};
pub use save_game::{load_game, save_game};
