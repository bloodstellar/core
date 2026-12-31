#!/bin/sh
# one.sh ARCHIVE: lets stellar-core replay an archive from its first ledger, and says how far the
# two agree. What core wrote down itself is left in /out, with RECORDS=1 also what every single
# transaction did. LAST=N goes no further than ledger N. With STATE=1 core begins with the state
# after the last ledger instead, and only looks at that. If the archive does not have the first
# ledgers, start.txt says after which one core can begin.
archive=$1
name=$(basename "$archive")
work=/work/$name
out=/out/$name
rm -rf "$out"
mkdir -p "$work" "$out" && cd "$work" || exit 1
network=$(sed -n 's/.*"networkPassphrase": "\(.*\)".*/\1/p' "$archive/stellar-history.json")
cat ${RECORDS:+/core/records.cfg} /core/core.cfg |
  sed -e "s|@WORK@|$work|g" -e "s|@ARCHIVE@|$archive|g" -e "s|@OUT@|$out|g" -e "s|@NETWORK@|$network|g" > core.cfg
core() { stellar-core --conf "$work/core.cfg" --console "$@"; }
core new-db > new.log 2>&1 || { tail -5 new.log; exit 1; }
last=${LAST:-$(sed -n 's/.*"currentLedger": \([0-9]*\).*/\1/p' "$archive/stellar-history.json")}
count=max
[ ! -f "$archive/start.txt" ] || count=$((last - $(cat "$archive/start.txt")))
[ -z "${STATE:-}" ] || count=0
core catchup "$last/$count" > "$out/catchup.log" 2>&1
code=$?
find "$work" -name '*.dirty' -exec cp {} "$out/" \;
# core does not start again if there is something about its first ledger in the file of the state
[ $count = max ] || find "$work" -name '*.dirty' -delete
state=$(core offline-info 2>/dev/null | sed -n 's/.*"num" : \([0-9]*\).*/\1/p' | head -1)
if [ "$code" = 0 ] && [ "$state" = "$last" ]; then
  echo "$name: same, $last ledgers"
  [ -z "${LIVE:-}" ] || [ ! -f "$archive/asked.txt" ] || sh /core/live.sh "$archive"
else
  why=$(grep -E "FATAL" "$out/catchup.log" | grep -v "report this bug" | head -1 | sed 's/.*FATAL\] //' | cut -c1-200)
  [ -n "$why" ] || why=$(grep -A4 -m1 "printAssertFailureAndAbort" "$out/catchup.log" | tail -1 | sed 's/^ *at //')
  echo "$name: DIFFERS after $state of $last ledgers: $why"
fi
rm -rf "$work"
