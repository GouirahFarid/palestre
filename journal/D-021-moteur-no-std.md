# D-021 — Le moteur sans `std` : `pbc` et `vm` en `no_std` avec `alloc`

- **Identifiant :** D-021
- **Date :** 2026-12-22
- **Auteurs :** Farid GOUIRAH
- **Statut :** proposée
- **Commits concernés :** *à compléter*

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

Ce que nous en avons vérifié : *à rédiger.*

## 4. Ce que nous avons décidé, et pourquoi

*À rédiger.*

## 5. Ce qui nous ferait changer d'avis

*À rédiger.*

## Historique

- 2026-12-22 — proposée.
