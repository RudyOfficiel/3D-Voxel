//! Statistiques de trame : temps de trame, moyenne glissante et phases mesurées.
//!
//! La fenêtre glissante est un tableau fixe de 120 entrées : aucun allocation n'est faite
//! pendant la boucle de jeu.

/// Nombre de trames conservées dans la fenêtre glissante.
pub const FRAME_WINDOW: usize = 120;

/// Mesures d'une trame et statistiques glissantes (durées en millisecondes).
#[derive(Debug, Clone, Copy)]
pub struct FrameMetrics {
    samples_ms: [f32; FRAME_WINDOW],
    cursor: usize,
    sample_count: usize,
    frame_ms: f32,
    average_ms: f32,
    max_ms: f32,
    simulation_ms: f32,
    streaming_ms: f32,
    meshing_ms: f32,
    upload_ms: f32,
}

impl Default for FrameMetrics {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameMetrics {
    /// Crée des statistiques vides.
    pub fn new() -> Self {
        Self {
            samples_ms: [0.0; FRAME_WINDOW],
            cursor: 0,
            sample_count: 0,
            frame_ms: 0.0,
            average_ms: 0.0,
            max_ms: 0.0,
            simulation_ms: 0.0,
            streaming_ms: 0.0,
            meshing_ms: 0.0,
            upload_ms: 0.0,
        }
    }

    /// Enregistre une trame et ses phases (durées en millisecondes).
    ///
    /// Les valeurs négatives ou non finies sont ramenées à zéro. La moyenne et le maximum
    /// sont recalculés sur les `FRAME_WINDOW` dernières trames.
    pub fn record(
        &mut self,
        frame_ms: f32,
        simulation_ms: f32,
        streaming_ms: f32,
        meshing_ms: f32,
        upload_ms: f32,
    ) {
        let frame = sanitize_ms(frame_ms);
        self.frame_ms = frame;
        self.simulation_ms = sanitize_ms(simulation_ms);
        self.streaming_ms = sanitize_ms(streaming_ms);
        self.meshing_ms = sanitize_ms(meshing_ms);
        self.upload_ms = sanitize_ms(upload_ms);

        self.samples_ms[self.cursor] = frame;
        self.cursor = (self.cursor + 1) % FRAME_WINDOW;
        self.sample_count = (self.sample_count + 1).min(FRAME_WINDOW);

        let mut sum = 0.0f32;
        let mut max = 0.0f32;
        for &sample in &self.samples_ms[..self.sample_count] {
            sum += sample;
            if sample > max {
                max = sample;
            }
        }
        self.average_ms = sum / self.sample_count as f32;
        self.max_ms = max;
    }

    /// Durée de la dernière trame (ms).
    pub fn frame_ms(&self) -> f32 {
        self.frame_ms
    }

    /// Images par seconde de la dernière trame.
    pub fn fps(&self) -> f32 {
        if self.frame_ms > 0.0 {
            1000.0 / self.frame_ms
        } else {
            0.0
        }
    }

    /// Moyenne des temps de trame sur la fenêtre glissante (ms).
    pub fn average_ms(&self) -> f32 {
        self.average_ms
    }

    /// Maximum des temps de trame sur la fenêtre glissante (ms).
    pub fn max_ms(&self) -> f32 {
        self.max_ms
    }

    /// Temps de simulation de la dernière trame (ms).
    pub fn simulation_ms(&self) -> f32 {
        self.simulation_ms
    }

    /// Temps de streaming de la dernière trame (ms).
    pub fn streaming_ms(&self) -> f32 {
        self.streaming_ms
    }

    /// Temps de maillage CPU de la dernière trame (ms).
    pub fn meshing_ms(&self) -> f32 {
        self.meshing_ms
    }

    /// Temps d'envoi des maillages au GPU de la dernière trame (ms).
    pub fn upload_ms(&self) -> f32 {
        self.upload_ms
    }

    /// Nombre de trames actuellement dans la fenêtre.
    pub fn sample_count(&self) -> usize {
        self.sample_count
    }
}

fn sanitize_ms(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_metrics_follow_a_sliding_window() {
        let mut metrics = FrameMetrics::new();
        for _ in 0..FRAME_WINDOW {
            metrics.record(16.0, 1.5, 0.5, 0.25, 0.75);
        }
        assert_eq!(metrics.sample_count(), FRAME_WINDOW);
        assert!((metrics.average_ms() - 16.0).abs() < 1e-4);
        assert!((metrics.max_ms() - 16.0).abs() < 1e-4);
        assert!((metrics.fps() - 62.5).abs() < 1e-3);
        assert_eq!(metrics.simulation_ms(), 1.5);
        assert_eq!(metrics.streaming_ms(), 0.5);
        assert_eq!(metrics.meshing_ms(), 0.25);
        assert_eq!(metrics.upload_ms(), 0.75);

        // Une trame lente entre dans la fenêtre, puis en sort après FRAME_WINDOW trames.
        metrics.record(100.0, 0.0, 0.0, 0.0, 0.0);
        let expected = (16.0 * (FRAME_WINDOW - 1) as f32 + 100.0) / FRAME_WINDOW as f32;
        assert!((metrics.average_ms() - expected).abs() < 1e-3);
        assert_eq!(metrics.max_ms(), 100.0);
        for _ in 0..FRAME_WINDOW {
            metrics.record(16.0, 0.0, 0.0, 0.0, 0.0);
        }
        assert!((metrics.average_ms() - 16.0).abs() < 1e-3);
        assert!((metrics.max_ms() - 16.0).abs() < 1e-3);
    }

    #[test]
    fn frame_metrics_sanitize_invalid_values() {
        let mut metrics = FrameMetrics::new();
        metrics.record(f32::NAN, -5.0, f32::INFINITY, 2.0, f32::NAN);
        assert_eq!(metrics.frame_ms(), 0.0);
        assert_eq!(metrics.fps(), 0.0);
        assert_eq!(metrics.simulation_ms(), 0.0);
        assert_eq!(metrics.streaming_ms(), 0.0);
        assert_eq!(metrics.meshing_ms(), 2.0);
        assert_eq!(metrics.upload_ms(), 0.0);
        assert!(metrics.average_ms().is_finite() && metrics.max_ms().is_finite());
    }
}
