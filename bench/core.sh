#!/bin/sh
# Fetches the source of stellar-core v30.0.0 into out/scp-official/stellar-core, as much of it as
# somebody asks for: core.sh FOLDER...
set -eu
core=$(cd "$(dirname "$0")/.." && pwd)/out/scp-official/stellar-core
if [ ! -d "$core" ]; then
  git clone -q --depth 1 --branch v30.0.0 --filter=blob:none --sparse https://github.com/stellar/stellar-core "$core"
fi
for folder in "$@"; do
  [ -d "$core/$folder" ] || git -C "$core" sparse-checkout add "$folder"
done
echo "$core"
