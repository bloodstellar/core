#!/bin/sh
# Downloads the whole state of a network as it was at a checkpoint, a ledger
# whose number is one less than a multiple of 64. It is that of mainnet, or that
# of testnet or futurenet if the name of the directory says so. Early states are
# small, later ones take gigabytes: with --size the script only says how much it
# would download.
# usage: state.sh DIR CHECKPOINT [--size]
set -eu

dir=$1
name=$(printf '%08x' "$2")
case $dir in
  *testnet*) root=https://history.stellar.org/prd/core-testnet/core_testnet_001 ;;
  *futurenet*) root=https://history.stellar.org/dev/core-futurenet/core_futurenet_001 ;;
  *) root=https://history.stellar.org/prd/core-live/core_live_001 ;;
esac
folder() { echo "$1" | sed 's/\(..\)\(..\)\(..\).*/\1\/\2\/\3/'; }

mkdir -p "$dir"
file=$dir/history-$name.json
[ -s "$file" ] || curl -fsS --retry 3 -o "$file" "$root/history/$(folder "$name")/history-$name.json"
buckets=$(grep -oE '[0-9a-f]{64}' "$file" | sort -u | grep -v '^0*$')
if [ "${3:-}" = --size ]; then
  for hash in $buckets; do echo "$root/bucket/$(folder "$hash")/bucket-$hash.xdr.gz"; done |
    xargs -P 16 -n 1 curl -fsSI --retry 3 |
    awk 'tolower($1) == "content-length:" { sum += $2 } END { printf "%.1f MB\n", sum / 1000000 }'
  exit
fi
for hash in $buckets; do
  [ -s "$dir/bucket-$hash.xdr.gz" ] && continue
  printf 'url = "%s/bucket/%s/bucket-%s.xdr.gz"\noutput = "%s/bucket-%s.xdr.gz"\n' "$root" "$(folder "$hash")" "$hash" "$dir" "$hash"
done | curl -fsS --parallel --parallel-max 8 --retry 3 --config -
