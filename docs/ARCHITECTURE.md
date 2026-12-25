# Architecture — Astral

## Vue d'ensemble

Le dépôt est un workspace Cargo à deux crates :

- `engine/` (`astral-engine`) : bibliothèque générique de moteur voxel. Elle ne connaît ni les recettes,
  ni les créatures, ni les menus du jeu.
- `game/` (`aube-game`, binaire `astralith`) : le jeu, qui assemble les modules du moteur.

```
game (Astralith)
 ├─ ui (egui) ───────────────► engine::renderer::EguiHost
 ├─ audio (événements, ambiances) ─► engine::audio (rodio)
 ├─ survival, progression, player, inventory, crafting, gameplay
 │      │
 │      ├─► engine::physics (AABB, raycast DDA)
 │      ├─► engine::camera (3e personne, 1re personne, caméra inversée)
 │      ├─► engine::world (génération, streaming, modifications, eau qui coule, cycle jour/nuit)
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
- `GameConfig` : `astral_config.toml` avec les sections `[window]` (titre, taille), `[graphics]` (VSync,
  distance de rendu 2..=32, champ de vision 40..=110°), `[audio]` (volumes et coupures), `[world]` (durée
  du jour 60..=7200 s, heure de départ) et `[controls]` (sensibilité souris). Toutes les valeurs sont
  bornées à la lecture ; les sections absentes des fichiers v0.1 prennent les valeurs par défaut.
  `render_distance_warning(distance)` renvoie l'avertissement « Nécessite un ordinateur costaud » à
  partir de 17 chunks (`RENDER_DISTANCE_WARNING_FROM`). Au premier lancement de la v0.4.1, un ancien
  fichier `aube_config.toml` est repris automatiquement et copié dans `astral_config.toml`.
- `Rng` (xorshift64*) et hachages déterministes `hash2`/`hash3` (splitmix64) pour la génération et l'IA.
- `perf` : `FrameMetrics`, fenêtre glissante fixe de 120 trames sans allocation par trame (FPS, temps de
  trame courant, moyenne et maximum, durées simulation, streaming, maillage et envoi GPU).

### `renderer`
- `GpuContext` : instance wgpu, adaptateur, device, queue, surface et configuration (format sRGB si
  disponible, mode de présentation AutoVsync ou AutoNoVsync). Le mode VSync peut changer à chaud
  (`set_vsync`), tout comme la taille de la surface (`resize`).
- `Renderer` : profondeur `Depth32Float`, pipeline « scène » (WGSL), pipeline « ciel » (dégradé plein
  écran), pipeline « eau » transparent (mélange alpha, sans écriture de profondeur, sans culling), groupe
  de liaisons caméra (uniform buffer avec soleil, lune, ambiances, brouillard, couleurs du ciel et
  paramètres d'étoiles), atlas de textures (bind group), tables de maillages GPU par chunk (`chunk_meshes`
  opaques et `water_meshes`), maillage dynamique pour les entités, renderer egui.
- `RenderStats` et `Renderer::last_stats()` : compteurs de la dernière trame (chunks visibles et maillés,
  triangles opaques, triangles d'eau, total, appels de dessin scène/entités/eau/interface).
- `mesh` : `Vertex { position, normal, uv, shade }`, `MeshData` (construction de boîtes transformées),
  `GpuMesh` et `DynamicMesh`.
- `pipeline` : création des pipelines de la scène, du ciel et de l'eau, partagée entre le `Renderer` et le
  test `engine/tests/noop_shaders.rs` (feature `noop` de wgpu : validation des shaders et des liaisons sans
  GPU).
- `texture` : génération procédurale de l'atlas 128×128 (8×8 tuiles de 16 px, 48 tuiles) : blocs (dont
  eau, minerais, grès, coffre), personnage, créatures, contour de sélection et icônes d'objets (bâton,
  hache, pioche, épée, laine, éclat, baies, viandes, charbon et minerais bruts).
- `egui_host` : cycle egui (entrées winit → `RawInput` → `FullOutput` → tessellation), tamponné par le
  `Renderer`.
- Shaders : `shaders/scene.wgsl` (éclairage soleil + lune + ambiance, occlusion cuite, brouillard, variante
  `fs_water` pour l'eau avec ondulations animées par le temps de trame), `shaders/sky.wgsl` (dégradé
  zénith/horizon, disques solaire et lunaire, étoiles, lueur à l'horizon).

Trame de rendu : ciel (sans écriture profondeur) → scène opaque (chunks puis entités) → eau transparente →
interface egui, dans une seule passe de rendu, puis `queue.submit` et `queue.present`. Les compteurs
`RenderStats` sont calculés avant l'acquisition de la surface pour rester à jour même si la trame est sautée.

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
- `Block` : `Air`, `Grass`, `Dirt`, `Stone`, `Sand`, `Log`, `Leaves`, `Planks`, `CraftingTable`, `Bedrock`,
  `Water`, `CoalOre`, `IronOre`, `CopperOre`, `GoldOre`, `Sandstone`, `Chest` (identifiants 0 à 16), puis
  les blocs d'eau qui coule : `WaterFalling` (17) et `WaterFlow1..=WaterFlow7` (18 à 24). Chaque bloc
  fournit sa tuile par face, sa solidité, son opacité et sa cassabilité ; tous les blocs d'eau sont des
  liquides transparents, non solides et incassables ; `is_water_id`/`is_solid_id`/`is_opaque_id` sont
  cohérents. Aides : `WATER_MAX_FLOW = 7`, `water_flow(level)`, `flow_level(id)`,
  `is_water_falling(id)`, `water_surface_height(id)`.
- `Chunk` : 16×16×16 `u16`, index `x + 16·z + 256·y`, compteur de blocs non vides.
- `mesher` : pour chaque face exposée, 4 sommets + 6 indices ; culling entre blocs opaques ; occlusion
  ambiante par sommet (3 voisins) ; inversion de diagonale pour lisser les dégradés ; coordonnées UV
  dans l'atlas avec demi-texel de marge. Le maillage produit deux couches séparées, `opaque` et `water` ;
  les faces d'eau n'apparaissent qu'entre l'eau et un bloc non opaque, sans face entre deux eaux ni
  contre un bloc opaque ; la surface supérieure exposée est abaissée selon le bloc : 7/8 de bloc pour
  une source, `7/8 − 0,105 × niveau` pour un écoulement, pleine hauteur pour une chute.

### `world`
- `WorldGen` : générateur déterministe sans état mutable partagé (`Send + Sync`), versionné par
  `generator_version`. La version 1 (`generator/legacy.rs`) est le générateur v0.2.0 figé pour les
  anciennes sauvegardes ; la version 2 est la génération courante (`GENERATOR_VERSION = 2`).
- `generator/climate.rs` : climat à base de bruits Perlin de température, d'humidité et de relief, poids
  continus des biomes (`Plage`, `Mer`, `Riviere`, `Lac`, `Foret`, `Clairiere`, `Collines`, `Montagnes`,
  `Desert`), transitions douces des hauteurs, spawn protégé (clairière de rayon 6), surfaces par biome,
  mer sous `SEA_LEVEL = 20`, rivières et lacs, arbres par biome.
- `generator/caves.rs` : grottes 3D (deux bruits « spaghetti » et un bruit de salle) limitées entre `y = 2`
  et la surface moins six blocs, avec toit renforcé sous l'eau et près des côtes ; filons de minerais de 3
  à 8 blocs remplaçant uniquement la pierre : charbon `6..=35`, fer `4..=30`, cuivre `8..=32`, or `2..=14`.
- `generator/structures.rs` : ruines, camps et villages déterministes par régions de 8×8 chunks (128×128
  blocs), marge de 20 blocs, distance minimale de 24 blocs au spawn, pente maximale 12, biomes autorisés
  par type ; estampillage multi-chunks sans état global. Les coffres sont posés par les structures.
- `World` : `HashMap<ChunkPos, Chunk>`, modifications du joueur (`HashMap<IVec3, BlockId>`), streaming
  par anneaux de distance avec budget de chunks par trame, déchargement au-delà de `rayon + 1`, marquage
  des chunks voisins à modifier pour recalculer les maillages aux frontières. Accès `is_water`,
  `block_at`, `biome_at`, `ore_at`, `structure_in_region` et `generator_version`. Le rayon de chunks est
  borné à 2..=32.
- `world/water.rs` : simulation cellulaire de l'eau (`desired_block`). Une source se propage en
  `WaterFlow1` ; un écoulement de niveau `n` se propage au niveau `n + 1` jusqu'à 7 blocs s'il est
  soutenu (bloc solide ou source en dessous) ; l'air sous de l'eau devient `WaterFalling` ; les
  écoulements sans alimentation refluent jusqu'à l'air ; les blocs solides ne sont jamais remplacés.
  `World::set_block` marque le bloc modifié et ses six voisins dans une file ; `tick_water(budget)`
  traite la file par lots. Les blocs générés ne sont pas recalculés tant que le joueur n'a rien modifié
  à côté.
- `world/stream.rs` : `ChunkStreamer`, pool de threads (1 à 4 workers) avec canaux `mpsc`, epochs pour
  ignorer les résultats obsolètes, arrêt propre dans `Drop`, compteurs `StreamStats` (workers, générés,
  durée moyenne de génération). API de streaming asynchrone sur `World` : `take_stream_requests`,
  `accept_generated`, `stream_stats` ; `update_streaming` reste le repli synchrone et le chemin des tests.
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
  En jeu, `app` étend le plan lointain selon la distance de rendu : `far = max(rayon × 32 + 64, 400)`.
- `ThirdPersonCamera` : lacet/tangage, zoom lissé, distance réduite par un rayon voxel entre l'ancre du
  joueur et la caméra (anti-collision, l'eau n'est pas solide et n'arrête pas le rayon), retour à la
  distance voulue en douceur.
- `CameraMode` : `ThirdPerson`, `FirstPerson`, `FrontView` (caméra inversée devant le joueur, tournée
  vers lui) ; `CameraMode::next()` donne l'ordre du cycle F5. `update_for(mode, dt, anchor, world)`
  résout la pose : en première personne l'œil est à l'ancre et avance de la visée, en caméra inversée
  l'œil est placé devant le joueur avec anti-collision et vise le joueur. La visée du joueur reste
  toujours `pose.forward`.

### `physics`
- `Aabb` et `collides` : test sur les voxels recouverts.
- `raycast` : parcours DDA (Amanatides & Woo) renvoyant bloc touché, normale, distance et case vide
  adjacente (pour poser un bloc).
- `move_body` : gravité déléguée au jeu, déplacement en sous-pas (≤ 0,25 bloc) axe par axe (Y, X, Z),
  arrêt au contact, drapeaux `on_ground`, `hit_wall`, `hit_ceiling`. L'eau n'est pas solide : le rayon de
  ciblage la traverse et poser un bloc dans une case d'eau remplace l'eau.

### `save`
- Dossier `saves/<slug>/` :
  - `world.json` : `{ version, name, seed, saved_at, block_count, blocks_crc32, time_of_day, generator_version }` ;
    `time_of_day` (0..24) est optionnel et absent des v0.1.x ; `generator_version` vaut 1 par défaut pour
    les sauvegardes v0.1.x et v0.2.x (générateur historique figé) et 2 pour les nouveaux mondes v0.3.0 ;
  - `blocks.bin` : magie `AUBEBLK1`, version, nombre d'entrées, entrées `(x i32, y i32, z i32, id u16)`,
    CRC32 final (format inchangé, ids 0 à 24, dont les courants d'eau 17 à 24) ;
  - `player.json` : état du joueur, créatures et coffres (écrit par le jeu ; `chests` absent des anciennes
    sauvegardes se lit comme une liste vide ; `experience` absent vaut `{ xp: 0 }`).
- Écriture atomique : fichier `.tmp` + `sync_all`, l'ancien devient `.bak`, puis renommage.
- Lecture : vérification magie/version/nombre/CRC ; en cas d'atteinte, restauration automatique depuis
  `.bak` avec avertissement dans les journaux.
- `list_worlds` renvoie les résumés (nom, graine, date, blocs modifiés, heure si présente) triés du plus
  récent au plus ancien.
- `delete_world` supprime un dossier de sauvegarde après contrôle : nom de dossier simple (pas de
  séparateur ni de `..`), vrai dossier (pas un lien symbolique) et présence de `world.json`.
- Compatibilité : les en-têtes sans `generator_version` utilisent le générateur v1 figé ; une version
  inconnue est refusée proprement au chargement.

## Données du jeu (crate `game`)

- `inventory` : `ItemId`, `ItemStack` (piles de 64, outils non empilables), `Inventory` de 36 cases dont
  les 9 premières forment la barre rapide. Aliments non posables avec valeur de faim : baies (+12), viande
  crue (+18), viande cuite (+40). Nouveaux objets v0.3.0 : grès, coffre, charbon, fer brut, cuivre brut et or
  brut ; les minerais donnent leur objet brut et ne sont pas posables.
- `crafting` : recettes avec entrées multiples et drapeau « établi requis » ; fabrication atomique
  (vérifie les ingrédients et la place avant de consommer). La viande cuite (1 viande crue) s'ajoute aux
  recettes de base et aux outils sur établi.
- `survival` : état `Survival { hunger, energy, sprinting }`. La faim baisse de 0,06/s (0,24/s en course) ;
  l'énergie baisse de 7/s en course et remonte de 9/s au repos (moitié si la faim ≤ 25). Le sprint demande
  au moins 12 d'énergie pour repartir. Faim nulle : 0,2 PV/s de famine. Santé : +0,35 PV/s seulement si la
  faim ≥ 60. Repas refusé à faim ≥ 95. La nage consomme un peu d'énergie (`update_swimming`), sans noyade.
  `from_values` borne et nettoie les valeurs non finies. `leaves_give_berries` décide de façon déterministe
  (35 %) si casser des feuilles lâche des baies.
- `progression` : `Experience { xp: u64 }`, plafonnée à `MAX_XP = 1_000_000_000`. Le niveau est déduit
  de l'XP : `xp_to_next(level) = 30 + 25 × (level − 1)`. `progress()` renvoie `(niveau, xp dans le
  niveau, xp requis)` ; `add_xp` renvoie les niveaux gagnés. `mining_xp(Block)` : charbon 2, cuivre 3,
  fer 5, or 8. L'XP n'a aucun effet de gameplay pour l'instant.
- `player` : contrôleur (vitesse sol 4,6 m/s, course 6,9 m/s, saut 8,6 m/s, gravité 24 m/s²), santé, faim,
  énergie et expérience (`experience: Experience`, `add_xp`), modèle voxel animé (respiration, regards,
  marche, course, saut, nage, attaque, atterrissage, blessure, inclinaison de la tête). Dans l'eau : vitesse
  `SWIM_SPEED` (55 % de la marche), pas de course, gravité réduite à 6 m/s², chute limitée à 4 m/s,
  remontée à 3,5 m/s avec `Espace` et impulsion de sortie de berge à 8 m/s. `in_water` et `head_in_water`
  sont recalculés depuis les blocs qui recouvrent le joueur. `PlayerSave` contient position, orientation,
  santé, case sélectionnée, point de réapparition, inventaire, faim et énergie (valeurs par défaut 100 pour
  les anciennes sauvegardes sans ces champs) et `experience` (0 par défaut), conservée à la mort.
- `gameplay` : `Creatures` (Sylvain paisible, Roncier hostile), IA à états (errance, fuite, poursuite,
  attaque), spawn autour du joueur. Dans l'eau, les créatures ne choisissent pas de cible ni de colonne
  d'errance, flottent et regagnent la terre ferme ; les Ronciers ne poursuivent pas un joueur dans l'eau.
  Le Sylvain peut être tondu (laine, repousse en 120 s) et nourri aux baies (calme, 120 s) ; deux adultes
  nourris et proches (≤ 4,5 blocs) donnent naissance à un petit, dans la limite de 6 Sylvains, puis chaque
  adulte observe un délai de reproduction de 180 s ; le petit grandit en 180 s. Les Ronciers apparaissent
  bien plus souvent la nuit. Les objets au sol tombent au fond de l'eau et restent ramassables. Les
  créatures sont animées en procédural : le Sylvain broute, remue la queue et les oreilles, marche,
  galope et réagit aux coups ; le Roncier respire, balaie la tête, ouvre la mâchoire, hérisse ses épines
  et s'élance (`Creature.attack_anim`, mis à 1 au départ de l'attaque et décroissant à 4/s).
  `CreatureKind::xp_reward()` donne 2 pour un Sylvain et 6 pour un Roncier.
  `CreatureSave` stocke aussi les minuteurs de laine, de repas, de reproduction et de croissance, avec
  valeurs par défaut pour les anciennes sauvegardes. Sauvegarde et chargement de partie dans `save_game`
  (joueur, créatures, coffres et version du générateur).
- `chests` : `Chests` (ensemble de coffres par position), `ChestState` de 27 cases, butin déterministe
  `loot_for_chest(seed, pos)` (table pondérée : planches, bois, bâtons, charbon, minerais bruts, baies,
  viande grillée, pioche en pierre rare), transferts atomiques avec l'inventaire et sauvegarde tolérante
  `ChestSave`.
- `audio.rs` : `AudioDirector` associe les `GameEvent` (pas, saut, atterrissage, minage, casse, pose,
  fabrication, dégâts, ramassage, repas, nourrissage, tonte, naissance, créatures) à des clips WAV intégrés
  dans l'exécutable (`include_bytes!`). Ambiances et musiques jour/nuit se remplacent par fondu enchaîné
  selon l'horloge du monde. Tous les WAV sont générés par `tools/generate_audio.py`.
- `ui` : module `theme` (palette sombre violet/or, logo animé, icônes vectorielles et boutons en pierre),
  `menus` (menu principal avec décor 3D, création de monde avec aperçu animé, chargement animé,
  paramètres, statistiques, mondes avec vignettes procédurales et suppression confirmée, pause et mort)
  et `ingame` (HUD santé, faim, énergie, expérience « EXPÉRIENCE · Niv. N », réticule, barre rapide,
  horloge et aides dont « F5 : caméra » ; curseur de distance 2..=32 avec l'avertissement « Nécessite un
  ordinateur costaud » dès 17 chunks ; établi avec recettes par
  catégorie, navigation vers les recettes de matériaux, origines des ressources et fabrication par lot ;
  coffre compact `chest_window`). Le HUD s'efface quand l'établi, le coffre ou l'écran de mort est ouvert.
  Le HUD debug (`debug_overlay`, `DebugInfo`) s'affiche avec F3 en police monospace au-dessus de la barre
  rapide : FPS et temps de trame, chunks et streaming, triangles et appels de dessin, temps de
  simulation/streaming/maillage/envoi GPU, position, chunk, biome, graine et version du générateur. Le
  formatage est testé et remplace les valeurs non finies par zéro.
- `app` : écrans `MainMenu`, `Worlds`, `NewWorld`, `Settings`, `Statistics`, `Playing` et paramètres en jeu
  ouverts par-dessus la pause ; application des réglages à chaud (audio, VSync, rayon de streaming) et
  enregistrement de la configuration ; sauvegarde unique à la sortie. En jeu, F5 cycle les modes de
  caméra (toast et changement immédiat), la première personne masque le modèle du joueur, l'eau est
  simulée toutes les 0,15 s (budget 512 mises à jour), l'XP est attribuée à la casse des minerais et à la
  mort des créatures. `Session` porte les coffres ouverts et la version du
  générateur ; `StreamingRuntime` possède le pool de threads, les budgets par trame et le repli synchrone.
  La touche F3 (`GameApp::show_debug`) est active en jeu, en pause et pendant le chargement, mais pas dans
  les menus. `loading_step` et `update_session` mesurent le streaming, le maillage CPU et l'envoi GPU pour
  `FrameMetrics`.

## Préparation de l'évolution

- **Multijoueur** : le monde est une fonction pure de la graine + un journal de modifications ; la
  sauvegarde sépare déjà métadonnées, blocs et joueur. Un serveur autoritaire pourra diffuser les
  modifications de blocs et l'état des entités.
- **Eau et métaux** : l'eau qui coule est en place depuis la v0.4.0 (file de mises à jour par bloc,
  simulation cellulaire) ; les minerais donnent encore des objets bruts et les recettes de fusion
  restent à venir. La simulation peut recevoir de nouvelles règles dans `world/water.rs` sans toucher au
  rendu.
- **Génération étendue** : le générateur versionné isole climat, grottes, minerais et structures ; de
  nouveaux peuplements ou biomes suivront le même modèle sans état et déterministe.
- **Streaming** : le pool de threads et les budgets par trame sont en place ; un cache de hauteurs par
  worker ou un maillage hors thread principal pourront s'ajouter sans changer l'API du monde.
- **Audio** : le module `engine::audio` est en place ; de nouveaux sons s'ajoutent par clips WAV et
  événements de jeu, sans couplage avec le rendu.
- **Sauvegardes** : le format reste additif (`serde(default)`, champs optionnels) pour continuer à lire
  les parties des versions précédentes après chaque ajout.
