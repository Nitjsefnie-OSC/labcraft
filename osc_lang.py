"""A reader of the function files that this probe makes and gets back, from the grammar of docs/language-spec-v0.md, section 14.

It reads the part of the grammar that these files use and raises `Unknown` on any other form, so that a text it does not
understand is counted as not judged, never as right.

The probe ends the first line of each statement with a comment that is a number (`// 12`). A comment moves with its statement (spec 5.2), so
the number, the `tag` of the statement, says after a command which line of the program before it is.
"""

import re


class Unknown(Exception):
    """A form that this reader does not know."""


KEYWORDS = set(
    "labcraft use fn extern type struct enum match for parallel loop continue_on_error carry next collect until yield "
    "handle events panel layout icon true false none nan inf".split()
)
VALUE_WORDS = {"true", "false", "none", "nan", "inf"}

TOKEN = re.compile(
    r"""(?P<space>[ \t]+)|(?P<comment>//[^\n]*)|(?P<nl>\n)
      |(?P<string>"(?:[^"\\\n]|\\.)*")
      |(?P<number>0x[0-9A-Fa-f_]+|0b[01_]+|[0-9][0-9_]*(?:\.[0-9][0-9_]*)?(?:[eE]-?[0-9]+)?)
      |(?P<name>[^\W\d_]\w*)
      |(?P<punct>\.\.\.|\.\.=|\.\.|=>|->|[(){}\[\],;:.=\#?<>*/^+_-])""",
    re.VERBOSE,
)


class Token:
    __slots__ = ("kind", "text", "line", "start", "end")

    def __init__(self, kind, text, line, start, end):
        self.kind, self.text, self.line, self.start, self.end = kind, text, line, start, end


def tokens_of(text, tags):
    """The tokens; `tags` takes the number of each comment that is one, by its line, and whether the line holds nothing else."""
    found, at, line = [], 0, 1
    while at < len(text):
        match = TOKEN.match(text, at)
        if not match:
            raise Unknown(f"line {line}: unknown character {text[at]!r}")
        kind = match.lastgroup
        if kind == "comment" and match.group()[2:].strip().isdigit():
            tags[line] = (int(match.group()[2:]), not found or found[-1].kind == "nl")
        if kind == "nl":
            found.append(Token("nl", "\n", line, at, match.end()))
            line += 1
        elif kind not in ("space", "comment"):
            found.append(Token(kind, match.group(), line, at, match.end()))
        at = match.end()
    found.append(Token("end", "", line, at, at))
    return found


# Operands: Lit(text), Hole(), Path([names]), Array([operands]).


class Lit:
    __slots__ = ("text",)

    def __init__(self, text):
        self.text = text


class Hole:
    __slots__ = ()


class Path:
    __slots__ = ("names",)

    def __init__(self, names):
        self.names = names


class Array:
    __slots__ = ("items",)

    def __init__(self, items):
        self.items = items


class Call:
    """A call of a function or of a variant: `args` holds (name or None, operand), `after` ("label", name) or ("value", operand)."""

    __slots__ = ("path", "types", "args", "after")

    def __init__(self, path, types, args, after):
        self.path, self.types, self.args, self.after = path, types, args, after


class Make:
    """The construction of a struct."""

    __slots__ = ("path", "fields")

    def __init__(self, path, fields):
        self.path, self.fields = path, fields


class Region:
    """An arm, or the body of a loop. `source` names the source of an arm of `events`, `duration` that of its `timeout`."""

    __slots__ = ("pattern", "binds", "source", "duration", "body", "text")

    def __init__(self, pattern="", binds=(), source=None, duration=None, body=None, text=""):
        self.pattern, self.binds, self.source, self.duration = pattern, list(binds), source, duration
        self.body, self.text = body, text


class Structure:
    __slots__ = ("kind", "options", "selector", "clauses", "carries", "regions", "opened")

    def __init__(self, kind):
        self.kind, self.options, self.selector = kind, [], None
        self.clauses, self.carries, self.regions, self.opened = [], [], [], None


class Statement:
    """`kind` is `bind`, `call`, `collect`, `last` or `until`; `targets` holds ("name", n), ("next", n) or ("_", None)."""

    __slots__ = ("kind", "label", "targets", "value", "line", "text", "tag", "opened")

    def __init__(self, kind, label, targets, value, line, text=""):
        self.kind, self.label, self.targets, self.value, self.line, self.text = kind, label, targets, value, line, text
        self.tag, self.opened = None, line


class Body:
    """`gives` holds the operands of the `yield`, or None without one."""

    __slots__ = ("lines", "gives")

    def __init__(self):
        self.lines, self.gives = [], None


class Function:
    def __init__(self, name):
        self.name, self.uses = name, []
        self.inputs = []  # (name, type, is an element parameter, default or None)
        self.outputs = []  # (name, type)
        self.elements = {}  # the panel: name -> (direction, kind)
        self.body, self.has_layout = None, False
        self.wires, self.places = [], []  # the `wire` entries of `layout`, and its `node … at` ones: ((name, is a label), (x, y))


class Reader:
    def __init__(self, text):
        self.tags, self.opened = {}, 0
        self.text, self.tokens, self.at = text, tokens_of(text, self.tags), 0

    def peek(self, ahead=0):
        return self.tokens[min(self.at + ahead, len(self.tokens) - 1)]

    def next(self):
        token = self.peek()
        self.at += 1
        return token

    def fail(self, what):
        token = self.peek()
        line = self.text.split("\n")[token.line - 1].strip() if self.text else ""
        raise Unknown(f"line {token.line}: {what}, found {token.text!r} in `{line[:160]}`")

    def is_(self, *texts):
        token = self.peek()
        return token.kind in ("name", "punct") and token.text in texts

    def take(self, text):
        if self.is_(text):
            self.at += 1
            return True
        return False

    def need(self, text):
        if not self.take(text):
            self.fail(f"`{text}` expected")

    def name(self):
        token = self.peek()
        if token.kind != "name" or token.text in KEYWORDS:
            self.fail("a name expected")
        self.at += 1
        return token.text

    def lines(self):
        while self.peek().kind == "nl":
            self.at += 1

    def end_of_line(self):
        if self.peek().kind == "end" or self.is_("}"):
            return
        if self.peek().kind != "nl":
            self.fail("the end of the line expected")
        self.lines()

    def items(self, close, one):
        """`one`, separated by commas, up to `close`; the lines do not count inside."""
        found = []
        self.lines()
        while not self.take(close):
            found.append(one())
            self.lines()
            if not self.take(","):
                self.lines()
                self.need(close)
                break
            self.lines()
        return found

    # Declarations

    def function(self):
        self.need("labcraft")
        if self.next().text != "1":
            self.fail("version 1 expected")
        self.end_of_line()
        uses = []
        while self.take("use"):
            uses.append(".".join(self.path()))
            self.end_of_line()
        self.need("fn")
        function = Function(self.name())
        function.uses = uses
        self.need("(")
        function.inputs = self.items(")", self.parameter)
        self.need("->")
        self.need("(")
        function.outputs = self.items(")", lambda: (self.name(), self.typed()))
        self.need("{")
        function.body = self.body()
        self.end_of_line()
        while self.peek().kind != "end":
            if self.take("panel"):
                self.panel(function)
            elif self.take("layout"):
                start = self.peek().line
                self.skip_braces()
                function.has_layout = True
                layout(self.text.split("\n")[start : self.tokens[self.at - 1].line - 1], start + 1, function)
            else:
                self.fail("a `panel` or a `layout` section expected")
            self.end_of_line()
        return function

    def typed(self):
        self.need(":")
        return self.type_text()

    def parameter(self):
        name = self.name()
        self.need(":")
        element = self.is_("element") and self.peek(1).kind == "name"
        if element:
            self.at += 1
        kind = self.type_text()
        default = None
        if self.take("="):
            default = self.operand()
            if self.is_("(", "{"):
                self.fail("a default that is a construction is not read")
        return (name, kind, element, default)

    def type_text(self):
        """A type, as its tokens: nothing here judges types."""
        parts, depth = [], 0
        while True:
            token = self.peek()
            if token.kind in ("nl", "end"):
                self.fail("a type on one line expected")
            if depth == 0 and token.text in (",", ")", "=", "{"):
                break
            if token.text in ("(", "[", "<", "{"):
                depth += 1
            elif token.text in (")", "]", ">", "}"):
                depth -= 1
                if depth < 0:
                    self.fail("a type expected")
            elif token.text == "...":
                self.fail("a variadic parameter is not read")
            parts.append(token.text)
            self.at += 1
        if not parts:
            self.fail("a type expected")
        return "".join(parts)

    def panel(self, function):
        self.need("{")
        self.lines()
        while not self.take("}"):
            if not self.is_("control", "indicator"):
                self.fail("`control` or `indicator` expected")
            direction = self.next().text
            name = self.name()
            self.need(":")
            kind = self.name()
            if self.is_("("):
                self.skip("(", ")")
            function.elements[name] = (direction, kind)
            self.end_of_line()

    def skip(self, opening, closing):
        depth = 0
        while True:
            token = self.next()
            if token.kind == "end":
                self.fail(f"`{closing}` expected")
            if token.kind == "punct":
                depth += (token.text == opening) - (token.text == closing)
            if depth == 0:
                return

    def skip_braces(self):
        if not self.is_("{"):
            self.fail("`{` expected")
        self.skip("{", "}")

    # Bodies

    def body(self, inside="function"):
        body = Body()
        self.lines()
        while not self.take("}"):
            if self.is_("yield"):
                if inside != "arm":
                    self.fail("a `yield` out of an arm")
                body.gives = self.yielded()
                self.lines()
                self.need("}")
                break
            body.lines.append(self.statement(inside))
            self.end_of_line()
        return body

    def yielded(self):
        self.need("yield")
        if self.take("("):
            return self.items(")", self.operand)
        return [self.operand()]

    def statement(self, inside):
        first = self.peek()
        statement = self.statement_from(inside, first.line)
        statement.text = self.text[first.start : self.tokens[self.at - 1].end]
        last = self.tokens[self.at - 1].line
        statement.opened = statement.value.opened if isinstance(statement.value, Structure) else last
        for line in (*range(first.line, statement.opened + 1), last):
            if line in self.tags and not self.tags[line][1]:
                statement.tag = self.tags[line][0]
                break
        else:
            if self.tags.get(first.line - 1, (0, False))[1]:
                statement.tag = self.tags[first.line - 1][0]
        return statement

    def statement_from(self, inside, line):
        label = None
        if self.take("#"):
            label = self.name()
            self.need(":")
        if self.is_("collect", "until", "last") and label is None:
            word, after = self.peek().text, self.peek(1)
            if word != "last" or not (after.kind in ("nl", "end") or after.text in ("=", ",", ".")):
                if inside != "loop":
                    self.fail(f"a `{word}` out of a loop")
                self.at += 1
                return Statement(word, None, [], self.operand(), line)
        if self.peek().kind == "name" and self.peek().text not in KEYWORDS and self.peek(1).text in (".", "(", "<"):
            path = self.path()
            return Statement("call", label, [], self.call(path), line)
        targets = [self.target(inside)]
        while self.take(","):
            targets.append(self.target(inside))
        self.need("=")
        return Statement("bind", label, targets, self.value(), line)

    def target(self, inside):
        if self.take("_"):
            return ("_", None)
        if self.take("next"):
            if inside != "loop":
                self.fail("a `next` out of a loop")
            return ("next", self.name())
        return ("name", self.name())

    def value(self):
        if self.is_("match", "handle", "for", "loop", "events"):
            return self.structure()
        token = self.peek()
        if token.kind == "name" and token.text not in KEYWORDS:
            path = self.path()
            if self.is_("(", "<"):
                return self.call(path)
            if self.take("{"):
                return Make(".".join(path), self.items("}", lambda: (self.name(), self.after_colon())))
            return Path(path)
        return self.operand()

    def after_colon(self):
        self.need(":")
        return self.operand()

    def path(self):
        names = [self.name()]
        while self.is_(".") and self.peek(1).kind == "name":
            self.at += 1
            names.append(self.name() if self.peek().text not in KEYWORDS else self.next().text)
        return names

    def call(self, path):
        types = ""
        if self.is_("<"):
            start = self.peek().start
            self.skip("<", ">")
            types = self.text[start : self.tokens[self.at - 1].end]
        self.need("(")
        args, after = [], []

        def one():
            name = None
            if self.peek().kind == "name" and self.peek(1).text == ":" and self.peek().text not in KEYWORDS:
                name = self.name()
                self.need(":")
            if name != "after":
                args.append((name, self.operand()))
            elif self.take("("):
                after.extend(self.items(")", self.waited))
            else:
                after.append(self.waited())

        self.items(")", one)
        return Call(".".join(path), types, args, after)

    def waited(self):
        if self.take("#"):
            return ("label", self.name())
        return ("value", self.operand())

    def operand(self):
        token = self.peek()
        if self.take("?"):
            return Hole()
        if self.take("["):
            return Array(self.items("]", self.operand))
        if token.kind == "string":
            self.at += 1
            return Lit(token.text)
        if token.kind == "number" or token.text == "-" or token.text in ("nan", "inf"):
            return Lit(self.number())
        if token.kind == "name" and token.text in VALUE_WORDS:
            self.at += 1
            return Lit(token.text)
        if token.kind == "name":
            return Path(self.path())
        self.fail("a value expected")

    def number(self):
        sign = "-" if self.take("-") else ""
        token = self.next()
        if token.kind != "number" and token.text not in ("nan", "inf"):
            self.at -= 1
            self.fail("a number expected")
        unit = self.peek()
        if unit.kind == "name" and unit.text not in KEYWORDS:
            self.at += 1
            if self.is_("/", "*", "^"):
                self.fail("a unit made of others is not read")
            return f"{sign}{token.text} {unit.text}"
        return sign + token.text

    def structure(self):
        made = Structure(self.next().text)
        if made.kind in ("match", "handle"):
            made.selector = self.operand()
        if made.kind in ("for", "loop"):
            while self.is_("parallel", "continue_on_error"):
                made.options.append(self.next().text)
            self.lines()
            while not self.is_("{"):
                if self.take("carry"):
                    self.carry(made)
                elif made.kind == "for" and not made.carries:
                    self.clause(made)
                else:
                    self.fail("a clause expected")
                self.lines()
                if not self.take(","):
                    break
                self.lines()
            self.need("{")
            made.opened = self.tokens[self.at - 1].line
            made.regions.append(Region(body=self.body("loop")))
            return made
        self.need("{")
        made.opened = self.tokens[self.at - 1].line
        self.lines()
        while not self.take("}"):
            made.regions.append(self.arm(made.kind))
            self.end_of_line()
        return made

    def carry(self, made):
        name = self.name()
        kind = self.typed() if self.is_(":") else None
        self.need("=")
        made.carries.append((name, kind, self.operand()))

    def clause(self, made):
        name = self.name()
        self.need("in")
        low = self.operand()
        high = self.operand() if self.take("..") else None
        made.clauses.append((name, low, high))

    def arm(self, kind):
        start = self.peek().start
        region = Region()
        if kind == "events":
            if self.is_("timeout") and self.peek(1).text not in ("=>", "("):
                self.at += 1
                region.duration = self.operand()
                region.pattern = "timeout"
            else:
                region.source = self.name()
                region.pattern = "source"
        else:
            parts = [self.pattern(kind)]
            while kind == "match" and self.take(","):
                parts.append(self.pattern(kind))
            region.pattern = ", ".join(parts)
        if self.take("("):
            region.binds = self.items(")", self.name)
        region.text = self.text[start : self.tokens[self.at - 1].end]
        self.need("=>")
        if self.is_("yield"):
            region.body = Body()
            region.body.gives = self.yielded()
        else:
            self.need("{")
            region.body = self.body("arm")
        return region

    def pattern(self, kind):
        if self.take("_"):
            return "_"
        if kind == "handle" and self.is_("code") and (self.peek(1).kind == "number" or self.peek(1).text == "-"):
            self.at += 1
            return "code " + self.number()
        token = self.peek()
        if token.kind == "name" and token.text not in VALUE_WORDS:
            path = ".".join(self.path())
            if kind == "handle" and self.take("."):
                self.need("*")
                path += ".*"
            return path
        operand = self.operand()
        if not isinstance(operand, Lit):
            self.fail("a pattern expected")
        for word in ("..=", ".."):
            if self.take(word):
                return operand.text + word + self.number()
        return operand.text


class Entry:
    """A `wire` entry (spec 11): `start` and `end` are (name, is a label), `terminal` None, ("name", n), ("place", i) or ("value", n, i)."""

    __slots__ = ("start", "end", "terminal", "points", "line")

    def __init__(self, start, end, terminal, points, line=0):
        self.start, self.end, self.terminal, self.points, self.line = start, end, terminal, tuple(points), line

    def name(self):
        after = "".join(f".{part}" for part in self.terminal[1:]) if self.terminal else ""
        return f"{reference(self.start)} -> {reference(self.end)}{after}"

    def text(self):
        return f"wire {self.name()} via {' '.join(f'({x}, {y})' for x, y in self.points)}"


def reference(node):
    return ("#" if node[1] else "") + node[0]


NODE = r"(#?)([^\W\d_]\w*)"
POINT = r"\((-?\d+), (-?\d+)\)"
WIRE = re.compile(rf"wire {NODE} -> {NODE}(?:\.(?:(\d+)|(\w+)(?:\.(\d+))?))? via ({POINT}(?: {POINT})*)")
PLACE = re.compile(rf"node {NODE}(?: at {POINT})?(?: view \w+)?")


def layout(lines, first, function):
    """The items of `layout`, one on each line, those that the probe writes and that a command makes of them."""
    for number, line in enumerate(lines, first):
        wire, place = WIRE.fullmatch(line.strip()), PLACE.fullmatch(line.strip())
        if wire:
            start_hash, start, end_hash, end, index, name, position, points = wire.groups()[:8]
            terminal = ("place", int(index)) if index else ("value", name, int(position)) if position else ("name", name) if name else None
            points = [(int(x), int(y)) for x, y in re.findall(POINT, points)]
            function.wires.append(Entry((start, bool(start_hash)), (end, bool(end_hash)), terminal, points, number))
        elif place and place.group(3):
            function.places.append(((place.group(2), bool(place.group(1))), (int(place.group(3)), int(place.group(4)))))
        elif line.strip() and not place:
            raise Unknown(f"line {number}: an item of `layout` that is not read, `{line.strip()[:120]}`")


def read(text):
    """The function that a file holds; `Unknown` for what this reader does not know."""
    try:
        return Reader(text).function()
    except RecursionError:
        raise Unknown("nested too deep for this reader") from None


def show(operand):
    if isinstance(operand, Lit):
        return operand.text
    if isinstance(operand, Hole):
        return "?"
    if isinstance(operand, Path):
        return ".".join(operand.names)
    return "[" + ", ".join(show(item) for item in operand.items) + "]"
