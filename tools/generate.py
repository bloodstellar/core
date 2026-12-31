"""Writes Stellar's XDR types as Blood and as Rust.

usage: generate.py xdr.json types.blood types.rs

Both languages get the same steps, so a benchmark between them compares two
compilers and not two designs. xdr.json is the definitions file inside the
official stellar-xdr crate.
"""

import json
import re
import sys

NUMBERS = {
  "bool": "bool",
  "int": "i32",
  "unsigned_int": "u32",
  "hyper": "i64",
  "unsigned_hyper": "u64",
}
WORD = re.compile(
  r"[A-Z]+(?=[A-Z][a-z])|[A-Z]?[a-z][a-z0-9]*|[A-Z]+[0-9]*(?![a-z])|[A-Z][a-z0-9]*|[0-9]+"
)
# in bytes; the linter of Blood asks for a move above this
COPY_LIMIT = 64
# what gets sorted, looked up or compared: the messages of the consensus, and the assets and signers of the ledger
ORDERED = re.compile(
  "SCP(Ballot|Nomination|Statement|Envelope)|(PublicKey|(TrustLine)?Asset|AssetCode|AlphaNum4|AlphaNum12|SignerKey(Ed25519SignedPayload)?)$"
)
# words that Blood or Rust keeps for itself
RESERVED = {"type", "match", "from", "test", "view", "move"}


def camel(name):
  joined = "".join(word[0].upper() + word[1:].lower() for word in WORD.findall(name))
  # the runtime has an Error of its own
  if joined == "Error":
    return "SError"
  return "B" + joined if joined[0].isdigit() else joined


def snake(name):
  joined = "_".join(WORD.findall(name)).lower()
  return joined + "_" if joined in RESERVED else joined


class Schema:
  """The definitions with every alias resolved.

  A type is a tuple: ("bool",), ("i32",), ("u32",), ("i64",), ("u64",),
  ("opaque", size), ("bytes", max), ("named", name), ("option", type),
  ("list", type, max), ("array", type, count) or ("box", type), which is a value
  on the heap because it would otherwise contain itself.
  """

  def __init__(self, definitions):
    self.raw = {d["name"]: d for d in definitions}
    self.enums, self.structs, self.unions, self.constants = {}, {}, {}, {}
    for name, d in self.raw.items():
      if d["kind"] == "enum":
        prefix = len(d["member_prefix"])
        self.enums[name] = [(camel(m["name"][prefix:]), m["value"]) for m in d["members"]]
      elif d["kind"] == "struct":
        self.structs[name] = [(snake(f["name"]), self.resolve(f["type"])) for f in d["fields"]]
      elif d["kind"] == "union":
        self.unions[name] = self.arms(d)
      elif d["kind"] == "const":
        self.constants[name] = d["value"]
    everywhere = ("option", "list", "array")
    self.recursive = {
      name for name in [*self.structs, *self.unions] if self.reaches(name, name, everywhere)
    }
    for name, arms in self.unions.items():
      self.unions[name] = [(variant, code, t and self.box(name, t)) for variant, code, t in arms]

  def resolve(self, t):
    kind = t["kind"]
    if kind in NUMBERS:
      return (NUMBERS[kind],)
    if kind == "ref":
      target = self.raw[t["name"]]
      return self.resolve(target["type"]) if target["kind"] == "typedef" else ("named", t["name"])
    if kind == "opaque_fixed":
      assert t["size"] in (4, 12, 16, 32), t
      return ("opaque", t["size"])
    if kind in ("opaque_var", "string"):
      return ("bytes", t.get("max_size"))
    if kind == "optional":
      return ("option", self.resolve(t["element"]))
    if kind == "var_array":
      return ("list", self.resolve(t["element"]), t.get("max_count"))
    assert kind == "array", t
    return ("array", self.resolve(t["element"]), t["count"])

  def arms(self, union):
    """One (variant, code, type or None) for each case, in the order of the definition."""
    switch = union["discriminant"]["type"]
    prefix = 0
    if switch["kind"] == "ref" and self.raw[switch["name"]]["kind"] == "enum":
      prefix = len(self.raw[switch["name"]]["member_prefix"])
    return [
      (
        camel(case["name"][prefix:]) if "name" in case else f"V{case['value']}",
        case["value"],
        self.resolve(arm["type"]) if "type" in arm else None,
      )
      for arm in union["arms"]
      for case in arm["cases"]
    ]

  def parts(self, name):
    if name in self.structs:
      return [t for _, t in self.structs[name]]
    return [t for _, _, t in self.unions.get(name, []) if t]

  def reaches(self, name, target, through):
    """Whether a value of one type can hold another, looking inside these kinds of types."""
    seen, todo = set(), [name]
    while todo:
      for t in self.parts(todo.pop()):
        while t[0] in through:
          t = t[1]
        if t == ("named", target):
          return True
        if t[0] == "named" and t[1] not in seen:
          seen.add(t[1])
          todo.append(t[1])
    return False

  def box(self, union, t):
    """Every cycle passes through a union, and a list already keeps its items on the heap."""
    if t[0] == "option":
      return ("option", self.box(union, t[1]))
    if t[0] == "named" and (t[1] == union or self.reaches(t[1], union, ("option", "array"))):
      return ("box", t)
    return t

  def size(self, t):
    """Encoded size, or None when it depends on the value."""
    kind = t[0]
    if kind in ("option", "list", "bytes", "box") or kind == "named" and t[1] in self.recursive:
      return None
    if kind == "opaque":
      return t[1]
    if kind == "array":
      each = self.size(t[1])
      return each and each * t[2]
    if kind != "named":
      return 8 if kind in ("i64", "u64") else 4
    if t[1] in self.enums:
      return 4
    if t[1] in self.structs:
      sizes = [self.size(part) for part in self.parts(t[1])]
      return None if None in sizes else sum(sizes)
    sizes = {self.size(part) if part else 0 for _, _, part in self.unions[t[1]]}
    return None if None in sizes or len(sizes) > 1 else 4 + sizes.pop()

  def least(self, t):
    """Smallest encoded size, which bounds how many items the rest of the bytes can hold."""
    kind = t[0]
    if kind in ("option", "list", "bytes", "box"):
      return 4
    if kind == "array":
      return self.least(t[1]) * t[2]
    if kind != "named" or t[1] in self.enums:
      return self.size(t)
    if t[1] in self.structs:
      return sum(self.least(part) for part in self.parts(t[1]))
    return 4 + min(self.least(part) if part else 0 for _, _, part in self.unions[t[1]])

  def most(self, t):
    """Largest encoded size, or None when nothing limits it."""
    kind = t[0]
    if kind in ("list", "bytes", "box"):
      return None
    if kind != "option" and self.size(t) is not None:
      return self.size(t)
    if kind in ("option", "array"):
      each = self.most(t[1])
      return each and (each * t[2] if kind == "array" else 4 + each)
    sizes = [self.most(part) for part in self.parts(t[1])]
    if None in sizes:
      return None
    return sum(sizes) if t[1] in self.structs else 4 + max(sizes)

  def any_part(self, t, test):
    """Whether a type or anything inside it passes the test."""
    seen, todo = set(), [t]
    while todo:
      t = todo.pop()
      if test(t):
        return True
      if t[0] in ("option", "list", "array", "box"):
        todo.append(t[1])
      elif t[0] == "named" and t[1] not in seen:
        seen.add(t[1])
        todo += self.parts(t[1])
    return False

  def is_small(self, t):
    """Whether the value is cheap enough to copy without being asked."""
    return (self.most(t) or COPY_LIMIT + 1) <= COPY_LIMIT

  def load_fails(self, t):
    """Only a number that stands for something else can be wrong."""
    return self.any_part(t, lambda part: part[0] == "bool" or part[-1] in (*self.enums, *self.unions))

  def write_fails(self, t):
    """Only a length can be too large to write."""
    return self.any_part(t, lambda part: part[0] in ("bytes", "list"))


class Writer:
  """The steps, in words that each language spells its own way."""

  def __init__(self, schema):
    self.schema = schema
    self.lines = []
    self.lists = {}
    # what a value inside a type that can hold itself passes on as its depth
    self.deeper = None

  def emit(self, depth, *lines):
    self.lines += ["  " * depth + line if line else "" for line in lines]

  def write_all(self):
    schema = self.schema
    self.emit(0, *(self.constant.format(*item) for item in schema.constants.items()))
    for name in schema.raw:
      title = camel(name)
      self.deeper = "depth + 1" if name in schema.recursive else None
      if name in schema.enums:
        self.enum(name, title, schema.enums[name])
      elif name in schema.structs:
        self.struct(name, title, schema.structs[name])
      elif name in schema.unions:
        self.union(name, title, schema.unions[name])
    written = set()
    while waiting := [t for t in self.lists if t not in written]:
      for t in waiting:
        self.list_reader(t)
        written.add(t)
    return self.head + "\n".join(self.lines) + "\n"

  def type(self, t):
    kind = t[0]
    if kind == "opaque":
      return f"[u8; {t[1]}]"
    if kind == "array":
      return f"[{self.type(t[1])}; {t[2]}]"
    if kind == "named":
      return camel(t[1])
    if kind == "bytes":
      return "Vec<u8>"
    wrapper = {"option": "Option", "list": "Vec", "box": "Box"}.get(kind)
    return f"{wrapper}<{self.type(t[1])}>" if wrapper else kind

  def limit(self, most):
    return "NO_LIMIT" if most is None else str(most)

  def step(self, function, *arguments):
    """A call that takes its input from the stream and can fail."""
    return f"{function}({', '.join(['src', self.at, *arguments])})?"

  def on(self, title, function, *arguments):
    return f"{title}{self.dot}{function}({', '.join(arguments)})"

  def mark(self, fails):
    return "?" if fails else ""

  def is_recursive(self, t):
    return t[0] == "named" and t[1] in self.schema.recursive

  def method(self, t, verb):
    function = f"{camel(t[1])}{self.dot}{verb}"
    if self.deeper and self.is_recursive(t):
      return self.step(function + "_nested", self.deeper)
    return self.step(function)

  def load(self, t, block, at):
    """Takes a value of fixed size out of a block that is known to hold it."""
    kind = t[0]
    if kind == "array":
      size = self.schema.size(t[1])
      return f"[{', '.join(self.load(t[1], block, plus(at, i * size)) for i in range(t[2]))}]"
    if kind == "named":
      return self.on(camel(t[1]), "load", block, at) + self.mark(self.schema.load_fails(t))
    if kind == "opaque":
      return f"load_array{t[1]}({block}, {at})"
    return f"load_{kind}({block}, {at})" + ("?" if kind == "bool" else "")

  def read(self, t):
    kind = t[0]
    if kind == "option":
      some = f"{self.some}({self.read(t[1])})"
      return f"if {self.step('read_bool')} {{ {some} }} else {{ {self.none} }}"
    if kind == "list":
      self.lists[t[1]] = True
      depth = [self.deeper or "0"] if self.is_recursive(t[1]) else []
      return self.step(f"read_{self.label(t)}", self.limit(t[2]), *depth)
    if kind == "array":
      return f"[{', '.join([self.read(t[1])] * t[2])}]"
    if kind == "box":
      return self.on("Box", "new", self.read(t[1]))
    if kind == "named":
      return self.method(t, "read")
    if kind == "bytes":
      return self.step("read_bytes", self.limit(t[1]))
    return self.step(f"read_array{t[1]}" if kind == "opaque" else f"read_{kind}")

  def label(self, t):
    kind = t[0]
    if kind == "named":
      return "_".join(WORD.findall(t[1])).lower()
    if kind == "opaque":
      return f"array{t[1]}"
    if kind == "bytes":
      return "bytes" if t[1] is None else f"bytes{t[1]}"
    return kind if len(t) == 1 else f"{self.label(t[1])}_{kind}"

  def list_reader(self, t):
    """Reads a list into a vector that has room for exactly its items."""
    size, recursive = self.schema.size(t), self.is_recursive(t)
    self.deeper = "depth" if recursive else None
    count = self.step("read_count", "most", str(self.schema.least(t)))
    shape = "nested list" if recursive else "list"
    self.start(0, f"read_{self.label(t)}_list", shape, f"Vec<{self.type(t)}>", "")
    self.emit(1, self.let.format("n", count))
    if size is not None:
      self.emit(1, self.let.format("b", self.step("take", f"n * {size}")))
    self.emit(1, self.let_items.format(self.type(t)))
    self.emit(1, f"for {'_' if size is None else 'i'} in 0..n {{")
    item = self.read(t) if size is None else self.load(t, "b", f"i * {size}")
    self.emit(2, f"items.push({item}){self.end}")
    self.emit(1, "}", self.answer.format("items"))
    self.emit(0, "}")

  def skip(self, depth, t):
    kind, size = t[0], self.schema.size(t)
    if size is not None:
      self.emit(depth, self.step("advance", str(size)) + self.end)
    elif kind == "bytes":
      self.emit(depth, self.step("skip_bytes", self.limit(t[1])) + self.end)
    elif kind == "named":
      self.emit(depth, self.method(t, "skip") + self.end)
    elif kind == "box":
      self.skip(depth, t[1])
    elif kind == "option":
      self.emit(depth, f"if {self.step('read_bool')} {{")
      self.skip(depth + 1, t[1])
      self.emit(depth, "}")
    elif kind == "list" and self.schema.size(t[1]) is not None:
      each = str(self.schema.size(t[1]))
      self.emit(depth, self.step("skip_items", self.limit(t[2]), each) + self.end)
    else:
      count = str(t[2])
      if kind == "list":
        count = self.step("read_count", self.limit(t[2]), str(self.schema.least(t[1])))
      self.emit(depth, f"for _ in 0..{count} {{")
      self.skip(depth + 1, t[1])
      self.emit(depth, "}")

  def write(self, depth, t, place):
    """place names the value, in Rust as a reference."""
    kind = t[0]
    if kind in ("bool", "i32", "u32", "i64", "u64"):
      self.emit(depth, f"put_{kind}({self.out}, {self.value(place)}){self.end}")
    elif kind == "opaque":
      self.emit(depth, f"put_array({self.out}, {place}){self.end}")
    elif kind == "bytes":
      self.emit(depth, f"put_bytes({self.out}, {place}, {self.limit(t[1])})?{self.end}")
    elif kind == "named":
      fails = self.mark(self.schema.write_fails(t))
      self.emit(depth, self.on(camel(t[1]), "write", place, self.out) + fails + self.end)
    elif kind == "box":
      self.write(depth, t[1], self.unbox.format(place))
    elif kind == "option":
      self.emit(depth, self.if_some.format(place) + " {")
      self.emit(depth + 1, f"put_u32({self.out}, 1){self.end}")
      self.write(depth + 1, t[1], "some")
      self.emit(depth, "} else {", f"  put_u32({self.out}, 0){self.end}", "}")
    else:
      if kind == "list":
        length = f"{place.removeprefix('&')}.len()"
        self.emit(depth, f"put_count({self.out}, {length}, {self.limit(t[2])})?{self.end}")
      self.emit(depth, f"for item in {place} {{")
      self.write(depth + 1, t[1], "item")
      self.emit(depth, "}")

  def runs(self, fields):
    """Splits fields into runs of fixed size, which need one bounds check, and single others."""
    run = []
    for field in fields:
      if self.schema.size(field[1]) is not None:
        run.append(field)
        continue
      if run:
        yield run, sum(self.schema.size(t) for _, t in run)
        run = []
      yield [field], None
    if run:
      yield run, sum(self.schema.size(t) for _, t in run)

  def load_fields(self, depth, fields, block, at):
    offset = 0
    for field, t in fields:
      self.emit(depth, self.let.format(field, self.load(t, block, plus(at, offset))))
      offset += self.schema.size(t)

  def functions(self, name, title, load, read, skip, write):
    """What every struct and union has. Each argument writes the inside of one function."""
    t = ("named", name)
    size, recursive = self.schema.size(t), name in self.schema.recursive
    depth = self.open(title)
    if size is not None:
      fails = self.schema.load_fails(t)
      self.start(depth, "load", "block", title, title, fails)
      load(depth + 1, self.answer if fails else "{}")
      self.emit(depth, "}", "")
      load = self.on(title, "load", self.step("take", str(size)), "0") + self.mark(fails)
      self.start(depth, "read", "stream", title, title)
      self.emit(depth + 1, self.answer.format(load))
      self.emit(depth, "}", "")
    for verb, result, body in (("read", title, read), ("skip", None, skip)):
      if verb == "read" and size is not None:
        continue
      if recursive:
        self.start(depth, verb, "stream", result, title)
        self.emit(depth + 1, self.answer.format(self.step(self.on(title, verb)[:-2] + "_nested", "0")))
        self.emit(depth, "}", "")
        self.start(depth, verb + "_nested", "nested", result, title)
        self.emit(depth + 1, f"if depth > MAX_DEPTH {{ {self.fail.format('Depth')} }}")
      else:
        self.start(depth, verb, "stream", result, title)
      body(depth + 1)
      self.emit(depth, "}", "")
    fails = self.schema.write_fails(t)
    self.start(depth, "write", "write", None, title, fails)
    write(depth + 1)
    self.emit(depth + 1, *(self.finish if fails else ()))
    self.emit(depth, "}", "")
    self.start(depth, "decode", "decode", title, title)
    self.emit(depth + 1, self.let_start, self.let.format("value", self.on(title, "read", "src", self.at_start) + "?"))
    self.emit(depth + 1, f"if at != src.len() {{ {self.fail.format('Trailing')} }}", self.answer.format("value"))
    self.emit(depth, "}")
    self.close()

  def head_of(self, name, kind, title):
    small, ordered = self.schema.is_small(("named", name)), bool(ORDERED.match(name))
    wanted = small, ordered or name in self.schema.enums, ordered, ordered
    traits = [trait for trait, on in zip(self.traits, wanted) if on]
    self.emit(0, "", *([self.derive.format(", ".join(traits))] if traits else []), f"pub {kind} {title} {{")

  def struct(self, name, title, fields):
    self.head_of(name, "struct", title)
    self.emit(1, *(f"pub {field}: {self.type(t)}{self.comma}" for field, t in fields))
    self.emit(0, "}")
    literal = f"{title} {{ {', '.join(field for field, _ in fields)} }}"

    def load(depth, answer):
      self.load_fields(depth, fields, "b", "at")
      self.emit(depth, answer.format(literal))

    def read(depth):
      for index, (run, size) in enumerate(self.runs(fields)):
        if size is None:
          [(field, t)] = run
          self.emit(depth, self.let.format(f"{field}: {self.type(t)}", self.read(t)))
        else:
          self.emit(depth, self.let.format(f"b{index}", self.step("take", str(size))))
          self.load_fields(depth, run, f"b{index}", "0")
      self.emit(depth, self.answer.format(literal))

    def skip(depth):
      for run, size in self.runs(fields):
        if size is None:
          self.skip(depth, run[0][1])
        else:
          self.emit(depth, self.step("advance", str(size)) + self.end)
      self.emit(depth, *self.finish)

    def write(depth):
      for field, t in fields:
        self.write(depth, t, self.field.format(field))

    self.functions(name, title, load, read, skip, write)

  def union(self, name, title, arms):
    self.head_of(name, "enum", title)
    self.emit(1, *((f"{v}({self.type(t)})" if t else v) + self.comma for v, _, t in arms))
    self.emit(0, "}")

    def choose(depth, code, value):
      before, after = self.answer.split("{}")
      self.emit(depth, f"{before}match {code} {{")
      for variant, number, t in arms:
        self.emit(depth + 1, f"{number} => {self.variant}{variant}{f'({value(t)})' if t else ''},")
      self.emit(depth, f"  _ => {self.fail.format('Value')},", f"}}{after}")

    def load(depth, _):
      choose(depth, "load_i32(b, at)", lambda t: self.load(t, "b", "at + 4"))

    def read(depth):
      choose(depth, self.step("read_i32"), self.read)

    def skip(depth):
      # arms of the same type take the same steps
      same = {}
      for _, number, t in arms:
        same.setdefault(self.schema.size(t) or t if t else None, (t, []))[1].append(str(number))
      self.emit(depth, f"match {self.step('read_i32')} {{")
      for t, numbers in same.values():
        self.emit(depth + 1, f"{' | '.join(numbers)} => {'{' if t else '(),'}")
        if t:
          self.skip(depth + 2, t)
          self.emit(depth + 1, "},")
      self.emit(depth, f"  _ => {self.fail.format('Value')},", "}", *self.finish)

    def write(depth):
      self.emit(depth, f"match {self.this} {{")
      for variant, number, t in arms:
        self.emit(depth + 1, f"{self.variant}{variant}{'(arm)' if t else ''} => {{")
        self.emit(depth + 2, f"put_i32({self.out}, {number}){self.end}")
        if t:
          self.write(depth + 2, t, "arm")
        self.emit(depth + 1, "},")
      self.emit(depth, "}")

    self.functions(name, title, load, read, skip, write)

  def enum(self, name, title, members):
    self.head_of(name, "enum", title)
    self.emit(1, *(member + self.comma for member, _ in members))
    self.emit(0, "}")
    depth = self.open(title)
    before, after = self.answer.split("{}")
    self.start(depth, "of", "code", title, title)
    self.emit(depth + 1, f"{before}match code {{")
    self.emit(depth + 2, *(f"{code} => {self.variant}{member}," for member, code in members))
    self.emit(depth + 1, f"  _ => {self.fail.format('Value')},", f"}}{after}")
    self.emit(depth, "}", "", self.code.format(title))
    self.emit(depth + 1, f"match {self.this} {{")
    self.emit(depth + 2, *(f"{self.variant}{member} => {code}," for member, code in members))
    self.emit(depth + 1, "}")
    self.emit(depth, "}", "")
    for verb, shape, number in (
      ("load", "block", "load_i32(b, at)"),
      ("read", "stream", self.step("read_i32")),
    ):
      self.start(depth, verb, shape, title, title)
      self.emit(depth + 1, self.answer.format(self.on(title, "of", number) + "?"))
      self.emit(depth, "}", "")
    self.start(depth, "write", "write", None, title, False)
    self.emit(depth + 1, f"put_i32({self.out}, {self.this}.code()){self.end}")
    self.emit(depth, "}")
    self.close()


class Blood(Writer):
  head = "// Generated by tools/generate.py; do not edit.\nnamespace stellar.xdr\n\n"
  constant = "pub const {}: u64 = {}"
  derive, traits = "@derive({})", ("Copy", "Eq", "Ord", "Hash")
  code = "pub fn {0}.code(value: {0}) -> i32 {{"
  at, at_start, out, this = "mut at", "mut at", "mut out", "value"
  dot, comma, end, variant = ".", "", "", "."
  some, none, if_some = ".Some", ".None", "if {} is .Some(some)"
  let, let_items, let_start = "let {} = {}", "let items = Vec.with_capacity<{}>(n)", "let at: u64 = 0"
  answer, fail, finish = "{}", "fail .{}", ()
  field, unbox = "value.{}", "{}.view()"
  shapes = {
    "block": "b: [u8], at: u64",
    "code": "code: i32",
    "decode": "src: [u8]",
    "list": "src: [u8], mut at: u64, most: u64",
    "nested": "src: [u8], mut at: u64, depth: u64",
    "nested list": "src: [u8], mut at: u64, most: u64, depth: u64",
    "stream": "src: [u8], mut at: u64",
    "write": "value: {}, mut out: Vec<u8>",
  }

  def value(self, place):
    return place

  def open(self, _):
    self.emit(0, "")
    return 0

  def close(self):
    pass

  def start(self, depth, name, shape, result, owner, fails=True):
    name = f"{owner}.{name}" if owner else name
    if not owner:
      self.emit(0, "")
    returns = (f" -> {result}" if result else "") + (" fails { Error }" if fails else "")
    self.emit(depth, f"pub fn {name}({self.shapes[shape].format(owner)}){returns} {{")


class Rust(Writer):
  head = "// Generated by tools/generate.py; do not edit.\n\nuse super::*;\n\n"
  constant = "pub const {}: usize = {};"
  derive, traits = "#[derive({})]", ("Clone, Copy", "PartialEq, Eq", "PartialOrd, Ord", "Hash")
  code = "pub fn code(&self) -> i32 {{"
  at, at_start, out, this = "at", "&mut at", "out", "self"
  dot, comma, end, variant = "::", ",", ";", "Self::"
  some, none, if_some = "Some", "None", "if let Some(some) = {}"
  let, let_items, let_start = "let {} = {};", "let mut items = Vec::with_capacity(n);", "let mut at = 0;"
  answer, fail, finish = "Ok({})", "return Err(Error::{})", ("Ok(())",)
  field, unbox = "&self.{}", "{}"
  shapes = {
    "block": "b: &[u8], at: usize",
    "code": "code: i32",
    "decode": "src: &[u8]",
    "list": "src: &[u8], at: &mut usize, most: usize",
    "nested": "src: &[u8], at: &mut usize, depth: usize",
    "nested list": "src: &[u8], at: &mut usize, most: usize, depth: usize",
    "stream": "src: &[u8], at: &mut usize",
    "write": "&self, out: &mut Vec<u8>",
  }

  def value(self, place):
    return place[1:] if place.startswith("&") else "*" + place

  def open(self, title):
    self.emit(0, "", f"impl {title} {{")
    return 1

  def close(self):
    self.emit(0, "}")

  def start(self, depth, name, shape, result, owner, fails=True):
    if not owner:
      self.emit(0, "")
    if fails:
      result = f"Result<{result or '()'}, Error>"
    returns = f" -> {result}" if result else ""
    self.emit(depth, f"pub fn {name}({self.shapes[shape]}){returns} {{")


def plus(at, offset):
  if at.isdigit():
    return str(int(at) + offset)
  return f"{at} + {offset}" if offset else at


def main():
  definitions, blood_path, rust_path = sys.argv[1:]
  with open(definitions, encoding="utf-8") as file:
    schema = Schema(json.load(file)["definitions"])
  for language, path in ((Blood, blood_path), (Rust, rust_path)):
    with open(path, "w", encoding="ascii") as file:
      file.write(language(schema).write_all())


if __name__ == "__main__":
  main()
