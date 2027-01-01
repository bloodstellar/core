"""Gets the newest ledgers, with everything that they did, from a running node and a public server.

usage: records.py NODE-URL PUBLIC-URL FOLDER [LEDGERS]

What they told is in FOLDER then, and this compares it:

  out/apply-bench records FOLDER/ours.json FOLDER/theirs.json
"""
import concurrent.futures
import json
import pathlib
import sys

from compare import ask

MOST = 60
OUR_PAGE = 10
# a page of a public server is several megabytes even so
THEIR_PAGE = 4
AT_ONCE = 3


def ledgers(url, first, last, size, at_once):
  def page(start):
    told, _ = ask(url, "getLedgers", {"startLedger": start, "pagination": {"limit": min(size, last - start + 1)}})
    return told["ledgers"]

  with concurrent.futures.ThreadPoolExecutor(at_once) as pool:
    return [one for some in pool.map(page, range(first, last + 1, size)) for one in some]


def main():
  if len(sys.argv) not in (4, 5):
    sys.exit(__doc__)
  ours, theirs, folder = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3])
  most = int(sys.argv[4]) if len(sys.argv) == 5 else MOST
  health, _ = ask(ours, "getHealth", {})
  # a server that is a little behind has the newest one later
  last = health["latestLedger"] - 1
  first = max(health["oldestLedger"], last - most + 1)
  folder.mkdir(parents=True, exist_ok=True)
  # the node forgets the oldest ones while it goes on, so it is asked first
  for name, url, size, at_once in (("ours", ours, OUR_PAGE, 1), ("theirs", theirs, THEIR_PAGE, AT_ONCE)):
    (folder / f"{name}.json").write_text(json.dumps({"ledgers": ledgers(url, first, last, size, at_once)}))
  print(f"ledgers {first} to {last}")


if __name__ == "__main__":
  main()
