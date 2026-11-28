# Cahier : pas d'ambiance sur une créature morte

Contexte (mesure 94). `entity.cod.ambient` est joué au tick même de la mort chez nous, jamais chez vanilla. Jar : `Mob.baseTick` fait d'abord `LivingEntity.baseTick`, puis ne tire l'ambiance que si `isAlive()` (non retiré ET santé > 0) : `isAlive && random.nextInt(1000) < ambientSoundTime++` alors `resetAmbientSoundTime` et `playAmbientSound`. Une créature dont la santé est tombée à 0 plus tôt dans le tick, ou dont la mort est tenue (`Dying`), ne joue rien et ne tire pas non plus. Chez nous `behaviours/ambient_sound.rs` : la fonction `start` (l. 114-122) joue (`play`) à l'échéance armée sans aucune vérification de vie, et `play` (l. 80) non plus. Le cod a `interval: Some(120)` (`species/cod.rs:16`), donc une échéance est déjà sur la roue quand il meurt. Cause : le défaut de garde est certain ; que ce soit LE défaut de la mesure ne l'est pas tant que l'ordre des systèmes n'est pas lu (si la mort tombe dans le même tick APRÈS l'échéance, vanilla jouerait aussi). Non testé.

Fichiers :
- `crates/horizon-ecs-proto/src/behaviours/ambient_sound.rs` seul (`start` l. 114-122, et `play` l. 80-101 si d'autres appels l'utilisent : `grep -rn "ambient_sound::play"`).

Modèle : `cow/health.rs:449` (`Dying { health }`, SparseSet : une mort tenue) ; `Health` (`cow`), lu en `w.get::<Health>(e)`.

Interfaces :
1. En tête de `start` : si l'entité n'est pas en vie (`Health` <= 0, ou composant `Dying` présent), ne rien jouer et ne rien ré-armer (la mort est définitive pour la roue ; `stop` appelle `arm` : vérifie qu'il ne réarme pas un mort non plus).
2. Même garde dans `play` pour les appels extérieurs, sauf si un appelant légitime joue pour un mort (sons de mort : relis les appelants avant).
3. Vanilla ne tire pas l'aléa quand `!isAlive` : ne consomme pas `Rng` dans ce cas.
4. Si, la garde posée, le banc voit encore le son au tick de la mort, c'est l'ordre des systèmes (échéance de roue avant la résolution des dégâts du même tick) : rends `QUESTION :` avec l'ordre relevé (`cow/health.rs` ligne du système de dégâts, appel de la roue) ; ne réordonne pas le planificateur.

Tests : banc `mesure/comp` : `SP=cod BOXES=snd,death PORT=<libre> python3 drv3.py fidXX s_fid.py cod` puis `vanilla`, `fsnd.py cod fidXX` : aucun `entity.cod.ambient` entre le tick de la mort et la disparition (N = 12) ; le rythme de l'ambiance d'une créature vivante reste inchangé. Le coordinateur compile et lance.

Fin : zéro ambiance sur 12 morts ; compilation sans avertissement nouveau ; rapport de 6 lignes au plus. Environ 10 lignes. Difficulté : faible ; cause douteuse sur l'ordre (point 4).

Interdits :
- toucher un autre fichier que `ambient_sound.rs` (besoin : `LEVER :`) ;
- ajouter une dépendance ; laisser un dossier `target` dans le worktree ; compiler ou lancer les tests (le coordinateur le fait, par `PKG=horizon-ecs-proto bash rb.sh`) ;
- nom d'espèce codé en dur dans un système ; cache par mob entre ticks ; valeur neutre à la place de l'absence d'un composant ; plus de 10 % de commentaires ; plus de 300 lignes ajoutées d'un coup ; copier du code de Mojang dans le dépôt (le jar ne se commite pas) ; toucher `species/mod.rs` (sinon `LEVER :`).
