# D-019 — Optimisations du compilateur `agon`, prouvées par test différentiel

- **Identifiant :** D-019
- **Date :** 2026-12-22
- **Auteurs :** Farid GOUIRAH
- **Statut :** adoptée
- **Commits concernés :** `f8e79f3` (proposition), `b22dcbb` (les quatre optimisations), `0298912` (test différentiel), `d26ee53` (`compile --optimize`), `97c5784` (mesures et documentation)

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

L'assistant a ensuite écrit le code (`crates/agon/src/optimize.rs` pour ce que l'on a le droit de faire,
`crates/agon/src/codegen.rs` pour l'émission, `--optimize` dans `palestre compile`) et les tests
(`crates/agon/tests/optimize.rs`). Trois écarts à cette proposition, et trois erreurs de sa part.

Les écarts :

- une quatrième limite, qui manquait à la liste : une **adresse calculée** peut atteindre les cellules `128..=255`
  (`mem[sense(0)]` avec 200). D-016 ne refuse que les adresses constantes. Un tel programme lit les variables du
  compilateur, et peut donc voir la différence entre les deux compilations. Le générateur aléatoire ramène toute
  adresse calculée dans `0..=3` ;
- le vérificateur statique n'est pas exigé sur tout programme tiré au hasard, seulement que l'optimisation ne fasse
  pas refuser un programme qu'il acceptait (voir la deuxième erreur) ;
- un test de plus que prévu, `whole_matches_are_the_same_turn_for_turn` : les neuf paires ordonnées des trois agents,
  sur trois graines, jouent le même match avec les deux compilations, tour pour tour, au gaz près.

Les erreurs :

- le premier générateur de programmes écrivait `let x = …y…; let y = …;` : `y` lue avant d'être déclarée. Le
  compilateur l'a refusé (« variable inconnue »), aucun programme ne passait. Les valeurs de départ n'utilisent plus
  de variable ;
- le test exigeait que le vérificateur accepte chaque programme optimisé. Il a échoué sur un `act` dans une boucle :
  le vérificateur y voit un second `ACT` possible (`AlreadyActed`), et il le voit aussi dans la version non
  optimisée. L'erreur était dans le test, pas dans l'optimiseur ;
- l'exemple de `docs/REPRODUIRE.md` annonçait 35 de gaz pour une commande `palestre run` qui en donnait 8 : il manquait
  `--sense 3=0`, et un capteur absent répond `BadSensor`. L'assistant l'a vu en lançant la commande qu'il venait
  d'écrire.

Ce que l'assistant a lancé, et ses résultats :

- `cargo test --workspace` passe (326 tests, soit 14 de plus : 13 dans `crates/agon/tests/optimize.rs`, 1 dans
  `crates/palestre/tests/cli_compile.rs`), `cargo clippy --workspace --all-targets -- -D warnings` et
  `cargo fmt --check` aussi ;
- le test aléatoire, lancé une fois avec 3000 programmes au lieu de 400 : 3002 exécutions comparées, aucune écartée ;
  2088 sans faute, 850 finissant en `DivByZero`, 64 en `AlreadyActed` ; 9 rappels en moyenne par exécution ; le gaz
  moyen passe de 513 à 392, et les 3002 exécutions optimisées coûtent strictement moins ;
- **le test attrape-t-il une optimisation fausse ?** Quatre fautes glissées exprès dans le générateur, une à la fois :
  `a <= b` qui saute sur `LT` au lieu de `GT` ; les arguments d'une fonction recopiée rangés dans l'ordre au lieu de
  l'ordre inverse ; `x == 0` qui saute avec `JZ` ; la valeur du `return` de `main` qui n'est plus calculée. Le test
  aléatoire seul échoue dans les quatre cas, et trois ou quatre des douze autres tests avec lui ;
- le gaz du récolteur, avec `palestre run`, dans les six situations de D-016. Les deux premières colonnes sont
  exactement celles de D-016 :

| Situation                  | `harvester.asm` | `harvester.agon` | avec `--optimize` | Écart restant |
|----------------------------|-----------------|------------------|-------------------|---------------|
| manger                     | 43              | 61               | 44                | +2 %          |
| ramasser                   | 34              | 57               | 35                | +3 %          |
| aller vers un voisin (sud) | 158             | 272              | 161               | +2 %          |
| garder son cap             | 127             | 185              | 137               | +8 %          |
| prendre un nouveau cap     | 213             | 348              | 234               | +10 %         |
| attendre                   | 74              | 103              | 76                | +3 %          |

- la taille : `harvester` passe de 270 à 206 octets (192 pour la version écrite à la main), `hoarder` de 269 à 204,
  `sweeper` de 307 à 277 ;
- un tournoi entre `harvester`, sa version optimisée et l'inerte, sur 5 graines : les deux récolteurs ont le même
  bilan et partagent le rang 1.

Ce qui n'est pas fait, et que le sujet cite : l'élimination de code mort au sens large. Seules les fonctions recopiées
ne sont plus émises ; une fonction jamais appelée, ou le code qui suit un `return`, le sont toujours. L'écart restant
avec l'assembleur écrit à la main (jusqu'à 10 %) vient des variables locales, toujours rangées en mémoire (D-016).

Ce que ces tests ne prouvent pas : l'équivalence pour tout programme. Un test différentiel montre qu'aucun des
programmes essayés ne diffère ; les limites listées plus haut sont des cas où les deux compilations diffèrent pour de
bon, et que le test évite.

Ce que nous en avons vérifié, le 24 décembre sur `master` (`5caadb7`), en relançant les commandes avec l'assistant :
les 13 tests de `crates/agon/tests/optimize.rs` et les 4 de `crates/palestre/tests/cli_compile.rs` passent.
`agents/harvester.agon` donne 270 octets, 206 avec `--optimize`. Dans la situation « ramasser »
(`palestre run … --sense 2=100 --sense 3=0 --sense 4=3`), les deux programmes posent les trois mêmes rappels dans le
même ordre et tentent la même action, pour 57 de gaz sans l'option et 35 avec ; le récolteur écrit à la main en
consomme 34. Le programme optimisé passe `palestre verify`. Un tournoi entre `harvester`, sa version optimisée et
l'agent inerte, sur 5 graines, donne le même bilan aux deux récolteurs, qui partagent le rang 1.

## 4. Ce que nous avons décidé, et pourquoi

Nous retenons l'option C : quatre optimisations décidées pendant la génération, sur l'arbre, et activées par une
option. `agon::compile` ne change pas ; `agon::compile_optimized` et `palestre compile --optimize` les activent.

Le point de départ était trois coûts mesurés par D-016, pas une liste prise dans un manuel. L'option C les atteint
tous les trois sans réécrire le compilateur. La passe sur le texte assembleur (B) n'atteint que le deuxième : un appel
de fonction ne se voit plus à ce niveau. La représentation intermédiaire (D) est une réécriture pour quatre décisions
locales.

Le résultat se lit dans le tableau de la section 3 : l'écart avec le récolteur écrit à la main passe de 39–72 % à
2–10 % de gaz, et le programme de 270 à 206 octets.

L'optimisation reste une option, et non le comportement par défaut, pour deux raisons. La version non optimisée est la
référence du test différentiel : il faut qu'elle existe et qu'elle ne bouge pas. Et les deux compilations ne laissent
pas la même mémoire dans les cellules `128..=255` : un `RESULT` de l'annexe K les montre.

### Les tests qui prouvent le bonus

Les 13 tests de `crates/agon/tests/optimize.rs` : chaque programme est compilé deux fois et exécuté deux fois, et on
compare les rappels dans l'ordre, la trace, l'action, la faute et les cellules `0..=127`, avec un gaz qui ne monte
jamais. Le test aléatoire a comparé 3002 exécutions sans écart, et `whole_matches_are_the_same_turn_for_turn` rejoue
des matches entiers. Ce qui nous fait croire au test lui-même : les quatre optimisations faussées exprès sont toutes
attrapées par le test aléatoire.

Nous en acceptons les limites :

- l'élimination de code mort, que le sujet cite, n'est pas faite : seules les fonctions recopiées ne sont plus émises ;
- un test différentiel ne prouve pas l'équivalence pour tout programme, seulement pour ceux qui ont été essayés ;
- quatre cas sont écartés de la comparaison parce que les deux compilations y diffèrent pour de bon : les cellules
  `128..=255`, un programme qui appelle `gas()`, une référence qui finit en `OutOfGas` ou `StackOverflow`, et une
  adresse calculée qui atteint les cellules du compilateur ;
- il reste jusqu'à 10 % d'écart avec l'assembleur écrit à la main : les variables locales vivent en mémoire (D-016).

## 5. Ce qui nous ferait changer d'avis

Un programme dont les deux compilations diffèrent sur quelque chose d'observable, hors des quatre cas écartés :
l'optimisation fautive est retirée ou corrigée, et le programme entre dans `optimize.rs` comme cas fixe.

Un agent qui manque de gaz à cause des 10 % restants : il faudrait garder les variables locales sur la pile, donc
suivre la hauteur de pile dans le générateur. C'est le moment où la représentation intermédiaire (option D) se
justifierait.

Une cinquième ou une sixième optimisation qui n'est plus une décision locale (code mort après un `return`,
sous-expressions communes) : même réponse, l'option D, avec une passe testée seule.

## Historique

- 2026-12-22 — proposée.
- 2026-12-24 — adoptée. Sections 4 et 5 rédigées avec l'assistant, à partir de ce que la section 3 a mesuré.
- 2026-12-24 — vérifications relancées sur `master` et consignées en fin de section 3.
