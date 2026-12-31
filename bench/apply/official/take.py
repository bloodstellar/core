"""Takes the functions out of the source of stellar-core that only calculate what a trade gives.
The rest of that file needs a whole ledger to compile.

usage: take.py OfferExchange.cpp > taken.inc
"""
import re
import sys

WANTED = [
  "exchangeV2",
  "exchangeV3",
  "checkPriceErrorBound",
  "calculateOfferValue",
  "calculateOfferAmountFromValue",
  "exchangeV10WithoutPriceErrorThresholds",
  "applyPriceErrorThresholds",
  "exchangeV10",
  "priceErrorBoundHoldsForFullClear",
  "offerCanClearForZero",
  "adjustOffer",
  "exchangeWithPool",
]

FUNCTION = r"^(?:static )?[A-Za-z][\w:]*\n(\w+)\((.*?)\)\n\{\n.*?^\}\n"


def main(path):
  with open(path) as file:
    source = file.read()
  found = {}
  for match in re.finditer(FUNCTION, source, re.S | re.M):
    name, parameters = match.group(1), match.group(2)
    if name in WANTED and "LedgerTxn" not in parameters:
      found[name] = match.group(0)
  missing = [name for name in WANTED if name not in found]
  if missing:
    sys.exit("not found: " + ", ".join(missing))
  print("\n".join(found[name] for name in WANTED))


main(sys.argv[1])
