#!/bin/sh
# live.sh ARCHIVE: starts stellar-core with the state that one.sh left behind.
#
# First it is sent all that is in asked.txt, and this says how many answers are the expected ones.
# It starts anew when it has enough to do and would not take more, which "never" helps if there is
# too little room for a transaction. After that it makes some ledgers of its own out of what it
# takes, one of them with a vote, and writes down what they do. Runs in the folder of one.sh.
archive=$1
name=$(basename "$archive")
out=/out/$name
# below the ports that curl calls from
port=$((10000 + $$ % 10000))
seed=$(stellar-core gen-seed | sed -n 's/^Secret seed: //p')

get() { curl -s -G "localhost:$port/$1" ${2:+--data-urlencode "$2"}; }

# what it says about its last ledger
state() { get info | sed -n '/"ledger" : {/,/}/s/.*"'"$1"'" : \([0-9]*\).*/\1/p'; }

# start LOG SED...: starts it as a validator that waits for a word before it closes a ledger
start() {
  log=$1
  shift
  sed -e "s|^HTTP_PORT=0|HTTP_PORT=$port|" -e 's|^VALIDATORS=.*|VALIDATORS=["$self"]|' \
    -e "s|^NODE_IS_VALIDATOR=false|NODE_IS_VALIDATOR=true\nMANUAL_CLOSE=true\nNODE_SEED=\"$seed self\"|" "$@" core.cfg > live.cfg
  stellar-core --conf live.cfg --console run > "$out/$log" 2>&1 &
  core=$!
  tries=0
  until [ -n "$(state num)" ]; do
    tries=$((tries + 1))
    if [ $tries -gt 100 ] || ! kill -0 $core 2>/dev/null; then echo "$name: core does not start"; exit 1; fi
    sleep 0.2
  done
}

stop() {
  kill $core
  wait $core 2>/dev/null
}

ask() {
  get tx "blob=$1" | tr -d '\n ' > answer.json
  status=$(sed -n 's/.*"status":"\([A-Z_]*\)".*/\1/p' answer.json)
  answer=$(sed -n 's/.*"error":"\([^"]*\)".*/\1/p' answer.json)
  [ "$status" = PENDING ] && answer=-
  # these letters are an insufficient fee, for a place that someone else would have to leave
  case "$2 $answer" in "- "*////3AAAAAA==) status=TRY_AGAIN_LATER ;; esac
  case $status in
    PENDING | ERROR) if [ "$answer" = "$2" ]; then echo same; else echo "DIFFERS ${answer:-none} $2 $1"; fi ;;
    TRY_AGAIN_LATER) echo "$1 $2" >> next.txt ;;
    *) echo "${status:-$(cut -c1-80 answer.json)}" ;;
  esac
}

cp "$archive/asked.txt" next.txt
for _ in 1 2 3 4 5 6 7 8 9 10; do
  [ -s next.txt ] || break
  mv next.txt now.txt
  : > next.txt
  # it goes by the real clock if others could be there, but then it may not write down what happens
  start answers.log -e "s|^RUN_STANDALONE=true|PEER_PORT=$((port + 10000))|" -e '/^METADATA_OUTPUT_STREAM/d' -e '/^ENABLE_SOROBAN_DIAGNOSTIC_EVENTS/d'
  while read -r blob wanted; do ask "$blob" "$wanted"; done < now.txt >> "$out/answers.txt"
  stop
done
while read -r blob wanted; do echo "never $wanted $blob"; done < next.txt >> "$out/answers.txt"
echo "$name: live, answers: $(cut -d' ' -f1 "$out/answers.txt" | sort | uniq -c | tr -s ' \n' ' ')"

# Alone it goes by a clock that runs from one thing to do to the next, and is soon ahead of any
# time that it is told.
close() {
  for _ in 1 2 3; do
    get "manualclose?closeTime=$time" > close.txt
    grep -q "now=" close.txt || break
    time=$(($(sed 's/.*now=\([0-9]*\).*/\1/' close.txt) + 50000))
  done
  time=$((time + 5))
}

start live.log -e "s|/meta.xdr|/live.xdr|"
version=$(state version)
time=$(($(state closeTime) + 5))
grep -- ' -$' "$archive/asked.txt" | while read -r blob _; do get tx "blob=$blob" > /dev/null; done
close
[ "$version" -lt 30 ] && new="&protocolversion=$((version + 1))"
get "upgrades?mode=set&upgradetime=1970-01-01T00:00:00Z&basefee=150&basereserve=4000000&maxtxsetsize=900$new" > "$out/vote.txt"
close
close
close
stop
