"""Runs `node.reframe` on generated programs that have `wire` entries with two builds of `labcraft-cli`, judges what each writes, and prints
the tables and the examples.

Usage: python3 -I osc_run.py --base CLI --head CLI --work DIR [--count N] [--moves N] [--seed TEXT] [--jobs N] [--seconds N]
Exit status: 1 when the head is worse than the base in a count, or loses or shifts one route wrongly; 2 when the probe itself could not
work; 0 otherwise.
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
import traceback
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor

sys.path.append(os.path.dirname(os.path.abspath(__file__)))

import osc_cases  # noqa: E402
import osc_gen  # noqa: E402
import osc_judge  # noqa: E402
import osc_lang  # noqa: E402
import osc_routes  # noqa: E402

BUILDS = ("base", "head")
BATCH = 60
EXAMPLES = 12  # of each kind that the head has
ROOM = 3 * 1024 * 1024  # characters of the log for the routes that no name keeps
LAYOUT = ("LC5004", "LC5006", "LC5007")
VALUES, FALSE, SILENT, OTHER = (
    "a place reads another value (R-2, R-3)", "a false refusal, by the resolver", "no answer", "a file is not as it was after a refusal",
)  # fmt: skip
NOT_JUDGED = (osc_lang.Unknown, osc_judge.NotJudged)


class Broken(Exception):
    """The probe cannot go on."""


def heading(text):
    print(f"\n{'=' * 100}\n== {text}\n{'=' * 100}", flush=True)


def table(titles, rows):
    rows = [[str(cell) for cell in row] for row in rows]
    widths = [max(len(row[index]) for row in [list(titles), *rows]) for index in range(len(titles))]
    for row in [list(titles), ["-" * width for width in widths], *rows]:
        print("  ".join(cell.ljust(width) for cell, width in zip(row, widths)).rstrip())
    sys.stdout.flush()


def batches(items):
    return [items[start : start + BATCH] for start in range(0, len(items), BATCH)]


class Cli:
    def __init__(self, path):
        self.path = os.path.abspath(path)
        # No settings of a user, and no colours.
        self.environment = {**os.environ, "LABCRAFT_CONFIG_DIR": "", "NO_COLOR": "1"}

    def run(self, args, folder, seconds=120):
        try:
            done = subprocess.run([self.path, *args], cwd=folder, env=self.environment, capture_output=True, timeout=seconds, check=False)
        except subprocess.TimeoutExpired:
            return None, "", f"no answer in {seconds} s"
        return done.returncode, done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")

    def check(self, root, folders, pool):
        """The diagnostics of each folder, errors and warnings, by its path under `root`."""
        found = {folder: [] for folder in folders}

        def one(batch):
            status, out, err = self.run(["check", "--json", "--max-report", "1000000", *batch], root)
            try:
                report = json.loads(out)
            except ValueError:
                report = None
            if status not in (0, 1) or report is None or report["summary"]["truncated"]:
                if len(batch) == 1:
                    return [(batch[0], {"code": "no report", "severity": "error", "message": f"status {status}: {err[:300]}"})]
                return [pair for folder in batch for pair in one([folder])]
            return [("/".join(one["file"].split("/")[:-1]), one) for one in report["diagnostics"]]

        for pairs in pool.map(one, batches(folders)):
            for folder, diagnostic in pairs:
                if folder not in found:
                    raise Broken(f"`check` names a file that the probe did not give: {diagnostic}")
                found[folder].append(diagnostic)
        return found

    def format(self, root, folders, pool):
        for status, _, err in pool.map(lambda batch: self.run(["fmt", *batch], root), batches(folders)):
            if status not in (0, 1):
                raise Broken(f"`fmt` ends with {status}: {err[:500]}")


def write(folder, text):
    os.makedirs(folder, exist_ok=True)
    texts = {"p.lcf": text}
    if "Mode" in text:
        texts["Mode.lct"] = osc_gen.MODE
    for name, content in texts.items():
        with open(os.path.join(folder, name), "w", encoding="utf-8", newline="\n") as file:
            file.write(content)


def text_of(folder):
    with open(os.path.join(folder, "p.lcf"), encoding="utf-8") as file:
        return file.read()


def line_of(diagnostic):
    return diagnostic.get("span", {}).get("start", {}).get("line")


class Program:
    def __init__(self, name, text, params=None):
        self.name, self.text, self.params = name, text, params
        self.read = self.wires = None


class Case:
    """A command on a program: `answers` holds (status, result, stderr, text after) of each build, `kinds` what is wrong, `details` why."""

    def __init__(self, program, number, command):
        self.program, self.command = program, command
        self.name = f"{program.name}_{number}"
        self.answers, self.kinds, self.details = {}, {}, {}
        self.owed, self.apart, self.unread, self.differ = {}, {}, {}, {}

    def code(self, build):
        status, result, _, _ = self.answers[build]
        return result["error"]["code"] if status == 1 and result and "error" in result else None

    def written(self, build):
        return self.answers[build][0] == 0


def prepare(options, cli, pool):
    """The programs that `check` finds clean, in canonical form with their entries, and their commands."""
    made = [Program(name, osc_gen.tagged(text), params) for name, text, params in osc_cases.CASES]
    unread = 0
    for index in range(options.count):
        text = osc_gen.program(options.seed, index)
        if text is None:
            unread += 1
        else:
            made.append(Program(f"g{index:05}", text))
    root = os.path.join(options.work, "programs")

    def canonical(programs):
        for program in programs:
            write(os.path.join(root, program.name), program.text)
        cli.format(root, [program.name for program in programs], pool)
        for program in programs:
            program.text = text_of(os.path.join(root, program.name))

    canonical(made)
    kept = []
    for program in made:
        try:
            if program.params is None:
                program.text = osc_gen.with_layout(program.text, options.seed, program.name)
            kept.append(program)
        except NOT_JUDGED as why:
            unread += 1
            if unread < 4:
                print(f"\nNot read, {program.name}: {why}\n{program.text}")
    canonical(kept)
    found = cli.check(root, [program.name for program in kept], pool)
    # An entry that `check` warns of is a fault of the reader of this probe: it is counted, taken out, and the program tried again.
    entries, warned = sum(program.text.count("\n    wire ") for program in kept), []
    again = []
    for program in kept:
        lines = {line_of(one) for one in found[program.name] if one["code"] in LAYOUT}
        if lines and all(one["code"] in LAYOUT for one in found[program.name]):
            warned += [(program, one) for one in found[program.name]]
            text = program.text.split("\n")
            program.text = "\n".join(line for number, line in enumerate(text, 1) if number not in lines)
            again.append(program)
    canonical(again)
    found.update(cli.check(root, [program.name for program in again], pool))
    refused, clean = defaultdict(list), []
    for program in kept:
        if found[program.name]:
            for code in {one["code"] for one in found[program.name]}:
                refused[code].append((program, next(one["message"] for one in found[program.name] if one["code"] == code)))
            continue
        try:
            function = osc_lang.read(program.text)
            program.read = osc_judge.Program(function)
            program.wires = osc_routes.Wires(function, program.read.model)
            clean.append(program)
        except NOT_JUDGED as why:
            unread += 1
            print(f"\nNot read, {program.name}: {why}\n{program.text}")
    cases = []
    for program in clean:
        if program.params is not None:
            try:
                cases.append(Case(program, 0, osc_gen.command_of(program.params, program.read)))
            except ValueError as why:
                raise Broken(f"the program {program.name}: {why}") from why
            continue
        found = osc_gen.commands(program.read, options.seed, program.name, options.moves)
        cases += [Case(program, number, one) for number, one in enumerate(found)]
    heading("Programs")
    table(
        ("made", "not read by the probe", "with an error or a warning", "clean", "entries of the clean ones", "commands"),
        [(options.count + len(osc_cases.CASES), unread, len(kept) - len(clean), len(clean), sum(len(one.wires.function.wires) for one in clean), len(cases))],
    )
    generated = [(case.name, case.program.text, case.command.params) for case in cases if case.program.params is None]
    print(f"\nDigest of the generated programs and their commands: {hashlib.sha256(json.dumps(generated).encode()).hexdigest()}")
    print(f"\nEntries that the probe made: {entries}; `check` warned of {len(warned)}, which were taken out: the reader of the probe is at fault there.")
    for program, one in warned[:3]:
        print(f"\n{one['code']}, {program.name}: {one['message']}\n{program.text}")
    if refused:
        print("\nWhy `check` does not find a program clean (the generator is at fault, not a build):")
        table(("code", "programs", "one message"), [(code, len(them), them[0][1][:140]) for code, them in sorted(refused.items())])
        for code, them in sorted(refused.items(), key=lambda pair: -len(pair[1]))[:3]:
            program, message = min(them, key=lambda pair: len(pair[0].text))
            print(f"\n{code} in {program.name}: {message}\n{program.text}")
    lost = [program.name for program in made if program.params is not None and program not in clean]
    if lost:
        print(f"\nPrograms written by hand that are not tried: {', '.join(lost)}")
    if entries and len(warned) * 20 > entries:
        raise Broken("the reader of the probe does not agree with `check` on one entry of twenty or more")
    if not cases:
        raise Broken("no command is left to try")
    return cases


def execute(options, clis, cases, pool, deadline):
    """Runs each command with both builds; one that has no time left is dropped for both."""

    def one(case):
        if time.monotonic() > deadline:
            return False
        for build in BUILDS:
            folder = os.path.join(options.work, build, case.name)
            write(folder, case.program.text)
            params = json.dumps(case.command.params, ensure_ascii=False)
            status, out, err = clis[build].run(["exec", "--project", folder, "node.reframe", params], options.work, 60)
            try:
                result = json.loads(out)
            except ValueError:
                result = None
            case.answers[build] = (status, result, err, text_of(folder))
        return True

    done = list(pool.map(one, cases))
    return [case for case, ran in zip(cases, done) if ran]


def judge(case, build, said):
    """Fills `kinds` and `details` of a case. A case that the judge fails on must not end the run: it is counted as not judged."""
    kinds, details = set(), []
    case.kinds[build], case.details[build], case.differ[build] = kinds, details, []

    def add(kind, detail):
        kinds.add(kind)
        details.append(f"{kind}: {detail}")

    status, result, err, text = case.answers[build]
    command, program = case.command, case.program
    code, apart = case.code(build), set()
    try:
        if code:
            details.append(f"refused {code}: {result['error']['message']}")
            if text != program.text:
                add(OTHER, code)
            verdict, why = refusal(code, program.read, command)
            details.append(f"the resolver: {verdict}, {why}")
            if verdict == "false":
                add(FALSE, f"{code}, {why}")
            return
        if status != 0 or result is None:
            add(SILENT, f"status {status}, {err[-400:]}")
            return
        errors = Counter(one["code"] for one in said if one["severity"] == "error" and one["code"] not in LAYOUT)
        function = osc_lang.read(text)
        # Each hole is an error that 6.7 asks for: the other arms yield one for a value that leaves an arm.
        errors["LC2101"] -= min(errors["LC2101"], osc_routes.holes_of(function))
        # A `collect` gives an array, and its readers can refuse it (9.6): `through` asked for it.
        collects = "collect" in json.dumps(command.through)
        for one in said:
            if errors.get(one["code"], 0) > 0 and not (collects and (one["code"].startswith("LC30") or one["code"] == "LC4011")):
                add("a new error of `check`", f"{one['code']}, line {line_of(one)}, {one['message']}")
        after = osc_routes.Wires(function)
        for kind, detail in osc_routes.values(program.read, command.tags, after):
            add(VALUES, f"{kind}, {detail}")
        judged = osc_routes.judge(program.wires, command.tags, command.at, after)
        case.owed[build], case.apart[build], apart = judged.owed, judged.apart, judged.lines
        details += [f"apart, {kind}: {detail}" for kind, detail in judged.apart]
        for kind, detail in judged.found:
            add(kind, detail)
        lines = {line_of(one) for one in said if one["code"] in ("LC5004", "LC5006")}
        # `check` says nothing of the entries of a function that has an error, a hole for one.
        for entry in () if any(one["severity"] == "error" for one in said) else after.function.wires:
            ends = after.designated(entry)
            if isinstance(ends, str) != (entry.line in lines):
                case.differ[build].append(f"`{entry.name()}`, line {entry.line}: {ends if isinstance(ends, str) else 'one wire'} for the probe")
    except osc_judge.Unsound as why:
        add("a rule of every program is broken", str(why))
    except NOT_JUDGED as why:
        case.unread[build] = str(why)
    except Exception:
        case.unread[build] = "the judge failed: " + traceback.format_exc()[-800:]
    for one in said:
        if one["code"] in LAYOUT and line_of(one) not in apart:
            add(f"{one['code']}, new", f"line {line_of(one)}, {one['message']}")
    if build in case.unread:
        details.append(f"not judged: {case.unread[build]}")


def refusal(code, program, command):
    """`right`, `false` or `unclear`, and why."""
    if code in ("wire.cycle", "wire.out_of_scope"):
        return osc_judge.judge_refusal(code, program, command.nodes, command.to, (), command.through)
    if code == "name.taken":
        names = {name for node in command.nodes for name in osc_gen.frame_names(node)}
        taken = names & set(command.to.names)
        if command.to.parent is None:
            taken |= names & ({name for name, _ in program.function.outputs} | {name for name, _, _, _ in program.function.inputs})
        return ("right", f"the new frame has {sorted(taken)}") if taken else ("unclear", "the new frame has none of the names")
    return "unclear", "the resolver does not judge this code"


def shown(case):
    params = json.dumps(case.command.params, ensure_ascii=False)
    lines = [f"\n--- {case.name}\nlabcraft-cli exec node.reframe '{params}'\n{case.program.text}"]
    same = case.answers["base"][3] == case.answers["head"][3] and case.kinds["base"] == case.kinds["head"]
    for build in ("base",) if same else BUILDS:
        lines.append(f"--- {'both' if same else build}: {', '.join(sorted(case.kinds[build])) or ('written' if case.written(build) else 'refused')}")
        # The sort is stable: the routes that no name keeps come first, each to be read.
        details = sorted(case.details[build], key=lambda detail: osc_routes.UNNAMED not in detail)
        lines += [f"    {detail[:900]}" for detail in details[: max(12, sum(osc_routes.UNNAMED in detail for detail in details))]]
        if case.written(build):
            lines.append(case.answers[build][3])
    return "\n".join(lines)


def show(case):
    print(shown(case))


def show_unnamed(cases):
    """Every route that no name keeps, on either build, with its program, its command and both texts, as far as the log has room."""
    heading("Routes that went since no name keeps them (commands.md 9.1): each is to be read")

    def routes(case):
        return {build: sum(kind == osc_routes.UNNAMED for kind, _ in case.apart.get(build, ())) for build in BUILDS}

    found = [(case, routes(case)) for case in cases if any(routes(case).values())]
    # Those of the head first, then the smallest.
    found.sort(key=lambda pair: (not pair[1]["head"], len(pair[0].program.text), pair[0].name))
    room, left_out = ROOM, []
    for case, count in found:
        text = shown(case)
        if len(text) > room:
            left_out.append((case, count))
            continue
        room -= len(text)
        print(text)
    for what, some in (("In all", found), ("Left out of the log for want of room", left_out)):
        counts = ", ".join(f"{sum(count[build] for _, count in some)} routes of the {build}" for build in BUILDS)
        print(f"\n{what}: {counts}, in {len(some)} commands: {ids([case for case, _ in some])}")


def noted(case, build):
    return {f"apart, {kind.split(':')[0]}" for kind, _ in case.apart.get(build, ())}


def smallest(cases, count=3):
    return sorted(cases, key=lambda case: (len(case.program.text), case.name))[:count]


def ids(cases):
    """Every command, so that a count can be explained without another run."""
    return " ".join(case.name for case in cases) or "none"


def show_all(title, cases, count=3):
    if cases:
        print(f"\n{'-' * 80}\n{title}: {len(cases)} commands")
        for case in smallest(cases, count):
            show(case)


def report(cases):
    heading("What the commands tried hold")
    coverage = Counter(mark for case in cases for mark in osc_gen.marks(case.program.read, case.program.wires, case.command))
    table(("", "commands"), sorted(coverage.items()))
    heading("Answers")
    count = {build: Counter(case.code(build) or ("written" if case.written(build) else SILENT) for case in cases) for build in BUILDS}
    table(("answer", *BUILDS), [(one, count["base"][one], count["head"][one]) for one in sorted(count["base"] | count["head"])])
    heading("Entries by what the command owes them, where it writes")
    owed = {build: sum((Counter(case.owed.get(build, {})) for case in cases), Counter()) for build in BUILDS}
    table(("an entry that", *BUILDS), [(one, owed["base"][one], owed["head"][one]) for one in sorted(owed["base"] | owed["head"])])
    heading("Counted apart: no fault, or not judged")
    kinds = sorted({kind for case in cases for found in case.apart.values() for kind, _ in found})
    apart = {(kind, build): [case for case in cases if any(kind == one for one, _ in case.apart.get(build, ()))] for kind in kinds for build in BUILDS}
    entries = Counter((kind, build) for case in cases for build in BUILDS for kind, _ in case.apart.get(build, ()))
    rows = [(kind, *(f"{entries[kind, build]} in {len(apart[kind, build])} commands" for build in BUILDS)) for kind in kinds]
    table(("entries", *BUILDS), rows)
    for kind in (osc_routes.JUNCTION, osc_routes.HEADER, osc_routes.SOURCE, osc_routes.TWICE):
        found = apart.get((kind, "head"), [])
        print(f"\nThe head, {kind}: {ids(found)}")
        show_all("two of them", found, 2)
    show_unnamed(cases)

    heading("What is wrong, in commands")
    always = [f"{code}, new" for code in LAYOUT] + ["a new error of `check`", *osc_routes.WRONG, VALUES, FALSE]
    kinds = always + sorted({kind for case in cases for build in BUILDS for kind in case.kinds[build]} - set(always))
    wrong = {(kind, build): [case for case in cases if kind in case.kinds[build]] for kind in kinds for build in BUILDS}
    rows = []
    for kind in kinds:
        base, head = wrong[kind, "base"], wrong[kind, "head"]
        rows.append((kind, len(base), len(head), sum(kind not in case.kinds["head"] for case in base), sum(kind not in case.kinds["base"] for case in head)))
    table(("kind", "base", "head", "base alone", "head alone"), rows)
    print("\nRoutes, in entries:")
    tally = {build: Counter(line.split(": ")[0] for case in cases for line in case.details[build] if line.split(": ")[0] in osc_routes.WRONG) for build in BUILDS}
    table(("kind", *BUILDS), [(kind, tally["base"][kind], tally["head"][kind]) for kind in osc_routes.WRONG])
    print("\nNew error codes, in commands:")
    codes = {
        build: Counter(code for case in cases for code in {line.split(": ")[1].split(",")[0] for line in case.details[build] if line.startswith("a new error")})
        for build in BUILDS
    }
    table(("code", *BUILDS), [(code, codes["base"][code], codes["head"][code]) for code in sorted(codes["base"] | codes["head"])])

    for kind in kinds:
        heading(f"Examples: {kind}")
        base, head = wrong[kind, "base"], wrong[kind, "head"]
        alone = [case for case in head if kind not in case.kinds["base"]]
        print(f"The head: {ids(head)}\nThe head alone: {ids(alone)}")
        show_all("with the head alone", alone, EXAMPLES)
        show_all("with both", [case for case in head if kind in case.kinds["base"]], max(EXAMPLES - len(alone), 0))
        show_all("with the base alone", [case for case in base if kind not in case.kinds["head"]])
        if not base and not head:
            print("none")

    heading("Refusals by code")
    verdicts = Counter()
    for case in cases:
        for build in BUILDS:
            if case.code(build):
                verdict = next(line for line in case.details[build] if line.startswith("the resolver: ")).split(": ")[1].split(",")[0]
                verdicts[case.code(build), verdict, build] += 1
            if case.code(build) and not case.code("head" if build == "base" else "base"):
                verdicts[case.code(build), verdict, build, "alone"] += 1
    keys = sorted({key[:2] for key in verdicts})
    columns = (("base",), ("head",), ("base", "alone"), ("head", "alone"))
    table(("code", "by the resolver", *map(" ".join, columns)), [(*key, *(verdicts[(*key, *column)] for column in columns)) for key in keys])
    for build, other in (("head", "base"), ("base", "head")):
        mine = [case for case in cases if case.code(build) and not case.code(other)]
        heading(f"Refusals that the {build} alone gives: {len(mine)}")
        for code in sorted({case.code(build) for case in mine}):
            found = [case for case in mine if case.code(build) == code]
            print(f"\n{code}: {ids(found)}")
            show_all(code, found, EXAMPLES if build == "head" else 3)
    changed = [case for case in cases if case.code("base") and case.code("head") and case.code("base") != case.code("head")]
    show_all("\nRefused by both, with another code", changed)

    heading("What the judge cannot say")
    unread = {build: [case for case in cases if build in case.unread] for build in BUILDS}
    print(f"Not judged: {len(unread['base'])} commands of the base, {len(unread['head'])} of the head.")
    show_all("not judged", [case for case in cases if case.unread])
    differ = [case for case in cases if any(case.differ.values())]
    print(f"\n{len(differ)} commands whose entries `check` and the reader of the probe do not judge alike after the command:")
    for case in smallest(differ):
        print(f"{case.differ}")
        show(case)
    heading("Programs written by hand")
    table(
        ("program", *BUILDS),
        [
            (case.program.name, *("; ".join(sorted(case.kinds[build] | noted(case, build))) or case.code(build) or "right" for build in BUILDS))
            for case in cases
            if case.program.params is not None
        ],
    )

    heading("Verdict")
    worse = [kind for kind in kinds if len(wrong[kind, "head"]) > len(wrong[kind, "base"])]
    worse += [f"{kind}, in entries" for kind in osc_routes.WRONG if tally["head"][kind] > tally["base"][kind]]
    routes = [f"{kind}: {tally['head'][kind]}" for kind in (osc_routes.LOST, osc_routes.SHIFTED) if tally["head"][kind]]
    print("The head is worse than the base in: " + ("; ".join(worse) or "nothing"))
    print("Routes that the head loses or shifts wrongly: " + ("; ".join(routes) or "none"))
    alone = sum(bool(case.kinds["head"] - case.kinds["base"]) for case in cases)
    print(f"Commands where the head has a kind of fault that the base has not: {alone}; the reverse: {sum(bool(case.kinds['base'] - case.kinds['head']) for case in cases)}.")
    if len(unread["head"]) * 10 > sum(case.written("head") for case in cases):
        raise Broken("one result of the head in ten, or more, is not judged")
    if not owed["head"][osc_routes.STAYS] or not owed["head"][osc_routes.SHIFTS]:
        raise Broken("no entry that stays, or none that is shifted, was tried")
    return 1 if worse or routes else 0


def main():
    parser = argparse.ArgumentParser()
    for name in ("--base", "--head", "--work"):
        parser.add_argument(name, required=True)
    parser.add_argument("--count", type=int, default=3000)
    parser.add_argument("--moves", type=int, default=3)
    parser.add_argument("--seed", default="1023")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--seconds", type=float, default=600)
    options = parser.parse_args()
    options.work = os.path.abspath(options.work)
    sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace")
    started = time.monotonic()
    clis = {"base": Cli(options.base), "head": Cli(options.head)}
    with ThreadPoolExecutor(options.jobs) as pool:
        cases = prepare(options, clis["base"], pool)
        print(f"\n{time.monotonic() - started:.0f} s for the programs.")
        # A quarter of the time is for `check` and the judge.
        ran = execute(options, clis, cases, pool, started + options.seconds * 3 / 4)
        if len(ran) < len(cases):
            print(f"\nOnly {len(ran)} of {len(cases)} commands were tried: the time given ended.")
        if not ran:
            raise Broken("no command was tried")
        for build in BUILDS:
            folders = [case.name for case in ran if case.written(build)]
            said = clis[build].check(os.path.join(options.work, build), folders, pool)
            for case in ran:
                judge(case, build, said.get(case.name, []))
    status = report(ran)
    print(f"\n{len(ran)} commands, seed {options.seed}, {time.monotonic() - started:.0f} s.")
    return status


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Broken as why:
        print(f"\nTHE PROBE COULD NOT WORK: {why}")
        sys.exit(2)
    except Exception:  # Python would end with 1, which says something else here.
        print(f"\nTHE PROBE COULD NOT WORK:\n{traceback.format_exc()}")
        sys.exit(2)
