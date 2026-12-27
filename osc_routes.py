"""The wires of a function, what each `wire` entry of `layout` designates, and what a `node.reframe` owes to each entry.

All of it is read from `docs/`, never from what a build answers:

- spec 11: an entry designates a wire by a name of its value and by the node it goes to; a wire that enters a structure has one entry per
  frame, up to the notch outside and from it inside; `x = y` gives the wire of `y` a second name; from inside, a wire to `next`, `until`,
  `collect`, `last` or `yield` ends at the structure; without a terminal, an entry of several wires is that of the input without a name;
- R-2, R-3 and 5.1, by the resolver of `osc_judge`;
- commands.md 6.7, `node.reframe`: "A wire between two of the nodes keeps its route; the route of a wire that now crosses an edge goes"; `at`
  places the first node, "and the others as far"; a value that leaves a structure takes a suffix inside, "its readers there following";
- commands.md 9.1 and notation 2.5: "the first point of a branch that lay on a wire of its value keeps its distance from the start of that
  segment, or goes when the trunk no longer has it", so the first point of an entry can move, or go, in a command that moves neither end;
- commands.md 9.1: an entry names the wire that it named "by its input when it must", and goes when "no entry can name that wire any more";
- spec 11 and notation 5: the selector, the duration of a `timeout` and the terminal of a notifier serve as the notch of their value.

A line is known after the command by its tag (`osc_lang`), and an entry by its shape: the vector between its last two points, which no
other entry of the program has, and which neither a shift nor a junction changes.
"""

from collections import Counter, defaultdict

from osc_judge import ARMS, Model, NotJudged, Reads, Unsound, differences, gives
from osc_lang import Array, Call, Entry, Hole, Make, Path

# The parameters of the functions that the programs call (spec, appendix A), in order; `...` marks the variadic one.
PARAMETERS = {
    "core.abs": ["x"], "core.neg": ["x"], "core.not": ["a"], "core.add": ["a", "b"], "core.mul": ["a", "b"], "core.max": ["a", "b"],
    "core.lt": ["a", "b"], "core.and": ["a", "b"], "array.len": ["array"], "array.push": ["array", "item"],
    "array.get": ["array", "index", "err"], "time.wait": ["duration", "err"], "errors.raise_if": ["condition", "category", "message", "err"],
    "errors.merge": ["errs..."], "errors.clear": ["e"], "notifier.new": ["initial"], "notifier.send": ["notifier", "value", "err"],
    "notifier.latest": ["notifier"], "ui.get": ["element"],
}  # fmt: skip


def lines_of(model):
    """The lines of a model by their tag."""
    found = {}
    for entity in model.entities:
        tag = entity.statement.tag
        if tag is not None:
            if tag in found:
                raise Unsound(f"the line `{entity.statement.text.splitlines()[0]}` is there twice")
            found[tag] = entity
    return found


class Wire:
    """`start` is the key of a value or of a label, `end` ("node", line), ("inside", line) or ("output", name), `frame` the body it is drawn in."""

    __slots__ = ("start", "end", "input", "frame")

    def __init__(self, start, end, given, frame):
        self.start, self.end, self.input, self.frame = start, end, given, frame

    def key(self):
        """The wire whatever the names: that of a notifier or of a value from outside can change (6.7)."""
        given = self.input[:1] if self.input[0] in ("source", "crossing") else self.input
        return (self.start, self.end, given, self.frame)


class Wires:
    def __init__(self, function, model=None):
        self.function, self.model = function, model or Model(function)
        self.lines = lines_of(self.model)
        self.reads = Reads(self.model, {}, {}, set(), set())
        self.outputs = {name for name, _ in function.outputs}
        self.homes, self.names, self.second = {}, {}, {}
        self.designators, self.nodes = {}, defaultdict(list)
        self.found, raw = {}, []
        for name, _, element, _ in function.inputs:
            if not element:
                self.name(("input", name), name, self.model.root)
        for frame in [self.model.root, *(inner for entity in self.model.entities for inner in entity.regions)]:
            for name, bound in frame.names.items():
                self.name(self.value(bound), name, frame)
        for entity in self.model.entities:
            if entity.statement.label:
                self.name(("label", self.line(entity)), entity.statement.label, entity.frame)
            named = self.designator(entity)
            if named:
                self.designators[self.line(entity)] = named
                self.nodes[named].append(entity)
            value = entity.statement.value
            if entity.kind == "alias" and entity.statement.targets[0][0] == "name":
                bound = self.reads.lookup(value.names[0], entity.frame)
                if bound is None or len(value.names) > 1:
                    raise NotJudged(f"`{entity.statement.text}`: a field or a variant that a line names")
                self.second[self.value(bound_of_line(entity))] = self.value(bound)
        for frame in [self.model.root, *(inner for entity in self.model.entities for inner in entity.regions)]:
            self.body(frame, raw)
        # How many times a value goes to the `until`, the `collect`, the `last` or the `yield` of one structure, in one body.
        self.times = Counter()
        for wire in raw:
            wire.start = self.root(wire.start)
            if wire.input[0] == "crossing":
                wire.input = ("crossing", self.root(wire.input[1]))
            self.found.setdefault(wire.key(), wire)
            if wire.end[0] == "inside" and wire.input[0] == "unnamed":
                self.times[wire.key()] += 1
        self.starts = defaultdict(set)
        for key, name in self.names.items():
            self.starts[(name, key[0] == "label")].add(self.root(key))
        self.between = defaultdict(list)
        for wire in self.found.values():
            self.between[wire.start, wire.end].append(wire)

    # Names

    def name(self, key, name, frame):
        self.names[key], self.homes[key] = name, frame

    @staticmethod
    def line(entity):
        tag = entity.statement.tag
        if tag is not None:
            return tag
        # A command writes such lines: the `next` of a carry that `through` adds. No entry before names them.
        if entity.kind == "alias" and entity.statement.targets[0][0] == "next":
            return ("new", entity.statement.line)
        raise NotJudged(f"the line `{entity.statement.text.splitlines()[0]}` has lost its tag, or is new")

    def value(self, bound):
        """The key of a value: the line that gives it and its place there, by the kind of the output, which an output added does not move."""
        what, entity, index = bound
        if what == "input":
            return ("input", index)
        if what != "line":
            return ("head", self.line(entity), what, *index)
        if entity.kind != "structure":
            return ("out", self.line(entity), "made", index)
        if entity.statement.value.kind in ARMS:
            return ("out", self.line(entity), "yield", index)
        carries = gives(entity.statement.value)[0]
        return ("out", self.line(entity), "carry", index) if index < carries else ("out", self.line(entity), "gathered", index - carries)

    def root(self, key):
        seen = set()
        while key in self.second and key not in seen:
            seen.add(key)
            key = self.second[key]
        return key

    def goes_out(self, entity, name):
        return entity.frame is self.model.root and name in self.outputs

    def designator(self, entity):
        """How `layout` names the node of a line (spec 11), or None: a second name, and a constant or an array that goes to an output (R-4)."""
        value, targets = entity.statement.value, entity.statement.targets
        first = next((name for what, name in targets if what == "name"), None)
        if entity.kind == "alias":
            return None
        if entity.kind == "constant" or isinstance(value, Array):
            if first is None or self.goes_out(entity, first):
                return None
        if entity.statement.label:
            return (entity.statement.label, True)
        return (first, False) if first else None

    # Wires

    def body(self, frame, raw):
        owner = self.line(frame.owner) if frame.owner else None
        place = (owner, frame.place) if frame.owner else None
        inside = ("inside", owner)

        def cross(start, home, given, at):
            while at is not home:
                if at.owner is None:
                    raise NotJudged("a value read out of the body that binds it")
                raw.append(Wire(start, ("node", self.line(at.owner)), given, self.place(at.parent)))
                at = at.parent

        def wire(start, end, given):
            raw.append(Wire(start, end, given, place))
            # The input of a structure is a name, and a label has none to give it.
            cross(start, self.homes[start], ("crossing", start) if start[0] != "label" else ("unnamed",), frame)

        def read(operand, end, given):
            if isinstance(operand, Path):
                bound = self.reads.lookup(operand.names[0], frame)
                if bound:
                    wire(self.value(bound), end, given)
            elif isinstance(operand, Array):
                for item in operand.items:
                    read(item, end, given)

        def call(value, end):
            known = PARAMETERS.get(value.path)
            variant = value.path[0].isupper()
            if known is None and not variant:
                raise NotJudged(f"`{value.path}` is not a function whose parameters the probe knows")
            for index, (name, operand) in enumerate(value.args):
                if variant:
                    given = ("place", index)
                elif name:
                    given = ("named", name)
                elif known[-1].endswith("...") and index >= len(known) - 1:
                    given = ("value", known[-1][:-3], index - len(known) + 1)
                else:
                    given = ("named", known[index])
                if value.path != "ui.get":
                    read(operand, end, given)
            for what, one in value.after:
                if what == "value":
                    read(one, end, ("after",))
                    continue
                label = next((around.labels[one] for around in frame.around() if one in around.labels), None)
                if label is None:
                    raise NotJudged(f"`#{one}` is not a label that the line sees")
                wire(("label", self.line(label)), end, ("after",))

        for entity in frame.entities:
            value, line = entity.statement.value, self.line(entity)
            node = ("node", line)
            if entity.kind in ("alias", "constant") or (isinstance(value, Array) and entity.kind == "node"):
                what, name = entity.statement.targets[0]
                if what == "next":
                    read(value, inside, ("named", name))
                elif what == "name" and entity.kind == "alias" and not self.goes_out(entity, name):
                    source = self.value(self.reads.lookup(value.names[0], frame))
                    cross(source, self.homes[source], ("crossing", source), frame)
                elif what == "name" and isinstance(value, Array):
                    end = ("output", name) if self.goes_out(entity, name) else node
                    for index, item in enumerate(value.items):
                        read(item, end, ("place", index))
                elif what == "name" and self.goes_out(entity, name):
                    read(value, ("output", name), ("unnamed",))
                continue
            for index, (what, name) in enumerate(entity.statement.targets):
                if what == "name" and self.goes_out(entity, name):
                    wire(self.value(("line", entity, index)), ("output", name), ("unnamed",))
                elif what == "next" and entity.statement.label:
                    wire(("label", line), inside, ("named", name))
            if isinstance(value, Call):
                call(value, node)
            elif isinstance(value, Make):
                for name, operand in value.fields:
                    read(operand, node, ("named", name))
            else:
                if value.selector is not None:
                    read(value.selector, node, ("place", 0))
                for region in value.regions:
                    if region.source is not None and not self.reads.element(region.source, frame):
                        read(Path([region.source]), node, ("source", region.source))
                    if region.duration is not None:
                        read(region.duration, node, ("unnamed",))
                for name, low, high in value.clauses:
                    read(low, node, ("named", name))
                    if high is not None:
                        read(high, node, ("named", name))
                for name, _, start in value.carries:
                    read(start, node, ("named", name))
        if frame.owner:
            held = frame.owner.statement.value.regions[frame.place].body.gives or ()
            for operand in [*held, *(line.value for line in frame.gathered), *([frame.until.value] if frame.until else [])]:
                read(operand, inside, ("unnamed",))

    def place(self, frame):
        return (self.line(frame.owner), frame.place) if frame.owner else None

    # Entries

    def ends(self, named):
        found = []
        for entity in self.nodes.get(named, ()):
            found.append(("node", self.line(entity)))
            if entity.kind == "structure":
                found.append(("inside", self.line(entity)))
        if not named[1] and named[0] in self.outputs:
            found.append(("output", named[0]))
        return found

    def designated(self, entry):
        """The wire that an entry designates, as the keys of the wires that count as one, or why it designates none: `none` or `several`."""
        starts, ends = self.starts.get(entry.start, ()), self.ends(entry.end)
        groups = {}
        for start in starts:
            for end in ends:
                for wire in self.between.get((start, end), ()):
                    if self.fits(wire, entry.terminal):
                        # A value that reaches one node by several inputs without a name counts as one wire.
                        given = wire.input
                        given = ("place",) if given[0] == "place" else given[:2] if given[0] == "value" else given
                        groups.setdefault((start, end, given, wire.frame), []).append(wire)
        if entry.terminal is None and len(groups) > 1:
            unnamed = {key: found for key, found in groups.items() if key[2][0] in ("unnamed", "place")}
            groups = unnamed if len(unnamed) == 1 else groups
        if len(groups) != 1:
            return "several" if groups else "none"
        return frozenset(wire.key() for found in groups.values() for wire in found)

    def fits(self, wire, terminal):
        if terminal is None:
            return True
        what, given = wire.input[0], wire.input[1:]
        if terminal[0] == "place":
            return what == "place" and given[0] == terminal[1]
        if terminal[0] == "value":
            return what == "value" and given == terminal[1:]
        name = terminal[1]
        if what == "after":
            return name == "after"
        if what == "crossing":
            return given[0] in self.starts.get((name, False), ())
        return what in ("named", "source", "value") and given[0] == name

    def terminal(self, wire):
        what, given = wire.input[0], wire.input[1:]
        if what == "after":
            return ("name", "after")
        if what == "crossing":
            return ("name", self.names[given[0]])
        if what == "unnamed":
            return None
        return ("name", given[0]) if what in ("named", "source") else (what, *given)

    def branches(self, wire):
        """Whether another wire of the value is in the body of the wire: one can be the trunk on which the first point of its route lies."""
        return any(one.start == wire.start and one.frame == wire.frame and one is not wire for one in self.found.values())

    def beside_a_namesake(self, wire, name):
        """Whether the wire of another value called `name` is in that body: an input has one beside the output of its name (R-2)."""
        return any(one.start != wire.start and one.start in self.starts[name] and one.frame == wire.frame for one in self.found.values())

    def header(self, wire):
        """The wires by which the value of this one, which has a notch of its own, enters the header of the same structure (spec 11)."""
        return {one.key() for one in self.between[wire.start, wire.end] if one.input[0] in ("place", "unnamed", "source")}

    def waits_and_reads(self, entry, wire):
        """Whether the entry designates the terminal of a notifier and the notch of the same value: one wire outside (notation 5)."""
        fits = [one for start in self.starts.get(entry.start, ()) for end in self.ends(entry.end) for one in self.between[start, end]]
        fits = {one.key() for one in fits if self.fits(one, entry.terminal)}
        return wire.input[0] in ("source", "crossing") and fits == {(*wire.key()[:2], (what,), wire.frame) for what in ("source", "crossing")}

    def entries(self, rnd, share, on_grid):
        """Entries for a share of the wires, each by a name that designates its wire alone, with the terminal or without it.

        `on_grid`: the points are on the grid, so that the first of one often lies on a wire of its value, and is a junction. Without it, no
        other wire goes by the height or the abscissa of a first point.
        """
        names = defaultdict(list)
        for key, name in self.names.items():
            names[self.root(key)].append((name, key[0] == "label"))
        found, taken = [], set()
        firsts = list(zip(rnd.sample(range(1001, 3000, 2), 200), rnd.sample(range(1001, 3000, 2), 200)))
        for wire in sorted(self.found.values(), key=lambda one: str(one.key())):
            if rnd.random() > share or not names[wire.start] or self.times[wire.key()] > 1:
                continue
            end = (wire.end[1], False) if wire.end[0] == "output" else self.designators.get(wire.end[1])
            if end is None:
                continue
            terminals = [None, self.terminal(wire)]
            if rnd.random() < 0.5:
                terminals.reverse()
            for terminal in terminals:
                entry = Entry(rnd.choice(names[wire.start]), end, terminal, ())
                # Two entries for one wire are an error, and so is one that counts the places as one beside one that names a place.
                if self.designated(entry) == {wire.key()} and wire.key() not in taken:
                    taken.add(wire.key())
                    number = len(found)
                    x, y = 8 * rnd.randint(1, 60), 8 * rnd.randint(1, 60)
                    first = (8 * rnd.randint(1, 60), 8 * rnd.randint(1, 60))
                    if not on_grid:
                        first, x, y = firsts[number % 200], 3001 + x, 3001 + y
                    entry.points = (first, (x, y), (x + 8 * (number + 1), y + 16))
                    found.append(entry)
                    break
        return found


def bound_of_line(entity):
    return ("line", entity, 0)


def shape(entry):
    if len(entry.points) < 2:
        return None
    (x, y), (other_x, other_y) = entry.points[-2:]
    return (other_x - x, other_y - y)


def holes(value):
    """The holes of a body, each of which `check` says (`LC2101`)."""
    if isinstance(value, Hole):
        return 1
    if isinstance(value, Array):
        return sum(map(holes, value.items))
    if isinstance(value, Call):
        return sum(holes(operand) for _, operand in value.args)
    if isinstance(value, Make):
        return sum(holes(operand) for _, operand in value.fields)
    return 0


def holes_of(function):
    found = 0
    for frame in frames_of(Model(function)):
        found += sum(holes(line.statement.value) for line in frame.entities)
        found += sum(holes(line.value) for line in frame.gathered) + (holes(frame.until.value) if frame.until else 0)
        for line in frame.entities:
            if line.kind == "structure":
                value = line.statement.value
                heads = [value.selector, *(start for _, _, start in value.carries), *(one for _, *ends in value.clauses for one in ends)]
                heads += [one for region in value.regions for one in (region.duration, *(region.body.gives or ()))]
                found += sum(holes(one) for one in heads if one is not None)
    return found


def frames_of(model):
    return [model.root, *(inner for entity in model.entities for inner in entity.regions)]


# What the command owes to an entry

STAYS, SHIFTS, GOES, FREE, OPEN = (
    "stays: the command moves neither its value nor its reader", "is shifted: its wire joins two nodes moved, and `at` is given",
    "goes: one end of its wire is moved, or its wire is no more", "between two nodes moved without `at`: not judged",
    "by a second name (`x = y`) of a value moved: not judged",
)  # fmt: skip
LOST, SHIFTED, KEPT, ELSEWHERE, RENAMED, LONGER, NAMESAKE, ADDED = (
    "a route is lost", "a route is shifted wrongly", "a route is kept that must go", "a route is left on another wire, or on none",
    "an entry is renamed though its names are not", "an entry names its input without need",
    "the first point of a route follows, or goes with, a wire of another value of its name", "an entry is there that the program had not, or twice",
)  # fmt: skip
WRONG = (LOST, SHIFTED, KEPT, ELSEWHERE, RENAMED, LONGER, NAMESAKE, ADDED)
# What the documents ask or allow, or say in two ways: counted apart, and no fault.
JUNCTION, HEADER, SOURCE, TWICE, UNNAMED = (
    "a junction follows its trunk: the first point moves, or goes (commands.md 9.1)",
    "the route of a notch that nothing reads goes to the header, which served as the notch (spec 11)",
    "a notifier that an arm waits on and another reads: one wire for the notation (5), two for `check` (LC5006)",
    "goes: a value given twice to the `until`, `collect`, `last` or `yield` of one structure has no entry (spec 11)",
    "goes: with or without the input of its wire, it would designate another wire, several or none",
)  # fmt: skip


class Expected:
    """What becomes of an entry: `wires` are the keys it designates before the command; `key` the name of its value."""

    __slots__ = ("entry", "what", "wires", "value")

    def __init__(self, entry, what, wires, value):
        self.entry, self.what, self.wires, self.value = entry, what, wires, value


def owed(before, moved, at):
    """What the command owes to each entry, but for the wires that end at a structure and that no reader inside keeps (`judge`)."""
    found = []
    for entry in before.function.wires:
        wires = before.designated(entry)
        if isinstance(wires, str):
            raise NotJudged(f"`{entry.name()}` designates {wires} before the command")
        start, end, _, _ = next(iter(wires))
        keys = [key for key, name in before.names.items() if (name, key[0] == "label") == entry.start and before.root(key) == start]
        value = start if start in keys else keys[0]
        makes = start[0] in ("out", "label") and start[1] in moved
        reads = end[0] == "node" and end[1] in moved
        if makes and value != start:
            what = OPEN
        elif makes and reads:
            what = SHIFTS if at else FREE
        else:
            what = GOES if makes or reads else STAYS
        found.append(Expected(entry, what, wires, value))
    return found


def named_after(one, before, after):
    """The entry as the names after the command write it: another name only where the value, or the node by its value, has one."""
    wire = before.found[next(iter(one.wires))]
    if one.value not in after.names:
        raise NotJudged(f"the value of `{one.entry.name()}` is not found after the command")
    end = (wire.end[1], False) if wire.end[0] == "output" else after.designators.get(wire.end[1])
    terminal = one.entry.terminal
    if terminal and wire.input[0] == "crossing":
        # A value from outside has the name that the entry gives it, or the one that this name became.
        key = next(key for key, name in before.names.items() if name == terminal[1] and key[0] != "label" and before.root(key) == wire.start)
        terminal = ("name", after.names.get(key))
    elif terminal and wire.input[0] == "source":
        same = [found for key, found in after.found.items() if key == wire.key()]
        terminal = ("name", same[0].input[1]) if same else terminal
    if end is None:
        raise NotJudged(f"`{one.entry.name()}` ends at a node that no name designates after the command")
    return Entry((after.names[one.value], one.value[0] == "label"), end, terminal, one.entry.points)


def by_its_input(one, wanted, after):
    """The entry with the input of its wire, or of each when it numbers no place: 9.1 keeps an entry "by its input when it must"."""
    inputs = [after.terminal(after.found[key]) for key in sorted(one.wires, key=str) if key in after.found]
    return [Entry(wanted.start, wanted.end, given, wanted.points) for given in inputs if given]


def distances(before, after, moved, at):
    """How far the nodes went: the first from its `node … at` entry to `at`, a point of the grid, and the others as the two texts place them."""
    places = []
    for side in (before, after):
        written = dict(side.function.places)
        places.append({line: written[named] for line, named in side.designators.items() if line in moved and named in written})
    if moved[0] in places[0]:
        places[1][moved[0]] = at
    return {(places[1][line][0] - x, places[1][line][1] - y) for line, (x, y) in places[0].items() if line in places[1]}


class Judged:
    """`found` holds (kind, what it is about), `owed` how many entries of each expectation, `apart` (kind, what it is about) of no fault, and
    `lines` the lines of the entries that `check` reads as two wires, and the notation as one."""

    def __init__(self):
        self.found, self.owed, self.apart, self.lines = [], defaultdict(int), [], set()


def judge(before, moved, at, after):
    """The routes after a command that the program `before`, the lines `moved` in the order of the command, and `at` say to be wrong."""
    judged, traced = Judged(), defaultdict(list)
    for entry in after.function.wires:
        traced[shape(entry)].append(entry)
    expected = owed(before, moved, at)
    known = {shape(one.entry) for one in expected}
    if len(known) != len(expected) or None in known:
        raise NotJudged("two entries of the program have one shape")
    far = distances(before, after, moved, at) if at else set()
    if len(far) > 1:
        judged.found.append((SHIFTED, f"the nodes moved went by several distances, {sorted(far)}"))
    shifts = set()
    for one in expected:
        name, points = one.entry.name(), one.entry.points
        wire = before.found[next(iter(one.wires))]
        there = traced.pop(shape(one.entry), [])
        ends = after.designated(there[0]) if there else None
        now = there[0].points if there else ()
        moves = (now[-1][0] - points[-1][0], now[-1][1] - points[-1][1]) if there else None
        # A wire into a structure lives as long as one reader inside does (spec 11), so one that no node moved touches can go too.
        what = one.what
        if what == STAYS and not any(key in after.found for key in one.wires):
            what = GOES
        judged.owed[what] += 1
        if len(there) > 1:
            judged.found.append((ADDED, f"`{name}` is there {len(there)} times"))
        if what in (FREE, OPEN):
            state = "gone" if not there else "kept where it was" if moves == (0, 0) else "kept and shifted"
            judged.apart.append((f"{what}: {state}", f"`{name}`"))
            if there and what == FREE and not meets(ends, one.wires, whole=False):
                judged.found.append((ELSEWHERE, f"`{name}` is `{there[0].name()}`, {told(ends)}"))
        elif what == GOES:
            if there and one.what == STAYS and wire.input[0] == "crossing" and meets(ends, after.header(wire)):
                judged.apart.append((HEADER, f"`{name}` is `{there[0].name()}`"))
            elif there:
                why = "its wire is no more" if one.what == STAYS else "one end of its wire moved into another frame"
                judged.found.append((KEPT, f"`{name}` is `{there[0].text()}`: {why}"))
        elif not there:
            wanted = named_after(one, before, after) if what == STAYS else None
            if wanted and after.times[wire.key()] > 1:
                judged.apart.append((TWICE, f"`{name}`"))
            elif wanted and not nameable(one, wanted, after) and not after.waits_and_reads(wanted, wire):
                tried = [f"`{entry.name()}` {told(after.designated(entry))}" for entry in (wanted, *by_its_input(one, wanted, after))]
                judged.apart.append((UNNAMED, f"`{name}`, the wire {next(iter(one.wires))}: " + "; ".join(tried)))
            else:
                judged.found.append((LOST, f"`{one.entry.text()}`, which {what}"))
        elif what == SHIFTS:
            shifts.add(moves)
            if (far and moves not in far) or now != tuple((x + moves[0], y + moves[1]) for x, y in points):
                judged.found.append((SHIFTED, f"`{one.entry.text()}` is `{there[0].text()}`: its points must go by {sorted(far) or 'one distance'}"))
            if not meets(ends, one.wires, whole=False):
                judged.found.append((ELSEWHERE, f"`{name}` is `{there[0].name()}`, {told(ends)}"))
        else:
            if now != points:
                # The first point alone moves, or goes, and only where another wire of the value can be the trunk.
                first = len(points) > 2 and now[-len(points) + 1 :] == points[1:] and len(now) <= len(points)
                detail = f"`{one.entry.text()}` is `{there[0].text()}`"
                if first and before.branches(wire):
                    judged.apart.append((JUNCTION, detail))
                else:
                    judged.found.append((NAMESAKE if first and before.beside_a_namesake(wire, one.entry.start) else SHIFTED, detail))
            wanted = named_after(one, before, after)
            if after.waits_and_reads(there[0], wire):
                judged.apart.append((SOURCE, f"`{there[0].name()}`, line {there[0].line}"))
                judged.lines.add(there[0].line)
            elif not meets(ends, one.wires):
                judged.found.append((ELSEWHERE, f"`{name}` is `{there[0].name()}`, {told(ends)}"))
            # The name that the entry had can designate several wires now: another one that settles it is right (spec 11).
            elif there[0].name() != wanted.name() and meets(after.designated(wanted), one.wires):
                longer = wanted.terminal is None and (there[0].start, there[0].end) == (wanted.start, wanted.end)
                judged.found.append((LONGER if longer else RENAMED, f"`{name}` is `{there[0].name()}`, not `{wanted.name()}`"))
    if len(shifts) > 1 and not far:
        judged.found.append((SHIFTED, f"the routes between the nodes moved went by several distances, {sorted(shifts)}"))
    for entries in traced.values():
        judged.found += [(ADDED, f"`{entry.text()}`") for entry in entries]
    return judged


def meets(ends, wires, whole=True):
    """Whether an entry designates the wire it did; that of a wire between two nodes moved is in another body, so its frame does not count."""
    if ends is None or isinstance(ends, str):
        return False
    return bool(ends & wires) if whole else bool({key[:3] for key in ends} & {key[:3] for key in wires})


def nameable(one, wanted, after):
    return any(meets(after.designated(entry), one.wires) for entry in (wanted, *by_its_input(one, wanted, after)))


def told(ends):
    return f"which designates {ends}" if isinstance(ends, str) else "which designates another wire"


def values(program, moved, after):
    """The places that read another value after the command, by the resolver of `osc_judge`: (kind, detail)."""
    numbers, old = {}, {entity.statement.tag: entity for entity in program.model.entities}
    for tag, entity in after.lines.items():
        if tag not in old:
            raise Unsound(f"a line has the tag {tag}, which the program had not")
        numbers[id(entity)] = old[tag].number
    lost = [entity for tag, entity in old.items() if tag not in after.lines]
    if lost:
        raise Unsound(f"the line `{lost[0].statement.text.splitlines()[0]}` is lost")
    nodes = [old[tag] for tag in moved]
    held = {id(after.lines[tag]) for tag in moved}
    reads = Reads(after.model, numbers, program.old, held, program.entered(nodes))
    return differences(program, reads, after.model, None)
