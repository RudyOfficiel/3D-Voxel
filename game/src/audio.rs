//! Direction audio du jeu : sons intégrés, choix des sons selon les événements et
//! l'environnement, ambiances et musiques jour/nuit.
//!
//! Les WAV sont intégrés dans l'exécutable (`include_bytes!`) pour qu'un double-clic sur
//! `astralith.exe` fonctionne sans dossier d'assets à côté. Ils sont générés par
//! `tools/generate_audio.py` (ressources originales du projet).

use aube_engine::audio::{AudioCategory, AudioEngine};
use aube_engine::core::config::AudioConfig;
use aube_engine::voxel::block::Block;

use crate::gameplay::creature::CreatureKind;

/// Durée du fondu enchaîné entre deux musiques (secondes).
const MUSIC_FADE: f32 = 4.0;
/// Durée du fondu enchaîné entre deux ambiances (secondes).
const AMBIENT_FADE: f32 = 5.0;

/// Tous les sons et musiques du jeu, intégrés à l'exécutable.
pub const CLIPS: &[(&str, &[u8])] = &[
    // Pas.
    (
        "step_grass",
        include_bytes!("../../assets/sounds/step_grass.wav"),
    ),
    (
        "step_dirt",
        include_bytes!("../../assets/sounds/step_dirt.wav"),
    ),
    (
        "step_sand",
        include_bytes!("../../assets/sounds/step_sand.wav"),
    ),
    (
        "step_stone",
        include_bytes!("../../assets/sounds/step_stone.wav"),
    ),
    (
        "step_wood",
        include_bytes!("../../assets/sounds/step_wood.wav"),
    ),
    (
        "step_leaves",
        include_bytes!("../../assets/sounds/step_leaves.wav"),
    ),
    // Joueur.
    ("jump", include_bytes!("../../assets/sounds/jump.wav")),
    ("land", include_bytes!("../../assets/sounds/land.wav")),
    (
        "mine_tick",
        include_bytes!("../../assets/sounds/mine_tick.wav"),
    ),
    (
        "break_soft",
        include_bytes!("../../assets/sounds/break_soft.wav"),
    ),
    (
        "break_wood",
        include_bytes!("../../assets/sounds/break_wood.wav"),
    ),
    (
        "break_stone",
        include_bytes!("../../assets/sounds/break_stone.wav"),
    ),
    (
        "place_soft",
        include_bytes!("../../assets/sounds/place_soft.wav"),
    ),
    (
        "place_wood",
        include_bytes!("../../assets/sounds/place_wood.wav"),
    ),
    (
        "place_stone",
        include_bytes!("../../assets/sounds/place_stone.wav"),
    ),
    ("eat", include_bytes!("../../assets/sounds/eat.wav")),
    ("hurt", include_bytes!("../../assets/sounds/hurt.wav")),
    ("pickup", include_bytes!("../../assets/sounds/pickup.wav")),
    ("craft", include_bytes!("../../assets/sounds/craft.wav")),
    (
        "interact",
        include_bytes!("../../assets/sounds/interact.wav"),
    ),
    ("feed", include_bytes!("../../assets/sounds/feed.wav")),
    (
        "harvest_wool",
        include_bytes!("../../assets/sounds/harvest_wool.wav"),
    ),
    ("breed", include_bytes!("../../assets/sounds/breed.wav")),
    // Créatures.
    (
        "sylvain_call",
        include_bytes!("../../assets/sounds/sylvain_call.wav"),
    ),
    (
        "sylvain_hit",
        include_bytes!("../../assets/sounds/sylvain_hit.wav"),
    ),
    (
        "roncier_growl",
        include_bytes!("../../assets/sounds/roncier_growl.wav"),
    ),
    (
        "roncier_hit",
        include_bytes!("../../assets/sounds/roncier_hit.wav"),
    ),
    // Ambiances (boucles).
    (
        "ambient_day",
        include_bytes!("../../assets/sounds/ambient_day.wav"),
    ),
    (
        "ambient_night",
        include_bytes!("../../assets/sounds/ambient_night.wav"),
    ),
    // Musiques (boucles).
    (
        "music_day",
        include_bytes!("../../assets/music/music_day.wav"),
    ),
    (
        "music_night",
        include_bytes!("../../assets/music/music_night.wav"),
    ),
];

/// Événements de jeu qui produisent un son.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameEvent {
    /// Pas du joueur sur le bloc foulé.
    Step(Block),
    Jump,
    Land,
    /// Coup porté pendant le minage d'un bloc.
    MineTick(Block),
    /// Bloc cassé et ramassé.
    BreakBlock(Block),
    /// Bloc posé.
    PlaceBlock(Block),
    /// Objet fabriqué.
    Craft,
    /// Le joueur est blessé.
    Hurt,
    /// Objet(s) ramassé(s) au sol.
    Pickup,
    /// Le joueur a mangé un aliment.
    Eat,
    /// Le joueur a nourri un Sylvain.
    Feed,
    /// Le joueur a tondu un Sylvain.
    HarvestWool,
    /// Un petit Sylvain est né.
    Breed,
    /// Coup porté à une créature.
    CreatureHit(CreatureKind),
    /// Créature tuée.
    CreatureKilled(CreatureKind),
}

/// Son de pas correspondant au bloc foulé.
pub fn step_sound(block: Block) -> &'static str {
    match block {
        Block::Grass => "step_grass",
        Block::Dirt => "step_dirt",
        Block::Sand => "step_sand",
        Block::Stone
        | Block::Bedrock
        | Block::Sandstone
        | Block::CoalOre
        | Block::IronOre
        | Block::CopperOre
        | Block::GoldOre => "step_stone",
        Block::Log | Block::Planks | Block::CraftingTable | Block::Chest => "step_wood",
        Block::Leaves => "step_leaves",
        Block::Water | Block::Air => "step_dirt",
    }
}

/// Son de casse correspondant au bloc cassé.
pub fn break_sound(block: Block) -> &'static str {
    match block {
        Block::Stone
        | Block::Bedrock
        | Block::Sandstone
        | Block::CoalOre
        | Block::IronOre
        | Block::CopperOre
        | Block::GoldOre => "break_stone",
        Block::Log | Block::Planks | Block::CraftingTable | Block::Chest => "break_wood",
        _ => "break_soft",
    }
}

/// Son de pose correspondant au bloc posé.
pub fn place_sound(block: Block) -> &'static str {
    match block {
        Block::Stone
        | Block::Bedrock
        | Block::Sandstone
        | Block::CoalOre
        | Block::IronOre
        | Block::CopperOre
        | Block::GoldOre => "place_stone",
        Block::Log | Block::Planks | Block::CraftingTable | Block::Chest => "place_wood",
        _ => "place_soft",
    }
}

/// Ambiance et musique à jouer : jour ou nuit.
pub fn ambience_keys(night: bool) -> (&'static str, &'static str) {
    if night {
        ("ambient_night", "music_night")
    } else {
        ("ambient_day", "music_day")
    }
}

/// Son et gain (multiplicateur) associés à un événement de jeu.
pub fn event_cue(event: GameEvent) -> (&'static str, f32) {
    match event {
        GameEvent::Step(block) => (step_sound(block), 0.55),
        GameEvent::Jump => ("jump", 0.6),
        GameEvent::Land => ("land", 0.7),
        GameEvent::MineTick(_) => ("mine_tick", 0.5),
        GameEvent::BreakBlock(block) => (break_sound(block), 0.75),
        GameEvent::PlaceBlock(block) => (place_sound(block), 0.7),
        GameEvent::Craft => ("craft", 0.8),
        GameEvent::Hurt => ("hurt", 0.9),
        GameEvent::Pickup => ("pickup", 0.6),
        GameEvent::Eat => ("eat", 0.8),
        GameEvent::Feed => ("feed", 0.75),
        GameEvent::HarvestWool => ("harvest_wool", 0.75),
        GameEvent::Breed => ("breed", 0.7),
        GameEvent::CreatureHit(CreatureKind::Sylvain) => ("sylvain_hit", 0.7),
        GameEvent::CreatureHit(CreatureKind::Roncier) => ("roncier_hit", 0.8),
        GameEvent::CreatureKilled(CreatureKind::Sylvain) => ("sylvain_call", 0.6),
        GameEvent::CreatureKilled(CreatureKind::Roncier) => ("roncier_growl", 0.7),
    }
}

/// Direction audio du jeu : moteur audio du moteur, événements et ambiance jour/nuit.
pub struct AudioDirector {
    engine: AudioEngine,
    /// Dernier état jour/nuit demandé (`None` avant la première demande).
    night: Option<bool>,
}

impl AudioDirector {
    /// Crée la direction audio ; la sortie audio s'ouvre au premier usage réel.
    pub fn new(config: AudioConfig) -> Self {
        let mut engine = AudioEngine::new(config);
        engine.register(CLIPS);
        Self {
            engine,
            night: None,
        }
    }

    /// Direction audio sans sortie son (tests).
    #[cfg(test)]
    pub fn silent(config: AudioConfig) -> Self {
        let mut engine = AudioEngine::silent(config);
        engine.register(CLIPS);
        Self {
            engine,
            night: None,
        }
    }

    /// Applique de nouveaux réglages audio (volumes, coupures).
    /// Utilisé par l'écran de paramètres et les tests.
    pub fn set_config(&mut self, config: AudioConfig) {
        self.engine.set_config(config);
    }

    /// Met à jour l'ambiance et la musique selon le jour ou la nuit. Les changements se
    /// font en fondu enchaîné.
    pub fn set_night(&mut self, night: bool) {
        if self.night == Some(night) {
            return;
        }
        self.night = Some(night);
        let (ambient, music) = ambience_keys(night);
        self.engine.play_ambient(Some(ambient), AMBIENT_FADE);
        self.engine.play_music(Some(music), MUSIC_FADE);
    }

    /// Avance les fondus audio.
    pub fn update(&mut self, dt: f32) {
        self.engine.update(dt);
    }

    /// Joue le son d'un événement (s'il n'est pas coupé par les réglages).
    pub fn handle_event(&mut self, event: GameEvent) {
        let (key, gain) = event_cue(event);
        self.engine.play(key, AudioCategory::Sfx, gain);
    }

    /// Joue les sons d'une liste d'événements dans l'ordre.
    pub fn handle_events(&mut self, events: &[GameEvent]) {
        for &event in events {
            self.handle_event(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_sounds_follow_block_material() {
        assert_eq!(step_sound(Block::Grass), "step_grass");
        assert_eq!(step_sound(Block::Dirt), "step_dirt");
        assert_eq!(step_sound(Block::Sand), "step_sand");
        assert_eq!(step_sound(Block::Stone), "step_stone");
        assert_eq!(step_sound(Block::Log), "step_wood");
        assert_eq!(step_sound(Block::Planks), "step_wood");
        assert_eq!(step_sound(Block::CraftingTable), "step_wood");
        assert_eq!(step_sound(Block::Leaves), "step_leaves");
        assert_eq!(break_sound(Block::Stone), "break_stone");
        assert_eq!(break_sound(Block::Log), "break_wood");
        assert_eq!(break_sound(Block::Grass), "break_soft");
        assert_eq!(place_sound(Block::Stone), "place_stone");
        assert_eq!(place_sound(Block::Planks), "place_wood");
        assert_eq!(place_sound(Block::Dirt), "place_soft");
        for ore in [
            Block::CoalOre,
            Block::IronOre,
            Block::CopperOre,
            Block::GoldOre,
        ] {
            assert_eq!(step_sound(ore), "step_stone");
            assert_eq!(break_sound(ore), "break_stone");
            assert_eq!(place_sound(ore), "place_stone");
        }
    }

    #[test]
    fn every_event_maps_to_a_registered_clip() {
        let mut director = AudioDirector::silent(AudioConfig::default());
        let events = [
            GameEvent::Step(Block::Grass),
            GameEvent::Jump,
            GameEvent::Land,
            GameEvent::MineTick(Block::Stone),
            GameEvent::BreakBlock(Block::Stone),
            GameEvent::PlaceBlock(Block::Dirt),
            GameEvent::Craft,
            GameEvent::Hurt,
            GameEvent::Pickup,
            GameEvent::Eat,
            GameEvent::Feed,
            GameEvent::HarvestWool,
            GameEvent::Breed,
            GameEvent::CreatureHit(CreatureKind::Sylvain),
            GameEvent::CreatureHit(CreatureKind::Roncier),
            GameEvent::CreatureKilled(CreatureKind::Sylvain),
            GameEvent::CreatureKilled(CreatureKind::Roncier),
        ];
        for event in events {
            let (key, gain) = event_cue(event);
            assert!(director.engine.has_clip(key), "son manquant : {key}");
            assert!(gain > 0.0);
            director.handle_event(event);
            assert_eq!(
                director.engine.last_played().map(|cue| cue.key),
                Some(key),
                "événement {event:?}"
            );
        }
        for (ambient, music) in [ambience_keys(false), ambience_keys(true)] {
            assert!(
                director.engine.has_clip(ambient),
                "ambiance manquante : {ambient}"
            );
            assert!(
                director.engine.has_clip(music),
                "musique manquante : {music}"
            );
        }
    }

    #[test]
    fn all_embedded_clips_are_valid_wav() {
        for (key, bytes) in CLIPS {
            assert!(
                aube_engine::audio::validate_clip(bytes),
                "WAV invalide pour « {key} »"
            );
        }
    }

    #[test]
    fn day_and_night_crossfade_music_and_ambience() {
        let mut director = AudioDirector::silent(AudioConfig::default());
        director.set_night(false);
        assert_eq!(director.engine.current_music(), Some("music_day"));
        assert_eq!(director.engine.current_ambient(), Some("ambient_day"));
        assert_eq!(director.engine.music_gain(), 0.0);

        director.update(2.0);
        assert!((director.engine.music_gain() - 0.5).abs() < 1e-6);
        assert!(director.engine.ambient_gain() > 0.0);

        // La nuit : fondu enchaîné vers les pistes nocturnes.
        director.set_night(true);
        assert_eq!(director.engine.current_music(), Some("music_night"));
        assert_eq!(director.engine.current_ambient(), Some("ambient_night"));
        assert_eq!(director.engine.music_outgoing(), Some("music_day"));
        director.update(MUSIC_FADE);
        assert_eq!(director.engine.music_outgoing(), None);
        assert_eq!(director.engine.music_gain(), 1.0);
        director.update(AMBIENT_FADE);
        assert_eq!(director.engine.ambient_outgoing(), None);
        assert_eq!(director.engine.ambient_gain(), 1.0);

        // Redemander le même état ne relance rien.
        director.set_night(true);
        assert_eq!(director.engine.current_music(), Some("music_night"));
        assert_eq!(director.engine.music_outgoing(), None);
    }

    #[test]
    fn muted_settings_silence_the_matching_category() {
        let mut director = AudioDirector::silent(AudioConfig::default());
        director.handle_event(GameEvent::Jump);
        assert_eq!(director.engine.history().len(), 1);

        let mut config = AudioConfig {
            sfx_muted: true,
            ..AudioConfig::default()
        };
        director.set_config(config.clone());
        director.handle_event(GameEvent::Jump);
        assert_eq!(director.engine.history().len(), 1, "effets coupés");

        config.sfx_muted = false;
        config.music_muted = true;
        director.set_config(config.clone());
        director.set_night(false);
        assert_eq!(director.engine.current_music(), Some("music_day"));
        director.update(1.0);
        // Le moteur silencieux suit le fondu ; le volume réel est nul par effective_volume.
        assert_eq!(
            aube_engine::audio::effective_volume(&config, AudioCategory::Music),
            0.0
        );
        assert!(aube_engine::audio::effective_volume(&config, AudioCategory::Ambient) > 0.0);
    }
}
