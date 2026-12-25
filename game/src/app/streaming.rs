//! Runtime de streaming asynchrone du jeu (v0.3.0, étape E).
//!
//! Le pool de génération vit dans `astral-engine`. Ce module possède le pool, les budgets par
//! trame et le repli synchrone ; le monde reste la seule source des blocs et des modifications.

use std::time::Instant;

use astral_engine::world::{ChunkStreamer, StreamStats, StreamingResult, World, WorldGen};

/// Requêtes de génération envoyées au pool par trame pendant le chargement initial.
pub(super) const LOAD_CHUNKS_PER_FRAME: usize = 3;
/// Maillages envoyés au GPU par trame pendant le chargement initial.
pub(super) const LOAD_MESHES_PER_FRAME: usize = 3;
/// Requêtes de génération envoyées au pool par trame en jeu.
pub(super) const PLAY_CHUNKS_PER_FRAME: usize = 4;
/// Maillages envoyés au GPU par trame en jeu.
pub(super) const PLAY_MESHES_PER_FRAME: usize = 4;
/// Résultats asynchrones appliqués au monde par trame au maximum.
const COLLECT_PER_FRAME: usize = 32;

/// Pool de threads et budgets du streaming d'une partie.
#[derive(Default)]
pub(super) struct StreamingRuntime {
    streamer: Option<ChunkStreamer>,
    /// Durée du dernier appel de streaming (ms), pour le panneau F3.
    last_update_ms: f32,
}

impl StreamingRuntime {
    /// Crée le runtime avec un pool de threads. Si le système refuse le pool, journalise un
    /// avertissement et bascule en streaming synchrone.
    pub(super) fn new(generator: WorldGen) -> Self {
        let workers = default_worker_count();
        match ChunkStreamer::try_new(generator, workers) {
            Ok(streamer) => Self {
                streamer: Some(streamer),
                ..Self::default()
            },
            Err(err) => {
                log::warn!(
                    "pool de génération indisponible ({err}) : repli sur le streaming synchrone"
                );
                Self::default()
            }
        }
    }

    /// Runtime sans threads, pour les tests et le repli explicite.
    #[cfg(test)]
    pub(super) fn synchronous() -> Self {
        Self::default()
    }

    /// Vrai si les chunks sont générés sur le pool de threads.
    #[cfg(test)]
    pub(super) fn is_async(&self) -> bool {
        self.streamer.is_some()
    }

    /// Compteurs du pool de génération (zéros en mode synchrone).
    pub(super) fn stats(&self) -> StreamStats {
        self.streamer
            .as_ref()
            .map(ChunkStreamer::stats)
            .unwrap_or_default()
    }

    /// Durée du dernier appel de streaming (ms), pour le panneau F3.
    pub(super) fn last_update_ms(&self) -> f32 {
        self.last_update_ms
    }

    /// Avance le streaming d'une trame : demande des chunks, applique les résultats prêts et
    /// renvoie les chunks chargés/déchargés pour le maillage GPU.
    pub(super) fn update(
        &mut self,
        world: &mut World,
        center: glam::IVec3,
        generation_budget: usize,
    ) -> StreamingResult {
        let started = Instant::now();
        let Some(streamer) = self.streamer.as_ref() else {
            let result = world.update_streaming(center, generation_budget);
            self.last_update_ms = started.elapsed().as_secs_f32() * 1000.0;
            return result;
        };

        let mut result = StreamingResult::default();
        let requests = world.take_stream_requests(center, generation_budget);
        result.unloaded = requests.unloaded;
        for pos in requests.requests {
            streamer.request(requests.epoch, pos);
        }
        for generated in streamer.try_collect(COLLECT_PER_FRAME) {
            let pos = generated.pos;
            if world.accept_generated(generated.epoch, pos, generated.chunk) {
                result.loaded.push(pos);
            }
        }
        self.last_update_ms = started.elapsed().as_secs_f32() * 1000.0;
        result
    }

    /// Streaming pendant le chargement initial.
    pub(super) fn update_loading(
        &mut self,
        world: &mut World,
        center: glam::IVec3,
    ) -> StreamingResult {
        self.update(world, center, LOAD_CHUNKS_PER_FRAME)
    }

    /// Streaming pendant la partie.
    pub(super) fn update_playing(
        &mut self,
        world: &mut World,
        center: glam::IVec3,
    ) -> StreamingResult {
        self.update(world, center, PLAY_CHUNKS_PER_FRAME)
    }
}

/// Nombre de workers par défaut : processeurs disponibles, plafonné à 4.
fn default_worker_count() -> usize {
    std::thread::available_parallelism()
        .map(|parallelism| parallelism.get())
        .unwrap_or(1)
        .min(4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec3;

    #[test]
    fn synchronous_runtime_matches_world_update() {
        let mut with_runtime = World::new("test", 2026, 2);
        let mut direct = World::new("test", 2026, 2);
        let spawn = with_runtime.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        let mut runtime = StreamingRuntime::synchronous();
        assert!(!runtime.is_async());

        let streamed = runtime.update(&mut with_runtime, center, 4);
        let expected = direct.update_streaming(center, 4);
        assert_eq!(streamed.loaded, expected.loaded);
        assert_eq!(streamed.unloaded, expected.unloaded);
        assert_eq!(
            with_runtime.loaded_chunk_count(),
            direct.loaded_chunk_count()
        );

        // Déplacement lointain : mêmes déchargements et mêmes chunks rechargés.
        let far = center + IVec3::new(1000, 0, 0);
        let streamed = runtime.update_playing(&mut with_runtime, far);
        let expected = direct.update_streaming(far, PLAY_CHUNKS_PER_FRAME);
        // Les déchargements sortent d'une `HashMap` : l'ordre n'est pas garanti.
        let mut streamed_unloaded = streamed.unloaded.clone();
        streamed_unloaded.sort();
        let mut expected_unloaded = expected.unloaded.clone();
        expected_unloaded.sort();
        assert_eq!(streamed_unloaded, expected_unloaded);
        assert_eq!(streamed.loaded, expected.loaded);
        assert!(!streamed.unloaded.is_empty());
    }

    #[test]
    fn async_runtime_loads_a_small_world_to_completion() {
        let mut world = World::new("test", 2026, 2);
        let generator = world.generator().clone();
        let mut runtime = StreamingRuntime::new(generator);
        assert!(runtime.is_async(), "le pool de threads doit être créé");
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);

        let mut accepted = 0usize;
        let started = std::time::Instant::now();
        loop {
            let streamed = runtime.update_loading(&mut world, center);
            accepted += streamed.loaded.len();
            let _ = world.take_dirty_meshes();
            if world.is_streaming_idle() && !world.has_pending_meshes() {
                break;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(30),
                "chargement bloqué : {:?}",
                world.stream_stats()
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        let mut reference = World::new("test", 2026, 2);
        reference.update_streaming(center, usize::MAX);
        assert!(accepted > 0);
        assert_eq!(world.loaded_chunk_count(), reference.loaded_chunk_count());
        assert_eq!(world.stream_stats().in_flight, 0);
        assert_eq!(world.stream_stats().queued, 0);
    }
}
