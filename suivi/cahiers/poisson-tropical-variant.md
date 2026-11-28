# Cahier : le poisson tropical jamais tiré sauvegarde `Variant: 0`

Contexte (mesure 94). Un poisson tropical dont le tirage n'a pas couru (apparition sans `finalizeSpawn`) : vanilla sauvegarde `Variant` = 0, nous n'écrivons pas la clé. Jar (`TropicalFish`) : `defineSynchedData` pose `DEFAULT_VARIANT` (motif KOB, teinte WHITE, WHITE : l'entier empaqueté est 0 ; relis `getPackedId` pour le confirmer) ; `addAdditionalSaveData` écrit TOUJOURS `Variant` (le `Variant.CODEC`, un entier) ; `readAdditionalSaveData` relit avec ce défaut. Chez nous : `behaviours/variant.rs:150` déclare le champ `Variant` du poisson avec `owner: Some(owner::<WholeVariant>)` (l. 170-177, `write_wide`) : il ne s'applique qu'aux entités qui portent `WholeVariant`, composant posé par le tirage (`spawn_draw.rs`, `Store::Wide`, l. 210) ou par une lecture NBT (`variant.rs:193`). Sans tirage, ni `Wide` ni `WholeVariant` : la clé n'existe pas. Cause tranchée par lecture ; non testée au banc.

Fichiers :
- `crates/horizon-ecs-proto/src/cow/species.rs` (nouveau bit de classe dans `tag`, près de `TADPOLE` l. 218, et son attribution l. 383-385 à l'espèce poisson tropical, comme `S::Tadpole`) ;
- `crates/horizon-ecs-proto/src/nbt_fields/common.rs` (une ligne dans `TAGGED_DEFAULTS` l. 134-158 : clé `Variant`, défaut entier 0, gate = le poisson n'a pas `WholeVariant`).

Modèle : `common.rs:156` (`FromBucket` du têtard : un défaut par bit de classe) et `common.rs:162-165` (`tagged_of` ; vérifie que le défaut n'est pas écrit quand un champ a déjà écrit la même clé : lis le code qui consomme `tagged_of` ; si ce n'est pas garanti, le `gate` doit exclure `WholeVariant`, comme ci-dessus).

Interfaces :
1. Bit `TROPICAL` (valeur libre suivante) ; attribué par le même test que `S::Tadpole` (par le type d'espèce, pas par un nom en chaîne dans un système).
2. `Tagged { tag: tag::TROPICAL, key: "Variant", default: <entier 0>, gate: sans WholeVariant }` ; une petite fonction `default` et une `gate` dans `common.rs`.
3. Vérifier à la lecture : un poisson tiré (avec `WholeVariant`) n'écrit pas la clé deux fois ; la lecture NBT d'un `Variant` ne change pas.

Tests : banc `mesure/comp` : `SP=tropical_fish BOXES=spawn,save,savea,saveb PORT=<libre> python3 drv3.py fidXX s_fid.py tropical_fish` puis `vanilla`, `fsave.py tropical_fish fidXX` : le NBT d'un poisson sans tirage porte `Variant: 0`, celui d'un poisson tiré garde son entier (N = 10). Le coordinateur compile et lance.

Fin : `Variant` identique à vanilla pour les deux cas ; compilation sans avertissement nouveau ; rapport de 6 lignes au plus. Environ 15 lignes. Difficulté : faible. Note : `Variant: 0` est la vraie valeur du champ vanilla (`DEFAULT_VARIANT`), pas une valeur neutre inventée.

Interdits :
- toucher un autre fichier que ceux listés (besoin : `LEVER :`) ;
- ajouter une dépendance ; laisser un dossier `target` dans le worktree ; compiler ou lancer les tests (le coordinateur le fait, par `PKG=horizon-ecs-proto bash rb.sh`) ;
- nom d'espèce codé en dur dans un système ; cache par mob entre ticks ; valeur neutre à la place de l'absence d'un composant ; plus de 10 % de commentaires ; plus de 300 lignes ajoutées d'un coup ; copier du code de Mojang dans le dépôt (le jar ne se commite pas) ; toucher `species/mod.rs` (sinon `LEVER :`).
