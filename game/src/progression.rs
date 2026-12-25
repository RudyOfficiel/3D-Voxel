//! Expérience du joueur (v0.4.0).
//!
//! L'expérience s'accumule en minant des minerais et en tuant des créatures. La barre du HUD
//! montre la progression vers le niveau suivant ; l'expérience servira aux futures
//! fonctionnalités. Aucun autre effet n'est appliqué pour l'instant : pas de points, pas de
//! compétences, pas de statistiques.

use astral_engine::voxel::block::Block;
use serde::{Deserialize, Serialize};

/// Expérience maximale enregistrée : borne les sauvegardes altérées.
pub const MAX_XP: u64 = 1_000_000_000;

/// Expérience gagnée en cassant un minerai.
pub const fn mining_xp(block: Block) -> u64 {
    match block {
        Block::CoalOre => 2,
        Block::CopperOre => 3,
        Block::IronOre => 5,
        Block::GoldOre => 8,
        _ => 0,
    }
}

/// Expérience nécessaire pour passer du niveau `level` au niveau suivant.
pub const fn xp_to_next(level: u32) -> u64 {
    30 + 25 * level.saturating_sub(1) as u64
}

/// Expérience accumulée par le joueur, enregistrée dans `player.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Experience {
    /// Expérience totale gagnée depuis le début de la partie.
    pub xp: u64,
}

impl Experience {
    /// Niveau courant, déduit de l'expérience totale (1 au départ).
    pub fn level(&self) -> u32 {
        let mut level = 1u32;
        let mut remaining = self.xp.min(MAX_XP);
        while remaining >= xp_to_next(level) {
            remaining -= xp_to_next(level);
            level += 1;
        }
        level
    }

    /// Expérience acquise dans le niveau courant et expérience nécessaire pour le terminer.
    /// Renvoie `(niveau, xp dans le niveau, xp pour le niveau suivant)`.
    pub fn progress(&self) -> (u32, u64, u64) {
        let mut level = 1u32;
        let mut remaining = self.xp.min(MAX_XP);
        loop {
            let needed = xp_to_next(level);
            if remaining < needed {
                return (level, remaining, needed);
            }
            remaining -= needed;
            level += 1;
        }
    }

    /// Ajoute de l'expérience et renvoie le nombre de niveaux gagnés.
    pub fn add_xp(&mut self, amount: u64) -> u32 {
        if amount == 0 {
            return 0;
        }
        let before = self.level();
        self.xp = self.xp.saturating_add(amount).min(MAX_XP);
        self.level().saturating_sub(before)
    }

    /// Borne l'expérience relue d'une sauvegarde.
    pub fn sanitized(&self) -> Self {
        Self {
            xp: self.xp.min(MAX_XP),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experience_starts_at_level_one_and_fills_towards_next_level() {
        let mut experience = Experience::default();
        assert_eq!(experience.level(), 1);
        assert_eq!(experience.progress(), (1, 0, 30));
        assert_eq!(experience.add_xp(29), 0);
        assert_eq!(experience.progress(), (1, 29, 30));
        assert_eq!(experience.add_xp(1), 1);
        assert_eq!(experience.progress(), (2, 0, 55));
        assert_eq!(experience.level(), 2);
    }

    #[test]
    fn experience_handles_multiple_levels_in_one_gain() {
        // 30 (niveau 2) + 55 (niveau 3) + 80 (niveau 4) = 165 XP.
        let mut experience = Experience::default();
        assert_eq!(experience.add_xp(164), 2);
        assert_eq!(experience.progress(), (3, 79, 80));
        assert_eq!(experience.add_xp(1), 1);
        assert_eq!(experience.progress(), (4, 0, 105));
        assert_eq!(experience.add_xp(0), 0);
    }

    #[test]
    fn experience_is_capped_and_sanitized() {
        let mut experience = Experience::default();
        let _ = experience.add_xp(MAX_XP + 500);
        assert_eq!(experience.xp, MAX_XP);
        assert_eq!(experience.sanitized(), experience);
        let dirty = Experience { xp: u64::MAX };
        assert_eq!(dirty.sanitized().xp, MAX_XP);
        assert!(dirty.level() > 1);
    }

    #[test]
    fn ores_give_experience_and_other_blocks_give_none() {
        assert_eq!(mining_xp(Block::CoalOre), 2);
        assert_eq!(mining_xp(Block::CopperOre), 3);
        assert_eq!(mining_xp(Block::IronOre), 5);
        assert_eq!(mining_xp(Block::GoldOre), 8);
        assert_eq!(mining_xp(Block::Stone), 0);
        assert_eq!(mining_xp(Block::Dirt), 0);
        assert_eq!(mining_xp(Block::Water), 0);
    }
}
