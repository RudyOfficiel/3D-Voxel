//! Sauvegarde des mondes : écriture atomique, somme de contrôle CRC32 et copie de secours.
//!
//! Disposition d'une sauvegarde (`saves/<dossier>/`) :
//! - `world.json` : métadonnées (`WorldHeader`) ;
//! - `blocks.bin` : magie `AUBEBLK1`, version, nombre d'entrées, entrées `(x, y, z, id)`, CRC32 ;
//! - `player.json` : état du joueur, fourni tel quel par le jeu.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::voxel::block::Block;
use crate::world::day_night::normalize_hour;
use crate::world::generator::{
    GENERATOR_VERSION, LEGACY_GENERATOR_VERSION, is_supported_generator_version,
};

/// Version du format de sauvegarde.
pub const SAVE_FORMAT_VERSION: u32 = 1;
/// Version du fichier binaire des blocs.
pub const BLOCKS_FORMAT_VERSION: u32 = 1;
const BLOCKS_MAGIC: &[u8; 8] = b"AUBEBLK1";
const BLOCKS_HEADER_LEN: usize = 8 + 4 + 4;
const BLOCKS_ENTRY_LEN: usize = 4 + 4 + 4 + 2;
const BLOCKS_TRAILER_LEN: usize = 4;

/// Erreurs de sauvegarde.
#[derive(Debug, Error)]
pub enum SaveError {
    #[error("erreur d'entrée/sortie : {0}")]
    Io(#[from] std::io::Error),

    #[error("sauvegarde corrompue : {0}")]
    Corrupted(String),
}

/// Métadonnées d'un monde sauvegardé (`world.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorldHeader {
    pub version: u32,
    pub name: String,
    pub seed: u64,
    pub saved_at: u64,
    pub block_count: u32,
    pub blocks_crc32: u32,
    /// Heure du monde (0..24) du cycle jour/nuit, ajoutée en v0.2.0.
    /// Absente des sauvegardes v0.1.x (`None`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_of_day: Option<f32>,
    /// Version du générateur de terrain utilisée par le monde (v0.3.0).
    /// Absente des sauvegardes v0.1.x et v0.2.x : la valeur par défaut est 1 (générateur figé).
    #[serde(default = "default_generator_version")]
    pub generator_version: u32,
}

fn default_generator_version() -> u32 {
    LEGACY_GENERATOR_VERSION
}

/// Ramène une heure sauvegardée dans `0..24` ; une valeur absente ou non finie devient `None`.
fn sanitize_saved_hour(hour: Option<f32>) -> Option<f32> {
    hour.filter(|value| value.is_finite()).map(normalize_hour)
}

/// Résumé d'un monde affiché dans les menus.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldSummary {
    pub dir_name: String,
    pub name: String,
    pub seed: u64,
    pub saved_at: u64,
    pub block_count: u32,
    /// Heure du monde (0..24), si la sauvegarde la contient (v0.2.0 et plus).
    pub time_of_day: Option<f32>,
}

/// Modification de bloc : position monde et nouvel identifiant.
pub type BlockModification = (i32, i32, i32, u16);

/// Date courante en secondes depuis l'époque Unix.
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// CRC32 (IEEE 802.3, polynôme 0xEDB88320), calculé bit par bit (sans table).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Vrai si `name` est un nom de dossier interdit sous Windows (`CON`, `PRN`, `AUX`, `NUL`,
/// `COM1` à `COM9`, `LPT1` à `LPT9`), quelle que soit la casse.
fn is_windows_reserved_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if matches!(lower.as_str(), "con" | "prn" | "aux" | "nul") {
        return true;
    }
    let Some(rest) = lower
        .strip_prefix("com")
        .or_else(|| lower.strip_prefix("lpt"))
    else {
        return false;
    };
    rest.len() == 1 && matches!(rest.as_bytes()[0], b'1'..=b'9')
}

/// Gestionnaire des sauvegardes dans un dossier racine (`saves/` par défaut).
#[derive(Debug, Clone)]
pub struct SaveManager {
    root: PathBuf,
}

impl SaveManager {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Transforme un nom de monde en nom de dossier sûr (minuscules ASCII sans accents, tirets).
    /// Les noms de périphériques interdits sous Windows (`con`, `aux`, `nul`, `com1`…) sont
    /// préfixés par `monde-`.
    pub fn slug_for(name: &str) -> String {
        let mut slug = String::new();
        let mut last_dash = false;
        for ch in name.chars() {
            let lower = ch.to_ascii_lowercase();
            // `None` : caractère ASCII alphanumérique à conserver tel quel.
            // `Some(s)` : repli (accents) ou séparateur si `s` est vide.
            let mapped: Option<&str> = match lower {
                'a'..='z' | '0'..='9' => None,
                'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' | 'À' | 'Â' | 'Ä' | 'Á' | 'Ã' | 'Å' => {
                    Some("a")
                }
                'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => Some("e"),
                'î' | 'ï' | 'í' | 'ì' | 'Î' | 'Ï' | 'Í' | 'Ì' => Some("i"),
                'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'Ô' | 'Ö' | 'Ó' | 'Ò' | 'Õ' => Some("o"),
                'ù' | 'û' | 'ü' | 'ú' | 'Ù' | 'Û' | 'Ü' | 'Ú' => Some("u"),
                'ç' | 'Ç' => Some("c"),
                'ñ' | 'Ñ' => Some("n"),
                'œ' | 'Œ' => Some("oe"),
                _ => Some(""),
            };
            match mapped {
                None => {
                    slug.push(lower);
                    last_dash = false;
                }
                Some(s) if s.is_empty() => {
                    if !last_dash && !slug.is_empty() {
                        slug.push('-');
                        last_dash = true;
                    }
                }
                Some(s) => {
                    slug.push_str(s);
                    last_dash = false;
                }
            }
        }
        while slug.ends_with('-') {
            slug.pop();
        }
        if slug.is_empty() {
            "monde".to_string()
        } else if is_windows_reserved_name(&slug) {
            format!("monde-{slug}")
        } else {
            slug
        }
    }

    /// Dossier d'un monde.
    pub fn world_dir(&self, dir_name: &str) -> PathBuf {
        self.root.join(dir_name)
    }

    /// Liste les mondes valides, du plus récent au plus ancien.
    pub fn list_worlds(&self) -> Vec<WorldSummary> {
        let mut summaries = Vec::new();
        let Ok(entries) = fs::read_dir(&self.root) else {
            return summaries;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let header_path = path.join("world.json");
            let Ok(bytes) = fs::read(&header_path) else {
                continue;
            };
            match serde_json::from_slice::<WorldHeader>(&bytes) {
                Ok(header) => {
                    let Some(dir_name) = path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    summaries.push(WorldSummary {
                        dir_name: dir_name.to_string(),
                        name: header.name,
                        seed: header.seed,
                        saved_at: header.saved_at,
                        block_count: header.block_count,
                        time_of_day: sanitize_saved_hour(header.time_of_day),
                    });
                }
                Err(err) => log::warn!("monde ignoré ({header_path:?}) : {err}"),
            }
        }
        summaries.sort_by(|a, b| {
            b.saved_at
                .cmp(&a.saved_at)
                .then(a.dir_name.cmp(&b.dir_name))
        });
        summaries
    }

    /// Enregistre un monde. Si `dir_name` est fourni, réutilise ce dossier ; sinon en dérive un
    /// nouveau nom à partir du nom du monde (en évitant les collisions).
    ///
    /// Renvoie le nom du dossier utilisé. Sans heure de monde (`time_of_day` absent).
    pub fn save_world(
        &self,
        name: &str,
        seed: u64,
        blocks: &[BlockModification],
        player_json: &[u8],
        dir_name: Option<&str>,
    ) -> Result<String, SaveError> {
        self.save_world_with_time(name, seed, blocks, player_json, None, dir_name)
    }

    /// Enregistre un monde avec l'heure de son cycle jour/nuit (`time_of_day`, 0..24) et le
    /// générateur courant (`GENERATOR_VERSION`).
    ///
    /// L'heure et la version du générateur sont écrites dans `world.json` ; les anciennes
    /// sauvegardes sans ces champs restent lisibles (`time_of_day` vaut `None`, la version du
    /// générateur vaut 1).
    pub fn save_world_with_time(
        &self,
        name: &str,
        seed: u64,
        blocks: &[BlockModification],
        player_json: &[u8],
        time_of_day: Option<f32>,
        dir_name: Option<&str>,
    ) -> Result<String, SaveError> {
        self.save_world_with_meta(
            name,
            seed,
            blocks,
            player_json,
            time_of_day,
            GENERATOR_VERSION,
            dir_name,
        )
    }

    /// Enregistre un monde avec l'heure et la version du générateur de terrain.
    ///
    /// `generator_version` doit être prise en charge (1 = anciens mondes, 2 = v0.3.0).
    #[allow(clippy::too_many_arguments)]
    pub fn save_world_with_meta(
        &self,
        name: &str,
        seed: u64,
        blocks: &[BlockModification],
        player_json: &[u8],
        time_of_day: Option<f32>,
        generator_version: u32,
        dir_name: Option<&str>,
    ) -> Result<String, SaveError> {
        if !is_supported_generator_version(generator_version) {
            return Err(SaveError::Corrupted(format!(
                "version de générateur {generator_version} non prise en charge"
            )));
        }
        let dir_name = match dir_name {
            Some(existing) => existing.to_string(),
            None => self.unique_slug(name),
        };
        let dir = self.root.join(&dir_name);
        fs::create_dir_all(&dir)?;

        // 1. Fichier binaire des blocs avec CRC32.
        let mut data = Vec::with_capacity(
            BLOCKS_HEADER_LEN + blocks.len() * BLOCKS_ENTRY_LEN + BLOCKS_TRAILER_LEN,
        );
        data.extend_from_slice(BLOCKS_MAGIC);
        data.extend_from_slice(&BLOCKS_FORMAT_VERSION.to_le_bytes());
        data.extend_from_slice(&(blocks.len() as u32).to_le_bytes());
        for &(x, y, z, id) in blocks {
            data.extend_from_slice(&x.to_le_bytes());
            data.extend_from_slice(&y.to_le_bytes());
            data.extend_from_slice(&z.to_le_bytes());
            data.extend_from_slice(&id.to_le_bytes());
        }
        let blocks_crc = crc32(&data);
        data.extend_from_slice(&blocks_crc.to_le_bytes());
        write_atomic(&dir.join("blocks.bin"), &data)?;

        // 2. État du joueur.
        write_atomic(&dir.join("player.json"), player_json)?;

        // 3. Métadonnées (écrites en dernier : elles valident la sauvegarde).
        let header = WorldHeader {
            version: SAVE_FORMAT_VERSION,
            name: name.to_string(),
            seed,
            saved_at: now_unix(),
            block_count: blocks.len() as u32,
            blocks_crc32: blocks_crc,
            time_of_day: sanitize_saved_hour(time_of_day),
            generator_version,
        };
        let header_bytes = serde_json::to_vec_pretty(&header)
            .map_err(|err| SaveError::Corrupted(format!("world.json : {err}")))?;
        write_atomic(&dir.join("world.json"), &header_bytes)?;

        Ok(dir_name)
    }

    /// Charge un monde. En cas d'atteinte au fichier `blocks.bin`, tente `blocks.bin.bak`.
    ///
    /// Renvoie `(en-tête, blocs modifiés, player.json)`.
    pub fn load_world(
        &self,
        dir_name: &str,
    ) -> Result<(WorldHeader, Vec<BlockModification>, Vec<u8>), SaveError> {
        let dir = self.root.join(dir_name);
        let header_path = dir.join("world.json");
        let header_bytes = match fs::read(&header_path) {
            Ok(bytes) => bytes,
            // Crash entre deux renommages : world.json a disparu mais sa copie de secours existe.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let backup = dir.join("world.json.bak");
                match fs::read(&backup) {
                    Ok(bytes) => {
                        log::warn!("world.json absent : restauration depuis world.json.bak");
                        bytes
                    }
                    Err(_) => return Err(err.into()),
                }
            }
            Err(err) => return Err(err.into()),
        };
        let mut header: WorldHeader = serde_json::from_slice(&header_bytes)
            .map_err(|err| SaveError::Corrupted(format!("world.json illisible : {err}")))?;
        header.time_of_day = sanitize_saved_hour(header.time_of_day);
        if header.version == 0 || header.version > SAVE_FORMAT_VERSION {
            return Err(SaveError::Corrupted(format!(
                "version de sauvegarde {} non prise en charge (attendue : <= {})",
                header.version, SAVE_FORMAT_VERSION
            )));
        }
        if !is_supported_generator_version(header.generator_version) {
            return Err(SaveError::Corrupted(format!(
                "version de générateur {} non prise en charge (attendues : 1 ou {})",
                header.generator_version, GENERATOR_VERSION
            )));
        }

        let main_path = dir.join("blocks.bin");
        let backup_path = dir.join("blocks.bin.bak");

        let primary = read_blocks_file(&main_path).and_then(|(blocks, crc)| {
            if blocks.len() as u32 != header.block_count || crc != header.blocks_crc32 {
                Err(SaveError::Corrupted(format!(
                    "incohérence avec world.json ({} blocs, crc {crc:#010x})",
                    blocks.len()
                )))
            } else {
                Ok(blocks)
            }
        });

        let blocks = match primary {
            Ok(blocks) => blocks,
            Err(primary_err) => {
                log::warn!(
                    "blocks.bin invalide ({primary_err}) : tentative de restauration depuis blocks.bin.bak"
                );
                let (blocks, _crc) = read_blocks_file(&backup_path).map_err(|backup_err| {
                    SaveError::Corrupted(format!(
                        "{primary_err} ; sauvegarde de secours inutilisable ({backup_err})"
                    ))
                })?;
                log::warn!(
                    "restauration depuis blocks.bin.bak : {} blocs (la dernière sauvegarde peut différer)",
                    blocks.len()
                );
                blocks
            }
        };

        let player_json = match fs::read(dir.join("player.json")) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                // Crash entre deux renommages : repli sur la copie de secours si elle existe.
                match fs::read(dir.join("player.json.bak")) {
                    Ok(bytes) => {
                        log::warn!("player.json absent : restauration depuis player.json.bak");
                        bytes
                    }
                    Err(_) => {
                        log::warn!("player.json absent : état du joueur par défaut");
                        b"{}".to_vec()
                    }
                }
            }
            Err(err) => return Err(err.into()),
        };

        Ok((header, blocks, player_json))
    }

    /// Supprime définitivement un monde et son dossier de sauvegarde.
    ///
    /// Refuse tout nom qui n'est pas un simple nom de dossier (pas de séparateur, pas de `..`),
    /// les liens symboliques et les dossiers qui ne contiennent pas de `world.json`.
    pub fn delete_world(&self, dir_name: &str) -> Result<(), SaveError> {
        let mut components = Path::new(dir_name).components();
        let simple_name = matches!(components.next(), Some(std::path::Component::Normal(_)))
            && components.next().is_none()
            && !dir_name.contains(['/', '\\']);
        if !simple_name {
            return Err(SaveError::Corrupted(format!(
                "nom de monde refusé : « {dir_name} »"
            )));
        }
        let dir = self.root.join(dir_name);
        let metadata = fs::symlink_metadata(&dir)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(SaveError::Corrupted(format!(
                "« {dir_name} » n'est pas un dossier de sauvegarde"
            )));
        }
        if !dir.join("world.json").is_file() {
            return Err(SaveError::Corrupted(format!(
                "« {dir_name} » ne contient pas de monde sauvegardé"
            )));
        }
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    /// Cherche un dossier libre pour un nom de monde (`monde`, `monde-2`, ...).
    fn unique_slug(&self, name: &str) -> String {
        let base = Self::slug_for(name);
        let mut candidate = base.clone();
        let mut suffix = 2u32;
        while self.root.join(&candidate).exists() {
            candidate = format!("{base}-{suffix}");
            suffix += 1;
        }
        candidate
    }
}

/// Écrit un fichier de façon atomique : `.tmp` synchronisé, ancien fichier déplacé en `.bak`,
/// puis renommage final.
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp_path = path.with_extension(format!("{ext}.tmp"));
    let bak_path = path.with_extension(format!("{ext}.bak"));

    {
        let mut file = File::create(&tmp_path)?;
        file.write_all(data)?;
        file.sync_all()?;
    }

    if path.exists() {
        if bak_path.exists() {
            fs::remove_file(&bak_path)?;
        }
        fs::rename(path, &bak_path)?;
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Lit et valide un fichier `blocks.bin` ; renvoie les blocs et le CRC32 stocké.
fn read_blocks_file(path: &Path) -> Result<(Vec<BlockModification>, u32), SaveError> {
    let data = fs::read(path)?;
    let min_len = BLOCKS_HEADER_LEN + BLOCKS_TRAILER_LEN;
    if data.len() < min_len {
        return Err(SaveError::Corrupted(format!(
            "{path:?} : fichier trop court"
        )));
    }
    if &data[0..8] != BLOCKS_MAGIC {
        return Err(SaveError::Corrupted(format!(
            "{path:?} : signature invalide"
        )));
    }
    let version = u32::from_le_bytes(data[8..12].try_into().unwrap());
    if version != BLOCKS_FORMAT_VERSION {
        return Err(SaveError::Corrupted(format!(
            "{path:?} : version de blocs {version} non prise en charge"
        )));
    }
    let count = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let expected_len = BLOCKS_HEADER_LEN + count * BLOCKS_ENTRY_LEN + BLOCKS_TRAILER_LEN;
    if data.len() != expected_len {
        return Err(SaveError::Corrupted(format!(
            "{path:?} : taille inattendue ({} octets, {expected_len} attendus)",
            data.len()
        )));
    }
    let payload = &data[..data.len() - BLOCKS_TRAILER_LEN];
    let stored_crc = u32::from_le_bytes(data[data.len() - 4..].try_into().unwrap());
    let computed_crc = crc32(payload);
    if stored_crc != computed_crc {
        return Err(SaveError::Corrupted(format!(
            "{path:?} : CRC32 invalide ({stored_crc:#010x} != {computed_crc:#010x})"
        )));
    }

    let mut blocks = Vec::with_capacity(count);
    let mut offset = BLOCKS_HEADER_LEN;
    for _ in 0..count {
        let x = i32::from_le_bytes(data[offset..offset + 4].try_into().unwrap());
        let y = i32::from_le_bytes(data[offset + 4..offset + 8].try_into().unwrap());
        let z = i32::from_le_bytes(data[offset + 8..offset + 12].try_into().unwrap());
        let id = u16::from_le_bytes(data[offset + 12..offset + 14].try_into().unwrap());
        // Un identifiant inconnu donnerait un bloc invisible mais solide et incassable.
        if Block::from_id(id).is_none() {
            return Err(SaveError::Corrupted(format!(
                "{path:?} : identifiant de bloc inconnu {id}"
            )));
        }
        blocks.push((x, y, z, id));
        offset += BLOCKS_ENTRY_LEN;
    }
    Ok((blocks, stored_crc))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let unique = format!(
                "aube-save-test-{tag}-{}-{}",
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
    fn crc32_matches_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0x0000_0000);
    }

    #[test]
    fn slug_is_safe_and_stable() {
        assert_eq!(SaveManager::slug_for("Ma Forêt d'Été !"), "ma-foret-d-ete");
        assert_eq!(SaveManager::slug_for("Forêt"), "foret");
        assert_eq!(SaveManager::slug_for("Cœur d'Aube"), "coeur-d-aube");
        assert_eq!(SaveManager::slug_for("   "), "monde");
        assert_eq!(SaveManager::slug_for("Aube 2026"), "aube-2026");
    }

    #[test]
    fn slug_avoids_windows_reserved_names() {
        assert_eq!(SaveManager::slug_for("con"), "monde-con");
        assert_eq!(SaveManager::slug_for("CON"), "monde-con");
        assert_eq!(SaveManager::slug_for("Aux"), "monde-aux");
        assert_eq!(SaveManager::slug_for("nul"), "monde-nul");
        assert_eq!(SaveManager::slug_for("prn"), "monde-prn");
        for digit in 1..=9 {
            assert_eq!(
                SaveManager::slug_for(&format!("com{digit}")),
                format!("monde-com{digit}")
            );
            assert_eq!(
                SaveManager::slug_for(&format!("LPT{digit}")),
                format!("monde-lpt{digit}")
            );
        }
        // Noms proches mais autorisés : inchangés.
        assert_eq!(SaveManager::slug_for("console"), "console");
        assert_eq!(SaveManager::slug_for("com10"), "com10");
        assert_eq!(SaveManager::slug_for("com0"), "com0");
        assert_eq!(SaveManager::slug_for("Mon con"), "mon-con");
    }

    #[test]
    fn reserved_world_name_is_saved_in_a_safe_folder() {
        let temp = TempDir::new("reserved");
        let saves = SaveManager::new(&temp.0);
        let dir = saves.save_world("con", 7, &[], b"{}", None).unwrap();
        assert_eq!(dir, "monde-con");
        let (header, _, _) = saves.load_world(&dir).unwrap();
        assert_eq!(header.name, "con", "le nom affiché du monde ne change pas");
    }

    #[test]
    fn save_and_load_round_trip() {
        let temp = TempDir::new("roundtrip");
        let saves = SaveManager::new(&temp.0);
        let blocks = vec![(1, 20, 3, 0u16), (-5, 12, 9, 3u16), (100, 5, -100, 8u16)];
        let player = br#"{"health": 10.0}"#.to_vec();

        let dir = saves
            .save_world("Mon nom de monde", 4242, &blocks, &player, None)
            .unwrap();
        assert_eq!(dir, "mon-nom-de-monde");

        let (header, loaded_blocks, loaded_player) = saves.load_world(&dir).unwrap();
        assert_eq!(header.name, "Mon nom de monde");
        assert_eq!(header.seed, 4242);
        assert_eq!(header.block_count, 3);
        assert_eq!(loaded_blocks, blocks);
        assert_eq!(loaded_player, player);
        assert_eq!(header.version, SAVE_FORMAT_VERSION);

        let worlds = saves.list_worlds();
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].dir_name, dir);
        assert_eq!(worlds[0].seed, 4242);
    }

    #[test]
    fn second_save_keeps_previous_file_as_backup() {
        let temp = TempDir::new("backup");
        let saves = SaveManager::new(&temp.0);
        let first = vec![(0, 10, 0, 0u16)];
        let second = vec![(0, 10, 0, 0u16), (1, 10, 0, 0u16)];
        let dir = saves.save_world("Monde", 7, &first, b"{}", None).unwrap();
        saves
            .save_world("Monde", 7, &second, b"{}", Some(&dir))
            .unwrap();

        // Le fichier principal contient la seconde version, la copie de secours la première.
        let (_, main_blocks, _) = saves.load_world(&dir).unwrap();
        assert_eq!(main_blocks, second);
        let (bak_blocks, _) =
            read_blocks_file(&saves.world_dir(&dir).join("blocks.bin.bak")).unwrap();
        assert_eq!(bak_blocks, first);
    }

    #[test]
    fn corrupted_main_file_falls_back_to_backup() {
        let temp = TempDir::new("corrupt");
        let saves = SaveManager::new(&temp.0);
        let first = vec![(0, 10, 0, 1u16)];
        let second = vec![(0, 10, 0, 2u16), (3, 10, 0, 3u16)];
        let dir = saves.save_world("Monde", 7, &first, b"{}", None).unwrap();
        saves
            .save_world("Monde", 7, &second, b"{}", Some(&dir))
            .unwrap();

        // Corrompt le fichier principal (un octet du payload modifié).
        let main_path = saves.world_dir(&dir).join("blocks.bin");
        let mut bytes = fs::read(&main_path).unwrap();
        let index = BLOCKS_HEADER_LEN + 3;
        bytes[index] ^= 0xFF;
        fs::write(&main_path, bytes).unwrap();

        let (_, blocks, _) = saves.load_world(&dir).unwrap();
        assert_eq!(blocks, first, "la copie de secours doit être restaurée");
    }

    #[test]
    fn corrupted_main_without_backup_reports_error() {
        let temp = TempDir::new("nobackup");
        let saves = SaveManager::new(&temp.0);
        let dir = saves
            .save_world("Monde", 7, &[(1, 2, 3, 4)], b"{}", None)
            .unwrap();
        fs::write(
            saves.world_dir(&dir).join("blocks.bin"),
            b"pas un fichier valide",
        )
        .unwrap();
        let err = saves.load_world(&dir).unwrap_err();
        assert!(matches!(err, SaveError::Corrupted(_)), "{err}");
    }

    #[test]
    fn unknown_future_version_is_rejected() {
        let temp = TempDir::new("version");
        let saves = SaveManager::new(&temp.0);
        let dir = saves.save_world("Monde", 7, &[], b"{}", None).unwrap();
        let header_path = saves.world_dir(&dir).join("world.json");
        let mut header: WorldHeader =
            serde_json::from_slice(&fs::read(&header_path).unwrap()).unwrap();
        header.version = 999;
        fs::write(&header_path, serde_json::to_vec(&header).unwrap()).unwrap();
        let err = saves.load_world(&dir).unwrap_err();
        assert!(matches!(err, SaveError::Corrupted(_)));
    }

    #[test]
    fn unique_slug_avoids_overwriting_other_worlds() {
        let temp = TempDir::new("unique");
        let saves = SaveManager::new(&temp.0);
        let a = saves.save_world("Forêt", 1, &[], b"{}", None).unwrap();
        let b = saves.save_world("Forêt", 2, &[], b"{}", None).unwrap();
        assert_eq!(a, "foret");
        assert_eq!(b, "foret-2");
        assert_eq!(saves.list_worlds().len(), 2);
    }

    #[test]
    fn unknown_block_id_is_rejected() {
        let temp = TempDir::new("badid");
        let saves = SaveManager::new(&temp.0);
        let dir = saves
            .save_world("Monde", 7, &[(0, 10, 0, 999u16)], b"{}", None)
            .unwrap();
        let err = saves.load_world(&dir).unwrap_err();
        assert!(matches!(err, SaveError::Corrupted(_)), "{err}");
    }

    #[test]
    fn missing_world_json_falls_back_to_backup() {
        let temp = TempDir::new("noworld");
        let saves = SaveManager::new(&temp.0);
        let first = vec![(0, 10, 0, 1u16)];
        let second = vec![(0, 10, 0, 2u16), (1, 10, 0, 3u16)];
        let dir = saves
            .save_world("Monde", 7, &first, b"{\"v\":1}", None)
            .unwrap();
        saves
            .save_world("Monde", 7, &second, b"{\"v\":2}", Some(&dir))
            .unwrap();
        fs::remove_file(saves.world_dir(&dir).join("world.json")).unwrap();
        // world.json.bak et blocks.bin.bak viennent tous deux de la première sauvegarde.
        let (header, blocks, player) = saves.load_world(&dir).unwrap();
        assert_eq!(header.block_count, 1);
        assert_eq!(blocks, first);
        assert_eq!(player, b"{\"v\":2}");
    }

    #[test]
    fn missing_player_json_falls_back_to_backup() {
        let temp = TempDir::new("noplayerbak");
        let saves = SaveManager::new(&temp.0);
        let dir = saves
            .save_world("Monde", 7, &[], b"{\"v\":1}", None)
            .unwrap();
        saves
            .save_world("Monde", 7, &[], b"{\"v\":2}", Some(&dir))
            .unwrap();
        fs::remove_file(saves.world_dir(&dir).join("player.json")).unwrap();
        let (_, _, player) = saves.load_world(&dir).unwrap();
        assert_eq!(player, b"{\"v\":1}");
    }

    #[test]
    fn world_time_round_trips_and_old_headers_stay_readable() {
        let temp = TempDir::new("worldtime");
        let saves = SaveManager::new(&temp.0);
        let dir = saves
            .save_world_with_time("Monde", 7, &[], b"{}", Some(21.25), None)
            .unwrap();
        let (header, _, _) = saves.load_world(&dir).unwrap();
        assert_eq!(header.time_of_day, Some(21.25));

        // Ancien world.json (v0.1.3) : pas de champ time_of_day.
        let header_path = saves.world_dir(&dir).join("world.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&header_path).unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("time_of_day");
        fs::write(&header_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        let (old_header, _, _) = saves.load_world(&dir).unwrap();
        assert_eq!(old_header.time_of_day, None);
        assert_eq!(old_header.name, "Monde");
        assert_eq!(old_header.seed, 7);

        // Heure hors bornes ramenée dans 0..24 ; heure non finie ignorée.
        let dir = saves
            .save_world_with_time("Autre", 8, &[], b"{}", Some(25.5), None)
            .unwrap();
        let (header, _, _) = saves.load_world(&dir).unwrap();
        assert_eq!(header.time_of_day, Some(1.5));
        let dir = saves
            .save_world_with_time("Invalide", 9, &[], b"{}", Some(f32::NAN), None)
            .unwrap();
        let (header, _, _) = saves.load_world(&dir).unwrap();
        assert_eq!(header.time_of_day, None);
    }

    #[test]
    fn generator_version_round_trips_and_old_headers_default_to_legacy() {
        let temp = TempDir::new("genversion");
        let saves = SaveManager::new(&temp.0);

        // Sauvegarde avec le générateur courant.
        let dir = saves
            .save_world_with_time("Monde", 7, &[], b"{}", None, None)
            .unwrap();
        let (header, _, _) = saves.load_world(&dir).unwrap();
        assert_eq!(header.generator_version, GENERATOR_VERSION);

        // Ancien world.json (v0.2.0) : pas de champ generator_version -> générateur 1.
        let header_path = saves.world_dir(&dir).join("world.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&header_path).unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("generator_version");
        fs::write(&header_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        let (old_header, _, _) = saves.load_world(&dir).unwrap();
        assert_eq!(old_header.generator_version, LEGACY_GENERATOR_VERSION);

        // Version explicite 1 conservée.
        let dir_legacy = saves
            .save_world_with_meta("Ancien", 7, &[], b"{}", None, 1, None)
            .unwrap();
        let (header, _, _) = saves.load_world(&dir_legacy).unwrap();
        assert_eq!(header.generator_version, 1);

        // Versions inconnues refusées à l'écriture et à la lecture.
        assert!(matches!(
            saves.save_world_with_meta("Futur", 7, &[], b"{}", None, 99, None),
            Err(SaveError::Corrupted(_))
        ));
        let mut future: WorldHeader =
            serde_json::from_slice(&fs::read(&header_path).unwrap()).unwrap();
        future.generator_version = 99;
        fs::write(&header_path, serde_json::to_vec(&future).unwrap()).unwrap();
        let err = saves.load_world(&dir).unwrap_err();
        assert!(matches!(err, SaveError::Corrupted(_)), "{err}");
    }

    #[test]
    fn missing_world_json_without_backup_reports_error() {
        let temp = TempDir::new("noworldbak");
        let saves = SaveManager::new(&temp.0);
        let dir = saves.save_world("Monde", 7, &[], b"{}", None).unwrap();
        fs::remove_file(saves.world_dir(&dir).join("world.json")).unwrap();
        let err = saves.load_world(&dir).unwrap_err();
        assert!(matches!(err, SaveError::Io(_)), "{err}");
    }

    #[test]
    fn delete_world_removes_only_the_selected_world() {
        let temp = TempDir::new("delete");
        let saves = SaveManager::new(temp.0.join("saves"));
        let keep = saves
            .save_world_with_time("À garder", 1, &[], b"{}", Some(9.5), None)
            .unwrap();
        let gone = saves
            .save_world("À supprimer", 2, &[], b"{}", None)
            .unwrap();
        assert_eq!(saves.list_worlds().len(), 2);

        saves.delete_world(&gone).unwrap();
        assert!(!saves.world_dir(&gone).exists());
        let worlds = saves.list_worlds();
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].dir_name, keep);
        assert_eq!(
            worlds[0].time_of_day,
            Some(9.5),
            "le résumé doit exposer l'heure du monde"
        );

        let err = saves.delete_world(&gone).unwrap_err();
        assert!(matches!(err, SaveError::Io(_)), "{err}");
    }

    #[test]
    fn delete_world_rejects_unsafe_names_and_symlinks() {
        let temp = TempDir::new("deletesafe");
        let saves_dir = temp.0.join("saves");
        fs::create_dir_all(&saves_dir).unwrap();
        let saves = SaveManager::new(&saves_dir);
        let outside = temp.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("important.txt"), "ok").unwrap();

        for bad in ["", ".", "..", "../outside", "a/b", "a\\b", "/etc"] {
            let err = saves.delete_world(bad).unwrap_err();
            assert!(matches!(err, SaveError::Corrupted(_)), "{bad} : {err}");
        }
        assert!(outside.join("important.txt").exists());

        // Un dossier sans world.json (par exemple le dossier parent) n'est jamais supprimé.
        fs::create_dir_all(saves_dir.join("vide")).unwrap();
        let err = saves.delete_world("vide").unwrap_err();
        assert!(matches!(err, SaveError::Corrupted(_)), "{err}");
        assert!(saves_dir.join("vide").exists());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, saves_dir.join("lien")).unwrap();
            let err = saves.delete_world("lien").unwrap_err();
            assert!(matches!(err, SaveError::Corrupted(_)), "{err}");
            assert!(outside.join("important.txt").exists());
        }
    }
}
