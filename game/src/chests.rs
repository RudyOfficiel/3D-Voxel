//! Coffres et butin : états de 27 cases, butin déterministe et persistance.

use std::collections::HashMap;

use astral_engine::core::rng::{Rng, hash3};
use astral_engine::world::WORLD_HEIGHT;
use glam::IVec3;
use serde::{Deserialize, Deserializer, Serialize};

use crate::inventory::{Inventory, ItemId, ItemStack};

/// Nombre de cases d'un coffre (grille de 9×3).
pub const CHEST_SLOTS: usize = 27;

/// Une entrée de la table de butin : objet, poids et bornes de quantité.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LootEntry {
    pub item: ItemId,
    pub weight: u32,
    pub min: u32,
    pub max: u32,
}

impl LootEntry {
    const fn new(item: ItemId, weight: u32, min: u32, max: u32) -> Self {
        Self {
            item,
            weight,
            min,
            max,
        }
    }
}

/// Table de butin pondérée des coffres. Les quantités restent dans les bornes de pile.
pub const LOOT_TABLE: &[LootEntry] = &[
    LootEntry::new(ItemId::Planks, 22, 2, 6),
    LootEntry::new(ItemId::Log, 16, 1, 4),
    LootEntry::new(ItemId::Stick, 14, 1, 4),
    LootEntry::new(ItemId::Coal, 12, 1, 4),
    LootEntry::new(ItemId::RawIron, 8, 1, 3),
    LootEntry::new(ItemId::RawCopper, 8, 1, 3),
    LootEntry::new(ItemId::RawGold, 2, 1, 2),
    LootEntry::new(ItemId::Berries, 10, 2, 5),
    LootEntry::new(ItemId::CookedMeat, 6, 1, 3),
    LootEntry::new(ItemId::StonePickaxe, 1, 1, 1),
];

/// Contenu d'un coffre : 27 cases, piles absentes ou vides autorisées.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChestState {
    slots: Vec<Option<ItemStack>>,
}

impl Default for ChestState {
    fn default() -> Self {
        Self::new()
    }
}

impl ChestState {
    /// Coffre vide.
    pub fn new() -> Self {
        Self {
            slots: vec![None; CHEST_SLOTS],
        }
    }

    /// Construit un état propre à partir de cases arbitraires (27 cases, quantités bornées).
    pub fn from_slots(slots: &[Option<ItemStack>]) -> Self {
        let mut clean = Vec::with_capacity(CHEST_SLOTS);
        for slot in slots.iter().take(CHEST_SLOTS) {
            clean.push(slot.and_then(clean_stack));
        }
        clean.resize(CHEST_SLOTS, None);
        Self { slots: clean }
    }

    pub fn slots(&self) -> &[Option<ItemStack>] {
        &self.slots
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    /// Renvoie une copie nettoyée : 27 cases, quantités nulles retirées, piles bornées.
    #[allow(dead_code)]
    pub fn sanitized(&self) -> Self {
        Self::from_slots(&self.slots)
    }

    /// Place autant d'objets que possible et renvoie le reliquat.
    pub fn add_item(&mut self, item: ItemId, mut count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        let max_stack = item.max_stack();
        for slot in self.slots.iter_mut() {
            if count == 0 {
                break;
            }
            if let Some(stack) = slot
                && stack.item == item
                && stack.count < max_stack
            {
                let take = (max_stack - stack.count).min(count);
                stack.count += take;
                count -= take;
            }
        }
        for slot in self.slots.iter_mut() {
            if count == 0 {
                break;
            }
            if slot.is_none() {
                let take = count.min(max_stack);
                *slot = Some(ItemStack::new(item, take));
                count -= take;
            }
        }
        count
    }

    /// Déplace tout le contenu possible du coffre vers l'inventaire.
    ///
    /// Si l'inventaire est plein, le reliquat reste dans sa case d'origine. Renvoie les gains
    /// effectifs regroupés par objet, dans l'ordre des cases.
    pub fn take_all_into(&mut self, inventory: &mut Inventory) -> Vec<(ItemId, u32)> {
        let mut gains: Vec<(ItemId, u32)> = Vec::new();
        for slot in self.slots.iter_mut() {
            let Some(stack) = *slot else {
                continue;
            };
            let leftover = inventory.add_item(stack.item, stack.count);
            let moved = stack.count - leftover;
            if moved == 0 {
                continue;
            }
            if let Some((_, total)) = gains.iter_mut().find(|(item, _)| *item == stack.item) {
                *total += moved;
            } else {
                gains.push((stack.item, moved));
            }
            if leftover == 0 {
                *slot = None;
            } else {
                *slot = Some(ItemStack::new(stack.item, leftover));
            }
        }
        gains
    }

    /// Déplace une pile du coffre vers l'inventaire (reliquat laissé dans le coffre).
    pub fn move_slot_to_inventory(&mut self, index: usize, inventory: &mut Inventory) -> u32 {
        let Some(stack) = self.slots.get(index).copied().flatten() else {
            return 0;
        };
        let leftover = inventory.add_item(stack.item, stack.count);
        let moved = stack.count - leftover;
        if moved == 0 {
            return 0;
        }
        self.slots[index] = (leftover > 0).then_some(ItemStack::new(stack.item, leftover));
        moved
    }

    /// Déplace une pile de l'inventaire vers le coffre (reliquat laissé dans l'inventaire).
    pub fn move_inventory_slot(&mut self, index: usize, inventory: &mut Inventory) -> u32 {
        let Some(stack) = inventory.slot(index) else {
            return 0;
        };
        let leftover = self.add_item(stack.item, stack.count);
        let moved = stack.count - leftover;
        if moved == 0 {
            return 0;
        }
        inventory.set_slot(
            index,
            (leftover > 0).then_some(ItemStack::new(stack.item, leftover)),
        );
        moved
    }
}

fn clean_stack(stack: ItemStack) -> Option<ItemStack> {
    (stack.count > 0).then(|| ItemStack::new(stack.item, stack.count.min(stack.item.max_stack())))
}

/// Butin déterministe d'un coffre : même graine et même position donnent le même contenu.
pub fn loot_for_chest(seed: u64, pos: IVec3) -> ChestState {
    let total_weight: u32 = LOOT_TABLE.iter().map(|entry| entry.weight).sum();
    let mut rng = Rng::new(hash3(pos.x, pos.y, pos.z, seed ^ 0x0043_4845_5354));
    // Trois à six tirages pondérés, empilés dans les 27 cases.
    let draws = 3 + (rng.next_u32() % 4) as usize;
    let mut state = ChestState::new();
    for _ in 0..draws {
        let mut roll = rng.next_u32() % total_weight.max(1);
        let mut chosen = LOOT_TABLE[0];
        for &entry in LOOT_TABLE {
            if roll < entry.weight {
                chosen = entry;
                break;
            }
            roll -= entry.weight;
        }
        let span = chosen.max.saturating_sub(chosen.min) + 1;
        let count = chosen.min + rng.next_u32() % span.max(1);
        let _ = state.add_item(chosen.item, count);
    }
    state
}

/// Sauvegarde d'un coffre : position monde et 27 cases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChestSave {
    pub position: [i32; 3],
    pub slots: Vec<Option<ItemStack>>,
}

impl ChestSave {
    fn from_state(pos: IVec3, state: &ChestState) -> Self {
        Self {
            position: [pos.x, pos.y, pos.z],
            slots: state.slots.clone(),
        }
    }
}

/// Désérialisation tolérante : une entrée de pile invalide (objet inconnu, quantité aberrante,
/// type inattendu) est remplacée par une case vide au lieu de corrompre toute la sauvegarde.
impl<'de> Deserialize<'de> for ChestSave {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct RawChest {
            #[serde(default)]
            position: Option<serde_json::Value>,
            #[serde(default)]
            slots: Option<serde_json::Value>,
        }

        let raw = RawChest::deserialize(deserializer)?;
        let position = raw
            .position
            .and_then(|value| serde_json::from_value::<[i32; 3]>(value).ok())
            .unwrap_or([i32::MIN, i32::MIN, i32::MIN]);
        let mut slots = Vec::with_capacity(CHEST_SLOTS);
        if let Some(serde_json::Value::Array(values)) = raw.slots {
            for value in values.into_iter().take(CHEST_SLOTS) {
                let stack = serde_json::from_value::<ItemStack>(value)
                    .ok()
                    .and_then(clean_stack);
                slots.push(stack);
            }
        }
        slots.resize(CHEST_SLOTS, None);
        Ok(Self { position, slots })
    }
}

/// Ensemble des coffres ouverts (ou placés par le joueur) d'une partie.
#[derive(Debug, Clone, Default)]
pub struct Chests {
    chests: HashMap<IVec3, ChestState>,
}

impl Chests {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.chests.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.chests.is_empty()
    }

    #[allow(dead_code)]
    pub fn contains(&self, pos: IVec3) -> bool {
        self.chests.contains_key(&pos)
    }

    pub fn get(&self, pos: IVec3) -> Option<&ChestState> {
        self.chests.get(&pos)
    }

    pub fn get_mut(&mut self, pos: IVec3) -> Option<&mut ChestState> {
        self.chests.get_mut(&pos)
    }

    #[allow(dead_code)]
    pub fn insert(&mut self, pos: IVec3, state: ChestState) -> Option<ChestState> {
        self.chests.insert(pos, state.sanitized())
    }

    /// Enregistre un coffre vide (coffre posé par le joueur).
    pub fn insert_empty(&mut self, pos: IVec3) {
        self.chests.insert(pos, ChestState::new());
    }

    pub fn remove(&mut self, pos: IVec3) -> Option<ChestState> {
        self.chests.remove(&pos)
    }

    /// Ouvre un coffre ; à la première ouverture, son butin est tiré et enregistré.
    pub fn open_or_create(&mut self, seed: u64, pos: IVec3) -> &mut ChestState {
        self.chests
            .entry(pos)
            .or_insert_with(|| loot_for_chest(seed, pos))
    }

    /// Déplace tout le contenu possible d'un coffre vers l'inventaire.
    pub fn take_all(&mut self, pos: IVec3, inventory: &mut Inventory) -> Vec<(ItemId, u32)> {
        self.chests
            .get_mut(&pos)
            .map(|state| state.take_all_into(inventory))
            .unwrap_or_default()
    }

    /// Reconstruit les coffres depuis une sauvegarde, en ignorant les positions hors monde
    /// et en nettoyant les piles invalides. Une position en double ne garde que la première.
    pub fn from_save(saves: &[ChestSave]) -> Self {
        let mut chests = Self::new();
        for save in saves {
            let [x, y, z] = save.position;
            if !(0..WORLD_HEIGHT).contains(&y) {
                continue;
            }
            let pos = IVec3::new(x, y, z);
            if chests.chests.contains_key(&pos) {
                continue;
            }
            chests
                .chests
                .insert(pos, ChestState::from_slots(&save.slots));
        }
        chests
    }

    /// Sérialise les coffres dans un ordre déterministe (position croissante).
    pub fn to_save(&self) -> Vec<ChestSave> {
        let mut entries: Vec<(&IVec3, &ChestState)> = self.chests.iter().collect();
        entries.sort_by_key(|(pos, _)| (pos.x, pos.y, pos.z));
        entries
            .into_iter()
            .map(|(pos, state)| ChestSave::from_state(*pos, state))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loot_is_deterministic_bounded_and_uses_only_known_items() {
        for entry in LOOT_TABLE {
            assert!(ItemId::ALL.contains(&entry.item));
            assert!(entry.weight > 0);
            assert!(entry.min >= 1 && entry.min <= entry.max);
            assert!(entry.max <= entry.item.max_stack());
        }
        assert_eq!(LOOT_TABLE.iter().map(|e| e.weight).sum::<u32>(), 99);
        for seed in [0u64, 2026, 42, u64::MAX] {
            for pos in [
                IVec3::new(0, 30, 0),
                IVec3::new(-128, 12, 64),
                IVec3::new(300, 45, -17),
            ] {
                let a = loot_for_chest(seed, pos);
                let b = loot_for_chest(seed, pos);
                assert_eq!(a, b);
                assert_eq!(a.slots().len(), CHEST_SLOTS);
                assert!(!a.is_empty());
                for stack in a.slots().iter().flatten() {
                    assert!(ItemId::ALL.contains(&stack.item));
                    assert!(stack.count >= 1 && stack.count <= stack.item.max_stack());
                }
            }
        }
        // Le tirage dépend de la position.
        let here = loot_for_chest(2026, IVec3::new(10, 30, 10));
        let there = loot_for_chest(2026, IVec3::new(11, 30, 10));
        assert_ne!(here, there);
    }

    #[test]
    fn first_open_registers_deterministic_loot_and_take_all_respects_capacity() {
        let mut chests = Chests::new();
        let pos = IVec3::new(4, 32, 7);
        assert!(chests.is_empty());
        let expected = loot_for_chest(99, pos);
        {
            let state = chests.open_or_create(99, pos);
            assert_eq!(state, &expected);
        }
        assert_eq!(chests.len(), 1);
        // Modifier le coffre puis le rouvrir ne retire pas un nouveau butin.
        let modified = {
            let state = chests.open_or_create(99, pos);
            state.slots[0] = None;
            state.clone()
        };
        assert_ne!(modified, expected);
        {
            let reopened = chests.open_or_create(99, pos);
            assert_eq!(reopened, &modified);
        }
        assert_eq!(chests.get(pos).unwrap(), &modified);

        // Inventaire presque plein : le reliquat reste dans le coffre.
        let mut chest = ChestState::new();
        chest.add_item(ItemId::Planks, 60);
        chest.add_item(ItemId::Dirt, 40);
        let mut inv = Inventory::new();
        // 35 cases pleines de pierre + une pile de 60 planches : il reste 4 places pour les
        // planches, et aucune pour la terre.
        inv.add_item(ItemId::Stone, 64 * 35);
        inv.add_item(ItemId::Planks, 60);
        let gains = chest.take_all_into(&mut inv);
        assert_eq!(gains, vec![(ItemId::Planks, 4)]);
        assert_eq!(chest.slots()[0], Some(ItemStack::new(ItemId::Planks, 56)));
        assert_eq!(chest.slots()[1], Some(ItemStack::new(ItemId::Dirt, 40)));
        assert_eq!(inv.count_item(ItemId::Planks), 64);
        // Un inventaire vide peut tout prendre.
        let mut empty = Inventory::new();
        let gains = chest.take_all_into(&mut empty);
        assert_eq!(gains, vec![(ItemId::Planks, 56), (ItemId::Dirt, 40)]);
        assert!(chest.is_empty());
        assert_eq!(empty.count_item(ItemId::Planks), 56);
        assert_eq!(empty.count_item(ItemId::Dirt), 40);
    }

    #[test]
    fn single_stack_transfers_leave_leftovers_without_duplication() {
        let mut chest = ChestState::new();
        chest.add_item(ItemId::Log, 30);
        let mut inv = Inventory::new();
        // 35 cases pleines de pierre + une pile de 40 bûches : 24 places libres pour les bûches.
        inv.add_item(ItemId::Stone, 64 * 35);
        inv.add_item(ItemId::Log, 40);
        assert_eq!(chest.move_slot_to_inventory(0, &mut inv), 24);
        assert_eq!(chest.slots()[0], Some(ItemStack::new(ItemId::Log, 6)));
        assert_eq!(inv.count_item(ItemId::Log), 64);

        // Retour d'une pile de l'inventaire vers le coffre, avec reliquat si le coffre est plein.
        let mut chest = ChestState::new();
        for _ in 0..CHEST_SLOTS {
            chest.add_item(ItemId::Stone, 64);
        }
        let mut inv = Inventory::new();
        inv.add_item(ItemId::Planks, 20);
        assert_eq!(chest.move_inventory_slot(0, &mut inv), 0);
        assert_eq!(inv.slot(0), Some(ItemStack::new(ItemId::Planks, 20)));

        // 26 cases pleines de pierre + une pile de 60 planches : 4 places seulement.
        let mut chest = ChestState::new();
        for _ in 0..26 {
            chest.add_item(ItemId::Stone, 64);
        }
        chest.add_item(ItemId::Planks, 60);
        let mut inv = Inventory::new();
        inv.add_item(ItemId::Planks, 20);
        assert_eq!(chest.move_inventory_slot(0, &mut inv), 4);
        assert_eq!(inv.slot(0), Some(ItemStack::new(ItemId::Planks, 16)));
        assert_eq!(chest.slots()[26], Some(ItemStack::new(ItemId::Planks, 64)));
    }

    #[test]
    fn save_round_trip_skips_invalid_positions_and_cleans_invalid_stacks() {
        let pos = IVec3::new(10, 30, -4);
        let mut state = ChestState::new();
        state.add_item(ItemId::Coal, 7);
        state.add_item(ItemId::StoneSword, 1);
        let mut chests = Chests::new();
        chests.insert(pos, state.clone());
        let saves = chests.to_save();
        let restored = Chests::from_save(&saves);
        assert_eq!(restored.len(), 1);
        assert_eq!(restored.get(pos), Some(&state));

        // Entrées invalides : hauteur hors monde, pile absente, objet inconnu, quantité nulle.
        let json = serde_json::json!({
            "chests": [
                {"position": [0, 64, 0], "slots": []},
                {"position": [0, -1, 0], "slots": []},
                {"position": [2, 12, 3], "slots": [
                    {"item": "coal", "count": 500},
                    {"item": "objet_inconnu", "count": 1},
                    null,
                    {"count": 4}
                ]},
                {"position": [2, 12, 3], "slots": []}
            ]
        });
        #[derive(Deserialize)]
        struct Wrapper {
            #[serde(default)]
            chests: Vec<ChestSave>,
        }
        let parsed: Wrapper = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.chests.len(), 4);
        let restored = Chests::from_save(&parsed.chests);
        assert_eq!(restored.len(), 1);
        let state = restored.get(IVec3::new(2, 12, 3)).unwrap();
        assert_eq!(state.slots().len(), CHEST_SLOTS);
        assert_eq!(state.slots()[0], Some(ItemStack::new(ItemId::Coal, 64)));
        assert!(state.slots()[1].is_none());
        assert!(state.slots()[3].is_none());
    }
}
