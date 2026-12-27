"""Programs written by hand that go beside the generated ones: those of issues 1023, 1066 and 1067, controls, and the smallest ones of what the
generated programs showed. Each in canonical form."""


def program(uses, head, body, entries=""):
    text = "labcraft 1\n\n" + "".join(f"use {one}\n" for one in uses.split()) + ("\n" if uses else "") + f"fn p{head} {{\n{body}}}\n"
    return text + (f"\nlayout {{\n{entries}}}\n" if entries else "")


def namesakes(value, entries, label=""):
    """Issue 1023: the nodes of the first arm go out; those of the other arm, `value` and `t`, stay."""
    first = "    y = match c {\n        true => {\n            w = core.abs(x)\n            t = core.add(w, 1)\n            yield t\n        }\n"
    second = f"        false => {{\n            {value} = core.abs(x)\n            {label}t = core.neg({value})\n            yield t\n        }}\n    }}\n"
    return program("core", "(x: f64, c: bool) -> (y: f64)", first + second, entries)


MOVE_FIRST = {"file": "p.lcf", "nodes": ["@8", "@9"]}
WITH_AT = {**MOVE_FIRST, "at": [400, 400]}
BETWEEN = "    wire w -> t.a via (104, 96) (112, 112)\n"

IN_Z = {"inside": "z", "arm": "true"}

HIDES = "(v: f64, x: f64, ok: bool) -> (y: f64, z: f64)"
HIDES_BODY = """    y = match ok {
        true => {
            v = core.abs(x)
            a = core.add(v, 1)
            yield a
        }
        false => yield x
    }
    z = match ok {
        true => {
            b = core.add(%s)
            yield b
        }
        false => yield x
    }
"""

HEARD = """    y = loop {
        tock = notifier.new(initial: 9.5)
        got = events {
            tock(value) => yield value
        }
        last got
        until true
    }
    z = match ok {
        true => yield x
        false => yield 1.0
    }
"""

WAITS = """    y, on = match ok {
        true => yield (x, ok)
        false => yield (w, ok)
    }
    n = core.abs(x%s)
"""

INPUT = """    w = core.add(v, 2)
    y = match ok {
        true => {
            v = core.abs(x)
            a = core.add(v, 1)
            yield x
        }
        false => yield x
    }
    z = match ok {
        true => {
            b = core.neg(x)
            yield b
        }
        false => yield x
    }
"""

OUTPUT = """    a = core.neg(x)
    w = match ok {
        true => {
            b = core.abs(x)
            yield b
        }
        false => yield x
    }
    y = match ok {
        true => {
            v = core.abs(x)
            z = core.add(v, 1)
            yield x
        }
        false => yield x
    }
    z = core.add(a, 2)
"""

# `b` comes to read, in an arm, the notifier that another arm waits on.
SOURCE = """    b = notifier.latest(quit)
    #h: _ = events {
        done => {
        }
        quit => {
        }
    }
"""

# The line `e = 2.5` gives the output, and is no node (R-4): `node e` is the constant of the arm.
CONSTANT = """    _ = match ok {
        true => {
            e = 1.5
        }
        false => {
        }
    }
    e = 2.5
"""

# `#h` comes to give the output `e`, the name of the input that it takes.
NAMED = """    e = errors.clear(none)
    #h: _ = handle e {
        ok => {
        }
        _(got) => {
        }
    }
"""

# `t` goes out, and `s` leaves the loop by a second `last`.
TWICE = """    y = for n in 0..2 {
        s = core.add(x, 1.5)
        t = core.mul(s, 2)
        last s
    }
"""

# The selector stays, and nothing reads `c` in the arms any more.
NOTCH = """    y = match c {
        true => {
            n = core.not(c)
            yield true
        }
        false => yield false
    }
"""

# `done` is a second name of `lt`, and the entry is the route of `lt` into the loop. The node `done` of the loop goes out: `lt` enters the loop
# no more, or for `m` alone, and the wire of the node, which has the name of the entry, does.
SECOND_NAME = """    y = match ok {
        true => {
            r = loop {
                done = core.not(lt)
%s                n = core.not(done)
                last n
                until ok
            }
            yield r
        }
        false => yield ok
    }
    done = lt
"""

# `b` goes into the structure `t` of its arm, which `x` then enters: beside it, the entry of the other `t` fits two wires (spec 11).
NAMED_ALIKE = """    y = match ok {
        true => {
            #b: b = core.neg(x)
%s
            yield t
        }
        false => yield 0.0
    }
    z = match ok {
        true => {
%s
            yield t
        }
        false => yield 1.0
    }
"""
# The structure `t` by its kind, with its arm, and the reader `t` by the input that `x` goes to.
STRUCTURES = {
    "match": ("match ok {\n    true => {\n        g = core.abs(1.0)\n        yield g\n    }\n    false => yield 2.0\n}", {"arm": "true"}),
    "events": ("events {\n    timeout 1 ms => {\n        g = core.abs(1.0)\n        yield g\n    }\n}", {"arm": "timeout 1 ms"}),
    "loop": ("loop {\n    g = core.abs(1.0)\n    last g\n    until ok\n}", {}),
    "for": ("for i in 0..3 {\n    g = core.abs(1.0)\n    last g\n}", {}),
}
READERS = {
    "a": "core.add(x, 1.0)", "b": "core.add(1.0, x)", "after": "core.add(1.0, 2.0, after: x)",
    "c": "loop carry c = x {\n    next c = core.add(c, 1.0)\n    until ok\n}", "x": "core.abs(x)",
}  # fmt: skip


def named_alike(kind, given):
    lines = [" " * 12 + ("t = " + text).replace("\n", "\n" + " " * 12) for text in (STRUCTURES[kind][0], READERS[given])]
    text = program("core", "(x: f64, ok: bool) -> (y: f64, z: f64)", NAMED_ALIKE % tuple(lines), "    wire x -> t" + THREE)
    return (f"input_{given}_beside_a_{kind}", text, {"file": "p.lcf", "nodes": ["#b"], "inside": "@9", **STRUCTURES[kind][1]})


THREE = " via (1001, 1003) (3009, 3009) (3017, 3025)\n"

# (name, program, parameters)
CASES = [
    ("i1023_another_value", namesakes("u", "    wire u -> t.x via (24, 40) (40, 56)\n"), WITH_AT),
    ("i1023_same_value", namesakes("w", "    wire w -> t.x via (24, 40) (40, 56)\n"), WITH_AT),
    ("i1023_same_value_no_at", namesakes("w", "    wire w -> t.x via (24, 40) (40, 56)\n"), MOVE_FIRST),
    ("i1023_label_on_the_node_that_stays", namesakes("w", "    wire w -> #k.x via (24, 40) (40, 56)\n", "#k: "), WITH_AT),
    ("i1023_both_routes", namesakes("w", BETWEEN + "    wire w -> t.x via (24, 40) (40, 56)\n"), WITH_AT),
    ("i1023_from_an_input", program("core", "(v: f64, x: f64, ok: bool) -> (w: f64, y: f64, z: f64)", INPUT,
     "    wire v -> a.a via (8, 8) (16, 24)\n    wire v -> w.a via (8, 16) (24, 32)\n"),
     {"file": "p.lcf", "nodes": ["v", "a"], "inside": "z", "arm": "true", "at": [80, 80]}),
    ("i1023_to_an_output", program("core", "(x: f64, ok: bool) -> (w: f64, y: f64, z: f64)", OUTPUT,
     "    wire a -> z.a via (8, 8) (16, 24)\n    wire v -> z.a via (8, 40) (32, 56)\n    wire z -> z via (8, 16) (24, 32)\n"),
     {"file": "p.lcf", "nodes": ["v", "@17"], "inside": "w", "arm": "true", "at": [80, 80]}),
    ("i1066_argument", program("core", HIDES, HIDES_BODY % "v, 2", "    wire v -> a via (8, 8) (16, 24)\n    wire v -> b.a via (8, 16) (24, 32)\n"),
     {"file": "p.lcf", "nodes": ["v"], **IN_Z}),
    ("i1066_after", program("core", HIDES, HIDES_BODY % "x, 2, after: v", "    wire v -> b via (8, 16) (24, 32)\n"),
     {"file": "p.lcf", "nodes": ["v"], **IN_Z}),
    ("i1066_source", program("notifier", "(tock: notifier<f64>, x: f64, ok: bool) -> (y: f64, z: f64)", HEARD, "    wire tock -> got via (8, 8) (16, 24)\n"),
     {"file": "p.lcf", "nodes": ["tock"], **IN_Z}),
    ("i1067_waits", program("core", "(x: f64, w: f64, ok: bool) -> (y: f64)", WAITS % ", after: on"),
     {"file": "p.lcf", "nodes": ["n"], "inside": "y", "arm": "true"}),
    ("control_does_not_wait", program("core", "(x: f64, w: f64, ok: bool) -> (y: f64)", WAITS % "", "    wire x -> n via (8, 8) (16, 24)\n"),
     {"file": "p.lcf", "nodes": ["n"], "inside": "y", "arm": "true"}),
    ("found_source_read_by_an_arm", program("notifier", "(quit: notifier<bool>, done: notifier<bool>) -> ()", SOURCE, "    wire quit -> #h.quit" + THREE),
     {"file": "p.lcf", "nodes": ["b"], "inside": "#h", "arm": "done"}),
    ("found_place_of_a_constant", program("", "(ok: bool) -> (e: f64)", CONSTANT, "    node e at (40, 80)\n"),
     {"file": "p.lcf", "nodes": ["@6"], "inside": "@4", "arm": "false"}),
    ("found_selector_named_by_its_place", program("errors", "(e: error) -> (e: error)", NAMED, "    wire e -> #h" + THREE),
     {"file": "p.lcf", "nodes": ["e"], "inside": "#h", "arm": "ok"}),
    ("found_value_given_twice", program("core", "(x: f64) -> (y: f64)", TWICE, "    wire s -> y" + THREE),
     {"file": "p.lcf", "nodes": ["t"], "through": {"s": "last"}}),
    ("found_notch_to_the_header", program("core", "(c: bool) -> (y: bool)", NOTCH, "    wire c -> y.c" + THREE),
     {"file": "p.lcf", "nodes": ["n"]}),
    *((name, program("core", "(lt: bool, ok: bool) -> (done: bool, y: bool)", SECOND_NAME % other, "    wire done -> r" + THREE),
       {"file": "p.lcf", "nodes": ["@9"], "inside": "y", "arm": "true"})
      for name, other in (("second_name_no_reader_stays", ""), ("second_name_a_reader_stays", "                m = core.not(lt)\n"))),
    *(named_alike(kind, given) for kind in STRUCTURES for given in READERS),
]  # fmt: skip
