//! The preview of a structure put around nodes (notation 2.7, "A structure in two points"), where a line gives a second name to a
//! wire (`k = x`, R-4). What is written has a notch or an output for each value that crosses its edge, which shows what that line
//! reads, `x` (notation 5): the size previewed is that of the program that reads `x` with no second name.

use std::collections::BTreeSet;

use super::drawing_of;
use crate::{Head, StructureKind, surrounding};

/// The corner and the size, in units, of a `for` drawn from one corner of the node `name` to the other.
fn around(main: &str, name: &str) -> ((i64, i64), (i64, i64)) {
    let drawing = drawing_of(main);
    let at = drawing.placed.iter().position(|placed| placed.name == name).unwrap_or_else(|| panic!("no node {name}"));
    let node = &drawing.placed[at];
    let head = Head::of_a_hole(StructureKind::For, &BTreeSet::new());
    let seen = surrounding(&drawing, &head, node.body, (node.x, node.y), (node.x + node.width, node.y + node.height)).unwrap();
    assert_eq!(seen.nodes, [at], "{main}");
    (seen.at(), seen.size())
}

/// Each program with a second name `k` and without it, with an outer `k` and with none: `k` read by the node surrounded, by a node
/// inside the structure surrounded, which holds the line too, and outside the node surrounded, which gives its value.
#[test]
fn a_structure_around_nodes_counts_a_value_read_by_a_second_name() {
    let in_an_arm = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64) {
OUTER    y = match on {
        true => {
LINES            yield 0.0
        }
        false => yield x
    }
}

layout {
    node b at (160, 160)
PLACED}
";
    let one = in_an_arm.replace("PLACED", "");
    let read = one.replace("LINES", "            k = x\n            b = core.abs(k)\n");
    let read_alone = one.replace("LINES", "            b = core.abs(x)\n");
    let two = in_an_arm.replace("PLACED", "    node c at (400, 160)\n");
    let given = two.replace("LINES", "            b = core.abs(x)\n            k = b\n            c = core.neg(k)\n");
    let given_alone = two.replace("LINES", "            b = core.abs(x)\n            c = core.neg(b)\n");
    let held = "labcraft 1

use core

fn main(x: f64) -> (y: [f64]) {
OUTER    y = for i in 0..3 {
        k = x
        b = core.abs(k)
        collect b
    }
}

layout {
    node y at (160, 160)
}
";
    let held_alone = held.replace("        k = x\n        b = core.abs(k)\n", "        b = core.abs(x)\n");
    let mut differ = Vec::new();
    for outer in ["", "    k = core.neg(x)\n"] {
        for (named, alone, node) in [(read.as_str(), &read_alone, "b"), (given.as_str(), &given_alone, "b"), (held, &held_alone, "y")] {
            let (named, alone) = (named.replace("OUTER", outer), alone.replace("OUTER", outer));
            let (found, expected) = (around(&named, node), around(&alone, node));
            if found != expected {
                differ.push(format!("{named}previewed {found:?}, without `k` {expected:?}\n"));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
