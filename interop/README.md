# `interop/` : nos cas pour les points que le corpus public ne tranche pas

Ce dossier n'est pas le corpus du sujet (`corpus/`, que nous ne modifions jamais). Il a la même forme
(`corpus/FORMAT.md`), mais ses cas sont les nôtres : chacun pose une question d'ordre de vérification à laquelle
aucun cas public ne répond, et que D-005 a tranchée seule.

**Ce que ces cas ne prouvent pas.** Leur `expected.json` sort de notre propre VM (`palestre run`). Qu'ils passent
chez nous ne montre donc rien de plus que les tests de `crates/vm` : ils fixent notre choix. Ils ne servent que
rejoués sur l'implémentation d'un autre groupe, où un écart dit lequel des deux ordres l'autre groupe a pris.

## Les cas

Chaque ligne donne notre réponse, puis ce que rendrait l'autre lecture de la spécification.

- `901-stack-sense-on-a-full-stack` : `SENSE 1` avec 64 valeurs sur la pile. Nous : le rappel `SENSE` est posé, puis
  `StackOverflow` (gaz 72). Autre lecture : `StackOverflow` sans aucun rappel.
- `902-stack-rand-on-a-full-stack` : `RAND` avec 64 valeurs. Nous : le rappel `RAND` est posé, puis `StackOverflow`.
  Autre lecture : `StackOverflow` sans rappel.
- `903-stack-const-out-of-table-on-a-full-stack` : `CONST 0`, table vide, pile pleine. Nous : `BadConst`. Autre
  lecture : `StackOverflow`.
- `904-call-bad-target-with-a-full-call-stack` : un 17e `CALL` dont la cible ne porte pas `JUMPDEST`. Nous :
  `CallStackOverflow`. Autre lecture : `BadJump`.
- `905-act-unknown-action-on-an-empty-stack` : `ACT 9` sur une pile vide. Nous : `StackUnderflow`. Autre lecture :
  `BadAction`.
- `906-act-second-act-with-an-unknown-action` : un `TAKE` réussi, puis `ACT 9`. Nous : `BadAction`, un seul rappel.
  Autre lecture : `AlreadyActed`.
- `907-act-second-act-on-an-empty-stack` : un `TAKE` réussi, puis `ACT 1` sur une pile vide. Nous : `StackUnderflow`.
  Autre lecture : `AlreadyActed`.

D-007 (codage JSON et validation) n'a pas de cas ici : ses questions portent sur les messages eux-mêmes (champ
inconnu, nombre hors de `i64`), et le format du corpus ne décrit que des programmes et des réponses aux rappels.

## Les rejouer

Chez nous, pour vérifier que les fichiers sont cohérents (`cargo test` le fait aussi) :

```bash
palestre corpus interop
```

Sur le serveur d'un autre groupe, déjà lancé en TCP :

```bash
palestre corpus interop --server <hôte:port>
```

Sur le binaire d'un autre groupe, avec le client du sujet, sous les deux formes de l'annexe K :

```bash
python3 scripts/demo-exec.py --mode tcp  --palestre <leur binaire> check interop/
python3 scripts/demo-exec.py --mode fifo --palestre <leur binaire> check interop/
```

Un cas `divergent` n'est pas une erreur de leur part ni de la nôtre : c'est une réponse à noter dans D-005, section
« À confronter à J4 », avec le nom du groupe. Si la majorité fait autrement, D-005 est à réviser.

## Refaire un cas

`program.asm` est la source, `program.pbc` et `expected.json` en sortent :

```bash
palestre asm interop/edge/<cas>/program.asm -o interop/edge/<cas>/program.pbc
palestre run interop/edge/<cas>/program.pbc [--sense K=V] [--rand V] [--act true]
```

La sortie de `palestre run` est une exécution ; `expected.json` l'enveloppe dans
`{"spec_version":"1.9.0","executions":[…]}`. Les réponses passées à `palestre run` doivent être celles de `answers`
dans `case.toml`.
