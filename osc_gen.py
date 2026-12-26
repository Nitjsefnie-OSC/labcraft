"""Small programs for the probe, and one command for each: a fixed seed gives the same ones each time.

A program has names that inputs and outputs share (R-2), names bound again in arms and loops (R-3), `events` on notifiers, on elements of the
panel and on element parameters (R-23), error chains, `after:` and carries. Almost every node holds a number or a text that no other
has, or a label `#kN`, by which the resolver knows it after a command.
"""

import random
import re

from osc_judge import ARMS, Moves, Program, all_reads, inside, leaving, names_in
from osc_lang import Path

MODE = "labcraft 1\n\ntype Mode = enum { Fast, Slow, Level(f64) }\n"
TYPES = {
    "f": "f64", "i": "i32", "b": "bool", "e": "error", "nb": "notifier<bool>", "nf": "notifier<f64>", "a": "[f64]", "m": "Mode", "d": "duration",
}  # fmt: skip
# The names that values take: few, so that they meet; some are those that a command gives (N-14).
POOL = {
    "f": ["v", "w", "x", "y", "sum", "abs", "v2"], "i": ["n", "k", "count"], "b": ["ok", "on", "done", "lt"],
    "e": ["err", "e1", "e2", "e3", "e2_2"], "nb": ["quit", "go", "quit2"], "nf": ["tick", "tock"], "a": ["xs", "ys", "x"],
    "m": ["mode"], "d": ["period"],
}  # fmt: skip
ELEMENTS = {"stop": "b", "level": "f"}
ELEMENT_INPUTS = {"halt": "b", "gain": "f"}


class Scope:
    """The names that a body sees. `past` holds those read past this body: a line that binds one would take its readers."""

    def __init__(self, parent=None, loop=False):
        self.parent, self.loop, self.names, self.past, self.labels, self.waits = parent, loop, {}, set(), [], False

    def seen(self):
        found = dict(self.parent.seen()) if self.parent else {}
        found.update(self.names)
        return found

    def read(self, name):
        scope = self
        while scope.parent is not None and name not in scope.names:
            scope.past.add(name)
            scope = scope.parent

    def loop_scope(self):
        scope = self
        while scope.parent is not None and not scope.loop:
            scope = scope.parent
        return scope

    def all_labels(self):
        return self.labels + (self.parent.all_labels() if self.parent else [])


class Maker:
    def __init__(self, rnd):
        self.rnd, self.count, self.room = rnd, 0, rnd.randint(6, 13)
        self.inputs, self.outputs, self.unbound = {}, {}, {}
        self.uses_panel, self.alike = False, set()

    def chance(self, share):
        return self.rnd.random() < share

    def tag(self):
        self.count += 1
        return self.count

    def told_apart(self, alike, key):
        """Whether a line needs no label: it holds a literal of its own, or is the first of its kind. Some that need one go without: the
        resolver then tries each way to tell them apart."""
        first = key not in self.alike
        self.alike.add(key)
        return not alike or first or self.chance(0.15)

    # Values

    def pick(self, kind, scope):
        """The name of a value of this type that the body sees, or None."""
        seen = [name for name, its in scope.seen().items() if its == kind]
        if not seen:
            return None
        shared = [name for name in seen if name in self.outputs or name in scope.names]
        name = self.rnd.choice(shared if shared and self.chance(0.5) else seen)
        scope.read(name)
        return name

    def value(self, kind, scope, wired=0.85):
        name = self.pick(kind, scope) if self.chance(wired) else None
        if name:
            return name
        if kind in ("nb", "nf"):
            return None
        tag = self.tag()
        return {"f": f"{tag}.5", "i": f"{tag}", "b": "true", "e": "none", "a": f"[{tag}.5, 0.25]", "m": "Mode.Fast", "d": f"{tag} ms"}[kind]

    def free(self, kind, scope):
        """A name for a new line, or None: not bound here, not read past this body, not an input that is no output."""
        outputs = [name for name, its in self.unbound.items() if its == kind]
        if scope.parent is None and outputs and self.chance(0.75):
            return self.rnd.choice(outputs)
        names = [name for name in POOL[kind] if self.may_bind(name, scope)]
        both = [name for name in names if name in self.inputs and name in self.outputs]
        if both and scope.parent is not None and self.chance(0.35):
            return self.rnd.choice(both)
        if names and self.chance(0.9):
            return self.rnd.choice(names)
        return f"{POOL[kind][0]}_{self.tag()}x"

    def may_bind(self, name, scope):
        if name in scope.names or name in scope.past:
            return False
        return scope.parent is not None or (name not in self.inputs and name not in self.outputs)

    def bind(self, name, kind, scope):
        if scope.parent is None and name in self.unbound:
            del self.unbound[name]
            if name in self.inputs:
                return  # R-2: a reader of the name reads the input still.
        scope.names[name] = kind

    # Nodes

    def order(self, scope):
        if not self.chance(0.08):
            return ""
        labels = scope.all_labels()
        if labels and self.chance(0.5):
            return f", after: #{self.rnd.choice(labels)}"
        seen = sorted(scope.seen())
        if not seen:
            return ""
        name = self.rnd.choice(seen)
        scope.read(name)
        return f", after: {name}"

    def node(self, kind, scope):
        """(the text of a node whose outputs have the types given, whether nothing in it tells it apart, those types)."""
        tag, order = self.tag(), self.order(scope)

        def value(its):
            return self.value(its, scope, 0.95 if its == "f" else 0.85)

        # Each choice is a function, so that only the one taken reads names.
        made = {
            "f": [
                (lambda: f"core.add({value('f')}, {tag}.5{order})", False),
                (lambda: f"core.mul({value('f')}, {tag}.5{order})", False),
                (lambda: f"core.max({value('f')}, {value('f')}{order})", True),
            ],
            "i": [(lambda: f"core.add({value('i')}, {tag}{order})", False), (lambda: f"array.len({value('a')}{order})", True)],
            "b": [
                (lambda: f"core.lt({value('f')}, {tag}.5{order})", False),
                (lambda: f"core.and({value('b')}, {value('b')}{order})", True),
                (lambda: f"core.not({value('b')}{order})", True),
            ],
            "e": [
                (lambda: f"time.wait({tag} ms, err: {value('e')}{order})", False),
                (lambda: f'errors.raise_if({value("b")}, io.timeout, "t{tag}", err: {value("e")}{order})', False),
                (lambda: f"errors.merge({value('e')}, {value('e')}{order})", True),
            ],
            "nb": [(lambda: f"notifier.new(initial: {value('b')}{order})", True), (lambda: "notifier.new(initial: false)", True)],
            "nf": [(lambda: f"notifier.new(initial: {tag}.5{order})", False)],
            "a": [(lambda: f"array.push({value('a')}, {tag}.5{order})", False), (lambda: f"[{value('f')}, {tag}.5]", False)],
            "m": [(lambda: f"Mode.Level({tag}.5)", False), (lambda: f"Mode.Level({value('f')})", True)],
        }[kind]
        types, seen = [kind], set(scope.seen().values())
        for its, gives in (("nb", "b"), ("nf", "f")):
            if its in seen and kind == gives:
                made.append((lambda its=its: f"notifier.latest({self.pick(its, scope)}{order})", True))
        if "nf" in seen and kind == "e":
            made += [(lambda: f"notifier.send({self.pick('nf', scope)}, {tag}.5, err: {value('e')}{order})", False)] * 2
        if "nb" in seen and kind == "e":
            made += [(lambda: f"notifier.send({self.pick('nb', scope)}, {value('b')}, err: {value('e')}{order})", True)] * 2
        if kind in "fb" and self.chance(0.12):
            name = self.rnd.choice([name for its in (ELEMENTS, ELEMENT_INPUTS) for name, its_kind in its.items() if its_kind == kind])
            if name in ELEMENTS or name in self.inputs:
                self.uses_panel |= name in ELEMENTS
                made = [(lambda: f"ui.get({name}{order})", True)]
        if kind == "f" and self.chance(0.15):
            made, types = [(lambda: f"array.get({value('a')}, {tag}, err: {value('e')}{order})", False)], ["f", "e"]
        text, alike = self.rnd.choice(made)
        return text(), alike, types

    def kind(self):
        return self.rnd.choices(["f", "b", "e", "i", "nb", "nf", "a", "m"], [30, 14, 24, 7, 10, 6, 5, 2])[0]

    def line(self, scope, kind=None, targets=None):
        """One node on its line; the name of its first output, by which the caller reads it."""
        self.room -= 1
        text, alike, types = self.node(kind or self.kind(), scope)
        label = None if self.told_apart(alike, text.split("(")[0]) and self.chance(0.93) else f"k{self.tag()}"
        names = []
        for its in types:
            if targets and its == types[0] and not names:
                names.append(targets)
                continue
            if names and self.chance(0.2):
                names.append("_")
                continue
            name = self.free(its, scope)
            self.bind(name, its, scope)
            names.append(name)
        if label:
            scope.labels.append(label)
        return [f"{f'#{label}: ' if label else ''}{', '.join(names)} = {text}"], names[0]

    # Bodies

    def body(self, scope, depth, count):
        lines = []
        for _ in range(count):
            if self.room <= 0:
                break
            if depth < 3 and self.chance(0.38 if depth else 0.45):
                lines += self.structure(scope, depth)
            elif self.chance(0.06):
                kind = self.rnd.choice("fbe")
                name = self.free(kind, scope)
                value = {"f": f"{self.tag()}.5", "b": "true", "e": "none"}[kind]
                self.bind(name, kind, scope)
                lines.append(f"{name} = {value}")
            else:
                lines += self.line(scope)[0]
        return lines

    def given(self, kind, scope, lines):
        """An operand of this type for a `yield`, a `next` or an `until`; a node is made when nothing gives one."""
        own = [name for name, its in scope.names.items() if its == kind]
        if own and self.chance(0.6):
            return self.rnd.choice(own)
        found = self.value(kind, scope, 0.75)
        if found is None:
            made, found = self.line(scope, kind)
            lines += made
        return found

    def structure(self, scope, depth):
        self.room -= 1
        kinds = ["match", "handle", "for", "loop"]
        waits = scope.loop_scope()
        if not waits.waits:
            kinds += ["events"] * (4 if waits.loop else 2)
        kind = self.rnd.choice(kinds)
        lines, head, regions, types, known = getattr(self, "head_" + ("loop" if kind in ("for", "loop") else kind))(kind, scope, depth)
        targets = []
        for its in types:
            name = self.free(its, scope)
            self.bind(name, its, scope)
            targets.append(name)
        label = ""
        if not self.told_apart(not known, (kind, len(regions))) or self.chance(0.1):
            name = f"k{self.tag()}"
            scope.labels.append(name)
            label = f"#{name}: "
        lines.append(f"{label}{', '.join(targets) or '_'} = {head} {{")
        for text in regions:
            lines += ["    " + line for line in text]
        return lines + ["}"]

    def arms(self, patterns, scope, depth):
        """The text of arms: (pattern, names it binds with their types)."""
        types = [self.rnd.choice(["f", "f", "e", "e", "b", "nb"]) for _ in range(self.rnd.choice([0, 1, 1, 1, 2, 2, 3]))]
        found, known = [], False
        for index, (pattern, binds) in enumerate(patterns):
            inner = Scope(scope)
            inner.names.update(binds)
            lines = self.body(inner, depth + 1, self.rnd.choice([0, 1, 1, 2, 3]))
            values = []
            for its in types:
                if its == "f" and index == len(patterns) - 1 and self.chance(0.6):
                    values.append(f"{self.tag()}.5")
                    known = True
                else:
                    values.append(self.given(its, inner, lines))
            if not types:
                found.append([pattern + " => {", *("    " + line for line in lines), "}"])
            else:
                text = f"yield {values[0]}" if len(values) == 1 else f"yield ({', '.join(values)})"
                found.append([pattern + " => {", *("    " + line for line in lines), "    " + text, "}"] if lines else [f"{pattern} => {text}"])
        return found, types, known

    def bound(self, kind):
        """The name of a pattern, which may hide any name."""
        return self.rnd.choice(POOL[kind] + ["got"])

    def head_match(self, _, scope, depth):
        kind = self.rnd.choice("bbbim")
        name = self.pick(kind, scope)
        lines = []
        if name is None:
            kind = "b"
            name = self.pick("b", scope)
        if name is None:
            lines, name = self.line(scope, "b")
        if kind == "b":
            patterns = [("true", {}), ("false", {})]
        elif kind == "i":
            patterns = [(str(self.tag()), {}), ("_", {})]
        else:
            got = self.bound("f")
            patterns = [("Mode.Fast", {}), (f"Mode.Level({got})", {got: "f"}), ("_", {})]
        regions, types, known = self.arms(patterns, scope, depth)
        return lines, f"match {name}", regions, types, known or kind == "i"

    def head_handle(self, _, scope, depth):
        name, lines = self.pick("e", scope), []
        if name is None:
            lines, name = self.line(scope, "e")
        got = self.bound("e")
        patterns = [("ok", {}), (f"_({got})", {got: "e"})]
        if self.chance(0.3):
            patterns.insert(1, ("io.timeout", {}))
        regions, types, known = self.arms(patterns, scope, depth)
        return lines, f"handle {name}", regions, types, known

    def head_events(self, _, scope, depth):
        scope.loop_scope().waits = True
        sources, lines, seen = [], [], scope.seen()
        waited = [name for name, its in seen.items() if its in ("nb", "nf")]
        if not waited and self.chance(0.6):
            lines, name = self.line(scope, self.rnd.choice(["nb", "nf"]))
            waited, seen = [name], scope.seen()
        if not any(name not in self.inputs for name in waited) and self.chance(0.4):
            lines, name = self.line(scope, self.rnd.choice(["nb", "nf"]))
            waited, seen = [*waited, name], scope.seen()
        self.rnd.shuffle(waited)
        if self.chance(0.6):
            waited.sort(key=lambda name: name in self.inputs)
        for name in waited[: self.rnd.choice([1, 1, 2])]:
            scope.read(name)
            sources.append((name, "b" if seen[name] == "nb" else "f"))
        for name, kind in [*ELEMENTS.items(), *ELEMENT_INPUTS.items()]:
            if (name in ELEMENTS or name in self.inputs) and self.chance(0.2):
                self.uses_panel |= name in ELEMENTS
                sources.append((name, kind))
        patterns = []
        for name, kind in sources:
            got = self.bound(kind)
            patterns.append((f"{name}({got})", {got: kind}) if self.chance(0.7) else (name, {}))
        known = not patterns or self.chance(0.7)
        if known:
            period = self.pick("d", scope) if self.chance(0.3) else None
            patterns.append((f"timeout {period or f'{self.tag()} ms'}", {}))
            known = period is None
        regions, types, told = self.arms(patterns, scope, depth)
        return lines, "events", regions, types, known or told

    def head_loop(self, kind, scope, depth):
        clauses, inner, known = [], Scope(scope, loop=True), False
        inner.names = {}
        bound = {}
        if kind == "for":
            for _ in range(self.rnd.choice([1, 1, 1, 2])):
                array = self.pick("a", scope) if self.chance(0.5) else None
                name = self.rnd.choice([name for name in POOL["f" if array else "i"] if name not in bound])
                if array:
                    clauses.append(f"{name} in {array}")
                    bound[name] = "f"
                else:
                    count = self.pick("i", scope) if self.chance(0.4) else None
                    known |= count is None
                    clauses.append(f"{name} in 0..{count or self.tag()}")
                    bound[name] = "i"
        carries = []
        for _ in range(self.rnd.choice([0, 1, 1, 2])):
            its = self.rnd.choice(["e", "e", "f", "b", "nb"])
            name = self.rnd.choice(POOL[its])
            start = self.value(its, scope, 0.8)
            if name in bound or start is None:
                continue
            known |= start[0].isdigit()
            clauses.append(f"carry {name} = {start}")
            bound[name] = its
            carries.append((name, its))
        inner.names.update(bound)
        lines = self.body(inner, depth + 1, self.rnd.choice([1, 1, 2, 2, 3]))
        ends = []
        for name, its in carries:
            if self.chance(0.35) and self.room > 0:
                ends += self.line(inner, its, targets=f"next {name}")[0]
            else:
                ends.append(f"next {name} = {self.given(its, inner, lines)}")
        types = [its for _, its in carries]
        for _ in range(self.rnd.choice([0, 0, 1, 1, 2])):
            its = self.rnd.choice(["f", "f", "e", "b", "nb"])
            word = "collect" if its == "f" and self.chance(0.5) else "last"
            own = [name for name, one in inner.names.items() if one == its]
            if own:
                ends.append(f"{word} {self.rnd.choice(own)}")
                types.append("a" if word == "collect" else its)
        if kind == "loop" or self.chance(0.15):
            ends.append(f"until {self.given('b', inner, lines)}")
        return [], f"{kind} {', '.join(clauses)}".strip(), [lines + ends], types, known

    # The function

    def program(self, name):
        rnd = self.rnd
        for kind in ["f", "f", "b", "e", "nb"] + rnd.sample(["f", "b", "i", "nf", "a", "m", "d", "nb", "e"], rnd.randint(1, 4)):
            free = [one for one in POOL[kind] if one not in self.inputs]
            if free and self.chance(0.85):
                self.inputs[rnd.choice(free[:4])] = kind
        for one, kind in self.inputs.items():
            if self.chance(0.45) and kind not in "md":
                self.outputs[one] = kind
        for _ in range(rnd.choice([0, 1, 1, 2])):
            kind = rnd.choice(["f", "f", "b", "e", "nb"])
            free = [one for one in POOL[kind] if one not in self.inputs and one not in self.outputs]
            if free:
                self.outputs[rnd.choice(free)] = kind
        root = Scope()
        root.names.update(self.inputs)
        for one in ELEMENT_INPUTS:
            if self.chance(0.2):
                self.inputs[one] = None
        self.unbound = dict(self.outputs)
        lines = self.body(root, 0, rnd.randint(3, 7))
        for one, kind in list(self.unbound.items()):
            if one not in self.unbound:
                continue  # A node of two outputs gave it.
            source = self.pick(kind, root) if self.chance(0.2) else None
            if source:
                lines.append(f"{one} = {source}")
                self.bind(one, kind, root)
            else:
                del self.unbound[one]
                lines += self.line(root, kind, targets=one)[0]
        parameters = [
            f"{one}: element {TYPES[ELEMENT_INPUTS[one]]}" if kind is None else f"{one}: {TYPES[kind]}" for one, kind in self.inputs.items() if one != "err"
        ]
        if "err" in self.inputs:
            parameters.append("err: error = none")
        gives = [f"{one}: {TYPES[kind]}" for one, kind in self.outputs.items()]
        text = "\n".join("    " + line for line in lines)
        text = f"fn {name}({', '.join(parameters)}) -> ({', '.join(gives)}) {{\n{text}\n}}\n"
        uses = [one for one in ("array", "core", "errors", "notifier", "time", "ui") if re.search(rf"\b{one}\.", text)]
        if self.uses_panel:
            text += "\npanel {\n    control level: numeric(default: 0.5)\n    control stop: button\n}\n"
        return "labcraft 1\n\n" + "".join(f"use {one}\n" for one in uses) + ("\n" if uses else "") + text


def program(seed, command, index):
    """The text of a program; for `node.reframe`, one that has another frame, but for a few."""
    text = ""
    for turn in range(6):
        text = Maker(random.Random(f"{seed}:{command}:{index}:{turn}")).program("p")
        if command != "node.reframe" or text.count(" {\n") > 2:
            break
    return text


# One command for a program


def name_of(entity, program):
    """How a command names a node (commands.md 9.2): its label, the name of its line when no other line has it, or its line."""
    if entity.statement.label:
        return "#" + entity.statement.label
    first = next((name for what, name in entity.statement.targets if what == "name"), None)
    alike = sum(first in frame_names(one) for one in program.model.entities)
    return first if first and alike == 1 else f"@{entity.statement.line}"


def frame_names(entity):
    return [name for what, name in entity.statement.targets if what == "name"]


def nodes_of(frame, structures=True):
    """The nodes of a frame, named constants included; a line that only names a value is none (spec 5.1)."""
    root = frame.parent is None
    outputs = {name for name, _ in frame.function.outputs} if root else set()
    found = []
    for entity in frame.entities:
        if entity.kind == "alias" or (entity.kind == "structure" and not structures):
            continue
        if entity.kind == "constant" and (entity.statement.targets[0][0] != "name" or entity.statement.targets[0][1] in outputs):
            continue
        found.append(entity)
    return found


def frames_of(program):
    return [program.model.root] + [frame for entity in program.model.entities for frame in entity.regions]


def visible(program, frame):
    """The names that a frame sees, each with what binds it."""
    names = {name for around in frame.around() for name in around.names}
    names |= {name for name, _, element, _ in program.function.inputs if not element}
    return {name: program.reads.lookup(name, frame) for name in sorted(names) if program.reads.lookup(name, frame)}


class Kinds:
    """A light reading of types, enough to choose a selector: the declared type of an input, what a node or a structure gives."""

    OUTPUTS = {
        "core.lt": ["b"], "core.and": ["b"], "core.not": ["b"], "core.max": ["f"], "core.mul": ["f"], "array.len": ["i"], "array.push": ["a"],
        "array.get": ["f", "e"], "time.wait": ["e"], "errors.raise_if": ["e"], "errors.merge": ["e"], "notifier.send": ["e"],
        "Mode.Level": ["m"],
    }  # fmt: skip

    def __init__(self, program):
        self.program = program
        self.inputs = {name: next((key for key, its in TYPES.items() if its == kind), None) for name, kind, _, _ in program.function.inputs}

    def operand(self, operand, frame, depth=0):
        if depth > 40:
            return None
        if isinstance(operand, Path):
            bound = self.program.reads.lookup(operand.names[0], frame)
            return self.bound(bound, depth + 1) if bound and len(operand.names) == 1 else ("m" if operand.names[0] == "Mode" else None)
        text = getattr(operand, "text", "")
        if text in ("true", "false"):
            return "b"
        if text == "none":
            return "e"
        if text.endswith(" ms"):
            return "d"
        if text[:1].isdigit():
            return "f" if "." in text else "i"
        return "a" if hasattr(operand, "items") else None

    def bound(self, bound, depth=0):
        what, entity, index = bound
        if what == "input":
            return self.inputs.get(index)
        value = entity.statement.value
        if what == "line":
            if entity.kind in ("alias", "constant"):
                return self.operand(value, entity.frame, depth)
            if entity.kind == "structure":
                return self.given(entity, index, depth)
            return self.called(entity, value, index, depth)
        region, position = index
        if what == "carry":
            return self.operand(value.carries[position][2], entity.frame, depth)
        if what == "clause":
            return "i" if value.clauses[position][2] is not None else "f"
        if value.kind == "events":
            source = value.regions[region].source
            if self.program.reads.element(source, entity.frame):
                return {**ELEMENTS, **ELEMENT_INPUTS}.get(source)
            kind = self.operand(Path([source]), entity.frame, depth)
            return {"nb": "b", "nf": "f"}.get(kind)
        return "e" if value.kind == "handle" else "f"

    def called(self, entity, value, index, depth):
        if not hasattr(value, "path"):
            return "a"
        if value.path in self.OUTPUTS:
            return self.OUTPUTS[value.path][index]
        first = value.args[0][1] if getattr(value, "args", None) else None
        if value.path == "ui.get":
            return {**ELEMENTS, **ELEMENT_INPUTS}.get(first.names[0])
        kind = self.operand(first, entity.frame, depth) if first else None
        if value.path == "notifier.new":
            return {"b": "nb", "f": "nf"}.get(kind)
        if value.path == "notifier.latest":
            return {"nb": "b", "nf": "f"}.get(kind)
        return kind

    def given(self, entity, index, depth):
        value = entity.statement.value
        if value.kind in ARMS:
            for frame, region in zip(entity.regions, value.regions):
                kind = self.operand(region.body.gives[index], frame, depth)
                if kind:
                    return kind
            return None
        if index < len(value.carries):
            return self.operand(value.carries[index][2], entity.frame, depth)
        line = entity.regions[0].gathered[index - len(value.carries)]
        return "a" if line.kind == "collect" else self.operand(line.value, entity.regions[0], depth)


def some(rnd, nodes, most=3):
    """A few nodes of a frame: a run of lines, which often wait for one another, or any."""
    count = min(len(nodes), rnd.choice([1, 1, 2, 2, most, most + 1]))
    if rnd.random() < 0.7:
        start = rnd.randrange(len(nodes) - count + 1)
        return nodes[start : start + count]
    return sorted(rnd.sample(nodes, count), key=lambda one: one.statement.line)


class Command:
    """A command and what the resolver must know of it: the nodes that move, their new frame, what the new structure reads."""

    def __init__(self, params, nodes, to=None, head=None, reads=(), through=None):
        self.params, self.nodes, self.to, self.head, self.reads, self.through = params, nodes, to, head, reads, through or {}


def command_of(kind, params, program):
    """The command of parameters written by hand; its names are those of commands.md 9.2, each of one node."""

    def find(name):
        found = [one for one in program.model.entities if name_of(one, program) == name or f"@{one.statement.line}" == name]
        if len(found) != 1:
            raise ValueError(f"{len(found)} nodes are named {name}")
        return found[0]

    nodes = [find(name) for name in params["nodes"]]
    if kind == "node.reframe":
        to = program.model.root
        if "inside" in params:
            owner = find(params["inside"])
            places = [region.text for region in owner.statement.value.regions]
            to = owner.regions[places.index(params["arm"]) if "arm" in params else 0]
        return Command(params, nodes, to=to, through=params.get("through"))
    if kind == "function.extract":
        return Command(params, nodes)
    frame, reads = nodes[0].frame, []

    def value(text):
        if text == "?":
            return ("hole",)
        if not text[0].isalpha():
            return ("literal", text)
        bound = program.reads.lookup(text, frame)
        if bound is None:
            raise ValueError(f"the frame sees no {text}")
        reads.append((text, bound))
        return program.reads.bound(bound)

    head = {}
    if "selector" in params:
        head[("selector",)] = value(params["selector"])
    elif "over" in params:
        ends = params["over"].split("..")
        head = {("clause", 0, side): value(end) for side, end in zip(("low", "high"), ends)}
    elif params["kind"] == "events" and params["arm"].startswith("timeout "):
        head[("duration", 0)] = value(params["arm"][8:])
    elif params["kind"] == "events":
        name = params["arm"].split("(")[0]
        head[("source", 0)] = ("element", name) if program.reads.element(name, frame) else value(name)
    return Command(params, nodes, head=(params["kind"], head), reads=reads)


def command(kind, program, seed, index):
    """The command for a program, or None when the program has nothing to move."""
    rnd = random.Random(f"{seed}:{kind}:{index}:command")
    return {"structure.surround": surround, "function.extract": extract, "node.reframe": reframe}[kind](rnd, program)


def heard(program):
    """The nodes whose value an `events` outside them waits on."""
    return {id(read.bound[1]) for read in all_reads(program) if read.source and read.bound[0] == "line"}


def told(rnd, program, interest=None):
    """The nodes that a command takes: those of one frame, often with one that matters here, at times such that the command closes a cycle."""
    frames = [frame for frame in frames_of(program) if nodes_of(frame)]
    if not frames:
        return None
    waited = heard(program)
    makers = [(frame, node) for frame in frames for node in nodes_of(frame) if id(node) in waited]
    if makers and rnd.random() < 0.3:
        frame, node = rnd.choice(makers)
        return frame, [node]
    if rnd.random() < 0.08:
        for frame in frames:
            nodes = nodes_of(frame)
            pairs = [[one, other] for index, one in enumerate(nodes) for other in nodes[index + 2 :]]
            for pair in rnd.sample(pairs, min(len(pairs), 8)):
                if Moves(program, pair, None).cycle():
                    return frame, pair
    if interest and rnd.random() < 0.5:
        marked = [(frame, node) for frame in frames for node in nodes_of(frame) if interest(node)]
        if marked:
            frame, node = rnd.choice(marked)
            others = [one for one in nodes_of(frame) if one is not node]
            more = some(rnd, others, 2) if others and rnd.random() < 0.4 else []
            return frame, sorted([node, *more], key=lambda one: one.statement.line)
    frame = frames[0] if rnd.random() < 0.5 else rnd.choice(frames)
    return frame, some(rnd, nodes_of(frame))


def shares(program, node):
    """Whether a node gives an output that has the name of an input, or reads such an input."""
    both = {name for name, _, _, _ in program.function.inputs} & {name for name, _ in program.function.outputs}
    return any(re.search(rf"\b{re.escape(name)}\b", node.statement.text) for name in both)


def waits_or_notifies(node):
    return any(
        (one.kind == "structure" and one.statement.value.kind == "events") or getattr(one.statement.value, "path", "") == "notifier.new"
        for one in inside(node)
    )


def surround(rnd, program):
    chosen = told(rnd, program, lambda node: shares(program, node))
    if chosen is None:
        return None
    frame, nodes = chosen
    kinds = Kinds(program)
    seen = visible(program, frame)
    by_kind = {}
    for name, bound in seen.items():
        by_kind.setdefault(kinds.bound(bound), []).append(name)
    outputs = {name for name, _ in program.function.outputs}

    def choose(names):
        hiding = [name for name in names if name in outputs and seen[name][0] != "input"]
        if hiding and rnd.random() < 0.5:
            return rnd.choice(hiding)
        shared = [name for name in names if name in outputs]
        return rnd.choice(shared if shared and rnd.random() < 0.6 else names)

    params = {"file": "p.lcf", "nodes": [name_of(node, program) for node in nodes]}
    kind = params["kind"] = rnd.choice(["match", "match", "match", "handle", "handle", "for", "for", "events", "events", "events", "loop"])
    if kind in ("match", "handle"):
        names = by_kind.get("e", []) if kind == "handle" else by_kind.get("b", []) + by_kind.get("i", []) + by_kind.get("m", [])
        params["selector"] = choose(names) if names and rnd.random() < 0.92 else "?"
        if rnd.random() < 0.3 and params["selector"] != "?":
            selected = kinds.bound(seen[params["selector"]]) if kind == "match" else "e"
            params["arm"] = {"b": "false", "e": "_(other)", "i": "_", "m": "Mode.Slow"}[selected]
    elif kind == "for":
        arrays, counts = by_kind.get("a", []), by_kind.get("i", [])
        params["over"] = choose(arrays) if arrays and rnd.random() < 0.6 else f"0..{choose(counts) if counts else 3}"
    elif kind == "events":
        notifiers, periods = by_kind.get("nb", []) + by_kind.get("nf", []), by_kind.get("d", [])
        elements = list(program.function.elements) + [name for name, _, element, _ in program.function.inputs if element]
        way = rnd.random()
        if notifiers and way < 0.7:
            params["arm"] = choose(notifiers) + rnd.choice(["", "(got)", "(got)", f"({rnd.choice(sorted(seen))})"])
        elif elements and way < 0.85:
            params["arm"] = rnd.choice(elements)
        else:
            params["arm"] = f"timeout {choose(periods) if periods and way < 0.95 else '7 ms'}"
    return command_of("structure.surround", params, program)


def extract(rnd, program):
    chosen = told(rnd, program, waits_or_notifies)
    if chosen is None:
        return None
    _, nodes = chosen
    return Command({"file": "p.lcf", "nodes": [name_of(node, program) for node in nodes], "name": "made"}, nodes)


def reframe(rnd, program):
    frames = frames_of(program)
    if len(frames) < 2:
        return None
    movable = [frame for frame in frames if nodes_of(frame, structures=False)]
    if not movable:
        return None
    waited = heard(program)
    marked = [(frame, node) for frame in movable for node in nodes_of(frame, structures=False) if id(node) in waited]
    if not marked or rnd.random() < 0.7:
        marked = [(frame, node) for frame in movable for node in nodes_of(frame, structures=False) if shares(program, node)]
    if marked and rnd.random() < 0.5:
        frame, node = rnd.choice(marked)
        nodes = [node]
        beside = [one for one in nodes_of(frame, structures=False) if one is not node]
        if beside and rnd.random() < 0.4:
            nodes = sorted([node, rnd.choice(beside)], key=lambda one: one.statement.line)
    else:
        frame = rnd.choice(movable)
        nodes = some(rnd, nodes_of(frame, structures=False))
    others = [one for one in frames if one is not frame]
    to = rnd.choice(others)
    # A move that would close a cycle says little: another frame is tried first, most of the time.
    for _ in range(4):
        if rnd.random() < 0.8 and Moves(program, nodes, to).cycle():
            to = rnd.choice(others)
    params = {"file": "p.lcf", "nodes": [name_of(node, program) for node in nodes]}
    if to.owner is not None:
        params["inside"] = name_of(to.owner, program)
        if to.owner.statement.value.kind in ARMS:
            params["arm"] = to.owner.statement.value.regions[to.place].text
    leaves = leaving(program, nodes, to)
    if leaves and rnd.random() < 0.9:
        words = ["last", "last", "last", "carry", "collect"]
        params["through"] = {name: rnd.choice(words) if rnd.random() < 0.8 else [rnd.choice(words) for _ in range(n)] for name, n in sorted(leaves.items())}
    return Command(params, nodes, to=to, through=params.get("through"))


def marks(kind, program, chosen):
    """What a case tries of what matters here, for the table of the coverage."""
    found = set()
    held = {id(one) for node in chosen.nodes for one in inside(node)}
    both = {name for name, _, _, _ in program.function.inputs} & {name for name, _ in program.function.outputs}
    # The outputs of the moved lines, when an input has the name.
    own = {name for node in chosen.nodes if node.frame.parent is None for name in frame_names(node) if name in both}
    for read in all_reads(program):
        what, maker, _ = read.bound
        made_here = what != "input" and id(maker) in held
        if read.source and made_here and id(read.owner) not in held:
            found.add("a notifier moved that an `events` outside waits on")
        if read.source and not made_here and id(read.owner) in held:
            found.add("an `events` moved that waits on a notifier from outside")
        if what == "input" and read.name in own and id(read.owner) in held:
            found.add("a line moved reads the input whose output is moved")
        if what != "input" and read.name in both and id(read.owner) in held:
            found.add("a line moved reads a value that hides an input and output")
        if read.order and made_here != (id(read.owner) in held):
            found.add("an order wire crosses the edge")
    for name, bound in chosen.reads:
        if bound[0] == "input" and name in both:
            line = program.model.root.names[name][1]
            found.add("the head names an input whose output " + ("is moved" if id(line) in held else "is given elsewhere"))
        elif bound[0] != "input" and name in both:
            found.add("the head names a value that hides an input and output")
    if chosen.head and any(origin[0] == "element" for origin in chosen.head[1].values()):
        found.add("the head names an element")
    if program.entered(chosen.nodes):
        found.add("an error enters")
    if chosen.through:
        found.add("a value leaves a loop")
    if any(one.kind == "structure" for one in chosen.nodes):
        found.add("a structure among the nodes")
    if len(chosen.nodes) > 1:
        found.add("several nodes")
    return found


__all__ = ["Program", "command", "command_of", "marks", "names_in", "program"]
