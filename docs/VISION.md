# Vision — Aubelande

## Le jeu

**Aubelande** est un jeu d'aventure, de survie et de construction en monde ouvert voxel, jouable seul ou
en coopération. Le joueur incarne un veilleur de l'aube : il explore une contrée sauvage, récolte des
ressources, bâtit un refuge, fabrique des outils et repousse les créatures qui rôdent hors des clairières.

Le jeu emprunte à plusieurs genres sans copier aucun jeu existant :

| Inspiration | Ce que nous en gardons | Notre identité propre |
| --- | --- | --- |
| Minecraft | liberté, blocs, génération procédurale | direction artistique « aube » : brumes chaudes, bois clairs, lumières dorées |
| Hytale | aventure fantastique lisible | créatures originales (Sylvains, Ronciers), pas de races ou de monstres repris |
| Valheim | progression, coopération | artisanat simple et lisible, sans arbres de compétences complexes au départ |
| Enshrouded | exploration, construction | monde généré autour d'une seule graine, sauvegardes légères |

Tous les noms, textures, modèles, recettes et créatures sont créés pour ce projet. Aucun asset externe
n'est utilisé.

## Direction artistique

- Voxels stylisés : blocs de 1 mètre, chunks de 16×16×16, personnages et créatures construits en volumes.
- Textures pixel-art générées par code (16×16 par tuile), palette naturelle : herbe tendre, terre brune,
  pierre grise, bois chaud, brume bleu pâle à l'horizon.
- Lumière directionnelle chaude (soleil bas d'une fin de matinée), ombrage par face et occlusion ambiante
  cuite dans les sommets pour donner du volume sans coût exagéré.
- Brouillard de distance assorti à l'horizon pour masquer l'arrivée des chunks.

## Piliers de jeu

1. **Explorer** : terrain vallonné, clairières, forêts, plages basses. (Biomes, montagnes, grottes, ruines
   et donjons viendront après le prototype.)
2. **Survivre** : santé, créatures hostiles, nourriture et énergie plus tard.
3. **Construire** : casser, poser, aménager un abri, un établi, une ferme.
4. **Progresser** : outils en pierre, puis en métaux ; équipement et compétences à terme.
5. **Partager** : monde coopératif hébergé par un joueur, invitations, sauvegarde serveur.

## Première version (v0.1) — périmètre assumé

- Une région forestière générée par graine, avec reliefs, plages et arbres.
- Un personnage visible, animé, en caméra troisième personne (course, saut, collisions).
- Casser et poser des blocs, récolter les ressources, utiliser un établi.
- Inventaire (36 emplacements, barre rapide de 9) et artisanat (recettes de base + outils sur établi).
- Deux créatures originales : le **Sylvain** (paisible, fuit) et le **Roncier** (hostile, poursuit et attaque).
- Sauvegarde et chargement du monde et du joueur.

## Ce qui n'est pas dans la v0.1

Audio, multijoueur, cycle jour/nuit, eau, grottes, donjons, agriculture, pêche, montures, éditeur de monde,
manettes. Ces éléments sont planifiés dans la feuille de route et l'architecture est préparée pour eux.
