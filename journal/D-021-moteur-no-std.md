# D-021 — Le moteur sans `std` : `pbc` et `vm` en `no_std` avec `alloc`

- **Identifiant :** D-021
- **Date :** 2026-12-22
- **Auteurs :** Farid GOUIRAH
- **Statut :** adoptée
- **Commits concernés :** `e3c237b` (proposition), `2a0372d` (`pbc` et `vm` en `no_std`), `1588f7c` (CI), `d0f88ba` (documentation)

## 1. Contexte

Le bonus du README (§6) : « rendre votre moteur d'exécution compilable en environnement embarqué sans `std` (`alloc`
seul), ou exécutable dans un navigateur web via WebAssembly ».

Le moteur, chez nous, ce sont deux crates : `pbc` (le format, les opcodes, le décodage) et `vm` (la machine). D-001 les
a séparées du reste pour qu'elles ne touchent ni au réseau, ni à l'horloge, ni à une source d'aléa, et
`docs/ARCHITECTURE.md` l'affirme. Mais **rien ne le vérifie** : c'est une phrase, et un `use std::time::Instant` dans
`vm` compilerait sans que personne ne le voie.

Ce que les deux crates prennent aujourd'hui à la bibliothèque standard :

- `std::fmt` (`pbc/src/fault.rs`) et `std::num::NonZeroU16` (`vm/src/machine.rs`), qui existent tels quels dans `core` ;
- `Vec`, pour les constantes et le code d'un programme, et pour la trace d'un tour : il vient de `alloc` ;
- `thiserror`, pour `LoadError`. Ses fonctions par défaut demandent `std`.

Rien d'autre : pas de fichier, pas de socket, pas d'horloge, pas de `HashMap`.

## 2. Options envisagées

### Option A — ne rien changer
Compromis : aucun risque. Mais la phrase de l'architecture reste une promesse, et le bonus n'est pas fait.

### Option B — `#![no_std]` sans condition, avec `alloc`
Les deux crates déclarent `#![no_std]` et `extern crate alloc`. `std::fmt` et `std::num` deviennent `core::fmt` et
`core::num`, `Vec` vient de `alloc::vec`. `thiserror` est pris sans ses fonctions par défaut.

Compromis : aucune fonction Cargo, aucun `cfg`, un seul code compilé partout. Les autres crates, qui ont `std`, s'en
servent comme avant : `core::error::Error` et `std::error::Error` sont le même trait. En échange, `pbc` et `vm` ne
pourront plus jamais nommer `std`, même pour un test rapide dans `src/`.

### Option C — une fonction `std` activée par défaut
`#![cfg_attr(not(feature = "std"), no_std)]`, la forme la plus répandue dans l'écosystème.

Compromis : elle sert quand une crate offre *plus* avec `std` (des `impl` pour `std::io`, par exemple). Les nôtres
n'offriraient rien de plus. On aurait deux configurations à compiler et à tester pour un code identique, et la version
`no_std` deviendrait celle que personne ne compile.

### Option D — sans `alloc` non plus
Des tampons de taille fixe à la place des `Vec` : un programme emprunté (`&[u8]`), une trace bornée.

Compromis : le moteur tournerait sur une cible sans tas. Mais la trace d'un tour peut compter jusqu'à 65 535 valeurs
(un `TRACE` coûte 1 de gaz), et un programme jusqu'à 4095 constantes et 65 535 octets : il faudrait soit réserver ce
maximum, soit changer l'API de `Program` et de `Report`, que huit crates utilisent. Le sujet demande « `alloc` seul ».

### Option E — le portage WebAssembly
L'autre moitié de la phrase du sujet : exécuter le moteur dans un navigateur.

Compromis : démonstration plus visible. Mais `wasm32-unknown-unknown` fournit une `std` : y compiler ne prouve rien sur
`no_std`. Et parler au JavaScript demande soit `wasm-bindgen`, qui n'est pas dans les dépendances autorisées, soit des
fonctions `extern "C"` et donc `unsafe`, que le workspace interdit.

## 3. Ce que l'assistant IA a proposé

L'option B, avec ces choix :

- **la preuve est une compilation pour une cible qui n'a pas de `std`** : `thumbv7m-none-eabi` (un Cortex-M3 sans
  système). Sur une telle cible, `std` n'existe pas : si `pbc`, `vm` ou une de leurs dépendances en demandait un
  morceau, la compilation échouerait. Compiler pour Linux avec `#![no_std]` ne suffirait pas : une dépendance pourrait
  encore tirer `std` sans qu'on le voie ;
- **la CI le rejoue** : une étape `cargo build -p pbc -p vm --target thumbv7m-none-eabi`. Sans elle, la propriété se
  perdrait au premier ajout de dépendance ;
- **`thiserror` sans ses fonctions par défaut pour tout le workspace**, et chaque crate qui a `std` redemande la
  fonction `std` dans son propre `Cargo.toml`. Cargo ne permet pas l'inverse : une crate ne peut pas retirer une
  fonction par défaut que le workspace a laissée ;
- **le comportement ne change pas** : les mêmes tests, le même corpus (65/65), les mêmes cas du fuzzer (D-020) contre
  notre serveur. Aucun test nouveau n'est nécessaire pour le comportement ; ce qui est nouveau est vérifié par le
  compilateur ;
- **la phrase de l'architecture devient vérifiée** : dans une crate `no_std`, `std::net`, `std::fs` et `std::time` ne
  peuvent pas être nommés.

Trois limites, à écrire ici et dans la documentation :

- **compilable, pas exécuté.** Nous n'avons ni carte ni émulateur. Un programme embarqué devrait fournir un allocateur
  global et un gestionnaire de panique : les deux demandent `unsafe` ou une dépendance hors liste, nous ne les écrivons
  pas ;
- **« jamais de panique » ne couvre pas la mémoire épuisée.** Un `Vec` qui ne peut pas grandir arrête le programme.
  Sur un serveur c'est théorique ; sur une cible à quelques kilooctets, non. `Machine::new` réserve d'avance la trace
  entière, `budget × 8` octets, soit 512 Ko pour un budget de 65 535 : c'est le premier endroit qui casserait ;
- le portage WebAssembly n'est pas fait (option E).

L'assistant a ensuite fait le changement. Il tient en peu de lignes : `#![no_std]` et `extern crate alloc` dans les
deux `lib.rs`, quatre `use alloc::vec::Vec`, `std::fmt` et `std::num` remplacés par `core`, `thiserror` sans ses
fonctions par défaut dans le `Cargo.toml` du workspace et `features = ["std"]` dans cinq crates (`agon`, `arena`, `asm`,
`corpus`, `exec`). Aucune ligne de logique n'a changé. Aucun écart à la proposition.

Ce que l'assistant a lancé, et ses résultats :

- `cargo build -p pbc -p vm --target thumbv7m-none-eabi` réussit, avec la chaîne stable et avec Rust 1.85 ;
- `cargo tree -p vm --target thumbv7m-none-eabi` : `vm` dépend de `pbc`, qui dépend de `thiserror`, et rien d'autre
  n'est compilé pour la cible (`thiserror-impl` et ses dépendances sont des macros, elles tournent sur la machine qui
  compile) ;
- **la preuve prouve-t-elle quelque chose ?** Trois contrôles, qui doivent tous échouer :
  1. le code d'avant ce changement, compilé pour la même cible : `can't find crate for std`. L'erreur vient de
     `thiserror`, pas de notre code : la dépendance était le premier obstacle ;
  2. le code d'après, mais en redonnant à `thiserror` sa fonction `std` (`--features thiserror/std`) : même erreur.
     Une dépendance qui tirerait `std` serait donc vue ;
  3. un `use std::time::Instant;` ajouté dans `crates/vm/src/env.rs` : `cannot find module or crate std`, dès la
     compilation pour Linux ;
- `cargo test --workspace` passe (341 tests, le même nombre qu'avant), `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo fmt --check` et `cargo +1.85 check --workspace --all-targets` aussi ;
- le corpus public : 65/65 dans notre VM, contre notre serveur, et par `demo-exec.py` en `tcp` et en `fifo` ; 2000 cas
  du fuzzer contre notre serveur, aucune divergence ;
- la crate `fuzz/` (hors workspace) passe toujours `cargo check`.

Ce que ces résultats ne montrent pas : que le moteur **tourne** sans `std`. Rien n'a été exécuté sur la cible. La
compilation dit que le code n'a besoin que de `core` et de `alloc` ; elle ne dit rien de la mémoire qu'il lui faut,
et la deuxième limite ci-dessus (la trace réservée d'avance) n'a pas été mesurée.

Ce que nous en avons vérifié, le 24 décembre sur `master` (`5caadb7`), en relançant les commandes avec l'assistant :
`cargo build -p pbc -p vm --target thumbv7m-none-eabi` réussit avec la chaîne stable et avec Rust 1.85. Une recherche
de `std::` dans `crates/pbc/src` et `crates/vm/src` ne rend aucune ligne. `cargo tree -p vm --target
thumbv7m-none-eabi` montre `vm`, `pbc` et `thiserror`, puis seulement des macros. Le contrôle a été refait sur une
copie du dépôt : un `use std::time::Instant;` ajouté dans `crates/vm/src/env.rs` est refusé (« cannot find module or
crate `std` »). Rien n'a été exécuté sur la cible.

## 4. Ce que nous avons décidé, et pourquoi

Nous retenons l'option B : `#![no_std]` sans condition et `extern crate alloc` dans `pbc` et `vm`. La preuve est une
compilation pour `thumbv7m-none-eabi`, une cible où `std` n'existe pas, et la CI la rejoue.

Le sujet demande « `alloc` seul », et c'est exactement ce que nos deux crates utilisaient déjà : `core::fmt`,
`core::num` et `Vec`. Le changement tient en quelques lignes, sans une ligne de logique.

Les autres options : une fonction `std` (C) sert quand une crate offre plus avec `std`. Les nôtres n'offriraient rien
de plus : on aurait deux configurations pour un code identique, et celle sans `std` serait celle que personne ne
compile. Sans `alloc` (D), il faudrait changer `Program` et `Report`, que les autres crates utilisent, pour aller
au-delà de ce que le sujet demande. WebAssembly (E) ne prouve rien sur `no_std`, puisque `wasm32-unknown-unknown` a
une `std`, et demande `wasm-bindgen` ou `unsafe`.

Un gain que nous n'attendions pas : la phrase de `docs/ARCHITECTURE.md` (le moteur ne touche ni au réseau, ni à
l'horloge, ni au hasard) était une promesse. C'est maintenant le compilateur qui la tient.

### Ce qui prouve le bonus

Pas un test, une compilation : `cargo build -p pbc -p vm --target thumbv7m-none-eabi`, dans la CI. Trois contrôles
montrent qu'elle échoue quand il le faut : le code d'avant, `thiserror` avec sa fonction `std`, et un
`use std::time::Instant` dans `vm`. Le comportement n'a pas changé : mêmes 341 tests, même corpus.

Nous en acceptons les limites :

- **compilable, pas exécuté** : ni carte ni émulateur, pas d'allocateur global ni de gestionnaire de panique ;
- « jamais de panique » ne couvre pas la mémoire épuisée. `Machine::new` réserve la trace entière, `budget × 8` octets ;
- depuis D-022, un programme chargé garde en plus 8 octets par octet de code, jusqu'à 524 280 octets. D-022 a rendu le
  moteur plus rapide et plus gourmand en mémoire : c'est un pas en arrière pour une petite cible, et nous l'assumons ;
- `pbc` et `vm` ne peuvent plus nommer `std`, même pour un essai rapide.

## 5. Ce qui nous ferait changer d'avis

Une vraie cible, carte ou émulateur, sur laquelle faire tourner le moteur : on mesurerait enfin la mémoire. Si la
trace réservée d'avance ou la table de D-022 n'y tiennent pas, on irait vers l'option D pour la trace (une borne
fixée par l'appelant), et la table deviendrait optionnelle.

Un besoin réel de `std` dans `pbc` ou `vm`, par exemple une `impl` pour `std::io` : on passerait à la fonction `std`
de l'option C, en compilant les deux configurations dans la CI.

Une dépendance du moteur qui ne sait pas se passer de `std` : la CI échouerait le jour même. On écrirait à la main ce
qu'elle apportait, comme `thiserror` pourrait l'être pour `LoadError`.

## Historique

- 2026-12-22 — proposée.
- 2026-12-24 — adoptée. Sections 4 et 5 rédigées avec l'assistant, à partir de ce que la section 3 a mesuré.
- 2026-12-24 — vérifications relancées sur `master` et consignées en fin de section 3.
