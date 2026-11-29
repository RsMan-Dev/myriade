# Vaches de génération en taïga enneigée (2 contre 9) : clos comme artefact du banc

État au 2026-11-29. Graine 12345.

## Ce qui est prouvé

- **Le tirage de génération n'est pas en cause.** Sans joueur près de la zone, sur 20×20 chunks, les comptes de vaches, moutons, cochons, poules, lapins, loups et renards sont égaux à ceux de vanilla. Notre génération est déterministe.
- **Le geste exact, avec le bot téléporté, reproduit l'écart.** Le geste : `tp` du bot en 672 −576, puis `forceload add 612 -636 732 -516` 0,5 s après. Nous obtenons 2 vaches, vanilla 9 (5 ou 6 dans une autre session). Sans le `tp`, nous obtenons 9, comme vanilla.
- **La décoration est pure : seul l'ordre des chunks change.** Biomes, graines et `placed_feature` sont identiques. 482 chunks sur 482 qui ont le même voisinage déjà décoré donnent exactement les mêmes blocs.
- **Vanilla décore une seule tâche `features` à la fois** (JFR `minecraft.ChunkGeneration`).
  - Les tickets `PLAYER_LOADING` sont limités à 4 en vol (`ThrottlingChunkTaskDispatcher`).
  - Les tickets FORCED (niveau 31) sont ajoutés d'un coup.
  - Vanilla entrelace donc les chunks forcés et ceux du joueur. Nous, nous décorons 57 chunks forcés d'affilée.
- **Vanilla varie beaucoup selon le minutage.** Entre la passe avec joueur et la passe sans joueur, 232 à 274 paires voisines sur 906 sont décorées dans l'autre ordre.

## Correctif essayé puis retiré

`combined_order` ou `rank_combined` simulait les deux sources de tickets ensemble. Il n'a pas tenu :

| Cas | Paires inversées | Vaches |
|---|---|---|
| Avec joueur, avant | 212 | 2 |
| Avec joueur, après | 177 | 2 |
| Sans joueur, avant | 36 | 9 |
| Sans joueur, après | 98 | 9 |

Il améliore un peu le cas avec joueur et dégrade le cas sans joueur. Une cause, sans joueur : `/forceload` passe chunk par chunk, et sur un tick rapide il arrive en 40 appels étalés.

L'ordre réel dépend de l'instant où le forceload tombe pendant la génération du joueur. Notre modèle, où tout finit d'un coup, ne le représente pas.

## Décision

L'écart ne touche que le geste du banc : un `tp` suivi d'un forceload pendant que la zone du joueur se génère. Le cas joueur seul (`vanilla_order`) et le cas forceload seul suivent vanilla.

Pour les vaches de génération, le banc doit :
- mesurer **sans `tp`**, avec le joueur loin et la zone forcée ;
- ou attendre la fin de la génération autour du joueur avant de lancer le forceload.

Il n'y a rien à corriger dans le moteur.
