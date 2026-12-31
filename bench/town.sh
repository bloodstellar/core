#!/bin/sh
# Lets the official stellar-core replay archives that out/town made, and says which ones end with
# the same ledger.
#
#   bench/town.sh FOLDER     every folder in FOLDER is an archive
#
# What core wrote down itself ends up in FOLDER.out. With RECORDS=1 that is also what every single
# transaction did, and out/apply-bench compares it with what ours do. With LIVE=1 core goes on
# afterwards and answers to transactions. With STATE=1 it does not replay anything, but begins with
# the last state that the archive holds. FOLDER has to be somewhere that Docker can see, and the
# container has no network.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
folder=$(cd "$1" && pwd)
image=${CORE_IMAGE:-stellar/quickstart:v696-b1691.1-latest}
jobs=${JOBS:-3}
mkdir -p "$folder.out"
docker run --rm --name "blood-town-$(basename "$folder")-$$" --network none --cpus "$jobs" --memory 3g -e RECORDS -e LAST -e LIVE -e STATE \
  --entrypoint sh -v "$here/town/core":/core:ro -v "$folder":/archives:ro -v "$folder.out":/out "$image" \
  -c "ls -d /archives/* | xargs -P $jobs -n 1 sh /core/one.sh" | sort
[ -n "${RECORDS:-}" ] || exit 0
cd "$here/.."
ls "$folder" | xargs -P "$jobs" -I @ sh -c 'out/apply-bench against "$0/@" "$0.out/@" > "$0.out/@/records.txt" 2>&1 &&
  echo "@: same records" || echo "@: OTHER RECORDS, $(tail -1 "$0.out/@/records.txt" | cut -c1-200)"' "$folder" | sort
