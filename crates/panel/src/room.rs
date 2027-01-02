//! The room of each mark of a panel (ide.md 3), found for all of them in one pass from top to bottom: a file that a program wrote may hold
//! thousands of elements, in one column or in one row.

use crate::Element;
use crate::mark::Square;

/// The least that a mark is drawn at, a square of 4. Two smaller ones that face each other read as one line between the elements.
const LEAST: f64 = 1.0 / 3.0;

/// What a mark may meet on its right: an element, or a mark that faces it, whose `left` and `right` are both the edge of its own
/// element. It meets the marks whose middle is between `top` and `bottom`.
struct Barrier {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

/// The scale of the mark of each element: the largest, up to 1, at which the mark is in the ground, which goes from `start` to `end`, and is
/// no nearer to another element, or to a mark that faces it, than to its own element. It is 0 for a live element, and where that leaves
/// less than the least.
pub(crate) fn scales(elements: &[&Element], (start, end): (f32, f32)) -> Vec<f32> {
    let squares: Vec<Option<Square>> = elements.iter().map(|element| Square::of(element)).collect();
    let half = squares.iter().flatten().map(|square| square.half).fold(0.0, f64::max);
    let mut scales = vec![0.0; elements.len()];
    for control in [false, true] {
        // The mark of a control is on its left: the panel turned over, it is on the right too.
        let turned = |left: f64, right: f64| if control { (-right, -left) } else { (left, right) };
        let (_, ground) = turned(start.into(), end.into());
        let (mut boxes, mut facing, mut marks, mut own) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (at, (element, square)) in elements.iter().zip(&squares).enumerate() {
            let (x, y) = (element.place.x as f64, element.place.y as f64);
            let (left, right) = turned(x, x + element.place.size.width as f64);
            boxes.push(Barrier { left, right, top: y - half, bottom: y + element.place.size.height as f64 + half });
            let Some(square) = square else { continue };
            if element.control == control {
                marks.push((right, square.middle));
                own.push(at);
            } else {
                facing.push(Barrier { left, right: left, top: square.middle - 2.0 * half, bottom: square.middle + 2.0 * half });
            }
        }
        let (to_box, to_facing) = (nearest(&boxes, &marks, &own), nearest(&facing, &marks, &[]));
        for (((&at, &(edge, _)), element), facing) in own.iter().zip(&marks).zip(to_box).zip(to_facing) {
            let (Some(Some(Square { out, clear, .. })), Some(scale)) = (squares.get(at), scales.get_mut(at)) else { continue };
            // From the edge: the space, the square, the space again before an element; before a mark, then its square and its space.
            let most = ((ground - edge) / out).min((element - edge) / (out + clear)).min((facing - edge) / (2.0 * out + clear)).min(1.0);
            *scale = if most < LEAST { 0.0 } else { most as f32 };
        }
    }
    scales
}

/// For each mark, given by the edge that it is on the right of and the height of its middle, the left side of the nearest barrier that it
/// meets and that goes as far as this edge: on the left of the edge when the barrier covers the place of the mark, infinite when there is
/// none. `own`: which barrier is the element of each mark, and is none to it.
fn nearest(barriers: &[Barrier], marks: &[(f64, f64)], own: &[usize]) -> Vec<f64> {
    // By the right side: the barriers that go as far as an edge are the last ones.
    let mut by_right: Vec<(usize, &Barrier)> = barriers.iter().enumerate().collect();
    by_right.sort_by(|(_, a), (_, b)| a.right.total_cmp(&b.right));
    let mut ranks = vec![0; barriers.len()];
    for (rank, &(at, _)) in by_right.iter().enumerate() {
        if let Some(kept) = ranks.get_mut(at) {
            *kept = rank;
        }
    }
    let mut steps: Vec<(f64, Step)> = Vec::with_capacity(2 * barriers.len() + marks.len());
    for (rank, (_, barrier)) in by_right.iter().enumerate().filter(|(_, (_, barrier))| barrier.top < barrier.bottom) {
        steps.push((barrier.top, Step::Starts { rank, left: barrier.left }));
        steps.push((barrier.bottom, Step::Ends { rank }));
    }
    let mut found = vec![f64::INFINITY; marks.len()];
    for (at, (&(edge, middle), found)) in marks.iter().zip(&mut found).enumerate() {
        let from = by_right.partition_point(|(_, barrier)| barrier.right < edge);
        steps.push((middle, Step::Meets { from, own: own.get(at).and_then(|own| ranks.get(*own)).copied(), found }));
    }
    steps.sort_by(|(a, step), (b, other)| a.total_cmp(b).then(step.order().cmp(&other.order())));
    let mut lefts = Lefts::new(barriers.len());
    for (_, step) in steps {
        match step {
            Step::Ends { rank } => _ = lefts.set(rank, f64::INFINITY),
            Step::Starts { rank, left } => _ = lefts.set(rank, left),
            Step::Meets { from, own, found } => {
                let own = own.map(|rank| (rank, lefts.set(rank, f64::INFINITY)));
                *found = lefts.least_from(from);
                if let Some((rank, left)) = own {
                    lefts.set(rank, left);
                }
            }
        }
    }
    found
}

/// What happens at one height, going down.
enum Step<'a> {
    Ends {
        rank: usize,
    },
    /// A mark, which meets the barriers `from` a rank on, but for its `own` element.
    Meets {
        from: usize,
        own: Option<usize>,
        found: &'a mut f64,
    },
    Starts {
        rank: usize,
        left: f64,
    },
}

impl Step<'_> {
    /// At one height a barrier ends first and starts last: a mark that it only touches does not meet it.
    fn order(&self) -> u8 {
        match self {
            Step::Ends { .. } => 0,
            Step::Meets { .. } => 1,
            Step::Starts { .. } => 2,
        }
    }
}

/// The left sides of the barriers at one height, by the rank of their right side, infinite for one that is not there: a tree, in which the
/// node `n` is the least of the nodes `2n` and `2n + 1`, and the second half are the barriers.
struct Lefts(Vec<f64>);

impl Lefts {
    fn new(barriers: usize) -> Self {
        Self(vec![f64::INFINITY; 2 * barriers])
    }

    fn at(&self, node: usize) -> f64 {
        self.0.get(node).copied().unwrap_or(f64::INFINITY)
    }

    /// Sets one, and gives what it was.
    fn set(&mut self, rank: usize, left: f64) -> f64 {
        let mut node = rank + self.0.len() / 2;
        let was = self.at(node);
        let mut least = left;
        while let Some(kept) = self.0.get_mut(node).filter(|_| node > 0) {
            *kept = least;
            node /= 2;
            least = self.at(2 * node).min(self.at(2 * node + 1));
        }
        was
    }

    /// The least of those from this rank on.
    fn least_from(&self, rank: usize) -> f64 {
        let (mut from, mut to) = (rank + self.0.len() / 2, self.0.len());
        let mut least = f64::INFINITY;
        while from < to {
            if from % 2 == 1 {
                least = least.min(self.at(from));
                from += 1;
            }
            if to % 2 == 1 {
                to -= 1;
                least = least.min(self.at(to));
            }
            from /= 2;
            to /= 2;
        }
        least
    }
}
