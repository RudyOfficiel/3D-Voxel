# Plan détaillé — v0.4.0 « Expérience, caméra, animations et eau vivante »

Ce plan couvre la section « v0.4.0 » de [la feuille de route](ROADMAP.md). Astralith reste un jeu
d'exploration, de survie et de construction : **ce n'est pas un RPG**. Il n'y a ni armes, ni armures, ni
compétences, ni points de compétence, ni donjons, ni boss. La v0.4 ajoute une expérience (XP) sans effet
de gameplay pour l'instant, une caméra à trois modes, une plus grande distance de rendu, des animations
pour le joueur et toutes les créatures, et une eau qui coule.

## 1. Objectif et périmètre

### À livrer

- [x] Expérience (XP) gagnée en minant des minerais et en tuant des animaux ou des monstres, avec une
  barre d'expérience au HUD. L'XP est sauvegardée et servira dans les versions futures.
- [x] Distance de rendu jusqu'à 32 chunks, avec l'avertissement « Nécessite un ordinateur costaud »
  affiché dans les réglages pour les grandes distances.
- [x] Touche F5 : cycle entre la troisième personne, la première personne et la caméra inversée (placée
  devant le joueur et tournée vers lui).
- [x] Animations nombreuses pour le joueur, le Sylvain et le Roncier.
- [x] Eau qui coule : propagation depuis les sources, chutes, niveaux de courant et reflux, avec une
  physique proche de celle de Minecraft.

### Hors périmètre de la v0.4.0

- RPG sous toutes ses formes : armes, armures, durabilité, compétences, points de compétence, classes,
  quêtes, donjons, boss, nouveaux monstres, nouveaux blocs de donjon, fonte des minerais.
- Effets de l'expérience sur les statistiques : l'XP crée des niveaux et remplit une barre, mais ne
  change ni les dégâts, ni la santé, ni la vitesse, ni le minage. Les usages viendront plus tard.
- Noyade, jauge d'oxygène, courant qui pousse le joueur : la nage reste celle de la v0.3.
- Génération modifiée : les rivières, lacs et mers procéduraux restent générés comme en v0.3 (blocs
  sources). Le générateur v2 garde exactement son terrain.
- Multijoueur, agriculture, pêche, montures, refonte graphique lourde.

### Principes

- Garder `engine/` générique (blocs, simulation d'eau, caméra, configuration, rendu) et `game/`
  responsable du contenu (expérience, créatures, interface, session).
- Aucune nouvelle dépendance Cargo.
- Sauvegardes additives uniquement : les anciennes parties restent lisibles.
- Les tests existants restent verts ; le nombre d'avertissements Clippy ne doit pas augmenter.

## 2. Décisions structurantes

### 2.1 Expérience

- Nouveau module `game/src/progression.rs` avec `Experience { xp: u64 }`.
- L'expérience totale est la seule donnée sauvegardée. Le niveau est déduit : niveau 1 au départ, puis
  `xp_to_next(level) = 30 + 25 × (level − 1)` pour passer au niveau suivant (30, 55, 80, 105, …).
- `MAX_XP = 1_000_000_000` borne les sauvegardes altérées ; `sanitized()` applique cette borne.
- `PlayerSave.experience` est ajouté avec `#[serde(default)]` : une ancienne sauvegarde sans ce champ
  repart avec 0 XP (niveau 1).
- L'XP est conservée à la mort et à la réapparition. La création d'un monde donne 0 XP.
- Aucun effet de gameplay : pas de points, pas de compétences, pas de bonus de statistiques.

### 2.2 Barre d'expérience

- Le HUD ajoute une quatrième ligne dans la carte de vitalité : `EXPÉRIENCE · Niv. N`, avec une barre
  verte remplie selon `xp dans le niveau / xp nécessaire pour le niveau suivant`.
- Un gain qui fait passer un ou plusieurs niveaux affiche un toast « Niveau N ! » et met la barre à jour.
- La barre est visible en jeu uniquement, comme les barres de santé, faim et énergie.

### 2.3 Distance de rendu jusqu'à 32 chunks

- Constantes dans `engine/src/core/config.rs` : `MIN_RENDER_DISTANCE = 2`,
  `MAX_RENDER_DISTANCE = 32`, `RENDER_DISTANCE_WARNING_FROM = 17`,
  `RENDER_DISTANCE_WARNING = "Nécessite un ordinateur costaud"`.
- `render_distance_warning(distance)` renvoie l'avertissement à partir de 17 chunks, `None` en dessous.
- La configuration, la création de monde et l'écran des paramètres acceptent `2..=32` chunks. Valeur par
  défaut inchangée : 6 chunks.
- L'avertissement s'affiche sous le curseur des paramètres et dans la création de monde dès que la
  distance atteint 17 chunks ; le texte d'aide de la création de monde reprend ce message.
- Le plan lointain de la caméra de jeu couvre la distance choisie :
  `far = max(rayon × 32 + 64, 400)`, pour ne pas couper les chunks lointains.

### 2.4 Caméra : F5, trois modes

- `CameraMode { ThirdPerson, FirstPerson, FrontView }` et `CameraMode::next()` dans
  `engine/src/camera/mod.rs`. Ordre du cycle F5 : troisième personne → première personne → caméra
  inversée → troisième personne.
- F5 n'agit qu'en jeu, quand les entrées ne sont pas verrouillées par un panneau (inventaire, coffre,
  pause, mort). Un toast annonce le mode : « Caméra : troisième personne », « Caméra : première
  personne », « Caméra : caméra inversée ».
- `ThirdPersonCamera::update_for(mode, dt, anchor, world)` calcule la pose :
  - **Troisième personne** : comportement v0.3 (orbite, zoom, anti-collision).
  - **Première personne** : œil à l'ancre du joueur, visée vers l'avant ; le modèle du joueur n'est pas
    dessiné pour ne pas masquer la vue.
  - **Caméra inversée** : œil placé devant le joueur (`ancre + visée × distance`), avec la même
    anti-collision murale, et point visé sur le joueur. La visée du joueur reste la direction de lacet et
    de tangage : on voit son personnage de face.
- La molette règle la distance en troisième personne et en caméra inversée.

### 2.5 Animations

- **Joueur** (`game/src/player/model.rs`) : respiration au repos, regards de tête, balancement des bras
  à la marche et à la course, jambes et bras pendant le saut et la chute, mouvement de nage, coup de
  bras à l'attaque, flexion à l'atterrissage, réaction de blessure, inclinaison de la tête selon le
  tangage.
- **Sylvain** (`game/src/gameplay/model.rs`) : paisible au repos, tête qui broute et regarde, queue et
  oreilles qui bougent, démarche et galop, saut, blessure.
- **Roncier** : respiration, tête qui balaie les environs, mâchoire, bras qui frappe, épines dorsales qui
  s'écartent, blessure, élan d'attaque. `Creature.attack_anim` est mis à 1 au moment où l'attaque
  hostile part et redescend à 4/s.
- Toutes les animations sont procédurales (aucun fichier d'animation externe) et restent bornées.

### 2.6 Eau qui coule

- Nouveaux identifiants de blocs : `WaterFalling = 17` et `WaterFlow1..=WaterFlow7 = 18..=24`. L'eau
  source existante (`Water = 10`) est conservée.
- Tous ces blocs sont des liquides transparents, non solides, non posables dans l'inventaire et
  incassables (temps de minage infini, aucun objet lâché).
- Simulation cellulaire dans `engine/src/world/water.rs` (`desired_block`) :
  - une source reste une source ;
  - l'air sous de l'eau devient `WaterFalling` (chute verticale) ;
  - une source se propage horizontalement en `WaterFlow1` ;
  - un écoulement de niveau `n` se propage au niveau `n + 1` jusqu'à 7 blocs, uniquement s'il est
    soutenu (bloc solide ou source d'eau directement en dessous) ;
  - les écoulements qui reçoivent plusieurs voisins prennent le niveau le plus fort (le plus petit) ;
  - quand l'alimentation est coupée, les écoulements refluent et finissent en air ;
  - les blocs solides ne sont jamais remplacés.
- `World::set_block` marque le bloc modifié et ses six voisins dans une file `water_queue` ; les blocs
  générés ne sont pas recalculés tant que le joueur ne touche rien à côté. `World::tick_water(budget)`
  traite la file par lots.
- En jeu, la session appelle `tick_water` toutes les 0,15 s avec un budget de 512 mises à jour tant que
  la partie est en cours.
- Rendu : la hauteur de surface baisse avec le niveau d'écoulement (source 7/8 de bloc, niveau `n` à
  `7/8 − 0,105 × n`, chute pleine hauteur), et le shader de l'eau anime des ondulations avec le temps
  de la trame (`CameraFrame.time`, transmis dans `fog_params.z`).
- La nage et les créatures dans l'eau utilisent toujours `is_water`, qui reconnaît tous les nouveaux
  blocs.

### 2.7 Version et compatibilité

- Version du workspace, de `Cargo.lock`, de `--version` et de la release : **0.4.0**.
- `blocks.bin` reste au format inchangé (identifiants `u16`) : les nouveaux identifiants 17 à 24 sont
  relus sans migration. Les anciens mondes n'ont simplement pas de blocs d'écoulement au départ.
- `player.json` gagne `experience` ; absent, il vaut `{ xp: 0 }`.
- `astral_config.toml` (anciennement `aube_config.toml`, repris automatiquement en v0.4.1) garde son format ; une distance de rendu enregistrée au-delà de 32 est ramenée à 32
  et les anciennes valeurs (≤ 16) restent valides.

## 3. Conception par domaine

### 3.1 Expérience (jeu)

- `Experience::level()` et `Experience::progress()` déduisent le niveau de l'XP totale, sans boucle
  infinie grâce au plafond `MAX_XP`.
- `Experience::add_xp(amount)` ajoute l'XP (saturée et plafonnée) et renvoie le nombre de niveaux gagnés.
- `mining_xp(Block)` : charbon 2, cuivre 3, fer 5, or 8, tout autre bloc 0.
- `CreatureKind::xp_reward()` : Sylvain 2, Roncier 6.
- `Player` gagne `experience: Experience` et `add_xp(amount) -> u32` ; `PlayerSave` enregistre
  `experience`.
- La session (`game/src/app/session.rs`) attribue l'XP :
  - à la cassure effective d'un minerai dans `handle_interactions` ;
  - au coup qui tue une créature, dans l'attaque au corps à corps.
  Chaque gain passe par `award_xp(session, montant, annonce)` : toast, éventuel toast de niveau, et
  mise à jour du HUD. Les toasts de butin existants sont conservés.

### 3.2 HUD et menus (jeu)

- `game/src/ui/ingame.rs` : la carte de vitalité passe de 116 à 149 pixels de haut et affiche la ligne
  d'expérience sous l'énergie ; le texte d'aide en bas ajoute « F5 : caméra ».
- `game/src/ui/menus.rs` : curseur de distance `MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE` dans la
  création de monde et les paramètres ; message d'avertissement sous le curseur dès 17 chunks ; aide
  « Changer de caméra — F5 » dans la liste des commandes.
- `game/src/ui/mod.rs` : les naissances de monde et la configuration bornent la distance avec les
  constantes du moteur (2 à 32).
- `game/src/main.rs` : l'aide `--help` mentionne F5.

### 3.3 Caméra et rendu (moteur et jeu)

- `ThirdPersonCamera::update_for` réutilise le calcul de troisième personne et ajoute les deux autres
  modes ; `pose.forward` reste toujours la visée du joueur.
- `CameraFrame` gagne `time: f32` ; le shader `scene.wgsl` transmet la position du monde à la passe
  d'eau et anime les ondulations avec `camera.fog_params.z`.
- `game/src/app/mod.rs` : la pose de chargement utilise `update_for`, le modèle du joueur est omis en
  première personne, et `camera_for_view_distance` étend le plan lointain selon le rayon de chunks.
- `game/src/world/mod.rs` et `game/src/core/config.rs` bornent le rayon de chunks à 2..=32.

### 3.4 Simulation de l'eau (moteur)

- `Block` (moteur) : nouveaux variants, `WATER_MAX_FLOW = 7`, `water_flow(level)`,
  `flow_level(id)`, `is_water_falling(id)`, `water_surface_height(id)` ; `is_water_id`, `is_liquid`,
  `is_solid_id`, `is_opaque_id`, `texture_for`, `display_name` et `is_breakable` mis à jour.
- `mesher` : la face supérieure de l'eau utilise `water_surface_height` du bloc courant.
- `World` : champs `water_queue` / `water_queued`, `mark_water_dirty`, `pending_water_updates` et
  `tick_water`.
- `world/water.rs` : fonction pure `desired_block(world, pos, current)` et aide `can_spread_from` ;
  aucune dépendance au générateur ni au jeu.

### 3.5 Animations (jeu)

- `player/model.rs` : `build_player_mesh` calcule toutes les poses à partir de l'état du joueur
  (`move_amount`, `on_ground`, `in_water`, `attack_anim`, `land_anim`, `hurt_flash`, `head_pitch`) et
  du temps.
- `gameplay/model.rs` : `build_creature_mesh` anime le Sylvain et le Roncier à partir de l'état de la
  créature (`move_amount`, `walk_phase`, `on_ground`, `hurt_flash`, `attack_anim`, `grazing`, etc.) et
  du temps.
- `gameplay/creature.rs` : `attack_anim` initialisé à 0, mis à 1 quand une attaque hostile part,
  décroît à 4/s dans la mise à jour.

## 4. Fichiers touchés et nouveaux fichiers

### Moteur (`engine/`)

| Fichier | Changement |
| --- | --- |
| `engine/src/voxel/block.rs` | Blocs d'eau qui coule 17 à 24, aides de niveau et de hauteur de surface, tests de comportement. |
| `engine/src/voxel/mesher.rs` | Hauteur de surface de l'eau selon le niveau, testé. |
| `engine/src/world/water.rs` | **Nouveau.** Règles de propagation, de chute et de reflux ; tests sur un monde borné. |
| `engine/src/world/mod.rs` | File d'eau, `tick_water`, rayon de chunks 2..=32, tests d'écoulement dans le monde. |
| `engine/src/core/config.rs` | Limites 2..=32, seuil et texte d'avertissement, tests. |
| `engine/src/camera/mod.rs` | `CameraMode`, `CameraMode::next`, `update_for`, tests des trois modes et de l'anti-collision. |
| `engine/src/renderer/mod.rs` | `CameraFrame.time`, documentation du shader d'eau. |
| `engine/src/renderer/shaders/scene.wgsl` | Position du monde en sortie de vertex et ondulations animées de l'eau. |

### Jeu (`game/`)

| Fichier | Changement |
| --- | --- |
| `game/src/progression.rs` | **Nouveau.** `Experience`, courbe de niveaux, plafond, XP des minerais, tests. |
| `game/src/main.rs` | Module `progression`, aide F5. |
| `game/src/player/mod.rs` | `experience`, `head_pitch`, `land_anim`, `add_xp`, sauvegarde additive, tests. |
| `game/src/player/model.rs` | Animations complètes du personnage et test de différences de maillage. |
| `game/src/gameplay/creature.rs` | `xp_reward`, `attack_anim` (départ et décroissance), tests. |
| `game/src/gameplay/model.rs` | Animations du Sylvain et du Roncier, tests mis à jour. |
| `game/src/app/session.rs` | F5, tick d'eau périodique, attribution de l'XP, toasts et tests. |
| `game/src/app/mod.rs` | Pose de chargement via `update_for`, joueur masqué en première personne, plan lointain selon la distance, `time`. |
| `game/src/ui/mod.rs` | Bornes de distance 2..=32. |
| `game/src/ui/menus.rs` | Curseur 2..=32 et avertissement « Nécessite un ordinateur costaud », aide F5. |
| `game/src/ui/ingame.rs` | Barre d'expérience dans la carte de vitalité, aide F5. |
| `game/src/inventory/mod.rs` | Les blocs d'eau qui coule ne sont pas posables. |
| `game/src/audio.rs` | Les pas sur les nouveaux blocs d'eau utilisent le son par défaut. |
| `game/src/ui/tests.rs` | Borne 32, absence d'avertissement à 16, présence à 32. |

### Documentation, version et release

| Fichier | Changement |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Version 0.4.0. |
| `docs/ROADMAP.md` | Section v0.4 sans RPG, cases cochées. |
| `docs/PLAN_V0.4.md` | Ce document (remplace l'ancien plan RPG). |
| `docs/ARCHITECTURE.md` | Expérience, caméra à trois modes, eau dynamique, animations, formats. |
| `docs/VISION.md` | v0.4 et éléments futurs sans RPG. |
| `README.md` | Fonctionnalités, commandes, eau, paramètres, sauvegardes, tests. |
| `.github/workflows/windows-release.yml` | Notes de release v0.4.0 et commande F5. |

## 5. Validation

- `cargo fmt --all -- --check`
- `cargo test --workspace --features astral-engine/noop --locked`
- `cargo check --workspace --locked` et `cargo clippy --workspace --all-targets --features astral-engine/noop --locked`
- `cargo build --release -p aube-game --locked` puis `astralith --version` doit afficher `0.4.0`.

Tests ajoutés ou adaptés :

- Moteur : variantes d'eau et comportement de bloc, abaissement de la surface, propagation sur 7 blocs,
  chute et étalement, reflux après coupure, blocs solides jamais remplacés, écoulement dans `World`
  après creusement, borne 32 chunks, avertissement, cycle F5 et modes de caméra.
- Jeu : courbe d'XP, niveaux multiples, plafond, XP des minerais, sauvegarde de l'expérience et ancienne
  sauvegarde sans champ, XP en jeu par le minage et par la mort d'un Roncier, F5 réservé au jeu, eau qui
  coule en session, animations du joueur, du Sylvain et du Roncier, bornes d'interface.

## 6. Étapes (terminées)

- [x] Étape A — Expérience : module `progression`, sauvegarde additive, gain au minage et au combat,
  toast de niveau, barre au HUD, tests.
- [x] Étape B — Distance de rendu : constantes et avertissement, curseurs 2..=32, plan lointain adapté,
  tests.
- [x] Étape C — Caméra : `CameraMode`, F5 en jeu, première personne sans modèle, caméra inversée avec
  anti-collision, toasts, tests.
- [x] Étape D — Animations : joueur, Sylvain, Roncier, `attack_anim`, tests de maillage.
- [x] Étape E — Eau : nouveaux blocs, simulation `water_queue`/`tick_water`, rendu et shader, nage et
  créatures compatibles, tests.
- [x] Étape F — Documentation, version 0.4.0 et validations finales.
