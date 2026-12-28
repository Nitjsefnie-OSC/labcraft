//! What comes with the node that quick insertion adds (notation 2.6): where a branch dropped on the empty canvas starts
//! (#1163), and the frame of a node beside the one selected (#1164). Expected by hand from notation 2.4 and 2.6.

use super::*;
use crate::quick::Bends;

/// A branch of `a -> y.x`, from the middle of its vertical, dropped on the empty canvas at both sides of it: it starts at its
/// junction, on the grid of 8, then across for 16 toward the node, as a branch to a terminal does (notation 2.4). Space
/// while it is drawn keeps the same.
#[test]
fn a_branch_dropped_on_the_empty_canvas_starts_where_its_drag_did() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.abs(x)\n    y = core.neg(a)\n}\n\nlayout {\n    node a at (96, 40)\n    node y at (320, 240)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (_, group) = menus::on_wire_named(&drawn, "a -> y.x");
    let path = &drawn.groups[group].wire.as_ref().unwrap().readers[0].1;
    let vertical = path.windows(2).find(|pair| pair[0].0 == pair[1].0 && (pair[0].1 - pair[1].1).abs() > 8_000).unwrap();
    let at = Pos2::new(vertical[0].0 as f32, (vertical[0].1 + vertical[1].1) as f32 / 2.0) / 100.0;
    let origin = drawn.bodies[0].origin;
    let framed = |at: Pos2| at - Vec2::new(origin.0 as f32, origin.1 as f32) / 100.0;
    let (x, y) = (framed(at).x.round() as i64, (framed(at).y / 8.0).round() as i64 * 8);
    for (by, across) in [(64.0, 16), (-64.0, -16)] {
        let to = at + Vec2::new(by, 48.0);
        let expected = Some(Bends { value: "a".to_owned(), frames: vec![(None, vec![(x, y), (x + across, y)])], left_out: 0 });
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = drag_holding(&ctx, &mut canvas, (at, to), 0.2, egui::Modifiers::ALT, &Shown::default());
        let [Intent::QuickInsert(quick)] = intents.as_slice() else { panic!("{intents:?}") };
        assert!(matches!(&quick.source, Source::Terminal { name, .. } if name == "a"), "{:?}", quick.source);
        assert_eq!(quick.bends, expected, "dropped {by} across");

        let mut under_way = wiring::Wiring::branch(&drawn, group, at, 1.0).unwrap();
        (under_way.at, under_way.pointer) = (to, true);
        canvas.wiring = Some(under_way);
        assert_eq!(canvas.quick_insert(&Shown::default(), true, None).unwrap().bends, expected, "Space {by} across");
    }
}

/// Space on a loop whose value goes nowhere: `x`, which it gives its body, is no output of it, so nothing is wired, and the
/// node falls beside the loop.
#[test]
fn space_on_a_loop_without_an_output_wires_nothing() {
    let text = "labcraft 1\n\nuse core\n\nfn main(k: f64, xs: [f64]) -> (z: f64) {\n    #all: _ = for x in xs {\n        t = core.abs(x)\n    }\n    z = core.abs(k)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (_, mut canvas) = canvas_of(&drawn);
    let all = showing(&selecting(&["#all"], &[], &[]));
    assert_eq!(canvas.index.find(&drawn, &all.selection).nodes.len(), 1, "the loop is selected");
    let quick = canvas.quick_insert(&all, true, None).unwrap();
    assert_eq!((quick.source, quick.within.inside), (Source::Nothing, None));
}
