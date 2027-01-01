"""Asks a running node and a public server the same about the newest ledger, and compares the answers.

usage: compare.py NODE-URL PUBLIC-URL [CALLS]

The calls are those that others just sent to the network. A question counts only if both answered it
from the same ledger.

This node tries a call as part of the next ledger, and the official server as part of the last one.
Three things can differ for that reason alone: a time or ledger number that a contract puts in its
answer, the rent of a call that makes an entry last longer, and the work to do so. Differences are
printed with their call, so that they can be looked at.
"""
import base64
import collections
import concurrent.futures
import json
import statistics
import sys
import time
import urllib.request

FEE_BUMP = 5
INVOKES = bytes([0, 0, 0, 24])
TRIES = 8
AT_ONCE = 4
LEDGERS = 12
KEYS = 100
WHAT = ["results", "transactionData", "minResourceFee", "events"]


def ask(url, method, params):
  body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()
  # some servers turn away the name that Python gives itself
  request = urllib.request.Request(url, body, {"Content-Type": "application/json", "User-Agent": "compare"})
  began = time.perf_counter()
  with urllib.request.urlopen(request, timeout=30) as answer:
    told = json.load(answer)
  if "error" in told:
    raise RuntimeError(f"{url} {method}: {told['error']}")
  return told["result"], (time.perf_counter() - began) * 1000


def ask_both(urls, method, params):
  """Both answers from one ledger, or None if they never met."""
  with concurrent.futures.ThreadPoolExecutor(2) as pool:
    for _ in range(TRIES):
      (ours, our_time), (theirs, their_time) = pool.map(lambda url: ask(url, method, params), urls)
      if ours["latestLedger"] == theirs["latestLedger"]:
        return ours, theirs, our_time, their_time
      time.sleep(0.7)
  return None


def recent_calls(url, count):
  """Different transactions that may call a contract, from the last ledgers."""
  latest, _ = ask(url, "getLatestLedger", {})
  page = {"startLedger": latest["sequence"] - LEDGERS, "pagination": {"limit": 200}}
  found = {}
  while len(found) < count:
    told, _ = ask(url, "getTransactions", page)
    for transaction in told["transactions"]:
      raw = base64.b64decode(transaction["envelopeXdr"])
      if int.from_bytes(raw[:4], "big") != FEE_BUMP and INVOKES in raw:
        found[transaction["txHash"]] = transaction["envelopeXdr"]
    if not told["transactions"]:
      break
    page = {"pagination": {"limit": 200, "cursor": told["cursor"]}}
  return list(found.values())[:count]


def error_of(answer):
  return answer["error"].split("\n")[0] if "error" in answer else None


def only_fee_differs(ours, theirs):
  """The declared resources end with the fee, a number of eight bytes."""
  resources = [base64.b64decode(answer["transactionData"])[:-8] for answer in (ours, theirs)]
  return resources[0] == resources[1] and all(ours.get(name) == theirs.get(name) for name in ("results", "events"))


def main():
  urls = sys.argv[1:3]
  if len(urls) != 2:
    sys.exit(__doc__)
  count = int(sys.argv[3]) if len(sys.argv) > 3 else 200
  tally = collections.Counter()
  times = ([], [])
  keys = []
  fees = []

  def try_call(envelope):
    try:
      return envelope, ask_both(urls, "simulateTransaction", {"transaction": envelope})
    except (RuntimeError, OSError) as why:
      return envelope, why

  with concurrent.futures.ThreadPoolExecutor(AT_ONCE) as pool:
    tried = list(pool.map(try_call, recent_calls(urls[1], count)))
  for envelope, both in tried:
    if isinstance(both, Exception):
      tally["refused"] += 1
      print(both)
      continue
    if both is None:
      tally["never at the same ledger"] += 1
      continue
    ours, theirs, our_time, their_time = both
    times[0].append(our_time)
    times[1].append(their_time)
    keys += [change["key"] for change in theirs.get("stateChanges") or []]
    if error_of(ours) or error_of(theirs):
      same = error_of(ours) == error_of(theirs)
      tally["same error" if same else "other error"] += 1
      if not same:
        print("error", error_of(ours), "|", error_of(theirs), envelope)
      continue
    differs = [name for name in WHAT if ours.get(name) != theirs.get(name)]
    if differs and only_fee_differs(ours, theirs):
      tally["same but for the fee"] += 1
      fees.append((int(ours["minResourceFee"]), int(theirs["minResourceFee"])))
      continue
    tally["differs: " + ", ".join(differs) if differs else "same"] += 1
    if differs:
      print(differs, ours["minResourceFee"], theirs["minResourceFee"], envelope)
  print("calls:", dict(tally))
  if fees:
    print("fees here and there:", *(f"{ours}/{theirs}" for ours, theirs in fees))
  if times[0]:
    print(f"median {statistics.median(times[0]):.1f} ms here, {statistics.median(times[1]):.1f} ms there")

  keys = list(dict.fromkeys(keys))
  tally = collections.Counter()
  for at in range(0, len(keys), KEYS):
    both = ask_both(urls, "getLedgerEntries", {"keys": keys[at:at + KEYS]})
    if both is None:
      tally["never at the same ledger"] += 1
      continue
    here, there = ({entry["key"]: entry for entry in answer["entries"]} for answer in both[:2])
    for key in here.keys() | there.keys():
      tally["same" if here.get(key) == there.get(key) else "differs"] += 1
  print("entries:", dict(tally))


if __name__ == "__main__":
  main()
