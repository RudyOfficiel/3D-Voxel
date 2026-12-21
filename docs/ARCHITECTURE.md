# Architecture — Aube Engine

## Vue d'ensemble

Le dépôt est un workspace Cargo à deux crates :

- `engine/` (`aube-engine`) : bibliothèque générique de moteur voxel. Elle ne connaît ni les recettes,
  ni les créatures, ni les menus du jeu.
- `game/` (`aube-game`, binaire `astralith`) : le jeu, qui assemble les modules du moteur.

```
game (Astralith)
 ├─ ui (egui) ──────────────► engine::renderer::EguiHost
 ├─ player, inventory, crafting, gameplay
 │      │
 │      ├─► engine::physics (AABB, raycast DDA)
 │      ├─► engine::camera (3e personne)
 │      ├─► engine::world (génération, streaming, modifications)
 │      ├─► engine::voxel (blocs, chunks, maillage)
 │      └─► engine::save (écriture atomique + CRC32)
 └─ app (winit ApplicationHandler) ─► engine::renderer::Renderer (wgpu + egui-wgpu)
```

## Choix technologiques

| Rôle | Choix | Pourquoi |
| --- | --- | --- |
| Langage | Rust (édition 2024) | performance, sûreté mémoire, outillage Cargo unique |
| Rendu | `wgpu 30` | abstraction Vulkan / DX12 / Metal / GL, API moderne, pure Rust |
| Fenêtre | `winit 0.30` | standard de fait, compatible Windows/Linux/macOS |
| Maths | `glam 0.34` | rapide, types SIMD, intégration bytemuck |
| UI | `egui 0.38` + `egui-wgpu` + `egui-winit` | HUD et menus immédiats sans moteur d'interface maison |
| Bruit | `noise 0.9` | Perlin déterministe par graine |
| Données | `serde` / `serde_json` / `toml` | configuration et sauvegardes lisibles |

`egui-wgpu 0.38` impose `wgpu ^30` : c'est la raison du choix de wgpu 30.0.2 plutôt que 31.
L'audio n'est pas encore intégré : sous Linux, `rodio`/`cpal` exigent les en-têtes ALSA absents de
l'environnement de développement actuel. Il sera ajouté côté Windows/Linux avec `rodio` à l'étape audio.

## Modules du moteur

### `core`
- `EngineError` (thiserror) et `Result<T>`.
- `Time` : delta borné (0.1 s max) pour éviter les sauts physiques après une pause.
- `InputState` : touches appuyées/pressées/relâchées, boutons souris, delta souris, molette ; remis à zéro
  en fin de trame.
- `GameConfig` : `aube_config.toml` (fenêtre, graphismes, commandes), valeurs bornées à la lecture.
- `Rng` (xorshift64*) et hachages déterministes `hash2`/`hash3` (splitmix64) pour la génération et l'IA.

### `renderer`
- `GpuContext` : instance wgpu, adaptateur, device, queue, surface et configuration (format sRGB si
  disponible, mode de présentation Fifo ou AutoVsync).
- `Renderer` : profondeur `Depth32Float`, pipeline « scène » (WGSL), pipeline « ciel » (dégradé plein
  écran), groupe de liaisons caméra (uniform buffer), atlas de textures (bind group), table de maillages
  GPU par chunk, maillage dynamique pour les entités, renderer egui.
- `mesh` : `Vertex { position, normal, uv, shade }`, `MeshData` (construction de boîtes transformées),
  `GpuMesh` et `DynamicMesh`.
- `pipeline` : création des pipelines de la scène et du ciel, partagée entre le `Renderer` et le test
  `engine/tests/noop_shaders.rs` (feature `noop` de wgpu : validation des shaders et des liaisons sans GPU).
- `texture` : génération procédurale de l'atlas 128×128 (8×8 tuiles de 16 px) : blocs, personnage,
  créatures, contour de sélection et icônes d'objets (bâton, hache, pioche, épée, laine, éclat).
- `egui_host` : cycle egui (entrées winit → `RawInput` → `FullOutput` → tessellation), tamponné par le
  `Renderer`.
- Shaders : `shaders/scene.wgsl` (éclairage directionnel + occlusion cuite + brouillard),
  `shaders/sky.wgsl` (dégradé vertical).

Trame de rendu : ciel (sans écriture profondeur) → scène (chunks puis entités) → egui, dans une seule
passe de rendu, puis `queue.submit` et `queue.present`.

### `voxel`
- `Block` : `Air`, `Grass`, `Dirt`, `Stone`, `Sand`, `Log`, `Leaves`, `Planks`, `CraftingTable`, `Bedrock`.
  Chaque bloc fournit sa tuile par face, sa solidité, sa cassabilité.
- `Chunk` : 16×16×16 `u16`, index `x + 16·z + 256·y`, compteur de blocs non vides.
- `mesher` : pour chaque face exposée, 4 sommets + 6 indices ; culling entre blocs opaques ; occlusion
  ambiante par sommet (3 voisins) ; inversion de diagonale pour lisser les dégradés ; coordonnées UV
  dans l'atlas avec demi-texel de marge.

### `world`
- `WorldGen` : hauteur = fBm Perlin (continent + collines), plage sous 22 blocs, forêt modulée par un
  bruit dédié, arbres déterministes (`tree_at(x, z)`), génération sans état : un chunk peut être recalculé
  à l'identique et les arbres qui débordent sont estampillés dans les chunks voisins.
- `World` : `HashMap<ChunkPos, Chunk>`, modifications du joueur (`HashMap<IVec3, BlockId>`), streaming
  par anneaux de distance avec budget de chunks par trame, déchargement au-delà de `rayon + 1`, marquage
  des chunks voisins à modifier pour recalculer les maillages aux frontières.
- Hauteur du monde : 4 chunks (64 blocs).

### `camera`
- `Camera` (projection perspective, `glam::camera::rh::proj::directx::perspective` : profondeur 0..1 pour wgpu).
- `ThirdPersonCamera` : lacet/tangage, zoom lissé, distance réduite par un rayon voxel entre l'ancre du
  joueur et la caméra (anti-collision), retour à la distance voulue en douceur.

### `physics`
- `Aabb` et `collides` : test sur les voxels recouverts.
- `raycast` : parcours DDA (Amanatides & Woo) renvoyant bloc touché, normale, distance et case vide
  adjacente (pour poser un bloc).
- `move_body` : gravité déléguée au jeu, déplacement en sous-pas (≤ 0,25 bloc) axe par axe (Y, X, Z),
  arrêt au contact, drapeaux `on_ground`, `hit_wall`, `hit_ceiling`.

### `save`
- Dossier `saves/<slug>/` :
  - `world.json` : `{ version, name, seed, saved_at, block_count, blocks_crc32 }` ;
  - `blocks.bin` : magie `AUBEBLK1`, version, nombre d'entrées, entrées `(x i32, y i32, z i32, id u16)`,
    CRC32 final ;
  - `player.json` : état du joueur (écrit par le jeu).
- Écriture atomique : fichier `.tmp` + `sync_all`, l'ancien devient `.bak`, puis renommage.
- Lecture : vérification magie/version/nombre/CRC ; en cas d'atteinte, restauration automatique depuis
  `.bak` avec avertissement dans les journaux.

## Données du jeu (crate `game`)

- `inventory` : `ItemId`, `ItemStack` (piles de 64, outils non empilables), `Inventory` de 36 cases dont
  les 9 premières forment la barre rapide.
- `crafting` : recettes avec entrées multiples et drapeau « établi requis » ; fabrication atomique
  (vérifie les ingrédients et la place avant de consommer).
- `player` : contrôleur (vitesse sol 4,6 m/s, course 6,9 m/s, saut 8,6 m/s, gravité 24 m/s²), barre de vie,
  modèle voxel animé (jambes, bras, tête, écharpe, inertie de rotation).
- `gameplay` : `Creatures` (Sylvain paisible, Roncier hostile), IA à états (errance, fuite, poursuite,
  attaque), spawn autour du joueur, sauvegarde/chargement de partie.
- `ui` : menus (principal, pause), HUD (barre de vie, barre rapide, réticule, aide), panneau inventaire et
  artisanat.

## Préparation de l'évolution

- **Multijoueur** : le monde est une fonction pure de la graine + un journal de modifications ; la
  sauvegarde sépare déjà métadonnées, blocs et joueur. Un serveur autoritaire pourra diffuser les
  modifications de blocs et l'état des entités.
- **Génération asynchrone** : `WorldGen` est `Sync` et sans état ; le streaming est déjà budgété par trame
  et pourra être déplacé sur un pool de threads sans changer l'API du monde.
- **Biomes et structures** : `WorldGen` isole `height_at`, `biome_at` et `tree_at` ; de nouveaux peuplements
  suivront le même modèle sans état.
- **Audio** : aucun couplage du rendu avec le son ; un module `audio` viendra s'abonner aux événements de
  gameplay (pas, minage, dégâts).
