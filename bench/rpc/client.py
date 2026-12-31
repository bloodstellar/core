"""What the scripts next to it share."""

import http.client
import json
import threading


class Server:
  """A server on this machine, asked over one open connection for each thread."""

  def __init__(self, port):
    self.port = int(port)
    self.mine = threading.local()

  def ask(self, text):
    """Gives the status and the bytes of the answer."""
    if not hasattr(self.mine, "link"):
      self.mine.link = http.client.HTTPConnection("127.0.0.1", self.port, timeout=120)
    self.mine.link.request("POST", "/", text, {"Content-Type": "application/json"})
    answer = self.mine.link.getresponse()
    return answer.status, answer.read()

  def oldest_ledger(self):
    # getHealth refuses when the ledgers are old, and this never does
    answer = self.ask(json.dumps(call("getTransaction", {"hash": "0" * 64})))
    return json.loads(answer[1])["result"]["oldestLedger"]


def call(method, params, id=1):
  return {"jsonrpc": "2.0", "id": id, "method": method, "params": params}


def pages(ask, method, name, first, pick_limit):
  """Goes through a list to its end and gives the items of each page.

  `ask` sends a call and gives the answer.
  """
  params = {"startLedger": first, "pagination": {"limit": pick_limit()}}
  while True:
    result = ask(call(method, params))["result"]
    if not result[name]:
      return
    yield result[name]
    params = {"pagination": {"limit": pick_limit(), "cursor": result["cursor"]}}
