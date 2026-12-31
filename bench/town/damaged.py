"""Takes the archive entries that version 23 damaged out of the source of stellar-core.

damaged.py P23HotArchiveBugData.cpp > damaged.xdr
"""
import base64
import re
import struct
import sys

source = open(sys.argv[1]).read()
first = source[source.index("P23_CORRUPTED_HOT_ARCHIVE_ENTRIES = {"):]
first = first[:first.index("};")]
for text in re.findall(r'(?:"[^"]*"\s*)+', first):
    entry = base64.b64decode("".join(re.findall(r'"([^"]*)"', text)), validate=True)
    sys.stdout.buffer.write(struct.pack(">I", 1 << 31 | len(entry)) + entry)
