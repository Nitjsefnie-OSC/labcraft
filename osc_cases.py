"""Programs written by hand that go beside the generated ones: those of issues 1050, 1051 and 1052, and their mirrors and guards."""

OWN = """labcraft 1

use core

fn p(ok: bool, x: f64) -> (ok: bool, y: f64) {
    ok = core.lt(x, 1)
    y = core.abs(x)
}
"""

BESIDE = """labcraft 1

use core

fn p(ok: bool, x: f64) -> (ok: bool, y: f64) {
    y = core.abs(x)
    ok = core.lt(y, 1)
}
"""

CLAUSES = """labcraft 1

use array
use core

fn p(xs: [f64], n: i32, x: f64) -> (xs: [f64], n: i32, y: f64) {
    n = array.len(xs)
    xs = array.push(xs, 1.5)
    y = core.abs(x)
}
"""

CHAIN = """labcraft 1

use time

fn p(period: duration, err: error = none) -> (err: error) {
    err = time.wait(period, err: err)
}
"""

HEARD = """labcraft 1

use notifier

fn p(quit: notifier<bool>, x: bool) -> (quit: notifier<bool>, y: bool) {
    quit = notifier.new(initial: x)
    y = notifier.latest(quit)
}
"""

REAL_CYCLE = """labcraft 1

use core

fn p(x: f64) -> (y: f64) {
    a = core.abs(x)
    on = core.lt(a, 1)
    y = core.select(on, a, x)
}
"""

# In the loop, the line `ok` binds a value and gives no output, though the function has an input and an output of the name.
INNER_CYCLE = """labcraft 1

use core

fn p(ok: bool, x: f64) -> (ok: bool, y: f64) {
    ok = core.not(ok)
    y = loop {
        a = core.abs(x)
        ok = core.lt(a, 1)
        last a
        until ok
    }
}
"""

NOTIFY = """labcraft 1

use notifier

fn p() -> () {
    quit = notifier.new(initial: false)
    _ = loop {
        stop = events {
            quit(q) => yield q
            timeout 1 s => yield false
        }
        until stop
    }
}
"""

NOTIFY_AND_SEND = NOTIFY.replace("    _ = loop {", "    e = notifier.send(quit, true)\n    _ = loop {")

HIDDEN_SOURCE = NOTIFY.replace("        stop = events", "        quit = notifier.new(initial: true)\n        stop = events")

IN_A_LINE = """labcraft 1

use core

fn p(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {
    v = core.add(v, 1)
    y = match ok {
        true => {
            a = core.abs(x)
            yield a
        }
        false => yield x
    }
}
"""

BESIDE_A_LINE = """labcraft 1

use core

fn p(v: f64, x: f64, ok: bool) -> (v: f64, w: f64, y: f64) {
    v = core.abs(x)
    w = core.add(v, 1)
    y = match ok {
        true => {
            a = core.abs(x)
            yield a
        }
        false => yield x
    }
}
"""

CHAIN_AND_ARM = """labcraft 1

use time

fn p(ok: bool, err: error = none) -> (y: error, err: error) {
    y = match ok {
        true => {
            e1 = time.wait(1 s)
            yield e1
        }
        false => yield none
    }
    err = time.wait(2 s, err: err)
}
"""

HIDDEN_IN_THE_ARM = """labcraft 1

use core

fn p(v: f64, x: f64, ok: bool) -> (w: f64, y: f64) {
    w = core.add(v, 1)
    y = match ok {
        true => {
            v = core.abs(x)
            yield v
        }
        false => yield x
    }
}
"""

OUT_OF_THE_ARM = """labcraft 1

use core

fn p(v: f64, ok: bool) -> (v: f64, y: f64) {
    v = core.mul(v, 2)
    y = match ok {
        true => {
            a = core.add(v, 1)
            yield a
        }
        false => yield v
    }
}
"""

TWO_ARMS = """labcraft 1

use core

fn p(v: f64, ok: bool) -> (v: f64, y: f64, z: f64) {
    v = core.mul(v, 2)
    y = match ok {
        true => {
            a = core.add(v, 1)
            yield v
        }
        false => yield 3.5
    }
    z = match ok {
        true => yield v
        false => yield 4.5
    }
}
"""


def surround(kind, nodes, **more):
    return ("structure.surround", {"file": "p.lcf", "nodes": nodes, "kind": kind, **more})


def extract(*nodes):
    return ("function.extract", {"file": "p.lcf", "nodes": list(nodes), "name": "made"})


def reframe(*nodes, **more):
    return ("node.reframe", {"file": "p.lcf", "nodes": list(nodes), **more})


IN_Y = {"inside": "y", "arm": "true"}

# (name, program, (command, parameters)); each folder that the probe makes has the name.
CASES = [
    ("i1050-own", OWN, surround("match", ["ok"], selector="ok")),
    ("i1050-beside", BESIDE, surround("match", ["y"], selector="ok")),
    ("i1050-over-an-array", CLAUSES, surround("for", ["xs"], over="xs")),
    ("i1050-over-a-range", CLAUSES, surround("for", ["n"], over="0..n")),
    ("i1050-handle", CHAIN, surround("handle", ["err"], selector="err")),
    ("i1050-events", HEARD, surround("events", ["quit"], arm="quit(q)")),
    ("i1050-events-beside", HEARD, surround("events", ["quit", "y"], arm="quit")),
    ("i1050-timeout", CHAIN, surround("events", ["err"], arm="timeout period")),
    ("guard-selector-made-inside", REAL_CYCLE, surround("match", ["a", "on"], selector="on")),
    ("guard-selector-made-after", REAL_CYCLE, surround("match", ["a"], selector="on")),
    ("guard-selector-of-a-loop", INNER_CYCLE, surround("match", ["a"], selector="ok")),
    ("i1051-notify", NOTIFY, extract("quit")),
    ("i1051-notify-and-send", NOTIFY_AND_SEND, extract("quit")),
    ("i1051-events", NOTIFY, extract("stop")),
    ("i1051-hidden-source", HIDDEN_SOURCE, extract("@6")),
    ("i1052-own", IN_A_LINE, reframe("v", **IN_Y)),
    ("i1052-beside", BESIDE_A_LINE, reframe("v", "w", **IN_Y)),
    ("i1052-error", CHAIN_AND_ARM, reframe("err", **IN_Y)),
    ("guard-hidden-in-the-arm", HIDDEN_IN_THE_ARM, reframe("w", **IN_Y)),
    ("i1052-out", OUT_OF_THE_ARM, reframe("a")),
    ("i1052-between", TWO_ARMS, reframe("a", inside="z", arm="true")),
]
