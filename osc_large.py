"""Times `node.reframe` with three builds of `labcraft-cli` on large canonical files: `main`, an old head and the head.

Usage: python3 -I osc_large.py --main CLI --old CLI --head CLI --work DIR [--seconds N]
The sizes of `FIXED` are those asked for; the size of each other file is found on `main`, so that it takes from 0.2 to 5 s. Exit status: 0, 1
when a row of the head is slower than 1.5 times `main` plus 0.2 s, 2 when the probe itself could not work.

It imports nothing of the probe and keeps little in memory: the peak that the system gives for a child starts from that of its parent.
"""

import argparse
import json
import os
import resource
import shutil
import statistics
import subprocess
import sys
import time
import traceback

LEAST, MOST = 0.2, 5.0
RUNS = 3
TIMEOUT = 60
BUILDS = ("main", "old", "head")
LATE = f"no answer in {TIMEOUT} s"
MAX_FILE = 4 * 1024 * 1024 - 65536  # `--max-file-size` is 4 MiB; the command adds a little.
MAX_ARGUMENTS = 300  # How many nodes a command names at most.


class Broken(Exception):
    pass


# The files. Each function gives the text for a size, and the names of the nodes that `layout` places, in the body of the function first.


def whole(uses, signature, lines, places):
    text = "labcraft 1\n\n" + "".join(f"use {one}\n" for one in uses) + f"\nfn p{signature} {{\n" + "\n".join(lines) + "\n}\n"
    if places is not None:
        text += "\nlayout {\n" + "\n".join(places) + "\n}\n"
    return text


def grid(names, start=0):
    """A place for each node, on the grid of 8."""
    return [f"    node {name} at ({80 + 160 * (index % 40)}, {80 + 160 * (index // 40)})" for index, name in enumerate(names, start)]


ARM = ["    m = match ok {", "        true => {", "            t = core.add(x, 0.5)", "            yield t", "        }", "        false => yield x", "    }"]


def readers(size, layout):
    """Many nodes read `a`."""
    lines = ["    a = core.abs(x)", *ARM, *(f"    r{index} = core.add(a, {index}.5)" for index in range(size)), "    y = core.abs(x)"]
    places = [*grid(["a", "m", *(f"r{index}" for index in range(size))]), "    node t at (40, 40)"] if layout else None
    if layout:
        places += [f"    wire a -> r{index} via (72, {40 + 8 * index})" for index in range(0, size, 4)]
    return whole(["core"], "(x: f64, ok: bool) -> (y: f64)", lines, places)


def shared(size, layout):
    """Many nodes read the input `v`, whose name is that of an output."""
    lines = [*ARM, *(f"    r{index} = core.add(v, {index}.5)" for index in range(size)), "    v = core.abs(v)"]
    places = [*grid(["m", *(f"r{index}" for index in range(size)), "v"]), "    node t at (40, 40)"] if layout else None
    return whole(["core"], "(v: f64, x: f64, ok: bool) -> (v: f64)", lines, places)


def arms(size, layout):
    """Many arms that each bind `t` and read the input `v`, whose name is that of an output."""
    lines = ["    b = core.abs(v)", "    m = match k {"]
    for index in range(size):
        lines += [f"        {index} => {{", f"            t = core.add(v, {index}.5)", "            yield t", "        }"]
    lines += ["        _ => yield x", "    }", "    v = core.mul(v, 2.5)", "    y = core.add(b, m)"]
    return whole(["core"], "(v: f64, x: f64, k: i32, ok: bool) -> (v: f64, y: f64)", lines, grid(["b", "m", "v", "y"]) if layout else None)


DEPTH = 200


def nested(size, layout):
    """Loops and arms 200 deep around many calls that read `a`, a value of the body of the function, and the input `v`."""
    lines, ends, pad = ["    a = core.abs(x)", "    b = core.mul(x, 0.25)", "    d = core.mul(x, 0.75)"], [], "    "
    for depth in range(1, DEPTH + 1):
        if depth % 4 == 0:
            lines += [f"{pad}s{depth} = match ok {{", f"{pad}    true => {{"]
            ends.append([f"{pad}        yield s{depth + 1}", f"{pad}    }}", f"{pad}    false => yield x", f"{pad}}}"])
            pad += "        "
        else:
            lines.append(f"{pad}s{depth} = loop {{")
            ends.append([f"{pad}    last s{depth + 1}", f"{pad}    until ok", f"{pad}}}"])
            pad += "    "
    lines += [f"{pad}c{index} = core.add({'a' if index % 2 else 'v'}, {index}.5)" for index in range(size)]
    lines.append(f"{pad}s{DEPTH + 1} = core.max(a, d)")
    for end in reversed(ends):
        lines += end
    lines += ["    v = core.mul(v, 2.5)", "    y = core.add(b, s1)"]
    places = grid(["a", "b", "d", "v", "y", "s1", *(f"c{index}" for index in range(size))]) if layout else None
    return whole(["core"], "(v: f64, x: f64, ok: bool) -> (v: f64, y: f64)", lines, places)


def routes(size, layout):
    """An arm with many nodes that read `k`, a value of the body of the function, each with a route."""
    lines = ["    k = core.abs(x)", "    m = match ok {", "        true => {", *(f"            d{index} = core.add(k, {index}.5)" for index in range(size))]
    lines += ["            yield d0", "        }", "        false => yield x", "    }", "    y = core.add(k, m)"]
    places = [*grid(["k", "m", "y"]), *(f"    wire k -> d{index} via (72, {40 + 8 * index})" for index in range(size))] if layout else None
    return whole(["core"], "(x: f64, ok: bool) -> (y: f64)", lines, places)


def one_name(size, layout):
    """Many arms that each bind `k`, the name of a value of the body of the function that `z` reads, and read `w`, with a route for each wire."""
    lines = ["    k = core.abs(x)", "    w = core.neg(x)", "    m = match n {"]
    for index in range(size):
        lines += [f"        {index} => {{", f"            k = core.add(x, {index}.5)", f"            t{index} = core.mul(k, w)", f"            yield t{index}", "        }"]
    lines += ["        _ => yield x", "    }", "    z = core.abs(k)", "    y = core.add(m, z)"]
    places = None
    if layout:
        places = grid(["k", "w", "m", "z", "y"])
        places += [f"    wire k -> t{index} via (72, {40 + 8 * index})" for index in range(size)]
        places += [f"    wire w -> t{index} via (88, {40 + 8 * index})" for index in range(size)] + ["    wire k -> z via (640, 40)"]
    return whole(["core"], "(x: f64, n: i32, ok: bool) -> (y: f64)", lines, places)


def deep_routes(size, layout):
    """The file `nested`, with a route for each wire from `a` or `v` into the innermost body."""
    text = nested(size, layout)
    if not layout:
        return text
    wires = [f"    wire {'a' if index % 2 else 'v'} -> c{index} via (72, {40 + 8 * index})\n" for index in range(size)]
    return text[:-2] + "".join(wires) + "}\n"


def second_names(size, layout):
    """An arm with many names of one wire and an array that reads the wire as many times, with a route by each name."""
    lines = ["    v = core.abs(x)", "    m = match ok {", "        true => {", *(f"            a{index} = v" for index in range(size))]
    lines += [f"            d = [{', '.join(['v'] * size)}]", "            yield a0", "        }", "        false => yield x", "    }", "    y = core.add(v, m)"]
    places = [*grid(["v", "m", "y"]), *(f"    wire a{index} -> d.{index} via (72, {40 + 8 * index})" for index in range(size))] if layout else None
    return whole(["core"], "(x: f64, ok: bool) -> (y: f64)", lines, places)


def crossing(size, layout, one=False):
    """Many arms that each bind `k` and hold a structure that reads it, with a route to the edge of each: by one name of structure or many."""
    lines = ["    b = core.abs(x)", "    m = match n {"]
    for index in range(size):
        name = "t" if one else f"t{index}"
        lines += [f"        {index} => {{", f"            k = core.add(b, {index}.5)", f"            {name} = match ok {{", "                true => {"]
        lines += [f"                    r{index} = core.neg(k)", f"                    yield r{index}", "                }", "                false => yield b"]
        lines += ["            }", f"            yield {name}", "        }"]
    lines += ["        _ => yield x", "    }", "    y = core.add(b, m)"]
    places = grid(["b", "m", "y"]) if layout else None
    if layout:
        places += [f"    wire k -> {'t' if one else f't{index}'}.k via (72, {40 + 8 * index})" for index in range(size)]
    return whole(["core"], "(x: f64, n: i32, ok: bool) -> (y: f64)", lines, places)


def crossing_one(size, layout):
    return crossing(size, layout, True)


def waiting(size, layout, many):
    """Many loops that each wait in an `events`: on one notifier, or on one each. A node reads each notifier too, so that both builds do the
    same work: `main` loses one that an `events` alone reads (issue 1051)."""
    count = size if many else 1
    lines = [*ARM, *(f"    quit{index} = notifier.new(initial: false)" for index in range(count))]
    lines += [f"    z{index} = notifier.latest(quit{index})" for index in range(count)]
    for index in range(size):
        name = f"quit{index if many else 0}"
        lines += [
            f"    #l{index}: _ = loop {{", f"        h{index} = events {{", f"            {name}(q) => yield q", "            timeout 1 s => yield false",
            "        }", f"        until h{index}", "    }",
        ]  # fmt: skip
    places = None
    if layout:
        places = grid(["m", *(f"quit{index}" for index in range(count)), *(f"z{index}" for index in range(count)), *(f"#l{index}" for index in range(size))])
        places += [f"    node h{index} at (40, 40)" for index in range(size)]
        places += [f"    wire quit{index if many else 0} -> h{index}.quit{index if many else 0} via (24, 40)" for index in range(0, size, 2)]
    return whole(["core", "notifier"], "(x: f64, ok: bool) -> ()", lines, places)


def one_notifier(size, layout):
    return waiting(size, layout, False)


def many_notifiers(size, layout):
    return waiting(size, layout, True)


def one_name_nested(size, layout):
    """Loops of one name, 200 deep, around many calls that read the input `v`, and an entry that starts at `v` and ends at that name."""
    lines, pad = ["    d = core.mul(x, 0.75)"], "    "
    for _ in range(DEPTH):
        lines.append(f"{pad}t = loop {{")
        pad += "    "
    lines += [f"{pad}c{index} = core.add(v, {index}.5)" for index in range(size)] + [f"{pad}t = core.abs(x)"]
    for _ in range(DEPTH):
        lines += [f"{pad}last t", f"{pad}until ok"]
        pad = pad[:-4]
        lines.append(f"{pad}}}")
    lines += ["    y = core.add(d, t)"]
    places = [*grid(["d", "y"]), "    wire v -> t.v via (24, 40)"] if layout else None
    return whole(["core"], "(v: f64, x: f64, ok: bool) -> (y: f64)", lines, places)


def named_many_times(line, uses):
    """In an arm, `v`, `b` that reads it, and the line `a`, which names it many times: `b` goes out, and `v` with it takes another name inside."""
    lines = ["    y = match ok {", "        true => {", "            v = core.abs(x)", f"            a = {line}", "            b = core.neg(v)"]
    lines += ["            yield a", "        }", "        false => yield x", "    }"]
    return whole(uses, "(x: f64, ok: bool) -> (y: f64)", lines, None)


def after(size, _):
    return named_many_times(f"core.add(x, 1, after: ({', '.join(['v'] * size)}))", ["core"])


def array(size, _):
    return named_many_times(f"array.sum([{', '.join(['v'] * size)}])", ["array", "core"])


def inputs(size, _):
    """`b` takes each `x0`, `x1`... into the structure `t` of its arm, and another node `t` reads each: each entry must gain its input, `.a`. A
    loop holds each of these nodes, not a `match` as in the program of the request: the file would be too large."""
    lines = [f"    x{index} = core.add(x, {index}.5)" for index in range(size)]
    lines += ["    y = match ok {", "        true => {", f"            #b: b = array.len([{', '.join(f'x{index}' for index in range(size))}])"]
    lines += ["            t = match ok {", "                true => {", "                    g = core.abs(1.0)", "                    yield g"]
    lines += ["                }", "                false => yield 2.0", "            }", "            yield t", "        }", "        false => yield 0.0", "    }"]
    for index in range(size):
        lines += [f"    z{index} = loop {{", f"        t = core.add(x{index}, 1.0)", "        last t", "        until ok", "    }"]
    places = [f"    wire x{index} -> t via (72, {40 + 8 * index})" for index in range(size)]
    return whole(["array", "core"], "(x: f64, ok: bool) -> (y: f64)", lines, places)


def commands(files, size):
    found = [row for row in all_commands(files, size) if row[1][0] == "node.reframe"]
    into = {"inside": "m", "arm": "true"}

    def reframe(*nodes, **more):
        return ("node.reframe", {"nodes": list(nodes), **(more or into)})

    return found + {
        "after": [("`b`, out of the arm", ("node.reframe", {"nodes": ["b"]}))],
        "array": [("`b`, out of the arm", ("node.reframe", {"nodes": ["b"]}))],
        # `t` has the name of many lines: the six lines above the body, one for each `x0`, then `y`, its arm, `b` and `t`.
        "inputs": [("`b`, into `t`", reframe("#b", inside=f"@{6 + size + 4}", arm="true"))],
        "routes": [("the value read", reframe("k"))],
        "one_name": [("`z`, into the arm `_`", reframe("z", inside="m", arm="_"))],
        "second_names": [("the value named", reframe("v"))],
        "crossing": [("out of a structure", reframe("r5", inside="m", arm="5"))],
        "crossing_one": [("out of a structure", reframe("r5", inside="m", arm="5"))],
        "deep_routes": [("into the innermost", reframe("d", inside=f"s{DEPTH}", arm="true"))],
        "one_name_nested": [("out to the body", ("node.reframe", {"nodes": ["c5"]}))],
    }.get(files, [])


def all_commands(files, size):
    """(what it does, the command, its parameters) on a file of a kind."""
    into = {"inside": "m", "arm": "true"}

    def surround(*nodes):
        return ("structure.surround", {"nodes": list(nodes), "kind": "match", "selector": "ok"})

    def loop(*nodes):
        return ("structure.surround", {"nodes": list(nodes), "kind": "loop"})

    def extract(*nodes):
        return ("function.extract", {"nodes": list(nodes), "name": "made"})

    def reframe(*nodes, **more):
        return ("node.reframe", {"nodes": list(nodes), **(more or into)})

    some = min(size, MAX_ARGUMENTS)
    def copy(*nodes):
        return ("fragment.copy", {"nodes": list(nodes)})

    return {
        "routes": [("the match", extract("m")), ("the match", copy("m")), ("the match", surround("m"))],
        "one_name": [("the match, `z`", extract("m", "z")), ("the match, `z`", copy("m", "z")), ("the match", extract("m"))],
        "second_names": [("the match", extract("m")), ("the match", copy("m"))],
        "crossing": [("the match", extract("m")), ("the match", copy("m"))],
        "crossing_one": [("the match", extract("m")), ("the match", copy("m"))],
        "deep_routes": [("the outermost", extract("s1")), ("the outermost", copy("s1"))],
        "one_name_nested": [],
        "readers": [("the value read", surround("a")), ("the value read", loop("a")), ("the value read", extract("a")), ("the value read", reframe("a"))],
        "shared": [("the line of the output", surround("v")), ("the line of the output", extract("v")), ("the line of the output", reframe("v"))],
        "arms": [("the match", surround("m")), ("the match", extract("m")), ("into an arm", reframe("b", inside="m", arm="0"))],
        "nested": [("the outermost", surround("s1")), ("the outermost", extract("s1")), ("into the innermost", reframe("d", inside=f"s{DEPTH}", arm="true"))],
        "one_notifier": [
            ("the notifier", surround("quit0")), ("the notifier", loop("quit0")), ("the notifier", extract("quit0")), ("the notifier", reframe("quit0")),
            (f"{some} loops", surround(*(f"#l{index}" for index in range(some)))), (f"{some} loops", extract(*(f"#l{index}" for index in range(some)))),
            ("an events", extract("h0")), ("an events", ("fragment.copy", {"nodes": ["h0"]})),
            (f"{some} loops", ("fragment.copy", {"nodes": [f"#l{index}" for index in range(some)]})),
        ],
        "many_notifiers": [
            (f"{some} notifiers", surround(*(f"quit{index}" for index in range(some)))),
            (f"{some} notifiers", extract(*(f"quit{index}" for index in range(some)))),
            (f"{some} notifiers", reframe(*(f"quit{index}" for index in range(some)))),
            ("an events", ("fragment.copy", {"nodes": ["h0"]})),
            (f"{some} loops", ("fragment.copy", {"nodes": [f"#l{index}" for index in range(some)]})),
        ],
    }.get(files, [])  # fmt: skip


# The first size of each file; `events` start from the 2,000 that the probe is asked for.
FILES = [
    ("second_names", second_names, 4000), ("crossing", crossing, 2000), ("crossing_one", crossing_one, 2000),
    ("routes", routes, 20000), ("one_name", one_name, 2000), ("deep_routes", deep_routes, 600),
    ("one_notifier", one_notifier, 2000), ("many_notifiers", many_notifiers, 2000), ("shared", shared, 4000), ("arms", arms, 2000),
    ("nested", nested, 600), ("readers", readers, 4000), ("one_name_nested", one_name_nested, 5000),
]  # fmt: skip


# The files of a size that is asked for: each with its sizes, and whether it has a `layout`.
FIXED = [("after", after, (10000, 20000, 40000), False), ("array", array, (40000,), False), ("inputs", inputs, (2000, 20000), True)]


class Bench:
    def __init__(self, options):
        self.options, self.clis = options, {build: os.path.abspath(getattr(options, build)) for build in BUILDS}
        self.environment = {**os.environ, "LABCRAFT_CONFIG_DIR": "", "NO_COLOR": "1"}
        self.made, self.count = {}, 0
        self.end = time.monotonic() + options.seconds

    def child(self, args):
        """(status, seconds, peak in MiB, the output)."""
        out = os.path.join(self.options.work, "out")
        with open(out, "wb") as file:
            started = time.perf_counter()
            process = subprocess.Popen(args, stdout=file, stderr=subprocess.DEVNULL, env=self.environment, cwd=self.options.work)
            try:
                # `wait4` gives the use of this child alone; RUSAGE_CHILDREN would give the most of all of them.
                while True:
                    done, status, usage = os.wait4(process.pid, os.WNOHANG)
                    if done:
                        break
                    if time.perf_counter() - started > TIMEOUT:
                        process.kill()
                        _, status, usage = os.wait4(process.pid, 0)
                        break
                    time.sleep(0.001)
                seconds = time.perf_counter() - started
            finally:
                process.returncode = 0
        with open(out, encoding="utf-8", errors="replace") as file:
            answer = file.read()
        return os.waitstatus_to_exitcode(status), seconds, usage.ru_maxrss / 1024, answer

    def file(self, name, make, size, layout):
        """The folder of a file, in canonical form and without an error, or why there is none."""
        key = (name, size, layout)
        if key not in self.made:
            folder = os.path.join(self.options.work, f"{name}-{size}-{'layout' if layout else 'plain'}")
            os.makedirs(folder)
            path = os.path.join(folder, "p.lcf")
            with open(path, "w", encoding="utf-8", newline="\n") as file:
                file.write(make(size, layout))
            why = None
            if os.path.getsize(path) > MAX_FILE:
                why = "too large"
            else:
                self.child([self.clis["main"], "fmt", folder])
                status, _, _, answer = self.child([self.clis["main"], "check", "--json", "--max-report", "5", folder])
                if status != 0:
                    try:
                        report = json.loads(answer)
                        why = "; ".join(f"{one['code']} {one['message'][:120]}" for one in report["diagnostics"][:2])
                    except ValueError:
                        why = f"`check` ends with {status}"
            self.made[key] = (folder, why)
        return self.made[key]

    def run(self, build, folder, command, params):
        self.count += 1
        copy = os.path.join(self.options.work, f"run-{self.count}")
        os.makedirs(copy)
        shutil.copyfile(os.path.join(folder, "p.lcf"), os.path.join(copy, "p.lcf"))
        given = json.dumps({"file": "p.lcf", **params})
        status, seconds, peak, answer = self.child([self.clis[build], "exec", "--project", copy, command, given])
        texts = []
        for name in sorted(os.listdir(copy)):
            if name.endswith(".lcf"):
                with open(os.path.join(copy, name), "rb") as file:
                    texts.append(file.read())
        shutil.rmtree(copy)
        try:
            error = json.loads(answer).get("error")
            word = error["code"] if error else "copied" if command == "fragment.copy" else "written"
        except (ValueError, AttributeError):
            word = LATE if seconds > TIMEOUT else f"no answer ({status})"
        if command == "fragment.copy":
            texts = [answer]
        return seconds, peak, word, hash(tuple(texts))


def measure(bench, name, make, first, layout, index, fixed):
    """One row of the table, or why there is none. `fixed`: the size is asked for, and is not changed to one that takes `main` 0.2 to 5 s."""
    size, tried = first, {}
    while not fixed and time.monotonic() < bench.end:
        what, (command, params) = commands(name, size)[index]
        folder, why = bench.file(name, make, size, layout)
        if why and tried:
            size = max(tried)
            break
        if why:
            return (what, command, params), size, None, why
        seconds = bench.run("main", folder, command, params)[0]
        tried[size] = seconds
        if seconds < 1.5 * LEAST and size * 2 not in tried and len(tried) < 6:
            size *= 2
        elif seconds > MOST and size // 2 not in tried and size > 50:
            size //= 2
        else:
            break
    what, (command, params) = commands(name, size)[index]
    folder, why = bench.file(name, make, size, layout)
    if why:
        return (what, command, params), size, None, why
    found = {build: [] for build in BUILDS}

    def rounds():
        for _ in range(RUNS):
            for build, runs in found.items():
                runs.append(bench.run(build, folder, command, params))
            if max(best(runs) for runs in found.values()) > MOST or time.monotonic() > bench.end:
                return False
        return True

    if rounds() and slow(found):
        # A slow row is measured once more, since other work on the runner can fall on one build.
        rounds()
    return (what, command, params), size, found, os.path.getsize(os.path.join(folder, "p.lcf"))


def best(runs):
    return min(run[0] for run in runs)


def word(runs):
    return runs[0][2]


def accepted(found):
    return all(run[2] == "written" for runs in found.values() for run in runs)


def comparable(found):
    """Whether `main` and the head did the work: a refusal comes early."""
    return word(found["main"]) == word(found["head"]) == "written"


def slow(found):
    if word(found["head"]) == LATE != word(found["main"]):
        return True
    return comparable(found) and best(found["head"]) > 1.5 * best(found["main"]) + 0.2


def texts(found):
    """Which builds wrote the text of the head."""
    if word(found["head"]) != "written":
        return ""
    same = [build for build in BUILDS[:-1] if word(found[build]) == "written" and found[build][0][3] == found["head"][0][3]]
    return f"; the head writes the text of {' and '.join(same) or 'neither'}"


def main():
    parser = argparse.ArgumentParser()
    for name in (*(f"--{build}" for build in BUILDS), "--work"):
        parser.add_argument(name, required=True)
    parser.add_argument("--seconds", type=float, default=480)
    options = parser.parse_args()
    options.work = os.path.abspath(options.work)
    os.makedirs(options.work, exist_ok=True)
    bench = Bench(options)
    print("=" * 100 + "\n== Large files: wall time and peak memory\n" + "=" * 100)
    print(f"{RUNS} runs of each build in turn, the least and the median of them in seconds; one run of each where one takes over {MOST:.0f} s.")
    print("The peak is `ru_maxrss` of the process, in MiB, the most of its runs. `ratio`: the head to `main`.")
    print("`layout`: with a place for each node and a route for many wires. `answers`: what main, old and head say: `written` when they accept.")
    print("The files `after` must have 0.03, 0.06 and 0.11 MiB, those of the table of the request.")
    print("Not timed: many arms of one `events` that wait on one notifier. Spec 6.5: each source at most once (LC4011). `one_notifier` has many loops.\n")
    form = "{:<15} {:<6} {:<27} {:>6} {:>5}  {:>13} {:>13} {:>13} {:>6}  {:>12} {:>4}  {}"
    print(form.format("file", "layout", "node.reframe of", "size", "MiB", *BUILDS, "ratio", "peak MiB", "runs", "answers"))
    flagged, missing, outside, refused, count = [], [], [], [], 0
    rows = [(name, make, size, layout, True) for name, make, sizes, layout in FIXED for size in sizes]
    # The files with a `layout` first: the routes are what this times.
    rows += [(name, make, first, layout, False) for layout in (True, False) for name, make, first in FILES]
    for name, make, first, layout, fixed in rows:
        for index in range(len(commands(name, first))):
            what = commands(name, first)[index][0]
            title = (name, "yes" if layout else "no", what)
            if time.monotonic() > bench.end:
                missing.append((*title, f"size {first}: no time left"))
                continue
            (what, _, _), size, found, more = measure(bench, name, make, first, layout, index, fixed)
            title = (*title[:2], what)
            if found is None:
                missing.append((*title, f"size {size}: {more}"))
                continue
            count += 1
            times = {build: (best(runs), statistics.median(run[0] for run in runs)) for build, runs in found.items()}
            peaks = "/".join(f"{max(run[1] for run in runs):.0f}" for runs in found.values())
            note = " / ".join(map(word, found.values())) + texts(found)
            if slow(found):
                note += "  <-- SLOWER"
                flagged.append((*title, f"size {size}"))
            elif not comparable(found):
                note += "  (not compared)"
            if not accepted(found):
                refused.append((*title, f"size {size}", *(f"{build}: {word(runs)}" for build, runs in found.items())))
            if not fixed and not LEAST <= times["main"][0] <= MOST:
                outside.append((*title, f"{times['main'][0]:.2f} s"))
            print(
                form.format(
                    *title, size, f"{more / 1024 / 1024:.2f}", *("{:.2f} ({:.2f})".format(*times[build]) for build in BUILDS),
                    f"{times['head'][0] / max(times['main'][0], 1e-9):.2f}", peaks, len(found["head"]), note,
                ),
                flush=True,
            )  # fmt: skip
    print(f"\nA peak of {resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024:.0f} MiB or less can be that of this script, from which a child starts.")
    for what, some in (
        ("ROWS NOT MEASURED", missing),
        ("ROWS THAT A BUILD DOES NOT ACCEPT", refused),
        (f"Rows whose `main` is out of {LEAST} to {MOST} s, at the size where the search stopped", outside),
    ):
        if some:
            print(f"\n{what}:")
            for row in some:
                print("  " + ", ".join(row))
    print(f"\nVerdict: {count} rows measured, {count - len(refused)} of them accepted by the three builds; {len(missing)} not measured.")
    print(f"{len(flagged)} rows where the head is slower than 1.5 times `main` plus 0.2 s.")
    for row in flagged:
        print("  SLOWER: " + ", ".join(row))
    if not count:
        raise Broken("no row was measured")
    return 1 if flagged else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception:  # Python would end with 1, which says something else here.
        print(f"\nTHE PROBE COULD NOT WORK:\n{traceback.format_exc()}")
        sys.exit(2)
