# Cahier : les ragots (`Gossips`) du villageois ne sont pas sauvés

Contexte. Au jar 26.3, `Villager.addAdditionalSaveData` fait `store("Gossips", GossipContainer.CODEC, gossips)` : une liste de `GossipEntry` `{Target: uuid (int[4]), Type: string, Value: int}` (champs relevés par javap : `Target`, `Type`, `Value`), une par couple (joueur, type) non vide ; `GossipContainer(List)` à la lecture fait `getOrCreate(Target).entries.put(Type, Value)` sans borne. Types (`GossipType`) : `major_negative`, `minor_negative`, `minor_positive`, `major_positive`, `trading`. Chez nous : `nbt_fields/villager_memories.rs:26-35` écrit TOUJOURS une liste vide et la lecture jette le contenu ; l'état vit dans `behaviours/gossip.rs` (composant `Gossips { map: BTreeMap<u32,[i32;5]>, since }`, joueurs par identifiant réseau, `Kind::ALL` dans l'ordre des types ci-dessus). Un villageois qui a des ragots les perd donc à la sauvegarde (CAUSE CERTAINE par le code ; le jar confirme le format).
Difficulté : MOYENNE pour Haiku (conception d'un cas hors ligne, ~90 lignes, trois fichiers). À lui donner seulement avec les interfaces ci-dessous.

Fichiers :
- `crates/horizon-ecs-proto/src/nbt_fields/villager_memories.rs` (`write_gossips`, `read_gossips`) ;
- `crates/horizon-ecs-proto/src/behaviours/gossip.rs` (accesseurs ; champ ajouté) ;
- `crates/horizon-ecs-proto/src/player_uuids.rs` (un `Slot` et son bras dans `pose`).
Modèle : `nbt_fields/owners.rs:59,91,111` (lecture/écriture d'un uuid en `Tag::IntArray` de 4) ; `player_uuids::uuid_of` / `id_of` / `wait` / `join` (l.44-90) pour les joueurs hors ligne.
Interfaces :
1. Écriture : pour chaque (id, type) de valeur non nulle dans `Gossips`, un composé `{Target: IntArray(uuid de id), Type: "major_negative"...: Kind -> nom, Value: Int}` ; un joueur sans uuid (`uuid_of` None) est ignoré ; plus les entrées hors ligne (point 3). Pas de ragots : liste vide, comme aujourd'hui (le test de clé par défaut doit rester vert).
2. Lecture : pour chaque entrée valide (type connu, `Target` de 4 entiers, valeur non nulle), si `id_of(uuid)` rend un joueur, l'ajouter à `map` ; sinon la garder en hors ligne. Poser `since` comme `gossip::add` (l.80-93) le fait, et planifier la journée (`plan_day`) ; une entrée mal formée est ignorée, la clé reste acceptée.
3. Hors ligne : ajouter à `Gossips` un champ `offline: Vec<(u128, Kind, i32)>` (les deux constructeurs littéraux l.82 et l.144 prennent `..Default::default()`), écrit avec les autres ; `Slot::Gossip` dans `player_uuids.rs` (`wait` à la lecture, `pose` déplace les entrées de cet uuid vers `map` à `join`). Le composant ne disparaît (l.89-91, 173) que si `map` ET `offline` sont vides. La décroissance (`decay`, l.47) s'applique aussi à `offline`.
Tests : tests d'intégration existants `tests/it/regles_lot8_villageois.rs` ; bancs `savea`/`saveb` du villageois après un commerce : liste non vide chez nous comme vanilla (`Target` = uuid du bot, `trading` Value 1 attendu après un échange).
Fin : `Gossips` aller-retour identique (écriture puis lecture puis écriture) ; rapport de 6 lignes.
Doutes : (a) l'ordre des entrées de vanilla suit des `HashMap` : l'ordre n'est pas garanti, comparer en ensemble ; (b) si le coordinateur préfère indexer par uuid plutôt que par identifiant, le cahier change (refonte de `Gossips`) : non tranché ; (c) le test du banc vanilla pour `trading` n'a pas été relevé.
Interdits :
- nom d espèce dans un système ; cache par mob entre ticks ; valeur neutre à la place de l absence d un composant ; plus de 10 % de commentaires ;
- toucher `species/mod.rs` (sinon `LEVER :`), ajouter une dépendance, laisser un dossier `target` dans le worktree ;
- compiler ou lancer les tests (le coordinateur compile par `PKG=horizon-ecs-proto bash rb.sh`) ; copier du code de Mojang (le jar ne se commite pas).
