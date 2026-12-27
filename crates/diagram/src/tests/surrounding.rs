//! The preview of a structure put around nodes (notation 2.7, "A structure in two points"), where a node reads a wire by a second
//! name (`k = x`, R-4): what is written has a notch for that name, whether an outer value has the name too or not.

use std::collections::BTreeSet;

use super::drawing_of;
use crate::{Head, StructureKind, surrounding};

/// `b` reads `k`, or `x` with no second name. The names are as wide as each other, so a `for` drawn from one corner of `b` to the
/// other has the same corner and the same size around both.
#[test]
fn a_structure_around_a_node_has_a_notch_for_a_second_name() {
    let around = |outer: &str, lines: &str| {
        let main = format!(
            "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {{\n{outer}    y = match on {{\n        true => {{\n{lines}            yield 0.0\n        }}\n        false => yield x\n    }}\n}}\n\nlayout {{\n    node b at (160, 160)\n}}\n"
        );
        let drawing = drawing_of(&main);
        let at = drawing.placed.iter().position(|placed| placed.name == "b").unwrap();
        let node = &drawing.placed[at];
        let head = Head::of_a_hole(StructureKind::For, &BTreeSet::new());
        let seen = surrounding(&drawing, &head, node.body, (node.x, node.y), (node.x + node.width, node.y + node.height)).unwrap();
        assert_eq!(seen.nodes, [at], "{main}");
        (seen.at(), seen.size())
    };
    let named = "            k = x\n            b = core.abs(k)\n";
    let alone = "            b = core.abs(x)\n";
    let found = ["", "    k = core.neg(x)\n"].map(|outer| around(outer, named));
    assert_eq!(found, [around("", alone); 2], "with no outer `k`, and with one");
}

/// A `for` around `b` alone, which nothing reads: the terminals of its edges are those of its clause and of the values that enter. Notation 10: the
/// title takes 24 and the pads 16 above and 16 below, and each terminal takes a place of 24, with one place more beside a node. So the
/// `for` is 56 + 24 × 3 = 128 high for one value, and 56 + 24 × 4 = 152 for two, the second one read by an array too.
#[test]
fn a_structure_around_a_node_has_a_notch_for_each_value_of_an_array() {
    let high = |values: &str| {
        let drawing =
            drawing_of(&format!("labcraft 1\n\nuse array\n\nfn main(x: f64, k: f64) -> (y: f64) {{\n    b = array.sum([{values}])\n    y = k\n}}\n"));
        let node = drawing.placed.iter().find(|placed| placed.name == "b").unwrap();
        let head = Head::of_a_hole(StructureKind::For, &BTreeSet::new());
        surrounding(&drawing, &head, 0, (node.x, node.y), (node.x + node.width, node.y + node.height)).unwrap().size().1
    };
    assert_eq!(["x, 2.0", "x, x", "x, k"].map(high), [128, 128, 152]);
}
