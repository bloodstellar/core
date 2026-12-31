"""Times two servers with the same ledgers and prints a table, in answers per second.

usage: python3 bench/rpc/run.py PORT PORT [CONNECTIONS]

The questions are random, but the same for both. The servers take turns, in the
opposite order every other pass, so that a laptop that warms up slows both.
"""

import json
import pathlib
import random
import statistics
import subprocess
import sys
import tempfile

from client import Server, call, pages

LOAD = str(pathlib.Path(__file__).resolve().parents[2] / "out/load")
PASSES = 4
SECONDS = "1"


def questions(server):
  """What to ask, made from what the server has."""

  def ask(request):
    return json.loads(server.ask(json.dumps(request))[1])

  def events_of(contract, topic, first):
    wanted = {"type": "contract", "contractIds": [contract], "topics": [[topic, "**"]]}
    return call("getEvents", {"startLedger": first, "filters": [wanted], "pagination": {"limit": 100}})

  dice = random.Random(8)
  oldest = server.oldest_ledger()
  latest = ask(call("getLatestLedger", {}))["result"]["sequence"]
  hashes = [t["txHash"] for page in pages(ask, "getTransactions", "transactions", oldest, lambda: 200) for t in page]
  events = [e for page in pages(ask, "getEvents", "events", oldest, lambda: 10_000) for e in page]
  pairs = sorted({(e["contractId"], e["topic"][0]) for e in events if e["contractId"] and e.get("topic")})
  pairs = dice.sample(pairs, min(len(pairs), 600))
  kinds = {
    "getTransaction": [call("getTransaction", {"hash": h}) for h in dice.sample(hashes, min(len(hashes), 20_000))],
    "getTransaction, unknown hash": [call("getTransaction", {"hash": "%064x" % dice.getrandbits(256)}) for _ in range(20_000)],
    "getTransactions, 50 in a page": [
      call("getTransactions", {"startLedger": dice.randint(oldest, latest - 1), "pagination": {"limit": 50}}) for _ in range(2_000)
    ],
    "getLedgers, one ledger": [
      call("getLedgers", {"startLedger": dice.randint(oldest, latest), "pagination": {"limit": 1}}) for _ in range(2_000)
    ],
    "getEvents, newest 6 ledgers": [events_of(contract, topic, latest - 5) for contract, topic in pairs],
    "getEvents, all ledgers": [events_of(contract, topic, oldest) for contract, topic in pairs],
  }
  shares = zip(kinds.values(), (600, 50, 100, 0, 200, 50))
  kinds["mixed"] = [question for kind, share in shares for question in dice.sample(kind, min(len(kind), share))]
  return kinds


def main():
  ports = sys.argv[1:3]
  connections = sys.argv[3] if len(sys.argv) > 3 else "1"
  print("| Request | First server | median, p99 | Second server | median, p99 |\n|---|---|---|---|---|")
  with tempfile.NamedTemporaryFile("w") as file:
    for name, requests in questions(Server(ports[0])).items():
      file.seek(0)
      file.truncate()
      file.write("\n".join(map(json.dumps, requests)))
      file.flush()
      runs = {port: [] for port in ports}
      for turn in range(PASSES):
        for port in ports if turn % 2 == 0 else reversed(ports):
          output = subprocess.run([LOAD, port, file.name, connections, SECONDS], capture_output=True, text=True, check=True)
          runs[port].append([float(number) for number in output.stdout.split()])
      cells = [name]
      for port in ports:
        rate, median, slow, refused = (statistics.median(column) for column in zip(*runs[port]))
        assert refused == 0
        cells += [f"{rate:,.0f}", f"{median:.2f} ms, {slow:.2f} ms"]
      print("| " + " | ".join(cells) + " |", flush=True)


if __name__ == "__main__":
  main()
