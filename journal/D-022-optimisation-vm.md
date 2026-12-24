# D-022 — Optimiser la machine : mesurer d'abord, ne garder que ce que la mesure justifie

- **Identifiant :** D-022
- **Date :** 2026-12-23
- **Auteurs :** Chaimae Faris, Farid GOUIRAH
- **Statut :** adoptée
- **Commits concernés :** `e6594d0` (proposition), `116c6c6` et `55c4012` (banc `criterion`), `68d6bd9` (pré-décodage et pointeur), `9526391` (mesures et documentation)

## 1. Contexte

Le bonus du README (§6) : « Optimisation de la machine — *threaded dispatch*, super-instructions, et **mesure** du gain
réel, y compris quand il est négatif. »

Aujourd'hui, personne ne sait combien de temps prend un tour : le dépôt n'a aucun banc de mesure. Tout ce que nous
pourrions dire sur la vitesse de la VM serait une intuition.

Ce que fait la boucle de `Machine::run` (`crates/vm/src/machine.rs`) à chaque instruction : décoder l'octet à `pc`
(`pbc::decode`, à la volée, D-003), prélever le gaz, exécuter par un `match` sur l'instruction, avancer. Et une fois
par tour, `Machine::new` réserve la trace entière, `budget × 8` octets (D-021 l'a relevé comme limite).

Deux contraintes ne se négocient pas :

- **le comportement ne change pas d'un bit** : mêmes rappels, même gaz, même faute, même mémoire. Le corpus et les
  propriétés en répondent ;
- **un saut peut atterrir au milieu d'un opérande** (A.3). Toute forme de pré-décodage doit savoir décoder à
  n'importe quel octet, pas seulement au début des instructions (D-003).

## 2. Options envisagées

### Option A — mesurer, et ne rien changer
Écrire le banc et s'arrêter là.

Compromis : aucun risque, et un chiffre de référence. Mais le bonus demande une technique et son gain.

### Option B — *threaded dispatch* : une table de pointeurs de fonctions
La technique que cite le sujet. En C on saute directement d'une instruction à la suivante (`goto *table[op]`). Rust
sûr n'a ni `goto` calculé ni appel terminal garanti : la forme accessible est un tableau `[fn(&mut Machine, …); 256]`
indexé par l'octet.

Compromis : c'est un appel indirect par instruction, que le compilateur ne peut pas fusionner dans la boucle, là où un
`match` est déjà compilé en table de sauts. Le gain attendu est nul ou négatif.

### Option C — pré-décoder le programme, à chaque octet
Une table calculée une fois : pour chaque décalage du code, l'instruction qui s'y décode ou la faute. Elle respecte
A.3, puisqu'elle a une entrée par octet et non par instruction.

Compromis : plus de décodage dans la boucle. Mais la table coûte de la mémoire (une entrée par octet de code) et du
temps à construire, et un tour d'agent exécute peu d'instructions : il faut qu'elle soit construite une fois par
programme et non une fois par tour, donc rangée dans `Program`.

### Option D — super-instructions
Fusionner des paires fréquentes (`PUSHI16` puis `ADD`) en une seule entrée pré-décodée.

Compromis : une répartition de moins par paire. Mais le gaz se prélève instruction par instruction : un budget qui
s'épuise entre les deux moitiés, ou une faute dans la seconde, doivent laisser exactement le même état. C'est l'option
la plus risquée pour le comportement, et elle suppose l'option C.

### Option E — ce que la mesure montrera hors de la boucle
Le coût d'un tour n'est pas forcément dans la répartition. Un tour d'agent est court ; ce qui est payé une fois par
tour (la création de la machine, la réservation de la trace) peut peser plus que le décodage.

Compromis : ce n'est pas une technique « de machine virtuelle » au sens du sujet. Mais c'est peut-être là qu'est le
temps.

## 3. Ce que l'assistant IA a proposé

De ne pas choisir la technique avant d'avoir mesuré. Dans l'ordre :

1. **un banc `criterion`** dans `crates/vm/benches/`, committé seul, avec ses chiffres de départ. Quatre charges :
   une boucle de calcul qui consomme tout le gaz (elle mesure la répartition) ; une boucle de lectures et d'écritures
   en mémoire ; un tour du récolteur (`agents/harvester.asm`), la charge réelle, avec ses rappels ; et un tour très
   court, qui mesure ce qu'on paie avant la première instruction ;
2. **des essais, un à la fois**, chacun mesuré contre ces chiffres : d'abord l'option E si le tour court le montre,
   puis l'option C, puis l'option B ;
3. **une règle pour garder un essai :** au moins 5 % de gain sur le tour du récolteur ou sur le tour court, et aucune
   charge ralentie de plus de 2 %. Sinon l'essai est retiré, **et son chiffre est écrit ici quand même** ;
4. l'option D n'est pas tentée : trop de risque sur le gaz pour une paire d'instructions gagnée.

La preuve que le comportement n'a pas changé :

- toute la suite de tests, dont le corpus public (65/65), `interop/` et la propriété de déterminisme ;
- **le fuzzer de D-020, contre la VM d'avant** : un serveur `palestre exec` compilé depuis le commit qui précède ce
  changement, confronté à la nouvelle VM sur des dizaines de milliers de cas. C'est exactement l'usage pour lequel il
  a été écrit : deux machines qui doivent faire la même chose.

Trois limites :

- les chiffres valent pour une machine, un compilateur et un jour. Ce qui se compare, ce sont les rapports avant/après
  mesurés à la suite sur la même machine, pas les nanosecondes ;
- `criterion` mesure la VM seule. Dans un match, le temps passe aussi dans l'arène ; dans `palestre exec`, dans le
  JSON et le réseau. Un gain de 30 % sur la VM peut ne rien changer à un tournoi ;
- un banc ne dit pas *pourquoi* : l'explication d'un gain reste une hypothèse tant qu'un profil ne l'a pas montrée.

L'assistant a ensuite écrit le banc (`crates/vm/benches/turn.rs`), committé seul, puis fait quatre essais. Deux sont
gardés, deux sont retirés. Les chiffres sont ceux de la machine de développement ; chaque comparaison a été mesurée à
la suite, dans la même session.

**Le bruit d'abord.** Le même code, mesuré deux fois de suite : les boucles et le tour du récolteur varient de 2 à
5 %, le tour de l'agent inerte de 13 à 21 %. La règle des « 5 % de gain, 2 % de perte » avait été écrite avant de le
savoir : elle est plus fine que le bruit du tour vide.

**Où passe le temps ?** L'outil de profilage (`perf`) est désactivé sur cette machine (réglage du noyau) ; l'assistant
ne l'a pas contourné. Il a lu à la place la liste des appels du code machine généré pour `vm` : `decode`,
`Instr::gas` et `Instr::size` y sont de vrais appels vers la crate `pbc`, un par instruction ou plus, et la machine
est recopiée par `memcpy` à onze endroits. Les explications ci-dessous restent des hypothèses.

| Essai | Ce qu'il change | Mesure | Sort |
|---|---|---|---|
| 1 | `#[inline]` sur `decode`, `gas`, `size` : le compilateur les fond dans la boucle | boucles **+45 %** (581 → 846 µs), récolteur −6 % | retiré |
| 2 | décoder le programme une fois, au chargement, à chaque octet (option C) | boucles −80 % (591 → 118 µs), récolteur −31 % (2,46 → 1,72 µs), chargement 24 ns → 1,9 µs | **gardé** |
| 3 | ne plus réserver la trace d'avance (option E) | tour vide −31 % (100 → 69 ns), récolteur −6 %, boucle qui trace inchangée | retiré |
| 4 | l'état de la machine derrière un pointeur, alloué une fois par tour | récolteur −67 % de plus (1,75 → 0,58 µs), tour vide **+30 à +60 ns** | **gardé** |

- **Essai 1, un gain attendu qui est une perte.** L'assistant le tenait pour sûr. Les boucles ont ralenti de 45 %.
- **Essai 3, un gain refusé.** Une trace qui grandit à la demande alloue *pendant* l'exécution, à un `TRACE`. Le sujet
  l'interdit : « aucune allocation dans la boucle d'exécution d'un tour […] dimensionnez vos tampons à l'avance »
  (README §3). La réservation dans `Machine::new` est exactement ce que le sujet demande. La « limite » relevée dans
  D-021 reste vraie sur une petite cible, mais elle ne se corrige pas de cette façon.
- **Essai 4, gardé contre la règle écrite plus haut.** Un tour sans aucun rappel coûte une allocation de plus : trois
  mesures alternées donnent 91 à 109 ns sans le pointeur, 133 à 141 ns avec. La règle disait de le retirer. Il est
  gardé parce qu'un rappel ne recopie plus 2,7 Ko, et que tout agent réel pose des rappels : c'est à nous de
  confirmer ou de retirer ce choix (section 4). Il renverse aussi un compromis de D-004, révisée en conséquence.

**Avant et après, les deux essais gardés ensemble :**

| Charge | Avant | Après | Écart |
|---|---|---|---|
| boucle de calcul, 65 535 de gaz | 571 µs | 114 µs | −80 % |
| boucle de mémoire, 65 535 de gaz | 314 µs | 62,6 µs | −80 % |
| boucle qui trace, 65 535 de gaz | 646 µs | 125 µs | −80 % |
| un tour du récolteur (budget 1000) | 2,59 µs | 0,62 µs | −76 % |
| un tour de l'inerte (budget 1000) | 106 ns | 168 ns | **+57 %** |
| chargement du récolteur (192 octets de code) | 23 ns | 1,9 µs | **× 82** |
| chargement de 65 535 octets de code | 0,98 µs | 585 µs | **× 595** |

Une instruction de la boucle de calcul passe d'environ 12 ns à 2,4 ns.

**Et dans un vrai tournoi ?** 6000 matches, le meilleur de sept lancements, avec quatre binaires :

| Binaire | Les quatre agents | Deux agents inertes |
|---|---|---|
| avant | 1858 ms | 1696 ms |
| essai 2 seul (pré-décodage) | **2263 ms** | 1409 ms |
| essai 4 seul (pointeur) | 1339 ms | 1792 ms |
| les deux | **863 ms** | 1752 ms |

Le classement affiché est le même à l'octet près avant et après. Deux choses à retenir :

- **le pré-décodage seul ralentit le tournoi de 22 %, alors que le banc de la VM lui donnait 31 % de gain** sur un tour
  du récolteur. C'est la limite annoncée plus haut : le banc mesure la VM seule. L'assistant n'a pas d'explication
  vérifiée ; son hypothèse est que la machine recopiée à chaque rappel pèse plus dans l'arène que dans le banc ;
- les deux essais ensemble divisent le temps du tournoi par 2,2. Un tournoi d'agents qui ne font rien perd 3 %.

**Ces temps « avant » n'ont pas été retrouvés le 24 décembre** : voir la remesure à la fin de cette section, qui
corrige les deux points ci-dessus.

**Ce que le pré-décodage coûte.** Huit octets par octet de code, vérifiés par un test : 524 280 octets pour le plus
gros programme autorisé. Un `SUBMIT` de cette taille demande maintenant 0,6 ms au serveur au lieu d'une microseconde,
et une connexion peut garder 16 sessions.

**La preuve que rien n'a changé :**

- `cargo test --workspace` passe (344 tests, soit 3 de plus dans `crates/pbc/tests/`) : la table rangée au chargement
  est comparée à `decode` à chaque octet de programmes tirés au hasard, et à la main pour un saut au milieu d'un
  opérande ;
- `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, `cargo +1.85 check`, et la compilation
  de `pbc` et `vm` pour `thumbv7m-none-eabi` (D-021) ;
- le corpus public (65/65) et `interop/` (7/7), par `demo-exec.py`, en `tcp` et en `fifo` ;
- **le fuzzer de D-020, la nouvelle VM contre un serveur compilé depuis le code d'avant** : 60 000 cas sur trois
  graines, 145 700 exécutions, 5282 refus de chargement, aucune divergence.

Trois écarts à la proposition :

- **l'option B (*threaded dispatch*) n'a pas été essayée.** Nous n'avons donc aucun chiffre pour elle, ni positif ni
  négatif : c'est la technique que cite le sujet, et il faudra le dire ;
- le banc a gagné trois charges en route : le chargement du récolteur, celui du plus gros programme, et une boucle
  qui trace (pour mesurer l'essai 3 là où il pouvait perdre) ;
- la mesure du tournoi n'était pas prévue. Sans elle, l'essai 2 aurait été jugé sur le seul banc.

Trois erreurs de l'assistant :

- le contrôle du banc supposait qu'un `HALT` coûte 1 de gaz. Il coûte 0 (B.3) ; l'assertion du banc l'a dit ;
- l'essai 3 a été proposé, puis mesuré, sans relire README §3. L'assistant ne s'en est aperçu qu'en relisant le
  commentaire de `Machine`, qui citait cette règle ;
- la règle pour garder un essai a été écrite avant de mesurer le bruit.

Ce que nous en avons vérifié, le 24 décembre sur `master` (`5caadb7`), en relançant les commandes avec l'assistant :

- les 32 tests de `crates/pbc` passent, et `cargo bench -p vm` redonne les chiffres de la colonne « Après » : 119 µs,
  60 µs et 133 µs pour les trois boucles, 593 ns pour un tour du récolteur, 168 ns pour un tour de l'inerte, 1,9 µs
  et 610 µs pour les deux chargements ;
- un binaire d'avant a été recompilé depuis `55c4012`, puis depuis `5d24eda` : les deux sont identiques à l'octet
  près. Le fuzzer de D-020 a confronté la machine actuelle à ce serveur d'avant sur 60 000 cas (graines 11, 12 et
  13) : 145 799 exécutions, aucune divergence. Le tournoi de 6000 matches entre les quatre agents affiche la même
  sortie avec les deux binaires, à l'octet près ;
- **les temps du tournoi ne redonnent pas ceux du tableau plus haut.** Dix lancements alternés : de 2,70 à 2,81 s
  avant et de 0,87 à 0,91 s après pour les quatre agents, soit 3,1 fois plus vite et non 2,2 ; de 1,44 à 1,49 s avant
  et de 1,71 à 1,76 s après pour deux agents inertes, soit **19 % de perte et non 3 %**. Les chiffres d'après
  concordent avec le tableau (863 et 1752 ms) ; ce sont ceux d'avant qui diffèrent (1858 et 1696 ms dans le tableau).
  Le binaire d'avant mesuré le 23 décembre n'a pas été gardé, et l'assistant ne sait pas dire d'où vient l'écart. Nous
  retenons la mesure du 24, qui se refait depuis un commit nommé. Les lignes « essai 2 seul » et « essai 4 seul » du
  tableau ne peuvent pas être refaites : ces deux états du code n'ont pas été committés séparément.

## 4. Ce que nous avons décidé, et pourquoi

Nous gardons les essais 2 et 4, ensemble : le programme décodé une fois au chargement, à chaque octet (option C), et
l'état de la machine derrière un pointeur, alloué une fois par tour. Les essais 1 et 3 sont retirés.

**La mesure qui décide est celle du tournoi, pas celle du banc.** Sur 6000 matches entre quatre agents, on passe de
2,7 à 0,9 s (mesure du 24 décembre, fin de la section 3), et le classement est le même à l'octet près.

Le tableau du 23 décembre disait aussi que le pré-décodage seul ralentit le tournoi de 22 %. Ce chiffre repose sur un
temps d'avant (1858 ms) que nous n'avons pas retrouvé le 24 (2,7 s), et les deux essais ne sont pas séparés dans
l'historique : nous ne pouvons pas le refaire, et nous ne le tenons plus pour établi. Ce qui est établi, ce sont les
deux essais ensemble, mesurés depuis deux commits nommés.

**L'essai 4 est gardé contre la règle écrite en section 3, et nous l'assumons.** La règle disait : aucune charge
ralentie de plus de 2 %. Le tour de l'agent inerte perd 30 à 60 ns. Nous le gardons pour trois raisons : la règle a été
écrite avant de mesurer le bruit, et ce tour varie de 13 à 21 % d'une mesure à l'autre ; ce qui ralentit est un tour
qui ne fait rien, et un tournoi d'agents inertes y perd 19 % ; un tournoi d'agents réels va 3,1 fois plus vite.
La règle était mal posée : nous aurions dû juger sur une charge réelle dès le départ.

L'allocation de l'essai 4 a lieu dans `Machine::new`, avant la première instruction, comme la réservation de la
trace : README §3 (« aucune allocation dans la boucle d'exécution d'un tour ») est respecté. L'essai 3, lui, alloue
pendant un `TRACE` : il est retiré malgré son gain.

A.3 est tenu par construction : la table a une entrée par octet, et non par instruction. D-003 et D-004 sont révisées.

### Les tests qui prouvent le bonus

Trois tests de `crates/pbc/tests/` comparent la table à `decode` à chaque octet, sur des programmes tirés au hasard,
et à la main pour un saut au milieu d'un opérande. Le corpus et `interop/` passent dans les deux formes. Et le fuzzer
de D-020 a confronté la nouvelle machine à l'ancienne sur 60 000 cas, sans divergence. Les mesures se refont avec
`cargo bench -p vm` (`crates/vm/benches/turn.rs`).

Nous en acceptons le prix et les limites :

- charger un programme coûte de 82 à 595 fois plus cher : 0,6 ms pour le plus gros `SUBMIT`, au lieu d'une
  microseconde ;
- 8 octets de table par octet de code, soit 524 280 octets au plus par programme, et une connexion garde 16 sessions ;
- un tour qui ne pose aucun rappel est plus lent qu'avant ;
- **le *threaded dispatch* (option B), que le sujet cite, n'a pas été essayé** : nous n'avons aucun chiffre pour lui,
  ni positif ni négatif. Les super-instructions (D) non plus ;
- sans profil (`perf` est désactivé sur la machine), nos explications sont des hypothèses. Nous savons ce qui a
  changé et de combien pour les deux essais ensemble, pas la part de chacun dans un tournoi.

## 5. Ce qui nous ferait changer d'avis

Une divergence entre l'ancienne et la nouvelle machine, trouvée par le fuzzer ou par un cas caché : les deux essais
sont retirés le jour même, et on ne les remet qu'avec le cas dans le corpus.

Une charge réelle faite de tours très courts et sans rappel, qui perdrait plus que les 19 % du tournoi d'agents
inertes : on retirerait le pointeur, ou on ne l'utiliserait qu'à partir du premier rappel.

Un serveur qui reçoit beaucoup de gros `SUBMIT` : 0,6 ms et 512 Ko par programme deviendraient un moyen de le
ralentir. On décoderait à la demande, ou on bornerait la taille totale des sessions d'une connexion.

Une mesure du *threaded dispatch* : un gain net sur le tournoi nous ferait l'ajouter, et une perte serait enfin un
chiffre à écrire ici.

Un profil qui contredit nos hypothèses, le jour où `perf` est disponible.

## Historique

- 2026-12-23 — proposée.
- 2026-12-24 — adoptée. Sections 4 et 5 rédigées avec l'assistant, à partir de ce que la section 3 a mesuré.
- 2026-12-24 — vérifications relancées sur `master`. Les temps du tournoi diffèrent de ceux du 23 décembre : la
  section 4 est corrigée (19 % de perte pour des agents inertes, et non 3 % ; le ralentissement du pré-décodage seul
  n'est plus tenu pour établi). La décision ne change pas.
