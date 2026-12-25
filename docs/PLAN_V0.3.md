# Plan détaillé — v0.3.0 « Monde plus riche »

Ce plan couvre les cinq points de la section « v0.3.0 — Monde plus riche » de
[la feuille de route](ROADMAP.md). Aucun code n'est écrit à ce stade : ce document fixe le
périmètre, les choix techniques, les fichiers concernés, les tests et les critères de validation.

## 1. Objectif et périmètre

### À livrer

- [ ] Biomes : forêt, clairière, collines, montagnes, désert ; transitions par bruit de
  température/humidité.
- [ ] Eau (bloc transparent, nage), rivières et lacs.
- [ ] Grottes 3D et minerais (charbon, fer, cuivre, or).
- [ ] Structures : ruines, camps, villages ; coffres et butin.
- [ ] Génération asynchrone sur threads et mesure des performances (HUD debug, touche F3).

### Hors périmètre de la v0.3.0

- Eau dynamique (écoulement, blocs sources, remplissage des trous) : l'eau est statique.
- Oxygène, noyade, courants, brume et teinte sous l'eau.
- Fusion des minerais, outils et armures en métal : les minerais donnent des ressources
  brutes, utilisées plus tard en v0.4.
- Donjons, boss, agriculture, pêche, montures, multijoueur : jalons suivants.
- Visualiseur de chunks complet de la section « Outils transverses » : seule la mesure des
  performances (HUD F3) est dans ce jalon.

### Principes

- Garder `engine/` générique et `game/` responsable du contenu (objets, recettes, coffres,
  interface).
- Aucune nouvelle dépendance Cargo : `std::thread` et `std::sync::mpsc` suffisent pour les
  threads ; `noise` est déjà là pour le bruit 2D et 3D.
- Génération 100 % déterministe : une fonction pure de `(graine, version du générateur,
  coordonnées)`. Le résultat ne dépend ni de l'ordre des chunks, ni du nombre de threads.
- Les sauvegardes et configurations v0.1.x et v0.2.x restent lisibles.
- Ne pas dégrader les performances : hauteur du monde inchangée, budgets de streaming
  conservés, mesures avant/après à l'appui.

## 2. Décisions structurantes

### 2.1 Hauteur du monde conservée (64 blocs, 4 chunks)

La hauteur reste `WORLD_HEIGHT = 64` et `MAX_SURFACE_HEIGHT = 50`. Doubler la hauteur
doublerait la mémoire des chunks, le nombre de candidats au streaming et le coût de
chargement. Les montagnes sont donc compressées dans la plage 38..=50, et les grottes
vivent entre y = 2 et la surface moins 6 blocs. Cette décision évite aussi d'invalider les
coordonnées des sauvegardes existantes.

### 2.2 Version du générateur pour les anciennes sauvegardes

Changer le générateur modifierait le terrain des mondes v0.1/v0.2 dans les zones non
modifiées. Pour l'éviter :

- `WorldHeader` (`world.json`) reçoit `generator_version: u32`, avec
  `#[serde(default = "default_generator_version")]` qui vaut `1` pour les anciens fichiers.
- `GENERATOR_VERSION = 2` pour tous les nouveaux mondes v0.3.0.
- Le générateur v0.2 est figé dans un module `legacy` (mêmes blocs, mêmes arbres, mêmes
  hauteurs). Un monde ancien continue d'utiliser la version 1 et garde exactement son
  terrain ; un monde créé en v0.3.0 utilise la version 2.
- La version choisie est renvoyée par `WorldGen::new_versioned(seed, version)` ;
  `WorldGen::new(seed)` reste le raccourci de la dernière version (2) pour les nouveaux
  mondes et les tests. La version est conservée telle quelle lors des sauvegardes répétées.
- `blocks.bin` ne change pas : les identifiants de blocs sont toujours des `u16`, les
  nouveaux blocs prennent les identifiants 10 et suivants.

### 2.3 Eau statique

L'eau est un bloc (`Block::Water`) sans collision ni flux. Les rivières et lacs sont
creusés à la génération et remplis une fois pour toutes. Casser un bloc voisin ne fait pas
couler l'eau ; poser un bloc dans une case d'eau remplace l'eau. Ce choix évite un système
de simulation de fluides et garde un rendu simple. Il est noté dans le README et les notes
de version.

### 2.4 Blocs et objets ajoutés

| Bloc | Id | Propriétés | Obtenu / usage |
| --- | --- | --- | --- |
| `Water` | 10 | liquide, non solide, non opaque, transparent, incassable | mers, rivières, lacs ; non posable |
| `CoalOre` | 11 | solide, opaque | minerai, donne `Coal` |
| `IronOre` | 12 | solide, opaque | minerai, donne `RawIron` |
| `CopperOre` | 13 | solide, opaque | minerai, donne `RawCopper` |
| `GoldOre` | 14 | solide, opaque | minerai rare, donne `RawGold` |
| `Sandstone` | 15 | solide, opaque, posable | sous-sol du désert |
| `Chest` | 16 | solide, opaque, posable, interactif | structures ; contient le butin |

- Nouveaux objets : `Coal`, `RawIron`, `RawCopper`, `RawGold`, `Sandstone`, `Chest`.
- Nouveaux onglets d'atlas : `WATER`, `COAL_ORE`, `IRON_ORE`, `COPPER_ORE`, `GOLD_ORE`,
  `SANDSTONE`, `CHEST` (face unique ou dessus/côté). L'atlas 8×8 a 64 cases ; 37 sont
  utilisées en v0.2, le total reste sous 50.
- `Block::is_solid`, `is_opaque`, `is_breakable`, `texture_for`, `display_name`,
  `from_id`, `PLACEABLE` sont mises à jour ; ajout de `is_liquid()`.
- `is_solid_id` et `is_opaque_id` excluent `Water` ; `is_water_id` est ajouté. La lave,
  les blocs à gravité et les blocs colorés ne sont pas au programme.

### 2.5 Sauvegarde additive

- `world.json` : champ `generator_version` (défaut 1).
- `player.json` : `GameSave` reçoit `#[serde(default)] chests: Vec<ChestSave>` ; un ancien
  fichier sans ce champ se charge avec une liste vide. `blocks.bin` reste inchangé.
- Aucun nouveau fichier de sauvegarde n'est nécessaire.

### 2.6 Pas de nouvelle dépendance

- Threads : `std::thread`, `std::sync::mpsc`, `std::sync::atomic` et `std::sync::Mutex`
  ou `Condvar` si besoin.
- Bruit : `noise::Perlin` existant, qui sait déjà générer du 3D, pour les grottes et le
  climat. Les hachages déterministes `hash2`/`hash3` servent aux minerais, structures et
  butins.
- Rendu : un pipeline transparent wgpu supplémentaire, sans crate externe.

## 3. Conception par domaine

### 3.1 Biomes et climat

**Bruits.** `WorldGen` v2 ajoute deux champs Perlin de climat à basse fréquence
(environ 0,0035 pour la température, 0,004 pour l'humidité, 3 octaves), plus un bruit de
relief montagneux ridgé. La température est corrigée par l'altitude (il fait plus froid
en montagne) pour éviter un désert sur les sommets.

**Enumération.** `Biome` devient : `Plage`, `Mer`, `Riviere`, `Lac`, `Foret`, `Clairiere`,
`Collines`, `Montagnes`, `Desert`. `display_name()` fournit les libellés français du HUD.
`biome_at(x, z)` renvoie le biome de surface ou le type d'eau selon la colonne.

**Transitions.** Au lieu d'un choix brutal par seuils, on calcule pour chaque colonne des
poids continus :

- désert : température haute et humidité basse ;
- forêt : humidité haute (et température tempérée) ;
- clairière : température et humidité moyennes ;
- collines : relief modéré ;
- montagnes : altitude et relief montagneux ;
- plage / mer : altitude sous ou proche du niveau de la mer.

Chaque seuil utilise une bande de transition (smoothstep sur environ ±0,06 autour du
seuil). La hauteur finale est la moyenne pondérée des hauteurs des biomes voisins, puis
bornée à `4..=MAX_SURFACE_HEIGHT`. On obtient des pentes et des lisières progressives, sans
falaise artificielle entre deux biomes. `forest_density` devient une densité par biome.

**Surfaces.**

| Biome | Surface | Sous-sol | Arbres |
| --- | --- | --- | --- |
| Forêt | herbe | terre, pierre | denses, comme en v0.2 |
| Clairière | herbe | terre, pierre | rares |
| Collines | herbe | terre, pierre | moyens |
| Montagnes | herbe/terre sous 40, pierre au-dessus | pierre | seulement sous la limite des arbres |
| Désert | sable | sable puis grès | aucun |
| Plage / mer | sable | sable, pierre | aucun |

**Spawn protégé.** Quel que soit le seed, une clairière protégée de rayon 6 autour de
`(SPAWN_X, SPAWN_Z)` reste émergée et sans arbre. Si le climat place le spawn sous le
niveau de l'eau, la génération lisse la hauteur locale au-dessus du niveau de la mer et
force le biome de clairière dans ce rayon. Test sur 50 seeds : spawn sur herbe, au-dessus
de l'eau, sans arbre.

**Fichiers.**

- `engine/src/world/generator.rs` : façade `WorldGen` et partage des constantes.
- `engine/src/world/generator/legacy.rs` (nouveau) : copie figée du générateur v0.2
  (sans cache `RefCell`, pour rester `Sync`).
- `engine/src/world/generator/climate.rs` (nouveau) : bruits de température, humidité,
  poids des biomes, hauteur v2.
- `engine/src/world/generator/mod.rs` (nouveau ou réorganisation) : génération v2.
- `engine/src/voxel/block.rs`, `engine/src/renderer/texture.rs` : nouveaux blocs et tuiles.
- `game/src/app/mod.rs` : biome affiché par le HUD (déjà branché sur `biome_at`).

**Tests.**

- Déterminisme : deux générateurs v2 identiques donnent les mêmes blocs.
- Les 5 biomes demandés (forêt, clairière, collines, montagnes, désert) apparaissent dans
  un échantillon de plusieurs seeds ; `Plage` et `Mer` aussi.
- Les transitions sont continues : sur une ligne traversant plusieurs biomes, l'écart de
  hauteur entre colonnes voisines reste sous un seuil raisonnable.
- Végétation : arbres présents en forêt, absents en désert et en mer, spawn sans arbre.
- Spawn sûr sur 50 seeds.
- Golden test du générateur v1 : pour quelques chunks et seeds, le hash des blocs ne
  change pas après le gel dans `legacy.rs`.

### 3.2 Eau, rivières et lacs

**Colonne d'eau.** La génération calcule pour chaque colonne un profil :
`surface_height`, `water_top: Option<i32>`, `biome`, `type d'eau`. `SEA_LEVEL = 20`,
`BEACH_HEIGHT = 19`.

- **Mer et plages** : toute colonne dont la surface est sous `SEA_LEVEL` est remplie d'eau
  de `surface + 1` à `SEA_LEVEL`. Les colonnes à `surface <= BEACH_HEIGHT` restent en
  sable.
- **Rivières** : un bruit ridgé basse fréquence décrit des rubans sinueux. Dans un ruban,
  le lit est creusé de 3 à 4 blocs sous son niveau d'eau (`water_top`), les berges sont
  adoucies. Le niveau d'eau suit un bruit basse fréquence lissé (marches d'au plus 1 bloc
  pour rester cohérent en voxel).
- **Lacs** : un masque de lac basse fréquence, dans les zones peu pentues, creuse un
  bassin de 2 à 4 blocs sous un niveau d'eau local ; les bords deviennent sableux.
- Une rivière ou un lac ne coupe pas une structure et ne touche jamais la roche-mère.
- Ordre de génération v2 : relief et climat → eau (mer, rivières, lacs) → grottes →
  minerais → arbres (hors structures) → structures → remplissage final en eau des cases
  d'air restantes sous `water_top`.

**Rendu transparent.** `Block::Water` n'est pas opaque et n'est pas solide.

- Le maillage d'un chunk produit deux maillages : `opaque` (comme aujourd'hui) et `water`.
- Faces d'eau : affichées seulement entre l'eau et l'air (ou un bloc non opaque non
  eau) ; pas de face entre deux blocs d'eau, ni contre un bloc opaque. La face
  supérieure de la couche d'eau affleurante est abaissée à 7/8 de bloc, avec les faces
  latérales ajustées.
- Nouveau pipeline `water_pipeline` dans `renderer/pipeline.rs` : mélange alpha
  (`ALPHA_BLENDING`), pas d'écriture de profondeur, comparaison `Less`, pas de culling
  (`None`) pour voir l'eau des deux côtés, même atlas et mêmes uniformes caméra.
- Shader : entrée `fs_water` dans `scene.wgsl` (ou `water.wgsl` dédié) qui lit l'alpha de
  la tuile d'eau, applique l'éclairage et le brouillard. La tuile `WATER` de l'atlas est
  peinte avec un alpha d'environ 190/255 ; les autres tuiles restent opaques.
- `Renderer` garde `chunk_meshes` et `water_meshes` ; `upload_chunk` accepte les deux
  maillages ; `remove_chunk` et `clear_chunks` libèrent les deux.
- Ordre de la passe de scène : ciel → scène opaque → entités → eau transparente → egui.
- Test `noop` : création du pipeline eau, shader compilé, liaisons valides.

**Nage et physique.**

- `World` expose `is_water(x, y, z)` et `block_at(x, y, z)`.
- `Player` gagne `in_water: bool` et `head_in_water: bool`, déduits des blocs de la boîte
  du joueur à chaque trame.
- Dans l'eau : vitesse horizontale réduite (environ 55 % de la marche), pas de course,
  gravité réduite (environ 6 m/s²), vitesse de chute limitée (environ 4 m/s), appui
  continu sur Espace pour remonter (environ 3,5 m/s). Près d'une berge, Espace donne une
  petite impulsion verticale pour sortir de l'eau sur un bloc.
- L'eau ne bloque pas les mouvements (non solide) ; la sortie de terrain à la nage est
  testée. La natation consomme un peu d'énergie, sans noyade ni jauge d'oxygène.
- Caméra : le rayon anti-collision ignore l'eau (elle n'est pas solide).
- Créatures : elles ne choisissent pas de cible dans l'eau et évitent les colonnes d'eau
  pour leur errance ; si elles se retrouvent dans l'eau, une poussée de flottaison les
  maintient à la surface et elles regagnent la terre ferme.
- Objets au sol : ils tombent au fond de l'eau et restent ramassables.
- Interaction : le rayon de ciblage traverse l'eau et touche les blocs solides ; poser un
  bloc dans une case d'eau est autorisé et remplace l'eau.

**Tests.**

- `Block::Water` non solide, non opaque, non cassable ; `is_solid_id`/`is_opaque_id`
  l'excluent.
- Maillage eau : un bloc d'eau isolé a des faces visibles ; deux blocs d'eau accolés ne
  génèrent pas de face commune ; une face entre eau et pierre n'est pas générée ; un
  bloc de pierre voisin de l'eau garde sa face visible.
- Génération : l'eau n'apparaît qu'à `y <= water_top` ; pas de bloc d'eau flottant
  au-dessus de l'air dans une colonne ; rivières et lacs présents sur un échantillon ;
  mer sous `SEA_LEVEL` ; pas d'eau à l'intérieur des grottes sous-marines protégées.
- Nage : gravité réduite, remontée avec Espace, vitesse réduite, impulsion de sortie de
  berge ; un joueur dans l'eau ne traverse pas les blocs solides.
- Interaction : rayon traversant l'eau jusqu'à un bloc solide ; pose d'un bloc dans l'eau.
- Créatures : pas de spawn dans l'eau ; pas de cible d'errance dans l'eau.
- `noop` : pipeline eau validé.

### 3.3 Grottes et minerais

**Grottes 3D.** Deux bruits Perlin 3D (fréquence horizontale d'environ 0,045, échelle
verticale 1,4) creusent des galeries en spaghetti quand leurs deux valeurs sont proches de
zéro (seuil d'environ 0,07). Un troisième bruit 3D basse fréquence ouvre quelques salles
plus larges, avec un seuil plus rare.

- Creusement limité à `y >= 2` et `y <= surface - 6` (toit d'au moins 6 blocs).
- Près des côtes et sous l'eau, le toit est porté à 10 blocs pour éviter de percer une
  colonne d'eau.
- La roche-mère (`y = 0`), le sol des océans et les zones de spawn protégées ne sont pas
  creusés.
- Les grottes restent visibles avec l'éclairage global actuel ; aucune source de lumière
  dynamique n'est ajoutée en v0.3.0.

**Minerais.** Fonction pure `ore_at(x, y, z)` ou veinage par chunk déterministe :

| Minerai | Profondeur indicative | Rareté | Usage |
| --- | --- | --- | --- |
| Charbon (`CoalOre`) | y 6..35 | commun | donne `Coal` |
| Fer (`IronOre`) | y 4..30 | moyen | donne `RawIron` |
| Cuivre (`CopperOre`) | y 8..32 | moyen | donne `RawCopper` |
| Or (`GoldOre`) | y 2..14 | rare | donne `RawGold` |

- Les filons sont de petits amas de 3 à 8 blocs remplaçant uniquement la pierre, générés
  par hachage de la position et de la graine ; ils ne remplacent ni l'air, ni l'eau, ni la
  terre, ni le sable, et ne coupent pas les parois des grottes.
- Minage : temps de base 1,4 s pour charbon/cuivre/fer et 1,8 s pour l'or ; la pioche en
  pierre accélère comme sur la pierre ; les minerais donnent leurs objets bruts (pas de
  fusion ni recette en métal en v0.3.0).
- Sons : réutiliser `break_stone` ; aucun nouvel asset audio obligatoire.

**Fichiers.**

- `engine/src/world/generator/caves.rs` (nouveau) : grottes et minerais.
- `engine/src/voxel/block.rs`, `game/src/inventory/mod.rs`, `game/src/player/mod.rs`,
  `game/src/ui/mod.rs` (icônes), `engine/src/renderer/texture.rs`.

**Tests.**

- Grottes présentes dans un échantillon, toujours sous `surface - 6`, jamais dans la
  roche-mère ni dans une colonne d'eau.
- Déterminisme des grottes et des minerais ; mêmes blocs avec plusieurs workers.
- Chaque minerai apparaît dans sa plage de profondeur sur un échantillon ; il ne remplace
  que de la pierre ; les profondeurs hors plage n'en contiennent pas.
- Minage et ramassage : chaque minerai donne le bon objet ; la pioche accélère le minage.
- `Block::from_id` fait l'aller-retour pour les identifiants 0 à 16.

### 3.4 Structures, coffres et butin

**Module.** Nouveau `engine/src/world/generator/structures.rs` :

```rust
pub enum StructureKind { Ruine, Camp, Village }

pub struct StructurePlan {
    pub kind: StructureKind,
    pub origin: [i32; 2],
    pub ground_y: i32,
    pub radius: i32,
    pub seed: u64,
}
```

**Placement déterministe.** Le monde est découpé en régions de 8×8 chunks (128×128
blocs). Pour chaque région, un hachage de `(seed, region)` choisit ou non une structure et
son type (ruine, camp ou village). Le plan est toujours placé à au moins 24 blocs du
spawn et à 20 blocs des bords de sa région, ce qui rend impossible le chevauchement entre
deux régions voisines.

- Site rejeté si une colonne du site est sous l'eau, si la pente est trop forte, ou si la
  structure est interdite dans le biome (voir tableau).
- Aucun état global : `structure_in_region(generator, rx, rz) -> Option<StructurePlan>`
  recalcule le même plan à volonté. Pour générer un chunk, on examine les régions dont la
  boîte englobante (rayon maximal 24 blocs) recoupe le chunk, et on estampille uniquement
  les blocs qui tombent dans le chunk.

| Structure | Biomes | Emprise indicative | Contenu |
| --- | --- | --- | --- |
| Ruine | Clairière, Forêt, Collines, Désert | tour/murs de pierre cassés, 6×6 à 9×9 | 1 coffre |
| Camp | Forêt, Clairière | 2 tentes en planches/bois/feuilles, rond de bois | 1 coffre |
| Village | Clairière, Collines, Forêt | 3 à 5 maisons (murs planches, toit bois/planches), chemin | 1 à 2 coffres |

- Les fondations descendent jusqu'au sol solide pour qu'aucun mur ne flotte ; l'espace
  intérieur est vidé avant la pose des murs et du toit.
- Les arbres évitent l'emprise des structures (`tree_at` vérifie les régions proches avec
  une marge de 2 blocs). Les structures sont estampillées après les arbres et écrasent ce
  qui dépasse.
- Pas de porte animée en v0.3.0 : une ouverture d'un bloc sert d'entrée.

**Coffres.** `Block::Chest` est posé par les structures. Côté jeu :

- `Chests` (nouveau `game/src/chests.rs` ou dans `gameplay/`) contient
  `HashMap<IVec3, ChestState>` ; `ChestState` a 27 cases (`Option<ItemStack>`).
- À la première ouverture d'un coffre non encore enregistré, le butin est tiré de façon
  déterministe par `loot_for_chest(seed, pos)` (table par type de structure ou par
  position, hachage + tirage pondéré). Le coffre est alors enregistré dans `Chests`.
- Clic droit sur un coffre (à portée, rayon 6) ouvre l'interface ; Échap la ferme. Le
  curseur est libéré comme pour l'inventaire, et la simulation est en pause logique
  (`input_locked` inclut `open_chest`).
- Interface `ui::chest_window` : grille du coffre, inventaire du joueur, clic pour
  déplacer une pile, bouton « Tout prendre ». Si l'inventaire est plein, le reliquat
  reste dans le coffre.
- Casser un coffre : l'objet `Chest` tombe et chaque pile restante est lâchée au sol ;
  l'entrée est retirée de `Chests`.
- Butin indicatif : planches, bois, bâtons, charbon, minerais bruts (fer, cuivre, or rare),
  baies, viande grillée, et très rarement une pioche en pierre. Les quantités et poids
  exacts sont centralisés dans une table testée (bornes de piles, déterminisme, pas
  d'objets inconnus).
- Persistance : `GameSave` reçoit `chests: Vec<ChestSave>` (`#[serde(default)]`), où
  `ChestSave` stocke la position et les 27 cases. `save_game`/`load_game` transportent
  `Chests` ; une sauvegarde v0.2 sans coffres se charge avec un ensemble vide ; les
  entrées invalides (position hors monde, pile absente ou invalide) sont nettoyées.

**Fichiers.**

- `engine/src/world/generator/structures.rs` (nouveau), `generator/mod.rs`.
- `engine/src/voxel/block.rs`, `engine/src/renderer/texture.rs`.
- `game/src/chests.rs` (nouveau), `game/src/inventory/mod.rs`,
  `game/src/app/session.rs` (interaction, `Session` et `SessionStep`),
  `game/src/app/mod.rs` (état `open_chest`, interface, sauvegarde),
  `game/src/ui/mod.rs` (`chest_window`), `game/src/gameplay/save_game.rs`.

**Tests.**

- Chaque type de structure apparaît sur un échantillon de régions ; aucun chevauchement
  entre régions ; aucune structure à moins de 24 blocs du spawn ni dans l'eau.
- Déterminisme et cohérence aux frontières : générer les chunks d'une zone donne les
  mêmes blocs que générer chaque chunk isolément (aucune structure coupée ou dupliquée).
- Coffres : butin déterministe par `(seed, pos)`, piles dans les bornes, première
  ouverture crée l'état, « tout prendre » respecte la capacité de l'inventaire, casser un
  coffre lâche le contenu, sauvegarde/rechargement restaure les coffres, ancienne
  sauvegarde sans `chests` lisible.
- Interface : ouverture par clic droit, fermeture par Échap, transferts de piles.

### 3.5 Génération asynchrone sur threads

**Problème actuel.** `WorldGen` contient un `RefCell<HashMap<(i32, i32), i32>>` pour son
cache de hauteurs : il n'est donc pas `Sync`. La génération synchrone coûte aussi un temps
de trame pendant le chargement et le déplacement.

**Générateur sans état partagé.**

- Retirer le cache `RefCell` de `WorldGen`. `WorldGen` devient un ensemble de bruits
  immuables + la graine, donc `Send + Sync` (vérifié par un test statique).
- Chaque chunk calcule déjà ses hauteurs locales une fois ; les appels externes à
  `height_at` recalculent le bruit. Si un cache par worker est nécessaire plus tard, il
  vit dans le worker, jamais dans `WorldGen`.

**Nouveau module `engine/src/world/stream.rs`.**

```rust
pub struct ChunkStreamer { /* workers, canal de requêtes, canal de résultats */ }

impl ChunkStreamer {
    pub fn new(generator: WorldGen, workers: usize) -> Self;
    pub fn request(&self, epoch: u64, pos: ChunkPos);
    pub fn try_collect(&self, max: usize) -> Vec<GeneratedChunk>;
    pub fn stats(&self) -> StreamStats;
}
```

- Pool de `N` threads (par défaut `available_parallelism().min(4)`), chacun avec une copie
  de `WorldGen` ; requêtes et résultats passent par `mpsc` ; les résultats portent
  `epoch`, `pos`, `chunk`.
- `Drop` envoie un signal d'arrêt et joint les threads (pas de thread orphelin).
- Les résultats arrivent dans un ordre quelconque ; le monde les applique sur le thread
  principal uniquement.

**API du monde.** `World` garde `update_streaming(center, budget)` synchrone pour les
tests, le décor du menu et le repli. On ajoute :

- `take_stream_requests(&mut self, center, budget) -> StreamRequests` : gère le
  déchargement, la reconstruction de la file de candidats (même priorité qu'aujourd'hui),
  le marquage `in_flight`, et renvoie `epoch`, les positions demandées et les chunks
  déchargés.
- `accept_generated(&mut self, epoch, pos, chunk) -> bool` : ignore les résultats d'un
  ancien `epoch` ou d'un chunk hors rayon ; applique les modifications du joueur, gère
  les chunks vides, insère le chunk et marque les voisins à re-mailler. Un chunk modifié
  par le joueur n'est donc jamais écrasé par la génération.
- `stream_stats()` : file restante, requêtes en vol, epoch courant.

**Intégration dans le jeu.**

- Nouveau `game/src/app/streaming.rs` : `StreamingRuntime` possède le `ChunkStreamer`,
  les compteurs de trame et un mode de repli synchrone. L'application crée le runtime à
  l'entrée dans une partie et le libère en revenant au menu ou en quittant.
- `update_session` et `loading_step` ne bloquent plus sur la génération : ils demandent
  des chunks (budget par trame), collectent les résultats prêts (`try_collect`), les
  appliquent (`accept_generated`) et envoient au GPU un nombre limité de maillages. La
  fin du chargement initial attend : file vide, aucune requête en vol, aucun maillage en
  attente.
- Le maillage reste sur le thread principal (wgpu n'est pas partagé entre threads). Les
  budgets de chunks générés et de maillages par trame sont conservés et réglables par
  constantes ; les mesures F3 permettent de les ajuster.
- Repli : si la création du pool échoue (erreur système), on journalise un avertissement
  et on utilise `update_streaming` synchrone. Les tests unitaires du jeu utilisent le
  mode synchrone pour rester rapides et déterministes ; les tests du pool sont dans le
  moteur.
- Compatibilité : `Session` ne change pas de format ; `World` reste la seule source des
  blocs et des modifications.

**Tests.**

- Test statique : `WorldGen`, `Chunk` et `ChunkStreamer` sont `Send` (et `WorldGen` est
  `Sync`).
- Le pool génère exactement les mêmes chunks que la génération synchrone pour une liste de
  positions (mêmes blocs, octet pour octet), quel que soit le nombre de workers (1, 2, 4).
- Un résultat d'un ancien `epoch` est ignoré ; un chunk hors rayon est rejeté ; les
  modifications du joueur sont appliquées après génération.
- Les requêtes ne sont pas dupliquées tant qu'un chunk est en vol ; `Drop` termine les
  threads ; le repli synchrone se comporte comme avant.
- Test d'intégration sans GPU : chargement initial d'un monde en mode threads puis
  passage de `loading` à faux.

### 3.6 Mesure des performances et HUD debug (F3)

**Statistiques collectées.**

- Rendu (`Renderer`) : `RenderStats` mis à jour à chaque `render` : chunks visibles,
  triangles opaques, triangles d'eau, total triangles, nombre d'appels de dessin
  (scène, entités, eau, interface), chunks maillés en mémoire.
- Simulation : FPS et temps de trame actuels, moyenne mobile et maximum sur une fenêtre
  glissante ; temps passé dans la simulation, le streaming, le maillage et l'envoi GPU.
- Streaming : chunks chargés, chunks en attente de maillage, file de streaming, requêtes
  en vol, nombre de workers, chunks générés depuis le lancement, durée moyenne de
  génération.
- Contexte : coordonnées joueur, chunk courant, biome, graine, version du générateur.
  L'octet/compteur `chunks_loaded` reste exact même avec les chunks vides non stockés.

**Collecte.** Nouveau `engine/src/core/perf.rs` ou structure équivalente `FrameMetrics`
dans le moteur : moyenne exponentielle ou fenêtre de 120 trames, sans allocation par
trame. `ChunkStreamer::stats()` fournit les compteurs de génération. `Renderer::last_stats()`
fournit les compteurs de rendu. L'application assemble tout dans une structure
`DebugInfo` passée à l'interface.

**Interface.** `ui::debug_overlay(ctx, &DebugInfo)` (nouveau) dessine un panneau compact
en police monospace, semi-transparent, par exemple en bas à gauche, avec une ligne par
famille : FPS/temps de trame, chunks/streaming/workers, triangles/appels de dessin, temps
simulation/streaming/maillage, position/chunk/biome/graine. La touche **F3** bascule
l'affichage (`GameApp::show_debug`) en jeu, y compris en pause et pendant le chargement
initial ; elle n'est pas active dans les menus. Le HUD de jeu normal reste inchangé.
Ajouter `F3` au tableau des commandes du README et aux notes de version.

**Tests.**

- `RenderStats` : un chunk avec de l'eau compte ses triangles dans la bonne catégorie ;
  `chunk_mesh_count` et les compteurs sont cohérents.
- `FrameMetrics` : moyenne et maximum stables sur une suite de durées connues.
- `DebugInfo` : fonction de formatage testée (libellés, valeurs, absence de NaN).
- Bascule F3 testée au niveau de l'état de l'application (sans GPU).
- Contrôle visuel headless 1280×720 et 960×540 : panneau lisible, sans chevauchement du
  HUD, valeurs non nulles pendant le chargement puis en jeu.

## 4. Fichiers touchés et nouveaux fichiers

| Fichier | Nature du changement |
| --- | --- |
| `engine/src/world/generator.rs` | façade `WorldGen`, choix de version (v1 figée / v2), constantes |
| `engine/src/world/generator/legacy.rs` | **nouveau** : générateur v0.2 figé |
| `engine/src/world/generator/climate.rs` | **nouveau** : climat, biomes, hauteur v2 |
| `engine/src/world/generator/caves.rs` | **nouveau** : grottes 3D et minerais |
| `engine/src/world/generator/structures.rs` | **nouveau** : plans, estampillage, coffres |
| `engine/src/world/stream.rs` | **nouveau** : pool de threads et canaux |
| `engine/src/world/mod.rs` | API streaming asynchrone, `is_water`, génération versionnée |
| `engine/src/voxel/block.rs` | 7 blocs, 7 tuiles, solidité/opacité/liquide |
| `engine/src/voxel/mesher.rs` | maillage eau séparé, faces d'eau |
| `engine/src/renderer/texture.rs` | peinture des nouvelles tuiles, alpha de l'eau |
| `engine/src/renderer/pipeline.rs` | pipeline eau transparent |
| `engine/src/renderer/mod.rs` | `water_meshes`, passe eau, `RenderStats` |
| `engine/src/renderer/shaders/scene.wgsl` | fragment eau (ou `water.wgsl`) |
| `engine/src/save/mod.rs` | `generator_version` dans `WorldHeader` (défaut 1) |
| `engine/src/core/perf.rs` | **nouveau** : statistiques de trame |
| `engine/src/physics/mod.rs` | (si besoin) helpers de déplacement en eau ; sinon inchangé |
| `game/src/player/mod.rs` | nage, vitesse/gravité réduites, minage des minerais |
| `game/src/chests.rs` | **nouveau** : état des coffres, butin déterministe |
| `game/src/inventory/mod.rs` | nouveaux objets, icônes, noms |
| `game/src/app/streaming.rs` | **nouveau** : runtime de streaming, repli synchrone |
| `game/src/app/session.rs` | coffres, interaction, streaming non bloquant |
| `game/src/app/mod.rs` | runtime de streaming, HUD F3, interface coffre, sauvegarde |
| `game/src/ui/mod.rs` | `chest_window`, `debug_overlay`, `DebugInfo` |
| `game/src/gameplay/save_game.rs` | `chests` additif dans `player.json` |
| `game/src/gameplay/creature.rs` | évitement de l'eau |
| `engine/tests/noop_shaders.rs` | validation du pipeline eau |
| `README.md`, `docs/*` | fonctionnalités, commandes, architecture, roadmap, vision |

## 5. Ordre de réalisation

Chaque étape laisse le projet compilable, testé et jouable ; aucune fonctionnalité n'est
fusionnée à moitié. Les étapes A à D se testent avec la génération synchrone existante ;
l'étape E déplace ensuite la génération sur threads, ce qui isole les régressions.

### Étape A — Biomes, climat et blocs de base

1. Geler le générateur v0.2 dans `legacy.rs` et ajouter `generator_version` à
   `WorldHeader`, `WorldGen` et `World`.
2. Écrire le générateur v2 : climat, poids de biomes, transitions, surfaces, arbres par
   biome, spawn protégé.
3. Ajouter `Sandstone` et les tuiles de surface nécessaires ; mettre à jour l'atlas et
   `Block`.
4. Mettre à jour les tests existants du générateur pour la v2 et ajouter les tests
   climat/biomes/spawn/golden v1.
5. Contrôle rapide en jeu : HUD affiche les nouveaux biomes en marchant.

**Sortie** : tous les tests passent ; un monde neuf montre les 5 biomes ; un monde v0.2
chargé garde son terrain d'origine.

### Étape B — Eau, rivières, lacs, rendu transparent, nage

1. Ajouter `Block::Water`, `is_liquid`, `is_water`, l'alpha dans l'atlas et le maillage
   eau.
2. Ajouter le pipeline transparent, `water_meshes`, la passe eau et le test `noop`.
3. Générer mer, rivières et lacs dans le générateur v2 ; ordre de génération final.
4. Ajouter la physique de nage au joueur, les règles de ciblage/pose et l'évitement de
   l'eau par les créatures.
5. Tests : maillage eau, génération hydrographique, nage, interaction, `noop`.

**Sortie** : on nage dans un lac ou une rivière, on sort sur la berge, l'eau est
transparente et les tests moteur/jeu passent.

### Étape C — Grottes et minerais

1. Ajouter les bruits 3D, le creusement des grottes avec toutes les protections.
2. Ajouter les 4 blocs de minerai, leur génération en filons, les objets bruts et les
   icônes.
3. Adapter le minage, les sons, l'affichage du bloc visé.
4. Tests : grottes, minerais, minage, déterminisme.

**Sortie** : une grotte contient des filons des quatre minerais ; miner un filon donne le
bon objet.

### Étape D — Structures, coffres et butin

1. Écrire le placement par régions et l'estampillage multi-chunks (ruines, camps,
   villages).
2. Ajouter `Block::Chest`, le module `chests.rs`, les tables de butin déterministes.
3. Ajouter l'interface de coffre, l'interaction clic droit, le lâcher du contenu à la
   casse.
4. Étendre `GameSave` avec `chests` (additif) et les tests de compatibilité.
5. Tests : structures, frontières de chunks, coffres, butin, interface, sauvegarde.

**Sortie** : les trois types de structures existent, un coffre s'ouvre, se vide dans
l'inventaire et survit à une sauvegarde/rechargement.

### Étape E — Génération asynchrone

1. Rendre `WorldGen` `Sync` (retrait du `RefCell`), ajouter le test statique.
2. Écrire `world/stream.rs` (pool, canaux, `epoch`, arrêt propre) et les tests moteur.
3. Ajouter l'API de streaming asynchrone à `World` en gardant `update_streaming` pour le
   repli et les tests.
4. Intégrer `StreamingRuntime` dans `app`, `loading_step`, `update_session` et le
   chargement/déchargement des maillages.
5. Mesurer avant/après (temps de chargement initial et temps de trame à rayon 4 puis 8)
   et consigner les chiffres réels dans le compte rendu ; ajuster les budgets.

**Sortie** : chargement et déplacement fluides avec 4 workers, aucun résultat obsolète
appliqué, repli synchrone opérationnel, tests de déterminisme parallèle/séquentiel verts.

### Étape F — HUD debug F3 et statistiques

1. Ajouter `RenderStats`, `StreamStats` et `FrameMetrics`.
2. Ajouter `debug_overlay`, la bascule F3 et le formatage testable.
3. Tests et captures headless 1280×720 et 960×540.
4. Compléter les tests visuels (eau, biomes, grotte, structure, coffre, F3).

**Sortie** : F3 affiche des compteurs exacts et lisibles sans faire chuter les FPS de
façon visible.

### Étape G — Documentation, version et validation finale

1. Mettre à jour `README.md` (biomes, eau, grottes, structures, coffres, F3, formats de
   sauvegarde, tests, validation), `docs/ARCHITECTURE.md`, `docs/VISION.md`,
   `docs/ROADMAP.md` (cocher les points v0.3.0), les notes de release du workflow.
2. Passer la version à `0.3.0` dans `Cargo.toml`, resynchroniser `Cargo.lock`.
3. Lancer la validation complète : `cargo fmt --all -- --check`, `cargo check --workspace`,
   `cargo test --workspace --features astral-engine/noop --locked`, clippy (ne pas dégrader
   les compteurs : jeu 11/12, moteur 7/10), cibles Windows gnu et msvc,
   `cargo build --release -p aube-game --locked`, `astralith --version`.
4. Test de fumée headless de la release : nouveau monde, biomes, lac/rivière, nage,
   grotte et minerai, structure et coffre, F3, sauvegarde/rechargement.
5. Commit, tag `v0.3.0` et release GitHub uniquement après accord explicite de
   l'utilisateur, avec des notes de version rédigées comme pour la v0.2.0.

## 6. Compatibilité et sauvegardes

| Élément | v0.2.0 | v0.3.0 |
| --- | --- | --- |
| `world.json` | `version`, `name`, `seed`, `saved_at`, `block_count`, `blocks_crc32`, `time_of_day` | ajoute `generator_version` (défaut 1) |
| `blocks.bin` | magie `AUBEBLK1`, entrées `(x, y, z, id u16)` | inchangé ; nouveaux ids 10..=16 |
| `player.json` | `player`, `creatures` | ajoute `chests` (défaut vide) |
| Ancien monde | générateur v0.2 | conserve le générateur historique v1 |
| Nouveau monde | — | générateur v2 |
| Configuration | `aube_config.toml` | inchangée (aucune nouvelle clé obligatoire) |

Tests dédiés : chargement d'une sauvegarde v0.1.x et v0.2.x sans panne, conservation du
terrain d'origine pour un monde ancien, sauvegarde/rechargement d'un monde v0.3 avec
coffres, blocs modifiés et heure.

## 7. Tests et validation

### Cible de tests

- Ajouter une quarantaine de tests ciblés (moteur et jeu) : climat et biomes, eau et
  nage, grottes et minerais, structures et frontières, coffres et butin, compatibilité,
  streaming asynchrone, statistiques et formatage F3.
- Les 207 tests existants restent verts (adaptés seulement quand une API change).
- La suite complète doit rester rapide (les tests de threads utilisent 1 à 2 workers et
  des positions proches).

### Commandes de validation finale

```text
cargo fmt --all -- --check
cargo check --workspace --locked
cargo test --workspace --features astral-engine/noop --locked
cargo clippy --workspace --all-targets --features astral-engine/noop --locked
cargo check --workspace --locked --target x86_64-pc-windows-gnu
cargo check --workspace --locked --target x86_64-pc-windows-msvc
cargo build --release -p aube-game --locked
./target/release/astralith --version
```

### Contrôles headless (Xvfb + Mesa lavapipe)

Captures 1280×720 et 960×540 :

- menu principal et écran des mondes (vignettes inchangées) ;
- forêt et clairière, désert, montagnes, plage et mer ;
- rivière et lac, vue sous l'eau et nage ;
- grotte avec filons de charbon, fer, cuivre et or ;
- ruine, camp et village ; coffre ouvert avec interface ;
- HUD F3 activé et désactivé ;
- sauvegarde, retour au menu, rechargement.

Non vérifiés dans le conteneur : carte graphique réelle, Windows physique, sortie audio
réelle. Ces limites restent indiquées dans le README.

## 8. Risques et parades

| Risque | Parade |
| --- | --- |
| Anciens mondes au terrain modifié par le nouveau générateur | `generator_version` + générateur v1 figé + golden test |
| Spawn dans l'eau ou sur une falaise selon le seed | clairière protégée et test sur 50 seeds |
| Eau qui perce ou flotte au-dessus de grottes | toit minimal sous l'eau et les côtes, ordre de génération, tests de colonne |
| Artefacts de transparence de l'eau | rendu après les entités, sans écriture de profondeur, sans culling, face supérieure abaissée, contrôle visuel |
| Structures coupées aux frontières de chunks | plan recalculé par région et estampillé dans chaque chunk, test d'égalité chunk isolé / zone entière |
| Collision entre structures ou avec le spawn | marge de 20 blocs dans la région, 24 blocs autour du spawn |
| Coffres perdus ou dupliqués après sauvegarde | état `Chests` unique par position, sauvetage additif, tests de rechargement et de casse |
| `WorldGen` non `Send`/`Sync` ou résultat non déterministe | retrait du `RefCell`, test statique, comparaison octet pour octet threads/synchrone |
| Threads bloqués à la fermeture ou en changeant de monde | arrêt par canal et `JoinHandle` dans `Drop`, test dédié, repli synchrone |
| Régressions de performance (mémoire, chargement, trame) | hauteur 64 conservée, budgets par trame, mesure avant/après à l'étape E, HUD F3 |
| Périmètre trop large pour un seul jalon | hors périmètre explicite : eau statique, pas de noyade, pas de fusion, pas de donjon |

## 9. Définition de « terminé » pour la v0.3.0

- Les cinq lignes de la section v0.3.0 de `docs/ROADMAP.md` sont cochées et vérifiées en
  jeu, pas seulement par des tests.
- Les 207 tests existants et les nouveaux tests passent avec `--locked` ; clippy ne
  dépasse pas les compteurs de la v0.2.0.
- Les cibles Windows gnu/msvc compilent et la release Linux se construit.
- Les contrôles visuels headless sont faits aux deux tailles d'écran.
- Un monde v0.2.0 se charge toujours avec son terrain d'origine ; un monde v0.3.0 se
  sauvegarde et se recharge avec ses coffres.
- `README.md`, `docs/ARCHITECTURE.md`, `docs/VISION.md`, `docs/ROADMAP.md` et les notes de
  release sont à jour ; la version est `0.3.0`.
- Les chiffres de performance avant/après génération asynchrone sont réellement mesurés et
  reportés, sans promesse non vérifiée.
