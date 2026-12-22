# D-018 — Tournoi : toutes les paires, des deux côtés

- **Identifiant :** D-018
- **Date :** 2026-12-22
- **Auteurs :** Chaimae Faris
- **Statut :** proposée
- **Commits concernés :** *à compléter*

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

Ce que nous en avons vérifié : *à rédiger.*

## 4. Ce que nous avons décidé, et pourquoi

*À rédiger.*

## 5. Ce qui nous ferait changer d'avis

*À rédiger.*

## Historique

- 2026-12-22 — proposée.
