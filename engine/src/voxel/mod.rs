//! Système voxel : blocs, chunks de 16×16×16 et génération des maillages.

pub mod block;
pub mod chunk;
pub mod mesher;

pub use block::{Block, BlockId, Face};
pub use chunk::{CHUNK_SIZE, CHUNK_SIZE_I, CHUNK_VOLUME, Chunk, ChunkPos};
