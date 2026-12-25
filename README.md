# Aube Engine & Astralith

**Aube Engine** est un moteur de jeu voxel modulaire écrit en Rust (wgpu + winit + glam), développé pour
les mondes ouverts et les environnements destructibles. **Astralith** est le premier jeu construit sur ce
moteur : un jeu d'exploration, de survie et de construction en 3D, jouable à la troisième personne.

Le projet est un prototype jeune mais réel : monde procédural, chunks 16×16×16, caméra troisième personne,
personnage animé, minage et construction de blocs, inventaire, artisanat, créatures, élevage, survie
(faim, énergie, nourriture), cycle jour/nuit, audio, menus de paramètres et de mondes, sauvegarde.

> État : `v0.2.0` — « Fondations de survie ». Voir les [Releases](https://github.com/RudyOfficiel/3D-Voxel/releases) pour l'exécutable Windows et [docs/ROADMAP.md](docs/ROADMAP.md) pour la suite.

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
astralith.exe --config D:\Astralith\aube_config.toml
```

L'exécutable de release Windows est compilé sans console : `--help` et `--version` affichent leur texte dans
le terminal qui lance le jeu (cmd ou PowerShell). Un double-clic n'ouvre que la fenêtre du jeu.

## Commandes

| Action | Commande |
| --- | --- |
| Se déplacer | `Z Q S D` (AZERTY) ou `W A S D` (QWERTY) / flèches |
| Regarder autour du personnage | Souris |
| Zoomer / dézoomer la caméra | Molette |
| Courir | `Maj` |
| Sauter | `Espace` |
| Casser un bloc / attaquer | Clic gauche (maintenir pour miner) |
| Poser, manger, nourrir ou tondre | Clic droit (selon l'objet sélectionné et la cible) |
| Choisir un emplacement | `1` à `9` |
| Inventaire et artisanat | `E` |
| Pause / menu | `Échap` |
| Plein écran | `F11` |
| Statistiques de debug | `F3` |

L'artisanat avancé (outils, viande cuite) demande de se trouver près d'un **établi** posé dans le monde.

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
- **Cycle jour/nuit** : 15 minutes par jour par défaut (réglable dans `aube_config.toml`, section `[world]`).
  L'heure et la période s'affichent dans le HUD ; le ciel, les ambiances et les musiques suivent l'heure.

## Paramètres et mondes

- **Paramètres** (depuis le menu principal ou le menu pause) : distance de rendu (2 à 16 chunks), VSync,
  champ de vision, volumes général/musique/effets/ambiances avec coupure, sensibilité de la souris. Les
  réglages s'appliquent en direct et sont enregistrés dans `aube_config.toml` en quittant l'écran ou le jeu.
- **Mondes** (menu principal) : liste des sauvegardes avec une vignette procédurale (ciel selon l'heure,
  collines et sapins issus de la graine), la graine, le nombre de blocs modifiés et l'heure du monde.
  « Jouer » charge le monde ; « Supprimer » demande une confirmation avant d'effacer le dossier.

## Structure du dépôt

```
aube-engine/
├── engine/          Aube Engine (bibliothèque `aube-engine`)
│   └── src/
│       ├── audio/     moteur audio (rodio, WAV, volumes, fondus, boucles)
│       ├── core/      erreurs, temps, entrées, configuration, aléatoire
│       ├── renderer/  wgpu, pipelines WGSL jour/nuit, atlas, maillages, egui
│       ├── voxel/     blocs, chunks 16³, maillage avec culling et occlusion ambiante
│       ├── world/     génération, forêts, streaming, cycle jour/nuit
│       ├── camera/    caméra troisième personne (orbite, zoom, collisions)
│       ├── physics/   collisions AABB voxel, gravité, raycast DDA
│       └── save/      sauvegarde atomique, CRC32, copie de secours, suppression sûre
├── game/            Astralith (binaire `astralith`)
│   └── src/
│       ├── audio.rs     sons du jeu, événements, ambiances et musiques jour/nuit
│       ├── survival.rs  faim, énergie, famine, récolte de baies
│       ├── player/      contrôleur, modèle voxel animé, sauvegarde
│       ├── inventory/   objets (dont nourriture), piles, inventaire
│       ├── crafting/    recettes et fabrication
│       ├── gameplay/    créatures, élevage, tonte, interactions, sauvegarde
│       └── ui/          HUD, menus, paramètres, mondes, inventaire (egui)
├── assets/          sons et musiques WAV générés (tools/generate_audio.py), autres ressources
├── tools/           generate_audio.py (synthèse procédurale des sons et musiques)
├── docs/            VISION.md, ARCHITECTURE.md, ROADMAP.md
└── screenshots/     captures d'écran (non versionnées)
```

## Tests

```powershell
cargo test --workspace --features aube-engine/noop
# Validation des shaders WGSL et des pipelines sans carte graphique (backend wgpu « noop ») :
cargo test -p aube-engine --features noop
```

Les tests couvrent la logique indépendante du GPU : chunks et maillage, génération, streaming, physique,
raycast, caméra, inventaire, artisanat, audio (volumes, fondus, clips WAV), cycle jour/nuit et ciel, survie
(faim, énergie, famine), nourriture, élevage et tonte des Sylvains, apparition nocturne des Ronciers,
paramètres, suppression des mondes, sauvegarde et compatibilité des parties v0.1.x. Le test `noop` valide
en plus les shaders WGSL, les pipelines et les groupes de liaisons via le backend sans GPU de wgpu.

### Vérifications réellement effectuées

Dernière exécution dans l'environnement de développement (conteneur Linux) :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | OK |
| `cargo test --workspace --features aube-engine/noop --locked` | 106 tests moteur + 2 tests noop + 99 tests jeu : **207 réussis, 0 échec** |
| `cargo check --workspace --locked` (Linux) et cibles Windows gnu / msvc | OK |
| `cargo clippy --workspace --all-targets --features aube-engine/noop --locked` | 0 erreur (avertissements de style déjà présents) |
| `cargo build --release -p aube-game --locked` | binaire `target/release/astralith` produit (Linux, 24 657 552 octets) |
| `./target/release/astralith --version` | `astralith 0.2.0` |

**Vérifié sous Xvfb avec rendu logiciel (Mesa lavapipe, Vulkan)** : lancement de l'exécutable release,
menu principal, écran des mondes (vignettes, défilement, confirmation de suppression), écran des paramètres
en 1280×720 et 960×540 ; chargement d'un monde (HUD santé/faim/énergie, horloge et créatures), mort et
réapparition, sauvegarde automatique.
**Non vérifié dans cet environnement** : une vraie carte graphique, un poste Windows physique
(l'exécutable Windows est compilé et testé par GitHub Actions, mais il n'est pas lancé ici), une sortie
audio réelle (aucun périphérique audio dans le conteneur : le jeu tourne en mode silencieux) et les
entrées clavier simulées sous Xvfb (les tests headless utilisent la souris ; les raccourcis sont couverts
par les tests unitaires).

## Données locales

- `aube_config.toml` : configuration complète, écrite au premier lancement puis relue à chaque démarrage.
  Sections `[window]` (titre, taille), `[graphics]` (VSync, distance de rendu, champ de vision), `[audio]`
  (volumes et coupures), `[world]` (durée du jour, heure de départ) et `[controls]` (sensibilité souris).
  Les sections absentes des anciens fichiers v0.1 prennent les valeurs par défaut.
- `saves\<monde>\` : `world.json` (métadonnées, empreinte CRC et heure du monde `time_of_day` optionnelle),
  `blocks.bin` (blocs modifiés), `player.json` (position, inventaire, santé, faim, énergie et créatures).
  Les écritures sont atomiques et une copie `.bak` est conservée. Les sauvegardes v0.1.x restent lisibles :
  les champs ajoutés en v0.2.0 prennent des valeurs par défaut (faim et énergie pleines, heure de départ
  par défaut, Sylvains adultes avec leur laine).
- La suppression d'un monde depuis le menu des mondes refuse les noms dangereux, les liens symboliques et
  les dossiers qui ne contiennent pas de `world.json`.

## Documentation

- [Vision du jeu](docs/VISION.md)
- [Architecture technique](docs/ARCHITECTURE.md)
- [Feuille de route](docs/ROADMAP.md)
