# Reproduire nos résultats

## Prérequis

- Rust stable, 1.85 au moins (la version minimale du workspace). Testé avec `rustc 1.98.1 (48a229cea 2026-09-01)` sur
  Linux.
- `bash`, pour le script de démonstration.
- Pas de réseau, une fois les dépendances téléchargées : `cargo fetch` la veille, puis tout marche hors ligne.

## En une commande

```bash
./scripts/demo.sh
```

Le script compile en `--release`, assemble les deux agents de démonstration, joue le match, écrit sa page de rejeu,
rejoue le corpus public
deux fois (dans notre VM, puis contre notre serveur `palestre exec` lancé sur un port libre), et lance toute la suite
de tests. Il s'arrête à la première erreur, et finit par :

```
== Tout est vert.
```

avec le code de sortie 0. Les fichiers produits (agents assemblés, journal du match, page de rejeu, sortie du serveur) sont dans
`target/demo/`. Hors ligne, depuis un dossier `target/` vide, il prend une vingtaine de secondes sur notre machine :

```bash
cargo fetch                             # la veille, avec le réseau
CARGO_NET_OFFLINE=true ./scripts/demo.sh
```

## Les commandes une à une

Après `cargo build --release`, le binaire est `target/release/palestre` :

```bash
export PATH="$PWD/target/release:$PATH"
```

### `palestre match` : le match de démonstration

```bash
palestre asm agents/harvester.asm -o harvester.pbc
palestre asm agents/idler.asm -o idler.pbc
palestre match harvester.pbc idler.pbc --seed 1 --log match.json
```

```
tours joués : 100
agent 0 : (1, 6) énergie 49, porté 8, vivant, 0 faute(s)
agent 1 : (11, 7) énergie 0, porté 0, mort, 0 faute(s)
vainqueur : agent 0
```

Le récolteur bat l'agent inerte : celui-ci ne mange jamais, et meurt de faim au tour 100. Le même `--seed` redonne le
même match, octet pour octet dans `match.json`. Options : `--map`, `--turns`, `--energy` (`palestre match --help`).

### `palestre replay` : le rejeu visuel

```bash
palestre replay match.json -o rejeu.html
```

```
rejeu écrit : rejeu.html (100 tours, 162491 octets)
```

`rejeu.html` s'ouvre dans un navigateur, sans serveur et sans réseau : un seul fichier, sans script (D-023). La page
ne rejoue pas le match : elle montre ce que `match.json` contient, une image pour le départ, une par tour, une pour
l'état final.

- la lecture démarre seule, une image toutes les 400 ms (`--step-ms` pour changer), et s'arrête sur l'état final ;
- la case « pause » la fige ;
- « précédent » et « suivant » avancent d'une image, et la lecture s'arrête ;
- un trait de la frise saute à son image : rouge si un agent a fauté à ce tour, orange si une action a été refusée ;
- « lecture depuis le début » relance, du départ.

Il faut un navigateur de 2023 ou plus récent (le sélecteur CSS `:has()`). Nous l'avons vérifié dans Chrome 158 et
Firefox 162.

### `palestre corpus` : le corpus public

```bash
palestre corpus corpus
```

Une ligne `OK  <cas>` par cas, puis `65/65 cas conformes`. Le code de sortie vaut 1 dès qu'un cas échoue, et la ligne
`KO` dit lequel et pourquoi.

### `palestre exec` et `palestre corpus --server` : le protocole de l'annexe K

Dans un premier terminal :

```bash
palestre exec --listen 127.0.0.1:9000
```

```
palestre exec : écoute sur 127.0.0.1:9000
```

Le serveur traite une connexion après l'autre (D-008), et écrit une ligne par connexion terminée sur la sortie
d'erreur. Dans un second terminal, le même corpus, cette fois par le réseau :

```bash
palestre corpus corpus --server 127.0.0.1:9000
```

On attend encore `65/65 cas conformes`. Pour tester le serveur d'un autre groupe, il suffit de changer l'adresse.

### `palestre exec --in --out` : la forme fichiers, et le client du sujet

La seconde forme de l'annexe K (K.0, D-017) sert une seule connexion à travers deux fichiers ou tubes nommés, une
ligne `NOM JSON` par message, puis le processus se termine :

```bash
printf 'OPEN {"proto":1}\n' > in.txt
palestre exec --in in.txt --out out.txt
cat out.txt
```

```
READY {"proto":1,"spec":"PBC1","spec_version":"1.9.0","sessions_max":16}
```

Le script du sujet lance notre binaire sous l'une ou l'autre forme, joue le client et compare avec `expected.json`
(Python 3.11 au moins) :

```bash
python3 scripts/demo-exec.py --mode tcp  --palestre target/release/palestre check corpus/
python3 scripts/demo-exec.py --mode fifo --palestre target/release/palestre check corpus/
```

On attend `65/65 conform` dans les deux cas. La CI lance ces deux commandes à chaque pull request.

### `palestre tournament` : le tournoi

Chaque paire d'agents se rencontre des deux côtés (case `A` puis case `B`), sur chaque carte et avec chaque graine
(D-018). Les agents sont des `.pbc` ; `hoarder` et `sweeper` sont écrits en agon :

```bash
palestre asm agents/idler.asm -o idler.pbc
palestre compile agents/harvester.agon -o harvester.pbc
palestre compile agents/hoarder.agon -o hoarder.pbc
palestre compile agents/sweeper.agon -o sweeper.pbc
palestre tournament harvester.pbc hoarder.pbc sweeper.pbc idler.pbc --seeds 5
```

```
4 agents, 1 carte(s), 5 graine(s) : 60 matches
rang  agent      joués  gagnés  nuls  perdus  points   porté  énergie
   1  sweeper       30      24     0       6      48     154      531
   2  hoarder       30      20     0      10      40     122      167
   3  harvester     30      16     0      14      32      23     1028
   4  idler         30       0     0      30       0       0        0
```

Une victoire vaut 2 points, un nul 1. À égalité de points, la somme des `carried` finaux départage, puis celle des
`energy` ; à égalité complète, les agents partagent le même rang. `--details` ajoute une ligne par match, avec sa carte
et sa graine, de quoi le rejouer seul avec `palestre match --seed`. `--map` (répétable) ajoute des cartes.

### `interop/` : nos cas pour les ordres que le corpus public ne fixe pas

Sept cas à nous, de la même forme que le corpus, pour les ordres de vérification de D-005 (`interop/README.md`). Ils
passent chez nous par construction ; ils sont faits pour être rejoués chez un autre groupe :

```bash
palestre corpus interop                          # 7/7 cas conformes
palestre corpus interop --server <hôte:port>     # contre le serveur d'un autre groupe
```

### `palestre fuzz` : le fuzzing différentiel

Des programmes tirés d'une graine, exécutés par notre machine, puis par une autre (D-020). **Ce que fait notre machine
sert de résultat attendu : une divergence dit que les deux machines diffèrent, pas laquelle a tort.**

Contre un serveur `palestre exec`, le nôtre ou celui d'un autre groupe :

```bash
palestre exec --listen 127.0.0.1:9000 &
palestre fuzz --server 127.0.0.1:9000 --seed 1 --cases 5000
```

```
graine 1, cas 0 à 4999, contre 127.0.0.1:9000
5000 cas, 12187 exécutions, 439 refus de chargement : aucune divergence
```

La commande s'arrête à la première divergence, avec le code de sortie 1. Le cas est réduit, affiché, et écrit dans
`fuzz-divergences/edge/` (ou sous `--out`). Voici ce qu'elle affiche contre une copie de notre serveur faussée exprès,
où `MOD` rend un reste du signe du diviseur :

```
672 cas, 1679 exécutions, 48 refus de chargement : aucune divergence avant le cas 672
DIVERGENCE  fuzz-s1-000672 [exec 0] : trace [0, 63, -5] au lieu de [0, -1, -5]
            (ce que fait le serveur, au lieu de ce que fait notre machine)
réduit      fuzz-s1-000672 [exec 0] : trace [57] au lieu de [-7]
            code de 39 octet(s), réduit à 7
            |     SENSE 112       ; 0x0000
            |     PUSHI16 64      ; 0x0002
            |     MOD             ; 0x0005
            |     TRACE           ; 0x0006
écrit dans  fuzz-divergences/edge/fuzz-s1-000672
pour reprendre après ce cas : --seed 1 --first 673
```

Le dossier écrit est un cas ordinaire (`corpus/FORMAT.md`) : l'autre groupe le rejoue avec le `demo-exec.py` du sujet,
sans notre code. Il ne rejoint `interop/` qu'une fois la clause relue ensemble (D-005).

Sans accès au serveur d'en face, on écrit les cas et on les lui donne :

```bash
palestre fuzz --emit cas-generes --seed 7 --cases 300
python3 scripts/demo-exec.py --mode fifo --palestre <leur binaire> check cas-generes/
```

Le cas numéro `i` de la graine `s` ne dépend que de `(s, i)` : `--seed s --first i --cases 1` le retrouve seul.

### `palestre asm` et `palestre disasm` : l'assembleur

```bash
cat > add.asm <<'EOF'
    LOAD 0
    PUSHI16 3
    ADD
    TRACE
    HALT
EOF
palestre asm add.asm -o add.pbc
palestre disasm add.pbc
```

`asm` n'affiche rien quand tout va bien. `disasm` donne un texte qui se réassemble à l'identique, avec l'adresse de
chaque instruction :

```
    LOAD 0          ; 0x0000
    PUSHI16 3       ; 0x0002
    ADD             ; 0x0005
    TRACE           ; 0x0006
    HALT            ; 0x0007
```

Une erreur s'affiche `fichier:ligne : message`, par exemple `add.asm:2 : mnémonique inconnu « FOO »`, avec le code
de sortie 1. La syntaxe est dans `journal/D-009-syntaxe-assembleur.md`.

### `palestre compile` : le langage `agon`

```bash
palestre compile agents/harvester.agon -o harvester.pbc
palestre asm agents/idler.asm -o idler.pbc
palestre match harvester.pbc idler.pbc --seed 1
```

```
tours joués : 100
agent 0 : (1, 6) énergie 49, porté 8, vivant, 0 faute(s)
agent 1 : (11, 7) énergie 0, porté 0, mort, 0 faute(s)
vainqueur : agent 0
```

C'est le même match que celui du récolteur écrit en assembleur : mêmes décisions, seul le gaz consommé change.
`--emit-asm` affiche l'assembleur généré, chaque instruction suivie de sa ligne dans le source (`; agon:12`). Une
erreur s'affiche `fichier:ligne : message`, par exemple `bad.agon:2 : variable inconnue « x »`, avec le code de
sortie 1. Le langage est décrit dans `journal/D-015-langage-agon.md`, sa compilation dans
`journal/D-016-generation-agon.md`.

`--optimize` (ou `-O`) active les optimisations de D-019 : le programme pose les mêmes rappels dans le même ordre et
trace les mêmes valeurs, pour moins de gaz. Le gaz d'un tour du récolteur, relevé avec `palestre run` dans les six
situations de sa stratégie :

| Situation                  | `harvester.asm` | `harvester.agon` | avec `--optimize` |
|----------------------------|-----------------|------------------|-------------------|
| manger                     | 43              | 61               | 44                |
| ramasser                   | 34              | 57               | 35                |
| aller vers un voisin (sud) | 158             | 272              | 161               |
| garder son cap             | 127             | 185              | 137               |
| prendre un nouveau cap     | 213             | 348              | 234               |
| attendre                   | 74              | 103              | 76                |

Par exemple, pour « ramasser » :

```bash
palestre compile --optimize agents/harvester.agon -o harvester-O.pbc
palestre run harvester-O.pbc --sense 2=100 --sense 3=0 --sense 4=3
```

La sortie contient `"gas_used":35`. Sans `--optimize`, `palestre compile` produit exactement le code de D-016 : c'est
la référence du test différentiel (`crates/agon/tests/optimize.rs`).

### `palestre verify` : le vérificateur statique

```bash
palestre verify add.pbc
palestre verify corpus/edge/023-call-stack-overflow/program.pbc
```

```
pile max : 2, appels max : 0, états : 5
sûr : aucune faute structurelle possible
```

```
0x0005 CallStackOverflow
pile max : 0, appels max : 16, états : 33
```

Une ligne par faute possible, avec son adresse, puis les bornes ; le code de sortie vaut 1 dès qu'une faute est
possible. Les fautes qui dépendent des valeurs (`DivByZero`, `OutOfGas`…) ne sont pas cherchées, et un `JMPX` ou un
`CALLX` donne toujours un `BadJump` possible. Le détail est dans `journal/D-014-verificateur-statique.md`.

### `palestre run` : un tour en local

```bash
palestre run add.pbc --mem 0=2 --budget 10
```

```
{"calls":[],"result":{"act":null,"fault":null,"gas_used":7,"mem":[2,0,…],"trace":[5]}}
```

(la mémoire complète a 256 cases). C'est la forme d'une exécution de `expected.json` dans le corpus. Les rappels se
scriptent : `--sense K=V` (un capteur absent répond `BadSensor`), `--act true|false`, `--rand V` (répétable).

## Les tests

```bash
cargo test --workspace                          # 357 tests, dont 15 propriétés proptest
PROPTEST_CASES=5000 cargo test --release        # les propriétés, plus longuement
```

Le temps d'un tour se mesure avec `criterion` (D-022), hors de la démonstration : environ une minute et demie.

```bash
cargo bench -p vm                                # huit charges : chargement, boucles, un tour du récolteur, un tour vide
cargo bench -p vm -- --save-baseline avant       # garder ces chiffres…
cargo bench -p vm -- --baseline avant            # …et s'y comparer après un changement
```

Les nanosecondes dépendent de la machine ; ce qui se compare, ce sont deux mesures faites à la suite. Les chiffres de
référence et les essais retirés sont dans `journal/D-022-optimisation-vm.md`.

Le moteur (`pbc` et `vm`) compile sans `std`, avec `alloc` seul (D-021). La preuve est une compilation pour une cible
où `std` n'existe pas, un Cortex-M3 sans système :

```bash
rustup target add thumbv7m-none-eabi
cargo build -p pbc -p vm --target thumbv7m-none-eabi
```

Compilable, pas exécuté : nous n'avons ni carte ni émulateur, et un programme embarqué devrait fournir son allocateur.

Le fuzzing demande la chaîne nightly et `cargo-fuzz`, il ne fait pas partie de la démonstration :
`cd fuzz && cargo +nightly fuzz run load` (ou `execute`, `connection`). Les campagnes déjà faites sont dans
`journal/D-012-strategie-de-robustesse.md`.
