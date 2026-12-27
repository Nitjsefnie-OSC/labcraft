"""Small programs with `wire` entries, and `node.reframe` commands for each: a fixed seed gives the same ones each time.

A program has names that inputs and outputs share (R-2), names bound again in arms and loops (R-3), so nodes of one name in different bodies,
labels, `after:`, carries, `events` on notifiers (R-23) and error chains. Each line ends with its number as a comment (`osc_lang`).
"""

import random
import re

from osc_judge import ARMS, ERROR_OUTPUTS, Moves, NotJudged, Program, all_reads, leaving
from osc_lang import Array, Call, Unknown, read
from osc_routes import Wires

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
        self.rnd, self.count, self.room = rnd, 0, rnd.randint(5, 10)
        self.inputs, self.outputs, self.unbound = {}, {}, {}
        self.uses_panel, self.alike = False, set()

    def chance(self, share):
        return self.rnd.random() < share

    def tag(self):
        self.count += 1
        return self.count

    def told_apart(self, _, __):
        """A line needs no label to be known: its comment tells it apart."""
        return True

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
        if not self.chance(0.2):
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
        if kind == "f" and self.chance(0.05):  # Two reads of one button are a warning (LC4105).
            name = self.rnd.choice([name for its in (ELEMENTS, ELEMENT_INPUTS) for name, its_kind in its.items() if its_kind == kind])
            if name in ELEMENTS or name in self.inputs:
                self.uses_panel |= name in ELEMENTS
                made = [(lambda: f"ui.get({name}{order})", True)]
        if kind == "f" and self.chance(0.15):
            made, types = [(lambda: f"array.get({value('a')}, {tag}, err: {value('e')}{order})", False)], ["f", "e"]
        text, alike = self.rnd.choice(made)
        return text(), alike, types

    def kind(self):
        return self.rnd.choices(["f", "b", "e", "i", "nb", "nf", "a", "m"], [38, 15, 11, 7, 8, 5, 5, 2])[0]

    def line(self, scope, kind=None, targets=None):
        """One node on its line; the name of its first output, by which the caller reads it."""
        self.room -= 1
        text, alike, types = self.node(kind or self.kind(), scope)
        label = None if self.told_apart(alike, text.split("(")[0]) and self.chance(0.86) else f"k{self.tag()}"
        names = []
        for its in types:
            if targets and its == types[0] and not names:
                names.append(targets)
                continue
            if names and its != "e" and self.chance(0.2):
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
        if not self.told_apart(not known, (kind, len(regions))) or self.chance(0.2):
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


def program(seed, index):
    """The text of a program without `layout`, one that has frames to move nodes between, but for a few; None when nothing reads it."""
    text = ""
    for turn in range(6):
        text = Maker(random.Random(f"{seed}:{index}:{turn}")).program("p")
        if text.count(" {\n") > 3:
            break
    try:
        return tagged(quiet(text))
    except (Unknown, NotJudged):
        return None


def quiet(text):
    """The program with a reader for each error that nothing reads (`LC4101`): `errors.clear`, whose own output needs none."""
    found = Program(read(text))
    used, second = set(), []
    for one in all_reads(found):
        key = (one.bound[0], id(one.bound[1]), one.bound[2])
        if one.owner is not None and one.owner.kind == "alias" and one.owner.statement.targets[0][0] == "name":
            second.append((("line", id(one.owner), 0), key))
        else:
            used.add(key)
    for _ in second:
        used |= {key for name, key in second if name in used}
    lines, added = text.split("\n"), 0
    for entity in sorted(found.model.entities, key=lambda one: -one.statement.line):
        value = entity.statement.value
        for index in ERROR_OUTPUTS.get(value.path, ()) if isinstance(value, Call) else ():
            what, name = entity.statement.targets[index]
            if what == "name" and ("line", id(entity), index) not in used:
                added += 1
                line = lines[entity.statement.line - 1]
                lines.insert(entity.statement.line, f"{line[: len(line) - len(line.lstrip())]}none{added} = errors.clear({name})")
    text = "\n".join(lines)
    return text if not added or "\nuse errors\n" in text else text.replace("labcraft 1\n\n", "labcraft 1\n\nuse errors\n", 1)


def tagged(text):
    """The program with the number of each line of a body, from 1, as a comment that ends it."""
    lines = text.split("\n")
    statements = [entity.statement for entity in Program(read(text)).model.entities]
    for number, statement in enumerate(sorted(statements, key=lambda one: one.line), 1):
        lines[statement.opened - 1] += f" // {number}"
    return "\n".join(lines)


def with_layout(text, seed, name):
    """The program, in canonical form, with entries for most of its wires and places for some of its nodes. `name` is that of the program, not
    its place in a list, which the programs written by hand and those not read would move."""
    rnd = random.Random(f"{seed}:{name}:layout")
    wires = Wires(read(text))
    # In one program of four, the first point of a route can lie on another wire of its value: a junction (commands.md 9.1).
    entries = wires.entries(rnd, rnd.choice([0.5, 0.8, 1]), on_grid=rnd.random() < 0.25)
    places = [named for named, nodes in sorted(wires.nodes.items()) if len(nodes) == 1 and rnd.random() < 0.6]
    items = [f"node {'#' if label else ''}{name} at ({8 * rnd.randint(1, 60)}, {8 * rnd.randint(1, 60)})" for name, label in places]
    items += [entry.text() for entry in entries]
    return text + ("\nlayout {\n" + "".join(f"    {item}\n" for item in items) + "}\n" if items else "")


# The commands for a program


def name_of(entity, program):
    """How a command names a node (commands.md 9.2): its label, the name of its line when no other line has it, or its line."""
    if entity.statement.label:
        return "#" + entity.statement.label
    first = first_name(entity)
    alike = sum(first in frame_names(one) for one in program.model.entities)
    return first if first and alike == 1 else f"@{entity.statement.line}"


def first_name(entity):
    return next((name for what, name in entity.statement.targets if what == "name"), None)


def frame_names(entity):
    return [name for what, name in entity.statement.targets if what == "name"]


def movable(frame):
    """The nodes of a frame that `node.reframe` takes: no structure, no `next` (R-6), no line that draws no node (R-4, 5.1)."""
    outputs = {name for name, _ in frame.function.outputs} if frame.parent is None else set()
    found = []
    for entity in frame.entities:
        what, name = entity.statement.targets[0] if entity.statement.targets else ("_", None)
        terminal = (entity.kind == "constant" or isinstance(entity.statement.value, Array)) and (what != "name" or name in outputs)
        if entity.kind in ("node", "constant") and not terminal and all(what != "next" for what, _ in entity.statement.targets):
            found.append(entity)
    return found


def frames_of(program):
    return [program.model.root] + [frame for entity in program.model.entities for frame in entity.regions]


class Command:
    """A command, and what the judge must know of it: the nodes that move, their new frame, and the place of the first."""

    def __init__(self, params, nodes, to):
        self.params, self.nodes, self.to = params, nodes, to
        self.at, self.through = params.get("at"), params.get("through", {})
        self.tags = [node.statement.tag for node in nodes]


def command_of(params, program):
    """The command of parameters written by hand; its names are those of commands.md 9.2, each of one node."""

    def find(name):
        found = [one for one in program.model.entities if name_of(one, program) == name or f"@{one.statement.line}" == name]
        if len(found) != 1:
            raise ValueError(f"{len(found)} nodes are named {name}")
        return found[0]

    to = program.model.root
    if "inside" in params:
        owner = find(params["inside"])
        places = [region.text for region in owner.statement.value.regions]
        to = owner.regions[places.index(params["arm"]) if "arm" in params else 0]
    return Command(params, [find(name) for name in params["nodes"]], to)


def binds(node, names):
    return any(name in names for name in frame_names(node))


def together(read_):
    """Whether a wire joins two nodes that one command can move."""
    owner, maker = read_.owner, read_.bound[1]
    return read_.bound[0] == "line" and owner is not None and owner.frame is maker.frame and {owner.kind, maker.kind} <= {"node", "constant"}


def interests(program):
    """The nodes that matter here, by why: what the choice of a command weighs, and the table of the coverage counts."""
    entities, frames = program.model.entities, frames_of(program)
    inputs = {name for name, _, element, _ in program.function.inputs if not element}
    outputs = {name for name, _ in program.function.outputs}
    heard = {id(one.bound[1]) for one in all_reads(program) if one.source and one.bound[0] == "line"}
    ordered = {id(one) for read_ in all_reads(program) if read_.order for one in (read_.owner, read_.bound[1])}
    joined = {id(one) for read_ in all_reads(program) if together(read_) for one in (read_.owner, read_.bound[1])}
    found = {
        "a node moved is joined to another of its frame": lambda node, frame: id(node) in joined,
        "a node moved has the name of a node of another body": lambda node, frame: any(
            one.frame is not frame and first_name(one) == first_name(node) is not None for one in entities
        ),
        "a value moved hides an input or an outer value": lambda node, frame: frame.parent is not None
        and binds(node, inputs | {name for around in list(frame.around())[1:] for name in around.names}),
        "a node moved is named like an output, in an arm or a loop": lambda node, frame: frame.parent is not None and binds(node, outputs),
        "a node moved gives an output of the function": lambda node, frame: frame.parent is None and binds(node, outputs),
        "a node moved has a label": lambda node, frame: node.statement.label is not None,
        "a notifier moved that an `events` waits on": lambda node, frame: id(node) in heard,
        "an `after:` of a node moved, or to one": lambda node, frame: id(node) in ordered,
    }
    return {why: [(frame, node) for frame in frames for node in movable(frame) if test(node, frame)] for why, test in found.items()}


def commands(program, seed, index, count):
    """Up to `count` commands for a program, each with its own nodes or its own frame."""
    rnd = random.Random(f"{seed}:{index}:commands")
    frames = frames_of(program)
    sources = [frame for frame in frames if movable(frame)]
    if len(frames) < 2 or not sources:
        return []
    marked = [nodes for nodes in interests(program).values() if nodes]
    found, seen = [], set()
    for _ in range(4 * count):
        if len(found) == count:
            break
        if marked and rnd.random() < 0.7:
            frame, node = rnd.choice(rnd.choice(marked))
            others = [one for one in movable(frame) if one is not node]
            nodes = [node, *rnd.sample(others, min(len(others), rnd.choice([0, 0, 1, 1, 2])))]
        else:
            frame = rnd.choice(sources)
            nodes = rnd.sample(movable(frame), min(len(movable(frame)), rnd.choice([1, 1, 2, 2, 3])))
        # The nodes that a wire joins to the first often go with it: the routes between two nodes moved are few otherwise.
        if rnd.random() < 0.7:
            joined = [one.owner for one in all_reads(program) if one.bound[1] is nodes[0] and one.owner in movable(frame)]
            joined += [one.bound[1] for one in all_reads(program) if one.owner is nodes[0] and one.bound[1] in movable(frame)]
            nodes += [one for one in joined[:2] if one not in nodes]
        nodes = list({id(node): node for node in nodes}.values())
        others = [one for one in frames if one is not frame]
        to = rnd.choice(others)
        # A move that would close a cycle says little: another frame is tried first, most of the time.
        for _ in range(4):
            if rnd.random() < 0.8 and Moves(program, nodes, to).cycle():
                to = rnd.choice(others)
        key = (frozenset(id(node) for node in nodes), id(to))
        if key in seen:
            continue
        seen.add(key)
        params = {"file": "p.lcf", "nodes": [name_of(node, program) for node in nodes]}
        if to.owner is not None:
            params["inside"] = name_of(to.owner, program)
            if to.owner.statement.value.kind in ARMS:
                params["arm"] = to.owner.statement.value.regions[to.place].text
        if rnd.random() < 0.6:
            params["at"] = [8 * rnd.randint(1, 60), 8 * rnd.randint(1, 60)]
        leaves = leaving(program, nodes, to)
        if leaves and rnd.random() < 0.95:
            words = ["last", "last", "last", "carry", "collect"]
            params["through"] = {
                name: rnd.choice(words) if rnd.random() < 0.8 else [rnd.choice(words) for _ in range(n)] for name, n in sorted(leaves.items())
            }
        found.append(Command(params, nodes, to))
    return found


def namesakes_entered(wires, moved, entered):
    """Whether a node moved takes the value of an entry without an input into a structure that has the name of the reader of that entry, which
    then fits two wires (spec 11): the input of that reader settles which, unless it has the name of the value too, or has no name."""
    found = set()
    for entry in wires.function.wires:
        ends = wires.designated(entry)
        if entry.terminal is not None or isinstance(ends, str):
            continue
        key = next(iter(ends))
        start, end = key[:2]
        if end[1] in moved or not any((start, ("node", tag)) in wires.between for tag in moved):
            continue
        for line in (wires.line(frame.owner) for frame in entered):
            if line != end[1] and wires.designators.get(line) == entry.end and (start, ("node", line)) not in wires.between:
                wire = wires.found[key]
                if wire.input[0] in ("place", "unnamed"):
                    why = "has no name: the entry names it still"
                else:
                    why = "has the name of the value" if wires.terminal(wire) == ("name", wires.names[start]) else "settles it"
                found.add(f"into a namesake of the reader of an entry; the input of the reader {why}")
    return found


def marks(program, wires, chosen):
    """What a command tries of what matters here, for the table of the coverage."""
    moved = {id(node) for node in chosen.nodes}
    found = {why for why, nodes in interests(program).items() if any(id(node) in moved for _, node in nodes)}
    home, to = list(chosen.nodes[0].frame.around()), list(chosen.to.around())
    left = [frame for frame in home if all(frame is not one for one in to)]
    entered = [frame for frame in to if all(frame is not one for one in home)]
    for frames, way in ((left, "out of"), (entered, "into")):
        for frame in frames:
            found.add(f"{way} {'an arm' if frame.owner.statement.value.kind in ARMS else 'a loop'}")
    if left and entered and left[-1].owner is entered[-1].owner:
        found.add("between two arms of one structure")
    found.add("`at` is given" if chosen.at else "`at` is not given")
    if chosen.through:
        found.add("`through` is given")
    if len(chosen.nodes) > 1:
        found.add("several nodes")
    entries = wires.function.wires
    found |= namesakes_entered(wires, chosen.tags, entered)
    inputs = {name for name, _, _, _ in program.function.inputs}
    for test, why in (
        (lambda one: one.terminal is not None, "an entry with a terminal"),
        (lambda one: one.terminal is None, "an entry without a terminal"),
        (lambda one: one.start[1], "an entry from a label"),
        (lambda one: not one.start[1] and one.start[0] in inputs and wires.starts[one.start] == {("input", one.start[0])}, "an entry from an input"),
        (lambda one: len(wires.starts[one.start]) > 1, "an entry whose value has the name of another value"),
        (lambda one: len(wires.nodes.get(one.end, ())) > 1, "an entry to a node that has the name of another node"),
    ):
        if any(test(one) for one in entries):
            found.add(why)
    return found
