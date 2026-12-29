#!/bin/sh
# Linux host smoke test. The counter and decision are separate operations.
set -eu
cd "$(dirname "$0")/.."
locks=${1:-../atto-locks.rs}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
rustc --edition 2024 --crate-type lib --crate-name atto_transactions src/lib.rs -o "$work/libatto_transactions.rlib"
rustc --edition 2024 --crate-type lib --crate-name atto_locks "$locks/src/lib.rs" -o "$work/libatto_locks.rlib"
rustc --edition 2024 integration/three_process.rs \
  --extern atto_transactions="$work/libatto_transactions.rlib" \
  --extern atto_locks="$work/libatto_locks.rlib" -o "$work/integration"
for trial in 1 2 3 4 5; do
    timeout 15 "$work/integration" "$work/$trial"
done
