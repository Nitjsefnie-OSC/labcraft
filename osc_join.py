#!/usr/bin/env python3
"""Joins two logs of `osc-probe.sh`: `osc_join.py [--examples N] BASE.log HEAD.log`.

It prints the drags whose verdict changed, by kind, each kind with how the command answers, then what still differs from the command on
the head, by part. A part that the base log does not have is counted on the head alone. A log is what the script printed, or the raw log of a job of GitHub, whose lines start with a time.
"""

import argparse
import re
from collections import Counter, defaultdict

TIME = re.compile(r"^\ufeff?\d{4}-\d\d-\d\dT[\d:.]+Z ")
WORDS = ("verdicts", "class", "case", "wrote")
DRAG = re.compile(r"^(?P<nodes>.+)>(?P<body>\d+):(?P<number>\d+)$")
HOLE = "LC2101"


class Log:
    def __init__(self, path):
        self.path = path
        self.classes = {}  # number -> (canvas, command, new diagnostics)
        self.programs = {}  # (part, program) -> {(nodes, body): number}
        self.cases = {}  # (part, program, nodes, body) -> (frame, shapes)
        self.unread = []
        self.stopped = []
        with open(path, encoding="utf-8", errors="replace") as lines:
            for line in lines:
                line = TIME.sub("", line.rstrip("\r\n")).lstrip("\ufeff")
                word = line.split(" | ", 1)[0]
                if word == "STOPPED":
                    self.stopped.append(line)
                elif word in WORDS and not getattr(self, word)(line.split(" | ")[1:]):
                    self.unread.append(line)
        for part, program in list(self.programs):
            drags = self.programs[part, program]
            unknown = {number for number in drags.values() if number not in self.classes}
            if unknown:
                self.unread.append(f"verdicts of {part} {program}: no line of the classes {sorted(unknown)}")
                del self.programs[part, program]

    def verdicts(self, fields):
        # A program without a drag ends with the separator, whose last space a log can lose.
        if len(fields) == 2 and fields[1].endswith(" |"):
            fields = [fields[0], fields[1][:-2], ""]
        if len(fields) != 3 or not fields[1].isdigit():
            return False
        found = [DRAG.match(drag) for drag in fields[2].split()]
        if None in found or (fields[0], fields[1]) in self.programs:
            return False
        self.programs[fields[0], fields[1]] = {(drag["nodes"], int(drag["body"])): int(drag["number"]) for drag in found}
        return True

    def class_(self, fields):
        if len(fields) != 6 or not fields[1].isdigit() or not fields[5].isdigit():
            return False
        known = self.classes.setdefault(int(fields[1]), tuple(fields[2:5]))
        return known == tuple(fields[2:5])

    def case(self, fields):
        if len(fields) != 8 or "#" not in fields[3]:
            return False
        frame, body = fields[3].rsplit("#", 1)
        if not body.isdigit():
            return False
        self.cases[fields[0], fields[1], fields[2], int(body)] = (frame, fields[7])
        return True

    wrote = case


setattr(Log, "class", Log.class_)


def takes(canvas):
    return canvas.startswith("takes")


def differs(verdict):
    canvas, command, _ = verdict
    return takes(canvas) != command.startswith("ok") or (not takes(canvas) and command.split(":")[0] != canvas)


def writes_an_error(verdict):
    codes = verdict[2].split(",")
    return not differs(verdict) and any(code != "-" and not code.startswith(HOLE) and not code.endswith("w") for code in codes)


def state(verdict):
    return "differs" if differs(verdict) else "writes an error" if writes_an_error(verdict) else "agrees"


def shown(verdict):
    canvas, command, fresh = verdict
    return f"canvas {canvas}, command {command}" + ("" if fresh == "-" else f", new {fresh}")


def by_part(keys):
    return ", ".join(f"{part} {count}" for part, count in sorted(Counter(key[0] for key in keys).items()))


def printed(counts, examples, most, cases):
    for kind, count in sorted(counts.items(), key=lambda found: (-found[1], found[0])):
        print(f"  {count:6}  {kind}  ({by_part(examples[kind])})")
        for key in examples[kind][:most]:
            part, program, nodes, body = key
            frame, shapes = next((log.cases[key] for log in cases if key in log.cases), ("frame ", ""))
            print(f"            {part}:{int(program)}  {nodes} into {frame}#{body}" + (f"  [{shapes}]" if shapes else ""))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--examples", type=int, default=3, help="drags printed under each kind (3)")
    parser.add_argument("base")
    parser.add_argument("head")
    given = parser.parse_args()
    base, head = Log(given.base), Log(given.head)
    for name, log in (("base", base), ("head", head)):
        drags = sum(len(found) for found in log.programs.values())
        print(f"{name}: {len(log.programs)} programs, {drags} drags; {len(log.unread)} lines could not be read ({log.path})")
        for line in log.unread[:5]:
            print(f"    unread: {line[:200]}")
        for line in log.stopped:
            print(f"    {line}")
    both = sorted(base.programs.keys() & head.programs.keys())
    alone = [len(one.programs.keys() - other.programs.keys()) for one, other in ((base, head), (head, base))]
    print(f"joined: {len(both)} programs ({by_part(both)}); only in the base {alone[0]}, only in the head {alone[1]}")
    parts = [{part for part, _ in log.programs} for log in (base, head)]
    for name, missing in (("base", parts[1] - parts[0]), ("head", parts[0] - parts[1])):
        for part in sorted(missing):
            print(f"the {name} log has no part `{part}`: it is not joined")

    changed, changes = Counter(), defaultdict(list)
    left, lefts = Counter(), defaultdict(list)
    unmatched = same = 0
    turns = Counter()
    for part, program in both:
        before, after = base.programs[part, program], head.programs[part, program]
        unmatched += len(before.keys() ^ after.keys())
        for drag in sorted(before.keys() & after.keys()):
            key = (part, program, *drag)
            old, new = base.classes[before[drag]], head.classes[after[drag]]
            turns[state(old), state(new)] += 1
            if state(new) != "agrees":
                kind = f"{state(new)}: {shown(new)}" + ("" if state(old) != "agrees" else "  <- NOT ON THE BASE")
                left[kind] += 1
                lefts[kind].append(key)
            if old == new:
                same += 1
                continue
            kind = f"{state(old)} -> {state(new)}: canvas {old[0]} -> {new[0]}; command {old[1]}"
            kind += "" if old[1] == new[1] else f" -> {new[1]}"
            kind += "" if old[2] == new[2] else f"; new diagnostics {old[2]} -> {new[2]}"
            changed[kind] += 1
            changes[kind].append(key)
    print(f"drags: {same} with one verdict, {sum(changed.values())} changed, {unmatched} in one log alone")
    print("\nfrom the base to the head:")
    for (old, new), count in sorted(turns.items()):
        print(f"  {count:6}  {old} -> {new}")
    print("\nverdicts that changed:")
    printed(changed, changes, given.examples, (head, base))
    print("\nwhat still differs from the command on the head:")
    printed(left, lefts, given.examples, (head,))
    for name in sorted(parts[1] - parts[0]):
        states, new, news = Counter(), Counter(), defaultdict(list)
        for (part, program), found in sorted(head.programs.items()):
            for drag, number in sorted(found.items()) if part == name else ():
                verdict = head.classes[number]
                states[state(verdict)] += 1
                if state(verdict) != "agrees":
                    kind = f"{state(verdict)}: {shown(verdict)}"
                    new[kind] += 1
                    news[kind].append((part, program, *drag))
        print(f"\n`{name}`, on the head alone: " + ", ".join(f"{count} {word}" for word, count in sorted(states.items())))
        printed(new, news, given.examples, (head,))
    return 0 if both else 1


if __name__ == "__main__":
    raise SystemExit(main())
