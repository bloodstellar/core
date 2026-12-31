#!/bin/sh
# Downloads mainnet ledgers from Stellar's public archive, as SEQUENCE.xdr.zst.
# usage: fetch.sh DIR FIRST COUNT [STEP]
set -eu

dir=$1
first=$2
count=$3
step=${4:-1}
root=https://aws-public-blockchain.s3.amazonaws.com/v1.1/stellar/ledgers/pubnet

mkdir -p "$dir"
i=0
while [ "$i" -lt "$count" ]; do
  sequence=$((first + i * step))
  i=$((i + 1))
  [ -s "$dir/$sequence.xdr.zst" ] && continue
  start=$((sequence - sequence % 64000))
  # names begin with the complement of the number, so the newest ledger is listed first
  printf '%s/%08X--%d-%d/%08X--%d.xdr.zst %s/%s.xdr.zst\n' \
    "$root" $((4294967295 - start)) "$start" $((start + 63999)) \
    $((4294967295 - sequence)) "$sequence" "$dir" "$sequence"
done | xargs -P 24 -n 2 sh -c 'curl -fsS --retry 3 -o "$1.part" "$0" && mv "$1.part" "$1"'
