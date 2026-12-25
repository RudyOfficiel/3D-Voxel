//! # Aube Engine
//!
//! Moteur de jeu voxel modulaire, indépendant du jeu qui l'utilise :
//!
//! - [`core`] : erreurs, temps, entrées, configuration, aléatoire déterministe ;
//! - [`audio`] : mixage, volumes, fondus et lecture des sons, ambiances et musiques ;
//! - [`renderer`] : rendu wgpu (ciel, scène éclairée, entités, interface egui) ;
//! - [`voxel`] : blocs, chunks de 16×16×16, maillage avec culling et occlusion ambiante ;
//! - [`world`] : génération procédurale, streaming des chunks, modifications ;
//! - [`camera`] : caméra troisième personne avec anti-collision ;
//! - [`physics`] : collisions AABB voxel, déplacement et raycast DDA ;
//! - [`save`] : sauvegarde atomique avec CRC32 et copie de secours.
//!
//! Exemple minimal d'utilisation dans le jeu : voir la crate `aube-game`.

pub mod audio;
pub mod camera;
pub mod core;
pub mod physics;
pub mod renderer;
pub mod save;
pub mod voxel;
pub mod world;

pub use core::{EngineError, InputState, Result, Time};
