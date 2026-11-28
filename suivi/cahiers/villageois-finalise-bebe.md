# Cahier : le villageois né de la reproduction porte `VillagerDataFinalized: 1b`

Contexte. Au jar 26.3, `Villager.getBreedOffspring` (javap, octets 112-115 : `aload 6; iconst_1; setVillagerDataFinalized`) crée l'enfant, lui donne type et métier `none`, puis pose le drapeau à VRAI. `Villager.addAdditionalSaveData` écrit `VillagerDataFinalized` (putBoolean). Seul le villageois porte cette clé (`AgeableMob`, `Animal.finalizeSpawnChildFromBreeding` et `Mob.finalizeSpawn` n'ont aucun drapeau de ce nom au jar : ne rien généraliser aux animaux). Chez nous la sauvegarde écrit l'octet d'après le composant marqueur `VillagerFinalized` ; `birth` ne le pose jamais, donc le bébé sauve `0b`. CAUSE CERTAINE (lecture du code ; geste non rejoué).

Fichiers : `crates/horizon-ecs-proto/src/behaviours/breed_love.rs` (seul).
Modèle : `give_item.rs:135-145` (même marqueur posé sur la créature neuve) ; `nbt_fields/villager_memories.rs:64-75` (l'écriture et la lecture du drapeau, à ne pas changer).
Interfaces :
1. Dans `birth` (breed_love.rs:78-109, commun à la naissance de `MAKE_LOVE` et à l'union forcée `BIRTH`), poser `crate::bridge::sync_a::VillagerFinalized` sur `baby`, après `inherit_type` (l.103).
2. Rien d'autre : `spawn_like` est aussi utilisé pour des espèces non villageoises : le marqueur ne se pose que par `birth`, qui ne sert qu'au villageois ; si `birth` sert à une autre espèce, rends `QUESTION :`.
Tests : bancs `mesure/comp` boîte `savea` sur villageois bébé (naissance par `MAKE_LOVE`) ; attendu `VillagerDataFinalized:1b` chez nous comme vanilla. Le coordinateur compile.
Fin : 1 ligne ajoutée ; rapport de 3 lignes. Difficulté pour Haiku : triviale. Doute : si la clé du bébé reste `0b` au banc, la naissance du banc passe par un autre chemin (`/summon` avec `Age:-24000` ne pose pas le drapeau en vanilla non plus).
Interdits :
- nom d espèce dans un système ; cache par mob entre ticks ; valeur neutre à la place de l absence d un composant ; plus de 10 % de commentaires ;
- toucher `species/mod.rs` (sinon `LEVER :`), ajouter une dépendance, laisser un dossier `target` dans le worktree ;
- compiler ou lancer les tests (le coordinateur compile par `PKG=horizon-ecs-proto bash rb.sh`) ; copier du code de Mojang (le jar ne se commite pas).
