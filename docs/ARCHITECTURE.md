# Architecture — Aube Engine

## Vue d'ensemble

Le dépôt est un workspace Cargo à deux crates :

- `engine/` (`aube-engine`) : bibliothèque générique de moteur voxel. Elle ne connaît ni les recettes,
  ni les créatures, ni les menus du jeu.
- `game/` (`aube-game`, binaire `astralith`) : le jeu, qui assemble les modules du moteur.

```
game (Astralith)
 ├─ ui (egui) ───────────────► engine::renderer::EguiHost
 ├─ audio (événements, ambiances) ─► engine::audio (rodio)
 ├─ survival, player, inventory, crafting, gameplay
 │      │
 │      ├─► engine::physics (AABB, raycast DDA)
 │      ├─► engine::camera (3e personne)
 │      ├─► engine::world (génération, streaming, modifications, cycle jour/nuit)
 │      ├─► engine::voxel (blocs, chunks, maillage)
 │      └─► engine::save (écriture atomique + CRC32, suppression sûre)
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
| Audio | `rodio 0.23` (WAV uniquement) | sons, ambiances et musiques ; sortie ouverte au premier usage et repli silencieux sans périphérique |
| Bruit | `noise 0.9` | Perlin déterministe par graine |
| Données | `serde` / `serde_json` / `toml` | configuration et sauvegardes lisibles |

`egui-wgpu 0.38` impose `wgpu ^30` : c'est la raison du choix de wgpu 30.0.2 plutôt que 31.
`rodio` est compilé avec les seules fonctions `playback` et `wav`. Sous Linux, la compilation demande les
en-têtes ALSA (`libasound2-dev` / `pkg-config`) ; sans périphérique de sortie, le moteur audio reste
silencieux et le jeu continue de fonctionner.

## Modules du moteur

### `core`
- `EngineError` (thiserror) et `Result<T>`.
- `Time` : delta borné (0,1 s max) pour éviter les sauts physiques après une pause.
- `InputState` : touches appuyées/pressées/relâchées, boutons souris, delta souris, molette ; remis à zéro
  en fin de trame.
- `GameConfig` : `aube_config.toml` avec les sections `[window]` (titre, taille), `[graphics]` (VSync,
  distance de rendu 2..=16, champ de vision 40..=110°), `[audio]` (volumes et coupures), `[world]` (durée
  du jour 60..=7200 s, heure de départ) et `[controls]` (sensibilité souris). Toutes les valeurs sont
  bornées à la lecture ; les sections absentes des fichiers v0.1 prennent les valeurs par défaut.
- `Rng` (xorshift64*) et hachages déterministes `hash2`/`hash3` (splitmix64) pour la génération et l'IA.

### `renderer`
- `GpuContext` : instance wgpu, adaptateur, device, queue, surface et configuration (format sRGB si
  disponible, mode de présentation AutoVsync ou AutoNoVsync). Le mode VSync peut changer à chaud
  (`set_vsync`), tout comme la taille de la surface (`resize`).
- `Renderer` : profondeur `Depth32Float`, pipeline « scène » (WGSL), pipeline « ciel » (dégradé plein
  écran), groupe de liaisons caméra (uniform buffer avec soleil, lune, ambiances, brouillard, couleurs du
  ciel et paramètres d'étoiles), atlas de textures (bind group), table de maillages GPU par chunk,
  maillage dynamique pour les entités, renderer egui.
- `mesh` : `Vertex { position, normal, uv, shade }`, `MeshData` (construction de boîtes transformées),
  `GpuMesh` et `DynamicMesh`.
- `pipeline` : création des pipelines de la scène et du ciel, partagée entre le `Renderer` et le test
  `engine/tests/noop_shaders.rs` (feature `noop` de wgpu : validation des shaders et des liaisons sans GPU).
- `texture` : génération procédurale de l'atlas 128×128 (8×8 tuiles de 16 px, 37 tuiles) : blocs,
  personnage, créatures, contour de sélection et icônes d'objets (bâton, hache, pioche, épée, laine,
  éclat, baies, viande crue et viande cuite).
- `egui_host` : cycle egui (entrées winit → `RawInput` → `FullOutput` → tessellation), tamponné par le
  `Renderer`.
- Shaders : `shaders/scene.wgsl` (éclairage soleil + lune + ambiance, occlusion cuite, brouillard),
  `shaders/sky.wgsl` (dégradé zénith/horizon, disques solaire et lunaire, étoiles, lueur à l'horizon).

Trame de rendu : ciel (sans écriture profondeur) → scène (chunks puis entités) → egui, dans une seule
passe de rendu, puis `queue.submit` et `queue.present`.

### `audio`
- `AudioEngine` : registre de clips WAV en mémoire (`register`), lecture de sons ponctuels par catégorie
  (`Music`, `Sfx`, `Ambient`), calcul des volumes effectifs (volume général × volume de catégorie, zéro si
  la catégorie ou le général est coupé), fondus linéaires et boucles avec fondu enchaîné (piste courante
  et sortante). Un historique de diagnostic garde les 64 derniers sons déclenchés.
- La sortie `rodio` n'est ouverte qu'au premier usage réel ; en cas d'échec (aucune carte son), le moteur
  journalise un avertissement et reste silencieux. `AudioEngine::silent` sert aux tests sans périphérique.
- `set_config` met à jour volumes et coupures à chaud, y compris sur les boucles en cours.
  `validate_clip` vérifie qu'un WAV est décodable.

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
- `set_chunk_radius` change le rayon de chargement à chaud : la file de streaming est reconstruite et les
  chunks hors du nouveau rayon sont déchargés au prochain appel de streaming.
- `day_night` : `WorldClock` (heure 0..24, durée de journée 60..=7200 s, 900 s et 8 h par défaut),
  `DayPeriod` (aube, matin, midi, après-midi, coucher du soleil, nuit, fin de nuit), `SkyState` et
  `sky_at(hour)`. Fonctions pures : directions et couleurs du soleil et de la lune, couleurs du zénith, de
  l'horizon et du brouillard, visibilité des étoiles et des disques, échelles de brouillard. L'horloge
  n'avance qu'en jeu et son heure est sauvegardée.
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
  - `world.json` : `{ version, name, seed, saved_at, block_count, blocks_crc32, time_of_day }` ;
    `time_of_day` (0..24) est optionnel et absent des sauvegardes v0.1.x ;
  - `blocks.bin` : magie `AUBEBLK1`, version, nombre d'entrées, entrées `(x i32, y i32, z i32, id u16)`,
    CRC32 final ;
  - `player.json` : état du joueur (écrit par le jeu, avec les créatures).
- Écriture atomique : fichier `.tmp` + `sync_all`, l'ancien devient `.bak`, puis renommage.
- Lecture : vérification magie/version/nombre/CRC ; en cas d'atteinte, restauration automatique depuis
  `.bak` avec avertissement dans les journaux.
- `list_worlds` renvoie les résumés (nom, graine, date, blocs modifiés, heure si présente) triés du plus
  récent au plus ancien.
- `delete_world` supprime un dossier de sauvegarde après contrôle : nom de dossier simple (pas de
  séparateur ni de `..`), vrai dossier (pas un lien symbolique) et présence de `world.json`.

## Données du jeu (crate `game`)

- `inventory` : `ItemId`, `ItemStack` (piles de 64, outils non empilables), `Inventory` de 36 cases dont
  les 9 premières forment la barre rapide. Aliments non posables avec valeur de faim : baies (+12), viande
  crue (+18), viande cuite (+40).
- `crafting` : recettes avec entrées multiples et drapeau « établi requis » ; fabrication atomique
  (vérifie les ingrédients et la place avant de consommer). La viande cuite (1 viande crue) s'ajoute aux
  recettes de base et aux outils sur établi.
- `survival` : état `Survival { hunger, energy, sprinting }`. La faim baisse de 0,06/s (0,24/s en course) ;
  l'énergie baisse de 7/s en course et remonte de 9/s au repos (moitié si la faim ≤ 25). Le sprint demande
  au moins 12 d'énergie pour repartir. Faim nulle : 0,2 PV/s de famine. Santé : +0,35 PV/s seulement si la
  faim ≥ 60. Repas refusé à faim ≥ 95. `from_values` borne et nettoie les valeurs non finies.
  `leaves_give_berries` décide de façon déterministe (35 %) si casser des feuilles lâche des baies.
- `player` : contrôleur (vitesse sol 4,6 m/s, course 6,9 m/s, saut 8,6 m/s, gravité 24 m/s²), santé, faim
  et énergie, modèle voxel animé (jambes, bras, tête, écharpe, inertie de rotation). `PlayerSave` contient
  position, orientation, santé, case sélectionnée, point de réapparition, inventaire, faim et énergie
  (valeurs par défaut 100 pour les anciennes sauvegardes sans ces champs).
- `gameplay` : `Creatures` (Sylvain paisible, Roncier hostile), IA à états (errance, fuite, poursuite,
  attaque), spawn autour du joueur. Le Sylvain peut être tondu (laine, repousse en 120 s) et nourri aux
  baies (calme, 120 s) ; deux adultes nourris et proches (≤ 4,5 blocs) donnent naissance à un petit,
  dans la limite de 6 Sylvains, puis chaque adulte observe un délai de reproduction de 180 s ; le petit
  grandit en 180 s. Les Ronciers
  apparaissent bien plus souvent la nuit. `CreatureSave` stocke aussi les minuteurs de laine, de repas, de
  reproduction et de croissance, avec valeurs par défaut pour les anciennes sauvegardes. Sauvegarde et
  chargement de partie dans `save_game`.
- `audio.rs` : `AudioDirector` associe les `GameEvent` (pas, saut, atterrissage, minage, casse, pose,
  fabrication, dégâts, ramassage, repas, nourrissage, tonte, naissance, créatures) à des clips WAV intégrés
  dans l'exécutable (`include_bytes!`). Ambiances et musiques jour/nuit se remplacent par fondu enchaîné
  selon l'horloge du monde. Tous les WAV sont générés par `tools/generate_audio.py`.
- `ui` : menu principal (Nouvelle partie, Mondes, Paramètres, Quitter), HUD (santé, faim, énergie,
  réticule, barre rapide, horloge et période, aides), écran des mondes (vignettes procédurales issues de la
  graine et de l'heure, chargement, suppression avec confirmation), écran des paramètres (graphismes,
  audio, commandes, application immédiate), menu pause, inventaire et artisanat, écran de mort.
- `app` : écrans `MainMenu`, `Worlds`, `Settings`, `Playing` et paramètres en jeu ouverts par-dessus la
  pause ; application des réglages à chaud (audio, VSync, rayon de streaming) et enregistrement de la
  configuration ; sauvegarde unique à la sortie.

## Préparation de l'évolution

- **Multijoueur** : le monde est une fonction pure de la graine + un journal de modifications ; la
  sauvegarde sépare déjà métadonnées, blocs et joueur. Un serveur autoritaire pourra diffuser les
  modifications de blocs et l'état des entités.
- **Génération asynchrone** : `WorldGen` est `Sync` et sans état ; le streaming est déjà budgété par trame
  et pourra être déplacé sur un pool de threads sans changer l'API du monde.
- **Biomes et structures** : `WorldGen` isole `height_at`, `biome_at` et `tree_at` ; de nouveaux peuplements
  suivront le même modèle sans état.
- **Audio** : le module `engine::audio` est en place ; de nouveaux sons s'ajoutent par clips WAV et
  événements de jeu, sans couplage avec le rendu.
- **Sauvegardes** : le format reste additif (`serde(default)`, champs optionnels) pour continuer à lire
  les parties des versions précédentes après chaque ajout.
