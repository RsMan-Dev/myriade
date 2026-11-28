# Cahier : `entity.experience_orb.pickup` n'est pas un son du serveur

Contexte (mesure 95). Au tick où une morue meurt, nous jouons 16 à 17 `entity.experience_orb.pickup`, vanilla 0. Faits du jar 26.3 (javap sur `ExperienceOrb`, `LivingEntity`, `Player`, `ServerPlayer`, et un balayage des octets de toutes les classes du jar) :
- le nom `EXPERIENCE_ORB_PICKUP` n'apparaît que dans `SoundEvents.class` : AUCUNE classe du serveur ne le joue. `ExperienceOrb.playerTouch` (si `takeXpDelay == 0` : le remet à 2, `Player.take(orbe, 1)`, `repairPlayerItems`, `giveExperiencePoints` du reste, `count--`, `discard` à 0) ne joue aucun son. Le son vanilla vient du client, à la réception du paquet `take_item_entity`. Le serveur vanilla n'envoie donc jamais ce son : 0 au banc quoi qu'il arrive.
- la goutte (rien à changer, déjà conforme) : `LivingEntity.dropExperience` ne donne que si `!wasExperienceConsumed` et (`isAlwaysExperienceDropper` ou (`lastHurtByPlayerMemoryTime > 0` et `shouldDropExperience` et la règle `mob_drops`)) ; `shouldDropExperience` = non bébé ; `ExperienceOrb.award` découpe le montant (`getExperienceValue`), tente la fusion `tryMergeToExisting` (tirage `nextInt`, orbes voisins du même `canMerge`) sinon crée un orbe. `loot.rs:415-433` et `orb.rs:177-205` le font déjà (condition `killed_by_player`).
CAUSE (certaine pour l'origine du son, non testée pour le nombre) : le serveur Myriade joue lui-même ce son, à deux endroits : `crates/myriade-engine/src/game/ecs/objets_orbes_tombants.rs:146` (`ecs_player_orbs`) et `crates/myriade-engine/src/game/network/lan_actions/pickups.rs:111` (`ecs_guest_orbs`), chacun un `self.audio.play("minecraft:entity.experience_orb.pickup", ...)` avec sa hauteur tirée. Le délai `xp_delay` (2 ticks, `item_entities.rs:121`) limite pourtant la cadence à un par 2 ticks et par joueur : 16 à 17 sons « au même tick » ne s'expliquent pas par ce code seul ; le banc compte peut-être sur une fenêtre de plusieurs ticks ou plusieurs joueurs (non vérifié : relire comment `fsnd.py` borne « le tick de la mort »). Écarté : la goutte (`killed_by_player` vrai ou faux, vanilla et nous égaux), la fusion (un orbe de 1 à 3 points tient en un seul orbe).

Fichiers :
- `crates/myriade-engine/src/game/ecs/objets_orbes_tombants.rs` (l. 143-146 : le tirage de hauteur et l'appel `audio.play`) ;
- `crates/myriade-engine/src/game/network/lan_actions/pickups.rs` (l. 109-111, idem).

Modèle : le même fichier, juste au-dessus (`add_pickup(Taken::Ecs { ... kind: "orb" } ...)`, l. 141 : le paquet de prise, qui fait jouer le son au client) et `host.hub.take_item(orb ..)` (pickups.rs l. 106) pour le joueur invité.

Interfaces :
1. Supprimer, dans les deux fonctions, le tirage de `random` / `pitch` et l'appel `self.audio.play(...)` du son `experience_orb.pickup` ; vérifier avec `grep` qu'aucune variable devient inutilisée (pas d'avertissement nouveau).
2. Avant de supprimer, vérifier que le paquet de prise d'objet est bien envoyé pour l'orbe dans les deux chemins (`add_pickup` avec `Collector::Player` ; `hub.take_item`), sans quoi le joueur n'entendrait plus rien : si l'un des deux manque, rends `QUESTION :` au lieu de supprimer.
3. Ne rien changer à `collect_orb`, `mending`, `give_experience_points`, ni au délai `xp_delay`.

Tests : banc `mesure/comp` : `SP=cod BOXES=death,snd PORT=<libre> python3 drv3.py fidXX s_fid.py cod` puis `vanilla`, `fsnd.py cod fidXX` : 0 `entity.experience_orb.pickup` côté serveur, comme vanilla (N = 12) ; le joueur reçoit toujours son XP (`XpTotal` identique) et le paquet de prise. Le coordinateur compile et lance (`cargo` du moteur, pas `rb.sh` de l'ECS).

Fin : 0 son de ramassage d'orbe émis par le serveur ; `XpTotal` inchangé ; compilation sans avertissement nouveau ; rapport de 6 lignes au plus. Environ 10 lignes en moins. Difficulté : faible. Douteux : le décompte 16-17 (voir plus haut) ; si le banc voit encore des sons après la suppression, la source est ailleurs : rends `QUESTION :` avec le nom de la source relevé au paquet.

Interdits :
- toucher un autre fichier que ces deux (besoin : `LEVER :`), en particulier `horizon-ecs-proto` et `species/mod.rs` ;
- ajouter une dépendance ; laisser un dossier `target` dans le worktree ; compiler ou lancer les tests (le coordinateur le fait) ;
- nom d'espèce codé en dur ; cache par mob entre ticks ; valeur neutre à la place de l'absence d'un composant ; plus de 10 % de commentaires ; plus de 300 lignes ajoutées d'un coup ; copier du code de Mojang dans le dépôt (le jar ne se commite pas).
