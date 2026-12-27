"""Times editing commands with two builds of `labcraft-cli` on large files with many `wire` entries, and compares the texts that they write.

Usage: python3 -I osc_times.py --main CLI --new CLI --work DIR [--seconds N]
Exit status: 0; 1 when `new` answers an error, or writes another text than `main` in a row that must not change; 2 when the probe could not work.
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
ONCE = 4.0
TIMEOUT = 200


def whole(uses, signature, lines, places):
    return "labcraft 1\n\n" + "".join(f"use {one}\n" for one in uses) + f"\nfn p{signature} {{\n" + "\n".join(lines) + "\n}\n\nlayout {\n" + "\n".join(sorted(places)) + "\n}\n"


def equal(arms):
    """The shape of the issue: each arm binds `k` and holds a structure `t`; ten equal entries `k -> t.k` for each."""
    lines = ["    a = core.abs(x)", "    m = match n {"]
    for at in range(arms):
        lines += [f"        {'_' if at + 1 == arms else at} => {{", "            k = core.abs(x)", "            t = match ok {", "                true => {",
                  "                    c = core.neg(k)", "                    yield c", "                }", "                false => yield 1.0", "            }",
                  "            yield t", "        }"]
    lines += ["    }", "    y = core.add(a, m)"]
    return whole(["core"], "(x: f64, n: i64, ok: bool) -> (y: f64)", lines, ["    wire k -> t.k via (8, 8)"] * (10 * arms) + ["    wire x -> a via (8, 24)"])


def labels(arms):
    """Each arm binds `k` and holds a node of its own label that reads it in ten places, each with an entry."""
    lines = ["    a = core.abs(z)", "    m = match n {"]
    for at in range(arms):
        lines += [f"        {'_' if at + 1 == arms else at} => {{", "            k = string.concat(x)",
                  f"            #t{at}: t = string.concat({', '.join(['k'] * 10)})", "            yield t", "        }"]
    lines += ["    }", "    w = a", "    y = m"]
    places = [f"    wire k -> #t{at}.parts.{part} via ({8 + 8 * part}, {8 + 8 * at})" for at in range(arms) for part in range(10)]
    return whole(["core", "string"], "(x: string, z: f64, n: i64) -> (y: string, w: f64)", lines, places + ["    wire z -> a via (8, 24)"])


def places_of_one(size):
    """One node reads `x` in many places, each with an entry."""
    lines = ["    a = core.abs(x)", f"    d = [{', '.join(['x'] * size)}]", "    y = d", "    z = a"]
    return whole(["core"], "(x: f64) -> (y: [f64], z: f64)", lines, [f"    wire x -> d.{at} via ({8 + 8 * (at % 1000)}, {400 + 8 * (at // 1000)})" for at in range(size)] + ["    wire x -> a via (8, 24)"])


def second_names(size, crossing=False, numbered=True):
    """One node, or a structure, reads `x` by many second names, each with an entry."""
    names = [f"h{at:05}" for at in range(size)]
    lines = [f"    {name} = x" for name in names]
    if crossing:
        lines += ["    p = match ok {", "        true => {", f"            q = string.concat({', '.join(names)})", "            yield q", "        }",
                  "        false => yield \"a\"", "    }"]
        places = [f"    wire {name} -> p via (8, 8)" for name in names[:1]] + [f"    wire {name} -> q.parts.{at} via (8, 8)" for at, name in enumerate(names)]
    else:
        lines += [f"    p = string.concat({', '.join(names)})"]
        places = [f"    wire {name} -> p{f'.parts.{at}' if numbered else ''} via (8, 8)" for at, name in enumerate(names)]
    lines += ["    y = p"]
    return whole(["string"], "(x: string, ok: bool) -> (y: string)", lines, places)


def line_of(text, start):
    return next(at for at, line in enumerate(text.split("\n"), 1) if line.strip().startswith(start))


def rows():
    """(what is in the file, the text, the command, its parameters, whether the text must be that of `main`)."""
    for title, make, sizes, first, routed, arranged in (
        ("equal entries, one name in many arms", equal, (1000, 2000), "t = match", "x -> a", ["x -> a"]),
        ("entries by label and input, one name in many arms", labels, (500, 1000), "#t0:", "z -> a", ["z -> a", "k -> #t1.parts.3"]),
        ("entries by input, one value and one node", places_of_one, (5000, 10000), "d = [", "x -> a", ["x -> a", "x -> d.7"]),
    ):
        for size in sizes:
            text = make(size)
            node = f"@{line_of(text, first)}"
            for command, params in (
                ("node.place", {"node": node, "at": [40, 80]}),
                ("node.set_label", {"line": int(node[1:]), "label": "q"}),
                ("wire.route", {"wire": routed, "via": [[8, 16], [8, 24]]}),
                ("layout.arrange", {"wires": arranged}),
            ):
                yield f"{title}, {size}", text, command, params, True
    for size in (5000, 10000):
        for title, text in (("many second names, an entry for each place", second_names(size)), ("many second names, equal entries but the name", second_names(size, numbered=False))):
            yield f"{title}, {size}", text, "wire.connect", {"from": "x", "to": f"p.parts.{size}"}, title.endswith("place")
        yield f"many second names inside a structure, {size}", second_names(size, crossing=True), "structure.add_yield", {"structure": "p", "arm": "false", "value": "x"}, False
        yield f"many places of one value, {size}", places_of_one(size), "wire.connect", {"from": "x", "to": f"d.{size - 1}", "replace": True}, True


class Bench:
    def __init__(self, options):
        self.work, self.clis = options.work, {build: os.path.abspath(getattr(options, build)) for build in BUILDS}
        self.environment = {**os.environ, "LABCRAFT_CONFIG_DIR": "", "NO_COLOR": "1"}
        self.end = time.monotonic() + options.seconds

    def child(self, args):
        """(status, seconds, peak in MiB, the output)."""
        out = os.path.join(self.work, "out")
        with open(out, "wb") as file:
            started = time.perf_counter()
            process = subprocess.Popen(args, stdout=file, stderr=subprocess.DEVNULL, env=self.environment, cwd=self.work)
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

    def folder(self, text):
        """A folder with this file in canonical form, and the codes that `check` of `main` finds in it."""
        folder = os.path.join(self.work, "files")
        shutil.rmtree(folder, ignore_errors=True)
        os.makedirs(folder)
        with open(os.path.join(folder, "p.lcf"), "w", encoding="utf-8", newline="\n") as file:
            file.write(text)
        self.child([self.clis["main"], "fmt", folder])
        with open(os.path.join(folder, "p.lcf"), encoding="utf-8") as file:
            same = file.read() == text
        _, _, _, answer = self.child([self.clis["main"], "check", "--json", "--max-report", "1000", folder])
        try:
            codes = sorted({found["code"] for found in json.loads(answer)["diagnostics"]})
        except (ValueError, KeyError, TypeError):
            codes = [answer[:200]]
        return folder, same, codes

    def run(self, build, folder, command, params):
        """(seconds, peak in MiB, the error, a digest of the file after)."""
        copied = os.path.join(self.work, "copy")
        shutil.rmtree(copied, ignore_errors=True)
        shutil.copytree(folder, copied)
        status, seconds, peak, answer = self.child([self.clis[build], "exec", "--project", copied, command, json.dumps({"file": "p.lcf", **params})])
        try:
            error = json.loads(answer).get("error")
            error = f"{error['code']} {error.get('message', '')[:200]}" if error else None
        except (ValueError, AttributeError):
            error = f"no answer, status {status} after {seconds:.0f} s"
        with open(os.path.join(copied, "p.lcf"), "rb") as file:
            return seconds, peak, error, hashlib.sha256(file.read()).hexdigest()


def main():
    parser = argparse.ArgumentParser()
    for name in (*BUILDS, "work"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--seconds", type=float, default=1200)
    options = parser.parse_args()
    options.work = os.path.abspath(options.work)
    os.makedirs(options.work, exist_ok=True)
    bench, failed, known = Bench(options), [], {}
    form = "ROW {:<62} {:<20} {:>5}  {:>17} {:>17}  {}"
    print(f"== The least wall time and the largest peak of {RUNS} runs of each build in turn; one run when it takes over {ONCE} s\n\n{form.format('file', 'command', 'KiB', *BUILDS, 'text')}")
    for title, text, command, params, held in rows():
        if bench.end - time.monotonic() < 60:
            print(f"ROW {title} {command}: NOT MEASURED, no time left")
            failed.append(f"{title} {command}: no time left")
            continue
        if known.get("text") != text:
            known = {"text": text, "folder": bench.folder(text)}
            print(f"FILE {title}: canonical as made: {known['folder'][1]}, codes of `check` on `main`: {known['folder'][2]}")
        folder = known["folder"][0]
        found = {build: [bench.run(build, folder, command, params)] for build in BUILDS}
        if all(runs[0][0] <= ONCE for runs in found.values()):
            for _ in range(RUNS - 1):
                for build, runs in found.items():
                    runs.append(bench.run(build, folder, command, params))
        digests = {build: {run[3] for run in runs} for build, runs in found.items()}
        with open(os.path.join(folder, "p.lcf"), "rb") as file:
            before = hashlib.sha256(file.read()).hexdigest()
        notes = ["the same" if digests["main"] == digests["new"] else "ANOTHER TEXT than `main`"]
        if before in digests["new"]:
            notes.append("the file is unchanged")
        if any(len(each) > 1 for each in digests.values()):
            notes.append("NOT THE SAME IN EACH RUN")
        notes += [f"{build} answers {error}" for build, runs in found.items() for error in sorted({run[2] for run in runs if run[2]})]
        if any(run[2] for run in found["new"]) or len(digests["new"]) > 1 or (held and digests["main"] != digests["new"] and not any(run[2] for run in found["main"])):
            failed.append(f"{title}, {command}: {'; '.join(notes)}")
        if digests["main"] != digests["new"]:
            # The first lines that the two builds write otherwise.
            texts = []
            for build in BUILDS:
                bench.run(build, folder, command, params)
                with open(os.path.join(bench.work, "copy", "p.lcf"), encoding="utf-8") as file:
                    texts.append(file.read().split("\n"))
            notes.append(str([(a[:80], b[:80]) for a, b in zip(*texts) if a != b][:3]))
        cells = [f"{min(run[0] for run in runs):.2f} s {max(run[1] for run in runs):.0f} MiB" for runs in found.values()]
        print(form.format(title, command, os.path.getsize(os.path.join(folder, "p.lcf")) // 1024, *cells, "; ".join(notes)))
    print(f"\n== Verdict: {len(failed)} problems")
    print("\n".join(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception:  # Python would end with 1, which says something else here.
        print(f"\nTHE PROBE COULD NOT WORK:\n{traceback.format_exc()}")
        sys.exit(2)
