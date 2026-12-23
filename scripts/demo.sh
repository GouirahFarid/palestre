#!/usr/bin/env bash
# Rejoue le match de démonstration, écrit sa page de rejeu, puis un tournoi, le corpus (en local et contre notre serveur), 2000 cas du fuzzer contre
# notre serveur, et la suite de tests.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release
TARGET=${CARGO_TARGET_DIR:-target}
BIN=$TARGET/release/palestre
OUT=$TARGET/demo
mkdir -p "$OUT"

echo "== Assemblage des agents"
"$BIN" asm agents/idler.asm -o "$OUT/idler.pbc"
"$BIN" asm agents/harvester.asm -o "$OUT/harvester.pbc"

echo "== Match de démonstration (récolteur contre inerte, graine 1)"
"$BIN" match "$OUT/harvester.pbc" "$OUT/idler.pbc" --seed 1 --log "$OUT/match.json"

echo "== Rejeu visuel du match (une page statique, sans script, à ouvrir dans un navigateur)"
"$BIN" replay "$OUT/match.json" -o "$OUT/rejeu.html"

echo "== Tournoi des quatre agents (toutes les paires, des deux côtés, graines 0 à 4)"
"$BIN" compile agents/hoarder.agon -o "$OUT/hoarder.pbc"
"$BIN" compile agents/sweeper.agon -o "$OUT/sweeper.pbc"
"$BIN" tournament "$OUT/harvester.pbc" "$OUT/hoarder.pbc" "$OUT/sweeper.pbc" "$OUT/idler.pbc" --seeds 5

echo "== Corpus public, VM en mémoire"
"$BIN" corpus corpus

echo "== Corpus public, contre palestre exec"
"$BIN" exec --listen 127.0.0.1:0 > "$OUT/exec.log" 2>&1 &
SERVER=$!
trap 'kill "$SERVER" 2>/dev/null || true' EXIT
for _ in $(seq 50); do grep -q 'écoute sur' "$OUT/exec.log" && break; sleep 0.1; done
ADDR=$(awk '/écoute sur/ { print $NF; exit }' "$OUT/exec.log")
if [ -z "$ADDR" ]; then
    echo "le serveur palestre exec n'a pas démarré" >&2
    exit 1
fi
"$BIN" corpus corpus --server "$ADDR"

echo "== Fuzzing différentiel, notre machine contre palestre exec"
"$BIN" fuzz --server "$ADDR" --seed 1 --cases 2000 --out "$OUT/fuzz-divergences"

echo "== Suite de tests"
cargo test --workspace --release

echo "== Tout est vert."
