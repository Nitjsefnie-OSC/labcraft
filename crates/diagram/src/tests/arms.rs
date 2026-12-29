//! The SVG of a drawing in tabs (`docs/cli.md`, 7.2, `--arms tabs`; notation 5.2): the tabs of each structure, and what one
//! of its arms holds. What each picture has is worked out by hand from the text of its program.

use std::collections::HashMap;

use super::{ICON_OF_F, checked, drawing_seen};
use crate::{Drawing, Overlay, Theme, ViewState, mark, svg, svg_of_values, svg_with};

/// A `match` of two arms, each with a node; the icon is that of `f`, which the second alone calls.
const TWO: &str = "labcraft 1

fn main(n: i32, x: f64) -> (y: f64) {
    y = match n {
        10 => {
            a = g(x)
            yield a
        }
        _ => {
            b = f(x)
            yield b
        }
    }
}
";

/// An `events` and a `handle`, each of two arms, and a `match` in the first arm of another.
const EACH: &str = "labcraft 1

use core
use time

fn main(k: notifier<bool>, n: i32, m: i32, x: f64, err: error) -> (u: f64, v: f64, w: f64) {
    u = events {
        k => {
            a = core.neg(x)
            yield a
        }
        timeout 1 s => {
            b = core.neg(x)
            yield b
        }
    }
    e1 = time.wait(1 ms, err: err)
    v = handle e1 {
        ok => {
            c = core.neg(x)
            yield c
        }
        _ => {
            d = core.neg(x)
            yield d
        }
    }
    w = match n {
        10 => {
            z = match m {
                20 => {
                    f = core.neg(x)
                    yield f
                }
                _ => {
                    g = core.neg(x)
                    yield g
                }
            }
            yield z
        }
        _ => {
            h = core.neg(x)
            yield h
        }
    }
}
";

fn in_tabs(files: &[(&str, &str)], codes: &[&str]) -> Drawing {
    drawing_seen(files, codes, &ViewState { tabs: true, ..ViewState::default() })
}

/// Which of the nodes `names` an SVG has.
fn nodes<'a>(svg: &str, names: &[&'a str]) -> Vec<&'a str> {
    names.iter().copied().filter(|name| svg.contains(&format!("<g data-node=\"{name}\">"))).collect()
}

fn says(svg: &str, text: &str) -> bool {
    svg.contains(&format!(">{text}</text>"))
}

/// The titles of both arms, and the nodes and the icon of one: the first, or the one that a run took.
#[test]
fn an_svg_in_tabs_has_the_titles_of_the_arms_and_the_nodes_of_one() {
    let files = [("main.lcf", TWO), ("f.lcf", ICON_OF_F), ("g.lcf", "labcraft 1\n\nfn g(x: f64) -> (y: f64) {\n    y = x\n}\n")];
    let drawing = in_tabs(&files, &[]);
    let every_arm = drawing_seen(&files, &[], &ViewState::default());
    let took = Overlay { taken: [(drawing.arms[0].structure.clone(), 1)].into(), ..Overlay::default() };
    for (svg, shown, icons) in [
        (svg(&every_arm, Theme::Both), &["a", "b"][..], 1),
        (svg(&drawing, Theme::Both), &["a"][..], 0),
        (svg_with(&drawing, Some(&took), Theme::Both), &["b"][..], 1),
    ] {
        assert_eq!(nodes(&svg, &["a", "b"]), shown, "{svg}");
        assert!(says(&svg, "10") && says(&svg, "other"), "{svg}");
        assert_eq!((svg.matches("<symbol ").count(), svg.matches("<use href=\"#icon-").count()), (icons, icons), "{svg}");
    }
}

/// Each structure shows the arm chosen for its key, the first by default; one inside an arm that does not show has nothing,
/// not even its tabs.
#[test]
fn each_structure_in_tabs_shows_the_arm_chosen_for_it() {
    let drawing = in_tabs(&[("main.lcf", EACH)], &[]);
    let key = |name: &str| drawing.placed.iter().find(|placed| placed.name == name).unwrap().key.clone();
    let of = |arms: &[(&str, usize)]| {
        let arms: HashMap<String, usize> = arms.iter().map(|&(name, arm)| (key(name), arm)).collect();
        svg_of_values(&drawing, None, &arms, false)
    };
    for (arms, shown, inner) in [
        (&[][..], &["a", "c", "f", "z"][..], true),
        (&[("u", 1), ("v", 1), ("z", 1)], &["b", "d", "g", "z"], true),
        (&[("w", 1), ("z", 1)], &["a", "c", "h"], false),
        // An arm that the structure does not have: the first.
        (&[("u", 2)], &["a", "c", "f", "z"], true),
    ] {
        let svg = of(arms);
        assert_eq!(nodes(&svg, &["a", "b", "c", "d", "f", "g", "h", "z"]), shown, "{arms:?}: {svg}");
        assert_eq!(says(&svg, "20"), inner, "{arms:?}: {svg}");
        for title in ["k", "timeout 1 s", "ok", "10"] {
            assert!(says(&svg, title), "{arms:?}, {title}: {svg}");
        }
    }
}

/// The mark of an error shows with the arm that holds what it marks: the wire of `c`, in amperes, added to volts in the
/// second.
#[test]
fn a_mark_shows_with_its_arm() {
    let main = "labcraft 1\n\nuse core\n\nfn main(n: i32, x: f64[V], c: f64[A]) -> (y: f64[V]) {\n    y = match n {\n        10 => yield x\n        _ => {\n            b = core.add(x, c)\n            yield b\n        }\n    }\n}\n";
    let mut drawing = in_tabs(&[("main.lcf", main)], &["LC3002"]);
    mark(&mut drawing, checked(&[("main.lcf", main)]).0.report.diagnostics());
    let structure = drawing.arms[0].structure.clone();
    for (arm, marks) in [(0, 0), (1, 1)] {
        let svg = svg_of_values(&drawing, None, &[(structure.clone(), arm)].into(), false);
        assert_eq!(svg.matches("<g data-code=\"LC3002\">").count(), marks, "arm {arm}: {svg}");
    }
}
