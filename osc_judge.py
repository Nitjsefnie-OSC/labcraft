"""What each place of a function that reads a name really reads, before and after a command, by the rules of `docs/`:

- R-2 (spec 14.7): a name that is an input and an output reads the input, and its line gives the output;
- R-3 (spec 14.7): a carry, an `in` clause, a pattern or a line of a body hides an outer name in that body; a clause reads outside the loop;
- R-23 and 6.5: the source of an arm of `events` is a panel element or an element parameter first, else a value that its frame sees;
- R-17: an `after:` sees a label of its own body or of a body around it;
- 5.1 (a name given to a value makes no node), 5.2 (a cycle), 6.1 to 6.3 (what a structure gives);
- commands.md 6.7 (`node.reframe`), 9.6 (`structure.surround`) and 9.8 (`function.extract`): what crosses an edge.

A node keeps its literals when a command moves it, so a node is known after a command by what it calls and its literals, a structure by
its kind, its patterns and its literals. An origin names the node, the structure or the input that makes a value, never its name.
"""

import itertools
from collections import Counter, defaultdict

from osc_lang import Array, Call, Hole, Lit, Make, Path, Structure, show


class NotJudged(Exception):
    """The nodes before and after cannot be told apart, or a form that this resolver does not follow."""


class Unsound(NotJudged):
    """A text that breaks a rule that every program keeps: after a command, the command is at fault."""


ARMS = ("match", "handle", "events")
MAX_TRIALS = 720
# The outputs of type `error` of the functions that the probe calls (spec, appendix A).
ERROR_OUTPUTS = {
    "time.wait": (0,), "errors.raise_if": (0,), "errors.merge": (0,), "errors.clear": (0,), "errors.make": (0,),
    "notifier.send": (0,), "notifier.wait": (1,), "array.get": (1,), "array.set": (1,),
}  # fmt: skip
TAKES_ELEMENT = ("ui.get", "ui.set")


class Entity:
    """A line that makes something: `node` (a call, a construction, an array of wires), `structure`, `constant` or `alias`."""

    __slots__ = ("statement", "kind", "frame", "regions", "inlined", "number")

    def __init__(self, statement, kind, frame):
        self.statement, self.kind, self.frame = statement, kind, frame
        self.regions, self.inlined, self.number = [], None, None


class Frame:
    """The body of the function, of an arm or of a loop, with the names that it binds."""

    __slots__ = ("owner", "place", "body", "names", "labels", "nexts", "parent", "entities", "function", "gathered", "until")

    def __init__(self, owner, place, body, parent, function):
        self.owner, self.place, self.body, self.parent, self.function = owner, place, body, parent, function
        self.names, self.labels, self.nexts = {}, {}, {}
        self.entities, self.gathered, self.until = [], [], None

    def around(self):
        frame = self
        while frame is not None:
            yield frame
            frame = frame.parent


class Model:
    """The frames of a function, and of the functions that were extracted from it, each in the place of its call."""

    def __init__(self, function, extracted=None):
        self.function, self.extracted = function, extracted or {}
        self.entities = []
        self.root = self.frame(None, 0, function.body, None, function)

    def frame(self, owner, place, body, parent, function):
        frame = Frame(owner, place, body, parent, function)
        for statement in body.lines:
            if statement.kind in ("collect", "last"):
                frame.gathered.append(statement)
                continue
            if statement.kind == "until":
                frame.until = statement
                continue
            entity = Entity(statement, self.kind_of(statement.value), frame)
            frame.entities.append(entity)
            self.entities.append(entity)
            if statement.label:
                frame.labels[statement.label] = entity
            for index, (what, name) in enumerate(statement.targets):
                if what == "name":
                    if name in frame.names:
                        raise Unsound(f"`{name}` is defined twice in a body")
                    frame.names[name] = ("line", entity, index)
                elif what == "next":
                    if name in frame.nexts:
                        raise Unsound(f"two `next {name}`")
                    frame.nexts[name] = ("line", entity, index)
        for entity in frame.entities:
            value = entity.statement.value
            if entity.kind == "structure":
                self.regions(entity, value, function)
            elif isinstance(value, Call) and value.path in self.extracted:
                called = self.extracted[value.path]
                entity.inlined = self.frame(entity, 0, called.body, None, called)
        return frame

    def regions(self, entity, value, function):
        for index, region in enumerate(value.regions):
            inner = self.frame(entity, index, region.body, entity.frame, function)
            entity.regions.append(inner)
            bound = [("pattern", name) for name in region.binds]
            bound += [("clause", name) for name, _, _ in value.clauses] + [("carry", name) for name, _, _ in value.carries]
            count = Counter()
            for what, name in bound:
                if name in inner.names:
                    raise Unsound(f"`{name}` is defined twice in a body")
                inner.names[name] = (what, entity, (index, count[what]))
                count[what] += 1

    @staticmethod
    def kind_of(value):
        if isinstance(value, Structure):
            return "structure"
        if isinstance(value, (Call, Make)):
            return "node"
        if isinstance(value, Array) and not all_literal(value):
            return "node"
        if isinstance(value, Path):
            return "alias"
        return "constant"


def all_literal(value):
    return isinstance(value, Lit) or (isinstance(value, Array) and all(all_literal(item) for item in value.items))


def inside(entity):
    """The entity and all that it holds."""
    yield entity
    for frame in entity.regions:
        for held in frame.entities:
            yield from inside(held)


def gives(structure):
    """How many outputs a structure has, its carries and its `collect` and `last` lines first."""
    if structure.kind in ARMS:
        counts = {len(region.body.gives or ()) for region in structure.regions}
        if len(counts) > 1:
            raise Unsound("arms that yield different numbers of values")
        return (0, counts.pop() if counts else 0)
    return (len(structure.carries), sum(line.kind in ("collect", "last") for line in structure.regions[0].body.lines))


# Which node after is which node before


def literals(value, place=""):
    if isinstance(value, Lit):
        return [(place, value.text)]
    if isinstance(value, Array):
        return [found for index, item in enumerate(value.items) for found in literals(item, f"{place}[{index}]")]
    if isinstance(value, Path) and len(value.names) > 1 and value.names[0][0].isupper():
        return [(place, show(value))]
    return []


def node_mark(entity, labels):
    value, label = entity.statement.value, entity.statement.label
    label = label if label in labels else None
    if isinstance(value, Call):
        given = [(name if name else index, operand) for index, (name, operand) in enumerate(value.args)]
        # The name of an element is written in the call, as a literal is (R-1).
        element = show(value.args[0][1]) if value.path in TAKES_ELEMENT and value.args else ""
        found = [mark for name, operand in given for mark in literals(operand, str(name))]
        return ("call", value.path, value.types, element, tuple(found), label)
    if isinstance(value, Make):
        return ("make", value.path, tuple(mark for name, operand in value.fields for mark in literals(operand, name)), label)
    return ("array", tuple(literals(value)), len(value.items), label)


def structure_marks(entity):
    """The literals of a structure, which a command only adds to: its header, its `next`, what it gives."""
    value, found = entity.statement.value, Counter()
    for _, low, high in value.clauses:
        found.update(("clause", text) for _, text in literals(low) + (literals(high) if high else []))
    found.update(("carry", index, text) for index, (_, _, start) in enumerate(value.carries) for _, text in literals(start))
    for place, region in enumerate(value.regions):
        if region.duration:
            found.update(("timeout", text) for _, text in literals(region.duration))
        for index, operand in enumerate(region.body.gives or ()):
            found.update((place, index, text) for _, text in literals(operand))
    return found


def structures_match(old, new, labels):
    one, two = old.statement, new.statement
    if one.value.kind != two.value.kind or one.value.options != two.value.options:
        return False
    if (one.label if one.label in labels else None) != (two.label if two.label in labels else None):
        return False
    if one.value.kind in ARMS and [region.pattern for region in one.value.regions] != [region.pattern for region in two.value.regions]:
        return False
    if len(one.value.clauses) != len(two.value.clauses) or any(had > has for had, has in zip(gives(one.value), gives(two.value))):
        return False
    return not structure_marks(old) - structure_marks(new)


class Lost(Exception):
    """A node of the program before is missing after, or is there twice."""


def assignments(before, after, old_labels):
    """The ways to say which node after is which node before; one, but for nodes alike."""
    groups = defaultdict(lambda: ([], []))
    for side, model in enumerate((before, after)):
        for entity in model.entities:
            if entity.kind == "node" and entity.inlined is None:
                groups[node_mark(entity, old_labels)][side].append(entity)
    choices = []
    for mark, (old, new) in groups.items():
        if len(old) != len(new):
            raise Lost(f"{len(old)} before and {len(new)} after of {describe_mark(mark)}")
        choices.append([list(zip(old, order)) for order in limited(itertools.permutations(new))])
    olds = [entity for entity in before.entities if entity.kind == "structure"]
    news = [entity for entity in after.entities if entity.kind == "structure"]
    candidates = {id(old): [new for new in news if structures_match(old, new, old_labels)] for old in olds}
    found = []

    def place(index, chosen):
        if len(found) > MAX_TRIALS:
            raise NotJudged("too many structures alike")
        if index == len(olds):
            found.append(list(chosen))
            return
        for new in candidates[id(olds[index])]:
            if all(new is not taken for _, taken in chosen):
                chosen.append((olds[index], new))
                place(index + 1, chosen)
                chosen.pop()

    place(0, [])
    if not found:
        raise Lost("a structure of the program before is not found after")
    choices.append(found)
    total = 1
    for choice in choices:
        total *= len(choice)
    if total > MAX_TRIALS:
        raise NotJudged("too many nodes alike")
    for picked in itertools.product(*choices):
        yield [pair for group in picked for pair in group]


def limited(orders):
    found = list(itertools.islice(orders, MAX_TRIALS + 1))
    if len(found) > MAX_TRIALS:
        raise NotJudged("too many nodes alike")
    return found


def describe_mark(mark):
    return f"`{mark[1]}` {mark[2:]}" if mark[0] == "call" else str(mark)


# What a place reads


class Reads:
    """The origin of each value of a model. `old` gives, for the structures that were there before, their number of outputs then."""

    def __init__(self, model, numbers, old, moved, entered):
        self.model, self.numbers, self.old, self.moved, self.entered = model, numbers, old, moved, entered
        self.memo = {}

    def number(self, entity):
        return self.numbers.get(id(entity))

    def lookup(self, name, frame):
        """R-3, and R-2 in the body of a function."""
        for around in frame.around():
            if around.parent is None and any(name == given and not element for given, _, element, _ in around.function.inputs):
                return ("input", around, name)
            if name in around.names:
                return around.names[name]
        return None

    def element(self, name, frame):
        function = [around for around in frame.around()][-1].function
        return name in function.elements or any(name == given and element for given, _, element, _ in function.inputs)

    def of(self, operand, frame):
        if isinstance(operand, Lit) or (isinstance(operand, Array) and all_literal(operand)):
            return ("literal", show(operand))
        if isinstance(operand, Hole):
            return ("hole",)
        if isinstance(operand, Array):
            return ("array", tuple(self.of(item, frame) for item in operand.items))
        bound = self.lookup(operand.names[0], frame)
        if bound is None:
            return ("word", show(operand))
        origin = self.bound(bound)
        return ("field", origin, ".".join(operand.names[1:])) if len(operand.names) > 1 else origin

    def source(self, name, frame):
        """R-23."""
        if self.element(name, frame):
            return ("element", name)
        return self.of(Path([name]), frame)

    def bound(self, bound):
        key = (bound[0], id(bound[1]), bound[2])
        if key not in self.memo:
            self.memo[key] = ("cycle",)
            self.memo[key] = self.trace(*bound)
        return self.memo[key]

    def trace(self, what, entity, index):
        if what == "input":
            return self.given(entity, index)
        if what == "line":
            if entity.kind in ("alias", "constant"):
                return self.of(entity.statement.value, entity.frame)
            if entity.kind == "structure":
                return self.structure(entity, index)
            if entity.inlined is not None:
                return self.output(entity, index)
            return ("made", self.number(entity), index)
        region, position = index
        number, value = self.number(entity), entity.statement.value
        if what == "carry" and (number is None or position >= self.old[number][0]):
            return self.of(value.carries[position][2], entity.frame)
        return (what, number, region, position)

    def given(self, frame, name):
        """An input: of the function, or of an extracted one, which reads what its call gives it."""
        if frame.owner is None:
            return ("input", name)
        inputs = [given for given in frame.function.inputs]
        position = next(index for index, given in enumerate(inputs) if given[0] == name)
        for index, (named, operand) in enumerate(frame.owner.statement.value.args):
            if named == name or (named is None and index == position):
                return self.of(operand, frame.owner.frame)
        default = inputs[position][3]
        return self.of(default, frame) if default is not None else ("nothing",)

    def output(self, entity, index):
        frame = entity.inlined
        if index >= len(frame.function.outputs):
            return ("nothing",)
        bound = frame.names.get(frame.function.outputs[index][0])
        return self.bound(bound) if bound else ("nothing",)

    def next_of(self, entity, position):
        frame = entity.regions[0]
        bound = frame.nexts.get(entity.statement.value.carries[position][0])
        return self.bound(bound) if bound else ("nothing",)

    def structure(self, entity, index):
        value, number = entity.statement.value, self.number(entity)
        carries, rest = gives(value)
        known = self.old.get(number, (0, 0)) if number is not None else (0, 0)
        if index >= carries + rest:
            return ("nothing",)
        if value.kind not in ARMS:
            if index < carries:
                return ("given", number, "carry", index) if index < known[0] else self.next_of(entity, index)
            place = index - carries
            if place < known[1]:
                return ("given", number, "gathered", place)
            return self.of(entity.regions[0].gathered[place].value, entity.regions[0])
        if index < known[1]:
            return ("given", number, "yield", index)
        return self.arms(entity, index)

    def arms(self, entity, index):
        """A new output of arms (6.7, 9.6): one arm yields the value, the others a hole, or the one error that entered."""
        found = []
        for frame, region in zip(entity.regions, entity.statement.value.regions):
            origin = self.of(region.body.gives[index], frame)
            if origin != ("hole",):
                holds = any(id(held) in self.moved for line in frame.entities for held in inside(line))
                found.append((not holds, frame.place, origin))
        if not found:
            return ("hole",)
        found.sort(key=lambda one: one[:2])
        main, others = found[0][2], [origin for _, _, origin in found[1:]]
        if others and not (len(self.entered) == 1 and all(origin in self.entered for origin in others)):
            return ("either", main, *others)
        return main


def places(reads, model):
    """Each place that reads, by the node or the structure before that holds it: its key gives its origin and its line."""
    found, heads = {}, []

    def add(key, origin, entity, name):
        found[key] = (origin, entity.statement.text.split("\n")[0].strip() if entity else "", name)

    def walk(frame, waits):
        for entity in frame.entities:
            value, number = entity.statement.value, reads.number(entity)
            if isinstance(value, Call):
                order = frozenset(waited(reads, one, frame) for one in value.after)
                if entity.inlined is not None:
                    walk(entity.inlined, waits | order)
                    heads.append(("after", order, frozenset(reads.number(held) for held in held_by(entity.inlined))))
                    continue
                add((number, "after"), (order, waits), entity, "after")
                for index, (name, operand) in enumerate(value.args):
                    if index == 0 and value.path in TAKES_ELEMENT and isinstance(operand, Path):
                        origin = ("element", show(operand)) if reads.element(operand.names[0], frame) else ("word", show(operand))
                    else:
                        origin = reads.of(operand, frame)
                    add((number, "argument", name or index), origin, entity, show(operand))
            elif isinstance(value, Make):
                for name, operand in value.fields:
                    add((number, "argument", name), reads.of(operand, frame), entity, show(operand))
            elif entity.kind == "node":
                for index, operand in enumerate(value.items):
                    add((number, "argument", index), reads.of(operand, frame), entity, show(operand))
            elif entity.kind == "structure":
                structure(entity, value, number, frame, waits)

    def structure(entity, value, number, frame, waits):
        head = {}
        if value.selector is not None:
            head[("selector",)] = (reads.of(value.selector, frame), show(value.selector))
        for index, (_, low, high) in enumerate(value.clauses):
            head[("clause", index, "low")] = (reads.of(low, frame), show(low))
            if high is not None:
                head[("clause", index, "high")] = (reads.of(high, frame), show(high))
        for index, region in enumerate(value.regions):
            if region.source is not None:
                head[("source", index)] = (reads.source(region.source, frame), region.source)
            if region.duration is not None:
                head[("duration", index)] = (reads.of(region.duration, frame), show(region.duration))
        if number is None:
            heads.append(("new", value.kind, {key: origin for key, (origin, _) in head.items()}))
        else:
            for key, (origin, name) in head.items():
                add((number, *key), origin, entity, name)
            carries, rest = reads.old[number]
            for index in range(carries):
                add((number, "carry", index), reads.of(value.carries[index][2], frame), entity, show(value.carries[index][2]))
                add((number, "next", index), reads.next_of(entity, index), entity, "next " + value.carries[index][0])
            for inner, region in zip(entity.regions, value.regions):
                if value.kind in ARMS:
                    for index in range(rest):
                        operand = region.body.gives[index]
                        add((number, "yield", inner.place, index), reads.of(operand, inner), entity, show(operand))
                else:
                    if inner.until:
                        add((number, "until"), reads.of(inner.until.value, inner), entity, show(inner.until.value))
                    for index, line in enumerate(inner.gathered[:rest]):
                        add((number, "gathered", index), (line.kind, reads.of(line.value, inner)), entity, show(line.value))
        for inner in entity.regions:
            walk(inner, waits)

    walk(model.root, frozenset())
    for name, _ in model.function.outputs:
        bound = model.root.names.get(name)
        found[("function", "output", name)] = (reads.bound(bound) if bound else ("nothing",), f"output `{name}`", name)
    return found, heads


def held_by(frame):
    return [held for line in frame.entities for held in inside(line)]


def waited(reads, one, frame):
    """What an `after:` waits for: a value, or a node by its label, which it sees in its own body and those around it (R-17)."""
    what, name = one
    if what == "value":
        return ("value", reads.of(name, frame))
    for around in frame.around():
        if name in around.labels:
            entity = around.labels[name]
            number = reads.number(entity)
            if number is not None:
                return ("node", number)
            held = [entity] if entity.inlined is None else held_by(entity.inlined)
            return ("inside", frozenset(reads.number(one) for line in held for one in inside(line)))
    return ("word", "#" + name)


def same_order(before, after):
    """Each order wire of a node is there still, on the node or on the call that holds it, and no other is."""
    (old, _), (own, call) = before, after

    def meets(one, other):
        return one == other or (other[0] == "inside" and one[0] == "node" and one[1] in other[1])

    return all(any(meets(one, other) for other in own | call) for one in old) and all(any(meets(one, other) for one in old) for other in own)


def is_error(reads, origin):
    """Whether a value of the program before is an `error`, from what makes it."""
    if origin[0] == "input":
        return any(name == origin[1] and kind == "error" for name, kind, _, _ in reads.model.function.inputs)
    by_number = {reads.number(entity): entity for entity in reads.model.entities}
    if origin[0] == "made":
        value = by_number[origin[1]].statement.value
        return isinstance(value, Call) and origin[2] in ERROR_OUTPUTS.get(value.path, ())
    if origin[0] == "pattern":
        return by_number[origin[1]].statement.value.kind == "handle"
    if origin[0] == "carry":
        _, kind, start = by_number[origin[1]].statement.value.carries[origin[3]]
        first = reads.of(start, by_number[origin[1]].frame)
        return kind == "error" or first == ("literal", "none") or (first[0] != "literal" and is_error(reads, first))
    if origin[0] == "given":
        entity = by_number[origin[1]]
        if origin[2] == "carry":
            return is_error(reads, ("carry", origin[1], 0, origin[3]))
        if origin[2] == "gathered":
            line = entity.regions[0].gathered[origin[3]]
            return line.kind == "last" and is_error(reads, reads.of(line.value, entity.regions[0]))
        found = [reads.of(region.body.gives[origin[3]], frame) for frame, region in zip(entity.regions, entity.statement.value.regions)]
        return any(one == ("literal", "none") or (one[0] != "literal" and is_error(reads, one)) for one in found)
    return False


def maker(origin):
    return origin[1] if origin[0] in ("made", "given", "carry", "clause", "pattern") else None


class Program:
    """The program before a command, with its nodes numbered."""

    def __init__(self, function):
        self.function, self.model = function, Model(function)
        self.numbers, self.old = {}, {}
        for number, entity in enumerate(one for one in self.model.entities if one.kind in ("node", "structure")):
            self.numbers[id(entity)] = number
            entity.number = number
            if entity.kind == "structure":
                self.old[number] = gives(entity.statement.value)
        self.reads = Reads(self.model, self.numbers, self.old, set(), set())
        self.places, _ = places(self.reads, self.model)

    def entered(self, nodes):
        """The values of type `error` that the nodes, with what they hold, read from outside them (9.6, "The error chain")."""
        held = {one.number for node in nodes for one in inside(node) if one.number is not None}
        found = set()
        for key, (origin, _, _) in self.places.items():
            if key[0] in held and key[1] != "after":
                origin = origin[1] if key[1] == "gathered" else origin
                if maker(origin) not in held and is_error(self.reads, origin):
                    found.add(origin)
        return found


SLOTS = {
    "argument": "an argument", "after": "an order wire", "selector": "the selector of a structure", "clause": "a clause of a `for`",
    "source": "the source of an `events`", "duration": "the duration of a `timeout`", "carry": "the start of a carry", "next": "a `next`",
    "until": "an `until`", "gathered": "a `collect` or a `last`", "yield": "a `yield`", "output": "an output of the function",
}  # fmt: skip


def compare(program, nodes, head, function, extracted):
    """The places that read another value after the command: (kind, detail), none when each reads what it read.

    `nodes` are the entities that the command moved, `head` what the new structure must read, by `new_head`, or None.
    """
    try:
        return compare_sound(program, nodes, head, Model(function, extracted))
    except Unsound as why:
        return [("a rule of every program is broken", str(why))]


def compare_sound(program, nodes, head, after):
    entered = program.entered(nodes)
    held = {id(one) for node in nodes for one in inside(node)}
    labels = {entity.statement.label for entity in program.model.entities if entity.statement.label}
    try:
        ways = list(assignments(program.model, after, labels))
    except Lost:
        # A command may take the label of a node, for the call of a new function (9.8).
        try:
            ways = list(assignments(program.model, after, set()))
        except Lost as lost:
            return [("a node is lost or there twice", str(lost))]
    best = None
    for pairs in ways:
        numbers = {id(new): old.number for old, new in pairs}
        moved = {id(new) for old, new in pairs if id(old) in held}
        found = differences(program, Reads(after, numbers, program.old, moved, entered), after, head)
        if best is None or len(found) < len(best):
            best = found
        if not best:
            break
    return best


def differences(program, reads, after, head):
    places_after, heads = places(reads, after)
    found = []
    for key, (old, line, name) in program.places.items():
        kind = SLOTS[key[1]]
        if key not in places_after:
            found.append((f"{kind} is not there", f"`{line}`: `{name}` read {tell(program, old)}, and its place is gone"))
            continue
        new, new_line, new_name = places_after[key]
        if key[1] == "after":
            if not same_order(old, new):
                found.append((kind, f"`{line}` waited for {sorted(old[0], key=str)}; `{new_line}` waits for {sorted(new[0] | new[1], key=str)}"))
        elif old != new:
            nothing = " reads nothing" if new[0] in ("hole", "nothing", "word") else ""
            found.append((kind + nothing, f"`{line}`: `{name}` read {tell(program, old)}; `{new_line}`: `{new_name}` reads {tell(program, new)}"))
    for key, (new, line, name) in places_after.items():
        if key not in program.places and new not in (("hole",), ("word", "?")):
            found.append((f"{SLOTS[key[1]]} is new", f"`{line}`: `{name}` reads {tell(program, new)}"))
    new_heads = [one for one in heads if one[0] == "new"]
    if len(new_heads) != (head is not None):
        found.append(("the number of new structures", f"{len(new_heads)} new structures"))
    elif head is not None and new_heads[0][1:] != head:
        found.append(("the head of the new structure", f"it must read {head}, and reads {new_heads[0][1:]}"))
    for what, order, held in heads:
        if what == "after":
            asked = {one for key, (old, _, _) in program.places.items() if key[1] == "after" and key[0] in held for one in old[0]}
            if order - asked:
                found.append(("an order wire is new", f"the call waits for {sorted(order - asked, key=str)}"))
    return found


def tell(program, origin):
    """An origin in words, with the line that makes the value."""
    if not origin or not isinstance(origin[0], str):
        return str(origin)
    if origin[0] in ("collect", "last"):
        return f"{origin[0]} of {tell(program, origin[1])}"
    if origin[0] == "either":
        return "one of " + ", ".join(tell(program, one) for one in origin[1:])
    if origin[0] == "field":
        return f"field `{origin[2]}` of {tell(program, origin[1])}"
    if origin[0] == "array":
        return "an array of " + ", ".join(tell(program, one) for one in origin[1])
    number = maker(origin)
    if number is None:
        names = {"hole": "a hole", "nothing": "nothing", "cycle": "itself", "input": "the input", "literal": "the constant"}
        names |= {"word": "no value: the name", "element": "the element"}
        if origin[0] not in names:
            return f"a {origin[0]} of the new structure"
        return " ".join([names[origin[0]]] + [f"`{part}`" for part in origin[1:]])
    entity = next(entity for entity in program.model.entities if entity.number == number)
    what = {"made": "output", "given": "output", "carry": "carry", "clause": "clause", "pattern": "name of the pattern"}[origin[0]]
    line = entity.statement.text.split("\n")[0].strip()
    return f"{what} {'.'.join(str(part) for part in origin[2:])} of `{line}` (line {entity.statement.line})"


# What a command may refuse


class Read:
    """One name that a line reads, for the order of the lines (5.2): `owner` reads it, from `fixed`, a frame, when it cannot move."""

    __slots__ = ("owner", "fixed", "name", "bound", "order", "source")

    def __init__(self, owner, fixed, name, bound, order=False, source=False):
        self.owner, self.fixed, self.name, self.bound, self.order, self.source = owner, fixed, name, bound, order, source


def names_in(operand):
    if isinstance(operand, Path):
        yield operand.names[0]
    elif isinstance(operand, Array):
        for item in operand.items:
            yield from names_in(item)


def all_reads(program):
    """Each read of a value that something binds: inputs, literals and elements make no line wait."""
    reads, found = program.reads, []

    def add(entity, fixed, operand, frame, order=False):
        for name in names_in(operand):
            bound = reads.lookup(name, frame)
            if bound is not None:
                found.append(Read(entity, fixed, name, bound, order))

    for entity in program.model.entities:
        value, frame = entity.statement.value, entity.frame
        if isinstance(value, Call):
            for index, (_, operand) in enumerate(value.args):
                if not (index == 0 and value.path in TAKES_ELEMENT):
                    add(entity, None, operand, frame)
            for what, one in value.after:
                if what == "value":
                    add(entity, None, one, frame, order=True)
                else:
                    label = next((around.labels[one] for around in frame.around() if one in around.labels), None)
                    if label is not None:
                        found.append(Read(entity, None, "#" + one, ("line", label, None), True))
        elif isinstance(value, Make):
            for _, operand in value.fields:
                add(entity, None, operand, frame)
        elif isinstance(value, Structure):
            if value.selector is not None:
                add(entity, None, value.selector, frame)
            for _, low, high in value.clauses:
                add(entity, None, low, frame)
                if high is not None:
                    add(entity, None, high, frame)
            for _, _, start in value.carries:
                add(entity, None, start, frame)
            for inner, region in zip(entity.regions, value.regions):
                if region.source is not None and not reads.element(region.source, frame):
                    bound = reads.lookup(region.source, frame)
                    if bound is not None:
                        found.append(Read(entity, None, region.source, bound, source=True))
                if region.duration is not None:
                    add(entity, None, region.duration, frame)
                for operand in region.body.gives or ():
                    add(entity, inner, operand, inner)
                for line in inner.gathered + ([inner.until] if inner.until else []):
                    add(entity, inner, line.value, inner)
        else:
            add(entity, None, value, frame)
    # The function itself reads the line that gives each of its outputs.
    root = program.model.root
    found += [Read(None, root, name, root.names[name]) for name, _ in program.function.outputs if name in root.names]
    return found


NEW = "the new structure"


class Moves:
    """The program with some lines in another frame: `to` is a frame of the program, or None for a new structure where they were."""

    def __init__(self, program, nodes, to, head=()):
        self.program, self.nodes, self.to = program, {id(node) for node in nodes}, to
        self.home, self.head = nodes[0].frame, head
        self.reads = all_reads(program)

    def path(self, entity):
        """The lines that hold the entity, from the body of the function down to it: (frame, line)."""
        if id(entity) in self.nodes:
            if self.to is None:
                return self.frame_path(self.home) + [(id(self.home), NEW), (NEW, entity)]
            return self.frame_path(self.to) + [(id(self.to), entity)]
        return self.frame_path(entity.frame) + [(id(entity.frame), entity)]

    def frame_path(self, frame):
        return [] if frame.owner is None else self.path(frame.owner)

    def reader(self, read):
        if read.owner is NEW:
            return self.frame_path(self.home) + [(id(self.home), NEW)]
        if read.fixed is not None:
            return self.frame_path(read.fixed) + [(id(read.fixed), None)]
        return self.path(read.owner)

    def made(self, bound):
        """Where a value is: its line, or the frame that its carry, its clause or its pattern belongs to; None for an input."""
        what, entity, index = bound
        if what == "input":
            return None
        if what == "line":
            return self.path(entity)
        frame = entity.regions[index[0]]
        return self.frame_path(frame) + [(id(frame), None)]

    def everything(self):
        heads = [Read(NEW, None, name, bound) for name, bound in self.head]
        return self.reads + heads

    def cycle(self):
        """A line that waits for itself, straight or through others of its body (5.2), as text, or None."""
        waits = defaultdict(lambda: defaultdict(set))
        for read in self.everything():
            made = self.made(read.bound)
            if made is None:
                continue
            reader = self.reader(read)
            for (frame, line), (its_frame, its_line) in itertools.zip_longest(made, reader, fillvalue=(None, None)):
                if frame != its_frame:
                    # In another arm, or inside what the line itself holds: the structure around would read its own output.
                    return f"`{read.name}`: a structure would read what it gives"
                if line is its_line and line is not None:
                    continue
                if line is not None and its_line is not None:
                    waits[frame][id_of(its_line)].add(id_of(line))
                break
            else:
                return f"`{read.name}`: a line would read what it gives"
        for lines in waits.values():
            if closes(lines):
                return "lines of one body would wait for one another"
        return None

    def crossings(self):
        """(read, the loops that the value would leave from the inside out, whether it leaves a structure, whether it enters one)."""
        for read in self.everything():
            made = self.made(read.bound)
            if made is None:
                continue
            reader = self.reader(read)
            common = 0
            while common < min(len(made), len(reader)) and made[common] == reader[common] and made[common][1] is not None:
                common += 1
            # `made` goes through the line that both bodies share at `common`, then down into it.
            left = [line for _, line in made[common:-1]]
            loops = [line for line in reversed(left) if line is not NEW and line.statement.value.kind in ("for", "loop")]
            entered = [line for _, line in reader[common:-1]]
            yield read, loops, bool(left), bool(entered)


def id_of(line):
    return NEW if line is NEW else id(line)


def closes(waits):
    state = {}
    for start in list(waits):
        if start in state:
            continue
        stack = [(start, iter(waits.get(start, ())))]
        state[start] = 1
        while stack:
            line, rest = stack[-1]
            for other in rest:
                if state.get(other) == 1:
                    return True
                if other not in state:
                    state[other] = 1
                    stack.append((other, iter(waits.get(other, ()))))
                    break
            else:
                state[line] = 2
                stack.pop()
    return False


def hidden(program, nodes, to):
    """R-3 in the new frame of `node.reframe`: a name that a moved node reads and that the frame binds to another value, or a name that a
    moved line binds and that hides what the frame reads."""
    moved = {id(node) for node in nodes}
    # A value that leaves a structure takes another name inside (6.7), so its line hides nothing there.
    renamed = {
        (id(read.bound[1]), read.name) for read, _, leaves, _ in Moves(program, nodes, to).crossings() if leaves and read.bound[0] == "line"
    }
    root = program.model.root
    outputs = {name for name, _ in program.function.outputs}
    inputs = {name for name, _, element, _ in program.function.inputs if not element}
    for what, name in (target for node in nodes for target in node.statement.targets):
        if to is root and what == "name" and name in inputs:
            return f"`{name}` is an input, which a line of the body of the function cannot bind (R-3)"
    for read in all_reads(program):
        name, bound = read.name, read.bound
        if name.startswith("#"):
            continue
        if bound[0] == "line" and id(bound[1]) in moved:
            # A reader that stays inside the new frame reads the line through the frames between the two.
            within = list((read.fixed or read.owner.frame).around())
            if (read.owner is None or id(read.owner) not in moved) and any(around is to for around in within):
                for around in itertools.takewhile(lambda one: one is not to, within):
                    if name in around.names and around.names[name][1] is not bound[1]:
                        return f"`{name}` names another value between the line moved and what reads it"
            continue
        owned = read.owner if read.fixed is None else None
        if owned is not None and id(owned) in moved:
            seen = None
            for around in to.around():
                if around is root and any(name == given and not element for given, _, element, _ in around.function.inputs):
                    seen = ("input", around, name)
                elif name in around.names and not (around.names[name][0] == "line" and id(around.names[name][1]) in moved):
                    seen = around.names[name]
                if seen:
                    break
            if seen is not None and not same_bound(seen, bound):
                return f"`{name}` names another value in the new frame"
        else:
            within = list((read.fixed or read.owner.frame).around())
            if not any(around is to for around in within):
                continue
            place = next(index for index, around in enumerate(within) if around is to)
            if any(around is binder(bound) for around in within[: place + 1]):
                continue
            for node in nodes:
                output = node.frame is root and name in outputs
                if ("name", name) in node.statement.targets and not output and (id(node), name) not in renamed:
                    return f"a line moved binds `{name}`, which the new frame reads from outside"
    return None


def binder(bound):
    what, entity, index = bound
    if what == "input":
        return entity
    return entity.frame if what == "line" else entity.regions[index[0]]


def same_bound(one, other):
    return one[0] == other[0] and one[1] is other[1] and one[2] == other[2]


def judge_refusal(code, program, nodes, to, head, through, extract=False):
    """`right`, `false` or `unclear`, and why, for a refusal `wire.cycle` or `wire.out_of_scope`.

    `to` is the new frame of `node.reframe`, None for the other commands; `head` the names that the new structure reads, with what binds them.
    """
    moves = Moves(program, nodes, to, head)
    if code == "wire.cycle":
        cycle = moves.cycle()
        return ("right", cycle) if cycle else ("false", "no line of the text after would wait for itself")
    entering = None
    for read, loops, leaves, enters in moves.crossings():
        if read.order and leaves:
            if to is not None or (read.name.startswith("#") and not extract):
                return "right", f"the order wire `{read.name}` would leave a structure (R-17)"
            entering = f"the order wire `{read.name}` would leave the nodes: commands.md 9.6 and 9.8 do not refuse it"
        if read.order and enters and (id(read.owner) in moves.nodes) and to is not None:
            entering = f"the order wire `{read.name}` would enter a structure: R-17 lets it, commands.md 6.7 refuses it"
        if loops and to is not None and read.name not in through:
            return "right", f"`{read.name}` would leave a loop, and `through` does not name it"
    if to is not None:
        why = hidden(program, nodes, to)
        if why:
            return "right", why
    if entering:
        return "unclear", entering
    return "false", "each name reads its value in the new frame"


def leaving(program, nodes, to):
    """For `through` of `node.reframe`: each value that would leave loops, by its name, with how many."""
    found = {}
    for read, loops, _, _ in Moves(program, nodes, to).crossings():
        if loops and not read.order:
            found[read.name] = max(len(loops), found.get(read.name, 0))
    return found
