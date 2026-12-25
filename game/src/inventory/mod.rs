//! Objets, piles et inventaire du joueur.

use astral_engine::voxel::block::{Block, tile};
use serde::{Deserialize, Serialize};

/// Taille de la barre rapide (les 9 premières cases de l'inventaire).
pub const HOTBAR_SIZE: usize = 9;
/// Nombre total de cases de l'inventaire.
pub const INVENTORY_SIZE: usize = 36;
/// Taille maximale d'une pile de ressources.
pub const MAX_STACK: u32 = 64;

/// Objets du jeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemId {
    Dirt,
    Stone,
    Sand,
    Sandstone,
    Log,
    Leaves,
    Planks,
    Stick,
    CraftingTable,
    StoneAxe,
    StonePickaxe,
    StoneSword,
    SylvainWool,
    ThornShard,
    Berries,
    RawMeat,
    CookedMeat,
    Coal,
    RawIron,
    RawCopper,
    RawGold,
    Chest,
}

impl ItemId {
    /// Tous les objets, dans l'ordre d'affichage (tests et outillage).
    #[allow(dead_code)]
    pub const ALL: [ItemId; 22] = [
        ItemId::Dirt,
        ItemId::Stone,
        ItemId::Sand,
        ItemId::Sandstone,
        ItemId::Log,
        ItemId::Leaves,
        ItemId::Planks,
        ItemId::Stick,
        ItemId::CraftingTable,
        ItemId::StoneAxe,
        ItemId::StonePickaxe,
        ItemId::StoneSword,
        ItemId::SylvainWool,
        ItemId::ThornShard,
        ItemId::Berries,
        ItemId::RawMeat,
        ItemId::CookedMeat,
        ItemId::Coal,
        ItemId::RawIron,
        ItemId::RawCopper,
        ItemId::RawGold,
        ItemId::Chest,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            ItemId::Dirt => "Terre",
            ItemId::Stone => "Pierre",
            ItemId::Sand => "Sable",
            ItemId::Sandstone => "Grès",
            ItemId::Log => "Bois",
            ItemId::Leaves => "Feuilles",
            ItemId::Planks => "Planches",
            ItemId::Stick => "Bâton",
            ItemId::CraftingTable => "Établi",
            ItemId::StoneAxe => "Hache en pierre",
            ItemId::StonePickaxe => "Pioche en pierre",
            ItemId::StoneSword => "Épée en pierre",
            ItemId::SylvainWool => "Laine de Sylvain",
            ItemId::ThornShard => "Éclat de ronce",
            ItemId::Berries => "Baies",
            ItemId::RawMeat => "Viande crue",
            ItemId::CookedMeat => "Viande grillée",
            ItemId::Coal => "Charbon",
            ItemId::RawIron => "Fer brut",
            ItemId::RawCopper => "Cuivre brut",
            ItemId::RawGold => "Or brut",
            ItemId::Chest => "Coffre",
        }
    }

    /// Valeur nutritive (faim regagnée), `None` si l'objet ne se mange pas.
    pub const fn food_nutrition(self) -> Option<f32> {
        match self {
            ItemId::Berries => Some(12.0),
            ItemId::RawMeat => Some(18.0),
            ItemId::CookedMeat => Some(40.0),
            _ => None,
        }
    }

    /// Bloc posable correspondant à l'objet, s'il y en a un.
    pub const fn block(self) -> Option<Block> {
        match self {
            ItemId::Dirt => Some(Block::Dirt),
            ItemId::Stone => Some(Block::Stone),
            ItemId::Sand => Some(Block::Sand),
            ItemId::Sandstone => Some(Block::Sandstone),
            ItemId::Log => Some(Block::Log),
            ItemId::Leaves => Some(Block::Leaves),
            ItemId::Planks => Some(Block::Planks),
            ItemId::CraftingTable => Some(Block::CraftingTable),
            ItemId::Chest => Some(Block::Chest),
            _ => None,
        }
    }

    /// Objet obtenu en cassant un bloc.
    pub const fn from_block(block: Block) -> Option<ItemId> {
        match block {
            // Casser de l'herbe donne de la terre (pas de bloc d'herbe dans l'inventaire).
            Block::Grass | Block::Dirt => Some(ItemId::Dirt),
            Block::Stone => Some(ItemId::Stone),
            Block::Sand => Some(ItemId::Sand),
            Block::Sandstone => Some(ItemId::Sandstone),
            Block::Log => Some(ItemId::Log),
            Block::Leaves => Some(ItemId::Leaves),
            Block::Planks => Some(ItemId::Planks),
            Block::CraftingTable => Some(ItemId::CraftingTable),
            Block::CoalOre => Some(ItemId::Coal),
            Block::IronOre => Some(ItemId::RawIron),
            Block::CopperOre => Some(ItemId::RawCopper),
            Block::GoldOre => Some(ItemId::RawGold),
            Block::Chest => Some(ItemId::Chest),
            Block::Air | Block::Bedrock | Block::Water | Block::WaterFalling => None,
            Block::WaterFlow1
            | Block::WaterFlow2
            | Block::WaterFlow3
            | Block::WaterFlow4
            | Block::WaterFlow5
            | Block::WaterFlow6
            | Block::WaterFlow7 => None,
        }
    }

    pub const fn max_stack(self) -> u32 {
        if self.is_tool() { 1 } else { MAX_STACK }
    }

    pub const fn is_tool(self) -> bool {
        matches!(
            self,
            ItemId::StoneAxe | ItemId::StonePickaxe | ItemId::StoneSword
        )
    }

    /// Tuile d'atlas utilisée comme icône.
    pub const fn icon_tile(self) -> u8 {
        match self {
            ItemId::Dirt => tile::DIRT,
            ItemId::Stone => tile::STONE,
            ItemId::Sand => tile::SAND,
            ItemId::Sandstone => tile::SANDSTONE,
            ItemId::Log => tile::LOG_SIDE,
            ItemId::Leaves => tile::LEAVES,
            ItemId::Planks => tile::PLANKS,
            ItemId::Stick => tile::STICK,
            ItemId::CraftingTable => tile::TABLE_TOP,
            ItemId::StoneAxe => tile::AXE,
            ItemId::StonePickaxe => tile::PICKAXE,
            ItemId::StoneSword => tile::SWORD,
            ItemId::SylvainWool => tile::WOOL,
            ItemId::ThornShard => tile::SHARD,
            ItemId::Berries => tile::BERRIES,
            ItemId::RawMeat => tile::RAW_MEAT,
            ItemId::CookedMeat => tile::COOKED_MEAT,
            ItemId::Coal => tile::COAL,
            ItemId::RawIron => tile::RAW_IRON,
            ItemId::RawCopper => tile::RAW_COPPER,
            ItemId::RawGold => tile::RAW_GOLD,
            ItemId::Chest => tile::CHEST,
        }
    }
}

/// Pile d'objets dans une case d'inventaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemStack {
    pub item: ItemId,
    pub count: u32,
}

impl ItemStack {
    pub const fn new(item: ItemId, count: u32) -> Self {
        Self { item, count }
    }
}

/// Inventaire de 36 cases ; les 9 premières forment la barre rapide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    slots: Vec<Option<ItemStack>>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self::new()
    }
}

impl Inventory {
    pub fn new() -> Self {
        Self {
            slots: vec![None; INVENTORY_SIZE],
        }
    }

    pub fn slots(&self) -> &[Option<ItemStack>] {
        &self.slots
    }

    pub fn slot(&self, index: usize) -> Option<ItemStack> {
        self.slots.get(index).copied().flatten()
    }

    /// Place autant d'objets que possible et renvoie le reliquat qui n'a pas pu entrer.
    ///
    /// Les piles existantes sont complétées d'abord, puis les cases vides sont remplies en
    /// commençant par la barre rapide.
    pub fn add_item(&mut self, item: ItemId, mut count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        let max_stack = item.max_stack();
        for slot in self.slots.iter_mut() {
            if count == 0 {
                break;
            }
            if let Some(stack) = slot {
                if stack.item == item && stack.count < max_stack {
                    let space = max_stack - stack.count;
                    let take = space.min(count);
                    stack.count += take;
                    count -= take;
                }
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

    /// Place combien d'unités de `item` peuvent encore entrer.
    pub fn capacity_for(&self, item: ItemId) -> u32 {
        let max_stack = item.max_stack();
        self.slots
            .iter()
            .map(|slot| match slot {
                None => max_stack,
                Some(stack) if stack.item == item => max_stack.saturating_sub(stack.count),
                Some(_) => 0,
            })
            .sum()
    }

    pub fn can_add(&self, item: ItemId, count: u32) -> bool {
        self.capacity_for(item) >= count
    }

    pub fn count_item(&self, item: ItemId) -> u32 {
        self.slots
            .iter()
            .filter_map(|slot| slot.as_ref())
            .filter(|stack| stack.item == item)
            .map(|stack| stack.count)
            .sum()
    }

    /// Retire `count` unités de `item` si elles sont disponibles (en commençant par les dernières
    /// cases pour préserver la barre rapide). Renvoie faux si le stock est insuffisant.
    pub fn remove_item(&mut self, item: ItemId, mut count: u32) -> bool {
        if self.count_item(item) < count {
            return false;
        }
        for slot in self.slots.iter_mut().rev() {
            if count == 0 {
                break;
            }
            if let Some(stack) = slot {
                if stack.item == item {
                    let take = stack.count.min(count);
                    stack.count -= take;
                    count -= take;
                    if stack.count == 0 {
                        *slot = None;
                    }
                }
            }
        }
        true
    }

    /// Pile actuellement sélectionnée sur la barre rapide.
    pub fn selected(&self, hotbar_index: usize) -> Option<ItemStack> {
        self.slots.get(hotbar_index).copied().flatten()
    }

    /// Consomme un objet de la case sélectionnée (pose d'un bloc).
    pub fn consume_selected(&mut self, hotbar_index: usize) {
        if let Some(slot) = self.slots.get_mut(hotbar_index) {
            if let Some(stack) = slot {
                stack.count = stack.count.saturating_sub(1);
                if stack.count == 0 {
                    *slot = None;
                }
            }
        }
    }

    /// Renvoie un inventaire valide : 36 cases au plus, piles dans les limites de l'objet
    /// (outils non empilés, ressources ≤ 64), cases vides ou quantités nulles ignorées.
    ///
    /// Sert à valider un inventaire relu depuis une sauvegarde altérée.
    pub fn sanitized(&self) -> Self {
        let mut clean = Self::new();
        for stack in self.slots.iter().take(INVENTORY_SIZE).flatten() {
            if stack.count == 0 {
                continue;
            }
            let count = stack.count.min(stack.item.max_stack());
            let _ = clean.add_item(stack.item, count);
        }
        clean
    }

    /// Vide entièrement l'inventaire et renvoie toutes les piles retirées, dans l'ordre des cases.
    pub fn take_all(&mut self) -> Vec<ItemStack> {
        let mut stacks = Vec::new();
        for slot in self.slots.iter_mut() {
            if let Some(stack) = slot.take() {
                stacks.push(stack);
            }
        }
        stacks
    }

    /// Remplace une case (chargement, outils).
    /// Utilisé par les tests et l'outillage.
    #[allow(dead_code)]
    pub fn set_slot(&mut self, index: usize, stack: Option<ItemStack>) {
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = stack;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_clamps_counts_truncates_extra_slots_and_ignores_zero_stacks() {
        let mut raw = Inventory::new();
        raw.set_slot(0, Some(ItemStack::new(ItemId::Dirt, 500)));
        raw.set_slot(1, Some(ItemStack::new(ItemId::StoneSword, 7)));
        raw.set_slot(2, Some(ItemStack::new(ItemId::Stone, 0)));
        raw.set_slot(3, Some(ItemStack::new(ItemId::Planks, 10)));
        raw.set_slot(4, Some(ItemStack::new(ItemId::Planks, 60)));
        // Cases en trop (au-delà de 36) : ignorées.
        raw.slots = raw
            .slots
            .into_iter()
            .chain((0..5).map(|_| Some(ItemStack::new(ItemId::Log, 64))))
            .collect();
        assert!(raw.slots().len() > INVENTORY_SIZE);

        let clean = raw.sanitized();
        assert_eq!(clean.slots().len(), INVENTORY_SIZE);
        assert_eq!(
            clean.count_item(ItemId::Dirt),
            MAX_STACK,
            "pile bornée à 64"
        );
        assert_eq!(
            clean.count_item(ItemId::StoneSword),
            1,
            "un outil ne s'empile pas"
        );
        assert_eq!(clean.count_item(ItemId::Stone), 0, "quantité nulle ignorée");
        assert_eq!(
            clean.count_item(ItemId::Planks),
            70,
            "piles fusionnées dans les limites"
        );
        assert_eq!(
            clean.count_item(ItemId::Log),
            0,
            "cases au-delà de 36 ignorées"
        );
        assert!(clean.slot(0).is_some());
    }

    #[test]
    fn take_all_empties_the_inventory_and_returns_every_stack() {
        let mut inventory = Inventory::new();
        inventory.add_item(ItemId::Dirt, 40);
        inventory.add_item(ItemId::StoneAxe, 1);
        inventory.add_item(ItemId::Dirt, 30);
        let taken = inventory.take_all();
        assert_eq!(
            taken,
            vec![
                ItemStack::new(ItemId::Dirt, 64),
                ItemStack::new(ItemId::StoneAxe, 1),
                ItemStack::new(ItemId::Dirt, 6),
            ]
        );
        assert!(inventory.slots().iter().all(|slot| slot.is_none()));
        assert!(inventory.take_all().is_empty());
    }

    #[test]
    fn add_stacks_into_existing_partial_stacks() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.add_item(ItemId::Dirt, 40), 0);
        assert_eq!(inventory.add_item(ItemId::Dirt, 30), 0);
        assert_eq!(inventory.slot(0), Some(ItemStack::new(ItemId::Dirt, 64)));
        assert_eq!(inventory.slot(1), Some(ItemStack::new(ItemId::Dirt, 6)));
        assert_eq!(inventory.count_item(ItemId::Dirt), 70);
    }

    #[test]
    fn add_returns_leftover_when_inventory_is_full() {
        let mut inventory = Inventory::new();
        // Remplit les 36 cases avec 64 pierres chacune.
        let leftover = inventory.add_item(ItemId::Stone, 64 * 36 + 5);
        assert_eq!(leftover, 5);
        assert_eq!(inventory.count_item(ItemId::Stone), 64 * 36);
        assert_eq!(inventory.add_item(ItemId::Stone, 1), 1);
    }

    #[test]
    fn tools_do_not_stack() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.add_item(ItemId::StoneSword, 2), 0);
        assert_eq!(
            inventory.slot(0),
            Some(ItemStack::new(ItemId::StoneSword, 1))
        );
        assert_eq!(
            inventory.slot(1),
            Some(ItemStack::new(ItemId::StoneSword, 1))
        );
        // Chaque outil occupe sa propre case : il faut 36 cases pour 36 épées, la 37e est refusée.
        assert_eq!(inventory.add_item(ItemId::StoneSword, 34), 0);
        assert_eq!(
            inventory.slot(35),
            Some(ItemStack::new(ItemId::StoneSword, 1))
        );
        assert_eq!(inventory.add_item(ItemId::StoneSword, 1), 1);
    }

    #[test]
    fn remove_item_fails_without_enough_and_preserves_hotbar_first() {
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(ItemStack::new(ItemId::Planks, 10)));
        inventory.set_slot(30, Some(ItemStack::new(ItemId::Planks, 8)));
        assert!(!inventory.remove_item(ItemId::Planks, 19));
        assert_eq!(inventory.count_item(ItemId::Planks), 18);
        assert!(inventory.remove_item(ItemId::Planks, 12));
        // Les dernières cases sont vidées en premier : la barre rapide garde 6 planches.
        assert_eq!(inventory.slot(0), Some(ItemStack::new(ItemId::Planks, 6)));
        assert_eq!(inventory.slot(30), None);
    }

    #[test]
    fn consume_selected_clears_empty_stack() {
        let mut inventory = Inventory::new();
        inventory.set_slot(2, Some(ItemStack::new(ItemId::Dirt, 1)));
        inventory.consume_selected(2);
        assert_eq!(inventory.slot(2), None);
    }

    #[test]
    fn blocks_map_to_items_and_back() {
        for item in ItemId::ALL {
            if let Some(block) = item.block() {
                assert!(Block::PLACEABLE.contains(&block));
                assert!(item.icon_tile() < tile::TILE_COUNT);
            }
        }
        assert_eq!(ItemId::from_block(Block::Grass), Some(ItemId::Dirt));
        assert_eq!(ItemId::from_block(Block::Bedrock), None);
        assert_eq!(ItemId::from_block(Block::Air), None);
        assert_eq!(ItemId::CraftingTable.block(), Some(Block::CraftingTable));
        assert_eq!(ItemId::Chest.block(), Some(Block::Chest));
        assert_eq!(ItemId::from_block(Block::Chest), Some(ItemId::Chest));
        assert_eq!(ItemId::Stick.block(), None);
    }

    #[test]
    fn ores_give_their_raw_items_and_are_not_placeable() {
        for (block, item) in [
            (Block::CoalOre, ItemId::Coal),
            (Block::IronOre, ItemId::RawIron),
            (Block::CopperOre, ItemId::RawCopper),
            (Block::GoldOre, ItemId::RawGold),
        ] {
            assert_eq!(ItemId::from_block(block), Some(item));
            assert_eq!(item.block(), None);
            assert_eq!(item.food_nutrition(), None);
            assert!(!item.is_tool());
            assert_eq!(item.max_stack(), MAX_STACK);
            assert!(item.icon_tile() < tile::TILE_COUNT);
            assert!(!item.display_name().is_empty());
        }
        assert!(ItemId::ALL.contains(&ItemId::Coal));
        assert!(ItemId::ALL.contains(&ItemId::RawGold));
    }

    #[test]
    fn foods_are_not_placeable_and_have_a_nutrition_value() {
        let foods = [
            (ItemId::Berries, 12.0),
            (ItemId::RawMeat, 18.0),
            (ItemId::CookedMeat, 40.0),
        ];
        for (item, nutrition) in foods {
            assert_eq!(item.block(), None);
            assert_eq!(item.food_nutrition(), Some(nutrition));
            assert_eq!(item.max_stack(), MAX_STACK);
            assert!(item.icon_tile() < tile::TILE_COUNT);
        }
        assert_eq!(ItemId::Dirt.food_nutrition(), None);
        assert_eq!(ItemId::StoneSword.food_nutrition(), None);
    }

    #[test]
    fn inventory_round_trips_through_json() {
        let mut inventory = Inventory::new();
        inventory.add_item(ItemId::Log, 12);
        inventory.add_item(ItemId::StonePickaxe, 1);
        inventory.remove_item(ItemId::Log, 4);
        let json = serde_json::to_string(&inventory).unwrap();
        let parsed: Inventory = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, inventory);
    }
}
