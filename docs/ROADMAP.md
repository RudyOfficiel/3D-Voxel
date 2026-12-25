# Feuille de route — Astral & Astralith

Chaque jalon est validé par une compilation, des tests et une session de jeu réelle avant de passer au
suivant. Les fonctionnalités d'un jalon sont livrées ensemble, pas à moitié.

## v0.1.0 — Prototype jouable (jalons A à D + contenu initial)

- [x] Dépôt, workspace Cargo, documentation, configuration Git.
- [x] Noyau du moteur : temps, entrées, configuration, erreurs, aléatoire déterministe.
- [x] Rendu wgpu : fenêtre, profondeur, ciel, scène éclairée, brouillard, egui.
- [x] Chunks 16³, maillage avec culling, occlusion ambiante et atlas procédural.
- [x] Génération d'une région forestière : reliefs, plages, arbres, streaming des chunks.
- [x] Caméra troisième personne (souris, molette, anti-collision) et personnage voxel animé.
- [x] Physique : gravité, saut, course, collisions, raycast de ciblage.
- [x] Minage, pose de blocs, récolte, barre rapide, inventaire, établi et recettes.
- [x] Créatures : Sylvain (paisible) et Roncier (hostile), combat simple, dégâts et réapparition.
- [x] Sauvegarde/chargement atomiques du monde et du joueur.

## v0.2.0 — Fondations de survie

- [x] Audio : pas, minage, pose, ambiance forestière, musiques ; module `engine::audio` (rodio).
- [x] Cycle jour/nuit et lumière dynamique (uniform soleil, ciel interpolé).
- [x] Faim, énergie, consommation de nourriture (baies, viande), régénération.
- [x] Élevage/harvest des Sylvains, apparition des Ronciers liée à la nuit.
- [x] Écran de paramètres : graphismes (distance, VSync, FOV), audio, commandes.
- [x] Menu de sélection des mondes avec vignettes et suppression confirmée.
- [x] Compatibilité : les sauvegardes et configurations v0.1.x restent lisibles.

## v0.3.0 — Monde plus riche

Plan détaillé : [PLAN_V0.3.md](PLAN_V0.3.md).

- [x] Biomes : forêt, clairière, collines, montagnes, désert ; transitions par bruit de température/humidité.
- [x] Eau (bloc transparent, nage), rivières et lacs.
- [x] Grottes 3D et minerais (charbon, fer, cuivre, or).
- [x] Structures : ruines, camps, villages ; coffres et butin.
- [x] Génération asynchrone sur threads + mesure des performances (HUD debug F3).

## v0.3.1 — Refonte des interfaces (correctif)

- [x] Thème global sombre aux accents violet et or, icônes vectorielles et transitions animées.
- [x] Menu principal avec décor 3D, logo animé et boutons en pierre.
- [x] Création de monde configurable : nom, graine, heure de départ, durée du jour, distance de rendu et aperçu animé.
- [x] Écran de chargement animé avec progression réelle du streaming et du maillage.
- [x] Établi repensé : recettes par catégorie, recettes des matériaux consultables, origines des ressources et fabrication par lot.
- [x] Statistiques, options, mondes, coffre, pause et mort harmonisés ; HUD masqué quand un panneau est ouvert.
- [x] Correction de la progression de chargement et du comptage des fabrications par lot.

## v0.4.0 — Expérience, caméra, animations et eau vivante

Plan détaillé : [PLAN_V0.4.md](PLAN_V0.4.md). Astralith reste un jeu d'exploration et de construction,
pas un RPG.

- [x] Expérience gagnée en minant des minerais et en tuant des créatures, avec barre d'expérience au HUD.
- [x] Distance de rendu jusqu'à 32 chunks, avec l'avertissement « Nécessite un ordinateur costaud ».
- [x] Caméra cyclée avec F5 : troisième personne, première personne, caméra inversée.
- [x] Animations enrichies du joueur, du Sylvain et du Roncier.
- [x] Eau qui coule : propagation, chutes, niveaux de courant et reflux, rendu animé.

## v0.4.1 — Le moteur devient Astral

- [x] Renommage du moteur « Aube Engine » en « Astral » : crate `astral-engine`, interface, journaux, documentation et notes de release.
- [x] Nouveau fichier de configuration `astral_config.toml` ; l'ancien `aube_config.toml` est repris automatiquement au premier lancement.
- [x] Sauvegardes, mondes et réglages des versions précédentes toujours compatibles.

## v0.5.0 — Construction et agriculture

- [ ] Blocs décoratifs et matériaux avancés, portes, escaliers, vitrages.
- [ ] Agriculture (labour, graines, croissance), cuisine.
- [ ] Pêche, chasse, artisanat étendu.

## v0.6.0 — Multijoueur coopératif

- [ ] Protocole réseau (QUIC ou UDP fiabilisé) : client/serveur autoritaire.
- [ ] Monde partagé, synchronisation des blocs, des entités et des joueurs.
- [ ] Invitations, liste de serveurs, sauvegardes côté serveur.
- [ ] Gestion des déconnexions et reconnexions.

## v1.0.0 — Publication

- [ ] Équilibrage complet, tutoriel, accessibilité, manettes.
- [ ] Optimisations mesurées (greedy meshing si nécessaire, LOD, occlusion).
- [ ] Installateurs Windows/Linux et serveurs publics.

## Outils (transverses)

- [x] Statistiques de rendu et HUD debug (F3).
- [ ] Visualiseur de chunks.
- [ ] Éditeur de blocs et de recettes à chaud.
- [ ] Éditeur de monde (peinture de biomes, structures).
