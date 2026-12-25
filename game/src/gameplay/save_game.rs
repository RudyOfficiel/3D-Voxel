//! Liaison entre le monde, le joueur, les créatures et le gestionnaire de sauvegardes du moteur.

use glam::IVec3;
use serde::{Deserialize, Serialize};

use astral_engine::save::{SaveError, SaveManager};
use astral_engine::world::World;
use astral_engine::world::day_night::WorldClock;

use crate::chests::{ChestSave, Chests};
use crate::gameplay::creature::{CreatureSave, Creatures};
use crate::player::{Player, PlayerSave};

/// Contenu de `player.json` : état du joueur, créatures et coffres du monde.
///
/// Les anciennes sauvegardes (v0.1.1) contiennent directement un `PlayerSave` sans enveloppe :
/// [`load_game`] accepte encore ce format.
#[derive(Debug, Serialize, Deserialize)]
struct GameSave {
    player: PlayerSave,
    #[serde(default)]
    creatures: Vec<CreatureSave>,
    #[serde(default, deserialize_with = "deserialize_chests")]
    chests: Vec<ChestSave>,
}

/// Lecture tolérante du champ `chests` : un tableau d'entrées valides est conservé, les
/// entrées ou le champ mal formés sont ignorés sans perdre le reste de la sauvegarde.
fn deserialize_chests<'de, D>(deserializer: D) -> Result<Vec<ChestSave>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let mut chests = Vec::new();
    if let serde_json::Value::Array(entries) = value {
        for entry in entries {
            if let Ok(chest) = serde_json::from_value::<ChestSave>(entry) {
                chests.push(chest);
            }
        }
    }
    Ok(chests)
}

/// Partie chargée depuis le disque.
pub struct LoadedGame {
    pub dir_name: String,
    pub world: World,
    /// État du joueur, ou `None` si `player.json` est absent ou illisible (nouveau joueur).
    pub player: Option<PlayerSave>,
    /// Créatures sauvegardées (vide pour les anciennes sauvegardes ou un fichier illisible).
    pub creatures: Vec<CreatureSave>,
    /// Coffres sauvegardés, nettoyés des entrées invalides.
    pub chests: Vec<ChestSave>,
    /// Heure du monde sauvegardée (0..24), `None` pour les anciennes sauvegardes v0.1.x.
    pub world_time: Option<f32>,
}

/// Sauvegarde le monde (blocs modifiés), le joueur, les créatures et les coffres.
/// Renvoie le nom du dossier.
///
/// Si `dir_name` est fourni, la sauvegarde existante est mise à jour (l'ancienne version des blocs
/// reste dans `blocks.bin.bak`) ; sinon un nouveau dossier est créé.
pub fn save_game(
    saves: &SaveManager,
    world: &World,
    player: &Player,
    creatures: &Creatures,
    chests: &Chests,
    clock: &WorldClock,
    dir_name: Option<&str>,
) -> Result<String, SaveError> {
    let blocks = world.modification_list();
    let game = GameSave {
        player: player.to_save(),
        creatures: creatures.to_save(),
        chests: chests.to_save(),
    };
    let player_json = serde_json::to_vec_pretty(&game)
        .map_err(|err| SaveError::Corrupted(format!("player.json : {err}")))?;
    saves.save_world_with_meta(
        world.name(),
        world.seed(),
        &blocks,
        &player_json,
        Some(clock.hour()),
        world.generator_version(),
        dir_name,
    )
}

/// Charge une partie : monde restauré (sans chunk chargé), état du joueur et créatures.
pub fn load_game(
    saves: &SaveManager,
    dir_name: &str,
    chunk_radius: i32,
) -> Result<LoadedGame, SaveError> {
    let (header, blocks, player_bytes) = saves.load_world(dir_name)?;
    let world_time = header.time_of_day;
    let modifications = blocks
        .into_iter()
        .map(|(x, y, z, id)| (IVec3::new(x, y, z), id))
        .collect::<Vec<_>>();
    let world = World::restore_versioned(
        header.name,
        header.seed,
        chunk_radius,
        header.generator_version,
        modifications,
    );
    let (player, creatures, chests) = if let Ok(game) =
        serde_json::from_slice::<GameSave>(&player_bytes)
    {
        (Some(game.player), game.creatures, game.chests)
    } else if let Ok(player) = serde_json::from_slice::<PlayerSave>(&player_bytes) {
        // Ancienne sauvegarde (v0.1.1) : player.json ne contient que le joueur.
        (Some(player), Vec::new(), Vec::new())
    } else if player_bytes == b"{}" {
        // player.json absent : load_world l'a déjà signalé dans le journal.
        (None, Vec::new(), Vec::new())
    } else {
        // Fichier illisible : on le signale au lieu de repartir silencieusement au spawn.
        log::warn!(
            "player.json illisible dans « {dir_name} » : état du joueur par défaut (inventaire et position perdus)"
        );
        (None, Vec::new(), Vec::new())
    };
    // Une sauvegarde v0.2 sans coffres donne un ensemble vide ; les entrées invalides sont
    // nettoyées dès le chargement.
    let chests = Chests::from_save(&chests).to_save();
    Ok(LoadedGame {
        dir_name: dir_name.to_string(),
        world,
        player,
        creatures,
        chests,
        world_time,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_engine::voxel::block::Block;
    use astral_engine::voxel::chunk::ChunkPos;
    use glam::Vec3;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::chests::ChestState;
    use crate::gameplay::creature::CreatureKind;
    use crate::inventory::ItemId;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let unique = format!(
                "aube-game-save-{tag}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let path = std::env::temp_dir().join(unique);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn save_and_load_restore_world_and_player() {
        let temp = TempDir::new("roundtrip");
        let saves = SaveManager::new(&temp.0);

        let mut world = World::new("Ma clairière", 2026, 2);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        world.update_streaming(center, usize::MAX);

        // Le joueur creuse un bloc et pose un établi.
        let (x, y, z) = (spawn.x as i32, spawn.y as i32 - 1, spawn.z as i32);
        assert!(world.set_block(x, y, z, Block::Air.id()));
        assert!(world.set_block(x + 1, y + 1, z, Block::CraftingTable.id()));

        let mut player = Player::new(spawn);
        player.position = spawn + Vec3::new(1.0, 0.0, -2.0);
        player.yaw = 1.25;
        player.health = 6.0;
        player.selected = 2;
        player.survival = crate::survival::Survival::from_values(37.0, 62.5);
        player.inventory.add_item(ItemId::Stone, 14);
        player.inventory.add_item(ItemId::StonePickaxe, 1);

        let creatures = Creatures::new(world.seed());
        let clock = WorldClock::new(8.0, 900.0);
        let dir_name = save_game(
            &saves,
            &world,
            &player,
            &creatures,
            &Chests::new(),
            &clock,
            None,
        )
        .unwrap();
        assert_eq!(dir_name, "ma-clairiere");

        let loaded = load_game(&saves, &dir_name, 2).unwrap();
        assert_eq!(loaded.world.name(), "Ma clairière");
        assert_eq!(loaded.world.seed(), 2026);
        assert_eq!(loaded.world.modifications().len(), 2);
        assert!(loaded.creatures.is_empty());

        // Une fois les chunks chargés, les modifications sont bien appliquées.
        let mut restored_world = loaded.world;
        restored_world.update_streaming(center, usize::MAX);
        assert_eq!(restored_world.get_block(x, y, z), Block::Air.id());
        assert_eq!(
            restored_world.get_block(x + 1, y + 1, z),
            Block::CraftingTable.id()
        );

        let player_save = loaded.player.expect("player.json doit être relu");
        let restored_player = Player::from_save(player_save);
        assert_eq!(restored_player.position, player.position);
        assert_eq!(restored_player.yaw, player.yaw);
        assert_eq!(restored_player.health, 6.0);
        assert_eq!(restored_player.selected, 2);
        assert_eq!(restored_player.survival.hunger, 37.0);
        assert_eq!(restored_player.survival.energy, 62.5);
        assert_eq!(restored_player.inventory.count_item(ItemId::Stone), 14);
        assert_eq!(
            restored_player.inventory.count_item(ItemId::StonePickaxe),
            1
        );
    }

    #[test]
    fn save_and_load_restore_creatures() {
        let temp = TempDir::new("creatures");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 99, 1);
        let player = Player::new(world.spawn_point());
        let mut creatures = Creatures::new(world.seed());
        creatures.spawn_at(CreatureKind::Roncier, Vec3::new(4.5, 30.0, 6.5));
        creatures.spawn_at(CreatureKind::Sylvain, Vec3::new(12.5, 31.0, 2.5));

        let dir = save_game(
            &saves,
            &world,
            &player,
            &creatures,
            &Chests::new(),
            &WorldClock::new(8.0, 900.0),
            None,
        )
        .unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert!(loaded.player.is_some());
        assert_eq!(loaded.creatures, creatures.to_save());
        let restored = Creatures::from_save(loaded.world.seed(), &loaded.creatures);
        assert_eq!(restored.len(), 2);
        assert_eq!(restored.count(CreatureKind::Roncier), 1);
        assert_eq!(restored.count(CreatureKind::Sylvain), 1);
    }

    #[test]
    fn saving_again_updates_same_world_without_duplicating() {
        let temp = TempDir::new("update");
        let saves = SaveManager::new(&temp.0);
        let mut world = World::new("Monde", 5, 1);
        let spawn = world.spawn_point();
        let center = IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32);
        world.update_streaming(center, usize::MAX);
        let player = Player::new(spawn);
        let creatures = Creatures::new(world.seed());

        let clock = WorldClock::new(8.0, 900.0);
        let dir = save_game(
            &saves,
            &world,
            &player,
            &creatures,
            &Chests::new(),
            &clock,
            None,
        )
        .unwrap();
        world.set_block(
            spawn.x as i32,
            spawn.y as i32 - 1,
            spawn.z as i32,
            Block::Air.id(),
        );
        let dir2 = save_game(
            &saves,
            &world,
            &player,
            &creatures,
            &Chests::new(),
            &clock,
            Some(&dir),
        )
        .unwrap();
        assert_eq!(dir, dir2);
        assert_eq!(saves.list_worlds().len(), 1);
        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert_eq!(loaded.world.modifications().len(), 1);
    }

    #[test]
    fn missing_player_json_falls_back_to_new_player() {
        let temp = TempDir::new("noplayer");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 5, 1);
        let player = Player::new(world.spawn_point());
        let clock = WorldClock::new(8.0, 900.0);
        let dir = save_game(
            &saves,
            &world,
            &player,
            &Creatures::new(world.seed()),
            &Chests::new(),
            &clock,
            None,
        )
        .unwrap();
        fs::remove_file(saves.world_dir(&dir).join("player.json")).unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert!(loaded.player.is_none());
        assert!(loaded.creatures.is_empty());
    }

    #[test]
    fn corrupted_player_json_falls_back_to_new_player_without_panicking() {
        let temp = TempDir::new("badplayer");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 5, 1);
        let player = Player::new(world.spawn_point());
        let clock = WorldClock::new(8.0, 900.0);
        let dir = save_game(
            &saves,
            &world,
            &player,
            &Creatures::new(world.seed()),
            &Chests::new(),
            &clock,
            None,
        )
        .unwrap();
        fs::write(saves.world_dir(&dir).join("player.json"), b"{ pas du json").unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert!(loaded.player.is_none());
        assert!(loaded.creatures.is_empty());
        assert_eq!(loaded.world.seed(), 5);
    }

    #[test]
    fn legacy_player_json_without_creatures_is_still_loaded() {
        let temp = TempDir::new("legacy");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 5, 1);
        let mut player = Player::new(world.spawn_point());
        player.inventory.add_item(ItemId::Log, 7);
        let clock = WorldClock::new(8.0, 900.0);
        let dir = save_game(
            &saves,
            &world,
            &player,
            &Creatures::new(world.seed()),
            &Chests::new(),
            &clock,
            None,
        )
        .unwrap();
        // Format v0.1.1 : player.json contient directement le PlayerSave, sans enveloppe
        // et sans les champs de survie (ajoutés en v0.2.0).
        let mut legacy_value = serde_json::to_value(player.to_save()).unwrap();
        let legacy_object = legacy_value.as_object_mut().unwrap();
        legacy_object.remove("hunger");
        legacy_object.remove("energy");
        let legacy = serde_json::to_vec_pretty(&legacy_value).unwrap();
        fs::write(saves.world_dir(&dir).join("player.json"), legacy).unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        let restored = Player::from_save(loaded.player.expect("joueur relu"));
        assert_eq!(restored.inventory.count_item(ItemId::Log), 7);
        assert_eq!(restored.survival.hunger, crate::survival::MAX_HUNGER);
        assert_eq!(restored.survival.energy, crate::survival::MAX_ENERGY);
        assert!(loaded.creatures.is_empty());
    }

    #[test]
    fn v0103_save_without_survival_fields_keeps_player_and_uses_full_bars() {
        let temp = TempDir::new("survival-legacy");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 5, 1);
        let mut player = Player::new(world.spawn_point());
        player.inventory.add_item(ItemId::Planks, 5);
        player.health = 7.0;
        let dir = save_game(
            &saves,
            &world,
            &player,
            &Creatures::new(world.seed()),
            &Chests::new(),
            &WorldClock::new(8.0, 900.0),
            None,
        )
        .unwrap();
        let player_path = saves.world_dir(&dir).join("player.json");
        // Format v0.1.3 : enveloppe « player » + « creatures », sans faim ni énergie.
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&player_path).unwrap()).unwrap();
        let saved_player = value.get_mut("player").unwrap().as_object_mut().unwrap();
        assert!(saved_player.remove("hunger").is_some());
        assert!(saved_player.remove("energy").is_some());
        fs::write(&player_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        let restored = Player::from_save(loaded.player.expect("joueur relu"));
        assert_eq!(restored.health, 7.0);
        assert_eq!(restored.inventory.count_item(ItemId::Planks), 5);
        assert_eq!(restored.survival.hunger, crate::survival::MAX_HUNGER);
        assert_eq!(restored.survival.energy, crate::survival::MAX_ENERGY);
        assert_eq!(loaded.world_time, Some(8.0));
        assert!(loaded.creatures.is_empty());
    }

    #[test]
    fn world_time_round_trips_and_old_v0103_save_uses_default_hour() {
        let temp = TempDir::new("time");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 5, 1);
        let mut player = Player::new(world.spawn_point());
        player.inventory.add_item(ItemId::Planks, 3);
        let creatures = Creatures::new(world.seed());
        let clock = WorldClock::new(21.5, 900.0);
        let dir = save_game(
            &saves,
            &world,
            &player,
            &creatures,
            &Chests::new(),
            &clock,
            None,
        )
        .unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert_eq!(loaded.world_time, Some(21.5));
        assert_eq!(
            Player::from_save(loaded.player.expect("joueur relu"))
                .inventory
                .count_item(ItemId::Planks),
            3
        );

        // Ancienne sauvegarde v0.1.3 : world.json sans heure, joueur et créatures inchangés.
        let header_path = saves.world_dir(&dir).join("world.json");
        let mut header: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&header_path).unwrap()).unwrap();
        header.as_object_mut().unwrap().remove("time_of_day");
        std::fs::write(&header_path, serde_json::to_vec_pretty(&header).unwrap()).unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert_eq!(loaded.world_time, None);
        assert_eq!(
            Player::from_save(loaded.player.expect("joueur relu"))
                .inventory
                .count_item(ItemId::Planks),
            3
        );
        assert_eq!(loaded.world.seed(), 5);
    }

    #[test]
    fn v0103_sylvain_without_breeding_fields_loads_as_a_woolly_adult() {
        let temp = TempDir::new("legacy-creatures");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 5, 1);
        let player = Player::new(world.spawn_point());
        let mut creatures = Creatures::new(world.seed());
        creatures.spawn_at(CreatureKind::Sylvain, Vec3::new(4.5, 30.0, 6.5));
        let dir = save_game(
            &saves,
            &world,
            &player,
            &creatures,
            &Chests::new(),
            &WorldClock::new(8.0, 900.0),
            None,
        )
        .unwrap();
        let player_path = saves.world_dir(&dir).join("player.json");
        // Format v0.1.3 : créatures sans les champs d'élevage et de laine.
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&player_path).unwrap()).unwrap();
        for creature in value.get_mut("creatures").unwrap().as_array_mut().unwrap() {
            let object = creature.as_object_mut().unwrap();
            for field in [
                "wool_timer",
                "fed_timer",
                "breed_cooldown",
                "young",
                "growth_timer",
            ] {
                assert!(object.remove(field).is_some(), "champ présent : {field}");
            }
        }
        fs::write(&player_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        let restored = Creatures::from_save(loaded.world.seed(), &loaded.creatures);
        assert_eq!(restored.len(), 1);
        let sylvain = &restored.list()[0];
        assert_eq!(sylvain.kind, CreatureKind::Sylvain);
        assert!(!sylvain.young);
        assert!(sylvain.can_be_sheared(), "un ancien Sylvain a sa laine");
        assert_eq!(sylvain.wool_timer, 0.0);
        assert_eq!(sylvain.fed_timer, 0.0);
        assert_eq!(sylvain.breed_cooldown, 0.0);
        assert_eq!(sylvain.growth_timer, 0.0);
    }

    #[test]
    fn v020_world_without_generator_version_loads_with_legacy_terrain() {
        let temp = TempDir::new("legacy-gen");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 2026, 1);
        let player = Player::new(world.spawn_point());
        let creatures = Creatures::new(world.seed());
        let dir = save_game(
            &saves,
            &world,
            &player,
            &creatures,
            &Chests::new(),
            &WorldClock::new(8.0, 900.0),
            None,
        )
        .unwrap();
        assert_eq!(world.generator_version(), 2);

        // Simule un world.json v0.2.0 : pas de champ generator_version.
        let header_path = saves.world_dir(&dir).join("world.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&header_path).unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("generator_version");
        fs::write(&header_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();

        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert_eq!(loaded.world.generator_version(), 1);
        assert_eq!(loaded.world_time, Some(8.0));
        let pos = ChunkPos::new(0, 1, 0);
        let legacy = World::new_versioned("Monde", 2026, 1, 1);
        let current = World::new_versioned("Monde", 2026, 1, 2);
        assert_eq!(
            loaded.world.generator().generate_chunk(pos).blocks(),
            legacy.generator().generate_chunk(pos).blocks()
        );
        assert_ne!(
            loaded.world.generator().generate_chunk(pos).blocks(),
            current.generator().generate_chunk(pos).blocks()
        );
    }

    #[test]
    fn new_world_saves_and_restores_generator_version() {
        let temp = TempDir::new("new-gen");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 2026, 1);
        let player = Player::new(world.spawn_point());
        let creatures = Creatures::new(world.seed());
        let dir = save_game(
            &saves,
            &world,
            &player,
            &creatures,
            &Chests::new(),
            &WorldClock::new(8.0, 900.0),
            None,
        )
        .unwrap();
        let (header, _, _) = saves.load_world(&dir).unwrap();
        assert_eq!(header.generator_version, 2);
        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert_eq!(loaded.world.generator_version(), 2);
        assert_eq!(
            loaded
                .world
                .generator()
                .generate_chunk(ChunkPos::new(0, 1, 0))
                .blocks(),
            world
                .generator()
                .generate_chunk(ChunkPos::new(0, 1, 0))
                .blocks()
        );

        // Version de générateur inconnue : chargement refusé.
        let mut future = header;
        future.generator_version = 99;
        fs::write(
            saves.world_dir(&dir).join("world.json"),
            serde_json::to_vec(&future).unwrap(),
        )
        .unwrap();
        assert!(load_game(&saves, &dir, 1).is_err());
    }

    #[test]
    fn save_and_load_restore_chests() {
        let temp = TempDir::new("chests");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 2026, 1);
        let player = Player::new(world.spawn_point());
        let creatures = Creatures::new(world.seed());
        let clock = WorldClock::new(8.0, 900.0);
        let pos = IVec3::new(12, 30, -5);
        let mut state = ChestState::new();
        state.add_item(ItemId::Coal, 7);
        state.add_item(ItemId::RawGold, 2);
        let mut chests = Chests::new();
        chests.insert(pos, state.clone());

        let dir = save_game(&saves, &world, &player, &creatures, &chests, &clock, None).unwrap();
        let player_path = saves.world_dir(&dir).join("player.json");
        let value: serde_json::Value =
            serde_json::from_slice(&fs::read(&player_path).unwrap()).unwrap();
        assert_eq!(value["chests"].as_array().map(Vec::len), Some(1));
        assert_eq!(
            value["chests"][0]["position"],
            serde_json::json!([12, 30, -5])
        );

        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert_eq!(loaded.chests, chests.to_save());
        let restored = Chests::from_save(&loaded.chests);
        assert_eq!(restored.len(), 1);
        assert_eq!(restored.get(pos), Some(&state));
    }

    #[test]
    fn legacy_save_without_chests_loads_with_an_empty_set() {
        let temp = TempDir::new("legacy-chests");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 5, 1);
        let mut player = Player::new(world.spawn_point());
        player.inventory.add_item(ItemId::Log, 3);
        let mut chests = Chests::new();
        let mut state = ChestState::new();
        state.add_item(ItemId::Coal, 4);
        chests.insert(IVec3::new(2, 20, 2), state);

        let dir = save_game(
            &saves,
            &world,
            &player,
            &Creatures::new(world.seed()),
            &chests,
            &WorldClock::new(8.0, 900.0),
            None,
        )
        .unwrap();
        // Sauvegarde v0.2 : player.json sans le champ `chests`.
        let player_path = saves.world_dir(&dir).join("player.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&player_path).unwrap()).unwrap();
        assert!(value.as_object_mut().unwrap().remove("chests").is_some());
        fs::write(&player_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();

        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert!(loaded.player.is_some());
        assert!(loaded.chests.is_empty());
        assert_eq!(
            Player::from_save(loaded.player.unwrap())
                .inventory
                .count_item(ItemId::Log),
            3
        );
    }

    #[test]
    fn invalid_chests_are_cleaned_when_loading() {
        let temp = TempDir::new("bad-chests");
        let saves = SaveManager::new(&temp.0);
        let world = World::new("Monde", 5, 1);
        let player = Player::new(world.spawn_point());
        let dir = save_game(
            &saves,
            &world,
            &player,
            &Creatures::new(world.seed()),
            &Chests::new(),
            &WorldClock::new(8.0, 900.0),
            None,
        )
        .unwrap();
        let player_path = saves.world_dir(&dir).join("player.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&player_path).unwrap()).unwrap();
        value["chests"] = serde_json::json!([
            {"position": [0, 64, 0], "slots": []},
            {"position": [0, -1, 0], "slots": []},
            {"position": [3, 12, 4], "slots": [
                {"item": "coal", "count": 500},
                {"item": "objet_inconnu", "count": 1},
                null,
                {"count": 4}
            ]}
        ]);
        fs::write(&player_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();

        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert!(loaded.player.is_some());
        assert_eq!(loaded.chests.len(), 1);
        let restored = Chests::from_save(&loaded.chests);
        assert_eq!(restored.len(), 1);
        let state = restored.get(IVec3::new(3, 12, 4)).unwrap();
        assert_eq!(state.slots().len(), crate::chests::CHEST_SLOTS);
        assert_eq!(
            state.slots()[0],
            Some(crate::inventory::ItemStack::new(ItemId::Coal, 64))
        );
        assert!(state.slots()[1].is_none());
        assert!(state.slots()[3].is_none());
    }
}
