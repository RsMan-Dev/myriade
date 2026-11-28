# Cahier pour `codeur` : trois écarts de sons relevés au lot 8 (chat bébé, tortue, happy ghast monté)

Contexte : bancs `snd` du lot 8 (`suivi/fidelite.md`, mesure 84), 2 passes par côté. Jar : `runtime/vanilla-26.3/server-26.3.jar`. Chemins relatifs à `crates/horizon-ecs-proto/src/`. Trois lots indépendants, fichiers disjoints, chacun bien sous 300 lignes.

## Lot 1 : chat bébé, blessure et mort

Écart : le chat bébé blessé et tué joue `entity.cat.hurt` et `entity.cat.death` (2 et 2) ; vanilla joue `entity.baby_cat.hurt` et `entity.baby_cat.death` (2 et 2). L'ambiance est déjà verte (190 contre 188).
Cause au jar : `Cat.getHurtSound` et `Cat.getDeathSound` lisent `getSoundSet()` (`CatSoundVariant$CatSoundSet.hurtSound` / `deathSound`), et `getSoundSet` rend `babySounds` d'un bébé (`entity.baby_cat.*`, identique pour `classic` et `royal`), sinon `adultSounds`.
Fichiers : `entity_voice.rs` (`baby_voice`, lignes 39-52).
Modèle : `entity_voice.rs:39-52` : la renomination des bébés porc et poule par espèce ; `tear_down.rs:86-106` (`voice`) l'appelle déjà pour tout bébé (`GrowAt`), donc pour la blessure (`sound_slots.rs:44-49`) et la mort (`:52-56`).
À faire : ajouter le cas du chat : un son `entity.cat.<fin>` ou `entity.cat_royal.<fin>` d'un bébé devient `entity.baby_cat.<fin>` pour hurt, death, ambient, purr, purreow, stray_ambient, hiss, eat, beg_for_food (les noms existent tous dans `runtime/resources-myriade/registries.json`). `species/cat.rs:21-33` donne déjà `entity.baby_cat.*` pour l'ambiance (lot A) : ne pas renommer deux fois.
Test : `SP=cat BAB=',NoAI:1b,Age:-24000' BOXES=snd` : blessure et mort `entity.baby_cat.*` des deux côtés.

## Lot 2 : tortue, son de pas

Écart : `entity.turtle.shamble` 0 chez nous, 987 en vanilla (10 tortues adultes, 3000 ticks, avec IA). L'ambiance `entity.turtle.ambient_land` est verte (123 et 123, intervalle 200).
Cause au jar : `Turtle.playStepSound` joue `TURTLE_SHAMBLE_BABY` (bébé) ou `TURTLE_SHAMBLE` à volume 0,15 et hauteur 1 ; `Turtle.getSwimSound` rend les mêmes deux sons. La table `entity_voice.rs::step_of` (lignes 56-90) n'a pas la tortue.
Fichiers : `entity_voice.rs`.
À faire : une entrée tortue dans `step_of` (`entity.turtle.shamble`, `Q` = 0,15) ; le jeu bébé (`entity.turtle.shamble_baby`) par le même `baby_voice` ou un test d'âge, comme les autres espèces à pas redéfini. Vérifier au jar le volume de nage (`getSwimSound`) et si le pas se joue aussi dans l'eau ; ne pas coder de nom d'espèce dans le système de pas.
Test : `SP=turtle BAB='' BOXES=snd IDLE=3000`, compter `entity.turtle.shamble` ; attendu vanilla environ 490 par passe (987 sur 2).

## Lot 3 : happy ghast, lunettes du harnais

Écart : vanilla joue `entity.happy_ghast.harness_goggles_down` quand le premier passager monte (10 sur 2 passes de 5 ghasts) et `harness_goggles_up` quand le dernier descend (2 : un ghast tué avec passager par passe) ; chez nous 0 et 0. L'ambiance montée est verte (40 contre 41, intervalle x6 en place).
Cause au jar : `HappyGhast.addPassenger` : `if (!isVehicle()) playSound(HARNESS_GOGGLES_DOWN)` avant `super.addPassenger` ; `HappyGhast.removePassenger` joue `HARNESS_GOGGLES_UP` quand il ne reste aucun passager (relever la condition exacte au `javap -p -c`).
Fichiers : `behaviours/harness_worn.rs` (son noté « DOUTE » ligne 4) ou le point où `mount.rs` (`dismount` :260, `dismount_passenger` :281) ajoute et retire un passager ; choisir le moins intrusif, un seul fichier hors `mount.rs`.
À faire : au premier passager et au dernier départ, jouer le son à la position du ghast (volume 1, hauteur 1, source du ghast), sans nom d'espèce dans le système de monture : une paire de sons déclarée par l'espèce (paramètre), lue par la monture.
Test : `SP=happy_ghast BAB=',NoAI:1b,Passengers:[{id:"minecraft:pig",NoAI:1b,Silent:1b}]' BOXES=snd IDLE=3000` : 10 `goggles_down` et 2 `goggles_up` des deux côtés.

Fin : chaque écart devient vert au banc ; compilation sans erreur ni avertissement nouveau ; rapport de 10 lignes au plus ; `species/mod.rs` n'est pas touché.

Interdits :
- toucher un autre fichier que ceux de son lot (besoin : `LEVER :`), en particulier `species/mod.rs`, `goals.rs`, `myriade-engine` ;
- ajouter une dépendance ; laisser un dossier `target` dans le worktree ; lancer les tests unitaires `it` de `horizon-ecs-proto` ;
- nom d'espèce codé en dur dans un système ; cache par mob entre ticks ; plus de 10 % de commentaires ; plus de 300 lignes ajoutées d'un coup.
