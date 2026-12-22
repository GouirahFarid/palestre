# D-020 — Fuzzing différentiel : notre machine sert d'oracle

- **Identifiant :** D-020
- **Date :** 2026-12-22
- **Auteurs :** Chaimae Faris
- **Statut :** proposée
- **Commits concernés :** *à compléter*

## 1. Contexte

Le bonus du README (§6) : « test automatisé confrontant votre exécuteur à celui d'un autre groupe pour détecter les
cas de divergences subtiles ».

Ce que nous avons déjà pour comparer deux machines :

- le corpus public (65 cas) et nos cas `interop/` (D-005) : des cas écrits à la main, un par clause visée. Ils ne
  trouvent que les erreurs auxquelles quelqu'un a pensé ;
- `palestre corpus --server` et le `Remote` de la crate `corpus` : rejouer un cas contre un serveur `palestre exec`,
  le nôtre ou celui d'un autre groupe, et dire la première différence (D-007) ;
- des générateurs de programmes, mais dans des fichiers de test (`crates/vm/tests/props.rs`,
  `crates/verify/tests/soundness.rs`) : ce sont des stratégies `proptest`, inutilisables depuis le binaire, et
  `proptest` n'est qu'une dépendance de test.

Il manque donc : fabriquer des programmes en nombre, les faire tourner des deux côtés, et rendre une divergence sous
une forme que l'autre groupe peut rejouer sans notre code.

Une contrainte pèse sur tout le reste : à la date de cette fiche, **nous n'avons accès au serveur d'aucun autre
groupe**. L'outil doit donc pouvoir être éprouvé sans eux, et servir le jour où un serveur est joignable.

## 2. Options envisagées

### Option A — `cargo-fuzz`, avec une cible qui parle au serveur distant
Le dépôt a déjà trois cibles `cargo-fuzz` (D-012). Une quatrième exécuterait chaque entrée dans notre VM et sur le
serveur distant.

Compromis : le guidage par couverture est le point fort de `libFuzzer`. Mais la couverture mesurée est celle de
**notre** code, pas celle du serveur d'en face, donc le guidage ne cherche pas leurs erreurs. Il faut la chaîne nightly,
le sujet ne la demande pas, et une entrée trouvée est une suite d'octets propre à `libFuzzer`, pas un cas rejouable par
`demo-exec.py`.

### Option B — une propriété `proptest` contre le serveur distant
Reprendre les stratégies existantes dans un test qui prend l'adresse du serveur dans une variable d'environnement.

Compromis : rien à écrire côté générateur, et la réduction du contre-exemple est gratuite. Mais c'est un test, pas un
outil : il ne tourne pas depuis le binaire livré, il échoue quand le serveur n'est pas là, et le contre-exemple
s'affiche en `Debug` Rust, que l'autre groupe ne peut pas rejouer.

### Option C — une commande `palestre fuzz`, un générateur à graine, des cas au format du corpus
Un générateur écrit à la main dans la crate `corpus`, tiré d'une graine explicite. Chaque programme tourne dans notre
VM, qui sert d'oracle : ce qu'elle fait devient le résultat attendu d'un `Case`, le type que `check_case` sait déjà
rejouer contre un `Backend`. Une divergence est réduite, puis écrite au format de `corpus/FORMAT.md`.

Compromis : un générateur de plus à écrire et à maintenir, sans guidage par couverture. En échange : aucune dépendance
nouvelle, le même cas se retrouve avec `--seed` et son numéro, et ce qui sort est un dossier `case.toml` /
`program.pbc` / `expected.json` que n'importe quel groupe rejoue avec le `demo-exec.py` du sujet.

### Option D — ne rien générer, échanger seulement des cas écrits à la main
C'est `interop/` (D-005).

Compromis : chaque cas est compris et documenté. Mais ce n'est pas du fuzzing, et on ne trouve que ce qu'on cherche.

## 3. Ce que l'assistant IA a proposé

L'option C, avec ces choix :

- **l'oracle est notre machine, pas la vérité.** Une divergence dit que les deux machines diffèrent, pas laquelle a
  tort. Chaque cas généré le dit dans sa `description`, et une divergence n'entre dans `interop/` qu'après lecture de
  la clause avec l'autre groupe (D-005) ;
- **une graine, un numéro, un cas.** Le cas numéro `i` de la graine `s` ne dépend que de `(s, i)` : on le retrouve seul,
  sans rejouer les précédents. L'aléa vient du `SplitMix64` de l'arène (D-010), écrit à la main, donc le même cas sort
  sur toute machine et après toute mise à jour. La crate `corpus` dépend pour cela de la crate `arena` ;
- **des programmes qui vont loin.** Des octets tirés au hasard fautent presque tous à la première instruction (43
  opcodes sur 256 valeurs, pile vide). Le générateur suit une hauteur de pile approchée et choisit surtout des
  instructions que la pile peut nourrir ; il pose des `JUMPDEST` et fait viser les sauts dessus ; il empile une adresse,
  un indice ou un décalage avant `LOADX`, `STOREX`, `CONSTX`, `JMPX`, `CALLX` et les décalages. Une petite part reste
  volontairement fausse : opérande hors bornes, octet quelconque, saut au hasard ;
- **des valeurs limites** dans les constantes, la mémoire et les réponses aux rappels : `0`, `±1`, `63`, `64`, `65`,
  `255`, `256`, `i64::MIN`, `i64::MAX` ;
- **le budget exact.** Après une première exécution qui consomme `g` de gaz, le cas rejoue le même programme avec un
  budget de `g` puis de `g − 1` : c'est la frontière de B.2, celle du cas public 016 ;
- **le chargeur aussi.** Un cas sur dix abîme l'en-tête d'un fichier valide (magie, version, drapeaux, nombres
  annoncés, octet en trop ou en moins). Le résultat attendu est le verdict de notre chargeur ;
- **les réponses aux rappels sont tirées pendant l'exécution de référence,** selon la question posée, puis écrites dans
  le cas. Un `SENSE` reçoit parfois une faute (K.3) ;
- **réduire avant de montrer.** Sur une divergence, l'outil ne garde que l'exécution fautive, puis retire les octets du
  programme un à un tant que les deux machines divergent encore de la même façon. Après chaque retrait, le résultat
  attendu est recalculé par notre VM : tout programme est un programme légitime, la réduction n'a donc pas à préserver
  sa structure ;
- **deux usages :** `palestre fuzz --server hôte:port` confronte en direct et s'arrête à la première divergence ;
  `palestre fuzz --emit dossier` écrit les cas sans serveur, pour un groupe qui ne peut que lancer `demo-exec.py` chez
  lui.

**Comment savoir que l'outil trouve quelque chose, sans autre groupe ?** Par des machines fausses fabriquées exprès
dans les tests, chacune étant notre VM modifiée en un point :

1. pour **chacun des 43 opcodes**, une machine qui le lit comme un autre opcode de même taille. Le fuzzer doit la
   trouver : cela montre que chaque opcode est réellement exécuté par des programmes générés ;
2. une machine qui remet la mémoire à son état initial sur une faute (E.2 dit que ce n'est pas son rôle) ;
3. une machine qui oublie l'action tentée quand une faute suit ;
4. une machine qui répond elle-même à `RAND` sans poser la question ;
5. un chargeur qui accepte un octet en trop, et un autre qui ignore l'octet `flags`.

Et les tests ordinaires :

6. la même graine et le même numéro donnent le même cas ; deux numéros donnent deux cas ;
7. tout cas généré passe dans notre VM, et contre notre serveur à travers TCP : zéro divergence ;
8. un cas écrit sur disque puis relu par `load_case` est égal au cas de départ ;
9. les quinze fautes d'exécution et le refus de chargement apparaissent tous parmi les résultats attendus ;
10. la réduction rend un cas plus petit qui diverge encore ;
11. la ligne de commande : `--emit`, puis `--server` contre notre propre serveur.

Les cas écrits par `--emit` seront aussi rejoués par le `demo-exec.py` du sujet, dans ses deux modes : c'est le lecteur
des autres groupes, pas le nôtre.

Trois limites, à écrire ici et dans la documentation :

- un fuzzing différentiel ne trouve que des **différences**. Une erreur commune aux deux machines reste invisible ;
- sans guidage par couverture, rien ne garantit qu'une valeur limite précise soit essayée (`i64::MIN / −1`, un décalage
  de 64). Le test 1 prouve qu'un opcode est exécuté, pas qu'il l'est avec chaque valeur ;
- **sans le serveur d'un autre groupe, le bonus n'est pas démontré jusqu'au bout.** Ce que nous pourrons montrer :
  l'outil, les machines fausses qu'il attrape, et zéro divergence entre notre VM et notre propre serveur.

Ce que nous en avons vérifié : *à rédiger.*

## 4. Ce que nous avons décidé, et pourquoi

*À rédiger.*

## 5. Ce qui nous ferait changer d'avis

*À rédiger.*

## Historique

- 2026-12-22 — proposée.
