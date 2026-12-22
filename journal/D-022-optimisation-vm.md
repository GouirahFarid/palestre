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

Ce que nous en avons vérifié : *à rédiger.*

## 4. Ce que nous avons décidé, et pourquoi

*À rédiger.*

## 5. Ce qui nous ferait changer d'avis

*À rédiger.*

## Historique

- 2026-12-23 — proposée.
