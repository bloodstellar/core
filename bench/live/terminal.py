"""Plays the demo in a pseudo-terminal, and checks that it gives the terminal back.

usage: python3 bench/live/terminal.py out/live-demo
"""
import fcntl
import os
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import termios
import time

ENTER = b"\x1b[?1049h\x1b[?25l\x1b[?7l"
LEAVE = b"\x1b[?2026l\x1b[0m\x1b[?7h\x1b[?25h\x1b[?1049l"


def play(program, end, args=("1",), env=None):
  # the side of the program stays open here, as its settings are gone with it on some systems
  ours, theirs = pty.openpty()
  fcntl.ioctl(theirs, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
  before = termios.tcgetattr(theirs)
  settings = {**os.environ, "TERM": "xterm-256color", **(env or {})}
  child = subprocess.Popen([program, *args], stdin=theirs, stdout=theirs, stderr=theirs, env=settings, start_new_session=True)
  output = b""

  def read(seconds):
    nonlocal output
    until = time.time() + seconds
    while time.time() < until:
      if select.select([ours], [], [], 0.02)[0]:
        output += os.read(ours, 1 << 16)

  read(1)
  during = termios.tcgetattr(theirs)
  end(child, ours, theirs, read)
  # a program that is ending waits until all it wrote was read
  for _ in range(50):
    read(0.1)
    if child.poll() is not None:
      break
  code = child.wait(timeout=1)
  after = termios.tcgetattr(theirs)
  os.close(ours)
  os.close(theirs)
  return output, before, during, after, code


def key(byte):
  return lambda child, ours, theirs, read: os.write(ours, byte)


def send(number):
  return lambda child, ours, theirs, read: child.send_signal(number)


def resize(child, ours, theirs, read):
  fcntl.ioctl(theirs, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
  read(0.5)
  fcntl.ioctl(theirs, termios.TIOCSWINSZ, struct.pack("HHHH", 5, 20, 0, 0))
  read(0.5)
  os.write(ours, b"q")


def main():
  program = os.path.abspath(sys.argv[1])
  ways = {
    "Ctrl-C": key(b"\x03"),
    "q": key(b"q"),
    "SIGINT": send(signal.SIGINT),
    "SIGTERM": send(signal.SIGTERM),
    "SIGHUP": send(signal.SIGHUP),
    "new sizes": resize,
  }
  for name, end in ways.items():
    output, before, during, after, code = play(program, end)
    assert output.startswith(ENTER) and output.endswith(LEAVE), name
    assert before != during and before == after, name
    assert code == 0, name
    if name == "new sizes":
      rows = [int(row) for row in re.findall(rb"\x1b\[(\d+);\d+H", output)]
      assert output.count(b"\x1b[2J") == 3 and max(rows) == 40, name
    print(f"{name}: the terminal is as it was")

  output, *_ = play(program, key(b"q"), env={"NO_COLOR": "1"})
  assert b"38;5" not in output
  output, *_, code = play(program, lambda *_: None, args=("1", "2"))
  assert output.endswith(LEAVE) and code == 0
  piped = subprocess.run([program, "1", "4"], capture_output=True, timeout=20, check=True).stdout
  assert b"\x1b" not in piped and b"ledger 1,000,000 closed" in piped
  print("no colors, an end by itself, and lines for a pipe: as they should be")


main()
