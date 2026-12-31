#!/bin/sh
# Downloads what a history archive keeps about ledgers: headers, transactions and
# results, in files of 64 ledgers each. They are those of mainnet, or those of
# testnet or futurenet if the name of the directory says so.
# usage: history.sh DIR LAST [FIRST]
set -eu

dir=$1
last=$2
first=${3:-1}
case $dir in
  *testnet*) root=https://history.stellar.org/prd/core-testnet/core_testnet_001 ;;
  *futurenet*) root=https://history.stellar.org/dev/core-futurenet/core_futurenet_001 ;;
  *) root=https://history.stellar.org/prd/core-live/core_live_001 ;;
esac

mkdir -p "$dir"
end=$((first / 64 * 64 + 63))
while [ $((end - 63)) -le "$last" ]; do
  name=$(printf '%08x' "$end")
  end=$((end + 64))
  folder=$(echo "$name" | sed 's/\(..\)\(..\)\(..\).*/\1\/\2\/\3/')
  for kind in ledger transactions results; do
    file=$kind-$name.xdr.gz
    [ -s "$dir/$file" ] && continue
    printf 'url = "%s/%s/%s/%s"\noutput = "%s/%s"\n' "$root" "$kind" "$folder" "$file" "$dir" "$file"
  done
done | curl -fsS --parallel --parallel-max 64 --retry 3 --config -
