# Architecture

## Les crates

Le dépôt est un workspace Cargo (D-001). Chaque crate a un rôle, et les dépendances ne vont que vers le bas. Le
schéma montre les principales, le tableau les donne toutes :

```
                    palestre            dépend des neuf autres
                       │
        ┌──────────────┼──────────────┬──────────────┐
        ▼              ▼              ▼              ▼
     corpus          arena         verify           asm
        │              │              │              │
        ▼              │              │              │
      exec             │              │              │
        │              │              │              │
        ├────► vm ◄────┴──────────────┘              │
        │      │                                     │
        ▼      │                                     │
       pbc ◄───┴─────────────────────────────────────┘
```

| Crate      | Dépend de         | Rôle                                                                                   |
|------------|-------------------|----------------------------------------------------------------------------------------|
| `pbc`      | —                 | le format : chargement d'un `.pbc` (annexe A), table des opcodes et décodage (B.7), les 16 fautes |
| `vm`       | `pbc`             | la machine : cycle de B.2, gaz, pile, mémoire de 256 cases, rappels rendus comme des jetons (`Step`) |
| `asm`      | `pbc`             | l'assembleur et le désassembleur (D-009)                                                |
| `exec`     | `pbc`, `vm`       | l'annexe K : trames et lignes de texte (K.2, D-017), messages JSON, serveur, client     |
| `corpus`   | `pbc`, `vm`, `exec`, `arena` | la lecture des cas du corpus et leur rejeu, dans notre VM ou contre un serveur ; le générateur de cas du fuzzing différentiel, qui tire ses programmes du `SplitMix64` de l'arène (D-020) |
| `arena`    | `pbc`, `vm`       | le match : carte, tour (E.2), capteurs, actions, journal ; le tournoi (D-018)            |
| `replay`   | `arena`, `vm`     | le rejeu visuel : une page HTML statique, sans script, tirée du journal d'un match ; rien n'y est recalculé (D-023) |
| `verify`   | `pbc`, `vm`       | le vérificateur statique : tous les états abstraits atteignables, avant toute exécution (D-014) |
| `agon`     | `pbc`, `asm`      | le langage des agents : analyse écrite à la main (D-015), vérifications et génération de code (D-016), optimisations (D-019) |
| `palestre` | toutes            | le binaire : `exec`, `corpus`, `fuzz`, `asm`, `disasm`, `compile`, `verify`, `run`, `match`, `replay`, `tournament` |

`pbc` et `vm` ne dépendent de rien qui touche au monde extérieur : ni réseau, ni horloge, ni source d'aléa. Le
compilateur le vérifie : les deux crates sont `#![no_std]` avec `alloc` (D-021), `std::net`, `std::fs` et `std::time`
n'y existent pas, et la CI les compile pour `thumbv7m-none-eabi`, une cible sans `std`. Seul `exec`
ouvre des sockets et les deux fichiers de `--in`/`--out`, et la seule source d'aléa est le `SplitMix64` de l'arène, tiré d'une graine explicite (D-010).

## Le trajet d'un `EXEC`

Un client a déjà ouvert la connexion (`OPEN`, `READY`) et soumis son programme (`SUBMIT`, `SESSION`). Il envoie
maintenant `EXEC`.

1. **La trame.** `exec::server::serve` accepte les connexions une par une, et `handle_connection` enveloppe le flux
   dans un `BinaryChannel` avant d'appeler `handle_channel`, qui crée la `Connection` et ses sessions. Dans
   `Connection::run`, `receive` appelle `Channel::recv` : en binaire, c'est `frame::read_frame` avec la borne
   `CLIENT_MAX_LEN`, et un type inconnu ou une longueur hors borne donne `bad_frame` avant toute lecture du contenu
   (K.2).
2. **Le message.** `Connection::exec` décode le JSON en `message::Exec` (`parse`, sinon `bad_frame`), puis vérifie dans
   l'ordre de D-007 : l'identifiant de session (`valid_session_id`), les 256 cases de `mem` (`bad_memory`), le budget
   dans `1..=65535` (`bad_budget`), et enfin l'existence de la session (`no_such_session`, qui laisse la connexion
   ouverte).
3. **La machine.** `execute` crée `vm::Machine::new(program, mem, budget)` et appelle `run`. `Machine::run`
   (`crates/vm/src/machine.rs`) applique B.2 à chaque pas : lire l'instruction, prélever son gaz avec
   `gas_left.checked_sub(gas)`, exécuter, avancer. L'instruction n'est pas décodée à ce moment : `Program` a décodé
   son code une fois, au chargement, **à chaque octet** (`Program::at`, D-022), puisqu'un saut peut atterrir au milieu
   d'un opérande (A.3).
4. **Un rappel.** Sur un `SENSE`, la machine s'arrête et rend `Step::Sense(SenseCall)` : le jeton contient un pointeur
   vers l'état de la machine, alloué une fois par `Machine::new` (D-022). Le serveur envoie la trame `SENSE {k}` (`SenseReq`) et attend la réplique avec
   `reply::<Sensed>(FrameType::Sensed)` ; toute autre trame donne `unexpected_message`. `Sensed::to_answer` en fait
   une valeur ou une faute, et `SenseCall::answer` la rend à la machine, qui repart et rend le `Step` suivant.
5. **Les autres rappels.** Même chemin pour `ACT`/`ACTED` (`ActReq::from_action`, puis `ActCall::answer(acted.ok)`)
   et pour `RAND`/`DREW` (`RandCall::answer(drew.value)`).
6. **Le résultat.** Au `HALT` ou à la première faute, `Machine::run` rend `Step::Done(Report)`. Le serveur le convertit
   avec `ResultMsg::from_report` et l'envoie dans une trame `RESULT` (`write_frame`).

Le jeton impose l'ordre du protocole par les types (D-004) : `answer` consomme le jeton, donc on ne peut ni répondre
deux fois au même rappel, ni relancer la machine sans répondre. Le programme n'est jamais copié : `Machine<'p>`
l'emprunte à la session pendant toute l'exécution.

La forme `palestre exec --in <in> --out <out>` suit le même trajet (D-017). `server::serve_files` ouvre `<in>` puis
`<out>`, et donne à `handle_channel` un `TextChannel` (`crates/exec/src/text.rs`) à la place du `BinaryChannel` :
`recv` lit une ligne `NOM JSON` bornée et rend le même `Frame`, les octets du `SUBMIT` déjà sortis de l'hexadécimal.
À partir de l'étape 2, plus rien ne distingue les deux formes : la machine d'états ne connaît que le trait `Channel`
(`crates/exec/src/channel.rs`).

Le même mécanisme sert hors du réseau. `vm::run_with` (`crates/vm/src/env.rs`) pilote une machine avec un `Env` qui
répond toujours tout de suite : l'arène (`TurnEnv`, dans `arena::Arena::play_turn`), le rejeu du corpus
(`corpus::InProcess` et `Replay`) et `palestre run` (`Scripted`).

## Si la spécification change

Le sujet annonce une version suivante de la spécification. Nous avons répété l'ajout d'un opcode sur une copie du
dépôt (un `MIN` inventé, `0x16`, `a b -- m`, gaz 1) pour savoir ce qui nous arrête, et ce qui ne nous arrête pas.

Dans l'ordre où les choses cassent :

1. **Récupérer le nouveau `SPEC-PBC-v1.md`.** `crates/pbc/tests/spec_table.rs` lit la table de B.3 dans ce fichier et
   la compare à la nôtre : octet, opérande, gaz, effet sur la pile. Il nomme l'opcode ajouté ou le coût modifié. C'est
   le seul garde-fou pour `Op::ALL` et `Op::from_byte` : sans lui, un opcode oublié dans ces deux listes se décode
   en `BadOpcode` et tous les autres tests passent (c'est ce que la répétition a montré).
2. **`crates/pbc/src/op.rs`** : la variante de `Op`, `ALL` et sa longueur, `from_byte`, puis `info` et `stack_effect`,
   que le compilateur réclame.
3. **`crates/pbc/src/instr.rs`** : la variante de `Instr`, puis `op`, `decode` et `encode`, que le compilateur
   réclame tous les trois (aucun n'a de bras `_`).
4. **`crates/vm/src/machine.rs`** : l'exécution, réclamée par le compilateur.
5. **`crates/verify/src/lib.rs`** : la suite de l'instruction, réclamée par le compilateur. Un saut nouveau ne peut pas
   passer pour une instruction qui continue.
6. **Les nombres écrits à la main** : `43` dans `crates/pbc/tests/decode.rs` (deux tests) et dans les commentaires de
   `op.rs`.
7. **La version** : `SPEC_VERSION` dans `crates/pbc/src/lib.rs`, seul endroit du code ; puis les tests qui écrivent
   `1.9.0` en dur (`crates/exec/tests/`, `crates/pbc/tests/smoke.rs`) et les `expected.json` de `interop/`.

Ce qui suit tout seul : l'assembleur et le désassembleur prennent le mnémonique dans `info`, et les générateurs de
programmes des tests de propriétés tirent dans `Op::ALL`. Avec ces sept points, `MIN` s'assemblait, s'exécutait et
passait le vérificateur.

Ce que la répétition ne couvre pas : un changement de sémantique d'un opcode existant, que seuls les cas du corpus
montrent, et un changement du protocole de l'annexe K.

## Les invariants

Où chacun des six invariants du README (§1) est garanti dans le code, et quel test le prouve.

| Invariant | Où il est garanti | Ce qui le prouve |
|-----------|-------------------|------------------|
| 1. Déterminisme | `pbc` et `vm` n'utilisent ni horloge, ni aléa, ni réseau : elles sont `#![no_std]`, ces modules de `std` n'y existent pas (D-021). `RAND` sort de la VM par `Step::Rand` (`crates/vm/src/machine.rs`) : c'est l'environnement qui répond. Dans l'arène, ce générateur est `SplitMix64::new(config.seed)` (`crates/arena/src/rng.rs`, créé dans `Arena::new`). | `execution_is_deterministic` (`crates/vm/tests/props.rs`) ; `matches_are_deterministic_and_their_log_round_trips` et `splitmix64_matches_the_reference_sequence` (`crates/arena/tests/rules.rs`) ; la compilation de `pbc` et `vm` pour `thumbv7m-none-eabi` (`.github/workflows/ci.yml`) |
| 2. Terminaison | `Machine::run` (`crates/vm/src/machine.rs`) prélève `gas_left.checked_sub(instr.gas())` avant d'exécuter, sinon `OutOfGas`. `HALT` est le seul des 43 opcodes à coûter 0 dans `Op::info` (`crates/pbc/src/op.rs`). | `any_program_terminates_within_its_budget` (`crates/vm/tests/props.rs`) ; `halt_still_runs_with_no_gas_left` (`crates/vm/tests/core.rs`) ; l'argument écrit dans D-012 |
| 3. Atomicité du tour | `Arena::play_turn` (`crates/arena/src/turn.rs`) prend `snapshot = self.world.clone()` avant la machine et remet `self.world = snapshot` après une faute ; le gaz, la trace et l'action tentée vont quand même au journal. La VM, elle, ne restaure rien : elle rend la mémoire telle quelle dans le `Report`. | `a_fault_restores_the_agent_and_the_world` et `a_fault_still_costs_the_turn_energy` (`crates/arena/tests/rules.rs`) ; `writes_before_a_fault_stay_in_the_report` (`crates/vm/tests/memory.rs`) ; D-011 |
| 4. Isolation | `Memory = [i64; MEM_SIZE]` (`crates/vm/src/lib.rs`). `Machine::cell` (`crates/vm/src/machine.rs`) : une adresse dépilée (`LOADX`, `STOREX`) passe par `usize::try_from` puis `mem.get_mut`, sinon `OutOfBounds`. L'immédiat de `LOAD`/`STORE` est un `u8`, donc toujours dans `0..=255`. | `addresses_outside_0_255_are_out_of_bounds` et `missing_operands_underflow_before_bounds_are_checked` (`crates/vm/tests/memory.rs`) |
| 5. Absence de panic | `unsafe_code = "forbid"`, et `unwrap_used`, `expect_used`, `panic` en `deny` pour tout le workspace (`Cargo.toml`) ; en plus `indexing_slicing` et `arithmetic_side_effects` dans `pbc` et `vm` (leur `lib.rs`, D-001). `Program::load` (`crates/pbc/src/program.rs`) vérifie `MAX_CONSTANTS` et `MAX_CODE_LEN` avant d'allouer, et `read_frame` (`crates/exec/src/frame.rs`) vérifie la longueur annoncée avant d'allouer. | `load_never_panics_on_arbitrary_bytes`, `a_corrupted_byte_never_panics`, `decode_never_panics` (`crates/pbc/tests/props.rs`) ; `arbitrary_bytes_never_crash_the_server` (`crates/exec/tests/props.rs`) ; les cibles `fuzz/fuzz_targets/{load,execute,connection}.rs` et leurs campagnes (D-012) |
| 6. Coût annoncé | Une seule table de gaz, `Op::info` (`crates/pbc/src/op.rs`), lue par `Op::gas` et `Instr::gas`. `Machine::run` ne facture que `instr.gas()`, et ni `pbc` ni `vm` ne lisent l'horloge. | `gas_table_matches_b3` et `every_opcode_decodes_and_carries_its_gas` (`crates/pbc/tests/decode.rs`) ; `our_opcode_table_is_the_one_the_spec_prints`, qui relit la table dans la spec (`crates/pbc/tests/spec_table.rs`) ; `a_larger_budget_never_changes_a_run_that_did_not_run_out` (`crates/vm/tests/props.rs`) ; le `gas_used` comparé dans chaque cas du corpus (`crates/corpus/src/check.rs`) |
