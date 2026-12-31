#!/bin/sh
# Works out millions of trades with the arithmetic of stellar-core, taken unchanged out of its
# source, and with that of this project: trades.sh [MILLIONS], 100 by default. Prints the first
# million in which something is different.
# Needs out/apply-bench, a C++ compiler, python3 and git.
set -eu
cd "$(dirname "$0")/../.."

millions=${1:-100}
core=$(sh bench/core.sh src/util src/transactions lib/util)
out=$PWD/out/trades
mkdir -p "$out"
python3 bench/apply/official/take.py "$core/src/transactions/OfferExchange.cpp" > "$out/taken.inc"
clang++ -std=c++20 -O2 -w -I"$out" -Ibench/scp/official/stub -I"$core/src" -I"$core" \
  bench/apply/official/trades.cpp "$core/src/util/numeric.cpp" -o "$out/official"
"$out/official" 0 "$millions" 1000000 > "$out/theirs" &
out/apply-bench trades 0 "$millions" 1000000 > "$out/ours"
wait $!
if cmp -s "$out/theirs" "$out/ours"; then
  echo "$millions million trades, all the same"
else
  echo "different in million $(diff "$out/theirs" "$out/ours" | sed -n 's/^< \([0-9]*\) .*/\1/p' | head -1)"
  exit 1
fi
