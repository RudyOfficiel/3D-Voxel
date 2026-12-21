# Aube Engine & Astralith

**Aube Engine** est un moteur de jeu voxel modulaire écrit en Rust (wgpu + winit + glam), développé pour
les mondes ouverts et les environnements destructibles. **Astralith** est le premier jeu construit sur ce
moteur : un jeu d'exploration, de survie et de construction en 3D, jouable à la troisième personne.

Le projet est un prototype jeune mais réel : monde procédural, chunks 16×16×16, caméra troisième personne,
personnage animé, minage et construction de blocs, inventaire, artisanat, créatures et sauvegarde.

> État : `v0.1.2` — prototype jouable. Voir les [Releases](https://github.com/RudyOfficiel/3D-Voxel/releases) pour l'exécutable Windows et [docs/ROADMAP.md](docs/ROADMAP.md) pour la suite.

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
astralith.exe --world "Ma forêt" --seed 12345   # crée/charge un monde nommé avec une graine précise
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
| Poser le bloc sélectionné | Clic droit |
| Choisir un emplacement | `1` à `9` |
| Inventaire et artisanat | `E` |
| Pause / menu | `Échap` |
| Plein écran | `F11` |

L'artisanat avancé (outils) demande de se trouver près d'un **établi** posé dans le monde.

## Structure du dépôt

```
aube-engine/
├── engine/          Aube Engine (bibliothèque `aube-engine`)
│   └── src/
│       ├── core/      erreurs, temps, entrées, configuration, aléatoire
│       ├── renderer/  wgpu, pipelines WGSL, atlas de textures, maillages, egui
│       ├── voxel/     blocs, chunks 16³, maillage avec culling et occlusion ambiante
│       ├── world/     génération procédurale, forêts, streaming, modifications
│       ├── camera/    caméra troisième personne (orbite, zoom, collisions)
│       ├── physics/   collisions AABB voxel, gravité, raycast DDA
│       └── save/      sauvegarde atomique, CRC32, sauvegarde de secours
├── game/            Astralith (binaire `astralith`)
│   └── src/
│       ├── player/      contrôleur, modèle voxel animé
│       ├── inventory/   objets, piles, inventaire
│       ├── crafting/    recettes et fabrication
│       ├── gameplay/    créatures, interactions, sauvegarde de partie
│       └── ui/          HUD, menus, inventaire (egui)
├── assets/          réservé aux futurs assets (textures procédurales pour l'instant)
├── docs/            VISION.md, ARCHITECTURE.md, ROADMAP.md
└── screenshots/     captures d'écran (non versionnées)
```

## Tests

```powershell
cargo test --workspace
# Validation des shaders WGSL et des pipelines sans carte graphique (backend wgpu « noop ») :
cargo test -p aube-engine --features noop
```

Les tests couvrent la logique indépendante du GPU : chunks et maillage, génération, streaming, physique,
raycast, caméra, inventaire, artisanat, créatures, sauvegarde de partie. Le test `noop` valide en plus les
shaders WGSL, les pipelines et les groupes de liaisons via le backend sans GPU de wgpu.

### Vérifications réellement effectuées

Dernière exécution dans l'environnement de développement (conteneur Linux, sans écran ni GPU) :

| Commande | Résultat |
| --- | --- |
| `cargo test --workspace --features aube-engine/noop` | 84 tests moteur + 2 tests noop + 54 tests jeu : **140 réussis, 0 échec** |
| `cargo build --release -p aube-game` | binaire `target/release/astralith` produit (Linux) |
| `cargo clippy --workspace --all-targets --features aube-engine/noop` | 0 erreur (avertissements de style déjà présents) |

**Vérifié sous Xvfb avec rendu logiciel (Mesa lavapipe)** : ouverture de la fenêtre, menu principal,
chargement progressif d'une partie, jeu, mort et réapparition, sortie par le menu pause avec sauvegarde unique.
**Non vérifié** : une vraie carte graphique et un poste Windows physique (l'exécutable Windows est compilé et
testé par GitHub Actions, mais il n'est pas lancé depuis cet environnement).

## Données locales

- `aube_config.toml` : configuration (fenêtre, graphismes, sensibilité), écrite au premier lancement puis relue à chaque démarrage.
- `saves\<monde>\` : `world.json` (métadonnées + empreinte CRC), `blocks.bin` (blocs modifiés),
  `player.json` (position, inventaire, santé). Les écritures sont atomiques et une copie `.bak` est conservée.

## Documentation

- [Vision du jeu](docs/VISION.md)
- [Architecture technique](docs/ARCHITECTURE.md)
- [Feuille de route](docs/ROADMAP.md)
