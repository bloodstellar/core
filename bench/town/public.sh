#!/bin/sh
# Tries the rules that hold only in the public network, in towns that carry its name: public.sh FOLDER [SEEDS]
# Some begin shortly before ledger 34793621, with the offer that lost its sponsor there, and some at
# about the ledger that took it to version 24, with the 478 entries in their archive that this repaired.
# Needs what bench/town.sh needs, python3 and git. FOLDER must not exist yet.
set -eu
[ ! -e "$1" ] || { echo "$1 is already there"; exit 1; }
mkdir -p "$1"
folder=$(cd "$1" && pwd)
cd "$(dirname "$0")/../.."
damaged=$folder.damaged.xdr
python3 bench/town/damaged.py "$(sh bench/core.sh src/ledger)/src/ledger/P23HotArchiveBugData.cpp" > "$damaged"
export PUBLIC=1
for seed in $(seq "${2:-4}"); do
  out/town "$folder/first-15-s$seed" "$seed" 24 15 16 > /dev/null
  out/town "$folder/first-23-s$seed" "$seed" 24 23 24 > /dev/null
  START=34793621 out/town "$folder/offer-s$seed" "$seed" 110 15 16 > /dev/null
  START=59501312 DAMAGED=$damaged out/town "$folder/archive-s$seed" "$seed" 80 23 24 > /dev/null
done
RECORDS=1 LIVE=1 sh bench/town.sh "$folder"
