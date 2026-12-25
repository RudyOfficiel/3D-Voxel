//! Audio : mixage, fondus et lecture des sons, ambiances et musiques (rodio).
//!
//! Le module sépare la logique testable (volumes par catégorie, fondus, transitions de
//! morceaux) du moteur de lecture. Sans périphérique de sortie (machine sans carte son,
//! serveur), le moteur passe en mode silencieux et journalise un avertissement : le jeu
//! continue de fonctionner.
//!
//! Les sons sont fournis sous forme d'octets WAV déjà chargés en mémoire (voir
//! [`AudioEngine::register`]) ; chaque lecture crée un lecteur éphémère qui se libère tout
//! seul à la fin du son. Les boucles (musique, ambiance) gardent un lecteur par piste et
//! sont libérées dès qu'elles s'arrêtent ou sont remplacées.

use std::collections::{HashMap, VecDeque};
use std::io::Cursor;

use rodio::mixer::Mixer;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

use crate::core::config::AudioConfig;

/// Nombre maximal d'événements sonores conservés dans l'historique de diagnostic.
const HISTORY_LIMIT: usize = 64;

/// Catégorie de son, chacune avec son volume et sa coupure dans [`AudioConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCategory {
    Music,
    Sfx,
    Ambient,
}

impl AudioCategory {
    /// Volume propre à la catégorie (0..=1), sans le volume général.
    pub fn volume(self, config: &AudioConfig) -> f32 {
        let value = match self {
            AudioCategory::Music => config.music,
            AudioCategory::Sfx => config.sfx,
            AudioCategory::Ambient => config.ambient,
        };
        if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Vrai si la catégorie ou le volume général est coupé.
    pub fn muted(self, config: &AudioConfig) -> bool {
        let category_muted = match self {
            AudioCategory::Music => config.music_muted,
            AudioCategory::Sfx => config.sfx_muted,
            AudioCategory::Ambient => config.ambient_muted,
        };
        config.master_muted || category_muted
    }
}

/// Volume effectif (0..=1) d'une catégorie : volume général × volume de la catégorie,
/// ou zéro si la catégorie ou le volume général est coupé.
pub fn effective_volume(config: &AudioConfig, category: AudioCategory) -> f32 {
    if category.muted(config) {
        return 0.0;
    }
    let master = if config.master.is_finite() {
        config.master.clamp(0.0, 1.0)
    } else {
        0.0
    };
    master * category.volume(config)
}

/// Fondu linéaire d'un gain entre `from` et `to` sur `duration` secondes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fade {
    elapsed: f32,
    duration: f32,
    from: f32,
    to: f32,
}

impl Fade {
    pub fn new(from: f32, to: f32, duration: f32) -> Self {
        let duration = if duration.is_finite() {
            duration.max(0.0)
        } else {
            0.0
        };
        Self {
            elapsed: 0.0,
            duration,
            from,
            to,
        }
    }

    /// Vrai quand le fondu est arrivé au bout.
    pub fn finished(&self) -> bool {
        self.elapsed >= self.duration
    }

    /// Gain courant.
    pub fn value(&self) -> f32 {
        if self.duration <= 0.0 {
            return self.to;
        }
        let t = (self.elapsed / self.duration).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * t
    }

    /// Avance le fondu de `dt` secondes.
    pub fn advance(&mut self, dt: f32) {
        if dt > 0.0 {
            self.elapsed = (self.elapsed + dt).min(self.duration);
        }
    }
}

/// État d'une boucle (musique ou ambiance) : morceau courant avec fondu entrant et morceau
/// sortant avec fondu sortant. Toute la logique de transition est ici, sans carte son.
#[derive(Debug)]
pub struct LoopChannelState {
    current: Option<&'static str>,
    outgoing: Option<&'static str>,
    current_gain: Fade,
    outgoing_gain: Fade,
}

impl Default for LoopChannelState {
    fn default() -> Self {
        Self {
            current: None,
            outgoing: None,
            current_gain: Fade::new(0.0, 1.0, 0.0),
            outgoing_gain: Fade::new(1.0, 0.0, 0.0),
        }
    }
}

impl LoopChannelState {
    /// Demande à jouer `key` (ou rien si `None`). Renvoie vrai si le morceau courant change.
    ///
    /// L'ancien morceau courant devient le morceau sortant : les deux fondus se croisent
    /// pendant `fade_seconds`, puis le sortant est arrêté.
    pub fn request(&mut self, key: Option<&'static str>, fade_seconds: f32) -> bool {
        if self.current == key {
            return false;
        }
        self.outgoing = self.current;
        self.outgoing_gain = Fade::new(self.current_gain.value(), 0.0, fade_seconds);
        self.current = key;
        self.current_gain = Fade::new(0.0, 1.0, fade_seconds);
        true
    }

    /// Avance les deux fondus de `dt` secondes et oublie le sortant une fois éteint.
    pub fn advance(&mut self, dt: f32) {
        self.current_gain.advance(dt);
        if self.outgoing.is_some() {
            self.outgoing_gain.advance(dt);
            if self.outgoing_gain.finished() {
                self.outgoing = None;
            }
        }
    }

    pub fn current(&self) -> Option<&'static str> {
        self.current
    }

    pub fn outgoing(&self) -> Option<&'static str> {
        self.outgoing
    }

    /// Gain (0..=1) du morceau courant, zéro s'il n'y en a pas.
    pub fn current_gain(&self) -> f32 {
        if self.current.is_some() {
            self.current_gain.value()
        } else {
            0.0
        }
    }

    /// Gain (0..=1) du morceau sortant, zéro s'il n'y en a pas.
    pub fn outgoing_gain(&self) -> f32 {
        if self.outgoing.is_some() {
            self.outgoing_gain.value().max(0.0)
        } else {
            0.0
        }
    }
}

/// Cue sonore effectivement déclenchée (diagnostic et tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayedCue {
    pub key: &'static str,
    pub category: AudioCategory,
}

/// Lecteurs actifs d'une boucle (courant et sortant).
#[derive(Default)]
struct LoopPlayers {
    current: Option<(&'static str, Player)>,
    outgoing: Option<(&'static str, Player)>,
}

/// Sortie audio réelle : périphérique, mixeur et lecteurs de boucles.
struct AudioBackend {
    _device: MixerDeviceSink,
    mixer: Mixer,
    music: LoopPlayers,
    ambient: LoopPlayers,
}

/// Décode un WAV en mémoire pour vérifier qu'il est lisible par le moteur audio.
pub fn validate_clip(bytes: &[u8]) -> bool {
    Decoder::new(Cursor::new(bytes.to_vec())).is_ok()
}

/// Moteur audio : sons ponctuels, ambiances et musiques avec volumes et fondus.
///
/// La sortie audio n'est ouverte qu'à la première utilisation réelle (son joué ou mise à jour
/// d'une trame), pas à la construction.
pub struct AudioEngine {
    config: AudioConfig,
    clips: HashMap<&'static str, &'static [u8]>,
    backend: Option<AudioBackend>,
    device_attempted: bool,
    music: LoopChannelState,
    ambient: LoopChannelState,
    history: VecDeque<PlayedCue>,
    missing_warned: Vec<&'static str>,
}

impl AudioEngine {
    /// Moteur audio ; la sortie audio par défaut est ouverte au premier usage. Sans
    /// périphérique, le moteur reste silencieux.
    pub fn new(config: AudioConfig) -> Self {
        Self {
            config,
            clips: HashMap::new(),
            backend: None,
            device_attempted: false,
            music: LoopChannelState::default(),
            ambient: LoopChannelState::default(),
            history: VecDeque::new(),
            missing_warned: Vec::new(),
        }
    }

    /// Moteur sans sortie audio (tests sans carte son, mode silencieux explicite).
    pub fn silent(config: AudioConfig) -> Self {
        Self {
            config,
            clips: HashMap::new(),
            backend: None,
            device_attempted: true,
            music: LoopChannelState::default(),
            ambient: LoopChannelState::default(),
            history: VecDeque::new(),
            missing_warned: Vec::new(),
        }
    }

    /// Vrai si une sortie audio réelle est ouverte.
    pub fn is_available(&self) -> bool {
        self.backend.is_some()
    }

    /// Ouvre la sortie audio au premier usage ; en cas d'échec, reste silencieux.
    fn ensure_backend(&mut self) {
        if self.device_attempted {
            return;
        }
        self.device_attempted = true;
        self.backend = match DeviceSinkBuilder::open_default_sink() {
            Ok(mut device) => {
                device.log_on_drop(false);
                let mixer = device.mixer().clone();
                log::info!(
                    "audio : sortie ouverte ({} canaux, {} Hz)",
                    device.config().channel_count(),
                    device.config().sample_rate()
                );
                Some(AudioBackend {
                    _device: device,
                    mixer,
                    music: LoopPlayers::default(),
                    ambient: LoopPlayers::default(),
                })
            }
            Err(err) => {
                log::warn!("audio indisponible ({err}) : le jeu continue en mode silencieux");
                None
            }
        };
    }

    pub fn config(&self) -> &AudioConfig {
        &self.config
    }

    /// Applique de nouveaux réglages (volumes et coupures) aux sons en cours.
    pub fn set_config(&mut self, config: AudioConfig) {
        self.config = config;
        if self.backend.is_some() {
            self.sync_backend();
        }
    }

    /// Enregistre des sons WAV en mémoire : `(clé, contenu du fichier)`.
    pub fn register(&mut self, clips: &[(&'static str, &'static [u8])]) {
        for (key, bytes) in clips {
            self.clips.insert(*key, *bytes);
        }
    }

    pub fn has_clip(&self, key: &str) -> bool {
        self.clips.contains_key(key)
    }

    /// Joue un son ponctuel (pas, minage, pose, créature…).
    ///
    /// `gain` est un multiplicateur (0..=2) ; le volume final dépend du volume général et
    /// de celui de la catégorie. Un son coupé ou inconnu n'est pas joué.
    pub fn play(&mut self, key: &'static str, category: AudioCategory, gain: f32) {
        let base = effective_volume(&self.config, category);
        let gain = if gain.is_finite() {
            gain.clamp(0.0, 2.0)
        } else {
            0.0
        };
        let volume = base * gain;
        if volume <= 0.0 {
            return;
        }
        let Some(bytes) = self.clips.get(key).copied() else {
            if !self.missing_warned.contains(&key) {
                self.missing_warned.push(key);
                log::warn!("son inconnu : « {key} »");
            }
            return;
        };
        if self.history.len() >= HISTORY_LIMIT {
            self.history.pop_front();
        }
        self.history.push_back(PlayedCue { key, category });
        self.ensure_backend();
        if let Some(backend) = self.backend.as_ref() {
            match Decoder::new(Cursor::new(bytes)) {
                Ok(decoder) => backend.mixer.add(decoder.amplify(volume)),
                Err(err) => log::warn!("décodage du son « {key} » impossible : {err}"),
            }
        }
    }

    /// Demande une musique (boucle) avec fondu enchaîné ; `None` arrête la musique.
    pub fn play_music(&mut self, key: Option<&'static str>, fade_seconds: f32) {
        if self.music.request(key, fade_seconds) {
            self.ensure_backend();
            self.sync_backend();
        }
    }

    /// Demande une ambiance (boucle) avec fondu enchaîné ; `None` arrête l'ambiance.
    pub fn play_ambient(&mut self, key: Option<&'static str>, fade_seconds: f32) {
        if self.ambient.request(key, fade_seconds) {
            self.ensure_backend();
            self.sync_backend();
        }
    }

    /// Avance les fondus et applique les volumes courants aux boucles.
    pub fn update(&mut self, dt: f32) {
        self.music.advance(dt);
        self.ambient.advance(dt);
        self.ensure_backend();
        self.sync_backend();
    }

    /// Musique courante (ou `None`).
    pub fn current_music(&self) -> Option<&'static str> {
        self.music.current()
    }

    /// Ambiance courante (ou `None`).
    pub fn current_ambient(&self) -> Option<&'static str> {
        self.ambient.current()
    }

    /// Morceau sortant de la musique (fondu sortant en cours), s'il y en a un.
    pub fn music_outgoing(&self) -> Option<&'static str> {
        self.music.outgoing()
    }

    /// Morceau sortant de l'ambiance (fondu sortant en cours), s'il y en a un.
    pub fn ambient_outgoing(&self) -> Option<&'static str> {
        self.ambient.outgoing()
    }

    /// Gain courant de la musique (fondu entrant, 0..=1).
    pub fn music_gain(&self) -> f32 {
        self.music.current_gain()
    }

    /// Gain courant de l'ambiance (fondu entrant, 0..=1).
    pub fn ambient_gain(&self) -> f32 {
        self.ambient.current_gain()
    }

    /// Historique récent des sons déclenchés (les plus anciens d'abord).
    pub fn history(&self) -> &VecDeque<PlayedCue> {
        &self.history
    }

    /// Dernier son déclenché, s'il y en a un.
    pub fn last_played(&self) -> Option<PlayedCue> {
        self.history.back().copied()
    }

    /// Vide l'historique de diagnostic.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Met les lecteurs réels en accord avec l'état des boucles et des volumes.
    fn sync_backend(&mut self) {
        let Some(backend) = self.backend.as_mut() else {
            return;
        };
        sync_loop(
            &self.music,
            &mut backend.music,
            &backend.mixer,
            &self.clips,
            &self.config,
            AudioCategory::Music,
        );
        sync_loop(
            &self.ambient,
            &mut backend.ambient,
            &backend.mixer,
            &self.clips,
            &self.config,
            AudioCategory::Ambient,
        );
    }
}

/// Démarre une boucle infinie à partir d'un WAV (volume initial nul, réglé ensuite).
fn start_loop(mixer: &Mixer, bytes: &'static [u8]) -> Result<Player, rodio::decoder::DecoderError> {
    let decoder = Decoder::new(Cursor::new(bytes))?;
    let player = Player::connect_new(mixer);
    player.append(decoder.repeat_infinite());
    player.set_volume(0.0);
    Ok(player)
}

/// Aligne les lecteurs d'une boucle sur son état (morceau courant, sortant, gains).
fn sync_loop(
    state: &LoopChannelState,
    players: &mut LoopPlayers,
    mixer: &Mixer,
    clips: &HashMap<&'static str, &'static [u8]>,
    config: &AudioConfig,
    category: AudioCategory,
) {
    // 1. Le sortant attendu n'est plus celui qui joue : on arrête l'ancien.
    if players.outgoing.as_ref().map(|(key, _)| *key) != state.outgoing() {
        players.outgoing = None;
    }
    // 2. L'ancien courant devient le sortant ; le nouveau courant démarre à volume nul.
    let wanted = state.current();
    if players.current.as_ref().map(|(key, _)| *key) != wanted {
        if let Some((old_key, old_player)) = players.current.take()
            && state.outgoing() == Some(old_key)
        {
            players.outgoing = Some((old_key, old_player));
        }
        if let Some(key) = wanted {
            match clips.get(key).copied() {
                Some(bytes) => match start_loop(mixer, bytes) {
                    Ok(player) => players.current = Some((key, player)),
                    Err(err) => log::warn!("boucle « {key} » illisible : {err}"),
                },
                None => log::warn!("boucle inconnue : « {key} »"),
            }
        }
    }
    // 3. Filet : plus de sortant demandé, plus de lecteur sortant.
    if state.outgoing().is_none() {
        players.outgoing = None;
    }
    // 4. Volumes courants.
    let category_volume = effective_volume(config, category);
    if let Some((_, player)) = players.current.as_ref() {
        player.set_volume(state.current_gain() * category_volume);
    }
    if let Some((_, player)) = players.outgoing.as_ref() {
        player.set_volume(state.outgoing_gain() * category_volume);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> AudioConfig {
        AudioConfig::default()
    }

    #[test]
    fn effective_volume_applies_master_and_category() {
        let mut cfg = config();
        cfg.master = 0.5;
        cfg.music = 0.6;
        cfg.sfx = 0.8;
        cfg.ambient = 0.7;
        assert!((effective_volume(&cfg, AudioCategory::Music) - 0.3).abs() < 1e-6);
        assert!((effective_volume(&cfg, AudioCategory::Sfx) - 0.4).abs() < 1e-6);
        assert!((effective_volume(&cfg, AudioCategory::Ambient) - 0.35).abs() < 1e-6);
    }

    #[test]
    fn each_category_can_be_muted_independently() {
        let mut cfg = config();
        cfg.music_muted = true;
        assert_eq!(effective_volume(&cfg, AudioCategory::Music), 0.0);
        assert!(effective_volume(&cfg, AudioCategory::Sfx) > 0.0);
        assert!(effective_volume(&cfg, AudioCategory::Ambient) > 0.0);

        let mut cfg = config();
        cfg.sfx_muted = true;
        assert_eq!(effective_volume(&cfg, AudioCategory::Sfx), 0.0);
        assert!(effective_volume(&cfg, AudioCategory::Music) > 0.0);

        let mut cfg = config();
        cfg.ambient_muted = true;
        assert_eq!(effective_volume(&cfg, AudioCategory::Ambient), 0.0);

        let mut cfg = config();
        cfg.master_muted = true;
        for category in [
            AudioCategory::Music,
            AudioCategory::Sfx,
            AudioCategory::Ambient,
        ] {
            assert_eq!(effective_volume(&cfg, category), 0.0);
        }
    }

    #[test]
    fn invalid_volumes_are_treated_as_zero() {
        let mut cfg = config();
        cfg.master = f32::NAN;
        assert_eq!(effective_volume(&cfg, AudioCategory::Sfx), 0.0);
        let mut cfg = config();
        cfg.sfx = 9.0;
        cfg.master = 1.0;
        assert_eq!(effective_volume(&cfg, AudioCategory::Sfx), 1.0);
    }

    #[test]
    fn fade_is_linear_and_clamps_at_the_end() {
        let mut fade = Fade::new(1.0, 0.0, 2.0);
        assert!((fade.value() - 1.0).abs() < 1e-6);
        fade.advance(1.0);
        assert!((fade.value() - 0.5).abs() < 1e-6);
        assert!(!fade.finished());
        fade.advance(5.0);
        assert!(fade.finished());
        assert_eq!(fade.value(), 0.0);

        // Durée nulle : le fondu vaut immédiatement la cible.
        let instant = Fade::new(0.0, 1.0, 0.0);
        assert!(instant.finished());
        assert_eq!(instant.value(), 1.0);
    }

    #[test]
    fn loop_channel_crossfades_between_tracks() {
        let mut channel = LoopChannelState::default();
        assert!(!channel.request(None, 1.0));
        assert!(channel.request(Some("jour"), 2.0));
        assert_eq!(channel.current(), Some("jour"));
        assert_eq!(channel.outgoing(), None);
        assert_eq!(channel.current_gain(), 0.0);

        channel.advance(1.0);
        assert!((channel.current_gain() - 0.5).abs() < 1e-6);
        // Demander le même morceau ne relance rien.
        assert!(!channel.request(Some("jour"), 2.0));

        // Changement de morceau : fondu croisé.
        assert!(channel.request(Some("nuit"), 2.0));
        assert_eq!(channel.current(), Some("nuit"));
        assert_eq!(channel.outgoing(), Some("jour"));
        assert_eq!(channel.current_gain(), 0.0);
        assert!((channel.outgoing_gain() - 0.5).abs() < 1e-6);

        channel.advance(1.0);
        assert!((channel.current_gain() - 0.5).abs() < 1e-6);
        assert!((channel.outgoing_gain() - 0.25).abs() < 1e-6);
        assert_eq!(channel.outgoing(), Some("jour"));

        channel.advance(1.0);
        assert_eq!(channel.current_gain(), 1.0);
        assert_eq!(channel.outgoing(), None);
        assert_eq!(channel.outgoing_gain(), 0.0);

        // Arrêt : le morceau courant sort en fondu puis disparaît.
        assert!(channel.request(None, 1.0));
        assert_eq!(channel.current(), None);
        assert_eq!(channel.outgoing(), Some("nuit"));
        channel.advance(1.0);
        assert_eq!(channel.outgoing(), None);
    }

    #[test]
    fn silent_engine_records_played_cues_and_respects_mutes() {
        let mut engine = AudioEngine::silent(config());
        assert!(!engine.is_available());
        engine.register(&[("pas", b"contenu"), ("clic", b"contenu")]);

        engine.play("pas", AudioCategory::Sfx, 1.0);
        assert_eq!(
            engine.last_played(),
            Some(PlayedCue {
                key: "pas",
                category: AudioCategory::Sfx
            })
        );
        // Son inconnu : ignoré.
        engine.play("inconnu", AudioCategory::Sfx, 1.0);
        assert_eq!(engine.history().len(), 1);

        // Catégorie coupée : plus rien n'est joué.
        let mut cfg = config();
        cfg.sfx_muted = true;
        engine.set_config(cfg.clone());
        engine.play("pas", AudioCategory::Sfx, 1.0);
        assert_eq!(engine.history().len(), 1);

        // Volume général à zéro : tout est muet.
        cfg.sfx_muted = false;
        cfg.master = 0.0;
        engine.set_config(cfg.clone());
        engine.play("clic", AudioCategory::Sfx, 1.0);
        assert_eq!(engine.history().len(), 1);

        // Gain nul : pas de lecture.
        engine.set_config(config());
        engine.play("clic", AudioCategory::Sfx, 0.0);
        assert_eq!(engine.history().len(), 1);
        engine.play("clic", AudioCategory::Sfx, 1.0);
        assert_eq!(engine.history().len(), 2);
        engine.play("pas", AudioCategory::Ambient, 1.0);
        assert_eq!(
            engine.last_played(),
            Some(PlayedCue {
                key: "pas",
                category: AudioCategory::Ambient
            })
        );
    }

    /// Petit WAV PCM 16 bits mono valide, construit à la main pour les tests.
    fn minimal_wav() -> Vec<u8> {
        let samples: [i16; 8] = [0, 1000, -1000, 2000, -2000, 500, -500, 0];
        let data_len = (samples.len() * 2) as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&22050u32.to_le_bytes());
        out.extend_from_slice(&44100u32.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            out.extend_from_slice(&sample.to_le_bytes());
        }
        out
    }

    #[test]
    fn validate_clip_accepts_wav_and_rejects_garbage() {
        assert!(validate_clip(&minimal_wav()));
        assert!(!validate_clip(b"pas un fichier wav"));
        assert!(!validate_clip(&[]));
    }

    #[test]
    fn silent_engine_tracks_music_and_ambient_transitions() {
        let mut engine = AudioEngine::silent(config());
        engine.play_music(Some("musique_jour"), 4.0);
        engine.play_ambient(Some("foret_jour"), 6.0);
        assert_eq!(engine.current_music(), Some("musique_jour"));
        assert_eq!(engine.current_ambient(), Some("foret_jour"));

        engine.update(2.0);
        assert!((engine.music_gain() - 0.5).abs() < 1e-6);
        assert!((engine.ambient_gain() - 2.0 / 6.0).abs() < 1e-5);

        engine.play_music(Some("musique_nuit"), 4.0);
        assert_eq!(engine.current_music(), Some("musique_nuit"));
        assert_eq!(engine.music.outgoing(), Some("musique_jour"));
        engine.update(4.0);
        assert_eq!(engine.music_gain(), 1.0);
        assert_eq!(engine.music.outgoing(), None);
        assert_eq!(engine.current_ambient(), Some("foret_jour"));

        engine.play_music(None, 1.0);
        engine.update(1.0);
        assert_eq!(engine.current_music(), None);
        assert_eq!(engine.music_gain(), 0.0);
    }
}
