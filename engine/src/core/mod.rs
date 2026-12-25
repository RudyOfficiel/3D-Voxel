//! Noyau du moteur : erreurs, temps, entrées, configuration, aléatoire.

pub mod config;
pub mod error;
pub mod input;
pub mod perf;
pub mod rng;
pub mod time;

pub use error::{EngineError, Result};
pub use input::InputState;
pub use perf::FrameMetrics;
pub use time::Time;
