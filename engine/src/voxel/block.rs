//! Registre des blocs, faces et tuiles de l'atlas de textures.

/// Identifiant compact d'un bloc tel que stocké dans les chunks et les sauvegardes.
pub type BlockId = u16;

/// Blocs disponibles dans la première version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum Block {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    Sand = 4,
    Log = 5,
    Leaves = 6,
    Planks = 7,
    CraftingTable = 8,
    Bedrock = 9,
    /// Eau statique (mers, rivières, lacs), transparente et non solide (v0.3.0).
    Water = 10,
    /// Minerais (v0.3.0, étape C).
    CoalOre = 11,
    IronOre = 12,
    CopperOre = 13,
    GoldOre = 14,
    /// Grès du sous-sol désertique (v0.3.0).
    Sandstone = 15,
    /// Coffre posé par les structures (v0.3.0, étape D).
    Chest = 16,
    /// Eau en chute libre (v0.4.0).
    WaterFalling = 17,
    /// Eau courante, du niveau 1 (près de la source) au niveau 7 (le plus loin).
    WaterFlow1 = 18,
    WaterFlow2 = 19,
    WaterFlow3 = 20,
    WaterFlow4 = 21,
    WaterFlow5 = 22,
    WaterFlow6 = 23,
    WaterFlow7 = 24,
}

/// Niveau de flux maximal de l'eau courante depuis une source.
pub const WATER_MAX_FLOW: u8 = 7;

/// Faces d'un cube voxel. L'ordre fixe l'indexation des tables de maillage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Face {
    NegX = 0,
    PosX = 1,
    NegY = 2,
    PosY = 3,
    NegZ = 4,
    PosZ = 5,
}

impl Face {
    pub const ALL: [Face; 6] = [
        Face::NegX,
        Face::PosX,
        Face::NegY,
        Face::PosY,
        Face::NegZ,
        Face::PosZ,
    ];

    /// Vecteur normal sortant de la face.
    pub const fn normal(self) -> [i32; 3] {
        match self {
            Face::NegX => [-1, 0, 0],
            Face::PosX => [1, 0, 0],
            Face::NegY => [0, -1, 0],
            Face::PosY => [0, 1, 0],
            Face::NegZ => [0, 0, -1],
            Face::PosZ => [0, 0, 1],
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Indices des tuiles dans l'atlas procédural (8×8 tuiles de 16 px).
pub mod tile {
    // Blocs
    pub const GRASS_TOP: u8 = 0;
    pub const GRASS_SIDE: u8 = 1;
    pub const DIRT: u8 = 2;
    pub const STONE: u8 = 3;
    pub const SAND: u8 = 4;
    pub const LOG_SIDE: u8 = 5;
    pub const LOG_TOP: u8 = 6;
    pub const LEAVES: u8 = 7;
    pub const PLANKS: u8 = 8;
    pub const TABLE_TOP: u8 = 9;
    pub const TABLE_SIDE: u8 = 10;
    pub const BEDROCK: u8 = 11;

    // Personnage
    pub const SKIN: u8 = 12;
    pub const HAIR: u8 = 13;
    pub const TUNIC: u8 = 14;
    pub const SCARF: u8 = 15;
    pub const TROUSERS: u8 = 16;
    pub const BOOTS: u8 = 17;
    pub const EYE_DARK: u8 = 18;

    // Sylvain (créature paisible)
    pub const FUR_CREAM: u8 = 19;
    pub const FUR_RUSSET: u8 = 20;
    pub const HOOF: u8 = 21;
    pub const ANTLER: u8 = 22;

    // Roncier (créature hostile)
    pub const THORN_DARK: u8 = 23;
    pub const THORN_RED: u8 = 24;
    pub const EMBER: u8 = 25;
    pub const CLAW: u8 = 26;

    // Effets
    pub const OUTLINE: u8 = 27;

    // Objets (icônes d'inventaire, butin)
    pub const STICK: u8 = 28;
    pub const AXE: u8 = 29;
    pub const PICKAXE: u8 = 30;
    pub const SWORD: u8 = 31;
    pub const WOOL: u8 = 32;
    pub const SHARD: u8 = 33;
    pub const BERRIES: u8 = 34;
    pub const RAW_MEAT: u8 = 35;
    pub const COOKED_MEAT: u8 = 36;
    pub const SANDSTONE: u8 = 37;
    pub const WATER: u8 = 38;
    pub const COAL_ORE: u8 = 39;
    pub const IRON_ORE: u8 = 40;
    pub const COPPER_ORE: u8 = 41;
    pub const GOLD_ORE: u8 = 42;

    // Objets bruts des minerais
    pub const COAL: u8 = 43;
    pub const RAW_IRON: u8 = 44;
    pub const RAW_COPPER: u8 = 45;
    pub const RAW_GOLD: u8 = 46;
    /// Coffre (bloc des structures, v0.3.0, étape D).
    pub const CHEST: u8 = 47;

    /// Nombre de tuiles peintes dans l'atlas.
    pub const TILE_COUNT: u8 = 48;

    /// Dimensions de l'atlas.
    pub const ATLAS_COLS: u32 = 8;
    pub const ATLAS_ROWS: u32 = 8;
    pub const TILE_PX: u32 = 16;
    pub const ATLAS_WIDTH: u32 = ATLAS_COLS * TILE_PX;
    pub const ATLAS_HEIGHT: u32 = ATLAS_ROWS * TILE_PX;
}

impl Block {
    /// Convertit un identifiant en bloc ; `None` si l'identifiant est inconnu.
    pub const fn from_id(id: BlockId) -> Option<Block> {
        match id {
            0 => Some(Block::Air),
            1 => Some(Block::Grass),
            2 => Some(Block::Dirt),
            3 => Some(Block::Stone),
            4 => Some(Block::Sand),
            5 => Some(Block::Log),
            6 => Some(Block::Leaves),
            7 => Some(Block::Planks),
            8 => Some(Block::CraftingTable),
            9 => Some(Block::Bedrock),
            10 => Some(Block::Water),
            11 => Some(Block::CoalOre),
            12 => Some(Block::IronOre),
            13 => Some(Block::CopperOre),
            14 => Some(Block::GoldOre),
            15 => Some(Block::Sandstone),
            16 => Some(Block::Chest),
            17 => Some(Block::WaterFalling),
            18 => Some(Block::WaterFlow1),
            19 => Some(Block::WaterFlow2),
            20 => Some(Block::WaterFlow3),
            21 => Some(Block::WaterFlow4),
            22 => Some(Block::WaterFlow5),
            23 => Some(Block::WaterFlow6),
            24 => Some(Block::WaterFlow7),
            _ => None,
        }
    }

    pub const fn id(self) -> BlockId {
        self as BlockId
    }

    /// Tous les blocs placer par le joueur (hors air et roche-mère).
    pub const PLACEABLE: [Block; 10] = [
        Block::Grass,
        Block::Dirt,
        Block::Stone,
        Block::Sand,
        Block::Log,
        Block::Leaves,
        Block::Planks,
        Block::CraftingTable,
        Block::Sandstone,
        Block::Chest,
    ];

    /// Vrai si le bloc occupe son volume et bloque les déplacements.
    pub const fn is_solid(self) -> bool {
        !matches!(self, Block::Air) && !self.is_water()
    }

    /// Vrai si le bloc masque totalement la face de son voisin.
    pub const fn is_opaque(self) -> bool {
        !matches!(self, Block::Air) && !self.is_water()
    }

    /// Vrai si le bloc est un liquide (toutes les formes d'eau).
    pub const fn is_liquid(self) -> bool {
        self.is_water()
    }

    /// Vrai si le bloc est de l'eau : source, chute ou courant.
    pub const fn is_water(self) -> bool {
        matches!(
            self,
            Block::Water
                | Block::WaterFalling
                | Block::WaterFlow1
                | Block::WaterFlow2
                | Block::WaterFlow3
                | Block::WaterFlow4
                | Block::WaterFlow5
                | Block::WaterFlow6
                | Block::WaterFlow7
        )
    }

    /// Vrai si le bloc est une chute d'eau verticale.
    pub const fn is_water_falling(self) -> bool {
        matches!(self, Block::WaterFalling)
    }

    /// Niveau de flux de l'eau courante : 0 pour une source, 1 à 7 pour un courant,
    /// `None` pour une chute ou un bloc qui n'est pas de l'eau.
    pub const fn flow_level(self) -> Option<u8> {
        match self {
            Block::Water => Some(0),
            Block::WaterFlow1 => Some(1),
            Block::WaterFlow2 => Some(2),
            Block::WaterFlow3 => Some(3),
            Block::WaterFlow4 => Some(4),
            Block::WaterFlow5 => Some(5),
            Block::WaterFlow6 => Some(6),
            Block::WaterFlow7 => Some(7),
            _ => None,
        }
    }

    /// Bloc d'eau courante pour un niveau de 1 à 7 ; `None` hors bornes.
    pub const fn water_flow(level: u8) -> Option<Block> {
        match level {
            1 => Some(Block::WaterFlow1),
            2 => Some(Block::WaterFlow2),
            3 => Some(Block::WaterFlow3),
            4 => Some(Block::WaterFlow4),
            5 => Some(Block::WaterFlow5),
            6 => Some(Block::WaterFlow6),
            7 => Some(Block::WaterFlow7),
            _ => None,
        }
    }

    /// Vrai si le joueur peut casser ce bloc.
    pub const fn is_breakable(self) -> bool {
        !matches!(self, Block::Air | Block::Bedrock) && !self.is_water()
    }

    /// Tuile d'atlas pour une face donnée.
    pub const fn texture_for(self, face: Face) -> u8 {
        use tile::*;
        match self {
            Block::Air => 0,
            Block::Grass => match face {
                Face::PosY => GRASS_TOP,
                Face::NegY => DIRT,
                _ => GRASS_SIDE,
            },
            Block::Dirt => DIRT,
            Block::Stone => STONE,
            Block::Sand => SAND,
            Block::Log => match face {
                Face::PosY | Face::NegY => LOG_TOP,
                _ => LOG_SIDE,
            },
            Block::Leaves => LEAVES,
            Block::Planks => PLANKS,
            Block::CraftingTable => match face {
                Face::PosY => TABLE_TOP,
                Face::NegY => PLANKS,
                _ => TABLE_SIDE,
            },
            Block::Bedrock => BEDROCK,
            Block::Water
            | Block::WaterFalling
            | Block::WaterFlow1
            | Block::WaterFlow2
            | Block::WaterFlow3
            | Block::WaterFlow4
            | Block::WaterFlow5
            | Block::WaterFlow6
            | Block::WaterFlow7 => WATER,
            Block::Sandstone => SANDSTONE,
            Block::CoalOre => COAL_ORE,
            Block::IronOre => IRON_ORE,
            Block::CopperOre => COPPER_ORE,
            Block::GoldOre => GOLD_ORE,
            Block::Chest => CHEST,
        }
    }

    /// Nom affiché dans l'interface (français).
    pub const fn display_name(self) -> &'static str {
        match self {
            Block::Air => "Air",
            Block::Grass => "Herbe",
            Block::Dirt => "Terre",
            Block::Stone => "Pierre",
            Block::Sand => "Sable",
            Block::Log => "Bois",
            Block::Leaves => "Feuilles",
            Block::Planks => "Planches",
            Block::CraftingTable => "Établi",
            Block::Bedrock => "Socle",
            Block::Water
            | Block::WaterFalling
            | Block::WaterFlow1
            | Block::WaterFlow2
            | Block::WaterFlow3
            | Block::WaterFlow4
            | Block::WaterFlow5
            | Block::WaterFlow6
            | Block::WaterFlow7 => "Eau",
            Block::Sandstone => "Grès",
            Block::CoalOre => "Minerai de charbon",
            Block::IronOre => "Minerai de fer",
            Block::CopperOre => "Minerai de cuivre",
            Block::GoldOre => "Minerai d'or",
            Block::Chest => "Coffre",
        }
    }
}

/// Vrai si l'identifiant correspond à un bloc solide.
#[inline]
pub const fn is_solid_id(id: BlockId) -> bool {
    id != Block::Air as BlockId && !is_water_id(id)
}

/// Vrai si l'identifiant correspond à un bloc opaque (masque les faces voisines).
#[inline]
pub const fn is_opaque_id(id: BlockId) -> bool {
    id != Block::Air as BlockId && !is_water_id(id)
}

/// Vrai si l'identifiant correspond à de l'eau (source, chute ou courant).
#[inline]
pub const fn is_water_id(id: BlockId) -> bool {
    matches!(id, 10 | 17..=24)
}

/// Hauteur de la surface supérieure visible d'un bloc d'eau, entre 0 et 1.
/// Renvoie `None` si l'identifiant n'est pas de l'eau.
pub const fn water_surface_height(id: BlockId) -> Option<f32> {
    match id {
        10 => Some(0.875),
        17 => Some(1.0),
        18..=24 => Some(0.875 - 0.105 * (id - 17) as f32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        for id in 0..=24u16 {
            let block = Block::from_id(id).unwrap();
            assert_eq!(block.id(), id);
        }
        assert!(Block::from_id(25).is_none());
        assert!(Block::from_id(999).is_none());
    }

    #[test]
    fn flowing_water_variants_behave_like_water() {
        for level in 1..=WATER_MAX_FLOW {
            let block = Block::water_flow(level).unwrap();
            assert_eq!(block.flow_level(), Some(level));
            assert!(block.is_water() && block.is_liquid());
            assert!(!block.is_solid() && !block.is_opaque() && !block.is_breakable());
            assert!(is_water_id(block.id()));
            assert_eq!(block.texture_for(Face::PosY), tile::WATER);
            assert!(
                water_surface_height(block.id()).unwrap()
                    < water_surface_height(Block::Water.id()).unwrap()
            );
        }
        assert_eq!(Block::water_flow(0), None);
        assert_eq!(Block::water_flow(8), None);
        assert_eq!(Block::Water.flow_level(), Some(0));
        assert_eq!(Block::WaterFalling.flow_level(), None);
        assert!(Block::WaterFalling.is_water() && Block::WaterFalling.is_water_falling());
        assert_eq!(water_surface_height(Block::WaterFalling.id()), Some(1.0));
        assert_eq!(water_surface_height(Block::Stone.id()), None);
        assert!(!Block::PLACEABLE.contains(&Block::WaterFlow1));
    }

    #[test]
    fn chest_is_solid_opaque_breakable_and_placeable() {
        assert_eq!(Block::Chest.id(), 16);
        assert!(Block::Chest.is_solid() && Block::Chest.is_opaque());
        assert!(Block::Chest.is_breakable());
        assert!(!Block::Chest.is_liquid());
        assert!(Block::PLACEABLE.contains(&Block::Chest));
        assert_eq!(Block::Chest.display_name(), "Coffre");
        assert!(Block::Chest.texture_for(Face::PosY) < tile::TILE_COUNT);
    }

    #[test]
    fn ores_are_solid_opaque_breakable_and_not_placeable() {
        for ore in [
            Block::CoalOre,
            Block::IronOre,
            Block::CopperOre,
            Block::GoldOre,
        ] {
            assert!(ore.is_solid() && ore.is_opaque() && ore.is_breakable());
            assert!(!ore.is_liquid() && !ore.is_water());
            assert!(!Block::PLACEABLE.contains(&ore));
            assert!(!ore.display_name().is_empty());
            assert!(ore.texture_for(Face::PosY) < tile::TILE_COUNT);
        }
    }

    #[test]
    fn water_is_liquid_transparent_and_not_solid() {
        assert_eq!(Block::Water.id(), 10);
        assert_eq!(Block::from_id(10), Some(Block::Water));
        assert!(Block::Water.is_liquid());
        assert!(Block::Water.is_water());
        assert!(!Block::Water.is_solid());
        assert!(!Block::Water.is_opaque());
        assert!(!Block::Water.is_breakable());
        assert!(!Block::Stone.is_liquid());
        assert!(Block::Stone.is_solid() && Block::Stone.is_opaque());
        assert!(Block::Stone.is_breakable());
        assert!(!is_solid_id(Block::Water.id()));
        assert!(!is_opaque_id(Block::Water.id()));
        assert!(is_water_id(Block::Water.id()));
        assert!(is_solid_id(Block::Stone.id()));
        assert!(!is_water_id(Block::Stone.id()));
        assert!(!Block::PLACEABLE.contains(&Block::Water));
    }

    #[test]
    fn grass_uses_different_tiles_per_face() {
        assert_eq!(Block::Grass.texture_for(Face::PosY), tile::GRASS_TOP);
        assert_eq!(Block::Grass.texture_for(Face::NegY), tile::DIRT);
        assert_eq!(Block::Grass.texture_for(Face::PosX), tile::GRASS_SIDE);
        assert_eq!(Block::Log.texture_for(Face::PosY), tile::LOG_TOP);
        assert_eq!(Block::Log.texture_for(Face::NegZ), tile::LOG_SIDE);
    }

    #[test]
    fn bedrock_is_not_breakable_and_air_is_not_solid() {
        assert!(!Block::Bedrock.is_breakable());
        assert!(Block::Stone.is_breakable());
        assert!(!Block::Air.is_solid());
        assert!(Block::Leaves.is_solid());
    }
}
