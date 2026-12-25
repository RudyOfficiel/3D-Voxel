# Astral & Astralith

**Astral** est un moteur de jeu voxel modulaire écrit en Rust (wgpu + winit + glam), développé pour
les mondes ouverts et les environnements destructibles. **Astralith** est le premier jeu construit sur ce
moteur : un jeu d'exploration, de survie et de construction en 3D, jouable à la troisième personne.

Le projet est un prototype jeune mais réel : monde procédural par biomes (forêt, clairière, collines,
montagnes, désert), plages, mer, rivières et lacs, eau transparente et nage, grottes 3D et minerais,
structures (ruines, camps, villages) avec coffres et butin, génération asynchrone sur threads, chunks
16×16×16, caméra à trois modes (troisième personne, première personne, caméra inversée avec F5),
personnage et créatures animés, minage et construction de blocs, eau qui coule, expérience (XP) avec
barre au HUD, inventaire, artisanat, créatures, élevage, survie (faim, énergie, nourriture), cycle
jour/nuit, audio, interface refondue (menu animé, création de monde configurable, chargement animé,
établi avec recettes des matériaux, statistiques), distance de rendu jusqu'à 32 chunks, sauvegarde, HUD
debug (F3).

> État : `v0.4.1` — « Le moteur devient Astral ». Le moteur s'appelle désormais **Astral** (anciennement Aube Engine). Voir les [Releases](https://github.com/RudyOfficiel/3D-Voxel/releases) pour l'exécutable Windows et [docs/ROADMAP.md](docs/ROADMAP.md) pour la suite. Astralith est un jeu d'exploration, de survie et de construction, pas un jeu de rôle.

## Prérequis (Windows)

1. **Rust** (stable) via [rustup.rs](https://rustup.rs). Cible par défaut : `x86_64-pc-windows-msvc`.
2. **Visual Studio Build Tools** avec la charge de travail « Développement Desktop en C++ » (l'éditeur de
   liens MSVC est requis par Rust sous Windows).
3. **Git** (et Git LFS si vous ajoutez plus tard de gros assets : voir `.gitattributes`).
4. **VS Code** avec les extensions `rust-analyzer` et `CodeLLDB` (fichiers de configuration fournis dans
   `.vscode/`).

Vérification rapide dans un terminal :

```powershell
rustc --version
cargo --version
git --version
```

## Télécharger le jeu (Windows, sans Rust)

Une version compilée est publiée dans les [Releases GitHub](https://github.com/RudyOfficiel/3D-Voxel/releases) :
téléchargez `astralith.exe` et lancez-le. Rust n'est pas nécessaire. L'exécutable Windows est compilé
sans fenêtre de console : le jeu s'ouvre directement, sans terminal noir.

Windows peut afficher un avertissement SmartScreen, car l'exécutable n'est pas signé : cliquez sur
« Informations complémentaires », puis sur « Exécuter quand même ».

La compilation Windows est automatique avec GitHub Actions (`.github/workflows/windows-release.yml`) :
chaque envoi sur `main` lance les tests et la compilation ; chaque étiquette `v*` publiée crée une release
avec l'exécutable.

## Lancer le jeu

```powershell
cargo run --release -p aube-game
```

Le premier lancement compile les dépendances (plusieurs minutes). Les suivants sont immédiats.
Le binaire produit se trouve dans `target\release\astralith.exe`.

Options de ligne de commande :

```powershell
astralith.exe --help
astralith.exe --version
astralith.exe --world "Ma forêt" --seed 12345   # crée/charge un monde nommé avec une graine précise
astralith.exe --saves-dir D:\Astralith\saves     # dossier des sauvegardes (défaut : saves)
astralith.exe --config D:\Astralith\astral_config.toml
```

L'exécutable de release Windows est compilé sans console : `--help` et `--version` affichent leur texte dans
le terminal qui lance le jeu (cmd ou PowerShell). Un double-clic n'ouvre que la fenêtre du jeu.

## Commandes

| Action | Commande |
| --- | --- |
| Se déplacer | `Z Q S D` (AZERTY) ou `W A S D` (QWERTY) / flèches |
| Regarder autour du personnage | Souris |
| Changer de caméra : troisième personne, première personne, caméra inversée | `F5` |
| Zoomer / dézoomer la caméra | Molette |
| Courir | `Maj` |
| Sauter | `Espace` (maintenir dans l'eau pour remonter) |
| Casser un bloc / attaquer | Clic gauche (maintenir pour miner) |
| Poser, manger, nourrir ou tondre | Clic droit (selon l'objet sélectionné et la cible) |
| Ouvrir un coffre | Clic droit sur le coffre |
| Choisir un emplacement | `1` à `9` |
| Inventaire et artisanat | `E` |
| Pause / menu | `Échap` |
| Plein écran | `F11` |
| Statistiques de debug | `F3` |

L'artisanat avancé (outils, viande cuite) demande de se trouver près d'un **établi** posé dans le monde.

## Interface

- **Menu principal** : décor 3D au crépuscule, logo animé, boutons en pierre et accès aux mondes, à la
  création de monde, aux paramètres et à la sortie.
- **Création de monde** : nom, graine (ou tirage aléatoire), heure de départ, durée du jour et distance de
  rendu, avec un aperçu animé (château, relief, heure). Les réglages sont enregistrés dans la configuration.
- **Chargement** : écran animé (gemme, cubes en orbite, paysage voxel, conseils) et progression réelle du
  streaming et du maillage.
- **Établi et inventaire** : recettes classées par catégorie, consultation de la recette de chaque
  matériau (fil d'Ariane et retour), chaîne de fabrication, origine des ressources et fabrication par lot
  (`Fabriquer` / `Max`).
- **Autres écrans** : listes des mondes et statistiques avec défilement, coffre compact, pause et mort
  harmonisés. Le HUD s'efface quand l'établi, le coffre ou l'écran de mort est ouvert.
- **Thème** : cartes sombres, accents violet et or, icônes vectorielles et transitions animées.

## Monde et exploration

- **Biomes** : forêt, clairière, collines, montagnes et désert, avec plages, mer, rivières et lacs. Le
  climat (température, humidité, relief) mélange les biomes et leurs hauteurs par transitions douces. Le
  point de départ est toujours une clairière protégée, émergée et sans arbre.
- **Eau et nage** : l'eau **coule** depuis les sources avec une physique proche de Minecraft. Une source
  se propage jusqu'à 7 blocs, avec des niveaux de courant de plus en plus bas, et tombe dans les trous
  (blocs de chute). Casser un bloc voisin ouvre le passage à l'eau ; quand l'alimentation est coupée, les
  écoulements refluent et disparaissent. La surface de l'eau ondule à l'écran. L'eau ne bloque pas les
  déplacements. Dans l'eau, la vitesse et la gravité baissent, la course est désactivée et `Espace` fait
  remonter ; près d'une berge, `Espace` aide à sortir sur la terre ferme. La nage consomme un peu
  d'énergie. Il n'y a ni noyade ni jauge d'oxygène en v0.4.1. Poser un bloc solide dans une case d'eau
  remplace l'eau ; les blocs d'écoulement ne sont pas posables. Les créatures évitent l'eau ou flottent
  pour regagner la terre, et les objets tombés au fond restent ramassables.
- **Grottes et minerais** : des galeries et des salles se creusent entre `y = 2` et la surface moins six
  blocs (toit renforcé sous l'eau et près des côtes). Quatre minerais apparaissent en filons de 3 à 8 blocs
  dans la pierre : charbon (`y 6..35`), fer (`y 4..30`), cuivre (`y 8..32`) et or (`y 2..14`, rare). Les
  minerais donnent des objets bruts (charbon, fer brut, cuivre brut, or brut) ; la pioche accélère le
  minage. Il n'y a pas encore de fusion ni d'outils en métal.
- **Structures et coffres** : chaque région de 8×8 chunks peut contenir une ruine, un camp ou un village,
  jamais dans l'eau, jamais à moins de 24 blocs du spawn. Les ruines et les camps ont un coffre, les
  villages un ou deux. Un coffre a 27 cases ; un clic droit l'ouvre, `Échap` le ferme, un clic déplace une
  pile et « Tout prendre » vide ce qui tient dans l'inventaire. Le butin est déterministe pour une graine et
  une position données (planches, bois, bâtons, charbon, minerais bruts, baies, viande grillée, et très
  rarement une pioche en pierre). Casser un coffre lâche son contenu et l'objet coffre.
- **Anciens mondes** : les sauvegardes v0.1.x et v0.2.x gardent exactement leur terrain d'origine
  (générateur historique `v1`) ; les nouveaux mondes utilisent le générateur `v2`.

## Survie et créatures

- **Faim et énergie** : la faim baisse avec le temps, plus vite en courant. L'énergie sert à courir et
  remonte au repos. À faim nulle, la santé baisse ; elle remonte si la faim est suffisamment haute.
- **Nourriture** : baies (+12 faim, parfois lâchées quand on casse des feuilles), viande crue (+18 faim,
  lâchée par les Ronciers) et viande cuite (+40 faim, recette à l'établi : 1 viande crue). Clic droit avec
  l'aliment sélectionné pour manger ; le repas est refusé si la faim est presque pleine.
- **Sylvains** : clic droit sans aliment pour tondre la laine (elle repousse en 2 minutes) ; clic droit avec
  des baies pour nourrir (le Sylvain se calme et devient prêt à l'élevage). Deux adultes nourris et proches
  donnent naissance à un petit, qui grandit en 3 minutes.
- **Ronciers** : hostiles ; ils apparaissent bien plus souvent la nuit.
- **Cycle jour/nuit** : 15 minutes par jour par défaut (réglable dans `astral_config.toml`, section `[world]`).
  L'heure et la période s'affichent dans le HUD ; le ciel, les ambiances et les musiques suivent l'heure.

## Expérience, caméra et animations

- **Expérience (XP)** : miner un minerai rapporte de l'XP (charbon 2, cuivre 3, fer 5, or 8) et tuer une
  créature aussi (Sylvain 2, Roncier 6). La carte de vitalité du HUD affiche une barre
  « EXPÉRIENCE · Niv. N » : il faut 30 XP pour le niveau 2, puis 55, 80, 105, etc. (formule
  `30 + 25 × (niveau − 1)`). L'XP est sauvegardée et conservée à la mort ; elle n'a pas encore d'effet
  sur les statistiques et servira aux futures versions. Astralith n'est pas un RPG : pas de points de
  compétence, pas d'armes ni d'armures.
- **Caméra (F5)** : F5 cycle entre la troisième personne, la première personne (le modèle du joueur est
  masqué) et la caméra inversée, placée devant le joueur et tournée vers lui. La visée et les
  déplacements restent ceux du joueur dans les trois modes ; un toast annonce le mode choisi. F5 n'agit
  qu'en jeu, pas quand un panneau est ouvert.
- **Animations** : le joueur respire, tourne la tête, balance les bras et les jambes en marchant ou en
  courant, nage, saute, plie les jambes à l'atterrissage, se blesse et frappe. Le Sylvain broute, remue
  la queue et les oreilles, marche, galope et réagit aux coups. Le Roncier respire, balaie les environs,
  ouvre la mâchoire, hérisse ses épines, s'élance pour attaquer et réagit aux coups.

## Paramètres et mondes

- **Création de monde** : nom, graine, heure de départ, durée du jour et distance de rendu ; la graine
  peut être tirée au hasard et un aperçu animé montre le monde avant sa création.
- **Paramètres** (depuis le menu principal ou le menu pause) : distance de rendu (2 à 32 chunks), VSync,
  champ de vision, volumes général/musique/effets/ambiances avec coupure, sensibilité de la souris. À
  partir de 17 chunks, l'avertissement « Nécessite un ordinateur costaud » s'affiche sous le curseur.
  Les réglages s'appliquent en direct et sont enregistrés dans `astral_config.toml` en quittant l'écran ou
  le jeu.
- **Mondes** (menu principal) : liste des sauvegardes avec une vignette procédurale (ciel selon l'heure,
  collines et sapins issus de la graine), la graine, le nombre de blocs modifiés et l'heure du monde.
  « Jouer » charge le monde ; « Supprimer » demande une confirmation avant d'effacer le dossier.
- **Génération asynchrone** : le chargement initial et le streaming autour du joueur utilisent un pool de
  threads (4 workers au plus, `min(processeurs, 4)`), avec des budgets par trame et un repli synchrone si
  le pool ne peut pas être créé. Les chunks restent appliqués sur le thread principal ; aucun résultat
  obsolète n'est appliqué.

## Structure du dépôt

```
astral-engine/
├── engine/          Astral (bibliothèque `astral-engine`)
│   └── src/
│       ├── audio/     moteur audio (rodio, WAV, volumes, fondus, boucles)
│       ├── core/      erreurs, temps, entrées, configuration, aléatoire, statistiques de trame
│       ├── renderer/  wgpu, pipelines jour/nuit et eau, atlas, maillages, egui
│       ├── voxel/     blocs (eau et courants, minerais, grès, coffre), chunks 16³, maillage opaque et eau
│       ├── world/     génération versionnée (legacy, climat, grottes, structures), streaming, eau qui coule, jour/nuit
│       ├── camera/    caméra à trois modes (troisième personne, première personne, caméra inversée)
│       ├── physics/   collisions AABB voxel, gravité, raycast DDA
│       └── save/      sauvegarde atomique, CRC32, copie de secours, suppression sûre
├── game/            Astralith (binaire `astralith`)
│   └── src/
│       ├── audio.rs     sons du jeu, événements, ambiances et musiques jour/nuit
│       ├── survival.rs  faim, énergie, famine, récolte de baies, nage
│       ├── progression.rs  expérience (XP), niveaux déduits, barre d'expérience
│       ├── player/      contrôleur, nage, modèle voxel animé, sauvegarde
│       ├── inventory/   objets (dont nourriture, minerais bruts, coffre), piles, inventaire
│       ├── crafting/    recettes et fabrication
│       ├── chests.rs    coffres de 27 cases, butin déterministe, sauvegarde
│       ├── gameplay/    créatures, élevage, tonte, interactions, objets au sol, sauvegarde
│       ├── app/         application, session, runtime de streaming asynchrone
│       └── ui/          thème, menu, création de monde, chargement, HUD, établi, coffre et autres écrans (egui)
├── assets/          sons et musiques WAV générés (tools/generate_audio.py), autres ressources
├── tools/           generate_audio.py (synthèse procédurale des sons et musiques)
├── docs/            VISION.md, ARCHITECTURE.md, ROADMAP.md, PLAN_V0.3.md, PLAN_V0.4.md
└── screenshots/     captures d'écran (non versionnées)
```

## Tests

```powershell
cargo test --workspace --features astral-engine/noop --locked
# Validation des shaders WGSL et des pipelines sans carte graphique (backend wgpu « noop ») :
cargo test -p astral-engine --features noop --locked
```

Les tests couvrent la logique indépendante du GPU : chunks et maillage (opaque et eau, surface
abaissée selon le niveau d'écoulement), génération v2 (climat, biomes, spawn protégé, eau, grottes,
minerais, structures et frontières), générateur v1 figé, streaming asynchrone (déterminisme, epochs,
threads), physique et nage, raycast, caméra et ses trois modes (F5, anti-collision de la caméra
inversée), eau qui coule (propagation sur 7 blocs, chute, reflux, file de mises à jour du monde),
expérience (courbe, plafond, XP des minerais, sauvegarde additive, gain en minant et en tuant),
animations procédurales du joueur, du Sylvain et du Roncier, inventaire, artisanat, coffres et butin,
audio (volumes, fondus, clips WAV), cycle jour/nuit et ciel, survie, nourriture, élevage et tonte des
Sylvains, apparition nocturne des Ronciers, paramètres (distance 2 à 32, avertissement), configuration
(nouveau nom `astral_config.toml` et reprise de l'ancien `aube_config.toml`), suppression
des mondes, sauvegarde et compatibilité des parties v0.1.x à v0.4.0, interface (thème, menu, création
de monde, chargement, établi, coffre, mort, barre d'expérience), progression du chargement et
fabrication par lot, statistiques de rendu `RenderStats`, `FrameMetrics` et formatage du HUD F3. Le test
`noop` valide en plus les shaders WGSL, les pipelines (y compris l'eau) et les groupes de liaisons via le
backend sans GPU de wgpu.

### Vérifications réellement effectuées

Dernière exécution dans l'environnement de développement (conteneur Linux) :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | OK |
| `cargo test --workspace --features astral-engine/noop --locked` | 162 tests moteur + 2 tests noop + 156 tests jeu : **320 réussis, 0 échec** |
| `cargo check --workspace --locked` (Linux) | OK |
| `cargo clippy --workspace --all-targets --features astral-engine/noop --locked` | 0 erreur ; 7/9 avertissements moteur et 8/9 jeu selon les cibles |
| `cargo build --release -p aube-game --locked` | binaire `target/release/astralith` produit (Linux, 25 234 752 octets) |
| `./target/release/astralith --version` | `astralith 0.4.1` |

### Mesures de la génération asynchrone (étape E)

Mesures réelles en release sous Xvfb (rendu logiciel, Vulkan lavapipe), avec 4 workers, comparées au
streaming synchrone :

| Scénario | Synchrone | Asynchrone (4 workers) |
| --- | --- | --- |
| Chargement initial, rayon 4 (148 chunks) | médiane 60,8–63,5 ms | médiane 39,1–41,2 ms |
| Chargement initial, rayon 8 (549 chunks) | médiane 200–233 ms | médiane 125–155 ms |
| Déplacement, 120 trames | moyenne 0,54–1,37 ms, max 5,5 ms | moyenne 0,017–0,035 ms, max 0,52 ms |

Aucun chunk manquant dans le rayon courant. Le HUD F3 affiche en direct les compteurs de rendu, de
streaming et les temps de trame.

### Contrôle headless

Les vérifications ci-dessous datent de la v0.3.1. Les nouveautés de la v0.4 (barre d'expérience, modes de
caméra F5, animations, eau qui coule et son rendu ondulé) sont couvertes par les tests unitaires et les
validations de shaders, mais n'ont pas été regardées à l'écran dans cet environnement.

**Vérifié sous Xvfb avec rendu logiciel (Mesa lavapipe, Vulkan)** : lancement de l'exécutable release,
menu principal, création de monde, écran de chargement, écran des mondes (vignettes, défilement,
confirmation de suppression), paramètres et statistiques en 1280×720 et 960×540 ; chargement d'un monde
(HUD santé/faim/énergie, horloge et créatures), HUD masqué quand l'établi, le coffre ou l'écran de mort
est ouvert, établi et navigation vers les recettes de matériaux, coffre, pause, mort et réapparition,
sauvegarde automatique ; HUD F3 en chargement et en jeu ; monde avec biomes, eau et nage, grottes et
minerais, structures et coffres ouverts, sauvegarde et rechargement.
**Non vérifié dans cet environnement** : une vraie carte graphique, un poste Windows physique
(l'exécutable Windows est compilé et testé par GitHub Actions, mais il n'est pas lancé ici), une sortie
audio réelle (aucun périphérique audio dans le conteneur : le jeu tourne en mode silencieux) et les
entrées clavier simulées sous Xvfb (les tests headless utilisent la souris ; les raccourcis sont couverts
par les tests unitaires).

## Données locales

- `astral_config.toml` : configuration complète, écrite au premier lancement puis relue à chaque démarrage.
  Sections `[window]` (titre, taille), `[graphics]` (VSync, distance de rendu 2 à 32, champ de vision),
  `[audio]` (volumes et coupures), `[world]` (durée du jour, heure de départ) et `[controls]` (sensibilité
  souris). Les sections absentes des anciens fichiers v0.1 prennent les valeurs par défaut. Format
  inchangé en v0.4.1 ; une distance enregistrée au-delà de 32 est ramenée à 32. Au premier lancement
  de la v0.4.1, un ancien `aube_config.toml` est repris automatiquement et copié dans
  `astral_config.toml` ; l'ancien fichier est conservé sans être modifié.
- `saves\<monde>\` : `world.json` (métadonnées, empreinte CRC, heure du monde `time_of_day` optionnelle et
  `generator_version` optionnelle, 1 par défaut pour les anciens mondes), `blocks.bin` (blocs modifiés,
  identifiants `u16` 0 à 24, dont les courants d'eau 17 à 24), `player.json` (position, inventaire,
  santé, faim, énergie, expérience, créatures et coffres). Les écritures sont atomiques et une copie
  `.bak` est conservée. Les sauvegardes v0.1.x à v0.3.x restent lisibles : les champs ajoutés prennent
  des valeurs par défaut (faim et énergie pleines, heure de départ par défaut, Sylvains adultes avec
  leur laine, coffres vides, expérience à 0) et les anciens mondes conservent leur terrain d'origine.
- La suppression d'un monde depuis le menu des mondes refuse les noms dangereux, les liens symboliques et
  les dossiers qui ne contiennent pas de `world.json`.

## Documentation

- [Vision du jeu](docs/VISION.md)
- [Architecture technique](docs/ARCHITECTURE.md)
- [Feuille de route](docs/ROADMAP.md)
- [Plan détaillé de la v0.3.0](docs/PLAN_V0.3.md)
- [Plan détaillé de la v0.4.0](docs/PLAN_V0.4.md)
