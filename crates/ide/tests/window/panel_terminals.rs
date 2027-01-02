//! The panel and the diagram of one function beside each other (notation 3.1, ide.md 3): an element says what it is to the function, and
//! what is selected on one side lights on the other, where Delete takes nothing. What is expected is written by hand from the documents.

use super::*;

/// `level` is read live at two places, `limit` once as the call starts; `y` is written for the caller, and no element shows `z`.
const BENCH: &str = "labcraft 1

use core
use ui

fn bench(limit: f64) -> (y: f64, z: f64) {
    a = ui.get(level)
    b = ui.get(level)
    y = core.add(a, limit)
    z = core.mul(b, 2.0)
}

panel {
    control level: numeric(default: 1.0)
    control limit: numeric
    indicator y: numeric
}
";

const LEVEL: &str = "level. Live: read and written by the diagram";

fn bench(theme: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[("/p/bench.lcf", BENCH)]), prefs_with("appearance.theme", json!(theme)));
    harness.set_size(egui::vec2(1400.0, 800.0));
    for (id, params) in [
        ("view.show_function", json!({ "function": "bench" })),
        ("view.set_view", json!({ "function": "bench", "view": "panel", "split": "diagram" })),
    ] {
        harness.state().host.send(id, params).take().unwrap().unwrap();
    }
    steps(&mut harness, 6);
    harness
}

fn select(harness: &mut Harness<'_, State>, what: Value) {
    let mut params = json!({ "function": "bench" });
    params.as_object_mut().unwrap().extend(what.as_object().unwrap().clone());
    harness.state().host.send("view.select", params).take().unwrap().unwrap();
    steps(harness, 4);
}

/// What is selected in the window of `bench`: nodes, then elements.
fn selected(harness: &Harness<'_, State>) -> (Vec<String>, Vec<String>) {
    let view = harness.state().host.snapshot().view;
    view.window_of("bench").map(|window| (window.selection.nodes.clone(), window.selection.elements.clone())).unwrap_or_default()
}

/// The outlines in the colour of a selection whose middle is in `area`.
fn outlines_in(harness: &Harness<'_, State>, area: egui::Rect) -> usize {
    let theme = if harness.ctx.theme() == egui::Theme::Dark { labcraft_panel::Theme::Dark } else { labcraft_panel::Theme::Light };
    let color = theme.color("select.stroke");
    let outlined = |shape: &egui::Shape| matches!(shape, egui::Shape::Rect(shape) if shape.stroke.width > 0.0 && shape.stroke.color == color && area.contains(shape.rect.center()));
    harness.output().shapes.iter().filter(|clipped| outlined(&clipped.shape)).count()
}

fn named(harness: &Harness<'_, State>, name: &'static str) -> bool {
    harness.query_all(By::new().predicate(move |node| node.label().as_deref() == Some(name))).next().is_some()
}

/// Each element says whether it is an input, an output or live, and the `Inspector` says it of both sides. An input taken out of the
/// signature leaves a live element.
#[test]
fn an_element_says_what_it_is_to_the_function() {
    let mut harness = bench("light");
    for name in [LEVEL, "limit. Shows the input `limit`", "y. Shows the output `y`"] {
        assert!(named(&harness, name), "{name}");
    }
    for (what, field) in [
        (json!({ "elements": ["level"] }), "Live: read and written by the diagram"),
        (json!({ "elements": ["limit"] }), "Shows the input `limit`"),
        (json!({ "terminals": ["output y"] }), "Shown by `y` (numeric)"),
        (json!({ "terminals": ["output z"] }), "No element shows it"),
    ] {
        select(&mut harness, what);
        assert!(harness.query_by_label(field).is_some(), "{field}");
    }
    let removed = harness.state().host.session.borrow_mut().execute("signature.remove", &json!({ "file": "bench.lcf", "terminal": "input limit" }));
    assert!(removed.is_ok(), "{removed:?}");
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert!(named(&harness, "limit. Live: read and written by the diagram"));
}

/// An element selected lights the two nodes that read it, which are not selected: Delete takes the element and leaves them.
#[test]
fn an_element_selected_lights_its_nodes_and_delete_takes_it_alone() {
    for theme in ["light", "dark"] {
        let mut harness = bench(theme);
        shot(&mut harness, &format!("panel-terminals-{theme}"));
        let canvas = harness.get_by_label("Diagram of bench").rect();
        assert_eq!(outlines_in(&harness, canvas), 0);
        let level = element_rect(&harness, "level");
        click(&mut harness, level.center());
        harness.hover_at(egui::pos2(level.center().x, canvas.bottom() - 20.0));
        steps(&mut harness, 3);
        assert_eq!(selected(&harness), (Vec::new(), vec!["level".to_owned()]));
        assert_eq!(outlines_in(&harness, canvas), 2, "{theme}");
        shot(&mut harness, &format!("panel-element-lights-{theme}"));
        harness.key_press(Key::Delete);
        steps(&mut harness, 4);
        let text = text_of(&harness, "/p/bench.lcf");
        assert!(!text.contains("control level") && text.contains("    a = ui.get(level)\n    b = ui.get(level)\n"), "{text}");
    }
}

/// A node selected lights the element that it reads, which is not selected: Delete takes the node and leaves it. An input lights the
/// element that shows it.
#[test]
fn a_node_selected_lights_its_element_and_delete_takes_it_alone() {
    for theme in ["light", "dark"] {
        let mut harness = bench(theme);
        let panel = element_rect(&harness, "level").union(element_rect(&harness, "y")).expand(8.0);
        let (at, _) = canvas_element(&harness, "a, ui.get level");
        click(&mut harness, at);
        assert_eq!(selected(&harness), (vec!["a".to_owned()], Vec::new()));
        assert_eq!(outlines_in(&harness, element_rect(&harness, "level")), 1, "{theme}");
        assert_eq!(outlines_in(&harness, panel), 1, "{theme}");
        shot(&mut harness, &format!("panel-node-lights-{theme}"));
        harness.key_press(Key::Delete);
        steps(&mut harness, 4);
        let text = text_of(&harness, "/p/bench.lcf");
        assert!(text.contains("control level") && !text.contains("a = ui.get(level)"), "{text}");
        select(&mut harness, json!({ "terminals": ["input limit"] }));
        assert_eq!(outlines_in(&harness, element_rect(&harness, "limit")), 1, "{theme}");
        assert_eq!(outlines_in(&harness, panel), 1, "{theme}");
    }
}

/// Whether the square of the mark of this element is painted: in the colour of a number, 10 from its left edge for a control or from its
/// right edge for an indicator, at the middle of its field, 33 under its top.
fn has_mark(harness: &Harness<'_, State>, name: &'static str, control: bool) -> bool {
    let element = element_rect(harness, name);
    let at = egui::pos2(if control { element.left() - 10.0 } else { element.right() + 10.0 }, element.top() + 33.0);
    let number = labcraft_panel::Theme::Light.color("type.number");
    let is_square = |shape: &egui::Shape| matches!(shape, egui::Shape::Rect(shape) if shape.fill == number && shape.rect.contains(at));
    harness.output().shapes.iter().any(|clipped| is_square(&clipped.shape))
}

/// ide.md 3: what an element is to the function shows while the view edits. During a run its mark and the words are gone, and an element
/// that was selected lights nothing on the diagram beside; the operator window shows neither.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn a_run_and_the_operator_window_show_no_marks() {
    let text = LIVE
        .replace("fn live()", "fn live(pace: f64 = 2.0)")
        .replace("core.add(i, 1.0)", "core.add(i, pace)")
        .replace("    control stop", "    control pace: numeric\n    indicator n: numeric\n    control stop");
    let project = || fake_on(&[("/p/live.lcf", &text)], Arc::new(Real(std::time::Instant::now())));
    let mut harness = harness_with(project(), prefs_with("appearance.theme", json!("light")));
    for (id, params) in [
        ("view.show_function", json!({ "function": "live" })),
        ("view.set_view", json!({ "function": "live", "view": "panel", "split": "diagram" })),
        ("view.select", json!({ "function": "live", "elements": ["count"] })),
    ] {
        harness.state().host.send(id, params).take().unwrap().unwrap();
    }
    steps(&mut harness, 6);
    let canvas = harness.get_by_label("Diagram of live").rect();
    assert!(named(&harness, "pace. Shows the input `pace`") && named(&harness, "n. Shows the output `n`"));
    assert!(has_mark(&harness, "pace", true) && has_mark(&harness, "n", false));
    assert_eq!(outlines_in(&harness, canvas), 1, "the `ui.set` of the element selected");

    harness.key_press(Key::F5);
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        if spoken(&harness, "count").is_some_and(|count| count != "0.0") {
            break;
        }
    }
    assert_ne!(spoken(&harness, "count").as_deref(), Some("0.0"), "CONTROL: the panel shows the values of the run");
    assert!(named(&harness, "pace") && named(&harness, "n"), "the names alone");
    assert!(!has_mark(&harness, "pace", true) && !has_mark(&harness, "n", false));
    assert_eq!(outlines_in(&harness, canvas), 0);

    // The operator window, over a window that shows no panel.
    let mut harness = harness_with(project(), prefs_with("appearance.theme", json!("light")));
    harness.state().host.session.borrow_mut().execute("view.operator_window", &json!({ "function": "live" })).unwrap();
    steps(&mut harness, 6);
    assert!(harness.query_by_label_contains("live: operator").is_some(), "the operator window is open");
    assert!(named(&harness, "pace") && named(&harness, "n"), "the names alone");
    assert!(!has_mark(&harness, "pace", true) && !has_mark(&harness, "n", false));
}

/// Throwaway: the pictures of the marks that face each other, at gaps of 40, 24, 16, 8 and 0, and of one mark alone beside a live element.
#[test]
fn facing_marks_pictured() {
    let gaps = [40, 24, 16, 8, 0];
    let mut text = String::from("labcraft 1\n\nuse core\n\nfn facing(");
    text += &gaps.iter().map(|gap| format!("in_{gap}: f64")).collect::<Vec<_>>().join(", ");
    text += ") -> (";
    text += &gaps.iter().map(|gap| format!("out_{gap}: f64, alone_{gap}: f64")).collect::<Vec<_>>().join(", ");
    text += ") {\n";
    for gap in gaps {
        text += &format!("    out_{gap} = core.add(in_{gap}, 1.0)\n    alone_{gap} = core.add(in_{gap}, 2.0)\n");
    }
    text += "}\n\npanel {\n";
    for gap in gaps {
        text += &format!("    indicator out_{gap}: numeric\n    control in_{gap}: numeric\n    indicator alone_{gap}: numeric\n    control live_{gap}: numeric(default: 1.0)\n");
    }
    text += "}\n\nlayout {\n";
    for (row, gap) in gaps.iter().enumerate() {
        let y = row * 56;
        text += &format!("    element out_{gap} at (0, {y})\n    element in_{gap} at ({}, {y})\n", 144 + gap);
        text += &format!("    element alone_{gap} at (400, {y})\n    element live_{gap} at ({}, {y})\n", 544 + gap);
    }
    text += "}\n";
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&[("/p/facing.lcf", &text)]), prefs_with("appearance.theme", json!(theme)));
        harness.set_size(egui::vec2(1280.0, 860.0));
        for (id, params) in [
            ("view.show_function", json!({ "function": "facing" })),
            ("view.set_view", json!({ "function": "facing", "view": "panel" })),
        ] {
            harness.state().host.send(id, params).take().unwrap().unwrap();
        }
        steps(&mut harness, 8);
        shot(&mut harness, &format!("panel-facing-{theme}"));
    }
}
