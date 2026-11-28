# Cahier : volume de l'éclaboussure d'un objet (0,53 de trop peu)

Contexte (mesure 94). Les éclaboussures du butin sortent maintenant (12 sur 12), mais à 0,008-0,009 contre 0,015-0,016 chez vanilla, rapport constant 0,53. Jar : `Entity.doWaterSplashEffect` lit `getDeltaMovement` AU MOMENT de l'appel (`updateFluidInteraction`, dans `baseTick`, donc au début du tick) ; volume = `min(1, sqrt(vx^2*0,2 + vy^2 + vz^2*0,2) * 0,2)` (0,9 au lieu de 0,2 seulement avec un passager qui conduit : pas un objet) ; sous 0,25 le son `getSwimSplashSound`, sinon `getSwimHighSpeedSplashSound`. `ItemEntity.tick` : `Entity.tick` (baseTick, la mesure du fluide), puis gravité (`applyGravity`, 0,04), déplacement, `applyEffectsFromBlocks`, puis frottement `* 0,98` : la vitesse lue par `doWaterSplashEffect` est donc celle de la FIN du tick précédent. Chez nous `move_events.rs` (bloc l. 170-185 : `let [x, y, z] = s.v2;`) lit `v2`, la vitesse de DEUX lignes en arrière, choisie pour les créatures (`FluidState` y est en retard). Arithmétique : 0,0085/0,2 = 0,0425 contre 0,0155/0,2 = 0,0775 ; l'écart 0,035 vaut un tick de gravité d'objet (0,04 * 0,98), donc l'objet devrait lire `v1` (la ligne précédente), pas `v2`. Cause PROBABLE (arithmétique, non testée) ; l'autre candidat, `cur` (écart de deux ticks, 0,078), ne colle pas au rapport.

Fichiers :
- `crates/horizon-ecs-proto/src/move_events.rs` seul (l. 170-185 ; le drapeau `b.object || b.orb || b.tnt` existe déjà dans la boucle).

Modèle : le bloc lui-même ; `s.v1`, `s.v2` et leur rotation l. 190 (`(s.v2, s.v1) = (s.v1, cur)`).

Interfaces :
1. Dans l'éclaboussure : `[x, y, z] = if objet { s.v1 } else { s.v2 }` où objet = `b.object || b.orb || b.tnt` (le drapeau déjà lu au début de la boucle ; garde-le dans une variable avant son usage).
2. Ne change ni la formule du volume ni la hauteur du son.
3. Ne touche pas la lecture des créatures (déjà vertes).

Tests : banc `mesure/comp` de la mesure 94 (morue tuée en eau, `entity.generic.splash` de source 8) : volumes 0,015-0,016 comme vanilla sur N = 12. Si l'écart reste, rends `QUESTION :` avec les trois vitesses (`v1`, `v2`, `cur`) relevées au tick de l'éclaboussure. Le coordinateur compile et lance.

Fin : volume dans la plage vanilla sur 12 essais ; compilation sans avertissement nouveau ; rapport de 5 lignes au plus. Environ 6 lignes. Difficulté : faible ; cause probable, pas certaine.

Interdits :
- toucher un autre fichier que `move_events.rs` (besoin : `LEVER :`) ;
- ajouter une dépendance ; laisser un dossier `target` dans le worktree ; compiler ou lancer les tests (le coordinateur le fait, par `PKG=horizon-ecs-proto bash rb.sh`) ;
- nom d'espèce codé en dur dans un système ; cache par mob entre ticks ; valeur neutre à la place de l'absence d'un composant ; plus de 10 % de commentaires ; plus de 300 lignes ajoutées d'un coup ; copier du code de Mojang dans le dépôt (le jar ne se commite pas) ; toucher `species/mod.rs` (sinon `LEVER :`).
