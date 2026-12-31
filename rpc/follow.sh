#!/bin/sh
# Keeps a directory of ledgers up with mainnet, from Stellar's public archive.
# Goes on after the newest ledger there, or starts COUNT ledgers back.
# usage: follow.sh DIR [COUNT]
set -eu

dir=$1
count=${2:-256}
fetch=$(dirname "$0")/../bench/fetch.sh
root=https://aws-public-blockchain.s3.amazonaws.com

# the archive lists the newest folder first, and in it the newest ledger
newest() {
  folder=$(curl -fsS "$root/?list-type=2&delimiter=/&max-keys=3&prefix=v1.1/stellar/ledgers/pubnet/" |
    grep -o 'v1.1/stellar/ledgers/pubnet/[0-9A-F]*--[0-9]*-[0-9]*/' | head -n 1)
  curl -fsS "$root/?list-type=2&max-keys=1&prefix=$folder" |
    grep -o -- '--[0-9]*\.xdr\.zst' | head -n 1 | tr -dc 0-9
}

mkdir -p "$dir"
last=$(ls "$dir" | sed -n 's/^\([0-9]*\)\.xdr\.zst$/\1/p' | sort -n | tail -n 1)
if [ -z "$last" ]; then
  last=$(newest)
  if [ -z "$last" ]; then
    echo "cannot find the newest ledger in the archive" >&2
    exit 1
  fi
  sh "$fetch" "$dir" $((last - count + 1)) "$count"
fi
echo "ledgers up to $last are there, new ones follow"
while :; do
  latest=$(newest) || latest=
  if [ -n "$latest" ] && [ "$latest" -gt "$last" ] && sh "$fetch" "$dir" $((last + 1)) $((latest - last)); then
    last=$latest
  else
    sleep 1
  fi
done
