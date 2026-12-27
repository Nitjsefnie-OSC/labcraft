"""Times `function.extract` and `fragment.copy` with two builds of `labcraft-cli` on large files, in canonical form and without an error.

Usage: python3 -I osc_times.py --main CLI --new CLI --work DIR [--seconds N]
Exit status: 0; 1 when a row of `new` is over the limits below, or when a command answers an error; 2 when the probe itself could not work.

It keeps little in memory: the peak that the system gives for a child starts from that of its parent.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
import traceback

BUILDS = ("main", "new")
RUNS = 3
MOST_MIB = 512
ONCE = 5.0  # A row of the last table that takes longer is run once.
TIMEOUT = 240
DEPTH = 200
NAME = "n" * 200_000


# The files of the seven rows of the last round.


def whole(uses, signature, lines, places):
    text = "labcraft 1\n\n" + "".join(f"use {one}\n" for one in uses) + f"\nfn p{signature} {{\n" + "\n".join(lines) + "\n}\n"
    if places is not None:
        text += "\nlayout {\n" + "\n".join(places) + "\n}\n"
    return text


def grid(names, start=0):
    """A place for each node, on the grid of 8."""
    return [f"    node {name} at ({80 + 160 * (index % 40)}, {80 + 160 * (index // 40)})" for index, name in enumerate(names, start)]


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


def outside_values(size, layout):
    """An arm where each node reads another value of the body of the function."""
    lines = [*(f"    k{index} = core.add(x, {index}.25)" for index in range(size)), "    m = match ok {", "        true => {"]
    lines += [*(f"            d{index} = core.add(k{index}, {index}.5)" for index in range(size)), "            yield d0", "        }", "        false => yield x", "    }"]
    return whole(["core"], "(x: f64, ok: bool) -> (m: f64)", lines, None)


def elements(size, layout):
    """An array that gives the output `y`, with a route to each element by a second name, beside an array `y` in an arm."""
    lines = [*(f"    a{index} = core.add(x, {index}.5)" for index in range(size)), *(f"    b{index} = a{index}" for index in range(size))]
    lines += ["    n = match ok {", "        true => {", f"            y = [{', '.join(['0.5'] + [f'b{index}' for index in range(1, size)])}]", "            yield y", "        }", "        false => yield [x]", "    }"]
    lines += [f"    y = [{', '.join(f'a{index}' for index in range(size))}]"]
    places = [f"    wire b{index} -> y.{index} via (72, {40 + 8 * index})" for index in range(size)] if layout else None
    return whole(["core"], "(x: f64, ok: bool) -> (n: [f64], y: [f64])", lines, places)


def named_as_outputs(size, layout):
    """The file `nested`, where each structure inside another has the name of an output that takes `a` by a second name, with a route for each."""
    text = nested(size, False)
    inner = [f"s{depth}" for depth in range(2, DEPTH + 1)]
    text = text.replace("(v: f64, y: f64)", "(v: f64, y: f64, " + ", ".join(f"{name}: f64" for name in inner) + ")")
    text = text.replace("\n    v = core.mul(v, 2.5)", "\n    w = a\n" + "\n".join(f"    {name} = w" for name in inner) + "\n    v = core.mul(v, 2.5)")
    return text + "\nlayout {\n" + "\n".join(f"    wire a -> {name} via (72, {40 + 8 * index})" for index, name in enumerate(inner)) + "\n}\n"


# The other files: `p.lcf`, and `g.lcf`, which it calls.


def match(lines, given, other, types, layout):
    """`y`, a `match` with these lines in its first arm."""
    arms = ["    y = match ok {", "        true => {", *(f"            {line}" for line in lines), f"            yield {given}", "        }"]
    arms += ["        false => {", *(f"            {line}" for line in other[:-1]), f"            yield {other[-1]}", "        }"] if other[1:] else [f"        false => yield {other[0]}"]
    return whole(["core"] if any("core." in line for line in lines) else [], f"(x: f64, ok: bool) -> (y: {types})", [*arms, "    }"], layout)


def callee(more):
    return f"labcraft 1\n\nfn g({NAME}: f64{more}) -> (z: f64) {{\n    z = 0.0\n}}\n"


CALL = f"d = g({', '.join(['x'] * 4000)})"


def one_node():
    return {"p.lcf": match([CALL], "d", ["0.0"], "f64", ["    wire x -> d via (8, 8)"]), "g.lcf": callee("...")}


def two_nodes():
    return {"p.lcf": match([CALL], "d", [CALL, "d"], "f64", ["    wire x -> d via (8, 8)"]), "g.lcf": callee("...")}


def numbered():
    places = [f"    wire x -> d.{NAME}.{place} via (8, {8 * place})" for place in (0, 1, 2, 3999)]
    return {"p.lcf": match([CALL], "d", ["0.0"], "f64", places), "g.lcf": callee("...")}


def calls():
    lines = [f"a{index} = g(x)" for index in range(4000)]
    return {"p.lcf": match(lines, "a0", ["0.0"], "f64", [f"    wire x -> a{index} via (72, {8 * index})" for index in range(4000)]), "g.lcf": callee("")}


def array(size, routed=True, place=False):
    """An array that reads one value `size` times."""
    places = [f"    wire x -> d.{index} via (8, 8)" for index in range(size if routed else 0)] + ["    node d at (80, 80)"] * place
    return {"p.lcf": whole(["array"], "(x: f64) -> (n: i32)", [f"    d = [{', '.join(['x'] * size)}]", "    n = array.len(d)"], places or None)}


def array_of_many(size):
    """An array of `size` values, each with a route."""
    lines = [*(f"a{index} = core.add(x, {index}.5)" for index in range(size)), f"d = [{', '.join(f'a{index}' for index in range(size))}]"]
    return {"p.lcf": match(lines, "d", ["[x]"], "[f64]", [f"    wire a{index} -> d.{index} via (8, 8)" for index in range(size)])}


def extract(*nodes):
    return ("function.extract", {"nodes": list(nodes), "name": "made"})


def copy(*nodes):
    return ("fragment.copy", {"nodes": list(nodes)})


def of_last_round(make, size, layout=True):
    return lambda: {"p.lcf": make(size, layout)}


def label(start, text):
    """A label for the node whose line, in canonical form, starts so."""
    return ("node.set_label", {"find": start, "label": text})


def surround(*nodes):
    return ("structure.surround", {"nodes": list(nodes), "kind": "match", "selector": "ok"})


def arrange(*nodes):
    return ("layout.arrange", {"nodes": list(nodes)})


def ends(size, layout, own=True):
    """Structures whose end reads a value by a second name, with a route by the first: a value `a` in each, or one value with a name for each."""
    lines = [] if own else ["    a = core.abs(x)", *(f"    b{index} = a" for index in range(size))]
    for index in range(size):
        lines += [f"    m{index} = match ok {{", "        true => {"]
        lines += [f"            a = core.add(x, {index}.5)", "            b = a", "            yield b"] if own else [f"            c = b{index}", "            yield c"]
        lines += ["        }", "        false => yield 0.0", "    }"]
    places = [f"    wire a -> m{index} via (72, {40 + 8 * index})" for index in range(size)] if layout else None
    return whole(["core"], "(x: f64, ok: bool) -> ()", lines, places)


def held_ends(size, layout, own=True):
    """The file `ends` in one arm of a structure `h`."""
    text = ends(size, layout, own)
    head, rest = text.split("{\n", 1)
    body, tail = rest.split("\n}\n", 1)
    body = "    h = match ok {\n        true => {\n" + "\n".join("        " + line for line in body.split("\n")) + "\n            yield 1.0\n        }\n        false => yield 0.0\n    }"
    return head + "{\n" + body + "\n}\n" + tail


def deep_ends(size, layout):
    """Loops 200 deep, whose `last` reads by a second name what the next one gives, with many nodes in the innermost one."""
    lines, close, pad = [], [], "    "
    for depth in range(1, DEPTH + 1):
        lines.append(f"{pad}s{depth} = loop {{")
        close.append([f"{pad}    b = s{depth + 1}", f"{pad}    last b", f"{pad}    until ok", f"{pad}}}"])
        pad += "    "
    lines += [f"{pad}c{index} = core.add(x, {index}.5)" for index in range(size)] + [f"{pad}s{DEPTH + 1} = core.abs(x)"]
    for one in reversed(close):
        lines += one
    places = [f"    wire s{depth + 1} -> s{depth} via (72, {40 + 8 * depth})" for depth in range(1, DEPTH + 1)] if layout else None
    return whole(["core"], "(x: f64, ok: bool) -> ()", lines, places)


def second_outputs(size, layout, one=False):
    """Outputs that lines give, a node of the name of each in an arm, and a route to each by a second name that a loop gives: one name or many."""
    signature = "(x: f64, ok: bool) -> (" + ", ".join(f"y{index}: f64" for index in range(size)) + ")"
    lines = [f"    r{index} = core.add(x, {index}.5)" for index in range(size)]
    for index in range(size):
        name = "q" if one else f"q{index}"
        lines += [f"    l{index} = loop carry s = 0.0 {{", f"        {name} = r{index}", f"        next s = core.add({name}, s)", "        until true", "    }"]
    lines += ["    m = match ok {", "        true => {", "            q = 1.5", *(f"            y{index} = core.add(q, {index}.25)" for index in range(size))]
    lines += ["            yield q", "        }", "        false => yield 0.0", "    }", *(f"    y{index} = r{index}" for index in range(size))]
    places = [f"    wire {'q' if one else f'q{index}'} -> y{index} via (72, {40 + 8 * index})" for index in range(size)] if layout else None
    return whole(["core"], signature, lines, places)


# What is in the file, the files, the command.
ROWS = [
    ("16,000 ends, each with its own `a`", of_last_round(ends, 16000), copy("m0", "m1")),
    ("the same", of_last_round(ends, 16000), extract("m0", "m1")),
    ("the same", of_last_round(ends, 16000), surround("m0", "m1")),
    ("the same, in an arm", of_last_round(held_ends, 10000), copy("h")),
    ("the same, in an arm", of_last_round(held_ends, 10000), extract("h")),
    ("the same, in an arm", of_last_round(held_ends, 10000), surround("h")),
    ("8,000 ends, one wire of 8,001 names", lambda: {"p.lcf": ends(8000, True, False)}, copy("a", "m0")),
    ("the same", lambda: {"p.lcf": ends(8000, True, False)}, extract("m0")),
    ("the same", lambda: {"p.lcf": ends(8000, True, False)}, surround("m0")),
    ("200 deep, an end by a second name in each", of_last_round(deep_ends, 4000), copy("s1")),
    ("the same", of_last_round(deep_ends, 4000), extract("s1")),
    ("the same", of_last_round(deep_ends, 4000), surround("s1")),
    ("8,000 outputs, a second name for each", of_last_round(second_outputs, 8000), extract("m")),
    ("the same", of_last_round(second_outputs, 8000), copy("m")),
    ("the same", of_last_round(second_outputs, 8000), surround("m")),
    ("8,000 outputs, one second name", lambda: {"p.lcf": second_outputs(8000, True, True)}, extract("m")),
    ("the same", lambda: {"p.lcf": second_outputs(8000, True, True)}, surround("m")),
    ("8,000 names of one wire", of_last_round(second_names, 8000), extract("m")),
    ("2,000 arms, a structure that reads `k`", of_last_round(crossing, 2000), extract("m")),
    ("200 deep around 1,200 nodes", of_last_round(deep_routes, 1200), extract("s1")),
    ("20,000 nodes, with routes", of_last_round(routes, 20000), copy("m")),
    ("8,000 routes to elements of the output `y`", of_last_round(elements, 8000), extract("n")),
    ("the same", of_last_round(elements, 8000), surround("n")),
]
SIZES = (10000, 20000, 60000, 40000)  # The two that the issue needs, and the last one when there is time.


class Bench:
    def __init__(self, options):
        self.work, self.clis = options.work, {build: os.path.abspath(getattr(options, build)) for build in BUILDS}
        self.environment = {**os.environ, "LABCRAFT_CONFIG_DIR": "", "NO_COLOR": "1"}
        self.end = time.monotonic() + options.seconds
        self.failed = []

    def left(self):
        return self.end - time.monotonic()

    def child(self, args):
        """(status, seconds, peak in MiB, the output)."""
        out = os.path.join(self.work, "out")
        with open(out, "wb") as file:
            started = time.perf_counter()
            process = subprocess.Popen(args, stdout=file, stderr=subprocess.DEVNULL, env=self.environment, cwd=self.work)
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
            process.returncode = 0
        with open(out, encoding="utf-8", errors="replace") as file:
            return os.waitstatus_to_exitcode(status), seconds, usage.ru_maxrss / 1024, file.read()

    def folder(self, files):
        """A folder with these files in canonical form, and what `check` of `main` finds wrong, if anything."""
        folder = os.path.join(self.work, "files")
        shutil.rmtree(folder, ignore_errors=True)
        os.makedirs(folder)
        for name, text in files.items():
            with open(os.path.join(folder, name), "w", encoding="utf-8", newline="\n") as file:
                file.write(text)
        self.child([self.clis["main"], "fmt", folder])
        status, seconds, _, answer = self.child([self.clis["main"], "check", "--json", "--max-report", "5", folder])
        wrong = None if status == 0 else f"`check` ends with {status}: {answer[:600]}"
        return folder, wrong, seconds

    def run(self, build, folder, command, params):
        """(seconds, peak in MiB, the error, a digest of what it wrote)."""
        copied = os.path.join(self.work, "copy")
        shutil.rmtree(copied, ignore_errors=True)
        shutil.copytree(folder, copied)
        params = dict(params)
        if start := params.pop("find", None):
            with open(os.path.join(copied, "p.lcf"), encoding="utf-8") as file:
                params["line"] = next(at for at, line in enumerate(file, 1) if line.startswith(start))
        given = json.dumps({"file": "p.lcf", **params})
        status, seconds, peak, answer = self.child([self.clis[build], "exec", "--project", copied, command, given])
        try:
            error = json.loads(answer).get("error")
            error = f"{error['code']} {error.get('message', '')[:200]}" if error else None
        except (ValueError, AttributeError):
            error = f"no answer, status {status} after {seconds:.0f} s"
        digest = hashlib.sha256(answer.encode() if command == "fragment.copy" else b"")
        for name in sorted(os.listdir(copied)):
            if name.endswith(".lcf"):
                with open(os.path.join(copied, name), "rb") as file:
                    digest.update(name.encode() + b"\0" + hashlib.sha256(file.read()).digest())
        return seconds, peak, error, digest.hexdigest()


def seconds(runs):
    return min(run[0] for run in runs)


def peak(runs):
    return max(run[1] for run in runs)


def slow(found):
    return seconds(found["new"]) > 1.5 * seconds(found["main"]) + 0.2


FORM = "{:<50} {:<17} {:>5}  {:>16} {:>16}  {}"


def row(bench, title, files, command, params, held):
    """One line of a table: `held` to the limits, or a row of the third issue, run once when it is long. The times by build."""
    folder, wrong, _ = bench.folder(files)
    if wrong:
        bench.failed.append(f"{title}: {wrong}")
        print(f"{title}: NOT MEASURED, {wrong}")
        return None
    found = {build: [] for build in BUILDS}

    def rounds(count):
        for _ in range(count):
            for build, runs in found.items():
                runs.append(bench.run(build, folder, command, params))

    rounds(1)
    if all(seconds(runs) <= ONCE for runs in found.values()):
        rounds(RUNS - 1)
    if held and slow(found):
        # Measured once more, since other work on the runner can fall on one build.
        rounds(RUNS)
    notes = []
    if found["new"][0][3] != found["main"][0][3]:
        notes.append("another text than `main`")
    if any(len({run[3] for run in runs}) > 1 for runs in found.values()):
        notes.append("NOT THE SAME TEXT IN EACH RUN of " + ", ".join(build for build, runs in found.items() if len({run[3] for run in runs}) > 1))
    problems = [f"{build} answers {error}" for build, runs in found.items() for error in sorted({run[2] for run in runs if run[2]})]
    if held and slow(found):
        problems.append("SLOWER than 1.5 times `main` plus 0.2 s")
    if held and peak(found["new"]) > MOST_MIB:
        problems.append(f"OVER {MOST_MIB} MiB")
    bench.failed += [f"{title}: {problem}" for problem in problems]
    size = sum(os.path.getsize(os.path.join(folder, name)) for name in os.listdir(folder)) // 1024
    cells = [f"{seconds(runs):.2f} s {peak(runs):.0f} MiB" for runs in found.values()]
    print(FORM.format(title, command, size, *cells, "; ".join(notes + problems)))
    return {build: seconds(runs) for build, runs in found.items()}


def main():
    parser = argparse.ArgumentParser()
    for name in (*BUILDS, "work"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--seconds", type=float, default=1200)
    options = parser.parse_args()
    options.work = os.path.abspath(options.work)
    os.makedirs(options.work, exist_ok=True)
    bench = Bench(options)
    header = FORM.format("file", "command", "KiB", *BUILDS, "what `new` writes")
    print(f"== Large files: the least wall time and the largest peak of {RUNS} runs of each build in turn\n\n{header}")
    for title, make, (command, params) in ROWS:
        row(bench, title, make(), command, params, True)

    print(f"\n== Verdict: {len(bench.failed)} problems")
    for problem in bench.failed:
        print(problem)
    return 1 if bench.failed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception:  # Python would end with 1, which says something else here.
        print(f"\nTHE PROBE COULD NOT WORK:\n{traceback.format_exc()}")
        sys.exit(2)
