//! Chunks de 16×16×16 blocs et coordonnées de chunk.

use glam::IVec3;

use crate::voxel::block::{Block, BlockId};

/// Arête d'un chunk en blocs.
pub const CHUNK_SIZE: usize = 16;
/// Arête d'un chunk, en entier signé.
pub const CHUNK_SIZE_I: i32 = CHUNK_SIZE as i32;
/// Nombre de blocs dans un chunk.
pub const CHUNK_VOLUME: usize = CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE;

/// Position d'un chunk dans la grille du monde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl ChunkPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// Chunk contenant un bloc du monde, et coordonnées locales dans ce chunk.
    pub fn from_world(x: i32, y: i32, z: i32) -> (Self, [usize; 3]) {
        let pos = Self {
            x: x.div_euclid(CHUNK_SIZE_I),
            y: y.div_euclid(CHUNK_SIZE_I),
            z: z.div_euclid(CHUNK_SIZE_I),
        };
        let local = [
            x.rem_euclid(CHUNK_SIZE_I) as usize,
            y.rem_euclid(CHUNK_SIZE_I) as usize,
            z.rem_euclid(CHUNK_SIZE_I) as usize,
        ];
        (pos, local)
    }

    /// Coordonnées monde du coin minimal du chunk.
    pub const fn origin(self) -> IVec3 {
        IVec3::new(
            self.x * CHUNK_SIZE_I,
            self.y * CHUNK_SIZE_I,
            self.z * CHUNK_SIZE_I,
        )
    }

    /// Décalage de chunk selon un vecteur.
    pub const fn offset(self, dx: i32, dy: i32, dz: i32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.z + dz)
    }

    /// Distance horizontale au carré entre deux chunks (plan XZ).
    pub const fn horizontal_distance_sq(self, other: Self) -> i32 {
        let dx = self.x - other.x;
        let dz = self.z - other.z;
        dx * dx + dz * dz
    }
}

/// Index linéaire d'un bloc local : `x + 16·z + 256·y`.
#[inline]
pub const fn local_index(x: usize, y: usize, z: usize) -> usize {
    (y * CHUNK_SIZE + z) * CHUNK_SIZE + x
}

/// Bloc de 16×16×16.
#[derive(Clone)]
pub struct Chunk {
    blocks: Box<[BlockId; CHUNK_VOLUME]>,
    non_air: u16,
    /// Vrai si le maillage GPU doit être reconstruit.
    pub mesh_dirty: bool,
}

impl Chunk {
    /// Chunk rempli d'air.
    pub fn new() -> Self {
        Self {
            blocks: Box::new([Block::Air.id(); CHUNK_VOLUME]),
            non_air: 0,
            mesh_dirty: true,
        }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockId {
        debug_assert!(x < CHUNK_SIZE && y < CHUNK_SIZE && z < CHUNK_SIZE);
        self.blocks[local_index(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, id: BlockId) {
        debug_assert!(x < CHUNK_SIZE && y < CHUNK_SIZE && z < CHUNK_SIZE);
        let index = local_index(x, y, z);
        let previous = self.blocks[index];
        if previous == id {
            return;
        }
        if previous == Block::Air.id() {
            self.non_air = self.non_air.saturating_add(1);
        } else if id == Block::Air.id() {
            self.non_air = self.non_air.saturating_sub(1);
        }
        self.blocks[index] = id;
        self.mesh_dirty = true;
    }

    /// Vrai si le chunk ne contient que de l'air.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.non_air == 0
    }

    /// Nombre de blocs non vides.
    #[inline]
    pub fn non_air_count(&self) -> usize {
        self.non_air as usize
    }

    /// Accès direct aux blocs (pour les tests et outils).
    pub fn blocks(&self) -> &[BlockId; CHUNK_VOLUME] {
        &self.blocks
    }
}

impl Default for Chunk {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_to_chunk_handles_negative_coordinates() {
        let (pos, local) = ChunkPos::from_world(-1, -17, 16);
        assert_eq!(pos, ChunkPos::new(-1, -2, 1));
        assert_eq!(local, [15, 15, 0]);
        assert_eq!(pos.origin(), IVec3::new(-16, -32, 16));
    }

    #[test]
    fn set_get_and_counters() {
        let mut chunk = Chunk::new();
        assert!(chunk.is_empty());
        chunk.set(3, 4, 5, Block::Stone.id());
        assert_eq!(chunk.get(3, 4, 5), Block::Stone.id());
        assert_eq!(chunk.non_air_count(), 1);
        chunk.set(3, 4, 5, Block::Dirt.id());
        assert_eq!(chunk.non_air_count(), 1);
        chunk.set(3, 4, 5, Block::Air.id());
        assert!(chunk.is_empty());
    }

    #[test]
    fn local_index_is_bijective_over_volume() {
        let mut seen = vec![false; CHUNK_VOLUME];
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    let index = local_index(x, y, z);
                    assert!(!seen[index]);
                    seen[index] = true;
                }
            }
        }
        assert!(seen.into_iter().all(|v| v));
    }
}
