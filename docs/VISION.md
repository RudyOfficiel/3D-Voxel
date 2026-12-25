# Vision — Astralith

## Le jeu

**Astralith** est un jeu d'aventure, de survie et de construction en monde ouvert voxel, jouable seul ou
en coopération. Le joueur incarne un veilleur de l'aube : il explore une contrée sauvage, récolte des
ressources, bâtit un refuge, fabrique des outils et repousse les créatures qui rôdent hors des clairières.

Le jeu emprunte à plusieurs genres sans copier aucun jeu existant :

| Inspiration | Ce que nous en gardons | Notre identité propre |
| --- | --- | --- |
| Minecraft | liberté, blocs, génération procédurale | direction artistique « aube » : brumes chaudes, bois clairs, lumières dorées |
| Hytale | aventure fantastique lisible | créatures originales (Sylvains, Ronciers), pas de races ou de monstres repris |
| Valheim | progression, coopération | artisanat simple et lisible, sans arbres de compétences complexes au départ |
| Enshrouded | exploration, construction | monde généré autour d'une seule graine, sauvegardes légères |

Tous les noms, textures, modèles, recettes, créatures, sons et musiques sont créés pour ce projet.
Aucun asset externe n'est utilisé : les sons et musiques sont synthétisés par `tools/generate_audio.py`.

## Direction artistique

- Voxels stylisés : blocs de 1 mètre, chunks de 16×16×16, personnages et créatures construits en volumes.
- Textures pixel-art générées par code (16×16 par tuile), palette naturelle : herbe tendre, terre brune,
  pierre grise, sable clair, bois chaud, brume bleu pâle à l'horizon, eau translucide.
- Cycle jour/nuit complet : soleil, lune, étoiles, teintes chaudes à l'aube et au coucher, nuit bleutée,
  ombrage par face et occlusion ambiante cuite dans les sommets pour donner du volume sans coût exagéré.
- Brouillard de distance assorti à l'horizon pour masquer l'arrivée des chunks.
- Ambiances et musiques jour/nuit, effets sonores discrets pour les pas, le minage, la pose et les créatures.

## Piliers de jeu

1. **Explorer** : forêts, clairières, collines, montagnes, déserts, plages et mers, rivières et lacs,
   grottes et filons de minerais, ruines, camps et villages perdus.
2. **Survivre** : santé, faim, énergie, nourriture (baies et viande), nage, créatures hostiles et dangers
   de la nuit.
3. **Construire** : casser, poser, aménager un abri, un établi, une ferme, ranger son butin dans des coffres.
4. **Progresser** : outils en pierre, puis en métaux ; expérience accumulée au fil des actions.
5. **Partager** : monde coopératif hébergé par un joueur, invitations, sauvegarde serveur.

## Première version (v0.1) — périmètre assumé

- Une région forestière générée par graine, avec reliefs, plages et arbres.
- Un personnage visible, animé, en caméra troisième personne (course, saut, collisions).
- Casser et poser des blocs, récolter les ressources, utiliser un établi.
- Inventaire (36 emplacements, barre rapide de 9) et artisanat (recettes de base + outils sur établi).
- Deux créatures originales : le **Sylvain** (paisible, fuit) et le **Roncier** (hostile, poursuit et attaque).
- Sauvegarde et chargement du monde et du joueur.

## v0.2 — Fondations de survie

- Audio : pas, minage, pose, fabrication, dégâts, créatures, ambiances forestières et musiques jour/nuit.
- Cycle jour/nuit avec ciel, soleil, lune, étoiles et brouillard variables ; horloge affichée dans le HUD.
- Faim et énergie : course consommatrice, famine, régénération conditionnée par la faim ; baies, viande
  crue et viande cuite.
- Sylvains : tonte de la laine (qui repousse), nourrissage aux baies, élevage et croissance des petits.
- Ronciers plus fréquents la nuit.
- Écran de paramètres (graphismes, audio, commandes) et menu des mondes avec vignettes et suppression
  confirmée.
- Sauvegardes et configurations v0.1.x toujours lisibles.

## v0.3 — Monde plus riche

- **Biomes et climat** : forêt, clairière, collines, montagnes et désert, avec plages et mer ; transitions
  douces par température, humidité et relief. Le spawn reste une clairière protégée, émergée et sans arbre.
- **Eau** : bloc transparent statique, mers, rivières et lacs ; nage avec gravité et vitesse réduites,
  remontée avec `Espace`, sortie de berge et petite dépense d'énergie. Pas encore de noyade ni de courant.
- **Grottes et minerais** : galeries 3D et salles souterraines ; filons de charbon, fer, cuivre et or
  donnant des ressources brutes, minées plus vite à la pioche.
- **Structures** : ruines, camps et villages déterministes, avec coffres à butin (27 cases, sauvegardés).
- **Monde plus fluide** : génération des chunks sur un pool de threads avec budgets par trame et repli
  synchrone ; HUD debug `F3` (FPS, temps de trame, chunks, streaming, triangles, appels de dessin, position,
  biome, graine, version du générateur).
- **Compatibilité** : les anciens mondes v0.1.x et v0.2.0 gardent leur terrain d'origine grâce au
  générateur versionné.

## v0.4 — Expérience, caméra, animations et eau vivante

- **Expérience** : XP gagnée en minant des minerais (charbon 2, cuivre 3, fer 5, or 8) et en tuant des
  créatures (Sylvain 2, Roncier 6), avec une barre d'expérience et des niveaux au HUD. L'XP est
  sauvegardée et servira plus tard ; elle n'a pas encore d'effet sur les statistiques.
- **Caméra** : F5 cycle entre la troisième personne, la première personne et la caméra inversée qui
  regarde le joueur.
- **Distance de rendu** : réglable jusqu'à 32 chunks, avec l'avertissement « Nécessite un ordinateur
  costaud » pour les grandes distances.
- **Animations** : ancrage, marche, course, saut, nage, attaque, atterrissage et blessure pour le
  joueur ; repos, déplacement, attaque et blessure pour le Sylvain et le Roncier.
- **Eau qui coule** : propagation depuis les sources, chutes, sept niveaux de courant, reflux quand
  l'alimentation est coupée et surface ondulée à l'écran. La nage reste celle de la v0.3.

## Ce qui n'est pas encore dans le jeu (après la v0.4)

Oxygène et noyade, fusion des minerais et outils en métal, agriculture, pêche, montures, éditeur de
monde, manettes, multijoueur. Ces éléments sont planifiés dans la feuille de route et l'architecture est
préparée pour eux. Astralith n'est pas un jeu de rôle : il n'y a ni armes, ni armures, ni compétences, ni
donjons, ni boss.
