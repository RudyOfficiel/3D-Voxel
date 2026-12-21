//! Horloge du jeu : delta-temps borné, temps écoulé et FPS lissés.

use std::time::Instant;

/// Pas de temps maximal accepté (en secondes). Évite les sauts de physique après une pause.
pub const MAX_DELTA: f32 = 0.1;

/// Fournit le temps de jeu à chaque trame.
#[derive(Debug)]
pub struct Time {
    start: Instant,
    last: Instant,
    delta: f32,
    elapsed: f64,
    frames: u64,
    fps_window_time: f32,
    fps_window_frames: u32,
    fps: f32,
}

impl Default for Time {
    fn default() -> Self {
        Self::new()
    }
}

impl Time {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            start: now,
            last: now,
            delta: 0.0,
            elapsed: 0.0,
            frames: 0,
            fps_window_time: 0.0,
            fps_window_frames: 0,
            fps: 0.0,
        }
    }

    /// Avance l'horloge et renvoie le delta-temps (secondes), borné à [`MAX_DELTA`].
    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let raw = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        self.advance(raw)
    }

    /// Avance l'horloge d'une durée fournie (utile pour les tests et les outils).
    pub fn advance(&mut self, raw_delta: f32) -> f32 {
        let delta = raw_delta.clamp(0.0, MAX_DELTA);
        self.delta = delta;
        self.elapsed += delta as f64;
        self.frames += 1;

        // FPS lissés sur des fenêtres de 0,5 seconde.
        self.fps_window_time += delta;
        self.fps_window_frames += 1;
        if self.fps_window_time >= 0.5 {
            self.fps = self.fps_window_frames as f32 / self.fps_window_time;
            self.fps_window_time = 0.0;
            self.fps_window_frames = 0;
        }
        delta
    }

    /// Delta-temps de la dernière trame (secondes).
    pub fn delta(&self) -> f32 {
        self.delta
    }

    /// Temps de jeu écoulé depuis le démarrage de l'horloge (secondes).
    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    /// Nombre de trames comptabilisées.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Images par seconde lissées.
    pub fn fps(&self) -> f32 {
        self.fps
    }

    /// Temps réel écoulé depuis la création (secondes), sans borne.
    pub fn real_elapsed(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_is_clamped() {
        let mut time = Time::new();
        assert_eq!(time.advance(5.0), MAX_DELTA);
        assert_eq!(time.advance(-1.0), 0.0);
        assert_eq!(time.frames(), 2);
    }

    #[test]
    fn fps_is_computed_over_a_window() {
        let mut time = Time::new();
        for _ in 0..30 {
            time.advance(1.0 / 60.0);
        }
        assert!((time.fps() - 60.0).abs() < 0.5, "fps = {}", time.fps());
    }
}
