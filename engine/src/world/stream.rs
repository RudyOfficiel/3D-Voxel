//! Génération asynchrone des chunks sur un pool de threads (v0.3.0, étape E).
//!
//! Le pool possède ses propres copies de [`WorldGen`] : chaque requête porte un `epoch` et une
//! position de chunk, et le résultat revient dans un canal. Le monde applique les résultats sur
//! le thread principal uniquement, après vérification de l'`epoch` et du rayon.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use crate::voxel::chunk::{Chunk, ChunkPos};
use crate::world::generator::WorldGen;

/// Chunk généré par un worker, avec l'`epoch` et la position de la requête.
pub struct GeneratedChunk {
    pub epoch: u64,
    pub pos: ChunkPos,
    pub chunk: Chunk,
}

/// Compteurs d'un [`ChunkStreamer`] (diagnostic, tests et HUD F3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamStats {
    /// Nombre de threads du pool.
    pub workers: usize,
    /// Requêtes en attente dans le canal.
    pub queued: usize,
    /// Requêtes en cours de génération.
    pub in_flight: usize,
    /// Threads de travail encore actifs.
    pub active_workers: usize,
    /// Chunks générés depuis la création du pool.
    pub generated: u64,
    /// Durée moyenne de génération d'un chunk, en nanosecondes (0 sans mesure).
    pub average_generation_nanos: u64,
}

#[derive(Default)]
struct Counters {
    queued: AtomicUsize,
    in_flight: AtomicUsize,
    active_workers: AtomicUsize,
    generated: AtomicU64,
    total_generation_nanos: AtomicU64,
}

enum Request {
    Generate { epoch: u64, pos: ChunkPos },
    Shutdown,
}

/// Pool de threads qui génère des chunks à partir de requêtes `(epoch, position)`.
pub struct ChunkStreamer {
    request_tx: Sender<Request>,
    result_rx: Receiver<GeneratedChunk>,
    counters: Arc<Counters>,
    stop: Arc<AtomicBool>,
    handles: Vec<JoinHandle<()>>,
    workers: usize,
}

impl ChunkStreamer {
    /// Crée un pool avec `workers` threads (au moins 1).
    ///
    /// Panique si le système refuse de créer les threads ; utiliser [`ChunkStreamer::try_new`]
    /// pour le repli synchrone.
    pub fn new(generator: WorldGen, workers: usize) -> Self {
        Self::try_new(generator, workers).expect("création du pool de génération impossible")
    }

    /// Crée un pool de `workers` threads (au moins 1) et renvoie l'erreur système éventuelle.
    pub fn try_new(generator: WorldGen, workers: usize) -> io::Result<Self> {
        let workers = workers.max(1);
        let (request_tx, request_rx) = mpsc::channel::<Request>();
        let (result_tx, result_rx) = mpsc::channel::<GeneratedChunk>();
        let request_rx = Arc::new(Mutex::new(request_rx));
        let counters = Arc::new(Counters::default());
        let stop = Arc::new(AtomicBool::new(false));
        let mut handles = Vec::with_capacity(workers);

        for index in 0..workers {
            let generator = generator.clone();
            let request_rx = Arc::clone(&request_rx);
            let result_tx = result_tx.clone();
            let counters = Arc::clone(&counters);
            let worker_stop = Arc::clone(&stop);
            let handle = thread::Builder::new()
                .name(format!("aube-chunk-{index}"))
                .spawn(move || {
                    worker_loop(generator, request_rx, result_tx, counters, worker_stop)
                });
            match handle {
                Ok(handle) => handles.push(handle),
                Err(err) => {
                    // Aucune requête n'a été envoyée : fermer le canal suffit à arrêter les
                    // threads déjà lancés.
                    drop(request_tx);
                    for handle in handles {
                        let _ = handle.join();
                    }
                    return Err(err);
                }
            }
        }
        // Seuls les workers conservent des émetteurs de résultats.
        drop(result_tx);

        Ok(Self {
            request_tx,
            result_rx,
            counters,
            stop,
            handles,
            workers,
        })
    }

    /// Envoie une demande de génération. Sans effet si le pool est arrêté.
    pub fn request(&self, epoch: u64, pos: ChunkPos) {
        self.counters.queued.fetch_add(1, Ordering::SeqCst);
        if self
            .request_tx
            .send(Request::Generate { epoch, pos })
            .is_err()
        {
            self.counters.queued.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Récupère au plus `max` résultats déjà prêts, sans bloquer.
    pub fn try_collect(&self, max: usize) -> Vec<GeneratedChunk> {
        self.result_rx.try_iter().take(max).collect()
    }

    /// Instantané des compteurs du pool.
    pub fn stats(&self) -> StreamStats {
        let generated = self.counters.generated.load(Ordering::SeqCst);
        let total_nanos = self.counters.total_generation_nanos.load(Ordering::SeqCst);
        StreamStats {
            workers: self.workers,
            queued: self.counters.queued.load(Ordering::SeqCst),
            in_flight: self.counters.in_flight.load(Ordering::SeqCst),
            active_workers: self.counters.active_workers.load(Ordering::SeqCst),
            generated,
            average_generation_nanos: total_nanos.checked_div(generated).unwrap_or(0),
        }
    }
}

impl Drop for ChunkStreamer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for _ in 0..self.workers {
            let _ = self.request_tx.send(Request::Shutdown);
        }
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

fn worker_loop(
    generator: WorldGen,
    request_rx: Arc<Mutex<Receiver<Request>>>,
    result_tx: Sender<GeneratedChunk>,
    counters: Arc<Counters>,
    stop: Arc<AtomicBool>,
) {
    counters.active_workers.fetch_add(1, Ordering::SeqCst);
    loop {
        let request = {
            let guard = match request_rx.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.recv()
        };
        let Ok(request) = request else {
            break;
        };
        if stop.load(Ordering::SeqCst) {
            break;
        }
        match request {
            Request::Shutdown => break,
            Request::Generate { epoch, pos } => {
                counters.queued.fetch_sub(1, Ordering::SeqCst);
                counters.in_flight.fetch_add(1, Ordering::SeqCst);
                let started = Instant::now();
                let chunk = generator.generate_chunk(pos);
                let elapsed = started.elapsed().as_nanos() as u64;
                counters.in_flight.fetch_sub(1, Ordering::SeqCst);
                counters.generated.fetch_add(1, Ordering::SeqCst);
                counters
                    .total_generation_nanos
                    .fetch_add(elapsed, Ordering::SeqCst);
                if result_tx
                    .send(GeneratedChunk { epoch, pos, chunk })
                    .is_err()
                {
                    break;
                }
            }
        }
    }
    counters.active_workers.fetch_sub(1, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::chunk::CHUNK_SIZE_I;
    use crate::world::generator::{SPAWN_X, SPAWN_Z};
    use std::time::Duration;

    fn assert_send<T: Send>() {}

    #[test]
    fn streamer_is_send() {
        assert_send::<ChunkStreamer>();
    }

    fn sample_positions() -> Vec<ChunkPos> {
        let cx = SPAWN_X.div_euclid(CHUNK_SIZE_I);
        let cz = SPAWN_Z.div_euclid(CHUNK_SIZE_I);
        let mut positions = Vec::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                positions.push(ChunkPos::new(cx + dx, 1, cz + dz));
            }
        }
        positions
    }

    fn wait_for_results(
        streamer: &ChunkStreamer,
        expected: usize,
        timeout: Duration,
    ) -> Vec<GeneratedChunk> {
        let started = Instant::now();
        let mut collected = Vec::new();
        while collected.len() < expected && started.elapsed() < timeout {
            collected.extend(streamer.try_collect(expected - collected.len()));
            if collected.len() < expected {
                thread::sleep(Duration::from_millis(1));
            }
        }
        assert_eq!(
            collected.len(),
            expected,
            "résultats en {:?}, compteurs {:?}",
            started.elapsed(),
            streamer.stats()
        );
        collected
    }

    #[test]
    fn pool_generates_the_same_chunks_as_synchronous_generation() {
        let generator = WorldGen::new(2026);
        let positions = sample_positions();
        for workers in [1, 2, 4] {
            let streamer = ChunkStreamer::try_new(generator.clone(), workers).unwrap();
            for pos in &positions {
                streamer.request(9, *pos);
            }
            let mut collected =
                wait_for_results(&streamer, positions.len(), Duration::from_secs(30));
            assert_eq!(streamer.try_collect(usize::MAX).len(), 0);
            collected.sort_by_key(|generated| generated.pos);
            for generated in collected {
                assert_eq!(generated.epoch, 9);
                let expected = generator.generate_chunk(generated.pos);
                assert_eq!(
                    generated.chunk.blocks(),
                    expected.blocks(),
                    "chunk {:?} (workers = {workers})",
                    generated.pos
                );
                assert_eq!(generated.chunk.non_air_count(), expected.non_air_count());
            }
            let stats = streamer.stats();
            assert_eq!(stats.workers, workers);
            assert_eq!(stats.generated, positions.len() as u64);
            assert_eq!(stats.queued, 0);
            assert_eq!(stats.in_flight, 0);
        }
    }

    #[test]
    fn collect_respects_the_limit() {
        let generator = WorldGen::new(2026);
        let positions = sample_positions();
        let streamer = ChunkStreamer::new(generator, 2);
        for pos in &positions {
            streamer.request(3, *pos);
        }
        // Attend que tout soit prêt, puis collecte par petits paquets.
        let started = Instant::now();
        while streamer.stats().generated < positions.len() as u64
            && started.elapsed() < Duration::from_secs(30)
        {
            thread::sleep(Duration::from_millis(1));
        }
        let mut total = 0;
        loop {
            let batch = streamer.try_collect(2);
            if batch.is_empty() {
                break;
            }
            assert!(batch.len() <= 2);
            total += batch.len();
        }
        assert_eq!(total, positions.len());
    }

    #[test]
    fn drop_stops_and_joins_every_worker() {
        let generator = WorldGen::new(2026);
        let streamer = ChunkStreamer::new(generator, 3);
        let stats = streamer.stats();
        assert_eq!(stats.workers, 3);
        let counters = Arc::clone(&streamer.counters);
        // Des requêtes en attente n'empêchent pas l'arrêt propre.
        for pos in sample_positions() {
            streamer.request(1, pos);
        }
        drop(streamer);
        assert_eq!(
            counters.active_workers.load(Ordering::SeqCst),
            0,
            "tous les threads doivent être joints au Drop"
        );
    }
}
