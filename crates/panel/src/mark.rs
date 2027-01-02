//! The mark of an element that shows an input or an output of its function (ide.md 3): that terminal as the frame of the
//! diagram draws it, with its square (notation 5), outside the element, at the middle of the height of what holds its value.

use kit_i18n::{tf, tl};
use labcraft_diagram::{Paint, Shape as Drawn};

use crate::Element;
use crate::list::{Align, Area, Point, Shape, Stroke, Token, point, stroke};
use crate::widgets::value_area;

/// What `element` is to its function, as the hover, its name for AccessKit and the `Inspector` say it: the input or the output that it shows, or
/// that it is live (spec 10).
pub fn says(element: &Element) -> String {
    let name = &element.name;
    match (element.terminal.is_empty(), element.control) {
        (true, _) => tl!("Live: read and written by the diagram").to_owned(),
        (false, true) => tf!("Shows the input `{name}`", name),
        (false, false) => tf!("Shows the output `{name}`", name),
    }
}

/// Where a mark is in the box of its element: its edge, its height, and its scale.
struct Place {
    edge: f32,
    middle: f32,
    scale: f32,
}

/// The square of a mark at its full size, which comes first in the terminal and is the farthest out.
pub(crate) struct Square {
    /// How far it goes from the edge of the element, and the space that it leaves there.
    pub out: f64,
    pub clear: f64,
    /// The height of its middle on the panel, and the half of its own height.
    pub middle: f64,
    pub half: f64,
}

impl Square {
    /// None for a live element.
    pub(crate) fn of(element: &Element) -> Option<Square> {
        let Some(Drawn::Rect { x, width, height, .. }) = element.terminal.first() else { return None };
        let out = if element.control { -x } else { x + width };
        let units = |hundredths: i64| hundredths as f64 / 100.0;
        let middle = element.place.y as f64 + f64::from(value_area(element).center().y);
        Some(Square { out: units(out), clear: units(out - width), middle, half: units(*height) / 2.0 })
    }
}

/// The mark of `element` at this `scale` ([`crate::room::scales`]), from the top-left corner of its box; nothing for a live one, or at 0.
pub(crate) fn mark(element: &Element, scale: f32) -> Vec<Shape> {
    if scale <= 0.0 {
        return Vec::new();
    }
    let edge = if element.control { 0.0 } else { element.place.size.width as f32 };
    let place = Place { edge, middle: value_area(element).center().y, scale };
    element.terminal.iter().flat_map(|shape| place.converted(shape)).collect()
}

impl Place {
    /// Hundredths of a unit in units.
    fn units(&self, hundredths: i64) -> f32 {
        hundredths as f32 / 100.0 * self.scale
    }

    fn at(&self, (x, y): (i64, i64)) -> Point {
        point(self.edge + self.units(x), self.middle + self.units(y))
    }

    /// A shape of a terminal in the shapes of the panel: nothing for one that no terminal has.
    fn converted(&self, shape: &Drawn) -> Vec<Shape> {
        let fill = |paint: &Paint| paint.fill_token();
        let line = |paint: &Paint| -> Option<Stroke> { paint.stroke_token().map(|token| stroke(token, self.units(paint.width))) };
        match shape {
            Drawn::Circle { x, y, radius, paint } => {
                vec![Shape::Circle { center: self.at((*x, *y)), radius: self.units(*radius), fill: fill(paint), stroke: line(paint) }]
            }
            Drawn::Rect { x, y, width, height, radius, paint } => {
                let corner = self.at((*x, *y));
                let area = Area { x: corner.x, y: corner.y, width: self.units(*width), height: self.units(*height) };
                vec![Shape::Rect { area, radius: self.units(*radius), fill: fill(paint), stroke: line(paint) }]
            }
            Drawn::Poly { points, closed: false, paint } => {
                line(paint).map(|stroke| Shape::Polyline { points: self.all(points), stroke }).into_iter().collect()
            }
            Drawn::Poly { points, closed: true, paint } => fill(paint).map(|token| self.filled(points, token)).unwrap_or_default(),
            // `ƒ`, whose ink the diagram centres on its terminal.
            Drawn::Text { x, y, size, width, runs, .. } => {
                let size = self.units(i64::from(*size));
                let anchor = Point { y: self.middle, ..self.at((x + width / 2, *y)) };
                let text = |run: &labcraft_diagram::Run| Shape::Text {
                    anchor,
                    align: Align::Middle,
                    size,
                    token: run.token,
                    text: run.text.clone(),
                    width: size,
                };
                runs.iter().map(text).collect()
            }
            Drawn::Outline { .. } | Drawn::Icon { .. } | Drawn::Wire { .. } => Vec::new(),
        }
    }

    fn all(&self, points: &[(i64, i64)]) -> Vec<Point> {
        points.iter().map(|point| self.at(*point)).collect()
    }

    /// A polygon filled, whole or, hollow at its last point as the chevron of an error is, in triangles from that point: egui fills a
    /// convex one.
    fn filled(&self, points: &[(i64, i64)], token: Token) -> Vec<Shape> {
        let polygon = |points: &[(i64, i64)]| Shape::Polygon { points: self.all(points), fill: token };
        let Some((&hollow, others)) = points.split_last().filter(|_| !convex(points)) else { return vec![polygon(points)] };
        others.iter().zip(others.iter().skip(1)).map(|(&from, &to)| polygon(&[hollow, from, to])).collect()
    }
}

/// Whether a polygon turns the same way at each of its corners.
fn convex(points: &[(i64, i64)]) -> bool {
    let corners = points.iter().zip(points.iter().cycle().skip(1)).zip(points.iter().cycle().skip(2));
    let turns = corners.map(|((a, b), c)| ((b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)).signum());
    let (least, most) = turns.fold((0, 0), |(least, most), turn| (turn.min(least), turn.max(most)));
    least == 0 || most == 0
}
