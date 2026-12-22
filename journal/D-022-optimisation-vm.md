# D-022 — Optimiser la machine : mesurer d'abord, ne garder que ce que la mesure justifie

- **Identifiant :** D-022
- **Date :** 2026-12-23
- **Auteurs :** Chaimae Faris, Farid GOUIRAH
- **Statut :** proposée
- **Commits concernés :** *à compléter*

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

Ce que nous en avons vérifié : *à rédiger.*

## 4. Ce que nous avons décidé, et pourquoi

*À rédiger.*

## 5. Ce qui nous ferait changer d'avis

*À rédiger.*

## Historique

- 2026-12-23 — proposée.
