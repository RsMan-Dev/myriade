# Cahier : le têtard grandit (`Age` compteur, conversion en grenouille, nourriture)

Contexte (mesure 94). Vanilla sauvegarde `Age` = un compteur de `Tadpole` qui MONTE d'un par tick (2, 14, 26, 37 sur quatre lectures) ; nous écrivons 0 : `nbt_fields/common.rs:135` (`AGEING`, défaut `zero_int`) et rien d'autre ne le fait vivre. Constat plus large : aucune croissance n'existe chez nous (aucune conversion en grenouille, aucune nourriture ; `spawn_finalize.rs:53` exclut le têtard de `Ageable`). Le point 1 suffit à la mesure ; les points 2-4 sont le comportement derrière. Cause tranchée par le jar ; non testée au banc.

Faits du jar (`javap -p -c -constants net.minecraft.world.entity.animal.frog.Tadpole`, relis chaque ligne) :
- champ `age` (int, 0 au départ) ; `ticksToBeFrog` = abs(-24000) = 24000 ;
- `aiStep` : côté serveur, si NON verrouillé (`isAgeLocked`), `setAge(age + 1)` chaque tick (ne dépend pas de la baby box ni du temps relatif) ;
- `setAge(n)` : `age = n`, puis si `age >= 24000` : `ageUp()` = conversion en `EntityType.FROG` (`convertTo` avec `ConversionParams.single(this, false, false)` ; la grenouille reçoit `finalizeSpawn` raison `CONVERSION`, `setPersistenceRequired`, `fudgePositionAfterSizeChange`, puis son `entity.tadpole.grow_up` à volume 0,15) ;
- `mobInteract` : objet dans le tag `frog_food` (la boule de slime) ET non verrouillé : `feed` = `usePlayerItem`, `ageUp(getSpeedUpSecondsWhenFeeding(24000 - age))` soit `age += secondes * 20` avec secondes = `floor((24000 - age) / 20 * 0.1)` (formule d'`AgeableMob.getSpeedUpSecondsWhenFeeding`, relis-la), des particules `happy_villager`, résultat SUCCESS ; sinon `AgeableMob.canUseGoldenDandelion` + `setAgeLocked` (verrou, `setAgeLockedData` remet `age` à 0, relis-le) ; sinon seau (`Bucketable.bucketMobPickup`, déjà fait par `HELD_SWAP`) ;
- sauvegarde : `addAdditionalSaveData` écrit `Age` (int) et `AgeLocked` (byte) ; `readAdditionalSaveData` les relit (`setAge`, `setAgeLocked`, donc la conversion si `Age >= 24000`) ; `saveToBucketTag`/`loadFromBucketTag` : les mêmes deux clés dans `bucket_entity_data`.

Fichiers :
- `crates/horizon-ecs-proto/src/species/tadpole.rs` (équiper le mécanisme, ajouter la règle de nourriture à côté de `HELD_SWAP` l. 50) ;
- un NOUVEAU module `crates/horizon-ecs-proto/src/behaviours/tadpole_age.rs` (déclaré dans `behaviours/mod.rs`, seule retouche permise ailleurs) ;
- `crates/horizon-ecs-proto/src/nbt_fields/creatures.rs` (`write_age` l. 384, `read_age` l. 581 : une branche pour le composant du nouveau module, ou un champ voisin ; `TAGGED_DEFAULTS` de `nbt_fields/common.rs:135` donne le 0 quand rien n'est posé : ne l'enlève pas).

Modèle : `cow/frame.rs:275-305` (`GrowAt` : une heure d'échéance sur la roue de temps, `crate::cow::after`, rien ne compte chaque tick) ; `age_lock.rs` (verrou : `AgeLocked(ticks restants)`) ; `hand_feed.rs:102` (nourrir avance l'échéance) ; `conversion.rs` (une conversion d'espèce déjà écrite : réutilise-la pour la grenouille, relis `conversion.rs:160`).

Interfaces :
1. N'UTILISE PAS `GrowAt` tel quel : son crochet (`grow_in`) fait une boîte de bébé et le suivi du parent, ce que le têtard n'est pas. Nouveau composant `FrogAt(u64)` (tick de la conversion, SparseSet) posé à l'apparition du têtard avec `now + 24000` ; une échéance sur la roue (`cow::after`) qui convertit ; AUCUN compteur par tick.
2. `Age` à l'écriture = `24000 - (FrogAt - now)` (borné à 0 .. 23999) ; verrouillé : la valeur figée (comme `AgeLocked(u64)` garde les ticks restants, ici garde l'âge). Lecture : `FrogAt = now + 24000 - Age` (convertir au tick suivant si `Age >= 24000`). `AgeLocked` : l'octet existe déjà dans `common.rs:136`, relie-le au verrou.
3. Nourriture (`slime_ball`, `FOOD` de `tadpole.rs:12`, tag d'objet `frog_food` : cherche si un module `type_tags` le fournit) : avance `FrogAt` de `secondes*20` ticks selon la formule du jar, consomme l'objet comme `hand_feed`, particules ; refus si verrouillé.
4. Conversion : réutilise `conversion.rs` ; la grenouille garde le nom, la persistance, la position ; son : `entity.tadpole.grow_up` volume 0,15. Si la grenouille de conversion demande une variante (`Frog.finalizeSpawn` raison CONVERSION : relis-le), rends `QUESTION :` ; ne l'invente pas.

Tests : banc `mesure/comp` : `SP=tadpole BOXES=spawn,save,feed PORT=<libre> python3 drv3.py fidXX s_fid.py tadpole` puis `vanilla` ; `Age` relu quatre fois à 12 ticks d'écart : vanilla 2, 14, 26, 37 ; Myriade doit monter du même pas. Avec une boule de slime : `Age` saute de la valeur de la formule ; à 24000 : une grenouille. Compiler par `PKG=horizon-ecs-proto bash rb.sh` (le coordinateur).

Fin : `Age` suit vanilla à 1 tick près, la nourriture et la conversion donnent les mêmes états (N = 10) ; coût au repos : une échéance par têtard, pas de compteur ; compilation sans avertissement nouveau ; rapport de 10 lignes au plus. Environ 120 lignes. Difficulté : moyenne à forte pour Haiku (conversion et verrou) ; le point 1 seul est facile et peut se livrer d'abord. Cause douteuse : la variante de la grenouille convertie et le détail du verrou (relire `setAgeLockedData`).

Interdits :
- toucher un autre fichier que ceux listés (besoin : `LEVER :`), en particulier `cow/frame.rs` (n'élargis pas `GrowAt`) ;
- ajouter une dépendance ; laisser un dossier `target` dans le worktree ; compiler ou lancer les tests (le coordinateur le fait, par `PKG=horizon-ecs-proto bash rb.sh`) ;
- nom d'espèce codé en dur dans un système ; cache par mob entre ticks ; valeur neutre à la place de l'absence d'un composant ; plus de 10 % de commentaires ; plus de 300 lignes ajoutées d'un coup ; copier du code de Mojang dans le dépôt (le jar ne se commite pas) ; toucher `species/mod.rs` (sinon `LEVER :`).
