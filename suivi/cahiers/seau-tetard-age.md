# Cahier : `Age` du seau de têtard, 20 chez nous contre 19 chez vanilla (non tranché)

Contexte. Jar : `Tadpole.aiStep` ajoute 1 à `age` à chaque tick sans verrou (`age = age + 1` puis `setAge`) ; `saveToBucketTag` écrit `Age` = ce champ et `AgeLocked` ; `addAdditionalSaveData` écrit le même `Age`. Chez nous `tadpole_age::age_of` (l.45-50) est utilisée par les DEUX chemins (`held_swap.rs:134` pour le seau, `nbt_fields/creatures.rs:394-396` pour la sauvegarde) : `age = 24000 - (FrogAt - now)` = ticks écoulés depuis la naissance (temps propre de l'entité, `Clock::of` = tick du monde moins son départ).
Faits de la mesure 95 : la sauvegarde donne `Age` 3, 15, 27, 39 des deux côtés en passe 1, et vanilla donne 2, 13, 26, 38 en passe 2 : vanilla varie d'un tick d'une passe à l'autre ; le seau a lu 20 chez nous, 19 chez vanilla. Comme la fonction est la même pour la sauvegarde (verte) et pour le seau, un décalage propre au seau n'existe pas dans notre calcul ; il resterait à l'ORDRE du tick (le seau part d'un paquet du joueur, traité entre deux ticks du serveur ou pendant l'un). Je n'ai pas relevé cet ordre au jar et ne l'ai pas mesuré : DOUTEUX, probablement du bruit d'un tick comme le 2/3 de vanilla.
Fichiers : aucun à modifier pour l'instant.
Modèle : aucun (mesure).
Interfaces : à MESURER D'ABORD : refaire le seau 12 fois par côté au même intervalle après l'invocation et comparer la loi de `Age` (min, max) des deux côtés. Si vanilla donne 19 ou 20 selon les essais, le décalage est du bruit : clore. Si vanilla donne toujours 19 et nous toujours 20 alors que la sauvegarde `data get` est égale : le seul ajustement admis est, dans `held_swap.rs:134` seulement, retrancher 1 (pas dans `age_of`, que la sauvegarde verte partage).
Tests : `mesure/comp` boîte `buck` (seau) et boîte de sauvegarde du têtard, N = 12.
Fin : rapport avec les deux lois ; une ligne de code au plus. Difficulté : triviale ; CAUSE DOUTEUSE (non tranchée).
Interdits :
- nom d espèce dans un système ; cache par mob entre ticks ; valeur neutre à la place de l absence d un composant ; plus de 10 % de commentaires ;
- toucher `species/mod.rs` (sinon `LEVER :`), ajouter une dépendance, laisser un dossier `target` dans le worktree ;
- compiler ou lancer les tests (le coordinateur compile par `PKG=horizon-ecs-proto bash rb.sh`) ; copier du code de Mojang (le jar ne se commite pas).
