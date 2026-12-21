//! Monde voxel : chunks chargés, streaming autour du joueur, modifications persistantes.

pub mod generator;

use std::collections::{HashMap, HashSet};

use glam::{IVec3, Vec3};

pub use generator::{
    BEACH_HEIGHT, Biome, MAX_SURFACE_HEIGHT, SPAWN_X, SPAWN_Z, WORLD_HEIGHT, WORLD_HEIGHT_CHUNKS,
    WorldGen,
};

use crate::voxel::block::{Block, BlockId, is_solid_id};
use crate::voxel::chunk::{CHUNK_SIZE, CHUNK_SIZE_I, Chunk, ChunkPos};

/// Résultat d'une passe de streaming.
#[derive(Debug, Default)]
pub struct StreamingResult {
    /// Chunks nouvellement chargés (à mailler).
    pub loaded: Vec<ChunkPos>,
    /// Chunks déchargés (maillages GPU à libérer).
    pub unloaded: Vec<ChunkPos>,
}

/// Monde voxel en mémoire.
pub struct World {
    name: String,
    generator: WorldGen,
    chunks: HashMap<ChunkPos, Chunk>,
    /// Blocs modifiés par le joueur depuis la génération (coordonnées monde).
    modifications: HashMap<IVec3, BlockId>,
    dirty_meshes: HashSet<ChunkPos>,
    chunk_radius: i32,
}

impl World {
    /// Crée un monde vide (aucun chunk chargé) ; appeler [`World::update_streaming`] ensuite.
    pub fn new(name: impl Into<String>, seed: u64, chunk_radius: i32) -> Self {
        Self {
            name: name.into(),
            generator: WorldGen::new(seed),
            chunks: HashMap::new(),
            modifications: HashMap::new(),
            dirty_meshes: HashSet::new(),
            chunk_radius: chunk_radius.clamp(2, 16),
        }
    }

    /// Crée un monde à partir d'une sauvegarde (blocs modifiés réappliqués au chargement).
    pub fn restore(
        name: impl Into<String>,
        seed: u64,
        chunk_radius: i32,
        modifications: impl IntoIterator<Item = (IVec3, BlockId)>,
    ) -> Self {
        let mut world = Self::new(name, seed, chunk_radius);
        for (pos, id) in modifications {
            world.modifications.insert(pos, id);
        }
        world
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn seed(&self) -> u64 {
        self.generator.seed()
    }

    pub fn generator(&self) -> &WorldGen {
        &self.generator
    }

    pub fn chunk_radius(&self) -> i32 {
        self.chunk_radius
    }

    pub fn modifications(&self) -> &HashMap<IVec3, BlockId> {
        &self.modifications
    }

    /// Liste plate des modifications pour la sauvegarde.
    pub fn modification_list(&self) -> Vec<(i32, i32, i32, BlockId)> {
        let mut list: Vec<(i32, i32, i32, BlockId)> = self
            .modifications
            .iter()
            .map(|(pos, id)| (pos.x, pos.y, pos.z, *id))
            .collect();
        list.sort_unstable();
        list
    }

    /// Point d'apparition : au centre de la colonne protégée, sur l'herbe.
    pub fn spawn_point(&self) -> Vec3 {
        let h = self.generator.height_at(SPAWN_X, SPAWN_Z);
        Vec3::new(SPAWN_X as f32 + 0.5, (h + 1) as f32, SPAWN_Z as f32 + 0.5)
    }

    /// Biome aux coordonnées monde données.
    pub fn biome_at(&self, x: i32, z: i32) -> Biome {
        self.generator.biome_at(x, z)
    }

    pub fn chunk(&self, pos: ChunkPos) -> Option<&Chunk> {
        self.chunks.get(&pos)
    }

    pub fn loaded_chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_chunk_loaded(&self, pos: ChunkPos) -> bool {
        self.chunks.contains_key(&pos)
    }

    /// Bloc aux coordonnées monde. Hors monde : socle sous y=0, air au-dessus.
    /// Un chunk non chargé renvoie de l'air.
    #[inline]
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> BlockId {
        if y < 0 {
            return Block::Bedrock.id();
        }
        if y >= WORLD_HEIGHT {
            return Block::Air.id();
        }
        let (pos, local) = ChunkPos::from_world(x, y, z);
        match self.chunks.get(&pos) {
            Some(chunk) => chunk.get(local[0], local[1], local[2]),
            None => Block::Air.id(),
        }
    }

    /// Vrai si le bloc est solide.
    #[inline]
    pub fn is_solid(&self, x: i32, y: i32, z: i32) -> bool {
        is_solid_id(self.get_block(x, y, z))
    }

    /// Modifie un bloc. Renvoie faux si le chunk n'est pas chargé, si la hauteur est hors monde
    /// ou si le bloc avait déjà cette valeur. Enregistre la modification pour la sauvegarde.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, id: BlockId) -> bool {
        if !(0..WORLD_HEIGHT).contains(&y) {
            return false;
        }
        let (pos, local) = ChunkPos::from_world(x, y, z);
        let Some(chunk) = self.chunks.get_mut(&pos) else {
            return false;
        };
        if chunk.get(local[0], local[1], local[2]) == id {
            return false;
        }
        chunk.set(local[0], local[1], local[2], id);
        self.modifications.insert(IVec3::new(x, y, z), id);
        self.dirty_meshes.insert(pos);

        // Un bloc au bord du chunk change aussi l'éclairage/le culling du voisin.
        for axis in 0..3 {
            if local[axis] == 0 {
                let neighbor = offset_chunk(pos, axis, -1);
                if self.chunks.contains_key(&neighbor) {
                    self.dirty_meshes.insert(neighbor);
                }
            }
            if local[axis] == CHUNK_SIZE - 1 {
                let neighbor = offset_chunk(pos, axis, 1);
                if self.chunks.contains_key(&neighbor) {
                    self.dirty_meshes.insert(neighbor);
                }
            }
        }
        true
    }

    /// Charge un chunk et applique les modifications qui le concernent.
    fn load_chunk(&mut self, pos: ChunkPos) -> bool {
        if self.chunks.contains_key(&pos) {
            return false;
        }
        let mut chunk = self.generator.generate_chunk(pos);
        let origin = pos.origin();
        for (world_pos, &id) in &self.modifications {
            let lx = world_pos.x - origin.x;
            let ly = world_pos.y - origin.y;
            let lz = world_pos.z - origin.z;
            if (0..CHUNK_SIZE_I).contains(&lx)
                && (0..CHUNK_SIZE_I).contains(&ly)
                && (0..CHUNK_SIZE_I).contains(&lz)
            {
                chunk.set(lx as usize, ly as usize, lz as usize, id);
            }
        }
        self.chunks.insert(pos, chunk);
        self.dirty_meshes.insert(pos);
        true
    }

    /// Charge les chunks proches de `center` (au plus `budget` par appel) et décharge les lointains.
    pub fn update_streaming(&mut self, center: IVec3, budget: usize) -> StreamingResult {
        let center_chunk = ChunkPos::from_world(center.x, center.y, center.z).0;
        let radius = self.chunk_radius;
        let unload_radius = radius + 1;

        let mut unloaded = Vec::new();
        self.chunks.retain(|pos, _| {
            if pos.horizontal_distance_sq(center_chunk) > unload_radius * unload_radius {
                unloaded.push(*pos);
                false
            } else {
                true
            }
        });
        if !unloaded.is_empty() {
            let chunks = &self.chunks;
            self.dirty_meshes.retain(|pos| chunks.contains_key(pos));
        }

        // Priorité : d'abord la colonne la plus proche, puis la hauteur la plus proche du joueur.
        let mut candidates: Vec<((i32, i32, ChunkPos), ChunkPos)> = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let distance_sq = dx * dx + dz * dz;
                if distance_sq > radius * radius {
                    continue;
                }
                for cy in 0..WORLD_HEIGHT_CHUNKS {
                    let pos = ChunkPos::new(center_chunk.x + dx, cy, center_chunk.z + dz);
                    if !self.chunks.contains_key(&pos) {
                        candidates.push(((distance_sq, (cy - center_chunk.y).abs(), pos), pos));
                    }
                }
            }
        }
        candidates.sort_unstable_by_key(|(priority, _)| *priority);

        let mut loaded = Vec::new();
        for (_, pos) in candidates.into_iter().take(budget) {
            if self.load_chunk(pos) {
                loaded.push(pos);
            }
        }

        StreamingResult { loaded, unloaded }
    }

    /// Renvoie et vide la liste des chunks dont le maillage doit être reconstruit.
    pub fn take_dirty_meshes(&mut self) -> Vec<ChunkPos> {
        let dirty = std::mem::take(&mut self.dirty_meshes);
        let mut result = Vec::with_capacity(dirty.len());
        for pos in dirty {
            if let Some(chunk) = self.chunks.get_mut(&pos) {
                chunk.mesh_dirty = false;
                result.push(pos);
            }
        }
        result
    }

    /// Marque tous les chunks chargés comme à re-mailler (changement de distance de rendu, etc.).
    pub fn mark_all_dirty(&mut self) {
        let positions: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        self.dirty_meshes.extend(positions);
    }

    /// Change le rayon de chargement ; les chunks hors du nouveau rayon seront déchargés.
    pub fn set_chunk_radius(&mut self, chunk_radius: i32) {
        self.chunk_radius = chunk_radius.clamp(2, 16);
    }
}

fn offset_chunk(pos: ChunkPos, axis: usize, delta: i32) -> ChunkPos {
    match axis {
        0 => pos.offset(delta, 0, 0),
        1 => pos.offset(0, delta, 0),
        _ => pos.offset(0, 0, delta),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded_world(radius: i32) -> World {
        let mut world = World::new("test", 2026, radius);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        world.update_streaming(center, usize::MAX);
        world.take_dirty_meshes();
        world
    }

    #[test]
    fn streaming_loads_a_disc_of_chunk_columns() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let result = world.update_streaming(center, usize::MAX);
        // Colonnes avec dx²+dz² <= 4 : 13 colonnes × 4 chunks verticaux.
        assert_eq!(result.loaded.len(), 13 * WORLD_HEIGHT_CHUNKS as usize);
        assert_eq!(world.loaded_chunk_count(), 13 * WORLD_HEIGHT_CHUNKS as usize);
        assert!(result.unloaded.is_empty());
    }

    #[test]
    fn streaming_respects_budget_and_prioritises_close_chunks() {
        let mut world = World::new("test", 2026, 3);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let first = world.update_streaming(center, 4);
        assert_eq!(first.loaded.len(), 4);
        let center_chunk = ChunkPos::from_world(center.x, center.y, center.z).0;
        assert!(first.loaded.iter().all(|pos| pos.x == center_chunk.x && pos.z == center_chunk.z));
        // Le chunk vertical le plus proche de la hauteur du joueur est chargé en premier.
        assert!(first.loaded.contains(&center_chunk));
        // Les appels suivants chargent les colonnes voisines.
        let second = world.update_streaming(center, 4);
        assert_eq!(second.loaded.len(), 4);
        assert!(second.loaded.iter().any(|pos| pos.x != center_chunk.x || pos.z != center_chunk.z));
    }

    #[test]
    fn spawn_is_on_solid_ground_and_chunk_is_loaded() {
        let world = loaded_world(2);
        let spawn = world.spawn_point();
        let x = spawn.x.floor() as i32;
        let z = spawn.z.floor() as i32;
        let y = spawn.y.floor() as i32;
        assert!(world.is_solid(x, y - 1, z), "le joueur doit avoir un sol sous les pieds");
        assert!(!world.is_solid(x, y, z), "la case des pieds doit être libre");
        assert!(!world.is_solid(x, y + 1, z), "la case de la tête doit être libre");
        assert_eq!(world.get_block(x, WORLD_HEIGHT + 50, z), Block::Air.id());
        assert_eq!(world.get_block(x, -5, z), Block::Bedrock.id());
    }

    #[test]
    fn set_block_records_modification_and_remeshes() {
        let mut world = loaded_world(2);
        let spawn = world.spawn_point();
        let (x, y, z) = (spawn.x as i32, spawn.y as i32 - 1, spawn.z as i32);
        let before = world.get_block(x, y, z);
        assert_ne!(before, Block::Air.id());
        assert!(world.set_block(x, y, z, Block::Air.id()));
        assert!(!world.set_block(x, y, z, Block::Air.id()), "second appel sans effet");
        assert_eq!(world.get_block(x, y, z), Block::Air.id());
        assert_eq!(world.modifications().get(&IVec3::new(x, y, z)), Some(&Block::Air.id()));
        let dirty = world.take_dirty_meshes();
        assert!(!dirty.is_empty());
        assert!(dirty.contains(&ChunkPos::from_world(x, y, z).0));
    }

    #[test]
    fn set_block_on_border_marks_neighbor_dirty() {
        let mut world = loaded_world(2);
        let spawn = world.spawn_point();
        let y = spawn.y as i32 - 1;
        // Colonne x=15 (bord droit du chunk 0), le chunk x=1 est chargé (rayon 2).
        let x = 15;
        let z = spawn.z as i32;
        let chunk_pos = ChunkPos::from_world(x, y, z).0;
        let neighbor = chunk_pos.offset(1, 0, 0);
        assert!(world.is_chunk_loaded(neighbor));
        assert!(world.set_block(x, y, z, Block::Air.id()));
        let dirty = world.take_dirty_meshes();
        assert!(dirty.contains(&chunk_pos));
        assert!(dirty.contains(&neighbor));
    }

    #[test]
    fn unloaded_chunks_return_air_and_cannot_be_edited() {
        let mut world = loaded_world(2);
        world.update_streaming(IVec3::new(10_000, 30, 10_000), usize::MAX);
        assert_eq!(world.get_block(0, 30, 0), Block::Air.id());
        assert!(!world.set_block(0, 30, 0, Block::Dirt.id()));
    }

    #[test]
    fn streaming_unloads_far_chunks() {
        let mut world = loaded_world(2);
        let spawn = world.spawn_point();
        let start = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let far = start + IVec3::new(1000, 0, 0);
        let result = world.update_streaming(far, usize::MAX);
        assert!(!result.unloaded.is_empty());
        let far_chunk = ChunkPos::from_world(far.x, far.y, far.z).0;
        // Les anciens chunks sont partis, seuls ceux autour de `far` restent.
        for pos in result.unloaded {
            assert!(pos.horizontal_distance_sq(far_chunk) > 9);
        }
        assert!(world.loaded_chunk_count() <= 13 * WORLD_HEIGHT_CHUNKS as usize);
    }

    #[test]
    fn restore_reapplies_modifications_when_chunk_loads() {
        let world = World::new("test", 2026, 1);
        let spawn = world.spawn_point();
        let (x, y, z) = (spawn.x as i32, spawn.y as i32 - 1, spawn.z as i32);
        let saved = vec![(IVec3::new(x, y, z), Block::Air.id())];

        let mut restored = World::restore("test", 2026, 1, saved.clone());
        assert_eq!(restored.modification_list(), vec![(x, y, z, Block::Air.id())]);
        restored.update_streaming(IVec3::new(x, y, z), usize::MAX);
        assert_eq!(restored.get_block(x, y, z), Block::Air.id());

        let fresh = loaded_world(2);
        assert_ne!(fresh.get_block(x, y, z), Block::Air.id());
    }
}
