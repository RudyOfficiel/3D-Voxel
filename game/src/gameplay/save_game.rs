//! Liaison entre le monde, le joueur et le gestionnaire de sauvegardes du moteur.

use glam::IVec3;

use aube_engine::save::{SaveError, SaveManager};
use aube_engine::world::World;

use crate::player::{Player, PlayerSave};

/// Partie chargée depuis le disque.
pub struct LoadedGame {
    pub dir_name: String,
    pub world: World,
    /// État du joueur, ou `None` si `player.json` est absent ou illisible (nouveau joueur).
    pub player: Option<PlayerSave>,
}

/// Sauvegarde le monde (blocs modifiés) et le joueur. Renvoie le nom du dossier de sauvegarde.
///
/// Si `dir_name` est fourni, la sauvegarde existante est mise à jour (l'ancienne version des blocs
/// reste dans `blocks.bin.bak`) ; sinon un nouveau dossier est créé.
pub fn save_game(
    saves: &SaveManager,
    world: &World,
    player: &Player,
    dir_name: Option<&str>,
) -> Result<String, SaveError> {
    let blocks = world.modification_list();
    let player_json = serde_json::to_vec_pretty(&player.to_save())
        .map_err(|err| SaveError::Corrupted(format!("player.json : {err}")))?;
    saves.save_world(world.name(), world.seed(), &blocks, &player_json, dir_name)
}

/// Charge une partie : monde restauré (sans chunk chargé) et état du joueur.
pub fn load_game(saves: &SaveManager, dir_name: &str, chunk_radius: i32) -> Result<LoadedGame, SaveError> {
    let (header, blocks, player_bytes) = saves.load_world(dir_name)?;
    let modifications = blocks
        .into_iter()
        .map(|(x, y, z, id)| (IVec3::new(x, y, z), id))
        .collect::<Vec<_>>();
    let world = World::restore(header.name, header.seed, chunk_radius, modifications);
    let player = serde_json::from_slice::<PlayerSave>(&player_bytes).ok();
    Ok(LoadedGame {
        dir_name: dir_name.to_string(),
        world,
        player,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aube_engine::voxel::block::Block;
    use glam::Vec3;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::inventory::ItemId;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let unique = format!(
                "aube-game-save-{tag}-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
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
        player.inventory.add_item(ItemId::Stone, 14);
        player.inventory.add_item(ItemId::StonePickaxe, 1);

        let dir_name = save_game(&saves, &world, &player, None).unwrap();
        assert_eq!(dir_name, "ma-clairiere");

        let loaded = load_game(&saves, &dir_name, 2).unwrap();
        assert_eq!(loaded.world.name(), "Ma clairière");
        assert_eq!(loaded.world.seed(), 2026);
        assert_eq!(loaded.world.modifications().len(), 2);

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
        assert_eq!(restored_player.inventory.count_item(ItemId::Stone), 14);
        assert_eq!(restored_player.inventory.count_item(ItemId::StonePickaxe), 1);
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

        let dir = save_game(&saves, &world, &player, None).unwrap();
        world.set_block(spawn.x as i32, spawn.y as i32 - 1, spawn.z as i32, Block::Air.id());
        let dir2 = save_game(&saves, &world, &player, Some(&dir)).unwrap();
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
        let dir = save_game(&saves, &world, &player, None).unwrap();
        fs::remove_file(saves.world_dir(&dir).join("player.json")).unwrap();
        let loaded = load_game(&saves, &dir, 1).unwrap();
        assert!(loaded.player.is_none());
    }
}
