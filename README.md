# Aube Engine & Aubelande

**Aube Engine** est un moteur de jeu voxel modulaire écrit en Rust (wgpu + winit + glam), développé pour
les mondes ouverts et les environnements destructibles. **Aubelande** est le premier jeu construit sur ce
moteur : un jeu d'exploration, de survie et de construction en 3D, jouable à la troisième personne.

Le projet est un prototype jeune mais réel : monde procédural, chunks 16×16×16, caméra troisième personne,
personnage animé, minage et construction de blocs, inventaire, artisanat, créatures et sauvegarde.

> État : `v0.1.1` — prototype jouable. Voir les [Releases](https://github.com/RudyOfficiel/3D-Voxel/releases) pour l'exécutable Windows et [docs/ROADMAP.md](docs/ROADMAP.md) pour la suite.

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
téléchargez `aubelande.exe` et lancez-le. Rust n'est pas nécessaire.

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
Le binaire produit se trouve dans `target\release\aubelande.exe`.

Options de ligne de commande :

```powershell
aubelande.exe --help
aubelande.exe --world "Ma forêt" --seed 12345   # crée/charge un monde nommé avec une graine précise
```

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
├── game/            Aubelande (binaire `aubelande`)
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
| `cargo test --workspace --features aube-engine/noop` | 66 tests moteur + 1 test noop + 41 tests jeu : **108 réussis, 0 échec** |
| `cargo build --release -p aube-game` | binaire `target/release/aubelande` produit (Linux) |

**Non vérifié à l'exécution** : l'ouverture réelle de la fenêtre, le rendu GPU, les ombres, la fluidité et
les entrées clavier/souris n'ont pas pu être testés dans cet environnement sans affichage. Ils restent à
valider sur le poste Windows (`cargo run --release -p aube-game`).

## Données locales

- `aube_config.toml` : configuration (fenêtre, graphismes, sensibilité), créée au premier lancement.
- `saves\<monde>\` : `world.json` (métadonnées + empreinte CRC), `blocks.bin` (blocs modifiés),
  `player.json` (position, inventaire, santé). Les écritures sont atomiques et une copie `.bak` est conservée.

## Documentation

- [Vision du jeu](docs/VISION.md)
- [Architecture technique](docs/ARCHITECTURE.md)
- [Feuille de route](docs/ROADMAP.md)
