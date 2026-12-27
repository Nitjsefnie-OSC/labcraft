"""Tests of the reader and of the judge, on texts written by hand: the right results are those that commands.md 6.7 and the tests of the
command in the repository give; the others each hold one fault. `osc-probe.sh` runs them first.

Usage: python3 -I osc_test.py
"""

import os
import re
import sys
import unittest

sys.path.append(os.path.dirname(os.path.abspath(__file__)))

import osc_cases  # noqa: E402
import osc_gen  # noqa: E402
import osc_judge  # noqa: E402
import osc_lang  # noqa: E402
import osc_routes  # noqa: E402

HEAD = "labcraft 1\n\nuse core\n\n"

# Two arms with a node `t`, each with a value `w`: the nodes of the first go to the body of the function (issue 1023).
ARMS = HEAD + """fn p(x: f64, c: bool) -> (y: f64) {
    y = match c { // 1
        true => {
            u = core.abs(x) // 2
            t = core.add(u, 1) // 3
            yield u
        }
        false => {
            w = core.abs(x) // 4
            t = core.neg(w) // 5
            yield t
        }
    }
}

layout {
    node u at (40, 80)
    wire u -> t via (104, 96) (112, 112)
    wire w -> t.x via (24, 40) (40, 56)
    wire u -> y via (8, 8) (32, 24)
    wire x -> u via (8, 16) (40, 32)
}
"""
MOVED = HEAD + """fn p(x: f64, c: bool) -> (y: f64) {
    u = core.abs(x) // 2
    #t: t = core.add(u, 1) // 3
    y = match c { // 1
        true => yield u
        false => {
            w = core.abs(x) // 4
            t = core.neg(w) // 5
            yield t
        }
    }
}

layout {
    node u at (400, 400)
    wire u -> #t via (464, 416) (472, 432)
    wire w -> t.x via (24, 40) (40, 56)
}
"""

# A value that the nodes moved read and that leaves its arm takes a suffix there, which its reader there and its entries follow.
LIFTED = HEAD + """fn p(x: f64, c: bool) -> (y: f64) {
    y = match c { // 1
        true => {
            s = core.abs(x) // 2
            a = core.add(s, 1) // 3
            b = core.mul(s, 2) // 4
            yield a
        }
        false => yield x
    }
}

layout {
    wire s -> a.a via (24, 40) (32, 56)
    wire s -> b via (24, 80) (40, 96)
    wire x -> s via (8, 16) (32, 32)
    wire x -> y.x via (8, 24) (40, 40)
}
"""
LIFTED_AFTER = HEAD + """fn p(x: f64, c: bool) -> (y: f64) {
    y, s = match c { // 1
        true => {
            s2 = core.abs(x) // 2
            a = core.add(s2, 1) // 3
            yield (a, s2)
        }
        false => yield (x, ?)
    }
    b = core.mul(s, 2) // 4
}

layout {
    wire s2 -> a.a via (24, 40) (32, 56)
    wire x -> s2 via (8, 16) (32, 32)
    wire x -> y.x via (8, 24) (40, 40)
}
"""

# The value moved hides the input `v` in its old arm alone: `b` and its route keep the input (issue 1066).
HIDES = HEAD + """fn h(v: f64, x: f64, ok: bool) -> (y: f64, z: f64) {
    y = match ok { // 1
        true => {
            v = core.abs(x) // 2
            a = core.add(v, 1) // 3
            yield a
        }
        false => yield x
    }
    z = match ok { // 4
        true => {
            b = core.add(v, 2) // 5
            yield b
        }
        false => yield x
    }
}

layout {
    wire v -> a via (8, 8) (16, 24)
    wire v -> b.a via (8, 16) (24, 32)
    wire v -> z via (8, 24) (32, 40)
}
"""
HIDES_AFTER = HEAD + """fn h(v: f64, x: f64, ok: bool) -> (y: f64, z: f64) {
    z, v2_2 = match ok { // 4
        true => {
            b = core.add(v, 2) // 5
            v2 = core.abs(x) // 2
            yield (b, v2)
        }
        false => yield (x, ?)
    }
    y = match ok { // 1
        true => {
            a = core.add(v2_2, 1) // 3
            yield a
        }
        false => yield x
    }
}

layout {
    wire v -> b.a via (8, 16) (24, 32)
    wire v -> z via (8, 24) (32, 40)
}
"""


# `b` takes `x` into the structure `t` of its arm; the entry is that of the `t` of the other arm, which 9.1 keeps "by its input when it must".
ALIKE = HEAD + """fn h(x: f64, ok: bool) -> (y: f64, z: f64) {
    y = match ok { // 1
        true => {
            t = match ok { // 2
                true => {
                    g = core.abs(1.0) // 3
                    yield g
                }
                false => yield 2.0
            }
            #b: b = core.neg(x) // 4
            yield t
        }
        false => yield 0.0
    }
    z = match ok { // 5
        true => {
            t = core.add(x, 1.0) // 6
            yield t
        }
        false => yield 1.0
    }
}

layout {
    wire x -> t via (8, 8) (16, 24)
}
"""
ALIKE_ROUTE = "    wire x -> t via (8, 8) (16, 24)\n"
ALIKE_LINE = "            #b: b = core.neg(x) // 4\n"
ALIKE_AFTER = ALIKE.replace(ALIKE_LINE, "").replace("                    g =", "        " + ALIKE_LINE + "                    g =")


def read(text):
    return osc_routes.Wires(osc_lang.read(text))


def judged(before, moved, at, after):
    found = osc_routes.judge(read(before), moved, at, read(after))
    return [kind for kind, _ in found.found], [kind for kind, _ in found.apart]


def kinds(before, moved, at, after):
    return judged(before, moved, at, after)[0]


def case(name):
    """The program of `osc_cases`, tagged, and the lines that its command moves."""
    text, params = next((osc_gen.tagged(text), params) for one, text, params in osc_cases.CASES if one == name)
    program = osc_judge.Program(osc_lang.read(text))
    return text, osc_gen.command_of(params, program).tags


class Entries(unittest.TestCase):
    def designates(self, body, entry, expected):
        text = HEAD + body + "\nlayout {\n    " + entry + " via (0, 0) (8, 8)\n}\n"
        wires = read(text)
        found = wires.designated(wires.function.wires[0])
        self.assertEqual(found if isinstance(found, str) else sorted((key[1], key[2][0]) for key in found), expected, entry)

    def test_the_rules_of_spec_11(self):
        square = "fn p(x: f64) -> (y: f64) {\n    y = core.mul(x, x) // 1\n}\n"
        self.designates(square, "wire x -> y", "several")
        self.designates(square, "wire x -> y.b", [(("node", 1), "named")])
        self.designates(square, "wire y -> y", [(("output", "y"), "unnamed")])
        self.designates(square, "wire y -> y.a", "none")
        array = "fn p(x: f64) -> () {\n    k = [x, x] // 1\n}\n"
        self.designates(array, "wire x -> k.1", [(("node", 1), "place")])
        self.designates(array, "wire x -> k", [(("node", 1), "place"), (("node", 1), "place")])
        merge = "fn p(e: error) -> () {\n    k = errors.merge(e, e) // 1\n}\n"
        self.designates(merge, "wire e -> k.errs.1", [(("node", 1), "value")])
        # The selector is the input without a name; the same value read inside has a notch of its own.
        both = "fn p(c: bool) -> (y: bool) {\n    y = match c { // 1\n        true => {\n            n = core.not(c) // 2\n            yield n\n        }\n"
        both += "        false => yield true\n    }\n}\n"
        self.designates(both, "wire c -> y", [(("node", 1), "place")])
        self.designates(both, "wire c -> y.c", [(("node", 1), "crossing")])
        self.designates(both, "wire c -> n", [(("node", 2), "named")])
        self.designates(both, "wire n -> y", [(("inside", 1), "unnamed")])
        order = "fn p(x: f64) -> (y: f64) {\n    #a: a = core.abs(x) // 1\n    y = core.neg(x, after: #a) // 2\n}\n"
        self.designates(order, "wire #a -> y", [(("node", 2), "after")])
        self.designates(order, "wire a -> y", "none")
        self.designates(order, "wire x -> a", "none")
        loop = "fn p(n: f64, stop: bool) -> () {\n    k = loop carry c = n { // 1\n        #d: next c = core.add(c, n) // 2\n        until stop\n    }\n}\n"
        self.designates(loop, "wire n -> k.c", [(("node", 1), "named")])
        self.designates(loop, "wire n -> k.n", [(("node", 1), "crossing")])
        self.designates(loop, "wire #d -> k.c", [(("inside", 1), "named")])
        self.designates(loop, "wire stop -> k", [(("inside", 1), "unnamed")])
        self.designates(loop, "wire stop -> k.stop", [(("node", 1), "crossing")])


class Routes(unittest.TestCase):
    def test_the_right_results(self):
        self.assertEqual(kinds(ARMS, [2, 3], (400, 400), MOVED), [])
        self.assertEqual(kinds(LIFTED, [4], None, LIFTED_AFTER), [])
        self.assertEqual(kinds(HIDES, [2], None, HIDES_AFTER), [])

    def test_one_fault_each(self):
        stays = "    wire w -> t.x via (24, 40) (40, 56)\n"
        shifts = "    wire u -> #t via (464, 416) (472, 432)\n"
        rows = [
            ("the route of a node that stays", stays, "", osc_routes.LOST),
            ("its points moved", stays, stays.replace("(24, 40) (40, 56)", "(384, 360) (400, 376)"), osc_routes.SHIFTED),
            ("one of its points moved", ") (40, 56)", ") (40, 56) (48, 56)", osc_routes.LOST),
            ("its end renamed onto the node moved", "wire w -> t.x", "wire w -> #t.x", osc_routes.ELSEWHERE),
            ("a terminal that nobody asked for", "wire w -> t.x", "wire w -> t", osc_routes.RENAMED),
            ("the route between the nodes moved", shifts, "", osc_routes.LOST),
            ("not shifted", "(464, 416) (472, 432)", "(104, 96) (112, 112)", osc_routes.SHIFTED),
            ("shifted by another distance", "(464, 416) (472, 432)", "(472, 416) (480, 432)", osc_routes.SHIFTED),
            ("without the label of its end", "wire u -> #t", "wire u -> t", osc_routes.ELSEWHERE),
            ("a route that now crosses an edge", shifts, shifts + "    wire u -> y via (8, 8) (32, 24)\n", osc_routes.KEPT),
            ("a route of the arm in the body", shifts, shifts + "    wire x -> u via (8, 16) (40, 32)\n", osc_routes.KEPT),
            ("a route that nothing gave", shifts, shifts + "    wire x -> y via (8, 16) (800, 32)\n", osc_routes.ADDED),
        ]
        for what, old, new, kind in rows:
            self.assertEqual(MOVED.count(old), 1, what)
            found = kinds(ARMS, [2, 3], (400, 400), MOVED.replace(old, new))
            self.assertIn(kind, found, what)
            self.assertLessEqual(set(found), {kind, osc_routes.ADDED}, what)

    def test_the_names_of_a_value_that_takes_a_suffix(self):
        for old, new, kind in [
            ("wire s2 -> a.a", "wire s -> a.a", osc_routes.ELSEWHERE),
            ("wire x -> s2", "wire x -> s", osc_routes.ELSEWHERE),
            ("wire s2 -> a.a via (24, 40) (32, 56)\n    ", "", osc_routes.LOST),
        ]:
            self.assertEqual(kinds(LIFTED, [4], None, LIFTED_AFTER.replace(old, new)), [kind], new)
        self.assertEqual(kinds(HIDES, [2], None, HIDES_AFTER.replace("wire v -> b.a", "wire v2 -> b.a")), [osc_routes.ELSEWHERE])

    def test_a_wire_into_a_structure_lives_as_long_as_its_last_reader(self):
        one = LIFTED.replace("            s = core.abs(x) // 2\n", "            s = core.abs(1) // 2\n").replace("    wire x -> s via (8, 16) (32, 32)\n", "")
        one = one.replace("core.mul(s, 2)", "core.mul(x, 2)").replace("    wire s -> b via (24, 80) (40, 96)\n", "").replace("yield x\n", "yield 1.5\n")
        gone = HEAD + "fn p(x: f64, c: bool) -> (y: f64) {\n    b = core.mul(x, 2) // 4\n    y = match c { // 1\n        true => {\n"
        gone += "            s = core.abs(1) // 2\n            a = core.add(s, 1) // 3\n            yield a\n        }\n        false => yield 1.5\n    }\n}\n"
        gone += "\nlayout {\n    wire s -> a.a via (24, 40) (32, 56)\n%s}\n"
        self.assertEqual(kinds(one, [4], None, gone % ""), [])
        self.assertEqual(kinds(one, [4], None, gone % "    wire x -> y.x via (8, 24) (40, 40)\n"), [osc_routes.KEPT])

    def test_an_entry_whose_name_would_designate_two_wires(self):
        """`n` comes to cross the edge by itself beside the start of the carry `c`: `wire n -> k` designates one of two wires, `.c` settles it."""
        before = HEAD + "fn p(n: f64) -> () {\n    a = core.abs(n) // 2\n    k = loop carry c = n { // 1\n        next c = c // 3\n        until true\n    }\n}\n"
        before += "\nlayout {\n    wire n -> k via (24, 40) (32, 56)\n}\n"
        after = before.replace("    a = core.abs(n) // 2\n", "").replace("        next c", "        a = core.abs(n) // 2\n        next c")
        self.assertEqual(kinds(before, [2], None, after), [osc_routes.ELSEWHERE])
        self.assertEqual(kinds(before, [2], None, after.replace("n -> k", "n -> k.c")), [])
        self.assertEqual(kinds(before, [2], None, after.replace("n -> k", "n -> k.n")), [osc_routes.ELSEWHERE])

    def test_a_route_that_its_input_can_name_does_not_go(self):
        named = ALIKE_AFTER.replace("wire x -> t ", "wire x -> t.a ")
        self.assertEqual(judged(ALIKE, [4], None, ALIKE_AFTER.replace(ALIKE_ROUTE, "")), ([osc_routes.LOST], []))
        self.assertEqual(judged(ALIKE, [4], None, named), ([], []))
        self.assertEqual(judged(ALIKE, [4], None, ALIKE_AFTER), ([osc_routes.ELSEWHERE], []))
        self.assertEqual(judged(ALIKE.replace("wire x -> t ", "wire x -> t.a "), [4], None, named), ([], []))
        for wrong in ("t.x", "t.b"):
            self.assertEqual(kinds(ALIKE, [4], None, named.replace("t.a ", wrong + " ")), [osc_routes.ELSEWHERE], wrong)
        # The entry gains an input only when it must: here `b` goes out of its arm, and `x` enters no other `t`.
        out = ALIKE.replace(ALIKE_LINE, "").replace("    y = match", "    #b: b = core.neg(x) // 4\n    y = match")
        self.assertEqual(judged(ALIKE, [4], None, out), ([], []))
        self.assertEqual(judged(ALIKE, [4], None, out.replace("wire x -> t ", "wire x -> t.a ")), ([osc_routes.LONGER], []))

    def test_a_route_that_no_input_can_name_goes(self):
        """`core.abs` calls its input `x`, the name of the value that enters the other `t`."""
        before, after = (text.replace("core.add(x, 1.0)", "core.abs(x)") for text in (ALIKE, ALIKE_AFTER))
        self.assertEqual(judged(before, [4], None, after.replace(ALIKE_ROUTE, "")), ([], [osc_routes.UNNAMED]))
        self.assertEqual(judged(before, [4], None, after), ([osc_routes.ELSEWHERE], []))
        self.assertEqual(judged(before, [4], None, after.replace("wire x -> t ", "wire x -> t.x ")), ([osc_routes.ELSEWHERE], []))

    def test_the_values_that_places_read(self):
        def found(after):
            return osc_routes.values(osc_judge.Program(osc_lang.read(HIDES)), [2], read(after))

        self.assertEqual(found(HIDES_AFTER), [])
        self.assertEqual([kind for kind, _ in found(HIDES_AFTER.replace("core.add(v, 2)", "core.add(v2, 2)"))], ["an argument"])

    def test_the_holes_that_check_says(self):
        self.assertEqual(osc_routes.holes_of(osc_lang.read(HIDES_AFTER)), 1)
        self.assertEqual(osc_routes.holes_of(osc_lang.read(HIDES)), 0)


class Apart(unittest.TestCase):
    """What the documents ask or allow beside the rule of the routes."""

    def after(self, name, *changes):
        text, moved = case(name)
        new = text
        for old, one in changes:
            self.assertEqual(new.count(old), 1, old)
            new = new.replace(old, one)
        return text, moved, None, new

    def test_a_junction_follows_its_trunk(self):
        points = "(8, 16) (24, 32) (40, 48)"
        first, second = "    wire x -> a.a via (8, 24) (16, 40)\n", f"    wire x -> b.a via {points}\n"
        text = HEAD + "fn p(x: f64, c: bool) -> () {\n    a = core.add(x, 1) // 1\n    b = core.add(x, 2) // 2\n}\n\nlayout {\n" + first + second + "}\n"
        moved, gone = text.replace("(8, 16)", "(8, 88)"), text.replace("(8, 16) ", "")
        for after in (moved, gone):
            self.assertEqual(judged(text, [], None, after), ([], [osc_routes.JUNCTION]), after)
        self.assertEqual(judged(text, [], None, text.replace("(24, 32)", "(28, 32)"))[0], [osc_routes.LOST, osc_routes.ADDED])
        self.assertEqual(judged(text, [], None, text.replace(points, "(0, 16) (16, 32) (32, 48)"))[0], [osc_routes.SHIFTED])
        # No other wire of the value can be the trunk.
        for after in (moved, gone):
            alone = [one.replace("core.add(x, 1)", "core.add(3, 1)").replace(first, "") for one in (text, after)]
            self.assertEqual(kinds(alone[0], [], None, alone[1]), [osc_routes.SHIFTED])
        # The input `v` and the output `v` are two values (R-2): a wire of one is no trunk for the other.
        text = HEAD + "fn p(v: f64) -> (v: f64) {\n    a = core.abs(v) // 1\n    v = core.neg(3) // 2\n}\n\nlayout {\n"
        text += f"    wire v -> a via (8, 24) (16, 40)\n    wire v -> v via {points}\n}}\n"
        self.assertEqual(judged(text, [], None, text.replace("(8, 16) ", "")), ([osc_routes.NAMESAKE], []))

    def test_the_route_of_a_notch_goes_to_the_header(self):
        out = ("            n = core.not(c) // 2\n            yield true\n", "            yield true\n"), ("    y = match", "    n = core.not(c) // 2\n    y = match")
        self.assertEqual(judged(*self.after("found_notch_to_the_header", *out, ("wire c -> y.c", "wire c -> y"))), ([], [osc_routes.HEADER]))
        self.assertEqual(judged(*self.after("found_notch_to_the_header", *out))[0], [osc_routes.KEPT])

    def test_a_notifier_that_another_arm_reads(self):
        line = "    b = notifier.latest(quit) // 1\n"
        changes = (line, ""), ("        done => {\n", "        done => {\n        " + line)
        self.assertEqual(judged(*self.after("found_source_read_by_an_arm", *changes)), ([], [osc_routes.SOURCE]))
        text, moved, at, new = self.after("found_source_read_by_an_arm", *changes)
        self.assertEqual(kinds(text, moved, at, "\n".join(one for one in new.split("\n") if "    wire " not in one)), [osc_routes.LOST])

    def test_the_route_of_a_second_name(self):
        """The node `done` goes out of the loop. `lt` crosses its edge no more, and `wire done -> r` would be the wire of the node; where `m` still
        reads `lt` there, the entry fits both wires, and the name of the value that crosses settles it (spec 11)."""
        line = "                done = core.not(lt) // 3\n"
        changes = (line, ""), ("            r = loop", "            done = core.not(lt) // 3\n            r = loop")
        text, moved, at, new = self.after("second_name_no_reader_stays", *changes)
        self.assertEqual(judged(text, moved, at, new), ([osc_routes.KEPT], []))
        self.assertEqual(judged(text, moved, at, re.sub("    wire .*\n", "", new)), ([], []))
        text, moved, at, new = self.after("second_name_a_reader_stays", *changes)
        self.assertEqual(judged(text, moved, at, new.replace("done -> r ", "done -> r.lt ")), ([], []))
        self.assertEqual(judged(text, moved, at, new), ([osc_routes.ELSEWHERE], []))
        self.assertEqual(judged(text, moved, at, re.sub("    wire .*\n", "", new)), ([osc_routes.LOST], []))

    def test_a_value_given_twice_to_a_last(self):
        changes = ("        t = core.mul(s, 2) // 3\n", ""), ("    y = for", "    y, s = for"), ("        s = core", "        s2 = core"),
        changes += ("        last s\n    }\n", "        last s2\n        last s2\n    }\n    t = core.mul(s, 2) // 3\n"),
        text, moved, at, new = self.after("found_value_given_twice", *changes)
        self.assertEqual(judged(text, moved, at, "\n".join(one for one in new.split("\n") if "    wire " not in one)), ([], [osc_routes.TWICE]))
        self.assertEqual(kinds(text, moved, at, new.replace("wire s ->", "wire s2 ->")), [])

    def test_an_input_named_without_need(self):
        changes = ("    e = errors.clear(none) // 1\n", ""), ("#h: _ =", "#h: e ="), ("        ok => {\n", "        ok => {\n            err = errors.clear(none) // 1\n            yield err\n")
        changes += ("        _(got) => {\n", "        _(got) => {\n            yield ?\n"),
        self.assertEqual(judged(*self.after("found_selector_named_by_its_place", *changes)), ([], []))
        self.assertEqual(judged(*self.after("found_selector_named_by_its_place", *changes, ("wire e -> #h ", "wire e -> #h.0 "))), ([osc_routes.LONGER], []))


class Programs(unittest.TestCase):
    def test_a_program_is_read_with_its_entries_and_keeps_them_when_nothing_moves(self):
        for index in range(40):
            text = osc_gen.program("test", index)
            text = osc_gen.with_layout(text, "test", index)
            wires = read(text)
            self.assertTrue(all(isinstance(wires.designated(entry), frozenset) for entry in wires.function.wires), text)
            self.assertEqual(kinds(text, [], None, text), [], text)

    def test_the_programs_written_by_hand(self):
        for name, text, params in osc_cases.CASES:
            program = osc_judge.Program(osc_lang.read(osc_gen.tagged(text)))
            osc_gen.command_of(params, program)
            wires = osc_routes.Wires(program.function, program.model)
            self.assertTrue(all(isinstance(wires.designated(entry), frozenset) for entry in wires.function.wires), name)

    def test_a_node_goes_into_a_namesake_of_the_reader_of_an_entry(self):
        """The programs written for it have the shape, and the generator makes some by itself."""

        def shapes(text, chosen):
            program = osc_judge.Program(osc_lang.read(text))
            wires = osc_routes.Wires(program.function, program.model)
            return [mark.split("; ")[1] for one in chosen(program) for mark in osc_gen.marks(program, wires, one) if mark.startswith("into a namesake")]

        for name, text, params in osc_cases.CASES:
            if name.startswith("input_"):
                why = "has the name of the value" if name.startswith("input_x_") else "settles it"
                self.assertEqual(shapes(osc_gen.tagged(text), lambda program: [osc_gen.command_of(params, program)]), [f"the input of the reader {why}"], name)
        text = osc_gen.with_layout(osc_gen.program("1023", 1668), "1023", "g01668")
        self.assertIn("the input of the reader settles it", shapes(text, lambda program: osc_gen.commands(program, "1023", "g01668", 3)))


if __name__ == "__main__":
    unittest.main()
