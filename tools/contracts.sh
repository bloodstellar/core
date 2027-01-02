#!/bin/sh
# Gets the compiled contracts that the tests and benchmarks use, and checks that each is the one
# they were written for.
set -eu
cd "$(dirname "$0")/.."
from=https://raw.githubusercontent.com/bloodstellar/core/f58dbbe7ba9086996f5a1a6bab309decad228889

sum() { if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1; }

while read -r hash file; do
  if [ -f "$file" ] && [ "$(sum "$file")" = "$hash" ]; then continue; fi
  mkdir -p "$(dirname "$file")"
  curl -fsSL --retry 3 "$from/$file" -o "$file.new"
  if [ "$(sum "$file.new")" != "$hash" ]; then
    rm "$file.new"
    echo "$file is not the file that the tests were written for" >&2
    exit 1
  fi
  mv "$file.new" "$file"
done <<'FILES'
d3458a7e552169b2fd2570de9989f1ce4750c28d66b60aafae3858ce5b858a4b bench/town/contracts/counter.wasm
df434b874dab2d853c5ca07d6920a4e6815a77b5ea3662f76bd0c35c98eafdfb bench/town/contracts/lender.wasm
d7cf92075584090a2ff82ec8d4606abe5d0516e70a4efc9cb8d4dad596eff455 bench/town/contracts/scribe.wasm
762e3a2ef776662b66182022ecbe72f3a96a0f2bee497507667370089376cbc8 bench/town/contracts/worker.wasm
45bc3d1d5f486994c3b836ce9a6e92e2754f5967d0c2300d1f8907faf8ed8f71 host/testdata/hello.wasm
FILES
