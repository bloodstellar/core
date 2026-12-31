#!/bin/sh
# Compares the machine with the official host in every way there is for one version of the protocol,
# and prints one line for each part. Fails if one of them does.
#
#   bench/version.sh VERSION          about a quarter of an hour
#   bench/version.sh VERSION quick    about a minute
#
# With DATA=FOLDER it also runs what is there of the public networks: calls/CHECKPOINT from
# bench/calls.py, testnet and futurenet from bench/history.sh. COUNT is how many made-up calls each
# of the JOBS processes begins with, and SEED makes them others than the last time. What every part
# said is in out/version-VERSION.
set -u
cd "$(dirname "$0")/.."
version=$1
form=${2:-whole}
jobs=${JOBS:-3}
seed=${SEED:-1}
if [ "$form" = quick ]; then count=${COUNT:-25000} files=10000 days=300 towns=1; else count=${COUNT:-1000000} files=300000 days=1000 towns=3; fi
out=out/version-$version
rm -rf "$out"
mkdir -p "$out"
bad=0

# NAME FILE STATUS: the last line that counts, and if all is well
say() {
  text=$(grep -E ' differ$|same header$|^the machines differ|other|OTHER' "$2" | tail -1 | sed 's/^\(.*files\): .*\. \(.* differ\)$/\1, \2/' | cut -c1-110)
  calls=$(awk -F'\t' '/calls the same/ { n += $1 } END { if (n) print n " calls the same" }' "$2")
  word=ok
  # a part in which the machine did nothing shows nothing
  if grep -qE '(^|[^0-9])[1-9][0-9]* not possible yet|calls not possible yet' "$2"; then word='NOT POSSIBLE YET'; fi
  if [ "$3" != 0 ]; then word=DIFFERS; [ -n "$text" ] || text=$(tail -1 "$2" | cut -c1-110); fi
  [ "$word" = ok ] || bad=1
  printf '%-18s %-17s %s\n' "$1" "$word" "$text${text:+${calls:+, }}$calls"
}

n=0
while [ "$n" -lt "$jobs" ]; do
  (out/machine random "$((seed * 1000000000 + n * 10000000))" "$count" "$version" > "$out/random-$n.txt" 2>&1; echo $? > "$out/random-$n.end") &
  n=$((n + 1))
done
wait
status=0
for end in "$out"/random-*.end; do [ "$(cat "$end")" = 0 ] || status=1; done
cat "$out"/random-[0-9]*.txt > "$out/random-all.txt"
awk '/ calls, .* differ$/ { calls += $1; good += $3; unable += $5; wrong += $(NF - 1) }
  END { printf "%d calls, %d good, %d not possible yet, %d differ\n", calls, good, unable, wrong }' "$out/random-all.txt" > "$out/random.txt"
say random "$out/random.txt" "$status"
[ "$status" = 0 ] || grep -h -A 1 'part with' "$out/random-all.txt" | head -20

out/engine random "$((seed * 1000000))" "$files" > "$out/engine.txt" 2>&1
say engine "$out/engine.txt" $?

town() {
  name=$1
  shift
  out/town "$out/towns/$name" "$@" > "$out/$name-made.txt" 2>&1 && out/apply-bench both replay "$out/towns/$name" > "$out/$name.txt" 2>&1
  say "$name" "$out/$name.txt" $?
}
n=1
while [ "$n" -le "$towns" ]; do
  town "town-$n" "$((seed * 100 + n))" "$days" "$version"
  [ "$version" -ge 30 ] || town "step-$n" "$((seed * 100 + n))" "$days" "$version" "$((version + 1))"
  n=$((n + 1))
done

# the first ledger of each version on mainnet
version_of() {
  found=0 v=20
  for first in 50457424 52180958 54700475 58762517 59501299 60889907 62447231 63386819 64458446 64717645 65633432; do
    [ "$1" -lt "$first" ] || found=$v
    v=$((v + 1))
  done
  echo $found
}
if [ -n "${DATA:-}" ]; then
  for dir in "$DATA"/calls/[0-9]*; do
    last=$(basename "$dir")
    [ "$(version_of "$last")" = "$version" ] || continue
    out/apply-bench both calls "$dir" "$last" > "$out/mainnet-$last.txt" 2>&1
    say "mainnet $last" "$out/mainnet-$last.txt" $?
  done
  if [ "$form" != quick ]; then
    [ "$version" != 24 ] || { out/apply-bench both replay "$DATA/testnet" 100000 > "$out/testnet.txt" 2>&1; say testnet "$out/testnet.txt" $?; }
    [ "$version" != 25 ] || { out/apply-bench both resume "$DATA/testnet" 365119 > "$out/testnet.txt" 2>&1; say testnet "$out/testnet.txt" $?; }
    [ "$version" != 30 ] || { out/apply-bench both replay "$DATA/futurenet" > "$out/futurenet.txt" 2>&1; say futurenet "$out/futurenet.txt" $?; }
  fi
fi
exit $bad
