//! Monde voxel : chunks chargés, streaming autour du joueur, modifications persistantes.

pub mod day_night;
pub mod generator;
pub mod stream;
pub mod water;

use std::collections::{HashMap, HashSet, VecDeque};

use glam::{IVec3, Vec3};

pub use generator::{
    BEACH_HEIGHT, Biome, GENERATOR_VERSION, LEGACY_GENERATOR_VERSION, MAX_SURFACE_HEIGHT,
    SEA_LEVEL, SPAWN_X, SPAWN_Z, WORLD_HEIGHT, WORLD_HEIGHT_CHUNKS, WorldGen,
    is_supported_generator_version,
};
pub use stream::{ChunkStreamer, GeneratedChunk, StreamStats};

use crate::voxel::block::{Block, BlockId, is_solid_id, is_water_id};
use crate::voxel::chunk::{CHUNK_SIZE, Chunk, ChunkPos};

/// Résultat d'une passe de streaming.
#[derive(Debug, Default)]
pub struct StreamingResult {
    /// Chunks nouvellement chargés (à mailler).
    pub loaded: Vec<ChunkPos>,
    /// Chunks déchargés (maillages GPU à libérer).
    pub unloaded: Vec<ChunkPos>,
}

/// Requêtes de génération à envoyer au pool pour une trame.
#[derive(Debug)]
pub struct StreamRequests {
    /// Époque courante du streaming : les résultats d'une autre époque sont ignorés.
    pub epoch: u64,
    /// Chunks à faire générer (marqués en vol).
    pub requests: Vec<ChunkPos>,
    /// Chunks déchargés du monde (maillages GPU à libérer).
    pub unloaded: Vec<ChunkPos>,
}

/// État de la file de streaming asynchrone d'un monde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldStreamStats {
    /// Chunks restant dans la file de candidats.
    pub queued: usize,
    /// Requêtes envoyées au pool et pas encore appliquées.
    pub in_flight: usize,
    /// Époque courante (change à chaque déplacement du centre ou du rayon).
    pub epoch: u64,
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
    /// Modifications indexées par chunk (`[x, y, z]` locaux) pour appliquer vite un chunk chargé.
    modifications_by_chunk: HashMap<ChunkPos, HashMap<[usize; 3], BlockId>>,
    /// Chunks générés vides : non stockés en mémoire, mémorisés pour ne pas les régénérer.
    empty_chunks: HashSet<ChunkPos>,
    /// File des chunks restant à charger autour du dernier centre de streaming.
    stream_queue: VecDeque<ChunkPos>,
    stream_center: Option<ChunkPos>,
    /// Requêtes asynchrones en vol pour l'époque courante.
    stream_in_flight: HashSet<ChunkPos>,
    /// Époque courante du streaming asynchrone (incrémentée à chaque reconstruction).
    stream_epoch: u64,
    /// Nombre de reconstructions de la file de streaming (diagnostic et tests).
    stream_rebuilds: u64,
    /// Cases dont l'écoulement de l'eau doit être recalculé, dans l'ordre d'arrivée.
    water_queue: VecDeque<IVec3>,
    /// Cases déjà présentes dans `water_queue` (évite les doublons).
    water_queued: HashSet<IVec3>,
}

impl World {
    /// Crée un monde vide (aucun chunk chargé) avec le générateur courant.
    ///
    /// Appeler [`World::update_streaming`] ensuite.
    pub fn new(name: impl Into<String>, seed: u64, chunk_radius: i32) -> Self {
        Self::new_versioned(name, seed, chunk_radius, GENERATOR_VERSION)
    }

    /// Crée un monde vide avec une version précise du générateur (1 = anciens mondes, 2 = v0.3).
    pub fn new_versioned(
        name: impl Into<String>,
        seed: u64,
        chunk_radius: i32,
        generator_version: u32,
    ) -> Self {
        Self {
            name: name.into(),
            generator: WorldGen::new_versioned(seed, generator_version),
            chunks: HashMap::new(),
            modifications: HashMap::new(),
            dirty_meshes: HashSet::new(),
            chunk_radius: chunk_radius.clamp(
                crate::core::config::MIN_RENDER_DISTANCE as i32,
                crate::core::config::MAX_RENDER_DISTANCE as i32,
            ),
            modifications_by_chunk: HashMap::new(),
            empty_chunks: HashSet::new(),
            stream_queue: VecDeque::new(),
            stream_center: None,
            stream_in_flight: HashSet::new(),
            stream_epoch: 0,
            stream_rebuilds: 0,
            water_queue: VecDeque::new(),
            water_queued: HashSet::new(),
        }
    }

    /// Crée un monde à partir d'une sauvegarde (blocs modifiés réappliqués au chargement).
    pub fn restore(
        name: impl Into<String>,
        seed: u64,
        chunk_radius: i32,
        modifications: impl IntoIterator<Item = (IVec3, BlockId)>,
    ) -> Self {
        Self::restore_versioned(name, seed, chunk_radius, GENERATOR_VERSION, modifications)
    }

    /// Comme [`World::restore`], en choisissant la version du générateur enregistrée dans la
    /// sauvegarde (1 pour les mondes v0.1/v0.2, 2 pour les mondes v0.3).
    pub fn restore_versioned(
        name: impl Into<String>,
        seed: u64,
        chunk_radius: i32,
        generator_version: u32,
        modifications: impl IntoIterator<Item = (IVec3, BlockId)>,
    ) -> Self {
        let mut world = Self::new_versioned(name, seed, chunk_radius, generator_version);
        for (pos, id) in modifications {
            world.record_modification(pos, id);
        }
        world
    }

    /// Enregistre une modification et met à jour l'index par chunk.
    fn record_modification(&mut self, pos: IVec3, id: BlockId) {
        self.modifications.insert(pos, id);
        let (chunk_pos, local) = ChunkPos::from_world(pos.x, pos.y, pos.z);
        self.modifications_by_chunk
            .entry(chunk_pos)
            .or_default()
            .insert(local, id);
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

    /// Version du générateur de ce monde (1 = ancien, 2 = v0.3).
    pub fn generator_version(&self) -> u32 {
        self.generator.version()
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

    /// Bloc aux coordonnées monde (alias de [`World::get_block`]).
    #[inline]
    pub fn block_at(&self, x: i32, y: i32, z: i32) -> BlockId {
        self.get_block(x, y, z)
    }

    /// Vrai si le bloc est solide.
    #[inline]
    pub fn is_solid(&self, x: i32, y: i32, z: i32) -> bool {
        is_solid_id(self.get_block(x, y, z))
    }

    /// Vrai si le bloc est de l'eau (liquide non solide).
    #[inline]
    pub fn is_water(&self, x: i32, y: i32, z: i32) -> bool {
        is_water_id(self.get_block(x, y, z))
    }

    /// Modifie un bloc. Renvoie faux si le chunk n'est pas chargé, si la hauteur est hors monde
    /// ou si le bloc avait déjà cette valeur. Enregistre la modification pour la sauvegarde.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, id: BlockId) -> bool {
        if !(0..WORLD_HEIGHT).contains(&y) {
            return false;
        }
        let (pos, local) = ChunkPos::from_world(x, y, z);
        if !self.chunks.contains_key(&pos) {
            // Chunk vide non stocké : on le crée à la demande pour recevoir le bloc, à condition
            // que sa colonne soit dans la zone chargée autour du joueur.
            if id == Block::Air.id() || !self.is_chunk_column_loaded(pos.x, pos.z) {
                return false;
            }
            self.empty_chunks.remove(&pos);
            self.chunks.insert(pos, Chunk::new());
        }
        let Some(chunk) = self.chunks.get_mut(&pos) else {
            return false;
        };
        if chunk.get(local[0], local[1], local[2]) == id {
            return false;
        }
        chunk.set(local[0], local[1], local[2], id);
        self.record_modification(IVec3::new(x, y, z), id);
        self.dirty_meshes.insert(pos);
        // La case modifiée et ses six voisines peuvent changer l'écoulement de l'eau.
        self.mark_water_dirty(IVec3::new(x, y, z));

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
    ///
    /// Un chunk vide (après modifications) n'est pas stocké : il est mémorisé dans
    /// `empty_chunks` pour ne pas être régénéré. Renvoie faux dans ce cas.
    fn load_chunk(&mut self, pos: ChunkPos) -> bool {
        if self.chunks.contains_key(&pos) || self.empty_chunks.contains(&pos) {
            return false;
        }
        let chunk = self.generator.generate_chunk(pos);
        self.insert_generated_chunk(pos, chunk)
    }

    /// Applique les modifications du joueur à un chunk généré, puis l'insère dans le monde.
    ///
    /// Un chunk vide n'est pas stocké : il est mémorisé dans `empty_chunks`. Renvoie vrai si le
    /// chunk a été inséré (et marqué à mailler).
    fn insert_generated_chunk(&mut self, pos: ChunkPos, mut chunk: Chunk) -> bool {
        // Les modifications sont indexées par chunk : pas de parcours de toute la table.
        if let Some(modifications) = self.modifications_by_chunk.get(&pos) {
            for (&[lx, ly, lz], &id) in modifications {
                chunk.set(lx, ly, lz, id);
            }
        }
        if chunk.is_empty() {
            self.empty_chunks.insert(pos);
            return false;
        }
        self.chunks.insert(pos, chunk);
        self.dirty_meshes.insert(pos);
        // Les voisins déjà chargés doivent recalculer leurs faces de bordure et leur occlusion.
        for (dx, dy, dz) in [
            (-1, 0, 0),
            (1, 0, 0),
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
        ] {
            let neighbor = pos.offset(dx, dy, dz);
            if self.chunks.contains_key(&neighbor) {
                self.dirty_meshes.insert(neighbor);
            }
        }
        true
    }

    /// Reconstruit la file si `center` change de chunk et renvoie les chunks déchargés.
    fn refresh_stream_for_center(&mut self, center: IVec3) -> Vec<ChunkPos> {
        let center_chunk = ChunkPos::from_world(center.x, center.y, center.z).0;
        if self.stream_center == Some(center_chunk) {
            Vec::new()
        } else {
            self.rebuild_stream_queue(center_chunk)
        }
    }

    /// Reconstruit la file de candidats autour de `center_chunk` et décharge les chunks lointains.
    ///
    /// Incrémente l'époque : les résultats asynchrones encore en vol pour l'ancien centre seront
    /// ignorés. Renvoie la liste des chunks déchargés.
    fn rebuild_stream_queue(&mut self, center_chunk: ChunkPos) -> Vec<ChunkPos> {
        let radius = self.chunk_radius;
        let unload_radius = radius + 1;
        let mut unloaded = Vec::new();
        self.stream_center = Some(center_chunk);
        self.stream_epoch = self.stream_epoch.wrapping_add(1);
        self.stream_in_flight.clear();
        self.stream_rebuilds += 1;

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
                    if !self.chunks.contains_key(&pos) && !self.empty_chunks.contains(&pos) {
                        candidates.push(((distance_sq, (cy - center_chunk.y).abs(), pos), pos));
                    }
                }
            }
        }
        candidates.sort_unstable_by_key(|(priority, _)| *priority);
        self.stream_queue = candidates.into_iter().map(|(_, pos)| pos).collect();
        unloaded
    }

    /// Charge les chunks proches de `center` (au plus `budget` par appel) et décharge les lointains.
    ///
    /// Version synchrone, utilisée pour le repli, le décor du menu et les tests. La file de
    /// candidats n'est reconstruite (tri compris) que lorsque le chunk central change ou que le
    /// rayon de chargement est modifié.
    pub fn update_streaming(&mut self, center: IVec3, budget: usize) -> StreamingResult {
        let unloaded = self.refresh_stream_for_center(center);

        let mut loaded = Vec::new();
        let mut attempts = 0;
        while attempts < budget {
            let Some(pos) = self.stream_queue.pop_front() else {
                break;
            };
            attempts += 1;
            if self.load_chunk(pos) {
                loaded.push(pos);
            }
        }

        StreamingResult { loaded, unloaded }
    }

    /// Prépare une passe de streaming asynchrone : déchargements, reconstruction de la file si
    /// le centre change, et jusqu'à `budget` requêtes marquées en vol.
    ///
    /// Les positions demandées ne sont jamais déjà chargées, déjà en vol ou hors rayon.
    pub fn take_stream_requests(&mut self, center: IVec3, budget: usize) -> StreamRequests {
        let unloaded = self.refresh_stream_for_center(center);

        let mut requests = Vec::new();
        while requests.len() < budget {
            let Some(pos) = self.stream_queue.pop_front() else {
                break;
            };
            // Un chunk de la file peut avoir été chargé entre-temps (bloc posé, résultat direct).
            if self.chunks.contains_key(&pos) || self.empty_chunks.contains(&pos) {
                continue;
            }
            self.stream_in_flight.insert(pos);
            requests.push(pos);
        }
        StreamRequests {
            epoch: self.stream_epoch,
            requests,
            unloaded,
        }
    }

    /// Applique un chunk généré par le pool.
    ///
    /// Renvoie faux et ignore le résultat si l'époque ne correspond plus, si le chunk est hors
    /// du rayon courant ou s'il a déjà été chargé. Les modifications du joueur sont réappliquées
    /// avant l'insertion ; un chunk vide est mémorisé sans être stocké. Renvoie vrai si le chunk
    /// a été inséré dans le monde (et marqué à mailler).
    pub fn accept_generated(&mut self, epoch: u64, pos: ChunkPos, chunk: Chunk) -> bool {
        if epoch != self.stream_epoch {
            return false;
        }
        let Some(center) = self.stream_center else {
            return false;
        };
        let radius = self.chunk_radius;
        if pos.y < 0
            || pos.y >= WORLD_HEIGHT_CHUNKS
            || pos.horizontal_distance_sq(center) > radius * radius
        {
            return false;
        }
        self.stream_in_flight.remove(&pos);
        if self.chunks.contains_key(&pos) || self.empty_chunks.contains(&pos) {
            return false;
        }
        self.insert_generated_chunk(pos, chunk)
    }

    /// État de la file de streaming asynchrone (file restante, requêtes en vol, époque).
    pub fn stream_stats(&self) -> WorldStreamStats {
        WorldStreamStats {
            queued: self.stream_queue.len(),
            in_flight: self.stream_in_flight.len(),
            epoch: self.stream_epoch,
        }
    }

    /// Vrai quand tous les chunks du rayon ont été générés et appliqués (aucune requête en vol).
    pub fn is_streaming_idle(&self) -> bool {
        self.stream_queue.is_empty() && self.stream_in_flight.is_empty()
    }

    /// Vrai si des maillages de chunks restent à reconstruire.
    pub fn has_pending_meshes(&self) -> bool {
        !self.dirty_meshes.is_empty()
    }

    /// Nombre de chunks en attente de reconstruction de maillage.
    pub fn pending_mesh_count(&self) -> usize {
        self.dirty_meshes.len()
    }

    /// Vrai si au moins un chunk de la colonne (`x`, `z`) est chargé.
    pub fn is_chunk_column_loaded(&self, x: i32, z: i32) -> bool {
        (0..WORLD_HEIGHT_CHUNKS).any(|cy| self.chunks.contains_key(&ChunkPos::new(x, cy, z)))
    }

    /// Renvoie et vide la liste des chunks dont le maillage doit être reconstruit.
    pub fn take_dirty_meshes(&mut self) -> Vec<ChunkPos> {
        self.take_dirty_meshes_limited(usize::MAX)
    }

    /// Comme [`World::take_dirty_meshes`], en limitant le nombre de chunks traités par appel.
    /// Les chunks restants restent dans la file pour les trames suivantes.
    pub fn take_dirty_meshes_limited(&mut self, max: usize) -> Vec<ChunkPos> {
        if max == 0 || self.dirty_meshes.is_empty() {
            return Vec::new();
        }
        let dirty = std::mem::take(&mut self.dirty_meshes);
        let mut result = Vec::with_capacity(dirty.len().min(max));
        let mut deferred = Vec::new();
        for pos in dirty {
            if result.len() < max {
                if let Some(chunk) = self.chunks.get_mut(&pos) {
                    chunk.mesh_dirty = false;
                    result.push(pos);
                }
            } else if self.chunks.contains_key(&pos) {
                deferred.push(pos);
            }
        }
        self.dirty_meshes.extend(deferred);
        result
    }

    /// Marque tous les chunks chargés comme à re-mailler (changement de distance de rendu, etc.).
    pub fn mark_all_dirty(&mut self) {
        let positions: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        self.dirty_meshes.extend(positions);
    }

    /// Ajoute une case et ses six voisines à la file de simulation de l'eau.
    fn mark_water_dirty(&mut self, pos: IVec3) {
        let neighbors = [
            pos,
            pos + IVec3::new(1, 0, 0),
            pos + IVec3::new(-1, 0, 0),
            pos + IVec3::new(0, 1, 0),
            pos + IVec3::new(0, -1, 0),
            pos + IVec3::new(0, 0, 1),
            pos + IVec3::new(0, 0, -1),
        ];
        for candidate in neighbors {
            if (0..WORLD_HEIGHT).contains(&candidate.y) && self.water_queued.insert(candidate) {
                self.water_queue.push_back(candidate);
            }
        }
    }

    /// Nombre de cases d'eau en attente de simulation.
    pub fn pending_water_updates(&self) -> usize {
        self.water_queue.len()
    }

    /// Fait avancer la physique de l'eau : examine au plus `budget` cases en attente et
    /// renvoie le nombre de blocs modifiés (source, courant, chute ou air).
    ///
    /// Les cases des colonnes non chargées sont abandonnées : l'eau générée reste figée
    /// tant que le joueur ne la perturbe pas.
    pub fn tick_water(&mut self, budget: usize) -> usize {
        let mut changed = 0usize;
        let limit = budget.min(self.water_queue.len());
        for _ in 0..limit {
            let Some(pos) = self.water_queue.pop_front() else {
                break;
            };
            self.water_queued.remove(&pos);
            if !(0..WORLD_HEIGHT).contains(&pos.y) {
                continue;
            }
            let (chunk_pos, _) = ChunkPos::from_world(pos.x, pos.y, pos.z);
            if !self.is_chunk_column_loaded(chunk_pos.x, chunk_pos.z) {
                continue;
            }
            let current = self.get_block(pos.x, pos.y, pos.z);
            let desired = water::desired_block(
                &|x, y, z| self.get_block(x, y, z),
                pos.x,
                pos.y,
                pos.z,
                current,
            );
            if desired != current && self.set_block(pos.x, pos.y, pos.z, desired) {
                changed += 1;
            }
        }
        changed
    }

    /// Change le rayon de chargement ; les chunks hors du nouveau rayon seront déchargés.
    pub fn set_chunk_radius(&mut self, chunk_radius: i32) {
        self.chunk_radius = chunk_radius.clamp(
            crate::core::config::MIN_RENDER_DISTANCE as i32,
            crate::core::config::MAX_RENDER_DISTANCE as i32,
        );
        // Le rayon a changé : la file sera reconstruite et les anciens résultats ignorés.
        self.stream_center = None;
        self.stream_queue.clear();
        self.stream_in_flight.clear();
        self.stream_epoch = self.stream_epoch.wrapping_add(1);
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

    /// Positions des chunks non vides d'une colonne, d'après le générateur.
    fn non_empty_chunks_in_column(world: &World, cx: i32, cz: i32) -> Vec<ChunkPos> {
        (0..WORLD_HEIGHT_CHUNKS)
            .map(|cy| ChunkPos::new(cx, cy, cz))
            .filter(|pos| !world.generator().generate_chunk(*pos).is_empty())
            .collect()
    }

    #[test]
    fn streaming_loads_a_disc_of_chunk_columns() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let center_chunk = ChunkPos::from_world(center.x, center.y, center.z).0;
        let result = world.update_streaming(center, usize::MAX);
        // Colonnes avec dx²+dz² <= 4 : 13 colonnes. Les chunks générés vides (souvent tout en haut)
        // ne sont pas stockés en mémoire.
        let mut expected = 0;
        for dz in -2..=2 {
            for dx in -2..=2 {
                if dx * dx + dz * dz <= 4 {
                    expected += non_empty_chunks_in_column(
                        &world,
                        center_chunk.x + dx,
                        center_chunk.z + dz,
                    )
                    .len();
                }
            }
        }
        assert!(expected > 0);
        assert_eq!(result.loaded.len(), expected);
        assert_eq!(world.loaded_chunk_count(), expected);
        assert!(
            result
                .loaded
                .iter()
                .all(|pos| world.chunk(*pos).is_some_and(|chunk| !chunk.is_empty()))
        );
        assert!(result.unloaded.is_empty());
        assert!(world.is_streaming_idle());
    }

    #[test]
    fn streaming_respects_budget_and_prioritises_close_chunks() {
        let mut world = World::new("test", 2026, 3);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let center_chunk = ChunkPos::from_world(center.x, center.y, center.z).0;
        let mut column = non_empty_chunks_in_column(&world, center_chunk.x, center_chunk.z);
        let first = world.update_streaming(center, 4);
        // Le budget de 4 candidats couvre toute la colonne centrale (4 chunks verticaux).
        let mut loaded = first.loaded.clone();
        loaded.sort();
        column.sort();
        assert_eq!(
            loaded, column,
            "seuls les chunks non vides de la colonne centrale sont chargés"
        );
        assert!(first.loaded.contains(&center_chunk));
        assert!(!world.is_streaming_idle());
        // Les appels suivants chargent les colonnes voisines, sans re-trier la file.
        let rebuilds = world.stream_rebuilds;
        let second = world.update_streaming(center, 4);
        assert_eq!(second.loaded.len(), 4);
        assert!(
            second
                .loaded
                .iter()
                .any(|pos| pos.x != center_chunk.x || pos.z != center_chunk.z)
        );
        assert_eq!(
            world.stream_rebuilds, rebuilds,
            "même centre : pas de reconstruction"
        );
    }

    #[test]
    fn loading_a_chunk_marks_loaded_neighbors_dirty() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        let base = ChunkPos::from_world(spawn.x as i32, spawn.y as i32 - 1, spawn.z as i32).0;
        let east = base.offset(1, 0, 0);
        assert!(!world.generator().generate_chunk(base).is_empty());
        assert!(!world.generator().generate_chunk(east).is_empty());
        assert!(world.load_chunk(base));
        assert!(world.take_dirty_meshes().contains(&base));
        assert!(world.load_chunk(east));
        let dirty = world.take_dirty_meshes();
        assert!(dirty.contains(&east));
        assert!(
            dirty.contains(&base),
            "le voisin déjà chargé doit être re-maillé"
        );
    }

    #[test]
    fn streaming_does_not_rebuild_when_center_is_unchanged() {
        let mut world = loaded_world(2);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let rebuilds = world.stream_rebuilds;
        assert!(rebuilds >= 1);
        for _ in 0..3 {
            let result = world.update_streaming(center, 3);
            assert!(result.loaded.is_empty());
            assert!(result.unloaded.is_empty());
        }
        assert_eq!(
            world.stream_rebuilds, rebuilds,
            "aucun tri ni parcours quand le centre ne change pas"
        );
        // Un déplacement de deux chunks reconstruit la file : nouveaux chunks et déchargements.
        let moved = center + IVec3::new(32, 0, 0);
        let result = world.update_streaming(moved, usize::MAX);
        assert_eq!(world.stream_rebuilds, rebuilds + 1);
        assert!(!result.loaded.is_empty());
        assert!(!result.unloaded.is_empty());
    }

    #[test]
    fn modifications_are_indexed_by_chunk() {
        let spawn = World::new("test", 2026, 2).spawn_point();
        let y = spawn.y as i32 - 1;
        let a = IVec3::new(spawn.x as i32, y, spawn.z as i32);
        let b = IVec3::new(spawn.x as i32 + 64, y, spawn.z as i32);
        let mut world = World::restore(
            "test",
            2026,
            2,
            vec![(a, Block::Stone.id()), (b, Block::Planks.id())],
        );
        let pos_a = ChunkPos::from_world(a.x, a.y, a.z).0;
        let pos_b = ChunkPos::from_world(b.x, b.y, b.z).0;
        assert_ne!(pos_a, pos_b);
        assert_eq!(world.modifications_by_chunk.len(), 2);
        assert!(world.load_chunk(pos_a));
        assert_eq!(world.get_block(a.x, a.y, a.z), Block::Stone.id());
        assert_eq!(
            world.get_block(b.x, b.y, b.z),
            Block::Air.id(),
            "l'autre chunk n'est pas chargé"
        );
        assert!(world.load_chunk(pos_b));
        assert_eq!(world.get_block(b.x, b.y, b.z), Block::Planks.id());
        // Une nouvelle modification met à jour l'index sans créer de doublon.
        assert!(world.set_block(a.x, a.y, a.z, Block::Dirt.id()));
        assert_eq!(
            world.modifications_by_chunk.get(&pos_a).map(HashMap::len),
            Some(1)
        );
        assert_eq!(world.get_block(a.x, a.y, a.z), Block::Dirt.id());
    }

    #[test]
    fn empty_chunks_are_not_stored() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        let center_chunk = ChunkPos::from_world(spawn.x as i32, spawn.y as i32, spawn.z as i32).0;
        let empty_pos = (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
            .flat_map(|(dx, dz)| {
                (0..WORLD_HEIGHT_CHUNKS)
                    .map(move |cy| ChunkPos::new(center_chunk.x + dx, cy, center_chunk.z + dz))
            })
            .find(|pos| world.generator().generate_chunk(*pos).is_empty())
            .expect("un chunk vide autour du spawn");
        assert!(!world.load_chunk(empty_pos));
        assert!(!world.is_chunk_loaded(empty_pos));
        assert_eq!(world.loaded_chunk_count(), 0);
        assert!(world.empty_chunks.contains(&empty_pos));
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let result = world.update_streaming(center, usize::MAX);
        assert!(!result.loaded.contains(&empty_pos));
        assert!(!world.is_chunk_loaded(empty_pos));
    }

    #[test]
    fn loaded_columns_are_reported_for_creatures() {
        let world = loaded_world(2);
        let spawn = world.spawn_point();
        let (chunk, _) = ChunkPos::from_world(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        assert!(world.is_chunk_column_loaded(chunk.x, chunk.z));
        assert!(world.is_chunk_column_loaded(chunk.x + 1, chunk.z));
        assert!(!world.is_chunk_column_loaded(chunk.x + 50, chunk.z));
    }

    #[test]
    fn dirty_mesh_queue_can_be_processed_in_batches() {
        let mut world = loaded_world(2);
        let spawn = world.spawn_point();
        // Bloc au bord du chunk x=0 : le chunk et son voisin x=1 deviennent à re-mailler.
        let (x, y, z) = (15, spawn.y as i32 - 1, spawn.z as i32);
        assert!(world.set_block(x, y, z, Block::Air.id()));
        assert!(world.has_pending_meshes());
        let first = world.take_dirty_meshes_limited(1);
        assert_eq!(first.len(), 1);
        assert!(
            world.has_pending_meshes(),
            "le reste attend la trame suivante"
        );
        let rest = world.take_dirty_meshes();
        assert_eq!(rest.len(), 1);
        assert!(!world.has_pending_meshes());
    }

    #[test]
    fn spawn_is_on_solid_ground_and_chunk_is_loaded() {
        let world = loaded_world(2);
        let spawn = world.spawn_point();
        let x = spawn.x.floor() as i32;
        let z = spawn.z.floor() as i32;
        let y = spawn.y.floor() as i32;
        assert!(
            world.is_solid(x, y - 1, z),
            "le joueur doit avoir un sol sous les pieds"
        );
        assert!(
            !world.is_solid(x, y, z),
            "la case des pieds doit être libre"
        );
        assert!(
            !world.is_solid(x, y + 1, z),
            "la case de la tête doit être libre"
        );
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
        assert!(
            !world.set_block(x, y, z, Block::Air.id()),
            "second appel sans effet"
        );
        assert_eq!(world.get_block(x, y, z), Block::Air.id());
        assert_eq!(
            world.modifications().get(&IVec3::new(x, y, z)),
            Some(&Block::Air.id())
        );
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
        assert_eq!(
            restored.modification_list(),
            vec![(x, y, z, Block::Air.id())]
        );
        restored.update_streaming(IVec3::new(x, y, z), usize::MAX);
        assert_eq!(restored.get_block(x, y, z), Block::Air.id());

        let fresh = loaded_world(2);
        assert_ne!(fresh.get_block(x, y, z), Block::Air.id());
    }

    #[test]
    fn async_streaming_requests_are_prioritised_unique_and_converge() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);

        let first = world.take_stream_requests(center, 3);
        assert_eq!(first.requests.len(), 3);
        assert!(first.unloaded.is_empty());
        let stats = world.stream_stats();
        assert_eq!(stats.queued + stats.in_flight, world.stream_queue.len() + 3);
        assert_eq!(stats.in_flight, 3);
        assert_eq!(stats.epoch, first.epoch);

        // Deuxième passe sans accepter : aucune requête en double.
        let second = world.take_stream_requests(center, 3);
        assert_eq!(second.epoch, first.epoch);
        assert_eq!(second.requests.len(), 3);
        for pos in &second.requests {
            assert!(!first.requests.contains(pos), "requête dupliquée : {pos:?}");
        }
        assert_eq!(world.stream_stats().in_flight, 6);

        let epoch = first.epoch;
        let mut pending: Vec<ChunkPos> =
            first.requests.into_iter().chain(second.requests).collect();
        pending.reverse();
        let mut loaded = 0usize;
        loop {
            if pending.is_empty() {
                let requests = world.take_stream_requests(center, 5);
                assert_eq!(requests.epoch, epoch);
                pending = requests.requests;
                if pending.is_empty() {
                    assert!(
                        world.is_streaming_idle(),
                        "stats : {:?}",
                        world.stream_stats()
                    );
                    break;
                }
                pending.reverse();
            }
            let pos = pending.pop().expect("position en attente");
            let chunk = world.generator().generate_chunk(pos);
            if world.accept_generated(epoch, pos, chunk) {
                loaded += 1;
            }
        }

        let mut sync = World::new("test", 2026, 2);
        sync.update_streaming(center, usize::MAX);
        assert_eq!(loaded, sync.loaded_chunk_count());
        assert_eq!(world.loaded_chunk_count(), sync.loaded_chunk_count());
        assert_eq!(world.stream_stats().in_flight, 0);
        assert_eq!(world.stream_stats().queued, 0);
        assert!(world.has_pending_meshes());
    }

    #[test]
    fn stale_epoch_and_out_of_radius_results_are_ignored() {
        let mut world = World::new("test", 2026, 3);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let old = world.take_stream_requests(center, 1);
        let old_epoch = old.epoch;
        let old_pos = old.requests[0];

        // Déplacement d'un seul chunk : l'ancienne position reste dans le rayon, mais l'époque
        // change et son résultat doit être ignoré.
        let moved = center + IVec3::new(16, 0, 0);
        let fresh = world.take_stream_requests(moved, 1);
        assert_ne!(fresh.epoch, old_epoch);
        assert!(
            old_pos.horizontal_distance_sq(ChunkPos::from_world(moved.x, moved.y, moved.z).0) <= 9,
            "l'ancienne position doit rester dans le rayon pour tester l'époque"
        );
        let old_chunk = world.generator().generate_chunk(old_pos);
        assert!(
            !world.accept_generated(old_epoch, old_pos, old_chunk),
            "résultat d'une ancienne époque accepté"
        );
        assert!(!world.is_chunk_loaded(old_pos));

        // Chunk hors du rayon courant, même avec la bonne époque.
        let far = ChunkPos::new(
            fresh.requests[0].x + 50,
            fresh.requests[0].y,
            fresh.requests[0].z,
        );
        let far_chunk = world.generator().generate_chunk(far);
        assert!(!world.accept_generated(fresh.epoch, far, far_chunk));
        assert!(!world.is_chunk_loaded(far));

        // Le résultat de la nouvelle époque est bien accepté (chunk vide ou inséré).
        let current = fresh.requests[0];
        let current_chunk = world.generator().generate_chunk(current);
        let accepted = world.accept_generated(fresh.epoch, current, current_chunk);
        assert_eq!(accepted, world.is_chunk_loaded(current));
    }

    #[test]
    fn accept_generated_applies_modifications_and_handles_empty_chunks() {
        let probe = World::new("test", 2026, 2);
        let spawn = probe.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let target = IVec3::new(spawn.x as i32, spawn.y as i32 - 1, spawn.z as i32);
        let target_chunk = ChunkPos::from_world(target.x, target.y, target.z).0;
        let modifications = vec![(target, Block::Planks.id())];
        let mut world = World::restore("test", 2026, 2, modifications);

        let requests = world.take_stream_requests(center, usize::MAX);
        let epoch = requests.epoch;
        assert!(requests.requests.contains(&target_chunk));
        let generated = world.generator().generate_chunk(target_chunk);
        assert!(world.accept_generated(epoch, target_chunk, generated));
        assert_eq!(
            world.get_block(target.x, target.y, target.z),
            Block::Planks.id()
        );

        // Chunk vide : mémorisé, non stocké, et retiré des requêtes en vol.
        let empty_pos = (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
            .flat_map(|(dx, dz)| {
                (0..WORLD_HEIGHT_CHUNKS)
                    .map(move |cy| ChunkPos::new(target_chunk.x + dx, cy, target_chunk.z + dz))
            })
            .find(|pos| world.generator().generate_chunk(*pos).is_empty())
            .expect("un chunk vide autour du spawn");
        let empty_requests = world.take_stream_requests(center, usize::MAX);
        let empty_epoch = empty_requests.epoch;
        let in_flight_before = world.stream_stats().in_flight;
        let empty_chunk = world.generator().generate_chunk(empty_pos);
        assert!(!world.accept_generated(empty_epoch, empty_pos, empty_chunk));
        assert!(!world.is_chunk_loaded(empty_pos));
        assert!(
            world.stream_stats().in_flight < in_flight_before,
            "la requête vide doit libérer sa place en vol"
        );
        // Un second résultat pour le même chunk vide est ignoré sans erreur.
        let empty_again = world.generator().generate_chunk(empty_pos);
        assert!(!world.accept_generated(empty_epoch, empty_pos, empty_again));
    }

    #[test]
    fn render_distance_is_clamped_to_32_chunks() {
        let mut world = World::new("test", 2026, 64);
        assert_eq!(world.chunk_radius(), 32);
        world.set_chunk_radius(99);
        assert_eq!(world.chunk_radius(), 32);
        world.set_chunk_radius(1);
        assert_eq!(world.chunk_radius(), 2);
    }

    /// Bloc de pierre plat posé dans les airs autour du joueur, pour un écoulement déterministe.
    fn water_platform(world: &mut World, y: i32) -> (i32, i32) {
        let spawn = world.spawn_point();
        let (cx, cz) = (spawn.x.floor() as i32, spawn.z.floor() as i32);
        for x in (cx - 10)..=(cx + 14) {
            for z in (cz - 3)..=(cz + 3) {
                for clear in (y + 1)..=(y + 6) {
                    let _ = world.set_block(x, clear, z, Block::Air.id());
                }
                let _ = world.set_block(x, y, z, Block::Stone.id());
            }
        }
        // Les modifications de préparation ne doivent pas déclencher de flux.
        while world.pending_water_updates() > 0 {
            world.tick_water(usize::MAX);
        }
        (cx, cz)
    }

    #[test]
    fn water_flows_from_a_source_and_stops_after_seven_blocks() {
        let mut world = loaded_world(2);
        let (cx, cz) = water_platform(&mut world, 52);
        let y = 53;
        assert!(world.set_block(cx, y, cz, Block::Water.id()));
        let mut steps = 0;
        while world.pending_water_updates() > 0 {
            world.tick_water(usize::MAX);
            steps += 1;
            assert!(steps < 100, "l'écoulement ne converge pas");
        }
        assert_eq!(world.get_block(cx, y, cz), Block::Water.id());
        for distance in 1..=7 {
            assert_eq!(
                world.get_block(cx + distance, y, cz),
                Block::water_flow(distance as u8).unwrap().id(),
                "distance {distance}"
            );
        }
        assert_eq!(
            world.get_block(cx + 8, y, cz),
            Block::Air.id(),
            "l'eau ne dépasse pas 7 blocs"
        );
        assert_eq!(world.get_block(cx, y + 1, cz), Block::Air.id());
    }

    #[test]
    fn breaking_a_block_next_to_water_makes_it_pour_into_the_hole() {
        let mut world = loaded_world(2);
        let (cx, cz) = water_platform(&mut world, 52);
        let y = 53;
        // Source posée sur la plateforme, puis un trou deux cases plus loin.
        assert!(world.set_block(cx, y, cz, Block::Water.id()));
        let mut steps = 0;
        while world.pending_water_updates() > 0 && steps < 100 {
            world.tick_water(usize::MAX);
            steps += 1;
        }
        assert_eq!(world.get_block(cx + 2, y, cz), Block::WaterFlow2.id());
        // Le joueur creuse un trou dans le sol au niveau de l'eau : l'eau s'y engouffre.
        assert!(world.set_block(cx + 2, 52, cz, Block::Air.id()));
        steps = 0;
        while world.pending_water_updates() > 0 {
            world.tick_water(usize::MAX);
            steps += 1;
            assert!(steps < 100, "la chute ne converge pas");
        }
        assert!(
            world.is_water(cx + 2, 52, cz),
            "l'eau doit couler dans le trou : {:?}",
            Block::from_id(world.get_block(cx + 2, 52, cz))
        );
        // Une fois le solide refermé, l'eau du trou disparaît.
        assert!(world.set_block(cx + 2, 52, cz, Block::Stone.id()));
        steps = 0;
        while world.pending_water_updates() > 0 && steps < 100 {
            world.tick_water(usize::MAX);
            steps += 1;
        }
        assert_eq!(world.get_block(cx + 2, 52, cz), Block::Stone.id());
    }
}
