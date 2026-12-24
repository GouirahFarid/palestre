# D-020 — Fuzzing différentiel : notre machine sert d'oracle

- **Identifiant :** D-020
- **Date :** 2026-12-22
- **Auteurs :** Chaimae Faris
- **Statut :** adoptée
- **Commits concernés :** `216bc79` (proposition), `8535e7c` (générateur et réduction), `2e772d1` (machines faussées), `7593d9e` (`palestre fuzz`), `3baf821` (documentation)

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

L'assistant a ensuite écrit le code : le générateur et la réduction (`crates/corpus/src/fuzz.rs`), l'écriture d'un
cas sur disque (`crates/corpus/src/write.rs`), la commande (`crates/palestre/src/fuzz.rs`), et les tests
(`crates/corpus/tests/fuzz.rs`, `crates/palestre/tests/cli_fuzz.rs`). Cinq écarts à cette proposition, et six erreurs
de sa part.

Les écarts :

- **la réduction retire des tranches, pas des octets un à un** (voir la quatrième erreur), et elle vide aussi la table
  de constantes quand le programme réduit ne s'en sert plus ;
- la hauteur de pile suivie par le générateur **repart de zéro à chaque `JUMPDEST`** : on y arrive par un saut, donc
  sans savoir ce que la pile contient. Avant cela elle supposait un code exécuté de haut en bas (première erreur) ;
- un programme qui finit par `HALT` trace d'abord jusqu'à quatre valeurs de la pile : ce qui reste sur la pile ne
  figure pas dans un `RESULT` (K.3), et une valeur fausse qui n'est jamais tracée ni rangée ne se voit pas ;
- une machine fausse de plus dans les tests : celle qui ne prélève pas le gaz d'un `DIV` qui faute (B.2) ;
- `scripts/demo.sh` confronte 2000 cas à notre propre serveur, et `fuzz-divergences/` est ignoré par git.

Les erreurs :

- **le premier générateur fabriquait des programmes qui mouraient tout de suite.** L'assistant ne l'a vu qu'en comptant
  ce que les 3000 premiers cas faisaient : 26 de gaz en moyenne, 0,7 rappel, et 572 exécutions sans faute sur 7569.
  Trois causes : une table de constantes vide une fois sur cinq, donc tout `CONST` en faute ; une hauteur de pile
  fausse après chaque saut ; un octet quelconque dans presque un programme sur deux. Après correction : 90 de gaz en
  moyenne, 2,3 rappels, 1370 exécutions sans faute sur 7276 ;
- un test affirmait qu'avec un budget de `g` le résultat est le même qu'avec le budget de départ. C'est faux pour un
  programme qui lit son gaz restant (`GAS`). Le test écarte maintenant ces programmes ; le générateur n'a pas changé ;
- `Truncated` n'était atteinte par aucun programme : chaque instruction générée était complète. Le générateur retire
  maintenant parfois le dernier octet du code. C'est le test 9 qui l'a montré ;
- **la première réduction retirait un octet à la fois et s'arrêtait à 84 octets** là où 7 suffisent : retirer un octet
  décale la cible de chaque saut qui l'enjambe, le programme faute plus tôt, et la divergence disparaît. Retirer des
  tranches de plus en plus courtes emporte une boucle avec son saut ;
- un test exigeait que chaque opcode confondu soit trouvé en moins de 500 cas. `SWAP` lu comme `OVER` en demandait 1464
  avec le premier générateur : les deux laissent les mêmes valeurs aux deux premières places, seule la profondeur
  change. La borne était arbitraire ; elle vaut maintenant 1500, et la mesure est ci-dessous ;
- `u16::cast_signed`, plus récente que Rust 1.85 : `clippy` l'a refusée (`incompatible_msrv`).

Ce que l'assistant a lancé, et ses résultats :

- `cargo test --workspace` passe (341 tests, soit 15 de plus : 11 dans `crates/corpus/tests/fuzz.rs`, 4 dans
  `crates/palestre/tests/cli_fuzz.rs`), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` et
  `cargo +1.85 check` aussi ;
- **les 43 opcodes confondus sont tous trouvés** (graine 2026) : 42 en 111 cas au plus, `SWAP` lu comme `OVER` au cas
  341 ;
- les six autres machines fausses sont trouvées, chacune sur le champ attendu : `mem`, `act`, `gas_used`, les rappels,
  et deux fois le refus de chargement ;
- sur les 3000 premiers cas de la graine 2026 : 266 refus de chargement ; les quinze fautes d'exécution apparaissent
  toutes comme résultat d'une première exécution, de `Truncated` (17 fois) à `OutOfGas` (362 fois), et 720 premières
  exécutions finissent sans faute ;
- 5000 cas contre notre propre serveur, à travers TCP : 12 187 exécutions, 439 refus, aucune divergence, en 2,8 s ;
- 300 cas écrits par `--emit`, puis rejoués par le `demo-exec.py` du sujet contre notre binaire : 300/300 conformes en
  mode `tcp` et en mode `fifo`. C'est leur lecteur qui a relu nos fichiers, pas le nôtre ;
- **trois copies de notre serveur, faussées exprès hors du dépôt,** chacune en une ligne de `crates/vm/src/machine.rs`,
  puis `palestre fuzz --server … --seed 1` :

| Erreur glissée dans la copie                         | Trouvée au cas | Code du cas | Après réduction |
|------------------------------------------------------|----------------|-------------|-----------------|
| le compte d'un décalage est pris modulo 64 (B.6)     | 10             | 57 octets   | 10 octets       |
| `MOD` rend un reste du signe du diviseur             | 672            | 39 octets   | 7 octets        |
| `SAR` hors de `0..=63` rend 0 pour un négatif (B.6)  | 182            | 92 octets   | 16 octets       |

  Chaque cas réduit, rejoué par `demo-exec.py`, diverge contre la copie fausse et passe contre notre binaire.

Ce que ces résultats ne montrent pas :

- **aucun serveur d'un autre groupe n'a été confronté.** Les machines d'en face sont toutes les nôtres, faussées par
  l'assistant, qui savait donc quoi chercher en écrivant le générateur. Les trois copies ont été choisies après coup,
  mais par la même main ;
- `MOD` au signe faux n'est trouvé qu'au cas 672 : une erreur qui demande deux valeurs précises peut demander des
  milliers de cas, et rien ne dit combien ;
- la réduction s'arrête à un minimum local : 16 octets pour `SAR`, avec une boucle dont elle n'a pas su se passer.

Ce que nous en avons vérifié, le 24 décembre sur `master` (`5caadb7`), en relançant les commandes avec l'assistant :
les 11 tests de `crates/corpus/tests/fuzz.rs` et les 4 de `crates/palestre/tests/cli_fuzz.rs` passent.
`palestre fuzz --server` contre notre propre serveur, graine 2026, 5000 cas : 12 117 exécutions, 435 refus de
chargement, aucune divergence. 300 cas écrits par `--emit` (graine 7), rejoués par le `demo-exec.py` du sujet contre
notre binaire : 300/300 en `tcp` et en `fifo`. Aucun serveur d'un autre groupe : la séance J4 n'a pas eu lieu (D-005).

## 4. Ce que nous avons décidé, et pourquoi

Nous retenons l'option C : une commande `palestre fuzz`, un générateur tiré d'une graine, notre machine comme oracle,
et des divergences écrites au format du corpus.

Ce qui a décidé, c'est la contrainte de la section 1 : nous n'avons accès au serveur d'aucun autre groupe. Avec
l'option C, ce que l'outil produit est un dossier `case.toml` / `program.pbc` / `expected.json`, qu'un autre groupe
rejoue chez lui avec le `demo-exec.py` du sujet, sans une ligne de notre code. `--emit` sert exactement à cela.

Les autres options : `cargo-fuzz` (A) guide par la couverture de notre code, pas du leur, demande la chaîne nightly,
et rend une suite d'octets que personne d'autre ne sait rejouer. La propriété `proptest` (B) est un test et non un
outil : elle échoue quand le serveur n'est pas là. Les cas écrits à la main (D) existent déjà dans `interop/` et ne
trouvent que ce qu'on cherche.

Deux choix que nous tenons à pouvoir expliquer. Le cas numéro `i` de la graine `s` ne dépend que de `(s, i)` : on
retrouve une divergence seule, sur toute machine. Et l'oracle est notre machine, pas la vérité : une divergence dit
que deux machines diffèrent, pas laquelle a tort. Elle se règle en relisant la clause avec l'autre groupe (D-005).

### Les tests qui prouvent le bonus

Faute d'autre groupe, la preuve porte sur l'outil : trouve-t-il une machine fausse ? Dans
`crates/corpus/tests/fuzz.rs` (11 tests), chacun des 43 opcodes lu comme un autre est trouvé, ainsi que six machines
faussées en un point (mémoire, action, gaz, rappel, et deux chargeurs). Les quatre tests de `crates/palestre/tests/cli_fuzz.rs`
couvrent `--emit` et `--server`. Hors du dépôt, trois copies faussées de notre serveur ont été trouvées, et les cas
réduits font 7 à 16 octets.

Nous en acceptons les limites, et la première pèse lourd :

- **aucun serveur d'un autre groupe n'a été confronté.** Le bonus n'est pas démontré jusqu'au bout, et nous le dirons
  tel quel à la soutenance. Les machines fausses sont toutes de la même main que le générateur ;
- une erreur commune aux deux machines reste invisible ;
- sans guidage par couverture, rien ne garantit qu'une valeur précise soit essayée : `MOD` au signe faux n'est trouvé
  qu'au cas 672 ;
- la réduction s'arrête à un minimum local.

## 5. Ce qui nous ferait changer d'avis

La première confrontation à un vrai serveur. Si elle ne trouve rien sur des milliers de cas alors que les cas écrits à
la main de `interop/` divergent, c'est que le générateur passe à côté de ce qui compte : on y ajouterait ces formes de
programmes.

Une divergence réelle que le fuzzer aurait dû trouver et qui demandait deux valeurs précises : on passerait au guidage
par couverture de l'option A pour cette partie, ou à des valeurs visées, opcode par opcode.

Un groupe qui ne parvient pas à rejouer nos cas avec `demo-exec.py` : le format écrit par `--emit` serait en cause, et
c'est lui qu'on corrigerait d'abord, avant tout le reste.

## Historique

- 2026-12-22 — proposée.
- 2026-12-24 — adoptée. Sections 4 et 5 rédigées avec l'assistant, à partir de ce que la section 3 a mesuré.
- 2026-12-24 — vérifications relancées sur `master` et consignées en fin de section 3.
