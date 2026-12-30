//! `Export the diagram…` (ide.md 2): the entry, the dialog, what it asks of the app, and what the status bar says after it.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use labcraft_engine::view::export::{Export, Format};

use super::menus::open;
use super::*;

const ENTRY: &str = "Export the diagram…";
const VALUES: &str = "Values of the last run";
const EVERY_ARM: &str = "Every arm";

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

/// The color of the circle of a choice not taken, of the box and of the outline of a button, in the order drawn.
fn edges(shape: &egui::Shape, found: &mut Vec<egui::Color32>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| edges(shape, found)),
        egui::Shape::Circle(circle) if circle.stroke.width > 0.0 => found.push(circle.stroke.color),
        egui::Shape::Rect(rect) if rect.stroke.width > 0.0 => found.push(rect.stroke.color),
        _ => {}
    }
}

/// The circles, the box and the buttons of a dialog have an edge that is seen on its ground, in the dark theme too.
#[test]
fn the_controls_of_a_dialog_have_an_edge_that_is_seen() {
    use kit_shell::theme::{Look, Tokens};
    /// The name of its pictures, the way to it in the menus, and its controls.
    type Dialog = (&'static str, &'static [&'static str], &'static [(&'static str, Role)]);
    let dialogs: [Dialog; 2] = [
        ("export", &["File", ENTRY], &[("SVG", Role::RadioButton), ("Cancel", Role::Button), ("Export…", Role::Button)]),
        ("about", &["Help", "About LabCraft"], &[("See it on the web", Role::Button), ("Close", Role::Button)]),
    ];
    for theme in ["light", "dark"] {
        for (name, path, controls) in dialogs {
            let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
            open(&mut harness, path);
            shot(&mut harness, &format!("{name}-{theme}"));
            let tokens = Tokens::new(Look::Studio, theme == "dark");
            for (label, role) in controls {
                let control = with_role(&harness, label, *role).unwrap().rect().expand(1.0);
                let mut found = Vec::new();
                for clipped in &harness.output().shapes {
                    if control.contains_rect(clipped.shape.visual_bounding_rect()) {
                        edges(&clipped.shape, &mut found);
                    }
                }
                assert!(found.contains(&tokens.edge), "{label}, {theme}: {found:?}");
            }
        }
    }
}

/// The format and the theme chosen are kept for the next export, and no run is shown here, so its values are greyed.
#[test]
fn the_dialog_asks_the_app_for_the_picture_of_the_function_shown() {
    let mut harness = harness(fake());
    open(&mut harness, &["File", ENTRY]);
    assert!(with_role(&harness, VALUES, Role::CheckBox).unwrap().accesskit_node().is_disabled());
    shot(&mut harness, "export");
    click_role(&mut harness, "Export…", Role::Button);
    let mut asked = vec![Outward::ExportDiagram("main".to_owned(), Export { format: Format::Png, dark: false, values: false, tabs: false })];
    assert_eq!(harness.state().outward, asked);
    harness.state_mut().ide.ask("ide.export_diagram");
    steps(&mut harness, 3);
    click_role(&mut harness, "SVG", Role::RadioButton);
    click_role(&mut harness, "Dark", Role::RadioButton);
    click_role(&mut harness, "Export…", Role::Button);
    asked.push(Outward::ExportDiagram("main".to_owned(), Export { format: Format::Svg, dark: true, values: false, tabs: false }));
    assert_eq!(harness.state().outward, asked);
    assert!(harness.state().ide.prefs().export_dark && harness.state().ide.prefs().export_svg);
    harness.state_mut().ide.ask("ide.export_diagram");
    steps(&mut harness, 3);
    click_role(&mut harness, "Cancel", Role::Button);
    assert!(with_role(&harness, "Dark", Role::RadioButton).is_none(), "the dialog closed");
    assert_eq!(harness.state().outward, asked);
    for (result, said) in [
        (Ok(json!({ "written": "/x/main.svg" })), "Exported to `/x/main.svg`"),
        (Ok(json!({ "written": "/x/main.png", "scale": 2.0 })), "Exported to `/x/main.png`"),
        (
            Ok(json!({ "written": "/x/wide.png", "scale": 0.512 })),
            "Exported to `/x/wide.png`, at 0.51 pixels for a unit instead of 2: the diagram is too large for more",
        ),
        (Err(labcraft_engine::CommandError::new("file.unwritable", "`/y/main.svg` cannot be written: no")), "`/y/main.svg` cannot be written: no"),
    ] {
        harness.state_mut().ide.exporting(labcraft_ide::Reply::ready(result));
        steps(&mut harness, 3);
        assert!(says(&harness, said), "{said}");
    }
}

/// Without `Every arm`, the picture has the arm that the canvas shows, here the second, whose tab was clicked; with it, both. The
/// box is on each time the dialog opens.
#[test]
fn the_picture_has_every_arm_or_the_one_that_the_canvas_shows() {
    let second = super::arms::with_arm("timeout 1 s => {\n            late = core.neg(3.0)\n            yield late\n        }");
    let mut harness = super::arms::on(&second, Prefs::default());
    let (tab, _) = super::arms::tabs(&harness);
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 4);
    let mut export = |every_arm: bool| {
        harness.state_mut().ide.ask("ide.export_diagram");
        steps(&mut harness, 3);
        click_role(&mut harness, "SVG", Role::RadioButton);
        if !every_arm {
            click_role(&mut harness, EVERY_ARM, Role::CheckBox);
        }
        shot(&mut harness, if every_arm { "export-every-arm" } else { "export-one-arm" });
        click_role(&mut harness, "Export…", Role::Button);
        let Some(Outward::ExportDiagram(function, export)) = harness.state_mut().outward.pop() else { panic!("nothing is exported") };
        assert_eq!(export.tabs, !every_arm);
        harness.state().host.session.borrow_mut().export_at(&function, std::path::Path::new("/p/picture.svg"), export).unwrap();
        let svg = String::from_utf8(harness.state().host.memory.get("/p/picture.svg").unwrap()).unwrap();
        ["twice", "late"].map(|node| svg.contains(&format!("<g data-node=\"{node}\">")))
    };
    assert_eq!(export(false), [false, true]);
    assert_eq!(export(true), [true, true]);
}

/// Greyed for a function that does not draw and on the web page, and the command says why.
#[test]
fn the_entry_is_greyed_where_nothing_can_be_exported() {
    let refused = |harness: &mut Harness<'_, State>, why: &str| {
        harness.state_mut().ide.ask("ide.export_diagram");
        steps(harness, 3);
        assert!(says(harness, &format!("Export the diagram: {why}")), "{why}");
        open(harness, &["File"]);
        assert!(menu_item(harness, ENTRY).unwrap().accesskit_node().is_disabled(), "{why}");
        assert!(harness.state().outward.is_empty());
    };
    let twice = "labcraft 1\n\nfn broken(x: f64) -> (y: f64) {\n    y = x\n    x = 1.0\n}\n";
    let mut broken = harness(fake_with(&[("/p/broken.lcf", twice)]));
    broken.state().host.send("view.show_function", json!({ "function": "broken" })).take().unwrap().unwrap();
    steps(&mut broken, 4);
    refused(&mut broken, "This function does not draw now");
    let mut web = harness(fake());
    web.state_mut().start.in_memory = true;
    steps(&mut web, 3);
    refused(&mut web, "The desktop app exports a diagram");
}
