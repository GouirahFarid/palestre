# D-018 — Tournoi : toutes les paires, des deux côtés

- **Identifiant :** D-018
- **Date :** 2026-12-22
- **Auteurs :** Chaimae Faris
- **Statut :** adoptée
- **Commits concernés :** `624c2eb` (proposition), `8ff8cc1` (tournoi dans `arena`), `75c87e5` (`hoarder` et `sweeper`), `60eaadc` (`palestre tournament`), `2595d4e` (documentation)

## 1. Contexte

Le bonus du README (§6) s'appelle « arène complète et simulation de tournois » : simuler des matches et « organiser
des compétitions de stratégie en local ». L'arène existe (D-010, D-011), et `palestre match` joue un match entre deux
agents. Il manque la compétition : pour savoir si une stratégie est meilleure qu'une autre, un match ne suffit pas.

Trois choses faussent un match isolé :

- **le côté.** L'agent 0 part de la case `A` et joue en premier à chaque tour (E.2) ; l'agent 1 part de `B`. Les deux
  places ne se valent pas, et la carte n'est pas symétrique ;
- **la graine.** Un agent qui appelle `RAND` ne fait pas le même parcours d'une graine à l'autre (D-010) ;
- **la carte.** Une stratégie peut être bonne sur une carte ouverte et mauvaise entre des murs.

Il faut aussi des adversaires : le dépôt n'a que deux agents, l'inerte et le récolteur.

## 2. Options envisagées

### Option A — un script qui appelle `palestre match` en boucle
Un script shell lance `palestre match` pour chaque paire et lit « vainqueur : agent 0 » dans la sortie.

Compromis : aucune ligne de Rust. Mais le classement dépendrait du texte affiché par une autre commande, rien n'en
serait testable par `cargo test`, et le sujet demande du Rust.

### Option B — toutes les paires, des deux côtés, dans la crate `arena`
Une fonction `arena::tournament` joue, pour chaque carte et chaque graine, chaque paire ordonnée d'agents : `(i, j)`
puis `(j, i)`, donc chacun des deux côtés. Elle rend la liste des matches et un classement. `palestre tournament`
l'appelle et affiche le tableau.

Compromis : `n × (n − 1) × cartes × graines` matches, donc un coût quadratique en nombre d'agents. En échange, personne
n'est favorisé par le tirage, il n'y a pas de tirage, et un match nul (E.5 en prévoit) ne pose aucun problème.

### Option C — élimination directe
Un tableau à élimination : le perdant sort.

Compromis : moins de matches. Mais il faut décider qui rencontre qui au premier tour, donc un tirage ou un ordre
d'inscription qui pèse sur le résultat ; un match nul demande une règle de plus ; et un seul mauvais match élimine.

### Option D — jouer les matches dans plusieurs threads
Les matches sont indépendants : on pourrait en lancer plusieurs à la fois.

Compromis : plus rapide sur un gros tournoi. Mais il faudrait remettre les résultats dans l'ordre pour que le tableau
reste le même d'une fois à l'autre, et rien ne montre aujourd'hui que le tournoi est lent.

## 3. Ce que l'assistant IA a proposé

L'option B, en séquentiel, avec ces choix :

- **le match du tournoi est exactement `arena::play`.** Le tournoi n'ajoute aucune règle : il choisit qui joue, sur
  quelle carte, avec quelle graine, et il compte. Un test rejoue chaque match du tournoi avec `arena::play` seul et
  compare ;
- **les points :** 2 pour une victoire, 1 pour un nul, 0 pour une défaite. Chaque match distribue donc toujours 2
  points, et un nul vaut exactement une demi-victoire. Le barème 3-1-0 du football récompense le risque ; ici rien ne
  le justifie ;
- **le départage,** dans l'ordre : les points, puis la somme des `carried` finaux, puis la somme des `energy` finales.
  Ce sont les deux critères de E.5, dans le même ordre. À égalité complète, les agents **partagent le même rang** :
  comme en E.5, ni le nom ni l'ordre d'inscription ne départagent ;
- **les graines :** `--seeds N` joue les graines `0` à `N − 1`. La graine d'un match est écrite dans son résultat, pour
  pouvoir le rejouer seul avec `palestre match --seed` ;
- **les agents :** des fichiers `.pbc`, comme pour `palestre match`. Le nom d'un agent est le nom de son fichier sans
  l'extension ; deux fichiers de même nom sont refusés ;
- **deux agents de plus,** écrits en agon : `hoarder`, qui ne mange que pour survivre puisque le vainqueur se décide
  sur `carried`, et `sweeper`, qui balaie la grille ligne par ligne au lieu d'errer.

Les tests proposés, dans `crates/arena/tests/tournament.rs` :

1. les mêmes entrées donnent le même tournoi, deux fois de suite ;
2. le nombre de matches vaut `n × (n − 1) × cartes × graines`, et chaque paire se rencontre des deux côtés ;
3. chaque match du tournoi est égal à ce que rend `arena::play` avec les mêmes programmes, la même carte et la même
   graine ;
4. le total des points vaut deux fois le nombre de matches, et pour chaque agent gagnés + nuls + perdus = joués ;
5. inscrire les agents dans un autre ordre ne change le bilan d'aucun d'eux ;
6. deux agents au programme identique finissent avec le même bilan ;
7. des agents à égalité complète partagent le même rang.

Et un test de la ligne de commande : le tableau affiché, et le refus de moins de deux agents.

L'assistant a ensuite écrit le code (`crates/arena/src/tournament.rs`, `crates/palestre/src/tournament.rs`, la
sous-commande dans `main.rs`), les deux agents (`agents/hoarder.agon`, `agents/sweeper.agon`) et les tests. Deux écarts
à cette proposition, et trois erreurs de sa part, toutes sur les règles du jeu et non sur le code du tournoi :

- un huitième test, `fewer_than_two_entrants_play_nothing` : la fonction de la crate accepte zéro ou un inscrit et ne
  joue rien. C'est la ligne de commande qui en exige deux ;
- `--details` n'était pas dans la proposition : une ligne par match, avec sa carte et sa graine ;
- première erreur : le commentaire du premier `hoarder` disait qu'errer ne coûte rien de plus qu'attendre. C'est faux :
  un `MOVE` réussi coûte 1 d'énergie en plus du tour (E.4). L'assistant l'a vu en lisant le résultat d'un match, où
  l'agent mourait au tour 73 au lieu de dépasser le tour 100. `hoarder` attend maintenant sous 30 d'énergie ;
- deuxième erreur : un test affirmait que l'agent inerte ne gagne jamais. Il a échoué : sur une petite carte et avec
  peu d'énergie, l'inerte survit à ceux qui s'épuisent à marcher, et un mort lâche tout ce qu'il porte (E.5). Le test
  ne dit plus qui gagne ;
- troisième erreur, même cause : un test attendait les rangs `1, 1, 3` pour deux programmes identiques et un inerte. Ils
  valaient `1, 2, 2`, l'inerte étant premier. Le test accepte maintenant les deux, et vérifie seulement que les deux
  programmes identiques partagent leur rang.

Dans les trois cas c'est le test ou l'agent qui a été corrigé, pas le tournoi.

Ce que l'assistant a lancé, et ses résultats : `cargo test --workspace` passe (312 tests, soit 11 de plus : 8 dans
`crates/arena/tests/tournament.rs`, 3 dans `crates/palestre/tests/cli_tournament.rs`), `cargo clippy --workspace
--all-targets -- -D warnings` et `cargo fmt --check` aussi. Les trois agents écrits en agon passent `palestre verify`
(« aucune faute structurelle possible »). Un tournoi des quatre agents sur 50 graines, soit 600 matches, prend 0,2 s
sur la machine de développement : c'est la mesure qui écarte l'option D pour l'instant. Sur 5 graines et la carte par
défaut, le classement est `sweeper` (48 points), `hoarder` (40), `harvester` (32), `idler` (0).

Ce que ces tests ne montrent pas : que le barème 2-1-0 et le départage choisis sont « justes ». Ce sont des
conventions ; les tests vérifient qu'elles sont appliquées, et que ni le nom ni l'ordre d'inscription ne comptent.

Ce que nous en avons vérifié, le 24 décembre sur `master` (`5caadb7`), en relançant les commandes avec l'assistant :
les 8 tests de `crates/arena/tests/tournament.rs` et les 3 de `crates/palestre/tests/cli_tournament.rs` passent. Le
tournoi des quatre agents sur 5 graines (60 matches), lancé deux fois avec `--details`, écrit deux sorties identiques
à l'octet près, et le classement est celui annoncé plus haut : `sweeper` 48 points, `hoarder` 40, `harvester` 32,
`idler` 0. Une ligne prise dans `--details` (graine 3, `harvester` contre `hoarder` : `hoarder` gagne, porté 0 à 6) a
été rejouée seule avec `palestre match --seed 3` : même vainqueur, même charge.

## 4. Ce que nous avons décidé, et pourquoi

Nous retenons l'option B, en séquentiel : chaque paire d'agents se rencontre des deux côtés, sur chaque carte et
chaque graine. Les points sont 2, 1 et 0 ; le départage suit E.5 (points, puis `carried`, puis `energy`) ; deux agents
à égalité complète partagent leur rang.

Les trois choses qui faussent un match isolé (section 1) sont traitées une par une : le côté, parce que chaque paire
joue `(i, j)` puis `(j, i)` ; la graine et la carte, parce qu'on en joue plusieurs. Il n'y a aucun tirage, donc
personne à favoriser, et un match nul ne demande aucune règle de plus.

Le tournoi n'ajoute aucune règle du jeu : un match du tournoi est exactement `arena::play`. C'est ce qui le rend
défendable : `a_tournament_match_is_exactly_a_match_of_the_arena` rejoue chaque match seul et compare, et une ligne de
`--details` se rejoue à la main avec `palestre match --seed`.

Les autres options : un script (A) ferait dépendre le classement du texte affiché par une autre commande, et rien n'en
serait testable par `cargo test`. L'élimination directe (C) demande de décider qui rencontre qui, et un seul mauvais
match élimine. Les threads (D) ne répondent à aucun besoin mesuré : 600 matches prennent 0,2 s.

### Les tests qui prouvent le bonus

Les huit tests de `crates/arena/tests/tournament.rs` (même entrée, même tournoi ; chaque paire des deux côtés ; chaque
match égal à `arena::play` ; les totaux ; ordre d'inscription sans effet ; programmes identiques, même bilan et même
rang ; un tournoi d'agents inertes, que des nuls ; moins de deux inscrits) et les trois de
`crates/palestre/tests/cli_tournament.rs`.

Nous en acceptons les limites :

- le coût est quadratique en nombre d'agents ;
- le barème 2-1-0 et le départage sont des conventions : les tests vérifient qu'elles sont appliquées, pas qu'elles
  sont justes ;
- quatre agents seulement, dont deux écrits pour l'occasion : le classement dit peu de chose sur ce qu'est une bonne
  stratégie ;
- l'agent inerte peut gagner sur une petite carte. C'est une conséquence de E.5 (un mort lâche ce qu'il porte), pas
  un défaut du tournoi, et c'est le tournoi qui nous l'a appris.

## 5. Ce qui nous ferait changer d'avis

Un tournoi qui devient lent, avec beaucoup d'agents ou de graines : on passerait aux threads de l'option D, en
remettant les résultats dans l'ordre, avec un test qui compare le tableau à celui de la version séquentielle.

Un classement qui change quand on change de graines (les graines 0 à 4, puis 5 à 9) : le nombre de graines par défaut
serait trop petit pour conclure, et il faudrait afficher l'écart entre les séries plutôt qu'un seul tableau.

Un barème imposé par le sujet ou convenu avec les autres groupes : on s'alignerait. Le barème tient en deux constantes, `WIN` et `DRAW`, en
tête de `crates/arena/src/tournament.rs`.

## Historique

- 2026-12-22 — proposée.
- 2026-12-24 — adoptée. Sections 4 et 5 rédigées avec l'assistant, à partir de ce que la section 3 a mesuré.
- 2026-12-24 — vérifications relancées sur `master` et consignées en fin de section 3.
