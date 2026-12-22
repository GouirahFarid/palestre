# D-019 — Optimisations du compilateur `agon`, prouvées par test différentiel

- **Identifiant :** D-019
- **Date :** 2026-12-22
- **Auteurs :** Farid GOUIRAH
- **Statut :** proposée
- **Commits concernés :** *à compléter*

## 1. Contexte

Le bonus du README (§6) : « propagation de constantes, *peephole*, élimination de code mort, avec preuve
d'équivalence par test différentiel contre la version non optimisée ».

D-016 a mesuré ce que coûte notre génération de code : le récolteur compilé consomme de 39 à 72 % de gaz de plus que
le même récolteur écrit à la main en assembleur, et D-016 nomme trois causes :

- l'appel de `main` et son retour, 12 de gaz par tour ;
- un test `x != 0` devient `PUSHI16 0 ; EQ ; NOT` avant le `JZ`, soit 5 de plus que le `JZ` seul ;
- un appel de `bit(mask, d)` coûte 40 de gaz, contre 15 pour le même calcul écrit en ligne.

Le gaz est le temps de l'agent (invariant 6) : un agent qui dépasse 1000 par tour perd son tour. Ces trois coûts sont
donc le point de départ, plutôt qu'une liste d'optimisations prise dans un manuel.

La difficulté n'est pas d'émettre moins d'instructions, c'est de ne rien changer d'observable. Un programme `agon`
parle au monde par ses rappels (`sense`, `act`, `rand`), sa trace et sa mémoire : l'ordre et le nombre des rappels
font partie du résultat (annexe K, transcript).

## 2. Options envisagées

### Option A — ne rien optimiser
Compromis : aucun risque. Mais les trois coûts mesurés restent, et le bonus n'est pas fait.

### Option B — une passe *peephole* sur le texte assembleur généré
Chercher des suites d'instructions dans le texte (`PUSHI16 0 ; EQ ; NOT ; JZ L`) et les remplacer.

Compromis : indépendant du générateur. Mais une suite d'instructions ne dit pas d'où elle vient : il faut vérifier
qu'aucune étiquette ne tombe au milieu, et l'appel de fonction ne se voit plus du tout à ce niveau. Seule la deuxième
des trois causes s'y prête.

### Option C — optimiser pendant la génération, sur l'arbre
Le générateur de D-016 parcourt l'arbre ; il sait qu'il compile la condition d'un `if`, ou un appel à une fonction
dont le corps est une seule expression. Chaque optimisation est une décision locale dans ce parcours.

Compromis : les trois causes sont à portée, sans représentation intermédiaire à inventer. Mais le générateur se
complique, et il faut garder la version non optimisée intacte, puisque c'est elle la référence du test.

### Option D — une représentation intermédiaire et des passes
Traduire l'arbre en une forme intermédiaire, y appliquer des passes, puis générer.

Compromis : c'est ce que fait un vrai compilateur, et chaque passe se teste seule. Mais c'est une réécriture du
compilateur pour quatre optimisations locales.

## 3. Ce que l'assistant IA a proposé

L'option C, derrière une option : `agon::compile` ne change pas et reste la référence ; `agon::compile_optimized`
et `palestre compile --optimize` activent quatre optimisations.

1. **Calcul des constantes.** Toute sous-expression que `check::eval` sait calculer devient un littéral. `eval` est
   déjà comparé à la machine pour les vingt opérateurs (D-016). Une division par zéro n'est pas calculable : elle
   reste dans le code et faute à l'exécution, comme avant.
2. **Branchement direct.** La condition d'un `if` ou d'un `while` n'est plus calculée en 0 ou 1 quand sa forme permet
   de sauter directement : `x != 0` donne `<x> ; JZ`, `x == 0` et `!x` donnent `<x> ; JNZ`, et `a != b`, `a <= b`,
   `a >= b` donnent `EQ`, `GT`, `LT` suivis de `JNZ` au lieu de `… ; NOT ; JZ`.
3. **Intégration des petites fonctions.** Une fonction dont le corps est un seul `return e;` et qui n'appelle aucune
   autre fonction du programme est recopiée à chaque appel, et n'est plus émise. Pour chaque paramètre :
   - si l'argument est un littéral, une constante ou une variable locale, il remplace le paramètre dans `e` ;
   - sinon l'argument est calculé à l'endroit de l'appel, dans l'ordre, puis rangé dans la cellule du paramètre,
     exactement comme le faisait le prologue.
   La raison de cette prudence : remplacer un paramètre par `sense(8)` là où il est utilisé deux fois poserait deux
   fois la question au monde, et dans un autre ordre.
4. **`main` sans cadre d'appel.** Si aucune fonction n'appelle `main`, son corps est émis en tête du programme et ses
   `return` deviennent des `HALT`, au lieu de `CALL fn_main ; HALT`.

La preuve proposée, dans `crates/agon/tests/optimize.rs` : un test différentiel. Chaque programme est compilé deux
fois, exécuté deux fois avec les mêmes réponses aux rappels et la même mémoire de départ, et on compare :

- le transcript des rappels, dans l'ordre (capteur demandé, action tentée, tirage) ;
- la trace, l'action retenue et la faute ;
- les cellules `0..=127` de la mémoire, celles de l'agent ;
- le gaz : celui de la version optimisée ne dépasse jamais celui de la référence.

Les programmes : les trois agents du dépôt dans les situations de leur stratégie, des programmes écrits pour chaque
optimisation, et des programmes tirés au hasard par `proptest`.

Trois limites, à écrire dans le test et pas seulement ici :

- les cellules `128..=255` ne sont pas comparées. Ce sont celles du compilateur (D-016) : un paramètre remplacé n'y est
  plus rangé, donc elles diffèrent, et un `RESULT` de l'annexe K les montrerait. Un programme `agon` ne peut pas les
  lire (D-016 refuse `mem[200]`), et une variable est toujours écrite avant d'être lue ;
- un programme qui appelle `gas()` voit son propre coût : il n'est pas comparable, et le générateur aléatoire n'en
  produit pas ;
- une exécution de référence qui finit en `OutOfGas` ou en `StackOverflow` n'est pas comparée : la version optimisée
  consomme moins de gaz et moins de pile, elle peut donc aller plus loin.

Ce que nous en avons vérifié : *à rédiger.*

## 4. Ce que nous avons décidé, et pourquoi

*À rédiger.*

## 5. Ce qui nous ferait changer d'avis

*À rédiger.*

## Historique

- 2026-12-22 — proposée.
