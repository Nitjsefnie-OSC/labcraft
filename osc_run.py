"""Runs one command on each program with two builds of `labcraft-cli`, judges what each writes, and prints the tables.

Usage: python3 -I osc_run.py --base CLI --head CLI --work DIR [--count N] [--seed TEXT] [--jobs N] [--seconds N]
Exit status: 0, 1 when the head reads another value or refuses falsely where the base does not, 2 when the probe itself could not work.
"""

import argparse
import json
import os
import shutil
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

COMMANDS = ("structure.surround", "function.extract", "node.reframe")
BUILDS = ("base", "head")
BATCH = 60
NOT_JUDGED = (osc_lang.Unknown, osc_judge.NotJudged)
RIGHT = "each place reads what it read"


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
        """The diagnostics of severity `error` of each folder, by its path under `root`."""
        found = {folder: [] for folder in folders}

        def one(batch):
            status, out, err = self.run(["check", "--json", "--max-report", "1000000", *batch], root)
            try:
                report = json.loads(out)
            except ValueError:
                report = None
            if status not in (0, 1) or report is None or report["summary"]["truncated"]:
                if len(batch) == 1:
                    return [(batch[0], {"code": "no report", "message": f"status {status}: {err[:300]}"})]
                return [pair for folder in batch for pair in one([folder])]
            pairs = []
            for diagnostic in report["diagnostics"]:
                if diagnostic["severity"] == "error":
                    pairs.append(("/".join(diagnostic["file"].split("/")[:-1]), diagnostic))
            return pairs

        for pairs in pool.map(one, batches(folders)):
            for folder, diagnostic in pairs:
                if folder not in found:
                    raise Broken(f"`check` names a file that the probe did not give: {diagnostic}")
                found[folder].append(diagnostic)
        return found


def batches(items):
    return [items[start : start + BATCH] for start in range(0, len(items), BATCH)]


class Case:
    def __init__(self, kind, name, text, params=None):
        self.kind, self.name, self.text, self.params = kind, name, text, params
        self.folder = f"{kind}/{name}"
        self.program = self.command = None
        self.answers, self.outcomes, self.details = {}, {}, {}


def write(folder, texts):
    os.makedirs(folder, exist_ok=True)
    for name, text in texts.items():
        with open(os.path.join(folder, name), "w", encoding="utf-8", newline="\n") as file:
            file.write(text)


def texts_of(folder):
    found = {}
    for name in sorted(os.listdir(folder)):
        if name.endswith(".lcf"):
            with open(os.path.join(folder, name), encoding="utf-8") as file:
                found[name] = file.read()
    return found


def prepare(options, cli, pool):
    """The cases whose program `check` accepts, in canonical form."""
    cases = [Case(kind, name, text, params) for name, text, (kind, params) in osc_cases.CASES]
    for kind in COMMANDS:
        cases += [Case(kind, f"g{index:05}", osc_gen.program(options.seed, kind, index)) for index in range(options.count)]
    root = os.path.join(options.work, "programs")
    for case in cases:
        texts = {"p.lcf": case.text}
        if "Mode" in case.text:
            texts["Mode.lct"] = osc_gen.MODE
        write(os.path.join(root, case.folder), texts)
    folders = [case.folder for case in cases]
    for status, _, err in pool.map(lambda batch: cli.run(["fmt", *batch], root), batches(folders)):
        if status not in (0, 1):
            raise Broken(f"`fmt` ends with {status}: {err[:500]}")
    errors = cli.check(root, folders, pool)
    kept, rows, refused, unread = [], [], defaultdict(list), []
    for kind in COMMANDS:
        mine = [case for case in cases if case.kind == kind]
        good, idle, unknown = [], 0, 0
        for case in mine:
            case.text = texts_of(os.path.join(root, case.folder))["p.lcf"]
            if errors[case.folder]:
                for code in {diagnostic["code"] for diagnostic in errors[case.folder]}:
                    refused[code].append((case, next(one["message"] for one in errors[case.folder] if one["code"] == code)))
                continue
            try:
                case.program = osc_judge.Program(osc_lang.read(case.text))
                if case.params is not None:
                    case.command = osc_gen.command_of(kind, case.params, case.program)
                else:
                    case.command = osc_gen.command(kind, case.program, options.seed, case.name)
            except NOT_JUDGED as why:
                unknown += 1
                unread.append((case, why))
                continue
            except ValueError as why:
                raise Broken(f"the case {case.name}: {why}") from why
            if case.command is None:
                idle += 1
                continue
            good.append(case)
        rows.append((kind, len(mine), len(mine) - len(good) - idle - unknown, unknown, idle, len(good)))
        kept += good
    heading("Programs")
    table(("command", "made", "refused by `check`", "not read by the probe", "nothing to move", "tried"), rows)
    if refused:
        print("\nWhy `check` refused a program (the generator is at fault, not a build):")
        table(("code", "programs", "one message"), [(code, len(found), found[0][1][:140]) for code, found in sorted(refused.items())])
        for code, found in sorted(refused.items(), key=lambda pair: -len(pair[1]))[:5]:
            case, message = min(found, key=lambda pair: len(pair[0].text))
            print(f"\n{code} in {case.folder}: {message}\n{case.text}")
    for case, why in unread[:3]:
        print(f"\nNot read, {case.folder}: {why}\n{case.text}")
    lost = [case.name for case in cases if case.params is not None and case not in kept]
    if lost:
        print(f"\nPrograms written by hand that are not tried: {', '.join(lost)}")
    coverage = Counter((case.kind, mark) for case in kept for mark in osc_gen.marks(case.kind, case.program, case.command))
    print("\nWhat the programs tried hold:")
    names = sorted({mark for _, mark in coverage})
    table(("", *COMMANDS), [(mark, *(coverage[kind, mark] for kind in COMMANDS)) for mark in names])
    if not kept:
        raise Broken("no program is left to try")
    return kept


def execute(options, clis, cases, pool, deadline):
    """Runs the command of each case with both builds; a case that has no time left is dropped for both."""

    def one(case):
        if time.monotonic() > deadline:
            return False
        for build in BUILDS:
            folder = os.path.join(options.work, build, case.folder)
            shutil.copytree(os.path.join(options.work, "programs", case.folder), folder)
            params = json.dumps(case.command.params, ensure_ascii=False)
            status, out, err = clis[build].run(["exec", "--project", folder, case.kind, params], options.work, 60)
            try:
                result = json.loads(out)
            except ValueError:
                result = None
            case.answers[build] = (status, result, err, texts_of(folder))
        return True

    done = list(pool.map(one, cases))
    return [case for case, ran in zip(cases, done) if ran]


def judge(case, build, codes):
    """The outcome of a case, in words, and its details. One case that the resolver fails on must not end the run."""
    try:
        return outcome_of(case, build, codes)
    except Exception:
        why = ["the resolver failed: " + traceback.format_exc()[-800:]]
        status, result, _, _ = case.answers[build]
        return (f"refused {result['error']['code']} (unclear)" if status == 1 else "written, not judged"), why


def outcome_of(case, build, codes):
    status, result, err, texts = case.answers[build]
    if status == 1 and result is not None and "error" in result:
        code = result["error"]["code"]
        if texts != {"p.lcf": case.text}:
            return f"refused {code}, and a file changed", []
        if code not in ("wire.cycle", "wire.out_of_scope"):
            return f"refused {code}", [result["error"]["message"]]
        command = case.command
        verdict, why = osc_judge.judge_refusal(
            code, case.program, command.nodes, command.to, command.reads, command.through, extract=case.kind == "function.extract"
        )
        return f"refused {code} ({verdict})", [result["error"]["message"], "the resolver: " + why]
    if status != 0 or result is None:
        return "no answer", [f"status {status}", err[-600:]]
    new = sorted({diagnostic["code"] for diagnostic in codes if diagnostic["code"] != "LC2101"})
    also = f", new errors {' '.join(new)}" if new else ""
    try:
        others = {name[:-4]: osc_lang.read(text) for name, text in texts.items() if name != "p.lcf"}
        found = osc_judge.compare(case.program, case.command.nodes, case.command.head, osc_lang.read(texts["p.lcf"]), others)
    except NOT_JUDGED as why:
        return f"written, not judged{also}", [str(why)]
    if not found:
        return f"written, {RIGHT}{also}", []
    kinds = sorted({kind for kind, _ in found})
    return f"written, ANOTHER VALUE for {'; '.join(kinds)}{also}", [f"{kind}: {detail}" for kind, detail in found]


def show(case, note=""):
    params = json.dumps(case.command.params, ensure_ascii=False)
    print(f"\n--- {case.folder}{note}\nlabcraft-cli exec {case.kind} '{params}'\n{case.text}")
    texts = {build: case.answers[build][3] for build in BUILDS}
    same = texts["base"] == texts["head"] and case.outcomes["base"] == case.outcomes["head"]
    for build in ("base",) if same else BUILDS:
        print(f"--- {'both' if same else build}: {case.outcomes[build]}")
        for detail in case.details[build][:12]:
            print(f"    {detail[:900]}")
        if case.outcomes[build].startswith("written"):
            for name, text in texts[build].items():
                print(f"[{name}]\n{text.partition(chr(10) + 'layout {')[0].rstrip()}")


def smallest(cases, count=3):
    return sorted(cases, key=lambda case: (len(case.text), case.name))[:count]


def report(options, cases):
    outcome = {build: [case.outcomes[build] for case in cases] for build in BUILDS}
    heading("Answers of each build")
    rows = []
    for kind in COMMANDS:
        for build in BUILDS:
            mine = [case.outcomes[build] for case in cases if case.kind == kind]
            rows.append((
                kind, build, len(mine), sum(one.startswith("written") for one in mine), sum(one.startswith("refused") for one in mine),
                sum("ANOTHER VALUE" in one for one in mine), sum("(false)" in one for one in mine), sum("(unclear)" in one for one in mine),
                sum("new errors" in one for one in mine), sum("not judged" in one for one in mine), sum("no answer" in one for one in mine),
            ))  # fmt: skip
    table(
        ("command", "build", "programs", "written", "refused", "another value", "false refusal", "unclear refusal", "new errors", "not judged", "no answer"),
        rows,
    )
    print("\n`another value`: a place that reads another value than before. `new errors`: codes of `check` other than the hole, LC2101.")

    heading("Refusals by code")
    codes = Counter((case.kind, build, case.outcomes[build]) for case in cases for build in BUILDS if case.outcomes[build].startswith("refused"))
    keys = sorted({(kind, one) for kind, _, one in codes})
    table(("command", "refusal", "base", "head"), [(kind, one, codes[kind, "base", one], codes[kind, "head", one]) for kind, one in keys])

    heading("New error codes of `check` after a command, LC2101 left out")
    print("commands.md 9.6 gives LC3001 and LC4011 for a value that leaves a loop as a `collect`, and LC4009 for a second `events`.\n")
    found = Counter()
    for case in cases:
        for build in BUILDS:
            for code in case.outcomes[build].partition("new errors ")[2].split():
                found[case.kind, case.command.params.get("kind", ""), code, build] += 1
    keys = sorted({key[:3] for key in found})
    table(("command", "structure", "code", "base", "head"), [(*key, found[(*key, "base")], found[(*key, "head")]) for key in keys])
    only = defaultdict(list)
    for case in cases:
        new = {build: set(case.outcomes[build].partition("new errors ")[2].split()) for build in BUILDS}
        for code in new["head"] - new["base"]:
            only[case.kind, code].append(case)
    for (kind, code), mine in sorted(only.items()):
        print(f"\n{kind}: {code} with the head alone, {len(mine)} programs; the smallest:")
        show(smallest(mine, 1)[0])

    heading("Differences between the two builds")
    kinds = defaultdict(list)
    for case in cases:
        if case.outcomes["base"] != case.outcomes["head"]:
            kinds[case.kind, case.outcomes["base"], case.outcomes["head"]].append(case)
        elif case.answers["base"][3] != case.answers["head"][3]:
            kinds[case.kind, case.outcomes["base"], "the same, with another text"].append(case)
    ordered = sorted(kinds.items(), key=lambda pair: (pair[0][0], -len(pair[1])))
    table(("command", "programs", "base", "head"), [(kind, len(mine), base, head) for (kind, base, head), mine in ordered])
    for (kind, base, head), mine in ordered:
        print(f"\n{'-' * 80}\n{kind}, {len(mine)} programs\n  base: {base}\n  head: {head}")
        for case in smallest(mine):
            show(case)

    wrong = [case for case in cases if "ANOTHER VALUE" in case.outcomes["head"]]
    alone = [case for case in wrong if "ANOTHER VALUE" not in case.outcomes["base"]]
    false = [case for case in cases if "(false)" in case.outcomes["head"]]
    new_false = [case for case in false if case.outcomes["base"] != case.outcomes["head"]]
    heading("Places that read another value with the head")
    print(f"{len(wrong)} programs, {len(alone)} of them with the head alone.")
    for outcome in sorted({case.outcomes["head"] for case in wrong}):
        mine = [case for case in wrong if case.outcomes["head"] == outcome]
        print(f"\n{'-' * 80}\n{len(mine)} programs: {outcome}")
        for case in smallest(mine):
            show(case)
    heading("False refusals of the head")
    print(f"{len(false)} programs; the base gives {len(false) - len(new_false)} of them as well (issue 897 is known), {len(new_false)} are new.")
    for case in smallest(new_false):
        show(case, ", NEW")
    for case in smallest([case for case in false if case not in new_false]):
        show(case, ", with the base as well")
    for title, word in (("Unclear refusals", "(unclear)"), ("Not judged", "not judged"), ("No answer", "no answer"), ("A file changed", "file changed")):
        mine = [case for case in cases if any(word in case.outcomes[build] for build in BUILDS)]
        heading(f"{title}: {len(mine)} programs")
        for case in smallest(mine):
            show(case)
    heading("Verdict of the programs")
    bad = [case for case in cases if "no answer" in case.outcomes["head"] and "no answer" not in case.outcomes["base"]]
    print(f"Head: {len(wrong)} programs with a place that reads another value ({len(alone)} new), {len(new_false)} false refusals that the base does not give.")
    unread = sum("not judged" in case.outcomes["head"] for case in cases)
    if unread:
        print(f"{unread} programs that the head wrote are NOT JUDGED: read them above, the verdict says nothing of them.")
    if bad:
        print(f"The head gives no answer on {len(bad)} programs where the base answers: read them above.")
    hand = [case for case in cases if case.params is not None]
    print("\nPrograms written by hand:")
    table(("program", "base", "head"), [(case.name, case.outcomes["base"], case.outcomes["head"]) for case in hand])
    return 1 if wrong or new_false else 0


def main():
    parser = argparse.ArgumentParser()
    for name in ("--base", "--head", "--work"):
        parser.add_argument(name, required=True)
    parser.add_argument("--count", type=int, default=1500)
    parser.add_argument("--seed", default="1051")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--seconds", type=float, default=600)
    options = parser.parse_args()
    options.work = os.path.abspath(options.work)
    sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace")
    started = time.monotonic()
    clis = {"base": Cli(options.base), "head": Cli(options.head)}
    with ThreadPoolExecutor(options.jobs) as pool:
        cases = prepare(options, clis["base"], pool)
        # One case of each command in turn, so that a time that ends early leaves the same share of each.
        turns = {kind: iter([case for case in cases if case.kind == kind]) for kind in COMMANDS}
        mixed = [case for _ in range(len(cases)) for kind in COMMANDS if (case := next(turns[kind], None))]
        ran = execute(options, clis, mixed, pool, started + options.seconds)
        if len(ran) < len(cases):
            print(f"\nOnly {len(ran)} of {len(cases)} programs were tried: the {options.seconds:.0f} s given ended.")
        for build in BUILDS:
            written = [case for case in ran if case.answers[build][0] == 0]
            codes = clis[build].check(os.path.join(options.work, build), [case.folder for case in written], pool)
            for case in ran:
                case.outcomes[build], case.details[build] = judge(case, build, codes.get(case.folder, []))
    status = report(options, ran)
    print(f"\n{len(ran)} programs, seed {options.seed}, {time.monotonic() - started:.0f} s.")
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
