"""Times the Blood and the Rust programs on the same ledgers and prints a table.

usage: python3 bench/run.py DIR [PASSES]

The programs take turns, in the opposite order every other pass, so that a
laptop that warms up slows all of them alike.
"""

import pathlib
import statistics
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
RUST = [str(ROOT / "bench/rust/target/release/bench-rust"), "time"]
PROGRAMS = {
  "Blood": [str(ROOT / "out/bench-blood"), "time"],
  "Rust twin": [*RUST, "twin"],
  "stellar-xdr": [*RUST, "official"],
}
# How many rounds one process runs. The first third is not counted: it also pays
# for memory that later rounds use again, and a chip runs all of its cores faster
# for a moment than it can for long.
WORKLOADS = {
  "inflate": 3,
  "decode": 3,
  "encode": 3,
  "extract": 3,
  "skim": 3,
  "index": 3,
  "index-all-cores": 30,
}


def measure(program, workload, files):
  rounds = WORKLOADS[workload]
  output = subprocess.run(
    [*PROGRAMS[program], workload, str(rounds), *files], capture_output=True, text=True, check=True
  )
  lines = [line.split() for line in output.stdout.splitlines()]
  return [int(ns) / 1e6 for ns, _ in lines[rounds // 3 :]], {total for _, total in lines}


def main():
  files = sorted(str(path) for path in pathlib.Path(sys.argv[1]).iterdir())
  passes = int(sys.argv[2]) if len(sys.argv) > 2 else 4
  print(f"{len(files)} ledgers, {passes} passes, median in ms (fastest to slowest)\n")
  print("| Work | " + " | ".join(PROGRAMS) + " |")
  print("|---" * (len(PROGRAMS) + 1) + "|")
  for workload in WORKLOADS:
    # the official crate can only decode, so it has nothing to walk with
    programs = [name for name in PROGRAMS if (name, workload) != ("stellar-xdr", "skim")]
    times, totals = {name: [] for name in programs}, set()
    for turn in range(passes):
      for name in programs if turn % 2 == 0 else reversed(programs):
        rounds, seen = measure(name, workload, files)
        times[name] += rounds
        totals |= seen
    if len(totals) != 1:
      sys.exit(f"{workload}: the programs did not do the same work: {sorted(totals)}")
    cells = [
      f"{statistics.median(times[name]):.1f} ({min(times[name]):.1f} to {max(times[name]):.1f})"
      if name in times
      else ""
      for name in PROGRAMS
    ]
    print(f"| {workload} | " + " | ".join(cells) + " |", flush=True)


if __name__ == "__main__":
  main()
