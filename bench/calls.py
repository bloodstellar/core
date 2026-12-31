#!/usr/bin/env python3
"""Gathers what is needed to run the contracts of 64 ledgers of mainnet again.

usage: calls.py DIR CHECKPOINT [LEVELS]

The ledgers end with CHECKPOINT, a number that is one less than a multiple of
64. Their full records come from Stellar's public data lake, the upper part of
the bucket list from the history archive, and entries that did not change since
from a public RPC server. All settings but the size of the state are followed
back from what they are now, upgrade by upgrade. More LEVELS of the bucket list
than the usual five show more of what is gone by now, but the sixth already
takes about 50 MB.
"""

import base64
import hashlib
import json
import os
import struct
import subprocess
import sys
import time

ARCHIVE = "https://history.stellar.org/prd/core-live/core_live_001"
LAKE = "https://aws-public-blockchain.s3.amazonaws.com/v1.1/stellar/ledgers/pubnet"
RPC = "https://mainnet.sorobanrpc.com"
SETTINGS = [n for n in range(21) if n not in (12, 13)]  # those two change without an upgrade
CONFIG_SETTING, TTL = 8, 9
LIVE, DEAD = 0, 1
TOOL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "out", "apply-bench")


def run(command, data=None):
  return subprocess.run(command, input=data, stdout=subprocess.PIPE, check=True).stdout


def fetch(jobs):
  jobs = [(url, path) for url, path in jobs if not (os.path.exists(path) and os.path.getsize(path))]
  if jobs:
    lines = "".join(f'url = "{url}"\noutput = "{path}"\n' for url, path in jobs)
    run(["curl", "-fsS", "--parallel", "--parallel-max", "24", "--retry", "3", "--config", "-"], lines.encode())


def record(seq):
  start = seq - seq % 64000
  return f"{LAKE}/{0xFFFFFFFF - start:08X}--{start}-{start + 63999}/{0xFFFFFFFF - seq:08X}--{seq}.xdr.zst"


def archived(kind, name):
  return f"{ARCHIVE}/{kind}/{name[:2]}/{name[2:4]}/{name[4:6]}/{kind}-{name}"


def ask(keys):
  body = {"jsonrpc": "2.0", "id": 1, "method": "getLedgerEntries", "params": {"keys": keys}}
  time.sleep(0.5)  # the server is there for everyone and turns away those who ask too often
  command = ["curl", "-fsS", "--retry", "8", "-H", "Content-Type: application/json", "--data-binary", "@-", RPC]
  answer = json.loads(run(command, json.dumps(body).encode()))
  if "error" in answer:
    raise SystemExit(f"the RPC server says {answer['error']}")
  return {entry["key"]: entry for entry in answer["result"]["entries"] or []}


def mark(body):
  return struct.pack(">I", len(body) | 0x80000000) + body


def live(modified, data, ext=b"\0\0\0\0"):
  return mark(struct.pack(">iI", LIVE, modified) + data + ext)


def xdr(verb, kind, data, *form):
  return run(["stellar", "--quiet", "xdr", verb, "--type", kind, *form], data)


def settings_before(first, folder):
  """All settings as they were before ledger `first`."""
  keys = {base64.b64encode(struct.pack(">ii", CONFIG_SETTING, n)).decode(): n for n in SETTINGS}
  now = {}
  for key, entry in ask(list(keys)).items():
    now[keys[key]] = (entry["lastModifiedLedgerSeq"], base64.b64decode(entry["xdr"]))
  os.makedirs(folder, exist_ok=True)
  while now and max(modified for modified, _ in now.values()) >= first:
    seq = max(modified for modified, _ in now.values())
    path = f"{folder}/{seq}.xdr.zst"
    fetch([(record(seq), path)])
    raw = run(["zstd", "-dcq", path])
    batch = json.loads(xdr("decode", "LedgerCloseMetaBatch", raw, "--input", "single", "--output", "json"))
    changed = {n for n, (modified, _) in now.items() if modified == seq}
    for meta in batch["ledger_close_metas"]:
      for upgrade in reversed(next(iter(meta.values()))["upgrades_processing"]):
        for change in reversed(upgrade["changes"]):
          (kind, entry), = change.items()
          if kind != "state" or "config_setting" not in entry["data"]:
            continue
          data = base64.b64decode(xdr("encode", "LedgerEntryData", json.dumps(entry["data"]).encode()))
          number = struct.unpack(">i", data[4:8])[0]
          if number in changed:
            now[number] = (entry["last_modified_ledger_seq"], data)
    # what had no older form was made by this upgrade
    for n in changed:
      if now[n][0] == seq:
        del now[n]
  return now


def main():
  folder, last = sys.argv[1], int(sys.argv[2])
  depth = int(sys.argv[3]) if len(sys.argv) > 3 else 5
  first = last - 63
  os.makedirs(folder, exist_ok=True)
  name = f"{last:08x}"
  fetch([(archived("history", name) + ".json", f"{folder}/history-{name}.json")])
  with open(f"{folder}/history-{name}.json") as file:
    levels = json.load(file)["currentBuckets"][:depth]
  jobs = [(record(seq), f"{folder}/{seq}.xdr.zst") for seq in range(first, last + 1)]
  for level in levels:
    for bucket in (level["curr"], level["snap"]):
      if bucket.strip("0"):
        jobs.append((archived("bucket", bucket) + ".xdr.gz", f"{folder}/bucket-{bucket}.xdr.gz"))
  fetch(jobs)
  settings = settings_before(first, os.path.join(folder, "..", "settings"))
  library = [live(modified, data) for modified, data in settings.values()]
  path = f"{folder}/library.xdr"
  with open(path, "wb") as out:
    out.write(b"".join(library))
  keys = run([TOOL, "wanted", folder, str(last)]).decode().split()
  found = kept = 0
  for at in range(0, len(keys), 200):
    part = keys[at:at + 200]
    entries = ask(part)
    found += len(entries)
    for key in part:
      raw = base64.b64decode(key)
      entry = entries.get(key)
      if entry is None:
        library.append(mark(struct.pack(">i", DEAD) + raw))
      elif entry["lastModifiedLedgerSeq"] < first:
        kept += 1
        ext = base64.b64decode(entry["extXdr"]) if entry.get("extXdr") else b"\0\0\0\0"
        library.append(live(entry["lastModifiedLedgerSeq"], base64.b64decode(entry["xdr"]), ext))
        if entry.get("liveUntilLedgerSeq"):
          life = struct.pack(">i", TTL) + hashlib.sha256(raw).digest() + struct.pack(">I", entry["liveUntilLedgerSeq"])
          library.append(live(0, life))
  with open(path, "wb") as out:
    out.write(b"".join(library))
  print(f"{folder}: {len(settings)} settings, {len(keys)} entries asked for, {found} are there, {kept} of them unchanged since")


if __name__ == "__main__":
  main()
