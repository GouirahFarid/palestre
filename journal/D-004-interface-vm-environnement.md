# D-004 — Interface VM ↔ environnement : une machine à reprises

- **Identifiant :** D-004
- **Date :** 2026-10-27
- **Auteurs :** Chaimae Faris
- **Statut :** révisée
- **Commits concernés :** `974c7aa` (proposition), `8285cf0` (cycle et `Step`), `856d8a0` (rappels et `Env`)

## 1. Contexte

`SENSE`, `ACT` et `RAND` interrogent un environnement : l'arène en local, le client réseau sous l'annexe K (K.1, K.6).
Le sujet interdit `serde` dans la boucle interne de la VM et toute allocation pendant un tour (README §3). K.6 ajoute
qu'un rappel qui échoue (client parti) doit fermer la connexion **sans** `RESULT`.

## 2. Options envisagées

### Option A — un trait `Env` appelé depuis la boucle
`fn run(&mut self, env: &mut impl Env)`.

Compromis : simple et familier. Mais l'implémentation réseau sérialise du JSON et fait des E/S *à l'intérieur* de la
boucle, et un échec réseau impose un type d'erreur générique (`Env::Error`) qui traverse toute la VM.

### Option B — une machine à reprises
`run(self) -> Step` rend la main à chaque rappel, avec un jeton typé (`SenseCall`, `ActCall`, `RandCall`) dont la
méthode `answer` relance la machine.

Compromis : la boucle reste pure (ni E/S, ni JSON, ni allocation), et l'appelant (serveur, arène, corpus) gère ses
erreurs chez lui. Répondre à une question qui n'a pas été posée est impossible à écrire, car chaque `answer` consomme
son jeton. En contrepartie, la machine (environ 2,7 Ko) est déplacée par valeur à chaque rappel : c'est une copie
mémoire, pas une allocation.

## 3. Ce que l'assistant IA a proposé

L'option B, plus un trait `Env` et une fonction `run_with(machine, env)` pour les environnements qui répondent
toujours (arène, corpus, client) ; le serveur, lui, pilote `Step` directement. Clippy signalera `large_enum_variant`
sur `Step` : on l'autorise localement, avec un commentaire qui renvoie à cette entrée, plutôt que d'allouer une `Box`
à chaque rappel.

L'assistant a aussi écrit le code de `crates/vm` et ses 18 tests. À ce stade, `Step` n'a qu'une
variante, `Done` : les rappels arrivent ensuite.

Ce que nous en avons vérifié : `cargo test -p vm` passe (66 tests, dont les 13 de `crates/vm/tests/callbacks.rs`).
Nous avons relu les jetons `SenseCall`, `ActCall` et `RandCall` et leur méthode `answer` dans
`crates/vm/src/machine.rs`, ainsi que la boucle `run_with` dans `crates/vm/src/env.rs`. La machine pèse environ 2,7 Ko
et elle est déplacée à chaque rappel : c'est une copie en mémoire, pas une allocation, et nous l'acceptons.

## 4. Ce que nous avons décidé, et pourquoi

Nous retenons l'option B : la machine à reprises, avec le trait `Env` et `run_with` pour les environnements locaux.

D'abord, il n'y a aucune E/S dans la boucle de la VM. Le serveur de l'annexe K recevra un jeton, enverra
la question au client, attendra sa réponse, puis relancera la machine avec `answer` : le JSON et le réseau restent en
dehors de la VM.

Ensuite, les erreurs restent chez celui qui les rencontre. Si le client se déconnecte pendant un rappel, c'est le
serveur qui le voit et qui ferme la connexion sans `RESULT` (K.6) ; la VM n'a pas besoin d'un type d'erreur générique
pour cela.

Enfin, `answer` consomme son jeton : répondre deux fois, ou répondre à une question qui n'a pas été posée, ne compile
pas.

L'arène et le corpus ont toujours la réponse sous la main : pour eux, `run_with` fait la boucle.

## 5. Ce qui nous ferait changer d'avis

Une mesure montrant que la copie de la machine à chaque rappel pèse (peu probable : un tour pose au plus 200 rappels
`RAND` au budget de 1000), ou une v2 où l'environnement devrait observer la machine pendant le rappel.

## Révision du 2026-12-23

Le jeton ne porte plus la machine par valeur. `Machine::new` alloue l'état une fois (`Box`), et chaque jeton porte ce
pointeur (D-022). Le compromis écrit ici, « une copie mémoire, pas une allocation », est donc renversé : une
allocation par tour, et plus de copie de 2,7 Ko à chaque rappel.

Ce qui ne change pas : l'interface. `answer` consomme toujours son jeton, on ne peut toujours ni répondre deux fois ni
répondre à une question qui n'a pas été posée, et aucun appelant n'a été modifié.

La règle du sujet (README §3) vise la boucle d'exécution : cette allocation a lieu avant elle, dans `Machine::new`, au
même endroit que la réservation de la trace, qui existait déjà.

## Historique

- 2026-10-27 — proposée.
- 2026-11-21 — adoptée.
- 2026-12-23 — révisée par Farid GOUIRAH : l'état de la machine est alloué une fois par tour (D-022).
- 2026-12-24 — reformulée, sans changer la décision : les numéros de tâche et les renvois au plan de départ de
  l'assistant sont remplacés par le nom des crates et des entrées.
