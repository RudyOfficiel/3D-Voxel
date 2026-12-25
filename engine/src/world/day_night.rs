//! Cycle jour/nuit : horloge du monde, périodes de la journée et ambiance lumineuse.
//!
//! Tous les calculs sont des fonctions pures de l'heure (0..24) : aucune allocation, aucun
//! accès disque. Chaque trame, le jeu demande un [`SkyState`] compact (directions du soleil et
//! de la lune, couleurs du ciel et du brouillard, intensités) transmis aux shaders par les
//! uniformes existants.

use std::f32::consts::TAU;

use glam::Vec3;

/// Durée d'une journée complète par défaut (secondes réelles) : 15 minutes.
pub const DEFAULT_DAY_LENGTH: f32 = 900.0;
/// Durée minimale d'une journée complète (secondes réelles).
pub const MIN_DAY_LENGTH: f32 = 60.0;
/// Durée maximale d'une journée complète (secondes réelles).
pub const MAX_DAY_LENGTH: f32 = 7200.0;
/// Heure de départ par défaut d'un nouveau monde (matin).
pub const DEFAULT_START_HOUR: f32 = 8.0;

/// Heure du lever du soleil : le soleil est à l'horizon est à 6 h, au zénith à 12 h,
/// à l'horizon ouest à 18 h et sous l'horizon à minuit.
const SUNRISE_HOUR: f32 = 6.0;
/// Inclinaison de la course du soleil vers le fond de la scène par défaut (-Z).
const SUN_TILT: f32 = -0.32;
/// Intensité directionnelle maximale du soleil (multiplicateur appliqué à sa teinte).
const SUN_STRENGTH: f32 = 0.36;
/// Intensité directionnelle maximale de la lune.
const MOON_STRENGTH: f32 = 0.26;
/// Teinte de la lumière lunaire (bleu pâle).
const MOON_TINT: [f32; 3] = [0.62, 0.74, 1.0];

/// Périodes de la journée, dans l'ordre du cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DayPeriod {
    /// 5 h – 7 h 30 : l'aube, le soleil se lève.
    Dawn,
    /// 7 h 30 – 11 h : le matin.
    Morning,
    /// 11 h – 14 h : le midi, lumière la plus haute.
    Noon,
    /// 14 h – 17 h : l'après-midi.
    Afternoon,
    /// 17 h – 20 h 30 : le coucher du soleil.
    Sunset,
    /// 20 h 30 – minuit : la nuit.
    Night,
    /// Minuit – 5 h : la fin de nuit, la plus sombre.
    LateNight,
}

impl DayPeriod {
    /// Période correspondant à une heure (0..24).
    pub fn from_hour(hour: f32) -> Self {
        let hour = normalize_hour(hour);
        if hour < 5.0 {
            Self::LateNight
        } else if hour < 7.5 {
            Self::Dawn
        } else if hour < 11.0 {
            Self::Morning
        } else if hour < 14.0 {
            Self::Noon
        } else if hour < 17.0 {
            Self::Afternoon
        } else if hour < 20.5 {
            Self::Sunset
        } else {
            Self::Night
        }
    }

    /// Nom affiché dans le HUD (français).
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Dawn => "Aube",
            Self::Morning => "Matin",
            Self::Noon => "Midi",
            Self::Afternoon => "Après-midi",
            Self::Sunset => "Coucher du soleil",
            Self::Night => "Nuit",
            Self::LateNight => "Fin de nuit",
        }
    }

    /// Vrai pour les périodes nocturnes (Nuit et Fin de nuit).
    pub fn is_night(self) -> bool {
        matches!(self, Self::Night | Self::LateNight)
    }
}

/// Ambiance lumineuse et couleurs du ciel pour une heure donnée.
///
/// Les couleurs sont celles attendues par les shaders `sky.wgsl` et `scene.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyState {
    /// Direction normalisée vers le soleil (peut être sous l'horizon la nuit).
    pub sun_dir: [f32; 3],
    /// Direction normalisée vers la lune (opposée au soleil).
    pub moon_dir: [f32; 3],
    /// Lumière directionnelle du soleil : teinte × intensité.
    pub sun_color: [f32; 3],
    /// Lumière directionnelle de la lune : teinte × intensité.
    pub moon_color: [f32; 3],
    /// Lumière ambiante (ciel et réflexions).
    pub ambient_color: [f32; 3],
    /// Couleur du zénith.
    pub sky_zenith: [f32; 3],
    /// Couleur de l'horizon.
    pub sky_horizon: [f32; 3],
    /// Couleur du brouillard, assortie à l'horizon.
    pub fog_color: [f32; 3],
    /// Multiplicateur de la distance où le brouillard commence (1 = nominal).
    pub fog_start_scale: f32,
    /// Multiplicateur de la distance où le brouillard est total (1 = nominal).
    pub fog_end_scale: f32,
    /// Visibilité des étoiles (0 le jour, 1 en pleine nuit).
    pub star_intensity: f32,
    /// Visibilité du disque solaire (0..1).
    pub sun_disc: f32,
    /// Visibilité du disque lunaire (0..1).
    pub moon_disc: f32,
    /// Force de la lueur chaude à l'horizon (aube, coucher du soleil).
    pub horizon_glow: f32,
}

/// Point de contrôle de l'ambiance au cours de la journée (heures 0..24).
struct SkyKey {
    hour: f32,
    zenith: [f32; 3],
    horizon: [f32; 3],
    fog: [f32; 3],
    sun_tint: [f32; 3],
    /// Puissance du soleil (0..1), multipliée par `SUN_STRENGTH`.
    sun_power: f32,
    /// Puissance de la lune (0..1), multipliée par `MOON_STRENGTH`.
    moon_power: f32,
    ambient: [f32; 3],
    fog_start: f32,
    fog_end: f32,
    stars: f32,
    glow: f32,
}

const NIGHT_ZENITH: [f32; 3] = [0.012, 0.020, 0.055];
const NIGHT_HORIZON: [f32; 3] = [0.045, 0.065, 0.130];
const NIGHT_AMBIENT: [f32; 3] = [0.190, 0.230, 0.330];
const WARM_SUN: [f32; 3] = [1.0, 0.50, 0.30];

/// Points de contrôle du cycle complet, de 0 h à 24 h (24 h = 0 h pour boucler sans saut).
const KEYS: [SkyKey; 15] = [
    // 0 h : pleine nuit.
    SkyKey {
        hour: 0.0,
        zenith: NIGHT_ZENITH,
        horizon: NIGHT_HORIZON,
        fog: NIGHT_HORIZON,
        sun_tint: WARM_SUN,
        sun_power: 0.0,
        moon_power: 1.0,
        ambient: NIGHT_AMBIENT,
        fog_start: 0.30,
        fog_end: 0.74,
        stars: 1.0,
        glow: 0.0,
    },
    // 4 h : la nuit s'éclaircit à peine à l'horizon.
    SkyKey {
        hour: 4.0,
        zenith: [0.020, 0.032, 0.085],
        horizon: [0.080, 0.105, 0.190],
        fog: [0.075, 0.100, 0.185],
        sun_tint: WARM_SUN,
        sun_power: 0.0,
        moon_power: 0.85,
        ambient: [0.205, 0.240, 0.340],
        fog_start: 0.29,
        fog_end: 0.75,
        stars: 0.9,
        glow: 0.0,
    },
    // 5 h 18 : première lueur rose à l'horizon, le soleil approche.
    SkyKey {
        hour: 5.3,
        zenith: [0.075, 0.100, 0.240],
        horizon: [0.470, 0.310, 0.350],
        fog: [0.330, 0.250, 0.320],
        sun_tint: [1.0, 0.48, 0.28],
        sun_power: 0.0,
        moon_power: 0.35,
        ambient: [0.245, 0.250, 0.345],
        fog_start: 0.28,
        fog_end: 0.76,
        stars: 0.35,
        glow: 0.75,
    },
    // 6 h 21 : lever du soleil, brume dorée.
    SkyKey {
        hour: 6.35,
        zenith: [0.190, 0.300, 0.610],
        horizon: [1.000, 0.640, 0.410],
        fog: [0.880, 0.620, 0.480],
        sun_tint: [1.0, 0.56, 0.30],
        sun_power: 0.75,
        moon_power: 0.0,
        ambient: [0.520, 0.490, 0.500],
        fog_start: 0.30,
        fog_end: 0.85,
        stars: 0.0,
        glow: 1.0,
    },
    // 7 h 30 : matin, la brume se dissipe.
    SkyKey {
        hour: 7.5,
        zenith: [0.140, 0.340, 0.740],
        horizon: [0.680, 0.800, 0.900],
        fog: [0.680, 0.800, 0.900],
        sun_tint: [1.0, 0.84, 0.64],
        sun_power: 0.92,
        moon_power: 0.0,
        ambient: [0.690, 0.720, 0.780],
        fog_start: 0.38,
        fog_end: 0.91,
        stars: 0.0,
        glow: 0.40,
    },
    // 9 h : fin de matinée, lumière claire (proche du rendu v0.1).
    SkyKey {
        hour: 9.0,
        zenith: [0.110, 0.320, 0.720],
        horizon: [0.620, 0.780, 0.900],
        fog: [0.620, 0.780, 0.900],
        sun_tint: [1.0, 0.93, 0.82],
        sun_power: 1.0,
        moon_power: 0.0,
        ambient: [0.800, 0.820, 0.860],
        fog_start: 0.50,
        fog_end: 0.97,
        stars: 0.0,
        glow: 0.05,
    },
    // 12 h : midi, ciel bleu profond et lumière haute.
    SkyKey {
        hour: 12.0,
        zenith: [0.085, 0.300, 0.780],
        horizon: [0.660, 0.830, 0.960],
        fog: [0.660, 0.830, 0.960],
        sun_tint: [1.0, 0.96, 0.88],
        sun_power: 1.0,
        moon_power: 0.0,
        ambient: [0.820, 0.850, 0.890],
        fog_start: 0.55,
        fog_end: 1.0,
        stars: 0.0,
        glow: 0.0,
    },
    // 14 h : après-midi, lumière encore haute.
    SkyKey {
        hour: 14.0,
        zenith: [0.105, 0.335, 0.760],
        horizon: [0.650, 0.810, 0.930],
        fog: [0.650, 0.810, 0.930],
        sun_tint: [1.0, 0.92, 0.80],
        sun_power: 1.0,
        moon_power: 0.0,
        ambient: [0.810, 0.840, 0.880],
        fog_start: 0.52,
        fog_end: 1.0,
        stars: 0.0,
        glow: 0.0,
    },
    // 16 h 30 : fin d'après-midi, la lumière se réchauffe.
    SkyKey {
        hour: 16.5,
        zenith: [0.150, 0.340, 0.700],
        horizon: [0.850, 0.740, 0.580],
        fog: [0.820, 0.740, 0.620],
        sun_tint: [1.0, 0.76, 0.50],
        sun_power: 0.85,
        moon_power: 0.0,
        ambient: [0.700, 0.680, 0.680],
        fog_start: 0.46,
        fog_end: 0.96,
        stars: 0.0,
        glow: 0.35,
    },
    // 17 h 48 : le soleil descend vers l'horizon, teintes orangées.
    SkyKey {
        hour: 17.8,
        zenith: [0.190, 0.270, 0.550],
        horizon: [0.980, 0.620, 0.360],
        fog: [0.860, 0.600, 0.420],
        sun_tint: [1.0, 0.58, 0.30],
        sun_power: 0.65,
        moon_power: 0.05,
        ambient: [0.550, 0.500, 0.500],
        fog_start: 0.42,
        fog_end: 0.93,
        stars: 0.02,
        glow: 0.75,
    },
    // 18 h : coucher du soleil, disque rouge à l'horizon.
    SkyKey {
        hour: 18.0,
        zenith: [0.155, 0.205, 0.455],
        horizon: [1.000, 0.470, 0.255],
        fog: [0.840, 0.470, 0.340],
        sun_tint: [1.0, 0.44, 0.21],
        sun_power: 0.34,
        moon_power: 0.08,
        ambient: [0.450, 0.400, 0.430],
        fog_start: 0.36,
        fog_end: 0.88,
        stars: 0.10,
        glow: 1.0,
    },
    // 18 h 42 : crépuscule, le soleil a disparu, la lune monte.
    SkyKey {
        hour: 18.7,
        zenith: [0.060, 0.080, 0.250],
        horizon: [0.430, 0.250, 0.310],
        fog: [0.320, 0.230, 0.300],
        sun_tint: [1.0, 0.42, 0.25],
        sun_power: 0.0,
        moon_power: 0.38,
        ambient: [0.275, 0.275, 0.375],
        fog_start: 0.32,
        fog_end: 0.82,
        stars: 0.68,
        glow: 0.65,
    },
    // 19 h 42 : la nuit tombe, les étoiles apparaissent.
    SkyKey {
        hour: 19.7,
        zenith: [0.025, 0.035, 0.100],
        horizon: [0.120, 0.125, 0.215],
        fog: [0.110, 0.120, 0.210],
        sun_tint: [1.0, 0.42, 0.25],
        sun_power: 0.0,
        moon_power: 0.80,
        ambient: [0.225, 0.255, 0.355],
        fog_start: 0.30,
        fog_end: 0.76,
        stars: 0.92,
        glow: 0.20,
    },
    // 20 h 36 : nuit installée, clair de lune.
    SkyKey {
        hour: 20.6,
        zenith: NIGHT_ZENITH,
        horizon: NIGHT_HORIZON,
        fog: NIGHT_HORIZON,
        sun_tint: WARM_SUN,
        sun_power: 0.0,
        moon_power: 1.0,
        ambient: NIGHT_AMBIENT,
        fog_start: 0.30,
        fog_end: 0.74,
        stars: 1.0,
        glow: 0.0,
    },
    // 24 h : identique à 0 h (bouclage continu).
    SkyKey {
        hour: 24.0,
        zenith: NIGHT_ZENITH,
        horizon: NIGHT_HORIZON,
        fog: NIGHT_HORIZON,
        sun_tint: WARM_SUN,
        sun_power: 0.0,
        moon_power: 1.0,
        ambient: NIGHT_AMBIENT,
        fog_start: 0.30,
        fog_end: 0.74,
        stars: 1.0,
        glow: 0.0,
    },
];

/// Direction normalisée vers le soleil à une heure donnée.
///
/// Le soleil se lève à l'est (+X) à 6 h, culmine à midi et se couche à l'ouest (-X) à 18 h.
pub fn sun_direction(hour: f32) -> Vec3 {
    let angle = (normalize_hour(hour) - SUNRISE_HOUR) / 24.0 * TAU;
    Vec3::new(angle.cos() * 0.92, angle.sin(), SUN_TILT).normalize()
}

/// Direction normalisée vers la lune : opposée au soleil, elle monte quand le soleil se couche.
pub fn moon_direction(hour: f32) -> Vec3 {
    sun_direction(hour + 12.0)
}

/// Ambiance lumineuse et couleurs du ciel à une heure donnée (0..24).
///
/// Les valeurs sont interpolées entre points de contrôle avec une courbe d'adoucissement
/// (smoothstep) : le passage d'une période à l'autre est progressif et continu, y compris
/// au passage de minuit.
pub fn sky_at(hour: f32) -> SkyState {
    let hour = normalize_hour(hour);
    let mut index = 0;
    while index + 2 < KEYS.len() && hour >= KEYS[index + 1].hour {
        index += 1;
    }
    let a = &KEYS[index];
    let b = &KEYS[index + 1];
    let span = (b.hour - a.hour).max(f32::EPSILON);
    let t = ((hour - a.hour) / span).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    let lerp3 = |x: [f32; 3], y: [f32; 3]| {
        [
            x[0] + (y[0] - x[0]) * t,
            x[1] + (y[1] - x[1]) * t,
            x[2] + (y[2] - x[2]) * t,
        ]
    };

    let sun_tint = lerp3(a.sun_tint, b.sun_tint);
    let sun_power = lerp(a.sun_power, b.sun_power);
    let moon_power = lerp(a.moon_power, b.moon_power);
    let sun_dir = sun_direction(hour);
    let moon_dir = moon_direction(hour);
    let sun_visibility = smoothstep(-0.03, 0.08, sun_dir.y);
    let moon_visibility =
        smoothstep(-0.03, 0.08, moon_dir.y) * (1.0 - smoothstep(-0.10, 0.08, sun_dir.y));

    SkyState {
        sun_dir: sun_dir.to_array(),
        moon_dir: moon_dir.to_array(),
        sun_color: [
            sun_tint[0] * sun_power * SUN_STRENGTH,
            sun_tint[1] * sun_power * SUN_STRENGTH,
            sun_tint[2] * sun_power * SUN_STRENGTH,
        ],
        moon_color: [
            MOON_TINT[0] * moon_power * MOON_STRENGTH,
            MOON_TINT[1] * moon_power * MOON_STRENGTH,
            MOON_TINT[2] * moon_power * MOON_STRENGTH,
        ],
        ambient_color: lerp3(a.ambient, b.ambient),
        sky_zenith: lerp3(a.zenith, b.zenith),
        sky_horizon: lerp3(a.horizon, b.horizon),
        fog_color: lerp3(a.fog, b.fog),
        fog_start_scale: lerp(a.fog_start, b.fog_start),
        fog_end_scale: lerp(a.fog_end, b.fog_end),
        star_intensity: lerp(a.stars, b.stars),
        sun_disc: sun_visibility,
        moon_disc: moon_visibility,
        horizon_glow: lerp(a.glow, b.glow),
    }
}

/// Horloge du monde : heure courante (0..24) et durée d'une journée complète.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldClock {
    hour: f32,
    day_length: f32,
}

impl WorldClock {
    /// Crée une horloge ; les valeurs invalides sont bornées (heure ramenée dans 0..24,
    /// durée bornée à `MIN_DAY_LENGTH..=MAX_DAY_LENGTH`, valeurs non finies remplacées par
    /// les valeurs par défaut).
    pub fn new(start_hour: f32, day_length_seconds: f32) -> Self {
        Self {
            hour: normalize_hour(start_hour),
            day_length: normalize_day_length(day_length_seconds),
        }
    }

    /// Heure courante en heures (0..24).
    pub fn hour(&self) -> f32 {
        self.hour
    }

    /// Durée d'une journée complète en secondes réelles.
    pub fn day_length(&self) -> f32 {
        self.day_length
    }

    /// Avance l'horloge de `dt` secondes réelles ; l'heure revient à 0 après 24 h.
    pub fn advance(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.hour = (self.hour + dt / self.day_length * 24.0).rem_euclid(24.0);
        }
    }

    /// Période courante de la journée.
    pub fn period(&self) -> DayPeriod {
        DayPeriod::from_hour(self.hour)
    }

    /// Vrai pendant les périodes nocturnes (Nuit et Fin de nuit).
    pub fn is_night(&self) -> bool {
        self.period().is_night()
    }

    /// Ambiance lumineuse et couleurs du ciel à l'heure courante.
    pub fn sky(&self) -> SkyState {
        sky_at(self.hour)
    }

    /// Heure affichée au format `HH:MM`.
    pub fn clock_label(&self) -> String {
        let minutes = (self.hour * 60.0).floor() as u32;
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }

    /// Nom de la période courante (français).
    pub fn period_label(&self) -> &'static str {
        self.period().display_name()
    }
}

/// Ramène une heure dans `0..24` ; une valeur non finie revient à l'heure de départ par défaut.
pub(crate) fn normalize_hour(hour: f32) -> f32 {
    if hour.is_finite() {
        let wrapped = hour.rem_euclid(24.0);
        if wrapped >= 24.0 { 0.0 } else { wrapped }
    } else {
        DEFAULT_START_HOUR
    }
}

/// Borne la durée d'une journée ; une valeur non finie revient à la durée par défaut.
fn normalize_day_length(seconds: f32) -> f32 {
    if seconds.is_finite() {
        seconds.clamp(MIN_DAY_LENGTH, MAX_DAY_LENGTH)
    } else {
        DEFAULT_DAY_LENGTH
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(rgb: [f32; 3]) -> f32 {
        0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
    }

    /// Éclairement relatif d'une face orientée vers le haut.
    fn top_light(sky: &SkyState) -> [f32; 3] {
        [
            sky.ambient_color[0] + sky.sun_color[0] + sky.moon_color[0],
            sky.ambient_color[1] + sky.sun_color[1] + sky.moon_color[1],
            sky.ambient_color[2] + sky.sun_color[2] + sky.moon_color[2],
        ]
    }

    #[test]
    fn periods_cover_the_day_and_night_is_flagged() {
        let cases = [
            (0.0, DayPeriod::LateNight, "Fin de nuit", true),
            (4.99, DayPeriod::LateNight, "Fin de nuit", true),
            (5.0, DayPeriod::Dawn, "Aube", false),
            (7.49, DayPeriod::Dawn, "Aube", false),
            (7.5, DayPeriod::Morning, "Matin", false),
            (10.99, DayPeriod::Morning, "Matin", false),
            (11.0, DayPeriod::Noon, "Midi", false),
            (13.99, DayPeriod::Noon, "Midi", false),
            (14.0, DayPeriod::Afternoon, "Après-midi", false),
            (16.99, DayPeriod::Afternoon, "Après-midi", false),
            (17.0, DayPeriod::Sunset, "Coucher du soleil", false),
            (20.49, DayPeriod::Sunset, "Coucher du soleil", false),
            (20.5, DayPeriod::Night, "Nuit", true),
            (23.99, DayPeriod::Night, "Nuit", true),
            (24.0, DayPeriod::LateNight, "Fin de nuit", true),
        ];
        for (hour, period, name, night) in cases {
            assert_eq!(DayPeriod::from_hour(hour), period, "heure {hour}");
            assert_eq!(period.display_name(), name);
            assert_eq!(period.is_night(), night, "heure {hour}");
        }
    }

    #[test]
    fn clock_advances_with_day_length_and_wraps_at_midnight() {
        let mut clock = WorldClock::new(8.0, 900.0);
        assert_eq!(clock.hour(), 8.0);
        assert_eq!(clock.day_length(), 900.0);
        assert_eq!(clock.period(), DayPeriod::Morning);
        assert_eq!(clock.clock_label(), "08:00");

        // Un quart de journée (225 s) fait avancer de 6 h.
        clock.advance(225.0);
        assert!((clock.hour() - 14.0).abs() < 1e-4, "heure {}", clock.hour());
        assert_eq!(clock.period(), DayPeriod::Afternoon);
        assert_eq!(clock.clock_label(), "14:00");

        // Une journée complète revient à la même heure.
        clock.advance(900.0);
        assert!((clock.hour() - 14.0).abs() < 1e-3, "heure {}", clock.hour());

        // Passage de minuit : 6 h plus tard → 20 h, puis retour dans 0..24.
        clock.advance(225.0);
        assert!((clock.hour() - 20.0).abs() < 1e-3, "heure {}", clock.hour());
        clock.advance(300.0);
        assert!((clock.hour() - 4.0).abs() < 1e-3, "heure {}", clock.hour());
        assert_eq!(clock.period(), DayPeriod::LateNight);

        // Durée plus courte : une journée de 120 s avance de 12 h en 60 s.
        let mut fast = WorldClock::new(6.0, 120.0);
        fast.advance(60.0);
        assert!((fast.hour() - 18.0).abs() < 1e-3, "heure {}", fast.hour());

        // Les pas négatifs, nuls ou non finis ne changent rien.
        let before = fast.hour();
        fast.advance(-10.0);
        fast.advance(0.0);
        fast.advance(f32::NAN);
        fast.advance(f32::INFINITY);
        assert_eq!(fast.hour(), before);
    }

    #[test]
    fn clock_sanitizes_invalid_values_and_formats_time() {
        let clock = WorldClock::new(-1.0, 5.0);
        assert!((clock.hour() - 23.0).abs() < 1e-4);
        assert_eq!(clock.day_length(), MIN_DAY_LENGTH);

        let clock = WorldClock::new(25.5, 999_999.0);
        assert!((clock.hour() - 1.5).abs() < 1e-4);
        assert_eq!(clock.day_length(), MAX_DAY_LENGTH);

        let clock = WorldClock::new(f32::NAN, f32::INFINITY);
        assert_eq!(clock.hour(), DEFAULT_START_HOUR);
        assert_eq!(clock.day_length(), DEFAULT_DAY_LENGTH);

        let clock = WorldClock::new(0.0, DEFAULT_DAY_LENGTH);
        assert_eq!(clock.clock_label(), "00:00");
        assert_eq!(clock.period_label(), "Fin de nuit");
        assert_eq!(
            WorldClock::new(8.5, DEFAULT_DAY_LENGTH).clock_label(),
            "08:30"
        );
        assert_eq!(
            WorldClock::new(23.999, DEFAULT_DAY_LENGTH).clock_label(),
            "23:59"
        );
        assert_eq!(
            WorldClock::new(24.0, DEFAULT_DAY_LENGTH).clock_label(),
            "00:00"
        );
    }

    #[test]
    fn sun_and_moon_travel_across_the_sky() {
        for hour in (0..240).map(|step| step as f32 * 0.1) {
            let sun = sun_direction(hour);
            let moon = moon_direction(hour);
            assert!(
                (sun.length() - 1.0).abs() < 1e-5,
                "soleil non normalisé à {hour} h"
            );
            assert!(
                (moon.length() - 1.0).abs() < 1e-5,
                "lune non normalisée à {hour} h"
            );
            assert!(sun.dot(moon) < -0.5, "la lune est opposée au soleil");
        }
        // Lever à l'est, midi au zénith, coucher à l'ouest, minuit sous l'horizon.
        let sunrise = sun_direction(6.0);
        assert!(sunrise.x > 0.85 && sunrise.y.abs() < 0.01, "{sunrise:?}");
        let noon = sun_direction(12.0);
        assert!(noon.y > 0.9, "{noon:?}");
        let sunset = sun_direction(18.0);
        assert!(sunset.x < -0.85 && sunset.y.abs() < 0.01, "{sunset:?}");
        let midnight = sun_direction(0.0);
        assert!(midnight.y < -0.9, "{midnight:?}");
        let midnight_moon = moon_direction(0.0);
        assert!(midnight_moon.y > 0.9, "{midnight_moon:?}");

        // Le soleil monte progressivement entre 6 h et midi.
        let mut previous = sun_direction(6.0).y;
        for step in 1..=60 {
            let hour = 6.0 + step as f32 * 0.1;
            let y = sun_direction(hour).y;
            assert!(y > previous, "le soleil doit monter à {hour} h");
            previous = y;
        }
    }

    #[test]
    fn sky_is_continuous_across_the_whole_day() {
        // Aucun saut brutal entre deux heures voisines (0,01 h = 36 s réelles par défaut).
        let mut previous = sky_at(0.0);
        let mut max_delta = 0.0f32;
        for step in 1..=2400 {
            let hour = step as f32 * 0.01;
            let sky = sky_at(hour);
            let colors = [
                (previous.sky_zenith, sky.sky_zenith),
                (previous.sky_horizon, sky.sky_horizon),
                (previous.fog_color, sky.fog_color),
                (previous.ambient_color, sky.ambient_color),
                (previous.sun_color, sky.sun_color),
                (previous.moon_color, sky.moon_color),
            ];
            for (a, b) in colors {
                for channel in 0..3 {
                    max_delta = max_delta.max((a[channel] - b[channel]).abs());
                }
            }
            max_delta = max_delta.max((previous.fog_start_scale - sky.fog_start_scale).abs());
            max_delta = max_delta.max((previous.fog_end_scale - sky.fog_end_scale).abs());
            max_delta = max_delta.max((previous.star_intensity - sky.star_intensity).abs());
            max_delta = max_delta.max((previous.horizon_glow - sky.horizon_glow).abs());
            for (a, b) in [
                (previous.sun_dir, sky.sun_dir),
                (previous.moon_dir, sky.moon_dir),
            ] {
                for channel in 0..3 {
                    max_delta = max_delta.max((a[channel] - b[channel]).abs());
                }
            }
            previous = sky;
        }
        assert!(
            max_delta < 0.02,
            "saut trop fort entre deux heures voisines : {max_delta}"
        );

        // Bouclage exact : 24 h = 0 h.
        let start = sky_at(0.0);
        let end = sky_at(24.0);
        assert_eq!(start.sky_zenith, end.sky_zenith);
        assert_eq!(start.sky_horizon, end.sky_horizon);
        assert_eq!(start.ambient_color, end.ambient_color);
        assert_eq!(start.fog_color, end.fog_color);
        assert_eq!(start.moon_color, end.moon_color);
    }

    #[test]
    fn day_and_night_look_very_different_but_night_stays_playable() {
        let noon = sky_at(12.0);
        let night = sky_at(23.0);

        // Nuit sombre : le ciel et le brouillard sont bien plus sombres que le jour.
        let noon_sky = luminance(noon.sky_horizon);
        let night_sky = luminance(night.sky_horizon);
        assert!(
            night_sky < noon_sky * 0.25,
            "horizon nuit {night_sky} vs jour {noon_sky}"
        );
        assert!(luminance(night.fog_color) < luminance(noon.fog_color) * 0.25);

        // Lumière : soleil puissant le jour, éteint la nuit ; lune la nuit.
        assert!(luminance(noon.sun_color) > 0.3);
        assert_eq!(night.sun_color, [0.0, 0.0, 0.0]);
        assert!(luminance(night.moon_color) > 0.15);

        // Nuit jouable : les faces éclairées gardent une bonne part de la luminosité du jour.
        let noon_top = luminance(top_light(&noon));
        let night_top = luminance(top_light(&night));
        assert!(
            night_top > 0.30,
            "la nuit doit rester lisible : éclairement {night_top}"
        );
        assert!(
            night_top < noon_top * 0.6,
            "la nuit doit rester nettement plus sombre : {night_top} vs {noon_top}"
        );
        // Les faces à l'ombre restent visibles elles aussi.
        let night_ambient = luminance(night.ambient_color);
        assert!(
            night_ambient > 0.18,
            "ambiance nocturne trop faible : {night_ambient}"
        );

        // Étoiles et disques : étoiles la nuit, aucun disque solaire la nuit.
        assert_eq!(noon.star_intensity, 0.0);
        assert!(night.star_intensity > 0.95);
        assert_eq!(night.sun_disc, 0.0);
        assert!(night.moon_disc > 0.95);
        assert!(noon.sun_disc > 0.95);
        assert!(noon.moon_disc < 0.01);

        // L'aube et le coucher du soleil ont leurs teintes chaudes et leur lueur.
        let dawn = sky_at(6.4);
        let sunset = sky_at(18.0);
        assert!(dawn.horizon_glow > 0.8);
        assert!(sunset.horizon_glow > 0.8);
        assert!(
            sunset.sky_horizon[0] > sunset.sky_horizon[2] * 2.0,
            "horizon orangé au coucher : {:?}",
            sunset.sky_horizon
        );
        assert!(
            noon.sky_zenith[2] > noon.sky_zenith[0] * 2.0,
            "zénith bleu à midi : {:?}",
            noon.sky_zenith
        );
        // Le ciel change réellement de couleur au fil de la journée.
        let samples: Vec<[f32; 3]> = [0.0, 5.5, 7.5, 12.0, 17.8, 18.7, 20.5]
            .iter()
            .map(|&h| sky_at(h).sky_zenith)
            .collect();
        for window in samples.windows(2) {
            let diff = (window[0][0] - window[1][0]).abs()
                + (window[0][1] - window[1][1]).abs()
                + (window[0][2] - window[1][2]).abs();
            assert!(diff > 0.02, "teintes trop proches : {window:?}");
        }
    }

    #[test]
    fn fog_adapts_to_each_period() {
        let dawn = sky_at(5.9);
        let noon = sky_at(12.0);
        let night = sky_at(23.0);
        // Brume plus dense à l'aube et la nuit, visibilité plus longue à midi.
        assert!(dawn.fog_start_scale < noon.fog_start_scale);
        assert!(dawn.fog_end_scale < noon.fog_end_scale);
        assert!(night.fog_start_scale < noon.fog_start_scale);
        assert!(night.fog_end_scale < noon.fog_end_scale - 0.15);
        assert!(noon.fog_end_scale >= 0.99);
        // La couleur du brouillard suit le ciel et diffère entre les périodes.
        assert!(
            dawn.fog_color[0] > dawn.fog_color[2],
            "brume rosée à l'aube"
        );
        assert!(
            noon.fog_color[2] > noon.fog_color[0],
            "brume bleutée à midi"
        );
        assert!(night.fog_color[2] > night.fog_color[0]);
        let diff = (night.fog_color[2] - noon.fog_color[2]).abs();
        assert!(diff > 0.4, "brouillard nuit {night:?} vs midi {noon:?}");
    }
}
