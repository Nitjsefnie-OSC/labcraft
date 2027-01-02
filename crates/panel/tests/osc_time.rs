//! Throwaway: the median time of a frame of the panel alone, edited, with its elements in one column or in one row.
mod common;

use common::{context, element};
use labcraft_panel::{Panel, Theme};

#[test]
#[allow(clippy::disallowed_methods)]
fn time_of_a_frame() {
    for row in [false, true] {
        for count in [1_000_i64, 4_000, 16_000] {
            for marked in [false, true] {
                let elements: Vec<_> = (0..count)
                    .map(|at| {
                        let mut element = element(&format!("e{at}"), "numeric", true, if row { (at * 176, 0) } else { (0, at * 56) }, None);
                        if marked {
                            let paint = labcraft_diagram::Paint::fill("wire.data");
                            element.terminal =
                                vec![labcraft_diagram::Shape::Rect { x: -1600, y: -600, width: 1200, height: 1200, radius: 240, paint }];
                        }
                        element
                    })
                    .collect();
                let (ctx, mut panel) = (context(), Panel::default());
                let mut times = Vec::new();
                for _ in 0..25 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
                        ..Default::default()
                    };
                    let start = std::time::Instant::now();
                    let _ = ctx.run_ui(input, |ui| {
                        egui::ScrollArea::both().show(ui, |ui| panel.edit(ui, &elements, Theme::Light, (&[], &[]), None, |_, _| false));
                    });
                    times.push(start.elapsed());
                }
                times.sort();
                println!("TIME {} {count} marked={marked} {:?}", if row { "row" } else { "column" }, times[times.len() / 2]);
            }
        }
    }
}
