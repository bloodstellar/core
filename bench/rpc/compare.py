"""Asks two servers with the same ledgers the same questions and compares the bytes of the answers.

usage: python3 bench/rpc/compare.py PORT PORT [SEED]

Reads every page of the ledgers, transactions and events, looks transactions up
by their hashes and sends random event searches.
"""

import base64
import hashlib
import json
import random
import sys
import time
from concurrent.futures import ThreadPoolExecutor

from client import Server, call, pages

THREADS = 12
MOST_HASHES = 20_000
SEARCHES = 600

servers = [Server(port) for port in sys.argv[1:3]]
seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
answers, differences = [], []


def ask_both(request):
  text = json.dumps(request)
  one, other = (server.ask(text) for server in servers)
  answers.append(len(one[1]))
  if one != other:
    differences.append((text, one, other))
  return json.loads(one[1])


def read_all(first):
  """Reads the three lists twice, with large pages and with pages of random sizes."""
  dice = random.Random(seed)
  jobs = [
    ("getLedgers", "ledgers", lambda: 200, lambda ledger: None),
    ("getLedgers", "ledgers", lambda: dice.randint(1, 9), lambda ledger: None),
    ("getTransactions", "transactions", lambda: 200, hashes_of),
    ("getTransactions", "transactions", lambda: dice.randint(1, 200), lambda transaction: None),
    ("getEvents", "events", lambda: 10_000, lambda event: (event["type"], event["contractId"], event.get("topic", []))),
    ("getEvents", "events", lambda: dice.randint(1, 5_000), lambda event: None),
  ]

  def read(job):
    method, name, pick_limit, keep = job
    return [keep(item) for page in pages(ask_both, method, name, first, pick_limit) for item in page]

  with ThreadPoolExecutor(len(jobs)) as pool:
    ledgers, _, transactions, _, events, _ = pool.map(read, jobs)
  print(f"{len(ledgers)} ledgers, {len(transactions)} transactions, {len(events)} events")
  return [name for names in transactions for name in names], events


def hashes_of(transaction):
  hashes = [transaction["txHash"]]
  if transaction["feeBump"]:
    # the result of a fee bump: fee (8 bytes), code (4), then the hash of the transaction inside
    hashes.append(base64.b64decode(transaction["resultXdr"])[12:44].hex())
  return hashes


def look_up(hashes):
  dice = random.Random(seed)
  wanted = dice.sample(hashes, min(len(hashes), MOST_HASHES))
  wanted += [text.upper() for text in wanted[:200]]
  unknown = [hashlib.sha256(str(i).encode()).hexdigest() for i in range(1_000)]
  wanted += unknown
  dice.shuffle(wanted)
  batches = [[call("getTransaction", {"hash": h}, i) for i, h in enumerate(wanted[at : at + 10])] for at in range(0, len(wanted), 10)]
  with ThreadPoolExecutor(THREADS) as pool:
    results = [answer["result"]["status"] for batch in pool.map(ask_both, batches) for answer in batch]
  assert results.count("NOT_FOUND") == len(unknown)
  print(f"{len(wanted)} transactions by hash, {len(unknown)} of them unknown")


def topic_filter(dice, event, events):
  topics = (event[2] or ["AAAAAQ=="])[:4]
  segments = [topic if dice.random() < 0.55 else "*" for topic in topics]
  shape = dice.random()
  if shape < 0.25:
    return segments[: dice.randint(0, len(segments))] + ["**"]
  if shape < 0.35:
    return segments[: dice.randint(1, len(segments))]
  if shape < 0.4 and len(segments) < 4:
    return [*segments, "*"]
  if shape < 0.45:
    segments[dice.randrange(len(segments))] = dice.choice(dice.choice(events)[2] or ["AAAAAQ=="])
  return segments


def search(dice, events, contracts):
  """A filter that finds something most of the time."""
  event = dice.choice(events)
  wanted = {}
  if dice.random() < 0.35:
    wanted["type"] = dice.choice(["contract", "system", "contract,system", ""])
  if dice.random() < 0.6:
    others = dice.sample(contracts, min(len(contracts), dice.randint(0, 4)))
    wanted["contractIds"] = list(dict.fromkeys([event[1], *others])) if event[1] else others
  if dice.random() < 0.7:
    wanted["topics"] = [topic_filter(dice, event, events)]
    while len(wanted["topics"]) < 5 and dice.random() < 0.4:
      wanted["topics"].append(topic_filter(dice, dice.choice(events), events))
  return wanted


def search_events(first, last, events):
  contracts = sorted({event[1] for event in events if event[1]})

  def run(number):
    dice = random.Random(seed * 1_000_000 + number)
    filters = [search(dice, events, contracts) for _ in range(1 if dice.random() < 0.6 else dice.randint(0, 5))]
    start = dice.randint(first, last)
    params = {"startLedger": start, "filters": filters}
    if dice.random() < 0.6:
      params["endLedger"] = dice.randint(start, last + 3)
    limit = dice.choice([1, 2, 10, 100, 1_000, 10_000])
    found = 0
    for _ in range(4):
      result = ask_both(call("getEvents", {**params, "pagination": {**params.get("pagination", {}), "limit": limit}}))["result"]
      found += len(result["events"])
      if not result["events"]:
        break
      params = {"filters": filters, "pagination": {"cursor": result["cursor"]}}
    return found

  with ThreadPoolExecutor(THREADS) as pool:
    counts = list(pool.map(run, range(SEARCHES)))
  print(f"{SEARCHES} searches, {sum(counts)} events, {counts.count(0)} searches without any")


def main():
  start = time.time()
  first = servers[0].oldest_ledger()
  last = ask_both(call("getLatestLedger", {}))["result"]["sequence"]
  hashes, events = read_all(first)
  if hashes:
    look_up(hashes)
  if events:
    search_events(first, last, events)
  print(f"{len(answers)} answers of {sum(answers) / 1e6:.0f} MB in {time.time() - start:.0f} s, {len(differences)} differences")
  for text, one, other in differences[:5]:
    print(f"\n{text[:300]}\n  {one[0]} {one[1][:300]}\n  {other[0]} {other[1][:300]}")
  sys.exit(1 if differences else 0)


if __name__ == "__main__":
  main()
