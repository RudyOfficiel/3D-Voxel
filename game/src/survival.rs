//! Survie : faim, énergie, régénération, famine et récolte de baies.

use astral_engine::core::rng::{hash_unit, hash3};

use crate::player::MAX_HEALTH;

/// Faim maximale (valeur de départ).
pub const MAX_HUNGER: f32 = 100.0;
/// Énergie maximale (valeur de départ).
pub const MAX_ENERGY: f32 = 100.0;
/// Faim perdue par seconde, même à l'arrêt.
pub const HUNGER_DRAIN_PER_SECOND: f32 = 0.06;
/// Faim perdue en plus par seconde pendant la course.
pub const HUNGER_SPRINT_EXTRA_PER_SECOND: f32 = 0.24;
/// Énergie dépensée par seconde en courant.
pub const ENERGY_SPRINT_DRAIN_PER_SECOND: f32 = 7.0;
/// Énergie dépensée par seconde en nageant.
pub const ENERGY_SWIM_DRAIN_PER_SECOND: f32 = 3.0;
/// Énergie regagnée par seconde hors course.
pub const ENERGY_REGEN_PER_SECOND: f32 = 9.0;
/// Énergie minimale pour commencer à courir (il faut se reposer après un épuisement).
pub const SPRINT_MIN_ENERGY: f32 = 12.0;
/// Seuil d'alerte de faim basse.
pub const LOW_HUNGER_WARNING: f32 = 25.0;
/// Seuil d'alerte d'énergie basse.
pub const LOW_ENERGY_WARNING: f32 = 20.0;
/// Faim minimale pour que la santé se régénère.
pub const REGEN_MIN_HUNGER: f32 = 60.0;
/// Points de vie regagnés par seconde quand la faim est suffisante.
pub const HEALTH_REGEN_PER_SECOND: f32 = 0.35;
/// Dégâts subis par seconde quand la faim est à zéro.
pub const STARVATION_DAMAGE_PER_SECOND: f32 = 0.2;
/// Faim en dessous de laquelle un aliment peut être mangé (au-dessus : rassasié).
pub const EAT_MAX_HUNGER: f32 = 95.0;
/// Chance qu'un bloc de feuilles donne une baie en plus de la feuille.
pub const BERRY_DROP_CHANCE: f32 = 0.35;

/// État de survie du joueur : faim, énergie et souvenir de la course en cours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Survival {
    pub hunger: f32,
    pub energy: f32,
    sprinting: bool,
}

impl Default for Survival {
    fn default() -> Self {
        Self::new()
    }
}

impl Survival {
    /// État neuf : faim et énergie pleines.
    pub const fn new() -> Self {
        Self {
            hunger: MAX_HUNGER,
            energy: MAX_ENERGY,
            sprinting: false,
        }
    }

    /// Reconstitue un état valide depuis une sauvegarde : une valeur non finie revient au
    /// maximum, les autres sont bornées à `[0, max]`.
    pub fn from_values(hunger: f32, energy: f32) -> Self {
        Self {
            hunger: if hunger.is_finite() {
                hunger.clamp(0.0, MAX_HUNGER)
            } else {
                MAX_HUNGER
            },
            energy: if energy.is_finite() {
                energy.clamp(0.0, MAX_ENERGY)
            } else {
                MAX_ENERGY
            },
            sprinting: false,
        }
    }

    /// Vrai si le joueur peut courir : il faut un peu d'énergie pour repartir après épuisement.
    pub fn allows_sprint(&self) -> bool {
        if self.sprinting {
            self.energy > 0.0
        } else {
            self.energy >= SPRINT_MIN_ENERGY
        }
    }

    /// Avance la survie d'une trame en jeu. La santé se régénère si la faim est suffisante
    /// et s'entame quand la faim atteint zéro.
    pub fn update(&mut self, dt: f32, sprinting: bool, health: &mut f32) {
        self.advance(dt, sprinting, false, health);
    }

    /// Avance la survie d'une trame passée dans l'eau : pas de régénération d'énergie et
    /// une petite dépense liée à la nage.
    pub fn update_swimming(&mut self, dt: f32, health: &mut f32) {
        self.advance(dt, false, true, health);
    }

    fn advance(&mut self, dt: f32, sprinting: bool, swimming: bool, health: &mut f32) {
        let dt = dt.max(0.0);
        self.sprinting = sprinting;
        let hunger_drain = HUNGER_DRAIN_PER_SECOND
            + if sprinting {
                HUNGER_SPRINT_EXTRA_PER_SECOND
            } else {
                0.0
            };
        self.hunger = (self.hunger - hunger_drain * dt).max(0.0);
        if sprinting {
            self.energy = (self.energy - ENERGY_SPRINT_DRAIN_PER_SECOND * dt).max(0.0);
        } else if swimming {
            self.energy = (self.energy - ENERGY_SWIM_DRAIN_PER_SECOND * dt).max(0.0);
        } else {
            let regen = if self.hunger <= LOW_HUNGER_WARNING {
                0.5
            } else {
                1.0
            };
            self.energy = (self.energy + ENERGY_REGEN_PER_SECOND * regen * dt).min(MAX_ENERGY);
        }
        if self.hunger <= 0.0 {
            *health = (*health - STARVATION_DAMAGE_PER_SECOND * dt).max(0.0);
        } else if self.hunger >= REGEN_MIN_HUNGER && *health > 0.0 {
            *health = (*health + HEALTH_REGEN_PER_SECOND * dt).min(MAX_HEALTH);
        }
    }

    /// Mange un aliment de valeur `nutrition`. Refusé si la faim est presque pleine.
    pub fn eat(&mut self, nutrition: f32) -> bool {
        if self.hunger >= EAT_MAX_HUNGER {
            return false;
        }
        self.hunger = (self.hunger + nutrition).min(MAX_HUNGER);
        true
    }

    pub fn is_hungry(&self) -> bool {
        self.hunger <= LOW_HUNGER_WARNING
    }

    pub fn is_exhausted(&self) -> bool {
        self.energy <= LOW_ENERGY_WARNING
    }
}

/// Vrai si casser un bloc de feuilles à cette position donne une baie (déterministe pour une
/// graine et une position données).
pub fn leaves_give_berries(seed: u64, x: i32, y: i32, z: i32) -> bool {
    hash_unit(hash3(x, y, z, seed.wrapping_add(0x08E2_21E5))) < BERRY_DROP_CHANCE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunger_drains_over_time_and_faster_when_sprinting() {
        let mut walking = Survival::new();
        let mut sprinting = Survival::new();
        let mut health = MAX_HEALTH;
        walking.update(10.0, false, &mut health);
        sprinting.update(10.0, true, &mut health);
        assert!(
            (walking.hunger - (MAX_HUNGER - HUNGER_DRAIN_PER_SECOND * 10.0)).abs() < 1e-4,
            "faim restante : {}",
            walking.hunger
        );
        assert!(sprinting.hunger < walking.hunger);
        let mut hungry = Survival::from_values(0.5, MAX_ENERGY);
        hungry.update(30.0, false, &mut health);
        assert_eq!(hungry.hunger, 0.0, "la faim ne descend pas sous zéro");
    }

    #[test]
    fn sprint_drains_energy_and_rest_regenerates_it() {
        let mut survival = Survival::from_values(MAX_HUNGER, 50.0);
        let mut health = MAX_HEALTH;
        survival.update(2.0, true, &mut health);
        assert!(
            (survival.energy - (50.0 - ENERGY_SPRINT_DRAIN_PER_SECOND * 2.0)).abs() < 1e-4,
            "énergie restante : {}",
            survival.energy
        );
        survival.update(10.0, false, &mut health);
        assert_eq!(survival.energy, MAX_ENERGY, "au repos, l'énergie remonte");
    }

    #[test]
    fn sprint_needs_energy_to_start_and_stops_when_empty() {
        let mut survival = Survival::from_values(MAX_HUNGER, 20.0);
        assert!(survival.allows_sprint());
        let mut health = MAX_HEALTH;
        survival.update(20.0 / ENERGY_SPRINT_DRAIN_PER_SECOND, true, &mut health);
        assert_eq!(survival.energy, 0.0);
        assert!(!survival.allows_sprint(), "épuisé : impossible de repartir");
        // Une petite remontée ne suffit pas : il faut atteindre le seuil.
        survival.update(0.5, false, &mut health);
        assert!(survival.energy > 0.0 && survival.energy < SPRINT_MIN_ENERGY);
        assert!(!survival.allows_sprint());
        survival.update(2.0, false, &mut health);
        assert!(survival.energy >= SPRINT_MIN_ENERGY);
        assert!(survival.allows_sprint());
    }

    #[test]
    fn health_regenerates_only_when_well_fed_and_starvation_hurts() {
        let mut health = 5.0;
        let mut hungry = Survival::from_values(30.0, MAX_ENERGY);
        hungry.update(1.0, false, &mut health);
        assert_eq!(health, 5.0, "faim basse : pas de régénération");
        let mut fed = Survival::from_values(80.0, MAX_ENERGY);
        fed.update(1.0, false, &mut health);
        assert!((health - (5.0 + HEALTH_REGEN_PER_SECOND)).abs() < 1e-4);
        let mut starving = Survival::from_values(0.0, MAX_ENERGY);
        starving.update(5.0, false, &mut health);
        assert!(
            (health - (5.0 + HEALTH_REGEN_PER_SECOND - STARVATION_DAMAGE_PER_SECOND * 5.0)).abs()
                < 1e-4,
            "santé après famine : {health}"
        );
        starving.update(100.0, false, &mut health);
        assert_eq!(health, 0.0, "la famine finit par tuer");
    }

    #[test]
    fn low_hunger_slows_energy_regeneration_and_flags_warnings() {
        let mut fed = Survival::from_values(100.0, 10.0);
        let mut hungry = Survival::from_values(10.0, 10.0);
        let mut health = MAX_HEALTH;
        fed.update(1.0, false, &mut health);
        hungry.update(1.0, false, &mut health);
        assert!((fed.energy - 19.0).abs() < 1e-4, "énergie : {}", fed.energy);
        assert!(
            (hungry.energy - 14.5).abs() < 1e-4,
            "énergie : {}",
            hungry.energy
        );
        assert!(hungry.is_hungry());
        assert!(!fed.is_hungry());
        assert!(Survival::from_values(100.0, 10.0).is_exhausted());
        assert!(!Survival::from_values(100.0, 80.0).is_exhausted());
    }

    #[test]
    fn eating_is_refused_when_nearly_full_and_caps_hunger() {
        let mut full = Survival::from_values(96.0, MAX_ENERGY);
        assert!(!full.eat(40.0));
        assert_eq!(full.hunger, 96.0);
        let mut peckish = Survival::from_values(50.0, MAX_ENERGY);
        assert!(peckish.eat(18.0));
        assert_eq!(peckish.hunger, 68.0);
        assert!(peckish.eat(60.0));
        assert_eq!(peckish.hunger, MAX_HUNGER);
    }

    #[test]
    fn from_values_sanitizes_non_finite_and_out_of_range_values() {
        let sanitized = Survival::from_values(f32::NAN, 500.0);
        assert_eq!(sanitized.hunger, MAX_HUNGER);
        assert_eq!(sanitized.energy, MAX_ENERGY);
        let sanitized = Survival::from_values(-3.0, f32::INFINITY);
        assert_eq!(sanitized.hunger, 0.0);
        assert_eq!(sanitized.energy, MAX_ENERGY);
    }

    #[test]
    fn leaves_berries_are_deterministic_and_not_systematic() {
        let mut yes = 0;
        let mut no = 0;
        for x in 0..40 {
            let first = leaves_give_berries(2026, x, 50, 3);
            assert_eq!(first, leaves_give_berries(2026, x, 50, 3));
            if first {
                yes += 1;
            } else {
                no += 1;
            }
        }
        assert!(yes > 0 && no > 0, "chance de baie : {yes} oui / {no} non");
    }
}
