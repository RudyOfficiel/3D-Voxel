//! Artisanat : recettes simples à la main et recettes avancées près d'un établi.

use crate::inventory::{Inventory, ItemId, ItemStack};

/// Une recette transforme des ingrédients en un objet.
#[derive(Debug, Clone, Copy)]
pub struct Recipe {
    pub output: ItemStack,
    pub inputs: &'static [(ItemId, u32)],
    /// Vrai si la fabrication exige un établi à proximité.
    pub requires_workbench: bool,
}

impl Recipe {
    /// Phrase courte qui explique l'utilité du résultat.
    pub fn description(&self) -> &'static str {
        match self.output.item {
            ItemId::Planks => "Transforme le bois en planches de construction.",
            ItemId::Stick => "Taillé dans les planches pour fabriquer des outils.",
            ItemId::CraftingTable => "À placer au sol pour débloquer les recettes avancées.",
            ItemId::StoneAxe => "Coupe le bois plus vite qu'à mains nues.",
            ItemId::StonePickaxe => "Mine la pierre et les minerais plus vite.",
            ItemId::StoneSword => "Frappe plus fort au corps à corps.",
            ItemId::CookedMeat => "Restaure bien plus de faim que la viande crue.",
            _ => "Objet fabriqué à partir de ressources récoltées.",
        }
    }

    /// Vrai si les ingrédients sont réunis et si l'inventaire peut accueillir le résultat.
    pub fn can_craft(&self, inventory: &Inventory, near_workbench: bool) -> bool {
        if self.requires_workbench && !near_workbench {
            return false;
        }
        if !self
            .inputs
            .iter()
            .all(|(item, count)| inventory.count_item(*item) >= *count)
        {
            return false;
        }
        // Simulation complète : les ingrédients consommés libèrent parfois la place nécessaire.
        let mut trial = inventory.clone();
        for (item, count) in self.inputs {
            if !trial.remove_item(*item, *count) {
                return false;
            }
        }
        trial.can_add(self.output.item, self.output.count)
    }

    /// Fabrique l'objet si possible. L'opération est atomique : en cas d'échec, rien n'est modifié.
    pub fn craft(&self, inventory: &mut Inventory, near_workbench: bool) -> bool {
        if !self.can_craft(inventory, near_workbench) {
            return false;
        }
        for (item, count) in self.inputs {
            inventory.remove_item(*item, *count);
        }
        let leftover = inventory.add_item(self.output.item, self.output.count);
        debug_assert_eq!(leftover, 0, "la place a été vérifiée avant la fabrication");
        true
    }

    /// Nombre maximal de fabrications enchaînables avec l'inventaire actuel.
    ///
    /// Le calcul travaille sur une copie et s'arrête dès que les ingrédients ou la place
    /// manquent. La borne de 512 évite une boucle interminable sur un inventaire anormal.
    pub fn max_crafts(&self, inventory: &Inventory, near_workbench: bool) -> u32 {
        if self.requires_workbench && !near_workbench {
            return 0;
        }
        let mut trial = inventory.clone();
        let mut crafts = 0;
        while crafts < 512 && self.can_craft(&trial, near_workbench) {
            if !self.craft(&mut trial, near_workbench) {
                break;
            }
            crafts += 1;
        }
        crafts
    }
}

/// Recette qui produit `item`, avec son index dans [`RECIPES`].
///
/// Renvoie `None` pour les ressources brutes (bois, pierre, minerais, butin…).
pub fn recipe_for(item: ItemId) -> Option<(usize, &'static Recipe)> {
    RECIPES
        .iter()
        .enumerate()
        .find(|(_, recipe)| recipe.output.item == item)
}

/// Indication courte sur l'origine d'une ressource brute, affichée dans l'établi.
pub fn source_hint(item: ItemId) -> &'static str {
    match item {
        ItemId::Dirt => "sol et sous-sol",
        ItemId::Stone => "minage de la pierre",
        ItemId::Sand => "berges et déserts",
        ItemId::Sandstone => "sous le sable des déserts",
        ItemId::Log => "troncs d'arbres",
        ItemId::Leaves => "feuillages",
        ItemId::Planks => "fabrication à la main",
        ItemId::Stick => "fabrication à la main",
        ItemId::CraftingTable => "fabrication à la main",
        ItemId::StoneAxe | ItemId::StonePickaxe | ItemId::StoneSword | ItemId::CookedMeat => {
            "fabrication à l'établi"
        }
        ItemId::SylvainWool => "tonte d'un Sylvain",
        ItemId::ThornShard | ItemId::RawMeat => "butin d'un Roncier",
        ItemId::Berries => "cueillette dans les feuillages",
        ItemId::Coal => "minage du minerai de charbon",
        ItemId::RawIron => "minage du minerai de fer",
        ItemId::RawCopper => "minage du minerai de cuivre",
        ItemId::RawGold => "minage du minerai d'or",
        ItemId::Chest => "coffres trouvés dans les structures",
    }
}

/// Arbre lisible des matériaux nécessaires pour fabriquer `item`.
///
/// Chaque ingrédient fabriquable est développé avec sa propre recette ; les ressources
/// brutes affichent leur origine. La première ligne est le nom de l'objet fabriqué.
pub fn recipe_chain_lines(item: ItemId) -> Vec<String> {
    let mut lines = vec![item.display_name().to_string()];
    append_chain(item, "", 0, &mut lines);
    lines
}

fn append_chain(item: ItemId, prefix: &str, depth: usize, lines: &mut Vec<String>) {
    if depth >= 6 {
        return;
    }
    let Some((_, recipe)) = recipe_for(item) else {
        return;
    };
    let count = recipe.inputs.len();
    for (index, (input, quantity)) in recipe.inputs.iter().enumerate() {
        let last = index + 1 == count;
        let branch = if last { "└─" } else { "├─" };
        let child_prefix = format!("{prefix}{}", if last { "   " } else { "│  " });
        let suffix = if recipe_for(*input).is_some() {
            String::new()
        } else {
            format!("  · {}", source_hint(*input))
        };
        lines.push(format!(
            "{prefix}{branch} {} ×{quantity}{suffix}",
            input.display_name()
        ));
        append_chain(*input, &child_prefix, depth + 1, lines);
    }
}

/// Toutes les recettes connues, dans l'ordre d'affichage.
pub const RECIPES: [Recipe; 7] = [
    Recipe {
        output: ItemStack::new(ItemId::Planks, 4),
        inputs: &[(ItemId::Log, 1)],
        requires_workbench: false,
    },
    Recipe {
        output: ItemStack::new(ItemId::Stick, 4),
        inputs: &[(ItemId::Planks, 2)],
        requires_workbench: false,
    },
    Recipe {
        output: ItemStack::new(ItemId::CraftingTable, 1),
        inputs: &[(ItemId::Planks, 4)],
        requires_workbench: false,
    },
    Recipe {
        output: ItemStack::new(ItemId::StoneAxe, 1),
        inputs: &[(ItemId::Stone, 3), (ItemId::Stick, 2)],
        requires_workbench: true,
    },
    Recipe {
        output: ItemStack::new(ItemId::StonePickaxe, 1),
        inputs: &[(ItemId::Stone, 3), (ItemId::Stick, 2)],
        requires_workbench: true,
    },
    Recipe {
        output: ItemStack::new(ItemId::StoneSword, 1),
        inputs: &[(ItemId::Stone, 2), (ItemId::Stick, 1)],
        requires_workbench: true,
    },
    Recipe {
        output: ItemStack::new(ItemId::CookedMeat, 1),
        inputs: &[(ItemId::RawMeat, 1)],
        requires_workbench: true,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory_with(items: &[(ItemId, u32)]) -> Inventory {
        let mut inventory = Inventory::new();
        for &(item, count) in items {
            assert_eq!(inventory.add_item(item, count), 0);
        }
        inventory
    }

    #[test]
    fn planks_recipe_consumes_log_and_adds_four_planks() {
        let mut inventory = inventory_with(&[(ItemId::Log, 2)]);
        let recipe = &RECIPES[0];
        assert!(recipe.craft(&mut inventory, false));
        assert_eq!(inventory.count_item(ItemId::Log), 1);
        assert_eq!(inventory.count_item(ItemId::Planks), 4);
        assert!(!RECIPES[0].craft(&mut Inventory::new(), false));
    }

    #[test]
    fn workbench_recipes_are_gated() {
        let mut inventory = inventory_with(&[(ItemId::Stone, 6), (ItemId::Stick, 4)]);
        let axe = &RECIPES[3];
        assert!(axe.requires_workbench);
        assert!(!axe.can_craft(&inventory, false));
        assert!(!axe.craft(&mut inventory, false));
        assert_eq!(
            inventory.count_item(ItemId::Stone),
            6,
            "aucun ingrédient ne doit être consommé"
        );

        assert!(axe.craft(&mut inventory, true));
        assert_eq!(inventory.count_item(ItemId::StoneAxe), 1);
        assert_eq!(inventory.count_item(ItemId::Stone), 3);
        assert_eq!(inventory.count_item(ItemId::Stick), 2);
    }

    #[test]
    fn full_inventory_blocks_crafting_atomically_but_allows_freed_slots() {
        // Inventaire plein de terre, sauf une pile de 64 planches dans la dernière case :
        // consommer 2 planches ne libère pas la case, les bâtons n'ont aucune place.
        let mut tight = Inventory::new();
        for index in 0..36 {
            tight.set_slot(index, Some(ItemStack::new(ItemId::Dirt, 64)));
        }
        tight.set_slot(35, Some(ItemStack::new(ItemId::Planks, 64)));
        assert!(!RECIPES[1].can_craft(&tight, false));
        assert!(!RECIPES[1].craft(&mut tight, false));
        assert_eq!(
            tight.count_item(ItemId::Planks),
            64,
            "aucun ingrédient ne doit être consommé"
        );
        assert_eq!(tight.count_item(ItemId::Stick), 0);

        // Avec seulement 2 planches dans la dernière case, la case se libère : succès.
        tight.set_slot(35, Some(ItemStack::new(ItemId::Planks, 2)));
        assert!(RECIPES[1].craft(&mut tight, false));
        assert_eq!(tight.count_item(ItemId::Planks), 0);
        assert_eq!(tight.count_item(ItemId::Stick), 4);
    }

    #[test]
    fn cooking_meat_needs_a_workbench() {
        let mut inventory = inventory_with(&[(ItemId::RawMeat, 1)]);
        let recipe = &RECIPES[6];
        assert!(recipe.requires_workbench);
        assert!(!recipe.craft(&mut inventory, false));
        assert_eq!(inventory.count_item(ItemId::RawMeat), 1);
        assert!(recipe.craft(&mut inventory, true));
        assert_eq!(inventory.count_item(ItemId::RawMeat), 0);
        assert_eq!(inventory.count_item(ItemId::CookedMeat), 1);
        assert!(!recipe.craft(&mut inventory, true));
    }

    #[test]
    fn material_chain_expands_every_craftable_ingredient() {
        let chain = recipe_chain_lines(ItemId::StonePickaxe).join("\n");
        assert!(chain.starts_with("Pioche en pierre"), "{chain}");
        assert!(chain.contains("├─ Pierre ×3"), "{chain}");
        assert!(chain.contains("└─ Bâton ×2"), "{chain}");
        assert!(chain.contains("└─ Planches ×2"), "{chain}");
        assert!(chain.contains("└─ Bois ×1"), "{chain}");
        assert!(chain.contains("minage de la pierre"), "{chain}");
        assert!(chain.contains("troncs d'arbres"), "{chain}");
        // Les ressources brutes n'ont pas de recette, les objets fabriqués si.
        assert!(recipe_for(ItemId::Stone).is_none());
        assert!(recipe_for(ItemId::Stick).is_some());
        assert_eq!(recipe_for(ItemId::Stick).unwrap().0, 1);
        assert!(recipe_chain_lines(ItemId::Log).len() == 1);
    }

    #[test]
    fn max_crafts_counts_the_whole_chain_and_respects_the_workbench() {
        let inventory = inventory_with(&[(ItemId::Log, 3), (ItemId::Stone, 9), (ItemId::Stick, 4)]);
        assert_eq!(RECIPES[0].max_crafts(&inventory, false), 3);
        let axe = &RECIPES[3];
        assert!(axe.requires_workbench);
        assert_eq!(axe.max_crafts(&inventory, false), 0);
        assert_eq!(axe.max_crafts(&inventory, true), 2);
        assert_eq!(RECIPES[0].max_crafts(&Inventory::new(), false), 0);
    }

    #[test]
    fn crafting_chain_from_logs_to_stone_pickaxe() {
        let mut inventory = inventory_with(&[(ItemId::Log, 3), (ItemId::Stone, 3)]);
        // 3 bois → 12 planches (3 fabrications).
        for _ in 0..3 {
            assert!(RECIPES[0].craft(&mut inventory, false));
        }
        assert_eq!(inventory.count_item(ItemId::Planks), 12);
        // 4 planches → établi.
        assert!(RECIPES[2].craft(&mut inventory, false));
        assert_eq!(inventory.count_item(ItemId::CraftingTable), 1);
        // 2 planches → 4 bâtons.
        assert!(RECIPES[1].craft(&mut inventory, false));
        assert_eq!(inventory.count_item(ItemId::Stick), 4);
        assert_eq!(inventory.count_item(ItemId::Planks), 6);
        // 3 pierre + 2 bâtons → pioche en pierre (établi requis).
        assert!(!RECIPES[4].craft(&mut inventory, false));
        assert!(RECIPES[4].craft(&mut inventory, true));
        assert_eq!(inventory.count_item(ItemId::StonePickaxe), 1);
        assert_eq!(inventory.count_item(ItemId::Stone), 0);
        assert_eq!(inventory.count_item(ItemId::Stick), 2);
    }
}
